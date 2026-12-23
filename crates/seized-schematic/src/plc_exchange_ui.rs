//! PLC data export (T9.2, ADR-0144; spec PLC-041, PLC-046): the Export PLC data dialog and
//! the export itself: the preconditions checked, GUIDs and generated module names stored, then
//! the AutomationML file (or one per station) written.

use std::path::{Path, PathBuf};

use eframe::egui;
use seized_core::action::ActionRegistry;
use seized_core::format::Choice;
use seized_core::plc_exchange::{self as ex, Options, PROGRAMS, Version};

use crate::state::AppState;

/// The Export PLC data dialog (PLC-041).
pub struct PlcExportDialog {
    pub project: String,
    pub language: String,
    pub program: usize,
    pub version: Version,
    pub options: Options,
    /// The file, or the directory for a per-station program.
    pub path: String,
    pub message: Option<Result<String, String>>,
}

/// The Import PLC data dialog (PLC-043).
pub struct PlcImportDialog {
    pub file: String,
    /// The configuration project to import into; the file's own when empty.
    pub project: String,
    pub language: String,
    pub check_parts: bool,
    pub message: Option<Result<String, String>>,
    /// The Generate PLC schematic dialog opens for the imported devices (PLC-043).
    pub generate: bool,
    /// The part check's list of missing identifications, one per line, to copy.
    pub missing: String,
}

/// What a PLC data import did (PLC-042, PLC-043).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ImportReport {
    pub created: usize,
    pub updated: usize,
    pub marked: usize,
    pub messages: Vec<String>,
    /// The cards of the devices the file has, created or updated.
    pub devices: Vec<seized_core::object::ObjectId>,
    /// With the part check on: identifications without a part. Nothing was imported then.
    pub missing: Vec<String>,
}

impl AppState {
    /// Imports PLC configuration file `file` (PLC-042, PLC-043) into configuration project
    /// `project` (the file's own when empty), as one undo step. Parts come from the project's
    /// store and the central parts database; those used are copied into the store. With
    /// `check_parts`, identifications without a part are returned and nothing is imported.
    pub fn import_plc(
        &mut self,
        file: &Path,
        project: &str,
        language: &str,
        check_parts: bool,
        matching: seized_core::plc_import::Match,
    ) -> Result<ImportReport, String> {
        use seized_core::plc_import as im;
        let text = std::fs::read_to_string(file).map_err(|e| format!("{}: {e}", file.display()))?;
        let model = seized_io::plc_aml::read(&text, language)?;
        let project = if project.trim().is_empty() {
            model.project.clone()
        } else {
            project.trim().to_string()
        };
        if project.is_empty() {
            return Err("Name the configuration project to import into".into());
        }
        // The central database is optional: without one, only the project's parts count.
        let central = self.parts_database().ok().map(|db| db.session.doc.clone());
        let c = self.completion();
        let p = self.project.as_ref().ok_or("no project is open")?;
        let doc = &p.session.doc;
        let mut parts = im::candidates(doc);
        if let Some(central) = &central {
            parts.extend(im::candidates(central));
        }
        let missing = im::missing_parts(&model, &parts);
        if check_parts && !missing.is_empty() {
            return Ok(ImportReport {
                missing,
                ..ImportReport::default()
            });
        }
        let options = im::Options {
            matching,
            assign_identifier: self.settings.bool(im::ASSIGN_IDENTIFIER_SETTING),
            found: ex::Determination::from_settings(&self.settings),
        };
        let plan = im::plan(doc, p.root, &project, &model, &parts, &options, &c);
        let wanted: Vec<(String, String)> = plan
            .parts
            .iter()
            .filter(|(n, v)| seized_core::part_reference::stored(doc, n, v).is_none())
            .cloned()
            .collect();
        let mut changes = match (&central, wanted.is_empty()) {
            (Some(central), false) => {
                seized_core::part_reference::store_parts(doc, central, &wanted)?
            }
            _ => Vec::new(),
        };
        changes.extend(plan.changes);
        if !changes.is_empty() {
            let label = self.i18n.tr("Import PLC data").to_string();
            self.project
                .as_mut()
                .ok_or("no project is open")?
                .session
                .commit(&label, changes)
                .map_err(|e| e.to_string())?;
        }
        Ok(ImportReport {
            created: plan.created,
            updated: plan.updated,
            marked: plan.marked,
            messages: plan
                .messages
                .iter()
                .map(|m| m.render(|t| self.i18n.tr(t)))
                .collect(),
            devices: plan.devices,
            missing: Vec::new(),
        })
    }

    /// The project's first translation language, the export's default (PLC-041).
    pub(crate) fn plc_export_language(&self) -> String {
        self.settings
            .text(seized_core::translation::LANGUAGES_SETTING)
            .split([';', ','])
            .map(str::trim)
            .find(|l| !l.is_empty())
            .unwrap_or("en_US")
            .to_string()
    }

    /// Exports configuration project `project` for `program` (PLC-041): refused while the
    /// export preconditions report errors (PLC-040); GUIDs and generated module names are
    /// stored first, as one system step (PLC-044). Writes `path`, or for a per-station program
    /// one file per station named by its station ID into directory `path`.
    #[allow(clippy::too_many_arguments)]
    pub fn export_plc(
        &mut self,
        project: &str,
        program: &ex::Program,
        version: Version,
        options: Options,
        language: &str,
        path: &Path,
    ) -> Result<Vec<PathBuf>, String> {
        if !program.versions.contains(&version) {
            return Err(format!(
                "{} does not read format version {}",
                program.name,
                version.name()
            ));
        }
        let c = self.completion();
        let found = ex::Determination::from_settings(&self.settings);
        let doc = &self.session().ok_or("no project is open")?.doc;
        if !ex::configuration_projects(doc, &c)
            .iter()
            .any(|p| p == project)
        {
            return Err(format!(
                "The project has no configuration project {project}"
            ));
        }
        // PLC-040: errors in this configuration project block the export.
        let errors: Vec<String> = ex::issues(doc, &c, &found)
            .into_iter()
            .filter(|i| {
                doc.get(i.object)
                    .is_some_and(|o| seized_core::plc::configuration_project(doc, o, &c) == project)
            })
            .filter(|i| {
                seized_core::check::rule(i.number)
                    .is_some_and(|r| r.category() == seized_core::check::Category::Error)
            })
            .map(|i| {
                let text = seized_core::check::rule(i.number)
                    .map(|r| r.text().to_string())
                    .unwrap_or_default();
                seized_core::check::render(self.i18n.tr(&text), &i.args)
            })
            .collect();
        if let Some(first) = errors.first() {
            return Err(format!(
                "{} {}: {first}",
                errors.len(),
                self.i18n.tr("PLC check errors block the export")
            ));
        }
        let model = ex::Model::build(doc, project, &c, &found);
        let changes = ex::prepare(&model, doc, || uuid::Uuid::new_v4().to_string());
        if !changes.is_empty() {
            let label = self.i18n.tr("Export PLC data").to_string();
            self.project
                .as_mut()
                .ok_or("no project is open")?
                .session
                .commit_system(&label, changes)
                .map_err(|e| e.to_string())?;
        }
        let doc = &self.session().ok_or("no project is open")?.doc;
        let model = ex::Model::build(doc, project, &c, &found);
        let names = ex::module_names(&model, doc);
        let write = |file: &Path, stations: &[&str]| -> Result<PathBuf, String> {
            if let Some(dir) = file.parent() {
                std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
            }
            let now = crate::harness_project_ui::now();
            let text = seized_io::plc_aml::write(
                &model, &names, version, options, language, stations, now,
            );
            std::fs::write(file, text).map_err(|e| format!("{}: {e}", file.display()))?;
            Ok(file.to_path_buf())
        };
        if program.per_station {
            let mut stations: Vec<&str> =
                model.devices.iter().map(|d| d.station.as_str()).collect();
            stations.sort_unstable();
            stations.dedup();
            stations
                .into_iter()
                .map(|s| {
                    let name = if s.is_empty() { "Devices" } else { s };
                    write(&path.join(format!("{name}.aml")), &[s])
                })
                .collect()
        } else {
            write(path, &[]).map(|f| vec![f])
        }
    }
}

/// The Export PLC data window (PLC-041, PLC-046).
pub fn window(state: &mut AppState, ctx: &egui::Context) {
    let Some(mut d) = state.plc_export_dialog.take() else {
        return;
    };
    let i = state.i18n.clone();
    let projects = state
        .session()
        .map(|s| ex::configuration_projects(&s.doc, &state.completion()))
        .unwrap_or_default();
    let mut open = true;
    let mut run = false;
    egui::Window::new(i.tr("Export PLC data"))
        .open(&mut open)
        .show(ctx, |ui| {
            egui::Grid::new("plc_export").num_columns(2).show(ui, |ui| {
                ui.label(i.tr("Configuration project"));
                egui::ComboBox::from_id_salt("plc_export_project")
                    .selected_text(d.project.clone())
                    .show_ui(ui, |ui| {
                        for p in &projects {
                            ui.selectable_value(&mut d.project, p.clone(), p);
                        }
                    });
                ui.end_row();
                ui.label(i.tr("Language"));
                ui.text_edit_singleline(&mut d.language);
                ui.end_row();
                ui.label(i.tr("PLC configuration program"));
                egui::ComboBox::from_id_salt("plc_export_program")
                    .selected_text(PROGRAMS[d.program].name)
                    .show_ui(ui, |ui| {
                        for (k, p) in PROGRAMS.iter().enumerate() {
                            ui.selectable_value(&mut d.program, k, p.name);
                        }
                    });
                ui.end_row();
                let program = PROGRAMS[d.program];
                if !program.versions.contains(&d.version) {
                    d.version = program.versions[program.versions.len() - 1];
                }
                ui.label(i.tr("Format of export file"));
                egui::ComboBox::from_id_salt("plc_export_version")
                    .selected_text(format!("AutomationML {}", d.version.name()))
                    .show_ui(ui, |ui| {
                        for v in program.versions {
                            ui.selectable_value(
                                &mut d.version,
                                *v,
                                format!("AutomationML {}", v.name()),
                            );
                        }
                    });
                ui.end_row();
                ui.label(i.tr(if program.per_station {
                    "Directory"
                } else {
                    "File name"
                }));
                ui.text_edit_singleline(&mut d.path);
                ui.end_row();
            });
            // PLC-046: options gated by the format version.
            ui.checkbox(
                &mut d.options.port_interconnection,
                i.tr("Export port-specific interconnection"),
            );
            ui.checkbox(&mut d.options.accessories, i.tr("Export accessories"));
            ui.add_enabled(
                Options::configuration_values_enabled(d.version),
                egui::Checkbox::new(
                    &mut d.options.configuration_values,
                    i.tr("Export device-specific configuration values"),
                ),
            );
            ui.add_enabled(
                Options::drives_enabled(d.version),
                egui::Checkbox::new(&mut d.options.drives, i.tr("Export drives")),
            );
            if ui.button(i.tr("Export")).clicked() {
                run = true;
            }
            match &d.message {
                Some(Ok(m)) => {
                    ui.label(m);
                }
                Some(Err(e)) => {
                    ui.colored_label(egui::Color32::RED, e);
                }
                None => {}
            }
        });
    if run {
        let path = PathBuf::from(state.project_path_vars().expand_reference(&d.path));
        let (project, language) = (d.project.clone(), d.language.clone());
        d.message = Some(
            state
                .export_plc(
                    &project,
                    &PROGRAMS[d.program],
                    d.version,
                    d.options,
                    &language,
                    &path,
                )
                .map(|f| format!("{} {}", f.len(), i.tr("files written"))),
        );
    }
    if open {
        state.plc_export_dialog = Some(d);
    }
}

/// The Import PLC data window (PLC-043).
pub fn import_window(state: &mut AppState, ctx: &egui::Context) {
    let Some(mut d) = state.plc_import_dialog.take() else {
        return;
    };
    let i = state.i18n.clone();
    let mut open = true;
    let mut run = false;
    egui::Window::new(i.tr("Import PLC data"))
        .open(&mut open)
        .show(ctx, |ui| {
            egui::Grid::new("plc_import").num_columns(2).show(ui, |ui| {
                ui.label(i.tr("File name"));
                ui.text_edit_singleline(&mut d.file);
                ui.end_row();
                // PLC-043: the format comes from the file; AutomationML is read whatever its
                // version.
                let path = PathBuf::from(state.project_path_vars().expand_reference(&d.file));
                let header = std::fs::read_to_string(&path)
                    .ok()
                    .and_then(|t| seized_io::plc_aml::header(&t));
                ui.label(i.tr("Format of import file"));
                ui.label(match &header {
                    Some((v, _)) => format!("AutomationML {v}"),
                    None => "AutomationML".to_string(),
                });
                ui.end_row();
                ui.label(i.tr("Configuration project"));
                ui.text_edit_singleline(&mut d.project);
                ui.end_row();
                ui.label(i.tr("Language"));
                ui.text_edit_singleline(&mut d.language);
                ui.end_row();
            });
            ui.checkbox(&mut d.check_parts, i.tr("Check parts before import"));
            ui.checkbox(&mut d.generate, i.tr("Start \"Generate PLC schematic\""))
                .on_hover_text(i.tr("Opens the dialog for the imported devices"));
            if ui.button(i.tr("Import")).clicked() {
                run = true;
            }
            match &d.message {
                Some(Ok(m)) => {
                    ui.label(m);
                }
                Some(Err(e)) => {
                    ui.colored_label(egui::Color32::RED, e);
                }
                None => {}
            }
            if !d.missing.is_empty() {
                ui.label(i.tr("Missing parts"));
                ui.add(crate::widgets::multiline(&mut d.missing.as_str()).desired_rows(6));
            }
        });
    if run {
        let path = PathBuf::from(state.project_path_vars().expand_reference(&d.file));
        let (project, language) = (d.project.clone(), d.language.clone());
        d.missing.clear();
        let mut devices = Vec::new();
        d.message = Some(
            state
                .import_plc(
                    &path,
                    &project,
                    &language,
                    d.check_parts,
                    seized_core::plc_import::Match::Ids,
                )
                .map(|r| {
                    if !r.missing.is_empty() {
                        d.missing = r.missing.join("\n");
                        return format!(
                            "{} {}",
                            r.missing.len(),
                            i.tr("parts are missing; nothing was imported")
                        );
                    }
                    let mut m = format!(
                        "{} {}, {} {}, {} {}",
                        r.created,
                        i.tr("created"),
                        r.updated,
                        i.tr("updated"),
                        r.marked,
                        i.tr("marked for deletion")
                    );
                    for x in r.messages {
                        m.push('\n');
                        m.push_str(&x);
                    }
                    devices = r.devices;
                    m
                }),
        );
        if d.generate && !devices.is_empty() {
            let g = state.plc_generation_dialog(devices);
            state.dialog = Some(crate::state::Dialog::GeneratePlc(g));
        }
    }
    if open {
        state.plc_import_dialog = Some(d);
    }
}

pub fn register(r: &mut ActionRegistry<AppState>) {
    r.register(
        seized_core::action::ActionDef::new(
            "data.plc_import",
            "Import PLC data…",
            "Import a PLC configuration file into a configuration project",
        ),
        |s: &mut AppState, _| {
            s.plc_import_dialog = Some(PlcImportDialog {
                file: "$(PROJECT)/PLC/plc.aml".into(),
                project: String::new(),
                language: s.plc_export_language(),
                check_parts: false,
                generate: false,
                message: None,
                missing: String::new(),
            });
            Ok(())
        },
    );
    r.enabled_when("data.plc_import", AppState::can_edit);
    use seized_core::action::ActionDef;
    r.register(
        ActionDef::new(
            "data.plc_export",
            "Export PLC data…",
            "Export a configuration project's PLC data for a PLC configuration program",
        ),
        |s: &mut AppState, _| {
            let project = s
                .session()
                .and_then(|x| {
                    ex::configuration_projects(&x.doc, &s.completion())
                        .into_iter()
                        .next()
                })
                .unwrap_or_default();
            s.plc_export_dialog = Some(PlcExportDialog {
                project,
                language: s.plc_export_language(),
                program: 0,
                version: Version::V1_4,
                options: Options::default(),
                path: "$(PROJECT)/PLC/plc.aml".into(),
                message: None,
            });
            Ok(())
        },
    );
    r.enabled_when("data.plc_export", AppState::can_edit);
}

#[cfg(test)]
mod tests {
    use crate::actions::tests::test_state;
    use seized_core::command::Change;
    use seized_core::identifier::Block;
    use seized_core::object::Object;
    use seized_core::plc;
    use seized_core::plc_exchange::{self as ex, Options, PROGRAMS, Version};
    use seized_core::value::Value;

    #[test]
    fn two_stations_for_the_classic_tool_write_two_files_and_guids_stay() {
        // PLC-041 AC: the classic entry writes one file per station, named by station ID;
        // PLC-044 AC: exporting twice keeps the GUIDs.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let root = s.project.as_ref().unwrap().root;
        let mut changes = Vec::new();
        for (dt, station) in [("K1", "S1"), ("K2", "S2")] {
            let mut o = Object::new(seized_core::function::CLASS);
            o.parent = Some(root);
            for (k, v) in [
                (seized_core::function::DEFINITION_KEY, plc::BOX_DEFINITION),
                (Block::Device.key(), dt),
                (plc::CONFIGURATION_PROJECT_KEY, "CP"),
                (plc::STATION_KEY, station),
                (plc::RACK_KEY, "R1"),
                (ex::TYPE_DESIGNATION_KEY, "6ES7"),
            ] {
                o.props.insert_raw(k, 0, Value::Text(v.into()));
            }
            o.props
                .insert_raw(seized_core::function::MAIN_KEY, 0, Value::Bool(true));
            changes.push(Change::Insert(o));
        }
        s.project
            .as_mut()
            .unwrap()
            .session
            .commit_system("plc", changes)
            .unwrap();
        let dir = tmp.path().join("out");
        let classic = PROGRAMS.iter().find(|p| p.per_station).unwrap();
        let files = s
            .export_plc(
                "CP",
                classic,
                Version::V1_0,
                Options::default(),
                "en_US",
                &dir,
            )
            .unwrap();
        let mut names: Vec<String> = files
            .iter()
            .map(|f| f.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        names.sort();
        assert_eq!(names, ["S1.aml", "S2.aml"]);
        let guids = |s: &crate::actions::tests::Checked| {
            let doc = &s.session().unwrap().doc;
            let mut v: Vec<String> = doc
                .of_class(seized_core::function::CLASS)
                .filter_map(|o| {
                    o.props
                        .get(ex::GUID_KEY, ex::GUID_SLOT)
                        .and_then(Value::as_text)
                })
                .map(str::to_string)
                .collect();
            v.sort();
            v
        };
        let first = guids(&s);
        assert!(first.iter().all(|g| g.len() == 36), "{first:?}");
        let text = std::fs::read_to_string(&files[0]).unwrap();
        assert!(first.iter().any(|g| text.contains(g.as_str())));
        let file = tmp.path().join("all.aml");
        s.export_plc(
            "CP",
            &PROGRAMS[0],
            Version::V1_4,
            Options::default(),
            "en_US",
            &file,
        )
        .unwrap();
        assert_eq!(guids(&s), first, "GUIDs kept");
        // A version the program does not read is refused.
        assert!(
            s.export_plc(
                "CP",
                classic,
                Version::V1_4,
                Options::default(),
                "en_US",
                &dir
            )
            .is_err()
        );
        // The exported file imports back into a clean project; the part check lists the
        // unknown type designation once and imports nothing (PLC-043 AC).
        let tmp2 = tempfile::tempdir().unwrap();
        let mut t = test_state(tmp2.path());
        t.create_project(tmp2.path(), "Q").unwrap();
        let checked = t
            .import_plc(&file, "", "en_US", true, Default::default())
            .unwrap();
        assert_eq!(checked.missing, ["6ES7"]);
        assert!(
            t.session()
                .unwrap()
                .doc
                .of_class(seized_core::function::CLASS)
                .next()
                .is_none(),
            "nothing imported"
        );
        let r = t
            .import_plc(&file, "", "en_US", false, Default::default())
            .unwrap();
        assert_eq!(r.created, 2, "{r:?}");
        assert_eq!(guids(&t), first, "GUIDs carried over");
        // Importing again creates nothing: matched by GUID.
        let again = t
            .import_plc(&file, "", "en_US", false, Default::default())
            .unwrap();
        assert_eq!((again.created, again.marked), (0, 0), "{again:?}");
        // PLC-046 AC: 1.1 enables configuration values but not drives.
        assert!(Options::configuration_values_enabled(Version::V1_1));
        assert!(!Options::drives_enabled(Version::V1_1));
    }
}
