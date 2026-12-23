//! The integration hub of harness projects (T10.10, ADR-0157; spec HWS-041, HWS-045,
//! HWS-047): the schematic's harness data as items keyed by full DT and connection ends,
//! their states against the open 3D document, the data filter, placing functions with their
//! library part or as rapid prototypes, and placing wires automatically once both ends are
//! placed.

use std::collections::BTreeSet;

use crate::command::Change;
use crate::harness_doc as hd;
use crate::harness_exchange::{FUNCTION_KEYS, File, FileConnection, FileEnd, FileFunction};
use crate::harness_library::{self as hl, ItemType};
use crate::harness_navigator::{self as hn, At};
use crate::harness_paths::{self as hpa, Draft, End, PathKind};
use crate::harness_pins as pn;
use crate::object::{Document, Object, ObjectId};
use crate::parts;
use crate::value::Value;

/// The hub's source on the harness project root: its path and kind (`project` or `file`).
pub const SOURCE_KEY: &str = "project.harness_hub_source";
pub const SOURCE_KIND_KEY: &str = "project.harness_hub_kind";
/// The data filter, one option per line (see [`Filter`]).
pub const FILTER_KEY: &str = "project.harness_hub_filter";
/// The item a placement or path was made from (ADR-0157).
pub const PLACEMENT_SOURCE_KEY: &str = "harness_placement.source_key";
pub const PATH_SOURCE_KEY: &str = "harness_path.source_key";
/// The end-point distance of automatically placed wires, mm (HWS-047).
pub const END_DISTANCE_KEY: &str = "harness_document.end_distance";
pub const DEFAULT_END_DISTANCE: f64 = 20.0;
/// Auto place connections (HWS-041's hub settings), on the document.
pub const AUTO_PLACE_KEY: &str = "harness_document.auto_place_connections";
/// A rapid prototype part (HWS-052): made in the project, not in a library.
pub const PROTOTYPE_KEY: &str = "part.harness_rapid_prototype";

/// The data filter (HWS-041, HWS-047).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Filter {
    /// Every harness and cable unit; else only `harnesses` and `units`.
    pub all: bool,
    pub harnesses: BTreeSet<String>,
    pub units: BTreeSet<String>,
    /// Include objects not assigned to a wire harness or cable unit.
    pub unassigned: bool,
    /// Include direct connections.
    pub direct: bool,
    /// Include existing objects not in project data (added objects).
    pub existing: bool,
    /// Use rapid prototype parts for parts without a library part.
    pub prototypes: bool,
}

impl Filter {
    pub fn to_text(&self) -> String {
        let mut out = Vec::new();
        for (on, w) in [
            (self.all, "all"),
            (self.unassigned, "unassigned"),
            (self.direct, "direct"),
            (self.existing, "existing"),
            (self.prototypes, "prototypes"),
        ] {
            if on {
                out.push(w.to_string());
            }
        }
        out.extend(self.harnesses.iter().map(|h| format!("harness:{h}")));
        out.extend(self.units.iter().map(|u| format!("unit:{u}")));
        out.join("\n")
    }

    pub fn from_text(t: &str) -> Filter {
        let mut f = Filter::default();
        for l in t.lines().map(str::trim) {
            match l {
                "all" => f.all = true,
                "unassigned" => f.unassigned = true,
                "direct" => f.direct = true,
                "existing" => f.existing = true,
                "prototypes" => f.prototypes = true,
                _ => {
                    if let Some(h) = l.strip_prefix("harness:") {
                        f.harnesses.insert(h.to_string());
                    } else if let Some(u) = l.strip_prefix("unit:") {
                        f.units.insert(u.to_string());
                    }
                }
            }
        }
        f
    }

    fn admits(&self, harness: &str, unit: &str) -> bool {
        if harness.is_empty() && unit.is_empty() {
            return self.unassigned;
        }
        self.all || self.harnesses.contains(harness) || self.units.contains(unit)
    }
}

/// What an item is.
#[derive(Debug, Clone, PartialEq)]
pub enum Kind {
    Function(FileFunction),
    Connection(FileConnection),
    /// An object of the document the source does not have.
    Object(ObjectId),
}

/// An item's state (HWS-042's list, those this task computes).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum State {
    Ready,
    Placed,
    PartMismatch,
    ConnectionMismatch,
    DeletedInSource,
    Added,
}

impl State {
    pub fn label(self) -> &'static str {
        match self {
            State::Ready => "Ready to place",
            State::Placed => "Placed",
            State::PartMismatch => "Part mismatch",
            State::ConnectionMismatch => "Connection mismatch",
            State::DeletedInSource => "Deleted in source project",
            State::Added => "Added object",
        }
    }
}

/// A hub item.
#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub key: String,
    pub label: String,
    pub harness: String,
    pub unit: String,
    pub kind: Kind,
    pub state: State,
    /// The document's object made from it, if any.
    pub object: Option<ObjectId>,
}

impl Item {
    /// The harness item type of a function's part (HWS-045: the library's classification
    /// mapping).
    pub fn item_type(&self) -> Option<ItemType> {
        match &self.kind {
            Kind::Function(f) => function_type(f),
            Kind::Connection(_) => Some(ItemType::Wire),
            Kind::Object(_) => None,
        }
    }
}

/// The item type a source function's part maps to (HWS-045).
pub fn function_type(f: &FileFunction) -> Option<ItemType> {
    let [g, p, s] = &f.classification;
    if g.is_empty() && p.is_empty() {
        // No part data (an older file): a connectable object, as "undefined" maps.
        return Some(ItemType::ConnectableObject);
    }
    hl::implied(g, p, s)
}

/// A connection's key: its two ends, in order (ADR-0157).
pub fn connection_key(a: &FileEnd, b: &FileEnd) -> String {
    let (x, y) = if (&a.dt, &a.point) <= (&b.dt, &b.point) {
        (a, b)
    } else {
        (b, a)
    };
    format!("{}:{}|{}:{}", x.dt, x.point, y.dt, y.point)
}

/// The placed part answering to source key `key`: by its hub key, else (HWS-046) a part
/// without one named with that full device tag.
fn placement_by_key<'a>(doc: &'a Document, document: ObjectId, key: &str) -> Option<&'a Object> {
    let placements = || {
        doc.children(document)
            .filter(|o| o.class == hd::PLACEMENT_CLASS)
    };
    placements()
        .find(|o| o.text(PLACEMENT_SOURCE_KEY) == key)
        .or_else(|| {
            placements()
                .find(|o| o.text(PLACEMENT_SOURCE_KEY).is_empty() && o.text(hd::NAME_KEY) == key)
        })
}

/// The pin of placement `p` designated `point` (in the project's parts copy).
pub fn pin_of<'a>(doc: &'a Document, p: &Object, point: &str) -> Option<&'a Object> {
    let part = crate::part_reference::stored(doc, p.text(hd::PART_KEY), p.text(hd::VARIANT_KEY))?;
    pn::pins(doc, part.id)
        .into_iter()
        .find(|pin| pin.text(pn::DESIGNATION_KEY) == point)
}

fn end_matches(doc: &Document, e: End, want: &FileEnd) -> bool {
    let End::Pin { placement, pin } = e else {
        return false;
    };
    let (Some(p), Some(pin)) = (doc.get(placement), doc.get(pin)) else {
        return false;
    };
    p.text(PLACEMENT_SOURCE_KEY) == want.dt && pin.text(pn::DESIGNATION_KEY) == want.point
}

/// The hub's items for `file` filtered by `f`, with their states against 3D document
/// `document` of project `doc` (HWS-041, HWS-043).
pub fn items(file: &File, f: &Filter, doc: &Document, document: ObjectId) -> Vec<Item> {
    let mut out = Vec::new();
    let mut keys = BTreeSet::new();
    for func in file.functions.iter().filter(|x| !x.delete) {
        if !f.admits(&func.wire_harness_name, &func.cable_unit_name) {
            continue;
        }
        keys.insert(func.dt.clone());
        let placed = placement_by_key(doc, document, &func.dt);
        let state = match placed {
            None => State::Ready,
            Some(p)
                if doc
                    .get(p.id)
                    .and_then(|p| {
                        crate::part_reference::stored(
                            doc,
                            p.text(hd::PART_KEY),
                            p.text(hd::VARIANT_KEY),
                        )
                    })
                    .is_some_and(|part| {
                        part.get(PROTOTYPE_KEY).and_then(Value::as_bool) != Some(true)
                            && !func.part.is_empty()
                            && parts::Part(part).number() != func.part
                    }) =>
            {
                State::PartMismatch
            }
            Some(_) => State::Placed,
        };
        out.push(Item {
            key: func.dt.clone(),
            label: func.dt.clone(),
            harness: func.wire_harness_name.clone(),
            unit: func.cable_unit_name.clone(),
            kind: Kind::Function(func.clone()),
            state,
            object: placed.map(|p| p.id),
        });
    }
    for k in file.connections.iter().filter(|x| !x.delete) {
        let direct = k.wire_harness_name.is_empty() && k.cable_unit_name.is_empty();
        if direct && !(f.unassigned && f.direct)
            || !direct && !f.admits(&k.wire_harness_name, &k.cable_unit_name)
        {
            continue;
        }
        let key = connection_key(&k.source, &k.target);
        keys.insert(key.clone());
        let path = doc
            .children(document)
            .find(|o| o.class == hd::PATH_CLASS && o.text(PATH_SOURCE_KEY) == key);
        let state = match path {
            None => State::Ready,
            Some(w) => {
                let (a, b) = (hpa::end(w, hpa::EndSide::A), hpa::end(w, hpa::EndSide::B));
                let same = end_matches(doc, a, &k.source) && end_matches(doc, b, &k.target)
                    || end_matches(doc, a, &k.target) && end_matches(doc, b, &k.source);
                if same {
                    State::Placed
                } else {
                    State::ConnectionMismatch
                }
            }
        };
        out.push(Item {
            label: format!(
                "{}:{} - {}:{}",
                k.source.dt, k.source.point, k.target.dt, k.target.point
            ),
            key,
            harness: k.wire_harness_name.clone(),
            unit: k.cable_unit_name.clone(),
            kind: Kind::Connection(k.clone()),
            state,
            object: path.map(|p| p.id),
        });
    }
    // The document's objects: from a key the source no longer has, or (with Include existing
    // objects) made in the harness module.
    for o in doc
        .children(document)
        .filter(|o| o.class == hd::PLACEMENT_CLASS || o.class == hd::PATH_CLASS)
    {
        let key = o.text(PLACEMENT_SOURCE_KEY).to_string() + o.text(PATH_SOURCE_KEY);
        let state = if key.is_empty() {
            if !f.existing {
                continue;
            }
            State::Added
        } else if keys.contains(&key) {
            continue;
        } else {
            State::DeletedInSource
        };
        out.push(Item {
            key,
            label: o.text(hd::NAME_KEY).to_string(),
            harness: String::new(),
            unit: String::new(),
            kind: Kind::Object(o.id),
            state,
            object: Some(o.id),
        });
    }
    out
}

/// The harnesses and cable units the source names, for the data filter (HWS-047).
pub fn groups(file: &File) -> (Vec<String>, Vec<String>) {
    let mut h = BTreeSet::new();
    let mut u = BTreeSet::new();
    let names = file
        .functions
        .iter()
        .map(|f| (&f.wire_harness_name, &f.cable_unit_name))
        .chain(
            file.connections
                .iter()
                .map(|k| (&k.wire_harness_name, &k.cable_unit_name)),
        );
    for (a, b) in names {
        if !a.is_empty() {
            h.insert(a.clone());
        }
        if !b.is_empty() {
            u.insert(b.clone());
        }
    }
    (h.into_iter().collect(), u.into_iter().collect())
}

/// The number of a rapid prototype for full DT `dt`.
pub fn prototype_number(dt: &str) -> String {
    format!("RP-{dt}")
}

/// The changes making a rapid prototype of source function `f` in the project's parts copy
/// (HWS-047, HWS-052): its mapped item type, one pin per connection point the source names.
pub fn prototype(doc: &Document, f: &FileFunction, t: ItemType) -> Result<Vec<Change>, String> {
    let number = prototype_number(&f.dt);
    if crate::part_reference::stored(doc, &number, "").is_some() {
        return Ok(Vec::new());
    }
    let (pid, mut out) = crate::harness_prototypes::new_part(doc, &number, t)?;
    for point in &f.points {
        let mut pin = Object::new(pn::PIN_CLASS);
        pin.parent = Some(pid);
        pin.props
            .insert_raw(pn::DESIGNATION_KEY, 0, Value::Text(point.clone()));
        out.push(Change::Insert(pin));
    }
    Ok(out)
}

/// Places source function `f` in `document` at `at` (HWS-047), as library part `part` (the
/// library's object, already copied into the project by the caller) or, without one, as the
/// rapid prototype `prototype` made. The placement takes the full DT as its name and the
/// source key.
pub fn place_function(
    doc: &Document,
    document: ObjectId,
    f: &FileFunction,
    part: &Object,
    at: At,
) -> Result<(ObjectId, Vec<Change>), String> {
    let (id, mut out) = hn::place(doc, document, part, at)?;
    out.push(Change::set(id, hd::NAME_KEY, Value::Text(f.dt.clone())));
    out.push(Change::set(
        id,
        PLACEMENT_SOURCE_KEY,
        Value::Text(f.dt.clone()),
    ));
    // HDOC-052: the reports name the function text the electrical project gave it.
    if let Some(t) = f.properties.get(FUNCTION_KEYS[0]).filter(|t| !t.is_empty()) {
        out.push(Change::set(
            id,
            crate::harness_report_cells::FUNCTION_TEXT_KEY,
            Value::Text(t.clone()),
        ));
    }
    // Harnesses from the hub (T10.11): the placement joins its source harness, made when
    // the document lacks it; no propagation, as the source says what belongs.
    if !f.wire_harness_name.is_empty() {
        let (h, made) = crate::harness_groups::ensure(doc, document, &f.wire_harness_name);
        out.extend(made);
        out.push(Change::set(
            id,
            crate::harness_groups::MEMBER_KEY,
            Value::Text(h.0.to_string()),
        ));
    }
    // HPRJ-091: and its source cable unit, made when missing.
    if !f.cable_unit_name.is_empty() {
        let mut work = doc.clone();
        crate::command::apply_raw(&mut work, out.clone());
        let (u, made) = crate::harness_cable_units::ensure(&work, document, &f.cable_unit_name);
        crate::command::apply_raw(&mut work, made.clone());
        out.extend(made);
        out.push(crate::harness_cable_units::add(&work, document, u, &[id])?);
    }
    Ok((id, out))
}

fn distance(doc: &Document, document: ObjectId) -> f64 {
    doc.get(document)
        .and_then(|d| d.get(END_DISTANCE_KEY))
        .and_then(Value::as_dec)
        .unwrap_or(DEFAULT_END_DISTANCE)
}

/// Auto place connections (HWS-047): for each ready connection of `items` whose two end
/// functions are placed and have the pins, a wire between them with a control point at the
/// end-point distance from each pin, towards the other end. Connections of cable units are
/// left to be placed by hand.
pub fn auto_place(doc: &Document, document: ObjectId, items: &[Item]) -> Vec<Change> {
    let d = distance(doc, document);
    let mut out = Vec::new();
    let mut names: Vec<String> = Vec::new();
    for it in items.iter().filter(|i| i.state == State::Ready) {
        let Kind::Connection(k) = &it.kind else {
            continue;
        };
        if !k.cable_unit_name.is_empty() {
            continue;
        }
        let end = |e: &FileEnd| -> Option<End> {
            let p = placement_by_key(doc, document, &e.dt)?;
            let pin = pin_of(doc, p, &e.point)?;
            Some(End::Pin {
                placement: p.id,
                pin: pin.id,
            })
        };
        let (Some(a), Some(b)) = (end(&k.source), end(&k.target)) else {
            continue;
        };
        let (Some(pa), Some(pb)) = (hpa::end_position(doc, a), hpa::end_position(doc, b)) else {
            continue;
        };
        let v = [pb[0] - pa[0], pb[1] - pa[1], pb[2] - pa[2]];
        let len = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
        let mut draft = Draft::new(PathKind::Wire, Default::default());
        draft.start = Some(a);
        if len > 2.0 * d {
            let u = v.map(|x| x / len);
            draft.points = vec![
                [pa[0] + u[0] * d, pa[1] + u[1] * d, pa[2] + u[2] * d],
                [pb[0] - u[0] * d, pb[1] - u[1] * d, pb[2] - u[2] * d],
            ];
        }
        let Ok((id, mut cs)) = hpa::finish(doc, document, &draft, b, None) else {
            continue;
        };
        // Wires made in one pass need names of their own: finish numbers from the document.
        let name = (1..)
            .map(|n| format!("W{n}"))
            .find(|c| {
                !names.contains(c)
                    && !doc
                        .children(document)
                        .any(|o| o.class == hd::PATH_CLASS && o.text(hd::NAME_KEY) == c)
            })
            .expect("a free name");
        names.push(name.clone());
        cs.push(Change::set(id, hd::NAME_KEY, Value::Text(name)));
        cs.push(Change::set(
            id,
            PATH_SOURCE_KEY,
            Value::Text(it.key.clone()),
        ));
        // Harnesses from the hub (T10.11): the wire joins its source harness when the
        // document has it.
        if let Some(h) = crate::harness_groups::harnesses(doc, document)
            .into_iter()
            .find(|h| {
                !k.wire_harness_name.is_empty() && h.text(hd::NAME_KEY) == k.wire_harness_name
            })
        {
            cs.push(Change::set(
                id,
                crate::harness_groups::MEMBER_KEY,
                Value::Text(h.id.0.to_string()),
            ));
        }
        out.extend(cs);
    }
    out
}

/// Whether auto place is on for `document` (on unless switched off).
pub fn auto_place_on(doc: &Document, document: ObjectId) -> bool {
    doc.get(document)
        .and_then(|d| d.get(AUTO_PLACE_KEY))
        .and_then(Value::as_bool)
        != Some(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::apply_raw;

    fn func(dt: &str, harness: &str, cls: [&str; 3], points: &[&str]) -> FileFunction {
        FileFunction {
            dt: dt.into(),
            wire_harness_name: harness.into(),
            classification: cls.map(String::from),
            points: points.iter().map(|p| p.to_string()).collect(),
            ..FileFunction::default()
        }
    }

    fn conn(a: (&str, &str), b: (&str, &str), harness: &str) -> FileConnection {
        FileConnection {
            source: FileEnd {
                dt: a.0.into(),
                point: a.1.into(),
            },
            target: FileEnd {
                dt: b.0.into(),
                point: b.1.into(),
            },
            wire_harness_name: harness.into(),
            ..FileConnection::default()
        }
    }

    const PLUG: [&str; 3] = ["electrical_engineering", "plugs", "general"];

    /// H1: two plugs and three connections; a circuit breaker and a cable clamp; a direct
    /// connection outside any harness.
    fn source() -> File {
        File {
            source: "Machine".into(),
            functions: vec![
                func("=A+B-X1", "H1", PLUG, &["1", "2", "3"]),
                func("=A+B-X2", "H1", PLUG, &["1", "2", "3"]),
                func(
                    "=A+B-Q1",
                    "H1",
                    [
                        "electrical_engineering",
                        "protection_devices",
                        "circuit_breaker",
                    ],
                    &["1", "2"],
                ),
                func(
                    "=A+B-CL1",
                    "H1",
                    ["mechanics", "routing_accessories", "cable_tubing_clamp"],
                    &[],
                ),
            ],
            connections: vec![
                conn(("=A+B-X1", "1"), ("=A+B-X2", "1"), "H1"),
                conn(("=A+B-X1", "2"), ("=A+B-X2", "2"), "H1"),
                conn(("=A+B-X1", "3"), ("=A+B-X2", "3"), "H1"),
                conn(("=A+B-Q1", "1"), ("=A+B-X1", "1"), ""),
            ],
        }
    }

    fn project() -> (Document, ObjectId) {
        let mut doc = Document::new();
        doc.insert(Object::new(crate::props::class::PROJECT));
        let d = Object::new(crate::harness_project::DOCUMENT_CLASS);
        let id = d.id;
        doc.insert(d);
        (doc, id)
    }

    fn place(doc: &mut Document, document: ObjectId, f: &FileFunction, at: [f64; 3]) -> ObjectId {
        let t = function_type(f).unwrap();
        let cs = prototype(doc, f, t).unwrap();
        apply_raw(doc, cs);
        let part = crate::part_reference::stored(doc, &prototype_number(&f.dt), "")
            .unwrap()
            .clone();
        let (id, cs) = place_function(doc, document, f, &part, At::Free(at)).unwrap();
        apply_raw(doc, cs);
        id
    }

    #[test]
    fn the_filter_and_the_mapping() {
        let file = source();
        assert_eq!(groups(&file).0, vec!["H1".to_string()]);
        let (doc, document) = project();
        let f = Filter {
            all: true,
            ..Filter::default()
        };
        let it = items(&file, &f, &doc, document);
        // Four functions and H1's three connections; the direct one needs both options.
        assert_eq!(it.len(), 7);
        assert!(it.iter().all(|i| i.state == State::Ready));
        let direct = Filter {
            unassigned: true,
            direct: true,
            ..f.clone()
        };
        assert_eq!(items(&file, &direct, &doc, document).len(), 8);
        assert_eq!(Filter::from_text(&direct.to_text()), direct);
        let named = Filter {
            harnesses: ["H2".to_string()].into(),
            ..Filter::default()
        };
        assert!(items(&file, &named, &doc, document).is_empty());
        // T10.10 AC: a circuit breaker and a cable clamp map to a protection device and a
        // leading part.
        let t = |dt: &str| it.iter().find(|i| i.key == dt).and_then(Item::item_type);
        assert_eq!(t("=A+B-Q1"), Some(ItemType::ProtectionDevice));
        assert_eq!(t("=A+B-CL1"), Some(ItemType::LeadingPart));
        assert_eq!(t("=A+B-X1"), Some(ItemType::Connector));
    }

    #[test]
    fn a_function_of_a_source_cable_unit_joins_that_unit() {
        // HPRJ-091: units come from the hub.
        let mut file = source();
        file.functions[0].cable_unit_name = "U1".into();
        file.functions[1].cable_unit_name = "U1".into();
        let (mut doc, document) = project();
        let a = place(&mut doc, document, &file.functions[0], [0.0; 3]);
        let b = place(&mut doc, document, &file.functions[1], [200.0, 0.0, 0.0]);
        let units = crate::harness_cable_units::units(&doc, document);
        assert_eq!(units.len(), 1);
        assert_eq!(units[0].text(hd::NAME_KEY), "U1");
        for x in [a, b] {
            assert_eq!(
                crate::harness_cable_units::unit_of(&doc, document, x),
                Some(units[0].id)
            );
        }
    }

    #[test]
    fn placing_both_plugs_places_three_wires_at_the_distance() {
        let file = source();
        let (mut doc, document) = project();
        let f = Filter {
            all: true,
            ..Filter::default()
        };
        let x1 = place(&mut doc, document, &file.functions[0], [0.0; 3]);
        let it = items(&file, &f, &doc, document);
        assert_eq!(
            it.iter().find(|i| i.key == "=A+B-X1").unwrap().state,
            State::Placed
        );
        // One end placed: nothing to wire yet.
        assert!(auto_place(&doc, document, &it).is_empty());
        place(&mut doc, document, &file.functions[1], [200.0, 0.0, 0.0]);
        let it = items(&file, &f, &doc, document);
        let cs = auto_place(&doc, document, &it);
        apply_raw(&mut doc, cs);
        let it = items(&file, &f, &doc, document);
        let wires: Vec<&Item> = it
            .iter()
            .filter(|i| matches!(i.kind, Kind::Connection(_)))
            .collect();
        assert_eq!(wires.len(), 3);
        assert!(wires.iter().all(|w| w.state == State::Placed));
        // T10.10 AC: the first control point sits the end-point distance from the pin.
        let w = doc.get(wires[0].object.unwrap()).unwrap();
        let pts = hpa::points(&doc, w);
        assert!(((pts[1].at - pts[0].at).length() - DEFAULT_END_DISTANCE).abs() < 1e-9);
        let names: BTreeSet<&str> = doc
            .children(document)
            .filter(|o| o.class == hd::PATH_CLASS)
            .map(|o| o.text(hd::NAME_KEY))
            .collect();
        assert_eq!(names.len(), 3);
        // T10.11: the hub's harness H1 exists and holds the plugs and the wires.
        let h1 = crate::harness_groups::harnesses(&doc, document)[0];
        assert_eq!(h1.text(hd::NAME_KEY), "H1");
        assert_eq!(
            crate::harness_groups::members(&doc, document, h1.id).len(),
            5
        );
        // A change in the source shows: a connection gone is deleted in source; the
        // placement keeps its DT as its name.
        let mut changed = file.clone();
        changed.connections.remove(0);
        let it = items(&changed, &f, &doc, document);
        assert_eq!(
            it.iter()
                .filter(|i| i.state == State::DeletedInSource)
                .count(),
            1
        );
        assert_eq!(doc.get(x1).unwrap().text(hd::NAME_KEY), "=A+B-X1");
    }

    #[test]
    fn existing_objects_show_as_added() {
        // T10.10 AC: Include existing objects shows an added connector.
        let file = source();
        let (mut doc, document) = project();
        let (_, c) = hd::new_placement(document, "C", "", ItemType::Connector, "X9", [0.0; 3]);
        apply_raw(&mut doc, vec![c]);
        let f = Filter {
            all: true,
            ..Filter::default()
        };
        assert!(
            !items(&file, &f, &doc, document)
                .iter()
                .any(|i| i.state == State::Added)
        );
        let f = Filter {
            existing: true,
            ..f
        };
        let it = items(&file, &f, &doc, document);
        let added: Vec<&Item> = it.iter().filter(|i| i.state == State::Added).collect();
        assert_eq!(added.len(), 1);
        assert_eq!(added[0].label, "X9");
    }
}
