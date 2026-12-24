//! Text disciplines in the application (T11.28, ADR-0180; spec ECM-035 to ECM-038, ECM-018,
//! ECU-087): creating one, generating its structure and its files into
//! `<model folder>/output/<project>/<discipline>`, opening what was generated in the
//! workbench's text view or with the system, and the parameters a resource's sequences name.

use std::collections::HashMap;
use std::path::PathBuf;

use eframe::egui;
use seized_core::action::{ActionDef, ActionError, Channels, Param};
use seized_core::command::Change;
use seized_core::config_model as cm;
use seized_core::config_plc_symbols as symbols;
use seized_core::config_text_discipline as td;
use seized_core::object::ObjectId;
use seized_core::value::Value;

use crate::config_structure_ui::Shown;
use crate::config_workbench_ui::Ask;
use crate::state::AppState;

/// The component this module logs as (ECA-032).
const LOG_COMPONENT: &str = "TextGenerator";

/// The text view (ECU-087's internal editor): a generated file, editable and saved back.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TextView {
    pub path: PathBuf,
    pub text: String,
}

/// The text disciplines' part of the workbench.
#[derive(Debug, Clone, Default)]
pub struct TextState {
    /// The discipline chosen for the selected project.
    pub discipline: String,
    /// The files of the latest generation.
    pub files: Vec<PathBuf>,
    pub view: Option<TextView>,
}

impl AppState {
    /// New text discipline `name` in the library holding `at` (ECM-037); a PLC discipline
    /// when `plc` (ADR-0193).
    pub fn new_text_discipline(
        &mut self,
        at: ObjectId,
        name: &str,
        plc: bool,
    ) -> Result<(), String> {
        let doc = self.config_doc().ok_or("Choose a model file")?;
        let lib = cm::assembly_of(doc, at)
            .map(|a| a.id)
            .ok_or("Choose a library")?;
        let cs = td::create(doc, lib, name, plc)?;
        let what = if plc { "PLC" } else { "text" };
        self.config_commit(&format!("New {what} discipline {name}"), cs)
    }

    /// Discipline `discipline` and the mechatronic root of project `project`, by name.
    fn text_target(
        &self,
        project: &str,
        discipline: &str,
    ) -> Result<(td::Discipline, ObjectId), String> {
        let doc = self.config_doc().ok_or("Choose a model file")?;
        let d = td::discipline(doc, discipline)
            .ok_or_else(|| format!("There is no text discipline {discipline}"))?;
        let p = cm::assemblies(doc, cm::AssemblyKind::Project)
            .into_iter()
            .find(|p| cm::name(p) == project.trim())
            .ok_or_else(|| format!("There is no project {project}"))?;
        let root = cm::mechatronic_root_of(doc, p.id).ok_or("The project has no root")?;
        Ok((d, root))
    }

    /// Generate structure (ECM-018, ECU-087): discipline `discipline` of project `project`
    /// arranged, shown below the project catalog; what could not be placed in the message log.
    pub fn generate_text_structure(
        &mut self,
        project: &str,
        discipline: &str,
    ) -> Result<(), String> {
        self.log_config_action(&format!("Generate structure: {discipline}"));
        let (d, root) = self.text_target(project, discipline)?;
        let doc = self.config_doc().ok_or("Choose a model file")?;
        let s = td::structure(doc, root, &d);
        let mut explained = Vec::new();
        if self.explains_structure(&d.name) {
            explained = seized_core::config_discipline::plugs_and_sockets(doc, root);
            explained.extend(td::rejected(doc, &s, &d));
        }
        let shown = Shown {
            project: project.trim().to_string(),
            discipline: d.name.clone(),
            title: d.root_label.clone(),
            icon: (!d.icon.trim().is_empty()).then(|| self.image_folders().file(d.icon.trim())),
            rows: Shown::rows_of(&s),
            messages: s.messages.clone(),
        };
        for m in &explained {
            self.log_config(
                "seized.configurator.StructureGenerator",
                seized_core::config_log::Severity::Other,
                m,
                None,
            );
        }
        for m in &s.messages {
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

    /// The folder discipline `discipline` of project `project` is generated into (ECM-018).
    pub fn text_output_dir(&self, project: &str, discipline: &str) -> PathBuf {
        self.config_base_dir()
            .join("output")
            .join(project.trim())
            .join(discipline.trim())
    }

    /// Generate code (ECM-035, ECM-038, ECU-087): the discipline's files written afresh into
    /// its folder, what was there before removed. Returns the files written.
    pub fn generate_text_code(
        &mut self,
        project: &str,
        discipline: &str,
    ) -> Result<Vec<PathBuf>, String> {
        self.log_config_action(&format!("Generate code: {discipline}"));
        let (d, root) = self.text_target(project, discipline)?;
        let doc = self.config_doc().ok_or("Choose a model file")?.clone();
        let s = td::structure(&doc, root, &d);
        // Read before the formulas run, which need the state for the commands they call.
        let read: HashMap<ObjectId, Result<Vec<u8>, String>> = s
            .all()
            .into_iter()
            .filter_map(|c| {
                let class = crate::config_resource_ui::holder(&doc, c)?;
                let path = seized_core::config_resource::path(&doc, class);
                let content = self
                    .resource_file(class, &path)
                    .and_then(|p| std::fs::read(&p).map_err(|e| format!("{}: {e}", p.display())));
                Some((class, content))
            })
            .collect();
        let name = self.model_var("config_model.discipline_name_parameter");
        let g = self.with_config_context(&doc, Some(&s), |ctx| {
            td::generate(ctx, &s, &d, &name, &mut |class, path| {
                read.get(&class)
                    .cloned()
                    .unwrap_or_else(|| Err(format!("{path}: not found")))
            })
        });
        // The last place to stop: from here on the old files go.
        self.progress.expect(1);
        self.progress.step(discipline)?;
        let out = self.text_output_dir(project, &d.name);
        // ECM-018: obsolete files go before regenerating.
        if out.exists() {
            std::fs::remove_dir_all(&out).map_err(|e| format!("{}: {e}", out.display()))?;
        }
        std::fs::create_dir_all(&out).map_err(|e| format!("{}: {e}", out.display()))?;
        for f in &g.folders {
            let p = out.join(f);
            std::fs::create_dir_all(&p).map_err(|e| format!("{}: {e}", p.display()))?;
        }
        let mut written = Vec::new();
        for f in &g.files {
            let p = out.join(&f.path);
            if let Some(dir) = p.parent() {
                std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
            }
            std::fs::write(&p, &f.content).map_err(|e| format!("{}: {e}", p.display()))?;
            written.push(p);
        }
        let mut messages = g.messages;
        let format = doc
            .get(d.id)
            .filter(|_| d.plc)
            .and_then(|o| symbols::Format::of(o.text(symbols::FORMAT_KEY)));
        let mut table = None;
        if let Some(f) = format {
            let (rows, m) = symbols::symbols(&doc, root, &self.io_names());
            messages.extend(m);
            let created = seized_core::support::now()
                .format("%Y-%m-%dT%H:%M:%S")
                .to_string();
            let p = out.join(f.file_name());
            std::fs::write(&p, symbols::write(&rows, f, project.trim(), &created))
                .map_err(|e| format!("{}: {e}", p.display()))?;
            written.push(p.clone());
            table = Some(p);
        }
        for m in &messages {
            self.log_config(
                LOG_COMPONENT,
                seized_core::config_log::Severity::Warning,
                m,
                None,
            );
        }
        self.status = format!("Generated {} file(s) into {}", written.len(), out.display());
        self.workbench()?.text.files = written.clone();
        if d.plc {
            self.start_plc_tool(project.trim(), &out, table.as_deref())?;
        }
        Ok(written)
    }

    /// ECC-015: the program the preferences name takes over the generated code, to import and
    /// compile it in the target tool. It runs on by itself.
    fn start_plc_tool(
        &mut self,
        project: &str,
        folder: &std::path::Path,
        table: Option<&std::path::Path>,
    ) -> Result<(), String> {
        let line = self
            .settings
            .text(seized_core::config_prefs::PLC_TOOL_SETTING);
        let shown = |p: &std::path::Path| p.display().to_string();
        let words = symbols::tool_command(
            &line,
            &[
                ("folder", &shown(folder)),
                ("symbols", &table.map(shown).unwrap_or_default()),
                ("project", project),
            ],
        );
        let Some((program, args)) = words.split_first() else {
            return Ok(());
        };
        let mut child = std::process::Command::new(program)
            .args(args)
            .current_dir(folder)
            .spawn()
            .map_err(|e| {
                format!("The code is generated, but the PLC tool did not start: {program}: {e}")
            })?;
        // Waited for aside, so that it leaves no dead process behind.
        std::thread::spawn(move || drop(child.wait()));
        Ok(())
    }

    /// The file to open: the first of the latest generation, else the discipline's folder.
    fn text_to_open(&self, project: &str, discipline: &str) -> PathBuf {
        self.config_workbench
            .as_ref()
            .and_then(|w| w.text.files.first().cloned())
            .unwrap_or_else(|| self.text_output_dir(project, discipline))
    }

    /// Open (ECU-087): the first generated file in the workbench's text view.
    pub fn open_text_internal(&mut self, project: &str, discipline: &str) -> Result<(), String> {
        let path = self.text_to_open(project, discipline);
        let text = std::fs::read_to_string(&path)
            .map_err(|e| format!("{}: {e} (generate the code first)", path.display()))?;
        self.workbench()?.text.view = Some(TextView { path, text });
        Ok(())
    }

    /// Open with the system (ECU-087): the first generated file in the system's editor.
    pub fn open_text_os(&mut self, project: &str, discipline: &str) -> Result<(), String> {
        let path = self.text_to_open(project, discipline);
        if !path.exists() {
            return Err(format!("{}: generate the code first", path.display()));
        }
        crate::session::open_with_system(&path)
    }

    /// The text resource of class `class`, assigned or changed (ECM-036, ECM-037): the
    /// parameters it names created, its content stored in the model when the discipline says
    /// so.
    pub(crate) fn adopt_text_resource(&mut self, class: ObjectId) -> Result<(), String> {
        self.sync_text_parameters(class)?;
        let doc = self.config_doc().ok_or("Choose a model file")?;
        let internal = doc
            .get(class)
            .and_then(|c| td::discipline_of(doc, c))
            .is_some_and(|d| d.internal);
        if internal {
            self.internalize_resources(class)?;
        }
        Ok(())
    }

    /// ECM-036: the parameters the sequences of class `class`'s own resource name, created in
    /// the discipline's parameter unit, or on the class without one, when they are missing;
    /// the discipline's parser reads them. Returns how many.
    pub fn sync_text_parameters(&mut self, class: ObjectId) -> Result<usize, String> {
        let doc = self.config_doc().ok_or("Choose a model file")?;
        let c = doc.get(class).ok_or("The class is gone")?;
        let r = c.text(seized_core::config_discipline::RESOURCE_KEY).trim();
        let Some(d) = td::discipline_of(doc, c).filter(|_| !r.is_empty()) else {
            return Ok(0);
        };
        // A file passed through as it is has no sequences, and may be no text.
        if td::output_of(doc, c) == td::Output::File {
            return Ok(0);
        }
        let p = self.resource_file(class, r)?;
        let text = std::fs::read_to_string(&p).map_err(|e| format!("{}: {e}", p.display()))?;
        let cs = seized_core::config_resource::parameters_from_text(
            doc,
            class,
            &text,
            &d.parser,
            d.plc,
            &self.config_resolution_of(class),
        )?;
        let n = cs
            .iter()
            .filter(|c| {
                matches!(c, Change::Insert(o)
                    if o.class == seized_core::config_component::PARAMETER_CLASS)
            })
            .count();
        if n > 0 {
            self.config_commit("Parameters from the resource", cs)?;
        }
        Ok(n)
    }

    /// Setting `key` of discipline or parser configuration `id` set to `value` (ECM-037);
    /// what it refers to has to exist.
    pub fn set_discipline(&mut self, id: ObjectId, key: &str, value: Value) -> Result<(), String> {
        let doc = self.config_doc().ok_or("Choose a model file")?;
        let text = value.as_text().unwrap_or_default().trim().to_string();
        let missing = match key {
            td::TOP_KEY | td::ROOT_KEY => {
                seized_core::config_component::class_named(doc, &text).is_none()
            }
            td::PARSER_KEY => !seized_core::config_action::named(doc, &text)
                .is_some_and(|o| o.class == td::PARSER_CLASS),
            _ => false,
        };
        if missing {
            return Err(format!("The model has no {text}"));
        }
        self.config_commit("Text discipline", vec![Change::set(id, key, value)])
    }
}

/// The configuration page of a text discipline or its parser (ECM-037), when `o` is one.
pub(crate) fn discipline_page(
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    o: &seized_core::object::Object,
    asks: &mut Vec<Ask>,
) {
    let texts: &[(&str, &str)] = match o.class.as_str() {
        td::DISCIPLINE_CLASS => &[
            ("Display name", td::LABEL_KEY),
            ("Top-level component", td::TOP_KEY),
            ("Discipline root", td::ROOT_KEY),
            ("Name of the root", td::ROOT_LABEL_KEY),
            ("Icon", td::ICON_KEY),
            ("Parser configuration", td::PARSER_KEY),
            ("Parameter unit", td::UNIT_KEY),
            ("Resource folder", td::FOLDER_KEY),
        ],
        td::PARSER_CLASS => &[
            ("Start", td::START_KEY),
            ("Type separator", td::SEPARATOR_KEY),
            ("Assignment", td::ASSIGN_KEY),
            ("Comment", td::COMMENT_KEY),
            ("End", td::END_KEY),
        ],
        _ => return,
    };
    let id = o.id;
    egui::Grid::new(("config_discipline", id))
        .num_columns(2)
        .show(ui, |ui| {
            for (label, key) in texts {
                let l = ui.label(i.tr(label));
                let mut v = o.text(key).to_string();
                if crate::widgets::kept_line(ui, (id, *key), &l, &mut v) {
                    asks.push(Box::new(move |s: &mut AppState| {
                        s.set_discipline(id, key, Value::Text(v))
                    }));
                }
                ui.end_row();
            }
        });
    if o.class != td::DISCIPLINE_CLASS {
        return;
    }
    if o.get(td::PLC_KEY).and_then(Value::as_bool) == Some(true) {
        ui.horizontal(|ui| {
            let l = ui.label(i.tr("Symbol table")).on_hover_text(i.tr(
                "The connected sensors and actuators with their addresses, written beside the code",
            ));
            let now = symbols::Format::of(o.text(symbols::FORMAT_KEY));
            let name = |f: Option<symbols::Format>| i.tr(f.map_or("None", |f| f.label()));
            egui::ComboBox::from_id_salt(("config_symbol_table", id))
                .selected_text(name(now))
                .show_ui(ui, |ui| {
                    for f in std::iter::once(None).chain(symbols::Format::ALL.map(Some)) {
                        if ui.selectable_label(f == now, name(f)).clicked() {
                            let v = f.map_or("", |f| f.key()).to_string();
                            asks.push(Box::new(move |s: &mut AppState| {
                                s.set_discipline(id, symbols::FORMAT_KEY, Value::Text(v))
                            }));
                        }
                    }
                })
                .response
                .labelled_by(l.id);
        });
    }
    for (label, hint, key, default) in [
        (
            "Names define sockets",
            "A plug also finds the component of that name; else only parameters of type Socket count",
            td::NAMES_KEY,
            true,
        ),
        (
            "One file for all contents",
            "All resources' contents go into one file named after the discipline",
            td::SINGLE_FILE_KEY,
            false,
        ),
        (
            "Store new resources in the model",
            "A resource is taken into the model when it is assigned to a component",
            td::INTERNAL_KEY,
            false,
        ),
    ] {
        let mut on = o.get(key).and_then(Value::as_bool).unwrap_or(default);
        if ui
            .checkbox(&mut on, i.tr(label))
            .on_hover_text(i.tr(hint))
            .changed()
        {
            asks.push(Box::new(move |s: &mut AppState| {
                s.set_discipline(id, key, Value::Bool(on))
            }));
        }
    }
}

/// The text disciplines of the selected project (ECM-018, ECU-087): choose one, generate
/// its structure and code, open the result; the text view below.
pub(crate) fn project_section(
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    doc: &seized_core::object::Document,
    project: &str,
    t: &mut TextState,
    asks: &mut Vec<Ask>,
) {
    let names = td::disciplines(doc);
    if names.is_empty() {
        return;
    }
    if !names.contains(&t.discipline) {
        t.discipline = names[0].clone();
    }
    let label = |n: &str| td::discipline(doc, n).map_or_else(|| n.to_string(), |d| d.label);
    ui.horizontal_wrapped(|ui| {
        let l = ui.label(i.tr("Text discipline"));
        egui::ComboBox::from_id_salt("config_text_discipline")
            .selected_text(label(&t.discipline))
            .show_ui(ui, |ui| {
                for n in &names {
                    ui.selectable_value(&mut t.discipline, n.clone(), label(n));
                }
            })
            .response
            .labelled_by(l.id);
        let (p, d) = (project.to_string(), t.discipline.clone());
        type Run = fn(&mut AppState, &str, &str) -> Result<(), String>;
        let buttons: [(&str, Run); 4] = [
            ("Generate structure", AppState::generate_text_structure),
            ("Generate code", |s, p, d| {
                s.generate_text_code(p, d).map(drop)
            }),
            ("Open", AppState::open_text_internal),
            ("Open with the system", AppState::open_text_os),
        ];
        for (label, run) in buttons {
            if ui.button(i.tr(label)).clicked() {
                let (p, d) = (p.clone(), d.clone());
                asks.push(Box::new(move |s: &mut AppState| run(s, &p, &d)));
            }
        }
    });
    view_section(ui, i, &mut t.view, asks);
}

/// The text file `view` with Save and Close: a generated one, or a resource being edited.
pub(crate) fn view_section(
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    view: &mut Option<TextView>,
    asks: &mut Vec<Ask>,
) {
    let mut close = false;
    if let Some(v) = view.as_mut() {
        ui.separator();
        ui.horizontal(|ui| {
            ui.strong(v.path.display().to_string());
            if ui.button(i.tr("Save")).clicked() {
                let (path, text) = (v.path.clone(), v.text.clone());
                asks.push(Box::new(move |s: &mut AppState| {
                    std::fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))?;
                    s.resource_saved(&path)
                }));
            }
            if ui.button(i.tr("Close")).clicked() {
                close = true;
            }
        });
        let l = ui.label(i.tr("Text"));
        egui::ScrollArea::vertical()
            .id_salt(("config_text_view", &v.path))
            .max_height(300.0)
            .show(ui, |ui| {
                ui.add(
                    crate::widgets::multiline(&mut v.text)
                        .code_editor()
                        .desired_width(f32::INFINITY),
                )
                .labelled_by(l.id);
            });
    }
    if close {
        *view = None;
    }
}

/// The text-discipline commands (ECU-087), each taking the project and the discipline.
pub fn register(r: &mut seized_core::action::ActionRegistry<AppState>) {
    const PARAMS: &[Param] = &[
        Param::required("Project", "The configurator project, by name"),
        Param::required("Discipline", "The text discipline, by name"),
    ];
    let off_ribbon = Channels::new(true, true, false);
    type Run = fn(&mut AppState, &str, &str) -> Result<(), String>;
    let commands: [(&str, &str, &str, Run); 4] = [
        (
            td::GENERATE_STRUCTURE,
            "Generate text structure",
            "Arrange a text discipline's components of a project (ECM-018)",
            AppState::generate_text_structure,
        ),
        (
            td::GENERATE_CODE,
            "Generate text code",
            "Write a text discipline's files of a project into its output folder (ECM-038)",
            |s, p, d| s.generate_text_code(p, d).map(drop),
        ),
        (
            td::OPEN_INTERNAL,
            "Open generated text",
            "Open the generated text in the workbench (ECU-087)",
            AppState::open_text_internal,
        ),
        (
            td::OPEN_OS,
            "Open generated text with the system",
            "Open the generated text in the system's editor (ECU-087)",
            AppState::open_text_os,
        ),
    ];
    for (id, label, help, run) in commands {
        r.register(
            ActionDef::new(id, label, help)
                .params(PARAMS)
                .channels(off_ribbon),
            move |s: &mut AppState, ctx| {
                let p = ctx.get("Project").unwrap_or_default().to_string();
                let d = ctx.get("Discipline").unwrap_or_default().to_string();
                run(s, &p, &d).map_err(ActionError::Failed)
            },
        );
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use crate::config_workbench_ui::CONNECTION_SETTING;
    use egui_kittest::kittest::Queryable as _;
    use seized_core::config_action as ca;
    use seized_core::config_component as cc;
    use seized_core::config_model::AssemblyKind;
    use seized_core::value::Value;

    /// Model `m.sscm` in `dir` with PLC discipline Prog and project P, whose plant holds a
    /// main block calling the drive's axis block.
    pub(crate) fn plc_program(s: &mut AppState, dir: &std::path::Path) {
        s.settings
            .set(CONNECTION_SETTING, Value::Text(String::new()))
            .unwrap();
        s.open_configurator().unwrap();
        s.switch_model(&dir.join("m.sscm"), false).unwrap();
        let l = s
            .new_config_assembly(
                AssemblyKind::Library,
                "L",
                &["Base".into(), seized_core::config_plc::LIBRARY.into()],
            )
            .unwrap();
        assert!(
            s.new_text_discipline(l, "Doc", false).is_err(),
            "a text discipline needs the Text library"
        );
        s.new_text_discipline(l, "Prog", true).unwrap();
        std::fs::write(
            dir.join("main.scl"),
            "(*{LOOP:dos}*)(*{Call}*);\n(*{END_LOOP}*)",
        )
        .unwrap();
        std::fs::write(
            dir.join("axis.scl"),
            "(*[ M8B_Input Boolean:Release=true_M8E ]*)",
        )
        .unwrap();
        let main = s.new_config_class(l, "Main", "L.ProgComponent").unwrap();
        let axis = s.new_config_class(l, "Axis", "L.ProgComponent").unwrap();
        let mut cs = cc::set_levels(main, &["Axis".into()], true);
        cs.extend(cc::set_levels(axis, &[], false));
        cs.push(td::set_output(main, td::Output::Template));
        cs.push(td::set_output(axis, td::Output::Fragment));
        cs.push(seized_core::config_discipline::set_resource(
            main, "main.scl",
        ));
        cs.push(seized_core::config_discipline::set_resource(
            axis, "axis.scl",
        ));
        s.config_commit("blocks", cs).unwrap();
        assert_eq!(s.sync_text_parameters(axis), Ok(1));
        let plant = s.new_config_class(l, "Plant", cc::MECHATRONIC).unwrap();
        let drive = s.new_config_class(l, "Drive", cc::MECHATRONIC).unwrap();
        let doc = s.config_doc().unwrap().clone();
        let mut cs = cc::set_levels(plant, &["Drive".into()], true);
        cs.extend(cc::set_levels(drive, &[], false));
        cs.push(cc::add_installed(&doc, plant, "OB1", "L.Main").unwrap().1);
        cs.push(cc::add_installed(&doc, drive, "Fb", "L.Axis").unwrap().1);
        s.config_commit("plant", cs).unwrap();
        let p = s
            .new_config_assembly(AssemblyKind::Project, "P", &["L".into()])
            .unwrap();
        let root = cm::mechatronic_root_of(s.config_doc().unwrap(), p).unwrap();
        let pl = s.drop_config_class(root, "L.Plant").unwrap();
        s.drop_config_class(pl, "L.Drive").unwrap();
    }

    #[test]
    fn a_plc_discipline_generates_calls_from_function_blocks() {
        // ECC-015 AC through the application: the PLC discipline's resource declares the
        // variables on save, and "generate code" writes a call per function block.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        plc_program(&mut s, tmp.path());
        let files = s.generate_text_code("P", "Prog").unwrap();
        assert_eq!(files.len(), 1, "{files:?}");
        assert_eq!(
            std::fs::read_to_string(&files[0]).unwrap(),
            "CALL \"Axis\",\"Fb\"(Release:=TRUE);\n"
        );
        // ECC-015: a symbol table beside it when the discipline has a format for one, and the
        // tool of the preferences taking the folder over.
        let d = td::discipline(s.config_doc().unwrap(), "Prog").unwrap().id;
        s.set_discipline(
            d,
            symbols::FORMAT_KEY,
            Value::Text(symbols::Format::PlcOpen.key().into()),
        )
        .unwrap();
        let files = s.generate_text_code("P", "Prog").unwrap();
        assert!(files[1].ends_with("Symbols.xml") && files[1].is_file());
        s.settings
            .set(
                seized_core::config_prefs::PLC_TOOL_SETTING,
                Value::Text("no-such-program {folder}".into()),
            )
            .unwrap();
        let e = s.generate_text_code("P", "Prog").unwrap_err();
        assert!(e.contains("no-such-program"), "{e}");
    }

    #[test]
    fn a_text_discipline_generates_into_its_folder_and_opens() {
        // ECM-038 AC, ECU-087 AC, ECM-036 AC: the discipline is created, a resource's
        // sequence creates its parameter on save, "generate code" writes the file into the
        // discipline's folder, and it opens in the workbench.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.settings
            .set(CONNECTION_SETTING, Value::Text(String::new()))
            .unwrap();
        s.open_configurator().unwrap();
        s.switch_model(&tmp.path().join("m.sscm"), false).unwrap();
        let l = s
            .new_config_assembly(
                AssemblyKind::Library,
                "L",
                &["Base".into(), td::LIBRARY.into()],
            )
            .unwrap();
        s.new_text_discipline(l, "Report", false).unwrap();
        let doc = s.config_doc().unwrap();
        assert!(ca::named(doc, "L.ReportGenerateCode").is_some());
        // The resources lie in the discipline's folder.
        let res = tmp.path().join("texts");
        std::fs::create_dir_all(&res).unwrap();
        let d = td::discipline(doc, "Report").unwrap().id;
        s.config_commit(
            "folder",
            vec![seized_core::command::Change::set(
                d,
                td::FOLDER_KEY,
                Value::Text("texts".into()),
            )],
        )
        .unwrap();
        std::fs::write(
            res.join("list.txt"),
            "Stations of #{String:Plant='Line 1'}:\n(*{LOOP:dos}*)(*{content}*)(*{END_LOOP}*)",
        )
        .unwrap();
        std::fs::write(res.join("entry.txt"), "- #{Integer:N=3} (*{mc.name}*)\n").unwrap();
        let list = s.new_config_class(l, "List", "L.ReportComponent").unwrap();
        let entry = s.new_config_class(l, "Entry", "L.ReportComponent").unwrap();
        let doc = s.config_doc().unwrap().clone();
        let mut cs = cc::set_levels(list, &["Entry".into()], true);
        cs.extend(cc::set_levels(entry, &[], false));
        cs.push(td::set_output(list, td::Output::Template));
        cs.push(td::set_output(entry, td::Output::Fragment));
        cs.push(seized_core::config_discipline::set_resource(
            list, "list.txt",
        ));
        cs.push(seized_core::config_discipline::set_resource(
            entry,
            "entry.txt",
        ));
        let _ = doc;
        s.config_commit("levels", cs).unwrap();
        assert_eq!(s.sync_text_parameters(list), Ok(1));
        assert_eq!(s.sync_text_parameters(entry), Ok(1));
        assert_eq!(s.sync_text_parameters(entry), Ok(0), "N exists now");
        // A plant holding the list, with two stations holding an entry each.
        let plant = s.new_config_class(l, "Plant", cc::MECHATRONIC).unwrap();
        let station = s.new_config_class(l, "Station", cc::MECHATRONIC).unwrap();
        let doc = s.config_doc().unwrap().clone();
        let mut cs = cc::set_levels(plant, &["Station".into()], true);
        cs.extend(cc::set_levels(station, &[], false));
        cs.push(
            cc::add_installed(&doc, plant, "Stations", "L.List")
                .unwrap()
                .1,
        );
        cs.push(
            cc::add_installed(&doc, station, "Entry", "L.Entry")
                .unwrap()
                .1,
        );
        s.config_commit("plant", cs).unwrap();
        let p = s
            .new_config_assembly(AssemblyKind::Project, "P", &["L".into()])
            .unwrap();
        let root = cm::mechatronic_root_of(s.config_doc().unwrap(), p).unwrap();
        let pl = s.drop_config_class(root, "L.Plant").unwrap();
        for _ in 0..2 {
            s.drop_config_class(pl, "L.Station").unwrap();
        }
        s.generate_text_structure("P", "Report").unwrap();
        let st = s.workbench().unwrap().structures.shown[0].clone();
        assert_eq!(st.rows.len(), 3, "{:?}", st.lines(s.config_doc().unwrap()));
        assert!(st.messages.is_empty());
        let files = s
            .actions
            .clone()
            .execute_via(
                seized_core::action::Channel::Script,
                &mut s,
                td::GENERATE_CODE,
                &mut seized_core::action::ActionContext::from([
                    ("Project".to_string(), "P".to_string()),
                    ("Discipline".to_string(), "Report".to_string()),
                ]),
            )
            .map(|_| s.config_workbench.as_ref().unwrap().text.files.clone())
            .unwrap();
        let out = s.text_output_dir("P", "Report");
        assert_eq!(files, [out.join("Stations.txt")]);
        assert!(files[0].starts_with(tmp.path().join("output").join("P")));
        let text = std::fs::read_to_string(&files[0]).unwrap();
        let names: Vec<String> = s
            .config_doc()
            .unwrap()
            .children(pl)
            .filter(|o| {
                o.class == cc::INSTANCE_CLASS
                    && cc::class_named(s.config_doc().unwrap(), o.text(cc::OF_KEY))
                        .is_some_and(|c| cm::name(c) == "Station")
            })
            .map(|o| cm::name(o).to_string())
            .collect();
        assert_eq!(names.len(), 2);
        let mut sorted = names.clone();
        sorted.sort();
        let expected = format!(
            "Stations of Line 1:\n- 3 {}\n- 3 {}\n",
            sorted[0], sorted[1]
        );
        assert_eq!(text, expected);
        // Regenerating removes what is obsolete.
        std::fs::write(out.join("stale.txt"), "x").unwrap();
        s.generate_text_code("P", "Report").unwrap();
        assert!(!out.join("stale.txt").exists());
        // Open in the workbench.
        s.open_text_internal("P", "Report").unwrap();
        let v = s
            .config_workbench
            .as_ref()
            .unwrap()
            .text
            .view
            .clone()
            .unwrap();
        assert_eq!((v.path, v.text), (files[0].clone(), expected.clone()));
        // ECM-010: with its resources in the model it needs no files.
        for c in [list, entry] {
            s.internalize_resources(c).unwrap();
        }
        for f in ["list.txt", "entry.txt"] {
            std::fs::remove_file(res.join(f)).unwrap();
        }
        let files = s.generate_text_code("P", "Report").unwrap();
        assert_eq!(std::fs::read_to_string(&files[0]).unwrap(), expected);

        // ECM-018: a click in the structure leads to the component, and its station back.
        let entry = s.workbench().unwrap().structures.shown[0].rows[1].0;
        let station = cc::parent_component(s.config_doc().unwrap(), entry).unwrap();
        let line = format!(
            "{}  [{}]",
            cm::name(s.config_doc().unwrap().get(entry).unwrap()),
            cm::absolute_name(s.config_doc().unwrap(), entry)
        );
        s.select_config(station).unwrap();
        let mut h = egui_kittest::Harness::builder()
            .with_size(egui::vec2(1000.0, 1400.0))
            .build_ui_state(
                |ui, s: &mut crate::actions::tests::Checked| {
                    crate::config_workbench_ui::projects(s, ui);
                },
                s,
            );
        h.run();
        h.get_by_label(&line).click();
        h.run();
        assert_eq!(h.state_mut().workbench().unwrap().selected, Some(entry));
        h.state_mut().select_config(station).unwrap();
        h.state_mut().reveal_in_structure(station).unwrap();
        assert_eq!(h.state_mut().workbench().unwrap().selected, Some(entry));
        assert!(h.state_mut().reveal_in_structure(root).is_err());
    }

    #[test]
    fn a_discipline_is_configured_on_its_page() {
        // ECM-037: the settings of a discipline and its parser, without a script.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.settings
            .set(CONNECTION_SETTING, Value::Text(String::new()))
            .unwrap();
        s.open_configurator().unwrap();
        s.switch_model(&tmp.path().join("m.sscm"), false).unwrap();
        let l = s
            .new_config_assembly(
                AssemblyKind::Library,
                "L",
                &["Base".into(), td::LIBRARY.into()],
            )
            .unwrap();
        s.new_text_discipline(l, "Report", false).unwrap();
        let conf = td::discipline(s.config_doc().unwrap(), "Report")
            .unwrap()
            .id;
        assert!(
            s.set_discipline(conf, td::TOP_KEY, Value::Text("L.Nothing".into()))
                .is_err()
        );
        s.set_discipline(conf, td::UNIT_KEY, Value::Text("L.Texts".into()))
            .unwrap();
        s.set_discipline(conf, td::INTERNAL_KEY, Value::Bool(true))
            .unwrap();
        s.select_config(conf).unwrap();
        let mut h = egui_kittest::Harness::builder()
            .with_size(egui::vec2(700.0, 900.0))
            .build_ui_state(
                |ui, s: &mut crate::actions::tests::Checked| {
                    crate::config_workbench_ui::properties(s, ui);
                },
                s,
            );
        h.run();
        h.get_by_label("One file for all contents").click();
        h.run();
        let s = h.state_mut();
        let d = td::discipline(s.config_doc().unwrap(), "Report").unwrap();
        assert!(d.single_file && d.internal);
        // A resource assigned is stored in the model, its parameters in the unit.
        std::fs::write(tmp.path().join("page.txt"), "#{Integer:N=3}").unwrap();
        let page = s.new_config_class(l, "Page", "L.ReportComponent").unwrap();
        s.config_commit(
            "r",
            vec![seized_core::config_discipline::set_resource(
                page, "page.txt",
            )],
        )
        .unwrap();
        s.adopt_text_resource(page).unwrap();
        let doc = s.config_doc().unwrap();
        assert!(seized_core::config_param_def::named(doc, "L.Texts.N").is_some());
        assert_eq!(
            seized_core::config_resource::internal(doc, page),
            Some(Ok(b"#{Integer:N=3}".to_vec()))
        );
    }
}
