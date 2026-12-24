//! Text disciplines in the application (T11.28, ADR-0180; spec ECM-035 to ECM-038, ECM-018,
//! ECU-087): creating one, generating its structure and its files into
//! `<model folder>/output/<project>/<discipline>`, opening what was generated in the
//! workbench's text view or with the system, and the parameters a resource's sequences name.

use std::path::PathBuf;

use eframe::egui;
use seized_core::action::{ActionDef, ActionError, Channels, Param};
use seized_core::config_model as cm;
use seized_core::config_text_discipline as td;
use seized_core::object::ObjectId;

use crate::state::AppState;

/// The component this module logs as (ECA-032).
const LOG_COMPONENT: &str = "TextGenerator";

/// A text discipline structure as generated, for the workbench to show (ECM-018).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TextStructure {
    pub project: String,
    pub discipline: String,
    /// The components, indented by depth.
    pub lines: Vec<String>,
    pub messages: Vec<String>,
}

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
    pub structure: Option<TextStructure>,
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
    /// arranged, shown in the workbench; what could not be placed in the message log.
    pub fn generate_text_structure(
        &mut self,
        project: &str,
        discipline: &str,
    ) -> Result<TextStructure, String> {
        self.log_config_action(&format!("Generate structure: {discipline}"));
        let (d, root) = self.text_target(project, discipline)?;
        let doc = self.config_doc().ok_or("Choose a model file")?;
        let s = td::structure(doc, root, &d);
        let mut explained = Vec::new();
        if self.explains_structure(&d.name) {
            explained = seized_core::config_discipline::plugs_and_sockets(doc, root);
            explained.extend(td::rejected(doc, &s, &d));
        }
        let mut lines = Vec::new();
        let mut stack: Vec<(ObjectId, usize)> = s.roots.iter().rev().map(|r| (*r, 0)).collect();
        while let Some((c, depth)) = stack.pop() {
            let name = doc.get(c).map(cm::name).unwrap_or_default();
            lines.push(format!(
                "{}{name}  [{}]",
                "    ".repeat(depth),
                cm::absolute_name(doc, c)
            ));
            stack.extend(s.children(c).iter().rev().map(|k| (*k, depth + 1)));
        }
        let t = TextStructure {
            project: project.trim().to_string(),
            discipline: d.name.clone(),
            lines,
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
        for m in &t.messages {
            self.log_config(
                LOG_COMPONENT,
                seized_core::config_log::Severity::Warning,
                m,
                None,
            );
        }
        self.workbench()?.text.structure = Some(t.clone());
        Ok(t)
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
        // Resources lie in the discipline's folder (relative to the model file) unless
        // absolute; path variables expand as in every model resource.
        let vars = self.project_path_vars();
        let base = self.config_base_dir().join(d.folder.trim());
        let mut read = move |r: &str| -> Result<String, String> {
            let p = PathBuf::from(vars.expand(r.trim()).map_err(|e| e.to_string())?);
            let p = if p.is_absolute() { p } else { base.join(p) };
            std::fs::read_to_string(&p).map_err(|e| format!("{}: {e}", p.display()))
        };
        let g =
            self.with_config_context(&doc, Some(&s), |ctx| td::generate(ctx, &s, &d, &mut read));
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
            std::fs::write(&p, &f.text).map_err(|e| format!("{}: {e}", p.display()))?;
            written.push(p);
        }
        for m in &g.messages {
            self.log_config(
                LOG_COMPONENT,
                seized_core::config_log::Severity::Warning,
                m,
                None,
            );
        }
        self.status = format!("Generated {} file(s) into {}", written.len(), out.display());
        self.workbench()?.text.files = written.clone();
        Ok(written)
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

    /// ECM-036: the parameters the sequences of class `class`'s resource name, created on it
    /// when missing; the discipline's parser reads them.
    pub fn sync_text_parameters(&mut self, class: ObjectId) -> Result<usize, String> {
        let doc = self.config_doc().ok_or("Choose a model file")?;
        let c = doc.get(class).ok_or("The class is gone")?;
        let Some(d) = seized_core::config_text_discipline::disciplines(doc)
            .into_iter()
            .filter_map(|n| td::discipline(doc, &n))
            .find(|d| seized_core::config_component::is_a(doc, c, &d.top))
        else {
            return Ok(0);
        };
        let r = c
            .text(seized_core::config_discipline::RESOURCE_KEY)
            .trim()
            .to_string();
        if r.is_empty() {
            return Ok(0);
        }
        let p = PathBuf::from(
            self.project_path_vars()
                .expand(&r)
                .map_err(|e| e.to_string())?,
        );
        let p = if p.is_absolute() {
            p
        } else {
            self.config_base_dir().join(d.folder.trim()).join(p)
        };
        let text = std::fs::read_to_string(&p).map_err(|e| format!("{}: {e}", p.display()))?;
        let cs = td::missing_parameters(doc, class, &text, &d.parser, d.plc)?;
        // The parameters created; a PLC parameter's kind is a change of its own.
        let n = cs
            .iter()
            .filter(|c| matches!(c, seized_core::command::Change::Insert(_)))
            .count();
        if n > 0 {
            self.config_commit("Parameters from the resource", cs)?;
        }
        Ok(n)
    }
}

/// The text disciplines of the selected project (ECM-018, ECU-087): choose one, generate
/// its structure and code, open the result; the structure and the text view below.
pub(crate) fn project_section(
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    doc: &seized_core::object::Document,
    project: &str,
    t: &mut TextState,
    asks: &mut Vec<crate::config_workbench_ui::Ask>,
) {
    let names = td::disciplines(doc);
    if names.is_empty() {
        return;
    }
    if !names.contains(&t.discipline) {
        t.discipline = names[0].clone();
    }
    ui.horizontal_wrapped(|ui| {
        let l = ui.label(i.tr("Text discipline"));
        egui::ComboBox::from_id_salt("config_text_discipline")
            .selected_text(t.discipline.clone())
            .show_ui(ui, |ui| {
                for n in &names {
                    ui.selectable_value(&mut t.discipline, n.clone(), n);
                }
            })
            .response
            .labelled_by(l.id);
        let (p, d) = (project.to_string(), t.discipline.clone());
        type Run = fn(&mut AppState, &str, &str) -> Result<(), String>;
        let buttons: [(&str, Run); 4] = [
            ("Generate structure", |s, p, d| {
                s.generate_text_structure(p, d).map(drop)
            }),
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
    if let Some(st) = t
        .structure
        .as_ref()
        .filter(|st| st.project == project && st.discipline == t.discipline)
    {
        egui::CollapsingHeader::new(i.tr("Discipline structure"))
            .id_salt("config_text_structure")
            .default_open(true)
            .show(ui, |ui| {
                for l in &st.lines {
                    ui.monospace(l);
                }
                for m in &st.messages {
                    ui.colored_label(ui.visuals().warn_fg_color, m);
                }
            });
    }
    let mut close = false;
    if let Some(v) = t.view.as_mut() {
        ui.separator();
        ui.horizontal(|ui| {
            ui.strong(v.path.display().to_string());
            if ui.button(i.tr("Save")).clicked() {
                let (path, text) = (v.path.clone(), v.text.clone());
                asks.push(Box::new(move |_: &mut AppState| {
                    std::fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))
                }));
            }
            if ui.button(i.tr("Close")).clicked() {
                close = true;
            }
        });
        let l = ui.label(i.tr("Generated text"));
        egui::ScrollArea::vertical()
            .id_salt("config_text_view")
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
        t.view = None;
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
            |s, p, d| s.generate_text_structure(p, d).map(drop),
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
        let st = s.generate_text_structure("P", "Report").unwrap();
        assert_eq!(st.lines.len(), 3, "{:?}", st.lines);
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
        assert_eq!((v.path, v.text), (files[0].clone(), expected));
    }
}
