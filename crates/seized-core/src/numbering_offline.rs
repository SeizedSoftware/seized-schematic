//! Offline device numbering (T4.12, ADR-0050; spec NUM-033…037): renumbering the devices of
//! a range in one go, per identifier with a format, start value and increment, in
//! graphical order, through an editable preview.

use serde::{Deserialize, Serialize};

use crate::command::Change;
use crate::device_tag::{Completion, DeviceIdentifier};
use crate::function::{self, Function};
use crate::identifier::Block;
use crate::numbering::{Format, Parts, Scheme, Schemes};
use crate::object::{Document, Object, ObjectId};
use crate::page::{PageRef, PageStructure};
use crate::value::Value;

/// The project's named offline numbering formats (TOML: name → description and format).
pub const FORMATS_SETTING: &str = "project.numbering.offline.formats";
/// The numbering dialog's rows as last used (TOML: identifier → its row).
pub const ROWS_SETTING: &str = "project.numbering.offline.rows";
/// The format every project has: identifier and counter by rows (`K1`).
pub const DEFAULT_FORMAT: &str = "Default";

/// The offline formats of the project: its own, and the default unless it redefines it.
pub fn formats(s: &crate::settings::Settings) -> Schemes<Format> {
    let mut f: Schemes<Format> = crate::numbering::read_schemes(&s.text(FORMATS_SETTING));
    f.entry(DEFAULT_FORMAT.to_string()).or_insert(Scheme {
        description: "Identifier and counter".into(),
        value: Format::default(),
    });
    f
}

/// What offline numbering takes as its range (NUM-033).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Range<'a> {
    /// Every function of the project, placed or not.
    Project,
    /// The placed functions on these pages.
    Pages(&'a [ObjectId]),
    /// These functions: components selected in the editor, or a navigator's selection.
    Functions(&'a [ObjectId]),
}

/// The functions of `range`.
pub fn functions(doc: &Document, range: Range<'_>) -> Vec<ObjectId> {
    match range {
        Range::Project => doc.of_class(function::CLASS).map(|o| o.id).collect(),
        Range::Pages(pages) => pages
            .iter()
            .flat_map(|p| doc.children(*p))
            .filter(|o| o.class == function::CLASS)
            .map(|o| o.id)
            .collect(),
        Range::Functions(ids) => ids.to_vec(),
    }
}

/// A device of the range: its main function (or its first in the range) and all its
/// functions, placed or not.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Device {
    pub main: ObjectId,
    pub functions: Vec<ObjectId>,
}

/// How the devices of one identifier are numbered (NUM-035).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Row {
    #[serde(skip)]
    pub identifier: String,
    /// The fluid devices tagged after ISO 1219-2 with this media code: start value and
    /// increment number their items, circuit by circuit (FLU-020).
    #[serde(skip)]
    pub fluid: bool,
    /// The name of its offline format.
    pub format: String,
    /// Numbered at all.
    pub enabled: bool,
    /// Only the devices flagged "?" (NUM-022).
    pub only_marked: bool,
    pub start: u64,
    pub increment: u64,
    /// Every identifier starting with this one (K: K, KT, KA) shares its counter.
    pub group: bool,
}

impl Row {
    pub fn new(identifier: &str) -> Row {
        Row {
            identifier: identifier.to_string(),
            fluid: false,
            format: DEFAULT_FORMAT.to_string(),
            enabled: true,
            only_marked: false,
            start: 1,
            increment: 1,
            group: false,
        }
    }

    /// The row of the fluid devices of media code `identifier` (FLU-020).
    pub fn fluid(identifier: &str) -> Row {
        Row {
            fluid: true,
            ..Row::new(identifier)
        }
    }

    fn matches(&self, letters: &str, fluid: bool) -> bool {
        self.fluid == fluid
            && if self.group {
                letters.starts_with(&self.identifier)
            } else {
                letters == self.identifier
            }
    }

    /// Its key among the stored rows.
    fn key(&self) -> String {
        if self.fluid {
            format!("fluid:{}", self.identifier)
        } else {
            self.identifier.clone()
        }
    }
}

/// The rows the dialog offers for `devices` (NUM-035): one for each identifier, as last used
/// in the project, else new; with `iso_fluid`, the fluid devices tagged after ISO 1219-2 have
/// rows of their own, last (FLU-020).
pub fn rows(
    s: &crate::settings::Settings,
    doc: &Document,
    devices: &[Device],
    iso_fluid: bool,
) -> Vec<Row> {
    let stored: std::collections::BTreeMap<String, Row> =
        toml::from_str(&s.text(ROWS_SETTING)).unwrap_or_default();
    let ids: std::collections::BTreeSet<(bool, String)> = devices
        .iter()
        .filter_map(|d| doc.get(d.main))
        .map(|o| {
            let fluid = iso_fluid && iso_parts(o).is_some();
            (fluid, letters(o.text(Block::Device.key())))
        })
        .collect();
    ids.into_iter()
        .map(|(fluid, identifier)| {
            let new = Row {
                fluid,
                ..Row::new(&identifier)
            };
            match stored.get(&new.key()) {
                Some(r) => Row {
                    fluid,
                    identifier,
                    ..r.clone()
                },
                None => new,
            }
        })
        .collect()
}

/// The ISO 1219-2 parts of fluid device `o`'s identifier, flagged "?" or not.
fn iso_parts(o: &Object) -> Option<crate::fluid_tag::Parts> {
    crate::fluid_tag::is_fluid(o)
        .then(|| o.text(Block::Device.key()).trim_start_matches('?'))
        .and_then(crate::fluid_tag::Parts::parse)
}

/// `rows` merged into the stored ones, as text for [`ROWS_SETTING`].
pub fn rows_text(s: &crate::settings::Settings, rows: &[Row]) -> String {
    let mut stored: std::collections::BTreeMap<String, Row> =
        toml::from_str(&s.text(ROWS_SETTING)).unwrap_or_default();
    for r in rows {
        stored.insert(r.key(), r.clone());
    }
    toml::to_string(&stored).expect("rows serialise")
}

/// One device's new DT in the preview (NUM-037).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Proposal {
    pub device: Device,
    /// Its device identifier as stored ("?" flag included).
    pub old: String,
    /// Its new device identifier; editable in the preview.
    pub new: String,
    /// Why the new identifier is a problem, if it is.
    pub error: Option<String>,
}

fn letters(id: &str) -> String {
    DeviceIdentifier::parse(id.trim_start_matches('?')).letters
}

fn is_placed(doc: &Document, o: &Object) -> bool {
    o.parent
        .and_then(|p| doc.get(p))
        .is_some_and(|p| p.class == crate::props::class::PAGE)
}

/// The devices offline numbering takes from `range` (NUM-033, NUM-034): each device whose
/// main function is in the range, once, with all its functions (auxiliary ones elsewhere and
/// unplaced included); an auxiliary function alone brings nothing. Graphical and external
/// functions are no part of a device. Devices nested in a device box follow their superior
/// through its DT and are left out.
pub fn devices(doc: &Document, range: &[ObjectId], c: &Completion) -> Vec<Device> {
    let mut out: Vec<Device> = Vec::new();
    for id in range {
        let Some(o) = doc.get(*id) else { continue };
        if o.class != function::CLASS
            || !Function(o).is_logical()
            || o.text(Block::Device.key()).is_empty()
            || out.iter().any(|d| d.functions.contains(id))
        {
            continue;
        }
        let functions = function::device_of(doc, *id, c);
        let main = functions
            .iter()
            .copied()
            .find(|f| doc.get(*f).is_some_and(|x| Function(x).is_main()))
            .unwrap_or(*id);
        if !range.contains(&main) {
            continue;
        }
        let device = Device { main, functions };
        if let Some(at) = representative(doc, &device)
            && !crate::boxes::context(doc, at, c).prefix.is_empty()
        {
            continue;
        }
        out.push(device);
    }
    out
}

/// Where a device counts as placed (NUM-034): its main function, else its first placed
/// function (an unplaced terminal strip definition by its first terminal).
fn representative<'a>(doc: &'a Document, d: &Device) -> Option<&'a Object> {
    let main = doc.get(d.main)?;
    if is_placed(doc, main) {
        return Some(main);
    }
    d.functions
        .iter()
        .filter_map(|f| doc.get(*f))
        .filter(|o| is_placed(doc, o))
        .min_by_key(|o| position(o, &[], false))
}

/// The graphical order (NUM-036): pages in `order`, then by rows (top to bottom, left to
/// right) or by columns.
fn position(o: &Object, order: &[ObjectId], by_columns: bool) -> (usize, i64, i64) {
    let page = o
        .parent
        .and_then(|p| order.iter().position(|x| *x == p))
        .unwrap_or(0);
    let at = crate::component::insertion_point(o)
        .or_else(|| crate::boxes::anchor(o))
        .unwrap_or_default();
    // Thousandths of a millimetre: exact enough to order, and total.
    let (x, y) = ((at.x * 1000.0) as i64, (-at.y * 1000.0) as i64);
    if by_columns {
        (page, x, y)
    } else {
        (page, y, x)
    }
}

/// The page name, column and row where `o` lies.
fn place(doc: &Document, o: Option<&Object>) -> (String, String, String) {
    let Some(o) = o else {
        return Default::default();
    };
    let Some(page) = o.parent.and_then(|p| doc.get(p)) else {
        return Default::default();
    };
    let name = PageRef(page).name().to_string();
    match crate::component::insertion_point(o).or_else(|| crate::boxes::anchor(o)) {
        Some(at) => (
            name,
            crate::plot_frame::column_at(doc, page, at.x),
            crate::plot_frame::row_at(doc, page, at.y),
        ),
        None => (name, String::new(), String::new()),
    }
}

/// The structure of `o`: its blocks but the device identifier.
fn structure(o: &Object) -> Vec<String> {
    crate::device_tag::blocks_of(o)
        .into_iter()
        .filter(|(b, _)| *b != Block::Device)
        .map(|(_, v)| v)
        .collect()
}

/// The preview (NUM-035…037). Each device of a numbered row gets the next counter of its
/// row in graphical order (the start value, then by the increment), in the row's format,
/// with its own identifier letters (KT stays KT in a group of K) and, when the format keeps
/// it, its prefix. A page counter restarts on each page, a subcounter whenever the rest of
/// the value changes; with *keep counter* only the rest changes. A row matches the exact
/// identifier before the longest group. New identifiers that clash are errors.
///
/// With `iso_fluid` (FLU-020, ADR-0108), a fluid device tagged after ISO 1219-2 keeps its
/// media code and circuit; the start value and increment of its media code's fluid row number
/// the items of each circuit.
pub fn plan(
    doc: &Document,
    devices: &[Device],
    rows: &[Row],
    formats: &Schemes<Format>,
    st: &PageStructure,
    iso_fluid: bool,
) -> Vec<Proposal> {
    let order: Vec<ObjectId> = crate::page::pages(doc, st)
        .iter()
        .map(PageRef::id)
        .collect();
    let iso_of = |o: &Object| iso_parts(o).filter(|_| iso_fluid);
    let row_of = |o: &Object| -> Option<usize> {
        let l = letters(o.text(Block::Device.key()));
        let fluid = iso_of(o).is_some();
        rows.iter()
            .enumerate()
            .filter(|(_, r)| r.enabled && r.matches(&l, fluid))
            .max_by_key(|(_, r)| (r.identifier == l, r.identifier.len()))
            .map(|(k, _)| k)
    };
    let mut proposals = Vec::new();
    for (k, row) in rows.iter().enumerate() {
        let format = formats
            .get(&row.format)
            .map_or_else(Format::default, |s| s.value.clone());
        let counter = format.counter().cloned().unwrap_or_default();
        let mut mine: Vec<(&Device, &Object, Option<&Object>)> = devices
            .iter()
            .filter_map(|d| Some((d, doc.get(d.main)?, representative(doc, d))))
            .filter(|(_, o, _)| row_of(o) == Some(k))
            .filter(|(_, o, _)| !row.only_marked || o.text(Block::Device.key()).starts_with('?'))
            .collect();
        // Unplaced devices last, in the order they came.
        mine.sort_by_key(|(_, _, at)| {
            at.map_or((usize::MAX, 0, 0), |o| {
                position(o, &order, counter.by_columns)
            })
        });
        // Counters by scope: the row, its page, or the rest of the value.
        let mut counters: Vec<(String, u64)> = Vec::new();
        for (d, o, at) in mine {
            let old = o.text(Block::Device.key()).to_string();
            let id = DeviceIdentifier::parse(old.trim_start_matches('?'));
            let (page, column, line) = place(doc, at);
            let parts = Parts {
                identifier: &id.letters,
                page: &page,
                column: &column,
                row: &line,
            };
            let fixed = format.fixed(&parts);
            let iso = iso_of(o);
            let scope = if let Some(p) = &iso {
                format!("circuit:{}", p.circuit)
            } else if counter.subcounter {
                fixed.clone()
            } else if counter.per_page {
                format!("page:{page}")
            } else {
                String::new()
            };
            let next = match counters.iter_mut().find(|(s, _)| *s == scope) {
                Some((_, n)) => {
                    *n += row.increment.max(1);
                    *n
                }
                None => {
                    counters.push((scope, row.start));
                    row.start
                }
            };
            let fluid = iso.is_some();
            let mut new = match iso {
                Some(mut p) => {
                    p.item = next;
                    p.text()
                }
                _ if format.keep_counter && !id.counter.is_empty() => {
                    format!("{fixed}{}", id.counter)
                }
                _ => format.compose(&parts, next),
            };
            if !fluid && format.keep_prefix && !id.prefix.is_empty() {
                new = format!("{}{new}", id.prefix);
            }
            proposals.push(Proposal {
                device: d.clone(),
                old,
                new,
                error: None,
            });
        }
    }
    check(doc, &mut proposals);
    proposals
}

/// Marks the new identifiers that clash (NUM-037): with a function outside the numbering in
/// the same structure (external ones count), or with another proposal. Call again after
/// editing the preview.
pub fn check(doc: &Document, proposals: &mut [Proposal]) {
    let numbered: std::collections::HashSet<ObjectId> = proposals
        .iter()
        .flat_map(|p| p.device.functions.iter().copied())
        .collect();
    let others: std::collections::HashSet<(Vec<String>, &str)> = doc
        .of_class(function::CLASS)
        .filter(|o| !numbered.contains(&o.id))
        .map(|o| {
            (
                structure(o),
                o.text(Block::Device.key()).trim_start_matches('?'),
            )
        })
        .collect();
    let keys: Vec<(Vec<String>, String)> = proposals
        .iter()
        .map(|p| {
            let s = doc.get(p.device.main).map(structure).unwrap_or_default();
            (s, p.new.trim_start_matches('?').to_string())
        })
        .collect();
    for (k, p) in proposals.iter_mut().enumerate() {
        let (s, new) = &keys[k];
        p.error = if new.is_empty() {
            Some("The device identifier is empty".into())
        } else if others.contains(&(s.clone(), new.as_str())) {
            Some(format!("{new} exists already"))
        } else if keys.iter().filter(|x| *x == &keys[k]).count() > 1 {
            Some(format!("{new} is given twice"))
        } else {
            None
        };
    }
}

/// The changes the preview's proposals make: each function of a device with its own DT
/// takes the new identifier; adopting ones follow through the refresh.
pub fn changes(
    doc: &Document,
    proposals: &[Proposal],
    inh: &crate::boxes::Inheritance,
) -> Vec<Change> {
    let changes = proposals
        .iter()
        .filter(|p| p.new != p.old)
        .flat_map(|p| {
            p.device
                .functions
                .iter()
                .filter_map(|f| doc.get(*f))
                .filter(|o| !crate::adoption::adopts(doc, o, inh))
                .map(|o| Change::set(o.id, Block::Device.key(), Value::Text(p.new.clone())))
                .collect::<Vec<_>>()
        })
        .collect();
    crate::cable::carry_connections(doc, changes)
}

/// The pages the proposals' changes touch: those whose components refresh after numbering,
/// so devices nested in a renumbered box keep their displayed DTs (U1-K9 becomes U10-K9).
pub fn pages(doc: &Document, proposals: &[Proposal]) -> Vec<ObjectId> {
    let mut v: Vec<ObjectId> = proposals
        .iter()
        .flat_map(|p| p.device.functions.iter())
        .filter_map(|f| doc.get(*f))
        .filter(|o| is_placed(doc, o))
        .filter_map(|o| o.parent)
        .collect();
    v.sort();
    v.dedup();
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Session;
    use crate::numbering::{Counter, Element};
    use crate::props::{PropertyRegistry, class};
    use crate::settings::{Settings, SettingsRegistry};
    use seized_geom::{Shape, pt};

    /// A project with pages 1 and 2; functions are added with `add`.
    fn project() -> (Session, Vec<ObjectId>) {
        let root = Object::new(class::PROJECT);
        let root_id = root.id;
        let mut changes = vec![Change::Insert(root)];
        let mut ids = Vec::new();
        for n in ["1", "2"] {
            let mut page = Object::new(class::PAGE);
            page.parent = Some(root_id);
            page.props.insert_raw("page_name", 0, Value::Text(n.into()));
            ids.push(page.id);
            changes.push(Change::Insert(page));
        }
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        s.commit_system("setup", changes).unwrap();
        (s, ids)
    }

    fn function(
        s: &mut Session,
        parent: Option<ObjectId>,
        shape: Option<Shape>,
        props: &[(&str, Value)],
    ) -> ObjectId {
        let mut o = Object::new(function::CLASS);
        o.parent = parent;
        if let Some(shape) = shape {
            o.props
                .insert_raw(crate::graphics::GEOMETRY_KEY, 0, Value::Shape(shape));
        }
        for (k, v) in props {
            o.props.insert_raw(k, 0, v.clone());
        }
        let id = o.id;
        s.commit("add", vec![Change::Insert(o)]).unwrap();
        id
    }

    fn add(s: &mut Session, page: ObjectId, at: (f64, f64), fd: &str, dt: &str) -> ObjectId {
        function(
            s,
            Some(page),
            Some(Shape::Point { at: pt(at.0, at.1) }),
            &[
                (Block::FunctionDesignation.key(), Value::Text(fd.into())),
                (Block::Device.key(), Value::Text(dt.into())),
                (function::MAIN_KEY, Value::Bool(true)),
            ],
        )
    }

    fn news(p: &[Proposal]) -> Vec<String> {
        p.iter().map(|p| p.new.clone()).collect()
    }

    fn settings() -> Settings {
        Settings::new(SettingsRegistry::standard())
    }

    fn defaults() -> Schemes<Format> {
        formats(&settings())
    }

    #[test]
    fn group_shares_one_counter_across_identifiers() {
        // NUM-035 acceptance: coils K1, K1, KT1, KA1 with start 1 and increment 1; group on
        // gives K1, K2, KT3, KA4; off, only K: K1, K2.
        let (mut s, p) = project();
        let st = PageStructure::default();
        let ids = [
            add(&mut s, p[0], (50.0, 200.0), "A1", "K1"),
            add(&mut s, p[0], (90.0, 200.0), "A2", "K1"),
            add(&mut s, p[0], (130.0, 200.0), "A1", "KT1"),
            add(&mut s, p[0], (170.0, 200.0), "A1", "KA1"),
        ];
        let d = devices(&s.doc, &ids, &Completion::default());
        let offered: Vec<String> = rows(&settings(), &s.doc, &d, false)
            .into_iter()
            .map(|r| r.identifier)
            .collect();
        assert_eq!(offered, ["K", "KA", "KT"]);
        let mut row = Row::new("K");
        row.group = true;
        let f = defaults();
        assert_eq!(
            news(&plan(
                &s.doc,
                &d,
                std::slice::from_ref(&row),
                &f,
                &st,
                false
            )),
            ["K1", "K2", "KT3", "KA4"]
        );
        row.group = false;
        assert_eq!(
            news(&plan(&s.doc, &d, &[row], &f, &st, false)),
            ["K1", "K2"]
        );
    }

    #[test]
    fn page_counters_restart_and_increments_reserve_ranges() {
        // NUM-036 acceptance: identifier plus page counter by rows restarts at 1 on each
        // page; NUM-035: start 10 increment 10 gives K10, K20.
        let (mut s, p) = project();
        let st = PageStructure::default();
        let ids = [
            add(&mut s, p[0], (50.0, 100.0), "", "K7"),
            add(&mut s, p[0], (50.0, 200.0), "", "K3"),
            add(&mut s, p[1], (50.0, 200.0), "", "K9"),
        ];
        let d = devices(&s.doc, &ids, &Completion::default());
        let mut f = defaults();
        let mut row = Row::new("K");
        row.start = 10;
        row.increment = 10;
        let plain = plan(&s.doc, &d, std::slice::from_ref(&row), &f, &st, false);
        assert_eq!(news(&plain), ["K10", "K20", "K30"], "the upper one first");
        assert_eq!(plain[0].old, "K3");
        let mut paged = Format::default();
        paged.elements[1] = Element::Counter(Counter {
            per_page: true,
            ..Counter::default()
        });
        f.insert(
            "Page".into(),
            Scheme {
                description: String::new(),
                value: paged,
            },
        );
        row.format = "Page".into();
        row.start = 1;
        row.increment = 1;
        assert_eq!(
            news(&plan(&s.doc, &d, &[row], &f, &st, false)),
            ["K1", "K2", "K1"]
        );
    }

    #[test]
    fn subcounters_restart_with_the_rest_and_columns_order_by_columns() {
        // NUM-036: a subcounter restarts whenever the other parts change; by columns the
        // left one comes first.
        let (mut s, p) = project();
        let st = PageStructure::default();
        let ids = [
            add(&mut s, p[0], (150.0, 250.0), "", "K1"),
            add(&mut s, p[0], (50.0, 100.0), "", "K2"),
            add(&mut s, p[1], (50.0, 100.0), "", "K3"),
        ];
        let d = devices(&s.doc, &ids, &Completion::default());
        let mut f = defaults();
        let sub = Format {
            elements: vec![
                Element::Identifier,
                Element::Page(Default::default()),
                Element::Counter(Counter {
                    subcounter: true,
                    by_columns: true,
                    ..Counter::default()
                }),
            ],
            ..Format::default()
        };
        f.insert(
            "Sub".into(),
            Scheme {
                description: String::new(),
                value: sub,
            },
        );
        let row = Row {
            format: "Sub".into(),
            ..Row::new("K")
        };
        let p1 = plan(&s.doc, &d, &[row], &f, &st, false);
        assert_eq!(news(&p1), ["K11", "K12", "K21"]);
        assert_eq!(p1[0].old, "K2", "by columns the left one first");
    }

    #[test]
    fn auxiliary_functions_follow_their_main_and_alone_bring_nothing() {
        // NUM-033 acceptance: numbering one page leaves other pages' devices unchanged but
        // the auxiliary functions of numbered main functions.
        let (mut s, p) = project();
        let c = Completion::default();
        let st = PageStructure::default();
        let coil = add(&mut s, p[0], (50.0, 200.0), "", "K4");
        let contact = function(
            &mut s,
            Some(p[1]),
            Some(Shape::Point {
                at: pt(50.0, 200.0),
            }),
            &[(Block::Device.key(), Value::Text("K4".into()))],
        );
        let unplaced = function(
            &mut s,
            None,
            None,
            &[(Block::Device.key(), Value::Text("K4".into()))],
        );
        let other_coil = add(&mut s, p[1], (90.0, 200.0), "", "K8");
        let other_contact = function(
            &mut s,
            Some(p[0]),
            Some(Shape::Point {
                at: pt(90.0, 200.0),
            }),
            &[(Block::Device.key(), Value::Text("K8".into()))],
        );
        let range = functions(&s.doc, Range::Pages(&p[..1]));
        let d = devices(&s.doc, &range, &c);
        assert_eq!(d.len(), 1, "K8's contact alone brings nothing");
        let row = Row {
            start: 2,
            ..Row::new("K")
        };
        let plan = plan(&s.doc, &d, &[row], &defaults(), &st, false);
        let edit = crate::command::Edit {
            user: changes(&s.doc, &plan, &Default::default()),
            system: Vec::new(),
        };
        s.commit_edit("number", edit).unwrap();
        let dt = |id| s.doc.get(id).unwrap().text(Block::Device.key()).to_string();
        assert_eq!(
            [
                dt(coil),
                dt(contact),
                dt(unplaced),
                dt(other_coil),
                dt(other_contact)
            ],
            ["K2", "K2", "K2", "K8", "K8"]
        );
    }

    #[test]
    fn nested_devices_follow_their_box() {
        // NUM-034 acceptance: a coil K9 in box U1 is not numbered itself; renumbering the box
        // to U10 makes it U10-K9.
        let (mut s, p) = project();
        let c = Completion::default();
        let st = PageStructure::default();
        let u1 = function(
            &mut s,
            Some(p[0]),
            Some(Shape::Rectangle {
                corner: pt(50.0, 50.0),
                width: 100.0,
                height: 100.0,
                angle: 0.0,
            }),
            &[
                (
                    function::DEFINITION_KEY,
                    Value::Text(crate::boxes::DEVICE_BOX_KEY.into()),
                ),
                (Block::Device.key(), Value::Text("U1".into())),
            ],
        );
        let k9 = add(&mut s, p[0], (100.0, 100.0), "", "U1-K9");
        let range = functions(&s.doc, Range::Project);
        let d = devices(&s.doc, &range, &c);
        assert_eq!(d.len(), 1, "the coil follows its box");
        let row = Row {
            start: 10,
            increment: 10,
            ..Row::new("U")
        };
        let plan = plan(&s.doc, &d, &[row], &defaults(), &st, false);
        assert_eq!(news(&plan), ["U10"]);
        let mut before = crate::adoption::Snapshot::default();
        for page in pages(&s.doc, &plan) {
            before.extend(crate::adoption::snapshot(&s.doc, page, &c));
        }
        s.commit_edit_then(
            "number",
            crate::command::Edit {
                user: changes(&s.doc, &plan, &Default::default()),
                system: Vec::new(),
            },
            |doc| crate::adoption::refresh(doc, &before, &c),
        )
        .unwrap();
        assert_eq!(s.doc.get(u1).unwrap().text(Block::Device.key()), "U10");
        assert_eq!(s.doc.get(k9).unwrap().text(Block::Device.key()), "U10-K9");
    }

    #[test]
    fn clashes_are_errors_and_only_marked_devices_are_numbered() {
        // NUM-037: a new DT another device keeps is an error; NUM-035: only marked.
        let (mut s, p) = project();
        let c = Completion::default();
        let st = PageStructure::default();
        let k5 = add(&mut s, p[0], (50.0, 200.0), "", "K5");
        let flagged = add(&mut s, p[0], (90.0, 200.0), "", "?K2");
        add(&mut s, p[1], (50.0, 200.0), "", "K1");
        let d = devices(&s.doc, &[k5, flagged], &c);
        let f = defaults();
        let mut p1 = plan(&s.doc, &d, &[Row::new("K")], &f, &st, false);
        assert_eq!(p1[0].error.as_deref(), Some("K1 exists already"));
        // Editing the preview: "use original" restores the old DT; both K5 now clash.
        p1[0].new = p1[0].old.clone();
        p1[1].new = "K5".into();
        check(&s.doc, &mut p1);
        assert_eq!(p1[1].error.as_deref(), Some("K5 is given twice"));
        let marked = Row {
            only_marked: true,
            start: 7,
            ..Row::new("K")
        };
        let p2 = plan(&s.doc, &d, &[marked], &f, &st, false);
        assert_eq!(news(&p2), ["K7"]);
        s.commit("number", changes(&s.doc, &p2, &Default::default()))
            .unwrap();
        assert_eq!(s.doc.get(flagged).unwrap().text(Block::Device.key()), "K7");
        assert_eq!(s.doc.get(k5).unwrap().text(Block::Device.key()), "K5");
    }

    #[test]
    fn rows_are_remembered_per_identifier() {
        let (mut project, p) = project();
        let ids = [
            add(&mut project, p[0], (50.0, 200.0), "", "K1"),
            add(&mut project, p[0], (90.0, 200.0), "", "M1"),
        ];
        let d = devices(&project.doc, &ids, &Completion::default());
        let mut s = settings();
        let mut r = Row::new("K");
        r.start = 100;
        let text = rows_text(&s, &[r]);
        s.set(ROWS_SETTING, Value::Text(text)).unwrap();
        let back = rows(&s, &project.doc, &d, false);
        assert_eq!((back[0].start, back[1].start), (100, 1));
        assert_eq!(back[0].identifier, "K");
    }

    #[test]
    fn fluid_devices_number_their_items_circuit_by_circuit() {
        // FLU-020 acceptance: P1.1, P1.2, P1.3 with start 5 and increment 3 become P1.5,
        // P1.8, P1.11. Circuit 2 starts anew, and the signal lamp P1 has its own row.
        let (mut s, p) = project();
        let mut tagged = |x: f64, dt: &str, fluid: bool| {
            let id = add(&mut s, p[0], (x, 200.0), "", dt);
            if fluid {
                s.commit(
                    "t",
                    crate::trade::set(&[id], crate::trade::Trade::Pneumatics),
                )
                .unwrap();
            }
            id
        };
        let ids = [
            tagged(50.0, "P1.1", true),
            tagged(70.0, "P1.2", true),
            tagged(90.0, "P2.1", true),
            tagged(110.0, "P1.3", true),
            tagged(130.0, "P1", false),
        ];
        let d = devices(&s.doc, &ids, &Completion::default());
        let mut r = rows(&settings(), &s.doc, &d, true);
        let offered: Vec<(&str, bool)> =
            r.iter().map(|r| (r.identifier.as_str(), r.fluid)).collect();
        assert_eq!(offered, [("P", false), ("P", true)]);
        r[0].start = 40;
        (r[1].start, r[1].increment) = (5, 3);
        let proposed = plan(&s.doc, &d, &r, &defaults(), &PageStructure::default(), true);
        let new = |id: ObjectId| {
            proposed
                .iter()
                .find(|x| x.device.main == id)
                .unwrap()
                .new
                .clone()
        };
        assert_eq!(ids.map(new), ["P1.5", "P1.8", "P2.5", "P1.11", "P40"]);
        // Both rows are remembered beside each other.
        let mut kept = settings();
        let text = rows_text(&kept, &r);
        kept.set(ROWS_SETTING, Value::Text(text)).unwrap();
        assert_eq!(rows(&kept, &s.doc, &d, true), r);
    }
}
