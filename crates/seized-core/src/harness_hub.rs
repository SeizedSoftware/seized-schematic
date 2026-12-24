//! The integration hub of harness projects (ADR-0157; spec HWS-041, HWS-043,
//! HWS-045 to HWS-048): what the electrical project says of its harnesses, as items under one
//! another, with their states against the open 3D document, and the data filter. Placing them
//! is in [`crate::harness_hub_place`].

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use crate::harness_accessories as ac;
use crate::harness_attached as at;
use crate::harness_boxes as bx;
use crate::harness_cable_place as hcp;
use crate::harness_cable_units as cu;
use crate::harness_doc as hd;
use crate::harness_exchange::{CONNECTION_KEYS, File, FileConnection, FileEnd, FileFunction};
use crate::harness_exchange_parts::{FileGroup, FilePart, Role};
use crate::harness_groups as hg;
use crate::harness_hub_placed::Placed;
use crate::harness_library::{self as hl, ItemType};
use crate::harness_panel_layout::{self as pl, SourceSpace};
use crate::harness_paths::{self as hpa, End, EndSide};
use crate::harness_pins as pn;
use crate::harness_protection as pt;
use crate::object::{Document, Object, ObjectId};
use crate::value::Value;

/// The hub's source on the harness project root: its path and kind (`project` or `file`).
pub const SOURCE_KEY: &str = "project.harness_hub_source";
pub const SOURCE_KIND_KEY: &str = "project.harness_hub_kind";
/// The data filter, one option per line (see [`Filter`]).
pub const FILTER_KEY: &str = "project.harness_hub_filter";
/// The item a placement or path was made from (ADR-0157), and an attached part, accessory or
/// surface protection (HWS-048).
pub const PLACEMENT_SOURCE_KEY: &str = "harness_placement.source_key";
pub const PATH_SOURCE_KEY: &str = "harness_path.source_key";
pub const ATTACHED_SOURCE_KEY: &str = "harness_attached.source_key";
pub const ACCESSORY_SOURCE_KEY: &str = "harness_accessory.source_key";
pub const PROTECTION_SOURCE_KEY: &str = "harness_protection.source_key";
/// The end-point distance of automatically placed wires, mm (HWS-047).
pub const END_DISTANCE_KEY: &str = "harness_document.end_distance";
pub const DEFAULT_END_DISTANCE: f64 = 20.0;
/// Auto place connections (HWS-041's hub settings), on the document.
pub const AUTO_PLACE_KEY: &str = "harness_document.auto_place_connections";
/// A rapid prototype part (HWS-052): made in the project, not in a library.
pub const PROTOTYPE_KEY: &str = "part.harness_rapid_prototype";

/// Where an object of `class` keeps the item it was made from.
pub fn source_key_of(class: &str) -> Option<&'static str> {
    Some(match class {
        hd::PLACEMENT_CLASS => PLACEMENT_SOURCE_KEY,
        hd::PATH_CLASS => PATH_SOURCE_KEY,
        at::CLASS => ATTACHED_SOURCE_KEY,
        ac::CLASS => ACCESSORY_SOURCE_KEY,
        pt::CLASS => PROTECTION_SOURCE_KEY,
        bx::CLASS => bx::SOURCE_KEY,
        _ => return None,
    })
}

/// The item object `o` was made from; empty for what was made in the harness.
pub fn source_key(o: &Object) -> &str {
    source_key_of(&o.class).map_or("", |k| o.text(k))
}

/// The key of the item that stands for object `o`: the source's, else one of its own.
pub fn item_key(o: &Object) -> String {
    match source_key(o) {
        "" => format!("object:{}", o.id),
        k => k.to_string(),
    }
}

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
    /// Include single-line devices.
    pub single_line: bool,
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
            (self.single_line, "single_line"),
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
                "single_line" => f.single_line = true,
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

/// What the electrical project says: its data, one entry per device, and its layout spaces
/// when it is a project rather than a file (HWS-051).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Source {
    pub functions: Vec<Function>,
    pub connections: Vec<FileConnection>,
    pub groups: Vec<FileGroup>,
    pub layout: Vec<SourceSpace>,
}

/// A device, or one terminal of a strip.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Function {
    pub file: FileFunction,
    /// The parts on its pins, by the pins' designations (HWS-048).
    pub pins: BTreeMap<String, Vec<FilePart>>,
    /// The DT of the strip a terminal is in.
    pub strip: Option<String>,
}

impl Function {
    /// Its key: the DT, for a terminal with its designation.
    pub fn key(&self) -> String {
        if self.strip.is_some() {
            self.file.name()
        } else {
            self.file.dt.clone()
        }
    }

    /// The device position the source gives a terminal.
    pub fn position(&self) -> &str {
        self.file
            .properties
            .get(crate::terminal::POSITION_KEY)
            .map_or("", String::as_str)
    }
}

fn role_of(definition: &str) -> Option<crate::function_definitions::ReportRole> {
    crate::function_definitions::library()
        .get(definition)
        .map(|d| d.report)
}

impl Source {
    /// The devices of `file`: its functions of one DT are one, the pins of a plug among them;
    /// each terminal of a strip is one of its own (HWS-046).
    pub fn new(file: File, layout: Vec<SourceSpace>) -> Source {
        use crate::function_definitions::ReportRole;
        let mut functions: Vec<Function> = Vec::new();
        for f in file.functions {
            let role = role_of(&f.definition);
            let terminal = role == Some(ReportRole::Terminal) && !f.terminal.is_empty();
            let key = if terminal { f.name() } else { f.dt.clone() };
            let same = functions
                .iter_mut()
                .find(|x| x.key() == key && x.strip.is_some() == terminal);
            let pin = !terminal && !f.terminal.is_empty();
            match same {
                None => {
                    let strip = terminal.then(|| f.dt.clone());
                    let mut x = Function {
                        strip,
                        ..Function::default()
                    };
                    if pin {
                        x.file = FileFunction {
                            points: vec![f.terminal.clone()],
                            terminal: String::new(),
                            accessories: Vec::new(),
                            part: String::new(),
                            variant: String::new(),
                            classification: Default::default(),
                            ..f.clone()
                        };
                        x.pins.insert(f.terminal.clone(), pin_parts(&f));
                    } else {
                        x.file = f;
                    }
                    functions.push(x);
                }
                Some(x) if pin => {
                    x.file.points.push(f.terminal.clone());
                    x.pins
                        .entry(f.terminal.clone())
                        .or_default()
                        .extend(pin_parts(&f));
                    take_groups(&mut x.file, &f);
                    x.file.single_line &= f.single_line;
                }
                // The contacts of a contactor, or the levels of a terminal: the one with the
                // part leads.
                Some(x) => {
                    let mut f = f;
                    if x.file.part.is_empty() && !f.part.is_empty() {
                        std::mem::swap(&mut x.file, &mut f);
                    }
                    x.file.points.extend(f.points.iter().cloned());
                    x.file.accessories.extend(f.accessories.iter().cloned());
                    take_groups(&mut x.file, &f);
                    // A device drawn elsewhere as well is not a single-line device.
                    x.file.single_line &= f.single_line;
                }
            }
        }
        for f in &mut functions {
            let mut seen = BTreeSet::new();
            f.file
                .points
                .retain(|p| !p.is_empty() && seen.insert(p.clone()));
        }
        Source {
            functions,
            connections: file.connections,
            groups: file.groups,
            layout,
        }
    }

    pub fn function(&self, key: &str) -> Option<&Function> {
        self.functions.iter().find(|f| f.key() == key)
    }

    /// The names of the harnesses and cable units (HWS-047's data filter).
    pub fn group_names(&self) -> (Vec<String>, Vec<String>) {
        let mut h = BTreeSet::new();
        let mut u = BTreeSet::new();
        let names = self
            .functions
            .iter()
            .map(|f| (&f.file.wire_harness_name, &f.file.cable_unit_name))
            .chain(
                self.connections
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
        for g in &self.groups {
            if g.cable_unit { &mut u } else { &mut h }.insert(g.name.clone());
        }
        (h.into_iter().collect(), u.into_iter().collect())
    }
}

/// The parts on a pin: its main part, if it has one, is on it as well.
fn pin_parts(f: &FileFunction) -> Vec<FilePart> {
    let own = (!f.part.is_empty()).then(|| FilePart {
        classification: f.classification.clone(),
        ..FilePart::new(&f.part, &f.variant, Role::Accessory)
    });
    own.into_iter()
        .chain(f.accessories.iter().cloned())
        .collect()
}

/// `f` takes from `other` of its device the harness, cable unit and text it lacks.
fn take_groups(f: &mut FileFunction, other: &FileFunction) {
    for (a, b) in [
        (&mut f.wire_harness_name, &other.wire_harness_name),
        (&mut f.cable_unit_name, &other.cable_unit_name),
        (&mut f.text, &other.text),
    ] {
        if a.is_empty() {
            a.clone_from(b);
        }
    }
    f.delete &= other.delete;
}

/// Where an accessory is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum On {
    /// On the object itself.
    Object,
    /// On its pin of this designation.
    Pin(String),
    /// On the source or target end of a wire.
    End(Role),
    /// Of a wire harness or cable unit.
    Group { cable_unit: bool },
}

/// A part that belongs to another item (HWS-048).
#[derive(Debug, Clone, PartialEq)]
pub struct Accessory {
    pub part: FilePart,
    /// The key of the item, or the name of the harness or cable unit, it belongs to.
    pub owner: String,
    /// The item is a wire or cable.
    pub on_path: bool,
    pub on: On,
}

/// Whether an accessory of type `t` at `on` can have a place of its own (HWS-048): what goes on
/// a harness and its bundles, the parts of a device, the label of a cable or wire.
pub fn graphical(on: &On, on_path: bool, t: Option<ItemType>) -> bool {
    use ItemType::*;
    let Some(t) = t else { return false };
    match on {
        On::Group { cable_unit: false } => {
            pt::is_protection(t)
                || matches!(
                    t,
                    Label
                        | CableTie
                        | CableDuct
                        | Backshell
                        | ConnectorHousing
                        | HookUp
                        | LockSystem
                )
        }
        On::Object if on_path => t == Label,
        On::Object => t.is_connectable() || t.is_special_component() || t.is_leading() || t == Part,
        // HWS-048: those of a cable unit, a pin and a wire's end have no graphics.
        On::Group { .. } | On::Pin(_) | On::End(_) => false,
    }
}

/// What an item is.
#[derive(Debug, Clone, PartialEq)]
pub enum Kind {
    Function(Function),
    /// A terminal strip: its terminals are under it.
    Strip(String),
    /// A cable: its conductors are under it.
    Cable(Function),
    Connection(FileConnection),
    Accessory(Accessory),
    /// An object of the document the source does not have.
    Object(ObjectId),
}

/// An item's state (HWS-042).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum State {
    Ready,
    Placed,
    /// What it goes on is not placed yet: a wire's ends, an accessory's part.
    PrerequisiteMissing,
    PartMismatch,
    /// It is not where the layout space has it (HWS-051).
    PositionMismatch,
    ConnectionMismatch,
    DeletedInSource,
    Added,
}

impl State {
    pub const ALL: [State; 8] = [
        State::Ready,
        State::Placed,
        State::PrerequisiteMissing,
        State::PartMismatch,
        State::PositionMismatch,
        State::ConnectionMismatch,
        State::DeletedInSource,
        State::Added,
    ];

    pub fn label(self) -> &'static str {
        match self {
            State::Ready => "Ready to place",
            State::Placed => "Placed",
            State::PrerequisiteMissing => "Prerequisite missing",
            State::PartMismatch => "Part mismatch",
            State::PositionMismatch => "Position mismatch",
            State::ConnectionMismatch => "Connection mismatch",
            State::DeletedInSource => "Deleted in source project",
            State::Added => "Added object",
        }
    }
}

/// What a placed item belongs to differs from the source (HWS-043).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Misplaced {
    /// It is under another item: a wire of another cable, an accessory on another pin.
    Nesting,
    WireHarness,
    CableUnit,
}

impl Misplaced {
    /// The action that puts it right.
    pub fn action(self) -> &'static str {
        match self {
            Misplaced::Nesting => "Reset nesting",
            Misplaced::WireHarness => "Assign wire harness",
            Misplaced::CableUnit => "Assign cable unit",
        }
    }
}

/// A hub item.
#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub key: String,
    pub label: String,
    /// The key of the item it is under.
    pub parent: Option<String>,
    pub harness: String,
    pub unit: String,
    /// The layout space it is in.
    pub space: String,
    pub kind: Kind,
    pub state: State,
    pub misplaced: Vec<Misplaced>,
    /// The document's object made from it, if any.
    pub object: Option<ObjectId>,
}

impl Item {
    /// The harness item type (HWS-045: the library's classification mapping).
    pub fn item_type(&self, doc: &Document) -> Option<ItemType> {
        match &self.kind {
            Kind::Function(f) | Kind::Cable(f) => function_type(&f.file),
            Kind::Strip(_) => Some(ItemType::Terminal),
            Kind::Connection(_) => Some(ItemType::Wire),
            Kind::Accessory(a) => part_type(doc, &a.part),
            Kind::Object(id) => doc.get(*id).and_then(|o| type_of(doc, o)),
        }
    }

    /// The part the source gives it.
    pub fn part(&self) -> Option<(&str, &str)> {
        let (n, v) = match &self.kind {
            Kind::Function(f) | Kind::Cable(f) => (&f.file.part, &f.file.variant),
            Kind::Connection(k) => (&k.part, &k.variant),
            Kind::Accessory(a) => (&a.part.part, &a.part.variant),
            Kind::Strip(_) | Kind::Object(_) => return None,
        };
        (!n.is_empty()).then_some((n.as_str(), v.as_str()))
    }
}

/// The item type of object `o`: its own, else its part's.
pub fn type_of(doc: &Document, o: &Object) -> Option<ItemType> {
    let (number, variant) = part_of(o);
    hd::item_type(o).or_else(|| {
        crate::part_reference::stored(doc, number, variant)
            .and_then(hl::item_type)
            .or(match o.class.as_str() {
                hd::PATH_CLASS if hcp::cable_of(o) == Some(o.id) => Some(ItemType::Cable),
                hd::PATH_CLASS if o.text(hd::PATH_KIND_KEY) == "wire" => Some(ItemType::Wire),
                _ => None,
            })
    })
}

/// The part number and variant of an object of any kind the hub lists.
pub fn part_of(o: &Object) -> (&str, &str) {
    let (n, v) = part_keys(&o.class);
    (o.text(n), o.text(v))
}

/// Where an object of `class` keeps its part number and variant.
pub fn part_keys(class: &str) -> (&'static str, &'static str) {
    match class {
        hd::PATH_CLASS => (hpa::PART_KEY, hpa::VARIANT_KEY),
        at::CLASS => (at::PART_KEY, at::VARIANT_KEY),
        ac::CLASS => (ac::PART_KEY, ac::VARIANT_KEY),
        pt::CLASS => (pt::PART_KEY, pt::VARIANT_KEY),
        _ => (hd::PART_KEY, hd::VARIANT_KEY),
    }
}

/// The item type of an accessory: the project's part, else what its classification maps to.
pub fn part_type(doc: &Document, p: &FilePart) -> Option<ItemType> {
    crate::part_reference::stored(doc, &p.part, &p.variant)
        .and_then(hl::item_type)
        .or_else(|| classified_type(p))
}

/// The item type accessory `p`'s classification maps to.
pub fn classified_type(p: &FilePart) -> Option<ItemType> {
    let [g, k, s] = &p.classification;
    hl::implied(g, k, s)
}

/// The item type a source function's part maps to (HWS-045).
pub fn function_type(f: &FileFunction) -> Option<ItemType> {
    let [g, p, s] = &f.classification;
    if g.is_empty() && p.is_empty() {
        // No part data: what the function itself is, else a connectable object, as
        // "undefined" maps.
        use crate::function_definitions::ReportRole;
        return Some(match role_of(&f.definition) {
            Some(ReportRole::Terminal) => ItemType::Terminal,
            Some(ReportRole::Plug | ReportRole::Pin) => ItemType::Connector,
            Some(ReportRole::Cable) => ItemType::Cable,
            _ => ItemType::ConnectableObject,
        });
    }
    hl::implied(g, p, s)
}

/// The box source function `f` is, if it is one (HWS-031).
pub fn box_kind(f: &FileFunction) -> Option<bx::Kind> {
    use crate::function_definitions::ReportRole;
    match role_of(&f.definition)? {
        ReportRole::DeviceBox => Some(bx::Kind::Device),
        ReportRole::PlcBox => Some(bx::Kind::Plc),
        _ => None,
    }
}

/// Whether item type `t` is a cable.
pub fn is_cable(t: ItemType) -> bool {
    matches!(
        t,
        ItemType::Cable | ItemType::PrefabricatedCable | ItemType::RibbonCable
    )
}

/// A connection's key: its two ends, in order (ADR-0157).
pub fn connection_key(a: &FileEnd, b: &FileEnd) -> String {
    let side = |e: &FileEnd| match e.internal {
        Some(true) => "i",
        Some(false) => "e",
        None => "",
    };
    let (x, y) = if a <= b { (a, b) } else { (b, a) };
    format!(
        "{}:{}{}|{}:{}{}",
        x.dt,
        x.point,
        side(x),
        y.dt,
        y.point,
        side(y)
    )
}

/// What a wire is called (HWS-046): its designation, else its colour or number, else the full
/// device tag of its cable, else its ends.
pub fn wire_name(k: &FileConnection) -> String {
    let of = |key: &str| {
        k.properties
            .get(key)
            .map(|t| t.trim())
            .filter(|t| !t.is_empty())
    };
    of(CONNECTION_KEYS[0])
        .or_else(|| of(CONNECTION_KEYS[1]))
        .or(Some(k.cable.as_str()).filter(|c| !c.is_empty()))
        .map_or_else(|| ends_label(k), str::to_string)
}

fn ends_label(k: &FileConnection) -> String {
    format!(
        "{}:{} - {}:{}",
        k.source.dt, k.source.point, k.target.dt, k.target.point
    )
}

/// Collects the items of a source.
struct Items<'a> {
    doc: &'a Document,
    document: ObjectId,
    source: &'a Source,
    filter: &'a Filter,
    placed: Placed<'a>,
    out: Vec<Item>,
    /// The key of every item with its place in `out`.
    keys: HashMap<String, usize>,
}

impl<'a> Items<'a> {
    /// The item `key`, if it is listed.
    fn listed(&self, key: &str) -> Option<&Item> {
        self.keys.get(key).map(|n| &self.out[*n])
    }

    /// A key no item has yet, for the next one: `key`, else with a number.
    fn free(&mut self, key: String) -> String {
        let k = std::iter::once(key.clone())
            .chain((2..).map(|n| format!("{key}#{n}")))
            .find(|k| !self.keys.contains_key(k))
            .expect("a free key");
        self.keys.insert(k.clone(), self.out.len());
        k
    }

    /// What of `o` differs from the groups the source names.
    fn misplaced(&self, o: Option<ObjectId>, harness: &str, unit: &str) -> Vec<Misplaced> {
        let Some(o) = o.and_then(|id| self.doc.get(id)) else {
            return Vec::new();
        };
        let (h, u) = self.placed.groups(o);
        let mut out = Vec::new();
        if !harness.is_empty() && h != harness {
            out.push(Misplaced::WireHarness);
        }
        if !unit.is_empty() && u != unit {
            out.push(Misplaced::CableUnit);
        }
        out
    }

    fn functions(&mut self) {
        let source = self.source;
        let cables: HashSet<&str> = source
            .connections
            .iter()
            .map(|k| k.cable.as_str())
            .collect();
        let spaces: HashMap<&str, &str> = source
            .layout
            .iter()
            .rev()
            .flat_map(|s| s.items.iter().map(|i| (i.name.as_str(), s.name.as_str())))
            .collect();
        for f in source.functions.iter().filter(|f| !f.file.delete) {
            let (harness, unit) = (&f.file.wire_harness_name, &f.file.cable_unit_name);
            if !self.filter.admits(harness, unit) || f.file.single_line && !self.filter.single_line
            {
                continue;
            }
            if let Some(strip) = &f.strip
                && !self
                    .listed(&format!("strip:{strip}"))
                    .is_some_and(|i| matches!(i.kind, Kind::Strip(_)))
            {
                let key = self.free(format!("strip:{strip}"));
                self.out.push(Item {
                    key,
                    label: strip.clone(),
                    parent: None,
                    harness: harness.clone(),
                    unit: unit.clone(),
                    space: String::new(),
                    kind: Kind::Strip(strip.clone()),
                    // Settled once its terminals are known.
                    state: State::Ready,
                    misplaced: Vec::new(),
                    object: None,
                });
            }
            let key = self.free(f.key());
            let cable =
                function_type(&f.file).is_some_and(is_cable) || cables.contains(f.file.dt.as_str());
            let object = if cable {
                self.placed.of_class(hd::PATH_CLASS, &key)
            } else {
                // A box stands for its main part, which has no item of its own (HWS-031).
                self.placed
                    .placement(&key)
                    .or_else(|| self.placed.of_class(bx::CLASS, &key))
            };
            let state = match object {
                None => State::Ready,
                Some(o) if self.placed.other_part(o, (&f.file.part, &f.file.variant)) => {
                    State::PartMismatch
                }
                Some(o) if self.moved(o) => State::PositionMismatch,
                Some(_) => State::Placed,
            };
            let object = object.map(|o| o.id);
            // HWS-043: a terminal's device position in square brackets.
            let label = match f.position() {
                "" | "0" => key.clone(),
                p => format!("{key} [{p}]"),
            };
            self.out.push(Item {
                label,
                parent: f.strip.as_ref().map(|s| format!("strip:{s}")),
                harness: harness.clone(),
                unit: unit.clone(),
                space: spaces.get(key.as_str()).copied().unwrap_or("").to_string(),
                misplaced: self.misplaced(object, harness, unit),
                kind: if cable {
                    Kind::Cable(f.clone())
                } else {
                    Kind::Function(f.clone())
                },
                state,
                object,
                key: key.clone(),
            });
            let mut parts: Vec<(On, FilePart)> = f
                .file
                .accessories
                .iter()
                .map(|p| (On::Object, p.clone()))
                .collect();
            for (pin, on) in &f.pins {
                parts.extend(on.iter().map(|p| (On::Pin(pin.clone()), p.clone())));
            }
            self.accessories(&key, object, parts, harness, unit);
        }
    }

    /// Whether `o` is not where its layout space has it now.
    fn moved(&self, o: &Object) -> bool {
        pl::layout_place(self.doc, self.document, &self.source.layout, o)
            .is_some_and(|want| !pl::same_place(&want, &pl::transform_of(o)))
    }

    /// The parts of the item `owner` made `object` from.
    fn accessories(
        &mut self,
        owner: &str,
        object: Option<ObjectId>,
        parts: Vec<(On, FilePart)>,
        harness: &str,
        unit: &str,
    ) {
        let on_path = self
            .listed(owner)
            .is_some_and(|i| matches!(i.kind, Kind::Cable(_) | Kind::Connection(_)));
        // Each part with a place of its own is an item of its own.
        let placed = &self.placed;
        let each: Vec<(On, FilePart)> = parts
            .into_iter()
            .filter(|(_, p)| !p.delete)
            .flat_map(|(on, p)| {
                let apart = p.length.is_none() && graphical(&on, on_path, placed.part_type(&p));
                let (times, count) = if apart {
                    (p.count.max(1), 1)
                } else {
                    (1, p.count)
                };
                (0..times).map(move |_| (on.clone(), FilePart { count, ..p.clone() }))
            })
            .collect();
        for (on, part) in each {
            let place = match &on {
                On::Object | On::Group { .. } => String::new(),
                On::Pin(p) => format!(":{p}"),
                On::End(Role::Target) => ">".into(),
                On::End(_) => "<".into(),
            };
            let key = self.free(format!("{owner}/{place}/{}", part.part));
            let a = Accessory {
                part,
                owner: owner.to_string(),
                on_path,
                on,
            };
            let placed = self.placed_accessory(&key, object, &a);
            let state = match placed {
                Some(o) if self.placed.other_part(o, (&a.part.part, &a.part.variant)) => {
                    State::PartMismatch
                }
                Some(_) => State::Placed,
                None if matches!(a.on, On::Group { .. }) => State::Ready,
                None if self.takes(object, &a) => State::Ready,
                None => State::PrerequisiteMissing,
            };
            let mut misplaced = self.misplaced(placed.map(|o| o.id), harness, unit);
            if let (Some(p), Some(o)) = (placed, object)
                && !self.on_owner(p, o, &a.on)
            {
                misplaced.insert(0, Misplaced::Nesting);
            }
            let of_group = matches!(a.on, On::Group { .. });
            self.out.push(Item {
                label: match &a.on {
                    On::Pin(p) => format!(":{p} {}", a.part.part),
                    _ => a.part.part.clone(),
                },
                // A harness's own accessories stand by themselves (HWS-048).
                parent: (!of_group).then(|| owner.to_string()),
                harness: harness.to_string(),
                unit: unit.to_string(),
                space: String::new(),
                kind: Kind::Accessory(a),
                state,
                misplaced,
                object: placed.map(|o| o.id),
                key,
            });
        }
    }

    /// The object accessory `a` was made into, or one made by hand that answers to it.
    fn placed_accessory(
        &self,
        key: &str,
        owner: Option<ObjectId>,
        a: &Accessory,
    ) -> Option<&'a Object> {
        self.placed.made(key).or_else(|| {
            let owner = owner?;
            self.placed
                .own(&a.part.part, &a.part.variant)
                .into_iter()
                .find(|o| self.on_owner(o, owner, &a.on))
        })
    }

    /// Whether attached part or accessory `o` is on `owner` at `on`.
    fn on_owner(&self, o: &Object, owner: ObjectId, on: &On) -> bool {
        let is = |key: &str, id: ObjectId| ObjectId::parse(o.text(key)) == Some(id);
        let pin_at = |pin: ObjectId, d: &str| {
            self.doc
                .get(pin)
                .is_some_and(|q| q.text(pn::DESIGNATION_KEY) == d)
        };
        match (o.class.as_str(), on) {
            (at::CLASS, On::Pin(d)) => {
                is(at::PLACEMENT_KEY, owner)
                    && ObjectId::parse(o.text(at::PIN_KEY)).is_some_and(|p| pin_at(p, d))
                    || self.terminal_on(o, owner, d)
            }
            (at::CLASS, On::End(_)) => is(at::WIRE_KEY, owner),
            (at::CLASS, _) => is(at::PLACEMENT_KEY, owner),
            (_, On::Pin(d)) => {
                is(ac::HOST_KEY, owner)
                    && ObjectId::parse(o.text(ac::PIN_KEY)).is_some_and(|p| pin_at(p, d))
            }
            _ => is(ac::HOST_KEY, owner) || is(crate::harness_ties::ON_PATH_KEY, owner),
        }
    }

    /// Whether attached part `o` is on the wire end that is on pin `d` of `owner`.
    fn terminal_on(&self, o: &Object, owner: ObjectId, d: &str) -> bool {
        let Some(w) = ObjectId::parse(o.text(at::WIRE_KEY)).and_then(|w| self.doc.get(w)) else {
            return false;
        };
        let side = if o.text(at::SIDE_KEY) == at::side_text(EndSide::A) {
            EndSide::A
        } else {
            EndSide::B
        };
        matches!(hpa::end(w, side), End::Pin { placement, pin }
            if placement == owner && self.doc.get(pin).is_some_and(|q| q.text(pn::DESIGNATION_KEY) == d))
    }

    /// Whether accessory `a` can be placed on `owner`: a seal only on a pin with its wire.
    fn takes(&self, owner: Option<ObjectId>, a: &Accessory) -> bool {
        let Some(o) = owner.and_then(|id| self.doc.get(id)) else {
            return false;
        };
        let On::Pin(d) = &a.on else { return true };
        let Some(pin) = self.placed.pin(o, d) else {
            return false;
        };
        self.placed.part_type(&a.part) != Some(ItemType::CavitySeal)
            || self.placed.wired(o.id, pin.id)
    }

    fn connections(&mut self) {
        let source = self.source;
        for k in source.connections.iter().filter(|k| !k.delete) {
            let (harness, unit) = (&k.wire_harness_name, &k.cable_unit_name);
            let direct = harness.is_empty() && unit.is_empty() && k.cable.is_empty();
            // A conductor comes with its cable, whatever harness it names itself.
            let cable = self
                .listed(&k.cable)
                .filter(|i| matches!(i.kind, Kind::Cable(_)))
                .map(|i| i.object);
            let with_cable = cable.is_some();
            if direct && !(self.filter.unassigned && self.filter.direct)
                || !direct && !with_cable && !self.filter.admits(harness, unit)
            {
                continue;
            }
            let key = self.free(connection_key(&k.source, &k.target));
            let path = self.placed.of_class(hd::PATH_CLASS, &key);
            let cable_placed = cable.is_none_or(|c| c.is_some());
            let state = match path {
                None if cable_placed
                    && self.placed.end(&k.source).is_some()
                    && self.placed.end(&k.target).is_some() =>
                {
                    State::Ready
                }
                None => State::PrerequisiteMissing,
                Some(w) if self.placed.runs(w, k).is_none() => State::ConnectionMismatch,
                Some(w) if cable.is_none() && self.placed.other_part(w, (&k.part, &k.variant)) => {
                    State::PartMismatch
                }
                Some(_) => State::Placed,
            };
            let mut misplaced = self.misplaced(path.map(|p| p.id), harness, unit);
            if let Some(w) = path {
                let now = ObjectId::parse(w.text(hcp::CABLE_KEY));
                if now != cable.flatten() && (now.is_some() || cable_placed) {
                    misplaced.insert(0, Misplaced::Nesting);
                }
            }
            let object = path.map(|p| p.id);
            self.out.push(Item {
                label: ends_label(k),
                parent: with_cable.then(|| k.cable.clone()),
                harness: harness.clone(),
                unit: unit.clone(),
                space: String::new(),
                kind: Kind::Connection(k.clone()),
                state,
                misplaced,
                object,
                key: key.clone(),
            });
            let parts = k
                .accessories
                .iter()
                .map(|p| {
                    let on = match p.role {
                        Role::Accessory => On::Object,
                        r => On::End(r),
                    };
                    (on, p.clone())
                })
                .collect();
            self.accessories(&key, object, parts, harness, unit);
        }
    }

    fn groups(&mut self) {
        let source = self.source;
        for g in &source.groups {
            let (h, u) = if g.cable_unit {
                ("", g.name.as_str())
            } else {
                (g.name.as_str(), "")
            };
            if !self.filter.admits(h, u) {
                continue;
            }
            let owner = format!(
                "{}:{}",
                if g.cable_unit { "unit" } else { "harness" },
                g.name
            );
            let on = On::Group {
                cable_unit: g.cable_unit,
            };
            let parts = g.accessories.iter().map(|p| (on.clone(), p.clone()));
            self.accessories(&owner, None, parts.collect(), h, u);
        }
    }

    /// A strip is placed once all its terminals are.
    fn strips(&mut self) {
        let open: HashSet<String> = self
            .out
            .iter()
            .filter(|i| matches!(i.kind, Kind::Function(_)) && i.object.is_none())
            .filter_map(|i| i.parent.clone())
            .collect();
        let strips: HashMap<String, ObjectId> =
            crate::harness_terminal_strips::strips(self.doc, self.document)
                .into_iter()
                .rev()
                .map(|s| (format!("strip:{}", s.text(hd::NAME_KEY)), s.id))
                .collect();
        for i in &mut self.out {
            if matches!(i.kind, Kind::Strip(_)) {
                i.state = if open.contains(&i.key) {
                    State::Ready
                } else {
                    State::Placed
                };
                i.object = strips.get(&i.key).copied();
            }
        }
    }

    /// The document's own objects: those of a key the source has no more, and with Include
    /// existing objects those made in the harness (HWS-041).
    fn objects(&mut self) {
        let (harnesses, units) = self.source.group_names();
        for o in self.doc.children(self.document) {
            let key = source_key(o);
            if key.is_empty()
                || self.keys.contains_key(key)
                || placed_with_cable(self.doc, &self.keys, o)
                // A box's main part goes with the box.
                || !o.text(bx::MAIN_OF_KEY).is_empty()
            {
                continue;
            }
            // An adopted or renamed part's key can be another item's name.
            let (harness, unit) = self.placed.groups(o);
            self.push_object(o, State::DeletedInSource, None, harness, unit);
        }
        if !self.filter.existing {
            return;
        }
        // The groups made in the harness, then what is in them.
        for g in hg::harnesses(self.doc, self.document)
            .into_iter()
            .chain(cu::units(self.doc, self.document))
        {
            let name = g.text(hd::NAME_KEY);
            let unit = g.class == cu::CLASS;
            if !if unit { &units } else { &harnesses }
                .iter()
                .any(|x| x == name)
            {
                let (h, u) = if unit { ("", name) } else { (name, "") };
                self.push_object(g, State::Added, None, h, u);
            }
        }
        let listed: HashSet<ObjectId> = self.out.iter().filter_map(|i| i.object).collect();
        for o in self.doc.children(self.document) {
            if source_key_of(&o.class).is_none()
                // The schematic learns nothing of a box made here.
                || o.class == bx::CLASS
                || !source_key(o).is_empty()
                || listed.contains(&o.id)
                || ObjectId::parse(o.text(hcp::CABLE_KEY)).is_some()
                || (o.class == hd::PATH_CLASS
                    && !matches!(o.text(hd::PATH_KIND_KEY), "wire" | "cable"))
            {
                continue;
            }
            let (harness, unit) = self.placed.groups(o);
            let added =
                |name: &str, all: &[String]| !name.is_empty() && !all.iter().any(|x| x == name);
            let shown = self.filter.admits(harness, unit)
                || added(harness, &harnesses)
                || added(unit, &units);
            // What is on another object is under it; a leading part counts only as an accessory
            // of a harness and a cable unit.
            let parent = [
                ac::HOST_KEY,
                at::WIRE_KEY,
                at::PLACEMENT_KEY,
                crate::harness_ties::ON_PATH_KEY,
            ]
            .iter()
            .find_map(|k| ObjectId::parse(o.text(k)))
            .and_then(|p| self.doc.get(p))
            .filter(|p| source_key_of(&p.class).is_some())
            .map(item_key);
            let one_group = harness.is_empty() != unit.is_empty();
            let leading = type_of(self.doc, o).is_some_and(ItemType::is_leading);
            if shown && !(leading && one_group && parent.is_none()) {
                self.push_object(o, State::Added, parent, harness, unit);
            }
        }
    }

    fn push_object(
        &mut self,
        o: &Object,
        state: State,
        parent: Option<String>,
        harness: &str,
        unit: &str,
    ) {
        let key = self.free(item_key(o));
        let label = match o.text(hd::NAME_KEY) {
            "" => part_of(o).0.to_string(),
            n => n.to_string(),
        };
        self.out.push(Item {
            key,
            label,
            parent,
            harness: harness.to_string(),
            unit: unit.to_string(),
            space: String::new(),
            kind: Kind::Object(o.id),
            state,
            misplaced: Vec::new(),
            object: Some(o.id),
        });
    }
}

/// Whether `o` is a conductor whose cable the source has no more: the cable's row speaks for
/// it.
fn placed_with_cable(doc: &Document, keys: &HashMap<String, usize>, o: &Object) -> bool {
    ObjectId::parse(o.text(hcp::CABLE_KEY))
        .and_then(|c| doc.get(c))
        .is_some_and(|c| source_key(c).is_empty() || !keys.contains_key(source_key(c)))
}

/// The hub's items of `source` filtered by `f`, with their states against 3D document
/// `document` of project `doc` (HWS-041, HWS-043), what is under another item after it.
pub fn items(source: &Source, f: &Filter, doc: &Document, document: ObjectId) -> Vec<Item> {
    let mut all = Items {
        doc,
        document,
        source,
        filter: f,
        placed: Placed::of(doc, document),
        out: Vec::new(),
        keys: HashMap::new(),
    };
    all.functions();
    all.connections();
    all.groups();
    all.strips();
    all.objects();
    all.out
}

/// Whether auto place is on for `document` (on unless switched off).
pub fn auto_place_on(doc: &Document, document: ObjectId) -> bool {
    doc.get(document)
        .and_then(|d| d.get(AUTO_PLACE_KEY))
        .and_then(Value::as_bool)
        != Some(false)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::command::apply_raw;

    pub fn func(dt: &str, harness: &str, cls: [&str; 3], points: &[&str]) -> FileFunction {
        FileFunction {
            dt: dt.into(),
            wire_harness_name: harness.into(),
            classification: cls.map(String::from),
            points: points.iter().map(|p| p.to_string()).collect(),
            ..FileFunction::default()
        }
    }

    pub fn conn(a: (&str, &str), b: (&str, &str), harness: &str) -> FileConnection {
        FileConnection {
            source: FileEnd::new(a.0, a.1),
            target: FileEnd::new(b.0, b.1),
            wire_harness_name: harness.into(),
            ..FileConnection::default()
        }
    }

    pub const PLUG: [&str; 3] = ["electrical_engineering", "plugs", "general"];

    /// H1: two plugs and three connections; a circuit breaker and a cable clamp; a direct
    /// connection outside any harness.
    pub fn file() -> File {
        let breaker = [
            "electrical_engineering",
            "protection_devices",
            "circuit_breaker",
        ];
        let clamp = ["mechanics", "routing_accessories", "cable_tubing_clamp"];
        File {
            source: "Machine".into(),
            functions: vec![
                func("=A+B-X1", "H1", PLUG, &["1", "2", "3"]),
                func("=A+B-X2", "H1", PLUG, &["1", "2", "3"]),
                func("=A+B-Q1", "H1", breaker, &["1", "2"]),
                func("=A+B-CL1", "H1", clamp, &[]),
            ],
            connections: vec![
                conn(("=A+B-X1", "1"), ("=A+B-X2", "1"), "H1"),
                conn(("=A+B-X1", "2"), ("=A+B-X2", "2"), "H1"),
                conn(("=A+B-X1", "3"), ("=A+B-X2", "3"), "H1"),
                conn(("=A+B-Q1", "1"), ("=A+B-X1", "1"), ""),
            ],
            ..File::default()
        }
    }

    pub fn source(f: File) -> Source {
        Source::new(f, Vec::new())
    }

    pub fn project() -> (Document, ObjectId) {
        let mut doc = Document::new();
        doc.insert(Object::new(crate::props::class::PROJECT));
        let d = Object::new(crate::harness_project::DOCUMENT_CLASS);
        let id = d.id;
        doc.insert(d);
        (doc, id)
    }

    /// Every harness and cable unit, with rapid prototypes.
    pub fn everything() -> Filter {
        Filter {
            all: true,
            prototypes: true,
            ..Filter::default()
        }
    }

    #[test]
    fn the_filter_and_the_mapping() {
        let source = source(file());
        assert_eq!(source.group_names().0, vec!["H1".to_string()]);
        let (doc, document) = project();
        let f = everything();
        let it = items(&source, &f, &doc, document);
        // Four functions and H1's three connections; the direct one needs both options.
        assert_eq!(it.len(), 7);
        // A wire waits for what it connects.
        assert!(it.iter().all(|i| {
            i.state
                == match i.kind {
                    Kind::Connection(_) => State::PrerequisiteMissing,
                    _ => State::Ready,
                }
        }));
        let direct = Filter {
            unassigned: true,
            direct: true,
            ..f.clone()
        };
        assert_eq!(items(&source, &direct, &doc, document).len(), 8);
        assert_eq!(Filter::from_text(&direct.to_text()), direct);
        let named = Filter {
            harnesses: ["H2".to_string()].into(),
            ..Filter::default()
        };
        assert!(items(&source, &named, &doc, document).is_empty());
        // T10.10 AC: a circuit breaker and a cable clamp map to a protection device and a
        // leading part.
        let t = |dt: &str| {
            it.iter()
                .find(|i| i.key == dt)
                .and_then(|i| i.item_type(&doc))
        };
        assert_eq!(t("=A+B-Q1"), Some(ItemType::ProtectionDevice));
        assert_eq!(t("=A+B-CL1"), Some(ItemType::LeadingPart));
        assert_eq!(t("=A+B-X1"), Some(ItemType::Connector));
    }

    #[test]
    fn existing_objects_show_as_added() {
        // T10.10 AC: Include existing objects shows an added connector.
        let source = source(file());
        let (mut doc, document) = project();
        let mut place = |t: ItemType, name: &str| {
            let (id, c) = hd::new_placement(document, "C", "", t, name, [0.0; 3]);
            apply_raw(&mut doc, vec![c]);
            id
        };
        place(ItemType::Connector, "X9");
        let clip = place(ItemType::LeadingPart, "L1");
        let added = |doc: &Document, f: &Filter| -> Vec<String> {
            let all = items(&source, f, doc, document).into_iter();
            all.filter(|i| i.state == State::Added)
                .map(|i| i.label)
                .collect()
        };
        let mut f = everything();
        assert!(added(&doc, &f).is_empty());
        // HWS-041: what is in no group only with the unassigned option.
        f.existing = true;
        assert!(added(&doc, &f).is_empty());
        f.unassigned = true;
        assert_eq!(added(&doc, &f), ["X9", "L1"]);
        // A harness made here is an added group; a leading part in one alone is not listed.
        let (h, cs) = hg::ensure(&doc, document, "H9");
        apply_raw(&mut doc, cs);
        let cs = hg::assign(&doc, document, clip, Some(h), false);
        apply_raw(&mut doc, cs);
        assert_eq!(added(&doc, &f), ["H9", "X9"]);
    }

    #[test]
    fn terminals_are_items_of_their_strip_and_pins_belong_to_their_plug() {
        // HWS-046, HWS-048.
        const TERMINAL: &str = crate::plc_import::TERMINAL_DEFINITION;
        let terminal = |n: &str, at: &str| FileFunction {
            terminal: n.into(),
            definition: TERMINAL.into(),
            properties: [(crate::terminal::POSITION_KEY.to_string(), at.to_string())].into(),
            ..func("-XD1", "", ["", "", ""], &["1", "2"])
        };
        let seal = FilePart {
            count: 1,
            ..FilePart::new("SEAL", "", Role::Accessory)
        };
        let pin = FileFunction {
            terminal: "1".into(),
            accessories: vec![seal],
            ..func("-X1", "", ["", "", ""], &["1"])
        };
        let source = source(File {
            functions: vec![
                func("-X1", "", PLUG, &[]),
                pin,
                terminal("1", "2"),
                terminal("2", "1"),
            ],
            ..File::default()
        });
        let (doc, document) = project();
        let f = Filter {
            unassigned: true,
            ..everything()
        };
        let it = items(&source, &f, &doc, document);
        let shown: Vec<(&str, Option<&str>)> = it
            .iter()
            .map(|i| (i.label.as_str(), i.parent.as_deref()))
            .collect();
        assert_eq!(
            shown,
            [
                ("-X1", None),
                (":1 SEAL", Some("-X1")),
                ("-XD1", None),
                ("-XD1:1 [2]", Some("strip:-XD1")),
                ("-XD1:2 [1]", Some("strip:-XD1")),
            ]
        );
        assert_eq!(it[1].state, State::PrerequisiteMissing);
        assert_eq!(it[3].item_type(&doc), Some(ItemType::Terminal));
    }
}
