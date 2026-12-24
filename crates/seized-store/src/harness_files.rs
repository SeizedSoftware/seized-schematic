//! Harness project folders (T10.32; spec HPRJ-002, HPRJ-008, HPRJ-009, HPRJ-011, HPRJ-012):
//! a harness project lives in its own folder `<Location>/<Name>/` (ADR-0155) with a note
//! warning against editing it by hand; templates are basic projects without documents;
//! cleanup removes the stored models nothing refers to; deleting from the history removes
//! the project's files, its backups only on request; restoring may overwrite, clean the
//! folder first and spare the backups in it; attached documents are copies in its
//! `documents/` folder (T10.33, HDOC-059).

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use seized_core::command::Retained;
use seized_core::object::Object;
use seized_core::settings::PathVars;
use seized_core::value::Value;

use crate::backup::BACKUP_EXT;
use crate::basic_project::{self, CreateOptions};
use crate::project_file::{Environment, OpenProject, ProjectError, Result};
use crate::{ProjectDb, models};

/// The note in every harness project folder (HPRJ-002).
pub const WARNING_FILE: &str = "README - do not edit by hand.txt";
pub const WARNING: &str = "This folder is a Seized Schematic harness project. It holds the \
project database, the stored part models and the attached documents. Do not change, move or \
delete files in it outside Seized Schematic: the project can be damaged beyond repair. Use \
the application's backup, restore, cleanup and delete commands instead.\n";

/// The extension of project templates.
pub const TEMPLATE_EXT: &str = "sschtpl";

/// Writes the warning note into project folder `folder` (HPRJ-002).
pub fn write_warning(folder: &Path) -> std::io::Result<()> {
    fs::create_dir_all(folder)?;
    fs::write(folder.join(WARNING_FILE), WARNING)
}

/// The folder of attached documents in a harness project folder (HDOC-059).
pub const ATTACHED_DIR: &str = "documents";
/// The folder of preview images in a harness project folder (HPRJ-017).
pub const PREVIEW_DIR: &str = "previews";
/// The folder of background drawings and images in a harness project folder (HPRJ-047,
/// HPRJ-048).
pub const BACKGROUND_DIR: &str = "backgrounds";

/// File index separator `sep` as it can stand in a file name (HDOC-061): the characters a
/// file name cannot hold become `_`.
pub fn file_index_separator(sep: &str) -> String {
    sep.chars()
        .map(|c| {
            if c.is_control() || matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') {
                '_'
            } else {
                c
            }
        })
        .collect()
}

/// Copies `source` into `dir` of project folder `folder` ([`ATTACHED_DIR`], HDOC-059,
/// [`PREVIEW_DIR`], HPRJ-017, or [`BACKGROUND_DIR`]; the original stays where it is) under a
/// file name no other file there has: `spec_2.pdf` after `spec.pdf`, the index after file
/// index separator `sep` (HDOC-061). Returns that file name.
pub fn copy_in(folder: &Path, dir: &str, source: &Path, sep: &str) -> std::io::Result<String> {
    if !source.is_file() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            format!("{} is no file", source.display()),
        ));
    }
    let dir = folder.join(dir);
    let name = free_name(&dir, source, sep)?;
    fs::copy(source, dir.join(&name))?;
    Ok(name)
}

/// Writes `bytes` into `dir` of project folder `folder` as `file`, made unique as
/// [`copy_in`] does. Returns the file name.
pub fn write_in(
    folder: &Path,
    dir: &str,
    file: &Path,
    bytes: &[u8],
    sep: &str,
) -> std::io::Result<String> {
    let dir = folder.join(dir);
    let name = free_name(&dir, file, sep)?;
    fs::write(dir.join(&name), bytes)?;
    Ok(name)
}

/// The name for a copy of `source` that no file in `dir`, made if missing, has.
fn free_name(dir: &Path, source: &Path, sep: &str) -> std::io::Result<String> {
    fs::create_dir_all(dir)?;
    let stem = source
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "document".into());
    let ext = source
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_default();
    let sep = file_index_separator(sep);
    Ok((1..)
        .map(|n| {
            if n == 1 {
                format!("{stem}{ext}")
            } else {
                format!("{stem}{sep}{n}{ext}")
            }
        })
        .find(|n| !dir.join(n).exists())
        .expect("a free name"))
}

/// The folder of auto backups in a harness project folder (HDOC-063).
pub const AUTO_BACKUP_DIR: &str = "auto backups";
/// The extension of restore points: database copies.
pub const POINT_EXT: &str = "db";
/// How many restore points are kept; the oldest go first.
pub const RESTORE_POINTS: usize = 10;

/// Auto backup (HDOC-063): a consistent copy of project database `db`, open at `project`,
/// as a restore point stamped with `now` (UTC, `YYYYMMDD-HHMMSS`, so names sort by time) in
/// the project folder's auto backups, keeping the newest [`RESTORE_POINTS`]. Returns the
/// restore point.
pub fn auto_backup(db: &ProjectDb, project: &Path, now: i64) -> Result<PathBuf> {
    let (y, mo, d, h, mi, se) = seized_core::datetime::utc(now);
    let stamp = format!("{y:04}{mo:02}{d:02}-{h:02}{mi:02}{se:02}");
    let folder = project.parent().unwrap_or(Path::new("."));
    let dir = folder.join(AUTO_BACKUP_DIR);
    fs::create_dir_all(&dir)?;
    let stem = project
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "project".into());
    let target = dir.join(format!("{stem} {stamp}.{POINT_EXT}"));
    if target.exists() {
        fs::remove_file(&target)?;
    }
    db.copy_to(&target)?;
    for old in restore_points(project).into_iter().skip(RESTORE_POINTS) {
        fs::remove_file(old)?;
    }
    Ok(target)
}

/// The restore points of the harness project at `project`, newest first (HDOC-063).
pub fn restore_points(project: &Path) -> Vec<PathBuf> {
    let dir = project
        .parent()
        .unwrap_or(Path::new("."))
        .join(AUTO_BACKUP_DIR);
    let mut v: Vec<PathBuf> = fs::read_dir(&dir)
        .map(|rd| {
            rd.filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| p.is_file() && p.extension().is_some_and(|e| e == POINT_EXT))
                .collect()
        })
        .unwrap_or_default();
    // The stamp sorts by time; newest first.
    v.sort();
    v.reverse();
    v
}

/// Restore (HDOC-063): the database of the closed project at `project` replaced by restore
/// point `point`. A journal left beside the database would replay old pages onto the copy,
/// so it goes first.
pub fn restore_point(point: &Path, project: &Path) -> Result<()> {
    let db = crate::project_file::db_path_of(project)?;
    for suffix in ["-wal", "-shm"] {
        let mut j = db.clone().into_os_string();
        j.push(suffix);
        let j = PathBuf::from(j);
        if j.exists() {
            fs::remove_file(j)?;
        }
    }
    fs::copy(point, &db)?;
    Ok(())
}

/// Whether `path` is a project backup or one of its numbered parts (PRJ-047).
pub fn is_backup(path: &Path) -> bool {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let ext = format!(".{BACKUP_EXT}");
    name.ends_with(&ext)
        || name
            .rsplit_once('.')
            .is_some_and(|(stem, n)| stem.ends_with(&ext) && n.chars().all(|c| c.is_ascii_digit()))
}

/// Removes everything in `folder` but, with `keep_backups`, the backups directly in it.
fn clear_folder(folder: &Path, keep_backups: bool, env: &dyn Environment) -> std::io::Result<()> {
    if !folder.is_dir() {
        return Ok(());
    }
    for entry in fs::read_dir(folder)? {
        let path = entry?.path();
        if keep_backups && path.is_file() && is_backup(&path) {
            continue;
        }
        env.trash(&path)?;
    }
    Ok(())
}

/// What deleting a project from the history removes (HPRJ-011).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Deletion {
    /// The project's files; without it the project only leaves the history.
    pub files: bool,
    /// With `files`, the backups too: the whole folder goes.
    pub backups: bool,
}

/// Whether `folder` is a harness project's own, with nothing else in it.
pub fn is_project_folder(folder: &Path) -> bool {
    folder.join(WARNING_FILE).is_file() && project_files(folder).is_ok_and(|p| !p.is_empty())
}

/// Deletes harness project folder `folder` as `d` says (HPRJ-011). Nobody may have it open.
/// Any other folder is left alone: it may hold more than one project.
pub fn delete(folder: &Path, d: Deletion, env: &dyn Environment) -> Result<()> {
    if !d.files {
        return Ok(());
    }
    if !is_project_folder(folder) {
        return Err(ProjectError::NotAHarnessFolder(folder.to_path_buf()));
    }
    for p in project_files(folder)? {
        drop(crate::project_file::hold_closed(&p)?);
    }
    if d.backups {
        env.trash(folder)?;
    } else {
        clear_folder(folder, true, env)?;
    }
    Ok(())
}

/// The project files directly in `folder`.
fn project_files(folder: &Path) -> Result<Vec<PathBuf>> {
    let mut out = Vec::new();
    if folder.is_dir() {
        for entry in fs::read_dir(folder)? {
            let p = entry?.path();
            if p.extension()
                .is_some_and(|e| e == crate::project_file::PROJECT_EXT)
            {
                out.push(p);
            }
        }
    }
    Ok(out)
}

/// How a backup is restored over an existing project (HPRJ-012).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Restoring {
    /// Files of the same names are overwritten; other files in the folder stay.
    pub overwrite: bool,
    /// With `overwrite`: the folder is emptied first.
    pub clean_first: bool,
    /// With `clean_first`: the backups in the folder are spared.
    pub preserve_backups: bool,
}

/// Restores backup `backup` as harness project `name` in `<location>/<name>/` (HPRJ-012): a
/// new name restores a new project; an existing one only with `overwrite`, after emptying
/// the folder when `clean_first` (sparing its backups when `preserve_backups`).
pub fn restore(
    backup: &Path,
    location: &Path,
    name: &str,
    how: Restoring,
    env: &dyn Environment,
) -> Result<OpenProject> {
    let folder = location.join(name);
    let exists = !project_files(&folder)?.is_empty();
    if exists && !how.overwrite {
        return Err(ProjectError::Exists(folder));
    }
    if exists && how.clean_first {
        for p in project_files(&folder)? {
            drop(crate::project_file::hold_closed(&p)?);
        }
        clear_folder(&folder, how.preserve_backups, env)?;
    }
    fs::create_dir_all(&folder)?;
    let p = crate::backup::restore(backup, &folder, name, how.overwrite, env)?;
    write_warning(&folder)?;
    Ok(p)
}

/// Save as template (HPRJ-008): project `project` as a basic project at `target` without
/// its documents (and without free properties unless `with_free_properties`).
pub fn save_template(
    project: &OpenProject,
    target: &Path,
    vars: &PathVars,
    with_free_properties: bool,
) -> Result<()> {
    let mut package = basic_project::package(&project.path, target, Some(vars))?;
    let doc = package.load()?;
    let changes = seized_core::harness_project::template_changes(&doc, with_free_properties);
    package.write(&changes)?;
    Ok(())
}

/// A new harness project `name` in `<location>/<name>/` from template `template`
/// (HPRJ-007, HPRJ-008).
pub fn create_from_template(
    location: &Path,
    name: &str,
    template: &Path,
    env: &dyn Environment,
) -> Result<OpenProject> {
    let folder = location.join(name);
    fs::create_dir_all(&folder)?;
    let p = basic_project::create_project(&folder, name, template, &CreateOptions::default(), env)?;
    write_warning(&folder)?;
    Ok(p)
}

/// The stored models objects `objects` and the undo and redo steps `retained` refer to,
/// by hash (HPRJ-009: what Undo could still bring back is kept).
pub fn referenced_models<'a>(
    objects: impl Iterator<Item = &'a Object>,
    retained: impl Iterator<Item = Retained<'a>>,
) -> BTreeSet<String> {
    let mut values: Vec<&Value> = Vec::new();
    for o in objects {
        values.extend(o.props.iter().map(|(_, _, v)| v));
    }
    for r in retained {
        match r {
            Retained::Object(o) => values.extend(o.props.iter().map(|(_, _, v)| v)),
            Retained::Value(v) => values.push(v),
        }
    }
    let out: BTreeSet<String> = values
        .into_iter()
        .filter_map(Value::as_text)
        .filter(|t| models::is_hash(t))
        .map(String::from)
        .collect();
    out
}

/// Clean up (HPRJ-009): removes the stored models of project `project_path` that are not in
/// `keep`. Returns how many files and bytes went.
pub fn cleanup(project_path: &Path, keep: &BTreeSet<String>) -> Result<(usize, u64)> {
    let dir = models::models_dir(project_path);
    let (mut n, mut bytes) = (0, 0);
    if !dir.is_dir() {
        return Ok((0, 0));
    }
    for entry in fs::read_dir(&dir)? {
        let path = entry?.path();
        let Some(stem) = path.file_stem().map(|s| s.to_string_lossy().into_owned()) else {
            continue;
        };
        if models::is_hash(&stem) && !keep.contains(&stem) {
            bytes += fs::metadata(&path)?.len();
            fs::remove_file(&path)?;
            n += 1;
        }
    }
    Ok((n, bytes))
}

/// Compacts project database `db` after a cleanup.
pub fn compact(db: &mut ProjectDb) -> Result<()> {
    db.vacuum()?;
    Ok(())
}

/// The size of everything below `folder`, bytes.
pub fn folder_size(folder: &Path) -> u64 {
    let mut total = 0;
    let mut stack = vec![folder.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(rd) = fs::read_dir(&d) else { continue };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if let Ok(m) = fs::metadata(&p) {
                // The file itself, not `e.metadata()`: Windows lists an open file, such as the
                // project's database, with an outdated size.
                total += m.len();
            }
        }
    }
    total
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project_file::FixedEnv;
    use seized_core::command::Change;
    use seized_core::harness_project as hpj;

    fn env() -> FixedEnv {
        FixedEnv {
            user: "ada".into(),
            host: "pc".into(),
        }
    }

    /// A harness project `name` in `<dir>/<name>/`.
    fn harness(dir: &Path, name: &str) -> OpenProject {
        let folder = dir.join(name);
        fs::create_dir_all(&folder).unwrap();
        let mut p = crate::project_file::create(&folder, name, &env()).unwrap();
        let cs = hpj::new_project(
            &p.session.doc,
            &["V1".to_string()],
            None,
            hpj::Flavour::Harness,
            "ada",
            1,
        )
        .unwrap();
        p.session.commit("harness", cs).unwrap();
        write_warning(&folder).unwrap();
        p
    }

    #[test]
    fn a_template_with_options_and_a_library_gives_a_project_with_both() {
        let tmp = tempfile::tempdir().unwrap();
        let mut p = harness(tmp.path(), "Source");
        let cs = seized_core::harness_options::paste_options(&p.session.doc, "ABS\nAC\n").unwrap();
        p.session.commit("options", cs).unwrap();
        let cs = hpj::attach_library(&p.session.doc, "/libs/main.sschlib").unwrap();
        p.session.commit("library", cs).unwrap();
        let v = hpj::variants(&p.session.doc)[0].id;
        let (_, c) =
            hpj::add_document(&p.session.doc, v, hpj::DocKind::Nailboard, "N1", "ada", 1).unwrap();
        p.session.commit("doc", vec![c]).unwrap();
        let target = tmp.path().join(format!("Base.{TEMPLATE_EXT}"));
        save_template(&p, &target, &PathVars::default(), false).unwrap();
        // T10.32 AC (HPRJ-008).
        let q = create_from_template(tmp.path(), "New", &target, &env()).unwrap();
        let names: Vec<&str> = seized_core::harness_options::options(&q.session.doc)
            .iter()
            .map(|o| o.text(seized_core::harness_options::NAME_KEY))
            .collect();
        assert_eq!(names, ["ABS", "AC"]);
        assert_eq!(
            hpj::active_library(&q.session.doc).as_deref(),
            Some("/libs/main.sschlib")
        );
        // The documents stay behind; the variants come along.
        assert!(q.session.doc.of_class(hpj::DOCUMENT_CLASS).next().is_none());
        assert!(!hpj::variants(&q.session.doc).is_empty());
        assert!(tmp.path().join("New").join(WARNING_FILE).exists());
    }

    #[test]
    fn cleanup_after_deleting_a_large_model_shrinks_the_folder() {
        let tmp = tempfile::tempdir().unwrap();
        let mut p = harness(tmp.path(), "Big");
        // A large stored model, named by an object, then the object deleted.
        let mut m = seized_geom::model3d::Model::default();
        for k in 0..20_000 {
            m.positions
                .push(seized_geom::view3d::v3(k as f64, 0.0, 0.0));
        }
        let hash = models::store(&p.path, &m).unwrap();
        let mut o = Object::new(seized_core::harness_doc::PLACEMENT_CLASS);
        o.props
            .insert_raw("harness_placement.part", 0, Value::Text("x".into()));
        let id = o.id;
        let mut holder = o.clone();
        holder.props.insert_raw(
            seized_core::harness_doc_exchange::MODEL_KEY,
            0,
            Value::Text(hash.clone()),
        );
        p.session
            .commit_system("model", vec![Change::Insert(holder)])
            .unwrap();
        // While Undo can bring the object back, its model stays.
        p.session
            .commit("delete", vec![Change::Remove(id)])
            .unwrap();
        let keep = referenced_models(p.session.doc.iter(), p.session.history.retained());
        assert!(keep.contains(&hash));
        assert_eq!(cleanup(&p.path, &keep).unwrap().0, 0);
        // Saved and closed (no undo any more): cleanup removes it.
        p.session.history.clear();
        let folder = tmp.path().join("Big");
        let before = folder_size(&folder);
        let keep = referenced_models(p.session.doc.iter(), p.session.history.retained());
        let (n, bytes) = cleanup(&p.path, &keep).unwrap();
        assert_eq!(n, 1);
        assert!(bytes > 100_000);
        // T10.32 AC: the folder shrinks.
        let after = folder_size(&folder);
        assert!(after < before, "{after} after, {before} before");
    }

    #[test]
    fn deleting_keeps_backups_unless_both_boxes_are_ticked() {
        let tmp = tempfile::tempdir().unwrap();
        let folder = tmp.path().join("P");
        drop(harness(tmp.path(), "P"));
        let backup = folder.join(format!("P.{BACKUP_EXT}"));
        fs::write(&backup, b"backup").unwrap();
        // A folder that is not a harness project's own keeps its files.
        let files = Deletion {
            files: true,
            backups: false,
        };
        assert!(delete(&folder, files, &env()).is_err());
        assert!(folder.join("P.ssch").exists());
        fs::write(folder.join(WARNING_FILE), WARNING).unwrap();
        // Only from the history: nothing on disk changes.
        delete(&folder, Deletion::default(), &env()).unwrap();
        assert!(folder.join("P.ssch").exists());
        // T10.32 AC (HPRJ-011): the first box keeps the backups.
        delete(&folder, files, &env()).unwrap();
        assert!(backup.exists());
        assert!(!folder.join("P.ssch").exists());
        // Both: the folder is gone.
        drop(harness(tmp.path(), "P"));
        fs::write(folder.join(WARNING_FILE), WARNING).unwrap();
        delete(
            &folder,
            Deletion {
                files: true,
                backups: true,
            },
            &env(),
        )
        .unwrap();
        assert!(!folder.exists());
    }

    #[test]
    fn restoring_clean_first_with_preserved_backups_keeps_other_backups() {
        let tmp = tempfile::tempdir().unwrap();
        let folder = tmp.path().join("P");
        let p = harness(tmp.path(), "P");
        let options = crate::backup::BackupOptions {
            method: crate::backup::Method::default(),
            split: None,
            description: String::new(),
            projects_dir: tmp.path().to_path_buf(),
            copy_referenced: false,
            vars: PathVars::default(),
        };
        let backup = folder.join(format!("P.{BACKUP_EXT}"));
        let path = p.path.clone();
        drop(p);
        crate::backup::back_up(&path, &backup, &options, &env()).unwrap();
        let other = folder.join(format!("older.{BACKUP_EXT}"));
        fs::write(&other, b"older backup").unwrap();
        let stray = folder.join("notes.txt");
        fs::write(&stray, b"x").unwrap();
        // An existing name needs overwrite.
        assert!(restore(&backup, tmp.path(), "P", Restoring::default(), &env()).is_err());
        // T10.32 AC (HPRJ-012): clean first, preserving backups.
        let how = Restoring {
            overwrite: true,
            clean_first: true,
            preserve_backups: true,
        };
        drop(restore(&backup, tmp.path(), "P", how, &env()).unwrap());
        assert!(other.exists() && backup.exists());
        assert!(!stray.exists());
        assert!(folder.join("P.ssch").exists());
        // A new name restores a new project beside it.
        drop(restore(&backup, tmp.path(), "Q", Restoring::default(), &env()).unwrap());
        assert!(tmp.path().join("Q").join("Q.ssch").exists());
        assert!(is_backup(Path::new("x.sschbak.001")));
        assert!(!is_backup(Path::new("x.ssch")));
    }

    #[test]
    fn auto_backups_are_restore_points_newest_first_and_restore_the_project() {
        // HDOC-063.
        let tmp = tempfile::tempdir().unwrap();
        let mut p = harness(tmp.path(), "Car");
        let variants = |p: &OpenProject| hpj::variants(&p.session.doc).len();
        let path = p.path.clone();
        let backup = |p: &mut OpenProject, now: i64| {
            auto_backup(p.session.sink_mut::<ProjectDb>().unwrap(), &path, now).unwrap()
        };
        let first = backup(&mut p, 1_795_000_000);
        assert_eq!(
            first.file_name().unwrap().to_string_lossy(),
            "Car 20261118-110640.db"
        );
        let cs = hpj::add_variant(&p.session.doc, "V2", "ada", 2).unwrap().1;
        p.session.commit("v2", cs).unwrap();
        assert_eq!(variants(&p), 2);
        let second = backup(&mut p, 1_795_000_300);
        assert_eq!(restore_points(&path), vec![second, first.clone()]);
        drop(p);
        restore_point(&first, &path).unwrap();
        let p = crate::project_file::open(&path, crate::project_file::OpenMode::Default, &env())
            .unwrap();
        assert_eq!(variants(&p), 1);
    }

    #[test]
    fn an_attached_file_is_copied_under_a_free_name() {
        let tmp = tempfile::tempdir().unwrap();
        let src = tmp.path().join("spec.pdf");
        std::fs::write(&src, b"%PDF").unwrap();
        let folder = tmp.path().join("Car");
        assert_eq!(
            copy_in(&folder, ATTACHED_DIR, &src, "_").unwrap(),
            "spec.pdf"
        );
        assert_eq!(
            copy_in(&folder, ATTACHED_DIR, &src, "_").unwrap(),
            "spec_2.pdf"
        );
        assert!(src.exists(), "the original stays");
        assert_eq!(
            std::fs::read(folder.join(ATTACHED_DIR).join("spec_2.pdf")).unwrap(),
            b"%PDF"
        );
        // HDOC-061 AC: the separator names new files; one a file name cannot hold is _.
        assert_eq!(
            copy_in(&folder, ATTACHED_DIR, &src, "-").unwrap(),
            "spec-2.pdf"
        );
        assert_eq!(
            copy_in(&folder, ATTACHED_DIR, &src, "/").unwrap(),
            "spec_3.pdf"
        );
        assert!(copy_in(&folder, ATTACHED_DIR, &tmp.path().join("none.pdf"), "_").is_err());
    }
}
