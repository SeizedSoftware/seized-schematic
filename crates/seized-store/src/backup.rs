//! Backup and restore of projects (T1.25; spec PRJ-047, PRJ-049, PRJ-050).
//!
//! A backup is the package basic projects use (a consistent copy of the project database
//! plus the files of its data folder, see [`basic_project`]) under its own extension, with
//! a description of the backup inside. One file per project: lossless, readable by the
//! code that reads basic projects, so a backup also serves as the basis of a new project
//! (PRJ-006). A project restored under its own name keeps its object ids: it is the same
//! project again. Restored under another name it is a copy and gets fresh ids, so it can be
//! open beside the original.
//!
//! The project is held closed while it is packed or overwritten: nobody may have it open.
//! Filing off write-protects the project afterwards; archiving deletes it but for its
//! project file, which records the state (PRJ-048). A backup larger than a part size is
//! split into numbered parts, `.000`, `.001`, … (PRJ-047), joined again to be read.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::ProjectDb;
use crate::basic_project::{self, CopyScope, CreateOptions, PRIVATE_DIR};
use crate::project_file::{self, Environment, OpenProject, ProjectError, Result};

/// File extension of project backups.
pub const BACKUP_EXT: &str = "sschbak";

/// Longest backup path accepted (PRJ-049), in characters, so backups stay restorable on
/// systems with that limit.
pub const MAX_PATH_CHARS: usize = 260;

/// Package entry holding the [`BackupInfo`].
const INFO_ENTRY: &str = "backup.toml";

/// What a backup says about itself (PRJ-050 shows it before restoring).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackupInfo {
    /// Name of the project backed up.
    pub project: String,
    /// Sub-folder of the project directory the project lived in, `/`-separated; empty
    /// when it lived directly in it.
    pub subdirectory: String,
    pub description: String,
    pub created_by: String,
    pub created_at: i64,
}

/// What backing up does to the project (PRJ-048).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Method {
    /// A copy; the project is unchanged.
    #[default]
    SaveAdditionally,
    /// A copy for external editing; the project becomes write-protected.
    FileOff,
    /// A copy; the project is deleted but for its project file.
    Archive,
}

impl Method {
    pub const ALL: [Method; 3] = [Method::SaveAdditionally, Method::FileOff, Method::Archive];

    pub fn key(self) -> &'static str {
        match self {
            Method::SaveAdditionally => "save_additionally",
            Method::FileOff => "file_off",
            Method::Archive => "archive",
        }
    }

    pub fn from_key(k: &str) -> Method {
        Method::ALL
            .into_iter()
            .find(|m| m.key() == k)
            .unwrap_or_default()
    }

    pub fn label(self) -> &'static str {
        match self {
            Method::SaveAdditionally => "Save additionally",
            Method::FileOff => "File off for external editing",
            Method::Archive => "Archive",
        }
    }
}

/// Choices of the Back up projects dialog (PRJ-049) besides the target.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BackupOptions {
    pub method: Method,
    /// Split the backup into parts of at most this many bytes (PRJ-047); none keeps it whole.
    pub split: Option<u64>,
    pub description: String,
    /// The project directory, against which the project's sub-folder is recorded.
    pub projects_dir: PathBuf,
    /// Copy the files that external document pages refer to by path into the backup and
    /// point the backed-up pages at the copies (the project itself is not changed).
    pub copy_referenced: bool,
    /// What references written with path variables resolve to.
    pub vars: seized_core::settings::PathVars,
}

/// The sub-folder of `projects_dir` that holds `project`, `/`-separated (empty when the
/// project lies directly in it or outside it).
pub fn subdirectory_of(project: &Path, projects_dir: &Path) -> String {
    project
        .parent()
        .and_then(|d| d.strip_prefix(projects_dir).ok())
        .map(|rel| {
            rel.components()
                .map(|c| c.as_os_str().to_string_lossy())
                .collect::<Vec<_>>()
                .join("/")
        })
        .unwrap_or_default()
}

/// Backup file names offered for `project` (PRJ-049): its name, and for a project in a
/// sub-folder of `projects_dir` also the sub-path joined with dots plus its name.
pub fn file_name_choices(project: &Path, projects_dir: &Path) -> Vec<String> {
    let name = project
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let sub = subdirectory_of(project, projects_dir);
    let mut out = vec![format!("{name}.{BACKUP_EXT}")];
    if !sub.is_empty() {
        out.push(format!("{}.{name}.{BACKUP_EXT}", sub.replace('/', ".")));
    }
    out
}

/// Backs up the closed project at `project` to the file `target` (PRJ-047, PRJ-049
/// "save additionally": the project is not changed). Refused while anyone has the project
/// open, when `target` exists or when its path is longer than [`MAX_PATH_CHARS`].
pub fn back_up(
    project: &Path,
    target: &Path,
    options: &BackupOptions,
    env: &dyn Environment,
) -> Result<BackupInfo> {
    if target.to_string_lossy().chars().count() > MAX_PATH_CHARS {
        return Err(ProjectError::InvalidName(target.display().to_string()));
    }
    let _closed = project_file::hold_closed(project)?;
    let info = BackupInfo {
        project: project
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default(),
        subdirectory: subdirectory_of(project, &options.projects_dir),
        description: options.description.clone(),
        created_by: env.user(),
        created_at: env.now(),
    };
    let written = basic_project::package(
        project,
        target,
        options.copy_referenced.then_some(&options.vars),
    )
    .and_then(|mut package| {
        let text =
            toml::to_string(&info).map_err(|e| ProjectError::BadProjectFile(e.to_string()))?;
        package.add_basic_file(&format!("{PRIVATE_DIR}{INFO_ENTRY}"), text.as_bytes())?;
        Ok(())
    });
    if written.is_err() && target.exists() {
        // Half a backup is worse than none: it would restore an incomplete project.
        let _ = fs::remove_file(target);
    }
    written?;
    if let Some(size) = options.split {
        split(target, size)?;
    }
    match options.method {
        Method::SaveAdditionally => {}
        Method::FileOff => project_file::set_state(project, project_file::ProjectState::FiledOff)?,
        Method::Archive => {
            // Only the project file stays: it says the project is archived.
            let data = project_file::data_dir_of(project);
            if data.exists() {
                fs::remove_dir_all(&data)?;
            }
            project_file::set_state(project, project_file::ProjectState::Archived)?;
        }
    }
    Ok(info)
}

/// The numbered part `n` of the backup at `target`: `<target>.000`, `.001`, …
fn part(target: &Path, n: usize) -> PathBuf {
    let mut name = target.as_os_str().to_owned();
    name.push(format!(".{n:03}"));
    PathBuf::from(name)
}

/// Splits the backup at `target` into parts of at most `size` bytes (PRJ-047) when it is
/// larger; the whole file goes.
fn split(target: &Path, size: u64) -> Result<()> {
    let size = size.max(1) as usize;
    let bytes = fs::read(target)?;
    if bytes.len() <= size {
        return Ok(());
    }
    for (n, chunk) in bytes.chunks(size).enumerate() {
        fs::write(part(target, n), chunk)?;
    }
    fs::remove_file(target)?;
    Ok(())
}

/// The whole backup a path names: the file itself, or, for the first part of a split one
/// (`.000`), its parts joined in a temporary file removed when this is dropped.
struct Whole {
    path: PathBuf,
    joined: bool,
}

impl Drop for Whole {
    fn drop(&mut self) {
        if self.joined {
            let _ = fs::remove_file(&self.path);
        }
    }
}

fn whole(path: &Path) -> Result<Whole> {
    if !path.extension().is_some_and(|e| e == "000") {
        return Ok(Whole {
            path: path.to_path_buf(),
            joined: false,
        });
    }
    let base = path.with_extension("");
    let mut bytes = Vec::new();
    let mut n = 0;
    while let Ok(chunk) = fs::read(part(&base, n)) {
        bytes.extend(chunk);
        n += 1;
    }
    let joined = std::env::temp_dir().join(format!(
        "seized-backup-{}-{}.{BACKUP_EXT}",
        std::process::id(),
        seized_core::object::ObjectId::new()
    ));
    fs::write(&joined, bytes)?;
    Ok(Whole {
        path: joined,
        joined: true,
    })
}

/// The description stored in the backup at `path`.
pub fn read_info(path: &Path) -> Result<BackupInfo> {
    if !path.is_file() {
        return Err(ProjectError::NotFound(path.into()));
    }
    let w = whole(path)?;
    let db = ProjectDb::open_package(&w.path, true)?;
    let bytes = db
        .basic_file(&format!("{PRIVATE_DIR}{INFO_ENTRY}"))?
        .ok_or_else(|| {
            ProjectError::BadProjectFile(format!("{} is not a backup", path.display()))
        })?;
    toml::from_str(&String::from_utf8_lossy(&bytes))
        .map_err(|e| ProjectError::BadProjectFile(e.to_string()))
}

/// The documents and images in the backup at `path`, one after another, each by its path in
/// the project's data folder (`documents/manual.pdf`).
pub fn each_document<E: From<ProjectError>>(
    path: &Path,
    mut take: impl FnMut(&str, Vec<u8>) -> std::result::Result<(), E>,
) -> std::result::Result<(), E> {
    let w = whole(path)?;
    let db = ProjectDb::open_package(&w.path, true).map_err(ProjectError::from)?;
    for file in db.basic_paths().map_err(ProjectError::from)? {
        let first = file.split('/').next().unwrap_or_default();
        if ![crate::documents::DOCUMENTS_DIR, crate::images::IMAGES_DIR].contains(&first) {
            continue;
        }
        if let Some(data) = db.basic_file(&file).map_err(ProjectError::from)? {
            take(&file, data)?;
        }
    }
    Ok(())
}

/// The backups in `dir` (not below it), sorted (PRJ-050 restore from a backup directory).
pub fn backups_in(dir: &Path) -> Result<Vec<PathBuf>> {
    let mut out: Vec<PathBuf> = fs::read_dir(dir)?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            // A split backup by its first part.
            p.is_file()
                && (p.extension().is_some_and(|e| e == BACKUP_EXT)
                    || (p.extension().is_some_and(|e| e == "000")
                        && p.with_extension("")
                            .extension()
                            .is_some_and(|e| e == BACKUP_EXT)))
        })
        .collect();
    out.sort();
    Ok(out)
}

/// Restores the backup at `backup` as project `name` in `dir` (PRJ-050) and opens it. An
/// existing project of that name is replaced (moved to the trash first) only with
/// `overwrite`, and never while anyone has it open; the caller closes its own session of
/// it first. The restored project has the objects, settings and files of the backup, and
/// its ids when restored under the backed-up name.
pub fn restore(
    backup: &Path,
    dir: &Path,
    name: &str,
    overwrite: bool,
    env: &dyn Environment,
) -> Result<OpenProject> {
    let info = read_info(backup)?;
    let w = whole(backup)?;
    let backup = w.path.as_path();
    project_file::make_room(dir, name, overwrite, env)?;
    let mut source = basic_project::read_package(backup)?;
    source.keep_ids = name == info.project;
    basic_project::create_from(
        dir,
        name,
        &source,
        &CreateOptions::default(),
        CopyScope::Entire,
        env,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project_file::{FixedEnv, OpenMode, Presence, create, open};
    use seized_core::PageType;
    use seized_core::page::{self, NewPage, PageStructure};

    fn env(user: &str) -> FixedEnv {
        FixedEnv {
            user: user.into(),
            host: "h".into(),
        }
    }

    fn model() -> seized_geom::model3d::Model {
        use seized_geom::view3d::v3;
        seized_geom::model3d::Model::cuboid(v3(0.0, 0.0, 0.0), v3(1.0, 2.0, 3.0))
    }

    /// A closed project `<dir>/<name>.ssch` with one page, a stored document and a 3D model.
    fn project(dir: &Path, name: &str) -> PathBuf {
        let mut p = create(dir, name, &env("anna")).unwrap();
        let spec = NewPage {
            name: "1".into(),
            page_type: PageType::SchematicMultiLine,
            description: None,
            structure: Vec::new(),
            grid_mm: None,
            plot_frame: None,
            document: None,
            creator: "anna".into(),
            now: 0,
        };
        let st = PageStructure::default();
        let (_, ch) = page::create_page(&p.session.doc, p.root, &spec, &st).unwrap();
        p.session.commit("page", ch).unwrap();
        fs::write(
            project_file::data_dir_of(&p.path).join("documents/a.pdf"),
            b"%PDF",
        )
        .unwrap();
        crate::models::store(&p.path, &model()).unwrap();
        p.path.clone()
    }

    fn ids(p: &OpenProject) -> Vec<seized_core::object::ObjectId> {
        let mut v: Vec<_> = p.session.doc.iter().map(|o| o.id).collect();
        v.sort();
        v
    }

    #[test]
    fn a_restored_project_takes_the_place_of_none_outside_its_folder() {
        let tmp = tempfile::tempdir().unwrap();
        let projects = tmp.path().join("projects");
        fs::create_dir(&projects).unwrap();
        let outside = project(tmp.path(), "A");
        let backup = tmp.path().join("a.sschbak");
        back_up(&outside, &backup, &BackupOptions::default(), &env("anna")).unwrap();
        for overwrite in [false, true] {
            assert!(matches!(
                restore(&backup, &projects, "../A", overwrite, &env("x")),
                Err(ProjectError::InvalidName(_))
            ));
            assert!(outside.exists());
        }
    }

    #[test]
    fn two_projects_back_up_with_descriptions_and_restore() {
        // PRJ-047 acceptance: two projects backed up together give two files, each with its
        // description; restoring checks for existing projects.
        let tmp = tempfile::tempdir().unwrap();
        let projects = tmp.path().join("projects");
        let backups = tmp.path().join("backups");
        fs::create_dir_all(projects.join("plant")).unwrap();
        fs::create_dir_all(&backups).unwrap();
        let a = project(&projects, "A");
        let b = project(&projects.join("plant"), "B");
        let options = BackupOptions {
            description: "Shelf 3".into(),
            projects_dir: projects.clone(),
            ..Default::default()
        };
        for p in [&a, &b] {
            let name = &file_name_choices(p, &projects)[0];
            back_up(p, &backups.join(name), &options, &env("anna")).unwrap();
        }
        let found = backups_in(&backups).unwrap();
        assert_eq!(found.len(), 2);
        let info = read_info(&backups.join("B.sschbak")).unwrap();
        assert_eq!(info.description, "Shelf 3");
        assert_eq!(info.project, "B");
        assert_eq!(info.subdirectory, "plant");
        assert!(
            back_up(&a, &found[0], &options, &env("anna")).is_err(),
            "an existing backup is not replaced"
        );

        let original = open(&b, OpenMode::ReadOnly, &env("x")).unwrap();
        let want = ids(&original);
        drop(original);
        assert!(
            matches!(
                restore(&found[1], b.parent().unwrap(), "B", false, &env("x")),
                Err(ProjectError::Exists(_))
            ),
            "an existing project is not replaced without confirmation"
        );
        let restored = restore(&found[1], &projects, "B2", false, &env("x")).unwrap();
        assert!(
            ids(&restored).iter().all(|id| !want.contains(id)),
            "under another name: a copy with fresh ids"
        );
        assert_eq!(project_file::project_name(&restored), "B2");
        assert_eq!(
            fs::read(project_file::data_dir_of(&restored.path).join("documents/a.pdf")).unwrap(),
            b"%PDF"
        );
        // Without its models a restored cabinet would show nothing but outlines.
        let hash = crate::models::hash_of(&model().encode());
        assert_eq!(crate::models::load(&restored.path, &hash).unwrap(), model());
        assert!(
            !project_file::data_dir_of(&restored.path)
                .join(".package")
                .exists(),
            "the description is not a project file"
        );
        drop(restored);
        // Confirmed overwrite of a closed project: the same project again, ids kept.
        let replaced = restore(&found[1], &projects.join("plant"), "B", true, &env("x")).unwrap();
        assert_eq!(ids(&replaced), want, "object ids are kept");
    }

    #[test]
    fn filing_off_locks_and_archiving_deletes_and_backups_split() {
        // PRJ-048 AC: after file off the project cannot be edited (it opens read-only);
        // restoring the edited copy over it makes it editable again. Archiving leaves only
        // the project file. PRJ-047: a split backup is restored from its parts.
        let tmp = tempfile::tempdir().unwrap();
        let a = project(tmp.path(), "A");
        let target = tmp.path().join("A.sschbak");
        let off = BackupOptions {
            method: Method::FileOff,
            split: Some(4096),
            projects_dir: tmp.path().into(),
            ..Default::default()
        };
        back_up(&a, &target, &off, &env("anna")).unwrap();
        assert!(!target.exists(), "split into parts");
        let first = part(&target, 0);
        assert!(first.exists() && part(&target, 1).exists());
        assert_eq!(
            backups_in(tmp.path()).unwrap(),
            std::slice::from_ref(&first)
        );
        assert_eq!(read_info(&first).unwrap().project, "A");
        assert!(matches!(
            open(&a, OpenMode::Default, &env("x")),
            Err(ProjectError::NotOpenable(
                project_file::ProjectState::FiledOff
            ))
        ));
        assert!(open(&a, OpenMode::ReadOnly, &env("x")).is_ok());
        let back = restore(&first, tmp.path(), "A", true, &env("x")).unwrap();
        drop(back);
        assert!(
            open(&a, OpenMode::Default, &env("x")).is_ok(),
            "editable again"
        );
        // Archive.
        let archive = BackupOptions {
            method: Method::Archive,
            projects_dir: tmp.path().into(),
            ..Default::default()
        };
        back_up(&a, &tmp.path().join("A2.sschbak"), &archive, &env("anna")).unwrap();
        assert!(a.exists(), "the project file stays");
        assert!(!project_file::data_dir_of(&a).exists());
        assert_eq!(
            project_file::read_project_file(&a).unwrap().state,
            project_file::ProjectState::Archived
        );
    }

    #[test]
    fn a_backup_is_refused_while_the_project_is_open() {
        let tmp = tempfile::tempdir().unwrap();
        let a = project(tmp.path(), "A");
        let target = tmp.path().join("A.sschbak");
        let open_a = open(&a, OpenMode::Default, &env("bert")).unwrap();
        assert!(matches!(
            back_up(&a, &target, &BackupOptions::default(), &env("anna")),
            Err(ProjectError::Locked(_))
        ));
        assert!(!target.exists(), "no half backup is left");
        drop(open_a);
        back_up(&a, &target, &BackupOptions::default(), &env("anna")).unwrap();
        // The backup holds the project closed only while it runs.
        drop(open(&a, OpenMode::Exclusive, &env("anna")).unwrap());
    }

    #[test]
    fn restoring_onto_a_project_open_elsewhere_is_refused() {
        // PRJ-050 acceptance: restore onto a project open by another user is refused, also
        // when that user opened it write-protected.
        let tmp = tempfile::tempdir().unwrap();
        let a = project(tmp.path(), "A");
        let target = tmp.path().join("A.sschbak");
        back_up(&a, &target, &BackupOptions::default(), &env("anna")).unwrap();
        for mode in [OpenMode::Default, OpenMode::ReadOnly] {
            let mut other = open(&a, mode, &env("bert")).unwrap();
            other
                .announce(&Presence {
                    sign_in: "bert".into(),
                    computer: "pc2".into(),
                    mode,
                    ..Presence::default()
                })
                .unwrap();
            assert!(
                matches!(
                    restore(&target, tmp.path(), "A", true, &env("anna")),
                    Err(ProjectError::Locked(_))
                ),
                "{mode:?}"
            );
            assert!(a.exists(), "nothing was touched");
        }
    }

    #[test]
    fn a_backup_can_be_the_basis_of_a_new_project() {
        // PRJ-006: a backup selected as the template of a new project.
        let tmp = tempfile::tempdir().unwrap();
        let a = project(tmp.path(), "A");
        let target = tmp.path().join("A.sschbak");
        back_up(&a, &target, &BackupOptions::default(), &env("anna")).unwrap();
        let made = basic_project::create_project(
            tmp.path(),
            "New",
            &target,
            &CreateOptions::default(),
            &env("x"),
        )
        .unwrap();
        assert_eq!(
            made.session
                .doc
                .of_class(seized_core::props::class::PAGE)
                .count(),
            1
        );
        let original = open(&a, OpenMode::ReadOnly, &env("x")).unwrap();
        assert!(
            original
                .session
                .doc
                .iter()
                .all(|o| made.session.doc.get(o.id).is_none()),
            "a new project gets fresh ids"
        );
        assert!(read_info(&tmp.path().join("missing.sschbak")).is_err());
    }

    #[test]
    fn file_names_offer_the_sub_path() {
        let projects = Path::new("/p");
        let deep = Path::new("/p/north/old/X.ssch");
        assert_eq!(
            file_name_choices(deep, projects),
            ["X.sschbak", "north.old.X.sschbak"]
        );
        assert_eq!(
            file_name_choices(Path::new("/p/Y.ssch"), projects),
            ["Y.sschbak"]
        );
        assert_eq!(
            subdirectory_of(Path::new("/elsewhere/Z.ssch"), projects),
            ""
        );
    }

    #[test]
    fn overlong_backup_paths_are_refused() {
        let tmp = tempfile::tempdir().unwrap();
        let a = project(tmp.path(), "A");
        let long = tmp
            .path()
            .join(format!("{}.sschbak", "x".repeat(MAX_PATH_CHARS)));
        assert!(matches!(
            back_up(&a, &long, &BackupOptions::default(), &env("anna")),
            Err(ProjectError::InvalidName(_))
        ));
    }
}
