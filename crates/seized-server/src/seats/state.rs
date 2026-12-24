//! What the seat server keeps: one file in its data directory, written anew with each change.

use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};

use seized_core::config_auth::hash_password;
use seized_core::seats::{Configuration, FORMAT, Loan, ModuleRequest, Role, same};
use seized_store::file_lock::FileLock;
use serde::{Deserialize, Serialize};

use super::pairing::Standby;

const FILE: &str = "seats.json";
const LOCK: &str = "seats.lock";
/// What `init` says before the password.
pub const INITIAL: &str = "Administrator password (shown once): ";

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Stored {
    pub format: u32,
    pub role: Role,
    /// The administrator's, hashed.
    pub password: String,
    /// As the administrator last applied it, and as the service uses it.
    pub applied: Configuration,
    pub published: Configuration,
    /// Users with a password here, by name, with its hash.
    #[serde(default)]
    pub accounts: BTreeMap<String, String>,
    #[serde(default)]
    pub loans: Vec<Loan>,
    #[serde(default)]
    pub requests: Vec<ModuleRequest>,
    /// The secret the two servers share.
    pub pairing: String,
    #[serde(default)]
    pub standby: Standby,
}

impl Stored {
    pub fn load(dir: &Path) -> Result<Stored, String> {
        let file = dir.join(FILE);
        let wrong = |e: String| format!("{}: {e}", file.display());
        let text = match std::fs::read_to_string(&file) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Err(format!(
                    "{} is no seat server's data directory: set it up with seized-server seats init",
                    dir.display()
                ));
            }
            Err(e) => return Err(wrong(e.to_string())),
        };
        #[derive(Deserialize)]
        struct Version {
            format: u32,
        }
        let v: Version = serde_json::from_str(&text).map_err(|e| wrong(e.to_string()))?;
        if v.format > FORMAT {
            return Err(wrong(
                "a newer version of the server wrote this; it cannot be downgraded".into(),
            ));
        }
        serde_json::from_str(&text).map_err(|e| wrong(e.to_string()))
    }

    /// Writes it, readable by the server's account only. A crash leaves the old or the new
    /// file, never half of one.
    pub fn save(&self, dir: &Path) -> Result<(), String> {
        let file = dir.join(FILE);
        let wrong = |e: String| format!("{}: {e}", file.display());
        let text = serde_json::to_vec_pretty(self).map_err(|e| wrong(e.to_string()))?;
        // The crate makes its files private to their owner.
        let mut new = tempfile::NamedTempFile::new_in(dir).map_err(|e| wrong(e.to_string()))?;
        new.write_all(&text)
            .and_then(|()| new.as_file().sync_all())
            .map_err(|e| wrong(e.to_string()))?;
        new.persist(&file)
            .map(drop)
            .map_err(|e| wrong(e.to_string()))
    }

    pub fn log_dir(&self, dir: &Path) -> PathBuf {
        match self.published.log_directory.trim() {
            "" => dir.join("log"),
            d => dir.join(d),
        }
    }

    pub fn account(&self, user: &str) -> Option<(&str, &str)> {
        self.accounts
            .iter()
            .find(|(n, _)| same(n, user))
            .map(|(n, h)| (n.as_str(), h.as_str()))
    }
}

/// Takes the data directory for this process.
pub(super) fn lock(dir: &Path) -> Result<FileLock, String> {
    let file = dir.join(LOCK);
    let open = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&file)
        .map_err(|e| format!("{}: {e}", file.display()))?;
    FileLock::exclusive(open).map_err(|_| format!("a seat server is running on {}", dir.display()))
}

/// A password people can read and type: 100 random bits.
fn password() -> String {
    const LETTERS: &[u8; 32] = b"abcdefghijkmnpqrstuvwxyz23456789";
    let random = crate::secret();
    let mut out = String::new();
    // Two hexadecimal digits give a letter each; the version digits of the number behind the
    // secret are fixed, so more are taken than needed for 100 bits.
    for (k, pair) in random.as_bytes().chunks(2).take(24).enumerate() {
        let digits = std::str::from_utf8(pair).unwrap_or("0");
        let n = usize::from_str_radix(digits, 16).unwrap_or(0) % LETTERS.len();
        if k > 0 && k % 6 == 0 {
            out.push('-');
        }
        out.push(char::from(LETTERS[n]));
    }
    out
}

/// Whether `dir` is a data directory this version can serve.
pub fn check(dir: &Path) -> Result<(), String> {
    Stored::load(dir).map(drop)
}

/// Sets up data directory `dir` for a server in `role`; the administrator's password, shown
/// this once.
pub fn init(dir: &Path, role: Role) -> Result<String, String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let _lock = lock(dir)?;
    if dir.join(FILE).exists() {
        return Err(format!("{} is set up already", dir.display()));
    }
    let password = password();
    Stored {
        format: FORMAT,
        role,
        password: hash_password(&password)?,
        applied: Configuration::default(),
        published: Configuration::default(),
        accounts: BTreeMap::new(),
        loans: Vec::new(),
        requests: Vec::new(),
        pairing: match role {
            Role::Primary => crate::secret(),
            Role::Standby => String::new(),
        },
        standby: Standby::default(),
    }
    .save(dir)?;
    Ok(password)
}

/// Gives the administrator of `dir` a new password, for one that is lost. The server must not
/// run.
pub fn reset_password(dir: &Path) -> Result<String, String> {
    let _lock = lock(dir)?;
    let mut s = Stored::load(dir)?;
    let password = password();
    s.password = hash_password(&password)?;
    s.save(dir).map(|()| password)
}

/// Brings the data of `dir` to this version without starting the server (SYS-030).
pub fn upgrade(dir: &Path) -> Result<(), String> {
    let _lock = lock(dir)?;
    let mut s = Stored::load(dir)?;
    s.format = FORMAT;
    s.applied.format = FORMAT;
    s.published.format = FORMAT;
    s.save(dir)
}
