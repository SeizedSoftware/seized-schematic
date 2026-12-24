//! Configurator commands and sequence actions in the application (T11.6, ADR-0176; spec
//! ECC-023, ECM-028, ECU-047, ECU-062): the `config.` commands of the registry called with
//! positional values, sequence actions run on the selection with abort-on-error, formulas
//! calling commands, and the model opened for the command line.

use seized_core::action::{ActionContext, ActionDef, ActionError, Channel, Param};
use seized_core::config_action as ca;
use seized_core::config_component::Datum;
use seized_core::config_formula as cf;
use seized_core::object::ObjectId;

use crate::state::AppState;

/// What runs commands called from formulas: the application.
struct Runner<'a> {
    state: &'a mut AppState,
}

impl cf::Host for Runner<'_> {
    fn execute(&mut self, command: &str, args: Vec<Datum>) -> Result<Datum, String> {
        self.state.run_config_command(command, &args)?;
        Ok(Datum::Null)
    }

    /// ECF-025: generated files go below the model file's folder, per project.
    fn output_dir(&self, project: &str) -> std::path::PathBuf {
        self.state.config_base_dir().join("output").join(project)
    }

    /// ECF-026: properties a web call would pass, simulated by the setting's `key=value` lines
    /// until startup options come (T11.58).
    fn property(&self, key: &str) -> Option<String> {
        self.state
            .settings
            .text(PROPERTIES_SETTING)
            .lines()
            .filter_map(|l| l.split_once('='))
            .find(|(k, _)| k.trim() == key)
            .map(|(_, v)| v.trim().to_string())
    }

    fn user(&self) -> String {
        self.state.config_user()
    }

    fn roles(&self) -> Vec<String> {
        self.state
            .config_doc()
            .map(|d| {
                seized_core::config_auth::roles(d, &self.state.config_user())
                    .iter()
                    .map(|r| r.label().to_string())
                    .collect()
            })
            .unwrap_or_default()
    }

    /// ADR-0183: a model's relative files lie beside the model file.
    fn base_dir(&self) -> std::path::PathBuf {
        self.state.config_base_dir()
    }

    /// ADR-0183: data sources are answered through the workbench's pools.
    fn query(
        &self,
        source: &seized_core::config_source::Source,
        request: &seized_core::config_source::Request,
    ) -> Result<seized_core::config_source::Table, String> {
        let w = self
            .state
            .config_workbench
            .as_ref()
            .ok_or("The configurator is not open")?;
        w.sources.query(&self.base_dir(), source, request)
    }

    /// ECF-037: a property of a part in the open parts database, by its key.
    fn part_query(&self, number: &str, variant: &str, property: &str) -> Result<Datum, String> {
        let db = self
            .state
            .parts
            .as_ref()
            .ok_or("No parts database is open")?;
        let part = seized_core::parts::find(&db.session.doc, number, variant)
            .ok_or_else(|| format!("There is no part {number} {variant}"))?;
        Ok(match part.get(property) {
            None => Datum::Null,
            Some(seized_core::value::Value::Int(i)) => {
                Datum::Int(i32::try_from(*i).unwrap_or(i32::MAX))
            }
            Some(seized_core::value::Value::Dec(d)) => Datum::Real(*d),
            Some(seized_core::value::Value::Bool(b)) => Datum::Bool(*b),
            Some(v) => Datum::Str(
                v.as_text()
                    .map(str::to_string)
                    .unwrap_or_else(|| format!("{v:?}")),
            ),
        })
    }
}

/// Simulated web-call properties (ECF-026), one `key=value` per line.
pub const PROPERTIES_SETTING: &str = "user.configurator.properties";

impl AppState {
    /// Runs configurator command `command` with positional `args` (ADR-0176): each value
    /// fills the command's next parameter, a component by its absolute name; called
    /// through the Script channel, as every configurator sequence is.
    pub fn run_config_command(&mut self, command: &str, args: &[Datum]) -> Result<(), String> {
        // ADR-0181: a command of the model, by absolute name.
        if !ca::is_command(command)
            && let Some(r) = self.run_model_command(command, args)
        {
            return r;
        }
        if !ca::is_command(command) {
            return Err(format!("{command} is no configurator command"));
        }
        let reg = self.actions.clone();
        let def = reg
            .get(command)
            .ok_or_else(|| format!("There is no command {command}"))?;
        if args.len() > def.params.len() {
            return Err(format!(
                "{command} takes at most {} argument(s)",
                def.params.len()
            ));
        }
        let mut ctx = ActionContext::new();
        {
            let empty = seized_core::object::Document::new();
            let doc = self.config_doc().unwrap_or(&empty);
            for (p, a) in def.params.iter().zip(args) {
                ctx.set(p.name, ca::argument_text(doc, a));
            }
        }
        self.log_profile();
        let start = std::time::Instant::now();
        let r = reg
            .execute_via(Channel::Script, self, command, &mut ctx)
            .map_err(|e| e.to_string());
        seized_core::config_formula::profile(start.elapsed(), || command.to_string());
        self.log_profile();
        r
    }

    /// Formula `text` evaluated on component `this` in the workbench, where it may call
    /// commands (`type('…').execute(…)`, ADR-0176).
    pub fn evaluate_config_formula(&mut self, this: ObjectId, text: &str) -> Result<Datum, String> {
        self.evaluate_config_expr(this, &cf::parse(text)?)
    }

    /// Parsed formula `e` evaluated as [`AppState::evaluate_config_formula`] does.
    pub fn evaluate_config_expr(&mut self, this: ObjectId, e: &cf::Expr) -> Result<Datum, String> {
        self.evaluate_config_expr_with(this, e, std::collections::BTreeMap::new())
    }

    /// [`AppState::evaluate_config_expr`] with variables `vars` (a job's `trigger.*`,
    /// ADR-0178).
    pub fn evaluate_config_expr_with(
        &mut self,
        this: ObjectId,
        e: &cf::Expr,
        vars: std::collections::BTreeMap<String, Datum>,
    ) -> Result<Datum, String> {
        let doc = self.config_doc().ok_or("Choose a model file")?.clone();
        let (names, values): (Vec<String>, Vec<Datum>) = vars.into_iter().unzip();
        self.with_config_context(&doc, None, |ctx| {
            ctx.with_bound(&names, values, |ctx| ctx.eval(e, this))
        })
    }

    /// `f` run with the application's formula context on `doc`: its host, the formula cache
    /// and, when generating a text discipline, its structure (ADR-0180).
    pub(crate) fn with_config_context<T>(
        &mut self,
        doc: &seized_core::object::Document,
        structure: Option<&seized_core::config_discipline::Structure>,
        f: impl FnOnce(&mut cf::Context<'_>) -> T,
    ) -> T {
        let cache = self.config_cache();
        let mut runner = Runner { state: self };
        let ctx = cf::Context::with_commands(doc, &mut runner).cached(cache.as_deref());
        let mut ctx = match structure {
            Some(s) => ctx.in_structure(s),
            None => ctx,
        };
        f(&mut ctx)
    }

    /// Runs sequence action `action` on `selection` (ECC-023, ECU-062): each call's
    /// arguments evaluated on the first selected component, the command run; a call that
    /// fails is recorded and the chain goes on, unless an abort-on-error call follows it.
    /// Returns the failures.
    pub fn run_config_action(
        &mut self,
        action: ObjectId,
        selection: &[ObjectId],
    ) -> Result<Vec<String>, String> {
        let doc = self.config_doc().ok_or("Choose a model file")?;
        if !ca::actions_for(doc, selection)
            .iter()
            .any(|a| a.id == action)
        {
            return Err("The action does not apply to the selection".into());
        }
        let this = *selection.first().ok_or("Nothing is selected")?;
        let mut failures: Vec<String> = Vec::new();
        for (command, arguments) in ca::calls(doc, action) {
            if command == ca::ABORT_ON_ERROR {
                if failures.is_empty() {
                    continue;
                }
                break;
            }
            // Arguments are read on the model as the calls before left it, in the workbench,
            // so an argument may itself call a command.
            let args: Result<Vec<Datum>, String> = arguments
                .iter()
                .map(|a| {
                    if cf::is_formula(a) {
                        self.evaluate_config_formula(this, a)
                    } else {
                        Ok(Datum::Str(a.trim().to_string()))
                    }
                })
                .collect();
            let r = args.and_then(|a| self.run_config_command(&command, &a));
            if let Err(e) = r {
                failures.push(format!("{command}: {e}"));
            }
        }
        Ok(failures)
    }
}

/// Registers the configurator commands (ADR-0176).
pub fn register(r: &mut seized_core::action::ActionRegistry<AppState>) {
    const SET_VALUE: &[Param] = &[
        Param::required("Component", "The project component, by absolute name"),
        Param::required("Parameter", "The parameter's name"),
        Param::required(
            "Value",
            "The value, written as a literal of the parameter's type",
        ),
    ];
    r.register(
        ActionDef::new(
            "config.set_value",
            "Set parameter value",
            "Set a parameter of a configurator project component",
        )
        .params(SET_VALUE),
        |s: &mut AppState, ctx| {
            let name = ctx.get("Component").unwrap_or_default().to_string();
            let id = s
                .config_doc()
                .and_then(|d| ca::named(d, &name))
                .map(|o| o.id)
                .ok_or_else(|| ActionError::Failed(format!("There is no component {name}")))?;
            let p = ctx.get("Parameter").unwrap_or_default().to_string();
            let v = ctx.get("Value").unwrap_or_default().to_string();
            s.set_config_value(id, &p, &v).map_err(ActionError::Failed)
        },
    );
    // ECU-017: the progress an action chain reports to the progress bars.
    const PROGRESS: &[Param] = &[Param::required(
        "Percent",
        "How far the action is, 0 to 100",
    )];
    r.register(
        ActionDef::new(
            "config.progress",
            "Report progress",
            "Report how far the running action is, for the form progress bars",
        )
        .params(PROGRESS)
        .channels(seized_core::action::Channels::new(true, true, false)),
        |s: &mut AppState, ctx| {
            let v = ctx.get("Percent").unwrap_or_default();
            let percent: f64 = v
                .trim()
                .parse()
                .map_err(|_| ActionError::Failed(format!("{v} is no percentage")))?;
            s.set_form_progress(percent).map_err(ActionError::Failed)
        },
    );
    // ECU-008 to ECU-010: a pop-up of a component's form UI, until the `open` element
    // (ECU-032) calls the same.
    const OPEN_POPUP: &[Param] = &[
        Param::required("Component", "The project component, by absolute name"),
        Param::required("Popup", "The pop-up's id in the component's form UI"),
    ];
    r.register(
        ActionDef::new(
            "config.open_popup",
            "Open form pop-up",
            "Open a message, file selection or content-area pop-up of a component's form UI",
        )
        .params(OPEN_POPUP)
        .channels(seized_core::action::Channels::new(true, true, false)),
        |s: &mut AppState, ctx| {
            let name = ctx.get("Component").unwrap_or_default().to_string();
            let id = s
                .config_doc()
                .and_then(|d| ca::named(d, &name))
                .map(|o| o.id)
                .ok_or_else(|| ActionError::Failed(format!("There is no component {name}")))?;
            let popup = ctx.get("Popup").unwrap_or_default().to_string();
            s.open_form_popup(id, &popup).map_err(ActionError::Failed)
        },
    );
    // ECU-081, ECA-034: a job's JSON into a map parameter.
    const WRITE_JSON: &[Param] = &[
        Param::required("Json", "The JSON, as text (a job's `trigger.json`)"),
        Param::optional(
            "Component",
            "The component, by absolute name; none: the model's one top-level component",
            "",
        ),
        Param::optional(
            "Parameter",
            "The parameter; none: the one the model variable names",
            "",
        ),
    ];
    r.register(
        ActionDef::new(
            "config.write_json",
            "Write JSON into a parameter",
            "Write a job's JSON into a Map or List parameter (ECU-081)",
        )
        .params(WRITE_JSON)
        // Inside a job only: no place on the ribbon.
        .channels(seized_core::action::Channels::new(true, true, false)),
        |s: &mut AppState, ctx| {
            let doc = s
                .config_doc()
                .ok_or_else(|| failed("Choose a model file"))?;
            let name = ctx.get("Component").unwrap_or_default().trim().to_string();
            let target = if name.is_empty() {
                let tops: Vec<_> = doc
                    .of_class(seized_core::config_component::INSTANCE_CLASS)
                    .filter(|o| {
                        o.parent.and_then(|p| doc.get(p)).is_some_and(|p| {
                            p.class == seized_core::config_model::MECHATRONIC_CLASS
                        })
                    })
                    .map(|o| o.id)
                    .collect();
                match tops.as_slice() {
                    [one] => *one,
                    _ => {
                        return Err(failed(
                            "The model has not exactly one top-level component: name the component",
                        ));
                    }
                }
            } else {
                ca::named(doc, &name)
                    .map(|o| o.id)
                    .ok_or_else(|| failed(format!("There is no component {name}")))?
            };
            let parameter = ctx.get("Parameter").map(str::to_string);
            let json = ctx.get("Json").unwrap_or_default().to_string();
            let cs = seized_core::config_job::write_json(doc, target, parameter.as_deref(), &json)
                .map_err(failed)?;
            s.config_commit("Write JSON", cs).map_err(failed)
        },
    );
    // ECU-086: the job server's commands, inside a job.
    const MARK: &[Param] = &[Param::required(
        "Path",
        "The file, in or relative to the job's output folder, or an http(s) URL",
    )];
    const PUT_RESULT: &[Param] = &[
        Param::required("Key", "The key"),
        Param::required("Data", "The value: JSON, or text"),
    ];
    const MESSAGE: &[Param] = &[Param::required("Message", "The message")];
    r.register(
        ActionDef::new(
            "jobserver.mark_file_for_download",
            "Mark file for download",
            "Offer a file of the job's output folder (or a URL) for download (ECS-047)",
        )
        .params(MARK)
        // Inside a job only: no place on the ribbon.
        .channels(seized_core::action::Channels::new(true, true, false)),
        |s: &mut AppState, ctx| {
            let p = ctx.get("Path").unwrap_or_default().to_string();
            s.mark_job_download(&p).map_err(failed)
        },
    );
    r.register(
        ActionDef::new(
            "jobserver.put_result",
            "Put result",
            "Set a key of the result data the job's status returns",
        )
        .params(PUT_RESULT)
        // Inside a job only: no place on the ribbon.
        .channels(seized_core::action::Channels::new(true, true, false)),
        |s: &mut AppState, ctx| {
            let k = ctx.get("Key").unwrap_or_default().to_string();
            let d = ctx.get("Data").unwrap_or_default().to_string();
            s.put_job_result(&k, &d).map_err(failed)
        },
    );
    r.register(
        ActionDef::new(
            "jobserver.set_progress_message",
            "Set progress message",
            "Set the message the job's status returns",
        )
        .params(MESSAGE)
        // Inside a job only: no place on the ribbon.
        .channels(seized_core::action::Channels::new(true, true, false)),
        |s: &mut AppState, ctx| {
            let m = ctx.get("Message").unwrap_or_default().to_string();
            s.set_job_message(&m).map_err(failed)
        },
    );
    const SAVE: &[Param] = &[Param::optional(
        "Object",
        "The object whose changes are saved, by absolute name; none: all",
        "",
    )];
    r.register(
        ActionDef::new(
            "config.save",
            "Save model",
            "Save the configurator model (ECU-079)",
        )
        .params(SAVE),
        |s: &mut AppState, ctx| {
            // The model is one unit of work: saving for an object saves it all.
            let object = ctx.get("Object").unwrap_or_default().trim();
            if !object.is_empty() {
                let doc = s
                    .config_doc()
                    .ok_or_else(|| failed("Choose a model file"))?;
                ca::named(doc, object)
                    .ok_or_else(|| failed(format!("There is nothing named {object}")))?;
            }
            s.save_model().map_err(ActionError::Failed)
        },
    );
    r.register(
        ActionDef::new(
            ca::ABORT_ON_ERROR,
            "Abort on error",
            "Stop the rest of a command chain when a command before failed",
        ),
        // ECU-062: what it stops is decided by the chain that runs it; on its own it does
        // nothing.
        |_: &mut AppState, _| Ok(()),
    );
    const CREATE: &[Param] = &[
        Param::required("Class", "The class, by absolute name"),
        Param::required(
            "Parent",
            "The parent component or project, by absolute name",
        ),
        Param::required("Name", "The new component's name; a taken one is numbered"),
        Param::optional(
            "InstantiateExtensions",
            "Fill its extension points",
            "false",
        ),
        Param::optional("Placeholder", "The parent's placeholder it goes into", ""),
    ];
    r.register(
        ActionDef::new(
            "config.create_instance",
            "Create instance",
            "Create a component of a class under a parent (ECU-065)",
        )
        .params(CREATE),
        |s: &mut AppState, ctx| {
            let get = |k: &str| ctx.get(k).unwrap_or_default().trim().to_string();
            let doc = s
                .config_doc()
                .ok_or_else(|| failed("Choose a model file"))?;
            let parent = structure_root(doc, &get("Parent")).map_err(failed)?;
            let ph = get("Placeholder");
            let (_, cs) = seized_core::config_project::create_instance(
                doc,
                &get("Class"),
                parent,
                &get("Name"),
                (!ph.is_empty()).then_some(ph.as_str()),
                get("InstantiateExtensions") == "true",
            )
            .map_err(failed)?;
            let created: Vec<ObjectId> = cs
                .iter()
                .filter_map(|c| match c {
                    seized_core::command::Change::Insert(o)
                        if o.class == seized_core::config_component::INSTANCE_CLASS =>
                    {
                        Some(o.id)
                    }
                    _ => None,
                })
                .collect();
            s.config_commit("Create instance", cs).map_err(failed)?;
            s.after_instantiation(&created);
            Ok(())
        },
    );
    const NEW_PROJECT: &[Param] = &[
        Param::required("Name", "The project's name"),
        Param::optional("Libraries", "The libraries it imports, comma-separated", ""),
        Param::optional(
            "Components",
            "Classes to instantiate on its root, comma-separated",
            "",
        ),
    ];
    r.register(
        ActionDef::new(
            "config.new_project",
            "New configurator project",
            "Create a project with libraries and instances (ECU-077)",
        )
        .params(NEW_PROJECT),
        |s: &mut AppState, ctx| {
            let list = |k: &str| -> Vec<String> {
                ctx.get(k)
                    .unwrap_or_default()
                    .split(',')
                    .map(str::trim)
                    .filter(|x| !x.is_empty())
                    .map(String::from)
                    .collect()
            };
            let w = crate::config_workbench_ui::ProjectWizard {
                name: ctx.get("Name").unwrap_or_default().trim().to_string(),
                imports: list("Libraries"),
                components: list("Components"),
            };
            s.finish_project_wizard(&w).map(drop).map_err(failed)
        },
    );
    r.register(
        ActionDef::new(
            "config.clear_values",
            "Clear values",
            "Remove the parameter values of a structure (ECU-063)",
        )
        .params(ROOT),
        |s: &mut AppState, ctx| {
            let doc = s
                .config_doc()
                .ok_or_else(|| failed("Choose a model file"))?;
            let root = structure_root(doc, ctx.get("Root").unwrap_or_default()).map_err(failed)?;
            s.clear_config_values(root).map_err(failed)
        },
    );
    const PROJECT: &[Param] = &[Param::required("Project", "The project, by name")];
    r.register(
        ActionDef::new(
            "config.update_variants",
            "Update variants",
            "Apply the disablers to a project with the explicit variant update (ECU-084)",
        )
        .params(PROJECT),
        |s: &mut AppState, ctx| {
            let doc = s
                .config_doc()
                .ok_or_else(|| failed("Choose a model file"))?;
            let name = ctx.get("Project").unwrap_or_default().trim().to_string();
            let p = seized_core::config_model::assemblies(
                doc,
                seized_core::config_model::AssemblyKind::Project,
            )
            .into_iter()
            .find(|a| seized_core::config_model::name(a) == name)
            .map(|a| a.id)
            .ok_or_else(|| failed(format!("There is no project {name}")))?;
            s.update_config_variants(p).map_err(failed)
        },
    );
    register_base(r);
    crate::config_files_ui::register(r);
}

/// The rest of the base command set (ECM-029): the formula cache, opening an object by name
/// and the extension points of a structure.
fn register_base(r: &mut seized_core::action::ActionRegistry<AppState>) {
    use seized_core::action::Channels;
    // Called from forms, formulas and jobs, not placed on the ribbon.
    let off_ribbon = Channels::new(true, true, false);
    r.register(
        ActionDef::new(
            "config.start_cache",
            "Start formula cache",
            "Keep formula results for faster recalculation (ECU-083)",
        )
        .channels(off_ribbon),
        |s: &mut AppState, _| s.start_config_cache().map_err(failed),
    );
    r.register(
        ActionDef::new(
            "config.stop_cache",
            "Stop formula cache",
            "Drop the kept formula results, so formulas see changed data (ECU-083)",
        )
        .channels(off_ribbon),
        |s: &mut AppState, _| s.stop_config_cache().map_err(failed),
    );
    const OPEN: &[Param] = &[Param::required(
        "Name",
        "The object, by absolute name or relative to the selection; #Page:<id> appended opens \
         that form page",
    )];
    r.register(
        ActionDef::new(
            "config.open",
            "Open configuration object",
            "Select an object by name; a class opens in the component editor (ECM-029)",
        )
        .params(OPEN)
        .channels(off_ribbon),
        |s: &mut AppState, ctx| {
            s.open_config_target(ctx.get("Name").unwrap_or_default())
                .map_err(failed)
        },
    );
    const IMPORT: &[Param] = &[
        Param::required(
            "Root",
            "The project, or a component in it, by absolute name",
        ),
        Param::required("Libraries", "The libraries to import, comma-separated"),
    ];
    r.register(
        ActionDef::new(
            "config.import_libraries",
            "Import libraries",
            "Add libraries to a project's imports and save the model (ECT-028)",
        )
        .params(IMPORT)
        .channels(off_ribbon),
        |s: &mut AppState, ctx| {
            let names: Vec<String> = ctx
                .get("Libraries")
                .unwrap_or_default()
                .split(',')
                .map(str::trim)
                .filter(|x| !x.is_empty())
                .map(String::from)
                .collect();
            let root = ctx.get("Root").unwrap_or_default();
            s.import_config_libraries(root.trim(), &names)
                .map_err(failed)
        },
    );
    const EXTENSIONS: &[Param] = &[
        Param::required("Root", "The project or component, by absolute name"),
        Param::optional(
            "AllLevels",
            "Also update the extension points of the components placed (true or false)",
            "false",
        ),
    ];
    r.register(
        ActionDef::new(
            "config.update_extensions",
            "Update extension points",
            "Fill the extension points below a component (ECU-076)",
        )
        .params(EXTENSIONS)
        .channels(off_ribbon),
        |s: &mut AppState, ctx| {
            let doc = s
                .config_doc()
                .ok_or_else(|| failed("Choose a model file"))?;
            let root = structure_root(doc, ctx.get("Root").unwrap_or_default()).map_err(failed)?;
            let all = ctx.get("AllLevels").unwrap_or_default().trim() == "true";
            s.update_config_extensions(root, None, all)
                .map(drop)
                .map_err(failed)
        },
    );
    r.register(
        ActionDef::new(
            "config.remove_extensions",
            "Remove extensions",
            "Remove the components on the extension points below a component (ECU-076)",
        )
        .params(ROOT)
        .channels(off_ribbon),
        |s: &mut AppState, ctx| {
            let doc = s
                .config_doc()
                .ok_or_else(|| failed("Choose a model file"))?;
            let root = structure_root(doc, ctx.get("Root").unwrap_or_default()).map_err(failed)?;
            s.remove_config_extensions(root, None).map_err(failed)
        },
    );
}

const ROOT: &[Param] = &[Param::required(
    "Root",
    "The project or component, by absolute name",
)];

fn failed(e: impl std::fmt::Display) -> ActionError {
    ActionError::Failed(e.to_string())
}

/// The structure object named `name`: a component, or a project's mechatronic root.
fn structure_root(doc: &seized_core::object::Document, name: &str) -> Result<ObjectId, String> {
    let o = ca::named(doc, name.trim()).ok_or_else(|| format!("There is nothing named {name}"))?;
    if o.class == seized_core::config_model::ASSEMBLY_CLASS {
        seized_core::config_model::mechatronic_root_of(doc, o.id)
            .ok_or_else(|| format!("{name} has no mechatronic root"))
    } else {
        Ok(o.id)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use crate::config_workbench_ui::CONNECTION_SETTING;
    use seized_core::config_component as cc;
    use seized_core::config_model::{self as cm, AssemblyKind};
    use seized_core::value::Value;
    use std::path::Path;

    /// A model: class L.Motor (top level, parameters A and B) with an instance P.M1.
    pub(crate) fn model(s: &mut AppState, dir: &Path) -> (ObjectId, ObjectId, ObjectId) {
        s.settings
            .set(CONNECTION_SETTING, Value::Text(String::new()))
            .unwrap();
        s.open_configurator().unwrap();
        s.switch_model(&dir.join("m.sscm"), false).unwrap();
        let l = s
            .new_config_assembly(AssemblyKind::Library, "L", &["Base".into()])
            .unwrap();
        let motor = s.new_config_class(l, "Motor", cc::MECHATRONIC).unwrap();
        s.new_config_class(l, "Lamp", cc::MECHATRONIC).unwrap();
        let doc = s.config_doc().unwrap().clone();
        let mut cs = cc::set_levels(motor, &[], true);
        for n in ["A", "B"] {
            cs.push(
                cc::add_parameter(&doc, motor, n, "Integer", "", "0")
                    .unwrap()
                    .1,
            );
        }
        s.config_workbench
            .as_mut()
            .unwrap()
            .model
            .as_mut()
            .unwrap()
            .session
            .commit("setup", cs)
            .unwrap();
        let p = s
            .new_config_assembly(AssemblyKind::Project, "P", &["L".into()])
            .unwrap();
        let root = cm::mechatronic_root_of(s.config_doc().unwrap(), p).unwrap();
        let m1 = s.drop_config_class(root, "L.Motor").unwrap();
        (l, motor, m1)
    }

    fn commit(s: &mut AppState, cs: Vec<seized_core::command::Change>) {
        s.config_workbench
            .as_mut()
            .unwrap()
            .model
            .as_mut()
            .unwrap()
            .session
            .commit("t", cs)
            .unwrap();
    }

    fn value(s: &AppState, id: ObjectId, p: &str) -> Datum {
        cc::value(s.config_doc().unwrap(), id, p).unwrap()
    }

    #[test]
    fn a_sequence_action_runs_its_commands_in_order_and_aborts_on_error() {
        // ECC-023 AC, ECM-028 AC, ECU-062 AC.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let (l, _, m1) = model(&mut s, tmp.path());
        let doc = s.config_doc().unwrap().clone();
        let (a, c) = ca::add_action(&doc, l, "Prepare", "Prepare", "L.Motor", "1").unwrap();
        commit(&mut s, vec![c]);
        // B reads A, so the second call sees the first's result: they ran in order; a value
        // reaches the command as its text.
        for args in [["=this", "A", "4"], ["=this", "B", "=$A * 2"]] {
            let doc = s.config_doc().unwrap().clone();
            let args: Vec<String> = args.iter().map(|x| (*x).to_string()).collect();
            let c = ca::add_call(&doc, a, "config.set_value", &args).unwrap();
            commit(&mut s, vec![c]);
        }
        // Shown on the motor only.
        let doc = s.config_doc().unwrap();
        assert_eq!(ca::actions_for(doc, &[m1]).len(), 1);
        let failures = s.run_config_action(a, &[m1]).unwrap();
        assert!(failures.is_empty(), "{failures:?}");
        assert_eq!(value(&s, m1, "A"), Datum::Int(4));
        assert_eq!(value(&s, m1, "B"), Datum::Int(8));
        // ECU-062: the second of three fails, abort follows, the third does not run.
        let doc = s.config_doc().unwrap().clone();
        let (chain, c) = ca::add_action(&doc, l, "Chain", "Chain", "L.Motor", "1").unwrap();
        commit(&mut s, vec![c]);
        for (cmd, args) in [
            ("config.set_value", vec!["=this", "A", "1"]),
            ("config.set_value", vec!["=this", "Nope", "1"]),
            (ca::ABORT_ON_ERROR, vec![]),
            ("config.set_value", vec!["=this", "B", "99"]),
        ] {
            let doc = s.config_doc().unwrap().clone();
            let args: Vec<String> = args.iter().map(|x| (*x).to_string()).collect();
            let c = ca::add_call(&doc, chain, cmd, &args).unwrap();
            commit(&mut s, vec![c]);
        }
        let failures = s.run_config_action(chain, &[m1]).unwrap();
        assert_eq!(failures.len(), 1, "{failures:?}");
        assert_eq!(value(&s, m1, "A"), Datum::Int(1));
        assert_eq!(value(&s, m1, "B"), Datum::Int(8), "the third did not run");
    }

    #[test]
    fn one_command_gives_one_result_from_every_surface() {
        // ECU-047 AC: called directly (as a form action calls it), from a formula and as
        // a job's action list names it, the same arguments give the same value.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let (_, _, m1) = model(&mut s, tmp.path());
        let reset = |s: &mut AppState| {
            s.set_config_value(m1, "A", "0").unwrap();
        };
        s.run_config_command(
            "config.set_value",
            &[
                Datum::Component(m1),
                Datum::Str("A".into()),
                Datum::Str("7".into()),
            ],
        )
        .unwrap();
        let direct = value(&s, m1, "A");
        reset(&mut s);
        s.evaluate_config_formula(m1, "=type('config.set_value').execute(this, 'A', '7')")
            .unwrap();
        let formula = value(&s, m1, "A");
        reset(&mut s);
        let mut ctx = ActionContext::from([
            ("Component".to_string(), "P.Motor1".to_string()),
            ("Parameter".to_string(), "A".to_string()),
            ("Value".to_string(), "7".to_string()),
        ]);
        s.actions
            .clone()
            .execute_via(Channel::Script, &mut s, "config.set_value", &mut ctx)
            .unwrap();
        let job = value(&s, m1, "A");
        assert_eq!(direct, Datum::Int(7));
        assert_eq!((formula, job), (direct.clone(), direct));
        // Not a configurator command, too many arguments, a formula in the library.
        assert!(s.run_config_command("page.new", &[]).is_err());
        assert!(
            s.run_config_command("config.save", &[Datum::Int(1)])
                .is_err()
        );
        let doc = s.config_doc().unwrap();
        assert!(cf::evaluate(doc, m1, "=type('config.save').execute()").is_err());
    }

    #[test]
    fn a_sqlite_source_is_queried_through_the_application_host() {
        // ADR-0183: the application answers relational sources through its pools; a
        // relative file lies beside the model.
        use seized_core::command::Change;
        use seized_core::config_source as cs;
        use seized_core::value::Value;
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let (l, _, m1) = model(&mut s, tmp.path());
        let db = s.config_base_dir().join("parts.sqlite");
        let conn = rusqlite::Connection::open(&db).unwrap();
        conn.execute_batch(
            "CREATE TABLE parts (key TEXT, name TEXT);
             INSERT INTO parts VALUES ('K1', 'Motor'), ('K2', 'Drive');",
        )
        .unwrap();
        drop(conn);
        let doc = s.config_doc().unwrap().clone();
        let (src, c) = cs::add_source(&doc, l, "Parts", cs::Kind::Sqlite).unwrap();
        commit(&mut s, vec![c]);
        commit(
            &mut s,
            vec![
                Change::set(src, cs::FILE_KEY, Value::Text("parts.sqlite".into())),
                Change::set(src, cs::TABLE_KEY, Value::Text("parts".into())),
            ],
        );
        let mut on = |f: &str| {
            let d = s.evaluate_config_formula(m1, f).unwrap();
            cf::render(s.config_doc().unwrap(), &d)
        };
        assert_eq!(
            on("=type('L.Parts').perform('SELECT name FROM parts WHERE rowid = 2').name.first"),
            "Drive"
        );
        assert_eq!(on("=type('L.Parts').content().size"), "2");
        assert_eq!(on("=type('L.Parts').isAvailable()"), "true");
    }

    #[test]
    fn the_formula_cache_and_the_base_commands() {
        // ECM-029 AC: start the cache, change a parameter, stop it, re-evaluate: the new value.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let (l, motor, m1) = model(&mut s, tmp.path());
        let doc = s.config_doc().unwrap().clone();
        let (_, c) = cc::add_parameter(&doc, motor, "Twice", "Integer", "", "=$A * 2").unwrap();
        commit(&mut s, vec![c]);
        let twice = |s: &mut AppState| s.evaluate_config_formula(m1, "=$Twice").unwrap();
        s.set_config_value(m1, "A", "4").unwrap();
        s.run_config_command("config.start_cache", &[]).unwrap();
        assert_eq!(twice(&mut s), Datum::Int(8));
        s.set_config_value(m1, "A", "5").unwrap();
        assert_eq!(twice(&mut s), Datum::Int(8), "the kept result");
        s.run_config_command("config.stop_cache", &[]).unwrap();
        assert_eq!(twice(&mut s), Datum::Int(10));
        s.set_config_value(m1, "A", "6").unwrap();
        assert_eq!(twice(&mut s), Datum::Int(12), "no cache: evaluated afresh");
        // A formula stopping the cache it runs under leaves no cache behind.
        s.run_config_command("config.start_cache", &[]).unwrap();
        s.evaluate_config_formula(m1, "=type('config.stop_cache').execute()")
            .unwrap();
        assert!(s.config_cache().is_none());
        // Open by absolute name and relative to the selection; a class opens its editor.
        let opened = s
            .run_config_command("config.open", &[Datum::Str("L.Motor".into())])
            .map(|_| s.config_workbench.as_ref().unwrap().selected);
        assert_eq!(opened, Ok(Some(motor)));
        assert!(
            s.config_workbench
                .as_ref()
                .unwrap()
                .editors
                .contains_key(&motor)
        );
        s.config_workbench.as_mut().unwrap().selected = Some(l);
        assert_eq!(s.open_config_object("Lamp").map(|id| id != motor), Ok(true));
        assert!(s.open_config_object("Nothing").is_err());
    }
}
