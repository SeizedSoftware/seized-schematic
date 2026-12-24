//! Placing what the integration hub lists (ADR-0157; spec HWS-043, HWS-047, HWS-048):
//! devices and terminals, cables with their conductors, wires and the parts on them, each as its
//! library part or as a rapid prototype; Auto place connections; and the actions that put a
//! placed item right again.

use std::collections::{BTreeMap, BTreeSet};

use seized_geom::view3d::v3;

use crate::command::{Change, apply_raw};
use crate::harness_accessories as ac;
use crate::harness_attached as at;
use crate::harness_boxes as bx;
use crate::harness_cable::{self as hc, Node};
use crate::harness_cable_place as hcp;
use crate::harness_cable_units as cu;
use crate::harness_doc as hd;
use crate::harness_exchange::{CONNECTION_KEYS, FileConnection, FileEnd};
use crate::harness_exchange_parts::Role;
use crate::harness_groups as hg;
use crate::harness_hub::{
    self as hh, Accessory, DEFAULT_END_DISTANCE, END_DISTANCE_KEY, Filter, Function, Item, Kind,
    Misplaced, On, Source, State,
};
use crate::harness_hub_placed::Placed;
use crate::harness_hub_views as hv;
use crate::harness_library::{self as hl, ItemType};
use crate::harness_navigator::{self as hn, At};
use crate::harness_panel_layout as pl;
use crate::harness_paths::{self as hpa, Draft, End, EndSide, PathKind};
use crate::harness_pins as pn;
use crate::harness_protection as pt;
use crate::harness_terminal_strips as ts;
use crate::harness_ties as ties;
use crate::object::{Document, Object, ObjectId};
use crate::parts;
use crate::value::Value;

/// The place settings of hub items, on the document: `setting item key` per line.
pub const SETTINGS_KEY: &str = "harness_document.hub_settings";

/// How an item is placed (HWS-043).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Setting {
    /// An accessory only listed with what it belongs to.
    NonGraphical,
    /// An accessory with a place of its own.
    Graphical,
    Library,
    Prototype,
    /// A rapid prototype as a ribbon cable, or with a ribbon grouped pin (HWS-047).
    Ribbon,
}

impl Setting {
    pub const ALL: [Setting; 5] = [
        Setting::NonGraphical,
        Setting::Graphical,
        Setting::Library,
        Setting::Prototype,
        Setting::Ribbon,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Setting::NonGraphical => "non_graphical",
            Setting::Graphical => "graphical",
            Setting::Library => "library",
            Setting::Prototype => "prototype",
            Setting::Ribbon => "ribbon",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Setting::NonGraphical => "Non-graphical accessory",
            Setting::Graphical => "Graphical accessory",
            Setting::Library => "Library part",
            Setting::Prototype => "Rapid prototype",
            Setting::Ribbon => "Ribbon rapid prototype",
        }
    }
}

/// The place settings item `it` can have, the default first: a graphical accessory where that
/// is possible, a library part where the source names one.
pub fn choices(doc: &Document, it: &Item) -> Vec<Setting> {
    use Setting::*;
    match &it.kind {
        Kind::Accessory(a) if hh::graphical(&a.on, a.on_path, hh::part_type(doc, &a.part)) => {
            vec![Graphical, NonGraphical]
        }
        Kind::Accessory(_) => vec![NonGraphical],
        Kind::Strip(_) | Kind::Object(_) => Vec::new(),
        Kind::Function(_) | Kind::Cable(_) | Kind::Connection(_) => {
            let mut out = Vec::new();
            if it.part().is_some() {
                out.push(Library);
            }
            let t = it.item_type(doc);
            let cable = matches!(it.kind, Kind::Cable(_));
            // HWS-047: connectors, connectable objects, terminals, cables and wires.
            if cable || t.is_some_and(|t| t.is_connectable() || t == ItemType::Wire) {
                out.push(Prototype);
            }
            if cable
                || t.is_some_and(|t| matches!(t, ItemType::Connector | ItemType::ConnectableObject))
            {
                out.push(Ribbon);
            }
            out
        }
    }
}

fn stored_settings(doc: &Document, document: ObjectId) -> BTreeMap<String, Setting> {
    doc.get(document)
        .map_or("", |d| d.text(SETTINGS_KEY))
        .lines()
        .filter_map(|l| {
            let (s, key) = l.split_once(' ')?;
            let s = Setting::ALL.into_iter().find(|x| x.key() == s)?;
            Some((key.to_string(), s))
        })
        .collect()
}

/// The setting chosen for item `it`, if it still can have it.
fn chosen(doc: &Document, document: ObjectId, it: &Item) -> Option<Setting> {
    stored_settings(doc, document)
        .get(&it.key)
        .copied()
        .filter(|s| choices(doc, it).contains(s))
}

/// The place setting of item `it` (HWS-043), none for what is not placed.
pub fn setting(doc: &Document, document: ObjectId, it: &Item) -> Option<Setting> {
    chosen(doc, document, it).or_else(|| choices(doc, it).first().copied())
}

/// Sets how the items `keys` are placed the next time; what is placed stays as it is.
pub fn set_setting(doc: &Document, document: ObjectId, keys: &[String], s: Setting) -> Change {
    let mut all = stored_settings(doc, document);
    all.extend(keys.iter().map(|k| (k.clone(), s)));
    let text: Vec<String> = all
        .iter()
        .map(|(k, s)| format!("{} {k}", s.key()))
        .collect();
    Change::set(document, SETTINGS_KEY, Value::Text(text.join("\n")))
}

/// What placing an item still needs from the user.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Need {
    Nothing,
    /// This many points: where a part goes, or the ends of a cable without its devices.
    Points(usize),
    /// A place on this path, or without one on any bundle, cable or wire that takes it.
    Path(Option<ObjectId>),
}

/// What the user gave.
#[derive(Debug, Clone, Default)]
pub struct Given {
    pub at: Vec<At>,
    pub on: Option<(ObjectId, [f64; 3])>,
}

impl Given {
    pub fn point(at: At) -> Given {
        Given {
            at: vec![at],
            on: None,
        }
    }
}

/// The number of a rapid prototype for full DT `dt`.
pub fn prototype_number(dt: &str) -> String {
    format!("RP-{dt}")
}

fn node(parent: ObjectId, kind: Node, name: &str, order: usize) -> Object {
    let mut n = Object::new(hc::NODE_CLASS);
    n.parent = Some(parent);
    for (k, v) in [(hc::NODE_KIND_KEY, kind.key()), (hc::NODE_NAME_KEY, name)] {
        n.props.insert_raw(k, 0, Value::Text(v.into()));
    }
    n.props
        .insert_raw(hc::NODE_ORDER_KEY, 0, Value::Int(order as i64));
    n
}

/// The changes making a rapid prototype of source device `f` in the project's parts copy
/// (HWS-047, HWS-052): its mapped item type with one pin per connection point the source names,
/// all in a ribbon grouped pin for a `ribbon`.
pub fn prototype(
    doc: &Document,
    f: &Function,
    t: ItemType,
    ribbon: bool,
) -> Result<Vec<Change>, String> {
    let number = prototype_number(&f.key());
    if crate::part_reference::stored(doc, &number, "").is_some() {
        return Ok(Vec::new());
    }
    let (pid, mut out) = crate::harness_prototypes::new_part(doc, &number, t)?;
    let mut on = pid;
    if ribbon {
        let mut group = Object::new(pn::PIN_CLASS);
        group.parent = Some(pid);
        group.props.insert_raw(
            pn::PIN_KIND_KEY,
            0,
            Value::Text(pn::PinKind::RibbonGrouped.key().into()),
        );
        on = group.id;
        out.push(Change::Insert(group));
    }
    // A terminal always has its two sides.
    let points: Vec<String> = match f.file.points.as_slice() {
        [] | [_] if f.strip.is_some() => vec!["1".into(), "2".into()],
        p => p.to_vec(),
    };
    for point in points {
        let mut pin = Object::new(pn::PIN_CLASS);
        pin.parent = Some(on);
        pin.props
            .insert_raw(pn::DESIGNATION_KEY, 0, Value::Text(point));
        out.push(Change::Insert(pin));
    }
    Ok(out)
}

/// The prototype of cable `f` with a wire per connection of `ks`, a ribbon cable if `ribbon`.
fn prototype_cable(
    doc: &Document,
    f: &Function,
    ks: &[&FileConnection],
    ribbon: bool,
) -> Result<Vec<Change>, String> {
    let number = prototype_number(&f.key());
    if crate::part_reference::stored(doc, &number, "").is_some() {
        return Ok(Vec::new());
    }
    let t = if ribbon {
        ItemType::RibbonCable
    } else {
        ItemType::Cable
    };
    let (pid, mut out) = crate::harness_prototypes::new_part(doc, &number, t)?;
    let mut on = pid;
    if !ribbon {
        let jacket = node(pid, Node::Insulator, "Insulation", 0);
        on = jacket.id;
        out.push(Change::Insert(jacket));
    }
    for (n, k) in ks.iter().enumerate() {
        let name = conductor_name(k).unwrap_or_else(|| (n + 1).to_string());
        let mut w = node(on, Node::Wire, &name, n + 1);
        if let Some(c) = k.properties.get(CONNECTION_KEYS[1]) {
            w.props
                .insert_raw(hc::NODE_COLOR_KEY, 0, Value::Text(c.clone()));
        }
        if let Some(s) = section(k) {
            w.props.insert_raw(hc::NODE_SECTION_KEY, 0, Value::Dec(s));
        }
        out.push(Change::Insert(w));
    }
    Ok(out)
}

fn section(k: &FileConnection) -> Option<f64> {
    let t = k.properties.get(CONNECTION_KEYS[2])?;
    t.trim().replace(',', ".").parse().ok().filter(|s| *s > 0.0)
}

/// A conductor's designation, else its colour or number.
fn conductor_name(k: &FileConnection) -> Option<String> {
    CONNECTION_KEYS[..2]
        .iter()
        .filter_map(|key| k.properties.get(*key))
        .map(|t| t.trim())
        .find(|t| !t.is_empty())
        .map(str::to_string)
}

/// Whether cable part `part` has a shield, which keeps it from being placed by itself.
fn shielded(doc: &Document, part: ObjectId) -> bool {
    hc::children(doc, part)
        .into_iter()
        .any(|n| hc::node_kind(n) == Some(Node::Shield) || shielded(doc, n.id))
}

fn distance(doc: &Document, document: ObjectId) -> f64 {
    doc.get(document)
        .and_then(|d| d.get(END_DISTANCE_KEY))
        .and_then(Value::as_dec)
        .unwrap_or(DEFAULT_END_DISTANCE)
}

/// The way pin `pin` of placement `p` faces: along the axis of the part on which the pin lies
/// furthest out of it. None where it is in the middle of the part, as in a rapid prototype.
fn facing(doc: &Document, p: &Object, pin: &Object) -> Option<[f64; 3]> {
    let (number, variant) = hh::part_of(p);
    let part = crate::part_reference::stored(doc, number, variant)?;
    let shown = pin
        .parent
        .and_then(|g| doc.get(g))
        .filter(|g| g.class == pn::PIN_CLASS)
        .unwrap_or(pin);
    let own = crate::harness_window3d::pin_position(shown);
    let points = crate::harness_window3d::key_points(doc, part.id);
    let ranges = [0, 1, 2].map(|k| {
        points
            .iter()
            .map(|q| [q.x, q.y, q.z][k])
            .fold((f64::MAX, f64::MIN), |(a, b), v| (a.min(v), b.max(v)))
    });
    let (axis, side) = [own.x, own.y, own.z]
        .iter()
        .zip(ranges)
        .enumerate()
        .filter(|(_, (_, (a, b)))| b - a > 1e-6)
        .map(|(k, (v, (a, b)))| (k, (2.0 * v - a - b) / (b - a)))
        .max_by(|a, b| a.1.abs().total_cmp(&b.1.abs()))
        .filter(|(_, s)| s.abs() > 1e-6)?;
    let mut d = [0.0; 3];
    d[axis] = side.signum();
    let frame = crate::harness_part_logic::window_frame(doc, p);
    let d = frame.apply(own + v3(d[0], d[1], d[2])) - frame.apply(own);
    let l = d.length();
    (l > 1e-9).then(|| [d.x / l, d.y / l, d.z / l])
}

fn towards(a: [f64; 3], b: [f64; 3]) -> Option<([f64; 3], f64)> {
    let v = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let l = v.iter().map(|x| x * x).sum::<f64>().sqrt();
    (l > 1e-9).then(|| (v.map(|x| x / l), l))
}

fn along(p: [f64; 3], u: [f64; 3], d: f64) -> [f64; 3] {
    [p[0] + u[0] * d, p[1] + u[1] * d, p[2] + u[2] * d]
}

fn middle(points: &[[f64; 3]]) -> Option<[f64; 3]> {
    (!points.is_empty())
        .then(|| [0, 1, 2].map(|k| points.iter().map(|p| p[k]).sum::<f64>() / points.len() as f64))
}

/// Places hub items one after another on a copy of the project; the changes of the whole run
/// are one step for Undo.
pub struct Placer<'a> {
    pub doc: Document,
    document: ObjectId,
    source: &'a Source,
    filter: &'a Filter,
    library: Option<&'a Document>,
    /// The part placed for an item whose own is neither in the project nor in the library, by
    /// its number and variant: what the user chose instead (HWS-047).
    pub instead: Option<(String, String)>,
    out: Vec<Change>,
    /// The keys of the items placed or connected in this run.
    touched: BTreeSet<String>,
    /// The objects placed for the user's own choice, to be selected.
    pub placed: Vec<ObjectId>,
}

impl<'a> Placer<'a> {
    pub fn new(
        doc: &Document,
        document: ObjectId,
        source: &'a Source,
        filter: &'a Filter,
        library: Option<&'a Document>,
    ) -> Placer<'a> {
        Placer {
            doc: doc.clone(),
            document,
            source,
            filter,
            library,
            instead: None,
            out: Vec::new(),
            touched: BTreeSet::new(),
            placed: Vec::new(),
        }
    }

    pub fn changes(self) -> Vec<Change> {
        self.out
    }

    fn apply(&mut self, cs: Vec<Change>) {
        apply_raw(&mut self.doc, cs.clone());
        self.out.extend(cs);
    }

    /// What the document holds now.
    fn now(&self) -> Placed<'_> {
        Placed::of(&self.doc, self.document)
    }

    fn items(&self) -> Vec<Item> {
        hh::items(self.source, self.filter, &self.doc, self.document)
    }

    fn marks(&self, items: &[Item]) -> hv::Marks {
        hv::Marks::of(&self.doc, self.document, items)
    }

    fn item(&self, key: &str) -> Result<Item, String> {
        self.items()
            .into_iter()
            .find(|i| i.key == key)
            .ok_or_else(|| "The source has no such item".into())
    }

    /// The part `number`/`variant` in the project, brought from the open library if need be.
    fn stored(&mut self, number: &str, variant: &str) -> Option<Object> {
        if let Some(p) = crate::part_reference::stored(&self.doc, number, variant) {
            return Some(p.clone());
        }
        let library = self.library?;
        parts::find(library, number, variant)?;
        let wanted = [(number.to_string(), variant.to_string())];
        let cs = crate::part_reference::store_parts(&self.doc, library, &wanted).ok()?;
        self.apply(cs);
        crate::part_reference::stored(&self.doc, number, variant).cloned()
    }

    /// The part item `key` is placed as, where the project and the library lack it and no rapid
    /// prototype takes its place.
    pub fn missing(&self, key: &str) -> Option<(String, String)> {
        let it = self.item(key).ok()?;
        let (n, v) = it.part()?;
        let prototype = matches!(
            setting(&self.doc, self.document, &it),
            Some(Setting::Prototype | Setting::Ribbon)
        );
        let graphical = !matches!(it.kind, Kind::Accessory(_));
        let there = crate::part_reference::stored(&self.doc, n, v).is_some()
            || self.library.is_some_and(|l| parts::find(l, n, v).is_some());
        (!there && !prototype && !(graphical && self.filter.prototypes))
            .then(|| (n.to_string(), v.to_string()))
    }

    /// Whether item `key` is placed, or gone.
    pub fn is_placed(&self, key: &str) -> bool {
        self.item(key).map_or(true, |i| match i.kind {
            Kind::Strip(_) => i.state == State::Placed,
            _ => i.object.is_some(),
        })
    }

    /// The labels of the wires and cables this run placed, each to be put on its own (HWS-048).
    pub fn labels(&self) -> Vec<String> {
        let items = self.items();
        let marks = self.marks(&items);
        items
            .iter()
            .filter(|i| i.state == State::Ready && !marks.leave_out(&i.key))
            .filter(|i| {
                matches!(&i.kind, Kind::Accessory(a) if a.on_path
                    && self.touched.contains(&a.owner)
                    && hh::part_type(&self.doc, &a.part) == Some(ItemType::Label))
            })
            .filter(|i| setting(&self.doc, self.document, i) == Some(Setting::Graphical))
            .map(|i| i.key.clone())
            .collect()
    }

    fn conductors(&self, cable: &str) -> Vec<&'a FileConnection> {
        self.source
            .connections
            .iter()
            .filter(|k| k.cable == cable && !k.delete)
            .collect()
    }

    /// The part item `it` is placed as: its library part, else a rapid prototype where the
    /// setting or the data filter allows one.
    fn part_for(&mut self, it: &Item) -> Result<Object, String> {
        let own = chosen(&self.doc, self.document, it);
        let prototype_chosen = matches!(own, Some(Setting::Prototype | Setting::Ribbon));
        if let Some((n, v)) = it.part()
            && !prototype_chosen
        {
            if let Some(p) = self.stored(n, v) {
                return Ok(p);
            }
            if let Some((n, v)) = self.instead.clone()
                && let Some(p) = self.stored(&n, &v)
            {
                return Ok(p);
            }
            if !self.filter.prototypes {
                return Err(format!(
                    "{}: the library has no part {n}; use rapid prototype parts",
                    it.label
                ));
            }
        } else if !prototype_chosen && !self.filter.prototypes {
            return Err(format!(
                "{}: the source names no part; use rapid prototype parts",
                it.label
            ));
        }
        let ribbon = own == Some(Setting::Ribbon);
        let (cs, number) = match &it.kind {
            Kind::Cable(f) => {
                let ks = self.conductors(&f.key());
                (
                    prototype_cable(&self.doc, f, &ks, ribbon)?,
                    prototype_number(&f.key()),
                )
            }
            Kind::Function(f) => {
                let t = it.item_type(&self.doc).ok_or_else(|| {
                    format!("{}: its product group has no harness counterpart", it.label)
                })?;
                (
                    prototype(&self.doc, f, t, ribbon)?,
                    prototype_number(&f.key()),
                )
            }
            Kind::Connection(k) => {
                let number = prototype_number(&hh::wire_name(k));
                (self.prototype_wire(k, &number)?, number)
            }
            _ => return Err(format!("{} is placed as its library part", it.label)),
        };
        self.apply(cs);
        crate::part_reference::stored(&self.doc, &number, "")
            .cloned()
            .ok_or_else(|| "The rapid prototype could not be made".into())
    }

    fn prototype_wire(&self, k: &FileConnection, number: &str) -> Result<Vec<Change>, String> {
        if crate::part_reference::stored(&self.doc, number, "").is_some() {
            return Ok(Vec::new());
        }
        let (id, mut out) = crate::harness_prototypes::new_part(&self.doc, number, ItemType::Wire)?;
        if let Some(s) = section(k) {
            out.push(Change::set(id, pn::CROSS_SECTION_KEY, Value::Dec(s)));
        }
        if let Some(c) = k.properties.get(CONNECTION_KEYS[1]) {
            out.push(Change::set(
                id,
                crate::harness_special::COLOR_KEY,
                Value::Text(c.clone()),
            ));
        }
        Ok(out)
    }

    /// Puts object `id` in the harness and cable unit the source names (HWS-032, HPRJ-091),
    /// made when the document lacks them, and out of any other.
    fn join(&mut self, id: ObjectId, harness: &str, unit: &str) -> Result<(), String> {
        if !harness.is_empty() {
            let h = self.harness(harness);
            self.apply(vec![Change::set(
                id,
                hg::MEMBER_KEY,
                Value::Text(h.0.to_string()),
            )]);
        }
        if !unit.is_empty() {
            let (u, made) = cu::ensure(&self.doc, self.document, unit);
            let fresh = !made.is_empty();
            self.apply(made);
            if fresh {
                self.describe(u, unit, true);
            }
            if let Some(now) = cu::unit_of(&self.doc, self.document, id).filter(|x| *x != u) {
                let c = cu::remove(&self.doc, now, &[id])?;
                self.apply(vec![c]);
            }
            let c = cu::add(&self.doc, self.document, u, &[id])?;
            self.apply(vec![c]);
        }
        Ok(())
    }

    fn harness(&mut self, name: &str) -> ObjectId {
        let (h, made) = hg::ensure(&self.doc, self.document, name);
        let fresh = !made.is_empty();
        self.apply(made);
        if fresh {
            self.describe(h, name, false);
        }
        h
    }

    /// A harness or cable unit made for the source has its part number and description, and
    /// goes back to it (HWS-046).
    fn describe(&mut self, id: ObjectId, name: &str, unit: bool) {
        let mut cs = vec![Change::set(
            id,
            crate::harness_schematic_export::EXPORT_KEY,
            Value::Bool(true),
        )];
        cs.extend(group_data(self.source, id, name, unit));
        self.apply(cs);
    }

    /// What item `key` needs before it is placed.
    pub fn need(&self, key: &str) -> Result<Need, String> {
        let it = self.item(key)?;
        Ok(match &it.kind {
            Kind::Function(f) if empty_box(f) => Need::Nothing,
            Kind::Function(_) | Kind::Strip(_) => Need::Points(1),
            Kind::Connection(_) | Kind::Object(_) => Need::Nothing,
            Kind::Cable(f) => {
                let known = self.cable_ends(&f.key());
                Need::Points(known.iter().filter(|e| e.is_none()).count())
            }
            Kind::Accessory(a) => {
                if setting(&self.doc, self.document, &it) != Some(Setting::Graphical) {
                    return Ok(Need::Nothing);
                }
                let t = hh::part_type(&self.doc, &a.part);
                let on_path = t.is_some_and(|t| {
                    pt::is_protection(t) || matches!(t, ItemType::Label | ItemType::CableTie)
                });
                if on_path {
                    let owner = matches!(a.on, On::Object)
                        .then(|| self.object(&a.owner))
                        .flatten();
                    Need::Path(owner)
                } else {
                    Need::Points(1)
                }
            }
        })
    }

    /// What is placed for item `key`.
    pub fn object(&self, key: &str) -> Option<ObjectId> {
        self.items()
            .into_iter()
            .find(|i| i.key == key)
            .and_then(|i| i.object)
    }

    /// The pins the conductors of cable `cable` go to on each side, a side none of whose
    /// devices are placed empty; and the middle of each.
    fn cable_ends(&self, cable: &str) -> [Option<Vec<End>>; 2] {
        let ks = self.conductors(cable);
        // The cable runs from the devices of its first conductor's source: a conductor drawn
        // the other way round is turned.
        let from: BTreeSet<&str> = ks
            .first()
            .map(|k| k.source.dt.as_str())
            .into_iter()
            .collect();
        let mut sides: [Vec<&FileEnd>; 2] = Default::default();
        for k in &ks {
            let turned =
                !from.contains(k.source.dt.as_str()) && from.contains(k.target.dt.as_str());
            let (a, b) = if turned {
                (&k.target, &k.source)
            } else {
                (&k.source, &k.target)
            };
            sides[0].push(a);
            sides[1].push(b);
        }
        let placed = self.now();
        sides.map(|ends| {
            let on: Vec<End> = ends.into_iter().filter_map(|e| placed.end(e)).collect();
            (!on.is_empty()).then_some(on)
        })
    }

    /// Places item `key` (HWS-043's Place) with what the user gave, then what comes with it:
    /// its accessories without graphics.
    pub fn place(&mut self, key: &str, given: &Given) -> Result<ObjectId, String> {
        let it = self.item(key)?;
        if it.object.is_some() && !matches!(it.kind, Kind::Strip(_)) {
            return Err(format!("{} is placed", it.label));
        }
        let id = match &it.kind {
            Kind::Function(f) => self.function(&it, f, given)?,
            Kind::Strip(name) => self.strip(name, given)?,
            Kind::Cable(f) => self.cable(&it, f, given)?,
            Kind::Connection(k) => self.connection(&it, k)?,
            Kind::Accessory(a) => self.accessory(&it, a, given)?,
            Kind::Object(_) => return Err(format!("{} is placed", it.label)),
        };
        self.touched.insert(it.key.clone());
        self.placed.push(id);
        self.follow();
        Ok(id)
    }

    fn function(&mut self, it: &Item, f: &Function, given: &Given) -> Result<ObjectId, String> {
        if let Some(kind) = hh::box_kind(&f.file).filter(|_| empty_box(f)) {
            return Ok(self.boxed(kind, it, None));
        }
        let to = *given.at.first().ok_or("Choose where the part goes")?;
        let part = self.part_for(it)?;
        let (id, cs) = hn::place(&self.doc, self.document, &part, to)?;
        self.apply(cs);
        self.settle(id, it, f)?;
        Ok(id)
    }

    /// The parts a layout space placed, `ids`, get what the source says of them, as those
    /// placed from the hub do (HWS-051).
    pub fn settle_layout(&mut self, ids: &[ObjectId]) {
        for it in self.items() {
            if let (Some(id), Kind::Function(f)) = (it.object.filter(|o| ids.contains(o)), &it.kind)
                && self.settle(id, &it, f).is_ok()
            {
                self.touched.insert(it.key.clone());
            }
        }
        self.follow();
    }

    /// Placement `id` is item `it`: its name, function text, harness, cable unit and strip.
    fn settle(&mut self, id: ObjectId, it: &Item, f: &Function) -> Result<(), String> {
        let mut cs = vec![
            Change::set(id, hd::NAME_KEY, Value::Text(it.key.clone())),
            Change::set(id, hh::PLACEMENT_SOURCE_KEY, Value::Text(it.key.clone())),
        ];
        // HDOC-052, HWS-046: the reports name the function text the electrical project gave it.
        if !f.file.text.is_empty() {
            cs.push(Change::set(
                id,
                crate::harness_report_cells::FUNCTION_TEXT_KEY,
                Value::Text(f.file.text.clone()),
            ));
        }
        self.apply(cs);
        self.join(id, &it.harness, &it.unit)?;
        if let Some(name) = &f.strip {
            self.add_to_strip(id, name, f.position())?;
        }
        match hh::box_kind(&f.file) {
            Some(kind) => {
                self.boxed(kind, it, Some(id));
            }
            None => self.box_up(id),
        }
        Ok(())
    }

    /// The box of item `it` (HWS-031), made when the document lacks it: around its main part
    /// `main` and what is placed of its devices, in the box it is in itself.
    fn boxed(&mut self, kind: bx::Kind, it: &Item, main: Option<ObjectId>) -> ObjectId {
        let there = self.now().of_class(bx::CLASS, &it.key).map(|b| b.id);
        let b = there.unwrap_or_else(|| {
            let (b, made) = bx::create(&self.doc, self.document, kind);
            let text = || Value::Text(it.key.clone());
            self.apply(vec![
                made,
                Change::set(b, hd::NAME_KEY, text()),
                Change::set(b, bx::SOURCE_KEY, text()),
            ]);
            b
        });
        if let Some(m) = main
            && self
                .doc
                .get(m)
                .is_some_and(|o| bx::admits(hd::item_type(o)) && o.text(bx::IN_KEY).is_empty())
        {
            let text = || Value::Text(b.0.to_string());
            self.apply(vec![
                Change::set(m, bx::IN_KEY, text()),
                Change::set(m, bx::MAIN_OF_KEY, text()),
            ]);
        }
        let inside: Vec<ObjectId> = self
            .doc
            .children(self.document)
            .filter(|o| matches!(o.class.as_str(), hd::PLACEMENT_CLASS | bx::CLASS))
            .filter(|o| within(hh::source_key(o), &it.key))
            .map(|o| o.id)
            .collect();
        for id in inside {
            self.box_up(id);
        }
        self.box_up(b);
        b
    }

    /// Object `id` goes into the nearest box around its device tag, unless it is in one.
    fn box_up(&mut self, id: ObjectId) {
        let Some(o) = self.doc.get(id) else { return };
        let key = hh::source_key(o);
        let around = bx::boxes(&self.doc, self.document)
            .into_iter()
            .filter(|b| within(key, hh::source_key(b)))
            .max_by_key(|b| hh::source_key(b).len())
            .map(|b| b.id);
        // What cannot be in a box, or was put in another, stays where it is.
        if let Some(b) = around
            && let Ok(cs) = bx::add(&self.doc, b, &[id])
        {
            self.apply(cs);
        }
    }

    /// Terminal `id` in the strip named `name` (HWS-035, HWS-046), at the device position the
    /// source gives it.
    fn add_to_strip(&mut self, id: ObjectId, name: &str, position: &str) -> Result<(), String> {
        let there = ts::strips(&self.doc, self.document)
            .into_iter()
            .find(|s| s.text(hd::NAME_KEY) == name)
            .map(|s| s.id);
        let s = match there {
            Some(s) => s,
            None => {
                let (s, c) = ts::create(&self.doc, self.document, Some(name))?;
                self.apply(vec![c]);
                s
            }
        };
        let cs = ts::add(&self.doc, self.document, s, &[id])?;
        self.apply(cs);
        if let Some(n) = position.trim().parse().ok().filter(|n| *n > 0) {
            let c = ts::set_device_position(&self.doc, id, n)?;
            self.apply(vec![c]);
        }
        Ok(())
    }

    /// The terminals of strip `name` that are not placed yet, in a row from the point given,
    /// each beside the one before it.
    fn strip(&mut self, name: &str, given: &Given) -> Result<ObjectId, String> {
        let mut to = *given.at.first().ok_or("Choose where the strip goes")?;
        let open: Vec<Item> = self
            .items()
            .into_iter()
            .filter(|i| {
                i.object.is_none()
                    && !self.left_out(&i.key)
                    && matches!(&i.kind, Kind::Function(f) if f.strip.as_deref() == Some(name))
            })
            .collect();
        for it in &open {
            let Kind::Function(f) = &it.kind else {
                continue;
            };
            let id = self.function(it, f, &Given::point(to))?;
            self.touched.insert(it.key.clone());
            let step = self
                .doc
                .get(id)
                .and_then(|o| {
                    let (n, v) = hh::part_of(o);
                    crate::part_reference::stored(&self.doc, n, v)
                })
                .and_then(|p| crate::harness_part_logic::strip_width(&self.doc, p.id))
                .filter(|w| *w > 0.0)
                .unwrap_or(ts::ACCESSORY_STEP);
            to = beside(to, step);
        }
        ts::strips(&self.doc, self.document)
            .into_iter()
            .find(|s| s.text(hd::NAME_KEY) == name)
            .map(|s| s.id)
            .ok_or_else(|| "The strip's terminals are excluded".into())
    }

    /// A cable (HWS-047) at the end-point distance from the devices it connects, from the
    /// points given where those are not placed; its conductors wait for their pins.
    fn cable(&mut self, it: &Item, f: &Function, given: &Given) -> Result<ObjectId, String> {
        let part = self.part_for(it)?;
        let (number, variant) = (
            parts::Part(&part).number().to_string(),
            parts::Part(&part).variant().to_string(),
        );
        let ends = self.cable_ends(&f.key());
        let mut free = given.at.iter();
        let mut spots: Vec<([f64; 3], Option<Vec<End>>)> = Vec::new();
        for e in ends {
            let at = match &e {
                Some(on) => {
                    let p: Vec<[f64; 3]> = on
                        .iter()
                        .filter_map(|e| hpa::end_position(&self.doc, *e))
                        .collect();
                    middle(&p).ok_or("The cable's devices have no place")?
                }
                None => {
                    let to = *free.next().ok_or("Choose where the cable ends")?;
                    let t = hn::pose(&self.doc, to, &hn::Hold::default())?.t;
                    [t.x, t.y, t.z]
                }
            };
            spots.push((at, e));
        }
        let d = distance(&self.doc, self.document);
        let end = |k: usize| {
            let (at, on) = &spots[k];
            match on.as_ref().and_then(|v| v.first()) {
                Some(e) => self.leaving(*e, *at, spots[1 - k].0, d),
                None => *at,
            }
        };
        let (a, b) = (end(0), end(1));
        // Mapped end objects belong to the part: the cable brings them itself (HPRT-022).
        let mapped = [EndSide::A, EndSide::B]
            .iter()
            .any(|s| crate::harness_cable_map::end_object(&part, *s).is_some());
        let (id, cs) = if mapped {
            for s in [EndSide::A, EndSide::B] {
                if let Some((n, v)) = crate::harness_cable_map::end_object(&part, s) {
                    self.stored(&n, &v);
                }
            }
            let (id, _, cs) = crate::harness_cable_map::place_mapped(
                &self.doc,
                self.document,
                &number,
                &variant,
                &crate::harness_cable_map::Way {
                    start: End::Free(a),
                    points: &[],
                    end: End::Free(b),
                    first: EndSide::A,
                },
            )?;
            (id, cs)
        } else {
            hcp::place(
                &self.doc,
                self.document,
                &number,
                &variant,
                End::Free(a),
                &[],
                End::Free(b),
                true,
            )?
        };
        self.apply(cs);
        self.apply(vec![
            Change::set(id, hd::NAME_KEY, Value::Text(it.key.clone())),
            Change::set(id, hh::PATH_SOURCE_KEY, Value::Text(it.key.clone())),
        ]);
        self.join(id, &it.harness, &it.unit)?;
        self.touched.insert(it.key.clone());
        // HWS-047: the wires connect by themselves, whatever Auto place connections says.
        for w in self.items() {
            if w.parent.as_deref() == Some(&it.key)
                && w.state == State::Ready
                && !self.left_out(&w.key)
                && let Kind::Connection(k) = &w.kind
            {
                self.connection(&w, k)?;
                self.touched.insert(w.key.clone());
            }
        }
        Ok(id)
    }

    /// Where a path leaves end `e` at `at`, `d` from it (HWS-047): along the pin in a
    /// workspace, towards the opposite object on a workdesk. A path too short for both ends
    /// stays at the pin.
    fn leaving(&self, e: End, at: [f64; 3], other: [f64; 3], d: f64) -> [f64; 3] {
        let Some((to, _)) = towards(at, other).filter(|(_, l)| *l > 2.0 * d) else {
            return at;
        };
        let along_pin = || {
            let End::Pin { placement, pin } = e else {
                return None;
            };
            facing(&self.doc, self.doc.get(placement)?, self.doc.get(pin)?)
        };
        let u = if crate::harness_workdesk::is_workdesk(&self.doc, self.document) {
            to
        } else {
            along_pin().unwrap_or(to)
        };
        along(at, u, d)
    }

    fn connection(&mut self, it: &Item, k: &FileConnection) -> Result<ObjectId, String> {
        let placed = self.now();
        let end = |e: &FileEnd| {
            placed.end(e).ok_or_else(|| {
                if self
                    .source
                    .function(&e.dt)
                    .is_some_and(|f| placed.placement(&f.key()).is_some())
                {
                    format!("{} has no pin {}", e.dt, e.point)
                } else {
                    format!("{} is not placed", e.dt)
                }
            })
        };
        let (a, b) = (end(&k.source)?, end(&k.target)?);
        let id = match &it.parent {
            Some(cable) => {
                let cable = self
                    .object(cable)
                    .ok_or_else(|| format!("{cable} is not placed"))?;
                self.conductor(it, k, cable, a, b)?
            }
            None => {
                let part = match it.part() {
                    None if chosen(&self.doc, self.document, it).is_none() => None,
                    _ => self.part_for(it).map(Some).or_else(|e| {
                        // A wire is placed without its part too: the hub then offers Replace.
                        if it.part().is_some() {
                            Ok(None)
                        } else {
                            Err(e)
                        }
                    })?,
                };
                self.wire(k, part.as_ref(), a, b)?
            }
        };
        self.apply(vec![Change::set(
            id,
            hh::PATH_SOURCE_KEY,
            Value::Text(it.key.clone()),
        )]);
        self.join(id, &it.harness, &it.unit)?;
        Ok(id)
    }

    fn wire(
        &mut self,
        k: &FileConnection,
        part: Option<&Object>,
        a: End,
        b: End,
    ) -> Result<ObjectId, String> {
        let position = |e| hpa::end_position(&self.doc, e).ok_or("The pin has no place");
        let (pa, pb) = (position(a)?, position(b)?);
        let d = distance(&self.doc, self.document);
        let mut draft = Draft::new(PathKind::Wire, Default::default());
        draft.start = Some(a);
        let points = [self.leaving(a, pa, pb, d), self.leaving(b, pb, pa, d)];
        if points != [pa, pb] {
            draft.points = points.to_vec();
        }
        let of = part.map(|p| {
            let p = parts::Part(p);
            (p.number().to_string(), p.variant().to_string())
        });
        let of = of.as_ref().map(|(n, v)| (n.as_str(), v.as_str()));
        let (id, cs) = hpa::finish(&self.doc, self.document, &draft, b, of)?;
        self.apply(cs);
        self.hold(id);
        // Without a designation of its own a wire keeps the number the document gave it.
        if let Some(name) = conductor_name(k) {
            self.apply(vec![Change::set(id, hd::NAME_KEY, Value::Text(name))]);
        }
        Ok(id)
    }

    /// The first and last control points of path `id` move with the devices a layout space
    /// placed at its ends (HWS-051).
    fn hold(&mut self, id: ObjectId) {
        let Some(path) = self.doc.get(id) else {
            return;
        };
        let ends = [EndSide::A, EndSide::B].map(|s| hpa::end(path, s));
        let points = hpa::control_points(&self.doc, id);
        let near = [points.first(), points.last()].map(|p| p.map(|p| p.id));
        if near[0] == near[1] {
            return;
        }
        for (end, point) in ends.into_iter().zip(near) {
            let (End::Pin { placement, .. }, Some(point)) = (end, point) else {
                continue;
            };
            let from_layout = self
                .doc
                .get(placement)
                .is_some_and(|o| !o.text(pl::SPACE_KEY).is_empty());
            if from_layout
                && let Ok(cs) = crate::harness_manipulate::add_constraints(
                    &self.doc,
                    self.document,
                    placement,
                    &[point],
                    crate::harness_manipulate::SIMPLE,
                    0.0,
                )
            {
                self.apply(cs);
            }
        }
    }

    /// The conductor of cable `cable` for connection `k`, on its pins: the one of that name,
    /// else of that colour, else the first that is free.
    fn conductor(
        &mut self,
        it: &Item,
        k: &FileConnection,
        cable: ObjectId,
        a: End,
        b: End,
    ) -> Result<ObjectId, String> {
        let free: Vec<&Object> = hcp::content(&self.doc, self.document, cable)
            .into_iter()
            .filter(|c| hcp::conductor(&self.doc, c) && hh::source_key(c).is_empty())
            .collect();
        let get = |key: usize| {
            k.properties
                .get(CONNECTION_KEYS[key])
                .map_or("", |t| t.trim())
        };
        let (name, colour) = (get(0), get(1));
        // The names another connection of the cable has are kept for it.
        let ks = self.conductors(&k.cable);
        let kept = |c: &Object| {
            ks.iter()
                .any(|x| *x != k && conductor_name(x).as_deref() == Some(c.text(hd::NAME_KEY)))
        };
        let w = free
            .iter()
            .find(|c| !name.is_empty() && c.text(hd::NAME_KEY) == name)
            .or_else(|| {
                free.iter().find(|c| {
                    !colour.is_empty()
                        && [hd::NAME_KEY, hpa::COLOR_KEY]
                            .iter()
                            .any(|p| c.text(p) == colour)
                })
            })
            .or_else(|| free.iter().find(|c| !kept(c)))
            .or(free.first())
            .ok_or_else(|| format!("{}: the cable has no free wire", it.label))?;
        let id = w.id;
        let mut cs = Vec::new();
        if hcp::latent(w) {
            cs.push(Change::set(id, hcp::LATENT_KEY, Value::Bool(false)));
        }
        // The conductor runs the way the cable does.
        let turned = self.doc.get(cable).is_some_and(|c| {
            let p = |e| hpa::end_position(&self.doc, e);
            let ends = (p(hpa::end(c, EndSide::A)), p(a), p(b));
            matches!(ends, (Some(start), Some(pa), Some(pb))
                if towards(start, pb).map_or(0.0, |x| x.1) < towards(start, pa).map_or(0.0, |x| x.1))
        });
        let (a, b) = if turned { (b, a) } else { (a, b) };
        cs.extend(hpa::end_changes(id, EndSide::A, a));
        cs.extend(hpa::end_changes(id, EndSide::B, b));
        if let Some(name) = conductor_name(k) {
            cs.push(Change::set(id, hd::NAME_KEY, Value::Text(name)));
        }
        self.apply(cs);
        self.hold(id);
        Ok(id)
    }

    fn accessory(&mut self, it: &Item, a: &Accessory, given: &Given) -> Result<ObjectId, String> {
        let (n, v) = (a.part.part.clone(), a.part.variant.clone());
        let part = self
            .stored(&n, &v)
            .ok_or_else(|| format!("{n} is not in the library"))?;
        let t = hl::item_type(&part);
        let amount = match a.part.length {
            Some(mm) => format!("{mm} mm"),
            None => a.part.count.to_string(),
        };
        let owner = match &a.on {
            On::Group { cable_unit: false } => self.harness(&it.harness),
            On::Group { cable_unit: true } => {
                let (u, made) = cu::ensure(&self.doc, self.document, &it.unit);
                self.apply(made);
                u
            }
            _ => self
                .object(&a.owner)
                .ok_or_else(|| format!("{} is not placed", a.owner))?,
        };
        let (doc, document) = (&self.doc, self.document);
        let host = doc.get(owner).ok_or("No such object")?;
        let (id, cs) = match &a.on {
            On::Pin(d) => {
                let pin = self
                    .now()
                    .pin(host, d)
                    .ok_or_else(|| format!("{} has no pin {d}", a.owner))?
                    .id;
                let one = |(id, c)| (id, vec![c]);
                match t {
                    Some(ItemType::CavitySeal) => one(at::place_on_pin(
                        doc,
                        document,
                        at::Kind::Seal,
                        owner,
                        Some(pin),
                        &n,
                        &v,
                    )?),
                    Some(ItemType::CavityPlug) => one(at::place_on_pin(
                        doc,
                        document,
                        at::Kind::Plug,
                        owner,
                        Some(pin),
                        &n,
                        &v,
                    )?),
                    Some(ItemType::WireTerminal) => {
                        one(at::place_terminal_at(doc, document, owner, pin, &n, &v)?)
                    }
                    _ => one(ac::attach(
                        doc,
                        document,
                        (owner, Some(pin)),
                        &n,
                        &v,
                        &amount,
                    )?),
                }
            }
            On::End(role) => {
                let Some(k) = self.connection_of(&a.owner) else {
                    return Err(format!("{} is not placed", a.owner));
                };
                let forward = self.now().runs(host, k) != Some(EndSide::B);
                let side = if (*role == Role::Target) == forward {
                    EndSide::B
                } else {
                    EndSide::A
                };
                let (id, c) = if t == Some(ItemType::WireTerminal) {
                    at::place_terminal_on_end(doc, document, owner, side, &n, &v)?
                } else {
                    ac::attach(doc, document, (owner, None), &n, &v, &amount)?
                };
                (id, vec![c])
            }
            On::Object | On::Group { .. } => {
                let shown = setting(doc, document, it) == Some(Setting::Graphical);
                if t == Some(ItemType::MultipleSeal) {
                    let (id, c) = at::place_multiple_seal(doc, document, owner, &n, &v)?;
                    (id, vec![c])
                } else if !shown {
                    let (id, c) = ac::attach(doc, document, (owner, None), &n, &v, &amount)?;
                    (id, vec![c])
                } else if t.is_some_and(pt::is_protection) {
                    let (on, _) = given.on.ok_or("Choose the bundle it goes on")?;
                    let (id, c) = pt::place(doc, document, &part, on)?;
                    (id, vec![c])
                } else if matches!(t, Some(ItemType::Label | ItemType::CableTie)) {
                    let (on, p) = given.on.ok_or("Choose the path it goes on")?;
                    if matches!(a.on, On::Object) && on != owner {
                        return Err(format!("It goes on {}", a.owner));
                    }
                    ties::place_at(doc, document, &part, on, v3(p[0], p[1], p[2]))?
                } else {
                    let to = *given.at.first().ok_or("Choose where the part goes")?;
                    let (id, mut cs) = hn::place(doc, document, &part, to)?;
                    // A harness is no place to move with: its accessories stand alone.
                    if matches!(a.on, On::Object) {
                        cs.push(Change::set(
                            id,
                            ac::HOST_KEY,
                            Value::Text(owner.0.to_string()),
                        ));
                    }
                    (id, cs)
                }
            }
        };
        self.apply(cs);
        let class = self.doc.get(id).map_or(String::new(), |o| o.class.clone());
        if let Some(key) = hh::source_key_of(&class) {
            self.apply(vec![Change::set(id, key, Value::Text(it.key.clone()))]);
        }
        if class == hd::PLACEMENT_CLASS {
            self.join(id, &it.harness, &it.unit)?;
        } else if !it.harness.is_empty() {
            self.join(id, &it.harness, "")?;
        }
        Ok(id)
    }

    fn connection_of(&self, key: &str) -> Option<&'a FileConnection> {
        self.source
            .connections
            .iter()
            .find(|k| hh::connection_key(&k.source, &k.target) == key)
    }

    /// Whether item `key`, or what it is under, is excluded or marked for deletion (HWS-043).
    fn left_out(&self, key: &str) -> bool {
        self.marks(&self.items()).leave_out(key)
    }

    /// The accessories without graphics of what this run placed (HWS-048); a seal once its
    /// pin has its wire. One that cannot be placed stays in the hub as it is.
    fn follow(&mut self) {
        let items = self.items();
        let marks = self.marks(&items);
        // A wire brings the seals of the pins it goes to.
        let mut owners = self.touched.clone();
        let mut sealed: BTreeSet<(String, String)> = BTreeSet::new();
        for i in items.iter().filter(|i| self.touched.contains(&i.key)) {
            if let Kind::Connection(k) = &i.kind {
                for e in [&k.source, &k.target] {
                    sealed.insert((e.dt.clone(), e.point.clone()));
                }
            }
        }
        owners.retain(|k| !k.is_empty());
        for i in &items {
            let Kind::Accessory(a) = &i.kind else {
                continue;
            };
            let on_wired_pin =
                matches!(&a.on, On::Pin(p) if sealed.contains(&(a.owner.clone(), p.clone())));
            if i.state != State::Ready
                || matches!(a.on, On::Group { .. })
                || !(owners.contains(&a.owner) || on_wired_pin)
                || setting(&self.doc, self.document, i) != Some(Setting::NonGraphical)
                || marks.leave_out(&i.key)
            {
                continue;
            }
            // What fails leaves the document as it was: nothing is applied before the checks.
            if self.accessory(i, a, &Given::default()).is_ok() {
                self.touched.insert(i.key.clone());
            }
        }
    }

    /// Auto place connections (HWS-047): the wires whose ends are placed, and the cables all of
    /// whose devices are, but for shielded ones, which are placed by hand.
    pub fn auto_place(&mut self) {
        let mut done: BTreeSet<String> = BTreeSet::new();
        let items = self.items();
        let marks = self.marks(&items);
        for it in items.iter().filter(|i| i.object.is_none()) {
            let Kind::Cable(f) = &it.kind else { continue };
            let ks = self.conductors(&f.key());
            let now = self.now();
            let placed = |e: &FileEnd| now.end(e).is_some();
            if ks.is_empty()
                || !ks.iter().all(|k| placed(&k.source) && placed(&k.target))
                || marks.leave_out(&it.key)
            {
                continue;
            }
            let Ok(part) = self.part_for(it) else {
                continue;
            };
            if shielded(&self.doc, part.id) {
                continue;
            }
            if self.cable(it, f, &Given::default()).is_ok() {
                done.insert(it.key.clone());
            }
        }
        let items = self.items();
        let marks = self.marks(&items);
        for it in items.iter().filter(|i| i.state == State::Ready) {
            let Kind::Connection(k) = &it.kind else {
                continue;
            };
            if marks.leave_out(&it.key) {
                continue;
            }
            if self.connection(it, k).is_ok() {
                done.insert(it.key.clone());
            }
        }
        self.touched.extend(done);
        self.follow();
    }

    /// Replace (HWS-043): what is placed for `key` becomes the source's part, under Replace's
    /// rules.
    pub fn replace(&mut self, key: &str) -> Result<(), String> {
        let it = self.item(key)?;
        let id = it.object.ok_or("The item is not placed")?;
        let (n, v) = it.part().ok_or("The source names no part")?;
        let part = self
            .stored(n, v)
            .ok_or_else(|| format!("{n} is not in the project"))?;
        let o = self.doc.get(id).ok_or("No such object")?;
        // HWS-043: the parts of a prefabricated cable go and come with it.
        if !o.text(crate::harness_cable_map::PREFAB_KEY).is_empty() {
            return Err("A prefabricated cable is replaced as a whole".into());
        }
        let class = o.class.clone();
        let cable = hcp::cable_of(o) == Some(id);
        let cs = if class == hd::PLACEMENT_CLASS || cable {
            crate::harness_replace::replace(&self.doc, self.document, id, &part)
                .map_err(|m| m.join(", "))?
        } else {
            let (pn_key, v_key) = hh::part_keys(&class);
            vec![
                Change::set(id, pn_key, Value::Text(n.into())),
                Change::set(id, v_key, Value::Text(v.into())),
            ]
        };
        self.apply(cs);
        Ok(())
    }

    /// Reconnect (HWS-043): a wire's ends on the source's pins again.
    pub fn reconnect(&mut self, key: &str) -> Result<(), String> {
        let it = self.item(key)?;
        let (Some(id), Kind::Connection(k)) = (it.object, &it.kind) else {
            return Err("Only a placed connection is reconnected".into());
        };
        let now = self.now();
        let end = |e: &FileEnd| {
            now.end(e)
                .ok_or_else(|| format!("{}:{} is not placed", e.dt, e.point))
        };
        let mut cs = hpa::end_changes(id, EndSide::A, end(&k.source)?);
        cs.extend(hpa::end_changes(id, EndSide::B, end(&k.target)?));
        self.apply(cs);
        Ok(())
    }

    /// Delete (HWS-043): what is placed for `key`, which the source has no more.
    pub fn delete(&mut self, key: &str) -> Result<(), String> {
        let id = self.object(key).ok_or("The item is not placed")?;
        let main_of = self.doc.get(id).map_or("", |o| o.text(bx::MAIN_OF_KEY));
        let id = ObjectId::parse(main_of).unwrap_or(id);
        let cs = crate::harness_delete::delete(&self.doc, self.document, &[id]);
        self.apply(cs);
        Ok(())
    }

    /// Reposition (HWS-043): back where the layout space has it.
    pub fn reposition(&mut self, key: &str) -> Result<(), String> {
        let it = self.item(key)?;
        let o = it
            .object
            .and_then(|id| self.doc.get(id))
            .ok_or("The item is not placed")?;
        let t = pl::layout_place(&self.doc, self.document, &self.source.layout, o)
            .ok_or("No layout space places it")?;
        self.apply(pl::move_to(o.id, &t));
        Ok(())
    }

    /// Puts right what `m` says of placed item `key` (HWS-043): under the item the source has it
    /// under, or in the source's harness or cable unit.
    pub fn put_right(&mut self, key: &str, m: Misplaced) -> Result<(), String> {
        let it = self.item(key)?;
        let id = it.object.ok_or("The item is not placed")?;
        match m {
            Misplaced::WireHarness => self.join(id, &it.harness, ""),
            Misplaced::CableUnit => self.join(id, "", &it.unit),
            Misplaced::Nesting => {
                let o = self.doc.get(id).ok_or("No such object")?;
                // A conductor stays in its cable, as a free wire of it; anything else is made
                // anew where it belongs.
                let cs = if ObjectId::parse(o.text(hcp::CABLE_KEY)).is_some() {
                    let mut cs = hcp::deactivate(&self.doc, o)?;
                    cs.push(Change::set(
                        id,
                        hh::PATH_SOURCE_KEY,
                        Value::Text(String::new()),
                    ));
                    cs
                } else {
                    crate::harness_delete::delete(&self.doc, self.document, &[id])
                };
                self.apply(cs);
                match &it.kind {
                    Kind::Connection(k) => self.connection(&it, k).map(drop),
                    Kind::Accessory(a) => self.accessory(&it, a, &Given::default()).map(drop),
                    _ => Err(format!("{} is under nothing", it.label)),
                }
            }
        }
    }
}

/// The changes giving harness or cable unit `id` the part number and description the source has
/// for it (HWS-046).
pub fn group_data(source: &Source, id: ObjectId, name: &str, unit: bool) -> Vec<Change> {
    let Some(g) = source
        .groups
        .iter()
        .find(|g| g.cable_unit == unit && g.name == name)
    else {
        return Vec::new();
    };
    let keys = if unit {
        [cu::PART_KEY, cu::DESCRIPTION_KEY]
    } else {
        [hg::PART_KEY, hg::DESCRIPTION_KEY]
    };
    keys.into_iter()
        .zip([&g.part, &g.description])
        .filter(|(_, v)| !v.is_empty())
        .map(|(k, v)| Change::set(id, k, Value::Text(v.clone())))
        .collect()
}

/// Whether the device tag `key` is inside that of the box `of`.
fn within(key: &str, of: &str) -> bool {
    !of.is_empty()
        && key
            .strip_prefix(of)
            .is_some_and(|rest| rest.starts_with('-'))
}

/// Whether `f` is a box without a part or connection points: it only holds others.
fn empty_box(f: &Function) -> bool {
    hh::box_kind(&f.file).is_some() && f.file.part.is_empty() && f.file.points.is_empty()
}

/// The place `step` mm beside `to` in the document's X.
fn beside(to: At, step: f64) -> At {
    match to {
        At::Surface {
            on,
            point: [x, y, z],
            normal,
            offset,
        } => At::Surface {
            on,
            point: [x + step, y, z],
            normal,
            offset,
        },
        At::Free([x, y, z]) => At::Free([x + step, y, z]),
        other => other,
    }
}

/// The items Place all on `keys` places, in the order they can be (HWS-043): an item with what
/// is under it; for a cable the devices it connects first. Devices, then cables, then wires,
/// then what goes on them.
pub fn place_all(items: &[Item], keys: &[String]) -> Vec<String> {
    let mut wanted: BTreeSet<&str> = keys.iter().map(String::as_str).collect();
    // What is under an item is listed after it.
    for i in items {
        if i.parent.as_deref().is_some_and(|p| wanted.contains(p)) {
            wanted.insert(&i.key);
        }
    }
    let devices: BTreeSet<String> = items
        .iter()
        .filter(|i| {
            i.parent.as_deref().is_some_and(|p| {
                wanted.contains(p)
                    && items
                        .iter()
                        .any(|c| c.key == p && matches!(c.kind, Kind::Cable(_)))
            })
        })
        .filter_map(|i| match &i.kind {
            Kind::Connection(k) => Some([&k.source, &k.target]),
            _ => None,
        })
        .flatten()
        .flat_map(|e| [e.dt.clone(), format!("{}:{}", e.dt, e.point)])
        .collect();
    let order = |i: &Item| match &i.kind {
        Kind::Strip(_) => 0,
        Kind::Function(_) => 1,
        Kind::Cable(_) => 2,
        Kind::Connection(_) => 3,
        Kind::Accessory(_) => 4,
        Kind::Object(_) => 5,
    };
    let mut out: Vec<&Item> = items
        .iter()
        .filter(|i| i.object.is_none() || matches!(i.kind, Kind::Strip(_)))
        .filter(|i| wanted.contains(i.key.as_str()) || devices.contains(&i.key))
        .filter(|i| i.state != State::Placed && !matches!(i.kind, Kind::Object(_)))
        // A strip whose own row is wanted places its terminals in one go.
        .filter(|i| {
            i.parent
                .as_ref()
                .is_none_or(|p| !p.starts_with("strip:") || !wanted.contains(p.as_str()))
                || !matches!(i.kind, Kind::Function(_))
        })
        .collect();
    out.sort_by_key(|i| order(i));
    out.into_iter().map(|i| i.key.clone()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::harness_exchange::{File, FileFunction};
    use crate::harness_exchange_parts::{FileGroup, FilePart};
    use crate::harness_hub::tests::{PLUG, conn, everything, file, func, project, source};
    use crate::harness_hub::{PATH_SOURCE_KEY, items};

    /// What the user does with the hub of one source.
    struct Desk {
        doc: Document,
        document: ObjectId,
        source: Source,
        filter: Filter,
    }

    impl Desk {
        fn new(f: File) -> Desk {
            let (doc, document) = project();
            Desk {
                doc,
                document,
                source: source(f),
                filter: everything(),
            }
        }

        fn act<T>(&mut self, act: impl FnOnce(&mut Placer) -> T) -> T {
            let mut p = Placer::new(&self.doc, self.document, &self.source, &self.filter, None);
            let r = act(&mut p);
            let cs = p.changes();
            apply_raw(&mut self.doc, cs);
            r
        }

        /// Places `key` at `x` mm, then what goes with it by itself.
        fn place(&mut self, key: &str, x: f64) -> ObjectId {
            self.act(|p| {
                let id = p.place(key, &Given::point(At::Free([x, 0.0, 0.0])));
                p.auto_place();
                id
            })
            .unwrap()
        }

        fn items(&self) -> Vec<Item> {
            items(&self.source, &self.filter, &self.doc, self.document)
        }

        fn item(&self, key: &str) -> Item {
            self.items().into_iter().find(|i| i.key == key).unwrap()
        }

        fn count(&self, s: State) -> usize {
            self.items().iter().filter(|i| i.state == s).count()
        }

        /// Library part `number` of type `t` in the project.
        fn part(&mut self, number: &str, t: ItemType) -> ObjectId {
            let (id, mut cs) = crate::harness_prototypes::new_part(&self.doc, number, t).unwrap();
            cs.push(Change::set(id, hh::PROTOTYPE_KEY, Value::Bool(false)));
            apply_raw(&mut self.doc, cs);
            id
        }
    }

    fn accessory(number: &str, role: Role) -> FilePart {
        FilePart::new(number, "", role)
    }

    #[test]
    fn a_device_box_holds_the_devices_of_its_tag_and_its_part_is_its_main_part() {
        // HWS-031: -K1 is a box with part ECU, -K1-K2 a PLC box in it without one.
        let of = |role| {
            let mut all = crate::function_definitions::library().definitions.iter();
            let d = all.find(|d| d.report == role).unwrap();
            d.key.clone()
        };
        use crate::function_definitions::ReportRole as R;
        let mut ecu = func("=A+B-K1", "H1", ["", "", ""], &["9"]);
        (ecu.definition, ecu.part) = (of(R::DeviceBox), "ECU".into());
        let mut inner = func("=A+B-K1-K2", "H1", ["", "", ""], &[]);
        inner.definition = of(R::PlcBox);
        let mut f = file();
        f.connections.clear();
        f.functions = vec![
            func("=A+B-K1-X1", "H1", PLUG, &["1"]),
            ecu,
            inner,
            func("=A+B-K1-K2-X2", "H1", PLUG, &["1"]),
            func("=A+B-K10", "H1", PLUG, &["1"]),
        ];
        let mut d = Desk::new(f);
        let types = |d: &Desk| hv::values(&d.doc, &d.items(), hv::Criterion::Type);
        assert!(
            !types(&d).contains(&"Device box".to_string()),
            "ECU is not known"
        );
        d.part("ECU", ItemType::Device);
        assert!(types(&d).contains(&"Device box".to_string()));
        let x1 = d.place("=A+B-K1-X1", 0.0);
        assert!(d.doc.get(x1).unwrap().text(bx::IN_KEY).is_empty());
        let main = d.place("=A+B-K1", 50.0);
        let b = bx::box_of(d.doc.get(main).unwrap()).unwrap();
        assert_eq!(bx::main_part(&d.doc, d.document, b), Some(main));
        assert_eq!(bx::part_number(&d.doc, d.document, b), "ECU");
        let inside = |d: &Desk, id| bx::box_of(d.doc.get(id).unwrap());
        assert_eq!(inside(&d, x1), Some(b), "placed before its box");
        assert_eq!(d.item("=A+B-K1").state, State::Placed);
        // The inner box needs no place, and takes the innermost devices.
        assert_eq!(d.act(|p| p.need("=A+B-K1-K2")), Ok(Need::Nothing));
        let inner = d.place("=A+B-K1-K2", 0.0);
        assert_eq!(inside(&d, inner), Some(b));
        let x2 = d.place("=A+B-K1-K2-X2", 80.0);
        assert_eq!(inside(&d, x2), Some(inner));
        let k10 = d.place("=A+B-K10", 90.0);
        assert_eq!(inside(&d, k10), None);
        assert_eq!(
            d.count(State::Placed),
            5,
            "the main part is no item of its own"
        );
        d.act(|p| p.delete("=A+B-K1")).unwrap();
        assert!(d.doc.get(b).is_none() && d.doc.get(main).is_none());
        assert!(d.doc.get(x1).is_some());
    }

    #[test]
    fn a_function_of_a_source_cable_unit_joins_that_unit() {
        // HPRJ-091: units come from the hub, with the data their definition has.
        let mut f = file();
        f.functions[0].cable_unit_name = "U1".into();
        f.functions[1].cable_unit_name = "U1".into();
        f.groups = vec![FileGroup {
            cable_unit: true,
            name: "U1".into(),
            part: "KIT".into(),
            ..FileGroup::default()
        }];
        let mut d = Desk::new(f);
        let a = d.place("=A+B-X1", 0.0);
        let b = d.place("=A+B-X2", 200.0);
        let units = cu::units(&d.doc, d.document);
        assert_eq!(units.len(), 1);
        assert_eq!(units[0].text(hd::NAME_KEY), "U1");
        assert_eq!(units[0].text(cu::PART_KEY), "KIT");
        for x in [a, b] {
            assert_eq!(cu::unit_of(&d.doc, d.document, x), Some(units[0].id));
        }
    }

    #[test]
    fn placing_both_plugs_places_three_wires_at_the_distance() {
        let mut d = Desk::new(file());
        let x1 = d.place("=A+B-X1", 0.0);
        assert_eq!(d.item("=A+B-X1").state, State::Placed);
        // One end placed: nothing to wire yet.
        assert_eq!(d.count(State::PrerequisiteMissing), 3);
        d.place("=A+B-X2", 200.0);
        let it = d.items();
        let wires: Vec<&Item> = it
            .iter()
            .filter(|i| matches!(i.kind, Kind::Connection(_)))
            .collect();
        assert_eq!(wires.len(), 3);
        assert!(wires.iter().all(|w| w.state == State::Placed));
        // T10.10 AC: the first control point sits the end-point distance from the pin.
        let w = d.doc.get(wires[0].object.unwrap()).unwrap();
        let pts = hpa::points(&d.doc, w);
        assert!(((pts[1].at - pts[0].at).length() - DEFAULT_END_DISTANCE).abs() < 1e-9);
        let names: BTreeSet<&str> = d
            .doc
            .children(d.document)
            .filter(|o| o.class == hd::PATH_CLASS)
            .map(|o| o.text(hd::NAME_KEY))
            .collect();
        assert_eq!(names.len(), 3);
        // T10.11: the hub's harness H1 exists and holds the plugs and the wires.
        let h1 = hg::harnesses(&d.doc, d.document)[0];
        assert_eq!(h1.text(hd::NAME_KEY), "H1");
        assert_eq!(hg::members(&d.doc, d.document, h1.id).len(), 5);
        // A connection gone from the source is deleted there; the placement keeps its DT as
        // its name.
        d.source.connections.remove(0);
        assert_eq!(d.count(State::DeletedInSource), 1);
        assert_eq!(d.doc.get(x1).unwrap().text(hd::NAME_KEY), "=A+B-X1");
    }

    #[test]
    fn seals_and_terminals_come_with_the_part_and_its_wires() {
        // HWS-043, HWS-048: a seal only once its pin has a wire.
        let mut f = file();
        f.functions.push(FileFunction {
            terminal: "1".into(),
            accessories: vec![accessory("SEAL", Role::Accessory)],
            ..func("=A+B-X1", "H1", PLUG, &["1"])
        });
        f.functions[0].accessories = vec![accessory("BOOT", Role::Accessory)];
        f.connections[0].accessories = vec![
            accessory("CRIMP", Role::Target),
            accessory("SLEEVE", Role::Accessory),
        ];
        let mut d = Desk::new(f);
        d.part("SEAL", ItemType::CavitySeal);
        d.part("BOOT", ItemType::UserDefinedAccessory);
        d.part("CRIMP", ItemType::WireTerminal);
        d.part("SLEEVE", ItemType::UserDefinedAccessory);
        d.place("=A+B-X1", 0.0);
        let state = |d: &Desk, label: &str| {
            let all = d.items();
            all.iter().find(|i| i.label == label).unwrap().state
        };
        assert_eq!(state(&d, "BOOT"), State::Placed);
        assert_eq!(state(&d, ":1 SEAL"), State::PrerequisiteMissing);
        let x2 = d.place("=A+B-X2", 200.0);
        for l in [":1 SEAL", "CRIMP", "SLEEVE"] {
            assert_eq!(state(&d, l), State::Placed, "{l}");
        }
        // The terminal of the target is on the end at X2.
        let crimp = at::all(&d.doc, d.document)
            .into_iter()
            .find(|a| at::Kind::of(a) == Some(at::Kind::Terminal))
            .unwrap();
        let w = d
            .doc
            .get(ObjectId::parse(crimp.text(at::WIRE_KEY)).unwrap())
            .unwrap();
        let side = if crimp.text(at::SIDE_KEY) == at::side_text(EndSide::A) {
            EndSide::A
        } else {
            EndSide::B
        };
        assert!(matches!(hpa::end(w, side), End::Pin { placement, .. } if placement == x2));
        // An excluded accessory stays out.
        let mut again = Desk::new(File {
            functions: vec![FileFunction {
                accessories: vec![accessory("BOOT", Role::Accessory)],
                ..func("=A+B-X1", "H1", PLUG, &["1"])
            }],
            ..File::default()
        });
        again.part("BOOT", ItemType::UserDefinedAccessory);
        let key = again.items()[1].key.clone();
        let c = hv::set_excluded(&again.doc, again.document, &[key], true);
        apply_raw(&mut again.doc, vec![c]);
        again.place("=A+B-X1", 0.0);
        assert_eq!(state(&again, "BOOT"), State::Ready);
    }

    #[test]
    fn a_cable_connects_its_wires_by_name_and_stands_off_its_devices() {
        // HWS-047.
        let cable = ["electrical_engineering", "cable", "general"];
        let mut f = File {
            functions: vec![
                func("-X1", "H1", PLUG, &["1", "2"]),
                func("-X2", "H1", PLUG, &["1", "2"]),
                func("-W1", "H1", cable, &[]),
            ],
            connections: vec![
                conn(("-X1", "1"), ("-X2", "2"), "H1"),
                conn(("-X2", "1"), ("-X1", "2"), "H1"),
            ],
            ..File::default()
        };
        for (k, colour) in f.connections.iter_mut().zip(["BN", "BU"]) {
            k.cable = "-W1".into();
            k.properties
                .insert(CONNECTION_KEYS[1].into(), colour.into());
        }
        let mut d = Desk::new(f);
        assert!(matches!(d.item("-W1").kind, Kind::Cable(_)));
        d.place("-X1", 0.0);
        assert_eq!(d.item("-W1").object, None);
        d.place("-X2", 300.0);
        let w1 = d.item("-W1").object.expect("placed by itself");
        let pts = hpa::points(&d.doc, d.doc.get(w1).unwrap());
        assert_eq!((pts[0].at.x, pts[1].at.x), (20.0, 280.0));
        for i in d.items().iter().filter(|i| i.parent.is_some()) {
            assert_eq!(i.state, State::Placed);
            let w = d.doc.get(i.object.unwrap()).unwrap();
            assert_eq!(hcp::cable_of(w), Some(w1));
            assert!(["BN", "BU"].contains(&w.text(hd::NAME_KEY)));
        }
        // A wire taken off its pins is put back by Reconnect; the cable by itself is
        // refused twice.
        let key = d
            .items()
            .iter()
            .find(|i| i.parent.is_some())
            .unwrap()
            .key
            .clone();
        let w = d.item(&key).object.unwrap();
        let cs = hcp::free(&d.doc, d.doc.get(w).unwrap(), &[EndSide::A]).unwrap();
        apply_raw(&mut d.doc, cs);
        assert_eq!(d.item(&key).state, State::ConnectionMismatch);
        d.act(|p| p.reconnect(&key)).unwrap();
        assert_eq!(d.item(&key).state, State::Placed);
        assert!(d.act(|p| p.place("-W1", &Given::default())).is_err());
    }

    #[test]
    fn an_empty_cable_is_placed_between_two_points_and_filled_later() {
        let cable = ["electrical_engineering", "cable", "general"];
        let mut f = File {
            functions: vec![
                func("-X1", "H1", PLUG, &["1"]),
                func("-X2", "H1", PLUG, &["1"]),
                func("-W1", "H1", cable, &[]),
            ],
            connections: vec![conn(("-X1", "1"), ("-X2", "1"), "H1")],
            ..File::default()
        };
        f.connections[0].cable = "-W1".into();
        let mut d = Desk::new(f);
        let need = d.act(|p| p.need("-W1")).unwrap();
        assert_eq!(need, Need::Points(2));
        let given = Given {
            at: vec![At::Free([0.0; 3]), At::Free([100.0, 0.0, 0.0])],
            on: None,
        };
        let w1 = d.act(|p| p.place("-W1", &given)).unwrap();
        let wire = |d: &Desk| {
            let w = hcp::content(&d.doc, d.document, w1);
            hcp::latent(w.into_iter().find(|w| hcp::conductor(&d.doc, w)).unwrap())
        };
        assert!(wire(&d));
        d.place("-X1", 0.0);
        d.place("-X2", 100.0);
        assert!(!wire(&d));
        assert_eq!(d.count(State::Placed), 4);
    }

    #[test]
    fn a_strip_is_placed_in_a_row_with_the_sources_positions() {
        // HWS-046.
        let t = |n: &str, at: &str| FileFunction {
            terminal: n.into(),
            definition: crate::plc_import::TERMINAL_DEFINITION.into(),
            properties: [(crate::terminal::POSITION_KEY.to_string(), at.to_string())].into(),
            ..func("-XD1", "H1", ["", "", ""], &["1", "2"])
        };
        let mut f = File {
            functions: vec![t("1", "2"), t("2", "1"), func("-X1", "H1", PLUG, &["1"])],
            ..File::default()
        };
        let mut k = conn(("-X1", "1"), ("-XD1", "2"), "H1");
        k.target.internal = Some(false);
        f.connections.push(k);
        let mut d = Desk::new(f);
        let s = d.place("strip:-XD1", 50.0);
        let all = ts::terminals(&d.doc, d.document, s);
        assert_eq!(all.len(), 2);
        // Terminal 2 has device position 1.
        let first = d.doc.get(all[0]).unwrap();
        assert_eq!(first.text(hd::NAME_KEY), "-XD1:2");
        assert_eq!(hd::position(first), [60.0, 0.0, 0.0]);
        assert_eq!(d.item("strip:-XD1").state, State::Placed);
        // Its external side is its second pin.
        d.place("-X1", 0.0);
        let w = d
            .items()
            .into_iter()
            .find(|i| matches!(i.kind, Kind::Connection(_)))
            .unwrap();
        assert_eq!(w.state, State::Placed);
        let End::Pin { pin, .. } = hpa::end(d.doc.get(w.object.unwrap()).unwrap(), EndSide::B)
        else {
            panic!("on a pin")
        };
        assert_eq!(d.doc.get(pin).unwrap().text(pn::DESIGNATION_KEY), "2");
    }

    #[test]
    fn what_a_harness_holds_goes_back_where_the_source_has_it() {
        // HWS-043: Assign wire harness, Reset nesting, Replace.
        let mut d = Desk::new(file());
        let x1 = d.place("=A+B-X1", 0.0);
        let (h, cs) = hg::ensure(&d.doc, d.document, "H7");
        apply_raw(&mut d.doc, cs);
        let cs = hg::assign(&d.doc, d.document, x1, Some(h), false);
        apply_raw(&mut d.doc, cs);
        assert_eq!(d.item("=A+B-X1").misplaced, [Misplaced::WireHarness]);
        d.act(|p| p.put_right("=A+B-X1", Misplaced::WireHarness))
            .unwrap();
        assert!(d.item("=A+B-X1").misplaced.is_empty());
        // The source names another part.
        d.part("C-2", ItemType::Connector);
        d.source.functions[0].file.part = "C-2".into();
        assert_eq!(
            d.item("=A+B-X1").state,
            State::Placed,
            "a prototype stands for any"
        );
        d.act(|p| p.replace("=A+B-X1")).unwrap();
        assert_eq!(d.doc.get(x1).unwrap().text(hd::PART_KEY), "C-2");
    }

    #[test]
    fn place_all_takes_a_cables_connectors_first() {
        let cable = ["electrical_engineering", "cable", "general"];
        let mut f = File {
            functions: vec![
                func("-W1", "", cable, &[]),
                func("-X1", "", PLUG, &["1"]),
                func("-X2", "", PLUG, &["1"]),
                func("-X3", "", PLUG, &["1"]),
            ],
            connections: vec![conn(("-X1", "1"), ("-X2", "1"), "")],
            ..File::default()
        };
        f.connections[0].cable = "-W1".into();
        let mut d = Desk::new(f);
        d.filter.unassigned = true;
        let all = place_all(&d.items(), &["-W1".into()]);
        assert_eq!(all[..3], ["-X1", "-X2", "-W1"]);
        assert_eq!(all.len(), 4);
        // The place setting of a cable, kept until it is placed.
        let w = d.item("-W1");
        assert_eq!(choices(&d.doc, &w), [Setting::Prototype, Setting::Ribbon]);
        let c = set_setting(&d.doc, d.document, &["-W1".into()], Setting::Ribbon);
        apply_raw(&mut d.doc, vec![c]);
        d.place("-X1", 0.0);
        d.place("-X2", 200.0);
        let o = d.doc.get(d.item("-W1").object.unwrap()).unwrap();
        assert_eq!(o.text(PATH_SOURCE_KEY), "-W1");
        assert_eq!(hh::type_of(&d.doc, o), Some(ItemType::RibbonCable));
    }

    #[test]
    fn what_is_exported_comes_back_as_it_is_placed() {
        // HWS-046, HWS-048, HWS-049: a cable with its wires, a free wire, a seal, a boot and a
        // crimp on a wire's end, written to a file and compared with the document again.
        let cable = ["electrical_engineering", "cable", "general"];
        let mut f = File {
            functions: vec![
                func("-X1", "H1", PLUG, &["1", "2", "3"]),
                func("-X2", "H1", PLUG, &["1", "2", "3"]),
                func("-W1", "H1", cable, &[]),
                FileFunction {
                    terminal: "3".into(),
                    accessories: vec![accessory("SEAL", Role::Accessory)],
                    ..func("-X1", "H1", PLUG, &["3"])
                },
            ],
            connections: vec![
                conn(("-X1", "1"), ("-X2", "1"), "H1"),
                conn(("-X1", "2"), ("-X2", "2"), "H1"),
                conn(("-X1", "3"), ("-X2", "3"), "H1"),
            ],
            ..File::default()
        };
        f.connections[0].cable = "-W1".into();
        f.connections[1].cable = "-W1".into();
        f.functions[0].accessories = vec![accessory("BOOT", Role::Accessory)];
        f.connections[2].accessories = vec![accessory("CRIMP", Role::Target)];
        let mut d = Desk::new(f);
        d.part("SEAL", ItemType::CavitySeal);
        d.part("BOOT", ItemType::UserDefinedAccessory);
        d.part("CRIMP", ItemType::WireTerminal);
        d.place("-X1", 0.0);
        d.place("-X2", 300.0);
        let before = d.items();
        assert!(
            before.iter().all(|i| i.state == State::Placed),
            "{before:?}"
        );
        let selected = crate::harness_schematic_export::candidates(&d.doc, d.document, true);
        let (file, _) = crate::harness_schematic_export::export(
            &d.doc,
            d.document,
            "Car",
            &selected,
            (&d.source, &[]),
            true,
            false,
        );
        let back = File::read(&file.write()).unwrap();
        let lengths = |f: &File| {
            f.connections
                .iter()
                .filter(|k| {
                    k.properties
                        .contains_key(crate::connection_data::LENGTH_KEY)
                })
                .count()
        };
        assert_eq!(lengths(&back), 3);
        d.source = Source::new(back, Vec::new());
        let after = d.items();
        let states = |all: &[Item]| -> BTreeMap<String, State> {
            all.iter().map(|i| (i.key.clone(), i.state)).collect()
        };
        assert_eq!(states(&after), states(&before));
    }

    #[test]
    fn a_wires_end_points_move_with_the_devices_a_layout_space_placed() {
        // HWS-051.
        let mut d = Desk::new(file());
        let x1 = d.place("=A+B-X1", 0.0);
        apply_raw(
            &mut d.doc,
            vec![Change::set(x1, pl::SPACE_KEY, Value::Text("L".into()))],
        );
        d.place("=A+B-X2", 200.0);
        let held = crate::harness_manipulate::slaves(&d.doc, d.document, x1);
        assert_eq!(held.len(), 3, "the first point of each wire");
        let w = d.items().iter().find_map(|i| match i.kind {
            Kind::Connection(_) => i.object,
            _ => None,
        });
        let before = hpa::points(&d.doc, d.doc.get(w.unwrap()).unwrap());
        let cs = crate::harness_manipulate::move_objects(
            &d.doc,
            d.document,
            &[x1],
            [0.0, 50.0, 0.0],
            false,
        )
        .unwrap();
        apply_raw(&mut d.doc, cs);
        let after = hpa::points(&d.doc, d.doc.get(w.unwrap()).unwrap());
        let moved = |k: usize| after[k].at.y - before[k].at.y;
        assert_eq!((moved(1), moved(2)), (50.0, 0.0));
    }

    #[test]
    fn single_line_devices_are_listed_only_when_asked_for() {
        // HWS-047.
        let mut f = file();
        f.functions[3].single_line = true;
        let mut d = Desk::new(f);
        let there = |d: &Desk| d.items().iter().any(|i| i.key == "=A+B-CL1");
        assert!(!there(&d));
        d.filter.single_line = true;
        assert!(there(&d));
    }

    #[test]
    fn a_missing_part_is_named_and_another_takes_its_place() {
        // HWS-047: the user's choice from the navigator.
        let mut f = file();
        f.functions[0].part = "GONE".into();
        let mut d = Desk::new(f);
        d.filter.prototypes = false;
        d.part("OTHER", ItemType::Connector);
        let key = "=A+B-X1";
        assert_eq!(d.act(|p| p.missing(key)).unwrap().0, "GONE");
        let given = Given::point(At::Free([0.0; 3]));
        assert!(d.act(|p| p.place(key, &given)).is_err());
        d.act(|p| {
            p.instead = Some(("OTHER".into(), String::new()));
            p.place(key, &given)
        })
        .unwrap();
        assert_eq!(d.item(key).state, State::PartMismatch);
    }
}
