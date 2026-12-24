//! Settings stores on disk (T0.5, ADR-0005; spec UI-055, UI-044, SYS-006).
//!
//! Company, workstation and user settings live in TOML files under the configuration
//! directory; project settings live in the project database.

use std::fs;
use std::path::{Path, PathBuf};

use seized_core::settings::{Layer, LayerValues, PathVars, Settings};
use seized_core::value::Value;

use crate::ProjectDb;
use crate::project_file::Environment;

/// Environment variable that overrides the configuration root (shared/server setups, tests).
pub const CONFIG_DIR_ENV: &str = "SEIZED_CONFIG_DIR";

/// Where the company, station and user stores live.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigDirs {
    pub root: PathBuf,
    /// What `$(DOCUMENTS)` stands for instead of the user's documents folder: a test's own
    /// folder, so the master data folders it defaults to are never the real ones.
    pub documents: Option<PathBuf>,
}

impl ConfigDirs {
    /// `$SEIZED_CONFIG_DIR`, else the OS configuration directory + `seized`.
    pub fn system() -> Self {
        let root = std::env::var_os(CONFIG_DIR_ENV)
            .map(PathBuf::from)
            .or_else(|| directories::BaseDirs::new().map(|b| b.config_dir().join("seized")))
            .unwrap_or_else(|| PathBuf::from(".seized"));
        Self {
            root,
            documents: None,
        }
    }

    pub fn at(root: impl Into<PathBuf>) -> Self {
        Self {
            root: root.into(),
            documents: None,
        }
    }

    /// These folders with `$(DOCUMENTS)` standing for `documents`.
    pub fn with_documents(mut self, documents: impl Into<PathBuf>) -> Self {
        self.documents = Some(documents.into());
        self
    }

    /// File of a non-project layer for the given owner name (company/host/user).
    pub fn layer_file(&self, layer: Layer, owner: &str) -> PathBuf {
        self.root
            .join(layer.key())
            .join(format!("{}.toml", sanitize(owner)))
    }
}

fn sanitize(name: &str) -> String {
    let s: String = name
        .chars()
        .map(|c| {
            if matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') || c.is_control() {
                '_'
            } else {
                c
            }
        })
        .collect();
    if s.trim().is_empty() {
        "default".into()
    } else {
        s
    }
}

#[derive(Debug)]
pub enum SettingsIoError {
    Io(PathBuf, std::io::Error),
    Parse(PathBuf, String),
}

impl std::fmt::Display for SettingsIoError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SettingsIoError::Io(p, e) => write!(f, "{}: {e}", p.display()),
            SettingsIoError::Parse(p, e) => write!(f, "{}: {e}", p.display()),
        }
    }
}

impl std::error::Error for SettingsIoError {}

fn to_toml(v: &Value) -> Option<toml::Value> {
    Some(match v {
        Value::Text(s) => toml::Value::String(s.clone()),
        Value::Int(i) => toml::Value::Integer(*i),
        Value::Dec(d) => toml::Value::Float(*d),
        Value::Bool(b) => toml::Value::Boolean(*b),
        _ => return None,
    })
}

fn from_toml(v: &toml::Value) -> Option<Value> {
    Some(match v {
        toml::Value::String(s) => Value::Text(s.clone()),
        toml::Value::Integer(i) => Value::Int(*i),
        toml::Value::Float(f) => Value::Dec(*f),
        toml::Value::Boolean(b) => Value::Bool(*b),
        _ => return None,
    })
}

/// Serializes layer values as `[settings]` with quoted dotted keys.
pub fn layer_to_toml(values: &LayerValues) -> String {
    let mut table = toml::map::Map::new();
    for (k, v) in values {
        if let Some(t) = to_toml(v) {
            table.insert(k.clone(), t);
        }
    }
    let mut root = toml::map::Map::new();
    root.insert("settings".into(), toml::Value::Table(table));
    toml::to_string_pretty(&toml::Value::Table(root)).expect("settings serialize")
}

pub fn layer_from_toml(text: &str) -> Result<LayerValues, String> {
    let root: toml::Table = toml::from_str(text).map_err(|e| e.to_string())?;
    let mut out = LayerValues::new();
    if let Some(toml::Value::Table(t)) = root.get("settings") {
        for (k, v) in t {
            if let Some(v) = from_toml(v) {
                out.insert(k.clone(), v);
            }
        }
    }
    Ok(out)
}

/// Reads a layer file; a missing file is an empty layer.
pub fn read_layer_file(path: &Path) -> Result<LayerValues, SettingsIoError> {
    match fs::read_to_string(path) {
        Ok(text) => layer_from_toml(&text).map_err(|e| SettingsIoError::Parse(path.into(), e)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(LayerValues::new()),
        Err(e) => Err(SettingsIoError::Io(path.into(), e)),
    }
}

/// Writes a layer file atomically (write temp, then rename).
pub fn write_layer_file(path: &Path, values: &LayerValues) -> Result<(), SettingsIoError> {
    let io = |e| SettingsIoError::Io(path.into(), e);
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(io)?;
    }
    let tmp = path.with_extension("toml.tmp");
    fs::write(&tmp, layer_to_toml(values)).map_err(io)?;
    fs::rename(&tmp, path).map_err(io)
}

/// Owner name of each file-based layer.
fn owner(layer: Layer, settings: &Settings, env: &dyn Environment) -> String {
    match layer {
        Layer::Company => settings.text("company.name"),
        Layer::Station => env.host(),
        Layer::User => env.user(),
        Layer::Project => String::new(),
    }
}

/// The defaults file of the installation `program` (an executable) lies in (ADR-0226): beside
/// the programs, shared by the desktop and the command-line tool.
pub fn installation_defaults_file(program: &Path) -> PathBuf {
    program.with_file_name("seized-schematic.defaults.toml")
}

/// Makes the values of installation defaults file `path` the settings' defaults. Without the
/// file, the program's own stay. Returns warnings.
pub fn load_installation_defaults(settings: &mut Settings, path: &Path) -> Vec<String> {
    match read_layer_file(path) {
        Ok(values) => values
            .into_iter()
            .filter_map(|(k, v)| {
                let e = settings.set_default(&k, v).err()?;
                Some(format!("{}: {k}: {e}", path.display()))
            })
            .collect(),
        Err(e) => vec![e.to_string()],
    }
}

/// Loads the installation's defaults and the company, station and user stores. Returns
/// warnings (bad files, dropped keys).
pub fn load_file_layers(
    settings: &mut Settings,
    dirs: &ConfigDirs,
    env: &dyn Environment,
) -> Vec<String> {
    let mut warnings = std::env::current_exe()
        .map(|exe| load_installation_defaults(settings, &installation_defaults_file(&exe)))
        .unwrap_or_default();
    // Company first: its name is itself a company setting stored under the default name.
    for layer in [Layer::Company, Layer::Station, Layer::User] {
        let path = dirs.layer_file(layer, &owner(layer, settings, env));
        match read_layer_file(&path) {
            Ok(values) => {
                for k in settings.load_layer(layer, values) {
                    warnings.push(format!(
                        "{}: ignored unknown or invalid setting '{k}'",
                        path.display()
                    ));
                }
            }
            Err(e) => warnings.push(e.to_string()),
        }
    }
    warnings
}

/// Saves every dirty file-based layer.
pub fn save_file_layers(
    settings: &mut Settings,
    dirs: &ConfigDirs,
    env: &dyn Environment,
) -> Result<(), SettingsIoError> {
    for layer in [Layer::Company, Layer::Station, Layer::User] {
        if settings.is_dirty(layer) {
            let path = dirs.layer_file(layer, &owner(layer, settings, env));
            write_layer_file(&path, &settings.layer_values(layer))?;
            settings.mark_saved(layer);
        }
    }
    Ok(())
}

/// Serializes the current values (defaults included) of the given settings (UI-044 export).
pub fn export_values(settings: &Settings, paths: &[&str]) -> LayerValues {
    paths
        .iter()
        .filter_map(|p| Some((p.to_string(), settings.get(p).ok()?.clone())))
        .collect()
}

/// Writes an export file. With `extend`, values already in the file are kept and the new
/// ones added or replaced; otherwise the file is overwritten (UI-044).
pub fn write_export(
    path: &Path,
    values: &LayerValues,
    extend: bool,
) -> Result<(), SettingsIoError> {
    let mut all = if extend {
        read_layer_file(path)?
    } else {
        LayerValues::new()
    };
    all.extend(values.clone());
    write_layer_file(path, &all)
}

/// The settings an export of everything takes (HLIB-065): every setting with a page in the
/// dialog, project settings only with a project, never the interface language.
pub fn exportable(settings: &Settings, with_project: bool) -> Vec<&'static str> {
    settings
        .registry
        .iter()
        .filter(|d| !d.is_hidden() && d.path != LANGUAGE)
        .filter(|d| with_project || d.layer != Layer::Project)
        .map(|d| d.path)
        .collect()
}

/// User settings without a page in the dialog that an export takes only when chosen
/// (UI-044: other settings areas), by the area's name. What only this computer or session
/// means something to (recent files, loaded plugins, remembered passwords) is in none.
pub const OTHER_AREAS: &[(&str, &[&str])] = &[
    ("Dialog memory", &["user.tables"]),
    (
        "Current workspace",
        &["user.workspace.last", "user.workspace.flyouts"],
    ),
    (
        "Ribbon",
        &["user.ribbon.customization", "user.ribbon.minimized"],
    ),
    ("Keyboard shortcuts", &["user.keys.overrides"]),
    ("Filters", &["user.filter.pages", "user.messages.filter"]),
    (
        "Tree and list configurations",
        &[
            "user.navigator.columns",
            seized_core::device_tree::FORMAT_SETTING,
            "user.table_edit.scheme",
            "user.plug_editor.columns",
            "user.plug_editor.column_scheme",
            "user.topology.pattern_columns",
            "user.topology.pattern_column_scheme",
            "user.connection_points.columns",
            "user.connection_points.column_scheme",
        ],
    ),
    (
        "Property configuration",
        &[
            seized_core::function::TABLE_SETTING,
            "user.properties.function_table_scheme",
        ],
    ),
    (
        "Favorites",
        &[
            "user.insert_center.favorites",
            "user.insert_center.favorite_parts",
            "user.insert_center.scheme",
        ],
    ),
    (
        "Change of standard",
        &[
            "user.standard_change.master_data",
            "user.standard_change.schemes",
        ],
    ),
];

/// Whether setting `d` lies on page `node` of the settings dialog or a page below it.
pub fn is_below(d: &seized_core::settings::SettingDef, node: &str) -> bool {
    !d.is_hidden()
        && d.page_path()
            .strip_prefix(node)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

/// The settings an export of page `node` and its lower pages takes (UI-044), with the chosen
/// areas of [`OTHER_AREAS`].
pub fn exportable_below(settings: &Settings, node: &str, other: &[&str]) -> Vec<&'static str> {
    settings
        .registry
        .iter()
        .filter(|d| is_below(d, node) && d.path != LANGUAGE)
        .map(|d| d.path)
        .chain(
            OTHER_AREAS
                .iter()
                .filter(|(area, _)| other.contains(area))
                .flat_map(|(_, paths)| paths.iter().copied()),
        )
        .collect()
}

/// The interface language, which settings exchange leaves alone (HLIB-065).
pub const LANGUAGE: &str = "user.gui.language";

/// Applies an import file (UI-044, HLIB-065), or with `only` those of its settings. With `backup`, the current values of the
/// settings the file holds are first written there, an import file of its own. The
/// interface language in a file is left out. Returns (applied count, rejected keys with
/// reasons).
pub fn import_into(
    settings: &mut Settings,
    path: &Path,
    allow_project: bool,
    only: Option<&[&str]>,
    backup: Option<&Path>,
) -> Result<(usize, Vec<String>), SettingsIoError> {
    let mut values = read_layer_file(path)?;
    values.remove(LANGUAGE);
    if let Some(only) = only {
        values.retain(|k, _| only.contains(&k.as_str()));
    }
    if let Some(b) = backup {
        let keys: Vec<&str> = values.keys().map(String::as_str).collect();
        write_layer_file(b, &export_values(settings, &keys))?;
    }
    let mut applied = 0;
    let mut rejected = Vec::new();
    for (k, v) in values {
        let is_project = settings
            .registry
            .get(&k)
            .is_some_and(|d| d.layer == Layer::Project);
        if is_project && !allow_project {
            rejected.push(format!("{k}: needs an open, writable project"));
            continue;
        }
        match settings.set(&k, v) {
            Ok(()) => applied += 1,
            Err(e) => rejected.push(e.to_string()),
        }
    }
    Ok((applied, rejected))
}

/// Loads the project layer from the project database.
pub fn load_project_layer(settings: &mut Settings, db: &ProjectDb) -> Vec<String> {
    settings.load_layer(Layer::Project, read_project_layer(db))
}

/// The project layer stored in the project database; empty when it has none that reads.
pub fn read_project_layer(db: &ProjectDb) -> LayerValues {
    db.setting(crate::project_data::SETTINGS_ROW)
        .ok()
        .flatten()
        .and_then(|t| layer_from_toml(&t).ok())
        .unwrap_or_default()
}

/// Changes the project layer stored in `db` by `f` (a project not open: ADR-0098 clears a
/// subproject's working sections).
pub fn edit_project_layer(
    db: &mut ProjectDb,
    now: i64,
    f: impl FnOnce(&mut LayerValues),
) -> crate::Result<()> {
    let mut values = read_project_layer(db);
    f(&mut values);
    crate::project_data::write_row(
        db,
        crate::project_data::SETTINGS_ROW,
        &layer_to_toml(&values),
        now,
    )
}

/// Saves the project layer into the project database; settings whose value changed are
/// dated `now` (PRJ-013).
pub fn save_project_layer(
    settings: &mut Settings,
    db: &mut ProjectDb,
    now: i64,
) -> crate::Result<()> {
    let text = layer_to_toml(&settings.layer_values(Layer::Project));
    crate::project_data::write_row(db, crate::project_data::SETTINGS_ROW, &text, now)?;
    settings.mark_saved(Layer::Project);
    Ok(())
}

/// Program path variables (UI-038): configuration folders, documents, date/time.
pub fn program_path_vars(
    dirs: &ConfigDirs,
    settings: &Settings,
    env: &dyn Environment,
) -> PathVars {
    let mut v = PathVars::new();
    let s = |p: &Path| p.display().to_string();
    v.set("CONFIG", s(&dirs.root))
        .set("COMPANY_CONFIG", s(&dirs.root.join("company")))
        .set("STATION_CONFIG", s(&dirs.root.join("station")))
        .set("USER_CONFIG", s(&dirs.root.join("user")))
        .set("USER", env.user())
        .set("COMPANY", settings.text("company.name"))
        .set_clock(env.now());
    let docs = dirs
        .documents
        .clone()
        .or_else(|| {
            directories::UserDirs::new().and_then(|u| u.document_dir().map(Path::to_path_buf))
        })
        .or_else(std::env::home_dir)
        .unwrap_or_else(|| PathBuf::from("."));
    v.set("DOCUMENTS", s(&docs));
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        v.set("BIN", s(dir));
    }
    v
}

/// Folder names that indicate a consumer file-synchronisation folder (SYS-006).
const SYNC_MARKERS: &[&str] = &[
    "Dropbox",
    "OneDrive",
    "Google Drive",
    "My Drive",
    "iCloud Drive",
    "iCloudDrive",
    "Nextcloud",
    "ownCloud",
    "Box Sync",
    "pCloud Drive",
    "MEGAsync",
    "Mobile Documents",
];

/// Marker files/folders that sync clients place in the synchronised root.
const SYNC_FILES: &[&str] = &[
    ".dropbox",
    ".dropbox.cache",
    ".sync",
    ".owncloudsync.log",
    ".nextcloudsync.log",
];

/// Returns a warning if `path` lies inside a file-synchronisation folder (SYS-006).
pub fn sync_folder_warning(path: &Path) -> Option<String> {
    for dir in path.ancestors() {
        let name = dir.file_name().map(|n| n.to_string_lossy());
        let marked_by_name = name.as_deref().is_some_and(|n| {
            SYNC_MARKERS
                .iter()
                .any(|m| n.eq_ignore_ascii_case(m) || n.starts_with(&format!("{m} -")))
        });
        let marked_by_file = SYNC_FILES.iter().any(|f| dir.join(f).exists());
        if marked_by_name || marked_by_file {
            return Some(format!(
                "{} is inside a file-synchronisation folder ({}). Sync clients can corrupt projects \
                 that are edited while being synchronised, especially by several people. Prefer a \
                 local drive or a real network share.",
                path.display(),
                dir.display()
            ));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project_file::FixedEnv;
    use seized_core::settings::SettingsRegistry;

    fn env(user: &str) -> FixedEnv {
        FixedEnv {
            user: user.into(),
            host: "wörkstation-测试".into(),
        }
    }

    #[test]
    fn toml_round_trip() {
        let mut v = LayerValues::new();
        v.insert("user.gui.language".into(), Value::Text("de".into()));
        v.insert("user.display.decimals".into(), Value::Int(3));
        v.insert("user.session.restore".into(), Value::Bool(false));
        let text = layer_to_toml(&v);
        assert!(text.contains("[settings]"));
        assert_eq!(layer_from_toml(&text).unwrap(), v);
    }

    #[test]
    fn users_on_one_machine_are_independent_and_follow_the_user() {
        // UI-055 acceptance.
        let tmp = tempfile::tempdir().unwrap();
        let dirs = ConfigDirs::at(tmp.path());
        let mut a = Settings::new(SettingsRegistry::standard());
        load_file_layers(&mut a, &dirs, &env("anna"));
        a.set("user.gui.language", Value::Text("de".into()))
            .unwrap();
        a.set("station.messages_dir", Value::Text("/var/log/op".into()))
            .unwrap();
        save_file_layers(&mut a, &dirs, &env("anna")).unwrap();

        let mut b = Settings::new(SettingsRegistry::standard());
        load_file_layers(&mut b, &dirs, &env("борис"));
        assert_eq!(
            b.text("user.gui.language"),
            "en",
            "other user keeps defaults"
        );
        assert_eq!(
            b.text("station.messages_dir"),
            "/var/log/op",
            "station setting shared"
        );

        let mut a2 = Settings::new(SettingsRegistry::standard());
        load_file_layers(&mut a2, &dirs, &env("anna"));
        assert_eq!(a2.text("user.gui.language"), "de");
        assert!(
            dirs.layer_file(Layer::User, "борис")
                .to_string_lossy()
                .contains("борис")
        );
    }

    #[test]
    fn damaged_file_is_reported_not_fatal() {
        let tmp = tempfile::tempdir().unwrap();
        let dirs = ConfigDirs::at(tmp.path());
        let path = dirs.layer_file(Layer::User, "anna");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, "this is = = not toml").unwrap();
        let mut s = Settings::new(SettingsRegistry::standard());
        let warnings = load_file_layers(&mut s, &dirs, &env("anna"));
        assert_eq!(warnings.len(), 1);
        assert_eq!(s.text("user.gui.language"), "en");
    }

    #[test]
    fn export_extend_and_import_other_account() {
        // UI-044 acceptance: export one area, extend with another, import elsewhere.
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("export.toml");
        let mut a = Settings::new(SettingsRegistry::standard());
        a.set("user.display.length_unit", Value::Text("in".into()))
            .unwrap();
        a.set("user.undo.limit", Value::Int(50)).unwrap();
        write_export(
            &file,
            &export_values(&a, &["user.display.length_unit", "user.display.decimals"]),
            false,
        )
        .unwrap();
        write_export(&file, &export_values(&a, &["user.undo.limit"]), true).unwrap();

        let mut b = Settings::new(SettingsRegistry::standard());
        let (n, rejected) = import_into(&mut b, &file, false, None, None).unwrap();
        assert_eq!((n, rejected.len()), (3, 0));
        assert_eq!(b.text("user.display.length_unit"), "in");
        assert_eq!(b.int("user.undo.limit"), 50);

        write_export(
            &file,
            &export_values(&a, &["project.page.subpage_mode"]),
            false,
        )
        .unwrap();
        let (n, rejected) = import_into(&mut b, &file, false, None, None).unwrap();
        assert_eq!(
            (n, rejected.len()),
            (0, 1),
            "overwritten file; project needs open project"
        );
    }

    #[test]
    fn an_area_goes_with_dialog_memory_and_is_extended_with_shortcuts() {
        // UI-044 AC: a node with its lower pages and dialog memory, then the shortcuts
        // added; another account gets both.
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("User Display.toml");
        let mut a = Settings::new(SettingsRegistry::standard());
        for (k, v) in [
            ("user.display.length_unit", "in"),
            ("user.tables", "memory"),
            ("user.keys.overrides", "keys"),
        ] {
            a.set(k, Value::Text(v.into())).unwrap();
        }
        let first = exportable_below(&a, "User/Display", &["Dialog memory"]);
        assert!(first.contains(&"user.tables") && !first.contains(&"user.keys.overrides"));
        assert!(!first.contains(&"user.undo.limit"), "another area");
        write_export(&file, &export_values(&a, &first), false).unwrap();
        let second = exportable_below(&a, "User/Display/Units", &["Keyboard shortcuts"]);
        write_export(&file, &export_values(&a, &second), true).unwrap();

        let mut b = Settings::new(SettingsRegistry::standard());
        import_into(&mut b, &file, false, None, None).unwrap();
        assert_eq!(b.text("user.display.length_unit"), "in");
        assert_eq!(b.text("user.tables"), "memory");
        assert_eq!(b.text("user.keys.overrides"), "keys");

        // Only one area of a file.
        let mut c = Settings::new(SettingsRegistry::standard());
        let only = exportable_below(&c, "User/Display", &[]);
        import_into(&mut c, &file, false, Some(&only), None).unwrap();
        assert_eq!(c.text("user.display.length_unit"), "in");
        assert_eq!(c.text("user.tables"), "");
    }

    #[test]
    fn every_hidden_user_setting_is_in_an_area_or_stays_here() {
        // A new hidden setting must be put in an area of the export or named here.
        const HERE_ONLY: &[&str] = &[
            seized_core::automated::LAST_SCHEME_SETTING,
            seized_core::dictionary::RECENT_SETTING,
            seized_core::dictionary::RECENT_SERVERS_SETTING,
            "user.templates.recent",
            "user.generator.configuration_file",
            "user.management.sql_recent",
            "user.rights.cloud_account",
            "user.backup.per_project",
            "user.insert_center.recent",
            "user.labeling.scheme",
            "user.wirefab.schemes",
            "user.session.last_project",
            "user.session.last_page",
            "user.app.version_seen",
            "user.app.compatibility_seen",
            "user.recent.projects",
            "user.recent.pinned",
            "user.harness.recent_libraries",
            "user.harness.pinned_libraries",
            "user.harness.remembered_passwords",
            "user.scripts.loaded",
            "user.plugins.loaded",
            "user.addons.registered",
            "user.addons.listed",
        ];
        let s = Settings::new(SettingsRegistry::standard());
        let hidden: Vec<&str> = s
            .registry
            .iter()
            .filter(|d| d.is_hidden() && d.layer == Layer::User)
            .map(|d| d.path)
            .collect();
        let areas = OTHER_AREAS.iter().flat_map(|(_, p)| p.iter().copied());
        let known: Vec<&str> = areas.chain(HERE_ONLY.iter().copied()).collect();
        for p in &hidden {
            assert!(known.contains(p), "{p} is in no area");
        }
        for p in &known {
            assert!(hidden.contains(p), "{p} is no hidden user setting");
        }
    }

    #[test]
    fn export_all_change_then_import_with_backup_restores_and_backs_up() {
        // HLIB-065 AC: the language stays out both ways.
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("all.toml");
        let backup = tmp.path().join("backup.toml");
        let mut s = Settings::new(SettingsRegistry::standard());
        let paths = exportable(&s, false);
        assert!(!paths.contains(&LANGUAGE) && paths.contains(&"user.undo.limit"));
        assert!(!paths.iter().any(|p| p.starts_with("project.")));
        write_export(&file, &export_values(&s, &paths), false).unwrap();
        s.set("user.undo.limit", Value::Int(7)).unwrap();
        s.set(LANGUAGE, Value::Text("de".into())).unwrap();
        let (n, rejected) = import_into(&mut s, &file, false, None, Some(&backup)).unwrap();
        assert!(rejected.is_empty(), "{rejected:?}");
        assert_eq!(n, paths.len());
        assert_ne!(s.int("user.undo.limit"), 7);
        assert_eq!(s.text(LANGUAGE), "de");
        let saved = read_layer_file(&backup).unwrap();
        assert_eq!(saved.get("user.undo.limit"), Some(&Value::Int(7)));
        assert!(!saved.contains_key(LANGUAGE));
    }

    #[test]
    fn project_layer_lives_in_db() {
        let mut db = ProjectDb::in_memory().unwrap();
        let mut s = Settings::new(SettingsRegistry::standard());
        s.set("project.page.subpage_mode", Value::Text("number".into()))
            .unwrap();
        save_project_layer(&mut s, &mut db, 0).unwrap();
        let mut s2 = Settings::new(SettingsRegistry::standard());
        assert!(load_project_layer(&mut s2, &db).is_empty());
        assert_eq!(s2.text("project.page.subpage_mode"), "number");
    }

    #[test]
    fn detects_sync_folders() {
        let tmp = tempfile::tempdir().unwrap();
        let synced = tmp.path().join("OneDrive - Acme").join("Projects");
        fs::create_dir_all(&synced).unwrap();
        assert!(sync_folder_warning(&synced.join("P.ssch")).is_some());
        let marked = tmp.path().join("share");
        fs::create_dir_all(&marked).unwrap();
        fs::write(marked.join(".dropbox"), "").unwrap();
        assert!(sync_folder_warning(&marked.join("P.ssch")).is_some());
        let plain = tmp.path().join("work");
        fs::create_dir_all(&plain).unwrap();
        assert!(sync_folder_warning(&plain.join("P.ssch")).is_none());
    }

    #[test]
    fn program_vars_include_config_and_clock() {
        let dirs = ConfigDirs::at("/cfg");
        let s = Settings::new(SettingsRegistry::standard());
        let v = program_path_vars(&dirs, &s, &env("anna"));
        let out = v.expand("$(USER_CONFIG)/$(USER).toml").unwrap();
        assert_eq!(
            out,
            format!("{}/anna.toml", Path::new("/cfg").join("user").display())
        );
        assert!(v.expand("$(DATE)").unwrap().len() == 8);
    }
}
