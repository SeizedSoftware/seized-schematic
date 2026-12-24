//! Inserting into and deleting from projects (T11.14, ADR-0190; spec ECM-017, ECM-023,
//! ECU-063, ECU-065, ECU-077, ECU-084): creating an instance with a free name and its
//! extension points, a new project with its libraries and instances, deleting a class with
//! its project components, and the static (explicit) variant update.

use crate::command::{Change, apply_raw};
use crate::config_component as cc;
use crate::config_extension as ce;
use crate::config_model::{self as cm, AssemblyKind};
use crate::object::{Document, Object, ObjectId};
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

/// The class a class was copied from: its id, which survives moving and renaming it.
pub const ORIGINAL_KEY: &str = "config_class.original";
/// The original's absolute name, by which one deleted and made again is found.
pub const ORIGINAL_NAME_KEY: &str = "config_class.original_name";

/// The class `c` was copied from, while the model has it.
pub fn original<'d>(doc: &'d Document, c: &Object) -> Option<&'d Object> {
    ObjectId::parse(c.text(ORIGINAL_KEY))
        .and_then(|id| doc.get(id))
        .filter(|o| o.class == cc::CLASS_CLASS)
}

/// A copy of class `class` beside it with all that is in it, under a free name, remembering
/// its original (ECM-020).
pub fn copy_class(doc: &Document, class: ObjectId) -> Result<(ObjectId, Vec<Change>), String> {
    let c = doc
        .get(class)
        .filter(|o| o.class == cc::CLASS_CLASS)
        .ok_or("No such class")?;
    let parent = c.parent.ok_or("No such class")?;
    let name = (1..)
        .map(|n| format!("{}_{n}", cm::name(c)))
        .find(|n| !doc.children(parent).any(|o| cm::name(o) == n))
        .expect("a free name");
    let mut out = Vec::new();
    let mut top = None;
    let mut todo = vec![(c, parent)];
    while let Some((o, below)) = todo.pop() {
        let mut copy = Object::new(&o.class);
        copy.props = o.props.clone();
        copy.parent = Some(below);
        if o.id == class {
            top = Some(copy.id);
            for (key, text) in [
                (cm::NAME_KEY, name.clone()),
                (ORIGINAL_KEY, class.to_string()),
                (ORIGINAL_NAME_KEY, cm::absolute_name(doc, class)),
            ] {
                copy.props.insert_raw(key, 0, Value::Text(text));
            }
        }
        todo.extend(doc.children(o.id).map(|k| (k, copy.id)));
        out.push(Change::Insert(copy));
    }
    Ok((top.expect("the class itself"), out))
}

/// Maintain copy sources (ECM-020): each copy's note of its original made current. The note is
/// the original's id; an original deleted and made again under its name is taken up again, and
/// a note of a class that is gone is dropped.
pub fn maintain_copy_sources(doc: &Document) -> Vec<Change> {
    let mut out = Vec::new();
    for c in doc.of_class(cc::CLASS_CLASS) {
        if c.text(ORIGINAL_KEY).is_empty() {
            continue;
        }
        let source = original(doc, c)
            .or_else(|| cc::class_named(doc, c.text(ORIGINAL_NAME_KEY)))
            .map(|o| (o.id.to_string(), cm::absolute_name(doc, o.id)));
        let (id, name) = source.unzip();
        for (key, new) in [(ORIGINAL_KEY, id), (ORIGINAL_NAME_KEY, name)] {
            if c.text(key) != new.as_deref().unwrap_or_default() {
                out.push(Change::SetProp {
                    id: c.id,
                    key: key.into(),
                    slot: 0,
                    value: new.map(Value::Text),
                });
            }
        }
    }
    out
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
        .is_some_and(|p| match p.get(STATIC_KEY).and_then(Value::as_bool) {
            Some(own) => own,
            None => {
                crate::config_model_vars::flag(doc, crate::config_model_vars::EXPLICIT_VARIANTS_KEY)
            }
        })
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
    if !is_static(doc, project) {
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
    fn a_copy_keeps_its_original_through_moves_and_loses_it_with_the_class() {
        // ECM-020: maintain copy sources.
        let mut m = model();
        let (copy, cs) = copy_class(&m.doc, m.motor).unwrap();
        apply_raw(&mut m.doc, cs);
        let at = |doc: &Document| original(doc, doc.get(copy).unwrap()).map(|o| o.id);
        assert_eq!(cm::absolute_name(&m.doc, copy), "L.Motor_1");
        assert_eq!(cc::parameters(&m.doc, m.doc.get(copy).unwrap()).len(), 2);
        assert_eq!(at(&m.doc), Some(m.motor));
        assert!(maintain_copy_sources(&m.doc).is_empty());
        // Deleted and made again under its name, it is the original again.
        let cs = delete_class(&m.doc, m.motor).unwrap();
        apply_raw(&mut m.doc, cs);
        assert_eq!(at(&m.doc), None);
        let mut gone = m.doc.clone();
        let (again, c) = cc::add_class(&m.doc, m.lib, "Motor", cc::MECHATRONIC, &[]).unwrap();
        apply_raw(&mut m.doc, vec![c]);
        let cs = maintain_copy_sources(&m.doc);
        apply_raw(&mut m.doc, cs);
        assert_eq!(at(&m.doc), Some(again));
        // Without one the note goes.
        let cs = maintain_copy_sources(&gone);
        apply_raw(&mut gone, cs);
        assert!(gone.get(copy).unwrap().get(ORIGINAL_KEY).is_none());
        assert!(maintain_copy_sources(&gone).is_empty());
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
        // Said for the whole model, it holds for the projects that say nothing themselves.
        let mut whole = m.doc.clone();
        let vars = [(
            crate::config_model_vars::EXPLICIT_VARIANTS_KEY.to_string(),
            "true".to_string(),
        )];
        let cs = crate::config_model_vars::set(&whole, &vars.into()).unwrap();
        apply_raw(&mut whole, cs);
        apply_raw(&mut whole, vec![set_static(p, false)]);
        assert!(!is_static(&whole, inner));
        let unset = Change::SetProp {
            id: p,
            key: STATIC_KEY.into(),
            slot: 0,
            value: None,
        };
        apply_raw(&mut whole, vec![unset]);
        assert!(is_static(&whole, inner));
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
