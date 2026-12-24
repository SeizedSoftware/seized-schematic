//! Working on configurator models for agents (MCP-007, MCP-008; ADR-0300): formulas, form UI
//! documents and models checked with line and column, form UI documents read and written,
//! commands and sequence actions run with typed arguments, and the 3D, PLC and text
//! disciplines generated; each answers what it made and the message log it left.

use std::path::PathBuf;

use seized_core::config_action as ca;
use seized_core::config_component as cc;
use seized_core::config_formula as cf;
use seized_core::config_log::{Entry, Log, Severity};
use seized_core::config_model as cm;
use seized_core::object::{Document, Object, ObjectId};
use serde_json::{Value as J, json};

use crate::mcp_config::{component, model, project, text};
use crate::state::AppState;

/// The disciplines every model has, beside its text and PLC disciplines.
const SCHEMATIC: &str = "schematic";
const LAYOUT_3D: &str = "layout3d";

fn severity(s: Severity) -> String {
    s.label().to_lowercase()
}

/// `f` run with a message log of its own; answers the messages it left, which then join the
/// user's log.
pub(crate) fn logged<T>(s: &mut AppState, f: impl FnOnce(&mut AppState) -> T) -> (T, Vec<J>) {
    let kept = s.config_workbench.as_mut().map(|w| {
        let own = Log::new(0, 0);
        std::mem::replace(&mut w.log, own)
    });
    let r = f(s);
    let mut out = Vec::new();
    if let (Some(mut log), Some(w)) = (kept, s.config_workbench.as_mut()) {
        let new = std::mem::take(&mut w.log);
        let doc = w.model.as_ref().map(|m| &m.session.doc);
        for e in &new.actions {
            messages(doc, e, &mut out);
        }
        log.actions.extend(new.actions);
        log.prune(seized_core::config_log::now());
        w.log = log;
    }
    (r, out)
}

fn messages(doc: Option<&Document>, e: &Entry, out: &mut Vec<J>) {
    let object = e.object.and_then(|id| doc?.get(id).map(|_| id));
    out.push(json!({
        "severity": severity(e.severity),
        "text": e.text,
        "object": object.and_then(|id| Some(cm::absolute_name(doc?, id))),
    }));
    for c in &e.children {
        messages(doc, c, out);
    }
}

// Checks (MCP-007)

pub fn validate_input() -> J {
    json!({
        "type": "object",
        "properties": {
            "formula": {"type": "string", "description": "A formula to check, with or without its leading ="},
            "form_ui": {"type": "string", "description": "A form UI document (XML) to check"},
            "within": {"type": "string", "description": "Only the problems of the open model below this library, unit, class or project, by absolute name"}
        }
    })
}

fn error_at(line: u32, column: u32, message: &str) -> J {
    json!({"severity": "error", "line": line, "column": column, "text": message})
}

/// The problems of form UI document `xml`: every one of the schema, else the first the
/// reader finds.
fn form_problems(xml: &str) -> Vec<J> {
    let found = seized_io::config_form_schema::check(xml);
    if !found.is_empty() {
        return found
            .iter()
            .map(|p| error_at(p.line, p.column, &p.message))
            .collect();
    }
    let Err(e) = seized_io::config_form_ui::parse(xml) else {
        return Vec::new();
    };
    // The reader names the line in its text.
    let at = e
        .strip_prefix("line ")
        .and_then(|r| r.split_once(": "))
        .and_then(|(n, message)| Some((n.parse().ok()?, message)));
    vec![match at {
        Some((line, message)) => error_at(line, 1, message),
        None => error_at(1, 1, &e),
    }]
}

/// Checks a formula, a form UI document, or the open model.
pub fn validate(s: &mut AppState, a: &J) -> Result<J, String> {
    let given = |k: &str| a.get(k).and_then(J::as_str);
    let problems = match (given("formula"), given("form_ui")) {
        (Some(_), Some(_)) => return Err("Give a `formula` or a `form_ui`, not both".into()),
        (Some(f), None) => cf::parse_at(f)
            .err()
            .map(|e| error_at(e.line, e.column, &e.message))
            .into_iter()
            .collect(),
        (None, Some(xml)) => form_problems(xml),
        (None, None) => model_problems(model(s)?, given("within"))?,
    };
    let ok = !problems.iter().any(|p| p["severity"] == "error");
    Ok(json!({"ok": ok, "problems": problems}))
}

fn model_problems(doc: &Document, within: Option<&str>) -> Result<Vec<J>, String> {
    use seized_core::config_maintenance as mt;
    let scope = match within {
        Some(n) => Some(
            ca::named(doc, n)
                .ok_or_else(|| format!("There is nothing named {n} in the model"))?
                .id,
        ),
        None => None,
    };
    let inside = |id: ObjectId| scope.is_none_or(|p| mt::within(doc, id, p));
    let about = |mut p: J, id: ObjectId, property: Option<&str>| {
        p["id"] = json!(id.0.to_string());
        p["object"] = json!(cm::absolute_name(doc, id));
        p["property"] = json!(property);
        p
    };
    let mut out: Vec<J> = mt::validate(doc)
        .into_iter()
        .filter(|p| inside(p.id))
        .map(|p| {
            let mut j = json!({"severity": severity(p.severity), "text": p.text});
            if let Some((_, line, column)) = p.at {
                j["line"] = json!(line);
                j["column"] = json!(column);
            }
            about(j, p.id, p.at.map(|(key, ..)| key))
        })
        .collect();
    let forms = doc.of_class(cc::CLASS_CLASS).filter(|c| inside(c.id));
    for c in forms {
        let xml = seized_core::config_form::form_ui(doc, c.id);
        if !xml.trim().is_empty() {
            let key = seized_core::config_form::FORM_UI_KEY;
            out.extend(
                form_problems(xml)
                    .into_iter()
                    .map(|p| about(p, c.id, Some(key))),
            );
        }
    }
    Ok(out)
}

// Form UI documents (MCP-008)

fn class<'d>(doc: &'d Document, name: &str) -> Result<&'d Object, String> {
    cc::class_named(doc, name)
        .or_else(|| {
            ObjectId::parse(name)
                .and_then(|id| doc.get(id))
                .filter(|o| o.class == cc::CLASS_CLASS)
        })
        .ok_or_else(|| format!("There is no class {name}"))
}

pub fn form_ui_input() -> J {
    json!({
        "type": "object",
        "properties": {
            "class": {"type": "string", "description": "The class, by absolute name or id"}
        },
        "required": ["class"]
    })
}

/// The form UI document of a class, those it inherits by name, and its problems.
pub fn form_ui(s: &mut AppState, a: &J) -> Result<J, String> {
    let doc = model(s)?;
    let c = class(doc, text(a, "class"))?;
    let xml = seized_core::config_form::form_ui(doc, c.id);
    let inherited: Vec<String> = cc::ancestors(doc, c)
        .into_iter()
        .filter(|x| x.id != c.id)
        .filter(|x| {
            !seized_core::config_form::form_ui(doc, x.id)
                .trim()
                .is_empty()
        })
        .map(|x| cm::absolute_name(doc, x.id))
        .collect();
    let parameters: Vec<J> = cc::parameters(doc, c)
        .iter()
        .map(|p| json!({"name": cm::name(p), "type": cc::param_type(doc, p)}))
        .collect();
    Ok(json!({
        "class": cm::absolute_name(doc, c.id),
        "form_ui": xml,
        "inherits_from": inherited,
        "parameters": parameters,
        "problems": if xml.trim().is_empty() { Vec::new() } else { form_problems(xml) },
    }))
}

pub fn set_form_ui_input() -> J {
    json!({
        "type": "object",
        "properties": {
            "class": {"type": "string", "description": "The class, by absolute name or id"},
            "form_ui": {"type": "string", "description": "The whole document (XML): `uis` with its `form` pages; empty removes it. Its schema is resource seized://guidance/form-ui"}
        },
        "required": ["class", "form_ui"]
    })
}

/// Writes a class's form UI document; one with problems is refused, each named with its line
/// and column.
pub fn set_form_ui(s: &mut AppState, a: &J) -> Result<J, String> {
    let xml = text(a, "form_ui");
    let id = class(model(s)?, text(a, "class"))?.id;
    let problems = if xml.trim().is_empty() {
        Vec::new()
    } else {
        form_problems(xml)
    };
    if !problems.is_empty() {
        let list: Vec<String> = problems
            .iter()
            .map(|p| {
                format!(
                    "line {}, column {}: {}",
                    p["line"],
                    p["column"],
                    p["text"].as_str().unwrap_or("")
                )
            })
            .collect();
        return Err(format!("The document is not valid. {}", list.join("; ")));
    }
    s.config_commit(
        "Form UI",
        vec![seized_core::config_form::set_form_ui(id, xml)],
    )?;
    form_ui(s, &json!({"class": id.0.to_string()}))
}

// Commands and sequence actions (MCP-008)

pub fn commands_input() -> J {
    json!({
        "type": "object",
        "properties": {
            "component": {"type": "string", "description": "Also the sequence actions offered on this component, by id or dotted name"},
            "text": {"type": "string", "description": "Only commands whose name or meaning holds this text"}
        }
    })
}

/// Registry command `name` where agents may run it: one that needs the window would only
/// wait for the user.
fn command<'r>(s: &'r AppState, name: &str) -> Option<&'r seized_core::action::ActionDef> {
    s.actions
        .get(name)
        // An action whose place a tool of the same name takes is a command all the same.
        .filter(|d| {
            ca::is_command(d.id)
                && (crate::mcp_offer::offered_to_agents(d)
                    || crate::mcp_tools::curated().any(|t| t.name == d.id))
        })
}

/// The configurator's commands with their parameters, the model's own, and the sequence
/// actions of a component.
pub fn commands(s: &mut AppState, a: &J) -> Result<J, String> {
    use seized_core::config_method as cmeth;
    let doc = model(s)?;
    let wanted = text(a, "text").to_lowercase();
    let matches = |name: &str, meaning: &str| {
        wanted.is_empty()
            || name.to_lowercase().contains(&wanted)
            || meaning.to_lowercase().contains(&wanted)
    };
    let mut built_in: Vec<J> = s
        .actions
        .defs()
        .filter(|d| command(s, d.id).is_some() && matches(d.id, d.description))
        .map(|d| {
            json!({
                "command": d.id,
                "meaning": d.description,
                "parameters": d.params.iter().map(|p| json!({
                    "name": p.name, "required": !p.optional, "meaning": p.description,
                })).collect::<Vec<_>>(),
            })
        })
        .collect();
    built_in.sort_by_key(|c| c["command"].to_string());
    let own: Vec<J> = doc
        .of_class(cmeth::COMMAND_CLASS)
        .filter_map(|c| {
            let name = cm::absolute_name(doc, c.id);
            let method = cmeth::command_method(doc, c.id).ok()?;
            let arguments = cmeth::arguments_of(method.text(cmeth::ARGUMENTS_KEY)).ok()?;
            matches(&name, "").then(|| {
                json!({
                    "command": name,
                    "parameters": arguments.iter()
                        .map(|(n, t)| json!({"name": n, "type": t}))
                        .collect::<Vec<_>>(),
                })
            })
        })
        .collect();
    let mut out = json!({"commands": built_in, "model_commands": own});
    if let Some(c) = a.get("component").and_then(J::as_str) {
        let id = component(doc, c)?;
        out["actions"] = json!(
            ca::actions_for(doc, &[id])
                .into_iter()
                .map(|x| json!({
                    "action": cm::absolute_name(doc, x.id),
                    "label": x.text(ca::LABEL_KEY),
                    "calls": ca::calls(doc, x.id).into_iter()
                        .map(|(command, arguments)| json!({"command": command, "arguments": arguments}))
                        .collect::<Vec<_>>(),
                }))
                .collect::<Vec<_>>()
        );
    }
    Ok(out)
}

pub fn run_command_input() -> J {
    json!({
        "type": "object",
        "properties": {
            "command": {"type": "string", "description": "A command as `config.commands` lists it"},
            "arguments": {"type": "array", "description": "Its arguments in order: text, numbers, booleans and lists; a component by its dotted name; a text starting with = is a formula, evaluated on the first of `components`"},
            "action": {"type": "string", "description": "Instead: a sequence action, by absolute name or label, run on `components`"},
            "components": {"type": "array", "items": {"type": "string"}, "description": "The selected components, by id or dotted name"}
        }
    })
}

/// Runs a command or a sequence action; answers whether it did its work, what went wrong,
/// the log it left and the components as they now are.
pub fn run_command(s: &mut AppState, a: &J) -> Result<J, String> {
    use seized_core::config_component::{Datum, MapKind};
    let doc = model(s)?;
    let selection: Vec<ObjectId> = a
        .get("components")
        .and_then(J::as_array)
        .into_iter()
        .flatten()
        .map(|c| component(doc, c.as_str().unwrap_or("")))
        .collect::<Result<_, _>>()?;
    let given = |k: &str| a.get(k).and_then(J::as_str);
    let (failures, log) = match (given("command"), given("action")) {
        (Some(name), None) => {
            if ca::is_command(name) && command(s, name).is_none() {
                return Err(format!(
                    "There is no command {name} that runs without the window"
                ));
            }
            let mut arguments = Vec::new();
            for v in a
                .get("arguments")
                .and_then(J::as_array)
                .into_iter()
                .flatten()
            {
                arguments.push(match v.as_str() {
                    Some(f) if cf::is_formula(f) => {
                        let this = *selection
                            .first()
                            .ok_or("A formula needs a component to be evaluated on")?;
                        s.evaluate_config_formula(this, f)?
                    }
                    Some(t) => Datum::Str(t.to_string()),
                    None => seized_core::config_job::json_datum(v, MapKind::Map),
                });
            }
            let (r, log) = logged(s, |s| s.run_config_command(name, &arguments));
            // A command that fails is a failed call: what it changed is taken back.
            r?;
            (Vec::new(), log)
        }
        (None, Some(name)) => {
            let action = ca::actions_for(doc, &selection)
                .into_iter()
                .find(|x| cm::absolute_name(doc, x.id) == name || x.text(ca::LABEL_KEY) == name)
                .map(|x| x.id)
                .ok_or_else(|| format!("These components offer no action {name}"))?;
            let (r, log) = logged(s, |s| s.run_config_action(action, &selection));
            (r?, log)
        }
        _ => return Err("Give a `command` or an `action`".into()),
    };
    let components: Vec<J> = match s.config_doc() {
        Some(doc) => selection
            .iter()
            .filter(|id| doc.get(**id).is_some())
            .map(|id| crate::mcp_config::describe(doc, *id))
            .collect(),
        None => Vec::new(),
    };
    Ok(json!({
        "ok": failures.is_empty(),
        "failures": failures,
        "log": log,
        "components": components,
    }))
}

// Generation (MCP-008)

pub fn generate_input() -> J {
    json!({
        "type": "object",
        "properties": {
            "project": {"type": "string", "description": "The configurator project, by name"},
            "discipline": {"type": "string", "description": "`schematic`, `layout3d`, or a text or PLC discipline of the model by name ; an unknown one is refused with the list"},
            "structure_only": {"type": "boolean", "description": "Only the discipline's structure: which components are arranged where, nothing written"}
        },
        "required": ["project", "discipline"]
    })
}

/// The folder generating as `a` asks replaces, if there is something in it.
pub(crate) fn replaced_folder(s: &AppState, a: &J) -> Option<PathBuf> {
    let discipline = text(a, "discipline");
    if a["structure_only"] == true || matches!(discipline, SCHEMATIC | LAYOUT_3D) {
        return None;
    }
    let dir = s.text_output_dir(text(a, "project"), discipline);
    std::fs::read_dir(&dir)
        .ok()?
        .next()
        .is_some()
        .then_some(dir)
}

/// Generates one discipline of a configurator project: the layout spaces into the open
/// project, a text or PLC discipline's files into the model's output folder, or only a
/// structure.
pub fn generate(s: &mut AppState, a: &J) -> Result<J, String> {
    use seized_core::config_text_discipline as td;
    let doc = model(s)?;
    let name = text(a, "project");
    let id = project(doc, name)?;
    let discipline = text(a, "discipline");
    let known = td::disciplines(doc);
    let structure_only = a["structure_only"] == true;
    if !matches!(discipline, SCHEMATIC | LAYOUT_3D) && !known.iter().any(|d| d == discipline) {
        return Err(format!(
            "There is no discipline {discipline}; the model has {}",
            [SCHEMATIC, LAYOUT_3D]
                .into_iter()
                .chain(known.iter().map(String::as_str))
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    let (made, log) = logged(s, |s| -> Result<J, String> {
        Ok(match (discipline, structure_only) {
            (SCHEMATIC, true) => {
                s.generate_schematic_structure(id)?;
                json!({"structure": shown_structure(s, "")?})
            }
            (SCHEMATIC, false) => {
                return Err(
                    "config.generate_schematic generates it as a new project and opens it".into(),
                );
            }
            (LAYOUT_3D, true) => json!({"structure": layout_structure(model(s)?, id)?}),
            (LAYOUT_3D, false) => {
                s.generate_layout_spaces(id)?;
                json!({"layout_spaces": layout_spaces(s)?})
            }
            (_, true) => {
                s.generate_text_structure(name, discipline)?;
                json!({"structure": shown_structure(s, discipline)?})
            }
            (_, false) => {
                let files = s.generate_text_code(name, discipline)?;
                json!({
                    "folder": s.text_output_dir(name, discipline).display().to_string(),
                    "files": files.iter().map(|f| f.display().to_string()).collect::<Vec<_>>(),
                })
            }
        })
    });
    let mut out = made?;
    out["project"] = json!(name);
    out["discipline"] = json!(discipline);
    out["log"] = json!(log);
    Ok(out)
}

/// The generated structure of `discipline` (empty: the schematic), one line per component.
fn shown_structure(s: &AppState, discipline: &str) -> Result<Vec<String>, String> {
    let doc = model(s)?;
    let w = s.config_workbench.as_ref();
    Ok(w.map(|w| w.structures.lines(doc, discipline))
        .unwrap_or_default())
}

/// The components of `project`'s 3D structure, by absolute name with their kind.
fn layout_structure(doc: &Document, project: ObjectId) -> Result<Vec<String>, String> {
    use seized_core::config_layout3d as l3;
    let root = cm::mechatronic_root_of(doc, project).ok_or("The project has no root")?;
    Ok(l3::structure(doc, root)
        .all()
        .into_iter()
        .map(|c| match l3::class_of(doc, c) {
            Some(k) => format!("{}  [{k:?}]", cm::absolute_name(doc, c)),
            None => cm::absolute_name(doc, c),
        })
        .collect())
}

/// The open project's layout spaces that a configurator component made, with how much lies
/// in each.
fn layout_spaces(s: &AppState) -> Result<Vec<J>, String> {
    use seized_core::layout_space as ls;
    let doc = &s.session().ok_or("No project is open")?.doc;
    let key = crate::config_generate_ui::CONFIG_PAGE_KEY;
    Ok(doc
        .of_class(ls::CLASS)
        .filter(|o| !o.text(key).is_empty())
        .map(|o| {
            json!({
                "id": o.id.0.to_string(),
                "name": o.text(ls::NAME_KEY),
                "component": o.text(key),
                "items": doc.children(o.id).count(),
            })
        })
        .collect())
}
