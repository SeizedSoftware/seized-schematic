//! The startup configuration file (T11.58, ADR-0182; spec ECA-055, ECA-056, ECA-057, ECA-061,
//! ECA-065): its format, `%NAME%` expansion, the options it sets and the settings they
//! override, and the one rule resolving resource paths.
//!
//! One token per line; an option starts with `-` and its value is the next line unless that
//! starts with `-`; empty lines, lines beginning with a blank and `;` lines are ignored; `#`
//! starts a trailing comment. Host options come before `-vmargs`, runtime options (`-Xms`,
//! `-Xmx`, `-Xss`, `-Dname=value`) after it.

use std::path::{Path, PathBuf};

use crate::value::Value;

/// The runtime marker: what follows are runtime options.
pub const RUNTIME_MARKER: &str = "-vmargs";

/// The command-line option naming another startup file (ECA-056).
pub const STARTUP_FILE_OPTION: &str = "-startup";

/// The host options with a value (ECA-056); the others are flags, whose value is optional
/// (`-showlocation` with or without an alias).
const VALUED: [&str; 6] = [
    "-startup",
    "-data",
    "-configuration",
    "-nl",
    "-perspective",
    "-pluginCustomization",
];

/// The host options known (ECA-056), flags and valued ones.
const HOST: [&str; 11] = [
    "-startup",
    "-data",
    "-configuration",
    "-nl",
    "-perspective",
    "-pluginCustomization",
    "-showlocation",
    "-consoleLog",
    "-nosplash",
    "-clean",
    "-console",
];

/// A startup file read: host options in order with their values, runtime options as
/// written.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StartupFile {
    pub host: Vec<(String, Option<String>)>,
    pub runtime: Vec<String>,
}

/// The tokens of startup file text: comments, blank-led and empty lines dropped.
fn tokens(text: &str) -> Vec<String> {
    text.lines()
        .filter(|l| !l.is_empty() && !l.starts_with([' ', '\t']) && !l.starts_with(';'))
        .map(|l| l.split('#').next().unwrap_or("").trim_end().to_string())
        .filter(|l| !l.is_empty())
        .collect()
}

/// Reads tokens (a file's lines, or a command line's words) into host and runtime options.
pub fn read_tokens(tokens: &[String]) -> StartupFile {
    let mut f = StartupFile::default();
    let mut runtime = false;
    let mut k = 0;
    while k < tokens.len() {
        let t = &tokens[k];
        k += 1;
        if runtime {
            f.runtime.push(t.clone());
            continue;
        }
        if t == RUNTIME_MARKER {
            runtime = true;
            continue;
        }
        let value = tokens
            .get(k)
            .filter(|v| !v.starts_with('-') || VALUED.contains(&t.as_str()))
            .cloned();
        if value.is_some() {
            k += 1;
        }
        f.host.push((t.clone(), value));
    }
    f
}

/// Reads startup file text (ECA-055).
pub fn parse(text: &str) -> StartupFile {
    read_tokens(&tokens(text))
}

impl StartupFile {
    /// This file with `more` (a batch invocation's options) after it: a later option wins.
    pub fn and(mut self, more: StartupFile) -> StartupFile {
        self.host.extend(more.host);
        self.runtime.extend(more.runtime);
        self
    }
}

/// Splits a command line into the startup options it carries (ECA-055's batch invocation:
/// the known host options with their values, and everything from `-vmargs` on) and the
/// rest, the program's own command line.
pub fn split_command_line(args: &[String]) -> (Vec<String>, Vec<String>) {
    let mut startup = Vec::new();
    let mut rest = Vec::new();
    let mut k = 0;
    while k < args.len() {
        let a = &args[k];
        if a == RUNTIME_MARKER {
            startup.extend(args[k..].iter().cloned());
            break;
        }
        if HOST.contains(&a.as_str()) {
            startup.push(a.clone());
            if let Some(v) = args.get(k + 1).filter(|v| {
                !v.starts_with('-') && !v.starts_with('/') || VALUED.contains(&a.as_str())
            }) {
                startup.push(v.clone());
                k += 1;
            }
        } else {
            rest.push(a.clone());
        }
        k += 1;
    }
    (startup, rest)
}

/// `text` with `%NAME%` replaced by environment variable `NAME` and `%%` by `%` (ADR-0182);
/// an unresolved name is an error naming it.
pub fn expand(text: &str, env: impl Fn(&str) -> Option<String>) -> Result<String, String> {
    let mut out = String::new();
    let mut rest = text;
    while let Some(at) = rest.find('%') {
        out.push_str(&rest[..at]);
        let after = &rest[at + 1..];
        if let Some(r) = after.strip_prefix('%') {
            out.push('%');
            rest = r;
            continue;
        }
        let end = after
            .find('%')
            .ok_or_else(|| format!("{text}: a % without its closing %"))?;
        let name = &after[..end];
        let value = env(name)
            .ok_or_else(|| format!("{text}: the environment variable {name} is not set"))?;
        out.push_str(&value);
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    Ok(out)
}

/// What the startup sets (ECA-056, ECA-057, ECA-061).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Startup {
    /// `-data`: the workspace, where projects are kept.
    pub workspace: Option<PathBuf>,
    /// `-configuration`: the configuration folder.
    pub configuration: Option<PathBuf>,
    /// `-nl`: the dialog language (`de`, `en`, `de_DE`…).
    pub language: Option<String>,
    /// `-perspective`: the configurator perspective opened at start.
    pub perspective: Option<String>,
    /// `-showlocation [alias]`: the workspace, and the alias, in the window title.
    pub show_location: Option<Option<String>>,
    /// `-consoleLog`: the system messages also on the standard error output.
    pub console_log: bool,
    /// `-Xss`: the stack size, which sets how deep formulas may nest.
    pub stack_bytes: Option<usize>,
    /// `-Duser.name`: the user the program goes by.
    pub user_name: Option<String>,
    /// `-Dconfigurator.pause_calculation`: the button pausing recalculation.
    pub pause_calculation: bool,
    /// The web configurator's options (ADR-0187): with a port, the program serves browsers.
    pub web: WebStartup,
    /// `-Dconfigurator.source.<absolute name>.<field>`: a data source's connection, by the
    /// name of the environment variable that says the same (ECA-062).
    pub sources: std::collections::BTreeMap<String, String>,
    /// Settings the options override, by path (ADR-0182).
    pub settings: Vec<(String, Value)>,
    /// What was accepted and has no effect here, for the log.
    pub notes: Vec<String>,
}

/// The web configurator's startup options (ADR-0187; ECA-006, ECA-008, ECA-059): the server
/// port, the base and session model folders, the download alias, and the web application's
/// model, component, initial form, name and idle time.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct WebStartup {
    pub port: Option<u16>,
    /// The address of this computer listened on; 127.0.0.1 when none is given.
    pub bind: Option<std::net::IpAddr>,
    pub max_sessions: Option<usize>,
    pub base_models: Option<PathBuf>,
    pub session_models: Option<PathBuf>,
    pub download_alias: Option<String>,
    pub model: Option<String>,
    pub component: Option<String>,
    pub form: Option<String>,
    pub app: Option<String>,
    pub idle_seconds: Option<u64>,
}

/// A size such as `2m`, `512k` or `1048576`, in bytes.
fn size(text: &str) -> Option<usize> {
    let t = text.trim().to_lowercase();
    let (digits, factor) = match t.chars().last()? {
        'k' => (&t[..t.len() - 1], 1 << 10),
        'm' => (&t[..t.len() - 1], 1 << 20),
        'g' => (&t[..t.len() - 1], 1 << 30),
        _ => (t.as_str(), 1),
    };
    digits.parse::<usize>().ok().map(|n| n * factor)
}

/// The runtime properties (`-Dname=value`) that set a setting, and its type (ADR-0182).
const PROPERTY_SETTINGS: [(&str, &str, bool); 6] = [
    (
        "configurator.connection",
        "user.configurator.connection",
        false,
    ),
    (
        "configurator.global_resource_path",
        "user.configurator.global_resource_path",
        false,
    ),
    (
        "jobserver.worker.autostart",
        "user.jobserver.worker.autostart",
        true,
    ),
    (
        "jobserver.worker.definitions",
        "user.jobserver.worker.definitions",
        false,
    ),
    ("jobserver.server", "user.jobserver.server", false),
    (
        "jobserver.worker.repository",
        "user.jobserver.worker.repository",
        false,
    ),
];

/// What the runtime properties overriding a data source's connection start with (ECA-062).
const SOURCE_PROPERTY: &str = "configurator.source.";

impl Startup {
    /// What startup file `f` sets, its values expanded with `env` (ECA-055 to ECA-061). An
    /// unresolved `%NAME%` or an unreadable value is an error, which ends the start.
    pub fn of(f: &StartupFile, env: impl Fn(&str) -> Option<String>) -> Result<Startup, String> {
        let mut s = Startup::default();
        let x = |v: &str| expand(v, &env);
        for (name, value) in &f.host {
            let value = value.as_deref().map(x).transpose()?;
            let need = || value.clone().ok_or_else(|| format!("{name} needs a value"));
            match name.as_str() {
                "-startup" => {}
                "-data" => s.workspace = Some(PathBuf::from(need()?)),
                "-configuration" => s.configuration = Some(PathBuf::from(need()?)),
                "-nl" => s.language = Some(need()?),
                "-perspective" => s.perspective = Some(need()?),
                "-showlocation" => s.show_location = Some(value.clone()),
                "-consoleLog" | "-console" => s.console_log = true,
                "-nosplash" | "-clean" | "-pluginCustomization" => {
                    s.notes.push(format!("{name} has no effect here"));
                }
                other => s.notes.push(format!("{other} is not a startup option")),
            }
        }
        for r in &f.runtime {
            let r = x(r)?;
            if let Some(v) = r.strip_prefix("-Xss") {
                s.stack_bytes = Some(size(v).ok_or_else(|| format!("{r}: no stack size"))?);
            } else if r.starts_with("-Xms") || r.starts_with("-Xmx") {
                s.notes.push(format!(
                    "{r} has no effect: the program asks for memory as it goes"
                ));
            } else if let Some(p) = r.strip_prefix("-D") {
                let (k, v) = p.split_once('=').unwrap_or((p, "true"));
                let truth = |v: &str| v.trim().eq_ignore_ascii_case("true");
                match k {
                    "user.name" => s.user_name = Some(v.to_string()),
                    "user.language" | "osgi.nl" => s.language = Some(v.to_string()),
                    "configurator.pause_calculation" => s.pause_calculation = truth(v),
                    "configurator.server_port" => {
                        s.web.port = Some(
                            v.trim()
                                .parse()
                                .ok()
                                .filter(|p| *p > 0)
                                .ok_or_else(|| format!("{r}: a port 1 to 65535"))?,
                        );
                    }
                    "configurator.bind_address" => {
                        s.web.bind = Some(
                            v.trim()
                                .parse()
                                .map_err(|_| format!("{r}: an IP address of this computer"))?,
                        );
                    }
                    "configurator.max_sessions" => {
                        s.web.max_sessions = Some(
                            v.trim()
                                .parse()
                                .ok()
                                .filter(|n| *n > 0)
                                .ok_or_else(|| format!("{r}: a whole number above 0"))?,
                        );
                    }
                    "configurator.base_models" => s.web.base_models = Some(PathBuf::from(v)),
                    "configurator.session_models" => {
                        s.web.session_models = Some(PathBuf::from(v));
                    }
                    "configurator.download_alias" => s.web.download_alias = Some(v.to_string()),
                    "configurator.web_model" => s.web.model = Some(v.to_string()),
                    "configurator.web_component" => s.web.component = Some(v.to_string()),
                    "configurator.web_form" => s.web.form = Some(v.to_string()),
                    "configurator.web_app" => s.web.app = Some(v.to_string()),
                    "configurator.idle_seconds" => {
                        s.web.idle_seconds = Some(
                            v.trim()
                                .parse()
                                .map_err(|_| format!("{r}: whole seconds"))?,
                        );
                    }
                    "jobserver.worker.slots" => {
                        let n: i64 = v
                            .trim()
                            .parse()
                            .ok()
                            .filter(|n| (1..=99).contains(n))
                            .ok_or_else(|| format!("{r}: 1 to 99 parallel jobs"))?;
                        s.settings
                            .push(("user.jobserver.worker.slots".into(), Value::Int(n)));
                    }
                    _ if k.starts_with(SOURCE_PROPERTY) => {
                        let (source, field) = k[SOURCE_PROPERTY.len()..]
                            .rsplit_once('.')
                            .filter(|(_, f)| ["url", "user", "password", "table"].contains(f))
                            .ok_or_else(|| {
                                // The value may be a password.
                                format!("-D{k}: a data source's url, user, password or table")
                            })?;
                        s.sources.insert(
                            crate::config_source::override_name(source, field),
                            v.to_string(),
                        );
                    }
                    _ => match PROPERTY_SETTINGS.iter().find(|(p, _, _)| *p == k) {
                        Some((_, path, true)) => {
                            s.settings.push(((*path).into(), Value::Bool(truth(v))));
                        }
                        Some((_, path, false)) => {
                            s.settings
                                .push(((*path).into(), Value::Text(v.to_string())));
                        }
                        None => s.notes.push(format!("-D{k} has no effect here")),
                    },
                }
            } else {
                s.notes.push(format!("{r} is not a runtime option"));
            }
        }
        if let Some(w) = &s.workspace {
            s.settings.push((
                "user.projects_dir".into(),
                Value::Text(w.display().to_string()),
            ));
        }
        if let Some(l) = &s.language {
            let code = l.split(['_', '-']).next().unwrap_or(l).to_lowercase();
            if code != "de" && code != "en" {
                return Err(format!("-nl {l}: the languages are de and en"));
            }
            s.settings
                .push(("user.gui.language".into(), Value::Text(code)));
        }
        if let Some(p) = &s.perspective {
            s.settings.push((
                "user.configurator.perspective".into(),
                Value::Text(p.clone()),
            ));
        }
        Ok(s)
    }
}

/// Where resource path `p` lies (ADR-0182): an absolute path as it is; a relative one in the
/// global resource root, else in the installation folder. Nothing is created.
pub fn resolve_resource(p: &str, root: Option<&Path>, install: &Path) -> PathBuf {
    let path = Path::new(p.trim());
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        root.filter(|r| !r.as_os_str().is_empty())
            .unwrap_or(install)
            .join(path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env(name: &str) -> Option<String> {
        match name {
            "HOME" => Some("/home/ada".into()),
            "MODELS" => Some("/srv/models".into()),
            _ => None,
        }
    }

    #[test]
    fn the_format_comments_and_sections() {
        let f = parse(
            "; a comment line\n-showlocation\n-data\n%HOME%/workspace # the workspace\n  ignored\n\n-nosplash\n-vmargs\n-Dconfigurator.connection=file:%MODELS%/m.sscm\n-Xmx1536m\n-Xss2m\n",
        );
        assert_eq!(
            f.host,
            [
                ("-showlocation".to_string(), None),
                ("-data".to_string(), Some("%HOME%/workspace".to_string())),
                ("-nosplash".to_string(), None),
            ]
        );
        assert_eq!(f.runtime.len(), 3);
        let s = Startup::of(&f, env).unwrap();
        assert_eq!(s.workspace, Some(PathBuf::from("/home/ada/workspace")));
        assert_eq!(s.show_location, Some(None));
        assert_eq!(s.stack_bytes, Some(2 << 20));
        assert!(s.settings.contains(&(
            "user.configurator.connection".to_string(),
            Value::Text("file:/srv/models/m.sscm".into())
        )));
        assert!(s.notes.iter().any(|n| n.contains("-Xmx1536m")));
        // ECA-062: a data source's connection.
        let f = parse("-vmargs\n-Dconfigurator.source.L.Data.Parts.url=host=db\n");
        let s = Startup::of(&f, env).unwrap();
        assert_eq!(
            s.sources.get("SEIZED_CONFIG_L_DATA_PARTS_URL").unwrap(),
            "host=db"
        );
        let f = parse("-vmargs\n-Dconfigurator.source.L.Data.pwd=secret\n");
        let e = Startup::of(&f, env).unwrap_err();
        assert!(!e.contains("secret"), "{e}");
    }

    #[test]
    fn the_web_configurator_options() {
        // ECA-006: a stand-alone install converted by three options; ECA-059: paths take
        // environment variables.
        let f = parse(
            "-vmargs\n-Dconfigurator.server_port=7171\n-Dconfigurator.base_models=%MODELS%/base\n-Dconfigurator.session_models=%MODELS%/sessions\n-Dconfigurator.download_alias=https://cfg.example.com\n-Dconfigurator.web_model=Plant\n-Dconfigurator.web_component=P.M1\n-Dconfigurator.web_form=start\n-Dconfigurator.idle_seconds=600\n-Dconfigurator.bind_address=0.0.0.0\n-Dconfigurator.max_sessions=20\n",
        );
        let s = Startup::of(&f, env).unwrap();
        assert_eq!(s.web.port, Some(7171));
        assert_eq!(s.web.base_models, Some(PathBuf::from("/srv/models/base")));
        assert_eq!(
            s.web.session_models,
            Some(PathBuf::from("/srv/models/sessions"))
        );
        assert_eq!(
            s.web.download_alias.as_deref(),
            Some("https://cfg.example.com")
        );
        assert_eq!(s.web.model.as_deref(), Some("Plant"));
        assert_eq!(s.web.component.as_deref(), Some("P.M1"));
        assert_eq!(s.web.form.as_deref(), Some("start"));
        assert_eq!(s.web.idle_seconds, Some(600));
        assert!(Startup::of(&parse("-vmargs\n-Dconfigurator.server_port=x\n"), env).is_err());
        assert_eq!(
            Startup::of(&parse(""), env).unwrap().web,
            WebStartup::default()
        );
    }

    #[test]
    fn expansion_and_unresolved_names() {
        // ADR-0182: %NAME%, %% and an unresolved name ending the start.
        assert_eq!(expand("%HOME%/x %% y", env).unwrap(), "/home/ada/x % y");
        let e = expand("%NOPE%/x", env).unwrap_err();
        assert!(e.contains("NOPE"), "{e}");
        let f = parse("-data\n%NOPE%\n");
        assert!(Startup::of(&f, env).is_err());
    }

    #[test]
    fn a_batch_invocation_adds_to_the_file() {
        // ECA-055 AC: a batch invocation naming another file; its own options win.
        let args: Vec<String> = [
            "-startup",
            "other.ini",
            "-showlocation",
            "Alias",
            "project.ssch",
            "/Frame:3",
            "-vmargs",
            "-Xss4m",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        let (startup, rest) = split_command_line(&args);
        assert_eq!(rest, ["project.ssch", "/Frame:3"]);
        let cmd = read_tokens(&startup);
        assert_eq!(cmd.host[0], ("-startup".into(), Some("other.ini".into())));
        let file = parse("-showlocation\nOld\n-vmargs\n-Xss1m\n");
        let s = Startup::of(&file.and(cmd), env).unwrap();
        assert_eq!(s.show_location, Some(Some("Alias".into())));
        assert_eq!(s.stack_bytes, Some(4 << 20));
    }

    #[test]
    fn languages_and_the_resource_rule() {
        let s = Startup::of(&parse("-nl\nde_DE\n"), env).unwrap();
        assert!(
            s.settings
                .contains(&("user.gui.language".into(), Value::Text("de".into())))
        );
        assert!(Startup::of(&parse("-nl\nfr\n"), env).is_err());
        let install = Path::new("/opt/seized");
        assert_eq!(
            resolve_resource("/abs/x", Some(Path::new("/res")), install),
            PathBuf::from("/abs/x")
        );
        assert_eq!(
            resolve_resource("ecad", Some(Path::new("/res")), install),
            PathBuf::from("/res/ecad")
        );
        assert_eq!(
            resolve_resource("ecad", None, install),
            PathBuf::from("/opt/seized/ecad")
        );
    }
}
