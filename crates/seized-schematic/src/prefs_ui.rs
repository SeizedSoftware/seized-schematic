//! The configurator's preferences at work (T11.60; spec ECA-019 to ECA-032): resource folders
//! through the path rule of ADR-0182, the validation colours, the exit confirmation, and the
//! log file sink. The settings themselves are declared in `seized_core::settings`, their
//! rules in `seized_core::config_prefs`.

use std::io::Write;
use std::path::{Path, PathBuf};

use eframe::egui::Color32;
use seized_core::config_prefs as cp;

use crate::state::{AppState, Dialog};

/// The settings holding a resource folder, shown with where they resolve to (ECA-026).
const RESOURCE_FOLDERS: [&str; 4] = [
    "user.configurator.resource_root",
    cp::NOTES_FOLDER_SETTING,
    cp::MEDIA_FOLDER_SETTING,
    cp::DATA_FOLDER_SETTING,
];

/// Where a relative image file is looked for, in this order: beside the model, in the model's
/// image folder (ECA-045), in the media sources folder (ECA-026).
#[derive(Debug, Clone, Default)]
pub struct ImageFolders(Vec<PathBuf>);

impl ImageFolders {
    /// The file `name` names; beside the model when it is nowhere.
    pub fn file(&self, name: &str) -> PathBuf {
        let mut files = self.0.iter().map(|d| d.join(name));
        let first = files.next().unwrap_or_else(|| name.into());
        if first.is_file() {
            return first;
        }
        files.find(|f| f.is_file()).unwrap_or(first)
    }
}

impl AppState {
    /// Resource path `text` resolved by the path rule (ECA-026, ADR-0182): path variables
    /// expanded, then an absolute path as it is and a relative one in the global resource
    /// root, else the installation folder.
    pub fn resolve_resource_path(&self, text: &str) -> Result<PathBuf, String> {
        let expanded = self
            .project_path_vars()
            .expand(text.trim())
            .map_err(|e| e.to_string())?;
        let root = self
            .settings
            .text(crate::config_script_ui::RESOURCE_PATH_SETTING);
        let root = root.trim();
        let root = (!root.is_empty()).then(|| PathBuf::from(root));
        Ok(seized_core::startup::resolve_resource(
            &expanded,
            root.as_deref(),
            &install_dir(),
        ))
    }

    /// Where resource-folder setting `path` resolves to, for the settings page; none for
    /// other settings and empty values.
    pub fn resolved_resource_setting(&self, path: &str) -> Option<PathBuf> {
        if !RESOURCE_FOLDERS.contains(&path) || self.settings.text(path).trim().is_empty() {
            return None;
        }
        self.resolve_resource_path(&self.settings.text(path)).ok()
    }

    /// How the configurator's catalogues list units and objects (ECA-029).
    pub fn catalogue_order(&self) -> seized_core::config_model::CatalogueOrder {
        seized_core::config_model::CatalogueOrder {
            units_alphabetical: self.settings.bool(cp::UNITS_ALPHABETICAL_SETTING),
            objects_alphabetical: self.settings.bool(cp::OBJECTS_ALPHABETICAL_SETTING),
        }
    }

    /// The favourite system libraries of the preferences (ECA-029), those that exist.
    pub fn favourite_libraries(&self) -> Vec<String> {
        self.settings
            .text(cp::FAVOURITE_LIBRARIES_SETTING)
            .split(',')
            .map(str::trim)
            .filter(|n| {
                seized_core::config_model::SYSTEM_LIBRARIES
                    .iter()
                    .any(|l| l.name == *n)
            })
            .map(String::from)
            .collect()
    }

    /// Ticks the favourite system libraries, with what they depend on, among the imports of
    /// the New library form (ECA-029).
    pub fn tick_favourite_libraries(&mut self) -> Result<(), String> {
        let favourites = self.favourite_libraries();
        if favourites.is_empty() {
            return Err("Name favourite system libraries in the preferences".into());
        }
        let doc = self.config_doc().ok_or("Choose a model file")?;
        let all = seized_core::config_model::with_dependencies(doc, &favourites);
        let w = self.workbench()?;
        for l in all {
            if !w.imports.contains(&l) {
                w.imports.push(l);
            }
        }
        Ok(())
    }

    pub fn image_folders(&self) -> ImageFolders {
        let mut dirs = vec![self.config_base_dir()];
        dirs.extend(self.config_image_folder().ok().flatten());
        dirs.extend(
            self.resolve_resource_path(&self.settings.text(cp::MEDIA_FOLDER_SETTING))
                .ok(),
        );
        ImageFolders(dirs)
    }

    /// Where the configurator keeps interim results (ECA-024, ECA-064).
    pub fn config_temp_dir(&self) -> PathBuf {
        let own = self.settings.text(cp::TEMP_FOLDER_SETTING);
        match self.project_path_vars().expand(own.trim()) {
            Ok(p) if !p.is_empty() => PathBuf::from(p),
            _ => std::env::temp_dir(),
        }
    }

    /// Whether structure generation of discipline `name` is explained in the log (ECA-032).
    pub fn explains_structure(&self, name: &str) -> bool {
        self.settings
            .text(cp::LOG_STRUCTURE_SETTING)
            .split(',')
            .map(str::trim)
            .any(|d| d == "*" || d.eq_ignore_ascii_case(name))
    }

    /// Keeps profiling as the preferences say (ECA-028) and logs what took longer than they
    /// allow since the last call.
    pub fn log_profile(&mut self) {
        let slow = seized_core::config_formula::take_profile();
        for (operation, time) in slow {
            self.log_config(
                "seized.configurator.Profiler",
                seized_core::config_log::Severity::Other,
                &format!("{operation}: {:.1} ms", time.as_secs_f64() * 1000.0),
                None,
            );
        }
        let over = self.settings.bool(cp::PROFILING_SETTING).then(|| {
            let ms = self.settings.int(cp::PROFILING_MS_SETTING);
            std::time::Duration::from_millis(u64::try_from(ms).unwrap_or(0))
        });
        seized_core::config_formula::set_profiling(over);
    }

    /// The folder choosing a note's document starts in (ECA-024).
    pub fn notes_folder(&self) -> PathBuf {
        self.resolve_resource_path(&self.settings.text(cp::NOTES_FOLDER_SETTING))
            .unwrap_or_else(|_| self.config_base_dir())
    }

    /// The background of an invalid field in every configurator editor (ECA-022).
    pub fn config_error_colour(&self) -> Color32 {
        self.colour_setting(cp::ERROR_COLOUR_SETTING)
    }

    /// The colour of project components that are switched off (ECA-022).
    pub fn config_inactive_colour(&self) -> Color32 {
        self.colour_setting(cp::INACTIVE_COLOUR_SETTING)
    }

    /// The colours of code the preferences set (ECA-022), the theme's for the rest.
    pub fn code_colours(&self) -> crate::code_editor::Colours {
        let c = |key| {
            cp::parse_colour(&self.settings.text(key)).map(|[r, g, b]| Color32::from_rgb(r, g, b))
        };
        crate::code_editor::Colours {
            keyword: c(cp::CODE_KEYWORD_COLOUR_SETTING),
            string: c(cp::CODE_STRING_COLOUR_SETTING),
            number: c(cp::CODE_NUMBER_COLOUR_SETTING),
            comment: c(cp::CODE_COMMENT_COLOUR_SETTING),
        }
    }

    /// The colours of the XML editor (ECC-029) in the order of the settings, none where the
    /// theme's holds.
    pub fn xml_colours(&self) -> [Option<Color32>; 5] {
        cp::XML_COLOUR_SETTINGS.map(|(key, _)| {
            cp::parse_colour(&self.settings.text(key)).map(|[r, g, b]| Color32::from_rgb(r, g, b))
        })
    }

    /// The background of a field with a warning (ECA-022).
    pub fn config_warning_colour(&self) -> Color32 {
        self.colour_setting(cp::WARNING_COLOUR_SETTING)
    }

    pub(crate) fn colour_setting(&self, path: &str) -> Color32 {
        let parsed = cp::parse_colour(&self.settings.text(path)).or_else(|| {
            self.settings
                .default_of(path)
                .ok()
                .and_then(|v| v.as_text())
                .and_then(cp::parse_colour)
        });
        let [r, g, b] = parsed.unwrap_or([255, 0, 255]);
        Color32::from_rgb(r, g, b)
    }

    /// Whether the window closes now (ECA-020): when exit was asked for and either it was
    /// confirmed or the preferences do not ask; otherwise the confirmation opens. What is not
    /// saved in the configurator is asked about in any case.
    pub fn close_now(&mut self) -> bool {
        if !self.exit_requested {
            return false;
        }
        if let Err(e) = self.finish_macro_edits() {
            self.exit_requested = false;
            self.report_error(e);
            return false;
        }
        if self.exit_confirmed
            || !(self.settings.bool(cp::EXIT_CONFIRMATION_SETTING) || self.config_unsaved())
        {
            return true;
        }
        self.exit_requested = false;
        self.dialog = Some(Dialog::ConfirmExit);
        false
    }

    /// Whether the configurator holds what exit would lose: projects are written with each
    /// step, a model and its editors with Save (ECC-027).
    fn config_unsaved(&mut self) -> bool {
        self.config_model_dirty()
            || crate::dock::config_editor_tabs(&self.dock)
                .iter()
                .any(|e| self.config_editor_dirty(*e))
    }

    /// Saves every edited editor and the model.
    fn save_config_all(&mut self) -> Result<(), String> {
        for e in crate::dock::config_editor_tabs(&self.dock) {
            if self.config_action_dirty(e) {
                self.save_config_action(e)?;
            } else if self.config_assembly_dirty(e) {
                self.save_config_assembly(e)?;
            } else if self.config_editor_dirty(e) {
                self.save_config_editor(e)?;
            }
        }
        self.save_model()
    }

    /// The question before exit. Answers whether it stays open.
    pub(crate) fn exit_ui(&mut self, ui: &mut egui::Ui) -> bool {
        let i = self.i18n.clone();
        let mut leave = None;
        if self.config_unsaved() {
            ui.label(i.tr("The configurator model has changes that are not saved."));
            ui.separator();
            ui.horizontal(|ui| {
                if ui.button(i.tr("Save and exit")).clicked() {
                    leave = Some(true);
                    if let Err(e) = self.save_config_all() {
                        self.report_error(e);
                        leave = Some(false);
                    }
                }
                if ui.button(i.tr("Exit without saving")).clicked() {
                    leave = Some(true);
                }
                if ui.button(i.tr("Cancel")).clicked() {
                    leave = Some(false);
                }
            });
        } else {
            ui.label(i.tr("Close Seized Schematic?"));
            leave = crate::app::ok_cancel(ui, &i, "Exit");
        }
        if leave == Some(true) {
            self.exit_confirmed = true;
            self.exit_requested = true;
        }
        leave.is_none()
    }

    /// Writes one configurator message where the preferences send it besides the message log
    /// (ECA-032): the log file, the rolling log file and the console, each laid out by its own
    /// pattern. Failures go to the system log, never to the caller: logging must not stop the
    /// work it records.
    pub(crate) fn log_to_sinks(&mut self, component: &str, message: &str) {
        let at = seized_core::support::now();
        let line = |s: &AppState, layout: &str| {
            cp::log_line(&s.settings.text(layout), at, component, message)
        };
        if self.settings.bool(cp::LOG_CONSOLE_SETTING) {
            println!("{}", line(self, cp::LOG_CONSOLE_LAYOUT_SETTING));
        }
        let max = u64::try_from(self.settings.int(cp::LOG_MAX_KB_SETTING)).unwrap_or(0) * 1024;
        let file = self.settings.text(cp::LOG_FILE_SETTING);
        let rolling = cp::rolling_file(&self.settings.text(cp::LOG_ROLLING_SETTING), at);
        for (file, layout, max) in [
            (file, cp::LOG_LAYOUT_SETTING, max),
            (rolling, cp::LOG_ROLLING_LAYOUT_SETTING, 0),
        ] {
            if file.trim().is_empty() {
                continue;
            }
            let path = match self.project_path_vars().expand(file.trim()) {
                Ok(p) => PathBuf::from(p),
                Err(e) => {
                    self.report_error(format!("Log file: {e}"));
                    continue;
                }
            };
            if let Err(e) = append(&path, &line(self, layout), max) {
                self.report_error(format!("Log file {}: {e}", path.display()));
            }
        }
    }
}

/// The folder the program is installed in.
pub(crate) fn install_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
        .unwrap_or_default()
}

/// Appends `line` to `path`; when that would make it larger than `max` bytes (0: no limit),
/// the file is first moved to `<path>.1`.
fn append(path: &Path, line: &str, max: u64) -> std::io::Result<()> {
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir)?;
    }
    let size = std::fs::metadata(path).map_or(0, |m| m.len());
    if max > 0 && size > 0 && size + line.len() as u64 + 1 > max {
        let mut old = path.as_os_str().to_owned();
        old.push(".1");
        std::fs::rename(path, old)?;
    }
    let mut f = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)?;
    writeln!(f, "{line}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::value::Value;

    #[test]
    fn a_relative_resource_folder_resolves_against_the_global_root() {
        // ECA-026 AC: the absolute result is shown.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let root = tmp.path().join("resources");
        s.settings
            .set(
                crate::config_script_ui::RESOURCE_PATH_SETTING,
                Value::Text(root.display().to_string()),
            )
            .unwrap();
        s.settings
            .set(
                cp::NOTES_FOLDER_SETTING,
                Value::Text("Tutorial/Notes".into()),
            )
            .unwrap();
        assert_eq!(
            s.resolved_resource_setting(cp::NOTES_FOLDER_SETTING),
            Some(root.join("Tutorial/Notes"))
        );
        assert_eq!(s.notes_folder(), root.join("Tutorial/Notes"));
        // Without the root: the installation folder.
        s.settings
            .set(
                crate::config_script_ui::RESOURCE_PATH_SETTING,
                Value::Text(String::new()),
            )
            .unwrap();
        assert_eq!(s.notes_folder(), install_dir().join("Tutorial/Notes"));
        // An absolute one as it is; other settings show nothing.
        let abs = tmp.path().join("abs").display().to_string();
        s.settings
            .set(cp::NOTES_FOLDER_SETTING, Value::Text(abs.clone()))
            .unwrap();
        assert_eq!(s.notes_folder(), PathBuf::from(abs));
        assert_eq!(s.resolved_resource_setting("user.gui.language"), None);
    }

    #[test]
    fn the_notes_dialog_opens_in_the_configured_folder() {
        // ECA-024 AC.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.settings
            .set(
                crate::config_workbench_ui::CONNECTION_SETTING,
                Value::Text("empty".into()),
            )
            .unwrap();
        s.open_configurator().unwrap();
        s.switch_model(&tmp.path().join("m.sscm"), false).unwrap();
        let l = s
            .new_config_assembly(seized_core::config_model::AssemblyKind::Library, "L", &[])
            .unwrap();
        let notes = tmp.path().join("notes");
        s.settings
            .set(
                cp::NOTES_FOLDER_SETTING,
                Value::Text(notes.display().to_string()),
            )
            .unwrap();
        let asked = crate::picker::Asked::default();
        s.picker = Box::new(crate::picker::NoPicker {
            file: Some(notes.join("Wiring guide.pdf")),
            asked: asked.clone(),
            ..Default::default()
        });
        s.choose_config_document(l).unwrap();
        // ECA-020: the model's absolute path in the window title, unless switched off.
        let title = crate::app::window_title(&s);
        assert!(
            title.contains(&tmp.path().join("m.sscm").display().to_string()),
            "{title}"
        );
        // ECC-025: the version, and that the model cannot be changed.
        assert!(title.contains(env!("CARGO_PKG_VERSION")), "{title}");
        let read_only = format!("({})", s.i18n.tr("Read-only"));
        assert!(!title.contains(&read_only), "{title}");
        let session = |s: &mut crate::state::AppState, on| {
            let w = s.config_workbench.as_mut().unwrap();
            w.model.as_mut().unwrap().session.read_only = on;
        };
        session(&mut s, true);
        assert!(crate::app::window_title(&s).contains(&read_only));
        session(&mut s, false);
        s.settings
            .set(cp::MODEL_IN_TITLE_SETTING, Value::Bool(false))
            .unwrap();
        assert!(!crate::app::window_title(&s).contains("m.sscm"));
        assert_eq!(asked.lock().unwrap()[0].0, notes);
        let doc = s.config_doc().unwrap();
        let n = seized_core::config_finder::notes(doc, l);
        assert_eq!(seized_core::config_model::name(n[0]), "Wiring_guide");
    }

    #[test]
    fn favourites_are_ticked_with_their_dependencies() {
        // ECA-029: the favourite system libraries pre-ticked in one click.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.settings
            .set(
                crate::config_workbench_ui::CONNECTION_SETTING,
                Value::Text("empty".into()),
            )
            .unwrap();
        s.open_configurator().unwrap();
        assert!(s.tick_favourite_libraries().is_err(), "none named");
        s.settings
            .set(
                cp::FAVOURITE_LIBRARIES_SETTING,
                Value::Text("Schematic, Nonsense".into()),
            )
            .unwrap();
        assert_eq!(s.favourite_libraries(), ["Schematic"]);
        s.tick_favourite_libraries().unwrap();
        let imports = s.config_workbench.as_ref().unwrap().imports.clone();
        let expected = seized_core::config_model::with_dependencies(
            s.config_doc().unwrap(),
            &["Schematic".into()],
        );
        assert!(imports.contains(&"Schematic".to_string()));
        assert!(expected.iter().all(|l| imports.contains(l)));
    }

    #[test]
    fn exit_asks_only_when_the_preference_says_so() {
        // ECA-020 AC: with the confirmation off, closing exits without a prompt.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        assert!(!s.close_now(), "nothing asked");
        s.exit_requested = true;
        assert!(!s.close_now());
        assert!(matches!(s.dialog, Some(Dialog::ConfirmExit)));
        s.dialog = None;
        s.exit_confirmed = true;
        s.exit_requested = true;
        assert!(s.close_now(), "confirmed");
        s.exit_confirmed = false;
        s.settings
            .set(cp::EXIT_CONFIRMATION_SETTING, Value::Bool(false))
            .unwrap();
        s.exit_requested = true;
        assert!(s.close_now());
        assert!(s.dialog.is_none(), "no prompt");
    }

    #[test]
    fn exit_asks_about_a_model_not_saved_whatever_the_preference() {
        let tmp = tempfile::tempdir().unwrap();
        let model = tmp.path().join("m.sscm");
        let mut s = test_state(tmp.path());
        s.set_setting(cp::EXIT_CONFIRMATION_SETTING, Value::Bool(false))
            .unwrap();
        s.open_configurator().unwrap();
        s.switch_model(&model, false).unwrap();
        s.add_feeder_sample().unwrap();
        s.exit_requested = true;
        assert!(!s.close_now());
        assert!(matches!(s.dialog, Some(Dialog::ConfirmExit)));
        let mut h = egui_kittest::Harness::builder().build_ui_state(
            |ui: &mut egui::Ui, s: &mut crate::actions::tests::Checked| {
                s.exit_ui(ui);
            },
            s,
        );
        h.run();
        use egui_kittest::kittest::Queryable as _;
        h.get_by_label("Save and exit").click();
        h.step();
        assert!(h.state().exit_confirmed);
        assert!(!h.state_mut().config_model_dirty());
        assert!(h.state_mut().close_now());
    }

    #[test]
    fn messages_go_to_the_log_file_in_the_layout_and_roll_over() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let file = tmp.path().join("logs").join("config.log");
        s.settings
            .set(
                cp::LOG_FILE_SETTING,
                Value::Text(file.display().to_string()),
            )
            .unwrap();
        s.settings
            .set(cp::LOG_LAYOUT_SETTING, Value::Text("<%c> %m".into()))
            .unwrap();
        s.log_to_sinks("seized.SchematicGenerator", "Cannot find parameter X");
        assert_eq!(
            std::fs::read_to_string(&file).unwrap(),
            "<SchematicGenerator> Cannot find parameter X\n"
        );
        // A full file moves to .1.
        s.settings
            .set(cp::LOG_MAX_KB_SETTING, Value::Int(1))
            .unwrap();
        for _ in 0..40 {
            s.log_to_sinks("Generator", "a line of about thirty bytes");
        }
        assert!(tmp.path().join("logs").join("config.log.1").exists());
        assert!(std::fs::metadata(&file).unwrap().len() <= 1024);
        // Text that is no colour is refused.
        s.settings
            .set(cp::ERROR_COLOUR_SETTING, Value::Text("nonsense".into()))
            .unwrap_err();
        assert_eq!(s.config_error_colour(), Color32::from_rgb(255, 150, 150));
    }
}
