//! Auxiliary objects and annotations of harness 3D documents (T10.35; spec HWS-020,
//! HWS-021): points, lines, planes and coordinate systems as placement aids with snap
//! targets, where snapping a part or another auxiliary object makes an offset constraint
//! (the target's owner the master, HPRJ-060); and annotations, note texts at a point with
//! or without a leader line to a key point of another object.

use seized_geom::view3d::{Mesh, v3};

use crate::command::Change;
use crate::harness_manipulate as hm;
use crate::object::{Document, Object, ObjectId};
use crate::value::Value;

pub const CLASS: &str = "harness_auxiliary";
/// [`Kind::key`].
pub const KIND_KEY: &str = "harness_auxiliary.kind";
/// The point, a line's start, a plane's corner, a coordinate system's origin, mm.
pub const AT_KEYS: [&str; 3] = [
    "harness_auxiliary.x",
    "harness_auxiliary.y",
    "harness_auxiliary.z",
];
/// A line's end; a plane's other corner (planes lie parallel to the X/Y plane).
pub const END_KEYS: [&str; 3] = [
    "harness_auxiliary.x2",
    "harness_auxiliary.y2",
    "harness_auxiliary.z2",
];

pub const ANNOTATION_CLASS: &str = "harness_annotation";
pub const TEXT_KEY: &str = "harness_annotation.text";
/// Where the text is, mm.
pub const TEXT_AT_KEYS: [&str; 3] = [
    "harness_annotation.x",
    "harness_annotation.y",
    "harness_annotation.z",
];
/// The object the leader line points at, and the point on it, from the object's origin in
/// its own axes, so that the line follows the object; none without a line.
pub const TARGET_KEY: &str = "harness_annotation.target";
pub const TARGET_AT_KEYS: [&str; 3] = [
    "harness_annotation.target_x",
    "harness_annotation.target_y",
    "harness_annotation.target_z",
];

/// What an auxiliary object is (HWS-020).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Point,
    Line,
    Plane,
    CoordinateSystem,
}

impl Kind {
    pub const ALL: [Kind; 4] = [Kind::Point, Kind::Line, Kind::Plane, Kind::CoordinateSystem];

    pub fn key(self) -> &'static str {
        match self {
            Kind::Point => "point",
            Kind::Line => "line",
            Kind::Plane => "plane",
            Kind::CoordinateSystem => "coordinate_system",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Kind::Point => "Auxiliary point",
            Kind::Line => "Auxiliary line",
            Kind::Plane => "Auxiliary plane",
            Kind::CoordinateSystem => "Auxiliary coordinate system",
        }
    }

    pub fn of(key: &str) -> Option<Kind> {
        Self::ALL.into_iter().find(|k| k.key() == key)
    }
}

fn point(o: &Object, keys: [&str; 3]) -> [f64; 3] {
    keys.map(|k| o.get(k).and_then(Value::as_dec).unwrap_or(0.0))
}

fn mid(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [0, 1, 2].map(|k| (a[k] + b[k]) / 2.0)
}

/// A new auxiliary object of `kind` in `document` at `at` (and `end` for a line or plane).
pub fn add(
    document: ObjectId,
    kind: Kind,
    at: [f64; 3],
    end: Option<[f64; 3]>,
) -> Result<(ObjectId, Change), String> {
    let end = match (kind, end) {
        (Kind::Line | Kind::Plane, None) => {
            return Err(format!(
                "An {} needs a second point",
                kind.label().to_lowercase()
            ));
        }
        (Kind::Line, Some(e)) if e == at => {
            return Err("A line needs two different points".into());
        }
        (Kind::Plane, Some(e)) if e[0] == at[0] || e[1] == at[1] => {
            return Err("A plane needs corners apart in X and in Y".into());
        }
        (_, e) => e,
    };
    let mut o = Object::new(CLASS);
    o.parent = Some(document);
    o.props
        .insert_raw(KIND_KEY, 0, Value::Text(kind.key().into()));
    for (k, v) in AT_KEYS.iter().zip(at) {
        o.props.insert_raw(k, 0, Value::Dec(v));
    }
    if let Some(e) = end {
        // A plane lies at its first corner's height.
        let e = if kind == Kind::Plane {
            [e[0], e[1], at[2]]
        } else {
            e
        };
        for (k, v) in END_KEYS.iter().zip(e) {
            o.props.insert_raw(k, 0, Value::Dec(v));
        }
    }
    Ok((o.id, Change::Insert(o)))
}

/// What an object snaps onto (HWS-020).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Target {
    Point([f64; 3]),
    /// A coordinate system's plane through a point, square to an axis.
    Plane([f64; 3], usize),
}

impl Target {
    /// Where an object at `from` lands: on the point, or straight onto the plane.
    pub fn from(self, from: [f64; 3]) -> [f64; 3] {
        match self {
            Target::Point(p) => p,
            Target::Plane(at, axis) => {
                let mut p = from;
                p[axis] = at[axis];
                p
            }
        }
    }
}

/// What other objects snap to on auxiliary object `o` (HWS-020): its [`snap_points`], and a
/// coordinate system's planes XY, YZ and XZ.
pub fn snap_targets(o: &Object) -> Vec<Target> {
    let mut out: Vec<Target> = snap_points(o).into_iter().map(Target::Point).collect();
    if Kind::of(o.text(KIND_KEY)) == Some(Kind::CoordinateSystem) {
        let at = point(o, AT_KEYS);
        out.extend([2, 0, 1].map(|axis| Target::Plane(at, axis)));
    }
    out
}

/// What the [`snap_targets`] of `o` are called, in the same order.
pub fn snap_names(o: &Object) -> Vec<&'static str> {
    match Kind::of(o.text(KIND_KEY)) {
        Some(Kind::Line) => vec!["Start of the line", "End of the line", "Centre"],
        Some(Kind::Plane) => vec![
            "Corner 1",
            "Corner 2",
            "Corner 3",
            "Corner 4",
            "Centre",
            "Middle of edge 1",
            "Middle of edge 2",
            "Middle of edge 3",
            "Middle of edge 4",
        ],
        Some(Kind::CoordinateSystem) => vec!["Origin", "XY plane", "YZ plane", "XZ plane"],
        _ => vec!["Point"],
    }
}

/// The points to snap to on auxiliary object `o`: a point; a line's ends and centre; a
/// plane's corners, centre and edge midpoints; a coordinate system's origin.
pub fn snap_points(o: &Object) -> Vec<[f64; 3]> {
    let a = point(o, AT_KEYS);
    let b = point(o, END_KEYS);
    match Kind::of(o.text(KIND_KEY)) {
        Some(Kind::Line) => vec![a, b, mid(a, b)],
        Some(Kind::Plane) => {
            let c = [
                [a[0], a[1], a[2]],
                [b[0], a[1], a[2]],
                [b[0], b[1], a[2]],
                [a[0], b[1], a[2]],
            ];
            let mut out = c.to_vec();
            out.push(mid(c[0], c[2]));
            out.extend((0..4).map(|k| mid(c[k], c[(k + 1) % 4])));
            out
        }
        _ => vec![a],
    }
}

/// Whether `o` is an auxiliary coordinate system.
pub fn is_system(o: &Object) -> bool {
    o.class == CLASS && Kind::of(o.text(KIND_KEY)) == Some(Kind::CoordinateSystem)
}

/// Document `document`'s auxiliary objects.
pub fn auxiliaries(doc: &Document, document: ObjectId) -> Vec<&Object> {
    doc.children(document)
        .filter(|o| o.class == CLASS)
        .collect()
}

/// Snap (HWS-020): object `id` (a placed part or another auxiliary object) moved onto snap
/// target `target` of auxiliary object `aux`, and constrained to it with an offset
/// constraint, `aux` the master.
pub fn snap_to(
    doc: &Document,
    document: ObjectId,
    id: ObjectId,
    aux: ObjectId,
    target: usize,
) -> Result<Vec<Change>, String> {
    let a = doc
        .get(aux)
        .filter(|o| o.class == CLASS)
        .ok_or("Choose an auxiliary object")?;
    let to = *snap_targets(a)
        .get(target)
        .ok_or("The auxiliary object has no such snap point")?;
    let o = doc.get(id).ok_or("No such object")?;
    let from = if o.class == CLASS {
        point(o, AT_KEYS)
    } else if hm::movable(o) {
        hm::origin(doc, o)
    } else {
        return Err("Only parts and auxiliary objects snap".into());
    };
    let to = to.from(from);
    let d = [to[0] - from[0], to[1] - from[1], to[2] - from[2]];
    let mut out = if o.class == CLASS {
        let mut cs: Vec<Change> = AT_KEYS
            .iter()
            .zip(point(o, AT_KEYS))
            .enumerate()
            .map(|(k, (key, v))| Change::set(id, key, Value::Dec(v + d[k])))
            .collect();
        if o.get(END_KEYS[0]).is_some() {
            cs.extend(
                END_KEYS
                    .iter()
                    .zip(point(o, END_KEYS))
                    .enumerate()
                    .map(|(k, (key, v))| Change::set(id, key, Value::Dec(v + d[k]))),
            );
        }
        cs
    } else {
        hm::move_objects(doc, document, &[id], d, false)?
    };
    out.extend(hm::add_constraints(
        doc,
        document,
        aux,
        &[id],
        hm::OFFSET,
        0.0,
    )?);
    Ok(out)
}

/// Point `p` on object `o`, from its origin in its own axes: what a leader line keeps.
fn on_object(doc: &Document, o: &Object, p: [f64; 3]) -> [f64; 3] {
    let c = hm::origin(doc, o);
    let d = hm::orientation(o)
        .conjugate()
        .rotate(v3(p[0] - c[0], p[1] - c[1], p[2] - c[2]));
    [d.x, d.y, d.z]
}

/// A new annotation `text` at `at` (HWS-021), with a leader line to point `p` of object
/// `target` when given.
pub fn annotate(
    doc: &Document,
    document: ObjectId,
    text: &str,
    at: [f64; 3],
    target: Option<(ObjectId, [f64; 3])>,
) -> Result<(ObjectId, Change), String> {
    if text.trim().is_empty() {
        return Err("An annotation needs a text".into());
    }
    let mut o = Object::new(ANNOTATION_CLASS);
    o.parent = Some(document);
    o.props
        .insert_raw(TEXT_KEY, 0, Value::Text(text.trim().into()));
    for (k, v) in TEXT_AT_KEYS.iter().zip(at) {
        o.props.insert_raw(k, 0, Value::Dec(v));
    }
    if let Some((t, p)) = target {
        let p = on_object(doc, doc.get(t).ok_or("No such object")?, p);
        o.props
            .insert_raw(TARGET_KEY, 0, Value::Text(t.to_string()));
        for (k, v) in TARGET_AT_KEYS.iter().zip(p) {
            o.props.insert_raw(k, 0, Value::Dec(v));
        }
    }
    Ok((o.id, Change::Insert(o)))
}

/// Document `document`'s annotations.
pub fn annotations(doc: &Document, document: ObjectId) -> Vec<&Object> {
    doc.children(document)
        .filter(|o| o.class == ANNOTATION_CLASS)
        .collect()
}

/// Annotation `o`'s leader line, text end first, when it has one.
pub fn leader(doc: &Document, o: &Object) -> Option<([f64; 3], [f64; 3])> {
    let target = doc.get(ObjectId::parse(o.text(TARGET_KEY))?)?;
    let c = hm::origin(doc, target);
    let [x, y, z] = point(o, TARGET_AT_KEYS);
    let d = hm::orientation(target).rotate(v3(x, y, z));
    Some((point(o, TEXT_AT_KEYS), [c[0] + d.x, c[1] + d.y, c[2] + d.z]))
}

const AUX_COLOR: [f32; 4] = [0.2, 0.55, 0.9, 0.6];
const MARK: f64 = 1.5;

/// How auxiliary object `o` is drawn: a point as a small cube, a line as a thin tube, a
/// plane as a flat translucent sheet, a coordinate system as its three axes.
pub fn meshes(o: &Object) -> Vec<Mesh> {
    let a = point(o, AT_KEYS);
    let b = point(o, END_KEYS);
    let v = |p: [f64; 3]| v3(p[0], p[1], p[2]);
    let tube = |p: [f64; 3], q: [f64; 3]| Mesh::tube(&[v(p), v(q)], MARK / 3.0, 6, AUX_COLOR);
    match Kind::of(o.text(KIND_KEY)) {
        Some(Kind::Line) => vec![tube(a, b)],
        Some(Kind::Plane) => vec![Mesh::cuboid(
            v3(a[0].min(b[0]), a[1].min(b[1]), a[2] - 0.1),
            v3(a[0].max(b[0]), a[1].max(b[1]), a[2] + 0.1),
            AUX_COLOR,
        )],
        Some(Kind::CoordinateSystem) => {
            let len = 20.0;
            [
                [a[0] + len, a[1], a[2]],
                [a[0], a[1] + len, a[2]],
                [a[0], a[1], a[2] + len],
            ]
            .map(|q| tube(a, q))
            .to_vec()
        }
        _ => vec![Mesh::cuboid(
            v3(a[0] - MARK, a[1] - MARK, a[2] - MARK),
            v3(a[0] + MARK, a[1] + MARK, a[2] + MARK),
            AUX_COLOR,
        )],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plane_snaps_at_its_corners_centre_and_edge_midpoints() {
        let doc = ObjectId::new();
        let (_, c) = add(doc, Kind::Plane, [0.0, 0.0, 5.0], Some([100.0, 50.0, 99.0])).unwrap();
        let Change::Insert(p) = c else { panic!() };
        let t = snap_targets(&p);
        assert_eq!(t.len(), 9);
        assert!(t.contains(&Target::Point([50.0, 25.0, 5.0])), "centre");
        assert!(
            t.contains(&Target::Point([50.0, 0.0, 5.0])),
            "an edge midpoint"
        );
        assert!(add(doc, Kind::Line, [1.0; 3], Some([1.0; 3])).is_err());
        assert!(add(doc, Kind::Plane, [0.0; 3], None).is_err());
        let (_, c) = add(doc, Kind::Line, [0.0; 3], Some([10.0, 0.0, 0.0])).unwrap();
        let Change::Insert(l) = c else { panic!() };
        assert_eq!(
            snap_points(&l),
            vec![[0.0; 3], [10.0, 0.0, 0.0], [5.0, 0.0, 0.0]]
        );
        assert!(!meshes(&l)[0].triangles.is_empty());
        // A coordinate system's planes take the part straight onto them.
        let (_, c) = add(doc, Kind::CoordinateSystem, [1.0, 2.0, 3.0], None).unwrap();
        let Change::Insert(k) = c else { panic!() };
        let t = snap_targets(&k);
        assert_eq!(t[0].from([9.0; 3]), [1.0, 2.0, 3.0]);
        assert_eq!(t[1].from([9.0; 3]), [9.0, 9.0, 3.0], "XY");
        assert_eq!(t[2].from([9.0; 3]), [1.0, 9.0, 9.0], "YZ");
        assert_eq!(t[3].from([9.0; 3]), [9.0, 2.0, 9.0], "XZ");
    }

    #[test]
    fn a_leader_line_follows_the_part_it_points_at() {
        // HWS-021: with and without a leader line.
        let mut doc = Document::new();
        let d = Object::new(crate::harness_project::DOCUMENT_CLASS);
        let document = d.id;
        doc.insert(d);
        let (part, c) = crate::harness_doc::new_placement(
            document,
            "",
            "",
            crate::harness_library::ItemType::Part,
            "P1",
            [10.0, 0.0, 0.0],
        );
        crate::command::apply_raw(&mut doc, vec![c]);
        let mut add = |target| {
            let (id, c) = annotate(&doc, document, "Here", [1.0, 2.0, 3.0], target).unwrap();
            crate::command::apply_raw(&mut doc, vec![c]);
            id
        };
        let free = add(None);
        let led = add(Some((part, [15.0, 0.0, 0.0])));
        assert!(leader(&doc, doc.get(free).unwrap()).is_none());
        let end = |doc: &Document| leader(doc, doc.get(led).unwrap()).unwrap().1;
        assert_eq!(end(&doc), [15.0, 0.0, 0.0]);
        let cs = hm::rotate_objects(&doc, document, &[part], 2, 90.0, true).unwrap();
        crate::command::apply_raw(&mut doc, cs);
        let cs = hm::move_objects(&doc, document, &[part], [0.0, 0.0, 7.0], false).unwrap();
        crate::command::apply_raw(&mut doc, cs);
        let e = end(&doc);
        assert!((e[0] - 10.0).abs() < 1e-9 && (e[1] - 5.0).abs() < 1e-9 && e[2] == 7.0);
        assert!(annotate(&doc, document, " ", [0.0; 3], None).is_err());
    }
}
