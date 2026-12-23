//! Scheme storage (T0.7, spec UI-041).
//!
//! * shipped: `<config>/company/schemes/<group>.toml` (read-only to users)
//! * user:    `<config>/user/schemes/<user>/<group>.toml`
//! * project: project database setting `schemes.<group>`

use std::fs;
use std::path::PathBuf;

use seized_core::scheme::{SchemeError, SchemeOrigin, SchemeSet};

use crate::ProjectDb;
use crate::settings_store::ConfigDirs;

fn shipped_file(dirs: &ConfigDirs, group: &str) -> PathBuf {
    dirs.root
        .join("company")
        .join("schemes")
        .join(format!("{group}.toml"))
}

fn user_file(dirs: &ConfigDirs, user: &str, group: &str) -> PathBuf {
    dirs.root
        .join("user")
        .join("schemes")
        .join(user)
        .join(format!("{group}.toml"))
}

fn project_key(group: &str) -> String {
    format!("{}{group}", crate::project_data::SCHEMES_PREFIX)
}

/// Loads shipped, user and (if a project database is given) project schemes into `set`.
/// Returns warnings for unreadable files instead of failing.
pub fn load(
    set: &mut SchemeSet,
    dirs: &ConfigDirs,
    user: &str,
    project: Option<&ProjectDb>,
) -> Vec<String> {
    let mut warnings = Vec::new();
    for (path, origin) in [
        (shipped_file(dirs, &set.group), SchemeOrigin::Shipped),
        (user_file(dirs, user, &set.group), SchemeOrigin::User),
    ] {
        match fs::read_to_string(&path) {
            Ok(text) => match SchemeSet::parse_store_toml(&text, origin) {
                Ok(s) => set.merge(s),
                Err(e) => warnings.push(format!("{}: {e}", path.display())),
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => warnings.push(format!("{}: {e}", path.display())),
        }
    }
    if let Some(db) = project {
        match db.setting(&project_key(&set.group)) {
            Ok(Some(text)) => match SchemeSet::parse_store_toml(&text, SchemeOrigin::Project) {
                Ok(s) => set.merge(s),
                Err(e) => warnings.push(format!("project schemes: {e}")),
            },
            Ok(None) => {}
            Err(e) => warnings.push(e.to_string()),
        }
    }
    warnings
}

/// Writes the user schemes of `set` to the user's scheme file.
pub fn save_user(set: &SchemeSet, dirs: &ConfigDirs, user: &str) -> Result<(), SchemeError> {
    let path = user_file(dirs, user, &set.group);
    let io = |e: std::io::Error| SchemeError::Import(format!("{}: {e}", path.display()));
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(io)?;
    }
    fs::write(&path, set.to_store_toml(SchemeOrigin::User)).map_err(io)
}

/// Writes the project schemes of `set` into the project database; schemes that changed are
/// dated `now` (PRJ-013).
pub fn save_project(set: &SchemeSet, db: &mut ProjectDb, now: i64) -> Result<(), SchemeError> {
    crate::project_data::write_row(
        db,
        &project_key(&set.group),
        &set.to_store_toml(SchemeOrigin::Project),
        now,
    )
    .map_err(|e| SchemeError::Import(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use seized_core::scheme::DEFAULT_SCHEME;
    use seized_core::value::Value;
    use std::collections::BTreeMap;

    fn set() -> SchemeSet {
        SchemeSet::new(
            "filter.pages",
            BTreeMap::from([("type".to_string(), Value::Text("all".into()))]),
        )
    }

    #[test]
    fn project_specific_scheme_is_visible_to_other_users() {
        // UI-041 acceptance: copy Default, save project-specifically, another user sees it.
        let tmp = tempfile::tempdir().unwrap();
        let dirs = ConfigDirs::at(tmp.path());
        let db_path = tmp.path().join("p.db");
        let mut db = ProjectDb::create(&db_path).unwrap();

        let mut anna = set();
        load(&mut anna, &dirs, "anna", Some(&db));
        anna.copy(DEFAULT_SCHEME, "Team", "shared", SchemeOrigin::Project)
            .unwrap();
        anna.copy(DEFAULT_SCHEME, "Private", "", SchemeOrigin::User)
            .unwrap();
        save_project(&anna, &mut db, 0).unwrap();
        save_user(&anna, &dirs, "anna").unwrap();
        drop(db);

        let db = ProjectDb::open(&db_path, true).unwrap();
        let mut bob = set();
        assert!(load(&mut bob, &dirs, "bob", Some(&db)).is_empty());
        assert!(bob.get("Team").is_some(), "project scheme shared");
        assert!(bob.get("Private").is_none(), "user scheme stays personal");

        let mut anna_again = set();
        load(&mut anna_again, &dirs, "anna", None);
        assert!(anna_again.get("Private").is_some());
    }

    #[test]
    fn shipped_company_schemes_are_read_only() {
        let tmp = tempfile::tempdir().unwrap();
        let dirs = ConfigDirs::at(tmp.path());
        let mut company = set();
        company
            .copy(DEFAULT_SCHEME, "Company standard", "", SchemeOrigin::User)
            .unwrap();
        let text = company.to_store_toml(SchemeOrigin::User);
        let path = shipped_file(&dirs, "filter.pages");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, text).unwrap();

        let mut s = set();
        load(&mut s, &dirs, "anna", None);
        assert_eq!(
            s.get("Company standard").unwrap().origin,
            SchemeOrigin::Shipped
        );
        assert!(matches!(
            s.delete("Company standard"),
            Err(SchemeError::ReadOnly(_))
        ));
    }
}
