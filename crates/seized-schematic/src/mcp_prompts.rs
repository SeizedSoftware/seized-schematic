//! Prompts and guidance for agents (MCP-012, ADR-0207): prompts for the common jobs,
//! written against the open project (its macros, libraries, conventions), and guidance
//! resources an agent reads before it starts.

use std::path::Path;

use serde_json::{Value as J, json};

use crate::state::AppState;

/// The guidance resources.
pub const CONVENTIONS_URI: &str = "seized://guidance/conventions";
pub const LIBRARIES_URI: &str = "seized://guidance/libraries";
/// The symbols of one library, by its name.
pub const SYMBOLS_URI: &str = "seized://guidance/symbols/";
pub const PROPERTIES_URI: &str = "seized://guidance/properties";
/// The schema of form UI documents (MCP-008).
pub const FORM_UI_URI: &str = "seized://guidance/form-ui";

/// A prompt: its name, title, description and arguments (name, description, required).
struct Prompt {
    name: &'static str,
    title: &'static str,
    description: &'static str,
    arguments: &'static [(&'static str, &'static str, bool)],
}

const PROMPTS: [Prompt; 4] = [
    Prompt {
        name: "motor_starter",
        title: "Motor starter",
        description: "Draw a direct-on-line motor starter on a page, built from the project's own macros and libraries",
        arguments: &[
            (
                "page",
                "The page it goes on (name or id); a new page when not given",
                false,
            ),
            ("motor", "The motor's device identifier, e.g. M1", false),
        ],
    },
    Prompt {
        name: "plc_documentation",
        title: "PLC documentation",
        description: "Document a PLC card's inputs and outputs on schematic pages",
        arguments: &[("card", "The card's device tag, e.g. -A1", true)],
    },
    Prompt {
        name: "check_and_fix",
        title: "Check and fix",
        description: "Run the project checks, fix what can be fixed and report the rest",
        arguments: &[(
            "checkpoint",
            "Only what changed since this checkpoint",
            false,
        )],
    },
    Prompt {
        name: "configurator_form",
        title: "Configurator form",
        description: "Build the form users configure the components of a class with",
        arguments: &[("class", "The class, by dotted name (Feeders.Dol)", true)],
    },
];

/// The macro files under `dir`, as paths relative to it, sorted.
fn macro_files(dir: &Path) -> Vec<String> {
    let exts: Vec<&str> = [
        seized_core::macros::Kind::Window,
        seized_core::macros::Kind::Symbol,
        seized_core::macros::Kind::Page,
    ]
    .iter()
    .map(|k| k.extension())
    .collect();
    let mut out = Vec::new();
    let mut todo = vec![dir.to_path_buf()];
    while let Some(d) = todo.pop() {
        let Ok(entries) = std::fs::read_dir(&d) else {
            continue;
        };
        for e in entries.flatten() {
            let p = e.path();
            if p.is_dir() {
                todo.push(p);
            } else if p
                .extension()
                .and_then(|x| x.to_str())
                .is_some_and(|x| exts.contains(&x))
            {
                let rel = p.strip_prefix(dir).unwrap_or(&p);
                out.push(rel.display().to_string().replace('\\', "/"));
            }
        }
    }
    out.sort();
    out
}

impl AppState {
    /// The macros an agent should build from: the macro files of the project's macro folder
    /// and the macros already placed in the project, by name with their descriptions.
    fn macros_in_use(&self) -> (Vec<String>, Vec<String>) {
        let files: Vec<String> = macro_files(&self.macros_dir)
            .into_iter()
            .map(|f| {
                // One that does not read, or says nothing of itself, is told by its name.
                let d =
                    crate::macro_choice_ui::Details::read(&self.macros_dir.join(&f), &self.lang)
                        .map(|d| d.description)
                        .unwrap_or_default();
                match d.trim() {
                    "" => f,
                    d => format!("{f}: {d}"),
                }
            })
            .collect();
        let placed: Vec<String> = {
            let Some(s) = self.session() else {
                return (files, Vec::new());
            };
            let pages: Vec<_> = seized_core::page::pages(&s.doc, &self.page_structure)
                .into_iter()
                .map(|p| p.id())
                .collect();
            let mut v: Vec<String> =
                seized_core::macro_box::entries(&s.doc, &pages, self.is_macro_project())
                    .into_iter()
                    .filter(|e| !e.name.is_empty())
                    .map(|e| {
                        let name = if e.dir.is_empty() {
                            e.name.clone()
                        } else {
                            format!("{}/{}", e.dir, e.name)
                        };
                        if e.description.is_empty() {
                            name
                        } else {
                            format!("{name}: {}", e.description)
                        }
                    })
                    .collect();
            v.sort();
            v.dedup();
            v
        };
        (files, placed)
    }

    /// The project's conventions (MCP-012): how device tags and page names are written, the
    /// structure identifiers its pages use, its check scheme.
    pub fn conventions_resource(&self) -> J {
        let c = self.completion();
        let mut functions = std::collections::BTreeSet::new();
        let mut locations = std::collections::BTreeSet::new();
        if let Some(s) = self.session() {
            for p in seized_core::page::pages(&s.doc, &self.page_structure) {
                for (b, v) in seized_core::device_tag::blocks_of(p.0) {
                    match b {
                        seized_core::identifier::Block::FunctionDesignation if !v.is_empty() => {
                            functions.insert(v);
                        }
                        seized_core::identifier::Block::LocationDesignation if !v.is_empty() => {
                            locations.insert(v);
                        }
                        _ => {}
                    }
                }
            }
        }
        let blocks: Vec<(seized_core::identifier::Block, &str)> = vec![
            (seized_core::identifier::Block::FunctionDesignation, "A1"),
            (seized_core::identifier::Block::LocationDesignation, "CAB"),
            (seized_core::identifier::Block::Device, "Q1"),
        ];
        json!({
            "device_tag_example": c.syntax.format_blocks(blocks.into_iter()),
            "explanation": "A device's tag is its page's structure (function =, location +) and its own device identifier (-); a device identifier is a letter code by its kind (Q switching, K contactor, M motor, X terminal, F protection) and a number.",
            "functions_in_use": functions,
            "locations_in_use": locations,
            "check_scheme": self.check_scheme(),
            "pages": self.project_tree()["pages"].clone(),
        })
    }

    /// The libraries and macros an agent builds from (MCP-012), with what each is for.
    pub fn libraries_resource(&self) -> J {
        let (files, placed) = self.macros_in_use();
        let symbols: Vec<J> = self
            .session()
            .map(|s| {
                seized_core::project_symbols::libraries(&s.doc)
                    .into_iter()
                    .map(|l| {
                        let single = seized_core::project_symbols::is_single_line(&s.doc, &l.name);
                        let count = seized_core::project_symbols::symbols(&s.doc, l.id)
                            .map_or(0, |v| v.len());
                        json!({
                            "name": l.name,
                            "symbols": count,
                            "representation": if single { "single-line" } else { "multi-line" },
                            "purpose": l.description,
                            "uri": format!("{SYMBOLS_URI}{}", l.name),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        json!({
            "symbol_libraries": symbols,
            "macro_folder": self.macros_dir.display().to_string(),
            "macro_files": files,
            "macros_in_project": placed,
            "explanation": "Place symbols with symbol.place (library and number; a library's uri lists its symbols); macros insert whole circuits: prefer the project's macros over drawing from single symbols.",
        })
    }

    /// The symbols of the project's library `name` (MCP-012): number, name, what each is for
    /// and how many connection points it has.
    fn symbols_resource(&self, name: &str) -> Option<J> {
        let doc = &self.session()?.doc;
        let lib = seized_core::project_symbols::libraries(doc)
            .into_iter()
            .find(|l| l.name == name)?;
        let definitions = seized_core::function_definitions::library();
        let symbols: Vec<J> = seized_core::project_symbols::symbols(doc, lib.id)
            .unwrap_or_default()
            .iter()
            .filter(|y| !y.prevent_placement)
            .map(|y| {
                let function = y.function.as_deref();
                json!({
                    "number": y.number,
                    "name": y.name,
                    "description": y.description,
                    "function": function.and_then(|k| definitions.get(k)).map(|d| d.name()),
                    "connection_points": y.point_count(),
                    "variants": y.variants.keys().map(|v| v.label()).collect::<Vec<_>>(),
                })
            })
            .collect();
        Some(json!({"library": name, "purpose": lib.description, "symbols": symbols}))
    }

    /// The property catalogue (MCP-012): every class with its properties, what each means,
    /// its type and its unit.
    pub fn properties_resource(&self) -> J {
        let Some(s) = self.session() else {
            return json!({"classes": {}});
        };
        let classes: serde_json::Map<String, J> = s
            .registry
            .classes()
            .map(|c| {
                let props: Vec<J> = s
                    .registry
                    .listed(c)
                    .map(crate::mcp_read::schema_of)
                    .collect();
                (c.to_string(), J::Array(props))
            })
            .filter(|(_, p)| p.as_array().is_some_and(|a| !a.is_empty()))
            .collect();
        json!({
            "classes": classes,
            "explanation": "seized://class/{name} gives one class alone.",
        })
    }

    /// Guidance resource `uri`, if it is one.
    pub fn guidance_resource(&self, uri: &str) -> Option<J> {
        match uri {
            CONVENTIONS_URI => Some(self.conventions_resource()),
            LIBRARIES_URI => Some(self.libraries_resource()),
            PROPERTIES_URI => Some(self.properties_resource()),
            FORM_UI_URI => Some(json!({"xsd": seized_io::config_form_schema::xsd()})),
            _ => self.symbols_resource(uri.strip_prefix(SYMBOLS_URI)?),
        }
    }

    /// Prompt `name` with `args` (MCP-012), written against the open project.
    pub fn prompt(&self, name: &str, args: &J) -> Result<J, String> {
        let p = PROMPTS
            .iter()
            .find(|p| p.name == name)
            .ok_or_else(|| format!("There is no prompt {name}"))?;
        for (a, _, required) in p.arguments {
            if *required && args.get(*a).and_then(J::as_str).is_none_or(str::is_empty) {
                return Err(format!("The prompt needs {a}"));
            }
        }
        let arg = |k: &str| {
            args.get(k)
                .and_then(J::as_str)
                .unwrap_or("")
                .trim()
                .to_string()
        };
        let project = self.project_tree()["project"]
            .as_str()
            .unwrap_or("the open project")
            .to_string();
        let list = |v: &[String]| {
            if v.is_empty() {
                "(none)".to_string()
            } else {
                v.iter()
                    .map(|x| format!("- {x}"))
                    .collect::<Vec<_>>()
                    .join("\n")
            }
        };
        let text = match name {
            "motor_starter" => {
                let (files, placed) = self.macros_in_use();
                let motor = Some(arg("motor"))
                    .filter(|m| !m.is_empty())
                    .unwrap_or("M1".into());
                let page = Some(arg("page"))
                    .filter(|m| !m.is_empty())
                    .map_or("a new schematic page (page.create)".to_string(), |p| {
                        format!("page {p}")
                    });
                format!(
                    "In project {project}, draw a direct-on-line motor starter for motor -{motor} on {page}.\n\n\
                     Build it from this project's own macros where one fits:\n\
                     Macro files in {}:\n{}\n\
                     Macros already used in the project:\n{}\n\n\
                     Otherwise place symbols from the project's libraries (see {LIBRARIES_URI}). The circuit, top to \
                     bottom: supply terminals, main switch, motor protection switch, contactor main contacts, motor \
                     terminals, motor; the contactor's coil on the control circuit with its start and stop buttons. \
                     Name devices as {CONVENTIONS_URI} describes. Set a checkpoint first (checkpoint.set), render the \
                     page to look at it (page.render), run checks.run on what you changed and fix what it reports.",
                    self.macros_dir.display(),
                    list(&files),
                    list(&placed),
                )
            }
            "plc_documentation" => format!(
                "In project {project}, document the inputs and outputs of PLC card {}: find it (objects.query with \
                 device_tag), read its points, and place the PLC connection points on schematic pages with their \
                 addresses and symbolic names, one page per card or rack as the project's other PLC pages do. Check \
                 the result with checks.run and show the user the pages (view.show).",
                arg("card")
            ),
            "check_and_fix" => {
                let scope = Some(arg("checkpoint")).filter(|c| !c.is_empty()).map_or(
                    "the whole project (with a progress token for a long run)".to_string(),
                    |c| format!("what changed since checkpoint {c} (scope since_checkpoint)"),
                );
                format!(
                    "In project {project}, run checks.run over {scope}. For every error, read its advice and \
                     the objects it names (explain helps). Where it offers fixes, each is a list of tool calls: choose one \
                     and run its calls; correct the rest with the editing tools. Do it as one batch with a dry run first, \
                     and run the checks again. Report what is left with the objects concerned and why you did not \
                     change them."
                )
            }
            "configurator_form" => format!(
                "Build the form users configure components of class {} with. Read the class's parameters and what \
                 forms it inherits (config.form_ui), and the elements a form may hold ({FORM_UI_URI}). Ask the user \
                 which parameters whoever configures it has to choose, and leave the calculated ones out or read-only. \
                 Group the fields in the order a person decides them, each with a label in the project's language. \
                 Check the document with config.validate until it reports nothing, write it with config.set_form_ui, \
                 then look at it on a component of the class (config.instantiate if there is none, \
                 config.render_form) and correct what is cut off or unclear.",
                arg("class")
            ),
            _ => unreachable!("listed"),
        };
        Ok(json!({
            "description": p.description,
            "messages": [{"role": "user", "content": {"type": "text", "text": text}}],
        }))
    }
}

/// The prompts as `prompts/list` gives them.
pub fn prompt_list() -> J {
    J::Array(
        PROMPTS
            .iter()
            .map(|p| {
                json!({
                    "name": p.name,
                    "title": p.title,
                    "description": p.description,
                    "arguments": p.arguments.iter().map(|(n, d, r)| json!({"name": n, "description": d, "required": r})).collect::<Vec<_>>(),
                })
            })
            .collect(),
    )
}

/// The guidance resources as `resources/list` gives them.
pub fn guidance_list() -> Vec<J> {
    [
        (CONVENTIONS_URI, "conventions", "Project conventions", "How device tags and pages are named here, the structures in use, the check scheme"),
        (LIBRARIES_URI, "libraries", "Libraries and macros", "The symbol libraries and macros to build from, with what each is for"),
        (PROPERTIES_URI, "properties", "Property catalogue", "Every class with its properties, what they mean, their types and units"),
        (FORM_UI_URI, "form-ui", "Form UI schema", "The elements of a configurator class's form UI document and what each may hold, as an XSD"),
    ]
    .iter()
    .map(|(uri, name, title, d)| json!({"uri": uri, "name": name, "title": title, "description": d, "mimeType": "application/json"}))
    .collect()
}
