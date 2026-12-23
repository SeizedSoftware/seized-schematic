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
const RESOURCE_FOLDERS: [&str; 2] = ["user.configurator.resource_root", cp::NOTES_FOLDER_SETTING];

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

    /// The folder choosing a note's document starts in (ECA-024).
    pub fn notes_folder(&self) -> PathBuf {
        self.resolve_resource_path(&self.settings.text(cp::NOTES_FOLDER_SETTING))
            .unwrap_or_else(|_| self.config_base_dir())
    }

    /// The background of an invalid field in every configurator editor (ECA-022).
    pub fn config_error_colour(&self) -> Color32 {
        self.colour_setting(cp::ERROR_COLOUR_SETTING)
    }

    /// The background of a field with a warning (ECA-022).
    pub fn config_warning_colour(&self) -> Color32 {
        self.colour_setting(cp::WARNING_COLOUR_SETTING)
    }

    fn colour_setting(&self, path: &str) -> Color32 {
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
    /// confirmed or the preferences do not ask; otherwise the confirmation opens.
    pub fn close_now(&mut self) -> bool {
        if !self.exit_requested {
            return false;
        }
        if self.exit_confirmed || !self.settings.bool(cp::EXIT_CONFIRMATION_SETTING) {
            return true;
        }
        self.exit_requested = false;
        self.dialog = Some(Dialog::ConfirmExit);
        false
    }

    /// Writes one configurator message to the log file of the preferences (ECA-032), laid
    /// out by their pattern; a full file is moved to `.1` first. Failures go to the system
    /// log, never to the caller: logging must not stop the work it records.
    pub(crate) fn log_to_file(&mut self, component: &str, message: &str) {
        let file = self.settings.text(cp::LOG_FILE_SETTING);
        if file.trim().is_empty() {
            return;
        }
        let path = match self.project_path_vars().expand(file.trim()) {
            Ok(p) => PathBuf::from(p),
            Err(e) => return self.report_error(format!("Log file: {e}")),
        };
        let line = cp::log_line(
            &self.settings.text(cp::LOG_LAYOUT_SETTING),
            seized_core::support::now(),
            component,
            message,
        );
        let max = u64::try_from(self.settings.int(cp::LOG_MAX_KB_SETTING)).unwrap_or(0) * 1024;
        if let Err(e) = append(&path, &line, max) {
            self.report_error(format!("Log file {}: {e}", path.display()));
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
        s.log_to_file("seized.SchematicGenerator", "Cannot find parameter X");
        assert_eq!(
            std::fs::read_to_string(&file).unwrap(),
            "<SchematicGenerator> Cannot find parameter X\n"
        );
        // A full file moves to .1.
        s.settings
            .set(cp::LOG_MAX_KB_SETTING, Value::Int(1))
            .unwrap();
        for _ in 0..40 {
            s.log_to_file("Generator", "a line of about thirty bytes");
        }
        assert!(tmp.path().join("logs").join("config.log.1").exists());
        assert!(std::fs::metadata(&file).unwrap().len() <= 1024);
        // The colours fall back to the default when the text is no colour.
        s.settings
            .set(cp::ERROR_COLOUR_SETTING, Value::Text("nonsense".into()))
            .unwrap();
        assert_eq!(s.config_error_colour(), Color32::from_rgb(255, 150, 150));
    }
}
