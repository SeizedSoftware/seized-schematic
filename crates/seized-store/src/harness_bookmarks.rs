//! The user's harness part bookmarks (T10.39; spec HPRJ-030): a parts database of the
//! user's own at `<config>/user/bookmarks/<user>.spdb`, holding whole copies of the
//! bookmarked parts, so they are placed in any project whatever library it uses. It is not
//! a setting, so settings export and import leave it alone; resetting the settings deletes
//! it.

use std::path::PathBuf;

use crate::parts_store::{EXTENSION, PartsDb};
use crate::settings_store::ConfigDirs;

/// The bookmarks file of `user`.
pub fn path(dirs: &ConfigDirs, user: &str) -> PathBuf {
    dirs.root
        .join("user")
        .join("bookmarks")
        .join(format!("{user}.{EXTENSION}"))
}

/// Opens the bookmarks of `user`, made empty when there are none yet.
pub fn open(dirs: &ConfigDirs, user: &str) -> Result<PartsDb, String> {
    let p = path(dirs, user);
    let opened = if p.exists() {
        PartsDb::open(&p, false)
    } else {
        if let Some(dir) = p.parent() {
            std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        }
        PartsDb::create(&p, "Bookmarks")
    };
    opened.map_err(|e| format!("{}: {e}", p.display()))
}

/// Deletes the bookmarks of `user`; none is no fault.
pub fn delete(dirs: &ConfigDirs, user: &str) -> Result<(), String> {
    let p = path(dirs, user);
    match std::fs::remove_file(&p) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(format!("{}: {e}", p.display())),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bookmarks_open_empty_reopen_and_are_deleted() {
        let dir = tempfile::tempdir().unwrap();
        let dirs = ConfigDirs {
            root: dir.path().to_path_buf(),
            documents: None,
        };
        let db = open(&dirs, "ann").unwrap();
        assert_eq!(db.session.doc.iter().count(), 1);
        drop(db);
        assert!(open(&dirs, "ann").is_ok());
        delete(&dirs, "ann").unwrap();
        assert!(!path(&dirs, "ann").exists());
        delete(&dirs, "ann").unwrap();
    }
}
