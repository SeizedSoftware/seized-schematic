//! Imports into harness 3D documents (T10.56, T10.57; spec HPRJ-043 … HPRJ-046): the
//! staged pattern every import wizard shares (a table read with separators and an ignore
//! prefix, columns mapped to fields, options, settings saved as a template, a result log),
//! and the bundle, connectable object name and connectable object position imports; wires
//! are in [`crate::harness_wire_import`]. Text in, changes and a log out.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::command::Change;
use crate::harness_doc as hd;
use crate::harness_paths::{self as hpa, Draft, End, PathKind};
use crate::harness_prototypes::Spec;
use crate::object::{Document, Object, ObjectId};
use crate::units::{Quantity, Unit, UnitGroup};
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
    /// At most so many columns and rows are read; none: all there are.
    #[serde(default)]
    pub columns: Option<usize>,
    #[serde(default)]
    pub rows: Option<usize>,
}

impl Default for Table {
    fn default() -> Table {
        Table {
            separators: vec![';'],
            ignore: Some('#'),
            header: true,
            columns: None,
            rows: None,
        }
    }
}

impl Table {
    /// The rows of `text`: blank and ignored rows skipped, the header too when it has one,
    /// cells trimmed and unquoted.
    pub fn rows(&self, text: &str) -> Vec<Vec<String>> {
        text.lines()
            .filter(|l| !l.trim().is_empty())
            .filter(|l| self.ignore.is_none_or(|c| !l.trim_start().starts_with(c)))
            .skip(usize::from(self.header))
            .take(self.rows.unwrap_or(usize::MAX))
            .map(|l| {
                let mut cells = self.cells(l);
                cells.truncate(self.columns.unwrap_or(usize::MAX));
                cells
            })
            .collect()
    }

    /// The first row there is, whether or not it names the columns.
    pub fn first(&self, text: &str) -> Vec<String> {
        let all = Table {
            header: false,
            ..self.clone()
        };
        all.rows(text).into_iter().next().unwrap_or_default()
    }

    /// The cells of one line. A cell in quotes may hold separators, and a quote as two.
    fn cells(&self, line: &str) -> Vec<String> {
        let mut out = vec![String::new()];
        let mut quoted = false;
        let mut chars = line.chars().peekable();
        while let Some(c) = chars.next() {
            let cell = out.last_mut().expect("there is a cell");
            match c {
                '"' if quoted && chars.peek() == Some(&'"') => {
                    chars.next();
                    cell.push('"');
                }
                '"' if quoted => quoted = false,
                '"' if cell.trim().is_empty() => quoted = true,
                c if !quoted && self.separators.contains(&c) => out.push(String::new()),
                c => cell.push(c),
            }
        }
        out.iter().map(|c| c.trim().to_string()).collect()
    }
}

/// The columns mapped to fields (the column mapping step): field name to column index.
pub type Mapping = BTreeMap<String, usize>;

/// The mapping of `fields` to the columns of `header` with their names; none when fewer than
/// two are there, so that a header in other words leaves the mapping as it is.
pub fn mapping_by_name(fields: &[&str], header: &[String]) -> Option<Mapping> {
    let named = |f: &str| header.iter().position(|h| h.trim().eq_ignore_ascii_case(f));
    // The points of a bundle begin with its starting point; files head them either way.
    let column = |f: &str| named(f).or_else(|| (f == "Starting point").then(|| named("Points"))?);
    let out: Mapping = fields
        .iter()
        .filter_map(|f| Some((f.to_string(), column(f)?)))
        .collect();
    (out.len() > 1).then_some(out)
}

pub(crate) fn cell<'a>(row: &'a [String], m: &Mapping, field: &str) -> &'a str {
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

/// A length of a row in mm: in the unit it names, else in `unit`.
pub(crate) fn length(row: &[String], m: &Mapping, field: &str, unit: &Unit) -> Result<f64, String> {
    let t = cell(row, m, field);
    if t.is_empty() {
        return Ok(0.0);
    }
    Quantity::parse(UnitGroup::Length, t, Some(unit))
        .map(|q| q.base)
        .map_err(|_| format!("{field} {t} is no length"))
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
    /// Parts of the file the library holds newer are taken anew from it first.
    #[serde(default)]
    pub highest_version: bool,
    /// Accessories the library gives the parts that come in.
    #[serde(default)]
    pub mandatory_accessories: bool,
    #[serde(default)]
    pub optional_accessories: bool,
}

/// What an import has beside its file: the open library, the unit of plain lengths and
/// what a rapid prototype is like.
#[derive(Debug, Clone)]
pub struct With<'a> {
    pub library: Option<&'a Document>,
    pub unit: &'static Unit,
    pub connectable: Spec,
    pub wire: Spec,
}

impl With<'_> {
    /// Without a library, in mm.
    pub fn plain() -> With<'static> {
        With {
            library: None,
            unit: UnitGroup::Length.base(),
            connectable: Spec::Connectable {
                ribbon: false,
                shape: Default::default(),
                size: 20.0,
                color: "#404040".into(),
                pins: 1,
                group_diameter: 8.0,
                prefix: String::new(),
            },
            wire: Spec::Wire {
                cross_section: 0.5,
                outside_diameter: 1.6,
                color: "#404040".into(),
            },
        }
    }
}

/// An import under way: the document as it is so far, and what made it so.
pub(crate) struct Run<'a> {
    pub document: ObjectId,
    pub s: &'a Settings,
    pub with: &'a With<'a>,
    pub work: Document,
    pub out: Vec<Change>,
    pub log: Log,
    pub missing: Vec<Named>,
}

impl<'a> Run<'a> {
    pub fn new(doc: &Document, document: ObjectId, s: &'a Settings, with: &'a With<'a>) -> Run<'a> {
        Run {
            document,
            s,
            with,
            work: doc.clone(),
            out: Vec::new(),
            log: Vec::new(),
            missing: Vec::new(),
        }
    }

    pub fn apply(&mut self, cs: Vec<Change>) {
        crate::command::apply_raw(&mut self.work, cs.clone());
        self.out.extend(cs);
    }

    pub fn same(&self, a: &str, b: &str) -> bool {
        same(a, b, self.s.case_sensitive)
    }

    pub fn delete(&mut self, gone: &[ObjectId]) {
        let cs = crate::harness_delete::delete(&self.work, self.document, gone);
        self.apply(cs);
    }

    pub fn name(&self, id: ObjectId) -> String {
        crate::harness_tasks::name(&self.work, id)
    }

    /// Part `number` as `doc` spells it.
    fn spelled(&self, doc: &Document, number: &str) -> Option<String> {
        let mut parts = doc.of_class(crate::parts::CLASS).map(crate::parts::Part);
        parts
            .find(|p| p.variant().is_empty() && self.same(p.number(), number))
            .map(|p| p.number().to_string())
    }

    /// The project's copy of part `number`, stored from the library when it has none yet.
    pub fn part(&mut self, number: &str) -> Result<Option<Object>, String> {
        if number.is_empty() {
            return Ok(None);
        }
        let held = self.spelled(&self.work, number);
        let number = match (held, self.with.library) {
            (Some(n), _) => n,
            (None, Some(library)) => {
                let Some(n) = self.spelled(library, number) else {
                    return Ok(None);
                };
                let wanted = [(n.clone(), String::new())];
                let cs = crate::part_reference::store_parts(&self.work, library, &wanted)?;
                self.apply(cs);
                n
            }
            (None, None) => return Ok(None),
        };
        Ok(crate::part_reference::stored(&self.work, &number, "").cloned())
    }

    /// [`Run::part`], or with Use rapid prototype parts a prototype of that number.
    pub fn part_or_prototype(
        &mut self,
        number: &str,
        spec: &Spec,
    ) -> Result<Option<Object>, String> {
        if let Some(p) = self.part(number)? {
            return Ok(Some(p));
        }
        if !self.s.rapid_prototypes || number.is_empty() {
            return Ok(None);
        }
        let (_, cs) = crate::harness_prototypes::make_as(&self.work, spec, number.to_string())?;
        self.apply(cs);
        Ok(crate::part_reference::stored(&self.work, number, "").cloned())
    }

    /// Check for highest library version (HPRJ-045, HPRJ-046): the parts `numbers` the
    /// library holds newer, taken from it where the objects using them keep their pins.
    pub fn newest(&mut self, numbers: impl Iterator<Item = String>) -> Result<(), String> {
        let (true, Some(library)) = (self.s.highest_version, self.with.library) else {
            return Ok(());
        };
        let numbers: Vec<String> = numbers.filter(|n| !n.is_empty()).collect();
        let wanted: Vec<(String, String)> = crate::harness_replace::outdated(&self.work, library)
            .into_iter()
            .filter(|(n, _)| numbers.iter().any(|x| self.same(x, n)))
            .collect();
        let (result, cs) = crate::harness_replace::update(&self.work, library, &wanted)?;
        self.apply(cs);
        for r in result {
            self.log.push(if r.problems.is_empty() {
                format!("{}: taken anew from the library", r.number)
            } else {
                format!("{}: not updated, {}", r.number, r.problems.join(", "))
            });
        }
        Ok(())
    }

    /// The accessories the library gives part `number`, on `host` as the options say.
    pub fn accessories(&mut self, host: ObjectId, number: &str) -> Result<(), String> {
        let Some(library) = self.with.library else {
            return Ok(());
        };
        let Some(part) = crate::parts::find(library, number, "") else {
            return Ok(());
        };
        let s = self.s;
        let wanted: Vec<_> = crate::harness_accessories::choices(library, part.id)
            .into_iter()
            .filter(|c| {
                if c.mandatory {
                    s.mandatory_accessories
                } else {
                    s.optional_accessories
                }
            })
            .collect();
        let cs = crate::harness_accessories::attach_choices(
            &self.work,
            library,
            self.document,
            host,
            &wanted,
        )?;
        self.apply(cs);
        Ok(())
    }

    /// The electrical options of a cell on `id` (`|` separated), each of which must exist
    /// (HPRJ-045, HPRJ-046).
    pub fn options(&mut self, id: ObjectId, text: &str) -> Result<(), String> {
        let names: Vec<String> = text
            .split('|')
            .map(|x| x.trim().to_string())
            .filter(|x| !x.is_empty())
            .collect();
        if !names.is_empty() {
            let cs = crate::harness_options::set_object_options(&self.work, id, &names)?;
            self.apply(cs);
        }
        Ok(())
    }

    /// The changes and the log, with the tasks of what is missing.
    pub fn finish(mut self) -> (Vec<Change>, Log) {
        let missing = std::mem::take(&mut self.missing);
        let note = note_missing(&self.work, self.document, missing);
        self.out.extend(note);
        (self.out, self.log)
    }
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

/// The section `name` (in lower case) of a bundle import's file (HPRJ-043).
pub fn section(text: &str, name: &str) -> String {
    sections(text).remove(name).unwrap_or_default()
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
    with: &With,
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
            length(&row, &s.mapping, "X", with.unit)?,
            length(&row, &s.mapping, "Y", with.unit)?,
            length(&row, &s.mapping, "Z", with.unit)?,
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
/// The same for an object made a rapid prototype when the library lacks its part.
const PROTOTYPE_MARK: &str = "prototype";

/// An object an import knows of.
#[derive(Debug, Clone, PartialEq)]
pub struct Named {
    pub name: String,
    pub part: String,
    /// A wire or cable, else a connectable object. Both may carry one name.
    pub path: bool,
    /// Resolved with a rapid prototype when the library lacks the part (HPRJ-044).
    pub prototype: bool,
}

impl Named {
    /// A connectable object, or a `path`, the document lacks.
    pub fn lacking(name: impl Into<String>, part: impl Into<String>, path: bool) -> Named {
        Named {
            name: name.into(),
            part: part.into(),
            path,
            prototype: false,
        }
    }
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
            let part = f.next().unwrap_or_default();
            let mark = f.next();
            Some(Named {
                name,
                part,
                path: mark.as_deref() == Some(PATH_MARK),
                prototype: mark.as_deref() == Some(PROTOTYPE_MARK),
            })
        })
        .collect()
}

fn set_names(document: ObjectId, names: &[Named]) -> Change {
    let t: Vec<String> = names
        .iter()
        .map(|n| {
            let mark = match n {
                _ if n.path => PATH_MARK,
                _ if n.prototype => PROTOTYPE_MARK,
                _ => "",
            };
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
            Some(e) => (e.part, e.prototype) = (p, s.rapid_prototypes),
            None => names.push(Named {
                prototype: s.rapid_prototypes,
                ..Named::lacking(n.clone(), p, false)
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
/// Rot Z. A row whose part neither the project nor the library has becomes an imported name
/// (a task), or a rapid prototype. Options: Delete all before import; Update existing ones
/// with Update changed objects (moved and turned in place, their wires following) and Delete
/// objects not in list.
pub fn import_positions(
    doc: &Document,
    document: ObjectId,
    text: &str,
    s: &Settings,
    with: &With,
) -> Result<(Vec<Change>, Log), String> {
    let mut run = Run::new(doc, document, s, with);
    let connectable = |o: &Object| {
        o.class == hd::PLACEMENT_CLASS && hd::item_type(o).is_some_and(|t| t.is_connectable())
    };
    if s.delete_all_before {
        let children = || run.work.children(document);
        let all: Vec<ObjectId> = children()
            .filter(|o| connectable(o))
            .map(|o| o.id)
            .collect();
        // Their wires and cables go too.
        let on = |p: &Object, side| matches!(hpa::end(p, side), End::Pin { placement, .. } if all.contains(&placement));
        let paths = children()
            .filter(|o| o.class == hd::PATH_CLASS)
            .filter(|p| on(p, hpa::EndSide::A) || on(p, hpa::EndSide::B))
            .map(|p| p.id);
        let gone: Vec<ObjectId> = all.iter().copied().chain(paths).collect();
        run.delete(&gone);
        run.log
            .push(format!("{} connectable objects deleted", all.len()));
    }
    let rows = s.table.rows(text);
    let numbers = rows.iter().map(|r| cell(r, &s.mapping, "Part number"));
    run.newest(numbers.map(String::from))?;
    let mut listed: Vec<String> = Vec::new();
    for row in &rows {
        let name = cell(row, &s.mapping, "ID").to_string();
        if name.is_empty() {
            continue;
        }
        listed.push(name.clone());
        let number_of = cell(row, &s.mapping, "Part number");
        let at = [
            length(row, &s.mapping, "X", with.unit)?,
            length(row, &s.mapping, "Y", with.unit)?,
            length(row, &s.mapping, "Z", with.unit)?,
        ];
        let r = [
            number(row, &s.mapping, "Rot X")?,
            number(row, &s.mapping, "Rot Y")?,
            number(row, &s.mapping, "Rot Z")?,
        ];
        let existing = run
            .work
            .children(document)
            .find(|o| {
                connectable(o)
                    && run.same(o.text(hd::NAME_KEY), &name)
                    && run.same(o.text(hd::PART_KEY), number_of)
            })
            .map(|o| o.id);
        let id = match existing {
            Some(id) if s.update_existing && s.update_changed => {
                run.log.push(format!("{name}: updated"));
                run.apply(transform_changes(id, at, r));
                id
            }
            Some(_) if s.update_existing => {
                run.log.push(format!("{name}: exists"));
                continue;
            }
            _ => {
                let Some(p) = run.part_or_prototype(number_of, &with.connectable)? else {
                    run.log.push(format!(
                        "{name}: part {number_of} not found, a task is added"
                    ));
                    run.missing.push(Named::lacking(name, number_of, false));
                    continue;
                };
                let at_point = crate::harness_navigator::At::Free(at);
                let (id, cs) = crate::harness_navigator::place(&run.work, document, &p, at_point)?;
                run.apply(cs);
                run.apply(vec![Change::set(
                    id,
                    hd::NAME_KEY,
                    Value::Text(name.clone()),
                )]);
                run.apply(transform_changes(id, at, r));
                run.log.push(format!("{name}: imported"));
                run.accessories(id, crate::parts::Part(&p).number())?;
                id
            }
        };
        run.options(id, cell(row, &s.mapping, "Option"))?;
    }
    if s.update_existing && s.delete_not_in_list {
        let unlisted = |o: &&Object| {
            connectable(o) && !listed.iter().any(|n| run.same(n, o.text(hd::NAME_KEY)))
        };
        let gone: Vec<ObjectId> = run
            .work
            .children(document)
            .filter(unlisted)
            .map(|o| o.id)
            .collect();
        for g in &gone {
            let line = format!("{}: deleted", run.name(*g));
            run.log.push(line);
        }
        run.delete(&gone);
    }
    Ok(run.finish())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::command::apply_raw;
    use crate::harness_library::{self as hl, ItemType};

    pub(crate) fn project() -> (Document, ObjectId) {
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

    pub(crate) fn map(fields: &[&str]) -> Mapping {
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
    fn quoted_cells_hold_separators_and_columns_and_rows_have_limits() {
        let t = Table {
            separators: vec![';', '\t'],
            columns: Some(3),
            rows: Some(2),
            ..Table::default()
        };
        let text = "a;b;c;d\n#x\n1;\"2;\"\"two\"\"\"\t3;4\n 5 ;6\n7;8;9\n";
        assert_eq!(t.rows(text), [vec!["1", "2;\"two\"", "3"], vec!["5", "6"]]);
    }

    #[test]
    fn three_bundles_sharing_a_point_import_and_meet_there() {
        let (mut doc, document) = project();
        let (cs, log) =
            import_bundles(&doc, document, BUNDLES, &bundle_settings(), &With::plain()).unwrap();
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
        let (cs, log) = import_bundles(&doc, document, &changed, &s, &With::plain()).unwrap();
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
        let (cs, log) = import_positions(&doc, document, text, &s, &With::plain()).unwrap();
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
            vec![Named::lacking("X9", "MISSING", false)]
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
        let (cs, _) = import_positions(
            &doc,
            document,
            &text.replace("X1;C;0;", "X1;C;40;"),
            &s,
            &With::plain(),
        )
        .unwrap();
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
}
