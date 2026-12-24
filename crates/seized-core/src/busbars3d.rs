//! Busbar systems (P3D-017): poles and the supports that hold them, placed in one step; each
//! pole is an item of its own that devices are placed on.

use seized_geom::model3d::{Model, Quat, Rigid};
use seized_geom::view3d::v3;

use crate::command::Change;
use crate::devices3d::{delete_with_subordinates, number};
use crate::function;
use crate::logic3d::{self as lg, Kind};
use crate::mechanics3d::{self as m3, Store};
use crate::object::{Document, Object, ObjectId};
use crate::placement3d as p3;
use crate::value::Value;

/// A busbar system's part: "pole" or "support" (P3D-017).
pub const BUSBAR_ROLE_KEY: &str = "busbar3d_role";
/// The busbar systems' function definition (FDEF-045).
pub const BUSBAR_SYSTEM_DEFINITION: &str =
    "mechanics/current_distribution/busbar_system/busbar_system/busbar_system";
const BUSBAR_DEFINITION: &str = "mechanics/current_distribution/busbar/rail/busbar";
const SUPPORT_DEFINITION: &str = "mechanics/current_distribution/busbar/support/support";

/// A busbar system's geometry, kept on it so its supports can be changed later (P3D-017):
/// poles, length, spacing, profile width and thickness, support height.
pub const BUSBAR_KEYS: [&str; 6] = [
    "busbar3d_poles",
    "busbar3d_length",
    "busbar3d_spacing",
    "busbar3d_profile_width",
    "busbar3d_profile_thickness",
    "busbar3d_support_height",
];

/// A busbar system's geometry: poles, their spacing and profile, the supports' depth.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Busbars {
    pub poles: u32,
    pub length: f64,
    /// From pole centre to pole centre (mm).
    pub spacing: f64,
    /// A pole's width and thickness (mm).
    pub profile: (f64, f64),
    /// How far the supports hold the poles off the surface (mm).
    pub support_height: f64,
}

/// A busbar support's (holder's) width along the bars (mm).
pub const SUPPORT_WIDTH: f64 = 20.0;

fn support_model(b: &Busbars) -> Model {
    let across = b.spacing * f64::from(b.poles.saturating_sub(1)) + b.profile.0 + 20.0;
    Model::cuboid(
        v3(0.0, 0.0, 0.0),
        v3(SUPPORT_WIDTH, across, b.support_height),
    )
}

/// `count` supports evenly along the length, the first and last at the ends: their starts.
pub fn even_supports(b: &Busbars, count: u32) -> Vec<f64> {
    (0..count)
        .map(|k| {
            if count <= 1 {
                (b.length - SUPPORT_WIDTH) / 2.0
            } else {
                (b.length - SUPPORT_WIDTH) * f64::from(k) / f64::from(count - 1)
            }
        })
        .collect()
}

fn support_frames(b: &Busbars, starts: &[f64]) -> Vec<Rigid> {
    starts
        .iter()
        .map(|x| Rigid {
            translation: v3(*x, -10.0 - b.profile.0 / 2.0, 0.0),
            rotation: Quat::IDENTITY,
        })
        .collect()
}

fn support(system: ObjectId, frame: &Rigid, hash: &str) -> Object {
    let mut o = p3::new_item(system, "Support", hash, frame, SUPPORT_DEFINITION);
    o.props
        .insert_raw(BUSBAR_ROLE_KEY, 0, Value::Text("support".into()));
    o
}

/// A busbar system (P3D-017) on mounting surface `surface` at `start` (surface coordinates,
/// the first pole's start): its poles and `supports` supports in one step, each pole a
/// mounting surface of its own for devices.
pub fn busbar_system(
    surface: &Object,
    start: (f64, f64),
    b: &Busbars,
    supports: u32,
    store: &mut Store<'_>,
) -> Result<(ObjectId, Vec<Change>), String> {
    busbar_system_with(surface, (start, 0.0), b, &even_supports(b, supports), store)
}

/// [`busbar_system`] with its supports starting at `supports` along the bars (ECM-062: holders
/// at offsets from the ends, the rest evenly between), turned by `angle` about its start.
pub fn busbar_system_with(
    surface: &Object,
    (start, angle): ((f64, f64), f64),
    b: &Busbars,
    supports: &[f64],
    store: &mut Store<'_>,
) -> Result<(ObjectId, Vec<Change>), String> {
    if lg::kind(surface) != Some(Kind::MountingSurface) {
        return Err("Place busbar systems on a mounting surface".into());
    }
    if b.poles == 0 || b.length <= 0.0 || b.profile.0 <= 0.0 || b.profile.1 <= 0.0 {
        return Err(
            "The busbar system cannot be computed: poles, length and profile are missing".into(),
        );
    }
    let parent = surface
        .parent
        .ok_or("The mounting surface is not on an item")?;
    let frame = p3::placement(surface).then_inner(&Rigid {
        translation: v3(start.0, start.1, 0.0),
        rotation: Quat::axis_angle(v3(0.0, 0.0, 1.0), angle),
    });
    let mut system = p3::new_item(
        parent,
        "Busbar system",
        "",
        &frame,
        BUSBAR_SYSTEM_DEFINITION,
    );
    for (k, v) in BUSBAR_KEYS.iter().zip([
        f64::from(b.poles),
        b.length,
        b.spacing,
        b.profile.0,
        b.profile.1,
        b.support_height,
    ]) {
        system.props.insert_raw(k, 0, Value::Dec(v));
    }
    let sid = system.id;
    let mut changes = vec![Change::Insert(system)];
    let pole_model = Model::cuboid(v3(0.0, 0.0, 0.0), v3(b.length, b.profile.0, b.profile.1));
    let pole_hash = store(&pole_model)?;
    for k in 0..b.poles {
        let y = b.spacing * f64::from(k) - b.profile.0 / 2.0;
        let t = Rigid {
            translation: v3(0.0, y, b.support_height),
            rotation: Quat::IDENTITY,
        };
        let mut pole = p3::new_item(
            sid,
            &format!("L{}", k + 1),
            &pole_hash,
            &t,
            BUSBAR_DEFINITION,
        );
        pole.props
            .insert_raw(BUSBAR_ROLE_KEY, 0, Value::Text("pole".into()));
        pole.props
            .insert_raw(m3::LENGTH_KEY, 0, Value::Dec(b.length));
        let pid = pole.id;
        changes.push(Change::Insert(pole));
        // Devices go onto the poles (P3D-017).
        changes.push(Change::Insert(lg::mounting_surface(
            pid,
            "Top",
            &Rigid {
                translation: v3(0.0, 0.0, b.profile.1),
                rotation: Quat::IDENTITY,
            },
            &[
                (0.0, 0.0),
                (b.length, 0.0),
                (b.length, b.profile.0),
                (0.0, b.profile.0),
            ],
        )));
    }
    let support_hash = store(&support_model(b))?;
    for f in support_frames(b, supports) {
        changes.push(Change::Insert(support(sid, &f, &support_hash)));
    }
    Ok((sid, changes))
}

/// The geometry busbar system `o` was placed with.
pub fn busbars_of(o: &Object) -> Option<Busbars> {
    let [poles, length, spacing, w, t, h] = BUSBAR_KEYS.map(|k| number(o, k));
    Some(Busbars {
        poles: poles? as u32,
        length: length?,
        spacing: spacing?,
        profile: (w?, t?),
        support_height: h?,
    })
}

/// The supports of busbar system `system`.
pub fn supports(doc: &Document, system: ObjectId) -> Vec<&Object> {
    doc.children(system)
        .filter(|o| o.text(BUSBAR_ROLE_KEY) == "support")
        .collect()
}

/// Changes busbar system `system` to `count` supports (P3D-017: also none), the poles and
/// everything on them kept.
pub fn set_supports(
    doc: &Document,
    system: ObjectId,
    count: u32,
    store: &mut Store<'_>,
) -> Result<Vec<Change>, String> {
    let b = &doc
        .get(system)
        .filter(|o| o.text(function::DEFINITION_KEY) == BUSBAR_SYSTEM_DEFINITION)
        .and_then(busbars_of)
        .ok_or("Select a busbar system")?;
    let mut changes: Vec<Change> = supports(doc, system)
        .iter()
        .flat_map(|o| delete_with_subordinates(doc, o.id))
        .collect();
    let hash = store(&support_model(b))?;
    for f in support_frames(b, &even_supports(b, count)) {
        changes.push(Change::Insert(support(system, &f, &hash)));
    }
    Ok(changes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::devices3d::tests::{function, panel, project, store};
    use crate::devices3d::{ToPlace, place_devices};

    #[test]
    fn a_fourth_support_keeps_the_devices_on_the_poles() {
        // P3D-017 AC: a four-pole system with three supports takes a fourth.
        let (mut s, root, space) = project();
        let mut st = store();
        let (_, surface) = panel(&mut s, space, &mut st);
        let b = Busbars {
            poles: 4,
            length: 500.0,
            spacing: 60.0,
            profile: (30.0, 10.0),
            support_height: 40.0,
        };
        let (system, c) =
            busbar_system(s.doc.get(surface).unwrap(), (50.0, 300.0), &b, 3, &mut st).unwrap();
        s.commit("busbars", c).unwrap();
        assert_eq!(supports(&s.doc, system).len(), 3);
        let poles: Vec<ObjectId> = s
            .doc
            .children(system)
            .filter(|o| o.text(BUSBAR_ROLE_KEY) == "pole")
            .map(|o| o.id)
            .collect();
        assert_eq!(poles.len(), 4);
        // A device on the first pole.
        let pole_top = lg::of_item(&s.doc, poles[0])[0].id;
        let f = function(&mut s, root, "-F1", crate::panel_layout::PLACEMENT);
        let (dev, c) = place_devices(
            &s.doc,
            s.doc.get(pole_top).unwrap(),
            (100.0, 0.0),
            &[ToPlace {
                unit: f.into(),
                size: (18.0, 30.0, 60.0),
                body: None,
                pattern: None,
            }],
            (0.0, m3::DistanceReference::Edges),
            &mut st,
        )
        .unwrap();
        s.commit("device", c).unwrap();
        s.commit(
            "supports",
            set_supports(&s.doc, system, 4, &mut st).unwrap(),
        )
        .unwrap();
        assert_eq!(supports(&s.doc, system).len(), 4);
        assert!(s.doc.get(dev[0]).is_some(), "the device stays");
        assert!(s.doc.get(poles[3]).is_some());
        // The poles sit on the supports.
        let z = p3::world(&s.doc, s.doc.get(poles[0]).unwrap())
            .translation
            .z;
        assert!((z - 43.0).abs() < 1e-9, "{z}");
        assert!(
            busbar_system(
                s.doc.get(surface).unwrap(),
                (0.0, 0.0),
                &Busbars { poles: 0, ..b },
                2,
                &mut st
            )
            .is_err()
        );
    }
}
