//! Configurator actions (T11.6, ADR-0176; spec ECC-023, ECM-028, ECU-047, ECU-062): sequence
//! selection actions in libraries, each a table of command calls, shown on the components of
//! their class, and the abort-on-error command that stops a chain once a call failed.

use crate::command::Change;
use crate::config_component::{self as cc, Datum};
use crate::config_model as cm;
use crate::object::{Document, Object, ObjectId};
use crate::value::Value;

pub const ACTION_CLASS: &str = "config_action";
pub const CALL_CLASS: &str = "config_command_call";
/// An action's display name, popup path, class, where it shows and how many objects it takes.
pub const LABEL_KEY: &str = "config_action.label";
pub const PATH_KEY: &str = "config_action.path";
pub const FOR_CLASS_KEY: &str = "config_action.for_class";
pub const IN_LIBRARY_KEY: &str = "config_action.in_library";
pub const IN_PROJECT_KEY: &str = "config_action.in_project";
pub const COUNT_KEY: &str = "config_action.selection_count";
/// The image shown beside it, and whether the project catalog shows it as a button.
pub const IMAGE_KEY: &str = "config_action.image";
pub const TOOLBAR_KEY: &str = "config_action.toolbar";
/// A call's command id, its argument formulas (one per line) and its place.
pub const COMMAND_KEY: &str = "config_call.command";
pub const ARGUMENTS_KEY: &str = "config_call.arguments";
pub const ORDER_KEY: &str = "config_call.order";

/// The prefixes of configurator commands among the actions: the configurator's own
/// (ADR-0176), the text disciplines' (ECU-087) and the customizing library's (ECU-049).
pub const PREFIXES: [&str; 4] = ["config.", "textdiscipline.", "customizing.", "jobserver."];

/// One entry of the command catalogue (ECU-048): the reference's id, Seized Schematic's (none
/// for a command not built yet) and the requirement specifying it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Listed {
    pub reference: &'static str,
    pub id: Option<&'static str>,
    pub requirement: &'static str,
}

const fn listed(reference: &'static str, id: &'static str, requirement: &'static str) -> Listed {
    Listed {
        reference,
        id: Some(id),
        requirement,
    }
}

const fn planned(reference: &'static str, requirement: &'static str) -> Listed {
    Listed {
        reference,
        id: None,
        requirement,
    }
}

/// The command catalogue of ECU-048: every command the system libraries ship, under the
/// reference's id and Seized Schematic's.
pub const CATALOGUE: &[Listed] = &[
    listed(
        "ecad.run_external_script",
        "config.run_external_script",
        "ECU-048",
    ),
    listed("ecad.generate_code", "config.generate_code", "ECU-050"),
    listed(
        "ecad.generate_project",
        "config.generate_project",
        "ECU-051",
    ),
    listed(
        "ecad.generate_project_from_typical",
        "config.generate_from_typical",
        "ECU-052",
    ),
    listed(
        "ecad.generate_structure",
        "config.generate_structure",
        "ECU-053",
    ),
    listed(
        "ecad.generate_parts_archive",
        "config.generate_parts_archive",
        "ECU-054",
    ),
    listed(
        "ecad.generate_macro_and_parts_archive",
        "config.generate_macro_archive",
        "ECU-055",
    ),
    listed(
        "ecad.generate_instruction_xml",
        "config.generate_instructions",
        "ECU-056",
    ),
    listed("ecad.open_component", "config.generate_and_open", "ECU-057"),
    listed(
        "ecad.open_pages",
        "config.generate_and_open_pages",
        "ECU-058",
    ),
    listed("ecad.open_project", "config.open_schematic", "ECU-059"),
    listed("ecad.open_all_diagrams", "config.open_schematic", "ECU-060"),
    listed("ecad.update_pages", "config.update_pages", "ECU-061"),
    listed("engineering.abort_on_error", ABORT_ON_ERROR, "ECU-062"),
    listed("engineering.clear_values", "config.clear_values", "ECU-063"),
    listed("engineering.copy_files", "config.copy_files", "ECU-064"),
    listed(
        "engineering.create_instance",
        "config.create_instance",
        "ECU-065",
    ),
    listed("engineering.export_model", "config.export_model", "ECU-066"),
    listed(
        "engineering.export_project_changes",
        "config.export_project_changes",
        "ECU-067",
    ),
    listed(
        "engineering.import_project_changes",
        "config.import_project_changes",
        "ECU-068",
    ),
    listed(
        "engineering.create_project_from_changes",
        "config.create_project_from_changes",
        "ECU-068",
    ),
    listed("engineering.import_model", "config.import_model", "ECU-069"),
    listed(
        "engineering.export_problem_report",
        "config.export_problem_report",
        "ECU-070",
    ),
    listed("engineering.import_csv", "config.import_csv", "ECU-071"),
    listed("engineering.import_xml", "config.import_xml", "ECU-072"),
    listed("engineering.import_excel", "config.import_excel", "ECU-073"),
    listed("engineering.import_imx", "config.import_imx", "ECU-074"),
    listed(
        "engineering.import_imx_with_template",
        "config.import_imx_with_template",
        "ECU-074",
    ),
    listed(
        "engineering.import_libraries",
        "config.import_libraries",
        "ECU-075",
    ),
    listed(
        "engineering.remove_libraries",
        "config.remove_libraries",
        "ECU-075",
    ),
    listed(
        "engineering.remove_libraries_and_extensions",
        "config.remove_libraries_and_extensions",
        "ECU-075",
    ),
    listed(
        "engineering.update_extensions",
        "config.update_extensions",
        "ECU-076",
    ),
    listed(
        "engineering.remove_extensions",
        "config.remove_extensions",
        "ECU-076",
    ),
    listed("engineering.new_project", "config.new_project", "ECU-077"),
    listed("engineering.open", "config.open", "ECU-078"),
    listed(
        "engineering.open_resource",
        "config.open_resource",
        "ECU-078",
    ),
    listed("engineering.save", "config.save", "ECU-079"),
    listed("engineering.send_mail", "config.send_mail", "ECU-080"),
    listed("engineering.write_json", "config.write_json", "ECU-081"),
    listed(
        "engineering.write_json_file",
        "config.import_json",
        "ECU-082",
    ),
    listed("engineering.start_cache", "config.start_cache", "ECU-083"),
    listed("engineering.stop_cache", "config.stop_cache", "ECU-083"),
    listed(
        "engineering.update_static_disabler",
        "config.update_variants",
        "ECU-084",
    ),
    listed("engineering.zip", "config.zip", "ECU-085"),
    listed(
        "jobserver.mark_file_for_download",
        "jobserver.mark_file_for_download",
        "ECU-086",
    ),
    listed("jobserver.put_result", "jobserver.put_result", "ECU-086"),
    listed(
        "jobserver.set_progress_message",
        "jobserver.set_progress_message",
        "ECU-086",
    ),
    planned("textdiscipline.*", "ECU-087"),
    listed(
        "customizing.get_parts_data",
        "customizing.get_parts_data",
        "ECU-049",
    ),
    listed(
        "customizing.sync_parts_xml_to_db",
        "customizing.sync_parts_xml_to_db",
        "ECU-049",
    ),
];

/// Whether action `name` is a configurator command, which sequences, forms and formulas call.
pub fn is_command(name: &str) -> bool {
    PREFIXES.iter().any(|p| name.starts_with(p))
}
/// The command that stops the rest of a chain once a call before it failed (ECU-062).
pub const ABORT_ON_ERROR: &str = "config.abort_on_error";

/// Whether selection count `spec` (`1`, `1..2`, `3..6`, `+`) takes `n` objects.
pub fn count_accepts(spec: &str, n: usize) -> bool {
    match spec.trim() {
        "" | "+" => n >= 1,
        s => match s.split_once("..") {
            Some((lo, hi)) => {
                let lo: usize = lo.trim().parse().unwrap_or(1);
                match hi.trim() {
                    "n" | "*" | "+" => n >= lo,
                    h => h.parse().is_ok_and(|h: usize| (lo..=h).contains(&n)),
                }
            }
            None => s.parse() == Ok(n),
        },
    }
}

/// New sequence action `name` in library or unit `parent` for components of `for_class`.
pub fn add_action(
    doc: &Document,
    parent: ObjectId,
    name: &str,
    label: &str,
    for_class: &str,
    count: &str,
) -> Result<(ObjectId, Change), String> {
    doc.get(parent)
        .filter(|o| o.class == cm::ASSEMBLY_CLASS || o.class == cm::UNIT_CLASS)
        .ok_or("An action goes into a library or a unit")?;
    let name = name.trim();
    cm::check_name(name)?;
    // A system type serves too: a text discipline's actions apply to every mechatronic
    // component (ECM-037).
    if cc::class_named(doc, for_class).is_none() && !cc::is_system_type(for_class) {
        return Err(format!("There is no class {for_class}"));
    }
    if doc
        .children(parent)
        .any(|o| o.class == ACTION_CLASS && cm::name(o) == name)
    {
        return Err(format!("There is an action named {name} here already"));
    }
    let mut o = Object::new(ACTION_CLASS);
    o.parent = Some(parent);
    for (k, v) in [
        (cm::NAME_KEY, Value::Text(name.into())),
        (LABEL_KEY, Value::Text(label.trim().into())),
        (FOR_CLASS_KEY, Value::Text(for_class.into())),
        (COUNT_KEY, Value::Text(count.trim().into())),
        (IN_PROJECT_KEY, Value::Bool(true)),
    ] {
        o.props.insert_raw(k, 0, v);
    }
    Ok((o.id, Change::Insert(o)))
}

/// A new row of action `action`: command `command` with argument formulas `arguments`, last.
pub fn add_call(
    doc: &Document,
    action: ObjectId,
    command: &str,
    arguments: &[String],
) -> Result<Change, String> {
    doc.get(action)
        .filter(|o| o.class == ACTION_CLASS)
        .ok_or("No such action")?;
    // ADR-0181: a command of the model counts as one, by absolute name.
    if !is_command(command) && crate::config_method::command_named(doc, command).is_none() {
        return Err(format!("{command} is no configurator command"));
    }
    for a in arguments {
        if crate::config_formula::is_formula(a) {
            crate::config_formula::parse(a)?;
        }
    }
    let next = calls(doc, action).len() as i64;
    let mut o = Object::new(CALL_CLASS);
    o.parent = Some(action);
    o.props
        .insert_raw(COMMAND_KEY, 0, Value::Text(command.into()));
    o.props
        .insert_raw(ARGUMENTS_KEY, 0, Value::Text(arguments.join("\n")));
    o.props.insert_raw(ORDER_KEY, 0, Value::Int(next));
    Ok(Change::Insert(o))
}

/// Action `action`'s calls in order: command and argument texts.
pub fn calls(doc: &Document, action: ObjectId) -> Vec<(String, Vec<String>)> {
    let mut v: Vec<&Object> = doc
        .children(action)
        .filter(|o| o.class == CALL_CLASS)
        .collect();
    v.sort_by_key(|o| o.get(ORDER_KEY).and_then(Value::as_int).unwrap_or(0));
    v.into_iter()
        .map(|o| {
            (
                o.text(COMMAND_KEY).to_string(),
                o.text(ARGUMENTS_KEY)
                    .lines()
                    .filter(|l| !l.trim().is_empty())
                    .map(String::from)
                    .collect(),
            )
        })
        .collect()
}

/// A sequence action as its editor holds it (ECC-023).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Sequence {
    pub name: String,
    pub label: String,
    /// The popup path, its parts separated by slashes.
    pub path: String,
    pub for_class: String,
    pub in_library: bool,
    pub in_project: bool,
    /// How many objects it takes: `1`, `1..2`, `3..6`, `+`.
    pub count: String,
    pub image: String,
    pub toolbar: bool,
    /// The calls in order: command and argument formulas.
    pub calls: Vec<(String, Vec<String>)>,
}

/// Action `id` as its editor shows it.
pub fn sequence(doc: &Document, id: ObjectId) -> Option<Sequence> {
    let a = doc.get(id).filter(|o| o.class == ACTION_CLASS)?;
    let on = |k: &str| a.get(k).and_then(Value::as_bool) == Some(true);
    Some(Sequence {
        name: cm::name(a).to_string(),
        label: a.text(LABEL_KEY).to_string(),
        path: a.text(PATH_KEY).to_string(),
        for_class: a.text(FOR_CLASS_KEY).to_string(),
        in_library: on(IN_LIBRARY_KEY),
        in_project: on(IN_PROJECT_KEY),
        count: a.text(COUNT_KEY).to_string(),
        image: a.text(IMAGE_KEY).to_string(),
        toolbar: on(TOOLBAR_KEY),
        calls: calls(doc, id),
    })
}

/// Whether `spec` names a number of objects [`count_accepts`] reads.
fn count_reads(spec: &str) -> bool {
    let number = |t: &str| t.trim().parse::<usize>().is_ok();
    match spec.trim() {
        "" | "+" => true,
        s => match s.split_once("..") {
            Some((lo, hi)) => number(lo) && (matches!(hi.trim(), "n" | "*" | "+") || number(hi)),
            None => number(s),
        },
    }
}

/// The changes making action `id` what `s` says (ECC-023): refused where its class, its count,
/// a command or an argument does not read.
pub fn set_sequence(doc: &Document, id: ObjectId, s: &Sequence) -> Result<Vec<Change>, String> {
    let old = sequence(doc, id).ok_or("No such action")?;
    if cc::class_named(doc, &s.for_class).is_none() && !cc::is_system_type(&s.for_class) {
        return Err(format!("There is no class {}", s.for_class));
    }
    if !count_reads(&s.count) {
        return Err(format!(
            "{} is no number of objects (1, 1..2, 3..6, +)",
            s.count
        ));
    }
    let mut out = Vec::new();
    if s.name.trim() != old.name {
        out.extend(cc::rename(doc, id, &s.name)?);
    }
    for (k, new, was) in [
        (LABEL_KEY, &s.label, &old.label),
        (PATH_KEY, &s.path, &old.path),
        (FOR_CLASS_KEY, &s.for_class, &old.for_class),
        (COUNT_KEY, &s.count, &old.count),
        (IMAGE_KEY, &s.image, &old.image),
    ] {
        if new != was {
            out.push(Change::set(id, k, Value::Text(new.trim().into())));
        }
    }
    for (k, new, was) in [
        (IN_LIBRARY_KEY, s.in_library, old.in_library),
        (IN_PROJECT_KEY, s.in_project, old.in_project),
        (TOOLBAR_KEY, s.toolbar, old.toolbar),
    ] {
        if new != was {
            out.push(Change::set(id, k, Value::Bool(new)));
        }
    }
    if s.calls != old.calls {
        // The table is written anew: a call has nothing that refers to it.
        let mut work = doc.clone();
        let gone: Vec<Change> = doc
            .children(id)
            .filter(|o| o.class == CALL_CLASS)
            .map(|o| Change::Remove(o.id))
            .collect();
        crate::command::apply_raw(&mut work, gone.clone());
        out.extend(gone);
        for (command, arguments) in &s.calls {
            let c = add_call(&work, id, command.trim(), arguments)?;
            crate::command::apply_raw(&mut work, vec![c.clone()]);
            out.push(c);
        }
    }
    Ok(out)
}

/// The changes deleting action `id` with its calls.
pub fn remove_action(doc: &Document, id: ObjectId) -> Vec<Change> {
    doc.children(id)
        .map(|c| Change::Remove(c.id))
        .chain([Change::Remove(id)])
        .collect()
}

/// The class of a selected object: an instance's class, or a class itself.
fn class_of(doc: &Document, id: ObjectId) -> Option<(&Object, bool)> {
    let o = doc.get(id)?;
    match o.class.as_str() {
        cc::INSTANCE_CLASS => Some((cc::class_named(doc, o.text(cc::OF_KEY))?, true)),
        cc::CLASS_CLASS => Some((o, false)),
        _ => None,
    }
}

/// The actions offered on `selection` (ECC-023): those whose class every selected object
/// is of (subclasses included), visible where the selection lies, taking its count.
pub fn actions_for<'d>(doc: &'d Document, selection: &[ObjectId]) -> Vec<&'d Object> {
    let classes: Vec<(&Object, bool)> = selection
        .iter()
        .filter_map(|id| class_of(doc, *id))
        .collect();
    if classes.is_empty() || classes.len() != selection.len() {
        return Vec::new();
    }
    let mut v: Vec<&Object> = doc
        .of_class(ACTION_CLASS)
        .filter(|a| count_accepts(a.text(COUNT_KEY), selection.len()))
        .filter(|a| {
            classes.iter().all(|(c, in_project)| {
                let shown = if *in_project {
                    IN_PROJECT_KEY
                } else {
                    IN_LIBRARY_KEY
                };
                a.get(shown).and_then(Value::as_bool) == Some(true)
                    && cc::is_a(doc, c, a.text(FOR_CLASS_KEY))
            })
        })
        .collect();
    v.sort_by(|a, b| {
        a.text(PATH_KEY)
            .cmp(b.text(PATH_KEY))
            .then(a.text(LABEL_KEY).cmp(b.text(LABEL_KEY)))
    });
    v
}

/// A value as a command argument (ADR-0176): components by absolute name, maps as JSON.
pub fn argument_text(doc: &Document, d: &Datum) -> String {
    match d {
        Datum::Component(c) => cm::absolute_name(doc, *c),
        // ECT-038: a map (a web request's parameters) goes to a command as JSON, which
        // `config.write_json` and scripts read.
        Datum::Map(..) => crate::config_job::datum_json(doc, d).to_string(),
        Datum::List(l) => l
            .iter()
            .map(|x| argument_text(doc, x))
            .collect::<Vec<_>>()
            .join(", "),
        other => crate::config_discipline::text_of(doc, other),
    }
}

/// The object of absolute name `name` (a project component, class or unit).
pub fn named<'d>(doc: &'d Document, name: &str) -> Option<&'d Object> {
    doc.iter()
        .filter(|o| !cm::name(o).is_empty())
        .find(|o| cm::absolute_name(doc, o.id) == name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::apply_raw;
    use crate::config_model::AssemblyKind;

    #[test]
    fn actions_show_on_their_class_and_counts_match() {
        assert!(count_accepts("1", 1) && !count_accepts("1", 2));
        assert!(count_accepts("1..2", 2) && !count_accepts("1..2", 3));
        assert!(count_accepts("3..6", 6) && !count_accepts("3..6", 2));
        assert!(count_accepts("+", 9) && !count_accepts("+", 0));
        let mut doc = Document::new();
        doc.insert(cm::new_model());
        let (lib, cs) =
            cm::add_assembly(&doc, AssemblyKind::Library, "L", &["Base".into()]).unwrap();
        apply_raw(&mut doc, cs);
        for (n, sup) in [
            ("Motor", cc::MECHATRONIC),
            ("Ac", "L.Motor"),
            ("Lamp", cc::MECHATRONIC),
        ] {
            let (id, c) = cc::add_class(&doc, lib, n, sup, &[]).unwrap();
            apply_raw(&mut doc, vec![c]);
            apply_raw(&mut doc, cc::set_levels(id, &[], true));
        }
        let (a, c) = add_action(&doc, lib, "Prepare", "Prepare motor", "L.Motor", "1").unwrap();
        apply_raw(&mut doc, vec![c]);
        let c = add_call(&doc, a, "config.save", &[]).unwrap();
        apply_raw(&mut doc, vec![c]);
        let c = add_call(
            &doc,
            a,
            "config.set_value",
            &["=this".into(), "Speed".into(), "=5".into()],
        )
        .unwrap();
        apply_raw(&mut doc, vec![c]);
        assert!(add_call(&doc, a, "page.new", &[]).is_err());
        assert_eq!(
            calls(&doc, a)
                .iter()
                .map(|c| c.0.as_str())
                .collect::<Vec<_>>(),
            ["config.save", "config.set_value"]
        );
        let (p, cs) = cm::add_assembly(&doc, AssemblyKind::Project, "P", &["L".into()]).unwrap();
        apply_raw(&mut doc, cs);
        let root = cm::mechatronic_root_of(&doc, p).unwrap();
        let mut make = |n: &str, of: &str| {
            let (id, cs) = cc::instantiate(&doc, root, of, n, None).unwrap();
            apply_raw(&mut doc, cs);
            id
        };
        let ac = make("A1", "L.Ac");
        let lamp = make("H1", "L.Lamp");
        assert_eq!(actions_for(&doc, &[ac]).len(), 1, "a subclass instance");
        assert!(actions_for(&doc, &[lamp]).is_empty(), "another class");
        assert!(actions_for(&doc, &[ac, ac]).is_empty(), "the count");
        // Not shown on the class in the library unless asked.
        let motor = cc::class_named(&doc, "L.Motor").unwrap().id;
        assert!(actions_for(&doc, &[motor]).is_empty());
        assert_eq!(named(&doc, "P.A1").map(|o| o.id), Some(ac));
        assert_eq!(argument_text(&doc, &Datum::Component(ac)), "P.A1");
    }
}
