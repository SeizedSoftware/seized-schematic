//! Backing up and restoring single master data categories (T5.33, ADR-0085; spec PRJ-052,
//! PRJ-047): the chosen items of a master data folder packed losslessly into one archive
//! file, an SQLite database with the files and a description, whose extension tells the
//! category; restored into a target folder, into the sub-folder they came from when asked.

use std::fs;
use std::path::{Path, PathBuf};

use rusqlite::{Connection, OptionalExtension, params};

/// The master data categories that can be backed up (PRJ-052).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub enum Kind {
    #[default]
    SymbolLibraries,
    Forms,
    PlotFrames,
    BasicProjects,
    PartsData,
    /// Project-independent settings: the user's configuration files.
    Settings,
}

impl Kind {
    pub const ALL: [Kind; 6] = [
        Kind::SymbolLibraries,
        Kind::Forms,
        Kind::PlotFrames,
        Kind::BasicProjects,
        Kind::PartsData,
        Kind::Settings,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Kind::SymbolLibraries => "Symbol libraries",
            Kind::Forms => "Forms",
            Kind::PlotFrames => "Plot frames",
            Kind::BasicProjects => "Basic projects",
            Kind::PartsData => "Parts data",
            Kind::Settings => "Project-independent settings",
        }
    }

    /// The backup file's extension (PRJ-047: one per content type).
    pub fn backup_extension(self) -> &'static str {
        match self {
            Kind::SymbolLibraries => "sschbsym",
            Kind::Forms => "sschbform",
            Kind::PlotFrames => "sschbframe",
            Kind::BasicProjects => "sschbbase",
            Kind::PartsData => "sschbparts",
            Kind::Settings => "sschbuser",
        }
    }

    pub fn of_extension(ext: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|k| k.backup_extension() == ext)
    }

    /// Whether `path` is an item of this category: a library folder, or a file of the
    /// category's extension (any file for settings).
    fn is_item(self, path: &Path) -> bool {
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
        match self {
            Kind::SymbolLibraries => path.is_dir() && ext == seized_core::symbol::LIBRARY_EXTENSION,
            Kind::Forms => path.is_file() && ext == seized_core::form::EXTENSION,
            Kind::PlotFrames => path.is_file() && ext == seized_core::plot_frame::EXTENSION,
            Kind::BasicProjects => path.is_file() && ext == crate::basic_project::BASIC_EXT,
            Kind::PartsData => path.is_file() && ext == crate::parts_store::EXTENSION,
            Kind::Settings => path.is_file(),
        }
    }
}

/// An item of a master data folder (PRJ-052: the table of the backup dialog): its path
/// relative to the folder, `/`-separated.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Entry {
    pub name: String,
}

/// The items of `kind` in `dir`; with `subdirectories`, those of its sub-folders too.
pub fn entries(kind: Kind, dir: &Path, subdirectories: bool) -> Vec<Entry> {
    let mut out = Vec::new();
    collect(kind, dir, dir, subdirectories, &mut out);
    out.sort();
    out
}

fn relative(root: &Path, p: &Path) -> String {
    p.strip_prefix(root)
        .unwrap_or(p)
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("/")
}

fn collect(kind: Kind, root: &Path, dir: &Path, deep: bool, out: &mut Vec<Entry>) {
    let Ok(read) = fs::read_dir(dir) else {
        return;
    };
    for e in read.flatten() {
        let p = e.path();
        if kind.is_item(&p) {
            out.push(Entry {
                name: relative(root, &p),
            });
        } else if deep && p.is_dir() {
            collect(kind, root, &p, deep, out);
        }
    }
}

/// What a backup file says about itself.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Info {
    pub kind: Kind,
    pub description: String,
    /// The sub-folder of the category's master data folder the items came from,
    /// `/`-separated; empty when they came from the folder itself (PRJ-052).
    pub subdirectory: String,
    pub created: i64,
    /// The items backed up.
    pub items: Vec<String>,
}

fn sql(e: rusqlite::Error) -> String {
    e.to_string()
}

fn schema(c: &Connection) -> Result<(), String> {
    c.execute_batch(
        "CREATE TABLE IF NOT EXISTS info (key TEXT PRIMARY KEY, value TEXT NOT NULL);
         CREATE TABLE IF NOT EXISTS item (name TEXT PRIMARY KEY);
         CREATE TABLE IF NOT EXISTS file (
             path TEXT PRIMARY KEY, data BLOB NOT NULL, modified INTEGER);",
    )
    .map_err(sql)
}

fn mtime(p: &Path) -> Option<i64> {
    let t = fs::metadata(p).ok()?.modified().ok()?;
    t.duration_since(std::time::UNIX_EPOCH)
        .ok()
        .map(|d| d.as_secs() as i64)
}

/// Every file of `p`: itself, or the files under a folder.
fn files_of(p: &Path, out: &mut Vec<PathBuf>) {
    if p.is_dir() {
        if let Ok(read) = fs::read_dir(p) {
            for e in read.flatten() {
                files_of(&e.path(), out);
            }
        }
    } else if p.is_file() {
        out.push(p.to_path_buf());
    }
}

/// Backs up `items` of `kind` in `dir` into `target` (PRJ-052). `master_root` is the
/// category's master data folder: when `dir` lies under it, the sub-folder is noted for the
/// restore. Every file keeps its modification date.
pub fn back_up(
    kind: Kind,
    dir: &Path,
    master_root: &Path,
    items: &[Entry],
    description: &str,
    target: &Path,
    now: i64,
) -> Result<Info, String> {
    if items.is_empty() {
        return Err("Choose the master data to back up".into());
    }
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    if target.exists() {
        fs::remove_file(target).map_err(|e| format!("{}: {e}", target.display()))?;
    }
    let subdirectory = match dir.strip_prefix(master_root) {
        Ok(rel) if rel.components().next().is_some() => relative(master_root, dir),
        _ => String::new(),
    };
    let mut c = Connection::open(target).map_err(sql)?;
    schema(&c)?;
    let tx = c.transaction().map_err(sql)?;
    let info = Info {
        kind,
        description: description.into(),
        subdirectory,
        created: now,
        items: items.iter().map(|e| e.name.clone()).collect(),
    };
    for (k, v) in [
        ("kind", kind.backup_extension().to_string()),
        ("description", info.description.clone()),
        ("subdirectory", info.subdirectory.clone()),
        ("created", now.to_string()),
    ] {
        tx.execute("INSERT INTO info VALUES (?1, ?2)", params![k, v])
            .map_err(sql)?;
    }
    for e in items {
        tx.execute("INSERT INTO item VALUES (?1)", params![e.name])
            .map_err(sql)?;
        let mut files = Vec::new();
        files_of(&dir.join(&e.name), &mut files);
        if files.is_empty() {
            return Err(format!("{}: not found", dir.join(&e.name).display()));
        }
        for f in files {
            let data = fs::read(&f).map_err(|x| format!("{}: {x}", f.display()))?;
            tx.execute(
                "INSERT INTO file VALUES (?1, ?2, ?3)",
                params![relative(dir, &f), data, mtime(&f)],
            )
            .map_err(sql)?;
        }
    }
    tx.commit().map_err(sql)?;
    Ok(info)
}

/// Reads what backup `path` holds (PRJ-052: Show contents).
pub fn read_info(path: &Path) -> Result<Info, String> {
    let c = Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(|e| format!("{}: {e}", path.display()))?;
    let get = |k: &str| -> Result<String, String> {
        c.query_row("SELECT value FROM info WHERE key = ?1", [k], |r| r.get(0))
            .optional()
            .map_err(|e| format!("{}: {e}", path.display()))?
            .ok_or_else(|| format!("{} is no master data backup", path.display()))
    };
    let kind = Kind::of_extension(&get("kind")?)
        .ok_or_else(|| format!("{} is no master data backup", path.display()))?;
    let mut st = c
        .prepare("SELECT name FROM item ORDER BY name")
        .map_err(sql)?;
    let items = st
        .query_map([], |r| r.get(0))
        .map_err(sql)?
        .collect::<Result<Vec<String>, _>>()
        .map_err(sql)?;
    Ok(Info {
        kind,
        description: get("description")?,
        subdirectory: get("subdirectory")?,
        created: get("created")?.parse().unwrap_or_default(),
        items,
    })
}

/// The backups of master data in `dir`, of `kind` when given.
pub fn backups_in(dir: &Path, kind: Option<Kind>) -> Vec<PathBuf> {
    let Ok(read) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out: Vec<PathBuf> = read
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.extension()
                .and_then(|e| e.to_str())
                .and_then(Kind::of_extension)
                .is_some_and(|k| kind.is_none_or(|w| w == k))
        })
        .collect();
    out.sort();
    out
}

/// The items of `backup` that would overwrite files in `target`.
pub fn existing(backup: &Path, target: &Path) -> Result<Vec<String>, String> {
    let info = read_info(backup)?;
    Ok(info
        .items
        .into_iter()
        .filter(|n| target.join(n).exists())
        .collect())
}

/// Restores `backup` into `target` (PRJ-052): its files written with their dates, folders
/// made as needed; existing items are replaced only with `overwrite`. Returns the items
/// restored.
pub fn restore(backup: &Path, target: &Path, overwrite: bool) -> Result<Vec<String>, String> {
    let clash = existing(backup, target)?;
    if !clash.is_empty() && !overwrite {
        return Err(format!("Exist already: {}", clash.join(", ")));
    }
    let info = read_info(backup)?;
    let c = Connection::open_with_flags(backup, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(sql)?;
    // An item replaced whole: a library's symbols no longer in the backup go.
    for n in &clash {
        let p = target.join(n);
        if p.is_dir() {
            fs::remove_dir_all(&p).map_err(|e| format!("{}: {e}", p.display()))?;
        }
    }
    let mut st = c
        .prepare("SELECT path, data, modified FROM file")
        .map_err(sql)?;
    let rows = st
        .query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, Vec<u8>>(1)?,
                r.get::<_, Option<i64>>(2)?,
            ))
        })
        .map_err(sql)?;
    for row in rows {
        let (path, data, modified) = row.map_err(sql)?;
        // Paths stay inside the target: no absolute or parent components.
        let rel = Path::new(&path);
        if rel.is_absolute()
            || rel
                .components()
                .any(|c| !matches!(c, std::path::Component::Normal(_)))
        {
            return Err(format!("{}: invalid entry {path}", backup.display()));
        }
        let out = target.join(rel);
        if let Some(parent) = out.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        }
        fs::write(&out, data).map_err(|e| format!("{}: {e}", out.display()))?;
        if let Some(t) = modified {
            let t = std::time::UNIX_EPOCH + std::time::Duration::from_secs(t.max(0) as u64);
            fs::File::options()
                .write(true)
                .open(&out)
                .and_then(|f| f.set_modified(t))
                .map_err(|e| format!("{}: {e}", out.display()))?;
        }
    }
    Ok(info.items)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_library_from_a_sub_folder_restores_into_it() {
        // PRJ-052 acceptance: back up a symbol library from a sub-folder; restoring into the
        // sub-folder recreates it, its files and dates kept.
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("symbols");
        let sub = root.join("customer");
        let lib = seized_core::symbol::SymbolLibrary::new("Lib", "test");
        crate::symbol_store::write(&sub, &lib).unwrap();
        crate::symbol_store::write(&root, &seized_core::symbol::SymbolLibrary::new("Top", ""))
            .unwrap();
        assert_eq!(
            entries(Kind::SymbolLibraries, &root, false),
            [Entry {
                name: "Top.sschsym".into()
            }]
        );
        let deep = entries(Kind::SymbolLibraries, &root, true);
        assert_eq!(deep.len(), 2);
        let items = entries(Kind::SymbolLibraries, &sub, false);
        let target = tmp.path().join("backups/lib.sschbsym");
        let info = back_up(
            Kind::SymbolLibraries,
            &sub,
            &root,
            &items,
            "customer libraries",
            &target,
            42,
        )
        .unwrap();
        assert_eq!(info.subdirectory, "customer");
        let read = read_info(&target).unwrap();
        assert_eq!(read, info);
        assert_eq!(
            backups_in(&tmp.path().join("backups"), Some(Kind::SymbolLibraries)),
            std::slice::from_ref(&target)
        );
        assert!(backups_in(&tmp.path().join("backups"), Some(Kind::Forms)).is_empty());
        // Restored elsewhere, in the sub-folder.
        let restored = tmp.path().join("restored");
        let into = restored.join(&read.subdirectory);
        assert_eq!(restore(&target, &into, false).unwrap(), ["Lib.sschsym"]);
        let back = crate::symbol_store::load(&into.join("Lib.sschsym")).unwrap();
        assert_eq!(back.info.description, "test");
        // Again: it exists, and only overwriting restores it.
        assert!(restore(&target, &into, false).is_err());
        assert!(restore(&target, &into, true).is_ok());
        // A file that is no backup.
        assert!(read_info(&root.join("Top.sschsym/library.toml")).is_err());
    }
}
