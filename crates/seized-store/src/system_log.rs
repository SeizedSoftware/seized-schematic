//! The system message log (T5.32, ADR-0084; spec RPT-014): every runtime event of every
//! session in a database file, numbered by module and sequence, with its severity and time;
//! messages may nest under a parent.
//!
//! The file starts afresh once it outgrows [`ROTATE_BYTES`]: on the next start it becomes
//! the backup (the previous backup is discarded) and a new file begins.

use std::path::{Path, PathBuf};

use rusqlite::{Connection, OptionalExtension, params};

/// The size above which the log is rotated on the next start (RPT-014: 30 MB).
pub const ROTATE_BYTES: u64 = 30 * 1024 * 1024;

/// How serious a system message is (RPT-014).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    /// A function done; the program runs normally.
    Note,
    /// It works, but may cause problems later.
    Warning,
    /// A function is unavailable; a restart is advised.
    Error,
    /// An undefined state; restart at once.
    Fatal,
}

impl Severity {
    pub const ALL: [Severity; 4] = [
        Severity::Note,
        Severity::Warning,
        Severity::Error,
        Severity::Fatal,
    ];

    pub fn code(self) -> i64 {
        self as i64
    }

    pub fn from_code(c: i64) -> Severity {
        Severity::ALL
            .into_iter()
            .find(|s| s.code() == c)
            .unwrap_or(Severity::Error)
    }

    pub fn label(self) -> &'static str {
        match self {
            Severity::Note => "Note",
            Severity::Warning => "Warning",
            Severity::Error => "Error",
            Severity::Fatal => "Fatal error",
        }
    }
}

/// The modules system messages come from: the first three digits of their numbers.
pub mod modules {
    pub const APPLICATION: u32 = 1;
    pub const CHECK_RUN: u32 = 2;
    pub const IMPORT: u32 = 3;
    pub const PARTS: u32 = 4;
    pub const MASTER_DATA: u32 = 5;
    /// Compressing and cleaning up projects (PRJ-040, PRJ-044).
    pub const PROJECT: u32 = 6;
    /// Scripts: what they write and why they failed (AUTO-010, ADR-0093).
    pub const SCRIPTS: u32 = 7;
    /// Automated processing: the steps that failed (AUTO-005, ADR-0094).
    pub const AUTOMATION: u32 = 8;
    /// Plugins: lifecycle failures and their messages (API-002, ADR-0096).
    pub const PLUGINS: u32 = 9;
    /// Exports: what they left out (RTE-033).
    pub const EXPORT: u32 = 10;
}

/// One run of the program (RPT-014: a node of the viewer).
#[derive(Debug, Clone, PartialEq)]
pub struct LogSession {
    pub id: i64,
    pub process: u32,
    pub editor: String,
    pub workstation: String,
    pub started: i64,
}

/// One system message.
#[derive(Debug, Clone, PartialEq)]
pub struct LogEntry {
    pub id: i64,
    pub session: i64,
    pub parent: Option<i64>,
    /// Module × 1000 + sequence.
    pub number: u32,
    pub severity: Severity,
    pub time: i64,
    pub text: String,
}

/// The open log of this session.
pub struct SystemLog {
    conn: Connection,
    path: PathBuf,
    session: i64,
}

fn schema(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS session (
            id INTEGER PRIMARY KEY,
            process INTEGER NOT NULL,
            editor TEXT NOT NULL,
            workstation TEXT NOT NULL,
            started INTEGER NOT NULL
        );
        CREATE TABLE IF NOT EXISTS entry (
            id INTEGER PRIMARY KEY,
            session INTEGER NOT NULL REFERENCES session(id),
            parent INTEGER REFERENCES entry(id),
            number INTEGER NOT NULL,
            severity INTEGER NOT NULL,
            time INTEGER NOT NULL,
            text TEXT NOT NULL
        );
        CREATE INDEX IF NOT EXISTS entry_session ON entry(session);",
    )
}

/// The backup a rotated log becomes.
pub fn backup_path(path: &Path) -> PathBuf {
    path.with_extension("bak.db")
}

/// Rotates `path` when it outgrew `limit` bytes: it becomes the backup, the previous backup
/// discarded. Returns whether it rotated.
pub fn rotate_if_large(path: &Path, limit: u64) -> std::io::Result<bool> {
    let Ok(meta) = std::fs::metadata(path) else {
        return Ok(false);
    };
    if meta.len() <= limit {
        return Ok(false);
    }
    let backup = backup_path(path);
    if backup.exists() {
        std::fs::remove_file(&backup)?;
    }
    std::fs::rename(path, &backup)?;
    Ok(true)
}

impl SystemLog {
    /// Opens (creating) the log at `path` for a new session, rotating it first when it
    /// outgrew [`ROTATE_BYTES`].
    pub fn open(
        path: &Path,
        process: u32,
        editor: &str,
        workstation: &str,
        now: i64,
    ) -> Result<SystemLog, String> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        rotate_if_large(path, ROTATE_BYTES).map_err(|e| e.to_string())?;
        let conn = Connection::open(path).map_err(|e| e.to_string())?;
        schema(&conn).map_err(|e| e.to_string())?;
        conn.execute(
            "INSERT INTO session (process, editor, workstation, started) VALUES (?1, ?2, ?3, ?4)",
            params![process, editor, workstation, now],
        )
        .map_err(|e| e.to_string())?;
        let session = conn.last_insert_rowid();
        Ok(SystemLog {
            conn,
            path: path.to_path_buf(),
            session,
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn session(&self) -> i64 {
        self.session
    }

    /// Records a message of this session; returns its id (a parent for messages under it).
    pub fn log(
        &self,
        module: u32,
        sequence: u32,
        severity: Severity,
        text: &str,
        parent: Option<i64>,
        now: i64,
    ) -> Result<i64, String> {
        self.conn
            .execute(
                "INSERT INTO entry (session, parent, number, severity, time, text)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    self.session,
                    parent,
                    module * 1000 + sequence % 1000,
                    severity.code(),
                    now,
                    text
                ],
            )
            .map_err(|e| e.to_string())?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn sessions(&self) -> Result<Vec<LogSession>, String> {
        sessions(&self.conn)
    }

    pub fn entries(&self, session: Option<i64>) -> Result<Vec<LogEntry>, String> {
        entries(&self.conn, session)
    }
}

/// A log file opened to read (RPT-014: another or an archived log).
pub struct LogFile {
    conn: Connection,
}

impl LogFile {
    pub fn open(path: &Path) -> Result<LogFile, String> {
        let conn = Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
            .map_err(|e| e.to_string())?;
        let has: Option<String> = conn
            .query_row(
                "SELECT name FROM sqlite_master WHERE type = 'table' AND name = 'entry'",
                [],
                |r| r.get(0),
            )
            .optional()
            .map_err(|e| e.to_string())?;
        if has.is_none() {
            return Err(format!("{} is no system message log", path.display()));
        }
        Ok(LogFile { conn })
    }

    pub fn sessions(&self) -> Result<Vec<LogSession>, String> {
        sessions(&self.conn)
    }

    pub fn entries(&self, session: Option<i64>) -> Result<Vec<LogEntry>, String> {
        entries(&self.conn, session)
    }
}

fn sessions(conn: &Connection) -> Result<Vec<LogSession>, String> {
    let mut st = conn
        .prepare("SELECT id, process, editor, workstation, started FROM session ORDER BY id")
        .map_err(|e| e.to_string())?;
    let rows = st
        .query_map([], |r| {
            Ok(LogSession {
                id: r.get(0)?,
                process: r.get(1)?,
                editor: r.get(2)?,
                workstation: r.get(3)?,
                started: r.get(4)?,
            })
        })
        .map_err(|e| e.to_string())?;
    rows.collect::<Result<_, _>>().map_err(|e| e.to_string())
}

fn entries(conn: &Connection, session: Option<i64>) -> Result<Vec<LogEntry>, String> {
    let sql = "SELECT id, session, parent, number, severity, time, text FROM entry
               WHERE ?1 IS NULL OR session = ?1 ORDER BY id";
    let mut st = conn.prepare(sql).map_err(|e| e.to_string())?;
    let rows = st
        .query_map(params![session], |r| {
            Ok(LogEntry {
                id: r.get(0)?,
                session: r.get(1)?,
                parent: r.get(2)?,
                number: r.get(3)?,
                severity: Severity::from_code(r.get(4)?),
                time: r.get(5)?,
                text: r.get(6)?,
            })
        })
        .map_err(|e| e.to_string())?;
    rows.collect::<Result<_, _>>().map_err(|e| e.to_string())
}

/// The messages as CSV (RPT-014: export), with their session's editor and workstation.
pub fn to_csv(sessions: &[LogSession], entries: &[LogEntry]) -> String {
    let mut rows = vec![vec![
        "session".to_string(),
        "process".into(),
        "editor".into(),
        "workstation".into(),
        "number".into(),
        "severity".into(),
        "time".into(),
        "parent".into(),
        "text".into(),
    ]];
    for e in entries {
        let s = sessions.iter().find(|s| s.id == e.session);
        rows.push(vec![
            e.session.to_string(),
            s.map(|s| s.process.to_string()).unwrap_or_default(),
            s.map(|s| s.editor.clone()).unwrap_or_default(),
            s.map(|s| s.workstation.clone()).unwrap_or_default(),
            format!("{:06}", e.number),
            e.severity.label().to_string(),
            e.time.to_string(),
            e.parent.map(|p| p.to_string()).unwrap_or_default(),
            e.text.clone(),
        ]);
    }
    seized_core::csv::write(&rows, ';')
}

/// Converts log file `path` to CSV next to it (RPT-014: the standalone converter); returns
/// the CSV file.
pub fn convert_to_csv(path: &Path) -> Result<PathBuf, String> {
    let log = LogFile::open(path)?;
    let csv = to_csv(&log.sessions()?, &log.entries(None)?);
    let out = path.with_extension("csv");
    std::fs::write(&out, csv).map_err(|e| format!("{}: {e}", out.display()))?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sessions_log_nested_messages_and_export_them() {
        // RPT-014: numbered messages with severity per session, nested; CSV export; another
        // log opened to read; rotation above the limit.
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("system.db");
        let first = SystemLog::open(&path, 11, "anna", "ws1", 100).unwrap();
        let parent = first
            .log(
                modules::IMPORT,
                1,
                Severity::Warning,
                "Import refused rows",
                None,
                101,
            )
            .unwrap();
        first
            .log(
                modules::IMPORT,
                2,
                Severity::Warning,
                "Line 3: bad",
                Some(parent),
                101,
            )
            .unwrap();
        drop(first);
        let second = SystemLog::open(&path, 12, "anna", "ws1", 200).unwrap();
        second
            .log(
                modules::APPLICATION,
                5,
                Severity::Error,
                "Disk full",
                None,
                201,
            )
            .unwrap();
        assert_eq!(second.sessions().unwrap().len(), 2);
        let mine = second.entries(Some(second.session())).unwrap();
        assert_eq!(mine.len(), 1);
        assert_eq!(mine[0].number, 1005);
        let all = second.entries(None).unwrap();
        assert_eq!(all.len(), 3);
        assert_eq!(all[1].parent, Some(all[0].id));
        let csv = to_csv(&second.sessions().unwrap(), &all);
        assert!(csv.contains("003002;Warning;101"), "{csv}");
        drop(second);
        let out = convert_to_csv(&path).unwrap();
        assert!(std::fs::read_to_string(out).unwrap().contains("Disk full"));
        assert!(LogFile::open(&tmp.path().join("missing.db")).is_err());
        // Rotation.
        assert!(rotate_if_large(&path, 10).unwrap());
        assert!(backup_path(&path).exists() && !path.exists());
        assert!(!rotate_if_large(&path, 10).unwrap());
    }
}
