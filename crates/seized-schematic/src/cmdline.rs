//! The desktop application's command line (T1.27; spec AUTO-008, AUTO-009, API-010,
//! API-011):
//!
//! `seized-schematic [general parameters] [project.ssch [document]] [action /Param:value ...]`
//!
//! General parameters come first. A bare argument ending in the project file extension
//! opens that project, and the bare argument right after it names a document of the project
//! to open in it (HPRJ-011: a harness 3D document, by name or by a path whose file name is
//! the document's name). Otherwise the first argument without a `/` or `-` prefix names one
//! action; every later prefixed argument is a parameter of that action, passed on as a
//! string under its name as written (names are case sensitive). General parameter names
//! are matched without regard to case, `-` or `_`, so `/NoSplash`, `-no-splash` and
//! `/nosplash` are the same. The headless counterpart is `seized-schematic-cli`.

use std::path::Path;

use seized_core::action::{ActionContext, parameter as flag};
use seized_store::project_file::{Environment, SystemEnv};

/// Main-window state at start (`/Frame`, AUTO-009 and API-010).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Frame {
    Hidden,
    #[default]
    Normal,
    Minimized,
    Maximized,
}

/// Whether projects open at the last exit are reopened (`/UseLastOpenedProjects`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ReopenProjects {
    Never,
    Always,
    /// Only when no action and no project is given (the default).
    #[default]
    WithoutAction,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct CommandLine {
    /// `/Auto`: exit once the action has run.
    pub auto: bool,
    /// `/Quiet`: 0 all dialogs, 1 none (the default of `/Quiet`), 2 only progress. Without
    /// the parameter, dialogs appear.
    pub quiet: u8,
    pub frame: Frame,
    /// `/Language`: dialog language for this session; the stored setting stays.
    pub language: Option<String>,
    pub reopen: ReopenProjects,
    /// `/NoLoadWorkspace`: start with the default window layout.
    pub no_load_workspace: bool,
    /// `/User`: whose user settings to use.
    pub user: Option<String>,
    /// `/Station`: whose workstation settings to use.
    pub station: Option<String>,
    /// `/Company`: whose company settings to use.
    pub company: Option<String>,
    /// `/Setup`: the settings layers reset to their defaults, their files kept as backups.
    pub setup: Vec<seized_core::settings::Layer>,
    /// `/SetupRestore`: the settings layers taken back from the backups `/Setup` made.
    pub setup_restore: Vec<seized_core::settings::Layer>,
    /// `/PathsScheme`: the directory scheme put in force.
    pub paths_scheme: Option<String>,
    /// `--network-settings` (SYS-016): show the network settings tool only.
    pub network_settings: bool,
    /// `--seat-administration` and `--seat-monitor` (SYS-026, SYS-027): show that tool only;
    /// true for the administration.
    pub seat_tool: Option<bool>,
    /// `--self-check` (SYS-004): print the environment report and exit.
    pub self_check: bool,
    /// `/LogToCsv:file` (RPT-014: the standalone converter): a system message log file
    /// converted to CSV beside it and opened, without the main program.
    pub log_to_csv: Option<String>,
    /// `/Library:file` (HLIB-007): the harness library of this connection file opened at
    /// start.
    pub library: Option<String>,
    /// `/SynchronizerController` (HLIB-025): the library synchronizer's controller opened at
    /// start, as after login.
    pub synchronizer_controller: bool,
    /// A project file opened at start (HPRJ-011).
    pub project: Option<String>,
    /// The document of [`Self::project`] opened in it (HPRJ-011).
    pub document: Option<String>,
    /// The action and its parameters.
    pub action: Option<(String, ActionContext)>,
    /// `/NoRemoting`, `/ServerPort`, `/WebService`: remote control (ADR-0223).
    pub remote: crate::remote::Options,
    /// `/Variant`, `/License`, `/Password` and what else is about the modules (ADR-0307).
    pub seats: crate::seats::Start,
    /// What was given but has no effect, for the system messages.
    pub notes: Vec<String>,
    /// What the startup file and the batch invocation's startup options set (ADR-0182).
    pub startup: seized_core::startup::Startup,
}

/// Whether bare argument `arg` names a project file (by its extension).
fn is_project_file(arg: &str) -> bool {
    let path = Path::new(arg);
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case(seized_store::project_file::PROJECT_EXT))
        || seized_store::harness_files::is_backup(path)
}

/// The document name a command-line document argument stands for: its file name (after
/// either separator, whatever the platform) without the extension. A name with a dot of its
/// own is therefore given with an extension: `"Body v1.2.wsp"`.
pub fn document_name(arg: &str) -> String {
    let file = arg.rsplit(['/', '\\']).next().unwrap_or(arg);
    match file.rsplit_once('.') {
        Some((stem, _)) if !stem.is_empty() => stem.to_string(),
        _ => file.to_string(),
    }
}

/// General parameters that are accepted and have no effect: system configurations (no such
/// schemes exist). `/NoSplash` has none because
/// there is no splash screen.
const NOT_YET: &[&str] = &[
    "variantshareddir",
    "systemconfiguration",
    "nouserrightsdialog",
    "autoregisteraddons",
    "attachdebugger",
    "restartoncrash",
];

/// The settings levels `/Setup` and `/SetupRestore` name.
fn settings_levels(
    name: &str,
    value: Option<&str>,
) -> Result<Vec<seized_core::settings::Layer>, String> {
    use seized_core::settings::Layer;
    match value
        .ok_or_else(|| format!("/{name} needs a value"))?
        .to_ascii_uppercase()
        .as_str()
    {
        "0" => Ok(vec![Layer::User, Layer::Station, Layer::Company]),
        "USER" => Ok(vec![Layer::User]),
        "STATION" => Ok(vec![Layer::Station]),
        "COMPANY" => Ok(vec![Layer::Company]),
        other => Err(format!("/{name}: unknown level '{other}'")),
    }
}

fn normalized(name: &str) -> String {
    name.chars()
        .filter(|c| *c != '-' && *c != '_')
        .flat_map(char::to_lowercase)
        .collect()
}

impl CommandLine {
    /// Reads the arguments after the program name.
    pub fn parse(args: &[String]) -> Result<Self, String> {
        let mut c = CommandLine::default();
        let mut password = None;
        let file = |name: &str, value: Option<&str>| {
            value
                .map(std::path::PathBuf::from)
                .ok_or_else(|| format!("{name} needs a file"))
        };
        let mut rest = args.iter();
        for arg in rest.by_ref() {
            // An absolute Unix path starts with `/` like a parameter; parameter names never
            // hold a path separator or a dot, so such a word is a path.
            let path_like = flag(arg).is_none_or(|(n, _)| n.contains(['/', '\\', '.']));
            if path_like && c.project.is_none() && is_project_file(arg) {
                c.project = Some(arg.clone());
                continue;
            }
            if path_like && c.project.is_some() && c.document.is_none() {
                c.document = Some(arg.clone());
                continue;
            }
            let Some((name, value)) = flag(arg) else {
                c.action = Some((arg.clone(), ActionContext::new()));
                break;
            };
            let number = |what: &str| -> Result<u8, String> {
                value
                    .ok_or_else(|| format!("/{name} needs a value"))?
                    .trim()
                    .parse()
                    .map_err(|_| format!("/{name}: '{}' is not {what}", value.unwrap_or("")))
            };
            match normalized(name).as_str() {
                "auto" => c.auto = true,
                "quiet" => {
                    c.quiet = if value.is_some() {
                        number("0, 1 or 2")?.min(2)
                    } else {
                        1
                    }
                }
                "frame" => {
                    c.frame = match number("a window state")? {
                        0 => Frame::Hidden,
                        2 | 6 | 7 => Frame::Minimized,
                        3 => Frame::Maximized,
                        _ => Frame::Normal,
                    }
                }
                "language" => {
                    c.language = Some(value.ok_or("/Language needs a value")?.to_string())
                }
                "uselastopenedprojects" => {
                    c.reopen = match number("0, 1 or 2")? {
                        0 => ReopenProjects::Never,
                        1 => ReopenProjects::Always,
                        _ => ReopenProjects::WithoutAction,
                    }
                }
                "noremoting" => {
                    c.remote.off = match value.map(str::trim) {
                        None | Some("1") => true,
                        Some("0") => false,
                        Some(v) => return Err(format!("/{name}: '{v}' is not 0 or 1")),
                    }
                }
                "serverport" => {
                    c.remote.port = Some(
                        crate::remote::server_port(value.unwrap_or(""))
                            .map_err(|e| format!("/{name}: {e}"))?,
                    )
                }
                "webservice" => {
                    c.remote.service = Some(
                        crate::remote::Service::parse(value.unwrap_or(""))
                            .map_err(|e| format!("/{name}: {e}"))?,
                    )
                }
                "noloadworkspace" => c.no_load_workspace = true,
                "user" => c.user = Some(value.ok_or("/User needs a value")?.to_string()),
                "station" => c.station = Some(value.ok_or("/Station needs a value")?.to_string()),
                "company" => c.company = Some(value.ok_or("/Company needs a value")?.to_string()),
                "password" => password = Some(value.ok_or("/Password needs a value")?.to_string()),
                "variant" => {
                    c.seats.bundle = Some(value.ok_or("/Variant needs a name")?.to_string())
                }
                "license" => c.seats.policy = Some(file("/License", value)?),
                "returnlicense" => c.seats.give_back = true,
                "requestofflinelicense" => {
                    c.seats.request = Some(file("/RequestOfflineLicense", value)?)
                }
                "offlinelicense" => c.seats.confirmation = Some(file("/OfflineLicense", value)?),
                "nolicensedialog" => c.seats.silent = true,
                "setup" => c.setup = settings_levels(name, value)?,
                "setuprestore" => c.setup_restore = settings_levels(name, value)?,
                "pathsscheme" => {
                    c.paths_scheme = Some(value.ok_or("/PathsScheme needs a name")?.to_string())
                }
                "selfcheck" => c.self_check = true,
                "networksettings" => c.network_settings = true,
                "seatadministration" => c.seat_tool = Some(true),
                "seatmonitor" => c.seat_tool = Some(false),
                "logtocsv" => {
                    c.log_to_csv = Some(value.ok_or("/LogToCsv needs a file")?.to_string())
                }
                "library" => c.library = Some(value.ok_or("/Library needs a file")?.to_string()),
                "synchronizercontroller" => c.synchronizer_controller = true,
                "nosplash" => {}
                n if NOT_YET.contains(&n) => c
                    .notes
                    .push(format!("Command line: /{name} has no effect yet")),
                _ => c
                    .notes
                    .push(format!("Command line: unknown parameter {arg}")),
            }
        }
        c.remote.hidden = c.frame == Frame::Hidden;
        // Nobody would see a question.
        c.seats.silent |= c.auto || c.frame == Frame::Hidden;
        match (password, &c.user) {
            (Some(p), Some(u)) => c.seats.account = Some((u.clone(), p)),
            (Some(_), None) => c
                .notes
                .push("Command line: /Password needs /User".to_string()),
            _ => {}
        }
        for arg in rest {
            let (Some((_, args)), Some((name, value))) = (c.action.as_mut(), flag(arg)) else {
                c.notes
                    .push(format!("Command line: ignored {arg} (one action per call)"));
                continue;
            };
            args.set(name, value.unwrap_or(""));
        }
        Ok(c)
    }

    /// Suppress dialogs while the action runs.
    pub fn quiet_dialogs(&self) -> bool {
        self.quiet >= 1
    }

    /// Whether the projects of the last session are reopened.
    pub fn reopen_last(&self) -> bool {
        match self.reopen {
            ReopenProjects::Never => false,
            ReopenProjects::Always => true,
            // A project named on the command line takes the place of the last ones.
            ReopenProjects::WithoutAction => self.action.is_none() && self.project.is_none(),
        }
    }
}

/// The operating system's environment with another user's or workstation's name (`/User`,
/// `/Station`): those settings are used and the session shows as theirs.
pub struct OverrideEnv {
    pub user: Option<String>,
    pub host: Option<String>,
}

impl Environment for OverrideEnv {
    fn user(&self) -> String {
        self.user.clone().unwrap_or_else(|| SystemEnv.user())
    }
    fn identity(&self) -> Result<seized_store::os_directory::Identity, String> {
        SystemEnv.identity()
    }
    fn host(&self) -> String {
        self.host.clone().unwrap_or_else(|| SystemEnv.host())
    }
    fn pid(&self) -> u32 {
        SystemEnv.pid()
    }
    fn now(&self) -> i64 {
        SystemEnv.now()
    }
    fn trash(&self, path: &Path) -> std::io::Result<()> {
        SystemEnv.trash(path)
    }
}

/// The environment the command line asks for.
pub fn environment(c: &CommandLine) -> Box<dyn Environment> {
    // ECA-061: the startup file's user name, unless the command line names one.
    let user = c.user.clone().or_else(|| c.startup.user_name.clone());
    if user.is_none() && c.station.is_none() {
        return Box::new(SystemEnv);
    }
    Box::new(OverrideEnv {
        user,
        host: c.station.clone(),
    })
}

/// The dialog language for a `/Language` code (`de_DE`, `de-DE` or `de`): its language part.
pub fn language_code(value: &str) -> String {
    value
        .split(['_', '-'])
        .next()
        .unwrap_or("")
        .to_ascii_lowercase()
}

impl crate::state::AppState {
    /// `/Company` (AUTO-009): the company settings of company `name`, kept apart from the
    /// others; a company without a file starts from the defaults.
    pub fn use_company(&mut self, name: &str) -> Result<(), String> {
        use seized_core::settings::Layer;
        let path = self.config.layer_file(Layer::Company, name);
        let values = if path.exists() {
            seized_store::settings_store::read_layer_file(&path).map_err(|e| e.to_string())?
        } else {
            Default::default()
        };
        for k in self.settings.load_layer(Layer::Company, values) {
            self.report_error(format!("{}: ignored setting '{k}'", path.display()));
        }
        self.settings
            .set("company.name", seized_core::value::Value::Text(name.into()))
            .map_err(|e| e.to_string())?;
        self.persist_settings(false)?;
        self.apply_settings();
        Ok(())
    }

    /// The settings file of `layer` in use; the project's settings are in no such file.
    fn settings_file(&self, layer: seized_core::settings::Layer) -> Option<std::path::PathBuf> {
        use seized_core::settings::Layer;
        let owner = match layer {
            Layer::Company => self.settings.text("company.name").to_string(),
            Layer::Station => self.env.host(),
            Layer::User => self.env.user(),
            Layer::Project => return None,
        };
        Some(self.config.layer_file(layer, &owner))
    }

    /// `/PathsScheme` (AUTO-009): directory scheme `name` in force, or the default scheme
    /// when there is none of that name.
    pub fn use_paths_scheme(&mut self, name: &str) -> Result<(), String> {
        let known = self.directory_schemes.get(name).is_some();
        if !known {
            self.report_error(format!(
                "Command line: no directory scheme named {name}; the default scheme is used"
            ));
        }
        self.activate_directory_scheme(if known {
            name
        } else {
            seized_core::scheme::DEFAULT_SCHEME
        })
    }

    /// `/SetupRestore` (AUTO-009): `layers` as the backups `/Setup` made hold them. A level
    /// without a backup is an error, before any level changes.
    pub fn restore_settings(
        &mut self,
        layers: &[seized_core::settings::Layer],
    ) -> Result<(), String> {
        let mut found = Vec::new();
        for layer in layers {
            let Some(path) = self.settings_file(*layer) else {
                continue;
            };
            let backup = path.with_extension("toml.bak");
            if !backup.exists() {
                return Err(format!("there is no backup {}", backup.display()));
            }
            let values = seized_store::settings_store::read_layer_file(&backup)
                .map_err(|e| format!("{}: {e}", backup.display()))?;
            found.push((*layer, backup, values));
        }
        for (layer, backup, values) in found {
            self.settings.reset(layer.key());
            for k in self.settings.load_layer(layer, values) {
                self.report_error(format!("{}: ignored setting '{k}'", backup.display()));
            }
        }
        self.persist_settings(false)?;
        self.apply_settings();
        Ok(())
    }

    /// `/Setup` (AUTO-009): `layers` back to their defaults, each file kept beside it as a
    /// `.bak` first.
    pub fn setup_settings(
        &mut self,
        layers: &[seized_core::settings::Layer],
    ) -> Result<(), String> {
        for layer in layers {
            let Some(path) = self.settings_file(*layer) else {
                continue;
            };
            if path.exists() {
                std::fs::copy(&path, path.with_extension("toml.bak"))
                    .map_err(|e| format!("{}: {e}", path.display()))?;
            }
            self.settings.reset(layer.key());
        }
        self.persist_settings(false)?;
        self.apply_settings();
        Ok(())
    }

    /// Runs a command line's action (AUTO-008), for the desktop application and the
    /// engine alike. `/project:<file>` opens that project first;
    /// without it, an action that needs a project gets the most recently opened one
    /// (AUTO-008). With dialogs suppressed, an action that would need one fails.
    pub fn run_command_line(
        &mut self,
        id: &str,
        args: &mut ActionContext,
        quiet: bool,
    ) -> Result<(), String> {
        if let Some(project) = args.remove("project") {
            let mode = match args.remove("mode") {
                Some(m) => seized_store::project_file::OpenMode::from_key(&m)
                    .ok_or(format!("unknown open mode '{m}'"))?,
                None => seized_store::project_file::OpenMode::Default,
            };
            self.open_project_confirmed(std::path::Path::new(&project), mode)?;
        }
        // API-015: in quiet mode a script of the same name is registered again unasked.
        if quiet && id == "RegisterScript" && args.get("RegisterAgain").is_none() {
            args.set("RegisterAgain", "1");
        }
        // API-052: a file the export finds there is replaced unasked.
        if quiet && id == "ExportEnclosureMachiningAml" && args.get("OVERWRITE").is_none() {
            args.set("OVERWRITE", "1");
        }
        let via = seized_core::action::Channel::CommandLine;
        let mut result = self.run_action(Some(via), id, args);
        if matches!(result, Err(seized_core::action::ActionError::Disabled(_)))
            && self.project.is_none()
            && let Some(last) = self.recent.entries.first().cloned()
        {
            self.open_project_confirmed(&last.path, last.mode)?;
            result = self.run_action(Some(via), id, args);
        }
        result.map_err(|e| e.to_string())?;
        let asks =
            self.dialog.is_some() || self.backstage.is_some() || self.production_dialog.is_some();
        if quiet && asks {
            self.dialog = None;
            self.production_dialog = None;
            self.backstage = None;
            return Err("it needs a dialog; give its parameters on the command line".into());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(line: &str) -> CommandLine {
        let args: Vec<String> = line.split_whitespace().map(str::to_string).collect();
        CommandLine::parse(&args).unwrap()
    }

    #[test]
    fn a_project_and_its_document_then_an_action() {
        // HPRJ-011: project file, then optionally a document.
        let c = parse("/NoSplash /tmp/Car/Car.ssch Body print /TYPE:PAGES");
        assert_eq!(c.project.as_deref(), Some("/tmp/Car/Car.ssch"));
        assert_eq!(c.document.as_deref(), Some("Body"));
        assert_eq!(c.action.unwrap().0, "print");
        assert!(
            !parse("/tmp/Car/Car.SSCH").reopen_last(),
            "the project replaces reopening"
        );
        let c = parse("C:\\Car\\Car.ssch /tmp/Car/Body.wsp");
        assert_eq!(c.document.as_deref(), Some("/tmp/Car/Body.wsp"));
        assert!(c.action.is_none() && c.notes.is_empty(), "{:?}", c.notes);
        assert_eq!(document_name("/tmp/Car/Body.wsp"), "Body");
        assert_eq!(document_name("Body 2"), "Body 2");
        assert_eq!(document_name("C:\\Car\\Body.wsp"), "Body");
    }

    #[test]
    fn general_parameters_then_one_action_with_its_parameters() {
        // AUTO-008 acceptance's command line.
        let c = parse(
            "/NoSplash /Frame:0 /Auto /Quiet print /TYPE:PAGES /PROJECTNAME:C:\\p\\x.ssch /PAGENAME:=A1/1",
        );
        assert!(c.auto && c.quiet_dialogs());
        assert_eq!(c.frame, Frame::Hidden);
        let (action, args) = c.action.clone().unwrap();
        assert_eq!(action, "print");
        assert_eq!(args.get("TYPE").unwrap(), "PAGES", "spelling kept");
        assert_eq!(
            args.get("PROJECTNAME").unwrap(),
            "C:\\p\\x.ssch",
            "split at the first colon"
        );
        assert_eq!(args.get("PAGENAME").unwrap(), "=A1/1");
        assert!(!c.reopen_last(), "an action suppresses reopening");
        assert!(c.notes.is_empty(), "{:?}", c.notes);
    }

    #[test]
    fn spellings_values_and_notes() {
        // AUTO-009 acceptance: /Frame:2 /UseLastOpenedProjects:0.
        let c = parse("/Frame:2 /UseLastOpenedProjects:0");
        assert_eq!(c.frame, Frame::Minimized);
        assert!(!c.reopen_last());
        assert!(parse("").reopen_last(), "no action: reopen");
        assert!(parse("/UseLastOpenedProjects:1 project.close").reopen_last());
        let c = parse("-no-load-workspace -language:de_DE -user:anna -quiet:2 -frame:3");
        assert!(c.no_load_workspace);
        assert_eq!(
            c.language.as_deref().map(language_code).as_deref(),
            Some("de")
        );
        assert_eq!(c.user.as_deref(), Some("anna"));
        assert_eq!((c.quiet, c.frame), (2, Frame::Maximized));
        assert!(!parse("").quiet_dialogs(), "dialogs appear without /Quiet");
        let c = parse("/SystemConfiguration:lab /Bogus page.new /name:1 stray");
        assert_eq!(c.notes.len(), 3, "{:?}", c.notes);
        assert_eq!(c.action.unwrap().1.get("name").unwrap(), "1");
        assert!(CommandLine::parse(&["/Frame:x".to_string()]).is_err());
        assert!(parse("--self-check").self_check);
        assert!(parse("--network-settings").network_settings);
        assert_eq!(
            parse("/Library:C:/conn/Cars.toml").library.as_deref(),
            Some("C:/conn/Cars.toml")
        );
        assert_eq!(
            parse("/LogToCsv:C:/logs/system.db").log_to_csv.as_deref(),
            Some("C:/logs/system.db")
        );
    }

    #[test]
    fn parameters_about_modules_choose_a_seat() {
        // AUTO-009, SYS-023, SYS-025.
        let c = parse(
            "/Variant:Panels /License:m.toml /User:ada /Password:secret /ReturnLicense \
             /RequestOfflineLicense:a.json /OfflineLicense:b.json",
        );
        assert!(c.notes.is_empty(), "{:?}", c.notes);
        let s = &c.seats;
        assert_eq!(s.bundle.as_deref(), Some("Panels"));
        assert_eq!(s.policy.as_deref(), Some(Path::new("m.toml")));
        assert_eq!(s.account, Some(("ada".into(), "secret".into())));
        assert_eq!(s.request.as_deref(), Some(Path::new("a.json")));
        assert_eq!(s.confirmation.as_deref(), Some(Path::new("b.json")));
        assert!(s.give_back && !s.silent);
        // Where nobody looks nobody is asked.
        for line in ["/NoLicenseDialog", "/Auto", "/Frame:0"] {
            assert!(parse(line).seats.silent, "{line}");
        }
        assert_eq!(parse("/Password:secret").notes.len(), 1);
        assert_eq!(parse("--seat-administration").seat_tool, Some(true));
        assert_eq!(parse("--seat-monitor").seat_tool, Some(false));
    }

    #[test]
    fn station_company_and_setup_choose_and_reset_settings() {
        // AUTO-009: /Station and /Company pick those settings; /Setup resets a level with
        // its file kept as a backup.
        use seized_core::settings::Layer;
        use seized_core::value::Value;
        let c = parse("/Station:ws2 /Company:Acme /Setup:USER");
        assert_eq!(c.station.as_deref(), Some("ws2"));
        assert_eq!(c.company.as_deref(), Some("Acme"));
        assert_eq!(c.setup, [Layer::User]);
        assert_eq!(environment(&c).host(), "ws2");
        assert_eq!(parse("/Setup:0").setup.len(), 3);
        assert!(CommandLine::parse(&["/Setup:NOBODY".to_string()]).is_err());

        let tmp = tempfile::tempdir().unwrap();
        let mut s = crate::actions::tests::test_state(tmp.path());
        s.use_company("Acme").unwrap();
        assert_eq!(s.settings.text("company.name"), "Acme");
        assert!(s.config.layer_file(Layer::Company, "Acme").exists());
        s.set_setting("user.identity.name", Value::Text("Ada".into()))
            .unwrap();
        s.setup_settings(&[Layer::User]).unwrap();
        assert_eq!(s.settings.text("user.identity.name"), "");
        let file = s.config.layer_file(Layer::User, &s.env.user());
        let backup = std::fs::read_to_string(file.with_extension("toml.bak")).unwrap();
        assert!(backup.contains("Ada"), "{backup}");
        // /SetupRestore takes the level back from it; without a backup nothing changes.
        assert_eq!(parse("/SetupRestore:USER").setup_restore, [Layer::User]);
        assert!(s.restore_settings(&[Layer::User, Layer::Station]).is_err());
        assert_eq!(s.settings.text("user.identity.name"), "");
        s.restore_settings(&[Layer::User]).unwrap();
        assert_eq!(s.settings.text("user.identity.name"), "Ada");
        // /PathsScheme: the scheme's folders; an unknown one gives the default.
        assert_eq!(
            parse("/PathsScheme:Lab").paths_scheme.as_deref(),
            Some("Lab")
        );
        let key = seized_core::master_data::DIRECTORY_SETTINGS[0];
        let lab = tmp.path().join("lab").display().to_string();
        let values = [(key.to_string(), Value::Text(lab.clone()))].into();
        let user = seized_core::scheme::SchemeOrigin::User;
        s.directory_schemes.create("Lab", "", user, values).unwrap();
        s.use_paths_scheme("Lab").unwrap();
        assert_eq!(s.settings.text(key), lab);
        s.use_paths_scheme("Nobody").unwrap();
        assert!(s.errors.pop().unwrap().contains("Nobody"));
        assert_ne!(s.settings.text(key), lab);
        // The company stays chosen.
        assert_eq!(s.settings.text("company.name"), "Acme");
    }
}
