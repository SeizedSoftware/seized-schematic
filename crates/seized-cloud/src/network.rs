//! How this computer reaches the network (SYS-016, ADR-0322): proxy, TLS version, log and the
//! connection test. Every request of the desktop application and the command line is made with
//! [`agent`], so that a setting here holds for all of them.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use ureq::config::ConfigBuilder;
use ureq::tls::{RootCerts, TlsConfig};
use ureq::typestate::AgentScope;

/// Which proxy the requests go through.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProxyUse {
    /// The operating system's: its settings on Windows, `HTTPS_PROXY` and its siblings
    /// elsewhere.
    #[default]
    System,
    None,
    Manual,
}

/// The TLS versions a connection may use.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Tls {
    /// 1.2 and 1.3, the best both sides know. Nothing older is built in.
    #[default]
    Standard,
    Only12,
    Only13,
}

/// The settings of the network tool, kept beside the program's settings and not in them: the
/// tool has to work when the program does not start.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Settings {
    pub proxy: ProxyUse,
    pub host: String,
    pub port: u16,
    pub user: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub password: String,
    /// Hosts reached without the proxy, separated by commas: `intranet.example, .local`.
    pub bypass: String,
    pub tls: Tls,
    /// The program that opens the sign-in page; the default browser when empty.
    pub browser: String,
    /// Sign in with the account the browser or the operating system is signed in with,
    /// without asking which one.
    pub single_sign_on: bool,
    /// Log every request, not only those that fail.
    pub log_all: bool,
}

const FILE: &str = "network.json";
const LOG: &str = "network.log";
/// A log larger than this is set aside, replacing the one before.
const LOG_SIZE: u64 = 1 << 20;

/// The log below configuration folder `config`.
pub fn log_file(config: &Path) -> PathBuf {
    config.join(LOG)
}

impl Settings {
    /// Reads settings a person exported or kept.
    pub fn parse(text: &str) -> Result<Settings, String> {
        let s: Settings = serde_json::from_str(text)
            .map_err(|e| format!("These are no network settings: {e}"))?;
        s.check()?;
        Ok(s)
    }

    /// The settings kept in `config`; the defaults without any.
    pub fn load(config: &Path) -> Result<Settings, String> {
        let file = config.join(FILE);
        match std::fs::read_to_string(&file) {
            Ok(text) => Settings::parse(&text).map_err(|e| format!("{}: {e}", file.display())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Settings::default()),
            Err(e) => Err(format!("{}: {e}", file.display())),
        }
    }

    pub fn save(&self, config: &Path) -> Result<(), String> {
        self.check()?;
        crate::private_file::write(&config.join(FILE), &self.text())
    }

    /// What is written to a file for other computers: everything but the password.
    pub fn exported(&self) -> String {
        Settings {
            password: String::new(),
            ..self.clone()
        }
        .text()
    }

    fn text(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }

    /// Whether the settings can be used.
    pub fn check(&self) -> Result<(), String> {
        self.proxy(false).map(drop)
    }

    /// The proxy for a request; none for a direct one.
    fn proxy(&self, local: bool) -> Result<Option<ureq::Proxy>, String> {
        // A server on this machine is reached directly: a proxy cannot reach the loopback
        // interface and must not see the token.
        if local {
            return Ok(None);
        }
        match self.proxy {
            ProxyUse::System => Ok(ureq::Proxy::try_from_env()),
            ProxyUse::None => Ok(None),
            ProxyUse::Manual => {
                let host = self.host.trim();
                if host.is_empty() || host.contains(['/', '@', ' ']) || self.port == 0 {
                    return Err("The proxy needs an address, without http://, and a port".into());
                }
                let mut p = ureq::Proxy::builder(ureq::ProxyProtocol::Http)
                    .host(host)
                    .port(self.port);
                if !self.user.is_empty() {
                    p = p.username(&self.user).password(&self.password);
                }
                for h in self.bypass.split([',', ';']).map(str::trim) {
                    if !h.is_empty() {
                        p = p.no_proxy(h);
                    }
                }
                p.build()
                    .map(Some)
                    .map_err(|e| format!("The proxy cannot be used: {e}"))
            }
        }
    }

    fn tls(&self) -> TlsConfig {
        let mut provider = rustls::crypto::ring::default_provider();
        provider.cipher_suites.retain(|s| match self.tls {
            Tls::Standard => true,
            Tls::Only12 => s.tls13().is_none(),
            Tls::Only13 => s.tls13().is_some(),
        });
        TlsConfig::builder()
            // Companies that look into the traffic put their own certificate there.
            .root_certs(RootCerts::PlatformVerifier)
            .unversioned_rustls_crypto_provider(Arc::new(provider))
            .build()
    }
}

/// The settings in force and where the log goes.
#[derive(Clone, Default)]
struct Active {
    settings: Settings,
    log: Option<PathBuf>,
}

static ACTIVE: RwLock<Option<Active>> = RwLock::new(None);

/// Uses `settings` for every request from now on, logging below `config`.
pub fn apply(settings: Settings, config: &Path) {
    let active = Active {
        settings,
        log: Some(log_file(config)),
    };
    *ACTIVE.write().unwrap_or_else(|e| e.into_inner()) = Some(active);
}

fn active() -> Active {
    let active = ACTIVE.read().unwrap_or_else(|e| e.into_inner());
    active.clone().unwrap_or_default()
}

/// How `url` is asked for, before what the caller adds.
pub fn agent(url: &str) -> Result<ConfigBuilder<AgentScope>, String> {
    config(&active().settings, url)
}

fn config(settings: &Settings, url: &str) -> Result<ConfigBuilder<AgentScope>, String> {
    Ok(ureq::Agent::config_builder()
        .proxy(settings.proxy(crate::loopback(url))?)
        .tls_config(settings.tls())
        .timeout_connect(Some(Duration::from_secs(30)))
        .middleware(Logged {
            log: active().log,
            all: settings.log_all,
        }))
}

/// Writes a line per request that failed, or per request.
struct Logged {
    log: Option<PathBuf>,
    all: bool,
}

/// The address of a request as it is logged. The log goes to whoever helps, so what may be the
/// secret of a link, and everything after `?`, stays out.
fn shown(uri: &ureq::http::Uri) -> String {
    let path: Vec<&str> = uri
        .path()
        .split('/')
        .map(|s| if s.len() > 24 { "…" } else { s })
        .collect();
    format!(
        "{}://{}{}",
        uri.scheme_str().unwrap_or(""),
        uri.host().unwrap_or(""),
        path.join("/")
    )
}

impl ureq::middleware::Middleware for Logged {
    fn handle(
        &self,
        request: ureq::http::Request<ureq::SendBody>,
        next: ureq::middleware::MiddlewareNext,
    ) -> Result<ureq::http::Response<ureq::Body>, ureq::Error> {
        let what = format!("{} {}", request.method(), shown(request.uri()));
        let start = Instant::now();
        let answer = next.handle(request);
        let (failed, how) = match &answer {
            Ok(r) => (
                r.status().is_server_error(),
                r.status().as_str().to_string(),
            ),
            Err(e) => (true, e.to_string()),
        };
        if (failed || self.all)
            && let Some(log) = &self.log
        {
            let ms = start.elapsed().as_millis();
            // A log that cannot be written stops no request.
            let _ = append(
                log,
                if failed { "ERROR" } else { "INFO" },
                &format!("{what}: {how} ({ms} ms)"),
            );
        }
        answer
    }
}

/// Adds a line to `log`.
fn append(log: &Path, level: &str, text: &str) -> std::io::Result<()> {
    if std::fs::metadata(log).is_ok_and(|m| m.len() > LOG_SIZE) {
        std::fs::rename(log, log.with_extension("old.log"))?;
    }
    if let Some(folder) = log.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let mut f = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(log)?;
    writeln!(f, "{} {level} {text}", seized_core::mail::rfc2822_now())
}

/// Something on the network the program uses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resource {
    pub name: String,
    pub url: String,
}

/// Whether a resource answered, and how fast.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tested {
    pub resource: Resource,
    pub answer: Result<u16, String>,
    pub milliseconds: u128,
}

impl Tested {
    /// Any answer shows that the way there is open, but the proxy's own refusal.
    pub fn reached(&self) -> bool {
        matches!(&self.answer, Ok(status) if *status != 407)
    }

    /// The answer in words.
    pub fn message(&self) -> String {
        match &self.answer {
            Ok(407) => "The proxy asks for a user name and password".into(),
            Ok(status) => format!("HTTP {status}"),
            Err(e) => e.clone(),
        }
    }
}

/// Asks for `resource` with `settings`, which need not be the ones in force.
pub fn test(settings: &Settings, resource: Resource) -> Tested {
    let start = Instant::now();
    let answer = config(settings, &resource.url).and_then(|c| {
        c.http_status_as_error(false)
            .timeout_global(Some(Duration::from_secs(20)))
            .build()
            .new_agent()
            .get(&resource.url)
            .call()
            .map(|r| r.status().as_u16())
            .map_err(|e| e.to_string())
    });
    Tested {
        resource,
        answer,
        milliseconds: start.elapsed().as_millis(),
    }
}

/// The results as a table for whoever helps, a line per resource below the heading.
pub fn csv(tested: &[Tested]) -> String {
    let cell = |t: &str| format!("\"{}\"", t.replace('"', "\"\"").replace(['\r', '\n'], " "));
    let mut out = String::from("Resource;Address;Reached;Message;Milliseconds\r\n");
    for t in tested {
        out += &format!(
            "{};{};{};{};{}\r\n",
            cell(&t.resource.name),
            cell(&t.resource.url),
            if t.reached() { "yes" } else { "no" },
            cell(&t.message()),
            t.milliseconds
        );
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn manual() -> Settings {
        Settings {
            proxy: ProxyUse::Manual,
            host: "proxy.example".into(),
            port: 3128,
            user: "ada".into(),
            password: "p@ss".into(),
            bypass: "intranet.example, .local".into(),
            ..Settings::default()
        }
    }

    #[test]
    fn a_proxy_holds_for_everything_but_this_computer_and_the_exceptions() {
        let p = manual().proxy(false).unwrap().unwrap();
        assert_eq!((p.host(), p.port()), ("proxy.example", 3128));
        assert_eq!((p.username(), p.password()), (Some("ada"), Some("p@ss")));
        let direct = |u: &str| p.is_no_proxy(&u.parse().unwrap());
        assert!(direct("https://intranet.example/x") && direct("https://a.local/"));
        assert!(!direct("https://cloud.example/"));
        assert!(manual().proxy(true).unwrap().is_none());
        for (host, port) in [("", 1), ("http://proxy", 1), ("proxy", 0)] {
            let s = Settings {
                host: host.into(),
                port,
                ..manual()
            };
            assert!(s.check().is_err(), "{host}:{port}");
        }
    }

    #[test]
    fn settings_are_kept_with_the_password_and_exported_without() {
        let tmp = tempfile::tempdir().unwrap();
        assert_eq!(Settings::load(tmp.path()), Ok(Settings::default()));
        manual().save(tmp.path()).unwrap();
        assert_eq!(Settings::load(tmp.path()), Ok(manual()));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let m = std::fs::metadata(tmp.path().join(FILE)).unwrap();
            assert_eq!(m.permissions().mode() & 0o777, 0o600);
        }
        let out = manual().exported();
        assert!(!out.contains("p@ss") && !out.contains("password"));
        assert_eq!(Settings::parse(&out).unwrap().host, "proxy.example");
        assert!(Settings::parse("{\"colour\": 1}").is_err());
    }

    #[test]
    fn a_forced_tls_version_leaves_the_suites_of_the_other_out() {
        let suites = |tls| {
            let t = Settings {
                tls,
                ..Settings::default()
            }
            .tls();
            let p = t.unversioned_rustls_crypto_provider().clone().unwrap();
            let new = p
                .cipher_suites
                .iter()
                .filter(|s| s.tls13().is_some())
                .count();
            (p.cipher_suites.len() - new > 0, new > 0)
        };
        assert_eq!(suites(Tls::Standard), (true, true));
        assert_eq!(suites(Tls::Only12), (true, false));
        assert_eq!(suites(Tls::Only13), (false, true));
    }

    #[test]
    fn without_a_network_every_resource_fails_and_has_its_row() {
        // SYS-016 AC. Nothing listens on port 1; names below .invalid never resolve.
        let resources = [
            "http://127.0.0.1:1/health",
            "https://nowhere.invalid/list.json",
        ];
        let direct = Settings {
            proxy: ProxyUse::None,
            ..Settings::default()
        };
        let tested: Vec<Tested> = resources
            .map(|url| Resource {
                name: "The \"list\"; one".into(),
                url: url.into(),
            })
            .into_iter()
            .map(|r| test(&direct, r))
            .collect();
        assert!(tested.iter().all(|t| !t.reached()), "{tested:?}");
        let csv = csv(&tested);
        let rows: Vec<&str> = csv.lines().collect();
        assert_eq!(rows.len(), 1 + resources.len(), "{csv}");
        assert!(rows[1].starts_with("\"The \"\"list\"\"; one\";\"http://127.0.0.1:1/health\";no;"));
    }

    #[test]
    fn the_log_names_no_secret() {
        let u = "https://cloud.example:8443/api/v1/links/0123456789abcdef0123456789abcdef?key=x";
        assert_eq!(
            shown(&u.parse().unwrap()),
            "https://cloud.example/api/v1/links/…"
        );
        let tmp = tempfile::tempdir().unwrap();
        let log = log_file(tmp.path());
        std::fs::write(&log, vec![b'x'; LOG_SIZE as usize + 1]).unwrap();
        append(&log, "ERROR", "GET https://a.example/: refused").unwrap();
        let text = std::fs::read_to_string(&log).unwrap();
        assert!(
            text.ends_with(" ERROR GET https://a.example/: refused\n"),
            "{text}"
        );
        assert!(tmp.path().join("network.old.log").is_file());
    }
}
