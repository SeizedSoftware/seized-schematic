//! Airflow in enclosures (T14.13, ADR-0142; spec MFG-041): the air a placement draws in and
//! blows out, the area a climate control unit reaches with its cold air, and the areas to keep
//! free for the airflow. The data are properties of the placement; the 3D macro of a climate
//! control unit's part brings them.

use seized_geom::model3d::{Quat, Rigid};
use seized_geom::view3d::{Vec3, v3};

use crate::collision3d::stored_bounds;
use crate::object::{Document, Object, ObjectId};
use crate::placement3d as p3;
use crate::thermal::number;

/// The direction air is drawn in from and blown out to: degrees in the plane across the
/// placement's width, 0 straight away from the mounting surface, 90 up.
pub const INTAKE_KEY: &str = "place3d.thermal_design_intake_angle";
pub const DISCHARGE_KEY: &str = "place3d.thermal_design_discharge_angle";
/// How far the air blown out goes, mm. A placement with it is a climate control unit.
pub const REACH_KEY: &str = "place3d.thermal_design_maximum_reach";
/// The area to keep free, from and to along each axis of the placement.
pub const RESERVED_KEYS: [[&str; 2]; 3] = [
    [
        "airflow_specific_reserved_area_x_coordinate_starting_point",
        "airflow_specific_reserved_area_x_coordinate_end_point",
    ],
    [
        "airflow_specific_reserved_area_y_coordinate_starting_point",
        "airflow_specific_reserved_area_y_coordinate_end_point",
    ],
    [
        "airflow_specific_reserved_area_z_coordinate_starting_point",
        "airflow_specific_reserved_area_z_coordinate_end_point",
    ],
];

/// Air entering or leaving a placement, in the scene.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Airflow {
    pub from: Vec3,
    pub to: Vec3,
    pub cold: bool,
}

/// A box in the frame `at` of the scene.
#[derive(Debug, Clone, PartialEq)]
pub struct Zone {
    pub at: Rigid,
    pub min: Vec3,
    pub max: Vec3,
}

fn direction(angle: f64) -> Vec3 {
    let (up, out) = angle.to_radians().sin_cos();
    v3(0.0, up, out)
}

fn is_unit(o: &Object) -> bool {
    number(o, REACH_KEY).is_some_and(|r| r > 0.0)
}

/// The angle under `key` and the placement whose opening it is: an air duct or another
/// accessory on `o` that has one of its own takes over its side of the airflow.
fn opening<'a>(doc: &'a Document, o: &'a Object, key: &str) -> Option<(f64, &'a Object)> {
    let angle = number(o, key)?;
    let on = doc.children(o.id).filter(|c| p3::is_item(c) && !is_unit(c));
    let accessory = on.filter_map(|c| Some((number(c, key)?, c))).next();
    Some(accessory.unwrap_or((angle, o)))
}

/// The airflow of the placements in layout space `space` (MFG-041): what a device draws in is
/// cold and what it blows out warm; a climate control unit does the opposite.
pub fn airflow(doc: &Document, space: ObjectId) -> Vec<Airflow> {
    let items = p3::items_in(doc, space);
    let mut out = Vec::new();
    for o in items {
        // An accessory's openings belong to what it is mounted on.
        let above = o.parent.and_then(|p| doc.get(p));
        let has = |o: &Object, key| number(o, key).is_some();
        for (key, inward) in [(INTAKE_KEY, true), (DISCHARGE_KEY, false)] {
            if !is_unit(o) && above.is_some_and(|a| has(a, key)) {
                continue;
            }
            let Some((angle, at)) = opening(doc, o, key) else {
                continue;
            };
            let Some((lo, hi)) = stored_bounds(doc, at) else {
                continue;
            };
            let (dir, size) = (direction(angle), hi - lo);
            // Out of the box's side: cold air falls, so its opening is the lower half's.
            let cold = inward != is_unit(o);
            let half = if cold { 0.25 } else { 0.75 };
            let middle = v3(
                (lo.x + hi.x) / 2.0,
                lo.y + size.y * half,
                (lo.z + hi.z) / 2.0,
            );
            let leaves = |d: f64, half: f64| {
                if d.abs() < 1e-9 {
                    f64::MAX
                } else {
                    half / d.abs()
                }
            };
            let to_top = if dir.y > 0.0 {
                hi.y - middle.y
            } else {
                middle.y - lo.y
            };
            let edge = leaves(dir.y, to_top).min(leaves(dir.z, size.z / 2.0));
            let length = size.x.max(size.y).max(size.z).clamp(100.0, 400.0);
            let near = middle + dir * edge;
            let far = near + dir * length;
            let w = p3::world(doc, at);
            let (from, to) = if inward { (far, near) } else { (near, far) };
            out.push(Airflow {
                from: w.apply(from),
                to: w.apply(to),
                cold,
            });
        }
    }
    out
}

/// Where the cold air of climate control unit `o` reaches (MFG-041): its body moved along the
/// direction it blows to.
pub fn cooled(doc: &Document, o: &Object) -> Option<Zone> {
    let reach = number(o, REACH_KEY).filter(|r| *r > 0.0)?;
    let (angle, at) = opening(doc, o, DISCHARGE_KEY)?;
    let (lo, hi) = stored_bounds(doc, at)?;
    // A frame with its Z along the air.
    let turn = Quat::axis_angle(v3(1.0, 0.0, 0.0), -angle);
    let back = Quat::axis_angle(v3(1.0, 0.0, 0.0), angle);
    let corners = [lo.y, hi.y].map(|y| [lo.z, hi.z].map(|z| back.rotate(v3(0.0, y, z))));
    let all = corners.iter().flatten();
    let across = all.clone().map(|p| p.y);
    let front = all.map(|p| p.z).fold(f64::MIN, f64::max);
    let frame = Rigid {
        translation: Vec3::default(),
        rotation: turn,
    };
    Some(Zone {
        at: p3::world(doc, at).then_inner(&frame),
        min: v3(lo.x, across.clone().fold(f64::MAX, f64::min), front),
        max: v3(hi.x, across.fold(f64::MIN, f64::max), front + reach),
    })
}

/// The area to keep free for the airflow of `o` (MFG-041).
pub fn reserved(doc: &Document, o: &Object) -> Option<Zone> {
    let range = |[from, to]: [&str; 2]| {
        let (a, b) = (number(o, from).unwrap_or(0.0), number(o, to).unwrap_or(0.0));
        (a.min(b), a.max(b))
    };
    let [x, y, z] = RESERVED_KEYS.map(range);
    let any = [x, y, z].iter().all(|(a, b)| b - a > 1e-9);
    any.then(|| Zone {
        at: p3::world(doc, o),
        min: v3(x.0, y.0, z.0),
        max: v3(x.1, y.1, z.1),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Change;
    use crate::value::Value;

    fn set(p: &mut crate::route3d::tests::P, id: ObjectId, key: &str, v: f64) {
        let value = if key == REACH_KEY {
            Value::Coord
        } else {
            Value::Dec
        };
        p.s.commit("v", vec![Change::set(id, key, value(v))])
            .unwrap();
    }

    #[test]
    fn a_device_warms_the_air_and_a_climate_unit_cools_it() {
        // MFG-041: cold blue in and warm red out of a device; a unit with a reach draws warm
        // air in and blows cold air as far as it reaches.
        let mut p = crate::route3d::tests::P::new();
        let id = p.s.doc.get(p.surface).unwrap().parent.unwrap();
        set(&mut p, id, INTAKE_KEY, -90.0);
        set(&mut p, id, DISCHARGE_KEY, 90.0);
        let doc = &p.s.doc;
        let flow = airflow(doc, p.space);
        assert_eq!(flow.len(), 2);
        assert!(flow[0].cold && !flow[1].cold);
        assert!(cooled(doc, doc.get(id).unwrap()).is_none());
        set(&mut p, id, REACH_KEY, 500.0);
        set(&mut p, id, DISCHARGE_KEY, 0.0);
        let doc = &p.s.doc;
        let flow = airflow(doc, p.space);
        assert!(!flow[0].cold && flow[1].cold);
        let o = doc.get(id).unwrap();
        let (lo, hi) = stored_bounds(doc, o).unwrap();
        let z = cooled(doc, o).unwrap();
        assert!((z.min - v3(lo.x, lo.y, hi.z)).length() < 1e-6, "{z:?}");
        assert!((z.max - v3(hi.x, hi.y, hi.z + 500.0)).length() < 1e-6);
        // Blown up, it reaches above the unit.
        set(&mut p, id, DISCHARGE_KEY, 90.0);
        let doc = &p.s.doc;
        let z = cooled(doc, doc.get(id).unwrap()).unwrap();
        let top = z.at.apply((z.min + z.max) * 0.5);
        let from = p3::world(doc, doc.get(id).unwrap());
        let above = from.inverse().apply(top);
        assert!((above.y - (hi.y + 250.0)).abs() < 1e-6, "{above:?}");
    }

    #[test]
    fn an_area_to_keep_free_has_a_size_in_every_direction() {
        let mut p = crate::route3d::tests::P::new();
        let id = p.s.doc.get(p.surface).unwrap().parent.unwrap();
        for ([from, to], v) in RESERVED_KEYS.into_iter().zip([(0.0, 100.0), (50.0, -50.0)]) {
            set(&mut p, id, from, v.0);
            set(&mut p, id, to, v.1);
        }
        let zone = |p: &crate::route3d::tests::P| reserved(&p.s.doc, p.s.doc.get(id).unwrap());
        assert!(zone(&p).is_none());
        set(&mut p, id, RESERVED_KEYS[2][1], 200.0);
        let z = zone(&p).unwrap();
        assert_eq!((z.min.y, z.max.y, z.max.z), (-50.0, 50.0, 200.0));
    }
}
