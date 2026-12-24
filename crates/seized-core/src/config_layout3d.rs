//! The 3D module's structure (T11.39, ADR-0186; spec ECM-052 to ECM-055, ECM-014, ECA-047,
//! ECT-029): the 3D discipline's component classes, their structure by plug and socket in
//! `Position` order, the 3D parameter types and their readers (dimensions, coordinates,
//! mates, indexed properties, macro variants), the model's angle unit, the one mate formula,
//! and what a layout space exports.

use std::cmp::Ordering;

use crate::config_component::{self as cc, Datum};
use crate::config_discipline::Structure;
use crate::config_model as cm;
use crate::object::{Document, Object, ObjectId};
use seized_geom::model3d::{Quat, Rigid};
use seized_geom::view3d::v3;

/// The system library of the 3D module.
pub const LIBRARY: &str = "Layout3d";
/// The model variable choosing the angle unit (ECA-047): `Degrees` or `Radians`.
pub const ANGLE_UNIT_KEY: &str = "config_model.layout3d_angle_unit";

/// The parameters a layout space exports itself with (ECM-055).
pub const EXPORT_PATH: &str = "ExportMacroPath";
pub const EXPORT_DESCRIPTION: &str = "ExportMacroDescription";
pub const EXPORT_VARIANT: &str = "ExportMacroVariant";
/// The parameter ordering siblings (ECM-052).
pub const POSITION: &str = "Position";

/// A 3D component class (ECM-052).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Class3d {
    LayoutSpace,
    Enclosure,
    EnclosurePart,
    Plane,
    MountingPanel,
    FreeMountingPanel,
    Area,
    Cutout,
    WireDuct,
    MountingRail,
    BusBarSystem,
    Device,
}

impl Class3d {
    pub const ALL: [Class3d; 12] = [
        Class3d::LayoutSpace,
        Class3d::Enclosure,
        Class3d::EnclosurePart,
        Class3d::Plane,
        Class3d::MountingPanel,
        Class3d::FreeMountingPanel,
        Class3d::Area,
        Class3d::Cutout,
        Class3d::WireDuct,
        Class3d::MountingRail,
        Class3d::BusBarSystem,
        Class3d::Device,
    ];

    /// Its system type's name in the Layout3d library.
    pub fn name(self) -> &'static str {
        match self {
            Class3d::LayoutSpace => "LayoutSpace",
            Class3d::Enclosure => "Enclosure",
            Class3d::EnclosurePart => "EnclosurePart",
            Class3d::Plane => "Plane",
            Class3d::MountingPanel => "MountingPanel",
            Class3d::FreeMountingPanel => "FreeMountingPanel",
            Class3d::Area => "Area",
            Class3d::Cutout => "Cutout",
            Class3d::WireDuct => "WireDuct",
            Class3d::MountingRail => "MountingRail",
            Class3d::BusBarSystem => "BusBarSystem",
            Class3d::Device => "Device",
        }
    }

    /// Its system type's absolute name.
    pub fn system_type(self) -> String {
        format!("System.{LIBRARY}.{}", self.name())
    }

    /// Whether indexed properties are allowed on it (ECM-014).
    pub fn indexed_properties(self) -> bool {
        matches!(
            self,
            Class3d::BusBarSystem
                | Class3d::Cutout
                | Class3d::Device
                | Class3d::Enclosure
                | Class3d::EnclosurePart
                | Class3d::LayoutSpace
                | Class3d::MountingRail
                | Class3d::WireDuct
        )
    }
}

/// The 3D class of class `c`: the first 3D system type it derives from.
pub fn class_kind(doc: &Document, c: &Object) -> Option<Class3d> {
    Class3d::ALL
        .into_iter()
        .find(|k| cc::is_a(doc, c, &k.system_type()))
}

/// The 3D class of component `id`.
pub fn class_of(doc: &Document, id: ObjectId) -> Option<Class3d> {
    let c = doc
        .get(id)
        .and_then(|o| cc::class_named(doc, o.text(cc::OF_KEY)))?;
    class_kind(doc, c)
}

/// The 3D parameter types (ECM-014) and the basic type each is held as.
pub const TYPES: &[(&str, &str)] = &[
    ("Dimension", "List"),
    ("DimensionMap", "Map"),
    ("Coordinate", "List"),
    ("CoordinateMap", "Map"),
    ("Mate", "List"),
    ("MateMap", "Map"),
    ("Grid", "List"),
    ("PropertyMap", "Map"),
    ("SupplementaryMap", "Map"),
    ("IndexedPropertyMap", "IndexedPropertyMap"),
    ("PartNumber", "String"),
    ("ArticleVariant", "String"),
    ("DrillingPatternVariant", "String"),
    ("DeviceTag", "String"),
    ("Id", "String"),
    ("BusBarId", "String"),
    ("MateMarker", "String"),
    ("Macro3D", "String"),
];

/// The basic type 3D parameter type `ty` is held as, if it is one.
pub fn base_type(ty: &str) -> Option<&'static str> {
    TYPES.iter().find(|(n, _)| *n == ty).map(|(_, b)| *b)
}

/// Whether `d` is a value of 3D parameter type `ty` (ECM-014).
pub fn accepts(ty: &str, d: &Datum) -> Option<bool> {
    let base = base_type(ty)?;
    Some(matches!(
        (base, d),
        (_, Datum::Null)
            | ("List", Datum::List(_))
            | ("String", Datum::Str(_))
            | ("Map", Datum::Map(..))
            | ("IndexedPropertyMap", Datum::List(_) | Datum::Map(..))
    ))
}

/// The angle unit (ECA-047).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AngleUnit {
    Degrees,
    Radians,
}

/// The model's angle unit: Degrees unless the model variable says Radians.
pub fn angle_unit(doc: &Document) -> AngleUnit {
    match cm::root(doc).map(|r| r.text(ANGLE_UNIT_KEY)) {
        Some(u) if u.trim().eq_ignore_ascii_case("radians") => AngleUnit::Radians,
        _ => AngleUnit::Degrees,
    }
}

impl AngleUnit {
    /// An angle of this unit in degrees, which the 3D scene model uses (ADR-0119).
    pub fn degrees(self, a: f64) -> f64 {
        match self {
            AngleUnit::Degrees => a,
            AngleUnit::Radians => a.to_degrees(),
        }
    }
}

fn number(d: &Datum) -> Result<f64, String> {
    match d {
        Datum::Str(s) => s.trim().parse().map_err(|_| format!("{s} is no number")),
        other => other
            .number()
            .ok_or_else(|| format!("{other:?} is no number")),
    }
}

fn text(d: &Datum) -> Option<String> {
    match d {
        Datum::Null => None,
        Datum::Str(s) => Some(s.clone()).filter(|s| !s.trim().is_empty()),
        Datum::Int(i) => Some(i.to_string()),
        Datum::Whole(i) => Some(i.to_string()),
        Datum::Real(r) => Some(r.to_string()),
        Datum::Bool(b) => Some(b.to_string()),
        _ => None,
    }
}

/// A map's entries by key text.
fn entries(m: &[(Datum, Datum)]) -> Vec<(String, &Datum)> {
    m.iter()
        .filter_map(|(k, v)| text(k).map(|k| (k, v)))
        .collect()
}

/// A dimension (ECM-014): what a component's `Dimension` or `DimensionMap` gives, in mm and
/// degrees.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Dims {
    pub height: Option<f64>,
    pub width: Option<f64>,
    pub depth: Option<f64>,
    pub length: Option<f64>,
    pub angle: Option<f64>,
}

/// The fields a dimension list gives, in order, for 3D class `k` (ECM-014).
fn dimension_fields(k: Class3d) -> &'static [&'static str] {
    match k {
        Class3d::LayoutSpace
        | Class3d::Enclosure
        | Class3d::EnclosurePart
        | Class3d::MountingPanel
        | Class3d::FreeMountingPanel
        | Class3d::Plane => &["height", "width", "depth"],
        Class3d::Area => &["height", "width", "angle"],
        Class3d::BusBarSystem | Class3d::MountingRail | Class3d::WireDuct => &["length", "angle"],
        Class3d::Cutout | Class3d::Device => &["angle"],
    }
}

/// Dimension value `d` of a component of 3D class `k` (ECM-014): a list in the class's order
/// or a map by key; angles of unit `unit`.
pub fn dimension(k: Class3d, d: &Datum, unit: AngleUnit) -> Result<Dims, String> {
    let fields = dimension_fields(k);
    let pairs: Vec<(String, f64)> = match d {
        Datum::Null => Vec::new(),
        Datum::List(l) => {
            if l.len() > fields.len() {
                return Err(format!(
                    "A {} dimension has at most {} values: {}",
                    k.name(),
                    fields.len(),
                    fields.join(", ")
                ));
            }
            l.iter()
                .zip(fields)
                .filter(|(v, _)| **v != Datum::Null)
                .map(|(v, f)| number(v).map(|n| ((*f).to_string(), n)))
                .collect::<Result<_, _>>()?
        }
        Datum::Map(_, m) => entries(m)
            .into_iter()
            .filter(|(_, v)| **v != Datum::Null)
            .map(|(key, v)| {
                let key = key.to_ascii_lowercase();
                if !fields.contains(&key.as_str()) {
                    return Err(format!("A {} dimension has no {key}", k.name()));
                }
                number(v).map(|n| (key, n))
            })
            .collect::<Result<_, _>>()?,
        other => return Err(format!("{other:?} is no dimension")),
    };
    let mut out = Dims::default();
    for (key, v) in pairs {
        match key.as_str() {
            "height" => out.height = Some(v),
            "width" => out.width = Some(v),
            "depth" => out.depth = Some(v),
            "length" => out.length = Some(v),
            _ => out.angle = Some(unit.degrees(v)),
        }
    }
    Ok(out)
}

/// A coordinate (ECM-014): a `Coordinate` list `[x, y]` or a `CoordinateMap` with x and y.
pub fn coordinate(d: &Datum) -> Result<Option<(f64, f64)>, String> {
    let (x, y) = match d {
        Datum::Null => return Ok(None),
        Datum::List(l) if l.len() == 2 => (&l[0], &l[1]),
        Datum::Map(_, m) => {
            let e = entries(m);
            let get = |k: &str| {
                e.iter()
                    .find(|(n, _)| n.eq_ignore_ascii_case(k))
                    .map(|(_, v)| *v)
                    .ok_or_else(|| format!("A coordinate needs {k}"))
            };
            (get("x")?, get("y")?)
        }
        other => return Err(format!("{other:?} is no coordinate: [x, y]")),
    };
    Ok(Some((number(x)?, number(y)?)))
}

/// A mate's destination (ECM-054): a handle, optionally of a named object, plane or marker.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Dest {
    pub target: Option<String>,
    pub handle: Option<String>,
}

impl Dest {
    fn of(s: Option<String>) -> Dest {
        match s {
            None => Dest::default(),
            Some(s) => match s.rsplit_once(':') {
                Some((t, h)) => Dest {
                    target: Some(t.trim().to_string()).filter(|t| !t.is_empty()),
                    handle: Some(h.trim().to_string()).filter(|h| !h.is_empty()),
                },
                None => Dest {
                    target: None,
                    handle: Some(s.trim().to_string()),
                },
            },
        }
    }
}

/// A mate (ECM-054): where a component's source handle goes, offset and turned (degrees).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Mate {
    /// The source handle; `None` for the class's default.
    pub src: Option<String>,
    pub dest: Dest,
    pub offset: (f64, f64, f64),
    /// Rotations about X, Y and Z, applied in that order.
    pub angles: (f64, f64, f64),
    /// Whether the offsets are in the destination's coordinate system.
    pub dest_coordinates: bool,
}

/// Mate value `d` (ECM-054): a `MateMap` (src, dest, dx, dy, dz, angle or angleX/Y/Z, and the
/// flag), or a `Mate` list in the spec's positional orders: `[src, dest]`, then the offsets
/// x, y, z, or an angle and x, y, z, or three angles and x, y, z, with an optional trailing
/// flag. Angles of unit `unit`.
pub fn mate(d: &Datum, unit: AngleUnit) -> Result<Option<Mate>, String> {
    let mut m = Mate::default();
    match d {
        Datum::Null => return Ok(None),
        Datum::Map(_, map) => {
            for (key, v) in entries(map) {
                let n = || number(v);
                match key.to_ascii_lowercase().as_str() {
                    "src" => m.src = text(v),
                    "dest" => m.dest = Dest::of(text(v)),
                    "dx" => m.offset.0 = n()?,
                    "dy" => m.offset.1 = n()?,
                    "dz" => m.offset.2 = n()?,
                    "angle" | "anglez" => m.angles.2 = unit.degrees(n()?),
                    "anglex" => m.angles.0 = unit.degrees(n()?),
                    "angley" => m.angles.1 = unit.degrees(n()?),
                    "usedestinationcoordinatesystem" | "usedestcs" => {
                        m.dest_coordinates = matches!(v, Datum::Bool(true));
                    }
                    other => return Err(format!("A MateMap has no key {other}")),
                }
            }
        }
        Datum::List(l) => {
            let mut l: Vec<&Datum> = l.iter().collect();
            if let Some(Datum::Bool(b)) = l.last() {
                m.dest_coordinates = *b;
                l.pop();
            }
            if l.len() < 2 {
                return Err("A mate list starts with the source and the destination".into());
            }
            m.src = text(l[0]);
            m.dest = Dest::of(text(l[1]));
            let rest: Vec<f64> = l[2..].iter().map(|v| number(v)).collect::<Result<_, _>>()?;
            let deg = |a: f64| unit.degrees(a);
            match rest.as_slice() {
                [] => {}
                [x] => m.offset = (*x, 0.0, 0.0),
                [x, y] => m.offset = (*x, *y, 0.0),
                [x, y, z] => m.offset = (*x, *y, *z),
                [a, x, y, z] => {
                    m.angles.2 = deg(*a);
                    m.offset = (*x, *y, *z);
                }
                [ax, ay, az, x, y, z] => {
                    m.angles = (deg(*ax), deg(*ay), deg(*az));
                    m.offset = (*x, *y, *z);
                }
                _ => {
                    return Err(format!(
                        "A mate list has 2 to 8 entries before its flag, not {}",
                        l.len()
                    ));
                }
            }
        }
        other => return Err(format!("{other:?} is no mate")),
    }
    Ok(Some(m))
}

/// The world transform of an object whose source handle `handle` (in its own frame) is
/// mated onto destination frame `dest` (in world) by `m` (ADR-0186): `D · T · R · H⁻¹` when
/// the mate takes the destination's coordinate system; otherwise the offsets and angles are
/// in the axes of `base`, the coordinate system the object is placed in (a mounting surface,
/// or the layout space, whose angles are absolute), at the destination's point.
pub fn place(base: &Rigid, dest: &Rigid, handle: &Rigid, m: &Mate) -> Rigid {
    let (ax, ay, az) = m.angles;
    let r = Rigid {
        translation: v3(0.0, 0.0, 0.0),
        rotation: Quat::axis_angle(v3(0.0, 0.0, 1.0), az)
            * Quat::axis_angle(v3(0.0, 1.0, 0.0), ay)
            * Quat::axis_angle(v3(1.0, 0.0, 0.0), ax),
    };
    let t = Rigid {
        translation: v3(m.offset.0, m.offset.1, m.offset.2),
        rotation: Quat::IDENTITY,
    };
    let h = handle.inverse();
    let frame = if m.dest_coordinates {
        *dest
    } else {
        Rigid {
            translation: dest.translation,
            rotation: base.rotation,
        }
    };
    frame.then_inner(&t).then_inner(&r).then_inner(&h)
}

/// Indexed properties of a component of 3D class `k` (ECM-014): a list gives indices 1, 2, …
/// (empty entries explicit, so a null keeps its index), a map whole-number indices from 1.
pub fn indexed_properties(k: Class3d, d: &Datum) -> Result<Vec<(u32, String)>, String> {
    if *d == Datum::Null {
        return Ok(Vec::new());
    }
    if !k.indexed_properties() {
        return Err(format!("A {} has no indexed properties", k.name()));
    }
    match d {
        Datum::List(l) => Ok(l
            .iter()
            .zip(1u32..)
            .filter_map(|(v, i)| text(v).map(|t| (i, t)))
            .collect()),
        Datum::Map(_, m) => {
            let mut out = Vec::new();
            for (key, v) in entries(m) {
                let i: u32 = key
                    .trim()
                    .parse()
                    .ok()
                    .filter(|i| *i >= 1)
                    .ok_or_else(|| format!("{key} is no index: they start at 1"))?;
                if let Some(t) = text(v) {
                    out.push((i, t));
                }
            }
            out.sort_by_key(|(i, _)| *i);
            Ok(out)
        }
        other => Err(format!("{other:?} is no indexed property map")),
    }
}

/// The macro variant a variant parameter's value selects (ECM-053): a letter that variant, a
/// number n the n-th (1 is A), no value the default A.
pub fn macro_variant(d: &Datum) -> Result<char, String> {
    let Some(t) = text(d) else {
        return Ok('A');
    };
    let t = t.trim();
    if let Ok(n) = t.parse::<u32>() {
        return (1..=26)
            .contains(&n)
            .then(|| char::from(b'A' + u8::try_from(n - 1).expect("at most 25")))
            .ok_or_else(|| format!("There is no macro variant {n}"));
    }
    match t.chars().collect::<Vec<_>>().as_slice() {
        [c] if c.is_ascii_alphabetic() => Ok(c.to_ascii_uppercase()),
        _ => Err(format!("{t} names no macro variant: A to Z, or 1 to 26")),
    }
}

/// Component `id`'s values of the parameters typed `ty`, else of the one named `ty`, as
/// text: a component may have several sockets (one it is mounted on, one an enclosure
/// chain continues from).
fn plug_values(doc: &Document, id: ObjectId, ty: &str) -> Vec<String> {
    let Some(c) = doc
        .get(id)
        .and_then(|o| cc::class_named(doc, o.text(cc::OF_KEY)))
    else {
        return Vec::new();
    };
    let ps = cc::parameters(doc, c);
    let mut chosen: Vec<&Object> = ps
        .iter()
        .copied()
        .filter(|p| cc::param_type(doc, p) == ty)
        .collect();
    if chosen.is_empty() {
        chosen = ps.iter().copied().filter(|p| cm::name(p) == ty).collect();
    }
    chosen
        .into_iter()
        .filter_map(|p| cc::value(doc, id, cm::name(p)).ok().and_then(|d| text(&d)))
        .collect()
}

/// A `Position` value as it orders (ECM-052): whole numbers by value before texts, texts in
/// natural order, none last.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Rank {
    Number(i64),
    Text(String),
    None,
}

impl Ord for Rank {
    fn cmp(&self, other: &Self) -> Ordering {
        match (self, other) {
            (Rank::Number(a), Rank::Number(b)) => a.cmp(b),
            (Rank::Text(a), Rank::Text(b)) => crate::config_formula::natural_cmp(a, b),
            (Rank::Number(_), _) | (Rank::Text(_), Rank::None) => Ordering::Less,
            (Rank::None, Rank::None) => Ordering::Equal,
            _ => Ordering::Greater,
        }
    }
}

impl PartialOrd for Rank {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

fn rank(doc: &Document, id: ObjectId) -> Rank {
    match cc::value(doc, id, POSITION) {
        Ok(Datum::Int(i)) => Rank::Number(i64::from(i)),
        Ok(Datum::Real(r)) if r.fract() == 0.0 => Rank::Number(r as i64),
        Ok(Datum::Str(s)) => match s.trim().parse::<i64>() {
            Ok(n) => Rank::Number(n),
            Err(_) if s.trim().is_empty() => Rank::None,
            Err(_) => Rank::Text(s.trim().to_string()),
        },
        _ => Rank::None,
    }
}

/// The depth of the nearest common ancestor of `a` and `b`: how close they are.
fn closeness(doc: &Document, a: ObjectId, b: ObjectId) -> usize {
    let chain = |x: ObjectId| {
        let mut v = Vec::new();
        let mut cur = doc.get(x).and_then(|o| o.parent);
        while let Some(c) = cur {
            v.push(c);
            cur = doc.get(c).and_then(|o| o.parent);
        }
        v
    };
    let (ca, cb) = (chain(a), chain(b));
    ca.iter()
        .find(|x| cb.contains(x))
        .map_or(0, |common| chain(*common).len() + 1)
}

/// The 3D structure below configuration root `root` (ADR-0186): a component whose plug
/// equals another's socket goes below that one (the nearest when several have it), else below
/// its nearest 3D ancestor, else it is a root; siblings in `Position` order, then in the
/// configuration's.
pub fn structure(doc: &Document, root: ObjectId) -> Structure {
    let order = cc::structure(doc, root);
    let members: Vec<ObjectId> = order
        .iter()
        .copied()
        .filter(|id| class_of(doc, *id).is_some())
        .collect();
    let sockets: Vec<(ObjectId, String)> = members
        .iter()
        .flat_map(|m| plug_values(doc, *m, "Socket").into_iter().map(|s| (*m, s)))
        .collect();
    let mut s = Structure::default();
    for m in &members {
        let by_plug = plug_values(doc, *m, "Plug").into_iter().next().map(|plug| {
            let c: Vec<ObjectId> = sockets
                .iter()
                .filter(|(o, v)| o != m && *v == plug)
                .map(|(o, _)| *o)
                .collect();
            let best = c.iter().map(|o| closeness(doc, *m, *o)).max();
            (
                plug,
                c.into_iter().find(|o| Some(closeness(doc, *m, *o)) == best),
            )
        });
        let parent = match by_plug {
            Some((_, Some(p))) => Some(p),
            Some((plug, None)) => {
                s.messages.push(format!(
                    "{}: no component has the socket {plug}",
                    cm::absolute_name(doc, *m)
                ));
                None
            }
            None => {
                let mut cur = doc.get(*m).and_then(|o| o.parent);
                loop {
                    match cur {
                        Some(c) if members.contains(&c) => break Some(c),
                        Some(c) => cur = doc.get(c).and_then(|o| o.parent),
                        None => break None,
                    }
                }
            }
        };
        match parent {
            Some(p) => s.attach(*m, p),
            None => s.roots.push(*m),
        }
    }
    s.sort_by_key(|id| {
        (
            rank(doc, *id),
            order.iter().position(|x| x == id).unwrap_or(usize::MAX),
        )
    });
    s
}

/// What a layout space exports itself as (ECM-055).
#[derive(Debug, Clone, PartialEq)]
pub struct Export {
    pub path: String,
    pub description: String,
    pub variant: char,
}

/// The export of layout space component `id`, if it has a path (ECM-055): the description
/// is the first text of a `lang@text;` list.
pub fn export_of(doc: &Document, id: ObjectId) -> Result<Option<Export>, String> {
    let v = |n: &str| cc::value(doc, id, n).ok().unwrap_or(Datum::Null);
    let Some(path) = text(&v(EXPORT_PATH)) else {
        return Ok(None);
    };
    let description = text(&v(EXPORT_DESCRIPTION))
        .map(|d| {
            let first = d.split(';').next().unwrap_or_default();
            first
                .split_once('@')
                .map_or(first, |(_, t)| t)
                .trim()
                .to_string()
        })
        .unwrap_or_default();
    Ok(Some(Export {
        path: path.trim().to_string(),
        description,
        variant: macro_variant(&v(EXPORT_VARIANT))?,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config_component::MapKind;

    fn map(kv: &[(&str, Datum)]) -> Datum {
        Datum::Map(
            MapKind::Map,
            kv.iter()
                .map(|(k, v)| (Datum::Str((*k).into()), v.clone()))
                .collect(),
        )
    }

    fn close(a: (f64, f64, f64), b: (f64, f64, f64)) -> bool {
        (a.0 - b.0).abs() < 1e-9 && (a.1 - b.1).abs() < 1e-9 && (a.2 - b.2).abs() < 1e-9
    }

    #[test]
    fn dimensions_by_class_and_unit() {
        // ECM-014 AC: a DimensionMap on a mounting rail with length and angle.
        let d = map(&[("length", Datum::Int(500)), ("angle", Datum::Int(90))]);
        let r = dimension(Class3d::MountingRail, &d, AngleUnit::Degrees).unwrap();
        assert_eq!((r.length, r.angle), (Some(500.0), Some(90.0)));
        assert!(
            dimension(
                Class3d::MountingRail,
                &map(&[("depth", Datum::Int(1))]),
                AngleUnit::Degrees
            )
            .is_err()
        );
        // ECA-047 AC: the same number in radians is another angle.
        let r = dimension(
            Class3d::MountingRail,
            &Datum::List(vec![
                Datum::Int(500),
                Datum::Real(std::f64::consts::FRAC_PI_2),
            ]),
            AngleUnit::Radians,
        )
        .unwrap();
        assert!((r.angle.unwrap() - 90.0).abs() < 1e-9);
        let e = dimension(
            Class3d::Enclosure,
            &Datum::List(vec![Datum::Int(2000), Datum::Int(800), Datum::Int(600)]),
            AngleUnit::Degrees,
        )
        .unwrap();
        assert_eq!(
            (e.height, e.width, e.depth),
            (Some(2000.0), Some(800.0), Some(600.0))
        );
        assert_eq!(
            coordinate(&map(&[("x", Datum::Int(3)), ("y", Datum::Real(4.5))])),
            Ok(Some((3.0, 4.5)))
        );
    }

    #[test]
    fn mates_as_maps_and_lists_place_the_handle() {
        // ECM-054 AC: C to the surface origin with dx 100, dy 150.
        let m = mate(
            &map(&[
                ("src", Datum::Str("C".into())),
                ("dest", Datum::Str("V1".into())),
                ("dx", Datum::Int(100)),
                ("dy", Datum::Int(150)),
            ]),
            AngleUnit::Degrees,
        )
        .unwrap()
        .unwrap();
        assert_eq!(m.src.as_deref(), Some("C"));
        assert_eq!(m.dest.handle.as_deref(), Some("V1"));
        let surface = Rigid {
            translation: v3(10.0, 20.0, 30.0),
            rotation: Quat::IDENTITY,
        };
        let handle_c = Rigid {
            translation: v3(5.0, 7.0, 0.0),
            rotation: Quat::IDENTITY,
        };
        let world = place(&surface, &surface, &handle_c, &m);
        let c = world.apply(handle_c.translation);
        assert!(close((c.x, c.y, c.z), (110.0, 170.0, 30.0)), "{c:?}");
        // Turned 90°: the handle stays put, the object turns about it.
        let mut turned = m.clone();
        turned.angles.2 = 90.0;
        let w = place(&surface, &surface, &handle_c, &turned);
        let c = w.apply(handle_c.translation);
        assert!(close((c.x, c.y, c.z), (110.0, 170.0, 30.0)), "{c:?}");
        let x = w.apply_direction(v3(1.0, 0.0, 0.0));
        assert!(close((x.x, x.y, x.z), (0.0, 1.0, 0.0)), "{x:?}");
        // The positional orders, a qualified destination and the trailing flag.
        let l = |v: Vec<Datum>| mate(&Datum::List(v), AngleUnit::Degrees).unwrap().unwrap();
        let s = |t: &str| Datum::Str(t.into());
        let m = l(vec![s("M4"), s("Rail1:M2"), Datum::Int(5)]);
        assert_eq!(m.dest.target.as_deref(), Some("Rail1"));
        assert_eq!(m.offset, (5.0, 0.0, 0.0));
        let m = l(vec![
            s("V1"),
            s("V1"),
            Datum::Int(90),
            Datum::Int(0),
            Datum::Int(200),
            Datum::Int(0),
            Datum::Bool(true),
        ]);
        assert_eq!(
            (m.angles.2, m.offset, m.dest_coordinates),
            (90.0, (0.0, 200.0, 0.0), true)
        );
        assert!(mate(&Datum::List(vec![s("A")]), AngleUnit::Degrees).is_err());
    }

    #[test]
    fn the_tutorial_chain_by_plug_socket_and_position() {
        // ECT-029 AC: the chain instantiates manually and an out-of-order drop is refused;
        // ECM-052 AC: a device whose plug equals a rail's socket lies under that rail, in
        // Position order.
        use crate::command::apply_raw;
        use crate::config_model::AssemblyKind;
        let mut doc = Document::new();
        doc.insert(cm::new_model());
        let (lib, cs) = cm::add_assembly(
            &doc,
            AssemblyKind::Library,
            "L",
            &["Base".into(), LIBRARY.into()],
        )
        .unwrap();
        apply_raw(&mut doc, cs);
        let class = |doc: &mut Document,
                     n: &str,
                     k: Class3d,
                     permitted: &[&str],
                     top: bool,
                     params: &[(&str, &str, &str)]| {
            let (id, c) = cc::add_class(doc, lib, n, &k.system_type(), &[]).unwrap();
            apply_raw(doc, vec![c]);
            let p: Vec<String> = permitted.iter().map(|x| (*x).to_string()).collect();
            apply_raw(doc, cc::set_levels(id, &p, top));
            for (pn, ty, f) in params {
                let (_, c) = cc::add_parameter(doc, id, pn, ty, "", f).unwrap();
                apply_raw(doc, vec![c]);
            }
            id
        };
        class(
            &mut doc,
            "Space",
            Class3d::LayoutSpace,
            &["Cabinet"],
            true,
            &[("S", "Socket", "Enclosure")],
        );
        class(
            &mut doc,
            "Cabinet",
            Class3d::Enclosure,
            &["Panel"],
            false,
            &[
                ("P", "Plug", "Enclosure"),
                ("S", "Socket", "EnclosureMounted"),
            ],
        );
        class(
            &mut doc,
            "Panel",
            Class3d::MountingPanel,
            &["Front"],
            false,
            &[
                ("P", "Plug", "EnclosureMounted"),
                ("S", "Socket", "MP_Plane"),
            ],
        );
        class(
            &mut doc,
            "Front",
            Class3d::Plane,
            &["Rail", "Terminal"],
            false,
            &[("P", "Plug", "MP_Plane"), ("S", "Socket", "PlaneMounted")],
        );
        class(
            &mut doc,
            "Rail",
            Class3d::MountingRail,
            &[],
            false,
            &[("P", "Plug", "PlaneMounted"), ("S", "Socket", "MR1")],
        );
        class(
            &mut doc,
            "Terminal",
            Class3d::Device,
            &[],
            false,
            &[("P", "Plug", "MR1"), (POSITION, "Integer", "")],
        );
        let (p, cs) = cm::add_assembly(&doc, AssemblyKind::Project, "P", &["L".into()]).unwrap();
        apply_raw(&mut doc, cs);
        let root = cm::mechatronic_root_of(&doc, p).unwrap();
        let put = |doc: &mut Document, of: &str, parent: ObjectId, n: &str| {
            cc::instantiate(doc, parent, of, n, None).map(|(id, cs)| {
                apply_raw(doc, cs);
                id
            })
        };
        let space = put(&mut doc, "L.Space", root, "LS").unwrap();
        assert!(
            put(&mut doc, "L.Front", space, "X").is_err(),
            "out of order"
        );
        let cab = put(&mut doc, "L.Cabinet", space, "Cab").unwrap();
        let panel = put(&mut doc, "L.Panel", cab, "MP").unwrap();
        let front = put(&mut doc, "L.Front", panel, "Front").unwrap();
        let t2 = put(&mut doc, "L.Terminal", front, "A2").unwrap();
        let t1 = put(&mut doc, "L.Terminal", front, "B1").unwrap();
        let rail = put(&mut doc, "L.Rail", front, "R").unwrap();
        for (t, pos) in [(t2, 200), (t1, 100)] {
            let c = cc::set_value(&doc, t, POSITION, &Datum::Int(pos)).unwrap();
            apply_raw(&mut doc, vec![c]);
        }
        let s = structure(&doc, root);
        assert!(s.messages.is_empty(), "{:?}", s.messages);
        assert_eq!(s.roots, [space]);
        assert_eq!(s.parent(cab), Some(space));
        assert_eq!(s.parent(front), Some(panel));
        assert_eq!(s.children(front), [rail]);
        assert_eq!(s.children(rail), [t1, t2], "Position order, not the names'");
        assert_eq!(class_of(&doc, rail), Some(Class3d::MountingRail));
        // A plug no socket takes is a message.
        let c = cc::set_value(&doc, t1, "P", &Datum::Str("MR9".into())).unwrap();
        apply_raw(&mut doc, vec![c]);
        let s = structure(&doc, root);
        assert_eq!(s.messages.len(), 1);
        // ECA-047: the model variable.
        assert_eq!(angle_unit(&doc), AngleUnit::Degrees);
        let vars = std::collections::BTreeMap::from([(ANGLE_UNIT_KEY.into(), "Radians".into())]);
        let cs = crate::config_model_vars::set(&doc, &vars).unwrap();
        apply_raw(&mut doc, cs);
        assert_eq!(angle_unit(&doc), AngleUnit::Radians);
    }

    #[test]
    fn indexed_properties_macro_variants_and_types() {
        let l = Datum::List(vec![
            Datum::Str("a".into()),
            Datum::Null,
            Datum::Str("c".into()),
        ]);
        assert_eq!(
            indexed_properties(Class3d::Device, &l),
            Ok(vec![(1, "a".into()), (3, "c".into())])
        );
        assert!(indexed_properties(Class3d::Plane, &l).is_err());
        assert!(
            indexed_properties(Class3d::Device, &map(&[("0", Datum::Str("x".into()))])).is_err()
        );
        // ECM-053 AC: 'B' loads variant B, nothing the default.
        assert_eq!(macro_variant(&Datum::Str("B".into())), Ok('B'));
        assert_eq!(macro_variant(&Datum::Null), Ok('A'));
        assert_eq!(macro_variant(&Datum::Int(2)), Ok('B'));
        assert!(macro_variant(&Datum::Str("BB".into())).is_err());
        assert_eq!(accepts("MateMap", &map(&[])), Some(true));
        assert_eq!(accepts("Mate", &Datum::Str("x".into())), Some(false));
        assert_eq!(accepts("String", &Datum::Null), None);
    }
}
