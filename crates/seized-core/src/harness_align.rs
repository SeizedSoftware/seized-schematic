//! Alignment and shape copying in harness 3D documents (T10.36; spec HPRJ-070, HPRJ-072):
//! Place point on point moves an object so one of its key points lands on another's; Place
//! surface on surface turns and moves an object so a face of its box lies against a face of
//! another's (N flips it to face the same way); Copy shape gives a path the shape of another
//! from a chosen end.
//!
//! The boxes are the objects' boxes as drawn (the caller works them out; they need the
//! models), axis-aligned in the document.

use seized_geom::model3d::Quat;
use seized_geom::view3d::v3;

use crate::command::Change;
use crate::harness_manipulate as hm;
use crate::harness_paths::{self as hpa, End, EndSide};
use crate::object::{Document, Object, ObjectId};
use crate::value::Value;

/// A face of an axis-aligned box: its axis (0 = X, 1 = Y, 2 = Z) and whether it is the
/// high side.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Face {
    pub axis: usize,
    pub high: bool,
}

impl Face {
    pub const ALL: [Face; 6] = [
        Face {
            axis: 0,
            high: false,
        },
        Face {
            axis: 0,
            high: true,
        },
        Face {
            axis: 1,
            high: false,
        },
        Face {
            axis: 1,
            high: true,
        },
        Face {
            axis: 2,
            high: false,
        },
        Face {
            axis: 2,
            high: true,
        },
    ];

    pub fn label(self) -> &'static str {
        match (self.axis, self.high) {
            (0, false) => "-X",
            (0, true) => "+X",
            (1, false) => "-Y",
            (1, true) => "+Y",
            (2, false) => "-Z",
            _ => "+Z",
        }
    }

    fn normal(self) -> [f64; 3] {
        let mut n = [0.0; 3];
        n[self.axis.min(2)] = if self.high { 1.0 } else { -1.0 };
        n
    }

    /// The face's centre on box `b` (min, max).
    fn centre(self, b: ([f64; 3], [f64; 3])) -> [f64; 3] {
        let mut c = [0, 1, 2].map(|k| (b.0[k] + b.1[k]) / 2.0);
        let k = self.axis.min(2);
        c[k] = if self.high { b.1[k] } else { b.0[k] };
        c
    }
}

/// Place point on point (HPRJ-070): `source` moved so its point `from` lands on `to`; the
/// two stay separate objects.
pub fn point_on_point(
    doc: &Document,
    document: ObjectId,
    source: ObjectId,
    from: [f64; 3],
    to: [f64; 3],
) -> Result<Vec<Change>, String> {
    let d = [to[0] - from[0], to[1] - from[1], to[2] - from[2]];
    hm::transform_checked(
        doc,
        document,
        &[source],
        &|p| [p[0] + d[0], p[1] + d[1], p[2] + d[2]],
        None,
    )
}

/// Place surface on surface (HPRJ-070): `source` (box `sb`) turned about its box centre so
/// its face `sf` looks against target face `tf` (box `tb`), or the same way when `flip` (N),
/// and moved so the two face centres meet.
#[allow(clippy::too_many_arguments)]
pub fn surface_on_surface(
    doc: &Document,
    document: ObjectId,
    source: ObjectId,
    sb: ([f64; 3], [f64; 3]),
    sf: Face,
    tb: ([f64; 3], [f64; 3]),
    tf: Face,
    flip: bool,
) -> Result<Vec<Change>, String> {
    let ns = sf.normal();
    let nt = tf.normal();
    let want = if flip { nt } else { nt.map(|v| -v) };
    let q = Quat::between(v3(ns[0], ns[1], ns[2]), v3(want[0], want[1], want[2]));
    let c = [0, 1, 2].map(|k| (sb.0[k] + sb.1[k]) / 2.0);
    let turned = hm::rotate_about(q, c, sf.centre(sb));
    let goal = tf.centre(tb);
    let d = [0, 1, 2].map(|k| goal[k] - turned[k]);
    hm::transform_checked(
        doc,
        document,
        &[source],
        &|p| {
            let r = hm::rotate_about(q, c, p);
            [r[0] + d[0], r[1] + d[1], r[2] + d[2]]
        },
        Some(q),
    )
}

/// Path `o`'s points from its start, or from its end when `reversed`.
fn points_from(doc: &Document, o: &Object, reversed: bool) -> Vec<[f64; 3]> {
    let mut v: Vec<[f64; 3]> = hpa::points(doc, o)
        .iter()
        .map(|p| [p.at.x, p.at.y, p.at.z])
        .collect();
    if reversed {
        v.reverse();
    }
    v
}

/// Copy and paste shape (HPRJ-072): path `target` takes the shape of path `source`, each
/// read from its chosen end: its control points become the source's, moved so the source's
/// first point falls on the target's; a free far end goes to the source's far end, an end
/// on a pin stays.
pub fn copy_shape(
    doc: &Document,
    source: ObjectId,
    source_reversed: bool,
    target: ObjectId,
    target_reversed: bool,
) -> Result<Vec<Change>, String> {
    let s = doc.get(source).ok_or("No such source path")?;
    let t = doc.get(target).ok_or("No such target path")?;
    let sp = points_from(doc, s, source_reversed);
    if sp.len() < 3 {
        return Err("The source needs at least three points".into());
    }
    let tp = points_from(doc, t, target_reversed);
    let start = *tp.first().ok_or("The target has no points")?;
    let shift = |p: [f64; 3]| [0, 1, 2].map(|k| start[k] + p[k] - sp[0][k]);
    let mut inner: Vec<[f64; 3]> = sp[1..sp.len() - 1].iter().map(|p| shift(*p)).collect();
    if target_reversed {
        inner.reverse();
    }
    let mut out: Vec<Change> = hpa::control_points(doc, target)
        .into_iter()
        .map(|c| Change::Remove(c.id))
        .collect();
    for (k, p) in inner.into_iter().enumerate() {
        let mut c = Object::new(hpa::CONTROL_POINT_CLASS);
        c.parent = Some(target);
        c.props
            .insert_raw(hpa::CP_ORDER_KEY, 0, Value::Int(k as i64));
        for (key, v) in hpa::CP_POSITION_KEYS.iter().zip(p) {
            c.props.insert_raw(key, 0, Value::Dec(v));
        }
        out.push(Change::Insert(c));
    }
    // The far end, when it is free.
    let far = if target_reversed {
        EndSide::A
    } else {
        EndSide::B
    };
    if let End::Free(_) = hpa::end(t, far) {
        let p = shift(*sp.last().expect("three points"));
        let key = hpa::END_AT_KEYS[far.index()];
        out.push(Change::set(
            target,
            key,
            Value::Text(format!("{} {} {}", p[0], p[1], p[2])),
        ));
    }
    Ok(out)
}
