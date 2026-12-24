//! The tools agents get (MCP-003, ADR-0195): the curated ones, each with its schemas, the
//! profile it needs and what it does, and those made from the action registry.

use seized_core::action::{ActionDef, Effect, Param};
use serde_json::{Value as J, json};

use crate::mcp::Caller;
use crate::mcp_offer::{argument_text, offered_to_agents, offered_to_programs};
use crate::state::AppState;

/// Takes the `dry_run` flag out of `args` (ADR-0202).
pub(crate) fn take_dry_run(args: &mut J) -> bool {
    args.as_object_mut()
        .and_then(|o| o.remove(crate::mcp_edit::DRY_RUN))
        .and_then(|v| v.as_bool())
        .unwrap_or(false)
}

/// The input schema of action `def`, each parameter described by `param`.
fn action_input(def: &ActionDef, param: fn(&Param) -> J) -> J {
    let mut properties: serde_json::Map<String, J> = def
        .params
        .iter()
        .map(|p| (p.name.to_string(), param(p)))
        .collect();
    let required: Vec<&str> = def
        .params
        .iter()
        .filter(|p| !p.optional)
        .map(|p| p.name)
        .collect();
    if crate::mcp_offer::effect(def) == Effect::Edit {
        properties.insert(crate::mcp_edit::DRY_RUN.into(), dry_run_schema());
    }
    json!({
        "type": "object",
        "properties": properties,
        "required": required,
        // A script's action declares no parameters and reads whatever its context holds; one
        // that declares them takes nothing else (ADR-0202).
        "additionalProperties": def.params.is_empty()
    })
}

/// The tool of action `def` (ADR-0195, ADR-0298): its parameters as typed properties with
/// their descriptions, allowed values and defaults; the calling context as its result.
pub fn action_tool(def: &ActionDef) -> J {
    let effect = crate::mcp_offer::effect(def);
    json!({
        "name": def.id,
        "title": def.label,
        "description": def.description,
        "inputSchema": action_input(def, crate::mcp_offer::param_schema),
        "outputSchema": {
            "type": "object",
            "properties": {
                "result": {"type": ["string", "null"], "description": "The action's textual answer, if any"},
                "context": {"type": "object", "description": "The calling context after the call: its parameters and the results the action set", "additionalProperties": {"type": "string"}},
                "waits_for_user": {"type": "boolean", "description": "true: the action opened a dialog and goes on when the user answers it"}
            },
            "required": ["result", "context"]
        },
        "annotations": {"readOnlyHint": effect == Effect::Read, "openWorldHint": effect == Effect::External}
    })
}

/// The requirement ids a description names (`(ECU-080)`, `API-026`).
fn requirements(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for w in text.split(|c: char| !(c.is_ascii_alphanumeric() || c == '-')) {
        if let Some((a, b)) = w.split_once('-')
            && (2..=5).contains(&a.len())
            && a.chars().all(|c| c.is_ascii_uppercase())
            && b.len() == 3
            && b.chars().all(|c| c.is_ascii_digit())
            && !out.iter().any(|x| x == w)
        {
            out.push(w.to_string());
        }
    }
    out
}

/// A curated tool: its name, what it needs, its schemas and what it does.
pub(crate) struct Tool {
    pub(crate) name: &'static str,
    pub(crate) title: &'static str,
    pub(crate) description: &'static str,
    /// The profile it needs (ADR-0197).
    pub(crate) effect: Effect,
    /// Whether it takes `dry_run` (ADR-0202): it edits the project through steps a dry run
    /// can roll back.
    pub(crate) dry_run: bool,
    pub(crate) input: fn() -> J,
    pub(crate) output: fn() -> J,
    pub(crate) run: fn(&mut AppState, &Caller, &J) -> Result<J, String>,
}

impl Tool {
    /// Its input schema: closed, and with `dry_run` where it edits (ADR-0202).
    fn input_schema(&self) -> J {
        let mut input = (self.input)();
        input["additionalProperties"] = J::Bool(false);
        if self.dry_run {
            input["properties"][crate::mcp_edit::DRY_RUN] = dry_run_schema();
        }
        input
    }

    fn describe(&self) -> J {
        json!({
            "name": self.name,
            "title": self.title,
            "description": self.description,
            "inputSchema": self.input_schema(),
            "outputSchema": (self.output)(),
            "annotations": {
                "readOnlyHint": self.effect == Effect::Read,
                "destructiveHint": matches!(self.name, "objects.delete" | "pages.delete")
            }
        })
    }
}

/// The `dry_run` argument (ADR-0202).
fn dry_run_schema() -> J {
    json!({"type": "boolean", "description": "Answer the object-level diff and change nothing"})
}

pub(crate) fn no_output() -> J {
    json!({"type": "object"})
}

pub(crate) fn no_input() -> J {
    json!({"type": "object", "properties": {}})
}

fn tree_output() -> J {
    json!({
        "type": "object",
        "properties": {
            "project": {"type": ["string", "null"]},
            "pages": {"type": "array", "items": {
                "type": "object",
                "properties": {"id": {"type": "string"}, "name": {"type": "string"}},
                "required": ["id", "name"]
            }}
        },
        "required": ["project", "pages"]
    })
}

pub(crate) fn done_output() -> J {
    json!({"type": "object", "properties": {"changed": {"type": "integer"}}, "required": ["changed"]})
}

pub(crate) fn object_id(v: &J) -> Result<seized_core::object::ObjectId, String> {
    v.as_str()
        .and_then(seized_core::object::ObjectId::parse)
        .ok_or_else(|| format!("{v} is no object id"))
}

/// The curated tools, area by area; the actions of the registry come after them.
const GROUPS: [&[Tool]; 2] = [&TOOLS, &crate::mcp_build::BUILD];

/// Every curated tool.
pub(crate) fn curated() -> impl Iterator<Item = &'static Tool> {
    GROUPS.into_iter().flatten()
}

impl AppState {
    /// Action `name` where `caller` may call it: an agent gets those that do their work without
    /// the window, another program every one (ADR-0298).
    fn action_for(&self, caller: &Caller, name: &str) -> Option<&ActionDef> {
        self.actions.get(name).filter(|d| {
            if caller.is_program() {
                offered_to_programs(d)
            } else {
                offered_to_agents(d)
            }
        })
    }

    /// The input schema of tool `name`, if `caller` has such a tool (ADR-0202).
    pub(crate) fn tool_schema(&self, caller: &Caller, name: &str) -> Option<J> {
        if let Some(t) = curated().find(|t| t.name == name) {
            return Some(t.input_schema());
        }
        // Another program's call holds texts, as a command line does (API-007).
        let param = if caller.is_program() {
            crate::mcp_offer::text_schema
        } else {
            crate::mcp_offer::param_schema
        };
        self.action_for(caller, name)
            .map(|d| action_input(d, param))
    }

    /// The profile tool `name` needs, if `caller` has such a tool (ADR-0195, ADR-0197).
    pub(crate) fn tool_effect(&self, caller: &Caller, name: &str) -> Option<Effect> {
        if let Some(t) = curated().find(|t| t.name == name) {
            return Some(t.effect);
        }
        self.action_for(caller, name).map(crate::mcp_offer::effect)
    }

    /// Runs tool `name` with `args`: a curated one, or an action through the scripts' channel
    /// with the arguments as its calling context (ADR-0195).
    pub(crate) fn run_tool_named(
        &mut self,
        caller: &Caller,
        name: &str,
        args: &J,
    ) -> Result<J, String> {
        if let Some(t) = curated().find(|t| t.name == name) {
            return (t.run)(self, caller, args);
        }
        let mut ctx = seized_core::action::ActionContext::new();
        if let (Some(def), Some(o)) = (self.actions.get(name), args.as_object()) {
            for (k, v) in o {
                if let Some(text) = argument_text(def, k, v) {
                    ctx.set(k, text);
                }
            }
        }
        let dialog = self.dialog.is_some();
        self.run_action(Some(seized_core::action::Channel::Script), name, &mut ctx)
            .map_err(|e| e.to_string())?;
        let context: serde_json::Map<String, J> = ctx
            .params()
            .map(|(k, v)| (k.to_string(), J::String(v.to_string())))
            .collect();
        let mut answer = json!({
            "result": ctx.get(seized_core::action::RESULT),
            "context": context
        });
        if !dialog && self.dialog.is_some() {
            answer["waits_for_user"] = J::Bool(true);
        }
        Ok(answer)
    }

    /// Every tool, the curated ones first, then the actions, by name (ADR-0195). Computed per
    /// request, so actions a script or plug-in adds are there at the next listing.
    pub fn tool_list(&self) -> Vec<J> {
        let mut actions: Vec<J> = self
            .actions
            .defs()
            .filter(|d| offered_to_agents(d))
            .map(action_tool)
            .collect();
        actions.sort_by(|a, b| a["name"].as_str().cmp(&b["name"].as_str()));
        curated().map(Tool::describe).chain(actions).collect()
    }

    /// The tool catalogue (MCP-003): every tool with its schema, the profile it needs and the
    /// requirements its description names.
    pub fn tool_catalogue(&self) -> Vec<J> {
        self.tool_list()
            .into_iter()
            .map(|mut t| {
                let name = t["name"].as_str().unwrap_or("");
                let effect = curated()
                    .find(|c| c.name == name)
                    .map(|c| c.effect)
                    .or_else(|| self.actions.get(name).map(crate::mcp_offer::effect));
                t["profile"] = json!(effect.map(Effect::key));
                t["requirements"] = json!(requirements(t["description"].as_str().unwrap_or("")));
                t
            })
            .collect()
    }
}

/// The tools of the project, its pages, the user's view and the history.
const TOOLS: [Tool; 38] = [
    Tool {
        name: "project.tree",
        title: "Project tree",
        description: "The open project's name and its pages in order, each with its id",
        effect: Effect::Read,
        dry_run: false,
        input: no_input,
        output: tree_output,
        run: |s, _, _| Ok(s.project_tree()),
    },
    Tool {
        name: "objects.select",
        title: "Select objects",
        description: "Selects the elements `ids`, all on one page, or the pages `ids`, in the user's window, as a click does: the actions that work on the selection then work on these; `add` keeps what is selected",
        effect: Effect::Read,
        dry_run: false,
        input: || {
            json!({
                "type": "object",
                "properties": {
                    "ids": {"type": "array", "items": {"type": "string"}, "description": "Objects of one page, or pages; none: nothing is selected"},
                    "add": {"type": "boolean"}
                },
                "required": ["ids"]
            })
        },
        output: || json!({"type": "object", "properties": {"selected": {"type": "integer"}}, "required": ["selected"]}),
        run: |s, _, a| {
            let ids: Vec<_> = a["ids"]
                .as_array()
                .ok_or("Give the ids as a list")?
                .iter()
                .map(object_id)
                .collect::<Result<_, _>>()?;
            s.select_objects(&ids, a["add"] == J::Bool(true))?;
            Ok(json!({"selected": ids.len()}))
        },
    },
    Tool {
        name: "objects.query",
        title: "Query objects",
        description: "Finds objects by class, page, property values (display text) and text, with the fields chosen and a page of results at a time (MCP-004)",
        effect: Effect::Read,
        dry_run: false,
        input: crate::mcp_read::query_input,
        output: crate::mcp_read::query_output,
        run: |s, _, a| s.query_objects(a),
    },
    Tool {
        name: "object.set_property",
        title: "Set a property",
        description: "Sets property `key` (value `index`, 0 by default) of object `id` to `value`, parsed as the property grid parses it; `unit` says what a number is in, an empty value clears it",
        effect: Effect::Edit,
        dry_run: true,
        input: || {
            json!({
                "type": "object",
                "properties": {
                    "id": {"type": "string"},
                    "key": {"type": "string"},
                    "value": {"type": ["string", "number", "boolean"]},
                    "unit": {"type": "string", "description": "The unit of the value, e.g. mm² or kW; the property's own when not given"},
                    "index": {"type": "integer", "minimum": 0}
                },
                "required": ["id", "key", "value"]
            })
        },
        output: done_output,
        run: |s, _, a| {
            let id = object_id(&a["id"])?;
            let key = a["key"].as_str().ok_or("Name the property's key")?;
            let mut value = match &a["value"] {
                J::String(t) => t.clone(),
                other => other.to_string(),
            };
            let index =
                u16::try_from(a["index"].as_u64().unwrap_or(0)).map_err(|e| e.to_string())?;
            let def = s.property_def(&[id], key)?;
            if let Some(unit) = a["unit"].as_str().filter(|u| !u.is_empty()) {
                if !matches!(def.value_type, seized_core::value::ValueType::Quantity(_)) {
                    return Err(format!("{key} has no unit"));
                }
                value = format!("{value} {unit}");
            }
            s.set_property_text(&[id], &def, index, &value)?;
            Ok(json!({"changed": 1}))
        },
    },
    Tool {
        name: "objects.delete",
        title: "Delete objects",
        description: "Deletes the elements `ids`, all on one page, as Delete does in the editor; many at once ask the user first",
        effect: Effect::Edit,
        dry_run: true,
        input: || {
            json!({
                "type": "object",
                "properties": {"ids": {"type": "array", "items": {"type": "string"}, "minItems": 1}},
                "required": ["ids"]
            })
        },
        output: done_output,
        run: |s, _, a| {
            let ids: Vec<_> = a["ids"]
                .as_array()
                .ok_or("Give the ids as a list")?
                .iter()
                .map(object_id)
                .collect::<Result<_, _>>()?;
            let doc = &s.session().ok_or("No project is open")?.doc;
            let page = ids
                .first()
                .and_then(|id| doc.get(*id))
                .and_then(|o| o.parent)
                .ok_or("The first object is gone")?;
            if ids
                .iter()
                .any(|id| doc.get(*id).and_then(|o| o.parent) != Some(page))
            {
                return Err("The objects are not all on one page".into());
            }
            s.element_selection.page = Some(page);
            s.element_selection.ids = ids.iter().copied().collect();
            s.delete_elements()?;
            Ok(json!({"changed": ids.len()}))
        },
    },
    Tool {
        name: "page.add_text",
        title: "Add a text",
        description: "Places text `text` at `x`, `y` (mm) on a page or from another object; returns the new text's id",
        effect: Effect::Edit,
        dry_run: true,
        input: || crate::mcp_build::place_schema(json!({"text": {"type": "string"}}), &["text"]),
        output: || json!({"type": "object", "properties": {"id": {"type": "string"}}, "required": ["id"]}),
        run: |s, _, a| {
            let (page, at) = crate::mcp_build::place_of(s, a)?;
            let text = a["text"].as_str().ok_or("Give the text")?;
            let lang = s.lang.clone();
            let p = s.project.as_mut().ok_or("No project is open")?;
            let (id, c) = seized_core::text::new_text(
                page,
                at,
                [(
                    seized_core::text::CONTENT_KEY,
                    seized_core::value::Value::MlText(seized_core::value::MlText::single(
                        lang, text,
                    )),
                )],
            );
            p.session
                .commit("Add text", vec![c])
                .map_err(|e| e.to_string())?;
            Ok(json!({"id": id.0.to_string()}))
        },
    },
    Tool {
        name: "page.create",
        title: "Create a page",
        description: "Creates page `name` of `type` in the structure `function` and `location` and opens it; returns its id (MCP-005)",
        effect: Effect::Edit,
        dry_run: true,
        input: crate::mcp_edit::page_create_input,
        output: || json!({"type": "object", "properties": {"id": {"type": "string"}}, "required": ["id"]}),
        run: |s, _, a| crate::mcp_edit::page_create(s, a),
    },
    Tool {
        name: "page.set_name",
        title: "Rename a page",
        description: "Renames page `page` to `name`; its description stays (MCP-005)",
        effect: Effect::Edit,
        dry_run: true,
        input: crate::mcp_edit::page_rename_input,
        output: done_output,
        run: |s, _, a| crate::mcp_edit::page_rename(s, a),
    },
    Tool {
        name: "pages.delete",
        title: "Delete pages",
        description: "Deletes the pages `pages` with everything on them; pages holding many objects ask the user first (MCP-005)",
        effect: Effect::Edit,
        dry_run: true,
        input: crate::mcp_edit::page_delete_input,
        output: done_output,
        run: |s, _, a| crate::mcp_edit::page_delete(s, a),
    },
    Tool {
        name: "symbol.place",
        title: "Place a symbol",
        description: "Places symbol `number` (variant, A by default) of project library `library` at `x`, `y` (mm) on a page or from another object, as a device with `device_identifier` when given; returns its id, device tag and connection points: points facing each other on one line connect by themselves (MCP-005)",
        effect: Effect::Edit,
        dry_run: true,
        input: crate::mcp_edit::symbol_place_input,
        output: crate::mcp_build::described_output,
        run: |s, _, a| crate::mcp_edit::symbol_place(s, a),
    },
    Tool {
        name: "page.render",
        title: "Render a page",
        description: "Page `page`, or a `region` of it in mm, as a PNG image `width` pixels wide; what `identifiers` names (devices, texts, graphics, connections) is boxed and numbered, and the answer maps each number to the object's id and what it is, with its box in pixels and mm (MCP-006)",
        effect: Effect::Read,
        dry_run: false,
        input: crate::mcp_view::render_input,
        output: no_output,
        run: |s, _, a| crate::mcp_view::render_page(s, a),
    },
    Tool {
        name: "view.render_3d",
        title: "Render a 3D view",
        description: "Layout space or 3D harness document `space` (id or name) as a PNG image seen from `viewpoint`, whole or fitted to the objects `ids`; its items are numbered unless `identifiers` is false, and the answer maps each number to the item's id, device tag and box in pixels. The user's own view stays as it is (MCP-006)",
        effect: Effect::Read,
        dry_run: false,
        input: crate::mcp_view3d::input,
        output: no_output,
        run: |s, _, a| crate::mcp_view3d::render(s, a),
    },
    Tool {
        name: "config.render_form",
        title: "Render a form page",
        description: "Form page `page` of configurator component `component` as a PNG image, as the form editor shows it to the user; the first page when none is named. Answers the pages the component has (MCP-006)",
        effect: Effect::Read,
        dry_run: false,
        input: crate::mcp_form_view::input,
        output: no_output,
        run: |s, _, a| crate::mcp_form_view::render(s, a),
    },
    Tool {
        name: "objects.move",
        title: "Move objects",
        description: "Moves the elements `ids`, all on one page, by `dx`, `dy` mm as Move does in the editor (MCP-005, MCP-006)",
        effect: Effect::Edit,
        dry_run: true,
        input: crate::mcp_view::move_input,
        output: done_output,
        run: |s, _, a| crate::mcp_view::move_objects(s, a),
    },
    Tool {
        name: "view.show",
        title: "Show the user",
        description: "Opens page `page` in the user's editor, zooms to the objects `ids` or to `region`, and highlights the objects for a few seconds: pointing at what the agent means (MCP-006)",
        effect: Effect::Read,
        dry_run: false,
        input: crate::mcp_view::show_input,
        output: no_output,
        run: |s, _, a| crate::mcp_view::show(s, a),
    },
    Tool {
        name: "checks.run",
        title: "Check the project",
        description: "Runs the project checks of the project's check scheme over the whole project, `pages`, or the pages changed since `checkpoint`, optionally only message `numbers`; answers each message with its category, text, fix, object, related objects, page and position. Nothing is stored (MCP-007)",
        effect: Effect::Read,
        dry_run: false,
        input: crate::mcp_check::checks_input,
        output: no_output,
        run: |s, c, a| s.agent_checks(&c.client, a),
    },
    Tool {
        name: "explain",
        title: "Explain",
        description: "Explains a device (`id`): its device tag block by block, its cross-reference and what it refers to, its connections; or a configurator value (`component`, `parameter`): its formula and the parameters it read with their values (MCP-007)",
        effect: Effect::Read,
        dry_run: false,
        input: crate::mcp_check::explain_input,
        output: no_output,
        run: |s, _, a| crate::mcp_check::explain(s, a),
    },
    Tool {
        name: "config.instantiate",
        title: "Instantiate a component",
        description: "Instantiates configurator class `class` into a project (by name) or a component; answers the new component with its parameters and the structure it brought (MCP-008)",
        effect: Effect::Edit,
        dry_run: false,
        input: crate::mcp_config::instantiate_input,
        output: no_output,
        run: |s, _, a| crate::mcp_config::instantiate(s, a),
    },
    Tool {
        name: "config.set_value",
        title: "Set a parameter",
        description: "Sets parameter `parameter` of configurator component `component` to `value`, a literal of its type or a formula starting with =; answers the component (MCP-008)",
        effect: Effect::Edit,
        dry_run: false,
        input: crate::mcp_config::set_value_input,
        output: no_output,
        run: |s, _, a| crate::mcp_config::set_value(s, a),
    },
    Tool {
        name: "config.enable",
        title: "Switch a component on or off",
        description: "Switches configurator component `component` on or off, or sets its `disabler` formula (MCP-008)",
        effect: Effect::Edit,
        dry_run: false,
        input: crate::mcp_config::enable_input,
        output: no_output,
        run: |s, _, a| crate::mcp_config::enable(s, a),
    },
    Tool {
        name: "config.evaluate",
        title: "Evaluate a formula",
        description: "Evaluates `formula` on configurator component `component`; answers its value and the evaluation as the formula inspector records it (MCP-008)",
        effect: Effect::Read,
        dry_run: false,
        input: crate::mcp_config::evaluate_input,
        output: no_output,
        run: |s, _, a| crate::mcp_config::evaluate(s, a),
    },
    Tool {
        name: "config.generate_schematic",
        title: "Generate the schematic",
        description: "Generates the schematic of configurator project `project` as project `name` in `folder` and opens it; answers its file, the generation's messages and its pages. The user is asked first: it switches the open project (MCP-008)",
        effect: Effect::External,
        dry_run: false,
        input: crate::mcp_config::generate_input,
        output: no_output,
        run: |s, _, a| crate::mcp_config::generate(s, a),
    },
    Tool {
        name: "config.validate",
        title: "Check a formula, a form or the model",
        description: "Checks a `formula`, a `form_ui` document, or without either the open configurator model with its formulas and forms; every problem with its severity, line and column and, in a model, the object and property (MCP-007)",
        effect: Effect::Read,
        dry_run: false,
        input: crate::mcp_model::validate_input,
        output: no_output,
        run: |s, _, a| crate::mcp_model::validate(s, a),
    },
    Tool {
        name: "config.form_ui",
        title: "Read a form UI document",
        description: "The form UI document of a configurator class with its problems, the classes it inherits forms from and the parameters its fields can show (MCP-008)",
        effect: Effect::Read,
        dry_run: false,
        input: crate::mcp_model::form_ui_input,
        output: no_output,
        run: |s, _, a| crate::mcp_model::form_ui(s, a),
    },
    Tool {
        name: "config.set_form_ui",
        title: "Write a form UI document",
        description: "Writes the form UI document of a configurator class; one that breaks the schema is refused with every problem's line and column (MCP-008)",
        effect: Effect::Edit,
        dry_run: false,
        input: crate::mcp_model::set_form_ui_input,
        output: no_output,
        run: |s, _, a| crate::mcp_model::set_form_ui(s, a),
    },
    Tool {
        name: "config.commands",
        title: "Configurator commands",
        description: "The configurator's commands with their parameters in order, the model's own commands, and the sequence actions offered on `component` (MCP-008)",
        effect: Effect::Read,
        dry_run: false,
        input: crate::mcp_model::commands_input,
        output: no_output,
        run: |s, _, a| crate::mcp_model::commands(s, a),
    },
    Tool {
        name: "config.run_command",
        title: "Run a configurator command",
        description: "Runs a configurator `command` with typed `arguments`, or a sequence `action` on `components`; answers what failed, the message log and the components' values afterwards (MCP-008)",
        effect: Effect::External,
        dry_run: false,
        input: crate::mcp_model::run_command_input,
        output: no_output,
        run: |s, _, a| crate::mcp_model::run_command(s, a),
    },
    Tool {
        name: "config.generate_discipline",
        title: "Generate a discipline",
        description: "Generates the 3D layout of configurator project `project` into the open project, or a text or PLC discipline's files into the model's output folder; answers what was generated and the message log. With `structure_only` it answers the structure alone (MCP-008)",
        effect: Effect::External,
        dry_run: false,
        input: crate::mcp_model::generate_input,
        output: no_output,
        run: |s, _, a| crate::mcp_model::generate(s, a),
    },
    Tool {
        name: "changes.since",
        title: "Changes since",
        description: "The objects changed by anyone since feed `position` (0: everything kept) or since `checkpoint`, with the position to ask from next (MCP-009)",
        effect: Effect::Read,
        dry_run: false,
        input: crate::mcp_live::changes_input,
        output: no_output,
        run: |s, c, a| s.changes_since(&c.client, a),
    },
    Tool {
        name: "checkpoint.set",
        title: "Set a checkpoint",
        description: "Names the project as it is now checkpoint `name`, for diffs, reverts and the user's review; it is saved with the project (MCP-011)",
        effect: Effect::Read,
        dry_run: false,
        input: || json!({"type": "object", "properties": {"name": {"type": "string"}}, "required": ["name"]}),
        output: no_output,
        run: |s, c, a| s.set_checkpoint(&c.client, a["name"].as_str().unwrap_or("")),
    },
    Tool {
        name: "checkpoint.list",
        title: "Checkpoints",
        description: "The open project's checkpoints with who set them and how many steps follow each (MCP-011)",
        effect: Effect::Read,
        dry_run: false,
        input: no_input,
        output: no_output,
        run: |s, c, _| Ok(s.checkpoint_list(&c.client)),
    },
    Tool {
        name: "checkpoint.delete",
        title: "Delete a checkpoint",
        description: "Deletes your checkpoint `name` with its copy of the project; the project stays as it is (MCP-011)",
        effect: Effect::Read,
        dry_run: false,
        input: || json!({"type": "object", "properties": {"name": {"type": "string"}}, "required": ["name"]}),
        output: no_output,
        run: |s, c, a| s.delete_checkpoint(&c.client, a["name"].as_str().unwrap_or("")),
    },
    Tool {
        name: "checkpoint.review",
        title: "The user's review",
        description: "The agents' steps since checkpoint `name` with what the user decided in the review about each: pending, accepted or rejected (MCP-011)",
        effect: Effect::Read,
        dry_run: false,
        input: || json!({"type": "object", "properties": {"name": {"type": "string"}}, "required": ["name"]}),
        output: no_output,
        run: |s, c, a| s.review_status(&c.client, a["name"].as_str().unwrap_or("")),
    },
    Tool {
        name: "checkpoint.diff",
        title: "Changes since a checkpoint",
        description: "The steps since checkpoint `name` and the object-level diff from it to now (MCP-011)",
        effect: Effect::Read,
        dry_run: false,
        input: || json!({"type": "object", "properties": {"name": {"type": "string"}}, "required": ["name"]}),
        output: no_output,
        run: |s, c, a| s.checkpoint_diff(&c.client, a["name"].as_str().unwrap_or("")),
    },
    Tool {
        name: "checkpoint.revert",
        title: "Revert to a checkpoint",
        description: "Takes the project back to checkpoint `name` as one new step; when that takes back the user's own steps, the user is asked first (MCP-011)",
        effect: Effect::Edit,
        dry_run: true,
        input: || json!({"type": "object", "properties": {"name": {"type": "string"}}, "required": ["name"]}),
        output: no_output,
        run: |s, c, a| s.revert_to_checkpoint(&c.client, a["name"].as_str().unwrap_or("")),
    },
    Tool {
        name: "history.undo",
        title: "Undo",
        description: "Undoes the last step if it is this agent's own; another's or the user's is refused (MCP-011)",
        effect: Effect::Edit,
        dry_run: false,
        input: no_input,
        output: no_output,
        run: |s, c, _| s.undo_own_step(&c.client),
    },
    Tool {
        name: "history.redo",
        title: "Redo",
        description: "Redoes the last undone step if it is this agent's own (MCP-011)",
        effect: Effect::Edit,
        dry_run: false,
        input: no_input,
        output: no_output,
        run: |s, c, _| s.redo_own_step(&c.client),
    },
    Tool {
        name: "batch",
        title: "Batch",
        description: "Runs `calls` (each a tool name and its arguments) in order as one undo step; every call's arguments are checked before the first runs, the window shows the progress and can cancel it, and a failing call takes all of it back and is named by its position (`operation`, from 1). With `dry_run` it answers the diff of all of them and changes nothing",
        effect: Effect::Read,
        dry_run: true,
        input: || {
            json!({
                "type": "object",
                "properties": {"calls": {"type": "array", "minItems": 1, "items": {
                    "type": "object",
                    "properties": {"name": {"type": "string"}, "arguments": {"type": "object"}},
                    "required": ["name"]
                }}},
                "required": ["calls"]
            })
        },
        output: || json!({"type": "object", "properties": {"results": {"type": "array"}, "calls": {"type": "integer"}}}),
        run: |_, _, _| Err("A batch is run by the server".into()),
    },
];
