//! Generating the schematic of a configured project (T11.5, ADR-0175; spec ECC-001, ECC-010,
//! ECC-011, ECC-012, ECC-013, ECM-044): a new Seized Schematic project from the wiring
//! diagram's template, each page component's page macro inserted with its parameters in its
//! placeholders, each fragment's window macro placed with its plug on its page's socket, side
//! by side in sort order, and the socket and plug anchors removed.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use seized_core::command::Change;
use seized_core::config_discipline::{self as cd, Plan};
use seized_core::config_macro::{Enumeration, Naming};
use seized_core::config_model as cm;
use seized_core::object::ObjectId;
use seized_core::props::class;
use seized_core::value::Value;

use crate::config_page_gen::Generation;
use crate::state::AppState;

/// The component this module logs as (ECA-032).
const LOG_COMPONENT: &str = "SchematicGenerator";

/// The sort parameter's name (ECC-012), a user setting.
pub const SORT_VAR: &str = "config_model.sort_parameter";

/// What a generation made: the project file and the messages of what could not be placed.
#[derive(Debug, Clone, PartialEq)]
pub struct Generated {
    pub path: PathBuf,
    pub messages: Vec<String>,
}

impl AppState {
    /// A resource path of the model: variables expanded, relative to the model file's folder.
    pub(crate) fn model_resource(&self, path: &str) -> Result<PathBuf, String> {
        let p = PathBuf::from(
            self.project_path_vars()
                .expand(path.trim())
                .map_err(|e| e.to_string())?,
        );
        if p.is_absolute() {
            return Ok(p);
        }
        let base = self
            .config_workbench
            .as_ref()
            .and_then(|w| w.model.as_ref())
            .and_then(|m| m.path.as_ref())
            .and_then(|f| f.parent().map(Path::to_path_buf))
            .unwrap_or_default();
        let beside = base.join(&p);
        // ECA-045: a relative macro not beside the model lies in the configurator's macro
        // folder.
        if !beside.exists()
            && let Ok(Some(folder)) = self.config_macro_folder()
            && folder.join(&p).exists()
        {
            return Ok(folder.join(p));
        }
        Ok(beside)
    }

    /// The parameter names a schematic reads, as the model variables give them (ADR-0192).
    pub fn schematic_names(&self) -> cd::Names {
        use seized_core::identifier::Block;
        let s = |k: &str| {
            self.model_var(&format!("config_model.{k}"))
                .trim()
                .to_string()
        };
        cd::Names {
            property_prefix: s("property_prefix"),
            supplementary: s("supplementary_parameter"),
            blocks: vec![
                (
                    Block::FunctionDesignation,
                    s("function_designation_parameter"),
                ),
                (Block::LocationDesignation, s("location_parameter")),
                (Block::InstallationSite, s("installation_site_parameter")),
                (
                    Block::FunctionalAssignment,
                    s("functional_assignment_parameter"),
                ),
                (Block::DocumentType, s("document_kind_parameter")),
                (Block::UserDefined, s("user_structure_parameter")),
            ],
            code: s("code_parameter"),
            id_prefix: s("function_prefix_parameter"),
            counter: s("counter_parameter"),
            orders: vec![
                (Block::FunctionDesignation, s("function_designation_order")),
                (Block::LocationDesignation, s("location_order")),
                (Block::InstallationSite, s("installation_site_order")),
                (
                    Block::FunctionalAssignment,
                    s("functional_assignment_order"),
                ),
                (Block::DocumentType, s("document_kind_order")),
                (Block::UserDefined, s("user_structure_order")),
            ],
        }
    }

    /// The plan of configurator project `project` (ADR-0175).
    pub fn schematic_plan(&self, project: ObjectId) -> Result<Plan, String> {
        let doc = self.config_doc().ok_or("Choose a model file")?;
        doc.get(project)
            .filter(|o| cm::kind(o) == Some(cm::AssemblyKind::Project))
            .ok_or("Choose a configurator project")?;
        let root = cm::mechatronic_root_of(doc, project).ok_or("The project has no root")?;
        let var = |k: &str| self.model_var(k).trim().to_string();
        let rules = cd::Rules {
            sort: match var(SORT_VAR) {
                s if s.is_empty() => cd::SORT_ORDER.to_string(),
                s => s,
            },
            // ECA-038: what a null value generates.
            null: self.model_var("config_model.null_replacement"),
            page_number: var("config_model.page_number_parameter"),
        };
        Ok(cd::plan(doc, root, &rules))
    }

    /// How the model names a macro's variants (ECA-038, ECA-041).
    pub(crate) fn macro_naming(&self) -> Naming {
        let var = |k: &str| self.model_var(k).trim().to_string();
        Naming {
            variant: var("config_model.variant_parameter"),
            representation: var("config_model.representation_parameter"),
            enumeration: Enumeration::of(&var("config_model.variant_enumeration")),
            type_names: Naming::parse_type_names(&var("config_model.representation_types")),
        }
    }

    /// What generating `plan` works from. With "Continue generation on errors" off, a plan
    /// with problems is not generated at all (ECA-027).
    /// Nor is one whose names are too long at that severity, or that asks a macro for a value
    /// set it does not have (ECM-043): all of that is told before anything is changed.
    fn generation(
        &self,
        project: ObjectId,
        plan: Plan,
        only: Option<&[ObjectId]>,
    ) -> Result<Generation, String> {
        let on = |k: &str| self.settings.bool(&format!("user.configurator.{k}"));
        let continue_on_error = on("continue_on_error");
        if !continue_on_error && !plan.messages.is_empty() {
            return Err(plan.messages.join("\n"));
        }
        // ECA-051: names too long for a file are reported at the chosen severity; at Error
        // nothing is generated.
        let level = seized_core::config_maintenance::NameCheck::of(
            &self.model_var(crate::config_workbench_ui::NAME_CHECK_VAR),
        );
        let doc = self.config_doc().ok_or("Choose a model file")?;
        let (errors, warnings): (Vec<_>, Vec<_>) =
            seized_core::config_maintenance::name_check(doc, level)
                .into_iter()
                .filter(|p| seized_core::config_maintenance::within(doc, p.id, project))
                .partition(|p| p.severity == seized_core::config_log::Severity::Error);
        if !errors.is_empty() {
            return Err(errors
                .into_iter()
                .map(|p| p.text)
                .collect::<Vec<_>>()
                .join("\n"));
        }
        let mut messages = plan.messages.clone();
        messages.extend(warnings.into_iter().map(|p| p.text));
        let g = Generation {
            messages,
            plan,
            cdoc: self.config_doc().ok_or("Choose a model file")?.clone(),
            names: self.schematic_names(),
            naming: self.macro_naming(),
            continue_on_error,
            keep_anchors: on("keep_anchor_texts"),
            keep_window_boxes: on("keep_window_macro_boxes"),
            keep_symbol_boxes: on("keep_symbol_macro_boxes"),
            group_macros: on("group_macros"),
            delete_placeholders: on("delete_placeholders"),
        };
        self.check_value_sets(&g, only)?;
        Ok(g)
    }

    /// [`Self::schematic_plan`] for a generation: with the preferences asking for it, what it
    /// is made from is in the log (ECA-032).
    fn explained_plan(&mut self, project: ObjectId) -> Result<Plan, String> {
        if self.explains_structure("schematic")
            && let Some(doc) = self.config_doc()
            && let Some(root) = cm::mechatronic_root_of(doc, project)
        {
            for line in cd::plugs_and_sockets(doc, root) {
                self.log_config(
                    "seized.configurator.StructureGenerator",
                    seized_core::config_log::Severity::Other,
                    &line,
                    None,
                );
            }
        }
        self.schematic_plan(project)
    }

    /// Generate (ADR-0175): configurator project `project`'s schematic as a new project
    /// `name` in `dir`, which becomes the open project.
    pub fn generate_schematic(
        &mut self,
        project: ObjectId,
        dir: &Path,
        name: &str,
    ) -> Result<Generated, String> {
        let plan = self.explained_plan(project)?;
        let g = self.generation(project, plan, None)?;
        self.new_schematic(g, dir, name, None)
    }

    /// Generation `g` as a new project `name` in `dir`, with only the pages of page
    /// components `only` when given.
    fn new_schematic(
        &mut self,
        mut g: Generation,
        dir: &Path,
        name: &str,
        only: Option<&[ObjectId]>,
    ) -> Result<Generated, String> {
        // ECA-037: the schematic may name the project it becomes.
        let named;
        let name = match (name.trim(), g.plan.diagram) {
            ("", Some(d)) => {
                let p = self
                    .model_var("config_model.instance_name_parameter")
                    .trim()
                    .to_string();
                named = cc_value_text(&g.cdoc, &g.plan.structure, d, &p).unwrap_or_default();
                if named.trim().is_empty() {
                    return Err("Name the generated project".into());
                }
                named.as_str()
            }
            (n, _) => n,
        };
        match &g.plan.template {
            Some(t) => {
                let t = self.template_file(&g.plan, t)?;
                self.create_project_from_basic(dir, name, &t, &Default::default())?;
            }
            None => self.create_project(dir, name)?,
        }
        self.note_template(&g.plan)?;
        if let Some(d) = g.plan.diagram {
            let messages = self.apply_schematic_project(&g, d)?;
            g.messages.extend(messages);
        }
        self.generate_pages(&mut g, only)?;
        g.messages
            .extend(self.run_schematic_script(&g.cdoc, &g.plan));
        let path = self
            .project
            .as_ref()
            .ok_or("no project is open")?
            .path
            .clone();
        Ok(Generated {
            path,
            messages: g.messages,
        })
    }

    /// Where configurator project `project`'s schematic is generated (ECM-048, ECM-018): the
    /// folder `<model folder>/output/<project>/Schematic` and the name the schematic gives
    /// (its instance-name parameter), else the project's.
    pub fn schematic_target(&self, project: ObjectId) -> Result<(PathBuf, String), String> {
        let doc = self.config_doc().ok_or("Choose a model file")?;
        let pname = doc
            .get(project)
            .map(cm::name)
            .unwrap_or_default()
            .to_string();
        let plan = self.schematic_plan(project)?;
        let p = self
            .model_var("config_model.instance_name_parameter")
            .trim()
            .to_string();
        let name = plan
            .diagram
            .and_then(|d| cc_value_text(doc, &plan.structure, d, &p))
            .filter(|n| !n.trim().is_empty())
            .unwrap_or(pname.clone());
        Ok((
            self.config_base_dir()
                .join("output")
                .join(&pname)
                .join("Schematic"),
            name,
        ))
    }

    /// The generated schematic's file, if it exists.
    pub fn schematic_file(&self, project: ObjectId) -> Result<Option<PathBuf>, String> {
        let (dir, name) = self.schematic_target(project)?;
        let f = dir.join(format!(
            "{name}.{}",
            seized_store::project_file::PROJECT_EXT
        ));
        Ok(f.exists().then_some(f))
    }

    /// Generate structure (ECU-053, ECM-018): configurator project `project`'s schematic
    /// discipline structure, shown below the project catalog.
    pub fn generate_schematic_structure(&mut self, project: ObjectId) -> Result<(), String> {
        self.log_config_action("Generate structure: schematic");
        let plan = self.explained_plan(project)?;
        let doc = self.config_doc().ok_or("Choose a model file")?;
        let shown = crate::config_structure_ui::Shown {
            project: doc.get(project).map(cm::name).unwrap_or_default().into(),
            title: self.i18n.tr("Schematic").to_string(),
            rows: crate::config_structure_ui::Shown::rows_of(&plan.structure),
            messages: plan.messages.clone(),
            ..Default::default()
        };
        for m in &plan.messages {
            self.log_config(
                LOG_COMPONENT,
                seized_core::config_log::Severity::Warning,
                m,
                None,
            );
        }
        self.workbench()?.structures.show(shown);
        Ok(())
    }

    /// Open (ECU-059): configurator project `project`'s generated schematic.
    pub fn open_schematic(&mut self, project: ObjectId) -> Result<(), String> {
        let file = self
            .schematic_file(project)?
            .ok_or("The schematic is not generated yet")?;
        if self.project.as_ref().is_none_or(|p| p.path != file) {
            self.open_project(&file, seized_store::project_file::OpenMode::Default)?;
        }
        Ok(())
    }

    /// The page components of `components` (pages, or fragments by their page) in `plan`
    /// (ECU-051, ECU-061).
    fn pages_of(plan: &Plan, components: &[ObjectId]) -> Vec<ObjectId> {
        let mut out = Vec::new();
        for c in components {
            let page = std::iter::successors(Some(*c), |x| plan.structure.parent(*x))
                .find(|x| plan.pages.iter().any(|p| p.placed.component == *x));
            if let Some(p) = page
                && !out.contains(&p)
            {
                out.push(p);
            }
        }
        out
    }

    /// Generate project (ECU-051, ECU-061, ECA-027): configurator project `project`'s
    /// schematic into its target, all pages or those of `components`. With the reuse
    /// preference an existing schematic is kept: the pages generated for these components are
    /// deleted and generated again, the others stay; without it the schematic is created
    /// afresh. The schematic is the open project afterwards.
    pub fn generate_schematic_project(
        &mut self,
        project: ObjectId,
        components: Option<&[ObjectId]>,
        reuse: Reuse,
    ) -> Result<Generated, String> {
        let (dir, name) = self.schematic_target(project)?;
        let plan = self.explained_plan(project)?;
        let only = components.map(|c| Self::pages_of(&plan, c));
        if let Some(o) = &only
            && o.is_empty()
        {
            return Err("None of the components is a page or a fragment of the schematic".into());
        }
        let mut g = self.generation(project, plan, only.as_deref())?;
        let existing = self.schematic_file(project)?;
        let mut reuse = match reuse {
            Reuse::Preference => self.settings.bool("user.configurator.reuse_project"),
            Reuse::Keep => true,
            Reuse::Fresh => false,
        };
        // ECA-027: a schematic made from another state of its template is not reused.
        if let (Some(file), true) = (&existing, reuse)
            && !self.template_unchanged(file, &g.plan)?
        {
            if only.is_some() {
                return Err(
                    "The template changed since the schematic was generated: generate all of it"
                        .into(),
                );
            }
            reuse = false;
        }
        if let (Some(file), true) = (&existing, reuse) {
            if self.project.as_ref().is_none_or(|p| p.path != *file) {
                self.open_project(file, seized_store::project_file::OpenMode::Default)?;
            }
            let labels: Option<Vec<String>> = match &only {
                Some(o) => {
                    let cdoc = self.config_doc().ok_or("Choose a model file")?;
                    Some(o.iter().map(|c| cm::absolute_name(cdoc, *c)).collect())
                }
                None => None,
            };
            let stale: Vec<ObjectId> = {
                let doc = self.project_doc()?;
                doc.of_class(class::PAGE)
                    .filter(|p| {
                        let mark = p.text(CONFIG_PAGE_KEY);
                        !mark.is_empty()
                            && labels.as_ref().is_none_or(|l| l.iter().any(|x| x == mark))
                    })
                    .map(|p| p.id)
                    .collect()
            };
            if !stale.is_empty() {
                self.delete_pages(&stale)?;
            }
            self.generate_pages(&mut g, only.as_deref())?;
            // ADR-0186: the layout spaces after the pages, exported with their contents.
            self.generate_layout_spaces(project)?;
            self.export_layout_spaces(project)?;
            g.messages
                .extend(self.run_schematic_script(&g.cdoc, &g.plan));
            return Ok(Generated {
                path: file.clone(),
                messages: g.messages,
            });
        }
        if let Some(file) = existing {
            // Without reuse the schematic is made afresh.
            self.close_path(&file);
            seized_store::project_file::delete(&file, self.env.as_ref())
                .map_err(|e| e.to_string())?;
        }
        std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let done = self.new_schematic(g, &dir, &name, only.as_deref())?;
        // ADR-0186: the layout spaces after the pages.
        self.generate_layout_spaces(project)?;
        self.export_layout_spaces(project)?;
        Ok(done)
    }

    /// The file of `plan`'s template `t`: an internal one from the resource cache (ECM-010).
    fn template_file(&self, plan: &Plan, t: &str) -> Result<PathBuf, String> {
        match plan.diagram {
            Some(d) => self.resource_file(d, t),
            None => self.model_resource(t),
        }
    }

    /// What identifies the state of `plan`'s template: a digest of its file; empty without one.
    fn template_state(&self, plan: &Plan) -> Result<String, String> {
        use sha2::Digest;
        let Some(t) = &plan.template else {
            return Ok(String::new());
        };
        let file = self.template_file(plan, t)?;
        let bytes = std::fs::read(&file).map_err(|e| format!("{}: {e}", file.display()))?;
        Ok(seized_core::base64::encode(&sha2::Sha256::digest(bytes)))
    }

    /// Records in the open project which state of its template it was made from.
    fn note_template(&mut self, plan: &Plan) -> Result<(), String> {
        let state = self.template_state(plan)?;
        let root = self.project.as_ref().ok_or("no project is open")?.root;
        self.harness_project_commit(
            "Generate",
            vec![Change::set(root, TEMPLATE_KEY, Value::Text(state))],
        )
    }

    /// Whether generated project `file` was made from `plan`'s template as it is now; it
    /// becomes the open project. One generated before this was recorded counts as unchanged.
    fn template_unchanged(&mut self, file: &Path, plan: &Plan) -> Result<bool, String> {
        if self.project.as_ref().is_none_or(|p| p.path != file) {
            self.open_project(file, seized_store::project_file::OpenMode::Default)?;
        }
        let p = self.project.as_ref().ok_or("no project is open")?;
        let made_from = p.session.doc.get(p.root).and_then(|o| {
            o.get(TEMPLATE_KEY)
                .and_then(|v| v.as_text())
                .map(String::from)
        });
        let now = self.template_state(plan)?;
        Ok(made_from.is_none_or(|m| m == now))
    }

    /// ECA-040: the schematic's script run after generation, its arguments matched by name;
    /// the messages of what went wrong.
    fn run_schematic_script(
        &mut self,
        cdoc: &seized_core::object::Document,
        plan: &Plan,
    ) -> Vec<String> {
        let Some(d) = plan.diagram else {
            return Vec::new();
        };
        let key = |k: &str| self.model_var(k).trim().to_string();
        let (pp, ap) = (
            key("config_model.script_parameter"),
            key("config_model.script_arguments_parameter"),
        );
        let Some(path) =
            cc_value_text(cdoc, &plan.structure, d, &pp).filter(|p| !p.trim().is_empty())
        else {
            return Vec::new();
        };
        let args: Vec<(String, String)> =
            if ap.is_empty() || !seized_core::config_component::has_parameter(cdoc, d, &ap) {
                Vec::new()
            } else {
                match seized_core::config_formula::Context::new(cdoc)
                    .in_structure(&plan.structure)
                    .parameter(d, &ap)
                {
                    Ok(seized_core::config_component::Datum::Map(_, m)) => m
                        .iter()
                        .map(|(k, v)| (cd::text_of(cdoc, k), cd::text_of(cdoc, v)))
                        .collect(),
                    Ok(seized_core::config_component::Datum::List(l)) => l
                        .iter()
                        .filter_map(|x| match x {
                            seized_core::config_component::Datum::Pair(k, v) => {
                                Some((cd::text_of(cdoc, k), cd::text_of(cdoc, v)))
                            }
                            _ => None,
                        })
                        .collect(),
                    Ok(seized_core::config_component::Datum::Null) => Vec::new(),
                    Ok(other) => {
                        return vec![format!(
                            "{ap}: the arguments are a map or a list of pairs, not {}",
                            cd::text_of(cdoc, &other)
                        )];
                    }
                    Err(e) => return vec![format!("{ap}: {e}")],
                }
            };
        match self.run_hook_script(Path::new(path.trim()), &args) {
            Ok(_) => Vec::new(),
            Err(e) => vec![e],
        }
    }

    pub(crate) fn page_order(&self) -> Vec<ObjectId> {
        self.page_index()
            .map(|i| i.order().to_vec())
            .unwrap_or_default()
    }

    pub(crate) fn function_ids(&self) -> HashSet<ObjectId> {
        self.session()
            .map(|s| {
                s.doc
                    .of_class(seized_core::function::CLASS)
                    .map(|o| o.id)
                    .collect()
            })
            .unwrap_or_default()
    }

    /// ADR-0192: schematic component `diagram`'s identifier orders merged into the project's
    /// (ECM-049), then its project properties set; the messages of what could not be used.
    fn apply_schematic_project(
        &mut self,
        g: &Generation,
        diagram: ObjectId,
    ) -> Result<Vec<String>, String> {
        use seized_core::command::apply_raw;
        use seized_core::identifier_db as idb;
        let (orders, mut messages) = cd::order_lists(&g.cdoc, &g.plan.structure, diagram, &g.names);
        let (props, more) = cd::properties(&g.cdoc, &g.plan.structure, diagram, &g.names);
        messages.extend(more);
        let lang = self.source_lang();
        let project = self.project.as_ref().ok_or("no project is open")?.root;
        let cs = {
            let mut work = self.project_doc()?.clone();
            let mut cs = Vec::new();
            for (block, items) in &orders {
                let existing: Vec<String> = idb::identifiers(&work, *block)
                    .iter()
                    .map(|i| i.identifier().to_string())
                    .collect();
                let asked: Vec<String> = items.iter().map(|(i, _)| i.clone()).collect();
                let values: Vec<(seized_core::identifier::Block, &str)> =
                    asked.iter().map(|i| (*block, i.as_str())).collect();
                let reg = idb::register(&work, project, &values, idb::Placement::End);
                apply_raw(&mut work, reg.clone());
                cs.extend(reg);
                let moved = idb::reorder(&work, *block, &idb::merged_order(&existing, &asked));
                apply_raw(&mut work, moved.clone());
                cs.extend(moved);
                for (ident, description) in items.iter().filter(|(_, d)| !d.is_empty()) {
                    if let Some(o) = idb::identifiers(&work, *block)
                        .into_iter()
                        .find(|r| r.identifier() == ident)
                    {
                        cs.push(Change::set(
                            o.id(),
                            idb::DESCRIPTION_KEY,
                            Value::MlText(localized(description, &lang)),
                        ));
                    }
                }
            }
            cs
        };
        if !cs.is_empty() {
            self.harness_project_commit("Generate", cs)?;
        }
        messages.extend(self.set_generated_properties(project, &props)?);
        Ok(messages)
    }

    pub(crate) fn placeholder_ids(&self) -> HashSet<ObjectId> {
        self.session()
            .map(|s| {
                s.doc
                    .of_class(seized_core::placeholder::CLASS)
                    .map(|o| o.id)
                    .collect()
            })
            .unwrap_or_default()
    }
}

/// Whether a generation keeps an existing schematic (ECA-027, ECU-057, ECU-058).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reuse {
    /// As the preferences say.
    Preference,
    /// Keep it, replacing only the pages generated for the components (ECU-058).
    Keep,
    /// Make it afresh (ECU-057: only the component's pages).
    Fresh,
}

/// The page property naming the configurator component a generated page comes from
/// (ECM-048): later runs replace only such pages.
pub const CONFIG_PAGE_KEY: &str = "configurator_component";
/// The project property telling the state of the template a schematic was generated from
/// (ECA-027).
const TEMPLATE_KEY: &str = "configurator_template";

/// Description `d` as multilingual text (ECA-046): `de_DE@Text;en_US@Text;` by language, else
/// the whole text in language `lang`.
pub(crate) fn localized(d: &str, lang: &seized_core::value::Lang) -> seized_core::value::MlText {
    let mut m = seized_core::value::MlText::new();
    let parts: Vec<(&str, &str)> = d
        .split(';')
        .filter_map(|p| p.split_once('@'))
        .filter(|(l, _)| !l.trim().is_empty() && !l.contains(' '))
        .collect();
    if parts.is_empty() {
        m.set(lang.clone(), d);
    } else {
        for (l, text) in parts {
            m.set(seized_core::value::Lang::new(l.trim()), text);
        }
    }
    m
}

/// Component `id`'s parameter `name` as text, in the discipline structure (ECA-037).
fn cc_value_text(
    doc: &seized_core::object::Document,
    s: &cd::Structure,
    id: ObjectId,
    name: &str,
) -> Option<String> {
    if name.is_empty() || !seized_core::config_component::has_parameter(doc, id, name) {
        return None;
    }
    seized_core::config_formula::Context::new(doc)
        .in_structure(s)
        .parameter(id, name)
        .ok()
        .map(|d| cd::text_of(doc, &d))
}

/// Registers Generate schematic (ECC-001): a configurator project's schematic as a new
/// project.
pub fn register(r: &mut seized_core::action::ActionRegistry<AppState>) {
    use seized_core::action::{ActionDef, ActionError, Param};
    register_commands(r);
    const PARAMS: &[Param] = &[
        Param::required("Project", "The configurator project, by name"),
        Param::required("Folder", "The folder of the new project"),
        Param::required("Name", "The new project's name"),
    ];
    r.register(
        ActionDef::new(
            "config.generate",
            "Generate schematic",
            "Generate the schematic of a configurator project as a new project",
        )
        .params(PARAMS),
        |s: &mut AppState, ctx| {
            let name = ctx.get("Project").unwrap_or_default().to_string();
            let doc = s
                .config_doc()
                .ok_or_else(|| ActionError::Failed("Open the configurator first".into()))?;
            let project = cm::assemblies(doc, cm::AssemblyKind::Project)
                .into_iter()
                .find(|p| cm::name(p) == name)
                .map(|p| p.id)
                .ok_or_else(|| ActionError::Failed(format!("There is no project {name}")))?;
            let dir = PathBuf::from(ctx.get("Folder").unwrap_or_default());
            let target = ctx.get("Name").unwrap_or_default().to_string();
            let g = s
                .generate_schematic(project, &dir, &target)
                .map_err(ActionError::Failed)?;
            s.status = format!("Generated {}", g.path.display());
            for m in g.messages {
                s.report_error(m);
            }
            Ok(())
        },
    );
}

/// The configurator project a command names: a project by name, or the project of a
/// component by absolute name.
fn project_named(s: &AppState, name: &str) -> Result<ObjectId, String> {
    let doc = s.config_doc().ok_or("Open the configurator first")?;
    let name = name.trim();
    if let Some(p) = cm::assemblies(doc, cm::AssemblyKind::Project)
        .into_iter()
        .find(|p| cm::name(p) == name)
    {
        return Ok(p.id);
    }
    seized_core::config_action::named(doc, name)
        .and_then(|o| cm::assembly_of(doc, o.id))
        .filter(|a| cm::kind(a) == Some(cm::AssemblyKind::Project))
        .map(|a| a.id)
        .ok_or_else(|| format!("There is no project or component {name}"))
}

/// The components a command names, comma-separated absolute names, and their project.
fn components_named(s: &AppState, names: &str) -> Result<(ObjectId, Vec<ObjectId>), String> {
    let doc = s.config_doc().ok_or("Open the configurator first")?;
    let mut ids = Vec::new();
    for n in names.split(',').map(str::trim).filter(|n| !n.is_empty()) {
        ids.push(
            seized_core::config_action::named(doc, n)
                .map(|o| o.id)
                .ok_or_else(|| format!("There is no component {n}"))?,
        );
    }
    let first = ids.first().ok_or("Name the components")?;
    let p = cm::assembly_of(doc, *first)
        .map(|a| a.id)
        .ok_or("The components lie in no project")?;
    Ok((p, ids))
}

/// The schematic generation commands (ECM-048, ECU-050, ECU-051, ECU-053, ECU-057 to
/// ECU-061), each on a project (by name, or a component's) or on components.
fn register_commands(r: &mut seized_core::action::ActionRegistry<AppState>) {
    use seized_core::action::{ActionDef, ActionError, Channels, Param};
    let off_ribbon = Channels::new(true, true, false);
    const PROJECT: &[Param] = &[Param::required(
        "Project",
        "The configurator project, or one of its components, by name",
    )];
    const COMPONENT: &[Param] = &[Param::required(
        "Component",
        "The page or fragment component, by absolute name",
    )];
    const COMPONENTS: &[Param] = &[Param::required(
        "Components",
        "Page and fragment components, by absolute name, comma-separated",
    )];
    type Run = fn(&mut AppState, &str) -> Result<(), String>;
    let commands: [(&str, &str, &str, &[Param], Run); 8] = [
        (
            "config.generate_structure",
            "Generate schematic structure",
            "Arrange a project's schematic, pages and fragments (ECU-053)",
            PROJECT,
            |s, a| {
                let p = project_named(s, a)?;
                s.generate_schematic_structure(p)
            },
        ),
        (
            "config.generate_project",
            "Generate electrical project",
            "Generate a project's schematic into its output folder (ECU-051)",
            PROJECT,
            |s, a| {
                let p = project_named(s, a)?;
                s.generate_schematic_project(p, None, Reuse::Preference)
                    .map(drop)
            },
        ),
        (
            "config.generate_code",
            "Generate schematic code",
            "Generate the pages of a page or fragment component (ECU-050)",
            COMPONENT,
            |s, a| {
                let (p, c) = components_named(s, a)?;
                s.generate_schematic_project(p, Some(&c), Reuse::Preference)
                    .map(drop)
            },
        ),
        (
            "config.generate_pages",
            "Generate schematic pages",
            "Generate only the listed pages and fragments' pages (ECU-051)",
            COMPONENTS,
            |s, a| {
                let (p, c) = components_named(s, a)?;
                s.generate_schematic_project(p, Some(&c), Reuse::Preference)
                    .map(drop)
            },
        ),
        (
            "config.update_pages",
            "Update schematic pages",
            "Generate the listed pages again, leaving the others (ECU-061, ECM-048)",
            COMPONENTS,
            |s, a| {
                let (p, c) = components_named(s, a)?;
                if s.schematic_file(p)?.is_none() {
                    return Err("The schematic is not generated yet".into());
                }
                s.generate_schematic_project(p, Some(&c), Reuse::Preference)
                    .map(drop)
            },
        ),
        (
            "config.generate_and_open",
            "Generate and open component",
            "A schematic of only a component's page, opened (ECU-057)",
            COMPONENT,
            |s, a| {
                let (p, c) = components_named(s, a)?;
                s.generate_schematic_project(p, Some(&c), Reuse::Fresh)
                    .map(drop)
            },
        ),
        (
            "config.generate_and_open_pages",
            "Generate and open pages",
            "The listed pages generated into the schematic, replacing them, opened (ECU-058)",
            COMPONENTS,
            |s, a| {
                let (p, c) = components_named(s, a)?;
                s.generate_schematic_project(p, Some(&c), Reuse::Keep)
                    .map(drop)
            },
        ),
        (
            "config.open_schematic",
            "Open electrical project",
            "Open a project's generated schematic (ECU-059, ECU-060)",
            PROJECT,
            |s, a| {
                let p = project_named(s, a)?;
                s.open_schematic(p)
            },
        ),
    ];
    for (id, label, help, params, run) in commands {
        let key = params[0].name;
        r.register(
            ActionDef::new(id, label, help)
                .params(params)
                .channels(off_ribbon),
            move |s: &mut AppState, ctx| {
                run(s, ctx.get(key).unwrap_or_default()).map_err(ActionError::Failed)
            },
        );
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use crate::config_page_gen::point_of;
    use crate::config_workbench_ui::CONNECTION_SETTING;
    use seized_core::config_component as cc;
    use seized_core::config_model::AssemblyKind;
    use seized_core::placeholder as ph;
    use seized_core::text;
    use seized_core::value::Value;
    use seized_geom::pt;

    /// A page macro (a socket S1 text, its description from variable Title) and a fragment
    /// window macro (a plug EP text and a text from variable Label), authored in a scratch
    /// project.
    pub(crate) fn macros(s: &mut AppState, dir: &Path) -> (PathBuf, PathBuf) {
        s.create_project(dir, "Authoring").unwrap();
        let page = |s: &mut AppState| {
            let st = s.structure_of(None);
            let n = s.suggest_page_name(&st);
            s.create_page_in(&n, seized_core::PageType::SchematicMultiLine, "", &st)
                .unwrap()
        };
        let commit = |s: &mut AppState, cs: Vec<Change>| {
            s.project.as_mut().unwrap().session.commit("t", cs).unwrap();
        };
        let p1 = page(s);
        let (_, c1) = text::new_text(
            p1,
            pt(100.0, 200.0),
            [(text::CONTENT_KEY, Value::Text(cd::socket_token("S1")))],
        );
        let mut data = ph::Data::default();
        data.bind(p1, "page_description", 0, "<Title>").unwrap();
        let (_, c2) = ph::new(p1, pt(10.0, 10.0), "PageVars", &data);
        commit(s, vec![c1, c2]);
        let pm = dir.join("Motors.sschpm");
        s.write_page_macro(
            &[p1],
            &pm,
            "Motors",
            seized_core::macros::Variant::new('A'),
            false,
        )
        .unwrap();
        let p2 = page(s);
        let (plug, c1) = text::new_text(
            p2,
            pt(50.0, 50.0),
            [(text::CONTENT_KEY, Value::Text(cd::plug_token("EP")))],
        );
        let (label, c2) = text::new_text(
            p2,
            pt(50.0, 30.0),
            [(text::CONTENT_KEY, Value::Text("label".into()))],
        );
        commit(s, vec![c1, c2]);
        let mut data = ph::Data::default();
        data.bind(label, text::CONTENT_KEY, 0, "<Label>").unwrap();
        let (holder, c3) = ph::new(p2, pt(80.0, 30.0), "Vars", &data);
        commit(s, vec![c3]);
        s.element_selection.page = Some(p2);
        s.element_selection.ids = [plug, label, holder].into_iter().collect();
        s.ask_save_macro().unwrap();
        let Some(crate::state::Dialog::SaveMacro(mut m)) = s.dialog.take() else {
            panic!("the save dialog opens")
        };
        m.name = "Starter".into();
        m.dir = dir.join("macros").display().to_string();
        s.save_macro(&m, false).unwrap();
        (pm, dir.join("macros").join("Starter.sschwm"))
    }

    /// A configurator model with library L (a Machine with a page macro and two starter
    /// fragments, F1 labelled M1 and F2 labelled M2) and project Line holding one Machine:
    /// what generates a page with two fragments. Answers Line and the Machine.
    pub(crate) fn machine_line(s: &mut AppState, dir: &Path) -> (ObjectId, ObjectId) {
        let (page_macro, window_macro) = macros(s, dir);
        s.settings
            .set(CONNECTION_SETTING, Value::Text(String::new()))
            .unwrap();
        s.open_configurator().unwrap();
        s.switch_model(&dir.join("m.sscm"), false).unwrap();
        let l = s
            .new_config_assembly(
                AssemblyKind::Library,
                "L",
                &["Base".into(), "Schematic".into()],
            )
            .unwrap();
        let machine = s.new_config_class(l, "Machine", cc::MECHATRONIC).unwrap();
        let page = s.new_config_class(l, "MotorPage", cd::PAGE).unwrap();
        let frag = s.new_config_class(l, "Starter", cd::FRAGMENT).unwrap();
        let model = |s: &AppState| s.config_doc().unwrap().clone();
        let mut cs = cc::set_levels(machine, &[], true);
        cs.push(cd::set_resource(page, &page_macro.display().to_string()));
        cs.push(cd::set_resource(frag, &window_macro.display().to_string()));
        let m = model(s);
        for (c, n, ty, f) in [
            (machine, "Title", "String", "Motors"),
            (page, "S1", "Socket", "P"),
            (page, "Title", "String", "=mc.$Title"),
            (frag, "EP", "Plug", "P"),
            (frag, "Label", "String", ""),
            (frag, cd::SORT_ORDER, "Integer", "0"),
        ] {
            cs.push(cc::add_parameter(&m, c, n, ty, "", f).unwrap().1);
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
        for (n, of) in [
            ("Page", "L.MotorPage"),
            ("F1", "L.Starter"),
            ("F2", "L.Starter"),
        ] {
            let (_, c) = cc::add_installed(&model(s), machine, n, of).unwrap();
            s.config_workbench
                .as_mut()
                .unwrap()
                .model
                .as_mut()
                .unwrap()
                .session
                .commit("install", vec![c])
                .unwrap();
        }
        let p = s
            .new_config_assembly(AssemblyKind::Project, "Line", &["L".into()])
            .unwrap();
        let root = cm::mechatronic_root_of(&model(s), p).unwrap();
        let mach = s.drop_config_class(root, "L.Machine").unwrap();
        let kid = |s: &AppState, n: &str| {
            s.config_doc()
                .unwrap()
                .children(mach)
                .find(|o| cm::name(o) == n)
                .unwrap()
                .id
        };
        for (n, label, order) in [("F1", "M1", 2), ("F2", "M2", 1)] {
            let id = kid(s, n);
            s.set_config_value(id, "Label", label).unwrap();
            s.set_config_value(id, cd::SORT_ORDER, &order.to_string())
                .unwrap();
        }
        (p, mach)
    }

    #[test]
    fn a_configured_machine_generates_a_page_with_two_placed_fragments() {
        // ECC-001 AC, ECC-011 AC, ECC-013 AC, ECM-044 AC, ECC-010 AC.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let (p, mach) = machine_line(&mut s, tmp.path());
        let out = tmp.path().join("out");
        std::fs::create_dir_all(&out).unwrap();
        let g = s.generate_schematic(p, &out, "Gen1").unwrap();
        assert!(g.messages.is_empty(), "{:?}", g.messages);
        let lang = seized_core::value::Lang::new("en");
        let generated = |s: &AppState| {
            let doc = s.project_doc().unwrap();
            let page = doc
                .of_class(class::PAGE)
                .find(|pg| {
                    seized_core::page::PageRef(pg)
                        .description(&lang, &lang)
                        .starts_with("Motors")
                })
                .map(|pg| pg.id)
                .expect("the page macro's page, its description from the parameter");
            let texts: Vec<(String, f64)> = doc
                .children(page)
                .filter(|o| o.class == class::TEXT)
                .map(|o| (text::content_of(o, &lang), point_of(o).unwrap().x))
                .collect();
            texts
        };
        let texts = generated(&s);
        // ECM-044: no anchor is left; the fragments sit side by side, M2 (order 1) first.
        assert!(!texts.iter().any(|(t, _)| t.starts_with("#<")), "{texts:?}");
        let x = |t: &str| texts.iter().find(|(c, _)| c == t).map(|(_, x)| *x).unwrap();
        assert!(x("M2") < x("M1"), "{texts:?}");
        // ECC-010: a top-level parameter changed, the schematic generated again into a new
        // project; the first is left as it was.
        s.set_config_value(mach, "Title", "Pumps").unwrap();
        s.generate_schematic(p, &out, "Gen2").unwrap();
        let doc = s.project_doc().unwrap();
        assert!(doc.of_class(class::PAGE).any(|pg| {
            seized_core::page::PageRef(pg)
                .description(&lang, &lang)
                .starts_with("Pumps")
        }));
        assert!(g.path.exists());
        assert!(
            s.generate_schematic(p, &out, "Gen2").is_err(),
            "the target exists"
        );
        // ECA-051: a generated name too long for a file stops generation at Error and is
        // reported at Warning.
        s.rename_config_object(mach, &format!("M{}", "x".repeat(259)))
            .unwrap();
        let check = crate::config_workbench_ui::NAME_CHECK_VAR;
        s.set_model_variable(check, "Error").unwrap();
        let e = s.generate_schematic(p, &out, "Gen3").unwrap_err();
        assert!(e.contains("characters"), "{e}");
        s.set_model_variable(check, "Warning").unwrap();
        // Nothing was created by the refused run: the same target generates now.
        let g = s.generate_schematic(p, &out, "Gen3").unwrap();
        assert!(
            g.messages.iter().any(|m| m.contains("characters")),
            "{:?}",
            g.messages
        );
    }

    #[test]
    fn the_schematic_sets_properties_identifier_order_and_reads_through_droot() {
        // ECM-041 AC: {1:'110 VAC', 2:'230 VAC'} fills supplementary fields 1 and 2;
        // ECA-046 AC: List{'3','1'} orders '3' before '1'; ECM-047 AC: a constant of the
        // schematic is read by the page through droot; ECA-037: the schematic names the
        // generated project; ECM-039 AC: the editor refuses a page without resource.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let (page_macro, window_macro) = macros(&mut s, tmp.path());
        let basic = tmp.path().join("template.sschb");
        s.save_basic_project(&basic).unwrap();
        s.settings
            .set(CONNECTION_SETTING, Value::Text(String::new()))
            .unwrap();
        s.open_configurator().unwrap();
        s.switch_model(&tmp.path().join("m.sscm"), false).unwrap();
        let l = s
            .new_config_assembly(
                AssemblyKind::Library,
                "L",
                &["Base".into(), "Schematic".into()],
            )
            .unwrap();
        let machine = s.new_config_class(l, "Machine", cc::MECHATRONIC).unwrap();
        let diagram = s.new_config_class(l, "Wiring", cd::DIAGRAM).unwrap();
        let page = s.new_config_class(l, "MotorPage", cd::PAGE).unwrap();
        let frag = s.new_config_class(l, "Starter", cd::FRAGMENT).unwrap();
        let m = s.config_doc().unwrap().clone();
        let mut cs = cc::set_levels(machine, &[], true);
        cs.push(cd::set_resource(diagram, &basic.display().to_string()));
        cs.push(cd::set_resource(page, &page_macro.display().to_string()));
        cs.push(cd::set_resource(frag, &window_macro.display().to_string()));
        for (c, n, ty, f) in [
            (diagram, "Plant", "String", "Line 7"),
            (
                diagram,
                "InstanceName",
                "String",
                "=$Plant.replaceAll(' ', '_')",
            ),
            (
                diagram,
                "SupplementaryFields",
                "Map",
                "=Map{Pair{1, '110 VAC'}, Pair{2, '230 VAC'}}",
            ),
            (
                diagram,
                "FunctionDesignationOrder",
                "List",
                "=List{'3', '1'}",
            ),
            (page, "S1", "Socket", "P"),
            (page, "Title", "String", "=droot.$Plant"),
            (frag, "EP", "Plug", "P"),
            (frag, "Label", "String", "x"),
        ] {
            cs.push(cc::add_parameter(&m, c, n, ty, "", f).unwrap().1);
        }
        s.config_commit("setup", cs).unwrap();
        for (n, of) in [
            ("D", "L.Wiring"),
            ("Page", "L.MotorPage"),
            ("F1", "L.Starter"),
        ] {
            let (_, c) = cc::add_installed(s.config_doc().unwrap(), machine, n, of).unwrap();
            s.config_commit("install", vec![c]).unwrap();
        }
        let p = s
            .new_config_assembly(AssemblyKind::Project, "Line", &["L".into()])
            .unwrap();
        let root = cm::mechatronic_root_of(s.config_doc().unwrap(), p).unwrap();
        s.drop_config_class(root, "L.Machine").unwrap();
        let out = tmp.path().join("out");
        std::fs::create_dir_all(&out).unwrap();
        let g = s.generate_schematic(p, &out, "").unwrap();
        assert!(g.messages.is_empty(), "{:?}", g.messages);
        assert!(
            g.path.display().to_string().contains("Line_7"),
            "{}",
            g.path.display()
        );
        let doc = s.project_doc().unwrap();
        let project = doc.of_class(class::PROJECT).next().unwrap();
        let field = |k: u16| match project.props.get("supplementary_field", k) {
            Some(Value::MlText(t)) => {
                let en = seized_core::value::Lang::new("en");
                t.get(&en, &en).unwrap_or_default().to_string()
            }
            other => format!("{other:?}"),
        };
        assert_eq!(
            (field(1), field(2)),
            ("110 VAC".to_string(), "230 VAC".to_string())
        );
        let order: Vec<String> = seized_core::identifier_db::identifiers(
            doc,
            seized_core::identifier::Block::FunctionDesignation,
        )
        .iter()
        .map(|r| {
            r.0.text(seized_core::identifier_db::IDENTIFIER_KEY)
                .to_string()
        })
        .collect();
        assert_eq!(order, ["3", "1"]);
        let lang = seized_core::value::Lang::new("en");
        assert!(doc.of_class(class::PAGE).any(|pg| {
            seized_core::page::PageRef(pg)
                .description(&lang, &lang)
                .starts_with("Line 7")
        }));
        // ECM-039: a page class without resource and not abstract is not saved.
        let bare = s.new_config_class(l, "Bare", cd::PAGE).unwrap();
        s.open_config_editor(bare).unwrap();
        s.config_draft(bare).unwrap().comment = "changed".into();
        let e = s.save_config_editor(bare).unwrap_err();
        assert!(e.contains("resource"), "{e}");
        s.config_draft(bare).unwrap().is_abstract = true;
        s.save_config_editor(bare).unwrap();
    }

    /// A window macro with two variants: A a plug, a text bound to `<hidden_Order>` and one
    /// bound to `<Shown>`; B a plug and the text `B-<Kind>`.
    fn two_variants(s: &mut AppState, dir: &Path) -> PathBuf {
        s.create_project(&dir.join("variants"), "Variants").unwrap();
        let save = |s: &mut AppState, letter: char, texts: &[(&str, Option<&str>)]| {
            let st = s.structure_of(None);
            let n = s.suggest_page_name(&st);
            let page = s
                .create_page_in(&n, seized_core::PageType::SchematicMultiLine, "", &st)
                .unwrap();
            let (plug, c) = text::new_text(
                page,
                pt(50.0, 50.0),
                [(text::CONTENT_KEY, Value::Text(cd::plug_token("EP")))],
            );
            s.project
                .as_mut()
                .unwrap()
                .session
                .commit("t", vec![c])
                .unwrap();
            let mut ids = vec![plug];
            let mut data = ph::Data::default();
            for (k, (content, var)) in texts.iter().enumerate() {
                let (id, c) = text::new_text(
                    page,
                    pt(60.0, 30.0 + 10.0 * k as f64),
                    [(text::CONTENT_KEY, Value::Text((*content).into()))],
                );
                s.project
                    .as_mut()
                    .unwrap()
                    .session
                    .commit("t", vec![c])
                    .unwrap();
                if let Some(v) = var {
                    data.bind(id, text::CONTENT_KEY, 0, &format!("<{v}>"))
                        .unwrap();
                }
                ids.push(id);
            }
            if !data.assignments.is_empty() {
                let (holder, c) = ph::new(page, pt(90.0, 30.0), "Vars", &data);
                s.project
                    .as_mut()
                    .unwrap()
                    .session
                    .commit("t", vec![c])
                    .unwrap();
                ids.push(holder);
            }
            s.element_selection.page = Some(page);
            s.element_selection.ids = ids.into_iter().collect();
            s.ask_save_macro().unwrap();
            let Some(crate::state::Dialog::SaveMacro(mut m)) = s.dialog.take() else {
                panic!("the save dialog opens")
            };
            m.name = "Relay".into();
            m.dir = dir.join("macros").display().to_string();
            m.letter = letter;
            s.save_macro(&m, true).unwrap();
        };
        save(
            s,
            'A',
            &[("order", Some("hidden_Order")), ("shown", Some("Shown"))],
        );
        save(s, 'B', &[("B-<String:Kind=x//What it is>", None)]);
        dir.join("macros").join("Relay.sschwm")
    }

    #[test]
    fn hidden_values_null_replacements_and_variants() {
        // ECM-043 AC: `hidden_Order`'s value exists but is invisible; ECA-038 AC: a null
        // value generates the replacement text; ECA-041 AC: Variant "B" places variant B.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let (page_macro, _) = macros(&mut s, tmp.path());
        let relay = two_variants(&mut s, tmp.path());
        s.settings
            .set(CONNECTION_SETTING, Value::Text(String::new()))
            .unwrap();
        s.open_configurator().unwrap();
        s.switch_model(&tmp.path().join("m.sscm"), false).unwrap();
        s.set_model_variable("config_model.null_replacement", "n/a")
            .unwrap();
        let l = s
            .new_config_assembly(
                AssemblyKind::Library,
                "L",
                &["Base".into(), "Schematic".into()],
            )
            .unwrap();
        let machine = s.new_config_class(l, "Machine", cc::MECHATRONIC).unwrap();
        let page = s.new_config_class(l, "MotorPage", cd::PAGE).unwrap();
        let frag = s.new_config_class(l, "RelayFrag", cd::FRAGMENT).unwrap();
        let m = s.config_doc().unwrap().clone();
        let mut cs = cc::set_levels(machine, &[], true);
        cs.push(cd::set_resource(page, &page_macro.display().to_string()));
        cs.push(cd::set_resource(frag, &relay.display().to_string()));
        for (c, n, ty, f) in [
            (page, "S1", "Socket", "P"),
            (page, "Title", "String", "T"),
            (frag, "EP", "Plug", "P"),
            // ECM-012: the text token `<String:Kind…>` takes the parameter's value.
            (frag, "Kind", "String", "text"),
            (frag, "hidden_Order", "String", "4711"),
            (frag, "Shown", "String", "=null"),
            (frag, "Variant", "String", "A"),
        ] {
            cs.push(cc::add_parameter(&m, c, n, ty, "", f).unwrap().1);
        }
        s.config_commit("setup", cs).unwrap();
        for (n, of) in [("Page", "L.MotorPage"), ("F1", "L.RelayFrag")] {
            let (_, c) = cc::add_installed(s.config_doc().unwrap(), machine, n, of).unwrap();
            s.config_commit("install", vec![c]).unwrap();
        }
        let p = s
            .new_config_assembly(AssemblyKind::Project, "Line", &["L".into()])
            .unwrap();
        let root = cm::mechatronic_root_of(s.config_doc().unwrap(), p).unwrap();
        let mach = s.drop_config_class(root, "L.Machine").unwrap();
        let out = tmp.path().join("out");
        std::fs::create_dir_all(&out).unwrap();
        let lang = seized_core::value::Lang::new("en");
        let texts = |s: &AppState| -> Vec<(String, Option<i64>)> {
            let doc = s.project_doc().unwrap();
            doc.of_class(class::TEXT)
                .map(|o| {
                    (
                        text::content_of(o, &lang),
                        o.get(seized_core::layers::LAYER_KEY)
                            .and_then(Value::as_int),
                    )
                })
                .collect()
        };
        let g = s.generate_schematic(p, &out, "GenA").unwrap();
        assert!(g.messages.is_empty(), "{:?}", g.messages);
        let a = texts(&s);
        let (_, layer) = a
            .iter()
            .find(|(c, _)| c == "4711")
            .expect("the hidden value exists");
        let layer = layer.expect("on a layer of its own");
        let layers = seized_core::layers::Layers::of(s.project_doc().unwrap());
        assert!(!layers.get(layer).unwrap().visible, "an invisible layer");
        assert!(a.iter().any(|(c, _)| c == "n/a"), "{a:?}");
        assert!(!a.iter().any(|(c, _)| c == "B-text"));
        // Variant B.
        let f1 = s
            .config_doc()
            .unwrap()
            .children(mach)
            .find(|o| cm::name(o) == "F1")
            .unwrap()
            .id;
        s.set_config_value(f1, "Variant", "B").unwrap();
        s.generate_schematic(p, &out, "GenB").unwrap();
        let b = texts(&s);
        assert!(b.iter().any(|(c, _)| c == "B-text"), "{b:?}");
        assert!(!b.iter().any(|(c, _)| c == "4711"));
        // A variant the macro lacks is reported.
        s.set_config_value(f1, "Variant", "C").unwrap();
        let g = s.generate_schematic(p, &out, "GenC").unwrap();
        assert!(
            g.messages.iter().any(|m| m.contains("no variant C")),
            "{:?}",
            g.messages
        );
    }

    /// A machine class `L.Machine` with page `Page` (socket S1) and relay fragment class
    /// `L.RelayFrag` (plug P; variant by parameter `Variant`, formula `variant`), in a fresh
    /// workbench; the machine class, the page class, the fragment class.
    fn lamp_library(s: &mut AppState, dir: &Path, variant: &str) -> (ObjectId, ObjectId, ObjectId) {
        let (page_macro, _) = macros(s, dir);
        let relay = two_variants(s, dir);
        s.settings
            .set(CONNECTION_SETTING, Value::Text(String::new()))
            .unwrap();
        s.open_configurator().unwrap();
        s.switch_model(&dir.join("m.sscm"), false).unwrap();
        let l = s
            .new_config_assembly(
                AssemblyKind::Library,
                "L",
                &["Base".into(), "Schematic".into()],
            )
            .unwrap();
        let machine = s.new_config_class(l, "Machine", cc::MECHATRONIC).unwrap();
        let page = s.new_config_class(l, "LampPage", cd::PAGE).unwrap();
        let frag = s.new_config_class(l, "RelayFrag", cd::FRAGMENT).unwrap();
        let m = s.config_doc().unwrap().clone();
        let mut cs = cc::set_levels(machine, &[], true);
        cs.push(cd::set_resource(page, &page_macro.display().to_string()));
        cs.push(cd::set_resource(frag, &relay.display().to_string()));
        for (c, n, ty, f) in [
            (page, "S1", "Socket", "P"),
            (page, "Title", "String", "Lamps"),
            (frag, "EP", "Plug", "P"),
            // ECM-012: the text token `<String:Kind…>` takes the parameter's value.
            (frag, "Kind", "String", "text"),
            (frag, "hidden_Order", "String", "A-lamp"),
            (frag, "Shown", "String", "shown"),
            (frag, "Variant", "String", variant),
        ] {
            cs.push(cc::add_parameter(&m, c, n, ty, "", f).unwrap().1);
        }
        s.config_commit("setup", cs).unwrap();
        let (_, c) =
            cc::add_installed(s.config_doc().unwrap(), machine, "Page", "L.LampPage").unwrap();
        s.config_commit("install", vec![c]).unwrap();
        (machine, page, frag)
    }

    /// The texts of the open project's pages.
    fn all_texts(s: &AppState) -> Vec<String> {
        let lang = seized_core::value::Lang::new("en");
        s.project_doc()
            .unwrap()
            .of_class(class::TEXT)
            .map(|o| text::content_of(o, &lang))
            .collect()
    }

    #[test]
    fn scenario_a_page_with_five_lamps_ends_in_variant_b() {
        // ECM-045 AC (T11.63): the lamp index decides the variant, lamps 1 to 4 variant A
        // (T-pieces), lamp 5 variant B (the angle to close the line).
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let (machine, _, _) = lamp_library(
            &mut s,
            tmp.path(),
            "=if dc.dos.indexOf(this) + 1 < 5 then 'A' else 'B' endif",
        );
        for k in 1..=5 {
            let (_, c) = cc::add_installed(
                s.config_doc().unwrap(),
                machine,
                &format!("Lamp{k}"),
                "L.RelayFrag",
            )
            .unwrap();
            s.config_commit("lamp", vec![c]).unwrap();
        }
        let p = s
            .new_config_assembly(AssemblyKind::Project, "Line", &["L".into()])
            .unwrap();
        let root = cm::mechatronic_root_of(s.config_doc().unwrap(), p).unwrap();
        s.drop_config_class(root, "L.Machine").unwrap();
        let out = tmp.path().join("out");
        std::fs::create_dir_all(&out).unwrap();
        let g = s.generate_schematic(p, &out, "Lamps").unwrap();
        assert!(g.messages.is_empty(), "{:?}", g.messages);
        let t = all_texts(&s);
        let count = |x: &str| t.iter().filter(|c| *c == x).count();
        assert_eq!((count("A-lamp"), count("B-text")), (4, 1), "{t:?}");
    }

    #[test]
    fn scenario_a_gripper_returning_via_valve_draws_its_valve() {
        // ECC-004 AC (T11.63), the schematic: the valve's fragment is drawn only while
        // "return via valve" is true (the parts list and PLC output: config_text_discipline).
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let (machine, _, _) = lamp_library(&mut s, tmp.path(), "A");
        let (_, c) = cc::add_parameter(
            s.config_doc().unwrap(),
            machine,
            "ReturnViaValve",
            "Boolean",
            "",
            "false",
        )
        .unwrap();
        s.config_commit("option", vec![c]).unwrap();
        let (_, c) =
            cc::add_installed(s.config_doc().unwrap(), machine, "Jaw", "L.RelayFrag").unwrap();
        s.config_commit("jaw", vec![c]).unwrap();
        let (valve, c) =
            cc::add_installed(s.config_doc().unwrap(), machine, "Valve", "L.RelayFrag").unwrap();
        s.config_commit("valve", vec![c]).unwrap();
        let cs = vec![
            cc::set_installed_value(s.config_doc().unwrap(), valve, "Variant", "B").unwrap(),
            cc::set_disabler(s.config_doc().unwrap(), valve, "=not mc.$ReturnViaValve").unwrap(),
        ];
        s.config_commit("valve settings", cs).unwrap();
        let p = s
            .new_config_assembly(AssemblyKind::Project, "Line", &["L".into()])
            .unwrap();
        let root = cm::mechatronic_root_of(s.config_doc().unwrap(), p).unwrap();
        let g1 = s.drop_config_class(root, "L.Machine").unwrap();
        let out = tmp.path().join("out");
        std::fs::create_dir_all(&out).unwrap();
        s.generate_schematic(p, &out, "Without").unwrap();
        assert!(!all_texts(&s).iter().any(|t| t == "B-text"));
        s.set_config_value(g1, "ReturnViaValve", "true").unwrap();
        s.generate_schematic(p, &out, "With").unwrap();
        assert_eq!(all_texts(&s).iter().filter(|t| *t == "B-text").count(), 1);
    }

    #[test]
    fn the_macro_folder_is_composed_and_edit_macro_follows_the_flag() {
        // ECA-045 AC: the same macro name is found in the composed folder; ECT-022: the path
        // variables resolve; ECM-046 AC: with the flag set, editing the macro is refused (the
        // editor greys its button out on the same flag).
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let (page_macro, _) = macros(&mut s, tmp.path());
        s.settings
            .set(CONNECTION_SETTING, Value::Text(String::new()))
            .unwrap();
        s.open_configurator().unwrap();
        std::fs::create_dir_all(tmp.path().join("model")).unwrap();
        s.switch_model(&tmp.path().join("model").join("m.sscm"), false)
            .unwrap();
        let root = tmp.path().join("res");
        for (k, v) in [
            (
                "user.configurator.resource_root",
                root.display().to_string(),
            ),
            ("user.macros_dir", "Macros".to_string()),
        ] {
            s.settings.set(k, Value::Text(v)).unwrap();
        }
        s.set_model_variable("config_model.macro_folder", "Configurator")
            .unwrap();
        let folder = s.config_macro_folder().unwrap().unwrap();
        assert_eq!(folder, root.join("Macros").join("Configurator"));
        std::fs::create_dir_all(folder.join("Page")).unwrap();
        std::fs::copy(&page_macro, folder.join("Page").join("Motors.sschpm")).unwrap();
        assert_eq!(
            s.model_resource("Page/Motors.sschpm").unwrap(),
            folder.join("Page").join("Motors.sschpm")
        );
        // An absolute macro folder overrides the root; a path variable resolves.
        s.set_model_variable("config_model.macro_folder", "$(DOCUMENTS)/M")
            .unwrap();
        let f = s.config_macro_folder().unwrap().unwrap();
        assert!(!f.display().to_string().contains("$("), "{}", f.display());
        assert!(!f.starts_with(&root));
        // Edit macro.
        let l = s
            .new_config_assembly(
                AssemblyKind::Library,
                "L",
                &["Base".into(), "Schematic".into()],
            )
            .unwrap();
        let page = s.new_config_class(l, "MotorPage", cd::PAGE).unwrap();
        s.config_commit(
            "res",
            vec![cd::set_resource(page, &page_macro.display().to_string())],
        )
        .unwrap();
        s.set_model_variable("config_model.edit_macros_externally", "true")
            .unwrap();
        assert!(s.edit_resource(page).is_err());
        s.set_model_variable("config_model.edit_macros_externally", "false")
            .unwrap();
        s.edit_resource(page).unwrap();
        assert!(s.project_doc().unwrap().of_class(class::PAGE).count() >= 1);
    }

    /// Machine M in project "Line": pages PageA, PageB, PageC (Titles PA, PB, PC; sockets
    /// A, B, C) and fragments F1 on A, F2 on B; PageC and F2 off unless `Extra`.
    pub(crate) fn three_pages(s: &mut AppState, dir: &Path) -> (ObjectId, ObjectId) {
        let (page_macro, window_macro) = macros(s, dir);
        s.settings
            .set(CONNECTION_SETTING, Value::Text(String::new()))
            .unwrap();
        s.open_configurator().unwrap();
        s.switch_model(&dir.join("m.sscm"), false).unwrap();
        let l = s
            .new_config_assembly(
                AssemblyKind::Library,
                "L",
                &["Base".into(), "Schematic".into()],
            )
            .unwrap();
        let machine = s.new_config_class(l, "Machine", cc::MECHATRONIC).unwrap();
        let page = s.new_config_class(l, "MotorPage", cd::PAGE).unwrap();
        let frag = s.new_config_class(l, "Starter", cd::FRAGMENT).unwrap();
        let m = s.config_doc().unwrap().clone();
        let mut cs = cc::set_levels(machine, &[], true);
        cs.push(cd::set_resource(page, &page_macro.display().to_string()));
        cs.push(cd::set_resource(frag, &window_macro.display().to_string()));
        for (c, n, ty, f) in [
            (machine, "Extra", "Boolean", "true"),
            (page, "S1", "Socket", "A"),
            (page, "Title", "String", "P"),
            (frag, "EP", "Plug", "A"),
            (frag, "Label", "String", "x"),
        ] {
            cs.push(cc::add_parameter(&m, c, n, ty, "", f).unwrap().1);
        }
        s.config_commit("setup", cs).unwrap();
        for (n, of, values, disabler) in [
            (
                "PageA",
                "L.MotorPage",
                &[("S1", "A"), ("Title", "PA")][..],
                "",
            ),
            (
                "PageB",
                "L.MotorPage",
                &[("S1", "B"), ("Title", "PB")][..],
                "",
            ),
            (
                "PageC",
                "L.MotorPage",
                &[("S1", "C"), ("Title", "PC")][..],
                "=not mc.$Extra",
            ),
            ("F1", "L.Starter", &[("EP", "A")][..], ""),
            ("F2", "L.Starter", &[("EP", "B")][..], "=not mc.$Extra"),
        ] {
            let (id, c) = cc::add_installed(s.config_doc().unwrap(), machine, n, of).unwrap();
            s.config_commit("install", vec![c]).unwrap();
            let mut cs = Vec::new();
            for (k, v) in values {
                cs.push(cc::set_installed_value(s.config_doc().unwrap(), id, k, v).unwrap());
            }
            if !disabler.is_empty() {
                cs.push(cc::set_disabler(s.config_doc().unwrap(), id, disabler).unwrap());
            }
            s.config_commit("values", cs).unwrap();
        }
        let p = s
            .new_config_assembly(AssemblyKind::Project, "Line", &["L".into()])
            .unwrap();
        let root = cm::mechatronic_root_of(s.config_doc().unwrap(), p).unwrap();
        let m = s.drop_config_class(root, "L.Machine").unwrap();
        s.rename_config_object(m, "M").unwrap();
        (p, m)
    }

    /// The generated pages by their description, with their ids.
    fn page_titles(s: &AppState) -> Vec<(String, ObjectId)> {
        let lang = seized_core::value::Lang::new("en");
        let doc = s.project_doc().unwrap();
        let mut v: Vec<(String, ObjectId)> = doc
            .of_class(class::PAGE)
            .map(|pg| {
                (
                    seized_core::page::PageRef(pg)
                        .description(&lang, &lang)
                        .to_string(),
                    pg.id,
                )
            })
            .collect();
        v.sort();
        v
    }

    fn titles(s: &AppState) -> Vec<String> {
        page_titles(s).into_iter().map(|(t, _)| t).collect()
    }

    fn run(s: &mut AppState, command: &str, arg: &str) -> Result<(), String> {
        s.run_config_command(
            command,
            &[seized_core::config_component::Datum::Str(arg.into())],
        )
    }

    #[test]
    fn the_generation_commands() {
        // ECU-051 AC: two listed pages give only those; ECU-050 AC: a page component's page;
        // ECU-053 AC: the structure exists; ECU-057 AC: a fragment's page only; ECU-058 AC:
        // twice replaces rather than duplicates; ECU-059: open; ECT-025 AC: with the option off
        // the disabled page is not generated.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let (p, m) = three_pages(&mut s, tmp.path());
        run(&mut s, "config.generate_structure", "Line").unwrap();
        let shown = &s.config_workbench.as_ref().unwrap().structures.shown;
        let lines = shown[0].lines(s.config_doc().unwrap());
        assert!(
            lines.iter().any(|l| l.contains("PageA"))
                && lines.iter().any(|l| l.starts_with("    F1")),
            "{lines:?}"
        );
        run(&mut s, "config.generate_project", "Line").unwrap();
        assert_eq!(titles(&s), ["PA", "PB", "PC"]);
        run(
            &mut s,
            "config.generate_pages",
            "Line.M.PageA, Line.M.PageB",
        )
        .unwrap();
        assert_eq!(titles(&s), ["PA", "PB"], "only the listed pages, reuse off");
        run(&mut s, "config.generate_code", "Line.M.PageC").unwrap();
        assert_eq!(titles(&s), ["PC"]);
        run(&mut s, "config.generate_and_open", "Line.M.F1").unwrap();
        assert_eq!(titles(&s), ["PA"], "a fragment's page only");
        for _ in 0..2 {
            run(&mut s, "config.generate_and_open_pages", "Line.M.PageB").unwrap();
        }
        assert_eq!(titles(&s), ["PA", "PB"], "replaced, not duplicated");
        s.close_project();
        run(&mut s, "config.open_schematic", "Line").unwrap();
        assert_eq!(titles(&s), ["PA", "PB"]);
        // The option off: page C and fragment F2's disabler hold.
        s.set_config_value(m, "Extra", "false").unwrap();
        let g = s.generate_schematic_project(p, None, Reuse::Fresh).unwrap();
        assert!(g.messages.is_empty(), "{:?}", g.messages);
        assert_eq!(titles(&s), ["PA", "PB"]);
    }

    #[test]
    fn reuse_and_update_replace_only_generated_pages() {
        // ECA-027 AC: with reuse a second generation deletes pages only (the project stays);
        // ECM-048 AC: updating one fragment regenerates its page, the others keep theirs.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let (p, _) = three_pages(&mut s, tmp.path());
        s.settings
            .set("user.configurator.reuse_project", Value::Bool(true))
            .unwrap();
        let g1 = s
            .generate_schematic_project(p, None, Reuse::Preference)
            .unwrap();
        let first = page_titles(&s);
        let g2 = s
            .generate_schematic_project(p, None, Reuse::Preference)
            .unwrap();
        assert_eq!(g1.path, g2.path, "the same project");
        let second = page_titles(&s);
        assert_eq!(titles(&s), ["PA", "PB", "PC"]);
        assert!(
            first
                .iter()
                .all(|(_, id)| !second.iter().any(|(_, x)| x == id)),
            "pages made anew"
        );
        let snapshot = |s: &AppState, id: ObjectId| s.project_doc().unwrap().get(id).cloned();
        let (pb, pc) = (second[1].1, second[2].1);
        let (b_before, c_before) = (snapshot(&s, pb), snapshot(&s, pc));
        run(&mut s, "config.update_pages", "Line.M.F1").unwrap();
        let third = page_titles(&s);
        assert_eq!(titles(&s), ["PA", "PB", "PC"]);
        assert_ne!(third[0].1, second[0].1, "page A generated again");
        assert_eq!(
            (snapshot(&s, pb), snapshot(&s, pc)),
            (b_before, c_before),
            "B and C untouched"
        );
        // A page not made by the configurator stays.
        let st = s.structure_of(None);
        let n = s.suggest_page_name(&st);
        let own = s
            .create_page_in(&n, seized_core::PageType::SchematicMultiLine, "", &st)
            .unwrap();
        s.generate_schematic_project(p, None, Reuse::Preference)
            .unwrap();
        assert!(s.project_doc().unwrap().get(own).is_some());
        assert!(run(&mut s, "config.update_pages", "Line.M.Nothing").is_err());
    }

    #[test]
    fn a_hook_script_gets_its_arguments_by_name() {
        // ECA-040 AC: width=35 arrives as an Integer; the arguments go by name.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let script = tmp.path().join("hook.rhai");
        std::fs::write(
            &script,
            "/// @start\nfn run(name, width) { #{ width_type: type_of(width), name: name } }\n",
        )
        .unwrap();
        let ctx = s
            .run_hook_script(
                &script,
                &[
                    ("width".into(), "35".into()),
                    ("refreshFS".into(), "true".into()),
                    ("name".into(), "Feeder".into()),
                ],
            )
            .unwrap();
        assert_eq!(ctx.get("width_type"), Some("i64"));
        assert_eq!(ctx.get("name"), Some("Feeder"));
        assert!(
            s.run_hook_script(&script, &[("width".into(), "1".into())])
                .is_err(),
            "name missing"
        );
    }

    #[test]
    fn a_one_page_schematic_becomes_a_macro_archive_named_by_part_number() {
        // ECU-055 AC (the positive half; two pages are refused in config_parts_ui).
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let (page_macro, _) = macros(&mut s, tmp.path());
        let basic = tmp.path().join("template.sschb");
        s.save_basic_project(&basic).unwrap();
        s.settings
            .set(CONNECTION_SETTING, Value::Text(String::new()))
            .unwrap();
        s.open_configurator().unwrap();
        s.switch_model(&tmp.path().join("m.sscm"), false).unwrap();
        let l = s
            .new_config_assembly(
                AssemblyKind::Library,
                "L",
                &["Base".into(), "Schematic".into()],
            )
            .unwrap();
        let machine = s.new_config_class(l, "Machine", cc::MECHATRONIC).unwrap();
        let diagram = s.new_config_class(l, "Wiring", cd::DIAGRAM).unwrap();
        let page = s.new_config_class(l, "MotorPage", cd::PAGE).unwrap();
        let m = s.config_doc().unwrap().clone();
        let mut cs = cc::set_levels(machine, &[], true);
        cs.push(cd::set_resource(diagram, &basic.display().to_string()));
        cs.push(cd::set_resource(page, &page_macro.display().to_string()));
        for (c, n, ty, f) in [
            (
                diagram,
                "PartAttributes",
                "Map",
                "=Map{Pair{'part_number', 'ACME.4711'}, Pair{'manufacturer', 'ACME'}}",
            ),
            (page, "S1", "Socket", "P"),
            (page, "Title", "String", "Box"),
        ] {
            cs.push(cc::add_parameter(&m, c, n, ty, "", f).unwrap().1);
        }
        s.config_commit("setup", cs).unwrap();
        for (n, of) in [("D", "L.Wiring"), ("Page", "L.MotorPage")] {
            let (_, c) = cc::add_installed(s.config_doc().unwrap(), machine, n, of).unwrap();
            s.config_commit("install", vec![c]).unwrap();
        }
        let p = s
            .new_config_assembly(AssemblyKind::Project, "Box", &["L".into()])
            .unwrap();
        let root = cm::mechatronic_root_of(s.config_doc().unwrap(), p).unwrap();
        s.drop_config_class(root, "L.Machine").unwrap();
        let out = s.generate_macro_archive(p, "archives").unwrap();
        assert_eq!(
            out,
            tmp.path()
                .join("output")
                .join("Box")
                .join("archives")
                .join("ACME.4711.zip")
        );
        let text = String::from_utf8_lossy(&std::fs::read(&out).unwrap()).into_owned();
        assert!(text.contains("partxml/ACME.4711.xml") && text.contains("macros/ACME.4711.sschpm"));
    }
}
