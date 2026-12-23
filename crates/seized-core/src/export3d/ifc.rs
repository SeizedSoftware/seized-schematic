//! The IFC export's content (P3D-047, ADR-0246): the items of a layout space with the IFC
//! object their scheme maps them to, the enclosures with their doors open, and the
//! properties of the scheme's mapping table.

use serde::{Deserialize, Serialize};
use sha2::Digest as _;

use super::content::mounted_on;
use super::{Context, Scheme, Solid, is_enclosure, solid_of};
use crate::filter::{Criterion, Filter, Operator, Row};
use crate::mechanics3d as m3;
use crate::model_view::Models;
use crate::object::{Document, Object, ObjectId};
use crate::value::{DisplayFormat, Value};
use seized_geom::model3d::{Quat, Rigid};
use seized_geom::view3d::{Vec3, v3};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum IfcVersion {
    Ifc2x3,
    #[default]
    Ifc4,
    Ifc4x3,
}

impl IfcVersion {
    pub const ALL: [IfcVersion; 3] = [IfcVersion::Ifc2x3, IfcVersion::Ifc4, IfcVersion::Ifc4x3];

    pub fn label(self) -> &'static str {
        match self {
            IfcVersion::Ifc2x3 => "IFC 2x3",
            IfcVersion::Ifc4 => "IFC 4",
            IfcVersion::Ifc4x3 => "IFC 4.3",
        }
    }
}

/// What an item can become in the building model. IFC 2x3 has no classes for most of them,
/// so there they are written as the next more general one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum IfcObject {
    #[default]
    BuildingElementProxy,
    ElectricDistributionBoard,
    ProtectiveDevice,
    SwitchingDevice,
    Controller,
    Sensor,
    Actuator,
    ElectricMotor,
    Transformer,
    ElectricAppliance,
    JunctionBox,
    Outlet,
    CableCarrierSegment,
    CableSegment,
    Member,
    Plate,
}

impl IfcObject {
    pub const ALL: [IfcObject; 16] = [
        IfcObject::BuildingElementProxy,
        IfcObject::ElectricDistributionBoard,
        IfcObject::ProtectiveDevice,
        IfcObject::SwitchingDevice,
        IfcObject::Controller,
        IfcObject::Sensor,
        IfcObject::Actuator,
        IfcObject::ElectricMotor,
        IfcObject::Transformer,
        IfcObject::ElectricAppliance,
        IfcObject::JunctionBox,
        IfcObject::Outlet,
        IfcObject::CableCarrierSegment,
        IfcObject::CableSegment,
        IfcObject::Member,
        IfcObject::Plate,
    ];

    /// Its name in the standard (IFC 4).
    pub fn label(self) -> &'static str {
        match self {
            IfcObject::BuildingElementProxy => "IfcBuildingElementProxy",
            IfcObject::ElectricDistributionBoard => "IfcElectricDistributionBoard",
            IfcObject::ProtectiveDevice => "IfcProtectiveDevice",
            IfcObject::SwitchingDevice => "IfcSwitchingDevice",
            IfcObject::Controller => "IfcController",
            IfcObject::Sensor => "IfcSensor",
            IfcObject::Actuator => "IfcActuator",
            IfcObject::ElectricMotor => "IfcElectricMotor",
            IfcObject::Transformer => "IfcTransformer",
            IfcObject::ElectricAppliance => "IfcElectricAppliance",
            IfcObject::JunctionBox => "IfcJunctionBox",
            IfcObject::Outlet => "IfcOutlet",
            IfcObject::CableCarrierSegment => "IfcCableCarrierSegment",
            IfcObject::CableSegment => "IfcCableSegment",
            IfcObject::Member => "IfcMember",
            IfcObject::Plate => "IfcPlate",
        }
    }
}

/// Where a mapped property is read (P3D-047: from 3D functions or parts).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Source {
    #[default]
    Function,
    Part,
}

impl Source {
    pub const ALL: [Source; 2] = [Source::Function, Source::Part];

    pub fn label(self) -> &'static str {
        match self {
            Source::Function => "Function",
            Source::Part => "Part",
        }
    }

    /// The object `o`'s properties are read from.
    fn of<'a>(self, doc: &'a Document, o: &'a Object) -> Option<&'a Object> {
        match self {
            Source::Function => Some(o),
            Source::Part => crate::placement3d::part_of(doc, o),
        }
    }
}

/// A row of the IFC object table: the items whose property `key` matches `value` (wildcards
/// allowed) become `object`. The first matching row counts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ObjectRule {
    pub source: Source,
    pub key: String,
    pub value: String,
    pub object: IfcObject,
    /// Written with their geometry, else with their properties only.
    pub graphics: bool,
}

/// The type a mapped property is written with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ValueType {
    /// What the property's own value is: a number, a truth value or a text.
    #[default]
    Automatic,
    Label,
    Text,
    Identifier,
    Real,
    Integer,
    Boolean,
    Length,
    Mass,
    Voltage,
    Current,
    Power,
}

impl ValueType {
    pub const ALL: [ValueType; 12] = [
        ValueType::Automatic,
        ValueType::Label,
        ValueType::Text,
        ValueType::Identifier,
        ValueType::Real,
        ValueType::Integer,
        ValueType::Boolean,
        ValueType::Length,
        ValueType::Mass,
        ValueType::Voltage,
        ValueType::Current,
        ValueType::Power,
    ];

    /// Its name in the standard, and the unit its numbers are written in.
    pub fn names(self) -> (&'static str, &'static str) {
        match self {
            ValueType::Automatic => ("Automatic", ""),
            ValueType::Label => ("IfcLabel", ""),
            ValueType::Text => ("IfcText", ""),
            ValueType::Identifier => ("IfcIdentifier", ""),
            ValueType::Real => ("IfcReal", ""),
            ValueType::Integer => ("IfcInteger", ""),
            ValueType::Boolean => ("IfcBoolean", ""),
            ValueType::Length => ("IfcLengthMeasure", "mm"),
            ValueType::Mass => ("IfcMassMeasure", "kg"),
            ValueType::Voltage => ("IfcElectricVoltageMeasure", "V"),
            ValueType::Current => ("IfcElectricCurrentMeasure", "A"),
            ValueType::Power => ("IfcPowerMeasure", "W"),
        }
    }

    /// The type written as its IFC name, with or without `Ifc`, or as its unit.
    pub fn from_text(t: &str) -> Option<ValueType> {
        let t = t.trim();
        ValueType::ALL.into_iter().skip(1).find(|v| {
            let (name, unit) = v.names();
            name.eq_ignore_ascii_case(t)
                || name[3..].eq_ignore_ascii_case(t)
                || (!unit.is_empty() && unit == t)
        })
    }
}

/// A property of an IFC property set (P3D-047: the customer's own sets).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct SetProperty {
    pub set: String,
    pub name: String,
    pub value_type: ValueType,
}

/// A row of the IFC properties table: property `key` of the items that become `object`
/// (all without one) as an IFC property.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct PropertyRule {
    pub object: Option<IfcObject>,
    pub source: Source,
    pub key: String,
    pub target: SetProperty,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct IfcOptions {
    pub version: IfcVersion,
    pub objects: Vec<ObjectRule>,
    pub properties: Vec<PropertyRule>,
    /// The imported property sets, offered in the properties table.
    pub sets: Vec<SetProperty>,
}

impl Default for IfcOptions {
    fn default() -> Self {
        let part = |key: &str, name: &str| PropertyRule {
            object: None,
            source: Source::Part,
            key: key.into(),
            target: SetProperty {
                set: PART_SET.into(),
                name: name.into(),
                value_type: ValueType::Label,
            },
        };
        IfcOptions {
            version: IfcVersion::default(),
            objects: vec![ObjectRule {
                source: Source::Function,
                key: crate::function::DEFINITION_KEY.into(),
                value: m3::ENCLOSURE_DEFINITION.into(),
                object: IfcObject::ElectricDistributionBoard,
                graphics: true,
            }],
            properties: vec![
                part(crate::parts::NUMBER_KEY, "PartNumber"),
                part(crate::parts::MANUFACTURER_KEY, "Manufacturer"),
            ],
            sets: Vec::new(),
        }
    }
}

/// The property sets written without a mapping. `Pset_` belongs to the standard's own.
const PART_SET: &str = "SeizedSchematic_Part";
const ENCLOSURE_SET: &str = "SeizedSchematic_Enclosure";

/// The property sets of a table with the columns property set, property, and unit or value
/// type (P3D-047); a heading row is skipped. An unknown unit or type is refused with its
/// row: written as another type, the receiver would read a wrong value.
pub fn read_sets(rows: &[Vec<String>]) -> Result<Vec<SetProperty>, String> {
    let mut out: Vec<SetProperty> = Vec::new();
    for (k, row) in rows.iter().enumerate() {
        let cell = |c: usize| row.get(c).map_or("", |t| t.trim());
        let (set, name, kind) = (cell(0), cell(1), cell(2));
        if set.is_empty() && name.is_empty() {
            continue;
        }
        let value_type = match ValueType::from_text(kind) {
            Some(t) => t,
            None if kind.is_empty() => ValueType::Automatic,
            None if k == 0 => continue,
            None => return Err(format!("Row {}: unknown unit or value type {kind}", k + 1)),
        };
        if set.is_empty() || name.is_empty() {
            return Err(format!(
                "Row {}: a property set and a property are needed",
                k + 1
            ));
        }
        out.push(SetProperty {
            set: set.into(),
            name: name.into(),
            value_type,
        });
    }
    Ok(out)
}

/// A value as it is written.
#[derive(Debug, Clone, PartialEq)]
pub enum IfcValue {
    /// Its type, IfcLabel, IfcText or IfcIdentifier, and the text.
    Text(ValueType, String),
    Number(ValueType, f64),
    Integer(i64),
    Boolean(bool),
}

/// `v` as `kind`; as a label when it is no such value.
fn value(o: &Object, key: &str, kind: ValueType, f: &DisplayFormat) -> Option<IfcValue> {
    // The longest IfcLabel and IfcIdentifier the standard allows.
    const LABEL: usize = 255;
    let v = o.get(key)?;
    let text = v.display(f);
    if text.trim().is_empty() {
        return None;
    }
    let label = |t: ValueType| {
        let t = if text.chars().count() > LABEL {
            ValueType::Text
        } else {
            t
        };
        IfcValue::Text(t, text.clone())
    };
    let number = || crate::thermal::number(o, key);
    Some(match kind {
        ValueType::Automatic => match v {
            Value::Bool(b) => IfcValue::Boolean(*b),
            Value::Int(n) => IfcValue::Integer(*n),
            Value::Dec(x) | Value::Coord(x) => IfcValue::Number(ValueType::Real, *x),
            _ => label(ValueType::Label),
        },
        ValueType::Label | ValueType::Text | ValueType::Identifier => label(kind),
        ValueType::Boolean => match v {
            Value::Bool(b) => IfcValue::Boolean(*b),
            _ => label(ValueType::Label),
        },
        ValueType::Integer => match number() {
            Some(x) if x.fract() == 0.0 => IfcValue::Integer(x as i64),
            _ => label(ValueType::Label),
        },
        ValueType::Real
        | ValueType::Length
        | ValueType::Mass
        | ValueType::Voltage
        | ValueType::Current
        | ValueType::Power => match number() {
            Some(x) => IfcValue::Number(kind, x),
            None => label(ValueType::Label),
        },
    })
}

/// A property set with its properties by name.
pub type PropertySet = (String, Vec<(String, IfcValue)>);

/// One element of the IFC file.
#[derive(Debug, Clone, PartialEq)]
pub struct Element {
    pub object: IfcObject,
    pub item: ObjectId,
    pub name: String,
    pub device_tag: String,
    /// Its geometry, a mesh per component; none when only its properties are written.
    pub solids: Vec<Solid>,
    /// The enclosure it is a part of, by its index.
    pub inside: Option<usize>,
    pub sets: Vec<PropertySet>,
}

/// How far door `door` of `enclosure` is turned about its hinge to stand open at a right
/// angle (P3D-047: the largest extension), in layout space coordinates.
///
/// The model has no hinges, so one is taken from the geometry: the vertical edge of the door
/// next to the enclosure, on the side farther from its middle, on the left when both are as
/// far.
fn opened(
    doc: &Document,
    enclosure: &Object,
    door: &Object,
    others: (Vec3, Vec3),
    models: &Models<'_>,
) -> Option<Rigid> {
    let frame = crate::placement3d::world(doc, enclosure);
    let to_local = frame.inverse();
    let (a, b) = models(door)
        .and_then(|m| m.bounds())
        .or_else(|| crate::collision3d::stored_bounds(doc, door))?;
    let (lo, hi) = super::box_of(
        &to_local.then_inner(&crate::placement3d::world(doc, door)),
        a,
        b,
    );
    let middle = (lo + hi) * 0.5;
    let centre = (others.0 + others.1) * 0.5;
    let along_x = hi.x - lo.x >= hi.y - lo.y;
    // The door's plane faces `out`; it is as wide as its longer side.
    let (out, near, start, end, mid) = if along_x {
        let front = middle.y < centre.y;
        let near = if front { hi.y } else { lo.y };
        (front, near, lo.x, hi.x, centre.x)
    } else {
        let front = middle.x < centre.x;
        let near = if front { hi.x } else { lo.x };
        (front, near, lo.y, hi.y, centre.y)
    };
    let at_start = (mid - start).abs() >= (end - mid).abs() - 1e-6;
    let hinge = if at_start { start } else { end };
    // The free edge has to move away from the enclosure.
    let clockwise = (at_start == out) == along_x;
    let turn = Rigid {
        translation: v3(0.0, 0.0, 0.0),
        rotation: Quat::axis_angle(v3(0.0, 0.0, 1.0), if clockwise { -90.0 } else { 90.0 }),
    };
    let at = if along_x {
        v3(hinge, near, 0.0)
    } else {
        v3(near, hinge, 0.0)
    };
    let moved = |p: Vec3| Rigid {
        translation: p,
        rotation: Quat::IDENTITY,
    };
    let local = moved(at)
        .then_inner(&turn)
        .then_inner(&moved(v3(-at.x, -at.y, 0.0)));
    Some(frame.then_inner(&local).then_inner(&to_local))
}

fn is(o: &Object, definition: &str) -> bool {
    o.text(crate::function::DEFINITION_KEY) == definition
}

/// The elements of layout space `space` (P3D-047): every enclosure drawn with its body and
/// its open doors, the other items as the scheme's object table says, without geometry when
/// it does not name them. Refused without an enclosure.
pub fn elements(c: &Context<'_>, space: ObjectId, scheme: &Scheme) -> Result<Vec<Element>, String> {
    let (doc, models, format) = (c.doc, c.models, c.format);
    let detail = scheme.detail.clamp(1, 3);
    let options = &scheme.ifc;
    let mut items = super::shown(doc, space);
    // Enclosures first, so that what is inside can name them by index.
    items.sort_by_key(|o| !is_enclosure(o));
    if !items.first().is_some_and(|o| is_enclosure(o)) {
        let name = doc
            .get(space)
            .map(|s| s.text(crate::layout_space::NAME_KEY))
            .unwrap_or_default();
        return Err(format!(
            "Layout space {name} has no enclosure: it cannot be exported to IFC"
        ));
    }
    let boxes: Vec<_> = items
        .iter()
        .map(|o| super::world_box(doc, o, models))
        .collect();
    // The doors with their turn.
    let doors: Vec<(ObjectId, Rigid)> = items
        .iter()
        .filter(|o| is(o, m3::DOOR_DEFINITION))
        .filter_map(|door| {
            let e = mounted_on(doc, door)
                .into_iter()
                .find(|o| is_enclosure(o))?;
            let to_local = crate::placement3d::world(doc, e).inverse();
            // The middle of the enclosure is that of its components except the doors.
            let others = items
                .iter()
                .zip(&boxes)
                .filter(|(o, _)| {
                    (o.id == e.id || o.parent == Some(e.id)) && !is(o, m3::DOOR_DEFINITION)
                })
                .filter_map(|(_, b)| b.map(|(lo, hi)| super::box_of(&to_local, lo, hi)))
                .reduce(super::content::around)?;
            Some((door.id, opened(doc, e, door, others, models)?))
        })
        .collect();
    let mesh = |o: &Object| {
        let mut s = solid_of(doc, o, models, detail.max(2))?;
        let turn = mounted_on(doc, o)
            .iter()
            .find_map(|up| Some(doors.iter().find(|(d, _)| *d == up.id)?.1));
        if let Some(t) = turn {
            for p in &mut s.positions {
                *p = t.apply(*p);
            }
        }
        Some(s)
    };
    // The items drawn as part of their enclosure.
    let component = |o: &Object| {
        (is(o, m3::BODY_DEFINITION) || is(o, m3::DOOR_DEFINITION))
            && o.parent.and_then(|p| doc.get(p)).is_some_and(is_enclosure)
    };
    let rule = |o: &Object| {
        options.objects.iter().find(|r| {
            let filter = Filter {
                rows: vec![Row::Criterion(Criterion::new(
                    &r.key,
                    Operator::Equal,
                    &r.value,
                ))],
            };
            r.source
                .of(doc, o)
                .is_some_and(|from| filter.matches(from, format))
        })
    };
    let index: Vec<ObjectId> = items
        .iter()
        .filter(|o| is_enclosure(o))
        .map(|o| o.id)
        .collect();
    let mut out = Vec::new();
    for o in &items {
        let rule = rule(o);
        if rule.is_none() && component(o) {
            continue;
        }
        let object = rule.map(|r| r.object).unwrap_or_default();
        let mut solids: Vec<Solid> = Vec::new();
        if rule.is_some_and(|r| r.graphics) {
            if is_enclosure(o) && detail == 1 {
                let all: Vec<Solid> = items
                    .iter()
                    .filter(|i| mounted_on(doc, i).iter().any(|up| up.id == o.id))
                    .filter_map(|i| mesh(i))
                    .collect();
                solids.extend(super::one_cuboid(&all));
            } else {
                if is_enclosure(o) {
                    solids.extend(
                        doc.children(o.id)
                            .filter(|c| component(c) && !crate::devices3d::hidden(doc, c))
                            .filter_map(&mesh),
                    );
                }
                // An enclosure made of components has a box of its own, but no body.
                if solids.is_empty() || models(o).is_some() {
                    solids.extend(mesh(o));
                }
            }
        }
        let mut sets: Vec<PropertySet> = Vec::new();
        let mut add =
            |set: &str, name: &str, v: IfcValue| match sets.iter_mut().find(|(s, _)| s == set) {
                // A property a later row of the table names again keeps its first value.
                Some((_, p)) if p.iter().any(|(n, _)| n == name) => {}
                Some((_, p)) => p.push((name.into(), v)),
                None => sets.push((set.into(), vec![(name.into(), v)])),
            };
        if is_enclosure(o) {
            for (name, v) in dimensions(doc, o, &items, &boxes) {
                add(ENCLOSURE_SET, name, v);
            }
        }
        for r in options
            .properties
            .iter()
            .filter(|r| r.object.is_none_or(|x| x == object))
        {
            if let Some(v) = r
                .source
                .of(doc, o)
                .and_then(|from| value(from, &r.key, r.target.value_type, format))
            {
                add(&r.target.set, &r.target.name, v);
            }
        }
        let inside = mounted_on(doc, o)
            .iter()
            .skip(1)
            .find_map(|up| index.iter().position(|e| *e == up.id));
        out.push(Element {
            object,
            item: o.id,
            name: crate::devices3d::label(doc, o),
            device_tag: crate::function::Function(o)
                .block(crate::identifier::Block::Device)
                .to_string(),
            solids,
            inside,
            sets,
        });
    }
    Ok(out)
}

/// The height, width and depth of the cuboid around closed enclosure `e` with everything in
/// and on it (P3D-047), and its full weight once calculated.
fn dimensions(
    doc: &Document,
    e: &Object,
    items: &[&Object],
    boxes: &[Option<(Vec3, Vec3)>],
) -> Vec<(&'static str, IfcValue)> {
    let to_local = crate::placement3d::world(doc, e).inverse();
    let around = items
        .iter()
        .zip(boxes)
        .filter(|(o, _)| mounted_on(doc, o).iter().any(|up| up.id == e.id))
        .filter_map(|(_, b)| b.map(|(lo, hi)| super::box_of(&to_local, lo, hi)))
        .reduce(super::content::around);
    let mut out = Vec::new();
    if let Some((lo, hi)) = around {
        let length = |x: f64| IfcValue::Number(ValueType::Length, x);
        out.push(("Height", length(hi.z - lo.z)));
        out.push(("Width", length(hi.x - lo.x)));
        out.push(("Depth", length(hi.y - lo.y)));
    }
    if let Some(w) = crate::thermal::number(e, crate::enclosure_weight::TOTAL_KEY) {
        out.push(("Weight", IfcValue::Number(ValueType::Mass, w)));
    }
    out
}

/// The IFC GlobalId of `role` of object `id`: the same in every export, so that a building
/// model recognizes the element when the file is imported again. The object itself has the
/// empty role and its own UUID; the others are hashed from both.
pub fn global_id(id: ObjectId, role: &str) -> String {
    const DIGITS: &[u8; 64] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz_$";
    let n = if role.is_empty() {
        id.0.as_u128()
    } else {
        let mut h = sha2::Sha256::new();
        h.update(id.0.as_bytes());
        h.update(role.as_bytes());
        h.finalize()
            .iter()
            .take(16)
            .fold(0u128, |n, b| n << 8 | u128::from(*b))
    };
    // 128 bits in 22 digits of 6 bits, the first one holding the two left over.
    (0..22)
        .rev()
        .map(|k| char::from(DIGITS[(n >> (6 * k)) as usize & 63]))
        .collect()
}
