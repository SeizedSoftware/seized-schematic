//! Rapid prototyping parts (T10.53; spec HPRJ-095, HPRJ-096, HWS-052, HWS-053): wires,
//! cables, ribbon cables, connectable objects and special components made in the project
//! from placement settings, no library needed. Each placement gets its own prototype part
//! (RP-…) in the project's parts copy, marked so it is never bookmarked nor noted in the
//! placement history. Cables and ribbon cables take non-active wires, connectable objects
//! and special components more pins. With the document's Share general properties on, a
//! general property set on one prototype goes to every prototype of its type. A prototype
//! is replaced by a library part with Replace (`harness_replace`).

use seized_geom::view3d::{Mesh, v3};

use crate::command::Change;
use crate::harness_cable::{self as hc, Node};
use crate::harness_cable_place as hcp;
use crate::harness_doc as hd;
use crate::harness_library::{self as hl, ItemType};
use crate::harness_part as hp;
use crate::harness_paths::{self as hpa, Draft, End, PathKind};
use crate::harness_pins as pn;
use crate::object::{Document, Object, ObjectId};
use crate::parts;
use crate::value::Value;

pub use crate::harness_hub::PROTOTYPE_KEY;

/// The document option sharing the general properties of prototypes (HPRJ-096).
pub const SHARE_KEY: &str = "harness_document.share_prototype_properties";
/// A prototype's minimum order quantity (HPRJ-096).
pub const MIN_ORDER_KEY: &str = "part.harness_minimum_order_quantity";
/// The general properties every prototype has (HPRJ-096): weight, cost and its currency,
/// minimum order quantity, lead time, temperature range.
pub const SHARED_KEYS: [&str; 7] = [
    "part.weight_part",
    hp::COST_KEY,
    hp::CURRENCY_KEY,
    MIN_ORDER_KEY,
    hp::LEAD_TIME_KEY,
    "part.temperature_min",
    "part.temperature_max",
];
/// The most wires or pins added at once (HWS-053).
pub const MAX_ADDED: usize = 100;
/// The sides a cylinder is drawn with.
const SIDES: usize = 24;

/// Whether part `o` is a rapid prototype.
pub fn is_prototype(o: &Object) -> bool {
    o.get(PROTOTYPE_KEY).and_then(Value::as_bool) == Some(true)
}

/// A new prototype part `number` of type `t` in `doc`'s parts copy, the copy made when
/// missing; the hub's prototypes are made the same way.
pub fn new_part(
    doc: &Document,
    number: &str,
    t: ItemType,
) -> Result<(ObjectId, Vec<Change>), String> {
    let mut out = Vec::new();
    let store = match crate::part_reference::store(doc) {
        Some(s) => s.id,
        None => {
            let root = doc
                .of_class(crate::props::class::PROJECT)
                .next()
                .ok_or("No project")?
                .id;
            let mut s = Object::new(parts::DATABASE_CLASS);
            s.parent = Some(root);
            let id = s.id;
            out.push(Change::Insert(s));
            id
        }
    };
    let mut p = Object::new(parts::CLASS);
    p.parent = Some(store);
    let (g, grp, sub) = t.default_classification();
    for (k, v) in [
        (parts::NUMBER_KEY, number),
        (parts::GENERIC_GROUP_KEY, g),
        (parts::GROUP_KEY, grp),
        (parts::SUBGROUP_KEY, sub),
        (hl::TYPE_KEY, t.key()),
    ] {
        p.props.insert_raw(k, 0, Value::Text(v.into()));
    }
    p.props.insert_raw(PROTOTYPE_KEY, 0, Value::Bool(true));
    let pid = p.id;
    out.push(Change::Insert(p));
    Ok((pid, out))
}

/// A prototype cable duct `width` by `height`, mm (HWS-027).
pub fn duct(doc: &Document, width: f64, height: f64) -> Result<(String, Vec<Change>), String> {
    use crate::part_data::{HEIGHT_KEY, WIDTH_KEY};
    if width <= 0.0 || height <= 0.0 {
        return Err("Width and height must be positive".into());
    }
    let number = next_number(doc, ItemType::CableDuct);
    let (id, mut out) = new_part(doc, &number, ItemType::CableDuct)?;
    for (k, x) in [(WIDTH_KEY, width), (HEIGHT_KEY, height)] {
        out.push(Change::set(id, k, Value::Dec(x)));
    }
    Ok((number, out))
}

/// The next free prototype number for type `t`: RP-Cable-1, RP-Cable-2 …
pub fn next_number(doc: &Document, t: ItemType) -> String {
    let base = t.label().replace(' ', "");
    (1..)
        .map(|n| format!("RP-{base}-{n}"))
        .find(|n| crate::part_reference::stored(doc, n, "").is_none())
        .expect("a free number")
}

/// The shape a connectable prototype is drawn as (HWS-052).
pub const SHAPE_KEY: &str = "part.harness_prototype_shape";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum Shape {
    /// Only its grouped pin.
    Pin,
    #[default]
    Cuboid,
    Cylinder,
}

impl Shape {
    pub const ALL: [Shape; 3] = [Shape::Pin, Shape::Cuboid, Shape::Cylinder];

    pub fn key(self) -> &'static str {
        match self {
            Shape::Pin => "pin",
            Shape::Cuboid => "cuboid",
            Shape::Cylinder => "cylinder",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Shape::Pin => "Only grouped pin",
            Shape::Cuboid => "Cuboid",
            Shape::Cylinder => "Cylinder",
        }
    }
}

/// Prototype `part` as a body around the origin in `color`: its shape and size, along X; none
/// for what is no prototype with a shape.
pub fn body(doc: &Document, part: &Object, color: [f32; 4]) -> Option<Mesh> {
    let shape = Shape::ALL
        .into_iter()
        .find(|s| s.key() == part.text(SHAPE_KEY))?;
    let h = part.get(crate::part_data::WIDTH_KEY)?.as_dec()? / 2.0;
    let along = |h: f64| [v3(-h, 0.0, 0.0), v3(h, 0.0, 0.0)];
    Some(match shape {
        Shape::Cuboid => Mesh::cuboid(v3(-h, -h, -h), v3(h, h, h), color),
        Shape::Cylinder => Mesh::tube(&along(h), h, SIDES, color),
        Shape::Pin => {
            let group = pn::container(doc, part.id)?;
            let r = group.get(pn::RADIUS_KEY)?.as_dec()?;
            Mesh::tube(&along(r / 2.0), r, SIDES, color)
        }
    })
}

/// The colour prototype `part` was given.
pub fn color(part: &Object) -> Option<[f32; 4]> {
    let color = || crate::connection_data::rgba(part.text(hs_color()));
    is_prototype(part).then(color)?
}

/// A document of its own holding the part `spec` describes, numbered as the next of its type in
/// `project`: from it the part is placed as one from a library is.
pub fn source(project: &Document, spec: &Spec) -> Result<(Document, String), String> {
    let mut doc = Document::new();
    doc.insert(Object::new(crate::props::class::PROJECT));
    let (number, cs) = make_as(&doc, spec, next_number(project, spec.item_type()))?;
    crate::command::apply_raw(&mut doc, cs);
    Ok((doc, number))
}

/// What a prototype is made of (HWS-052's placement settings).
#[derive(Debug, Clone, PartialEq)]
pub enum Spec {
    Wire {
        cross_section: f64,
        outside_diameter: f64,
        color: String,
    },
    /// One insulation holding `wires` wires named prefix1, prefix2 …
    Cable {
        outside_diameter: f64,
        color: String,
        wires: usize,
        wire_cross_section: f64,
        wire_diameter: f64,
        wire_color: String,
        prefix: String,
    },
    RibbonCable {
        width: f64,
        height: f64,
        color: String,
        wires: usize,
        prefix: String,
    },
    /// A connectable object with one (ribbon) grouped pin of `pins` pins.
    Connectable {
        ribbon: bool,
        shape: Shape,
        size: f64,
        color: String,
        pins: usize,
        group_diameter: f64,
        prefix: String,
    },
    /// A splice, fuse, light, capacitor or resistor with `pins` single pins.
    Special {
        kind: ItemType,
        size: f64,
        color: String,
        pins: usize,
        prefix: String,
    },
}

impl Spec {
    pub fn item_type(&self) -> ItemType {
        match self {
            Spec::Wire { .. } => ItemType::Wire,
            Spec::Cable { .. } => ItemType::Cable,
            Spec::RibbonCable { .. } => ItemType::RibbonCable,
            Spec::Connectable { .. } => ItemType::Connector,
            Spec::Special { kind, .. } => *kind,
        }
    }
}

fn node(parent: ObjectId, kind: Node, name: &str, order: usize) -> Object {
    let mut n = Object::new(hc::NODE_CLASS);
    n.parent = Some(parent);
    n.props
        .insert_raw(hc::NODE_KIND_KEY, 0, Value::Text(kind.key().into()));
    n.props
        .insert_raw(hc::NODE_NAME_KEY, 0, Value::Text(name.into()));
    n.props
        .insert_raw(hc::NODE_ORDER_KEY, 0, Value::Int(order as i64));
    n
}

fn pin(parent: ObjectId, name: &str) -> Object {
    let mut p = Object::new(pn::PIN_CLASS);
    p.parent = Some(parent);
    p.props
        .insert_raw(pn::DESIGNATION_KEY, 0, Value::Text(name.into()));
    p
}

fn at_least_one(n: usize, what: &str) -> Result<(), String> {
    if n == 0 {
        return Err(format!("A prototype needs at least one {what}"));
    }
    if n > MAX_ADDED {
        return Err(format!("At most {MAX_ADDED} {what}s at once"));
    }
    Ok(())
}

/// Make the prototype part `spec` describes (HWS-052) in `doc`'s parts copy. Returns its
/// number.
pub fn make(doc: &Document, spec: &Spec) -> Result<(String, Vec<Change>), String> {
    make_as(doc, spec, next_number(doc, spec.item_type()))
}

/// [`make`] with a number of its own.
pub(crate) fn make_as(
    doc: &Document,
    spec: &Spec,
    number: String,
) -> Result<(String, Vec<Change>), String> {
    let t = spec.item_type();
    let (pid, mut out) = new_part(doc, &number, t)?;
    let set = |out: &mut Vec<Change>, k: &str, v: Value| {
        if let Some(Change::Insert(p)) = out
            .iter_mut()
            .find(|c| matches!(c, Change::Insert(o) if o.id == pid))
        {
            p.props.insert_raw(k, 0, v);
        }
    };
    match spec {
        Spec::Wire {
            cross_section,
            outside_diameter,
            color,
        } => {
            set(&mut out, pn::CROSS_SECTION_KEY, Value::Dec(*cross_section));
            set(
                &mut out,
                pn::OUTSIDE_DIAMETER_KEY,
                Value::Dec(*outside_diameter),
            );
            set(&mut out, hs_color(), Value::Text(color.clone()));
        }
        Spec::Cable {
            outside_diameter,
            color,
            wires,
            wire_cross_section,
            wire_diameter,
            wire_color,
            prefix,
        } => {
            at_least_one(*wires, "wire")?;
            let mut jacket = node(pid, Node::Insulator, "Insulation", 0);
            jacket
                .props
                .insert_raw(hc::NODE_DIAMETER_KEY, 0, Value::Dec(*outside_diameter));
            jacket
                .props
                .insert_raw(hc::NODE_COLOR_KEY, 0, Value::Text(color.clone()));
            let jid = jacket.id;
            out.push(Change::Insert(jacket));
            for k in 1..=*wires {
                let mut w = node(jid, Node::Wire, &format!("{prefix}{k}"), k);
                w.props
                    .insert_raw(hc::NODE_SECTION_KEY, 0, Value::Dec(*wire_cross_section));
                w.props
                    .insert_raw(hc::NODE_DIAMETER_KEY, 0, Value::Dec(*wire_diameter));
                w.props
                    .insert_raw(hc::NODE_COLOR_KEY, 0, Value::Text(wire_color.clone()));
                out.push(Change::Insert(w));
            }
        }
        Spec::RibbonCable {
            width,
            height,
            color,
            wires,
            prefix,
        } => {
            at_least_one(*wires, "wire")?;
            set(&mut out, crate::part_data::WIDTH_KEY, Value::Dec(*width));
            set(&mut out, crate::part_data::HEIGHT_KEY, Value::Dec(*height));
            set(&mut out, hs_color(), Value::Text(color.clone()));
            for k in 1..=*wires {
                out.push(Change::Insert(node(
                    pid,
                    Node::Wire,
                    &format!("{prefix}{k}"),
                    k,
                )));
            }
        }
        Spec::Connectable {
            ribbon,
            shape,
            size,
            color,
            pins,
            group_diameter,
            prefix,
        } => {
            at_least_one(*pins, "pin")?;
            set(&mut out, SHAPE_KEY, Value::Text(shape.key().into()));
            set(&mut out, crate::part_data::WIDTH_KEY, Value::Dec(*size));
            set(&mut out, hs_color(), Value::Text(color.clone()));
            let mut group = Object::new(pn::PIN_CLASS);
            group.parent = Some(pid);
            let kind = if *ribbon {
                pn::PinKind::RibbonGrouped
            } else {
                pn::PinKind::Grouped
            };
            group
                .props
                .insert_raw(pn::PIN_KIND_KEY, 0, Value::Text(kind.key().into()));
            group
                .props
                .insert_raw(pn::RADIUS_KEY, 0, Value::Dec(group_diameter / 2.0));
            let gid = group.id;
            out.push(Change::Insert(group));
            for k in 1..=*pins {
                out.push(Change::Insert(pin(gid, &format!("{prefix}{k}"))));
            }
        }
        Spec::Special {
            kind,
            size,
            color,
            pins,
            prefix,
        } => {
            if !kind.is_special_component() {
                return Err(format!("{} is no special component", kind.label()));
            }
            at_least_one(*pins, "pin")?;
            set(
                &mut out,
                SHAPE_KEY,
                Value::Text(Shape::Cylinder.key().into()),
            );
            set(&mut out, crate::part_data::WIDTH_KEY, Value::Dec(*size));
            set(&mut out, hs_color(), Value::Text(color.clone()));
            for k in 1..=*pins {
                out.push(Change::Insert(pin(pid, &format!("{prefix}{k}"))));
            }
        }
    }
    Ok((number, out))
}

fn hs_color() -> &'static str {
    crate::harness_special::COLOR_KEY
}

/// Place a prototype (HWS-052): `spec`'s part made and placed in `document` at `at` (a
/// connectable object or special component) or from `start` through `points` to `end` (a
/// wire or cable). Returns the placed object.
pub fn place(
    doc: &Document,
    document: ObjectId,
    spec: &Spec,
    start: End,
    points: &[[f64; 3]],
    end: End,
) -> Result<(ObjectId, Vec<Change>), String> {
    let (number, mut out) = make(doc, spec)?;
    let mut work = doc.clone();
    crate::command::apply_raw(&mut work, out.clone());
    let (id, cs) = match spec {
        Spec::Cable { .. } | Spec::RibbonCable { .. } => crate::harness_cable_place::place(
            &work, document, &number, "", start, points, end, false,
        )?,
        Spec::Wire { .. } => {
            let mut d = Draft::new(PathKind::Wire, Default::default());
            d.start = Some(start);
            d.points = points.to_vec();
            hpa::finish(&work, document, &d, end, Some((&number, "")))?
        }
        Spec::Connectable { .. } | Spec::Special { .. } => {
            let at = hpa::end_position(&work, start).ok_or("Choose where the prototype goes")?;
            let t = spec.item_type();
            let (name, counter) = crate::harness_navigator::next_designation(&work, document, t);
            let (id, c) = hd::new_placement(document, &number, "", t, &name, at);
            let mut cs = vec![c];
            cs.extend(counter);
            (id, cs)
        }
    };
    out.extend(cs);
    Ok((id, out))
}

fn prototype_part<'a>(doc: &'a Document, number: &str) -> Result<&'a Object, String> {
    crate::part_reference::stored(doc, number, "")
        .filter(|p| is_prototype(p))
        .ok_or_else(|| "Choose a rapid prototype".to_string())
}

/// Add non-active wire(s) (HWS-053): `n` latent wires added to prototype cable `cable` of
/// `document`, named on after its last wire. In a branched ribbon cable they leave along
/// `branch`, or run to its own end without one.
pub fn add_wires(
    doc: &Document,
    document: ObjectId,
    cable: ObjectId,
    branch: Option<ObjectId>,
    n: usize,
) -> Result<Vec<Change>, String> {
    at_least_one(n, "wire")?;
    let c = doc.get(cable).ok_or("No such cable")?;
    let part = prototype_part(doc, c.text(hpa::PART_KEY))?;
    // The wires sit under the insulation (cables) or the part (ribbon cables).
    let holder = hc::children(doc, part.id)
        .into_iter()
        .find(|x| hc::node_kind(x) == Some(Node::Insulator))
        .map_or(part.id, |x| x.id);
    let wires: Vec<&Object> = hc::children(doc, holder)
        .into_iter()
        .filter(|x| hc::node_kind(x) == Some(Node::Wire))
        .collect();
    let (prefix, last) = wires
        .last()
        .map(|w| split_name(w.text(hc::NODE_NAME_KEY)))
        .unwrap_or_default();
    let new: Vec<Object> = (1..=n)
        .map(|k| {
            let name = format!("{prefix}{}", last + k);
            node(holder, Node::Wire, &name, wires.len() + k)
        })
        .collect();
    let nodes: Vec<String> = new.iter().map(|w| w.id.0.to_string()).collect();
    let mut out: Vec<Change> = new.into_iter().map(Change::Insert).collect();
    // The cable takes its grown part as Replace takes another: its wires stay, the new
    // ones come latent.
    let mut work = doc.clone();
    crate::command::apply_raw(&mut work, out.clone());
    let part = prototype_part(&work, c.text(hpa::PART_KEY))?;
    let cs = crate::harness_replace::replace_cable(doc, &work, document, cable, part)
        .map_err(|m| m.join(", "))?;
    if let Some(branch) = branch {
        // As the wires that are in the branch already.
        let route = hcp::content(doc, document, cable)
            .into_iter()
            .map(crate::harness_routing::routed)
            .find(|r| r.last().is_some_and(|s| s.organizer == branch))
            .ok_or("No such branch of the ribbon cable")?;
        let paths = cs.iter().filter_map(|c| match c {
            Change::Insert(o) if nodes.iter().any(|n| o.text(hcp::NODE_KEY) == n) => Some(o.id),
            _ => None,
        });
        let routed: Vec<Change> = paths
            .map(|id| crate::harness_routing::set_routed(id, &route))
            .collect();
        out.extend(cs);
        out.extend(routed);
    } else {
        out.extend(cs);
    }
    Ok(out)
}

/// A name's text and trailing number: W12 → (W, 12).
fn split_name(s: &str) -> (String, usize) {
    let digits = s.chars().rev().take_while(char::is_ascii_digit).count();
    let (head, tail) = s.split_at(s.len() - digits);
    (head.to_string(), tail.parse().unwrap_or(0))
}

/// Add pins (HWS-053): `n` pins added to the prototype placed as `placement`, in its
/// grouped pin or, for a special component, beside its pins, named on after the last.
pub fn add_pins(doc: &Document, placement: ObjectId, n: usize) -> Result<Vec<Change>, String> {
    at_least_one(n, "pin")?;
    let o = doc.get(placement).ok_or("No such part")?;
    let part = prototype_part(doc, o.text(hd::PART_KEY))?;
    let holder = pn::container(doc, part.id).map_or(part.id, |g| g.id);
    let pins: Vec<&Object> = doc
        .children(holder)
        .filter(|x| x.class == pn::PIN_CLASS && !pn::kind(x).is_container())
        .collect();
    let (prefix, last) = pins
        .last()
        .map(|p| split_name(p.text(pn::DESIGNATION_KEY)))
        .unwrap_or_default();
    Ok((1..=n)
        .map(|k| Change::Insert(pin(holder, &format!("{prefix}{}", last + k))))
        .collect())
}

/// The properties prototype part `part` is edited by besides the general ones (HWS-053), each
/// with the object holding it: the part, a cable's insulation, or the pin chosen as `pin`.
pub fn own_properties(
    doc: &Document,
    part: &Object,
    pin: Option<ObjectId>,
) -> Vec<(ObjectId, &'static str)> {
    let of = |keys: &[&'static str]| keys.iter().map(|k| (part.id, *k)).collect::<Vec<_>>();
    let mut out = match hl::item_type(part) {
        Some(ItemType::Wire) => of(&[
            pn::CROSS_SECTION_KEY,
            pn::OUTSIDE_DIAMETER_KEY,
            hs_color(),
            pn::BENDING_FACTOR_KEY,
            pn::ELECTRICAL_CLASS_KEY,
        ]),
        Some(ItemType::Cable) => {
            let mut out = of(&[hc::BENDING_FACTOR_KEY, hc::ELECTRICAL_CLASS_KEY]);
            let jacket = hc::children(doc, part.id)
                .into_iter()
                .find(|n| hc::node_kind(n) == Some(Node::Insulator));
            if let Some(j) = jacket {
                out.insert(0, (j.id, hc::NODE_COLOR_KEY));
                out.insert(0, (j.id, hc::NODE_DIAMETER_KEY));
            }
            out
        }
        Some(ItemType::RibbonCable) => of(&[
            crate::part_data::WIDTH_KEY,
            crate::part_data::HEIGHT_KEY,
            hs_color(),
            hc::ELECTRICAL_CLASS_KEY,
        ]),
        Some(t) => {
            let mut out = of(crate::harness_special::fields(t));
            if !t.is_special_component() {
                out.extend(of(&[crate::part_data::WIDTH_KEY, hs_color()]));
            }
            out.extend(of(&pn::REQUIRED_KEYS.map(|k| k.0)));
            out
        }
        None => Vec::new(),
    };
    if let Some(p) = pin {
        let settings = pn::SETTINGS.map(|s| s.1);
        let keys = [pn::DESIGNATION_KEY, pn::COLOR_KEY]
            .into_iter()
            .chain(settings);
        out.extend(keys.map(|k| (p, k)));
    }
    out
}

/// The types a prototype connectable object is given once it is placed (HWS-052).
pub const CONNECTABLE_TYPES: [ItemType; 3] = [
    ItemType::Connector,
    ItemType::ConnectableObject,
    ItemType::Terminal,
];

/// Connectable prototype part `number` made one of [`CONNECTABLE_TYPES`], and what is placed
/// of it.
pub fn set_type(doc: &Document, number: &str, t: ItemType) -> Result<Vec<Change>, String> {
    let part = prototype_part(doc, number)?;
    let is = |t: &ItemType| CONNECTABLE_TYPES.contains(t);
    if !hl::item_type(part).is_some_and(|t| is(&t)) || !is(&t) {
        return Err("Only a connectable object's type is chosen".into());
    }
    let (generic, group, sub) = t.default_classification();
    let text = |id, k, v: &str| Change::set(id, k, Value::Text(v.into()));
    let mut out = vec![
        text(part.id, hl::TYPE_KEY, t.key()),
        text(part.id, parts::GENERIC_GROUP_KEY, generic),
        text(part.id, parts::GROUP_KEY, group),
        text(part.id, parts::SUBGROUP_KEY, sub),
    ];
    out.extend(
        doc.of_class(hd::PLACEMENT_CLASS)
            .filter(|o| o.text(hd::PART_KEY) == number)
            .map(|o| text(o.id, hd::TYPE_KEY, t.key())),
    );
    Ok(out)
}

/// Whether document `document` shares prototypes' general properties (HPRJ-096).
pub fn sharing(doc: &Document, document: ObjectId) -> bool {
    doc.get(document)
        .and_then(|d| d.get(SHARE_KEY))
        .and_then(Value::as_bool)
        == Some(true)
}

/// A general property of prototype part `number` set to `value` (HPRJ-096): with sharing
/// on, of every prototype of its type.
pub fn set_shared(
    doc: &Document,
    document: ObjectId,
    number: &str,
    key: &str,
    value: Value,
) -> Result<Vec<Change>, String> {
    if !SHARED_KEYS.contains(&key) {
        return Err(format!("{key} is no general property"));
    }
    let part = prototype_part(doc, number)?;
    if !sharing(doc, document) {
        return Ok(vec![Change::set(part.id, key, value)]);
    }
    let t = hl::item_type(part);
    Ok(crate::parts_sync::stored(doc)
        .into_iter()
        .filter(|p| is_prototype(p) && hl::item_type(p) == t)
        .map(|p| Change::set(p.id, key, value.clone()))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::apply_raw;

    fn project() -> (Document, ObjectId) {
        let mut doc = Document::new();
        doc.insert(Object::new(crate::props::class::PROJECT));
        let d = Object::new(crate::harness_project::DOCUMENT_CLASS);
        let document = d.id;
        doc.insert(d);
        (doc, document)
    }

    fn cable(wires: usize, prefix: &str) -> Spec {
        Spec::Cable {
            outside_diameter: 6.0,
            color: "#202020".into(),
            wires,
            wire_cross_section: 0.5,
            wire_diameter: 1.6,
            wire_color: "#c00000".into(),
            prefix: prefix.into(),
        }
    }

    #[test]
    fn wires_added_to_a_branched_ribbon_cable_run_to_the_end_chosen() {
        // HWS-053: a branched ribbon cable has more than one end.
        let (mut doc, document) = project();
        let spec = Spec::RibbonCable {
            width: 10.0,
            height: 1.0,
            color: "#808080".into(),
            wires: 4,
            prefix: "W".into(),
        };
        let (from, to) = (End::Free([0.0; 3]), End::Free([300.0, 0.0, 0.0]));
        let (r, cs) = place(&doc, document, &spec, from, &[[100.0, 0.0, 0.0]], to).unwrap();
        apply_raw(&mut doc, cs);
        let point = hpa::control_points(&doc, r)[0].id;
        let wires = crate::harness_ribbon::unbranched(&doc, document, r);
        let (b, cs) = crate::harness_ribbon::branch(&doc, document, r, point, &wires[3..]).unwrap();
        apply_raw(&mut doc, cs);
        let side = hpa::EndSide::B;
        let out = End::Free([100.0, 80.0, 0.0]);
        apply_raw(
            &mut doc,
            hpa::end_changes(b, side, out).into_iter().collect(),
        );
        assert!(add_wires(&doc, document, r, Some(document), 1).is_err());
        for (branch, name, end) in [(Some(b), "W5", out), (None, "W6", to)] {
            let cs = add_wires(&doc, document, r, branch, 1).unwrap();
            apply_raw(&mut doc, cs);
            let content = hcp::content(&doc, document, r);
            let w = content.iter().find(|w| w.text(hd::NAME_KEY) == name);
            let w = w.unwrap().id;
            assert!(hcp::latent(doc.get(w).unwrap()));
            let cs = hcp::activate(&doc, doc.get(w).unwrap()).unwrap();
            apply_raw(&mut doc, cs);
            assert_eq!(hpa::end(doc.get(w).unwrap(), side), end, "{name}");
        }
        // Those that were there stay where they ran, and one taken off its pin stays there.
        let old = doc.get(wires[3]).unwrap();
        assert_eq!(
            crate::harness_routing::routed(old)
                .last()
                .unwrap()
                .organizer,
            b
        );
        let cs = hcp::free(&doc, old, &[side]).unwrap();
        apply_raw(&mut doc, cs);
        assert_eq!(hpa::end(doc.get(wires[3]).unwrap(), side), out);
    }

    fn connector(pins: usize) -> Spec {
        Spec::Connectable {
            ribbon: false,
            shape: Shape::Cuboid,
            size: 20.0,
            color: "#000000".into(),
            pins,
            group_diameter: 8.0,
            prefix: "W".into(),
        }
    }

    #[test]
    fn a_four_wire_prototype_cable_is_placed_without_a_library_and_its_connector_replaced() {
        let (mut doc, document) = project();
        let (c, cs) = place(
            &doc,
            document,
            &cable(4, "W"),
            End::Free([0.0; 3]),
            &[],
            End::Free([300.0, 0.0, 0.0]),
        )
        .unwrap();
        apply_raw(&mut doc, cs);
        let mut names: Vec<String> = hcp::content(&doc, document, c)
            .iter()
            .map(|w| w.text(hd::NAME_KEY).to_string())
            .collect();
        names.sort();
        assert_eq!(names, ["W1", "W2", "W3", "W4"]);
        let part = crate::part_reference::stored(&doc, doc.get(c).unwrap().text(hpa::PART_KEY), "")
            .unwrap();
        assert!(is_prototype(part));
        assert_eq!(part.text(parts::NUMBER_KEY), "RP-Cable-1");
        // Two non-active wires more, W5 and W6.
        let cs = add_wires(&doc, document, c, None, 2).unwrap();
        apply_raw(&mut doc, cs);
        let content = hcp::content(&doc, document, c);
        assert_eq!(content.len(), 6);
        assert!(
            content
                .iter()
                .find(|w| w.text(hd::NAME_KEY) == "W6")
                .is_some_and(|w| hcp::latent(w))
        );
        assert!(add_wires(&doc, document, c, None, 101).is_err());
        // A prototype connector with pins W1 … W4, replaced by a library-style connector of
        // the same pin names.
        let (x, cs) = place(
            &doc,
            document,
            &connector(4),
            End::Free([0.0; 3]),
            &[],
            End::Free([0.0; 3]),
        )
        .unwrap();
        apply_raw(&mut doc, cs);
        let (lib, cs) = new_part(&doc, "LIB-C", ItemType::Connector).unwrap();
        apply_raw(&mut doc, cs);
        apply_raw(
            &mut doc,
            vec![Change::set(lib, PROTOTYPE_KEY, Value::Bool(false))],
        );
        let cs = crate::harness_replace::replace(&doc, document, x, &doc.get(lib).unwrap().clone())
            .unwrap();
        apply_raw(&mut doc, cs);
        assert_eq!(doc.get(x).unwrap().text(hd::PART_KEY), "LIB-C");
        // Two more pins on a prototype: W5, W6 in its grouped pin.
        let (y, cs) = place(
            &doc,
            document,
            &connector(4),
            End::Free([0.0; 3]),
            &[],
            End::Free([0.0; 3]),
        )
        .unwrap();
        apply_raw(&mut doc, cs);
        let cs = add_pins(&doc, y, 2).unwrap();
        apply_raw(&mut doc, cs);
        let p = crate::part_reference::stored(&doc, doc.get(y).unwrap().text(hd::PART_KEY), "")
            .unwrap();
        let names: Vec<&str> = pn::pins(&doc, p.id)
            .iter()
            .map(|x| x.text(pn::DESIGNATION_KEY))
            .collect();
        assert_eq!(names.len(), 6);
        assert!(names.contains(&"W6"));
    }

    #[test]
    fn with_sharing_on_the_cost_of_one_prototype_splice_is_every_splice_s() {
        let (mut doc, document) = project();
        let splice = Spec::Special {
            kind: ItemType::Splice,
            size: 5.0,
            color: "#808080".into(),
            pins: 2,
            prefix: "".into(),
        };
        let mut numbers = Vec::new();
        for _ in 0..3 {
            let (n, cs) = make(&doc, &splice).unwrap();
            apply_raw(&mut doc, cs);
            numbers.push(n);
        }
        let (fuse, cs) = make(
            &doc,
            &Spec::Special {
                kind: ItemType::Fuse,
                size: 5.0,
                color: "#808080".into(),
                pins: 2,
                prefix: "".into(),
            },
        )
        .unwrap();
        apply_raw(&mut doc, cs);
        let cost = |doc: &Document, n: &str| {
            crate::part_reference::stored(doc, n, "")
                .and_then(|p| p.get(hp::COST_KEY))
                .and_then(Value::as_dec)
        };
        // Off: only the one.
        let cs = set_shared(&doc, document, &numbers[0], hp::COST_KEY, Value::Dec(2.5)).unwrap();
        apply_raw(&mut doc, cs);
        assert_eq!(cost(&doc, &numbers[1]), None);
        apply_raw(
            &mut doc,
            vec![Change::set(document, SHARE_KEY, Value::Bool(true))],
        );
        let cs = set_shared(&doc, document, &numbers[1], hp::COST_KEY, Value::Dec(3.0)).unwrap();
        apply_raw(&mut doc, cs);
        for n in &numbers {
            assert_eq!(cost(&doc, n), Some(3.0));
        }
        assert_eq!(cost(&doc, &fuse), None);
        assert!(set_shared(&doc, document, &numbers[0], hd::NAME_KEY, Value::Dec(1.0)).is_err());
        // A placed splice's pins.
        let (n, cs) = make(&doc, &splice).unwrap();
        apply_raw(&mut doc, cs);
        let p = crate::part_reference::stored(&doc, &n, "").unwrap();
        assert_eq!(pn::pins(&doc, p.id).len(), 2);
        assert!(
            make(
                &doc,
                &Spec::Special {
                    kind: ItemType::Connector,
                    size: 1.0,
                    color: String::new(),
                    pins: 1,
                    prefix: String::new()
                }
            )
            .is_err()
        );
    }
}
