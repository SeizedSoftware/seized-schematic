//! Extension points (T11.13, ADR-0189; spec ECM-024, ECT-026, ECU-076, ECA-049): the candidate
//! classes of a placeholder, the selection formula evaluated on each candidate as it would
//! be placed, and the explicit update and removal of the components extension points hold.

use crate::command::{Change, apply_raw};
use crate::config_component::{self as cc, Datum, held};
use crate::config_formula as cf;
use crate::config_model as cm;
use crate::object::{Document, Object, ObjectId};
use crate::value::Value;

/// The model variable limiting how many classes are tested for a manual insertion into a
/// placeholder with a selection formula (ECA-049); 0 for no limit.
pub const CLASS_LIMIT_KEY: &str = "config_model.selection_class_limit";

/// The model variable above whose number of candidate classes a selection formula is warned
/// about as slow (ECM-024); 0 for never.
pub const CLASS_WARNING_KEY: &str = "config_model.selection_class_warning";

/// How deep "all levels" follows newly inserted components (ADR-0189).
const MAX_DEPTH: usize = 32;

/// How much of an update to do (ECU-076).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Levels {
    /// The extension points of the scope itself (of the top components for a root).
    One,
    /// Every extension point below the scope, those of newly inserted components too.
    All,
}

/// A candidate class and how many of it the selection asks for.
#[derive(Debug, Clone, PartialEq)]
pub struct Candidate {
    pub class: String,
    pub count: usize,
}

/// The model's selection class limit (ECA-049), none when 0 or unset.
pub fn class_limit(doc: &Document) -> Option<usize> {
    number_of(doc, CLASS_LIMIT_KEY)
}

/// The number model variable `key` gives, none when 0.
fn number_of(doc: &Document, key: &str) -> Option<usize> {
    let default = || {
        crate::config_model_vars::variable(key)?
            .default
            .parse()
            .ok()
    };
    cm::root(doc)
        .and_then(|r| r.get(key))
        .and_then(Value::as_int)
        .or_else(default)
        .and_then(|n| usize::try_from(n).ok())
        .filter(|n| *n > 0)
}

/// The placeholders of enabled project components holding fewer or more components than
/// their multiplicity (ECM-024: checked by the validation, not when components are placed).
pub(crate) fn multiplicity_problems(doc: &Document) -> Vec<(ObjectId, String)> {
    let mut out = Vec::new();
    for o in doc.of_class(cc::INSTANCE_CLASS) {
        let Some(c) = cc::class_named(doc, o.text(cc::OF_KEY)) else {
            continue;
        };
        let wrong: Vec<String> = cc::placeholders(doc, c)
            .into_iter()
            .filter_map(|p| {
                let number = p.text(cc::MULTIPLICITY_KEY);
                let (min, max) = cc::bounds(number)?;
                let n = held(doc, o.id, cm::name(p)).len();
                (n < min || max.is_some_and(|m| n > m)).then(|| {
                    format!(
                        "{}: {} holds {n} component(s), its number is {number}",
                        cm::absolute_name(doc, o.id),
                        cm::name(p)
                    )
                })
            })
            .collect();
        // Asked last: it evaluates the disablers up to the root.
        if !wrong.is_empty() && cc::is_enabled(doc, o.id).0 {
            out.extend(wrong.into_iter().map(|t| (o.id, t)));
        }
    }
    out
}

/// The placeholder `name` of project component `owner`'s class.
pub(crate) fn placeholder<'d>(
    doc: &'d Document,
    owner: ObjectId,
    name: &str,
) -> Result<&'d Object, String> {
    let o = doc.get(owner).ok_or("No such component")?;
    let c = cc::class_named(doc, o.text(cc::OF_KEY)).ok_or("The component's class is gone")?;
    cc::placeholders(doc, c)
        .into_iter()
        .find(|p| cm::name(p) == name)
        .ok_or_else(|| format!("{} has no placeholder {name}", cm::name(c)))
}

/// The classes that can go into placeholder `ph` of `owner` (ADR-0189): visible from its
/// project, instantiable, of the placeholder's type; by absolute name.
pub(crate) fn candidate_classes(doc: &Document, owner: ObjectId, ph: &Object) -> Vec<String> {
    let ty = ph.text(cc::TYPE_KEY);
    let mut v: Vec<String> = doc
        .of_class(cc::CLASS_CLASS)
        .filter(|c| cc::instantiable(c) && cm::visible(doc, owner, c.id) && cc::is_a(doc, c, ty))
        .map(|c| cm::absolute_name(doc, c.id))
        .collect();
    v.sort();
    v
}

/// How many of `class` placeholder `ph` of `owner` takes (ECM-024): its selection formula
/// run on the candidate instantiated into a scratch copy; true one, false none, an Integer
/// that many; no formula one; an unreadable result one, with the reason in `messages`.
fn count(
    doc: &Document,
    owner: ObjectId,
    ph: &Object,
    class: &str,
    messages: &mut Vec<String>,
) -> usize {
    let f = ph.text(cc::SELECTION_KEY);
    if f.trim().is_empty() {
        return 1;
    }
    let name = cm::name(ph);
    let mut scratch = doc.clone();
    // The candidate is tried alone, so the placeholder's maximum does not refuse it.
    let held: Vec<ObjectId> = held(&scratch, owner, name).iter().map(|o| o.id).collect();
    for h in held {
        let cs = cc::remove_instance(&scratch, h);
        apply_raw(&mut scratch, cs);
    }
    let tried =
        cc::instantiate(&scratch, owner, class, "Candidate", Some(name)).and_then(|(id, cs)| {
            apply_raw(&mut scratch, cs);
            cf::evaluate(&scratch, id, f)
        });
    match tried {
        Ok(Datum::Bool(b)) => usize::from(b),
        Ok(Datum::Int(n)) => usize::try_from(n).unwrap_or(0),
        Ok(other) => {
            messages.push(format!(
                "{name}: the selection gives a {} for {class}; one is inserted",
                cf::type_name(&other)
            ));
            1
        }
        Err(e) => {
            messages.push(format!("{name}: {e} ({class}); one is inserted"));
            1
        }
    }
}

/// The candidates for placeholder `name` of `owner` with their counts (ECM-024), testing
/// at most `limit` classes (ECA-049); classes with a count of 0 are left out.
pub fn candidates(
    doc: &Document,
    owner: ObjectId,
    name: &str,
    limit: Option<usize>,
    messages: &mut Vec<String>,
) -> Result<Vec<Candidate>, String> {
    let ph = placeholder(doc, owner, name)?;
    let classes = candidate_classes(doc, owner, ph);
    let tested = limit.unwrap_or(classes.len()).min(classes.len());
    if !ph.text(cc::SELECTION_KEY).trim().is_empty()
        && number_of(doc, CLASS_WARNING_KEY).is_some_and(|n| tested > n)
    {
        messages.push(format!(
            "{name}: the selection formula is evaluated for {tested} components, which can be slow"
        ));
    }
    Ok(classes
        .into_iter()
        .take(tested)
        .map(|class| Candidate {
            count: count(doc, owner, ph, &class, messages),
            class,
        })
        .filter(|c| c.count > 0)
        .collect())
}

/// The classes that can go onto placeholder `name` of `owner` (ECU-029): instantiable,
/// visible from it and of the placeholder's type, by absolute name.
pub fn placeholder_classes(
    doc: &Document,
    owner: ObjectId,
    name: &str,
) -> Result<Vec<String>, String> {
    let ph = placeholder(doc, owner, name)?;
    Ok(candidate_classes(doc, owner, ph))
}

/// The components on placeholder `name` of `owner` (ECS-013), in order; an error when the
/// owner's class has no such placeholder.
pub fn placeholder_objects(
    doc: &Document,
    owner: ObjectId,
    name: &str,
) -> Result<Vec<ObjectId>, String> {
    placeholder(doc, owner, name).map_err(|_| format!("The placeholder {name} does not exist"))?;
    Ok(held(doc, owner, name).into_iter().map(|o| o.id).collect())
}

/// The extension points of `owner`'s class.
pub(crate) fn extension_points(doc: &Document, owner: ObjectId) -> Vec<&Object> {
    doc.get(owner)
        .and_then(|o| cc::class_named(doc, o.text(cc::OF_KEY)))
        .map(|c| {
            cc::placeholders(doc, c)
                .into_iter()
                .filter(|p| p.get(cc::EXTENSION_KEY).and_then(Value::as_bool) == Some(true))
                .collect()
        })
        .unwrap_or_default()
}

/// The project components of `scope` (a mechatronic root or a component): with `One` the
/// component itself or the root's top components, with `All` everything below too.
fn in_scope(doc: &Document, scope: ObjectId, levels: Levels) -> Vec<ObjectId> {
    let is_instance = doc
        .get(scope)
        .is_some_and(|o| o.class == cc::INSTANCE_CLASS);
    let top: Vec<ObjectId> = if is_instance {
        vec![scope]
    } else {
        doc.children(scope)
            .filter(|o| o.class == cc::INSTANCE_CLASS)
            .map(|o| o.id)
            .collect()
    };
    if levels == Levels::One {
        return top;
    }
    let mut out = Vec::new();
    let mut todo = top;
    while let Some(id) = todo.pop() {
        out.push(id);
        todo.extend(
            doc.children(id)
                .filter(|o| o.class == cc::INSTANCE_CLASS)
                .map(|o| o.id),
        );
    }
    out
}

/// `base` numbered after `owner`'s children until free (`Sensor1`, `Sensor2`).
fn free_name(doc: &Document, owner: ObjectId, base: &str) -> String {
    (1..)
        .map(|n| format!("{base}{n}"))
        .find(|c| !doc.children(owner).any(|o| cm::name(o) == c))
        .expect("a free name")
}

/// What an update did.
#[derive(Debug, Default)]
pub struct Update {
    pub changes: Vec<Change>,
    pub added: usize,
    pub removed: usize,
    pub messages: Vec<String>,
}

/// Updates the extension points in `scope` (ECU-076): components no longer selected (or
/// beyond their count) removed, missing ones inserted, the rest kept; `point` limits it to
/// one extension point of `scope`. A manual update asking for more than a point's maximum
/// is refused.
pub fn update(
    doc: &Document,
    scope: ObjectId,
    point: Option<&str>,
    levels: Levels,
    manual: bool,
) -> Result<Update, String> {
    let mut work = doc.clone();
    let mut out = Update::default();
    let mut todo: Vec<(ObjectId, usize)> = in_scope(doc, scope, levels)
        .into_iter()
        .map(|i| (i, 0))
        .collect();
    while let Some((owner, depth)) = todo.pop() {
        let points: Vec<Object> = extension_points(&work, owner)
            .into_iter()
            .filter(|p| point.is_none_or(|n| cm::name(p) == n))
            .cloned()
            .collect();
        for ph in points {
            let name = cm::name(&ph).to_string();
            let wanted = candidates(&work, owner, &name, None, &mut out.messages)?;
            let total: usize = wanted.iter().map(|c| c.count).sum();
            if let Some((_, Some(max))) = cc::bounds(ph.text(cc::MULTIPLICITY_KEY))
                && manual
                && total > max
            {
                return Err(format!(
                    "{name} takes at most {max} component(s); the selection asks for {total}"
                ));
            }
            // Remove what is no longer wanted, the last ones of a class first.
            let mut keep: Vec<(String, usize)> =
                wanted.iter().map(|c| (c.class.clone(), c.count)).collect();
            let held_now: Vec<(ObjectId, String)> = held(&work, owner, &name)
                .into_iter()
                .map(|o| (o.id, o.text(cc::OF_KEY).to_string()))
                .collect();
            let mut gone = Vec::new();
            for (id, class) in &held_now {
                match keep.iter_mut().find(|(c, n)| c == class && *n > 0) {
                    Some(k) => k.1 -= 1,
                    None => gone.push(*id),
                }
            }
            for id in gone {
                let cs = cc::remove_instance(&work, id);
                apply_raw(&mut work, cs.clone());
                out.changes.extend(cs);
                out.removed += 1;
            }
            // Insert what is missing.
            for (class, missing) in keep {
                for _ in 0..missing {
                    let base = class.rsplit('.').next().unwrap_or(&class);
                    let n = free_name(&work, owner, base);
                    let (id, cs) =
                        cc::instantiate(&work, owner, &class, &n, Some(&name)).or_else(|e| {
                            if manual {
                                Err(e)
                            } else {
                                // ECM-024: an automatic update inserts beyond the maximum.
                                let mut cs = cc::instantiate(&work, owner, &class, &n, None)?;
                                if let Some(Change::Insert(o)) = cs.1.first_mut() {
                                    o.props.insert_raw(
                                        cc::PLACEHOLDER_KEY,
                                        0,
                                        Value::Text(name.clone()),
                                    );
                                }
                                Ok(cs)
                            }
                        })?;
                    apply_raw(&mut work, cs.clone());
                    out.changes.extend(cs);
                    out.added += 1;
                    if levels == Levels::All && depth < MAX_DEPTH {
                        todo.extend(
                            in_scope(&work, id, Levels::All)
                                .into_iter()
                                .map(|i| (i, depth + 1)),
                        );
                    }
                }
            }
        }
    }
    Ok(out)
}

/// Removes the components the extension points in `scope` hold (ECU-076); `point` limits it
/// to one extension point of `scope`.
pub fn remove(doc: &Document, scope: ObjectId, point: Option<&str>) -> Vec<Change> {
    let mut out = Vec::new();
    // A removed component takes what its own extension points hold with it, so those are
    // not removed a second time when its turn as an owner comes.
    let mut gone = std::collections::HashSet::new();
    for owner in in_scope(doc, scope, Levels::All) {
        if gone.contains(&owner) {
            continue;
        }
        for ph in extension_points(doc, owner) {
            if point.is_some_and(|n| n != cm::name(ph)) || (point.is_some() && owner != scope) {
                continue;
            }
            for h in held(doc, owner, cm::name(ph)) {
                let cs = cc::remove_instance(doc, h.id);
                gone.extend(cs.iter().map(Change::target));
                out.extend(cs);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config_model::AssemblyKind;

    struct M {
        doc: Document,
        project: ObjectId,
        root: ObjectId,
        feeder: ObjectId,
    }

    #[test]
    fn numbers_are_validated_and_slow_selections_named() {
        // ECM-024: the validation, not the placement, checks the number; a model variable
        // says from how many classes on a selection formula is warned about.
        let mut m = model();
        let ph = m.doc.of_class(cc::PLACEHOLDER_CLASS).next().unwrap().id;
        assert!(multiplicity_problems(&m.doc).is_empty());
        let number = |doc: &mut Document, n: &str| {
            let c = Change::set(ph, cc::MULTIPLICITY_KEY, Value::Text(n.into()));
            apply(doc, vec![c]);
        };
        number(&mut m.doc, "1..2");
        let p = multiplicity_problems(&m.doc);
        assert_eq!(p.len(), 1);
        assert_eq!(p[0].0, m.feeder);
        assert!(p[0].1.contains("Sensors holds 0"), "{p:?}");
        let warned = |p: &crate::config_maintenance::Problem| p.id == m.feeder;
        assert!(
            crate::config_maintenance::validate(&m.doc)
                .iter()
                .any(warned)
        );
        // The project sees the variants once it imports their library.
        let mut im = cm::imports(m.doc.get(m.project).unwrap());
        im.push("V".into());
        let c = cm::set_imports(&m.doc, m.project, &im).unwrap();
        apply(&mut m.doc, vec![c]);
        let cs = cc::set_placeholder_options(&m.doc, ph, true, "true").unwrap();
        apply(&mut m.doc, cs);
        let feeder = cc::class_named(&m.doc, "B.Feeder").unwrap().id;
        let below = ["Optical", "Inductive", "Capacitive"].map(String::from);
        apply(&mut m.doc, cc::set_levels(feeder, &below, true));
        let u = update(&m.doc, m.feeder, None, Levels::One, false).unwrap();
        assert!(u.messages.is_empty(), "{:?}", u.messages);
        apply(&mut m.doc, u.changes);
        let p = multiplicity_problems(&m.doc);
        assert!(p[0].1.contains("Sensors holds 3"), "{p:?}");
        let root = cm::root(&m.doc).unwrap().id;
        apply(
            &mut m.doc,
            vec![Change::set(root, CLASS_WARNING_KEY, Value::Int(2))],
        );
        let u = update(&m.doc, m.feeder, None, Levels::One, false).unwrap();
        assert_eq!(u.messages.len(), 1, "{:?}", u.messages);
        assert!(
            u.messages[0].contains("for 3 components"),
            "{:?}",
            u.messages
        );
    }

    #[test]
    fn interfaces_name_where_they_are_declared() {
        // ECM-024: own interfaces before inherited ones; those an interface extends too.
        let m = model();
        let c = cc::class_named(&m.doc, "V.Inductive").unwrap();
        let of = |n: &str| cc::class_named(&m.doc, n).unwrap().id;
        assert_eq!(
            cc::declared_interfaces(&m.doc, c),
            [
                ("I.IInductive".to_string(), c.id),
                ("I.IPosition".to_string(), of("I.IInductive")),
            ]
        );
        let names = |n: &str| vec![n.to_string()];
        assert!(cc::set_interfaces(&m.doc, c.id, &names("V.Optical")).is_err());
        let circle = cc::set_interfaces(&m.doc, of("I.IPosition"), &names("I.IInductive"));
        assert!(circle.is_err(), "it would extend itself");
        assert!(cc::set_interfaces(&m.doc, c.id, &names("I.IPosition")).is_ok());
    }

    #[test]
    fn extension_points_of_discipline_components_fill_the_structure() {
        // ECM-024: usable on discipline components: a page with an extension point for
        // fragments of a library of its own.
        use crate::config_discipline as cd;
        let mut doc = Document::new();
        doc.insert(cm::new_model());
        let b = lib(&mut doc, "B", &["Base", "Schematic"]);
        let machine = class(&mut doc, b, "Machine", cc::MECHATRONIC, &[]);
        apply(&mut doc, cc::set_levels(machine, &[], true));
        let page = class(&mut doc, b, "MotorPage", cd::PAGE, &[]);
        apply(&mut doc, vec![cd::set_resource(page, "motor.sschpm")]);
        let (_, c) = cc::add_parameter(&doc, page, "S1", "Socket", "", "P").unwrap();
        apply(&mut doc, vec![c]);
        let (ph, c) = cc::add_placeholder(&doc, page, "Parts", cd::FRAGMENT, "0..4").unwrap();
        apply(&mut doc, vec![c]);
        let cs = cc::set_placeholder_options(&doc, ph, true, "$Count").unwrap();
        apply(&mut doc, cs);
        let (_, c) = cc::add_installed(&doc, machine, "Page", "B.MotorPage").unwrap();
        apply(&mut doc, vec![c]);
        let v = lib(&mut doc, "V", &["Base", "Schematic", "B"]);
        for (n, count) in [("Starter", "2"), ("Brake", "0")] {
            let f = class(&mut doc, v, n, cd::FRAGMENT, &[]);
            apply(&mut doc, vec![cd::set_resource(f, "part.sschwm")]);
            for (p, ty, t) in [("EP", "Plug", "P"), ("Count", "Integer", count)] {
                let (_, c) = cc::add_parameter(&doc, f, p, ty, "", t).unwrap();
                apply(&mut doc, vec![c]);
            }
        }
        let imports = ["B".to_string(), "V".to_string()];
        let (p, cs) = cm::add_assembly(&doc, AssemblyKind::Project, "P", &imports).unwrap();
        apply(&mut doc, cs);
        let root = cm::mechatronic_root_of(&doc, p).unwrap();
        let (_, cs) = cc::instantiate(&doc, root, "B.Machine", "M", None).unwrap();
        apply(&mut doc, cs);
        let u = update(&doc, root, None, Levels::All, true).unwrap();
        assert_eq!((u.added, u.messages.len()), (2, 0), "{:?}", u.messages);
        apply(&mut doc, u.changes);
        let plan = cd::plan(&doc, root, &cd::Rules::default());
        assert!(plan.messages.is_empty(), "{:?}", plan.messages);
        assert_eq!(plan.pages[0].sockets[0].fragments.len(), 2);
    }

    fn apply(doc: &mut Document, cs: Vec<Change>) {
        apply_raw(doc, cs);
    }

    fn lib(doc: &mut Document, name: &str, imports: &[&str]) -> ObjectId {
        let im: Vec<String> = imports.iter().map(|s| (*s).to_string()).collect();
        let (id, cs) = cm::add_assembly(doc, AssemblyKind::Library, name, &im).unwrap();
        apply(doc, cs);
        id
    }

    fn class(doc: &mut Document, l: ObjectId, name: &str, sup: &str, ifaces: &[&str]) -> ObjectId {
        let ifaces: Vec<String> = ifaces.iter().map(|s| (*s).to_string()).collect();
        let (id, c) = cc::add_class(doc, l, name, sup, &ifaces).unwrap();
        apply(doc, vec![c]);
        id
    }

    /// I: interfaces IPosition and IInductive (extends IPosition). B: Feeder with the
    /// extension point Sensors (IPosition) and the parameter X. V: three sensor macros.
    fn model() -> M {
        let mut doc = Document::new();
        doc.insert(cm::new_model());
        let i = lib(&mut doc, "I", &["Base"]);
        for (n, ext) in [("IPosition", &[][..]), ("IInductive", &["I.IPosition"][..])] {
            let id = class(&mut doc, i, n, cc::MECHATRONIC, ext);
            apply(&mut doc, vec![cc::set_interface(id, true)]);
        }
        let b = lib(&mut doc, "B", &["Base", "I"]);
        let feeder = class(&mut doc, b, "Feeder", cc::MECHATRONIC, &[]);
        apply(&mut doc, cc::set_levels(feeder, &[], true));
        let (_, c) = cc::add_parameter(&doc, feeder, "X", "String", "", "A1").unwrap();
        apply(&mut doc, vec![c]);
        let (ph, c) = cc::add_placeholder(&doc, feeder, "Sensors", "I.IPosition", "*").unwrap();
        apply(&mut doc, vec![c]);
        let cs = cc::set_placeholder_options(&doc, ph, true, "").unwrap();
        apply(&mut doc, cs);
        let v = lib(&mut doc, "V", &["Base", "I"]);
        for (n, iface, code) in [
            ("Optical", "I.IPosition", "B7"),
            ("Inductive", "I.IInductive", "A2"),
            ("Capacitive", "I.IPosition", "A3"),
        ] {
            let id = class(&mut doc, v, n, cc::MECHATRONIC, &[iface]);
            let (_, c) = cc::add_parameter(&doc, id, "Code", "String", "", code).unwrap();
            apply(&mut doc, vec![c]);
        }
        let (project, cs) =
            cm::add_assembly(&doc, AssemblyKind::Project, "P", &["B".into()]).unwrap();
        apply(&mut doc, cs);
        let root = cm::mechatronic_root_of(&doc, project).unwrap();
        let (feeder, cs) = cc::instantiate(&doc, root, "B.Feeder", "F1", None).unwrap();
        apply(&mut doc, cs);
        M {
            doc,
            project,
            root,
            feeder,
        }
    }

    fn held_classes(m: &M) -> Vec<String> {
        let mut v: Vec<String> = held(&m.doc, m.feeder, "Sensors")
            .into_iter()
            .map(|o| o.text(cc::OF_KEY).to_string())
            .collect();
        v.sort();
        v
    }

    fn set_selection(m: &mut M, f: &str) {
        let c = cc::class_named(&m.doc, "B.Feeder").unwrap();
        let ph = cc::placeholders(&m.doc, c)[0].id;
        let cs = cc::set_placeholder_options(&m.doc, ph, true, f).unwrap();
        apply(&mut m.doc, cs);
    }

    fn run(m: &mut M, levels: Levels) -> Update {
        let u = update(&m.doc, m.root, None, levels, true).unwrap();
        apply(&mut m.doc, u.changes.clone());
        u
    }

    #[test]
    fn importing_a_variant_library_and_updating_fills_the_extension_points() {
        // ECT-026 AC; ECM-024 (interfaces extending interfaces).
        let mut m = model();
        let u = run(&mut m, Levels::All);
        assert_eq!(u.added, 0, "V is not imported yet");
        let c = cm::set_imports(&m.doc, m.project, &["B".into(), "V".into()]).unwrap();
        apply(&mut m.doc, vec![c]);
        let u = run(&mut m, Levels::All);
        assert_eq!(u.added, 3);
        assert_eq!(
            held_classes(&m),
            ["V.Capacitive", "V.Inductive", "V.Optical"]
        );
        // A second update changes nothing; remove empties the point.
        assert_eq!(run(&mut m, Levels::All).changes.len(), 0);
        let cs = remove(&m.doc, m.root, None);
        apply(&mut m.doc, cs);
        assert!(held_classes(&m).is_empty());
    }

    #[test]
    fn selection_formulas_choose_and_an_update_replaces_only_the_invalid() {
        // ECM-024 AC (mc.$X … startsWith('A')), ECU-076 AC.
        let mut m = model();
        let c = cm::set_imports(&m.doc, m.project, &["B".into(), "V".into()]).unwrap();
        apply(&mut m.doc, vec![c]);
        set_selection(&mut m, "=mc.$X.startsWith('A') and $Code.startsWith('A')");
        run(&mut m, Levels::One);
        assert_eq!(held_classes(&m), ["V.Capacitive", "V.Inductive"]);
        let inductive = held(&m.doc, m.feeder, "Sensors")
            .into_iter()
            .find(|o| o.text(cc::OF_KEY) == "V.Inductive")
            .unwrap()
            .id;
        // A rule change: only A2 now. Capacitive goes; Inductive is the same component.
        set_selection(&mut m, "=$Code = 'A2'");
        let u = run(&mut m, Levels::One);
        assert_eq!((u.added, u.removed), (0, 1));
        assert_eq!(held_classes(&m), ["V.Inductive"]);
        assert!(m.doc.get(inductive).is_some(), "kept, not replaced");
        // Counts: an Integer inserts that many; a manual update beyond the maximum refuses.
        set_selection(&mut m, "=if $Code = 'A2' then 2 else 0");
        run(&mut m, Levels::One);
        assert_eq!(held_classes(&m), ["V.Inductive", "V.Inductive"]);
        let c = cc::class_named(&m.doc, "B.Feeder").unwrap();
        let ph = cc::placeholders(&m.doc, c)[0].id;
        apply(
            &mut m.doc,
            vec![Change::set(
                ph,
                cc::MULTIPLICITY_KEY,
                Value::Text("0..1".into()),
            )],
        );
        assert!(update(&m.doc, m.root, None, Levels::One, true).is_err());
        assert!(update(&m.doc, m.root, None, Levels::One, false).is_ok());
        // An unreadable result counts one, with a message.
        set_selection(&mut m, "='yes'");
        let mut messages = Vec::new();
        let c = candidates(&m.doc, m.feeder, "Sensors", None, &mut messages).unwrap();
        assert_eq!(c.len(), 3);
        assert_eq!(messages.len(), 3);
    }

    #[test]
    fn removing_nested_extension_points_removes_each_component_once() {
        // A sensor with an extension point of its own, filled by the update: removing from
        // the root takes the sensor and its content once each, so the changes apply.
        let mut m = model();
        let c = cm::set_imports(&m.doc, m.project, &["B".into(), "V".into()]).unwrap();
        apply(&mut m.doc, vec![c]);
        let optical = cc::class_named(&m.doc, "V.Optical").unwrap().id;
        let (ph, c) = cc::add_placeholder(&m.doc, optical, "Inner", "I.IInductive", "*").unwrap();
        apply(&mut m.doc, vec![c]);
        let cs = cc::set_placeholder_options(&m.doc, ph, true, "").unwrap();
        apply(&mut m.doc, cs);
        let u = run(&mut m, Levels::All);
        assert_eq!(u.added, 4, "three sensors and one inside the optical one");
        let cs = remove(&m.doc, m.root, None);
        let targets: Vec<ObjectId> = cs.iter().map(Change::target).collect();
        let unique: std::collections::HashSet<_> = targets.iter().collect();
        assert_eq!(targets.len(), unique.len(), "{targets:?}");
        let mut s =
            crate::command::Session::new(m.doc.clone(), crate::props::PropertyRegistry::standard());
        s.commit("remove", cs).unwrap();
    }

    #[test]
    fn the_class_limit_caps_the_classes_tested() {
        // ECA-049 AC.
        let mut m = model();
        let c = cm::set_imports(&m.doc, m.project, &["B".into(), "V".into()]).unwrap();
        apply(&mut m.doc, vec![c]);
        assert_eq!(class_limit(&m.doc), None);
        let vars = std::collections::BTreeMap::from([(CLASS_LIMIT_KEY.into(), "2".into())]);
        let cs = crate::config_model_vars::set(&m.doc, &vars).unwrap();
        apply(&mut m.doc, cs);
        let limit = class_limit(&m.doc);
        assert_eq!(limit, Some(2));
        let mut messages = Vec::new();
        set_selection(&mut m, "='x'");
        let c = candidates(&m.doc, m.feeder, "Sensors", limit, &mut messages).unwrap();
        assert_eq!(
            (c.len(), messages.len()),
            (2, 2),
            "only two classes are tested"
        );
    }
}
