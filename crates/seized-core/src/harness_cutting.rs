//! Cutting planes of harness 3D documents (T10.82; spec HPRJ-069): planes with a direction
//! and a slider from -1 (the scene's minimum along it) to 1 (its maximum), a switch turning
//! their effect on and off without losing them, the three axis planes by default, and a
//! copy in each saved view whose toggle restores them (HPRJ-066). Only objects that allow
//! cutting are cut (by default imported models); the cut keeps what lies below each plane.

use seized_geom::view3d::{Mesh, Vec3, v3};
use serde::{Deserialize, Serialize};

use crate::command::Change;
use crate::object::{Object, ObjectId};
use crate::value::Value;

/// A document's (or a saved view's) cutting planes, as JSON.
pub const PLANES_KEY: &str = "harness_document.cutting_planes";
/// Whether the document's cutting planes cut (Shift+C toggles it).
pub const ON_KEY: &str = "harness_document.cutting_on";
/// A saved view's copy of the planes and switch when it was saved.
pub const VIEW_PLANES_KEY: &str = "layout_view3d_cutting_planes";

/// One plane: its name, unit direction and slider position, -1 to 1.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Plane {
    pub name: String,
    pub normal: [f64; 3],
    pub at: f64,
}

/// The default planes (HPRJ-069): XY, YZ and XZ, each at its maximum, cutting nothing.
pub fn defaults() -> Vec<Plane> {
    [
        ("XY", [0.0, 0.0, 1.0]),
        ("YZ", [1.0, 0.0, 0.0]),
        ("XZ", [0.0, 1.0, 0.0]),
    ]
    .into_iter()
    .map(|(n, d)| Plane {
        name: n.into(),
        normal: d,
        at: 1.0,
    })
    .collect()
}

/// Object `o`'s planes: the stored ones, the defaults before any was stored.
pub fn planes(o: &Object, key: &str) -> Vec<Plane> {
    match o.get(key).and_then(Value::as_text) {
        Some(t) => serde_json::from_str(t).unwrap_or_default(),
        None => defaults(),
    }
}

/// Whether document `o`'s planes cut.
pub fn is_on(o: &Object) -> bool {
    o.get(ON_KEY).and_then(Value::as_bool) == Some(true)
}

pub fn store(id: ObjectId, key: &str, planes: &[Plane]) -> Change {
    Change::set(
        id,
        key,
        Value::Text(serde_json::to_string(planes).expect("planes serialize")),
    )
}

/// A saved view's copy of document `d`'s cutting planes and switch (HPRJ-066).
pub fn view_copy(d: &Object) -> Value {
    Value::Text(serde_json::json!({"on": is_on(d), "planes": planes(d, PLANES_KEY)}).to_string())
}

/// The changes saved view `view` makes to its document's cutting planes when applied
/// (HPRJ-066): its copy, when its Cutting planes toggle is on and it has one.
pub fn view_changes(view: &Object) -> Vec<Change> {
    let Some(document) = view.parent else {
        return Vec::new();
    };
    if !crate::saved_views3d::uses_cutting(view) {
        return Vec::new();
    }
    view.get(VIEW_PLANES_KEY)
        .and_then(Value::as_text)
        .map(|copy| restore(document, copy))
        .unwrap_or_default()
}

/// The changes giving `document` the planes and switch of copy `copy` ([`view_copy`]'s
/// text); none for a text that is no copy.
pub fn restore(document: ObjectId, copy: &str) -> Vec<Change> {
    let Ok(copy) = serde_json::from_str::<serde_json::Value>(copy) else {
        return Vec::new();
    };
    let on = copy.get("on").and_then(serde_json::Value::as_bool) == Some(true);
    let planes: Vec<Plane> = copy
        .get("planes")
        .cloned()
        .and_then(|p| serde_json::from_value(p).ok())
        .unwrap_or_default();
    vec![
        Change::set(document, ON_KEY, Value::Bool(on)),
        store(document, PLANES_KEY, &planes),
    ]
}

/// Add (HPRJ-069): a plane of direction `d` named `name` (a free `Plane n` when empty), at
/// its maximum; refused for a zero direction or a name in use.
pub fn add(planes: &[Plane], name: &str, d: [f64; 3]) -> Result<Vec<Plane>, String> {
    let len = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
    if len.is_nan() || len <= 1e-12 {
        return Err("A cutting plane needs a direction".into());
    }
    let name = match name.trim() {
        "" => (1..)
            .map(|n| format!("Plane {n}"))
            .find(|c| !planes.iter().any(|p| p.name == *c))
            .expect("a free name"),
        n if planes.iter().any(|p| p.name == n) => {
            return Err(format!("There is a cutting plane named {n} already"));
        }
        n => n.to_string(),
    };
    let mut out = planes.to_vec();
    out.push(Plane {
        name,
        normal: d.map(|x| x / len),
        at: 1.0,
    });
    Ok(out)
}

/// Where plane `p`'s slider puts it in a scene of box `lo..hi`: its offset along its
/// direction, from the box's lowest (-1) to its highest (1) extent that way.
pub fn offset(p: &Plane, lo: Vec3, hi: Vec3) -> f64 {
    let n = v3(p.normal[0], p.normal[1], p.normal[2]);
    let (mut min, mut max) = (f64::INFINITY, f64::NEG_INFINITY);
    for x in [lo.x, hi.x] {
        for y in [lo.y, hi.y] {
            for z in [lo.z, hi.z] {
                let d = n.dot(v3(x, y, z));
                min = min.min(d);
                max = max.max(d);
            }
        }
    }
    min + (p.at.clamp(-1.0, 1.0) + 1.0) / 2.0 * (max - min)
}

/// Mesh `m` cut by every plane of `planes` in a scene of box `lo..hi`.
pub fn cut(m: &Mesh, planes: &[Plane], lo: Vec3, hi: Vec3) -> Mesh {
    planes.iter().fold(m.clone(), |acc, p| {
        acc.clipped(v3(p.normal[0], p.normal[1], p.normal[2]), offset(p, lo, hi))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_xy_plane_at_0_2_cuts_a_model_and_defaults_cut_nothing() {
        // HPRJ-069 AC: the XY plane at slider 0.2 cuts the model above 60 % of its height.
        let (lo, hi) = (v3(0.0, 0.0, 0.0), v3(10.0, 10.0, 100.0));
        let model = Mesh::cuboid(lo, hi, [1.0; 4]);
        assert_eq!(
            cut(&model, &defaults(), lo, hi).triangles.len(),
            model.triangles.len()
        );
        let mut planes = defaults();
        planes[0].at = 0.2;
        assert!((offset(&planes[0], lo, hi) - 60.0).abs() < 1e-9);
        let c = cut(&model, &planes, lo, hi);
        assert!(c.positions.iter().all(|p| p.z <= 60.0 + 1e-9));
        let more = add(&planes, "", [0.0, 0.0, -2.0]).unwrap();
        assert_eq!(more[3].name, "Plane 1");
        assert_eq!(more[3].normal, [0.0, 0.0, -1.0]);
        assert!(add(&planes, "XY", [1.0, 0.0, 0.0]).is_err());
        assert!(add(&planes, "", [0.0; 3]).is_err());
    }
}
