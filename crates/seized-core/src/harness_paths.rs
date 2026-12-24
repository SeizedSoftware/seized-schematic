//! Wires, bundles and their control points in harness 3D documents (T10.8, ADR-0156; spec
//! HWS-001, HWS-002, HWS-022 … HWS-024, HPRJ-035, HPRJ-036, HPRJ-093): a path's ends (a
//! pin of a placed part, an auxiliary pin, or free), its ordered control points, its
//! interpolation and bending radii, a wire's per-end data derived from its part and pins
//! unless the user-defined flag is set, a bundle's diameters and colour, and the drawing
//! conventions (Backspace, Finish, the space bar repeating the last command with its
//! interpolation).

use std::collections::BTreeMap;

use seized_geom::harness_path::{self as hpath, ControlPoint, Evaluated, Interpolation};
use seized_geom::view3d::{Vec3, v3};

use crate::command::Change;
use crate::harness_doc as hd;
use crate::harness_library::ItemType;
use crate::harness_pins as pn;
use crate::object::{Document, Object, ObjectId};
use crate::value::Value;

/// A control point of a path (ADR-0156).
pub const CONTROL_POINT_CLASS: &str = "harness_control_point";
pub const CP_POSITION_KEYS: [&str; 3] = [
    "harness_control_point.x",
    "harness_control_point.y",
    "harness_control_point.z",
];
/// Its place along the path, from 0.
pub const CP_ORDER_KEY: &str = "harness_control_point.order";
/// Its own bending radius, mm (HPRJ-093).
pub const CP_RADIUS_KEY: &str = "harness_control_point.radius";

/// An auxiliary pin: a free end a wire can attach to (HWS-002).
pub const AUX_PIN_CLASS: &str = "harness_aux_pin";
pub const AUX_POSITION_KEYS: [&str; 3] = [
    "harness_aux_pin.x",
    "harness_aux_pin.y",
    "harness_aux_pin.z",
];

/// The interpolation (HWS-023): `spline` or `rounded`.
pub const INTERPOLATION_KEY: &str = "harness_path.interpolation";
/// The path's bending radius, mm (HPRJ-093).
pub const RADIUS_KEY: &str = "harness_path.bending_radius";
/// The part a wire or cable is made of: number and variant in the project's parts copy.
pub const PART_KEY: &str = "harness_path.part";
pub const VARIANT_KEY: &str = "harness_path.variant";
/// The ends: the placement (or auxiliary pin) and the pin of its part, by id.
pub const END_OWNER_KEYS: [&str; 2] = ["harness_path.a_owner", "harness_path.b_owner"];
pub const END_PIN_KEYS: [&str; 2] = ["harness_path.a_pin", "harness_path.b_pin"];
/// A free end's position, `x y z`.
pub const END_AT_KEYS: [&str; 2] = ["harness_path.a_at", "harness_path.b_at"];
/// A bundle's path diameter and empty diameter, mm, and colour (HPRJ-035, HPRJ-036).
pub const DIAMETER_KEY: &str = "harness_path.diameter";
pub const EMPTY_DIAMETER_KEY: &str = "harness_path.empty_diameter";
pub const COLOR_KEY: &str = "harness_path.color";
/// The bundle diameter a document remembers for its next bundle (HPRJ-035).
pub const REMEMBERED_DIAMETER_KEY: &str = "harness_document.bundle_diameter";
/// A new bundle's colour (HPRJ-036).
pub const DEFAULT_BUNDLE_COLOR: &str = "Black";
/// A new bundle's diameter when its document remembers none, mm.
pub const DEFAULT_BUNDLE_DIAMETER: f64 = 10.0;

/// The ends of a path.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum EndSide {
    A,
    B,
}

/// Both ends.
pub const ENDS: [EndSide; 2] = [EndSide::A, EndSide::B];

impl EndSide {
    /// The end's place in the end key pairs.
    pub fn index(self) -> usize {
        match self {
            EndSide::A => 0,
            EndSide::B => 1,
        }
    }

    /// The path's other end.
    pub fn other(self) -> EndSide {
        match self {
            EndSide::A => EndSide::B,
            EndSide::B => EndSide::A,
        }
    }
}

/// A wire end's own data (HWS-001): derived from the wire and the pin unless the end's
/// user-defined flag is set.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EndField {
    CrossSection,
    OutsideDiameter,
    StrippingLength,
}

impl EndField {
    pub const ALL: [EndField; 3] = [
        EndField::CrossSection,
        EndField::OutsideDiameter,
        EndField::StrippingLength,
    ];

    pub fn key(self, side: EndSide) -> &'static str {
        match (self, side) {
            (EndField::CrossSection, EndSide::A) => "harness_path.a_cross_section",
            (EndField::CrossSection, EndSide::B) => "harness_path.b_cross_section",
            (EndField::OutsideDiameter, EndSide::A) => "harness_path.a_outside_diameter",
            (EndField::OutsideDiameter, EndSide::B) => "harness_path.b_outside_diameter",
            (EndField::StrippingLength, EndSide::A) => "harness_path.a_stripping_length",
            (EndField::StrippingLength, EndSide::B) => "harness_path.b_stripping_length",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            EndField::CrossSection => "Cross-section",
            EndField::OutsideDiameter => "Outside diameter",
            EndField::StrippingLength => "Stripping length",
        }
    }
}

/// The user-defined flag of an end (HWS-001).
pub const USER_DEFINED_KEYS: [&str; 2] =
    ["harness_path.a_user_defined", "harness_path.b_user_defined"];

/// The kinds of path drawn here (HWS-001, HWS-022).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PathKind {
    Wire,
    Bundle,
    /// A twist (HWS-025): drawn and routed into as a bundle, grouping the wires that run
    /// through it and taking more of their length by its twist factor.
    Twist,
    /// A cable's top level (HWS-003): its content runs through it.
    Cable,
    /// A cable tray (HWS-026): a virtual carrier of a width and a height, routed into as
    /// bundles are but never resized by its content.
    Tray,
    /// A cable duct (HWS-027): a straight library part between two points.
    Duct,
}

impl PathKind {
    pub fn key(self) -> &'static str {
        match self {
            PathKind::Wire => "wire",
            PathKind::Bundle => "bundle",
            PathKind::Twist => "twist",
            PathKind::Cable => "cable",
            PathKind::Tray => "tray",
            PathKind::Duct => "duct",
        }
    }

    /// The kind of path `o`; none for anything else.
    pub fn of(o: &Object) -> Option<PathKind> {
        [
            PathKind::Wire,
            PathKind::Bundle,
            PathKind::Twist,
            PathKind::Cable,
            PathKind::Tray,
            PathKind::Duct,
        ]
        .into_iter()
        .find(|k| o.class == hd::PATH_CLASS && o.text(hd::PATH_KIND_KEY) == k.key())
    }

    /// What a path of this kind is called.
    pub fn label(self) -> &'static str {
        match self {
            PathKind::Wire => "Wire",
            PathKind::Bundle => "Wire bundle",
            PathKind::Twist => "Twisted wires",
            PathKind::Cable => "Cable",
            PathKind::Tray => "Cable tray",
            PathKind::Duct => "Cable duct",
        }
    }

    /// Whether paths of this kind are organizers (free ends, no pins).
    pub fn is_organizer(self) -> bool {
        matches!(
            self,
            PathKind::Bundle | PathKind::Twist | PathKind::Tray | PathKind::Duct
        )
    }

    /// Whether paths of this kind end on pins (HWS-002, HWS-003).
    pub fn ends_on_pins(self) -> bool {
        matches!(self, PathKind::Wire | PathKind::Cable)
    }
}

/// A twist's twist factor (HWS-025): the wire length a unit of twist holds; 1, no effect.
pub const TWIST_FACTOR_KEY: &str = "harness_path.twist_factor";
/// Whether a bundle is drawn as the wires and cables in it instead of one tube (HDOC-073).
pub const TRUE_CONTENT_KEY: &str = "harness_path.true_content";

/// Twist `o`'s twist factor (1 when unset).
pub fn twist_factor(o: &Object) -> f64 {
    dec(o, TWIST_FACTOR_KEY).filter(|f| *f > 0.0).unwrap_or(1.0)
}

pub fn interpolation(o: &Object) -> Interpolation {
    match o.text(INTERPOLATION_KEY) {
        "rounded" => Interpolation::RoundedCorners,
        _ => Interpolation::Spline,
    }
}

pub fn interpolation_key(i: Interpolation) -> &'static str {
    match i {
        Interpolation::Spline => "spline",
        Interpolation::RoundedCorners => "rounded",
    }
}

fn dec(o: &Object, key: &str) -> Option<f64> {
    o.get(key)
        .and_then(|v| v.as_quantity().map(|q| q.base).or_else(|| v.as_dec()))
}

/// One end of a path while it is drawn.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum End {
    Free([f64; 3]),
    /// A pin of a placed part (for a grouped pin, the member chosen in the tree: a virtual
    /// pin at the group's place).
    Pin {
        placement: ObjectId,
        pin: ObjectId,
    },
    Aux(ObjectId),
}

/// Where pin `pin` of placement `placement` is in the document; a member of a grouped pin
/// sits at its group (HWS-002: virtual pins).
pub fn pin_position(doc: &Document, placement: &Object, pin: &Object) -> [f64; 3] {
    let shown = pin
        .parent
        .and_then(|p| doc.get(p))
        .filter(|p| p.class == pn::PIN_CLASS)
        .unwrap_or(pin);
    let own = crate::harness_window3d::pin_position(shown);
    let p = crate::harness_part_logic::window_frame(doc, placement).apply(own);
    [p.x, p.y, p.z]
}

/// Where end `e` is.
pub fn end_position(doc: &Document, e: End) -> Option<[f64; 3]> {
    match e {
        End::Free(p) => Some(p),
        End::Pin { placement, pin } => Some(pin_position(doc, doc.get(placement)?, doc.get(pin)?)),
        End::Aux(id) => {
            let o = doc.get(id)?;
            Some(AUX_POSITION_KEYS.map(|k| dec(o, k).unwrap_or(0.0)))
        }
    }
}

/// End `side` of path `o`.
pub fn end(o: &Object, side: EndSide) -> End {
    let k = side.index();
    match (
        ObjectId::parse(o.text(END_OWNER_KEYS[k])),
        ObjectId::parse(o.text(END_PIN_KEYS[k])),
    ) {
        (Some(placement), Some(pin)) => End::Pin { placement, pin },
        (Some(aux), None) => End::Aux(aux),
        _ => {
            let v: Vec<f64> = o
                .text(END_AT_KEYS[k])
                .split_whitespace()
                .filter_map(|t| t.parse().ok())
                .collect();
            End::Free(if v.len() == 3 {
                [v[0], v[1], v[2]]
            } else {
                [0.0; 3]
            })
        }
    }
}

/// The stored values of end `e` at `side`: each end key with its text.
fn end_values(side: EndSide, e: End) -> [(&'static str, String); 3] {
    let k = side.index();
    let (owner, pin, at) = match e {
        End::Free(p) => (
            String::new(),
            String::new(),
            format!("{} {} {}", p[0], p[1], p[2]),
        ),
        End::Pin { placement, pin } => (placement.0.to_string(), pin.0.to_string(), String::new()),
        End::Aux(id) => (id.0.to_string(), String::new(), String::new()),
    };
    [
        (END_OWNER_KEYS[k], owner),
        (END_PIN_KEYS[k], pin),
        (END_AT_KEYS[k], at),
    ]
}

fn set_end(o: &mut Object, side: EndSide, e: End) {
    for (key, v) in end_values(side, e) {
        o.props.insert_raw(key, 0, Value::Text(v));
    }
}

/// The changes putting end `side` of path `id` on `e`.
pub fn end_changes(id: ObjectId, side: EndSide, e: End) -> Vec<Change> {
    end_values(side, e)
        .into_iter()
        .map(|(key, v)| Change::set(id, key, Value::Text(v)))
        .collect()
}

/// A path being drawn (HWS-001, HWS-022): its start, the points clicked or typed, and the
/// interpolation chosen.
#[derive(Debug, Clone, PartialEq)]
pub struct Draft {
    pub kind: PathKind,
    pub start: Option<End>,
    pub points: Vec<[f64; 3]>,
    pub interpolation: Interpolation,
}

impl Draft {
    pub fn new(kind: PathKind, interpolation: Interpolation) -> Draft {
        Draft {
            kind,
            start: None,
            points: Vec::new(),
            interpolation,
        }
    }

    /// Backspace: the last point goes, else the start.
    pub fn backspace(&mut self) {
        if self.points.pop().is_none() {
            self.start = None;
        }
    }
}

/// What the drawing commands remember in a session (HWS-022: the space bar repeats the last
/// command; each kind keeps its last interpolation).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Remembered {
    pub last: Option<PathKind>,
    pub interpolation: BTreeMap<PathKind, Interpolation>,
}

impl Remembered {
    /// A new draft of `kind`, with the interpolation that kind used last.
    pub fn start(&self, kind: PathKind) -> Draft {
        Draft::new(
            kind,
            self.interpolation.get(&kind).copied().unwrap_or_default(),
        )
    }

    /// The space bar: the last command again, if any.
    pub fn repeat(&self) -> Option<Draft> {
        self.last.map(|k| self.start(k))
    }

    /// Notes a finished draft.
    pub fn finished(&mut self, d: &Draft) {
        self.last = Some(d.kind);
        self.interpolation.insert(d.kind, d.interpolation);
    }
}

pub(crate) fn control_point(path: ObjectId, order: usize, at: [f64; 3]) -> Object {
    let mut c = Object::new(CONTROL_POINT_CLASS);
    c.parent = Some(path);
    for (k, v) in CP_POSITION_KEYS.iter().zip(at) {
        c.props.insert_raw(k, 0, Value::Dec(v));
    }
    c.props
        .insert_raw(CP_ORDER_KEY, 0, Value::Int(order as i64));
    c
}

/// The next free name of a path of `kind` in `document`: W1, W2 … for wires, B1 … for
/// bundles.
pub fn next_name(doc: &Document, document: ObjectId, kind: PathKind) -> String {
    let prefix = match kind {
        PathKind::Wire => "W",
        PathKind::Bundle => "B",
        PathKind::Twist => "TW",
        PathKind::Cable => "CB",
        PathKind::Tray => "CT",
        PathKind::Duct => "CD",
    };
    let taken: Vec<&str> = doc
        .children(document)
        .filter(|o| o.class == hd::PATH_CLASS)
        .map(|o| o.text(hd::NAME_KEY))
        .collect();
    (1..)
        .map(|n| format!("{prefix}{n}"))
        .find(|c| !taken.contains(&c.as_str()))
        .expect("a free name")
}

/// Finish (HWS-022): the changes creating the path of draft `d` in `document`, ending at
/// `last`. A wire is made of library wire `part` (number, variant); a bundle takes the
/// document's remembered diameter (HPRJ-035) and the default colour.
pub fn finish(
    doc: &Document,
    document: ObjectId,
    d: &Draft,
    last: End,
    part: Option<(&str, &str)>,
) -> Result<(ObjectId, Vec<Change>), String> {
    let start = d.start.ok_or("Choose where the path starts")?;
    if d.kind == PathKind::Wire
        && (!matches!(start, End::Pin { .. } | End::Aux(_))
            || !matches!(last, End::Pin { .. } | End::Aux(_)))
    {
        return Err("A wire runs between pins or auxiliary pins".into());
    }
    if d.kind.is_organizer()
        && d.points.is_empty()
        && end_position(doc, start) == end_position(doc, last)
    {
        return Err("A bundle needs two different points".into());
    }
    let mut o = Object::new(hd::PATH_CLASS);
    o.parent = Some(document);
    o.props
        .insert_raw(hd::PATH_KIND_KEY, 0, Value::Text(d.kind.key().into()));
    o.props.insert_raw(
        hd::NAME_KEY,
        0,
        Value::Text(next_name(doc, document, d.kind)),
    );
    o.props.insert_raw(
        INTERPOLATION_KEY,
        0,
        Value::Text(interpolation_key(d.interpolation).into()),
    );
    set_end(&mut o, EndSide::A, start);
    set_end(&mut o, EndSide::B, last);
    if let Some((n, v)) = part {
        o.props.insert_raw(PART_KEY, 0, Value::Text(n.into()));
        o.props.insert_raw(VARIANT_KEY, 0, Value::Text(v.into()));
    }
    // Bundles and twists take a diameter; a tray has its width and height (HWS-026).
    if matches!(d.kind, PathKind::Bundle | PathKind::Twist) {
        let remembered = doc
            .get(document)
            .and_then(|x| dec(x, REMEMBERED_DIAMETER_KEY))
            .unwrap_or(DEFAULT_BUNDLE_DIAMETER);
        o.props.insert_raw(DIAMETER_KEY, 0, Value::Dec(remembered));
        o.props
            .insert_raw(EMPTY_DIAMETER_KEY, 0, Value::Dec(remembered));
        o.props
            .insert_raw(COLOR_KEY, 0, Value::Text(DEFAULT_BUNDLE_COLOR.into()));
    }
    for (k, v) in crate::harness_doc_prefs::new_path(doc, document, d.kind, part) {
        o.props.insert_raw(k, 0, v);
    }
    let id = o.id;
    let mut out = vec![Change::Insert(o)];
    for (k, p) in d.points.iter().enumerate() {
        out.push(Change::Insert(control_point(id, k, *p)));
    }
    Ok((id, out))
}

/// Path `path`'s control points in order.
pub fn control_points(doc: &Document, path: ObjectId) -> Vec<&Object> {
    let mut v: Vec<&Object> = doc
        .children(path)
        .filter(|o| o.class == CONTROL_POINT_CLASS)
        .collect();
    v.sort_by_key(|o| o.get(CP_ORDER_KEY).and_then(Value::as_int).unwrap_or(0));
    v
}

/// Every point path `o` runs through: its start, its control points, its end, with the
/// control points' own radii.
pub fn points(doc: &Document, o: &Object) -> Vec<ControlPoint> {
    let v = |p: [f64; 3]| v3(p[0], p[1], p[2]);
    let mut out = Vec::new();
    if let Some(p) = end_position(doc, end(o, EndSide::A)) {
        out.push(ControlPoint {
            at: v(p),
            radius: None,
        });
    }
    for c in control_points(doc, o.id) {
        out.push(ControlPoint {
            at: v(CP_POSITION_KEYS.map(|k| dec(c, k).unwrap_or(0.0))),
            radius: dec(c, CP_RADIUS_KEY),
        });
    }
    if let Some(p) = end_position(doc, end(o, EndSide::B)) {
        out.push(ControlPoint {
            at: v(p),
            radius: None,
        });
    }
    out
}

/// Path `o` evaluated (ADR-0156): its polyline and the actual bending radius at each point.
pub fn evaluate(doc: &Document, o: &Object) -> Evaluated {
    evaluate_through(o, &points(doc, o))
}

/// Path `o` as it would run through `points`.
pub fn evaluate_through(o: &Object, points: &[ControlPoint]) -> Evaluated {
    hpath::evaluate(points, interpolation(o), dec(o, RADIUS_KEY).unwrap_or(0.0))
}

/// The changes adding a control point to path `o` at `at` (HWS-024): between the two points
/// whose segment passes nearest, the later ones moving up one place. What runs through that
/// segment runs through both its halves.
pub fn add_control_point(doc: &Document, o: &Object, at: [f64; 3]) -> Vec<Change> {
    let pts = points(doc, o);
    let q = v3(at[0], at[1], at[2]);
    let seg_dist = |a: Vec3, b: Vec3| {
        let ab = b - a;
        let t = if ab.dot(ab) < 1e-12 {
            0.0
        } else {
            ((q - a).dot(ab) / ab.dot(ab)).clamp(0.0, 1.0)
        };
        (a + ab * t - q).length()
    };
    // Segment k runs from point k to point k + 1; the new control point gets order k (the
    // start is not a control point).
    let k = pts
        .windows(2)
        .enumerate()
        .min_by(|a, b| seg_dist(a.1[0].at, a.1[1].at).total_cmp(&seg_dist(b.1[0].at, b.1[1].at)))
        .map_or(0, |(k, _)| k);
    let mut out: Vec<Change> = control_points(doc, o.id)
        .into_iter()
        .enumerate()
        .filter(|(n, _)| *n >= k)
        .map(|(n, c)| Change::set(c.id, CP_ORDER_KEY, Value::Int(n as i64 + 1)))
        .collect();
    out.push(Change::Insert(control_point(o.id, k, at)));
    out.extend(crate::harness_routing::split_segment(doc, o, k));
    out
}

/// The changes taking control point `cp` out of its path, with the loop on it: what runs
/// through the segments beside it runs through the one they become.
pub fn remove_control_point(doc: &Document, cp: ObjectId) -> Result<Vec<Change>, String> {
    let c = doc
        .get(cp)
        .filter(|o| o.class == CONTROL_POINT_CLASS)
        .ok_or("No such control point")?;
    let o = c.parent.and_then(|p| doc.get(p)).ok_or("No such path")?;
    let k = control_points(doc, o.id)
        .iter()
        .position(|x| x.id == cp)
        .ok_or("No such control point")?;
    let mut out = crate::harness_routing::join_segments(doc, o, k + 1);
    out.extend(
        o.parent
            .into_iter()
            .flat_map(|d| doc.children(d))
            .filter(|l| l.class == crate::harness_loops::CLASS)
            .filter(|l| ObjectId::parse(l.text(crate::harness_loops::AT_KEY)) == Some(cp))
            .map(|l| Change::Remove(l.id)),
    );
    out.push(Change::Remove(cp));
    Ok(out)
}

/// The full names of the pins a wire connects (HWS-002: "Connected pins"), `X1:1` style.
pub fn connected_pins(doc: &Document, o: &Object) -> Vec<String> {
    [EndSide::A, EndSide::B]
        .into_iter()
        .filter_map(|s| match end(o, s) {
            End::Pin { placement, pin } => {
                let p = doc.get(placement)?;
                let t = hd::item_type(p).unwrap_or(ItemType::Connector);
                Some(crate::harness_prefs::device_pin(
                    p.text(hd::NAME_KEY),
                    &crate::harness_navigator::placed_pin_name(t, p, doc.get(pin)?),
                ))
            }
            End::Aux(id) => doc.get(id).map(|a| a.text(hd::NAME_KEY).to_string()),
            End::Free(_) => None,
        })
        .collect()
}

/// Whether end `side`'s data are the user's own (HWS-001).
pub fn user_defined(o: &Object, side: EndSide) -> bool {
    o.get(USER_DEFINED_KEYS[side.index()])
        .and_then(Value::as_bool)
        == Some(true)
}

/// The value of `field` at end `side` of wire `o`, mm or mm² (HWS-001): the user's own
/// when flagged and set, else from the wire part (cross-section, outside diameter) or the
/// end's pin (stripping length).
pub fn end_value(doc: &Document, o: &Object, side: EndSide, field: EndField) -> Option<f64> {
    if user_defined(o, side)
        && let Some(v) = dec(o, field.key(side))
    {
        return Some(v);
    }
    match field {
        EndField::CrossSection | EndField::OutsideDiameter => {
            let wire = crate::part_reference::stored(doc, o.text(PART_KEY), o.text(VARIANT_KEY))?;
            match field {
                EndField::CrossSection => pn::cross_section(wire),
                _ => pn::outside_diameter(wire),
            }
        }
        EndField::StrippingLength => {
            let End::Pin { placement, pin } = end(o, side) else {
                return None;
            };
            let p = doc.get(placement)?;
            let part =
                crate::part_reference::stored(doc, p.text(hd::PART_KEY), p.text(hd::VARIANT_KEY))?;
            pn::setting(part, doc.get(pin)?, "part.harness_stripping_length")
                .and_then(|v| v.as_quantity().map(|q| q.base).or_else(|| v.as_dec()))
        }
    }
}

/// The change setting `field` at end `side` (HWS-001): refused while the end follows its
/// wire and pin.
pub fn set_end_value(o: &Object, side: EndSide, field: EndField, v: f64) -> Result<Change, String> {
    if !user_defined(o, side) {
        return Err(format!(
            "{} is read-only until User-defined is set",
            field.label()
        ));
    }
    if v < 0.0 {
        return Err(format!("{} cannot be negative", field.label()));
    }
    Ok(Change::set(o.id, field.key(side), Value::Dec(v)))
}

/// The changes setting bundle `o`'s diameter (HPRJ-035): the document remembers it for its
/// next bundle.
pub fn set_bundle_diameter(o: &Object, d: f64) -> Result<Vec<Change>, String> {
    if d <= 0.0 {
        return Err("A bundle's diameter must be more than 0".into());
    }
    let document = o.parent.ok_or("The bundle is in no document")?;
    Ok(vec![
        Change::set(o.id, DIAMETER_KEY, Value::Dec(d)),
        Change::set(document, REMEMBERED_DIAMETER_KEY, Value::Dec(d)),
    ])
}

/// The changes adding an auxiliary pin at `at` in `document` (HWS-002), named `AUX<n>`.
pub fn add_aux_pin(doc: &Document, document: ObjectId, at: [f64; 3]) -> (ObjectId, Change) {
    let n = doc
        .children(document)
        .filter(|o| o.class == AUX_PIN_CLASS)
        .count()
        + 1;
    let mut a = Object::new(AUX_PIN_CLASS);
    a.parent = Some(document);
    a.props
        .insert_raw(hd::NAME_KEY, 0, Value::Text(format!("AUX{n}")));
    for (k, v) in AUX_POSITION_KEYS.iter().zip(at) {
        a.props.insert_raw(k, 0, Value::Dec(v));
    }
    (a.id, Change::Insert(a))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_point_put_into_an_organizer_or_taken_out_keeps_what_runs_through_it() {
        use crate::harness_routing::{Segment, routed, set_routed};
        let mut doc = Document::new();
        let d = Object::new(crate::harness_project::DOCUMENT_CLASS);
        let did = d.id;
        doc.insert(d);
        let draw = |doc: &mut Document, from: [f64; 3], to: [f64; 3]| {
            let mut d = Draft::new(PathKind::Bundle, Interpolation::RoundedCorners);
            d.start = Some(End::Free(from));
            d.points.push([50.0, 0.0, 0.0]);
            let (id, cs) = finish(doc, did, &d, End::Free(to), None).unwrap();
            crate::command::apply_raw(doc, cs);
            id
        };
        let outer = draw(&mut doc, [0.0; 3], [100.0, 0.0, 0.0]);
        let there = draw(&mut doc, [-10.0, 0.0, 0.0], [110.0, 0.0, 0.0]);
        let back = draw(&mut doc, [110.0, 0.0, 0.0], [-10.0, 0.0, 0.0]);
        let run = |v: &[usize]| -> Vec<Segment> {
            let organizer = outer;
            v.iter()
                .map(|index| Segment {
                    organizer,
                    index: *index,
                })
                .collect()
        };
        for (id, v) in [(there, [0, 1]), (back, [1, 0])] {
            crate::command::apply_raw(&mut doc, vec![set_routed(id, &run(&v))]);
        }
        let cs = add_control_point(&doc, doc.get(outer).unwrap(), [20.0, 5.0, 0.0]);
        crate::command::apply_raw(&mut doc, cs);
        assert_eq!(routed(doc.get(there).unwrap()), run(&[0, 1, 2]));
        assert_eq!(routed(doc.get(back).unwrap()), run(&[2, 1, 0]));
        let cp = control_points(&doc, outer)[0].id;
        let cs = remove_control_point(&doc, cp).unwrap();
        crate::command::apply_raw(&mut doc, cs);
        assert_eq!(points(&doc, doc.get(outer).unwrap()).len(), 3);
        assert_eq!(routed(doc.get(there).unwrap()), run(&[0, 1]));
        assert_eq!(routed(doc.get(back).unwrap()), run(&[1, 0]));
    }

    use crate::command::apply_raw;

    fn bundle(
        doc: &mut Document,
        document: ObjectId,
        pts: &[[f64; 3]],
        interp: Interpolation,
    ) -> ObjectId {
        let mut d = Draft::new(PathKind::Bundle, interp);
        d.start = Some(End::Free(pts[0]));
        d.points = pts[1..pts.len() - 1].to_vec();
        let (id, cs) = finish(doc, document, &d, End::Free(pts[pts.len() - 1]), None).unwrap();
        apply_raw(doc, cs);
        id
    }

    fn document() -> (Document, ObjectId) {
        let mut doc = Document::new();
        let d = Object::new(crate::harness_project::DOCUMENT_CLASS);
        let id = d.id;
        doc.insert(d);
        (doc, id)
    }

    #[test]
    fn backspace_and_the_space_bar_keep_the_interpolation() {
        // T10.8 AC: three points, one Backspace, Rounded corners, Finish; the space bar
        // preselects Rounded corners.
        let (mut doc, document) = document();
        let mut r = Remembered::default();
        let mut d = r.start(PathKind::Bundle);
        assert_eq!(d.interpolation, Interpolation::Spline);
        d.start = Some(End::Free([0.0; 3]));
        d.points = vec![[10.0, 0.0, 0.0], [20.0, 5.0, 0.0], [30.0, 0.0, 0.0]];
        d.backspace();
        assert_eq!(d.points.len(), 2);
        d.interpolation = Interpolation::RoundedCorners;
        let (id, cs) = finish(&doc, document, &d, End::Free([40.0, 0.0, 0.0]), None).unwrap();
        apply_raw(&mut doc, cs);
        r.finished(&d);
        assert_eq!(control_points(&doc, id).len(), 2);
        assert_eq!(
            r.repeat().unwrap().interpolation,
            Interpolation::RoundedCorners
        );
        assert_eq!(r.repeat().unwrap().kind, PathKind::Bundle);
        // Backspace past the points drops the start.
        let mut e = r.start(PathKind::Wire);
        e.start = Some(End::Free([0.0; 3]));
        e.backspace();
        assert_eq!(e.start, None);
    }

    #[test]
    fn a_turned_part_has_its_pins_turned() {
        // HPRJ-078: a quarter turn about Z brings a pin on the part's X axis onto Y.
        let (doc, document) = document();
        let (_, c) = hd::new_placement(
            document,
            "",
            "",
            crate::harness_library::ItemType::Connector,
            "X1",
            [10.0, 0.0, 5.0],
        );
        let Change::Insert(mut o) = c else {
            unreachable!()
        };
        let half = std::f64::consts::FRAC_1_SQRT_2;
        o.props
            .insert_raw(hd::TRANSFORM_KEYS[3], 0, Value::Dec(half));
        o.props
            .insert_raw(hd::TRANSFORM_KEYS[6], 0, Value::Dec(half));
        let mut pin = Object::new(pn::PIN_CLASS);
        pin.props.insert_raw(pn::X_KEY, 0, Value::Dec(3.0));
        let [x, y, z] = pin_position(&doc, &o, &pin);
        assert!((x - 10.0).abs() < 1e-9 && (y - 3.0).abs() < 1e-9 && (z - 5.0).abs() < 1e-9);
    }

    #[test]
    fn bending_radii_and_the_remembered_diameter() {
        let (mut doc, document) = document();
        // T10.8 AC: a 3-point bundle with Rounded corners and radius 15 bends with 15.
        let b = bundle(
            &mut doc,
            document,
            &[[0.0; 3], [100.0, 0.0, 0.0], [100.0, 100.0, 0.0]],
            Interpolation::RoundedCorners,
        );
        doc.get_mut(b)
            .unwrap()
            .props
            .insert_raw(RADIUS_KEY, 0, Value::Dec(15.0));
        let e = evaluate(&doc, doc.get(b).unwrap());
        assert!((e.actual_radius[1] - 15.0).abs() < 1e-9);
        // T10.8 AC: radius 20 on the bundle, 10 on one point: two actual radii.
        let b2 = bundle(
            &mut doc,
            document,
            &[
                [0.0; 3],
                [100.0, 0.0, 0.0],
                [100.0, 100.0, 0.0],
                [200.0, 100.0, 0.0],
            ],
            Interpolation::RoundedCorners,
        );
        doc.get_mut(b2)
            .unwrap()
            .props
            .insert_raw(RADIUS_KEY, 0, Value::Dec(20.0));
        let cp = control_points(&doc, b2)[1].id;
        doc.get_mut(cp)
            .unwrap()
            .props
            .insert_raw(CP_RADIUS_KEY, 0, Value::Dec(10.0));
        let e = evaluate(&doc, doc.get(b2).unwrap());
        assert_eq!((e.actual_radius[1], e.actual_radius[2]), (20.0, 10.0));
        // T10.8 AC: a bundle set to 8 makes the next one 8.
        assert_eq!(
            dec(doc.get(b2).unwrap(), DIAMETER_KEY),
            Some(DEFAULT_BUNDLE_DIAMETER)
        );
        let cs = set_bundle_diameter(doc.get(b2).unwrap(), 8.0).unwrap();
        apply_raw(&mut doc, cs);
        let b3 = bundle(
            &mut doc,
            document,
            &[[0.0; 3], [5.0, 0.0, 0.0]],
            Interpolation::Spline,
        );
        let o = doc.get(b3).unwrap();
        assert_eq!(dec(o, DIAMETER_KEY), Some(8.0));
        assert_eq!(o.text(COLOR_KEY), DEFAULT_BUNDLE_COLOR);
        assert_eq!(o.text(hd::NAME_KEY), "B3");
        assert!(set_bundle_diameter(o, 0.0).is_err());
    }

    #[test]
    fn a_control_point_goes_into_the_nearest_segment() {
        let (mut doc, document) = document();
        let b = bundle(
            &mut doc,
            document,
            &[[0.0; 3], [100.0, 0.0, 0.0], [100.0, 100.0, 0.0]],
            Interpolation::Spline,
        );
        let cs = add_control_point(&doc, doc.get(b).unwrap(), [50.0, 1.0, 0.0]);
        apply_raw(&mut doc, cs);
        let order: Vec<f64> = control_points(&doc, b)
            .iter()
            .map(|c| dec(c, CP_POSITION_KEYS[0]).unwrap())
            .collect();
        assert_eq!(order, vec![50.0, 100.0]);
        let cs = add_control_point(&doc, doc.get(b).unwrap(), [101.0, 60.0, 0.0]);
        apply_raw(&mut doc, cs);
        let ys: Vec<f64> = control_points(&doc, b)
            .iter()
            .map(|c| dec(c, CP_POSITION_KEYS[1]).unwrap())
            .collect();
        assert_eq!(ys, vec![1.0, 0.0, 60.0]);
    }

    #[test]
    fn a_wire_to_a_virtual_pin_and_its_read_only_end_data() {
        // T10.8 AC: a wire to a virtual pin chosen in the tree lists both pins; its
        // stripping length is read-only until the flag is set.
        let (mut doc, document) = document();
        // A connector X1 whose grouped pin has member 2, and a connector X2 with pin 1.
        let part = Object::new(crate::parts::CLASS);
        let mut group = Object::new(pn::PIN_CLASS);
        group.parent = Some(part.id);
        group
            .props
            .insert_raw(pn::PIN_KIND_KEY, 0, Value::Text("grouped".into()));
        group.props.insert_raw(pn::X_KEY, 0, Value::Dec(5.0));
        let mut member = Object::new(pn::PIN_CLASS);
        member.parent = Some(group.id);
        member
            .props
            .insert_raw(pn::DESIGNATION_KEY, 0, Value::Text("2".into()));
        let mut single = Object::new(pn::PIN_CLASS);
        single.parent = Some(part.id);
        single
            .props
            .insert_raw(pn::DESIGNATION_KEY, 0, Value::Text("1".into()));
        let (x1, c1) = hd::new_placement(document, "C", "", ItemType::Connector, "X1", [0.0; 3]);
        let (x2, c2) = hd::new_placement(
            document,
            "C",
            "",
            ItemType::Connector,
            "X2",
            [100.0, 0.0, 0.0],
        );
        let (m, s) = (member.id, single.id);
        for o in [part, group, member, single] {
            doc.insert(o);
        }
        apply_raw(&mut doc, vec![c1, c2]);
        let mut d = Draft::new(PathKind::Wire, Interpolation::Spline);
        d.start = Some(End::Pin {
            placement: x1,
            pin: m,
        });
        let (w, cs) = finish(
            &doc,
            document,
            &d,
            End::Pin {
                placement: x2,
                pin: s,
            },
            Some(("W-1", "")),
        )
        .unwrap();
        apply_raw(&mut doc, cs);
        let o = doc.get(w).unwrap();
        assert_eq!(
            connected_pins(&doc, o),
            vec!["X1:2".to_string(), "X2:1".to_string()]
        );
        // The virtual pin sits at its group.
        assert_eq!(points(&doc, o)[0].at, v3(5.0, 0.0, 0.0));
        assert!(set_end_value(o, EndSide::A, EndField::StrippingLength, 6.0).is_err());
        doc.get_mut(w)
            .unwrap()
            .props
            .insert_raw(USER_DEFINED_KEYS[0], 0, Value::Bool(true));
        let c = set_end_value(
            doc.get(w).unwrap(),
            EndSide::A,
            EndField::StrippingLength,
            6.0,
        )
        .unwrap();
        apply_raw(&mut doc, vec![c]);
        assert_eq!(
            end_value(
                &doc,
                doc.get(w).unwrap(),
                EndSide::A,
                EndField::StrippingLength
            ),
            Some(6.0)
        );
        // A wire needs pins at both ends.
        let mut f = Draft::new(PathKind::Wire, Interpolation::Spline);
        f.start = Some(End::Free([0.0; 3]));
        assert!(
            finish(
                &doc,
                document,
                &f,
                End::Pin {
                    placement: x2,
                    pin: s
                },
                None
            )
            .is_err()
        );
        // An auxiliary pin is an end.
        let (aux, c) = add_aux_pin(&doc, document, [0.0, 50.0, 0.0]);
        apply_raw(&mut doc, vec![c]);
        f.start = Some(End::Aux(aux));
        assert!(
            finish(
                &doc,
                document,
                &f,
                End::Pin {
                    placement: x2,
                    pin: s
                },
                None
            )
            .is_ok()
        );
    }
}
