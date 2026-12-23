//! What Seized Schematic leaves in the user's own data folder for the programs that control it
//! (ADR-0223): one file per listening port, and the list of the installations this user has
//! started. The folder takes the place of the Windows registry and works on every system.

use std::io::Write;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// Names another folder than the user's (for tests and for separate environments).
pub const DIR_ENV: &str = "SEIZED_REMOTE_DIR";

const INSTALLATIONS: &str = "installations.json";

/// The folder: `$SEIZED_REMOTE_DIR`, else `seized/remote` in the user's local data folder. It
/// is not in the configuration folder, because that one may be shared between users, and the
/// files here let their reader control the program.
pub fn dir() -> Option<PathBuf> {
    std::env::var_os(DIR_ENV).map(PathBuf::from).or_else(|| {
        directories::BaseDirs::new().map(|b| b.data_local_dir().join("seized").join("remote"))
    })
}

/// A program installed on this computer, as it was when this user last started it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Installation {
    pub variant: String,
    pub version: String,
    /// 64 or 32.
    pub bits: u32,
    /// The program file.
    pub path: PathBuf,
}

/// A running instance that takes calls.
#[derive(Clone, Serialize, Deserialize)]
pub struct Server {
    pub variant: String,
    pub version: String,
    pub port: u16,
    pub pid: u32,
    /// `http://127.0.0.1:49152`, with the service name if it has one.
    pub url: String,
    /// Lets programs of the same user in; made anew at every start.
    pub token: String,
}

/// Without the token, so that it reaches no log.
impl std::fmt::Debug for Server {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Server")
            .field("variant", &self.variant)
            .field("version", &self.version)
            .field("port", &self.port)
            .field("pid", &self.pid)
            .field("url", &self.url)
            .finish_non_exhaustive()
    }
}

/// Writes `text` to `path` so that only the user can read it, and whole or not at all.
pub fn write_private(path: &Path, text: &str) -> std::io::Result<()> {
    let dir = path.parent().unwrap_or(Path::new("."));
    std::fs::create_dir_all(dir)?;
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let temporary = dir.join(format!(".{name}.{}", std::process::id()));
    let _ = std::fs::remove_file(&temporary);
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    // On Windows the user's data folder is already closed to other users.
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let written = options
        .open(&temporary)
        .and_then(|mut f| f.write_all(text.as_bytes()))
        .and_then(|()| std::fs::rename(&temporary, path));
    if written.is_err() {
        let _ = std::fs::remove_file(&temporary);
    }
    written
}

fn read<T: for<'a> Deserialize<'a>>(path: &Path) -> Option<T> {
    serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()
}

/// The file in `dir` the server on `port` is announced in.
pub fn server_file(dir: &Path, port: u16) -> PathBuf {
    dir.join(format!("{port}.json"))
}

/// Announces `server` in `dir`, in place of what was announced for its port before.
pub fn announce(dir: &Path, server: &Server) -> std::io::Result<()> {
    write_private(
        &server_file(dir, server.port),
        &serde_json::to_string(server)?,
    )
}

/// Takes `server`'s announcement back, unless another instance has the port by now.
pub fn withdraw(dir: &Path, server: &Server) {
    let file = server_file(dir, server.port);
    if read::<Server>(&file).is_some_and(|s| s.token == server.token) {
        let _ = std::fs::remove_file(file);
    }
}

/// The instances announced in `dir`, by port, the crashed ones too.
pub fn announced(dir: &Path) -> Vec<Server> {
    let mut list: Vec<Server> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| {
            let name = e.file_name();
            name.to_str()
                .and_then(|n| n.strip_suffix(".json"))
                .is_some_and(|n| n.parse::<u16>().is_ok())
        })
        .filter_map(|e| read(&e.path()))
        .collect();
    list.sort_by_key(|s| s.port);
    list
}

/// The installations noted in `dir` whose program file still exists.
pub fn installations(dir: &Path) -> Vec<Installation> {
    let mut list: Vec<Installation> = read(&dir.join(INSTALLATIONS)).unwrap_or_default();
    list.retain(|i| i.path.is_file());
    list
}

/// Notes that `this` was started, in place of what was noted for its program file before.
pub fn note_installation(dir: &Path, this: &Installation) -> std::io::Result<()> {
    let mut list = installations(dir);
    if list.contains(this) {
        return Ok(());
    }
    list.retain(|i| i.path != this.path);
    list.push(this.clone());
    list.sort_by(|a, b| a.path.cmp(&b.path));
    write_private(&dir.join(INSTALLATIONS), &serde_json::to_string(&list)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn server(port: u16, token: &str) -> Server {
        Server {
            variant: "Seized Schematic".into(),
            version: "1.0.0".into(),
            port,
            pid: 1,
            url: format!("http://127.0.0.1:{port}"),
            token: token.into(),
        }
    }

    #[test]
    fn servers_are_announced_by_port_and_withdrawn_by_their_own_instance_only() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("remote");
        assert!(announced(&dir).is_empty());
        announce(&dir, &server(49160, "a")).unwrap();
        announce(&dir, &server(49152, "b")).unwrap();
        let ports: Vec<u16> = announced(&dir).iter().map(|s| s.port).collect();
        assert_eq!(ports, [49152, 49160]);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(dir.join("49160.json")).unwrap();
            assert_eq!(mode.permissions().mode() & 0o777, 0o600);
        }
        // Another instance took the port over: the first one leaves its entry alone.
        announce(&dir, &server(49160, "c")).unwrap();
        withdraw(&dir, &server(49160, "a"));
        assert_eq!(announced(&dir).len(), 2);
        withdraw(&dir, &server(49160, "c"));
        assert_eq!(announced(&dir).len(), 1);
        assert!(!format!("{:?}", server(1, "secret")).contains("secret"));
    }

    #[test]
    fn installations_are_noted_once_and_forgotten_with_their_program() {
        let tmp = tempfile::tempdir().unwrap();
        let program = tmp.path().join("seized-schematic");
        std::fs::write(&program, "").unwrap();
        let mut this = Installation {
            variant: "Seized Schematic".into(),
            version: "1.0.0".into(),
            bits: 64,
            path: program.clone(),
        };
        note_installation(tmp.path(), &this).unwrap();
        this.version = "1.1.0".into();
        note_installation(tmp.path(), &this).unwrap();
        assert_eq!(installations(tmp.path()), [this]);
        std::fs::remove_file(program).unwrap();
        assert!(installations(tmp.path()).is_empty());
    }
}
