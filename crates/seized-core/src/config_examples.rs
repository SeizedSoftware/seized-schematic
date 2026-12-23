//! The configurator tutorial's feeder (T11.9; spec ECT-010, ECT-012, ECT-013, ECT-014,
//! ECT-016, ECT-017, ECM-023), built as a sample model and used as the fixture of the
//! acceptance tests. A feeder takes workpieces from a magazine, optionally inspects their
//! position and optionally rejects defective parts.
//!
//! * `T_Architecture`: the abstract level components Station (the only top level),
//!   FunctionGroup, FunctionUnit, Actuator and Sensor, each with its image.
//! * `T_Mechatronic`: the concrete components in one unit per level, the position sensor
//!   abstract with an optical and an inductive variant, the installed components of the
//!   maximum configuration, the option parameters and the disablers they drive.
//!
//! The spec's level table gives actuators no sublevel, yet its installed components put two
//! valves into the cylinder; actuators therefore permit actuators here.

use crate::command::{Change, apply_raw};
use crate::config_component as cc;
use crate::config_model::{self as cm, AssemblyKind};
use crate::object::{Document, ObjectId};

pub const ARCHITECTURE: &str = "T_Architecture";
pub const MECHATRONIC: &str = "T_Mechatronic";

/// The option on the feeder: whether it inspects (and so discards).
pub const INSPECT_OPTION: &str = "InspectAvailable";

/// The demo model's initial form on the feeder (ECA-001, ECA-005): what a new installation and
/// the web configurator show first.
pub const DEMO_FORM: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<uis><form id="start" title="Feeder">
  <label>Configure the feeder station.</label>
  <input type="toggle" id="Inspection" text="With an inspection unit"
         receiver="parameter('InspectAvailable')"/>
</form></uis>"#;

/// A working copy the steps are applied to, and the changes they made.
struct Build {
    doc: Document,
    changes: Vec<Change>,
}

impl Build {
    fn apply(&mut self, cs: Vec<Change>) {
        apply_raw(&mut self.doc, cs.clone());
        self.changes.extend(cs);
    }

    fn class(&mut self, unit: ObjectId, name: &str, sup: &str) -> Result<ObjectId, String> {
        let (id, c) = cc::add_class(&self.doc, unit, name, sup, &[])?;
        self.apply(vec![c]);
        Ok(id)
    }

    fn unit(&mut self, parent: ObjectId, name: &str) -> Result<ObjectId, String> {
        let (id, cs) = cm::add_unit(&self.doc, parent, name, "")?;
        self.apply(cs);
        Ok(id)
    }

    fn param(&mut self, class: ObjectId, name: &str, default: &str) -> Result<(), String> {
        let (_, c) = cc::add_parameter(&self.doc, class, name, "Boolean", "", default)?;
        self.apply(vec![c]);
        Ok(())
    }

    /// Installs `of` as `name` in `class`, with disabler `disabler` when not empty.
    fn install(
        &mut self,
        class: ObjectId,
        name: &str,
        of: &str,
        disabler: &str,
    ) -> Result<ObjectId, String> {
        let (id, c) = cc::add_installed(&self.doc, class, name, of)?;
        self.apply(vec![c]);
        if !disabler.is_empty() {
            let c = cc::set_disabler(&self.doc, id, disabler)?;
            self.apply(vec![c]);
        }
        Ok(id)
    }

    fn value(&mut self, installed: ObjectId, name: &str, text: &str) -> Result<(), String> {
        let c = cc::set_installed_value(&self.doc, installed, name, text)?;
        self.apply(vec![c]);
        Ok(())
    }
}

/// The changes adding the feeder's two libraries to model `doc` (which must hold no library
/// of those names).
pub fn feeder(doc: &Document) -> Result<Vec<Change>, String> {
    let mut b = Build {
        doc: doc.clone(),
        changes: Vec::new(),
    };
    // ECT-012: the architecture library.
    let (arch, cs) = cm::add_assembly(
        &b.doc,
        AssemblyKind::Library,
        ARCHITECTURE,
        &["Base".into()],
    )?;
    b.apply(cs);
    let levels = b.unit(arch, "LevelComponents")?;
    for (name, image, top, sub) in [
        ("Station", "station.png", true, &["FunctionGroup"][..]),
        (
            "FunctionGroup",
            "function_group.png",
            false,
            &["FunctionUnit"][..],
        ),
        (
            "FunctionUnit",
            "function_unit.png",
            false,
            &["Actuator", "Sensor"][..],
        ),
        ("Actuator", "actuator.png", false, &["Actuator"][..]),
        ("Sensor", "sensor.png", false, &[][..]),
    ] {
        let id = b.class(levels, name, cc::MECHATRONIC)?;
        let sub: Vec<String> = sub.iter().map(|s| (*s).to_string()).collect();
        b.apply(cc::set_levels(id, &sub, top));
        let c = cc::set_image(&b.doc, id, image)?;
        b.apply(vec![c]);
        b.apply(vec![cc::set_abstract(id, true)]);
    }
    let level = |n: &str| format!("{ARCHITECTURE}.LevelComponents.{n}");

    // ECT-013: the mechatronic library, one unit per level.
    let (mech, cs) = cm::add_assembly(
        &b.doc,
        AssemblyKind::Library,
        MECHATRONIC,
        &["Base".into(), ARCHITECTURE.into()],
    )?;
    b.apply(cs);
    let mut ids = std::collections::BTreeMap::new();
    for (unit, lvl, names) in [
        ("Stations", "Station", &["Feeder"][..]),
        (
            "FunctionGroups",
            "FunctionGroup",
            &["Discard", "Insert", "Inspect", "Move", "Store"][..],
        ),
        (
            "FunctionUnits",
            "FunctionUnit",
            &[
                "Axis",
                "Gripper",
                "OrientationInspector",
                "Separator",
                "Stack",
            ][..],
        ),
        ("Actuators", "Actuator", &["Cylinder", "Valve"][..]),
        (
            "Sensors",
            "Sensor",
            &["PositionSensor", "PressureSensor"][..],
        ),
    ] {
        let u = b.unit(mech, unit)?;
        for n in names {
            let id = b.class(u, n, &level(lvl))?;
            ids.insert(*n, (id, format!("{MECHATRONIC}.{unit}.{n}")));
        }
        if unit == "Sensors" {
            let base = ids["PositionSensor"].1.clone();
            for n in ["PositionSensorOptical", "PositionSensorInductive"] {
                let id = b.class(u, n, &base)?;
                ids.insert(n, (id, format!("{MECHATRONIC}.{unit}.{n}")));
            }
        }
    }
    let id = |n: &str| ids[n].0;
    let name = |n: &str| ids[n].1.clone();
    b.apply(vec![cc::set_abstract(id("PositionSensor"), true)]);

    // ECT-017: the option parameters.
    b.param(id("Feeder"), INSPECT_OPTION, "false")?;
    for s in ["Sensor2", "Sensor3", "Sensor4"] {
        b.param(id("Axis"), s, "true")?;
    }
    b.param(id("Cylinder"), "TwoValves", "false")?;

    // ECT-014, ECT-016: the maximum configuration and its disablers.
    let off = format!("=not mc.${INSPECT_OPTION}");
    for (n, of, dis) in [
        ("Discard", "Discard", off.as_str()),
        ("Insert", "Insert", ""),
        ("Inspect", "Inspect", off.as_str()),
        ("Move", "Move", ""),
        ("Store", "Store", ""),
    ] {
        b.install(id("Feeder"), n, &name(of), dis)?;
    }
    b.install(id("Insert"), "Separator", &name("Separator"), "")?;
    b.install(id("Insert"), "Stack", &name("Stack"), "")?;
    b.install(
        id("Inspect"),
        "OrientationInspector",
        &name("OrientationInspector"),
        "",
    )?;
    let x = b.install(id("Move"), "X_Axis", &name("Axis"), "")?;
    let y = b.install(id("Move"), "Y_Axis", &name("Axis"), "")?;
    b.install(id("Move"), "Gripper", &name("Gripper"), "")?;
    b.install(id("Axis"), "Cylinder", &name("Cylinder"), "")?;
    b.install(id("Axis"), "Valve", &name("Valve"), "")?;
    b.install(
        id("Axis"),
        "Position_1",
        &name("PositionSensorInductive"),
        "",
    )?;
    for k in 2..=4 {
        b.install(
            id("Axis"),
            &format!("Position_{k}"),
            &name("PositionSensorInductive"),
            &format!("=not mc.$Sensor{k}"),
        )?;
    }
    b.install(id("Gripper"), "Valve", &name("Valve"), "")?;
    b.install(id("Gripper"), "PressureSensor", &name("PressureSensor"), "")?;
    for holder in ["OrientationInspector", "Stack"] {
        b.install(
            id(holder),
            "PositionSensor",
            &name("PositionSensorOptical"),
            "",
        )?;
    }
    b.install(id("Separator"), "Cylinder", &name("Cylinder"), "")?;
    b.install(id("Separator"), "Valve", &name("Valve"), "")?;
    for k in 1..=2 {
        b.install(
            id("Separator"),
            &format!("Position_{k}"),
            &name("PositionSensorInductive"),
            "",
        )?;
    }
    b.install(id("Cylinder"), "Valve_1", &name("Valve"), "")?;
    b.install(
        id("Cylinder"),
        "Valve_2",
        &name("Valve"),
        "=not mc.$TwoValves",
    )?;
    // ECT-017: Y_Axis keeps one sensor; X_Axis's second and third follow the root's option.
    for s in ["Sensor2", "Sensor3", "Sensor4"] {
        b.value(y, s, "false")?;
    }
    for s in ["Sensor2", "Sensor3"] {
        b.value(x, s, &format!("=mroot.${INSPECT_OPTION}"))?;
    }
    Ok(b.changes)
}

/// The absolute name of feeder class `name` (`Feeder`, `Axis`, …) in `T_Mechatronic`.
pub fn class_name(doc: &Document, name: &str) -> Option<String> {
    doc.of_class(cc::CLASS_CLASS)
        .find(|c| {
            cm::name(c) == name
                && cm::assembly_of(doc, c.id).is_some_and(|a| cm::name(a) == MECHATRONIC)
        })
        .map(|c| cm::absolute_name(doc, c.id))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config_component::Datum;
    use std::collections::BTreeSet;

    struct Fixture {
        doc: Document,
        root: ObjectId,
    }

    fn fixture() -> Fixture {
        let mut doc = Document::new();
        doc.insert(cm::new_model());
        let cs = feeder(&doc).unwrap();
        apply_raw(&mut doc, cs);
        let (p, cs) = cm::add_assembly(
            &doc,
            AssemblyKind::Project,
            "Plant",
            &[ARCHITECTURE.into(), MECHATRONIC.into()],
        )
        .unwrap();
        apply_raw(&mut doc, cs);
        let root = cm::mechatronic_root_of(&doc, p).unwrap();
        Fixture { doc, root }
    }

    fn instantiate(f: &mut Fixture) -> ObjectId {
        let feeder = class_name(&f.doc, "Feeder").unwrap();
        let (id, cs) = cc::instantiate(&f.doc, f.root, &feeder, "Feeder1", None).unwrap();
        apply_raw(&mut f.doc, cs);
        id
    }

    /// The enabled structure below the feeder as paths relative to it.
    fn tree(f: &Fixture, feeder: ObjectId) -> BTreeSet<String> {
        let base = cm::absolute_name(&f.doc, feeder);
        cc::structure(&f.doc, feeder)
            .into_iter()
            .map(|i| cm::absolute_name(&f.doc, i)[base.len() + 1..].to_string())
            .collect()
    }

    fn set_option(f: &mut Fixture, feeder: ObjectId, on: bool) {
        let c = cc::set_value(&f.doc, feeder, INSPECT_OPTION, &Datum::Bool(on)).unwrap();
        apply_raw(&mut f.doc, vec![c]);
    }

    #[test]
    fn the_architecture_and_the_variants() {
        // ECT-012 AC, ECT-013 AC.
        let f = fixture();
        let levels: Vec<&crate::object::Object> = f
            .doc
            .of_class(cc::CLASS_CLASS)
            .filter(|c| cm::assembly_of(&f.doc, c.id).is_some_and(|a| cm::name(a) == ARCHITECTURE))
            .collect();
        assert_eq!(levels.len(), 5);
        let tops: Vec<&str> = levels
            .iter()
            .filter(|c| c.get(cc::TOP_KEY).and_then(crate::value::Value::as_bool) == Some(true))
            .map(|c| cm::name(c))
            .collect();
        assert_eq!(tops, ["Station"]);
        let class = |n: &str| cc::class_named(&f.doc, &class_name(&f.doc, n).unwrap()).unwrap();
        for v in ["PositionSensorOptical", "PositionSensorInductive"] {
            assert_eq!(cc::image_of(&f.doc, class(v)), Some("sensor.png"));
            assert!(cc::instantiable(class(v)));
        }
        let base = class("PositionSensor");
        assert!(!cc::instantiable(base));
        let e = cc::instantiate(
            &f.doc,
            f.root,
            &class_name(&f.doc, "PositionSensor").unwrap(),
            "S",
            None,
        );
        assert!(e.unwrap_err().contains("abstract"));
        // Images are set on architecture components only.
        assert!(cc::set_image(&f.doc, base.id, "x.png").is_err());
    }

    #[test]
    fn the_feeder_instantiates_whole_and_its_option_drives_the_variants() {
        // ECT-010 AC, ECT-014 AC, ECT-016 AC, ECT-017 AC, ECM-023 AC.
        let mut f = fixture();
        let feeder = instantiate(&mut f);
        // Maximum configuration: every installed component is there, names unique per parent.
        let all: Vec<ObjectId> = f
            .doc
            .iter()
            .filter(|o| o.class == cc::INSTANCE_CLASS)
            .map(|o| o.id)
            .collect();
        let names: BTreeSet<String> = all.iter().map(|i| cm::absolute_name(&f.doc, *i)).collect();
        assert_eq!(names.len(), all.len(), "unique names");
        // Feeder 1, Discard 1, Store 1; Insert 10 (Separator 7 with its cylinder's two
        // valves, Stack 2); Inspect 3; Move 22 (two axes of 9, Gripper 3).
        assert_eq!(all.len(), 38, "the full tree with one drop");
        // Option false (the default): no inspection, no discard; Y_Axis keeps one sensor,
        // X_Axis keeps Position_1 and Position_4.
        let groups = |t: &BTreeSet<String>| -> Vec<String> {
            t.iter().filter(|p| !p.contains('.')).cloned().collect()
        };
        let off = tree(&f, feeder);
        assert_eq!(groups(&off), ["Insert", "Move", "Store"]);
        let axis = |t: &BTreeSet<String>, a: &str| -> Vec<String> {
            t.iter()
                .filter_map(|p| p.strip_prefix(&format!("Move.{a}.Position_")))
                .map(String::from)
                .collect()
        };
        assert_eq!(axis(&off, "X_Axis"), ["1", "4"]);
        assert_eq!(axis(&off, "Y_Axis"), ["1"]);
        assert!(
            !off.iter().any(|p| p.ends_with("Valve_2")),
            "one valve by default"
        );
        // ECT-017 AC: toggling the option flips Inspect, Discard and X_Axis Position_2/3.
        set_option(&mut f, feeder, true);
        let on = tree(&f, feeder);
        assert_eq!(
            groups(&on),
            ["Discard", "Insert", "Inspect", "Move", "Store"]
        );
        assert_eq!(axis(&on, "X_Axis"), ["1", "2", "3", "4"]);
        assert_eq!(axis(&on, "Y_Axis"), ["1"]);
        assert!(on.contains("Inspect.OrientationInspector.PositionSensor"));
        set_option(&mut f, feeder, false);
        assert_eq!(tree(&f, feeder), off);
        // ECT-016 AC: a constant disabler on a project component switches it off.
        let store = f
            .doc
            .children(feeder)
            .find(|o| cm::name(o) == "Store")
            .unwrap()
            .id;
        let c = cc::set_disabler(&f.doc, store, "true").unwrap();
        apply_raw(&mut f.doc, vec![c]);
        assert_eq!(groups(&tree(&f, feeder)), ["Insert", "Move"]);
    }

    #[test]
    fn derived_components_inherit_and_nested_installs_come_whole() {
        // ECM-008 AC, ECM-011 AC, ECT-014 (numeric suffixes).
        let mut f = fixture();
        let feeder = class_name(&f.doc, "Feeder").unwrap();
        let stations = cm::assembly_of(&f.doc, cc::class_named(&f.doc, &feeder).unwrap().id)
            .unwrap()
            .id;
        let unit = f
            .doc
            .children(stations)
            .find(|o| cm::name(o) == "Stations")
            .unwrap()
            .id;
        let (big, c) = cc::add_class(&f.doc, unit, "BigFeeder", &feeder, &[]).unwrap();
        apply_raw(&mut f.doc, vec![c]);
        let big_class = f.doc.get(big).unwrap();
        // The level configuration, image and installed components come from its ancestors.
        assert_eq!(
            cc::level_of(&f.doc, big_class).map(cm::name),
            Some("Station")
        );
        assert_eq!(cc::image_of(&f.doc, big_class), Some("station.png"));
        assert_eq!(cc::installed(&f.doc, big_class).len(), 5);
        let name = cm::absolute_name(&f.doc, big);
        let (b1, cs) = cc::instantiate(&f.doc, f.root, &name, "Big1", None).expect("top level");
        apply_raw(&mut f.doc, cs);
        // An axis has six installed children; with every sensor on, all six are there.
        let c = cc::set_value(&f.doc, b1, INSPECT_OPTION, &Datum::Bool(true)).unwrap();
        apply_raw(&mut f.doc, vec![c]);
        let x = cc::structure(&f.doc, b1)
            .into_iter()
            .find(|i| cm::absolute_name(&f.doc, *i).ends_with("Move.X_Axis"))
            .unwrap();
        let kids: Vec<&str> = cc::structure(&f.doc, x)
            .into_iter()
            .filter(|i| f.doc.get(*i).and_then(|o| o.parent) == Some(x))
            .map(|i| cm::name(f.doc.get(i).unwrap()))
            .collect();
        assert_eq!(
            kids,
            [
                "Cylinder",
                "Position_1",
                "Position_2",
                "Position_3",
                "Position_4",
                "Valve"
            ]
        );
        // A repeated install gets a numeric suffix.
        let axis = cc::class_named(&f.doc, &class_name(&f.doc, "Axis").unwrap())
            .unwrap()
            .id;
        assert_eq!(cc::free_installed_name(&f.doc, axis, "Valve"), "Valve_1");
        assert_eq!(cc::free_installed_name(&f.doc, axis, "Brake"), "Brake");
        // Values on an installed component are listed and removed with an empty text.
        let move_class = cc::class_named(&f.doc, &class_name(&f.doc, "Move").unwrap()).unwrap();
        let y = cc::installed(&f.doc, move_class)
            .into_iter()
            .find(|i| cm::name(i) == "Y_Axis")
            .unwrap()
            .id;
        assert_eq!(cc::installed_values(&f.doc, y).len(), 3);
        let c = cc::set_installed_value(&f.doc, y, "Sensor4", "").unwrap();
        apply_raw(&mut f.doc, vec![c]);
        assert_eq!(cc::installed_values(&f.doc, y).len(), 2);
        let cs = cc::remove_installed(&f.doc, y).unwrap();
        assert_eq!(cs.len(), 3, "its two values and itself");
    }
}
