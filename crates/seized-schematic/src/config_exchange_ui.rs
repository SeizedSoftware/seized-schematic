//! Model exchange and team work in the configurator (T11.17, ADR-0184; spec ECM-030,
//! ECM-031, ECC-022, ECA-069, ECU-066, ECU-069): exporting assemblies to a model exchange
//! file, importing one in a mode with its conflicts resolved in the synchronize view, the
//! shared common model (publish with a comment and its history, fetch and apply, discard local
//! changes), and the export-model and forceful-import commands.

use std::path::{Path, PathBuf};

use eframe::egui;
use seized_core::config_auth as au;
use seized_core::config_exchange::{self as cx, Exchange, Kind, Mode, Plan, Resolution};
use seized_core::config_log::Severity;
use seized_core::config_model::{self as cm, AssemblyKind};
use seized_core::config_project_change as pc;
use seized_core::object::Document;
use seized_core::value::Value;

use crate::state::AppState;

/// The component this module logs as (ECA-032).
const LOG_COMPONENT: &str = "ModelExchange";

type Ask = Box<dyn FnOnce(&mut AppState) -> Result<(), String>>;

/// The shared common model's file (ECM-031): a user setting.
pub const COMMON_MODEL_SETTING: &str = "user.configurator.common_model";
/// The modular system's version parameter and the update plug-ins' folder (ECM-033).
pub const VERSION_PARAMETER_VAR: &str = "config_model.version_parameter";
pub const UPDATE_PLUGINS_SETTING: &str = "user.configurator.update_plugins";

/// An import waiting in the synchronize view (ECM-030).
#[derive(Debug, Clone, PartialEq)]
pub struct Pending {
    pub plan: Plan,
    /// One per conflict; none while undecided.
    pub resolutions: Vec<Option<Resolution>>,
    /// The text typed for a manual merge, per conflict.
    pub manual: Vec<String>,
    /// What the import is: shown and logged.
    pub label: String,
    /// The file and options, to synchronize again (ECM-030) once the model is fixed.
    pub file: PathBuf,
    pub chosen: Vec<String>,
    pub mode: Mode,
    pub base: Option<PathBuf>,
    /// For a fetch: the common model's text, which becomes the base once applied (ECM-031).
    pub fetched: Option<String>,
}

/// The model exchange view's state.
#[derive(Debug, Clone)]
pub struct ExchangeState {
    /// The export and the import wizard, while they are open.
    pub export: Option<crate::config_transfer_ui::Export>,
    pub import: Option<crate::config_transfer_ui::Import>,
    pub pending: Option<Pending>,
    /// "Use as global strategy": the choice made for one value conflict goes for all.
    pub global: bool,
    pub comment: String,
    /// Project-change files (ECM-032): the project, the file, the options.
    pub change_project: String,
    pub change_file: String,
    pub change_with_extensions: bool,
    pub change_update_existing: bool,
    pub change_new_name: String,
    /// Users and rules being entered (ECM-034).
    pub user_name: String,
    pub user_password: String,
    pub user_roles: Vec<au::Role>,
    pub rule_subject: String,
    pub rule_permit: bool,
    pub rule_scope: au::Scope,
    pub rule_pattern: String,
}

impl Default for ExchangeState {
    fn default() -> Self {
        ExchangeState {
            export: None,
            import: None,
            pending: None,
            global: false,
            comment: String::new(),
            change_project: String::new(),
            change_file: String::new(),
            change_with_extensions: true,
            change_update_existing: false,
            change_new_name: String::new(),
            user_name: String::new(),
            user_password: String::new(),
            user_roles: vec![au::Role::Configurator],
            rule_subject: String::new(),
            rule_permit: true,
            rule_scope: au::Scope::Projects,
            rule_pattern: String::new(),
        }
    }
}

fn read(path: &Path) -> Result<Exchange, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    Exchange::parse(&text)
}

pub(crate) fn write(path: &Path, text: &str) -> Result<(), String> {
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    std::fs::write(path, text).map_err(|e| format!("{}: {e}", path.display()))
}

/// Someone's hold on the common model while they publish (ECM-031): a file beside it, which
/// only one of several can create. Without it, two who publish at the same moment would each
/// see the common model as they fetched it, and the later one would undo the other.
struct Hold(PathBuf);

/// How old a hold is before it counts as left behind by a program that ended: publishing
/// takes seconds.
const HOLD_LEFT: std::time::Duration = std::time::Duration::from_secs(120);

impl Hold {
    fn on(common: &Path, user: &str) -> Result<Hold, String> {
        let mut path = common.as_os_str().to_owned();
        path.push(".lock");
        let path = PathBuf::from(path);
        let left = std::fs::metadata(&path)
            .and_then(|m| m.modified())
            .is_ok_and(|t| t.elapsed().is_ok_and(|e| e > HOLD_LEFT));
        if left {
            std::fs::remove_file(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        }
        let mut f = match std::fs::File::create_new(&path) {
            Ok(f) => f,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                let who = std::fs::read_to_string(&path).unwrap_or_default();
                return Err(format!(
                    "{} is publishing to the common model; try again in a moment",
                    who.trim()
                ));
            }
            Err(e) => return Err(format!("{}: {e}", path.display())),
        };
        let hold = Hold(path);
        std::io::Write::write_all(&mut f, user.as_bytes())
            .map_err(|e| format!("{}: {e}", hold.0.display()))?;
        Ok(hold)
    }
}

impl Drop for Hold {
    fn drop(&mut self) {
        // One that stays is taken for left behind after a while.
        let _ = std::fs::remove_file(&self.0);
    }
}

/// Writes `text` to `path` so that whoever reads it meanwhile gets the old file or the new
/// one, never half of it.
fn replace(path: &Path, text: &str) -> Result<(), String> {
    let mut new = path.as_os_str().to_owned();
    new.push(".new");
    let new = PathBuf::from(new);
    write(&new, text)?;
    std::fs::rename(&new, path).map_err(|e| format!("{}: {e}", path.display()))
}

/// The history file beside common model `common` (ADR-0184).
pub fn history_path(common: &Path) -> PathBuf {
    let mut s = common.as_os_str().to_owned();
    s.push(".history.jsonl");
    PathBuf::from(s)
}

/// The base beside model file `model`: the common model as last fetched (ADR-0184).
pub fn base_path(model: &Path) -> PathBuf {
    model.with_extension("base.sscmx")
}

impl AppState {
    pub(crate) fn exchange(&mut self) -> Result<&mut ExchangeState, String> {
        self.config_workbench
            .as_mut()
            .map(|w| &mut w.exchange)
            .ok_or_else(|| "The configurator is not open".to_string())
    }

    /// Export model data (ECM-030, ECU-066): assemblies `chosen` (by name; empty: every one,
    /// the information model of ECA-069) with their dependencies, to `path`, without the
    /// units `excluded`, by absolute name.
    pub fn export_config_model(
        &mut self,
        path: &Path,
        chosen: &[String],
        excluded: &[String],
    ) -> Result<usize, String> {
        let doc = self.config_doc().ok_or("Choose a model file")?;
        let x = if chosen.is_empty() {
            Exchange::all(doc)
        } else {
            Exchange::of(doc, chosen)?
        }
        .without(doc, excluded)?;
        write(path, &x.to_text())?;
        let n = x.assemblies.len();
        self.log_config_action(&format!("Export model data: {}", path.display()));
        self.log_config(
            LOG_COMPONENT,
            Severity::Info,
            &x.assemblies.join(", "),
            None,
        );
        Ok(n)
    }

    /// Compares the open model with the reference solution in exchange file `path` (ECT-009):
    /// every difference goes to the message log, `+` missing, `-` surplus, `!` needing an
    /// action; nothing is changed. The differences.
    pub fn compare_config_reference(
        &mut self,
        path: &Path,
        chosen: &[String],
    ) -> Result<Vec<(cx::Difference, String, String)>, String> {
        let reference = read(path)?;
        let doc = self.config_doc().ok_or("Choose a model file")?;
        let diffs = cx::compare(doc, &reference, chosen)?;
        self.log_config_action(&format!("Compare with {}", path.display()));
        if diffs.is_empty() {
            self.log_config(LOG_COMPONENT, Severity::Info, "No differences", None);
        }
        for (kind, name, text) in &diffs {
            let (mark, severity) = match kind {
                cx::Difference::Missing => ("+", Severity::Warning),
                cx::Difference::Surplus => ("-", Severity::Warning),
                cx::Difference::Differs => ("!", Severity::Error),
            };
            let line = if text.is_empty() {
                format!("{mark} {name}")
            } else {
                format!("{mark} {name}: {text}")
            };
            self.log_config(LOG_COMPONENT, severity, &line, None);
        }
        Ok(diffs)
    }

    /// The import wizard's Next: reads which libraries and projects its file holds, all
    /// ticked when the preferences say so (ECA-020).
    pub fn offer_config_import(&mut self) -> Result<(), String> {
        let all = self
            .settings
            .bool(seized_core::config_prefs::PRESELECT_IMPORT_SETTING);
        let m = self
            .exchange()?
            .import
            .as_mut()
            .ok_or("There is no import to go on with")?;
        let names = read(Path::new(m.file.trim()))?.assemblies;
        m.chosen = if all { names.clone() } else { Vec::new() };
        m.offered = Some(names);
        Ok(())
    }

    /// Plans importing `path` (ECM-030) and puts it in the synchronize view; with nothing to
    /// decide it is applied at once. Returns whether it was applied.
    pub fn import_config_model(
        &mut self,
        path: &Path,
        chosen: &[String],
        mode: Mode,
        base: Option<&Path>,
    ) -> Result<bool, String> {
        let incoming = read(path)?;
        let base_x = base.map(read).transpose()?;
        let doc = self.config_doc().ok_or("Choose a model file")?;
        let plan = cx::plan(doc, &incoming, chosen, mode, base_x.as_ref())?;
        let n = plan.conflicts.len();
        self.exchange()?.pending = Some(Pending {
            plan,
            resolutions: vec![None; n],
            manual: vec![String::new(); n],
            label: format!("Import model data: {}", path.display()),
            file: path.to_path_buf(),
            chosen: chosen.to_vec(),
            mode,
            base: base.map(Path::to_path_buf),
            fetched: None,
        });
        if n == 0 {
            self.apply_config_import()?;
            return Ok(true);
        }
        Ok(false)
    }

    /// "Synchronize with last configuration" (ECM-030): the last import run again from its
    /// file, after the model was fixed.
    pub fn synchronize_config_again(&mut self) -> Result<bool, String> {
        let p = self
            .exchange()?
            .pending
            .clone()
            .ok_or("There is no import to synchronize again")?;
        let fetched = p.fetched.clone();
        let applied = self.import_config_model(&p.file, &p.chosen, p.mode, p.base.as_deref())?;
        if let Some(f) = fetched {
            if applied {
                self.write_config_base(&f)?;
            } else if let Some(n) = self.exchange()?.pending.as_mut() {
                n.fetched = Some(f);
            }
        }
        Ok(applied)
    }

    /// Resolves conflict `k` of the pending import; with the global strategy every value
    /// conflict takes the same side (ECM-030).
    pub fn resolve_config_conflict(&mut self, k: usize, r: Resolution) -> Result<(), String> {
        let x = self.exchange()?;
        let global = x.global && !matches!(r, Resolution::Manual(_));
        let p = x.pending.as_mut().ok_or("There is no import waiting")?;
        if k >= p.resolutions.len() {
            return Err("No such conflict".into());
        }
        if global {
            for (c, slot) in p.plan.conflicts.iter().zip(p.resolutions.iter_mut()) {
                if c.kind == Kind::Value {
                    *slot = Some(r.clone());
                }
            }
        } else {
            p.resolutions[k] = Some(r);
        }
        Ok(())
    }

    /// Applies the pending import (ECM-030) as one action; the console's log names what was
    /// added, removed and modified.
    pub fn apply_config_import(&mut self) -> Result<(), String> {
        let p = self
            .exchange()?
            .pending
            .clone()
            .ok_or("There is no import waiting")?;
        let resolutions: Vec<Resolution> = p
            .resolutions
            .iter()
            .map(|r| r.clone().ok_or("Decide every conflict first"))
            .collect::<Result<_, _>>()?;
        let changes = cx::resolve(&p.plan, &resolutions)?;
        self.config_commit(&p.label, changes)?;
        for (what, names) in [
            ("Added", &p.plan.added),
            ("Removed", &p.plan.removed),
            ("Modified", &p.plan.modified),
        ] {
            for n in names {
                self.log_config(LOG_COMPONENT, Severity::Info, &format!("{what}: {n}"), None);
            }
        }
        if let Some(f) = &p.fetched {
            self.write_config_base(f)?;
        }
        self.exchange()?.pending = None;
        Ok(())
    }

    /// Forceful model file import (ECU-069): the file's assemblies, or only `into` (a project
    /// or library by name), overwrite the model's; relational conflicts refuse it.
    pub fn force_import_config_model(
        &mut self,
        path: &Path,
        into: Option<&str>,
    ) -> Result<(), String> {
        let chosen: Vec<String> = into.map(|n| vec![n.to_string()]).unwrap_or_default();
        if !self.import_config_model(path, &chosen, Mode::Overwrite, None)? {
            let p = self.exchange()?.pending.take();
            let why = p
                .and_then(|p| p.plan.conflicts.first().map(|c| c.text.clone()))
                .unwrap_or_default();
            return Err(why);
        }
        Ok(())
    }

    fn common_model(&self) -> Result<PathBuf, String> {
        match self.settings.text(COMMON_MODEL_SETTING) {
            p if p.trim().is_empty() => Err("Set the common model's file in the settings".into()),
            p => Ok(PathBuf::from(p.trim())),
        }
    }

    fn config_base(&self) -> Result<PathBuf, String> {
        let m = self
            .config_workbench
            .as_ref()
            .and_then(|w| w.model.as_ref())
            .ok_or("Choose a model file")?;
        // A model without a file yet has its base under the id of its root, which no other
        // model has, and takes it along when it gets a file.
        let root = cm::root(&m.session.doc).ok_or("Choose a model file")?.id;
        let unsaved = self
            .config_temp_dir()
            .join(format!("seized-configurator-{root}.base.{}", cx::EXTENSION));
        let Some(path) = &m.path else {
            return Ok(unsaved);
        };
        let base = base_path(path);
        if !base.exists() && unsaved.exists() {
            std::fs::copy(&unsaved, &base).map_err(|e| format!("{}: {e}", base.display()))?;
            std::fs::remove_file(&unsaved).map_err(|e| format!("{}: {e}", unsaved.display()))?;
        }
        Ok(base)
    }

    pub(crate) fn write_config_base(&mut self, text: &str) -> Result<(), String> {
        let b = self.config_base()?;
        write(&b, text)
    }

    /// Publish (ECM-031): the model's assemblies written to the common model with comment
    /// `comment` in its history; refused while the common model changed since the last fetch.
    pub fn publish_config_model(&mut self, comment: &str) -> Result<(), String> {
        if comment.trim().is_empty() {
            return Err("A publication needs a comment".into());
        }
        let common = self.common_model()?;
        let base = self.config_base()?;
        if let Some(dir) = common.parent().filter(|d| !d.as_os_str().is_empty()) {
            std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        }
        let _hold = Hold::on(&common, &self.env.user())?;
        if common.exists() {
            let now = std::fs::read_to_string(&common).map_err(|e| e.to_string())?;
            let last = std::fs::read_to_string(&base).unwrap_or_default();
            if now != last {
                return Err("The common model changed since your last fetch: fetch first".into());
            }
        }
        let doc = self.config_doc().ok_or("Choose a model file")?;
        let x = Exchange::all(doc);
        let text = x.to_text();
        replace(&common, &text)?;
        let entry = cx::Publication {
            at: seized_core::config_log::now(),
            user: self.env.user(),
            comment: comment.trim().to_string(),
            assemblies: x.assemblies.clone(),
        };
        let history = history_path(&common);
        let mut all = std::fs::read_to_string(&history).unwrap_or_default();
        all.push_str(&cx::history_line(&entry));
        replace(&history, &all)?;
        self.write_config_base(&text)?;
        self.log_config_action(&format!("Publish: {}", comment.trim()));
        Ok(())
    }

    /// The common model's history (ECM-031), newest first.
    pub fn config_history(&self) -> Vec<cx::Publication> {
        let Ok(common) = self.common_model() else {
            return Vec::new();
        };
        let mut h =
            cx::history(&std::fs::read_to_string(history_path(&common)).unwrap_or_default());
        h.reverse();
        h
    }

    /// Fetch and apply changes (ECM-031): the common model merged into this one against the
    /// last fetched state; without conflicts it applies at once, else it waits in the
    /// synchronize view. Returns whether it was applied.
    pub fn fetch_config_model(&mut self) -> Result<bool, String> {
        let common = self.common_model()?;
        let text =
            std::fs::read_to_string(&common).map_err(|e| format!("{}: {e}", common.display()))?;
        let base = self.config_base()?;
        let (mode, base) = if base.exists() {
            (Mode::Merge, Some(base))
        } else {
            // No common ancestor yet: every difference has to be decided.
            (Mode::Add, None)
        };
        let applied = self.import_config_model(&common, &[], mode, base.as_deref())?;
        if applied {
            self.write_config_base(&text)?;
        } else if let Some(p) = self.exchange()?.pending.as_mut() {
            p.label = "Fetch and apply changes".into();
            p.fetched = Some(text);
        }
        Ok(applied)
    }

    /// Discard local changes (ECM-031): the assemblies of the last fetched state overwrite
    /// the model's.
    pub fn discard_config_local(&mut self) -> Result<(), String> {
        let base = self.config_base()?;
        if !base.exists() {
            return Err("Nothing was fetched yet".into());
        }
        if !self.import_config_model(&base, &[], Mode::Overwrite, None)? {
            return Err("The last fetched state conflicts with this model".into());
        }
        Ok(())
    }
}

impl AppState {
    /// The modular system's version (ECM-033): the version parameter's literal, empty when
    /// none is set.
    pub fn config_model_version(&self) -> String {
        let path = self.model_var(VERSION_PARAMETER_VAR);
        let Some((class, param)) = path.trim().rsplit_once('.') else {
            return String::new();
        };
        let Some(doc) = self.config_doc() else {
            return String::new();
        };
        seized_core::config_component::class_named(doc, class)
            .and_then(|c| {
                seized_core::config_component::parameters(doc, c)
                    .into_iter()
                    .find(|p| cm::name(p) == param)
            })
            .map(|p| {
                p.text(seized_core::config_component::FORMULA_KEY)
                    .trim()
                    .trim_start_matches('=')
                    .trim()
                    .trim_matches(['"', '\''])
                    .to_string()
            })
            .unwrap_or_default()
    }

    /// The update plug-ins in the plug-ins folder (ECM-033); a file that does not read is an
    /// error naming it.
    fn config_update_plugins(&self) -> Result<Vec<pc::UpdatePlugin>, String> {
        let dir = self.settings.text(UPDATE_PLUGINS_SETTING);
        if dir.trim().is_empty() {
            return Ok(Vec::new());
        }
        let mut files: Vec<PathBuf> = std::fs::read_dir(dir.trim())
            .map_err(|e| format!("{}: {e}", dir.trim()))?
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.extension().is_some_and(|x| x == "json"))
            .collect();
        files.sort();
        files
            .iter()
            .map(|f| {
                let text =
                    std::fs::read_to_string(f).map_err(|e| format!("{}: {e}", f.display()))?;
                serde_json::from_str(&text).map_err(|e| format!("{}: {e}", f.display()))
            })
            .collect()
    }

    /// Export project changes (ECM-032, ECU-067): project `project` (by name) to `path`,
    /// with the components on extension points when `with_extensions`.
    pub fn export_config_project_changes(
        &mut self,
        project: &str,
        path: &Path,
        with_extensions: bool,
    ) -> Result<(), String> {
        let version = self.config_model_version();
        let doc = self.config_doc().ok_or("Choose a model file")?;
        let p = cm::assemblies(doc, AssemblyKind::Project)
            .into_iter()
            .find(|a| cm::name(a) == project)
            .ok_or_else(|| format!("There is no project {project}"))?
            .id;
        let f = pc::export(doc, p, with_extensions, &version)?;
        write(path, &f.to_text())?;
        self.log_config_action(&format!("Export project changes: {}", path.display()));
        Ok(())
    }

    /// Import project changes (ECM-032, ECM-033, ECU-068): file `path`, brought up to the
    /// modular system's version by the update plug-ins, into `target`.
    pub fn import_config_project_changes(
        &mut self,
        path: &Path,
        target: &pc::Target,
    ) -> Result<(), String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let mut f = pc::ChangeFile::parse(&text)?;
        let plugins = self.config_update_plugins()?;
        let model = self
            .config_workbench
            .as_ref()
            .and_then(|w| w.model.as_ref())
            .and_then(|m| m.path.as_ref())
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let ran = pc::update(&mut f, &plugins, &model, &self.config_model_version())?;
        let doc = self.config_doc().ok_or("Choose a model file")?;
        let r = pc::import(doc, &f, target)?;
        self.config_commit(
            &format!("Import project changes: {}", path.display()),
            r.changes,
        )?;
        for n in ran {
            self.log_config(
                LOG_COMPONENT,
                Severity::Info,
                &format!("Updated by {n}"),
                None,
            );
        }
        for m in r.messages {
            self.log_config(LOG_COMPONENT, Severity::Warning, &m, None);
        }
        Ok(())
    }
}

impl AppState {
    /// Login (ECM-034): `name` becomes the workbench's user when the password matches.
    pub fn login_config(&mut self, name: &str, password: &str) -> Result<(), String> {
        let doc = self.config_doc().ok_or("Choose a model file")?;
        let user = au::login(doc, name.trim(), password)?;
        let w = self.exchange_workbench()?;
        w.user = Some(user.clone());
        w.login_name.clear();
        self.log_config_action(&format!("Logged in: {user}"));
        Ok(())
    }

    /// Log out: the login panel shows again where authorization is active.
    pub fn logout_config(&mut self) -> Result<(), String> {
        self.exchange_workbench()?.user = None;
        Ok(())
    }

    fn exchange_workbench(&mut self) -> Result<&mut crate::config_workbench_ui::Workbench, String> {
        self.config_workbench
            .as_mut()
            .ok_or_else(|| "The configurator is not open".to_string())
    }

    /// The user the workbench works as: the one logged in, else the administrator (who is
    /// everyone while authorization is inactive).
    pub fn config_user(&self) -> String {
        self.config_workbench
            .as_ref()
            .and_then(|w| w.user.clone())
            .unwrap_or_else(|| au::ADMINISTRATOR.to_string())
    }

    /// Whether the user may make changes `cs` (ECM-034): each assembly they touch must be one
    /// the user may edit; users, rules and the model's own settings are the administrator's.
    pub(crate) fn check_config_rights(
        &self,
        cs: &[seized_core::command::Change],
    ) -> Result<(), String> {
        let Some(doc) = self.config_doc() else {
            return Ok(());
        };
        if !au::active(doc) {
            return Ok(());
        }
        let user = self
            .config_workbench
            .as_ref()
            .and_then(|w| w.user.clone())
            .ok_or("Log in first")?;
        for a in au::assemblies_touched(doc, cs) {
            match a {
                Some(a) if !au::may_edit(doc, &user, a) => {
                    let name = doc.get(a).map(cm::name).unwrap_or_default();
                    return Err(format!("{user} may not change {name}"));
                }
                Some(_) => {}
                None if !au::may_manage(doc, &user) => {
                    return Err(format!(
                        "{user} may not change users, rules or the model's settings"
                    ));
                }
                None => {}
            }
        }
        Ok(())
    }

    /// Adds or updates user `name` (ECM-034); `password` none keeps the stored one.
    pub fn set_config_user(
        &mut self,
        name: &str,
        roles: &[au::Role],
        password: Option<&str>,
    ) -> Result<(), String> {
        let doc = self.config_doc().ok_or("Choose a model file")?;
        let cs = au::set_user(doc, name, roles, password)?;
        self.config_commit(&format!("User {}", name.trim()), cs)
    }

    pub fn remove_config_user(&mut self, name: &str) -> Result<(), String> {
        let doc = self.config_doc().ok_or("Choose a model file")?;
        let cs = au::remove_user(doc, name)?;
        self.config_commit(&format!("Remove user {name}"), cs)
    }

    pub fn add_config_rule(
        &mut self,
        subject: &str,
        permit: bool,
        scope: au::Scope,
        pattern: &str,
    ) -> Result<(), String> {
        let doc = self.config_doc().ok_or("Choose a model file")?;
        let (_, c) = au::add_rule(doc, subject.trim(), permit, scope, pattern)?;
        self.config_commit("Rule", vec![c])
    }

    pub fn remove_config_rule(&mut self, id: seized_core::object::ObjectId) -> Result<(), String> {
        self.config_commit(
            "Remove rule",
            vec![seized_core::command::Change::Remove(id)],
        )
    }
}

/// Conflict value `v` for people: a parent by its name.
fn shown(doc: &Document, i: &crate::i18n::I18n, v: &Option<Value>, parent: bool) -> String {
    match v {
        None => "—".into(),
        Some(Value::Text(t)) if parent => seized_core::object::ObjectId::parse(t)
            .map_or_else(|| t.clone(), |id| cm::absolute_name(doc, id)),
        Some(Value::Bool(b)) => i.tr(if *b { "Yes" } else { "No" }).to_string(),
        Some(other) => other.display(&plain_format()),
    }
}

/// Configurator values carry no unit and no language; what else a format says does not
/// matter to them.
fn plain_format() -> seized_core::value::DisplayFormat {
    let lang = seized_core::value::Lang::new("en");
    seized_core::value::DisplayFormat::new(lang.clone(), lang)
}

/// What `text`, entered as the merged value of conflict `c`, stands for (ECM-030): a value of
/// the type both sides have, or for a move the parent's absolute name.
fn merged_value(
    doc: &Document,
    i: &crate::i18n::I18n,
    c: &cx::Conflict,
    text: &str,
) -> Result<Option<Value>, String> {
    let Some((key, _)) = &c.key else {
        let p = seized_core::config_action::named(doc, text.trim())
            .ok_or_else(|| format!("There is nothing named {}", text.trim()))?;
        return Ok(Some(Value::Text(p.id.to_string())));
    };
    let current = c.ours.as_ref().or(c.theirs.as_ref());
    let ty = current.map_or(seized_core::value::ValueType::Text, Value::value_type);
    if ty == seized_core::value::ValueType::Bool {
        // As it is shown, or as formulas write it.
        for (b, words) in [(true, ["Yes", "true"]), (false, ["No", "false"])] {
            if words.iter().any(|w| {
                [*w, i.tr(w)]
                    .iter()
                    .any(|w| w.eq_ignore_ascii_case(text.trim()))
            }) {
                return Ok(Some(Value::Bool(b)));
            }
        }
        return Err(format!("{}: enter Yes or No", text.trim()));
    }
    let def = seized_core::props::PropertyDef::new(key, key, ty);
    seized_core::props::parse_value(&def, text, current, &plain_format().lang)
}

/// The model exchange view: export, import, the synchronize view and the shared common model.
pub fn view(state: &mut AppState, ui: &mut egui::Ui) {
    let mut asks: Vec<Ask> = Vec::new();
    let i = state.i18n.clone();
    if crate::config_workbench_ui::no_model(state, ui) {
        return;
    }
    let me = state.config_user();
    let doc = state.config_doc().expect("checked");
    let users: Vec<(String, String)> = au::users(doc)
        .into_iter()
        .map(|u| {
            let n = cm::name(u).to_string();
            let roles = au::roles(doc, &n)
                .iter()
                .map(|r| i.tr(r.label()).to_string())
                .collect::<Vec<_>>()
                .join(", ");
            (n, roles)
        })
        .collect();
    let rules: Vec<(seized_core::object::ObjectId, String)> = au::rules(doc)
        .into_iter()
        .map(|r| {
            let permit = r.get(au::PERMIT_KEY).and_then(Value::as_bool) == Some(true);
            (
                r.id,
                format!(
                    "{} {} {} {}",
                    r.text(au::SUBJECT_KEY),
                    i.tr(if permit { "may edit" } else { "may not edit" }),
                    r.text(au::SCOPE_KEY),
                    r.text(au::PATTERN_KEY)
                ),
            )
        })
        .collect();
    let active = au::active(doc);
    let history = state.config_history();
    let common = state.settings.text(COMMON_MODEL_SETTING);
    let w = state.config_workbench.as_mut().expect("checked");
    let doc = &w.model.as_ref().expect("checked").session.doc;
    let x = &mut w.exchange;
    let message = w.message.as_deref();
    crate::config_transfer_ui::show(ui.ctx(), &i, doc, x, message, &mut asks);
    egui::ScrollArea::vertical().show(ui, |ui| {
        ui.horizontal(|ui| {
            if ui.button(i.tr("Export model data…")).clicked() {
                x.export = Some(crate::config_transfer_ui::Export::default());
            }
            if ui.button(i.tr("Import model data…")).clicked() {
                x.import = Some(crate::config_transfer_ui::Import::default());
            }
        });
        if let Some(p) = x.pending.as_mut() {
            ui.separator();
            ui.strong(format!("{}: {}", i.tr("Synchronize"), p.label));
            for (sym, list) in [
                ("+", &p.plan.added),
                ("−", &p.plan.removed),
                ("~", &p.plan.modified),
            ] {
                for n in list {
                    ui.label(format!("{sym} {n}"));
                }
            }
            ui.checkbox(&mut x.global, i.tr("Use as global strategy"));
            egui::Grid::new("config_conflicts")
                .striped(true)
                .show(ui, |ui| {
                    for h in ["Conflict", "Source file", "Internal model", "Decision"] {
                        ui.strong(i.tr(h));
                    }
                    ui.end_row();
                    for (k, c) in p.plan.conflicts.iter().enumerate() {
                        let color = match c.kind {
                            Kind::Relational => ui.visuals().error_fg_color,
                            Kind::Value => ui.visuals().warn_fg_color,
                        };
                        // The object in the internal model opens where it is mended.
                        ui.horizontal(|ui| {
                            ui.colored_label(color, "↔");
                            let there = doc.get(c.id).is_some();
                            let r = ui.add_enabled(there, egui::Link::new(&c.text));
                            if r.clicked() {
                                let id = c.id;
                                asks.push(Box::new(move |s: &mut AppState| s.navigate_config(id)));
                            }
                        });
                        let parent = c.key.is_none();
                        ui.label(shown(doc, &i, &c.theirs, parent));
                        ui.label(shown(doc, &i, &c.ours, parent));
                        if c.kind == Kind::Relational {
                            ui.label(i.tr("Fix the model, export again, then synchronize again"));
                        } else {
                            ui.horizontal(|ui| {
                                let cur = p.resolutions[k].clone();
                                if ui
                                    .selectable_label(
                                        cur == Some(Resolution::Source),
                                        i.tr("Source file"),
                                    )
                                    .clicked()
                                {
                                    asks.push(Box::new(move |s: &mut AppState| {
                                        s.resolve_config_conflict(k, Resolution::Source)
                                    }));
                                }
                                if ui
                                    .selectable_label(
                                        cur == Some(Resolution::Internal),
                                        i.tr("Internal model"),
                                    )
                                    .clicked()
                                {
                                    asks.push(Box::new(move |s: &mut AppState| {
                                        s.resolve_config_conflict(k, Resolution::Internal)
                                    }));
                                }
                                let ml = ui.label(i.tr("Merged"));
                                let r =
                                    ui.text_edit_singleline(&mut p.manual[k]).labelled_by(ml.id);
                                if r.lost_focus() && !p.manual[k].is_empty() {
                                    let v = merged_value(doc, &i, c, &p.manual[k]);
                                    asks.push(Box::new(move |s: &mut AppState| {
                                        s.resolve_config_conflict(k, Resolution::Manual(v?))
                                    }));
                                }
                            });
                        }
                        ui.end_row();
                    }
                });
            ui.horizontal(|ui| {
                if ui.button(i.tr("Apply")).clicked() {
                    asks.push(Box::new(|s: &mut AppState| s.apply_config_import()));
                }
                if ui.button(i.tr("Synchronize again")).clicked() {
                    asks.push(Box::new(|s: &mut AppState| {
                        s.synchronize_config_again().map(drop)
                    }));
                }
                if ui.button(i.tr("Cancel")).clicked() {
                    asks.push(Box::new(|s: &mut AppState| {
                        s.exchange()?.pending = None;
                        Ok(())
                    }));
                }
            });
        }
        egui::CollapsingHeader::new(i.tr("Project-change files"))
            .id_salt("config_changes")
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    let pl = ui.label(i.tr("Project"));
                    ui.text_edit_singleline(&mut x.change_project)
                        .labelled_by(pl.id);
                    let fl = ui.label(i.tr("File"));
                    ui.text_edit_singleline(&mut x.change_file)
                        .labelled_by(fl.id);
                    ui.checkbox(
                        &mut x.change_with_extensions,
                        i.tr("Including extension points"),
                    );
                    if ui.button(i.tr("Export project changes")).clicked() {
                        let (p, f, e) = (
                            x.change_project.trim().to_string(),
                            x.change_file.trim().to_string(),
                            x.change_with_extensions,
                        );
                        asks.push(Box::new(move |s: &mut AppState| {
                            s.export_config_project_changes(&p, Path::new(&f), e)
                        }));
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    ui.checkbox(
                        &mut x.change_update_existing,
                        i.tr("Update existing projects"),
                    );
                    if ui.button(i.tr("Import project changes")).clicked() {
                        let (f, u) = (x.change_file.trim().to_string(), x.change_update_existing);
                        asks.push(Box::new(move |s: &mut AppState| {
                            s.import_config_project_changes(
                                Path::new(&f),
                                &pc::Target::Same { update_existing: u },
                            )
                        }));
                    }
                    let nl = ui.label(i.tr("New project"));
                    ui.text_edit_singleline(&mut x.change_new_name)
                        .labelled_by(nl.id);
                    if ui.button(i.tr("Create project")).clicked() {
                        let (f, n) = (
                            x.change_file.trim().to_string(),
                            x.change_new_name.trim().to_string(),
                        );
                        asks.push(Box::new(move |s: &mut AppState| {
                            s.import_config_project_changes(Path::new(&f), &pc::Target::New(n))
                        }));
                    }
                });
            });
        egui::CollapsingHeader::new(i.tr("Common model"))
            .id_salt("config_common")
            .default_open(true)
            .show(ui, |ui| {
                ui.label(if common.trim().is_empty() {
                    i.tr("Set the common model's file in the settings")
                        .to_string()
                } else {
                    common.clone()
                });
                ui.horizontal(|ui| {
                    let cl = ui.label(i.tr("Comment"));
                    ui.text_edit_singleline(&mut x.comment).labelled_by(cl.id);
                    if ui.button(i.tr("Publish")).clicked() {
                        let c = x.comment.clone();
                        asks.push(Box::new(move |s: &mut AppState| {
                            s.publish_config_model(&c)?;
                            s.exchange()?.comment.clear();
                            Ok(())
                        }));
                    }
                    if ui.button(i.tr("Fetch and apply changes")).clicked() {
                        asks.push(Box::new(|s: &mut AppState| {
                            s.fetch_config_model().map(drop)
                        }));
                    }
                    if ui.button(i.tr("Discard local changes")).clicked() {
                        asks.push(Box::new(|s: &mut AppState| s.discard_config_local()));
                    }
                });
                egui::Grid::new("config_history")
                    .striped(true)
                    .show(ui, |ui| {
                        for h in ["User", "Comment", "Libraries and projects"] {
                            ui.strong(i.tr(h));
                        }
                        ui.end_row();
                        for p in &history {
                            ui.label(&p.user);
                            ui.label(&p.comment);
                            ui.label(p.assemblies.join(", "));
                            ui.end_row();
                        }
                    });
            });
        egui::CollapsingHeader::new(i.tr("Users and rights"))
            .id_salt("config_users")
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(format!("{}: {me}", i.tr("Logged in as")));
                    if active && ui.button(i.tr("Log out")).clicked() {
                        asks.push(Box::new(|s: &mut AppState| s.logout_config()));
                    }
                });
                for (n, roles) in &users {
                    ui.horizontal(|ui| {
                        ui.label(format!("{n}: {roles}"));
                        if n != au::ADMINISTRATOR && ui.small_button(i.tr("Remove")).clicked() {
                            let n = n.clone();
                            asks.push(Box::new(move |s: &mut AppState| s.remove_config_user(&n)));
                        }
                    });
                }
                ui.horizontal_wrapped(|ui| {
                    let nl = ui.label(i.tr("User"));
                    ui.text_edit_singleline(&mut x.user_name).labelled_by(nl.id);
                    let pl = ui.label(i.tr("Password"));
                    ui.add(egui::TextEdit::singleline(&mut x.user_password).password(true))
                        .labelled_by(pl.id);
                    for r in au::Role::ALL {
                        let mut on = x.user_roles.contains(&r);
                        if ui.checkbox(&mut on, i.tr(r.label())).changed() {
                            x.user_roles.retain(|y| *y != r);
                            if on {
                                x.user_roles.push(r);
                            }
                        }
                    }
                    if ui.button(i.tr("Save user")).clicked() {
                        let (n, roles) = (x.user_name.clone(), x.user_roles.clone());
                        let pw = std::mem::take(&mut x.user_password);
                        asks.push(Box::new(move |s: &mut AppState| {
                            let pw = (!pw.is_empty()).then_some(pw.as_str());
                            s.set_config_user(&n, &roles, pw)
                        }));
                    }
                });
                for (id, text) in &rules {
                    ui.horizontal(|ui| {
                        ui.label(text);
                        if ui.small_button(i.tr("Remove")).clicked() {
                            let id = *id;
                            asks.push(Box::new(move |s: &mut AppState| s.remove_config_rule(id)));
                        }
                    });
                }
                ui.horizontal_wrapped(|ui| {
                    let sl = ui.label(i.tr("User or role"));
                    ui.text_edit_singleline(&mut x.rule_subject)
                        .labelled_by(sl.id);
                    ui.radio_value(&mut x.rule_permit, true, i.tr("may edit"));
                    ui.radio_value(&mut x.rule_permit, false, i.tr("may not edit"));
                    for (s, l) in [
                        (au::Scope::Projects, "Projects"),
                        (au::Scope::Libraries, "Libraries"),
                        (au::Scope::Any, "Any"),
                    ] {
                        ui.radio_value(&mut x.rule_scope, s, i.tr(l));
                    }
                    let pl = ui.label(i.tr("Names like"));
                    ui.text_edit_singleline(&mut x.rule_pattern)
                        .labelled_by(pl.id);
                    if ui.button(i.tr("Add rule")).clicked() {
                        let (s, p, sc, pat) = (
                            x.rule_subject.clone(),
                            x.rule_permit,
                            x.rule_scope,
                            x.rule_pattern.clone(),
                        );
                        asks.push(Box::new(move |st: &mut AppState| {
                            st.add_config_rule(&s, p, sc, &pat)
                        }));
                    }
                });
            });
        if let Some(m) = &w.message {
            ui.colored_label(ui.visuals().warn_fg_color, m);
        }
    });
    for a in asks {
        let r = a(state);
        if let Some(w) = state.config_workbench.as_mut() {
            w.message = r.err();
        }
    }
}

/// The export-model and forceful-import commands (ECU-066, ECU-069; ADR-0176).
pub fn register(r: &mut seized_core::action::ActionRegistry<AppState>) {
    use seized_core::action::{ActionDef, ActionError, Channels, Param};
    let failed = |e: String| ActionError::Failed(e);
    const EXPORT: &[Param] = &[
        Param::required("FileName", "The model exchange file to write"),
        Param::optional(
            "Assemblies",
            "The libraries and projects to export, comma-separated; none: every one",
            "",
        ),
        Param::optional(
            "Exclude",
            "The units to leave out, by absolute name, comma-separated",
            "",
        ),
    ];
    r.register(
        ActionDef::new(
            "config.export_model",
            "Export model data",
            "Export libraries and projects to a model exchange file (ECU-066)",
        )
        .params(EXPORT)
        // Called from forms, formulas and jobs, not placed on the ribbon.
        .channels(Channels::new(true, true, false)),
        move |s: &mut AppState, ctx| {
            let file = ctx.get("FileName").unwrap_or_default().trim().to_string();
            let list = |name: &str| -> Vec<String> {
                ctx.get(name)
                    .unwrap_or_default()
                    .split(',')
                    .map(str::trim)
                    .filter(|n| !n.is_empty())
                    .map(String::from)
                    .collect()
            };
            s.export_config_model(Path::new(&file), &list("Assemblies"), &list("Exclude"))
                .map(drop)
                .map_err(failed)
        },
    );
    const EXPORT_CHANGES: &[Param] = &[
        Param::required("Project", "The configurator project, by name"),
        Param::required("FileName", "The project-change file to write"),
        Param::optional(
            "WithExtensions",
            "Include the components on extension points (true or false)",
            "true",
        ),
    ];
    r.register(
        ActionDef::new(
            "config.export_project_changes",
            "Export project changes",
            "Export a project's components and values to a project-change file (ECU-067)",
        )
        .params(EXPORT_CHANGES)
        .channels(Channels::new(true, true, false)),
        move |s: &mut AppState, ctx| {
            let get = |k: &str| ctx.get(k).unwrap_or_default().trim().to_string();
            let with = get("WithExtensions") != "false";
            s.export_config_project_changes(&get("Project"), Path::new(&get("FileName")), with)
                .map_err(failed)
        },
    );
    const IMPORT_CHANGES: &[Param] = &[
        Param::required("File", "The project-change file to import"),
        Param::optional(
            "UpdateExisting",
            "Update projects that exist already (true or false)",
            "false",
        ),
    ];
    r.register(
        ActionDef::new(
            "config.import_project_changes",
            "Import project changes",
            "Import every project of a project-change file (ECU-068)",
        )
        .params(IMPORT_CHANGES)
        .channels(Channels::new(true, true, false)),
        move |s: &mut AppState, ctx| {
            let file = ctx.get("File").unwrap_or_default().trim().to_string();
            let update = ctx.get("UpdateExisting").map(str::trim) == Some("true");
            s.import_config_project_changes(
                Path::new(&file),
                &pc::Target::Same {
                    update_existing: update,
                },
            )
            .map_err(failed)
        },
    );
    const CREATE: &[Param] = &[
        Param::required("File", "The project-change file holding one project"),
        Param::required("Name", "The new project's name"),
    ];
    r.register(
        ActionDef::new(
            "config.create_project_from_changes",
            "Create project from project changes",
            "Create a new project from a project-change file (ECU-068)",
        )
        .params(CREATE)
        .channels(Channels::new(true, true, false)),
        move |s: &mut AppState, ctx| {
            let get = |k: &str| ctx.get(k).unwrap_or_default().trim().to_string();
            s.import_config_project_changes(Path::new(&get("File")), &pc::Target::New(get("Name")))
                .map_err(failed)
        },
    );
    const IMPORT: &[Param] = &[
        Param::required("File", "The model exchange file to import"),
        Param::optional(
            "Into",
            "The project or library to import, by name; none: everything in the file",
            "",
        ),
    ];
    r.register(
        ActionDef::new(
            "config.import_model",
            "Import model file",
            "Import a model exchange file forcefully, overwriting what it holds (ECU-069)",
        )
        .params(IMPORT)
        .channels(Channels::new(true, true, false)),
        move |s: &mut AppState, ctx| {
            let file = ctx.get("File").unwrap_or_default().trim().to_string();
            let into = ctx.get("Into").map(str::trim).filter(|n| !n.is_empty());
            s.force_import_config_model(Path::new(&file), into)
                .map_err(failed)
        },
    );
    const COMPARE: &[Param] = &[
        Param::required("File", "The reference solution's model exchange file"),
        Param::optional(
            "Assemblies",
            "The libraries and projects to compare, comma-separated; none: every one in the file",
            "",
        ),
    ];
    r.register(
        ActionDef::new(
            "config.compare_reference",
            "Compare with reference solution",
            "List in the message log what the model lacks (+), has besides (-) and has different (!) from a reference solution (ECT-009)",
        )
        .params(COMPARE)
        .channels(Channels::new(true, true, false)),
        move |s: &mut AppState, ctx| {
            let file = ctx.get("File").unwrap_or_default().trim().to_string();
            let chosen: Vec<String> = ctx
                .get("Assemblies")
                .unwrap_or_default()
                .split(',')
                .map(str::trim)
                .filter(|n| !n.is_empty())
                .map(String::from)
                .collect();
            s.compare_config_reference(Path::new(&file), &chosen)
                .map(drop)
                .map_err(failed)
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::{Checked, test_state};
    use seized_core::config_component::{self as cc, Datum};
    use seized_core::object::ObjectId;

    fn assembly_names(state: &AppState) -> Vec<String> {
        state
            .config_doc()
            .map(|d| {
                [AssemblyKind::Library, AssemblyKind::Project]
                    .into_iter()
                    .flat_map(|k| cm::assemblies(d, k))
                    .map(|a| cm::name(a).to_string())
                    .collect()
            })
            .unwrap_or_default()
    }

    /// A workbench on model file `dir/m.sscm` sharing the common model `common`.
    fn copy(dir: &Path, common: &Path) -> Checked {
        std::fs::create_dir_all(dir).unwrap();
        let mut s = test_state(dir);
        s.settings
            .set(
                crate::config_workbench_ui::CONNECTION_SETTING,
                Value::Text(String::new()),
            )
            .unwrap();
        s.settings
            .set(
                COMMON_MODEL_SETTING,
                Value::Text(common.display().to_string()),
            )
            .unwrap();
        s.open_configurator().unwrap();
        s.switch_model(&dir.join("m.sscm"), false).unwrap();
        s
    }

    #[test]
    fn the_tutorial_compares_a_solution_with_its_reference() {
        // ECT-009 AC (T11.63): an unmodified copy of the feeder's reference library shows no
        // differences; deleting a component shows a plus entry in the message log.
        let tmp = tempfile::tempdir().unwrap();
        let mut teacher = copy(&tmp.path().join("teacher"), &tmp.path().join("c.sscm"));
        teacher.add_feeder_sample().unwrap();
        let reference = tmp.path().join("reference.sscmx");
        let lib = seized_core::config_examples::MECHATRONIC.to_string();
        teacher
            .export_config_model(&reference, std::slice::from_ref(&lib), &[])
            .unwrap();
        let mut student = copy(&tmp.path().join("student"), &tmp.path().join("c.sscm"));
        student
            .run_config_command(
                "config.import_model",
                &[Datum::Str(reference.display().to_string())],
            )
            .unwrap();
        let file = reference.display().to_string();
        let mut c = seized_core::action::ActionContext::from([("File", file.as_str())]);
        student
            .run_action(None, "config.compare_reference", &mut c)
            .unwrap();
        let last = |s: &Checked| -> Vec<String> {
            let a = s
                .config_workbench
                .as_ref()
                .unwrap()
                .log
                .actions
                .last()
                .unwrap();
            a.children.iter().map(|e| e.text.clone()).collect()
        };
        assert_eq!(last(&student), ["No differences"]);
        let gripper =
            seized_core::config_examples::class_name(student.config_doc().unwrap(), "Feeder")
                .unwrap();
        let id = cc::class_named(student.config_doc().unwrap(), &gripper)
            .unwrap()
            .id;
        student.delete_config_objects(&[id]).unwrap();
        let mut c = seized_core::action::ActionContext::from([("File", file.as_str())]);
        student
            .run_action(None, "config.compare_reference", &mut c)
            .unwrap();
        let lines = last(&student);
        assert!(
            lines.iter().any(|l| *l == format!("+ {gripper}")),
            "{lines:?}"
        );
    }

    fn class_comment(s: &AppState, name: &str) -> String {
        cc::class_named(s.config_doc().unwrap(), name)
            .unwrap()
            .text(cm::COMMENT_KEY)
            .to_string()
    }

    fn set_comment(s: &mut AppState, id: ObjectId, text: &str) {
        s.config_commit(
            "Comment",
            vec![seized_core::command::Change::set(
                id,
                cm::COMMENT_KEY,
                Value::Text(text.into()),
            )],
        )
        .unwrap();
    }

    #[test]
    fn the_export_command_writes_the_project_and_the_import_command_brings_it_back() {
        // ECU-066 AC, ECU-069 AC.
        let tmp = tempfile::tempdir().unwrap();
        let (a, b) = (tmp.path().join("a"), tmp.path().join("b"));
        let common = tmp.path().join("common.sscmx");
        let mut s = copy(&a, &common);
        let l = s
            .new_config_assembly(AssemblyKind::Library, "L", &["Base".into()])
            .unwrap();
        s.new_config_class(l, "Motor", cc::MECHATRONIC).unwrap();
        s.new_config_assembly(AssemblyKind::Project, "Plant", &["L".into()])
            .unwrap();
        let file = tmp.path().join("out").join("plant.sscmx");
        let f = file.display().to_string();
        s.run_config_command(
            "config.export_model",
            &[
                Datum::Str(f.clone()),
                Datum::List(vec![Datum::Str("Plant".into())]),
            ],
        )
        .unwrap();
        let x = Exchange::parse(&std::fs::read_to_string(&file).unwrap()).unwrap();
        assert_eq!(x.assemblies, ["L", "Plant"], "with the library it imports");
        let mut t = copy(&b, &common);
        t.run_config_command("config.import_model", &[Datum::Str(f)])
            .unwrap();
        let names = assembly_names(&t);
        assert!(names.contains(&"Plant".to_string()), "{names:?}");
        assert!(cc::class_named(t.config_doc().unwrap(), "L.Motor").is_some());
        // The whole information model exported and imported into an empty model compares
        // equal (ECA-069).
        let all = tmp.path().join("all.sscmx");
        s.export_config_model(&all, &[], &[]).unwrap();
        let mut e = copy(&tmp.path().join("e"), &common);
        e.import_config_model(&all, &[], Mode::Add, None).unwrap();
        assert!(cx::same_model(
            s.config_doc().unwrap(),
            e.config_doc().unwrap()
        ));
        assert!(
            t.run_config_command("config.import_model", &[Datum::Str("nowhere.sscmx".into())])
                .is_err()
        );
    }

    #[test]
    fn publish_fetch_conflicts_and_discard_through_the_common_model() {
        // ECM-031 AC, ECM-030 AC (two users change one comment), ECC-022.
        let tmp = tempfile::tempdir().unwrap();
        let common = tmp.path().join("shared").join("common.sscmx");
        let mut ann = copy(&tmp.path().join("ann"), &common);
        let l = ann
            .new_config_assembly(AssemblyKind::Library, "L", &["Base".into()])
            .unwrap();
        let motor = ann.new_config_class(l, "Motor", cc::MECHATRONIC).unwrap();
        ann.save_model().unwrap();
        assert!(
            ann.publish_config_model(" ").is_err(),
            "a comment is needed"
        );
        ann.publish_config_model("Motor added").unwrap();
        // Another working copy fetches the publication; the history shows it.
        let mut ben = copy(&tmp.path().join("ben"), &common);
        assert!(ben.fetch_config_model().unwrap());
        assert!(cc::class_named(ben.config_doc().unwrap(), "L.Motor").is_some());
        let h = ben.config_history();
        assert_eq!(h.len(), 1);
        assert_eq!(h[0].comment, "Motor added");
        // Both change the comment; Ann publishes first, Ben is told to fetch first.
        set_comment(&mut ann, motor, "Ann's");
        set_comment(&mut ben, motor, "Ben's");
        ann.publish_config_model("comment").unwrap();
        let e = ben.publish_config_model("mine").unwrap_err();
        assert!(e.contains("fetch first"), "{e}");
        assert!(!ben.fetch_config_model().unwrap(), "a conflict waits");
        let p = ben
            .config_workbench
            .as_ref()
            .unwrap()
            .exchange
            .pending
            .clone()
            .unwrap();
        assert_eq!(p.plan.conflicts.len(), 1);
        assert!(ben.apply_config_import().is_err(), "undecided");
        // Either value resolves it; Ben takes Ann's and publishes.
        ben.resolve_config_conflict(0, Resolution::Source).unwrap();
        ben.apply_config_import().unwrap();
        assert_eq!(class_comment(&ben, "L.Motor"), "Ann's");
        ben.publish_config_model("took Ann's comment").unwrap();
        // Ben changes something unpublished and discards it.
        set_comment(&mut ben, motor, "scratch");
        ben.discard_config_local().unwrap();
        assert_eq!(class_comment(&ben, "L.Motor"), "Ann's");
        assert_eq!(ben.config_history().len(), 3);
        // Ann fetches Ben's publication without conflicts (she did not change it since).
        assert!(ann.fetch_config_model().unwrap());
    }

    #[test]
    fn update_plugins_bring_an_old_project_change_file_up_to_date() {
        // ECM-033 AC in the workbench: the model's version from its version parameter, the
        // plug-ins from their folder; a renamed class imports without conflict.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = copy(&tmp.path().join("a"), &tmp.path().join("common.sscmx"));
        let l = s
            .new_config_assembly(AssemblyKind::Library, "L", &["Base".into()])
            .unwrap();
        let line = s.new_config_class(l, "Line", cc::MECHATRONIC).unwrap();
        let motor = s.new_config_class(l, "Motor", cc::MECHATRONIC).unwrap();
        s.config_commit("levels", cc::set_levels(line, &["Motor".into()], true))
            .unwrap();
        let doc = s.config_doc().unwrap();
        let cs = vec![
            cc::add_parameter(doc, line, "Version", "String", "", "'Line V1.0'")
                .unwrap()
                .1,
            cc::add_installed(doc, line, "M1", "L.Motor").unwrap().1,
        ];
        s.config_commit("setup", cs).unwrap();
        let p = s
            .new_config_assembly(AssemblyKind::Project, "P", &["L".into()])
            .unwrap();
        let root = cm::mechatronic_root_of(s.config_doc().unwrap(), p).unwrap();
        s.drop_config_class(root, "L.Line").unwrap();
        s.set_model_variable(VERSION_PARAMETER_VAR, "L.Line.Version")
            .unwrap();
        assert_eq!(s.config_model_version(), "Line V1.0");
        let file = tmp.path().join("p.csv");
        s.export_config_project_changes("P", &file, true).unwrap();
        assert!(
            std::fs::read_to_string(&file)
                .unwrap()
                .starts_with("#seized-project-change;1;Line V1.0")
        );
        // The library moves on: Motor becomes Drive, version 1.1.
        s.rename_config_object(motor, "Drive").unwrap();
        let version = cc::parameters(
            s.config_doc().unwrap(),
            s.config_doc().unwrap().get(line).unwrap(),
        )[0]
        .id;
        s.config_commit(
            "version",
            vec![seized_core::command::Change::set(
                version,
                cc::FORMULA_KEY,
                Value::Text("'Line V1.1'".into()),
            )],
        )
        .unwrap();
        let target = pc::Target::New("Old".into());
        assert!(
            s.import_config_project_changes(&file, &target).is_err(),
            "Motor is gone"
        );
        let plugins = tmp.path().join("plugins");
        std::fs::create_dir_all(&plugins).unwrap();
        std::fs::write(
            plugins.join("motor-is-drive.json"),
            r#"{"target": "V1.1", "name": "Motor is Drive",
                "operations": [{"op": "replace_class_path", "from": "L.Motor", "to": "L.Drive"}]}"#,
        )
        .unwrap();
        s.settings
            .set(
                UPDATE_PLUGINS_SETTING,
                Value::Text(plugins.display().to_string()),
            )
            .unwrap();
        s.import_config_project_changes(&file, &target).unwrap();
        let doc = s.config_doc().unwrap();
        let old = cm::assemblies(doc, AssemblyKind::Project)
            .into_iter()
            .find(|a| cm::name(a) == "Old")
            .unwrap()
            .id;
        let drives = doc
            .of_class(cc::INSTANCE_CLASS)
            .filter(|o| seized_core::config_maintenance::within(doc, o.id, old))
            .filter(|o| o.text(cc::OF_KEY) == "L.Drive")
            .count();
        assert_eq!(drives, 1);
    }

    #[test]
    fn with_a_second_user_the_login_panel_shows_and_rules_hold() {
        // ECM-034 AC; T11.19 AC (projects starting with P230 yes, P240 no).
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("a");
        let mut s = copy(&dir, &tmp.path().join("common.sscmx"));
        let l = s
            .new_config_assembly(AssemblyKind::Library, "L", &["Base".into()])
            .unwrap();
        s.new_config_assembly(AssemblyKind::Project, "P230_Press", &["L".into()])
            .unwrap();
        s.new_config_assembly(AssemblyKind::Project, "P240_Saw", &["L".into()])
            .unwrap();
        s.set_config_user(au::ADMINISTRATOR, &[], Some("root"))
            .unwrap();
        s.set_config_user("eve", &[au::Role::Configurator], Some("pw"))
            .unwrap();
        // The administrator, still working, sets the rules for eve.
        s.config_workbench.as_mut().unwrap().user = Some(au::ADMINISTRATOR.into());
        s.add_config_rule("eve", true, au::Scope::Projects, "P230*")
            .unwrap();
        s.add_config_rule("eve", false, au::Scope::Projects, "P240*")
            .unwrap();
        s.save_model().unwrap();
        // The next start shows the login panel.
        s.config_workbench = None;
        s.open_configurator().unwrap();
        let mut h = egui_kittest::Harness::<Checked>::builder()
            .with_size(egui::vec2(900.0, 600.0))
            .build_ui_state(
                |ui: &mut egui::Ui, s: &mut Checked| crate::config_workbench_ui::libraries(s, ui),
                s,
            );
        h.run();
        use egui_kittest::kittest::Queryable;
        assert!(h.query_by_label("Password").is_some(), "the login panel");
        let mut s = h.into_state();
        assert!(
            s.new_config_class(l, "X", cc::MECHATRONIC).is_err(),
            "log in first"
        );
        assert!(s.login_config("eve", "wrong").is_err());
        s.login_config("eve", "pw").unwrap();
        let doc = s.config_doc().unwrap();
        let id = |n: &str| {
            cm::assemblies(doc, AssemblyKind::Project)
                .into_iter()
                .find(|a| cm::name(a) == n)
                .unwrap()
                .id
        };
        let (press, saw) = (id("P230_Press"), id("P240_Saw"));
        s.new_config_unit(press, "Hall", "").unwrap();
        let e = s.new_config_unit(saw, "Hall", "").unwrap_err();
        assert!(e.contains("may not change P240_Saw"), "{e}");
        assert!(
            s.new_config_class(l, "X", cc::MECHATRONIC).is_err(),
            "no libraries"
        );
        assert!(
            s.set_config_user("mallory", &[au::Role::Administrator], None)
                .is_err()
        );
    }

    #[test]
    fn an_import_offers_what_the_file_holds() {
        // ECA-020: every project is ticked at first, unless the preference is off.
        use egui_kittest::kittest::Queryable as _;
        let tmp = tempfile::tempdir().unwrap();
        let common = tmp.path().join("common.sscmx");
        let mut s = copy(&tmp.path().join("a"), &common);
        for name in ["Plant", "Mill"] {
            s.new_config_assembly(AssemblyKind::Project, name, &["Base".into()])
                .unwrap();
        }
        let file = tmp.path().join("x.sscmx");
        s.export_config_model(&file, &["Plant".into(), "Mill".into()], &[])
            .unwrap();
        let mut t = copy(&tmp.path().join("b"), &common);
        let begin = |t: &mut Checked| {
            t.exchange().unwrap().import = Some(crate::config_transfer_ui::Import {
                file: file.display().to_string(),
                mode: Mode::Add,
                ..Default::default()
            });
        };
        begin(&mut t);
        t.offer_config_import().unwrap();
        let m = t.exchange().unwrap().import.clone().unwrap();
        assert_eq!(Some(m.chosen), m.offered);
        t.settings
            .set(
                seized_core::config_prefs::PRESELECT_IMPORT_SETTING,
                seized_core::value::Value::Bool(false),
            )
            .unwrap();
        begin(&mut t);
        let mut h = egui_kittest::Harness::<Checked>::builder()
            .with_size(egui::vec2(1000.0, 1200.0))
            .build_ui_state(|ui: &mut egui::Ui, s: &mut Checked| view(s, ui), t);
        h.run();
        h.get_by_label("Next").click();
        h.run();
        h.run();
        let chosen = |h: &mut egui_kittest::Harness<Checked>| {
            h.state_mut()
                .exchange()
                .unwrap()
                .import
                .clone()
                .unwrap()
                .chosen
        };
        assert!(chosen(&mut h).is_empty());
        h.get_by_label("Finish").click();
        h.run();
        let names = assembly_names(h.state());
        assert!(!names.contains(&"Mill".to_string()), "nothing was ticked");
        h.get_by_label("Mill").click();
        h.run();
        h.get_by_label("Finish").click();
        h.run();
        h.run();
        assert!(h.state_mut().exchange().unwrap().import.is_none());
        let names = assembly_names(h.state());
        let w = h.state().config_workbench.as_ref().unwrap();
        assert!(
            names.contains(&"Mill".to_string()),
            "{names:?} {:?}",
            w.message
        );
        assert!(!names.contains(&"Plant".to_string()), "{names:?}");
    }

    #[test]
    fn the_view_renders_with_a_pending_conflict() {
        let tmp = tempfile::tempdir().unwrap();
        let common = tmp.path().join("common.sscmx");
        let mut s = copy(&tmp.path().join("a"), &common);
        let l = s
            .new_config_assembly(AssemblyKind::Library, "L", &["Base".into()])
            .unwrap();
        let m = s.new_config_class(l, "Motor", cc::MECHATRONIC).unwrap();
        let file = tmp.path().join("x.sscmx");
        s.export_config_model(&file, &[], &[]).unwrap();
        set_comment(&mut s, m, "changed");
        s.import_config_model(&file, &[], Mode::Add, None).unwrap();
        let mut h = egui_kittest::Harness::<Checked>::builder()
            .with_size(egui::vec2(1000.0, 800.0))
            .build_ui_state(|ui: &mut egui::Ui, s: &mut Checked| view(s, ui), s);
        h.run();
        use egui_kittest::kittest::Queryable;
        assert!(h.query_by_label("Use as global strategy").is_some());
        assert!(h.query_by_label("Fetch and apply changes").is_some());
    }

    #[test]
    fn the_export_wizard_leaves_out_what_is_unticked() {
        // ECM-030, ECA-069: libraries, then their units, then the file.
        use egui_kittest::kittest::Queryable as _;
        let tmp = tempfile::tempdir().unwrap();
        let mut s = copy(&tmp.path().join("a"), &tmp.path().join("common.sscmx"));
        let l = s
            .new_config_assembly(AssemblyKind::Library, "L", &["Base".into()])
            .unwrap();
        let u = s.new_config_unit(l, "Own", "").unwrap();
        s.new_config_class(u, "Secret", cc::MECHATRONIC).unwrap();
        s.new_config_class(l, "Motor", cc::MECHATRONIC).unwrap();
        s.new_config_assembly(AssemblyKind::Project, "P", &["L".into()])
            .unwrap();
        let mut h = egui_kittest::Harness::<Checked>::builder()
            .with_size(egui::vec2(1000.0, 900.0))
            .build_ui_state(|ui: &mut egui::Ui, s: &mut Checked| view(s, ui), s);
        h.run();
        h.get_by_label("Export model data…").click();
        h.run();
        h.get_by_label("P").click();
        h.run();
        h.get_by_label("Own").click();
        h.run();
        h.get_by_label("Next").click();
        h.run();
        let file = tmp.path().join("x.sscmx");
        let e = h.state_mut().exchange().unwrap().export.as_mut().unwrap();
        e.file = file.display().to_string();
        h.run();
        h.get_by_label("Finish").click();
        h.run();
        h.run();
        let x = read(&file).unwrap();
        assert_eq!(x.assemblies, ["L", "P"], "the library goes along");
        assert_eq!(x.excluded, ["L.Own"]);
        let classes: Vec<&str> = x
            .objects
            .values()
            .filter(|o| o.class == cc::CLASS_CLASS)
            .map(cm::name)
            .collect();
        assert_eq!(classes, ["Motor"]);
        assert!(h.state_mut().exchange().unwrap().export.is_none());
    }

    #[test]
    fn a_merged_value_has_the_type_of_the_property() {
        let doc = Document::new();
        let i = crate::i18n::I18n::default();
        let c = |v: Value| cx::Conflict {
            kind: Kind::Value,
            id: ObjectId::new(),
            name: String::new(),
            key: Some(("k".into(), 0)),
            ours: Some(v),
            theirs: None,
            text: String::new(),
        };
        let of = |v: Value, t: &str| merged_value(&doc, &i, &c(v), t);
        assert_eq!(of(Value::Bool(true), "no"), Ok(Some(Value::Bool(false))));
        assert_eq!(of(Value::Bool(true), "true"), Ok(Some(Value::Bool(true))));
        assert!(of(Value::Bool(true), "maybe").is_err());
        assert_eq!(of(Value::Int(1), "12"), Ok(Some(Value::Int(12))));
        assert!(of(Value::Int(1), "x").is_err());
        assert_eq!(
            of(Value::Text("a".into()), "b"),
            Ok(Some(Value::Text("b".into())))
        );
    }

    #[test]
    fn a_model_without_a_file_publishes_and_only_one_does_at_a_time() {
        // ECM-031: the empty connection has a last fetched state too.
        let tmp = tempfile::tempdir().unwrap();
        let common = tmp.path().join("share/common.sscmx");
        let mut s = copy(&tmp.path().join("a"), &common);
        s.settings
            .set(
                seized_core::config_prefs::TEMP_FOLDER_SETTING,
                Value::Text(tmp.path().display().to_string()),
            )
            .unwrap();
        s.settings
            .set(
                crate::config_workbench_ui::CONNECTION_SETTING,
                Value::Text("empty".into()),
            )
            .unwrap();
        s.config_workbench = None;
        s.open_configurator().unwrap();
        assert!(
            s.config_workbench
                .as_ref()
                .unwrap()
                .model
                .as_ref()
                .unwrap()
                .path
                .is_none()
        );
        let l = s
            .new_config_assembly(AssemblyKind::Library, "L", &["Base".into()])
            .unwrap();
        s.publish_config_model("first").unwrap();
        s.new_config_class(l, "Motor", cc::MECHATRONIC).unwrap();
        let lock = tmp.path().join("share/common.sscmx.lock");
        assert!(!lock.exists());
        std::fs::write(&lock, "Eve").unwrap();
        let e = s.publish_config_model("second").unwrap_err();
        assert!(e.starts_with("Eve is publishing"), "{e}");
        // One left behind does not keep everybody out for good.
        let old = std::time::SystemTime::now() - 2 * HOLD_LEFT;
        std::fs::File::options()
            .write(true)
            .open(&lock)
            .unwrap()
            .set_modified(old)
            .unwrap();
        s.publish_config_model("second").unwrap();
        assert!(!lock.exists());
        assert_eq!(s.config_history().len(), 2);
        assert_eq!(s.fetch_config_model(), Ok(true));
        // Saved to a file, the model takes the state along.
        let unsaved = s.config_base().unwrap();
        assert!(unsaved.exists());
    }
}
