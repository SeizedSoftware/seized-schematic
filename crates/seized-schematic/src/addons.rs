//! Add-ons (ADR-0096; API-005, UI-054, AUTO-055): folders whose `addon.toml` descriptor
//! lists the plugins and scripts they bring. Registering loads them all; unregistering
//! unloads them. The add-ons shipped with the program and those in a company folder are
//! registered at start when they are new or newer than the version registered last
//! (ADR-0220).

use std::path::{Path, PathBuf};

use seized_core::action::{ActionDef, ActionError, Param};
use seized_core::value::Value;
use seized_store::system_log::{Severity, modules};
use serde::Deserialize;

use crate::state::AppState;

/// The descriptor's file name in an add-on folder.
pub const DESCRIPTOR: &str = "addon.toml";

/// The indexed user setting listing the registered add-ons' descriptors.
pub const REGISTERED_SETTING: &str = "user.addons.registered";

/// The indexed user setting listing the add-ons the manager shows, registered or not, each
/// as the version last registered, a tab and the descriptor's path.
pub const LISTED_SETTING: &str = "user.addons.listed";

/// The folder of the add-ons shipped with the program, beside its executable.
pub const VENDOR_DIR: &str = "addons";

/// The company setting naming the folder scanned at start (UI-054).
pub const AUTO_DIR_SETTING: &str = "company.addons.auto_dir";

/// An add-on's descriptor.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Descriptor {
    pub name: String,
    #[serde(default)]
    pub vendor: String,
    #[serde(default)]
    pub version: String,
    /// Plugin files, relative to the add-on folder.
    #[serde(default)]
    pub plugins: Vec<String>,
    /// Script files, relative to the add-on folder.
    #[serde(default)]
    pub scripts: Vec<String>,
}

impl Descriptor {
    pub fn read(file: &Path) -> Result<Descriptor, String> {
        let text = std::fs::read_to_string(file).map_err(|e| format!("{}: {e}", file.display()))?;
        toml::from_str(&text).map_err(|e| format!("{}: {e}", file.display()))
    }
}

/// The descriptor file of `path` (an add-on folder) or `install_file` (API-005: the two are
/// alternatives).
pub fn descriptor_file(path: Option<&str>, install_file: Option<&str>) -> Result<PathBuf, String> {
    match (path, install_file) {
        (Some(dir), None) => Ok(Path::new(dir).join(DESCRIPTOR)),
        (None, Some(file)) => Ok(PathBuf::from(file)),
        _ => Err("give path or installFile".into()),
    }
}

/// An add-on of the manager's list.
#[derive(Debug, Clone, PartialEq)]
pub struct Listed {
    pub file: PathBuf,
    /// The version last registered.
    pub version: String,
}

fn folder_of(file: &Path) -> &Path {
    file.parent().unwrap_or(Path::new("."))
}

impl AppState {
    /// The registered add-ons' descriptor files.
    pub fn registered_addons(&self) -> Vec<PathBuf> {
        self.settings
            .values(REGISTERED_SETTING)
            .unwrap_or_default()
            .iter()
            .filter_map(|v| v.as_text().filter(|t| !t.is_empty()).map(PathBuf::from))
            .collect()
    }

    /// The add-ons the manager lists.
    pub fn listed_addons(&self) -> Vec<Listed> {
        self.settings
            .values(LISTED_SETTING)
            .unwrap_or_default()
            .iter()
            .filter_map(|v| {
                let (version, file) = v.as_text()?.split_once('\t')?;
                Some(Listed {
                    file: file.into(),
                    version: version.into(),
                })
            })
            .collect()
    }

    /// Whether `file` describes an add-on shipped with the program.
    pub fn is_vendor_addon(&self, file: &Path) -> bool {
        file.starts_with(&self.vendor_addons_dir)
    }

    fn store_addons(&mut self, files: &[PathBuf]) -> Result<(), String> {
        let values = files
            .iter()
            .map(|f| Value::Text(f.display().to_string()))
            .collect();
        self.settings
            .set_values(REGISTERED_SETTING, values)
            .map_err(|e| e.to_string())?;
        self.persist_settings(false)
    }

    fn store_listed(&mut self, listed: &[Listed]) -> Result<(), String> {
        let values = listed
            .iter()
            .map(|l| Value::Text(format!("{}\t{}", l.version, l.file.display())))
            .collect();
        self.settings
            .set_values(LISTED_SETTING, values)
            .map_err(|e| e.to_string())?;
        self.persist_settings(false)
    }

    /// Takes an add-on off the manager's list (UI-054): only one that is not registered and
    /// not shipped with the program. Its files stay.
    pub fn delete_addon(&mut self, file: &Path) -> Result<(), String> {
        if self.is_vendor_addon(file) {
            return Err("an add-on shipped with the program cannot be deleted".into());
        }
        if self.registered_addons().iter().any(|f| f == file) {
            return Err("unregister the add-on first".into());
        }
        let mut listed = self.listed_addons();
        listed.retain(|l| l.file != file);
        self.store_listed(&listed)
    }

    /// Registers the add-on described by `file` (API-005): its plugins and scripts loaded,
    /// and listed as registered. Registered again, it is loaded afresh.
    pub fn register_addon(&mut self, file: &Path) -> Result<Descriptor, String> {
        let d = Descriptor::read(file)?;
        let file = std::path::absolute(file).map_err(|e| e.to_string())?;
        if self.registered_addons().contains(&file) {
            self.unload_addon_parts(&file, &d);
        }
        let dir = folder_of(&file).to_path_buf();
        let loaded = d
            .plugins
            .iter()
            .try_for_each(|p| self.load_plugin(&dir.join(p)))
            .and_then(|()| {
                d.scripts
                    .iter()
                    .try_for_each(|s| self.load_script(&dir.join(s), true))
            });
        // All or nothing: what loaded before the failure goes again.
        if let Err(e) = loaded {
            self.unload_addon_parts(&file, &d);
            return Err(e);
        }
        let mut files = self.registered_addons();
        if !files.contains(&file) {
            files.push(file.clone());
        }
        self.store_addons(&files)?;
        let mut listed = self.listed_addons();
        let version = d.version.replace('\t', " ");
        match listed.iter_mut().find(|l| l.file == file) {
            Some(l) => l.version = version,
            None => listed.push(Listed { file, version }),
        }
        self.store_listed(&listed)?;
        Ok(d)
    }

    fn unload_addon_parts(&mut self, file: &Path, d: &Descriptor) {
        let dir = folder_of(file);
        for p in &d.plugins {
            let title = Path::new(p)
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default();
            if let Err(e) = self.unload_plugin(&title, true) {
                self.log_message(modules::PLUGINS, 6, Severity::Note, &e, None);
            }
        }
        for s in &d.scripts {
            if let Err(e) = self.unload_script(&dir.join(s)) {
                self.log_message(modules::PLUGINS, 6, Severity::Note, &e, None);
            }
        }
    }

    /// Unregisters the add-on described by `file`: its plugins and scripts unloaded. It
    /// stays on the manager's list.
    pub fn unregister_addon(&mut self, file: &Path) -> Result<(), String> {
        let file = std::path::absolute(file).map_err(|e| e.to_string())?;
        let mut files = self.registered_addons();
        if !files.contains(&file) {
            return Err(format!("{} is not registered", file.display()));
        }
        let d = Descriptor::read(&file)?;
        self.unload_addon_parts(&file, &d);
        files.retain(|f| *f != file);
        self.store_addons(&files)
    }

    /// Registers the add-ons shipped with the program and those in the company's add-on
    /// folder (UI-054: each subfolder with a descriptor) that are not listed yet or newer
    /// than listed. One the user unregistered stays so until a newer version comes.
    /// Failures go to the system messages.
    pub fn register_new_addons(&mut self) {
        let mut dirs = vec![self.vendor_addons_dir.clone()];
        let company = self.settings.text(AUTO_DIR_SETTING).to_string();
        if !company.trim().is_empty() {
            let vars = seized_store::settings_store::program_path_vars(
                &self.config,
                &self.settings,
                self.env.as_ref(),
            );
            match vars.expand(&company) {
                Ok(d) => dirs.push(PathBuf::from(d)),
                Err(e) => {
                    let e = e.to_string();
                    self.log_message(modules::PLUGINS, 7, Severity::Warning, &e, None);
                }
            }
        }
        for file in dirs.iter().flat_map(|d| descriptors_in(d)) {
            if let Err(e) = self.register_when_newer(&file) {
                self.log_message(modules::PLUGINS, 7, Severity::Warning, &e, None);
            }
        }
    }

    fn register_when_newer(&mut self, file: &Path) -> Result<(), String> {
        let file = std::path::absolute(file).map_err(|e| e.to_string())?;
        let listed = self.listed_addons().into_iter().find(|l| l.file == file);
        // Registered before the list was kept: nothing says it is newer.
        if listed.is_none() && self.registered_addons().contains(&file) {
            return Ok(());
        }
        if let Some(l) = listed {
            let version = Descriptor::read(&file)?.version;
            if seized_core::config_formula::natural_cmp(&version, &l.version).is_le() {
                return Ok(());
            }
        }
        self.register_addon(&file).map(drop)
    }
}

/// The descriptors of the add-ons in the subfolders of `dir`, sorted.
fn descriptors_in(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut found: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|e| e.path().join(DESCRIPTOR))
        .filter(|f| f.is_file())
        .collect();
    found.sort();
    found
}

/// The add-on list of the plug-in manager (UI-054): each add-on with a Registered checkbox
/// and Delete, and New add-on….
pub fn list_ui(
    state: &mut AppState,
    ui: &mut eframe::egui::Ui,
    i: &crate::i18n::I18n,
) -> Result<(), String> {
    use eframe::egui;
    ui.strong(i.tr("Add-ons"));
    let registered = state.registered_addons();
    let mut files: Vec<PathBuf> = state.listed_addons().into_iter().map(|l| l.file).collect();
    files.extend(
        registered
            .iter()
            .filter(|f| !files.contains(f))
            .cloned()
            .collect::<Vec<_>>(),
    );
    if files.is_empty() {
        ui.weak(i.tr("No add-on is listed."));
    }
    let mut toggle = None;
    let mut delete = None;
    egui::Grid::new("addons").striped(true).show(ui, |ui| {
        if !files.is_empty() {
            for h in ["Registered", "Add-on", "Vendor", "Version", "Origin", ""] {
                ui.strong(i.tr(h));
            }
            ui.end_row();
        }
        for file in &files {
            let is_registered = registered.contains(file);
            let vendor = state.is_vendor_addon(file);
            if ui.checkbox(&mut is_registered.clone(), "").changed() {
                toggle = Some((file.clone(), !is_registered));
            }
            match Descriptor::read(file) {
                Ok(d) => {
                    ui.label(&d.name).on_hover_text(file.display().to_string());
                    ui.label(&d.vendor);
                    ui.label(&d.version);
                }
                Err(e) => {
                    ui.label(file.display().to_string());
                    ui.colored_label(ui.visuals().error_fg_color, e);
                    ui.label("");
                }
            }
            ui.label(i.tr(if vendor {
                "Shipped with the program"
            } else {
                "User"
            }));
            let hint =
                i.tr("Only add-ons that are not registered and not shipped with the program");
            if ui
                .add_enabled(!is_registered && !vendor, egui::Button::new(i.tr("Delete")))
                .on_disabled_hover_text(hint)
                .clicked()
            {
                delete = Some(file.clone());
            }
            ui.end_row();
        }
    });
    let new = ui
        .button(i.tr("New add-on…"))
        .on_hover_text(i.tr("Register an add-on from its descriptor file"))
        .clicked();
    if let Some((file, on)) = toggle {
        if on {
            state.register_addon(&file).map(drop)
        } else {
            state.unregister_addon(&file)
        }
    } else if let Some(file) = delete {
        state.delete_addon(&file)
    } else if new
        && let Some(file) = state
            .picker
            .open_file(&state.projects_dir, crate::picker::FileKind::Addon)
    {
        state.register_addon(&file).map(drop)
    } else {
        Ok(())
    }
}

/// RegisterAddon and UnregisterAddon (API-005, AUTO-055).
pub fn register(r: &mut seized_core::action::ActionRegistry<AppState>) {
    const ADDON: &[Param] = &[
        Param::optional("path", "The add-on folder", ""),
        Param::optional("installFile", "The add-on's descriptor file", ""),
    ];
    fn file(c: &seized_core::action::ActionContext) -> Result<PathBuf, ActionError> {
        let given = |k: &str| c.get(k).filter(|v| !v.is_empty());
        descriptor_file(given("path"), given("installFile")).map_err(ActionError::InvalidArgument)
    }
    r.register(
        ActionDef::new(
            "RegisterAddon",
            "Register add-on",
            "Register an add-on: the plug-ins and scripts its descriptor lists are loaded",
        )
        .params(ADDON)
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, c| {
            let f = file(c)?;
            s.register_addon(&f).map(drop).map_err(ActionError::Failed)
        },
    );
    r.register(
        ActionDef::new(
            "UnregisterAddon",
            "Unregister add-on",
            "Unregister an add-on: its plug-ins and scripts are unloaded",
        )
        .params(ADDON)
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, c| {
            let f = file(c)?;
            s.unregister_addon(&f).map_err(ActionError::Failed)
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::action::{ActionContext, Channel};

    fn addon(dir: &Path) -> PathBuf {
        crate::plugins::tests::sample_plugin(dir, 1, 0);
        std::fs::write(
            dir.join("tools.rhai"),
            "/// @action AddonScript\nfn run_it() { }\n",
        )
        .unwrap();
        let file = dir.join(DESCRIPTOR);
        std::fs::write(
            &file,
            "name = \"Acme tools\"\nvendor = \"Acme\"\nversion = \"1.0\"\n\
             plugins = [\"Acme.SeizedPlugin.Hello.wasm\"]\nscripts = [\"tools.rhai\"]\n",
        )
        .unwrap();
        file
    }

    #[test]
    fn an_addon_registers_by_folder_or_descriptor_and_unregisters() {
        // API-005 acceptance: by folder and by descriptor the same; unregistering removes
        // its contributions.
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("acme");
        std::fs::create_dir_all(&dir).unwrap();
        let file = addon(&dir);
        let mut s = test_state(tmp.path());
        let mut c = ActionContext::from([("path", dir.to_str().unwrap())]);
        s.run_action(Some(Channel::CommandLine), "RegisterAddon", &mut c)
            .unwrap();
        assert!(s.actions.get("PluginHello").is_some());
        assert!(s.actions.get("AddonScript").is_some());
        assert_eq!(s.registered_addons(), std::slice::from_ref(&file));
        let mut c = ActionContext::from([("installFile", file.to_str().unwrap())]);
        s.run_action(Some(Channel::CommandLine), "RegisterAddon", &mut c)
            .unwrap();
        assert_eq!(
            s.registered_addons(),
            std::slice::from_ref(&file),
            "the same add-on"
        );
        assert_eq!(s.plugins.len(), 1);
        s.run_action(Some(Channel::CommandLine), "UnregisterAddon", &mut c)
            .unwrap();
        assert!(s.actions.get("PluginHello").is_none());
        assert!(s.actions.get("AddonScript").is_none());
        assert!(s.registered_addons().is_empty());
    }

    #[test]
    fn new_addons_in_the_company_folder_register_at_start() {
        // UI-054 acceptance: a descriptor in the server folder is registered after restart.
        let tmp = tempfile::tempdir().unwrap();
        let server = tmp.path().join("server");
        std::fs::create_dir_all(server.join("acme")).unwrap();
        addon(&server.join("acme"));
        let mut s = test_state(tmp.path());
        s.set_setting(AUTO_DIR_SETTING, Value::Text(server.display().to_string()))
            .unwrap();
        s.register_new_addons();
        assert_eq!(s.registered_addons().len(), 1);
        assert!(s.actions.get("PluginHello").is_some());
        // Already registered: left alone.
        s.register_new_addons();
        assert_eq!(s.plugins.len(), 1);
    }

    #[test]
    fn the_manager_keeps_unregistered_addons_until_they_are_deleted() {
        // UI-054: the Registered checkbox, Delete only for unregistered add-ons not shipped
        // with the program, and new or newer ones registered at start.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.vendor_addons_dir = tmp.path().join("program");
        let shipped_dir = s.vendor_addons_dir.join("acme");
        std::fs::create_dir_all(&shipped_dir).unwrap();
        let shipped = addon(&shipped_dir);
        s.register_new_addons();
        assert_eq!(s.registered_addons(), std::slice::from_ref(&shipped));
        s.unregister_addon(&shipped).unwrap();
        assert_eq!(s.listed_addons()[0].file, shipped);
        assert!(
            s.delete_addon(&shipped).is_err(),
            "shipped with the program"
        );
        // Unregistered by the user: only a newer version registers again.
        s.register_new_addons();
        assert!(s.registered_addons().is_empty());
        let text = std::fs::read_to_string(&shipped).unwrap();
        std::fs::write(&shipped, text.replace("1.0", "1.10")).unwrap();
        s.register_new_addons();
        assert_eq!(s.registered_addons().len(), 1);
        assert_eq!(s.listed_addons()[0].version, "1.10");
        s.unregister_addon(&shipped).unwrap();
        // A user's own.
        let own_dir = tmp.path().join("own");
        std::fs::create_dir_all(&own_dir).unwrap();
        let own = addon(&own_dir);
        s.register_addon(&own).unwrap();
        assert!(s.delete_addon(&own).is_err(), "registered");
        s.unregister_addon(&own).unwrap();
        s.delete_addon(&own).unwrap();
        assert_eq!(s.listed_addons().len(), 1);
        assert!(own.exists());
    }
}
