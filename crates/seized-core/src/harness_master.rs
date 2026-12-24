//! What a harness part takes from its master data and gives back to them (ADR-0286; spec
//! HLIB-023, HLIB-028, HLIB-029, HLIB-031). A part's master data are its function templates,
//! its modules, its 3D macro and its connection point pattern; its harness data are its
//! pins, its cable content and its 3D window.
//!
//! [`complete`] fills what one side lacks from the other and never changes what is there, so
//! it can run at any time. The 3D macro and the pattern are taken over on request only
//! ([`import_macro`], [`update_pattern`]): the window may have been worked on since.

use std::collections::HashMap;

use seized_geom::design::Aux;
use seized_geom::model3d::{Model, Rigid};
use seized_geom::primitives::Placement;
use seized_geom::view3d::{Vec3, v3};

use crate::cable_parts as cp;
use crate::command::Change;
use crate::connection_data::CrossSectionUnit;
use crate::format::Choice;
use crate::function_definitions::{self as fd, ReportRole};
use crate::function_template as ft;
use crate::harness_cable::{self as hc, Node};
use crate::harness_cable_map as hm;
use crate::harness_functions::Sheet;
use crate::harness_library::{self as hl, ItemType};
use crate::harness_paths::EndSide;
use crate::harness_pins as pn;
use crate::harness_window3d as w3;
use crate::logic3d::{self as l3, Kind};
use crate::object::{Document, Object, ObjectId};
use crate::part_data as pd;
use crate::part_structure as ps;
use crate::placement3d as p3;
use crate::point_logic::Potential;
use crate::units::{Quantity, UnitGroup};
use crate::value::Value;

/// The master data's minimum bending radius, a length as text.
pub const RADIUS_KEY: &str = "part.bending_radius";
/// The connection cross-section or diameter of the part itself and the unit of values
/// without one.
const SIZE_KEY: &str = "part.connection_cross_section_diameter";
const SIZE_UNIT_KEY: &str = "part.unit_for_connection_cross_section_diameter";
/// Where a conductor of a prefabricated cable starts and ends: `identifier:pin`.
const END_KEYS: [(EndSide, &str); 2] = [
    (EndSide::A, "func_tpl.conductor_start"),
    (EndSide::B, "func_tpl.conductor_end"),
];
/// On a window object: it came from the part's 3D macro, and the next import replaces it.
pub const FROM_MACRO_KEY: &str = "harness_w3d.from_macro";

/// The changes completing part `part` from its master data and its master data from it.
pub fn complete(doc: &Document, part: ObjectId) -> Vec<Change> {
    let Some(o) = doc.get(part) else {
        return Vec::new();
    };
    let Some(t) = hl::item_type(o) else {
        return Vec::new();
    };
    let mut out = match t {
        ItemType::Wire => wire(doc, o),
        ItemType::Cable | ItemType::PrefabricatedCable | ItemType::RibbonCable => cable(doc, o, t),
        _ if t.is_connectable() => pins(doc, part),
        _ => Vec::new(),
    };
    let factor = match t {
        ItemType::Wire => pn::BENDING_FACTOR_KEY,
        ItemType::Cable | ItemType::PrefabricatedCable | ItemType::RibbonCable => {
            hc::BENDING_FACTOR_KEY
        }
        _ => return out,
    };
    // The radius counts with the diameter that has only just come.
    let mut o = o.clone();
    for c in &out {
        if let Change::SetProp {
            id,
            key,
            slot,
            value: Some(v),
        } = c
            && *id == part
        {
            o.props.insert_raw(key, *slot, v.clone());
        }
    }
    out.extend(radius(&o, factor));
    out
}

/// Pins for a part with function definitions only, function definitions for one with pins
/// only (HLIB-029).
fn pins(doc: &Document, part: ObjectId) -> Vec<Change> {
    let Ok(mut sheet) = Sheet::of(doc, part) else {
        return Vec::new();
    };
    let has = (
        !pn::pins(doc, part).is_empty(),
        !ft::templates(doc, part).is_empty(),
    );
    let made = match has {
        (false, true) => sheet.generate() > 0,
        // A part no default definition suits keeps its pins as they are.
        (true, false) => sheet.assign_defaults().is_ok(),
        _ => false,
    };
    if made { sheet.changes(doc) } else { Vec::new() }
}

/// The bending radius is a length in the master data and a factor of the outside diameter
/// here (HLIB-028); the side that is empty follows.
fn radius(o: &Object, factor: &str) -> Option<Change> {
    let known = pn::bending_radius(o, factor);
    match (o.text(RADIUS_KEY).trim(), known) {
        ("", Some(r)) => Some(Change::set(
            o.id,
            RADIUS_KEY,
            Value::Text(format!("{} mm", (r * 1000.0).round() / 1000.0)),
        )),
        (t, None) if !t.is_empty() && o.get(factor).is_none() => {
            let (v, unit) = crate::connection_data::parse_length(t)?;
            let mm = unit.and_then(|u| u.mm()).unwrap_or(1.0) * v;
            pn::set_bending_radius(o, factor, mm).ok()
        }
        _ => None,
    }
}

/// A conductor's cross-section in mm² and outside diameter in mm.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct Size {
    section: Option<f64>,
    diameter: Option<f64>,
}

impl Size {
    /// `v` in `unit` (HLIB-028): an area is the cross-section, a length the outside diameter
    /// from which the cross-section follows.
    fn new(v: f64, unit: CrossSectionUnit) -> Size {
        use CrossSectionUnit::*;
        let area = |a: f64| Size {
            section: Some(a),
            diameter: None,
        };
        let length = |d: f64| Size {
            section: Some(std::f64::consts::PI * d * d / 4.0),
            diameter: Some(d),
        };
        match unit {
            // The library's own unit is mm².
            AsInProject | Mm2 | Undefined => area(v),
            Awg => area(pn::awg(v as i32).1),
            Kcmil | Mcm => area(v * 0.506_707_479),
            Um2 => area(v * 1e-6),
            Mm => length(v),
            Inch => length(v * 25.4),
            Um => length(v * 1e-3),
        }
    }

    fn of_value(v: &Value, unit: CrossSectionUnit) -> Option<Size> {
        match v {
            Value::Dec(x) if *x > 0.0 => Some(Size::new(*x, unit)),
            Value::Quantity(q) if q.base > 0.0 => match q.group {
                UnitGroup::Area => Some(Size::new(q.base, CrossSectionUnit::Mm2)),
                UnitGroup::Length => Some(Size::new(q.base, CrossSectionUnit::Mm)),
                _ => None,
            },
            _ => None,
        }
    }

    /// The size of conductor `t` of part `o`: the template's, else the part's own.
    fn of(o: &Object, t: Option<&Object>) -> Size {
        let unit = o
            .get(SIZE_UNIT_KEY)
            .and_then(Value::as_int)
            .map_or(CrossSectionUnit::AsInProject, CrossSectionUnit::from_code);
        t.and_then(|t| {
            t.get(cp::CROSS_SECTION_KEY)
                .or_else(|| t.props.get(cp::CROSS_SECTION_KEY, 1))
        })
        .or_else(|| o.get(SIZE_KEY))
        .or_else(|| o.get(pn::CROSS_SECTION_KEY))
        .and_then(|v| Size::of_value(v, unit))
        .unwrap_or_default()
    }
}

fn area(v: f64) -> Value {
    Value::Quantity(Quantity::in_base(UnitGroup::Area, v))
}

fn length(v: f64) -> Value {
    Value::Quantity(Quantity::in_base(UnitGroup::Length, v))
}

/// Two colours in one text as master data write them (HLIB-028): `GNYE`, and `a-b` for
/// colours that are no two-letter codes.
fn joined(color: &str, stripe: &str) -> String {
    let code = |c: &str| pn::COLOR_CODES.contains(&c);
    match (color.trim(), stripe.trim()) {
        (c, "") => c.to_string(),
        (c, s) if code(c) && code(s) => format!("{c}{s}"),
        (c, s) => format!("{c}-{s}"),
    }
}

/// The exact definition of `report` named `name`.
fn definition(report: ReportRole, name: &str) -> &'static str {
    fd::library()
        .definitions
        .iter()
        .find(|d| d.report == report && d.name() == name)
        .map_or("", |d| d.key.as_str())
}

/// Function templates in the making, numbered on from what the part has.
struct Templates {
    part: ObjectId,
    next: i64,
    out: Vec<Change>,
}

impl Templates {
    fn add(&mut self, definition: &str, values: impl IntoIterator<Item = (&'static str, Value)>) {
        let mut o = Object::new(ft::CLASS);
        o.parent = Some(self.part);
        let own = [
            (ft::DEFINITION_KEY, Value::Text(definition.into())),
            (ft::POSITION_KEY, Value::Int(self.next)),
        ];
        for (k, v) in own.into_iter().chain(values) {
            if v.as_text().is_none_or(|t| !t.is_empty()) {
                o.props.insert_raw(k, 0, v);
            }
        }
        self.next += 1;
        self.out.push(Change::Insert(o));
    }

    fn conductor(&mut self, color: String, section: Option<f64>, shield: &str, p: Potential) {
        let mut v = vec![
            (cp::COLOR_KEY, Value::Text(color)),
            (cp::SHIELD_KEY, Value::Text(shield.into())),
        ];
        v.extend(section.map(|s| (cp::CROSS_SECTION_KEY, Value::Dec(s))));
        if p != Potential::Undefined {
            v.push((cp::POTENTIAL_KEY, Value::Int(p.code())));
        }
        self.add(definition(ReportRole::Connection, "Conductor / wire"), v);
    }
}

fn templates(doc: &Document, part: ObjectId) -> Templates {
    let last = ft::templates(doc, part)
        .last()
        .and_then(|t| t.get(ft::POSITION_KEY).and_then(Value::as_int));
    Templates {
        part,
        next: last.unwrap_or(0) + 1,
        out: Vec::new(),
    }
}

/// The first text of a plain or multilingual value.
fn first_text(v: Option<&Value>) -> String {
    match v {
        Some(Value::Text(t)) => t.trim().to_string(),
        Some(Value::MlText(m)) => {
            m.0.values()
                .find(|t| !t.trim().is_empty())
                .map_or(String::new(), |t| t.trim().to_string())
        }
        _ => String::new(),
    }
}

fn wire(doc: &Document, o: &Object) -> Vec<Change> {
    let conductors = cp::conductors(doc, o.id);
    let color = first_text(o.get("part.color"));
    let Some(t) = conductors.first() else {
        let section = pn::cross_section(o);
        if color.is_empty() && section.is_none() {
            return Vec::new();
        }
        let mut new = templates(doc, o.id);
        let color = joined(&color, o.text(pn::STRIPE_COLOR_KEY));
        new.conductor(color, section, "", Potential::Undefined);
        return new.out;
    };
    let mut out = Vec::new();
    let size = Size::of(o, Some(t));
    if o.get(pn::CROSS_SECTION_KEY).is_none() {
        out.extend(
            size.section
                .map(|s| Change::set(o.id, pn::CROSS_SECTION_KEY, area(s))),
        );
    }
    if o.get(pn::OUTSIDE_DIAMETER_KEY).is_none() {
        out.extend(
            size.diameter
                .map(|d| Change::set(o.id, pn::OUTSIDE_DIAMETER_KEY, length(d))),
        );
    }
    let given = t.text(cp::COLOR_KEY).trim();
    if color.is_empty() && !given.is_empty() {
        // The colour is a translatable text on the part.
        let v = Value::MlText(crate::value::MlText::single(
            crate::value::Lang::new("en"),
            given,
        ));
        out.extend(pn::set_wire_color(o, &v));
    }
    out
}

/// A node of a cable's content in the making.
fn node(parent: ObjectId, kind: Node, name: &str, order: usize) -> Object {
    let mut o = Object::new(hc::NODE_CLASS);
    o.parent = Some(parent);
    for (k, v) in [
        (hc::NODE_KIND_KEY, Value::Text(kind.key().into())),
        (hc::NODE_NAME_KEY, Value::Text(name.into())),
        (hc::NODE_ORDER_KEY, Value::Int(order as i64)),
    ] {
        o.props.insert_raw(k, 0, v);
    }
    o
}

fn cable(doc: &Document, o: &Object, t: ItemType) -> Vec<Change> {
    let conductors = cp::conductors(doc, o.id);
    let content = hc::children(doc, o.id);
    let mut out = match (content.is_empty(), conductors.is_empty()) {
        (true, false) => content_of(o, &conductors),
        (false, true) => conductors_of(doc, o.id),
        _ => Vec::new(),
    };
    if t == ItemType::PrefabricatedCable {
        out.extend(ends(doc, o, &conductors, &out));
    }
    out
}

/// A cable's content from its conductors (HLIB-028): a sheath with one insulated wire per
/// conductor. What conductors name as their shield is a shield around them; a conductor of
/// potential SH gives it its cross-section, and a shield without one is not conductive.
fn content_of(o: &Object, conductors: &[&Object]) -> Vec<Change> {
    let sheath = node(o.id, Node::Insulator, "Sheath", 0);
    let shield_of = |t: &Object| t.text(cp::SHIELD_KEY).trim().to_string();
    let is_shield = |t: &Object| cp::potential_of(t.get(cp::POTENTIAL_KEY)) == Potential::SH;
    let mut names: Vec<String> = Vec::new();
    let named = conductors.iter().map(|t| shield_of(t));
    // A shield no conductor names stands beside them, under its own conductor's name.
    let alone = conductors
        .iter()
        .filter(|t| is_shield(t) && shield_of(t).is_empty())
        .map(|t| t.text(cp::COLOR_KEY).trim().to_string());
    for n in named.chain(alone).filter(|n| !n.is_empty()) {
        if !names.contains(&n) {
            names.push(n);
        }
    }
    let mut out = Vec::new();
    let mut shields: Vec<Object> = names
        .iter()
        .enumerate()
        .map(|(k, n)| node(sheath.id, Node::Shield, n, k))
        .collect();
    let (screens, wires): (Vec<&Object>, Vec<&Object>) =
        conductors.iter().copied().partition(|t| is_shield(t));
    for (s, n) in shields.iter_mut().zip(&names) {
        // Its own conductor is the one of its name, or the one that names it.
        let own = screens
            .iter()
            .find(|t| t.text(cp::COLOR_KEY).trim() == n || shield_of(t) == *n);
        let section = own
            .and_then(|t| t.get(cp::CROSS_SECTION_KEY))
            .and_then(|v| Size::of_value(v, CrossSectionUnit::Mm2))
            .and_then(|z| z.section);
        s.props
            .insert_raw(hc::NODE_CONDUCTIVE_KEY, 0, Value::Bool(section.is_some()));
        if let Some(a) = section {
            s.props.insert_raw(hc::NODE_SECTION_KEY, 0, area(a));
        }
    }
    let mut made = Vec::new();
    for (k, t) in wires.iter().enumerate() {
        let number = (k + 1).to_string();
        let color = t.text(cp::COLOR_KEY).trim();
        let name = if color.is_empty() { &number } else { color };
        let parent = names
            .iter()
            .position(|n| *n == shield_of(t))
            .map_or(sheath.id, |s| shields[s].id);
        let mut w = node(parent, Node::Wire, name, names.len() + k);
        let size = Size::of(o, Some(t));
        let diameter = size.diameter.or(size.section.map(pn::bare_diameter));
        let mut set = |k: &str, v: Value| w.props.insert_raw(k, 0, v);
        set(hc::NODE_INSULATION_KEY, Value::Bool(true));
        if let Some(a) = size.section {
            set(hc::NODE_SECTION_KEY, area(a));
        }
        if let Some(d) = diameter {
            set(hc::NODE_DIAMETER_KEY, length(d));
        }
        // A number is a name only; a colour is one of the codes or `#rrggbb`.
        if let Some((a, b)) = pn::two_colors(color) {
            set(hc::NODE_COLOR_KEY, Value::Text(a));
            set(hc::NODE_STRIPE_KEY, Value::Text(b));
        } else if pn::COLOR_CODES.contains(&color.to_uppercase().as_str()) {
            set(hc::NODE_COLOR_KEY, Value::Text(color.to_uppercase()));
        } else if color.starts_with('#') {
            set(hc::NODE_COLOR_KEY, Value::Text(color.into()));
        }
        made.push(w);
    }
    out.push(Change::Insert(sheath));
    out.extend(shields.into_iter().chain(made).map(Change::Insert));
    out
}

/// A cable's function definitions from its content (HLIB-028): the cable, a conductor per
/// wire, and per shield its definition and a conductor of potential SH.
fn conductors_of(doc: &Document, cable: ObjectId) -> Vec<Change> {
    let mut new = templates(doc, cable);
    let main = definition(ReportRole::Cable, "Cable definition");
    if ft::templates(doc, cable).is_empty() {
        new.add(main, []);
    }
    fn walk<'a>(
        doc: &'a Document,
        at: ObjectId,
        shield: &str,
        out: &mut Vec<(&'a Object, String)>,
    ) {
        for n in hc::children(doc, at) {
            out.push((n, shield.to_string()));
            let own = n.text(hc::NODE_NAME_KEY);
            let inner = if hc::node_kind(n) == Some(Node::Shield) {
                own
            } else {
                shield
            };
            walk(doc, n.id, inner, out);
        }
    }
    let mut nodes = Vec::new();
    walk(doc, cable, "", &mut nodes);
    for (n, shield) in &nodes {
        let section = number(n, hc::NODE_SECTION_KEY);
        let name = n.text(hc::NODE_NAME_KEY);
        match hc::node_kind(n) {
            Some(Node::Wire) => {
                let color = joined(n.text(hc::NODE_COLOR_KEY), n.text(hc::NODE_STRIPE_KEY));
                let color = if color.is_empty() {
                    name.to_string()
                } else {
                    color
                };
                new.conductor(color, section, shield, Potential::Undefined);
            }
            Some(Node::Shield) => {
                new.add(
                    definition(ReportRole::Shield, "Shield, Cable definition"),
                    [(ft::DESCRIPTION_KEY, Value::Text(name.into()))],
                );
                let on = n.get(hc::NODE_CONDUCTIVE_KEY).and_then(Value::as_bool);
                let section = section.filter(|_| on != Some(false));
                new.conductor(name.to_string(), section, shield, Potential::SH);
            }
            _ => {}
        }
    }
    new.out
}

/// What a prefabricated cable carries at its ends (HLIB-028): its first two modules, and the
/// pins its conductors' ends name, by the module's identifier.
fn ends(doc: &Document, o: &Object, conductors: &[&Object], made: &[Change]) -> Vec<Change> {
    let mut out = Vec::new();
    let rows = ps::POSITIONS.of(doc, o.id);
    let id = |r: &Object| {
        [ps::POS_DT_ID_KEY, ps::POS_DT_KEY]
            .into_iter()
            .map(|k| r.text(k).trim().to_string())
            .find(|t| !t.is_empty())
    };
    let modules: Vec<(String, &Object)> = rows
        .iter()
        .take(2)
        .filter_map(|r| Some((id(r)?, *r)))
        .collect();
    let mut objects: [Option<&Object>; 2] = [None, None];
    for ((side, _), (_, r)) in END_KEYS.iter().zip(&modules) {
        let k = usize::from(*side == EndSide::B);
        let (n, v) = (r.text(ps::POS_PART_KEY), r.text(ps::POS_VARIANT_KEY));
        match hm::end_object(o, *side) {
            Some((n, v)) => objects[k] = crate::parts::find(doc, &n, &v),
            None => {
                if let Ok(c) = hm::set_end(doc, o.id, *side, Some((n, v))) {
                    out.extend(c);
                    objects[k] = crate::parts::find(doc, n, v);
                }
            }
        }
    }
    if !hm::mapping(doc, o.id).is_empty() {
        return out;
    }
    // The wires in the conductors' order: just made, or there already.
    let new = made.iter().filter_map(|c| match c {
        Change::Insert(n) if hc::node_kind(n) == Some(Node::Wire) => Some(n.id),
        _ => None,
    });
    let mut wires: Vec<ObjectId> = new.collect();
    if wires.is_empty() {
        wires = hc::wires(doc, o.id).iter().map(|w| w.id).collect();
    }
    let run = conductors
        .iter()
        .filter(|t| cp::potential_of(t.get(cp::POTENTIAL_KEY)) != Potential::SH);
    for (t, w) in run.zip(wires) {
        for (_, key) in END_KEYS {
            let Some((module, pin)) = t.text(key).trim().split_once(':') else {
                continue;
            };
            let Some(k) = modules.iter().position(|(m, _)| m == module.trim()) else {
                continue;
            };
            let Some(pin) = objects[k].and_then(|x| pin_named(doc, x, pin.trim())) else {
                continue;
            };
            out.push(hm::row(o.id, w, END_KEYS[k].0, &pin));
        }
    }
    out
}

/// The designation of the pin of `o` called `name`: its designation, a connection point of
/// it, or its row in the list of function definitions.
fn pin_named(doc: &Document, o: &Object, name: &str) -> Option<String> {
    let pins = pn::pins(doc, o.id);
    let by = |k: &str| pins.iter().find(|p| p.text(k) == name).copied();
    by(pn::DESIGNATION_KEY)
        .or_else(|| by(pn::CP_KEY))
        .or_else(|| {
            let row: usize = name.parse().ok()?;
            pins.get(row.checked_sub(1)?).copied()
        })
        .map(|p| p.text(pn::DESIGNATION_KEY).to_string())
}

fn placement(t: &Rigid) -> Placement {
    Placement {
        t: t.translation,
        q: t.rotation,
        scale: 1.0,
    }
}

/// Imports the 3D macro of part `part` into its 3D window (HLIB-031): `objects` as loaded
/// from the macro, parents before children, with the `models` they name. Its bodies come in
/// as a group, its handles and mounting points as the window's, the macro's own handle as
/// the main handle at the origin (HLIB-054). What an earlier import brought is replaced,
/// everything else in the window stays. Its connection point pattern follows with
/// [`update_pattern`].
pub fn import_macro(
    doc: &Document,
    part: ObjectId,
    name: &str,
    objects: &[Object],
    models: &HashMap<String, Model>,
) -> Result<Vec<Change>, String> {
    let mut at: HashMap<ObjectId, Rigid> = HashMap::new();
    for o in objects {
        let above = o.parent.and_then(|p| at.get(&p)).copied();
        if p3::is_item(o) || l3::kind(o).is_some() {
            let t = above
                .unwrap_or(Rigid::IDENTITY)
                .then_inner(&p3::placement(o));
            at.insert(o.id, t);
        }
    }
    let mut group = Object::new(w3::CLASS);
    group.parent = Some(part);
    let bodies: Vec<(&Object, &Model)> = objects
        .iter()
        .filter(|o| p3::is_item(o))
        .filter_map(|o| Some((o, models.get(o.text(p3::MODEL_KEY))?)))
        .collect();
    if bodies.is_empty() {
        return Err("The 3D macro holds no geometry".into());
    }
    let mark = |mut o: Object| {
        o.props.insert_raw(FROM_MACRO_KEY, 0, Value::Bool(true));
        Change::Insert(o)
    };
    group
        .props
        .insert_raw(w3::NAME_KEY, 0, Value::Text(name.into()));
    let gid = group.id;
    let old: Vec<ObjectId> = w3::objects(doc, part)
        .into_iter()
        .filter(|o| from_macro(o))
        .map(|o| o.id)
        .collect();
    let mut out: Vec<Change> = old
        .iter()
        .flat_map(|id| doc.subtree(*id))
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .map(Change::Remove)
        .collect();
    out.push(mark(group));
    for (o, m) in bodies {
        let mut b = Object::new(w3::CLASS);
        b.parent = Some(gid);
        let n = o.text(p3::NAME_KEY);
        let n = if n.is_empty() { name } else { n };
        for (k, v) in [
            (w3::NAME_KEY, n.to_string()),
            (
                crate::harness_window_exchange::MESH_KEY,
                crate::base64::encode(&m.encode()),
            ),
        ] {
            b.props.insert_raw(k, 0, Value::Text(v));
        }
        let id = b.id;
        out.push(mark(b));
        out.extend(w3::set_placement(id, &placement(&at[&o.id])));
    }
    let gone = |o: &Object| old.contains(&o.id);
    let main = w3::objects(doc, part)
        .into_iter()
        .any(|o| matches!(w3::aux(o), Some(Aux::MainHandle { .. })) && !gone(o));
    let main = (!main).then(|| {
        (
            Aux::MainHandle {
                mounting: Vec::new(),
            },
            "G1",
            Rigid::IDENTITY,
        )
    });
    let logic = objects.iter().filter_map(|o| {
        let a = match l3::kind(o)? {
            Kind::Handle => Aux::Handle,
            Kind::MountingPoint => Aux::MountingPoint,
            _ => return None,
        };
        Some((a, o.text(l3::NAME_KEY), at[&o.id]))
    });
    for (a, n, t) in main.into_iter().chain(logic) {
        let (id, cs) = w3::new_aux(part, &a, &placement(&t), n);
        out.extend(cs);
        out.push(Change::set(id, FROM_MACRO_KEY, Value::Bool(true)));
    }
    Ok(out)
}

/// Whether window object `o` came with the part's 3D macro.
pub fn from_macro(o: &Object) -> bool {
    o.get(FROM_MACRO_KEY).and_then(Value::as_bool) == Some(true)
}

/// Whether part `part` has a 3D body already, so that its macro is not imported unasked.
pub fn has_body(doc: &Document, part: ObjectId) -> bool {
    w3::objects(doc, part).iter().any(|o| w3::aux(o).is_none())
}

/// The points a macro brings for the pins (HLIB-031): its local pattern in the coordinates
/// of its handle.
pub fn local_pattern(objects: &[Object]) -> Vec<Object> {
    let mut at: HashMap<ObjectId, Rigid> = HashMap::new();
    let mut out = Vec::new();
    for o in objects {
        let above = o.parent.and_then(|p| at.get(&p)).copied();
        if p3::is_item(o) {
            let t = above
                .unwrap_or(Rigid::IDENTITY)
                .then_inner(&p3::placement(o));
            at.insert(o.id, t);
        } else if o.class == pd::POINT_CLASS {
            let p = above.unwrap_or(Rigid::IDENTITY).apply(position(o));
            let mut c = o.clone();
            for (k, v) in POSITION_KEYS.iter().zip([p.x, p.y, p.z]) {
                c.props.insert_raw(k, 0, Value::Coord(v));
            }
            out.push(c);
        }
    }
    out
}

const POSITION_KEYS: [&str; 3] = [
    "cpp_point.x_position",
    "cpp_point.y_position",
    "cpp_point.z_position",
];

fn number(o: &Object, key: &str) -> Option<f64> {
    match o.get(key)? {
        Value::Dec(v) | Value::Coord(v) => Some(*v),
        Value::Quantity(q) => Some(q.base),
        _ => None,
    }
}

fn position(o: &Object) -> Vec3 {
    let [x, y, z] = POSITION_KEYS.map(|k| number(o, k).unwrap_or(0.0));
    v3(x, y, z)
}

/// Update connection point pattern (HLIB-031): the single pins of part `part` go to the
/// places of `local`, its macro's pattern, or without one of the pattern it names. A place
/// is a pin's by its name; places without a name take the remaining pins in order. Pins
/// without a place stand in the default arrangement. `size` is the pin size where the
/// pattern has none.
pub fn update_pattern(
    doc: &Document,
    part: ObjectId,
    local: &[Object],
    size: f64,
) -> Result<Vec<Change>, String> {
    let o = doc.get(part).ok_or("No such part")?;
    let t = hl::item_type(o).ok_or("The part has no harness item type")?;
    let pins: Vec<&Object> = pn::top_pins(doc, part)
        .into_iter()
        .filter(|p| pn::kind(p) == pn::PinKind::Single)
        .collect();
    let points: Vec<&Object> = if local.is_empty() {
        pd::pattern(doc, o.text(pd::PATTERN_KEY))
            .map(|p| pd::points(doc, p.id))
            .unwrap_or_default()
    } else {
        local.iter().collect()
    };
    if points.is_empty() {
        return Err("The part has no connection point pattern".into());
    }
    let mut free: Vec<&Object> = pins;
    let mut placed: Vec<(&Object, &Object)> = Vec::new();
    let (unnamed, named): (Vec<&Object>, Vec<&Object>) = points
        .into_iter()
        .partition(|p| p.text(pd::POINT_DESIGNATION_KEY).trim().is_empty());
    for p in named {
        let cp = p.text(pd::POINT_DESIGNATION_KEY).trim();
        let plug = p.text(crate::point_pattern3d::PLUG_KEY).trim();
        let full = format!("{plug}:{cp}");
        let fits = |x: &&Object| {
            if plug.is_empty() {
                x.text(pn::CP_KEY) == cp
                    || x.text(pn::DESIGNATION_KEY) == cp
                    || pn::full_name(t, x) == cp
            } else {
                pn::full_name(t, x) == full
            }
        };
        if let Some(k) = free.iter().position(fits) {
            placed.push((free.remove(k), p));
        }
    }
    let n = unnamed.len().min(free.len());
    placed.extend(free.drain(..n).zip(unnamed));
    let mut out = Vec::new();
    for (pin, p) in placed {
        out.extend(w3::set_pin_position(pin.id, position(p)));
        // The pin is as thick as the largest conductor its place takes.
        let radius = number(p, "cpp_point.max_cross_section")
            .filter(|a| *a > 0.0)
            .map_or(size, |a| pn::bare_diameter(a) / 2.0);
        out.push(Change::set(pin.id, pn::RADIUS_KEY, Value::Dec(radius)));
        let mut own = false;
        for (from, to) in [
            ("cpp_point.additional_length", "harness_pin.extra_length"),
            ("cpp_point.stripping_length", "harness_pin.stripping_length"),
        ] {
            if let Some(v) = number(p, from).filter(|v| *v > 0.0) {
                out.push(Change::set(pin.id, to, length(v)));
                own = true;
            }
        }
        if own {
            out.push(Change::set(pin.id, pn::CUSTOMIZE_KEY, Value::Bool(true)));
        }
    }
    let rest = crate::harness_functions::arrangement(free.len());
    for (pin, [x, y, z]) in free.into_iter().zip(rest) {
        out.extend(w3::set_pin_position(pin.id, v3(x, y, z)));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::{Session, apply_raw};
    use crate::harness_part::{self as hp, NewItem};

    fn library() -> (Document, ObjectId) {
        let mut doc = Document::new();
        let mut root = crate::parts::new_database("Lib");
        let cats: Vec<hl::Category> = ItemType::ALL
            .iter()
            .map(|t| hl::Category {
                path: vec![t.label().to_string()],
                item_type: *t,
            })
            .collect();
        root.props.insert_raw(
            hl::CATEGORIES_KEY,
            0,
            Value::Text(hl::categories_text(&cats)),
        );
        let id = root.id;
        doc.insert(root);
        (doc, id)
    }

    fn part(doc: &mut Document, t: ItemType, number: &str) -> ObjectId {
        let d = NewItem {
            number: number.into(),
            category: t.label().into(),
            ..NewItem::default()
        };
        let root = doc
            .of_class(crate::parts::DATABASE_CLASS)
            .next()
            .unwrap()
            .id;
        let (id, cs) = hp::new_item(doc, root, t, &d).unwrap();
        apply_raw(doc, vec![cs]);
        id
    }

    fn set(doc: &mut Document, id: ObjectId, key: &str, v: Value) {
        apply_raw(doc, vec![Change::set(id, key, v)]);
    }

    /// Adds a conductor to `part`: its colour or number, cross-section, shield, potential.
    fn conductor(
        doc: &mut Document,
        part: ObjectId,
        color: &str,
        section: Option<f64>,
        shield: &str,
        p: Potential,
    ) -> ObjectId {
        let mut t = templates(doc, part);
        t.conductor(color.into(), section, shield, p);
        let Change::Insert(o) = &t.out[0] else {
            unreachable!()
        };
        let id = o.id;
        apply_raw(doc, t.out);
        id
    }

    fn done(doc: &mut Document, part: ObjectId) {
        let cs = complete(doc, part);
        apply_raw(doc, cs);
        assert_eq!(complete(doc, part), [], "nothing is left to do");
    }

    #[test]
    fn a_wire_of_the_master_data_gets_its_colours_and_sizes() {
        // HLIB-028 AC: a green/yellow wire is green with a yellow stripe; the bending radius
        // converts both ways.
        let (mut doc, _) = library();
        let w = part(&mut doc, ItemType::Wire, "W");
        conductor(&mut doc, w, "GNYE", Some(2.0), "", Potential::Undefined);
        let unit = Value::Int(CrossSectionUnit::Mm.code());
        set(&mut doc, w, SIZE_UNIT_KEY, unit);
        set(&mut doc, w, RADIUS_KEY, Value::Text("8 mm".into()));
        done(&mut doc, w);
        let o = doc.get(w).unwrap();
        assert_eq!(first_text(o.get("part.color")), "GN");
        assert_eq!(o.text(pn::STRIPE_COLOR_KEY), "YE");
        // A length is the diameter; the cross-section follows from it.
        assert_eq!(pn::outside_diameter(o), Some(2.0));
        assert!((pn::cross_section(o).unwrap() - std::f64::consts::PI).abs() < 1e-9);
        assert_eq!(o.get(pn::BENDING_FACTOR_KEY), Some(&Value::Dec(4.0)));

        // The other way: a wire made in the library.
        let v = part(&mut doc, ItemType::Wire, "V");
        for (k, x) in [
            ("part.color", Value::Text("BK".into())),
            (pn::STRIPE_COLOR_KEY, Value::Text("RD".into())),
            (pn::CROSS_SECTION_KEY, area(1.5)),
            (pn::OUTSIDE_DIAMETER_KEY, length(3.0)),
            (pn::BENDING_FACTOR_KEY, Value::Dec(5.0)),
        ] {
            set(&mut doc, v, k, x);
        }
        done(&mut doc, v);
        assert_eq!(doc.get(v).unwrap().text(RADIUS_KEY), "15 mm");
        let t = cp::conductors(&doc, v)[0];
        assert_eq!(t.text(cp::COLOR_KEY), "BKRD");
        assert_eq!(t.get(cp::CROSS_SECTION_KEY), Some(&Value::Dec(1.5)));
    }

    #[test]
    fn sizes_follow_their_units() {
        use CrossSectionUnit::*;
        let near = |a: Option<f64>, b: f64| (a.unwrap() - b).abs() < 1e-3 * b;
        assert_eq!(Size::new(1.5, AsInProject).section, Some(1.5));
        assert_eq!(Size::new(1.5, AsInProject).diameter, None);
        assert!(near(Size::new(18.0, Awg).section, 0.823));
        assert!(near(Size::new(250.0, Mcm).section, 126.68));
        assert!(near(Size::new(0.1, Inch).diameter, 2.54));
        assert!(near(Size::new(1e6, Um2).section, 1.0));
    }

    #[test]
    fn a_cable_and_its_conductors_make_each_other() {
        let (mut doc, _) = library();
        let c = part(&mut doc, ItemType::Cable, "C");
        conductor(&mut doc, c, "BN", Some(0.5), "S", Potential::L);
        conductor(&mut doc, c, "GNYE", None, "", Potential::PE);
        conductor(&mut doc, c, "SH", Some(0.25), "S", Potential::SH);
        conductor(&mut doc, c, "3", None, "T", Potential::Undefined);
        set(&mut doc, c, pn::CROSS_SECTION_KEY, area(1.0));
        done(&mut doc, c);
        let sheath = hc::children(&doc, c);
        assert_eq!(sheath.len(), 1);
        let top = hc::children(&doc, sheath[0].id);
        let names = |v: &[&Object]| -> Vec<String> {
            v.iter().map(|o| o.text(hc::NODE_NAME_KEY).into()).collect()
        };
        assert_eq!(names(&top), ["S", "T", "GNYE"]);
        // The shield with a conductor of its own is conductive, the other one is not.
        assert_eq!(number(top[0], hc::NODE_SECTION_KEY), Some(0.25));
        for (s, on) in [(top[0], true), (top[1], false)] {
            assert_eq!(s.get(hc::NODE_CONDUCTIVE_KEY), Some(&Value::Bool(on)));
        }
        assert_eq!(names(&hc::children(&doc, top[0].id)), ["BN"]);
        assert_eq!(top[2].text(hc::NODE_STRIPE_KEY), "YE");
        // Without a size of its own, the part's; the diameter follows from it.
        assert_eq!(number(top[2], hc::NODE_SECTION_KEY), Some(1.0));
        let d = number(top[2], hc::NODE_DIAMETER_KEY).unwrap();
        assert!((d - pn::bare_diameter(1.0)).abs() < 1e-9);
        assert_eq!(
            top[2].get(hc::NODE_INSULATION_KEY),
            Some(&Value::Bool(true))
        );

        // The same content without function definitions gives them back.
        let old: Vec<ObjectId> = ft::templates(&doc, c).iter().map(|t| t.id).collect();
        apply_raw(&mut doc, old.into_iter().map(Change::Remove).collect());
        done(&mut doc, c);
        let made = ft::templates(&doc, c);
        assert!(made.iter().all(|t| ft::check(t).is_none()));
        assert_eq!(
            made.len(),
            1 + 3 + 2 * 2,
            "the cable, its wires, its shields"
        );
        let of = |color: &str| {
            *made
                .iter()
                .find(|t| t.text(cp::COLOR_KEY) == color)
                .unwrap()
        };
        assert_eq!(of("BN").text(cp::SHIELD_KEY), "S");
        assert_eq!(
            cp::potential_of(of("S").get(cp::POTENTIAL_KEY)),
            Potential::SH
        );
        assert_eq!(of("S").get(cp::CROSS_SECTION_KEY), Some(&Value::Dec(0.25)));
        assert_eq!(of("T").get(cp::CROSS_SECTION_KEY), None);
    }

    #[test]
    fn a_prefabricated_cable_carries_its_first_two_modules() {
        let (mut doc, _) = library();
        let plug = part(&mut doc, ItemType::Connector, "PLUG");
        for n in ["1", "2"] {
            let (_, c) = pn::add_pin(&doc, plug, n, [0.0; 3], 1.0).unwrap();
            apply_raw(&mut doc, vec![c]);
        }
        let c = part(&mut doc, ItemType::PrefabricatedCable, "C");
        for id in ["X1", "X2", "X3"] {
            let t = |s: &str| Value::Text(s.into());
            let row = [(ps::POS_PART_KEY, t("PLUG")), (ps::POS_DT_ID_KEY, t(id))];
            let (_, r) = ps::POSITIONS.add(&doc, c, &row);
            apply_raw(&mut doc, vec![r]);
        }
        let w = conductor(&mut doc, c, "BN", Some(0.5), "", Potential::L);
        for (k, v) in [(END_KEYS[0].1, "X1:2"), (END_KEYS[1].1, "X2:1")] {
            set(&mut doc, w, k, Value::Text(v.into()));
        }
        done(&mut doc, c);
        let o = doc.get(c).unwrap();
        for s in [EndSide::A, EndSide::B] {
            assert_eq!(hm::end_object(o, s).unwrap().0, "PLUG");
        }
        let node = hc::wires(&doc, c)[0].id;
        let mut m = hm::mapping(&doc, c);
        m.sort_by_key(|r| r.2.clone());
        assert_eq!(
            m,
            [
                (node, EndSide::B, Some("1".into())),
                (node, EndSide::A, Some("2".into()))
            ]
        );
    }

    #[test]
    fn pins_and_function_definitions_make_each_other() {
        let (mut doc, _) = library();
        let a = part(&mut doc, ItemType::Connector, "A");
        for n in ["1", "2"] {
            let (_, c) = pn::add_pin(&doc, a, n, [0.0; 3], 1.0).unwrap();
            apply_raw(&mut doc, vec![c]);
        }
        done(&mut doc, a);
        let made = ft::templates(&doc, a);
        assert_eq!(made.len(), 2);
        let b = part(&mut doc, ItemType::Connector, "B");
        let copies = ft::copy_to(&doc, a, b, true);
        apply_raw(&mut doc, copies);
        done(&mut doc, b);
        let names: Vec<&str> = pn::pins(&doc, b)
            .iter()
            .map(|p| p.text(pn::DESIGNATION_KEY))
            .collect();
        assert_eq!(names, ["1", "2"]);
    }

    #[test]
    fn a_macro_is_taken_over_and_its_pattern_only_on_request() {
        // HLIB-031 AC: named places; a changed pattern does nothing until Update.
        let (mut doc, root) = library();
        let con = part(&mut doc, ItemType::Connector, "CON");
        for n in ["1", "2", "3", "4"] {
            let (_, c) = pn::add_pin(&doc, con, n, [0.0; 3], 1.0).unwrap();
            apply_raw(&mut doc, vec![c]);
        }
        let model = Model::cuboid(v3(0.0, 0.0, 0.0), v3(10.0, 10.0, 10.0));
        let at = Rigid {
            translation: v3(5.0, 0.0, 0.0),
            ..Rigid::IDENTITY
        };
        let mut item = p3::new_item(root, "Body", "hash", &at, "");
        item.parent = None;
        let point = |n: &str, x: f64| {
            let mut p = crate::point_pattern3d::new_point(item.id, n);
            p.props.insert_raw(POSITION_KEYS[0], 0, Value::Coord(x));
            p
        };
        let mut second = point("2", 1.0);
        for (k, v) in [
            ("cpp_point.stripping_length", 7.0),
            ("cpp_point.additional_length", 30.0),
        ] {
            second.props.insert_raw(k, 0, Value::Dec(v));
        }
        let handle = l3::handle(item.id, "H", &Rigid::IDENTITY);
        let objects = [
            item.clone(),
            handle,
            second,
            point("", 2.0),
            point("9", 3.0),
        ];
        let models = HashMap::from([("hash".to_string(), model)]);
        assert!(!has_body(&doc, con));
        let cs = import_macro(&doc, con, "Macro", &objects, &models).unwrap();
        apply_raw(&mut doc, cs);
        assert!(has_body(&doc, con));
        let local = local_pattern(&objects);
        let cs = update_pattern(&doc, con, &local, 0.5).unwrap();
        apply_raw(&mut doc, cs);
        let x = |doc: &Document, n: &str| {
            let p = *pn::pins(doc, con)
                .iter()
                .find(|p| p.text(pn::DESIGNATION_KEY) == n)
                .unwrap();
            (w3::pin_position(p).x, p.clone())
        };
        // 2 by its name, 1 as the first without one, 3 and 4 in the default arrangement.
        assert_eq!((x(&doc, "2").0, x(&doc, "1").0), (6.0, 7.0));
        let two = x(&doc, "2").1;
        assert_eq!(number(&two, "harness_pin.stripping_length"), Some(7.0));
        assert_eq!(number(&two, "harness_pin.extra_length"), Some(30.0));
        assert_eq!(two.get(pn::CUSTOMIZE_KEY), Some(&Value::Bool(true)));
        assert_eq!(two.get(pn::RADIUS_KEY), Some(&Value::Dec(0.5)));
        // The placement origin is the macro's handle, and the window keeps the handle H.
        assert_eq!(
            crate::harness_part_logic::main_handle(&doc, con).0,
            v3(0.0, 0.0, 0.0)
        );
        let named = |doc: &Document| -> Vec<String> {
            w3::objects(doc, con)
                .iter()
                .map(|o| o.text(w3::NAME_KEY).to_string())
                .collect()
        };
        let before = named(&doc);
        assert!(before.contains(&"H".to_string()) && before.contains(&"Body".to_string()));
        // Taken over again, the old bodies and handles go.
        let cs = import_macro(&doc, con, "Macro", &objects, &models).unwrap();
        apply_raw(&mut doc, cs);
        assert_eq!(named(&doc).len(), before.len());

        // Without a local pattern the assigned one counts, and only when asked.
        let (p, c) = pd::new_pattern(&doc, root);
        apply_raw(&mut doc, vec![c]);
        let name = doc.get(p).unwrap().text(pd::PATTERN_NAME_KEY).to_string();
        set(&mut doc, con, pd::PATTERN_KEY, Value::Text(name));
        let (one, c) = pd::add_point(&doc, p, "1");
        apply_raw(&mut doc, vec![c]);
        set(&mut doc, one, POSITION_KEYS[0], Value::Coord(9.0));
        done(&mut doc, con);
        assert_eq!(x(&doc, "1").0, 7.0);
        let cs = update_pattern(&doc, con, &[], 0.5).unwrap();
        // The result is one step of the undo list like any other.
        let mut s = Session::new(doc, crate::props::PropertyRegistry::standard());
        s.commit("Update connection point pattern", cs).unwrap();
        assert_eq!(x(&s.doc, "1").0, 9.0);
    }
}
