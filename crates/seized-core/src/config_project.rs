//! Inserting into and deleting from projects (T11.14, ADR-0190; spec ECM-017, ECM-023,
//! ECU-063, ECU-065, ECU-077, ECU-084): creating an instance with a free name and its
//! extension points, a new project with its libraries and instances, deleting a class with
//! its project components, and the static (explicit) variant update.

use crate::command::{Change, apply_raw};
use crate::config_component as cc;
use crate::config_extension as ce;
use crate::config_model::{self as cm, AssemblyKind};
use crate::object::{Document, ObjectId};
use crate::value::Value;

/// A project whose variants follow an explicit update (ECM-023, ECU-084).
pub const STATIC_KEY: &str = "config_assembly.static_variants";
/// In such a project: whether the component was switched off at the last update.
pub const OFF_KEY: &str = "config_instance.switched_off";

/// `name`, or `name_1`, `name_2`, … when `parent` holds a component of that name (ECU-065).
pub fn free_name(doc: &Document, parent: ObjectId, name: &str) -> String {
    let taken = |n: &str| {
        doc.children(parent)
            .any(|o| o.class == cc::INSTANCE_CLASS && cm::name(o) == n)
    };
    if !taken(name) {
        return name.to_string();
    }
    (1..)
        .map(|k| format!("{name}_{k}"))
        .find(|n| !taken(n))
        .expect("a free name")
}

/// Create instance (ECU-065): class `class` as `name` (made distinct when taken) under
/// `parent`, into `placeholder` when given; with `extensions`, the new component's extension
/// points filled at once (ECM-017: a drop evaluates them).
pub fn create_instance(
    doc: &Document,
    class: &str,
    parent: ObjectId,
    name: &str,
    placeholder: Option<&str>,
    extensions: bool,
) -> Result<(ObjectId, Vec<Change>), String> {
    let name = free_name(doc, parent, name.trim());
    let (id, mut cs) = cc::instantiate(doc, parent, class, &name, placeholder)?;
    if extensions {
        let mut work = doc.clone();
        apply_raw(&mut work, cs.clone());
        let u = ce::update(&work, id, None, ce::Levels::All, false)?;
        cs.extend(u.changes);
    }
    Ok((id, cs))
}

/// New project (ECU-077): `name` importing `libraries`, with an instance of each of
/// `components` (absolute class names) on its root.
pub fn new_project(
    doc: &Document,
    name: &str,
    libraries: &[String],
    components: &[String],
) -> Result<(ObjectId, Vec<Change>), String> {
    let (p, mut cs) = cm::add_assembly(doc, AssemblyKind::Project, name, libraries)?;
    let mut work = doc.clone();
    apply_raw(&mut work, cs.clone());
    let root = cm::mechatronic_root_of(&work, p).ok_or("The project has no root")?;
    for c in components {
        let base = c.rsplit('.').next().unwrap_or(c);
        let (_, more) = create_instance(&work, c, root, base, None, false)?;
        apply_raw(&mut work, more.clone());
        cs.extend(more);
    }
    Ok((p, cs))
}

/// Deleting a class (ECM-017): it with everything below it and every project component of
/// it; refused while another class derives from it or installs it.
pub fn delete_class(doc: &Document, class: ObjectId) -> Result<Vec<Change>, String> {
    let c = doc
        .get(class)
        .filter(|o| o.class == cc::CLASS_CLASS)
        .ok_or("No such class")?;
    let name = cm::absolute_name(doc, c.id);
    let mut users: Vec<String> = doc
        .of_class(cc::CLASS_CLASS)
        .filter(|o| o.id != class && o.text(cc::SUPER_KEY) == name)
        .map(|o| cm::absolute_name(doc, o.id))
        .collect();
    users.extend(
        doc.of_class(cc::INSTALLED_CLASS)
            .filter(|o| o.text(cc::OF_KEY) == name)
            .filter_map(|o| o.parent)
            .map(|p| cm::absolute_name(doc, p)),
    );
    users.sort();
    users.dedup();
    if !users.is_empty() {
        return Err(format!(
            "{name} is used by {}; delete those first",
            users.join(", ")
        ));
    }
    let mut out = Vec::new();
    // Project components of the class, outermost first, each once.
    let instances: Vec<ObjectId> = doc
        .of_class(cc::INSTANCE_CLASS)
        .filter(|o| o.text(cc::OF_KEY) == name)
        .filter(|o| {
            !std::iter::successors(o.parent, |p| doc.get(*p).and_then(|x| x.parent)).any(|a| {
                doc.get(a)
                    .is_some_and(|x| x.class == cc::INSTANCE_CLASS && x.text(cc::OF_KEY) == name)
            })
        })
        .map(|o| o.id)
        .collect();
    for i in instances {
        out.extend(cc::remove_instance(doc, i));
    }
    out.extend(cc::remove_instance(doc, class));
    Ok(out)
}

/// The project assembly `id` lies in, if it is one.
fn project_of(doc: &Document, id: ObjectId) -> Option<ObjectId> {
    cm::assembly_of(doc, id)
        .filter(|a| cm::kind(a) == Some(AssemblyKind::Project))
        .map(|a| a.id)
}

/// Whether the project of `id` uses the explicit variant update (ECM-023).
pub fn is_static(doc: &Document, id: ObjectId) -> bool {
    project_of(doc, id)
        .and_then(|p| doc.get(p))
        .and_then(|p| p.get(STATIC_KEY))
        .and_then(Value::as_bool)
        == Some(true)
}

/// Switches project `project` to or from the explicit variant update.
pub fn set_static(project: ObjectId, on: bool) -> Change {
    Change::set(project, STATIC_KEY, Value::Bool(on))
}

/// The project components of `project` and their disablers' current results.
fn evaluated(doc: &Document, project: ObjectId) -> Vec<(ObjectId, bool, bool)> {
    let mut out = Vec::new();
    for o in doc.of_class(cc::INSTANCE_CLASS) {
        if project_of(doc, o.id) != Some(project) {
            continue;
        }
        let off_now = !cc::disabler_result(doc, o.id).0;
        let stored = o.get(OFF_KEY).and_then(Value::as_bool) == Some(true);
        out.push((o.id, stored, off_now));
    }
    out
}

/// Whether a static project's stored variants differ from its disablers (ECU-084).
pub fn outdated(doc: &Document, project: ObjectId) -> bool {
    evaluated(doc, project)
        .iter()
        .any(|(_, stored, now)| stored != now)
}

/// Update static disabler (ECU-084): every component of `project` stores its disabler's
/// current result. Refused for a project without the explicit variant update.
pub fn update_variants(doc: &Document, project: ObjectId) -> Result<Vec<Change>, String> {
    let p = doc.get(project).ok_or("No such project")?;
    if p.get(STATIC_KEY).and_then(Value::as_bool) != Some(true) {
        return Err(format!(
            "{} does not use the explicit variant update",
            cm::name(p)
        ));
    }
    Ok(evaluated(doc, project)
        .into_iter()
        .filter(|(_, stored, now)| stored != now)
        .map(|(id, _, now)| Change::set(id, OFF_KEY, Value::Bool(now)))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config_component::Datum;

    struct M {
        doc: Document,
        lib: ObjectId,
        motor: ObjectId,
    }

    fn model() -> M {
        let mut doc = Document::new();
        doc.insert(cm::new_model());
        let (lib, cs) =
            cm::add_assembly(&doc, AssemblyKind::Library, "L", &["Base".into()]).unwrap();
        apply_raw(&mut doc, cs);
        let (motor, c) = cc::add_class(&doc, lib, "Motor", cc::MECHATRONIC, &[]).unwrap();
        apply_raw(&mut doc, vec![c]);
        apply_raw(&mut doc, cc::set_levels(motor, &["Motor".into()], true));
        let (_, c) = cc::add_parameter(&doc, motor, "On", "Boolean", "", "true").unwrap();
        apply_raw(&mut doc, vec![c]);
        let (_, c) = cc::add_parameter(&doc, motor, "Speed", "Integer", "", "10").unwrap();
        apply_raw(&mut doc, vec![c]);
        M { doc, lib, motor }
    }

    fn project(m: &mut M, name: &str, n: usize) -> ObjectId {
        let comps = vec!["L.Motor".to_string(); n];
        let (p, cs) = new_project(&m.doc, name, &["L".into()], &comps).unwrap();
        apply_raw(&mut m.doc, cs);
        p
    }

    fn instances(m: &M) -> usize {
        m.doc.of_class(cc::INSTANCE_CLASS).count()
    }

    #[test]
    fn new_projects_names_and_deleting_a_class() {
        // ECU-077 AC, ECU-065 AC, ECM-017 AC.
        let mut m = model();
        let p1 = project(&mut m, "P1", 2);
        project(&mut m, "P2", 1);
        let p = m.doc.get(p1).unwrap();
        assert_eq!(cm::imports(p), ["L", "Base"]);
        let root = cm::mechatronic_root_of(&m.doc, p1).unwrap();
        let names: Vec<&str> = m.doc.children(root).map(cm::name).collect();
        assert_eq!(names, ["Motor", "Motor_1"], "a taken name is made distinct");
        let (_, cs) = create_instance(&m.doc, "L.Motor", root, "Motor", None, true).unwrap();
        apply_raw(&mut m.doc, cs);
        assert!(m.doc.children(root).any(|o| cm::name(o) == "Motor_2"));
        assert_eq!(instances(&m), 4);
        // Refused while used; then the class and its components in both projects go.
        let (sub, c) = cc::add_class(&m.doc, m.lib, "BigMotor", "L.Motor", &[]).unwrap();
        apply_raw(&mut m.doc, vec![c]);
        assert!(
            delete_class(&m.doc, m.motor)
                .unwrap_err()
                .contains("L.BigMotor")
        );
        apply_raw(&mut m.doc, vec![Change::Remove(sub)]);
        let cs = delete_class(&m.doc, m.motor).unwrap();
        apply_raw(&mut m.doc, cs);
        assert_eq!(instances(&m), 0);
        assert!(cc::class_named(&m.doc, "L.Motor").is_none());
    }

    #[test]
    fn clearing_values_restores_the_library_defaults() {
        // ECU-063 AC.
        let mut m = model();
        let p = project(&mut m, "P", 1);
        let root = cm::mechatronic_root_of(&m.doc, p).unwrap();
        let motor = m.doc.children(root).next().unwrap().id;
        let c = cc::set_value(&m.doc, motor, "Speed", &Datum::Int(99)).unwrap();
        apply_raw(&mut m.doc, vec![c]);
        let cs =
            crate::config_param_def::set_project_formula(&m.doc, motor, "On", "=false").unwrap();
        apply_raw(&mut m.doc, cs);
        assert_eq!(cc::value(&m.doc, motor, "Speed"), Ok(Datum::Int(99)));
        let cs = crate::config_param_def::clear_values(&m.doc, root);
        apply_raw(&mut m.doc, cs);
        assert_eq!(cc::value(&m.doc, motor, "Speed"), Ok(Datum::Int(10)));
        assert_eq!(cc::value(&m.doc, motor, "On"), Ok(Datum::Bool(true)));
    }

    #[test]
    fn a_static_project_follows_its_disablers_only_on_update() {
        // ECU-084 AC, ECM-023 (static mode).
        let mut m = model();
        let p = project(&mut m, "P", 1);
        let root = cm::mechatronic_root_of(&m.doc, p).unwrap();
        let outer = m.doc.children(root).next().unwrap().id;
        let (inner, cs) = create_instance(&m.doc, "L.Motor", outer, "Inner", None, false).unwrap();
        apply_raw(&mut m.doc, cs);
        let c = cc::set_disabler(&m.doc, inner, "=not mc.$On").unwrap();
        apply_raw(&mut m.doc, vec![c]);
        assert!(update_variants(&m.doc, p).is_err(), "not a static project");
        apply_raw(&mut m.doc, vec![set_static(p, true)]);
        let c = cc::set_value(&m.doc, outer, "On", &Datum::Bool(false)).unwrap();
        apply_raw(&mut m.doc, vec![c]);
        // The disabler says off, but the project is not updated yet.
        assert!(cc::is_enabled(&m.doc, inner).0);
        assert!(outdated(&m.doc, p));
        let cs = update_variants(&m.doc, p).unwrap();
        apply_raw(&mut m.doc, cs);
        assert!(!cc::is_enabled(&m.doc, inner).0);
        assert!(!outdated(&m.doc, p));
        assert_eq!(cc::structure(&m.doc, root), [outer]);
    }
}
