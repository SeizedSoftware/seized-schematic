//! Imports into harness 3D documents (T10.56, T10.57; spec HPRJ-043 … HPRJ-046): the
//! staged pattern every import wizard shares (a table read with separators and an ignore
//! prefix, columns mapped to fields, options, settings saved as a template, a result log),
//! and the bundle, connectable object name, connectable object position and wire imports. Text in,
//! changes and a log out; the app reads the files and stores the library parts first.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::command::Change;
use crate::harness_doc as hd;
use crate::harness_paths::{self as hpa, Draft, End, PathKind};
use crate::object::{Document, Object, ObjectId};
use crate::value::Value;

/// How a table is read (the data selection step).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Table {
    /// The characters that separate cells.
    pub separators: Vec<char>,
    /// Rows starting with it are skipped.
    pub ignore: Option<char>,
    /// The first row names the columns.
    pub header: bool,
}

impl Default for Table {
    fn default() -> Table {
        Table {
            separators: vec![';'],
            ignore: Some('#'),
            header: true,
        }
    }
}

impl Table {
    /// The rows of `text`: blank and ignored rows skipped, the header too when it has one,
    /// cells trimmed and unquoted.
    pub fn rows(&self, text: &str) -> Vec<Vec<String>> {
        let mut out: Vec<Vec<String>> = text
            .lines()
            .map(|l| l.trim_end_matches('\r'))
            .filter(|l| !l.trim().is_empty())
            .filter(|l| self.ignore.is_none_or(|c| !l.trim_start().starts_with(c)))
            .map(|l| {
                l.split(|c| self.separators.contains(&c))
                    .map(|c| c.trim().trim_matches('"').to_string())
                    .collect()
            })
            .collect();
        if self.header && !out.is_empty() {
            out.remove(0);
        }
        out
    }
}

/// The columns mapped to fields (the column mapping step): field name to column index.
pub type Mapping = BTreeMap<String, usize>;

fn cell<'a>(row: &'a [String], m: &Mapping, field: &str) -> &'a str {
    m.get(field)
        .and_then(|k| row.get(*k))
        .map_or("", |c| c.as_str())
}

fn number(row: &[String], m: &Mapping, field: &str) -> Result<f64, String> {
    let t = cell(row, m, field).replace(',', ".");
    if t.is_empty() {
        return Ok(0.0);
    }
    t.parse().map_err(|_| format!("{field} {t} is no number"))
}

/// A wizard's settings, saved as a template (HPRJ-043).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Settings {
    pub table: Table,
    pub mapping: Mapping,
    /// The bundle import's second table (its bundles section).
    pub second_table: Option<Table>,
    pub second_mapping: Mapping,
    /// The separator of a cell listing several values (a bundle's control points).
    pub list_separator: Option<char>,
    pub case_sensitive: bool,
    pub update_changed: bool,
    pub delete_not_in_list: bool,
    pub delete_all_before: bool,
    pub update_existing: bool,
    pub rapid_prototypes: bool,
}

impl Settings {
    pub fn to_template(&self) -> String {
        serde_json::to_string_pretty(self).expect("settings serialize")
    }

    pub fn from_template(text: &str) -> Result<Settings, String> {
        serde_json::from_str(text).map_err(|e| format!("This is no import template: {e}"))
    }
}

/// The file extensions of the import templates, one per import kind (HPRJ-043).
pub const BUNDLE_TEMPLATE: &str = "ssbt";
pub const NAMES_TEMPLATE: &str = "ssnt";
pub const POSITIONS_TEMPLATE: &str = "sspt";
pub const WIRES_TEMPLATE: &str = "sswt";

/// The result page's lines.
pub type Log = Vec<String>;

fn same(a: &str, b: &str, case: bool) -> bool {
    if case {
        a == b
    } else {
        a.eq_ignore_ascii_case(b)
    }
}

/// The `[name]` sections of `text`.
fn sections(text: &str) -> BTreeMap<String, String> {
    let mut out: BTreeMap<String, String> = BTreeMap::new();
    let mut at = String::new();
    for l in text.lines() {
        let t = l.trim();
        if t.starts_with('[') && t.ends_with(']') {
            at = t[1..t.len() - 1].trim().to_lowercase();
            out.entry(at.clone()).or_default();
        } else if !at.is_empty() {
            let s = out.entry(at.clone()).or_default();
            s.push_str(l);
            s.push('\n');
        }
    }
    out
}

/// Import bundles (HPRJ-043): `[ControlPoints]` (ID, X, Y, Z) and `[Bundles]` (ID, Color,
/// Starting point: the points it passes through, in one cell or the following ones). A
/// point several bundles name is where they meet. Existing bundles of the same name are
/// updated when asked (their points moved, points not in the file gone, colour applied);
/// with Delete objects not in list, other bundles and every surface protection go.
pub fn import_bundles(
    doc: &Document,
    document: ObjectId,
    text: &str,
    s: &Settings,
) -> Result<(Vec<Change>, Log), String> {
    let secs = sections(text);
    let points_text = secs
        .get("controlpoints")
        .ok_or("The file has no [ControlPoints] section")?;
    let bundles_text = secs
        .get("bundles")
        .ok_or("The file has no [Bundles] section")?;
    let mut points: Vec<(String, [f64; 3])> = Vec::new();
    for row in s.table.rows(points_text) {
        let id = cell(&row, &s.mapping, "ID").to_string();
        if id.is_empty() {
            continue;
        }
        let p = [
            number(&row, &s.mapping, "X")?,
            number(&row, &s.mapping, "Y")?,
            number(&row, &s.mapping, "Z")?,
        ];
        points.push((id, p));
    }
    let point = |name: &str| -> Result<[f64; 3], String> {
        points
            .iter()
            .find(|(n, _)| same(n, name, s.case_sensitive))
            .map(|(_, p)| *p)
            .ok_or_else(|| format!("Control point {name} is not in the file"))
    };
    let table = s.second_table.clone().unwrap_or_default();
    let m = &s.second_mapping;
    let start = *m
        .get("Starting point")
        .ok_or("Map the starting point column")?;
    let mut out = Vec::new();
    let mut log = Vec::new();
    let mut work = doc.clone();
    let mut listed: Vec<String> = Vec::new();
    for row in table.rows(bundles_text) {
        let name = cell(&row, m, "ID").to_string();
        if name.is_empty() {
            continue;
        }
        listed.push(name.clone());
        // The points: one cell split by the list separator, or every cell from the start on.
        let names: Vec<String> = match s.list_separator {
            Some(sep) => row.get(start).map_or(Vec::new(), |c| {
                c.split(sep)
                    .map(|x| x.trim().to_string())
                    .filter(|x| !x.is_empty())
                    .collect()
            }),
            None => row[start.min(row.len())..]
                .iter()
                .filter(|x| !x.is_empty())
                .cloned()
                .collect(),
        };
        if names.len() < 2 {
            log.push(format!("{name}: a bundle needs two control points"));
            continue;
        }
        let pts = names
            .iter()
            .map(|n| point(n))
            .collect::<Result<Vec<_>, _>>()?;
        let color = cell(&row, m, "Color").to_string();
        let existing = work
            .children(document)
            .find(|o| {
                o.class == hd::PATH_CLASS
                    && o.text(hd::PATH_KIND_KEY) == "bundle"
                    && same(o.text(hd::NAME_KEY), &name, s.case_sensitive)
            })
            .map(|o| o.id);
        let cs = match existing {
            Some(_) if !s.update_changed => {
                log.push(format!("{name}: exists, not updated"));
                continue;
            }
            Some(id) => {
                let mut cs = crate::command::remove_subtree(&work, id)
                    .into_iter()
                    .filter(|c| !matches!(c, Change::Remove(x) if *x == id))
                    .collect::<Vec<_>>();
                cs.extend(hpa::end_changes(id, hpa::EndSide::A, End::Free(pts[0])));
                cs.extend(hpa::end_changes(
                    id,
                    hpa::EndSide::B,
                    End::Free(pts[pts.len() - 1]),
                ));
                for (k, p) in pts[1..pts.len() - 1].iter().enumerate() {
                    cs.push(Change::Insert(hpa::control_point(id, k, *p)));
                }
                if !color.is_empty() {
                    cs.push(Change::set(id, hpa::COLOR_KEY, Value::Text(color.clone())));
                }
                log.push(format!("{name}: updated"));
                cs
            }
            None => {
                let mut d = Draft::new(PathKind::Bundle, Default::default());
                d.start = Some(End::Free(pts[0]));
                d.points = pts[1..pts.len() - 1].to_vec();
                let (id, mut cs) =
                    hpa::finish(&work, document, &d, End::Free(pts[pts.len() - 1]), None)?;
                cs.push(Change::set(id, hd::NAME_KEY, Value::Text(name.clone())));
                if !color.is_empty() {
                    cs.push(Change::set(id, hpa::COLOR_KEY, Value::Text(color.clone())));
                }
                log.push(format!("{name}: imported"));
                cs
            }
        };
        crate::command::apply_raw(&mut work, cs.clone());
        out.extend(cs);
    }
    if s.delete_not_in_list {
        let gone: Vec<ObjectId> = work
            .children(document)
            .filter(|o| {
                (o.class == hd::PATH_CLASS
                    && o.text(hd::PATH_KIND_KEY) == "bundle"
                    && !listed
                        .iter()
                        .any(|n| same(n, o.text(hd::NAME_KEY), s.case_sensitive)))
                    || o.class == crate::harness_protection::CLASS
            })
            .map(|o| o.id)
            .collect();
        for g in &gone {
            log.push(format!(
                "{}: deleted",
                crate::harness_tasks::name(&work, *g)
            ));
        }
        out.extend(crate::harness_delete::delete(&work, document, &gone));
    }
    Ok((out, log))
}

/// The names of objects an import knows of, one per line, on the document (HPRJ-044,
/// HWS-039): the tasks list reports those that are not there yet.
pub const NAMES_KEY: &str = "harness_document.imported_names";

/// The third field of a line of [`NAMES_KEY`] for a wire or cable.
const PATH_MARK: &str = "path";

/// An object an import knows of.
#[derive(Debug, Clone, PartialEq)]
pub struct Named {
    pub name: String,
    pub part: String,
    /// A wire or cable, else a connectable object. Both may carry one name.
    pub path: bool,
}

/// The imported names of `document`.
pub fn imported_names(doc: &Document, document: ObjectId) -> Vec<Named> {
    doc.get(document)
        .map(|d| d.text(NAMES_KEY))
        .unwrap_or("")
        .lines()
        .filter_map(|l| {
            let mut f = l.split('\t').map(|x| x.trim().to_string());
            let name = f.next().filter(|n| !n.is_empty())?;
            Some(Named {
                name,
                part: f.next().unwrap_or_default(),
                path: f.next().as_deref() == Some(PATH_MARK),
            })
        })
        .collect()
}

fn set_names(document: ObjectId, names: &[Named]) -> Change {
    let t: Vec<String> = names
        .iter()
        .map(|n| {
            let mark = if n.path { PATH_MARK } else { "" };
            format!("{}\t{}\t{mark}", n.name, n.part)
        })
        .collect();
    Change::set(document, NAMES_KEY, Value::Text(t.join("\n")))
}

/// Notes the objects a file names that could not be made.
fn note_missing(doc: &Document, document: ObjectId, missing: Vec<Named>) -> Option<Change> {
    let mut names = imported_names(doc, document);
    let before = names.len();
    for m in missing {
        if !names.iter().any(|n| n.name == m.name && n.path == m.path) {
            names.push(m);
        }
    }
    (names.len() > before).then(|| set_names(document, &names))
}

/// Import connectable object names (HPRJ-044): rows of ID and Part number noted on the
/// document; each name not placed yet is a task until it is.
pub fn import_names(
    doc: &Document,
    document: ObjectId,
    text: &str,
    s: &Settings,
) -> Result<(Vec<Change>, Log), String> {
    let mut names = imported_names(doc, document);
    let mut log = Vec::new();
    for row in s.table.rows(text) {
        let n = cell(&row, &s.mapping, "ID").to_string();
        if n.is_empty() {
            continue;
        }
        let p = cell(&row, &s.mapping, "Part number").to_string();
        match names
            .iter_mut()
            .find(|x| !x.path && same(&x.name, &n, s.case_sensitive))
        {
            Some(e) => e.part = p,
            None => names.push(Named {
                name: n.clone(),
                part: p,
                path: false,
            }),
        }
        log.push(format!("{n}: imported"));
    }
    Ok((vec![set_names(document, &names)], log))
}

/// The imported names of `document` no object carries yet.
pub fn unplaced_names(doc: &Document, document: ObjectId) -> Vec<Named> {
    imported_names(doc, document)
        .into_iter()
        .filter(|n| {
            let class = if n.path {
                hd::PATH_CLASS
            } else {
                hd::PLACEMENT_CLASS
            };
            !doc.children(document)
                .any(|o| o.class == class && o.text(hd::NAME_KEY) == n.name)
        })
        .collect()
}

/// The rotation of Euler angles `r` (degrees about X, then Y, then Z).
fn rotation(r: [f64; 3]) -> seized_geom::model3d::Quat {
    use crate::harness_manipulate::axis_rotation;
    (axis_rotation(2, r[2]) * axis_rotation(1, r[1]) * axis_rotation(0, r[0])).normalized()
}

fn transform_changes(id: ObjectId, at: [f64; 3], r: [f64; 3]) -> Vec<Change> {
    let q = rotation(r);
    hd::TRANSFORM_KEYS
        .iter()
        .zip([at[0], at[1], at[2], q.w, q.x, q.y, q.z])
        .map(|(k, v)| Change::set(id, k, Value::Dec(v)))
        .collect()
}

/// Import connectable objects (HPRJ-045): rows of ID, Part number, X, Y, Z, Rot X, Rot Y,
/// Rot Z. A row whose part is not in the project's parts copy becomes an imported name (a
/// task). Options: Delete all before import; Update existing ones with Update changed
/// objects (moved and turned in place, their wires following) and Delete objects not in
/// list.
pub fn import_positions(
    doc: &Document,
    document: ObjectId,
    text: &str,
    s: &Settings,
) -> Result<(Vec<Change>, Log), String> {
    let mut out = Vec::new();
    let mut log = Vec::new();
    let mut work = doc.clone();
    let connectable = |o: &Object| {
        o.class == hd::PLACEMENT_CLASS && hd::item_type(o).is_some_and(|t| t.is_connectable())
    };
    if s.delete_all_before {
        let all: Vec<ObjectId> = work
            .children(document)
            .filter(|o| connectable(o))
            .map(|o| o.id)
            .collect();
        // Their wires and cables go too.
        let mut gone = all.clone();
        for p in work
            .children(document)
            .filter(|o| o.class == hd::PATH_CLASS)
        {
            let on = [hpa::EndSide::A, hpa::EndSide::B]
                .iter()
                .any(|side| matches!(hpa::end(p, *side), End::Pin { placement, .. } if all.contains(&placement)));
            if on {
                gone.push(p.id);
            }
        }
        let cs = crate::harness_delete::delete(&work, document, &gone);
        crate::command::apply_raw(&mut work, cs.clone());
        out.extend(cs);
        log.push(format!("{} connectable objects deleted", all.len()));
    }
    let mut listed: Vec<String> = Vec::new();
    let mut missing: Vec<Named> = Vec::new();
    for row in s.table.rows(text) {
        let name = cell(&row, &s.mapping, "ID").to_string();
        if name.is_empty() {
            continue;
        }
        listed.push(name.clone());
        let part = cell(&row, &s.mapping, "Part number").to_string();
        let at = [
            number(&row, &s.mapping, "X")?,
            number(&row, &s.mapping, "Y")?,
            number(&row, &s.mapping, "Z")?,
        ];
        let r = [
            number(&row, &s.mapping, "Rot X")?,
            number(&row, &s.mapping, "Rot Y")?,
            number(&row, &s.mapping, "Rot Z")?,
        ];
        let existing = work
            .children(document)
            .find(|o| {
                connectable(o)
                    && same(o.text(hd::NAME_KEY), &name, s.case_sensitive)
                    && o.text(hd::PART_KEY) == part
            })
            .map(|o| o.id);
        let cs = match existing {
            Some(id) if s.update_existing && s.update_changed => {
                log.push(format!("{name}: updated"));
                transform_changes(id, at, r)
            }
            Some(_) if s.update_existing => {
                log.push(format!("{name}: exists"));
                continue;
            }
            _ => {
                let Some(p) = crate::part_reference::stored(&work, &part, "") else {
                    log.push(format!("{name}: part {part} not found, a task is added"));
                    missing.push(Named {
                        name,
                        part,
                        path: false,
                    });
                    continue;
                };
                let p = p.clone();
                let (id, mut cs) = crate::harness_navigator::place(
                    &work,
                    document,
                    &p,
                    crate::harness_navigator::At::Free(at),
                )?;
                cs.push(Change::set(id, hd::NAME_KEY, Value::Text(name.clone())));
                cs.extend(transform_changes(id, at, r));
                log.push(format!("{name}: imported"));
                cs
            }
        };
        crate::command::apply_raw(&mut work, cs.clone());
        out.extend(cs);
        // HPRJ-045: the electrical options, which must exist.
        let placed = work
            .children(document)
            .find(|o| connectable(o) && same(o.text(hd::NAME_KEY), &name, s.case_sensitive))
            .map(|o| o.id);
        if let Some(id) = placed {
            let cs = options_changes(&work, id, cell(&row, &s.mapping, "Option"))?;
            crate::command::apply_raw(&mut work, cs.clone());
            out.extend(cs);
        }
    }
    if s.update_existing && s.delete_not_in_list {
        let gone: Vec<ObjectId> = work
            .children(document)
            .filter(|o| {
                connectable(o)
                    && !listed
                        .iter()
                        .any(|n| same(n, o.text(hd::NAME_KEY), s.case_sensitive))
            })
            .map(|o| o.id)
            .collect();
        for g in &gone {
            log.push(format!(
                "{}: deleted",
                crate::harness_tasks::name(&work, *g)
            ));
        }
        out.extend(crate::harness_delete::delete(&work, document, &gone));
    }
    out.extend(note_missing(&work, document, missing));
    Ok((out, log))
}

/// The electrical options of a cell (`|` separated), each of which must exist (HPRJ-045,
/// HPRJ-046).
fn options_changes(doc: &Document, id: ObjectId, text: &str) -> Result<Vec<Change>, String> {
    let names: Vec<String> = text
        .split('|')
        .map(|x| x.trim().to_string())
        .filter(|x| !x.is_empty())
        .collect();
    if names.is_empty() {
        return Ok(Vec::new());
    }
    crate::harness_options::set_object_options(doc, id, &names)
}

/// The pin named `pin` of a placed part named `owner` (HPRJ-046): every part of that name
/// is searched, by its pins' full names or designations.
fn find_pin(doc: &Document, document: ObjectId, owner: &str, pin: &str, case: bool) -> Option<End> {
    for o in doc
        .children(document)
        .filter(|o| o.class == hd::PLACEMENT_CLASS && same(o.text(hd::NAME_KEY), owner, case))
    {
        let t = hd::item_type(o)?;
        for p in crate::harness_navigator::electrical_pins(doc, o) {
            let full = crate::harness_navigator::placed_pin_name_by(t, o, p, &Default::default());
            if same(&full, pin, case)
                || same(p.text(crate::harness_pins::DESIGNATION_KEY), pin, case)
            {
                return Some(End::Pin {
                    placement: o.id,
                    pin: p.id,
                });
            }
        }
    }
    None
}

/// Import wires (HPRJ-046): rows of ID, Part number, From, Pin from, To, Pin to,
/// Stripping length from and to, Cable name, Cable wire ID, Option, Wire harness ID,
/// Electrical class and Separation code. A stand-alone wire (no cable name) of the part
/// number connects the two pins; a cable's wire (by its wire ID, or the next inactive one)
/// is activated and connected. Harness IDs are made when missing. Options: Delete all
/// before import and Delete objects not in list (stand-alone wires), Update existing ones
/// with Update changed objects (reconnected), Use rapid prototype parts (a prototype cable
/// out of inactive wires takes a new one).
pub fn import_wires(
    doc: &Document,
    document: ObjectId,
    text: &str,
    s: &Settings,
) -> Result<(Vec<Change>, Log), String> {
    use crate::harness_cable_place as hcp;
    let mut out = Vec::new();
    let mut log = Vec::new();
    let mut work = doc.clone();
    let stand_alone = |o: &Object| {
        o.class == hd::PATH_CLASS
            && o.text(hd::PATH_KIND_KEY) == "wire"
            && o.text(hcp::CABLE_KEY).is_empty()
    };
    if s.delete_all_before {
        let all: Vec<ObjectId> = work
            .children(document)
            .filter(|o| stand_alone(o))
            .map(|o| o.id)
            .collect();
        let cs = crate::harness_delete::delete(&work, document, &all);
        crate::command::apply_raw(&mut work, cs.clone());
        out.extend(cs);
        log.push(format!("{} wires deleted", all.len()));
    }
    let mut listed: Vec<String> = Vec::new();
    let mut missing: Vec<Named> = Vec::new();
    for row in s.table.rows(text) {
        let name = cell(&row, &s.mapping, "ID").to_string();
        let cable_name = cell(&row, &s.mapping, "Cable name").to_string();
        let part = cell(&row, &s.mapping, "Part number").to_string();
        if name.is_empty() && cable_name.is_empty() {
            continue;
        }
        let end = |side: &str| -> Result<End, String> {
            let owner = cell(&row, &s.mapping, side);
            let pin = cell(&row, &s.mapping, &format!("Pin {}", side.to_lowercase()));
            find_pin(&work, document, owner, pin, s.case_sensitive)
                .ok_or_else(|| format!("{name}: there is no pin {pin} of {owner}"))
        };
        let (a, b) = match (end("From"), end("To")) {
            (Ok(a), Ok(b)) => (a, b),
            (Err(e), _) | (_, Err(e)) => {
                log.push(e);
                // HWS-039: what the row names and the document lacks is a task.
                for owner in ["From", "To"].map(|f| cell(&row, &s.mapping, f)) {
                    let placed = work.children(document).any(|o| {
                        o.class == hd::PLACEMENT_CLASS
                            && same(o.text(hd::NAME_KEY), owner, s.case_sensitive)
                    });
                    if !owner.is_empty() && !placed {
                        missing.push(Named {
                            name: owner.to_string(),
                            part: String::new(),
                            path: false,
                        });
                    }
                }
                if cable_name.is_empty() {
                    listed.push(name.clone());
                    missing.push(Named {
                        name,
                        part,
                        path: true,
                    });
                }
                continue;
            }
        };
        // The wire: a cable's, or a stand-alone one, new or existing.
        let wire: ObjectId;
        let mut cs: Vec<Change> = Vec::new();
        if !cable_name.is_empty() {
            let Some(cable) = work
                .children(document)
                .find(|o| {
                    hcp::cable_of(o) == Some(o.id)
                        && same(o.text(hd::NAME_KEY), &cable_name, s.case_sensitive)
                })
                .map(|o| o.id)
            else {
                log.push(format!("{name}: there is no cable {cable_name}"));
                missing.push(Named {
                    name: cable_name,
                    part: String::new(),
                    path: true,
                });
                continue;
            };
            let wire_id = cell(&row, &s.mapping, "Cable wire ID").to_string();
            let pick = |work: &Document| {
                hcp::content(work, document, cable)
                    .into_iter()
                    .filter(|w| w.text(hd::PATH_KIND_KEY) == "wire")
                    .find(|w| {
                        if wire_id.is_empty() {
                            hcp::latent(w)
                        } else {
                            same(w.text(hd::NAME_KEY), &wire_id, s.case_sensitive)
                        }
                    })
                    .map(|w| w.id)
            };
            let found = match pick(&work) {
                Some(w) => Some(w),
                // HPRJ-046: a prototype cable takes a new wire.
                None if s.rapid_prototypes && wire_id.is_empty() => {
                    let add = crate::harness_prototypes::add_wires(&work, document, cable, 1)?;
                    crate::command::apply_raw(&mut work, add.clone());
                    out.extend(add);
                    pick(&work)
                }
                None => None,
            };
            let Some(w) = found else {
                log.push(format!("{name}: {cable_name} has no free wire"));
                continue;
            };
            wire = w;
            cs.push(Change::set(w, hcp::LATENT_KEY, Value::Bool(false)));
            cs.extend(hpa::end_changes(w, hpa::EndSide::A, a));
            cs.extend(hpa::end_changes(w, hpa::EndSide::B, b));
            log.push(format!("{name}: {cable_name} wire connected"));
        } else {
            listed.push(name.clone());
            let existing = work
                .children(document)
                .find(|o| {
                    stand_alone(o)
                        && same(o.text(hd::NAME_KEY), &name, s.case_sensitive)
                        && o.text(hpa::PART_KEY) == part
                })
                .map(|o| o.id);
            match existing {
                Some(id) if s.update_existing && s.update_changed => {
                    cs.extend(hpa::end_changes(id, hpa::EndSide::A, a));
                    cs.extend(hpa::end_changes(id, hpa::EndSide::B, b));
                    wire = id;
                    log.push(format!("{name}: updated"));
                }
                Some(_) if s.update_existing => {
                    log.push(format!("{name}: exists"));
                    continue;
                }
                _ => {
                    if crate::part_reference::stored(&work, &part, "").is_none() {
                        log.push(format!("{name}: part {part} not found, a task is added"));
                        missing.push(Named {
                            name,
                            part,
                            path: true,
                        });
                        continue;
                    }
                    let mut d = Draft::new(PathKind::Wire, Default::default());
                    d.start = Some(a);
                    let (id, made) = hpa::finish(&work, document, &d, b, Some((&part, "")))?;
                    cs.extend(made);
                    cs.push(Change::set(id, hd::NAME_KEY, Value::Text(name.clone())));
                    wire = id;
                    log.push(format!("{name}: imported"));
                }
            }
            // Classes and the separation code belong to stand-alone wires.
            let classes: Vec<String> = cell(&row, &s.mapping, "Electrical class")
                .split(';')
                .map(|c| c.trim().to_string())
                .filter(|c| !c.is_empty())
                .collect();
            if !classes.is_empty() {
                cs.push(crate::harness_route_class::set_classes(wire, &classes));
            }
            let code = cell(&row, &s.mapping, "Separation code");
            if !code.is_empty() {
                cs.push(Change::set(
                    wire,
                    crate::harness_route_class::SEPARATION_KEY,
                    Value::Text(code.into()),
                ));
            }
        }
        for (side, field) in [
            (hpa::EndSide::A, "Stripping length from"),
            (hpa::EndSide::B, "Stripping length to"),
        ] {
            let t = cell(&row, &s.mapping, field);
            if !t.is_empty() {
                let v = number(&row, &s.mapping, field)?;
                cs.push(Change::set(
                    wire,
                    hpa::EndField::StrippingLength.key(side),
                    Value::Dec(v),
                ));
                cs.push(Change::set(
                    wire,
                    hpa::USER_DEFINED_KEYS[side.index()],
                    Value::Bool(true),
                ));
            }
        }
        let harness = cell(&row, &s.mapping, "Wire harness ID");
        if !harness.is_empty() {
            let (h, made) = crate::harness_groups::ensure(&work, document, harness);
            cs.extend(made);
            cs.push(Change::set(
                wire,
                crate::harness_groups::MEMBER_KEY,
                Value::Text(h.0.to_string()),
            ));
        }
        crate::command::apply_raw(&mut work, cs.clone());
        let options = options_changes(&work, wire, cell(&row, &s.mapping, "Option"))?;
        crate::command::apply_raw(&mut work, options.clone());
        cs.extend(options);
        out.extend(cs);
    }
    if s.update_existing && s.delete_not_in_list {
        let gone: Vec<ObjectId> = work
            .children(document)
            .filter(|o| {
                stand_alone(o)
                    && !listed
                        .iter()
                        .any(|n| same(n, o.text(hd::NAME_KEY), s.case_sensitive))
            })
            .map(|o| o.id)
            .collect();
        for g in &gone {
            log.push(format!(
                "{}: deleted",
                crate::harness_tasks::name(&work, *g)
            ));
        }
        out.extend(crate::harness_delete::delete(&work, document, &gone));
    }
    out.extend(note_missing(&work, document, missing));
    Ok((out, log))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::apply_raw;
    use crate::harness_library::{self as hl, ItemType};

    fn project() -> (Document, ObjectId) {
        let mut doc = Document::new();
        let root = Object::new(crate::props::class::PROJECT);
        let mut store = Object::new(crate::parts::DATABASE_CLASS);
        store.parent = Some(root.id);
        let sid = store.id;
        doc.insert(root);
        doc.insert(store);
        let mut p = Object::new(crate::parts::CLASS);
        p.parent = Some(sid);
        p.props
            .insert_raw(crate::parts::NUMBER_KEY, 0, Value::Text("C".into()));
        p.props.insert_raw(
            hl::TYPE_KEY,
            0,
            Value::Text(ItemType::Connector.key().into()),
        );
        let pid = p.id;
        doc.insert(p);
        let mut pin = Object::new(crate::harness_pins::PIN_CLASS);
        pin.parent = Some(pid);
        pin.props.insert_raw(
            crate::harness_pins::DESIGNATION_KEY,
            0,
            Value::Text("1".into()),
        );
        doc.insert(pin);
        let d = Object::new(crate::harness_project::DOCUMENT_CLASS);
        let document = d.id;
        doc.insert(d);
        (doc, document)
    }

    fn map(fields: &[&str]) -> Mapping {
        fields
            .iter()
            .enumerate()
            .map(|(k, f)| (f.to_string(), k))
            .collect()
    }

    const BUNDLES: &str = "[ControlPoints]\nID;X;Y;Z\nP1;0;0;0\nP2;100;0;0\nP3;200;50;0\nP4;200;-50;0\nP5;100;100;0\n[Bundles]\nID;Color;Points\nB1;#ff0000;P1,P2\nB2;;P2,P3\nB3;;P2,P5,P4\n";

    fn bundle_settings() -> Settings {
        Settings {
            mapping: map(&["ID", "X", "Y", "Z"]),
            second_table: Some(Table::default()),
            second_mapping: map(&["ID", "Color", "Starting point"]),
            list_separator: Some(','),
            update_changed: true,
            ..Settings::default()
        }
    }

    #[test]
    fn three_bundles_sharing_a_point_import_and_meet_there() {
        let (mut doc, document) = project();
        let (cs, log) = import_bundles(&doc, document, BUNDLES, &bundle_settings()).unwrap();
        apply_raw(&mut doc, cs);
        assert_eq!(log.len(), 3);
        let bundles: Vec<&Object> = doc
            .children(document)
            .filter(|o| o.class == hd::PATH_CLASS && o.text(hd::PATH_KIND_KEY) == "bundle")
            .collect();
        assert_eq!(bundles.len(), 3);
        let p2 = seized_geom::view3d::v3(100.0, 0.0, 0.0);
        for b in &bundles {
            let pts = hpa::points(&doc, b);
            assert!(
                pts.iter().any(|p| (p.at - p2).length() < 1e-9),
                "{}",
                b.text(hd::NAME_KEY)
            );
        }
        let b3 = bundles
            .iter()
            .find(|b| b.text(hd::NAME_KEY) == "B3")
            .unwrap();
        assert_eq!(hpa::points(&doc, b3).len(), 3);
        assert_eq!(
            bundles
                .iter()
                .find(|b| b.text(hd::NAME_KEY) == "B1")
                .unwrap()
                .text(hpa::COLOR_KEY),
            "#ff0000"
        );
        // Re-imported with P5 moved and B3 dropped from the file: B3 goes, the rest update.
        let changed = BUNDLES
            .replace("P5;100;100;0", "P5;100;120;0")
            .replace("B3;;P2,P5,P4\n", "");
        let s = Settings {
            delete_not_in_list: true,
            ..bundle_settings()
        };
        let (cs, log) = import_bundles(&doc, document, &changed, &s).unwrap();
        apply_raw(&mut doc, cs);
        assert!(log.iter().any(|l| l == "B3: deleted"), "{log:?}");
        assert_eq!(
            doc.children(document)
                .filter(|o| o.class == hd::PATH_CLASS && o.text(hd::PATH_KIND_KEY) == "bundle")
                .count(),
            2
        );
        // Settings round-trip as a template.
        assert_eq!(Settings::from_template(&s.to_template()).unwrap(), s);
    }

    #[test]
    fn a_reimported_x_with_update_moves_the_connector_and_its_wire_follows() {
        let (mut doc, document) = project();
        let s = Settings {
            mapping: map(&[
                "ID",
                "Part number",
                "X",
                "Y",
                "Z",
                "Rot X",
                "Rot Y",
                "Rot Z",
            ]),
            update_existing: true,
            update_changed: true,
            ..Settings::default()
        };
        let text = "ID;Part;X;Y;Z;RX;RY;RZ\nX1;C;0;0;0;0;0;0\nX9;MISSING;0;0;0;0;0;0\n";
        let (cs, log) = import_positions(&doc, document, text, &s).unwrap();
        apply_raw(&mut doc, cs);
        assert!(
            log.iter()
                .any(|l| l.starts_with("X9: part MISSING not found"))
        );
        let x1 = doc
            .children(document)
            .find(|o| o.text(hd::NAME_KEY) == "X1")
            .unwrap()
            .id;
        // The missing one became a task's name.
        assert_eq!(
            unplaced_names(&doc, document),
            vec![Named {
                name: "X9".into(),
                part: "MISSING".into(),
                path: false,
            }]
        );
        // A wire from X1's pin 1 to an auxiliary pin.
        let pin = crate::harness_pins::pins(
            &doc,
            crate::part_reference::stored(&doc, "C", "").unwrap().id,
        )[0]
        .id;
        let (aux, c) = hpa::add_aux_pin(&doc, document, [500.0, 0.0, 0.0]);
        apply_raw(&mut doc, vec![c]);
        let mut d = Draft::new(PathKind::Wire, Default::default());
        d.start = Some(End::Pin { placement: x1, pin });
        let (w, cs) = hpa::finish(&doc, document, &d, End::Aux(aux), None).unwrap();
        apply_raw(&mut doc, cs);
        let before = hpa::points(&doc, doc.get(w).unwrap())[0].at;
        let (cs, _) =
            import_positions(&doc, document, &text.replace("X1;C;0;", "X1;C;40;"), &s).unwrap();
        apply_raw(&mut doc, cs);
        assert_eq!(hd::position(doc.get(x1).unwrap()), [40.0, 0.0, 0.0]);
        let after = hpa::points(&doc, doc.get(w).unwrap())[0].at;
        assert!((after.x - before.x - 40.0).abs() < 1e-9);
        // Names import: noted, and reported until placed.
        let ns = Settings {
            mapping: map(&["ID", "Part number"]),
            ..Settings::default()
        };
        let (cs, _) = import_names(&doc, document, "ID;Part\nX1;C\nX2;\n", &ns).unwrap();
        apply_raw(&mut doc, cs);
        let unplaced: Vec<String> = unplaced_names(&doc, document)
            .into_iter()
            .map(|n| n.name)
            .collect();
        assert_eq!(unplaced, ["X9", "X2"]);
    }

    #[test]
    fn two_stand_alone_and_two_cable_wires_connect_with_their_harness_and_options() {
        let (mut doc, document) = project();
        // Connector part C gets a pin 2; wire part W; cable CAB of two wires a and b; option O1.
        let c = crate::part_reference::stored(&doc, "C", "").unwrap().id;
        let mut pin2 = Object::new(crate::harness_pins::PIN_CLASS);
        pin2.parent = Some(c);
        pin2.props.insert_raw(
            crate::harness_pins::DESIGNATION_KEY,
            0,
            Value::Text("2".into()),
        );
        doc.insert(pin2);
        let store = crate::part_reference::store(&doc).unwrap().id;
        for (n, t) in [("W", ItemType::Wire), ("CAB", ItemType::Cable)] {
            let mut p = Object::new(crate::parts::CLASS);
            p.parent = Some(store);
            p.props
                .insert_raw(crate::parts::NUMBER_KEY, 0, Value::Text(n.into()));
            p.props
                .insert_raw(hl::TYPE_KEY, 0, Value::Text(t.key().into()));
            let pid = p.id;
            doc.insert(p);
            if t == ItemType::Cable {
                for w in ["a", "b"] {
                    let mut node = Object::new(crate::harness_cable::NODE_CLASS);
                    node.parent = Some(pid);
                    node.props.insert_raw(
                        crate::harness_cable::NODE_KIND_KEY,
                        0,
                        Value::Text(crate::harness_cable::Node::Wire.key().into()),
                    );
                    node.props.insert_raw(
                        crate::harness_cable::NODE_NAME_KEY,
                        0,
                        Value::Text(w.into()),
                    );
                    doc.insert(node);
                }
            }
        }
        let (_, c) = crate::harness_options::add_option(&doc, "O1", "").unwrap();
        apply_raw(&mut doc, vec![c]);
        for (n, x) in [("X1", 0.0), ("X2", 300.0)] {
            let (_, c) =
                hd::new_placement(document, "C", "", ItemType::Connector, n, [x, 0.0, 0.0]);
            apply_raw(&mut doc, vec![c]);
        }
        let (cable, cs) = crate::harness_cable_place::place(
            &doc,
            document,
            "CAB",
            "",
            End::Free([0.0; 3]),
            &[],
            End::Free([300.0, 0.0, 0.0]),
            true,
        )
        .unwrap();
        apply_raw(&mut doc, cs);
        apply_raw(
            &mut doc,
            vec![Change::set(cable, hd::NAME_KEY, Value::Text("K1".into()))],
        );
        let fields = [
            "ID",
            "Part number",
            "From",
            "Pin from",
            "To",
            "Pin to",
            "Cable name",
            "Cable wire ID",
            "Option",
            "Wire harness ID",
            "Electrical class",
            "Separation code",
            "Stripping length from",
        ];
        let s = Settings {
            mapping: map(&fields),
            ..Settings::default()
        };
        let text = "ID;Part;From;PinFrom;To;PinTo;Cable;CableWire;Option;Harness;Class;Code;Strip\n\
                    W1;W;X1;1;X2;1;;;O1;H1;LV;S1;7\n\
                    W2;W;X1;2;X2;2;;;;H1;;;\n\
                    ;;X1;1;X2;2;K1;;;H2;;;\n\
                    ;;X1;2;X2;1;K1;b;;H2;;;\n";
        let (cs, log) = import_wires(&doc, document, text, &s).unwrap();
        apply_raw(&mut doc, cs);
        assert_eq!(log.len(), 4, "{log:?}");
        let by_name = |n: &str| {
            doc.children(document)
                .find(|o| o.text(hd::NAME_KEY) == n)
                .unwrap()
        };
        let w1 = by_name("W1");
        let x1 = by_name("X1").id;
        assert!(
            matches!(hpa::end(w1, hpa::EndSide::A), End::Pin { placement, .. } if placement == x1)
        );
        assert_eq!(
            crate::harness_options::object_options(w1),
            vec!["O1".to_string()]
        );
        assert_eq!(w1.text(crate::harness_route_class::SEPARATION_KEY), "S1");
        assert_eq!(
            w1.get(hpa::EndField::StrippingLength.key(hpa::EndSide::A))
                .and_then(Value::as_dec),
            Some(7.0)
        );
        // Harness IDs were made.
        let hs: Vec<&str> = crate::harness_groups::harnesses(&doc, document)
            .iter()
            .map(|h| h.text(hd::NAME_KEY))
            .collect();
        assert_eq!(hs, ["H1", "H2"]);
        // Both cable wires are active and connected.
        for w in crate::harness_cable_place::content(&doc, document, cable) {
            assert!(
                !crate::harness_cable_place::latent(w),
                "{}",
                w.text(hd::NAME_KEY)
            );
            assert!(matches!(hpa::end(w, hpa::EndSide::A), End::Pin { .. }));
        }
        // HWS-039: what a file names and the document lacks is noted, each once.
        let absent = "ID;P;F;PF;T;PT;C\nW7;NONE;X1;1;X2;1;\nW8;W;X1;1;X8;1;\n;;X1;1;X2;1;K7\nW8;W;X1;1;X8;1;\n";
        let mut other = doc.clone();
        let (cs, _) = import_wires(&other, document, absent, &s).unwrap();
        apply_raw(&mut other, cs);
        let noted: Vec<(String, bool)> = unplaced_names(&other, document)
            .into_iter()
            .map(|n| (n.name, n.path))
            .collect();
        let want = [("W7", true), ("X8", false), ("W8", true), ("K7", true)];
        assert_eq!(noted, want.map(|(n, p)| (n.to_string(), p)));
        // An unknown option is refused.
        let bad = "ID;P;F;PF;T;PT;C;CW;O\nW9;W;X1;1;X2;1;;;NOPE\n";
        assert!(import_wires(&doc, document, bad, &s).is_err());
    }
}
