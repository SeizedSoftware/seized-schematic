//! The configurator's searches (T11.16; spec ECM-019): unused objects, failed formula
//! results, formulas with search and replace, disablers, files and components by type, and
//! what every result list does with its matches (open them, remove one or all).
//!
//! The text search is the finder's (`config_finder`, ECC-034).

use crate::command::{Change, apply_raw};
use crate::config_component::{self as cc};
use crate::config_finder::Pattern;
use crate::config_log::Severity;
use crate::config_maintenance::{self as mt, Problem, Targets};
use crate::config_model as cm;
use crate::config_param_def as pd;
use crate::object::{Document, Object, ObjectId};
use std::collections::HashSet;

/// A result of a search (ECM-019): name, absolute name, whether it is installed (for
/// parameters), comment, and what was found.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub id: ObjectId,
    pub name: String,
    pub absolute: String,
    /// For parameters: whether a project component holds it.
    pub installed: Option<bool>,
    pub comment: String,
    pub detail: String,
}

fn row(doc: &Document, o: &Object, detail: String) -> Row {
    Row {
        id: o.id,
        name: cm::name(o).to_string(),
        absolute: cm::absolute_name(doc, o.id),
        installed: None,
        comment: o.text(cm::COMMENT_KEY).to_string(),
        detail,
    }
}

fn in_library(doc: &Document, id: ObjectId) -> bool {
    cm::assembly_of(doc, id).and_then(cm::kind) == Some(cm::AssemblyKind::Library)
}

fn is_top_level(doc: &Document, c: &Object) -> bool {
    cc::level_of(doc, c)
        .and_then(|l| l.get(cc::TOP_KEY))
        .and_then(crate::value::Value::as_bool)
        == Some(true)
}

/// The library objects that can be installed (ECM-019): classes reached from the top-level
/// components through installed components and extension points, with their superclasses,
/// the interfaces they implement and the placeholder types naming them; and the parameters
/// and definitions those classes carry.
struct Reach {
    classes: HashSet<ObjectId>,
    parameters: HashSet<ObjectId>,
    definitions: HashSet<String>,
}

fn reach(doc: &Document, stop: &dyn Fn() -> bool) -> Reach {
    let classes: Vec<&Object> = doc
        .of_class(cc::CLASS_CLASS)
        .filter(|c| in_library(doc, c.id))
        .collect();
    let mut installable: HashSet<ObjectId> = HashSet::new();
    let mut todo: Vec<&Object> = classes
        .iter()
        .copied()
        .filter(|c| cc::instantiable(c) && !cc::is_interface(c) && is_top_level(doc, c))
        .collect();
    let mut used: HashSet<ObjectId> = HashSet::new();
    while let Some(c) = todo.pop() {
        if stop() {
            break;
        }
        if !installable.insert(c.id) {
            continue;
        }
        for a in cc::ancestors(doc, c) {
            used.insert(a.id);
            // Interfaces, and the interfaces those extend (ADR-0189).
            let mut ifaces = cc::interfaces(a);
            while let Some(n) = ifaces.pop() {
                if let Some(i) = cc::class_named(doc, n)
                    && used.insert(i.id)
                {
                    ifaces.extend(cc::interfaces(i));
                }
            }
        }
        for i in cc::installed(doc, c) {
            if let Some(ic) = cc::class_named(doc, i.text(cc::OF_KEY)) {
                todo.push(ic);
            }
        }
        for ph in cc::placeholders(doc, c) {
            let ty = ph.text(cc::TYPE_KEY);
            if let Some(t) = cc::class_named(doc, ty) {
                used.insert(t.id);
            }
            todo.extend(
                classes.iter().copied().filter(|k| {
                    cc::instantiable(k) && !cc::is_interface(k) && cc::is_a(doc, k, ty)
                }),
            );
        }
    }
    let mut parameters = HashSet::new();
    let mut definitions = HashSet::new();
    for id in &installable {
        let c = doc.get(*id).expect("a class");
        for p in cc::parameters(doc, c) {
            parameters.insert(p.id);
            let d = p.text(pd::DEFINITION_KEY);
            if !d.is_empty() {
                definitions.insert(d.to_string());
            }
        }
    }
    used.extend(installable);
    Reach {
        classes: used,
        parameters,
        definitions,
    }
}

/// Whether a project component holds parameter `p` (its class has it).
fn held_in_projects(doc: &Document, p: ObjectId) -> bool {
    doc.of_class(cc::INSTANCE_CLASS).any(|i| {
        cc::class_named(doc, i.text(cc::OF_KEY))
            .is_some_and(|c| cc::parameters(doc, c).iter().any(|x| x.id == p))
    })
}

/// Whether abstract class `c` has a method, its own or one of a superclass.
fn has_method(doc: &Document, c: &Object) -> bool {
    cc::ancestors(doc, c)
        .iter()
        .any(|a| !crate::config_method::methods(doc, a.id).is_empty())
}

/// Whether class `c` has a class method of its own.
fn has_class_method(doc: &Document, c: &Object) -> bool {
    crate::config_method::methods(doc, c.id).iter().any(|m| {
        m.get(crate::config_method::STATIC_KEY)
            .and_then(crate::value::Value::as_bool)
            == Some(true)
    })
}

/// The unused-objects search (ECM-019): parameters, parameter definitions, interfaces and
/// classes of the libraries that can never be installed from the top-level components, the
/// components installed in them and their extension points. Objects that only use each other
/// are unused. Projects are ignored, except that a parameter row says whether a project
/// component holds it. Left out are classes with class methods, which are called without a
/// component, and abstract classes without a method, which only group others. The model is
/// validated first, and errors stop the search. Once `stop` says so it ends early, with what
/// it has.
pub fn unused_objects(doc: &Document, stop: &dyn Fn() -> bool) -> Result<Vec<Row>, Vec<Problem>> {
    let errors: Vec<Problem> = mt::validate(doc)
        .into_iter()
        .filter(|p| p.severity == Severity::Error)
        .collect();
    if !errors.is_empty() {
        return Err(errors);
    }
    let r = reach(doc, stop);
    let mut out: Vec<Row> = Vec::new();
    for c in doc.of_class(cc::CLASS_CLASS) {
        if in_library(doc, c.id)
            && !r.classes.contains(&c.id)
            && (cc::instantiable(c) || cc::is_interface(c) || has_method(doc, c))
            && !has_class_method(doc, c)
        {
            let what = if cc::is_interface(c) {
                "Interface"
            } else {
                "Class"
            };
            out.push(row(doc, c, what.into()));
        }
    }
    for p in doc.of_class(cc::PARAMETER_CLASS) {
        if stop() {
            break;
        }
        if in_library(doc, p.id) && !r.parameters.contains(&p.id) {
            let mut x = row(doc, p, "Parameter".into());
            x.installed = Some(held_in_projects(doc, p.id));
            out.push(x);
        }
    }
    for d in doc.of_class(pd::DEF_CLASS) {
        if !r.definitions.contains(&cm::absolute_name(doc, d.id)) {
            let mut x = row(doc, d, "Parameter definition".into());
            x.installed = Some(false);
            out.push(x);
        }
    }
    out.sort_by(|a, b| a.absolute.cmp(&b.absolute));
    Ok(out)
}

/// The failed-formula search (ECM-019): in `scope` (none: every project), the enabled
/// project components whose parameters, disablers or extension-point selections give an
/// error, as `targets` asks. Once `stop` says so it ends early, with what it has.
pub fn failed_formulas(
    doc: &Document,
    scope: Option<ObjectId>,
    targets: Targets,
    stop: &dyn Fn() -> bool,
) -> Vec<Row> {
    let mut out = Vec::new();
    // A disabled component is enabled for this search when its disabler fails (the maximum
    // principle), so it is reached here too.
    for id in mt::enabled_instances(doc, scope, stop) {
        if stop() {
            break;
        }
        let o = doc.get(id).expect("listed");
        let Some(class) = cc::class_named(doc, o.text(cc::OF_KEY)) else {
            continue;
        };
        if targets.parameters {
            for p in cc::parameters(doc, class) {
                if let Err(e) = cc::value(doc, id, cm::name(p)) {
                    out.push(row(doc, o, format!("{}: {e}", cm::name(p))));
                }
            }
        }
        if targets.disablers
            && let (_, Some(e)) = cc::disabler_result(doc, id)
        {
            out.push(row(doc, o, format!("Disabler: {e}")));
        }
        if targets.extension_points {
            for ph in cc::placeholders(doc, class) {
                if ph
                    .get(cc::EXTENSION_KEY)
                    .and_then(crate::value::Value::as_bool)
                    != Some(true)
                    || ph.text(cc::SELECTION_KEY).trim().is_empty()
                {
                    continue;
                }
                let mut messages = Vec::new();
                let r =
                    crate::config_extension::candidates(doc, id, cm::name(ph), None, &mut messages);
                if let Err(e) = r {
                    messages.push(e);
                }
                for m in messages {
                    out.push(row(doc, o, m));
                }
            }
        }
    }
    out
}

/// A formula found by the formula search (ECM-019): where it is, the parameter (or other
/// role) it belongs to and the component declaring it.
#[derive(Debug, Clone, PartialEq)]
pub struct FormulaHit {
    pub id: ObjectId,
    pub key: &'static str,
    pub formula: String,
    pub declaring: String,
    pub component: String,
}

/// What a formula's role is called in the results.
fn role(o: &Object, key: &str) -> String {
    match (o.class.as_str(), key) {
        (cc::INSTALLED_CLASS | cc::INSTANCE_CLASS, cc::DISABLER_KEY) => "Disabler".into(),
        (cc::PLACEHOLDER_CLASS, _) => format!("Selection of {}", cm::name(o)),
        (pd::DEF_CLASS, _) => format!("Validity of {}", cm::name(o)),
        (cc::VALUE_CLASS, pd::PROJECT_FORMULA_KEY) => format!("{} (project)", cm::name(o)),
        _ => cm::name(o).to_string(),
    }
}

/// The component a formula belongs to: the class or component holding it.
fn holder(doc: &Document, o: &Object) -> String {
    match o.class.as_str() {
        cc::INSTALLED_CLASS | cc::INSTANCE_CLASS | pd::DEF_CLASS => cm::absolute_name(doc, o.id),
        _ => o
            .parent
            .map(|p| cm::absolute_name(doc, p))
            .unwrap_or_default(),
    }
}

/// The formula search (ECM-019): formulas in `scope` (none: the whole model) containing
/// `pattern`; only disabler formulas when `disablers_only` (the disabler search).
pub fn formulas(
    doc: &Document,
    scope: Option<ObjectId>,
    pattern: &Pattern,
    disablers_only: bool,
) -> Vec<FormulaHit> {
    let mut out = Vec::new();
    for (o, key, f) in mt::formula_texts(doc) {
        if (disablers_only && key != cc::DISABLER_KEY)
            || scope.is_some_and(|s| !mt::within(doc, o.id, s))
            || !pattern.is_match(f)
        {
            continue;
        }
        out.push(FormulaHit {
            id: o.id,
            key,
            formula: f.to_string(),
            declaring: role(o, key),
            component: holder(doc, o),
        });
    }
    out.sort_by(|a, b| {
        a.component
            .cmp(&b.component)
            .then(a.declaring.cmp(&b.declaring))
    });
    out
}

/// Replace in found formulas (ECM-019): `pattern` replaced by `with` in each of `hits`; every
/// changed formula must still parse, or nothing is replaced.
pub fn replace(
    doc: &Document,
    hits: &[FormulaHit],
    pattern: &Pattern,
    with: &str,
) -> Result<Vec<Change>, String> {
    let mut out = Vec::new();
    for h in hits {
        let o = doc.get(h.id).ok_or("A found formula is gone")?;
        let before = o.text(h.key);
        let after = pattern.replace(before, with);
        if after == before {
            continue;
        }
        if mt::always_formula(&o.class, h.key) || crate::config_formula::is_formula(&after) {
            crate::config_formula::parse(&after)
                .map_err(|e| format!("{} of {}: {e}", h.declaring, h.component))?;
        }
        out.push(Change::set(h.id, h.key, crate::value::Value::Text(after)));
    }
    Ok(out)
}

/// The file search (ECM-019): resources, images and document notes whose file name matches.
pub fn files(doc: &Document, pattern: &Pattern) -> Vec<Row> {
    let mut out = Vec::new();
    for (class, key) in [
        (cc::CLASS_CLASS, crate::config_discipline::RESOURCE_KEY),
        (cc::CLASS_CLASS, cc::IMAGE_KEY),
        (
            crate::config_finder::NOTE_CLASS,
            crate::config_finder::NOTE_FILE_KEY,
        ),
    ] {
        for o in doc.of_class(class) {
            let f = o.text(key);
            if !f.is_empty() && pattern.is_match(f) {
                out.push(row(doc, o, f.to_string()));
            }
        }
    }
    out.sort_by(|a, b| a.absolute.cmp(&b.absolute));
    out
}

/// The search by type: classes of type `ty` (itself, its subclasses, its implementations)
/// and the project components of them.
pub fn by_type(doc: &Document, ty: &str) -> Vec<Row> {
    let mut out: Vec<Row> = doc
        .of_class(cc::CLASS_CLASS)
        .filter(|c| cc::is_a(doc, c, ty))
        .map(|c| row(doc, c, "Class".into()))
        .collect();
    out.extend(
        doc.of_class(cc::INSTANCE_CLASS)
            .filter(|i| {
                cc::class_named(doc, i.text(cc::OF_KEY)).is_some_and(|c| cc::is_a(doc, c, ty))
            })
            .map(|i| row(doc, i, i.text(cc::OF_KEY).to_string())),
    );
    out.sort_by(|a, b| a.absolute.cmp(&b.absolute));
    out
}

/// The values installed components and project components hold for parameter `p`.
pub fn values_of(doc: &Document, p: ObjectId) -> Vec<ObjectId> {
    let Some(name) = doc.get(p).map(cm::name) else {
        return Vec::new();
    };
    doc.of_class(cc::VALUE_CLASS)
        .filter(|v| cm::name(v) == name)
        .filter(|v| {
            v.parent
                .and_then(|h| doc.get(h))
                .and_then(|h| cc::class_named(doc, h.text(cc::OF_KEY)))
                .is_some_and(|c| cc::parameters(doc, c).iter().any(|x| x.id == p))
        })
        .map(|v| v.id)
        .collect()
}

/// "Remove selected match" (ECM-019): the changes deleting found object `id` from the
/// model; refused while something still needs it.
pub fn remove(doc: &Document, id: ObjectId) -> Result<Vec<Change>, String> {
    let o = doc.get(id).ok_or("It is gone already")?;
    Ok(match o.class.as_str() {
        cc::CLASS_CLASS => crate::config_project::delete_class(doc, id)?,
        cc::INSTANCE_CLASS => cc::remove_instance(doc, id),
        cc::INSTALLED_CLASS => cc::remove_installed(doc, id)?,
        cc::PARAMETER_CLASS => {
            let mut out: Vec<Change> = values_of(doc, id).into_iter().map(Change::Remove).collect();
            out.push(Change::Remove(id));
            out
        }
        cc::PLACEHOLDER_CLASS => {
            let name = cm::name(o);
            let class = o.parent.and_then(|p| doc.get(p));
            let holds = doc.of_class(cc::INSTANCE_CLASS).any(|i| {
                i.text(cc::PLACEHOLDER_KEY) == name
                    && i.parent
                        .and_then(|p| doc.get(p))
                        .and_then(|p| cc::class_named(doc, p.text(cc::OF_KEY)))
                        .zip(class)
                        .is_some_and(|(pc, c)| cc::ancestors(doc, pc).iter().any(|a| a.id == c.id))
            });
            if holds {
                return Err(format!(
                    "{name} holds project components; remove them first"
                ));
            }
            vec![Change::Remove(id)]
        }
        pd::DEF_CLASS => {
            let abs = cm::absolute_name(doc, id);
            if doc
                .of_class(cc::PARAMETER_CLASS)
                .any(|p| p.text(pd::DEFINITION_KEY) == abs)
            {
                return Err(format!("{abs} is attached to classes; detach it first"));
            }
            vec![Change::Remove(id)]
        }
        crate::config_finder::NOTE_CLASS => vec![Change::Remove(id)],
        _ => return Err("This kind of object is not removed from here".into()),
    })
}

/// "Remove all matches" (ECM-019): each of `ids` removed in turn, those removed with an
/// earlier one skipped; the first refusal stops it with nothing removed.
pub fn remove_all(doc: &Document, ids: &[ObjectId]) -> Result<Vec<Change>, String> {
    let mut work = doc.clone();
    let mut out = Vec::new();
    for id in ids {
        if work.get(*id).is_none() {
            continue;
        }
        let cs = remove(&work, *id)?;
        apply_raw(&mut work, cs.clone());
        out.extend(cs);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config_component::Datum;
    use crate::config_model::AssemblyKind;

    struct M {
        doc: Document,
        lib: ObjectId,
    }

    impl M {
        fn new() -> M {
            let mut doc = Document::new();
            doc.insert(cm::new_model());
            let (lib, cs) =
                cm::add_assembly(&doc, AssemblyKind::Library, "L", &["Base".into()]).unwrap();
            apply_raw(&mut doc, cs);
            M { doc, lib }
        }

        fn apply(&mut self, cs: Vec<Change>) {
            apply_raw(&mut self.doc, cs);
        }

        fn class(&mut self, name: &str, sup: &str) -> ObjectId {
            let (id, c) = cc::add_class(&self.doc, self.lib, name, sup, &[]).unwrap();
            self.apply(vec![c]);
            id
        }

        fn param(&mut self, c: ObjectId, name: &str, f: &str) -> ObjectId {
            let (id, ch) = cc::add_parameter(&self.doc, c, name, "Integer", "", f).unwrap();
            self.apply(vec![ch]);
            id
        }
    }

    /// Machine (top level) installs a Motor; Spare is a class nothing installs.
    fn machine() -> (M, ObjectId, ObjectId) {
        let mut m = M::new();
        let machine = m.class("Machine", cc::MECHATRONIC);
        let cs = cc::set_levels(machine, &["Motor".into()], true);
        m.apply(cs);
        let motor = m.class("Motor", cc::MECHATRONIC);
        m.param(motor, "Power", "1");
        let (_, c) = cc::add_installed(&m.doc, machine, "M1", "L.Motor").unwrap();
        m.apply(vec![c]);
        let spare = m.class("Spare", cc::MECHATRONIC);
        (m, motor, spare)
    }

    #[test]
    fn an_unreachable_parameter_is_listed_with_installed_no() {
        // ECM-019 AC.
        let (mut m, _, spare) = machine();
        let orphan = m.param(spare, "Unreachable", "0");
        let rows = unused_objects(&m.doc, &|| false).unwrap();
        let p = rows.iter().find(|r| r.id == orphan).expect("listed");
        assert_eq!(p.installed, Some(false));
        assert_eq!(p.absolute, "L.Spare.Unreachable");
        assert!(rows.iter().any(|r| r.id == spare));
        // What the machine installs, and the machine, are used.
        let names: Vec<&str> = rows.iter().map(|r| r.name.as_str()).collect();
        assert!(
            !names.contains(&"Motor") && !names.contains(&"Power") && !names.contains(&"Machine")
        );
        // Through an extension point, a subclass of the slot's type is installable too.
        let machine = cc::class_named(&m.doc, "L.Machine").unwrap().id;
        let (_, c) = cc::add_placeholder(&m.doc, machine, "Extra", "L.Spare", "0..n").unwrap();
        m.apply(vec![c]);
        let rows = unused_objects(&m.doc, &|| false).unwrap();
        assert!(
            rows.iter().all(|r| r.id != orphan && r.id != spare),
            "{rows:?}"
        );
        // Validation errors stop the search.
        let cs = vec![Change::set(
            spare,
            cc::SUPER_KEY,
            crate::value::Value::Text("Gone".into()),
        )];
        m.apply(cs);
        assert!(unused_objects(&m.doc, &|| false).is_err());
    }

    #[test]
    fn classes_that_only_use_each_other_are_unused() {
        let (mut m, _, spare) = machine();
        let other = m.class("Other", cc::MECHATRONIC);
        let cs = cc::set_levels(spare, &["Other".into()], false);
        m.apply(cs);
        let (_, c) = cc::add_installed(&m.doc, spare, "O", "L.Other").unwrap();
        m.apply(vec![c]);
        let rows = unused_objects(&m.doc, &|| false).unwrap();
        assert!(rows.iter().any(|r| r.id == spare));
        assert!(rows.iter().any(|r| r.id == other));
    }

    fn project(m: &mut M) -> (ObjectId, ObjectId) {
        let (p, cs) = cm::add_assembly(&m.doc, AssemblyKind::Project, "P", &["L".into()]).unwrap();
        m.apply(cs);
        let root = cm::mechatronic_root_of(&m.doc, p).unwrap();
        let (i, cs) = cc::instantiate(&m.doc, root, "L.Machine", "Line", None).unwrap();
        m.apply(cs);
        (p, i)
    }

    #[test]
    fn failed_formulas_disablers_and_replace() {
        // ECM-019: failed results, the formula and disabler searches, replace.
        let (mut m, motor, _) = machine();
        m.param(motor, "Torque", "=$Power / 0");
        let (p, line) = project(&mut m);
        let m1 = m
            .doc
            .children(line)
            .find(|o| o.class == cc::INSTANCE_CLASS)
            .unwrap()
            .id;
        let cs = vec![cc::set_disabler(&m.doc, m1, "=$Power > 'x'").unwrap()];
        m.apply(cs);
        let failed = failed_formulas(&m.doc, Some(p), Targets::default(), &|| false);
        let details: Vec<&str> = failed.iter().map(|r| r.detail.as_str()).collect();
        assert!(
            details
                .iter()
                .any(|d| d.starts_with("Torque: Division by zero")),
            "{details:?}"
        );
        assert!(
            details.iter().any(|d| d.starts_with("Disabler: ")),
            "{details:?}"
        );
        let only = Targets {
            disablers: false,
            extension_points: false,
            ..Targets::default()
        };
        assert!(
            failed_formulas(&m.doc, Some(p), only, &|| false)
                .iter()
                .all(|r| !r.detail.starts_with("Disabler"))
        );
        // The formula search shows the declaring parameter and component.
        let pat = Pattern::new("/ 0", true, false).unwrap();
        let hits = formulas(&m.doc, None, &pat, false);
        assert_eq!(hits.len(), 1);
        assert_eq!(
            (hits[0].declaring.as_str(), hits[0].component.as_str()),
            ("Torque", "L.Motor")
        );
        assert_eq!(
            formulas(
                &m.doc,
                None,
                &Pattern::new("Power", true, false).unwrap(),
                true
            )
            .len(),
            1
        );
        // Replace; a replacement that does not parse changes nothing.
        assert!(replace(&m.doc, &hits, &pat, "/ (").is_err());
        let cs = replace(&m.doc, &hits, &pat, "/ 2").unwrap();
        m.apply(cs);
        assert_eq!(cc::value(&m.doc, m1, "Torque").unwrap(), Datum::Int(0));
        // Regular expressions with groups.
        let re = Pattern::new(r"\$(\w+) / 2", true, true).unwrap();
        let hits = formulas(&m.doc, None, &re, false);
        let cs = replace(&m.doc, &hits, &re, "$$$1 * 2").unwrap();
        m.apply(cs);
        assert_eq!(cc::value(&m.doc, m1, "Torque").unwrap(), Datum::Int(2));
    }

    #[test]
    fn by_type_files_and_removing_matches() {
        // ECM-019: results open and remove.
        let (mut m, motor, spare) = machine();
        let (_, line) = project(&mut m);
        let rows = by_type(&m.doc, "L.Motor");
        assert_eq!(
            rows.len(),
            2,
            "the class and the component installed in Line"
        );
        let cs = vec![cc::set_image(&m.doc, spare, "spare.png").unwrap()];
        m.apply(cs);
        let found = files(&m.doc, &Pattern::new("PNG", false, false).unwrap());
        assert_eq!(found.len(), 1);
        // Motor is installed in Machine: refused. Removing all with Line first goes.
        assert!(remove(&m.doc, motor).is_err());
        let power = cc::parameters(&m.doc, m.doc.get(motor).unwrap())[0].id;
        let m1 = m
            .doc
            .children(line)
            .find(|o| o.class == cc::INSTANCE_CLASS)
            .unwrap()
            .id;
        let cs = vec![cc::set_value(&m.doc, m1, "Power", &Datum::Int(3)).unwrap()];
        m.apply(cs);
        let cs = remove_all(&m.doc, &[power, spare]).unwrap();
        m.apply(cs);
        assert!(m.doc.get(power).is_none() && m.doc.get(spare).is_none());
        assert!(
            m.doc.children(m1).all(|o| o.class != cc::VALUE_CLASS),
            "its value went with it"
        );
    }
}
