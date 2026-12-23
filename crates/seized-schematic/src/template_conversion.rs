//! Converting project templates of another form into basic projects (PRJ-004, AUTO-025,
//! ADR-0234): a project kept as a template, a backup, and a basic project whose database is
//! of an older schema, which cannot create projects any more.

use std::path::{Path, PathBuf};

use seized_core::action::{ActionContext, ActionDef, ActionError, ActionRegistry, Param};
use seized_core::object::ObjectId;
use seized_store::backup::{self, BACKUP_EXT};
use seized_store::basic_project::{self, BASIC_EXT};
use seized_store::project_file::{self, DATA_DIR_EXT, OpenMode, OpenProject, PROJECT_EXT};
use seized_store::system_log::{Severity, modules};
use seized_store::{ProjectDb, SCHEMA_VERSION};

use crate::state::AppState;

/// What a template is, by its extension.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Form {
    Project,
    Backup,
    Basic,
}

impl Form {
    fn of(path: &Path) -> Option<Form> {
        match path.extension()?.to_str()? {
            PROJECT_EXT => Some(Form::Project),
            BACKUP_EXT => Some(Form::Backup),
            BASIC_EXT => Some(Form::Basic),
            _ => None,
        }
    }
}

/// A folder in the system's temporary folder, removed when done.
pub(crate) struct WorkFolder(pub PathBuf);

impl WorkFolder {
    pub fn new() -> Result<Self, String> {
        let dir = std::env::temp_dir().join(format!("seized-{}", ObjectId::new()));
        std::fs::create_dir_all(&dir).map_err(|e| at(&dir, e))?;
        Ok(WorkFolder(dir))
    }
}

impl Drop for WorkFolder {
    fn drop(&mut self) {
        // Best effort: the system clears its temporary folder.
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Error `e` with the file it concerns.
pub(crate) fn at(path: &Path, e: impl std::fmt::Display) -> String {
    format!("{}: {e}", path.display())
}

/// The templates of `forms` below `dir`, at any depth.
fn templates_below(dir: &Path, forms: &[Form], out: &mut Vec<PathBuf>) -> std::io::Result<()> {
    for e in std::fs::read_dir(dir)? {
        let path = e?.path();
        if path.is_dir() {
            // A project's own folder holds its documents, not templates.
            if path.extension().is_none_or(|x| x != DATA_DIR_EXT) {
                templates_below(&path, forms, out)?;
            }
        } else if Form::of(&path).is_some_and(|f| forms.contains(&f)) {
            out.push(path);
        }
    }
    Ok(())
}

/// Copies folder `from` to `to`; without `files`, only the folders in it.
fn copy_folder(from: &Path, to: &Path, files: bool) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for e in std::fs::read_dir(from)? {
        let e = e?;
        let target = to.join(e.file_name());
        if e.file_type()?.is_dir() {
            copy_folder(&e.path(), &target, true)?;
        } else if files {
            std::fs::copy(e.path(), &target)?;
        }
    }
    Ok(())
}

/// Brings the database at `path` to the current schema.
fn migrate(path: &Path) -> Result<(), String> {
    ProjectDb::open(path, false)
        .map(drop)
        .map_err(|e| at(path, e))
}

impl AppState {
    /// A copy of the project at `template` in `work`, of the current schema: the template
    /// itself may be write-protected, open or of an older schema, and stays as it is.
    fn copied_project(&self, template: &Path, work: &Path) -> Result<OpenProject, String> {
        let db = project_file::db_path_of(template).map_err(|e| at(template, e))?;
        let name = template.file_name().ok_or("no file name")?;
        let copy = work.join(name);
        std::fs::copy(template, &copy).map_err(|e| at(template, e))?;
        let copied_db = project_file::db_path_of(&copy).map_err(|e| at(template, e))?;
        if let (Some(from), Some(to)) = (db.parent(), copied_db.parent()) {
            // The database lies beside the folders.
            copy_folder(from, to, false).map_err(|e| at(template, e))?;
        }
        ProjectDb::open_outdated(&db)
            .and_then(|d| d.copy_to(&copied_db))
            .map_err(|e| at(template, e))?;
        migrate(&copied_db)?;
        project_file::open(&copy, OpenMode::ReadOnly, self.env.as_ref())
            .map_err(|e| at(template, e))
    }

    /// Makes a basic project of `template`, in `folder` or beside it. None: it is a basic
    /// project that needs no conversion.
    pub fn convert_template(
        &self,
        template: &Path,
        folder: Option<&Path>,
    ) -> Result<Option<PathBuf>, String> {
        let form = Form::of(template).ok_or_else(|| at(template, "not a project template"))?;
        let stem = template.file_stem().unwrap_or_default().to_string_lossy();
        let folder = folder.or(template.parent()).unwrap_or(Path::new("."));
        let target = folder.join(format!("{stem}.{BASIC_EXT}"));
        std::fs::create_dir_all(folder).map_err(|e| at(folder, e))?;
        if form == Form::Basic {
            let version = ProjectDb::schema_version_at(template).map_err(|e| at(template, e))?;
            if version >= SCHEMA_VERSION {
                return Ok(None);
            }
            if target == template {
                // As an upgraded project's database: the old file beside the new one.
                let old = template.with_extension(format!("schema{version}.bak"));
                std::fs::copy(template, &old).map_err(|e| at(&old, e))?;
            } else if target.exists() {
                return Err(at(&target, "the file exists already"));
            } else {
                std::fs::copy(template, &target).map_err(|e| at(&target, e))?;
            }
            migrate(&target)?;
            return Ok(Some(target));
        }
        let work = WorkFolder::new()?;
        let project = if form == Form::Project {
            self.copied_project(template, &work.0)?
        } else {
            // A backup of an older schema is read after an upgrade, of a copy.
            let copy = work.0.join(template.file_name().unwrap_or_default());
            let old = ProjectDb::schema_version_at(template).is_ok_and(|v| v < SCHEMA_VERSION);
            let source = if old {
                std::fs::copy(template, &copy).map_err(|e| at(template, e))?;
                migrate(&copy)?;
                copy.as_path()
            } else {
                template
            };
            backup::restore(source, &work.0, &stem, false, self.env.as_ref())
                .map_err(|e| at(template, e))?
        };
        let mut vars = self.path_vars_of(Some(&project.path));
        if let Some(dir) = template.parent() {
            vars.set("PROJECT", dir.display().to_string());
        }
        basic_project::save(&project, &target, &vars).map_err(|e| at(&target, e))?;
        Ok(Some(target))
    }

    /// ConvertTemplates (AUTO-025): one template, or every one below a folder; a system
    /// message for each converted or failed one.
    fn convert_templates_action(&mut self, c: &mut ActionContext) -> Result<(), ActionError> {
        let invalid = |m: &str| ActionError::InvalidArgument(m.into());
        let given = |k: &str| c.get(k).filter(|v| !v.is_empty()).map(PathBuf::from);
        let forms: &[Form] = match c.get("FileTypes").unwrap_or("ALL").to_uppercase().as_str() {
            "" | "ALL" => &[Form::Project, Form::Backup, Form::Basic],
            "PROJECT" => &[Form::Project],
            "BACKUP" => &[Form::Backup],
            "BASIC" => &[Form::Basic],
            _ => return Err(invalid("FileTypes is ALL, PROJECT, BACKUP or BASIC")),
        };
        let templates = match (given("ProjectTemplate"), given("Folder")) {
            (Some(p), None) => vec![p],
            (None, Some(f)) => {
                let mut v = Vec::new();
                templates_below(&f, forms, &mut v).map_err(|e| ActionError::Failed(at(&f, e)))?;
                v.sort();
                v
            }
            _ => return Err(invalid("give ProjectTemplate or Folder")),
        };
        let target = given("TargetFolder");
        let mut converted = 0;
        let mut failures = Vec::new();
        for t in templates {
            let (severity, text) = match self.convert_template(&t, target.as_deref()) {
                Ok(None) => continue,
                Ok(Some(basic)) => {
                    converted += 1;
                    let text = format!("{} -> {}", t.display(), basic.display());
                    (Severity::Note, text)
                }
                Err(e) => {
                    failures.push(e.clone());
                    (Severity::Warning, e)
                }
            };
            self.log_message(modules::PROJECT, 3, severity, &text, None);
        }
        c.set(seized_core::action::RESULT, converted.to_string());
        if failures.is_empty() {
            Ok(())
        } else {
            Err(ActionError::Failed(failures.join("; ")))
        }
    }
}

pub fn register(r: &mut ActionRegistry<AppState>) {
    const CONVERT: &[Param] = &[
        Param::optional("ProjectTemplate", "One template file", ""),
        Param::optional("Folder", "Every template below this folder", ""),
        Param::optional(
            "FileTypes",
            "The templates taken from the folder: projects, backups, basic projects of an older version",
            "ALL",
        )
        .one_of(&["ALL", "PROJECT", "BACKUP", "BASIC"]),
        Param::optional(
            "TargetFolder",
            "Where the basic projects go; beside their templates without",
            "",
        ),
    ];
    r.register(
        ActionDef::new(
            "ConvertTemplates",
            "Convert templates",
            "Make basic projects of project templates in another form",
        )
        .params(CONVERT)
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, c| s.convert_templates_action(c),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::action::Channel;

    #[test]
    fn a_directory_of_templates_becomes_basic_projects() {
        // PRJ-004 acceptance: a project and a backup, one in a subfolder; each yields a
        // basic project a project can be created from, and the templates stay.
        let tmp = tempfile::tempdir().unwrap();
        let folder = tmp.path().join("templates");
        let sub = folder.join("sub");
        std::fs::create_dir_all(&sub).unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(&folder, "House").unwrap();
        s.create_page("7", seized_core::PageType::Graphics, "", "", "")
            .unwrap();
        s.close_project();
        s.create_project(&sub, "Plant").unwrap();
        let project = s.project.as_ref().unwrap().path.clone();
        let docs = seized_store::documents::documents_dir(&project);
        std::fs::create_dir_all(&docs).unwrap();
        std::fs::write(docs.join("note.txt"), "carried").unwrap();
        let run = |s: &mut AppState, args: &[(&str, &str)]| {
            let mut c = ActionContext::new();
            for (k, v) in args {
                c.set(k, v.to_string());
            }
            // The project "Plant" is still open: its template is read all the same.
            s.run_action(Some(Channel::CommandLine), "ConvertTemplates", &mut c)
                .unwrap();
            c.get(seized_core::action::RESULT).unwrap().to_string()
        };
        let all = folder.display().to_string();
        assert_eq!(
            run(&mut s, &[("Folder", &all), ("FileTypes", "BACKUP")]),
            "0"
        );
        assert_eq!(run(&mut s, &[("Folder", &all)]), "2");
        assert!(project.exists(), "the template stays");
        s.close_project();
        for (basic, name) in [
            (folder.join("House.sschb"), "H"),
            (sub.join("Plant.sschb"), "P"),
        ] {
            s.create_project_from_basic(tmp.path(), name, &basic, &Default::default())
                .unwrap();
        }
        let docs = seized_store::documents::documents_dir(&tmp.path().join("P.ssch"));
        assert_eq!(std::fs::read(docs.join("note.txt")).unwrap(), b"carried");
        s.close_project();
        // Basic projects of this version need nothing.
        assert_eq!(
            run(&mut s, &[("Folder", &all), ("FileTypes", "BASIC")]),
            "0"
        );
    }

    #[test]
    fn a_backup_becomes_a_basic_project_in_the_target_folder() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "Plant").unwrap();
        let target = tmp.path().join("Saved.sschbak");
        let project = s.project.as_ref().unwrap().path.clone();
        s.close_project();
        backup::back_up(&project, &target, &Default::default(), s.env.as_ref()).unwrap();
        let out = tmp.path().join("out");
        let basic = s.convert_template(&target, Some(&out)).unwrap().unwrap();
        assert_eq!(basic, out.join("Saved.sschb"));
        s.create_project_from_basic(tmp.path(), "New", &basic, &Default::default())
            .unwrap();
    }

    #[test]
    fn a_basic_project_of_an_older_schema_is_brought_up_to_date() {
        let tmp = tempfile::tempdir().unwrap();
        let old = tmp.path().join("Old.sschb");
        // A database from before the schema, as in the UpgradeProjects test.
        rusqlite::Connection::open(&old)
            .unwrap()
            .execute_batch("CREATE TABLE legacy (x INTEGER)")
            .unwrap();
        let s = test_state(tmp.path());
        let basic = s.convert_template(&old, None).unwrap().unwrap();
        assert_eq!(basic, old);
        assert_eq!(ProjectDb::schema_version_at(&old).unwrap(), SCHEMA_VERSION);
        assert!(tmp.path().join("Old.schema0.bak").exists());
        assert_eq!(s.convert_template(&old, None).unwrap(), None, "done");
    }
}
