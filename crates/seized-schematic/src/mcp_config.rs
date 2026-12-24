//! The configurator for agents (MCP-008, ADR-0205): components instantiated, their
//! parameters set, switched on and off, formulas evaluated with their trace, and the
//! schematic generated with its messages and pages. The configurator's commands are tools
//! already through their actions (ADR-0195); these give agents the model's ids and typed
//! answers.

use std::path::PathBuf;

use seized_core::config_component as cc;
use seized_core::config_model as cm;
use seized_core::object::{Document, ObjectId};
use serde_json::{Value as J, json};

use crate::state::AppState;

/// The open model, or why not.
pub(crate) fn model(s: &AppState) -> Result<&Document, String> {
    s.config_doc()
        .ok_or_else(|| "No configurator model is open".to_string())
}

/// A component, or a project's root, named by id or dotted name.
pub(crate) fn component(doc: &Document, name: &str) -> Result<ObjectId, String> {
    if let Some(id) = ObjectId::parse(name).filter(|id| doc.get(*id).is_some()) {
        return Ok(id);
    }
    if let Some(p) = cm::assemblies(doc, cm::AssemblyKind::Project)
        .into_iter()
        .find(|p| cm::name(p) == name)
    {
        return cm::mechatronic_root_of(doc, p.id)
            .ok_or_else(|| format!("Project {name} has no mechatronic root"));
    }
    seized_core::config_action::named(doc, name)
        .map(|o| o.id)
        .ok_or_else(|| format!("There is no component or project {name}"))
}

/// The configurator project named `name`.
pub(crate) fn project(doc: &Document, name: &str) -> Result<ObjectId, String> {
    cm::assemblies(doc, cm::AssemblyKind::Project)
        .into_iter()
        .find(|p| cm::name(p) == name)
        .map(|p| p.id)
        .ok_or_else(|| format!("There is no configurator project {name}"))
}

pub(crate) fn text<'a>(a: &'a J, key: &str) -> &'a str {
    a.get(key).and_then(J::as_str).unwrap_or("")
}

/// A component as agents read it: its name, class, whether it is enabled, its parameters'
/// values.
pub(crate) fn describe(doc: &Document, id: ObjectId) -> J {
    let (enabled, error) = cc::is_enabled(doc, id);
    let values: serde_json::Map<String, J> = doc
        .get(id)
        .and_then(|i| cc::class_of(doc, i))
        .map(|c| cc::parameters(doc, c))
        .unwrap_or_default()
        .iter()
        .map(|p| {
            let n = cm::name(p).to_string();
            let v = match cc::value(doc, id, &n) {
                Ok(d) => seized_core::config_job::datum_json(doc, &d),
                Err(e) => json!({"error": e}),
            };
            (n, v)
        })
        .collect();
    json!({
        "id": id.0.to_string(),
        "name": cm::absolute_name(doc, id),
        "enabled": enabled,
        "disabler_error": error,
        "parameters": values,
    })
}

impl AppState {
    /// The configurator model (MCP-004): each project's components with their parameters'
    /// values, and the classes that can be instantiated; none open answers `open: false`.
    pub fn configurator_resource(&self) -> J {
        let Some(doc) = self.config_doc() else {
            return json!({"open": false, "projects": [], "classes": []});
        };
        let projects: Vec<J> = cm::assemblies(doc, cm::AssemblyKind::Project)
            .into_iter()
            .map(|p| {
                let components: Vec<J> = cm::mechatronic_root_of(doc, p.id)
                    .into_iter()
                    .flat_map(|r| cc::structure(doc, r))
                    .filter(|c| doc.get(*c).and_then(|o| cc::class_of(doc, o)).is_some())
                    .map(|c| describe(doc, c))
                    .collect();
                json!({"name": cm::name(p), "components": components})
            })
            .collect();
        let mut classes: Vec<J> = doc
            .of_class(cc::CLASS_CLASS)
            .filter(|c| cc::instantiable(c))
            .map(|c| {
                let parameters: Vec<J> = cc::parameters(doc, c)
                    .iter()
                    .map(|p| json!({"name": cm::name(p), "type": cc::param_type(doc, p)}))
                    .collect();
                json!({"name": cm::absolute_name(doc, c.id), "parameters": parameters})
            })
            .collect();
        classes.sort_by_key(|c| c["name"].to_string());
        json!({"open": true, "projects": projects, "classes": classes})
    }
}

pub fn instantiate_input() -> J {
    json!({
        "type": "object",
        "properties": {
            "class": {"type": "string", "description": "The class, by absolute name (T_Mechatronic.Feeder)"},
            "into": {"type": "string", "description": "A configurator project (by name) or a component (dotted name or id) it goes into"}
        },
        "required": ["class", "into"]
    })
}

pub fn instantiate(s: &mut AppState, a: &J) -> Result<J, String> {
    let target = component(model(s)?, text(a, "into"))?;
    let id = s.drop_config_class(target, text(a, "class"))?;
    let doc = model(s)?;
    let structure: Vec<String> = cc::structure(doc, id)
        .into_iter()
        .map(|c| cm::absolute_name(doc, c))
        .collect();
    let mut out = describe(doc, id);
    out["structure"] = json!(structure);
    Ok(out)
}

pub fn set_value_input() -> J {
    json!({
        "type": "object",
        "properties": {
            "component": {"type": "string"},
            "parameter": {"type": "string"},
            "value": {"type": "string", "description": "A literal of the parameter's type, or a formula starting with ="}
        },
        "required": ["component", "parameter", "value"]
    })
}

pub fn set_value(s: &mut AppState, a: &J) -> Result<J, String> {
    let id = component(model(s)?, text(a, "component"))?;
    s.set_config_value(id, text(a, "parameter"), text(a, "value"))?;
    Ok(describe(model(s)?, id))
}

pub fn enable_input() -> J {
    json!({
        "type": "object",
        "properties": {
            "component": {"type": "string"},
            "enabled": {"type": "boolean", "description": "On (its disabler cleared) or off (always disabled)"},
            "disabler": {"type": "string", "description": "Instead: the disabler formula itself, e.g. =not mc.$InspectAvailable"}
        },
        "required": ["component"]
    })
}

pub fn enable(s: &mut AppState, a: &J) -> Result<J, String> {
    let doc = model(s)?;
    let id = component(doc, text(a, "component"))?;
    let formula = match (
        a.get("disabler").and_then(J::as_str),
        a["enabled"].as_bool(),
    ) {
        (Some(f), _) => f.to_string(),
        (None, Some(true)) => String::new(),
        (None, Some(false)) => "=true".to_string(),
        (None, None) => return Err("Give `enabled` or a `disabler`".into()),
    };
    let c = cc::set_disabler(doc, id, &formula)?;
    s.config_commit("Disabler", vec![c])?;
    Ok(describe(model(s)?, id))
}

pub fn evaluate_input() -> J {
    json!({
        "type": "object",
        "properties": {
            "component": {"type": "string", "description": "The component the formula is evaluated on (`this`)"},
            "formula": {"type": "string", "description": "A formula, e.g. =$InspectAvailable"}
        },
        "required": ["component", "formula"]
    })
}

pub fn evaluate(s: &mut AppState, a: &J) -> Result<J, String> {
    let doc = model(s)?;
    let id = component(doc, text(a, "component"))?;
    let formula = text(a, "formula");
    let trace = seized_core::config_analysis::inspect_formula(doc, id, formula);
    let datum = |r: &Result<seized_core::config_component::Datum, String>| match r {
        Ok(d) => seized_core::config_job::datum_json(doc, d),
        Err(e) => json!({"error": e}),
    };
    let root = trace.nodes.first().ok_or("Nothing was evaluated")?;
    Ok(json!({
        "component": cm::absolute_name(doc, id),
        "formula": formula,
        "value": datum(&root.result),
        "ok": root.result.is_ok(),
        "trace": trace.nodes.iter().map(|n| json!({
            "expr": n.expr,
            "result": datum(&n.result),
            "children": n.children,
        })).collect::<Vec<_>>(),
    }))
}

pub fn generate_input() -> J {
    json!({
        "type": "object",
        "properties": {
            "project": {"type": "string", "description": "The configurator project, by name"},
            "folder": {"type": "string", "description": "The folder the new schematic project is written to"},
            "name": {"type": "string", "description": "The new project's name"}
        },
        "required": ["project", "folder", "name"]
    })
}

/// Generates the schematic of a configurator project as a new project and opens it (ECC-001);
/// answers its file, the generation's messages and its pages.
pub fn generate(s: &mut AppState, a: &J) -> Result<J, String> {
    let doc = model(s)?;
    let id = project(doc, text(a, "project"))?;
    let folder = PathBuf::from(text(a, "folder"));
    let before = s.project.as_ref().map(|p| p.path.clone());
    let (g, log) =
        crate::mcp_model::logged(s, |s| s.generate_schematic(id, &folder, text(a, "name")));
    let g = match g {
        Ok(g) => g,
        Err(e) => {
            // What was made of the new project goes, so a cancelled generation leaves the
            // one before it open and nothing else (MCP-012).
            let made = s.project.as_ref().map(|p| p.path.clone());
            if let Some(made) = made.filter(|p| Some(p) != before.as_ref()) {
                if let Some(path) = &before {
                    s.make_current(path)?;
                }
                s.close_path(&made);
                seized_store::project_file::delete(&made, s.env.as_ref())
                    .map_err(|x| format!("{e}; {}: {x}", made.display()))?;
            }
            return Err(e);
        }
    };
    Ok(json!({
        "path": g.path.display().to_string(),
        "messages": g.messages,
        "log": log,
        "pages": s.project_tree()["pages"].clone(),
    }))
}
