//! The server as a service of the operating system (T14.5, ADR-0227; spec ECA-007, ECA-052):
//! `seized-server service install` registers `serve` with systemd, launchd or the Windows
//! service manager under a name of its own, so that several versions run side by side, and
//! `service uninstall` stops and removes it. The data directory stays. The synchronizer of
//! harness libraries (ADR-0286) is installed the same way.

use std::path::{Path, PathBuf};
use std::process::Command;

/// A service to install.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Service {
    pub name: String,
    /// What the service manager shows for it.
    pub title: String,
    /// The program the service runs: this one.
    pub program: PathBuf,
    /// The data directory; the service runs in it.
    pub data: PathBuf,
    /// The program's arguments. On Windows they lead to [`run`].
    pub arguments: Vec<String>,
    /// Whether it writes nothing outside the data directory.
    pub confined: bool,
    /// The account it runs as; none: the data directory's owner (on Windows, a virtual
    /// account of the service's own).
    pub user: Option<String>,
}

/// Whether `name` can name a service on every system: it becomes a file name and a word of a
/// command line.
pub fn check_name(name: &str) -> Result<(), String> {
    let ok = !name.is_empty()
        && name.len() <= 80
        && name.starts_with(|c: char| c.is_ascii_alphanumeric())
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'));
    if ok {
        Ok(())
    } else {
        Err(format!(
            "'{name}' is no service name (letters, digits, '-', '_' and '.', at most 80)"
        ))
    }
}

/// `text` as one word of a systemd command line: quoted, with the characters systemd replaces
/// (`%` specifiers, `$` variables) doubled.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn systemd_word(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' | '\\' => {
                out.push('\\');
                out.push(c);
            }
            '%' | '$' => {
                out.push(c);
                out.push(c);
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// The systemd unit of `s`, running as `user`.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn systemd_unit(s: &Service, user: &str) -> String {
    let command: Vec<String> = std::iter::once(s.program.display().to_string())
        .chain(s.arguments.iter().cloned())
        .map(|w| systemd_word(&w))
        .collect();
    // A path is no command line: only its specifiers are replaced.
    let data = s.data.display().to_string().replace('%', "%%");
    let rights = if s.confined {
        format!(
            "# It writes its data directory and nothing else.\n\
             ProtectSystem=strict\n\
             ReadWritePaths=\"{data}\"\n"
        )
    } else {
        "ProtectSystem=full\n".to_string()
    };
    format!(
        "[Unit]\n\
         Description={title} ({name})\n\
         After=network-online.target\n\
         Wants=network-online.target\n\
         \n\
         [Service]\n\
         # Starting reports a program or a folder that is not there.\n\
         Type=exec\n\
         User={user}\n\
         ExecStart={command}\n\
         WorkingDirectory={data}\n\
         Restart=on-failure\n\
         {rights}\
         PrivateTmp=true\n\
         NoNewPrivileges=true\n\
         \n\
         [Install]\n\
         WantedBy=multi-user.target\n",
        title = s.title,
        name = s.name,
        command = command.join(" "),
    )
}

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn xml(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// The launchd job of `s`, running as `user`.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn launchd_job(s: &Service, user: &str) -> String {
    let arguments: String = std::iter::once(s.program.display().to_string())
        .chain(s.arguments.iter().cloned())
        .map(|w| format!("    <string>{}</string>\n", xml(&w)))
        .collect();
    let log = xml(&s.data.join("service.log").display().to_string());
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \
         \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
         <plist version=\"1.0\">\n<dict>\n\
         \x20 <key>Label</key><string>{name}</string>\n\
         \x20 <key>UserName</key><string>{user}</string>\n\
         \x20 <key>ProgramArguments</key>\n  <array>\n{arguments}  </array>\n\
         \x20 <key>WorkingDirectory</key><string>{data}</string>\n\
         \x20 <key>StandardErrorPath</key><string>{log}</string>\n\
         \x20 <key>RunAtLoad</key><true/>\n\
         \x20 <key>KeepAlive</key><true/>\n\
         </dict>\n</plist>\n",
        name = xml(&s.name),
        user = xml(user),
        data = xml(&s.data.display().to_string()),
    )
}

/// Runs a system command; its error output is the error.
fn system(program: &str, args: &[&str]) -> Result<String, String> {
    let out = Command::new(program)
        .args(args)
        .output()
        .map_err(|e| format!("{program}: {e}"))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
    } else {
        Err(format!(
            "{program} {}: {}",
            args.join(" "),
            String::from_utf8_lossy(&out.stderr).trim()
        ))
    }
}

/// The account a service of `s` runs as: the one named, else the data directory's owner. Never
/// the administrator without being told so: the server answers the network.
#[cfg(unix)]
fn account(s: &Service) -> Result<String, String> {
    use std::os::unix::fs::MetadataExt;
    if let Some(u) = &s.user {
        return system("id", &["-un", u]).map_err(|_| format!("there is no user '{u}'"));
    }
    let uid = std::fs::metadata(&s.data)
        .map_err(|e| format!("{}: {e}", s.data.display()))?
        .uid();
    if uid == 0 {
        return Err(format!(
            "{} belongs to root: give it to an account of the server's own, or name one with --user",
            s.data.display()
        ));
    }
    system("id", &["-un", &uid.to_string()])
}

#[cfg(unix)]
fn write_new(file: &Path, text: &str, name: &str) -> Result<(), String> {
    use std::io::Write;
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(file)
        .map_err(|e| match e.kind() {
            std::io::ErrorKind::AlreadyExists => {
                format!("there is a service '{name}' already: uninstall it, or take another name")
            }
            _ => format!("{}: {e}", file.display()),
        })?;
    f.write_all(text.as_bytes())
        .map_err(|e| format!("{}: {e}", file.display()))
}

#[cfg(target_os = "linux")]
mod manager {
    use super::*;

    fn unit_file(name: &str) -> PathBuf {
        Path::new("/etc/systemd/system").join(format!("{name}.service"))
    }

    pub fn install(s: &Service) -> Result<(), String> {
        let unit = systemd_unit(s, &account(s)?);
        write_new(&unit_file(&s.name), &unit, &s.name)?;
        system("systemctl", &["daemon-reload"])?;
        system("systemctl", &["enable", "--now", &s.name]).map(|_| ())
    }

    pub fn uninstall(name: &str) -> Result<(), String> {
        let file = unit_file(name);
        if !file.is_file() {
            return Err(format!("there is no service '{name}'"));
        }
        system("systemctl", &["disable", "--now", name])?;
        std::fs::remove_file(&file).map_err(|e| format!("{}: {e}", file.display()))?;
        system("systemctl", &["daemon-reload"]).map(|_| ())
    }
}

#[cfg(target_os = "macos")]
mod manager {
    use super::*;

    fn job_file(name: &str) -> PathBuf {
        Path::new("/Library/LaunchDaemons").join(format!("{name}.plist"))
    }

    pub fn install(s: &Service) -> Result<(), String> {
        let job = launchd_job(s, &account(s)?);
        let file = job_file(&s.name);
        write_new(&file, &job, &s.name)?;
        system(
            "launchctl",
            &["bootstrap", "system", &file.display().to_string()],
        )
        .map(|_| ())
    }

    pub fn uninstall(name: &str) -> Result<(), String> {
        let file = job_file(name);
        if !file.is_file() {
            return Err(format!("there is no service '{name}'"));
        }
        system("launchctl", &["bootout", &format!("system/{name}")])?;
        std::fs::remove_file(&file).map_err(|e| format!("{}: {e}", file.display()))
    }
}

#[cfg(windows)]
mod manager {
    use super::*;
    use std::ffi::{OsStr, OsString};
    use std::time::{Duration, Instant};
    use windows_service::service::{
        ServiceAccess, ServiceErrorControl, ServiceInfo, ServiceStartType, ServiceState,
        ServiceType,
    };
    use windows_service::service_manager::{ServiceManager, ServiceManagerAccess};

    /// The system's error with its cause, which the crate's own text leaves out.
    pub fn text(e: windows_service::Error) -> String {
        match e {
            windows_service::Error::Winapi(e) => e.to_string(),
            e => e.to_string(),
        }
    }

    fn manager(access: ServiceManagerAccess) -> Result<ServiceManager, String> {
        ServiceManager::local_computer(None::<&str>, access).map_err(text)
    }

    pub fn install(s: &Service) -> Result<(), String> {
        let m = manager(ServiceManagerAccess::CONNECT | ServiceManagerAccess::CREATE_SERVICE)?;
        // A virtual account exists for its service only and needs no password.
        let account = s
            .user
            .clone()
            .unwrap_or_else(|| format!("NT SERVICE\\{}", s.name));
        let service = m
            .create_service(
                &ServiceInfo {
                    name: OsString::from(&s.name),
                    display_name: OsString::from(format!("{} ({})", s.title, s.name)),
                    service_type: ServiceType::OWN_PROCESS,
                    start_type: ServiceStartType::AutoStart,
                    error_control: ServiceErrorControl::Normal,
                    executable_path: s.program.clone(),
                    launch_arguments: s.arguments.iter().map(OsString::from).collect(),
                    dependencies: vec![],
                    account_name: Some(OsString::from(&account)),
                    account_password: None,
                },
                ServiceAccess::START | ServiceAccess::CHANGE_CONFIG | ServiceAccess::QUERY_STATUS,
            )
            .map_err(text)?;
        service.set_description(&s.title).map_err(text)?;
        // The account may write the data directory, which the administrator made.
        super::system(
            "icacls",
            &[
                &s.data.display().to_string(),
                "/grant",
                &format!("{account}:(OI)(CI)M"),
                "/T",
                "/Q",
            ],
        )?;
        service.start::<&OsStr>(&[]).map_err(text)?;
        let since = Instant::now();
        loop {
            match service.query_status().map_err(text)?.current_state {
                ServiceState::Running => return Ok(()),
                ServiceState::Stopped => {
                    return Err(format!(
                        "the service '{}' ended at once; see {}",
                        s.name,
                        s.data.join(super::LOG).display()
                    ));
                }
                _ if since.elapsed() > Duration::from_secs(30) => {
                    return Err(format!("the service '{}' does not start", s.name));
                }
                _ => std::thread::sleep(Duration::from_millis(200)),
            }
        }
    }

    pub fn uninstall(name: &str) -> Result<(), String> {
        let m = manager(ServiceManagerAccess::CONNECT)?;
        let service = m
            .open_service(
                name,
                ServiceAccess::QUERY_STATUS | ServiceAccess::STOP | ServiceAccess::DELETE,
            )
            .map_err(text)?;
        if service.query_status().map_err(text)?.current_state != ServiceState::Stopped {
            service.stop().map_err(text)?;
        }
        // Stopped before it is deleted, so that the name is free when this returns.
        let since = Instant::now();
        while service.query_status().map_err(text)?.current_state != ServiceState::Stopped {
            if since.elapsed() > Duration::from_secs(30) {
                return Err(format!("the service '{name}' does not stop"));
            }
            std::thread::sleep(Duration::from_millis(200));
        }
        service.delete().map_err(text)
    }
}

/// The file in the data directory that says why a Windows service ended: it has no console.
#[cfg(windows)]
const LOG: &str = "service.log";

/// Installs service `s` and starts it, now and with the system.
pub fn install(s: &Service) -> Result<(), String> {
    check_name(&s.name)?;
    if !s.data.is_dir() {
        return Err(format!("{} is no folder", s.data.display()));
    }
    manager::install(s)
}

/// Stops service `name` and removes it; its data directory stays.
pub fn uninstall(name: &str) -> Result<(), String> {
    check_name(name)?;
    manager::uninstall(name)
}

/// What a service does until it is stopped: dropped, it ends.
#[cfg(windows)]
pub type Work = Box<dyn std::any::Any>;

/// Runs as the Windows service the service manager started: `serve` starts its work, which
/// ends when the manager asks for it.
#[cfg(windows)]
pub fn run(
    name: &str,
    data: &Path,
    serve: impl FnOnce() -> Result<Work, String> + Send + 'static,
) -> Result<(), String> {
    windows_entry::run(name, data, Box::new(serve))
}

#[cfg(windows)]
mod windows_entry {
    use super::*;
    use std::ffi::OsString;
    use std::sync::{Mutex, mpsc};
    use std::time::Duration;
    use windows_service::service::{
        ServiceControl, ServiceControlAccept, ServiceExitCode, ServiceState, ServiceStatus,
        ServiceType,
    };
    use windows_service::service_control_handler::{self, ServiceControlHandlerResult};
    use windows_service::{define_windows_service, service_dispatcher};

    type Serve = Box<dyn FnOnce() -> Result<Work, String> + Send>;

    /// What the entry function, which the system calls without a context, runs.
    static JOB: Mutex<Option<(String, PathBuf, Serve)>> = Mutex::new(None);

    define_windows_service!(entry, main);

    pub fn run(name: &str, data: &Path, serve: Serve) -> Result<(), String> {
        *JOB.lock().map_err(|e| e.to_string())? =
            Some((name.to_string(), data.to_path_buf(), serve));
        service_dispatcher::start(name, entry).map_err(manager::text)
    }

    fn main(_: Vec<OsString>) {
        let Some((name, data, serve)) = JOB.lock().ok().and_then(|mut j| j.take()) else {
            return;
        };
        if let Err(e) = serve_until_stopped(&name, serve) {
            // Nowhere else to say it; a log that cannot be written changes nothing.
            let _ = std::fs::write(data.join(LOG), format!("{e}\r\n"));
        }
    }

    fn serve_until_stopped(name: &str, serve: Serve) -> Result<(), String> {
        let (stop, stopped) = mpsc::channel();
        let handle = service_control_handler::register(name, move |c| match c {
            ServiceControl::Interrogate => ServiceControlHandlerResult::NoError,
            ServiceControl::Stop | ServiceControl::Shutdown => {
                let _ = stop.send(());
                ServiceControlHandlerResult::NoError
            }
            _ => ServiceControlHandlerResult::NotImplemented,
        })
        .map_err(manager::text)?;
        let report = |state, exit| {
            handle
                .set_service_status(ServiceStatus {
                    service_type: ServiceType::OWN_PROCESS,
                    current_state: state,
                    controls_accepted: if state == ServiceState::Running {
                        ServiceControlAccept::STOP | ServiceControlAccept::SHUTDOWN
                    } else {
                        ServiceControlAccept::empty()
                    },
                    exit_code: ServiceExitCode::ServiceSpecific(exit),
                    checkpoint: 0,
                    wait_hint: Duration::from_secs(20),
                    process_id: None,
                })
                .map_err(manager::text)
        };
        report(ServiceState::StartPending, 0)?;
        let running = match serve() {
            Ok(r) => r,
            Err(e) => {
                report(ServiceState::Stopped, 1)?;
                return Err(e);
            }
        };
        report(ServiceState::Running, 0)?;
        let _ = stopped.recv();
        report(ServiceState::StopPending, 0)?;
        drop(running);
        report(ServiceState::Stopped, 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn service() -> Service {
        Service {
            name: "seized-2".into(),
            program: "/opt/seized schematic/seized-server".into(),
            data: "/srv/100% data".into(),
            title: "Seized Schematic server".into(),
            arguments: [
                "serve",
                "--data",
                "/srv/100% data",
                "--mail-from",
                "a$b\"c@x",
            ]
            .map(String::from)
            .to_vec(),
            confined: true,
            user: None,
        }
    }

    #[test]
    fn a_service_name_is_a_plain_word() {
        for ok in ["seized-server", "Seized_1.2", "a"] {
            assert_eq!(check_name(ok), Ok(()));
        }
        for bad in ["", "-x", "../etc", "a b", "a/b", "a\\b", "ü"] {
            assert!(check_name(bad).is_err(), "{bad}");
        }
        assert!(check_name(&"a".repeat(81)).is_err());
    }

    #[test]
    fn the_systemd_unit_quotes_paths_and_doubles_what_systemd_replaces() {
        let u = systemd_unit(&service(), "seized");
        assert!(u.contains("User=seized\n"), "{u}");
        assert!(
            u.contains(
                "ExecStart=\"/opt/seized schematic/seized-server\" \"serve\" \"--data\" \
                 \"/srv/100%% data\" \"--mail-from\" \"a$$b\\\"c@x\"\n"
            ),
            "{u}"
        );
        assert!(u.contains("WorkingDirectory=/srv/100%% data\n"), "{u}");
        assert!(u.contains("ReadWritePaths=\"/srv/100%% data\"\n"), "{u}");
        // The synchronizer writes the libraries, wherever they lie.
        let free = Service {
            confined: false,
            ..service()
        };
        let u = systemd_unit(&free, "seized");
        assert!(u.contains("ProtectSystem=full\nPrivateTmp=true\n"), "{u}");
    }

    #[test]
    fn the_launchd_job_is_well_formed_and_holds_every_argument() {
        let mut s = service();
        s.arguments.push("<a&b>".into());
        let job = launchd_job(&s, "seized");
        assert!(job.contains("<string>&lt;a&amp;b&gt;</string>"), "{job}");
        assert!(job.contains("<key>Label</key><string>seized-2</string>"));
        assert_eq!(job.matches("    <string>").count(), 1 + s.arguments.len());
    }

    #[cfg(unix)]
    #[test]
    fn nothing_is_installed_without_a_data_directory() {
        let e = install(&service()).unwrap_err();
        assert!(e.contains("is no folder"), "{e}");
    }
}
