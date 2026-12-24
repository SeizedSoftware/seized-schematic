//! The project maintenance actions of automation (T6.31): switching the project type,
//! compressing, updating master data and backing up projects without dialogs.

use std::path::PathBuf;

use seized_core::action::{ActionContext, ActionDef, ActionError, ActionRegistry, Param};
use seized_store::backup::Method;

use crate::action_params::{coded, failed, flag, given, invalid};
use crate::state::AppState;

impl AppState {
    /// SwitchProjectType (AUTO-023): PROJECTTYPE 1 a schematic project, 2 a macro project;
    /// without it the other type.
    fn switch_project_type(&mut self, c: &ActionContext) -> Result<(), ActionError> {
        use seized_core::macro_box::{MACRO_PROJECT, PROJECT_TYPE_SETTING, SCHEMATIC_PROJECT};
        self.require_project()?;
        let macro_project = match c.get("PROJECTTYPE").filter(|t| !t.is_empty()) {
            Some("1") => false,
            Some("2") => true,
            Some(other) => return Err(invalid(format!("PROJECTTYPE is 1 or 2, not '{other}'"))),
            None => !seized_core::macro_box::is_macro_project(&self.settings),
        };
        let value = if macro_project {
            MACRO_PROJECT
        } else {
            SCHEMATIC_PROJECT
        };
        self.set_setting(
            PROJECT_TYPE_SETTING,
            seized_core::value::Value::Text(value.into()),
        )
        .map_err(failed)
    }

    /// compress (AUTO-023): the project compressed through CONFIGSCHEME (the scheme used
    /// last without).
    fn compress_action(&mut self, c: &ActionContext) -> Result<(), ActionError> {
        use crate::compress_ui::Run;
        self.require_project()?;
        let name = match c.get("CONFIGSCHEME").filter(|s| !s.is_empty()) {
            Some(n) => n.to_string(),
            None => match self.settings.text(Run::Compress.last_setting()) {
                n if n.is_empty() => seized_core::scheme::DEFAULT_SCHEME.to_string(),
                n => n,
            },
        };
        let values = self
            .compress_schemes
            .get(&name)
            .ok_or_else(|| failed(format!("There is no compression scheme '{name}'")))?
            .values
            .clone();
        self.run_rules(Run::Compress, &name, &values)
            .map(drop)
            .map_err(failed)
    }

    /// backup /TYPE:PROJECT (AUTO-019): the project backed up into DESTINATIONPATH (the
    /// last backup directory without) by BACKUPMETHOD.
    fn backup_action(&mut self, c: &ActionContext) -> Result<(), ActionError> {
        match c.get("TYPE").map(str::to_ascii_uppercase).as_deref() {
            Some("PROJECT") => {}
            Some("MASTERDATA") => return self.master_data_backup_action(c),
            _ => return Err(invalid("TYPE is PROJECT or MASTERDATA")),
        }
        self.require_project()?;
        let project = self
            .project
            .as_ref()
            .ok_or_else(|| failed("No project is open".into()))?
            .path
            .clone();
        let mut d = self.backup_dialog(vec![project]);
        if let Some(name) = c.get("ARCHIVENAME").filter(|n| !n.is_empty()) {
            if name.contains(['/', '\\']) {
                return Err(invalid("ARCHIVENAME is a file name without a path"));
            }
            d.file_name = name.to_string();
        }
        if let Some(dir) = c.get("DESTINATIONPATH").filter(|d| !d.is_empty()) {
            d.target_dir = PathBuf::from(dir).display().to_string();
        }
        if let Some(comment) = c.get("COMMENT") {
            d.description = comment.to_string();
        }
        d.copy_referenced = c.get("AUTOCOPYREFDATA") == Some("1");
        d.method = match c
            .get("BACKUPMETHOD")
            .map(str::to_ascii_uppercase)
            .as_deref()
        {
            None | Some("" | "BACKUP") => Method::SaveAdditionally,
            Some("SOURCEOUT") => Method::FileOff,
            Some("ARCHIVE") => Method::Archive,
            Some(other) => {
                return Err(invalid(format!(
                    "BACKUPMETHOD is BACKUP, SOURCEOUT or ARCHIVE, not '{other}'"
                )));
            }
        };
        self.back_up_projects(&d).map_err(failed)
    }
}

/// The project files below `dir`, at any depth, sorted.
pub(crate) fn projects_in(dir: &std::path::Path) -> std::io::Result<Vec<PathBuf>> {
    let mut v = Vec::new();
    projects_below(dir, &mut v)?;
    v.sort();
    Ok(v)
}

/// The project files below `dir`, at any depth.
fn projects_below(dir: &std::path::Path, out: &mut Vec<PathBuf>) -> std::io::Result<()> {
    for e in std::fs::read_dir(dir)? {
        let path = e?.path();
        if path.is_dir() {
            projects_below(&path, out)?;
        } else if path
            .extension()
            .is_some_and(|x| x == seized_store::project_file::PROJECT_EXT)
        {
            out.push(path);
        }
    }
    Ok(())
}

/// Whether project `project` is one to leave alone: completed, or its project file
/// read-only.
fn write_protected(project: &std::path::Path) -> bool {
    use seized_store::project_file::{ProjectState, read_project_file};
    std::fs::metadata(project).is_ok_and(|m| m.permissions().readonly())
        || read_project_file(project).is_ok_and(|f| f.state != ProjectState::Normal)
}

impl AppState {
    /// Upgrades project `project` to the current database schema (AUTO-025) unless it has
    /// it: a back-up archive of the old state beside it first (NEWS-022, unless
    /// `no_backup`), then the database opened writable once, which runs the migrations. Returns whether it was upgraded.
    pub fn upgrade_project(
        &mut self,
        project: &std::path::Path,
        no_backup: bool,
    ) -> Result<bool, String> {
        use seized_store::{ProjectDb, SCHEMA_VERSION};
        let db = seized_store::project_file::db_path_of(project).map_err(|e| e.to_string())?;
        let version =
            ProjectDb::schema_version_at(&db).map_err(|e| format!("{}: {e}", project.display()))?;
        if version >= SCHEMA_VERSION {
            return Ok(false);
        }
        let run = |s: &mut Self| -> Result<(), String> {
            if !no_backup {
                s.archive_before_upgrade(project, version)
                    .map_err(|e| format!("{}: {e}", project.display()))?;
            }
            ProjectDb::open(&db, false).map_err(|e| format!("{}: {e}", project.display()))?;
            Ok(())
        };
        self.with_closed(project, run)?;
        Ok(true)
    }

    /// Backs up `project`, still of schema `version`, into its directory. An archive of an
    /// earlier attempt stays: the new one takes the next free name.
    fn archive_before_upgrade(
        &self,
        project: &std::path::Path,
        version: i64,
    ) -> Result<(), seized_store::project_file::ProjectError> {
        use seized_store::backup::{self, BACKUP_EXT, BackupOptions};
        let name = project
            .file_stem()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let target = (1..)
            .map(|n| match n {
                1 => format!("{name}.schema{version}.{BACKUP_EXT}"),
                n => format!("{name}.schema{version}.{n}.{BACKUP_EXT}"),
            })
            .map(|f| project.with_file_name(f))
            .find(|p| !p.exists())
            .expect("some number is free");
        let options = BackupOptions {
            description: self
                .i18n
                .tr("Before the import into the current version")
                .to_string(),
            projects_dir: self.projects_dir.clone(),
            ..Default::default()
        };
        backup::back_up(project, &target, &options, self.env.as_ref()).map(drop)
    }

    /// UpgradeProjects (AUTO-025): one project, the open one without parameters, or every project below a folder; a system
    /// message for each upgraded or failed one.
    fn upgrade_projects_action(&mut self, c: &mut ActionContext) -> Result<(), ActionError> {
        use seized_store::system_log::{Severity, modules};
        let projects = match (
            c.get("Project").filter(|p| !p.is_empty()),
            c.get("Folder").filter(|f| !f.is_empty()),
        ) {
            (Some(p), None) => vec![PathBuf::from(p)],
            (None, Some(f)) => {
                projects_in(std::path::Path::new(f)).map_err(|e| failed(format!("{f}: {e}")))?
            }
            // Automated processing runs on the open project, which has been imported.
            (None, None) if self.project.is_some() => {
                self.project.iter().map(|p| p.path.clone()).collect()
            }
            _ => return Err(invalid("give Project or Folder")),
        };
        let no_backup = flag(c, "NoBackup", false)?;
        let protected = flag(c, "UpgradeWriteProtectedProjects", false)?;
        let connections = flag(c, "UpdateConnections", false)?;
        let mut upgraded = 0;
        let mut failures = Vec::new();
        for p in projects {
            if !protected && write_protected(&p) && Self::project_needs_upgrade(&p) == Ok(true) {
                let text = format!("{}: write-protected, not upgraded", p.display());
                self.log_message(modules::PROJECT, 3, Severity::Note, &text, None);
                continue;
            }
            let upgraded_now = self.upgrade_project(&p, no_backup).and_then(|done| {
                if done && connections {
                    self.with_project(&p, |s| s.update_connections(false))?;
                }
                Ok(done)
            });
            match upgraded_now {
                Ok(true) => {
                    upgraded += 1;
                    let text = format!("{}: upgraded", p.display());
                    self.log_message(modules::PROJECT, 3, Severity::Note, &text, None);
                }
                Ok(false) => {}
                Err(e) => {
                    self.log_message(modules::PROJECT, 3, Severity::Warning, &e, None);
                    failures.push(e);
                }
            }
        }
        c.set(seized_core::action::RESULT, upgraded.to_string());
        if failures.is_empty() {
            Ok(())
        } else {
            Err(failed(failures.join("; ")))
        }
    }
}

impl AppState {
    /// projectmanagement (AUTO-024): LOADDIRECTORY loads every project below a directory
    /// (the projects directory without one) into project management; REORGANIZE repairs
    /// and compacts the project.
    fn project_management_action(&mut self, c: &mut ActionContext) -> Result<(), ActionError> {
        match c.get("TYPE").map(str::to_ascii_uppercase).as_deref() {
            Some("LOADDIRECTORY") => {
                let dir = match c.get("PROJECTSDIRECTORY").filter(|d| !d.is_empty()) {
                    Some(d) => PathBuf::from(d),
                    None => self.projects_dir.clone(),
                };
                let below = flag(c, "SCANSUBDIRECTORIES", true)?;
                let n = self.management_load(&dir, below).map_err(failed)?;
                c.set(seized_core::action::RESULT, n.to_string());
                Ok(())
            }
            Some("REORGANIZE") => {
                self.require_project()?;
                let project = self
                    .project
                    .as_ref()
                    .ok_or_else(|| failed("No project is open".into()))?
                    .path
                    .clone();
                let d = crate::project_data_ui::ReorganizeDialog {
                    projects: vec![project],
                    advanced: c.get("EXTENDEDMODE") == Some("1"),
                    result: None,
                };
                let summary = self.reorganize_projects(&d).map_err(failed)?;
                c.set(seized_core::action::RESULT, summary);
                Ok(())
            }
            Some("READPROJECTINFO") => {
                // PRJ-021: the list "Output project list" writes, read back.
                let file = given(c, "FILENAME").ok_or_else(|| invalid("FILENAME is needed"))?;
                let xml =
                    std::fs::read_to_string(file).map_err(|e| failed(format!("{file}: {e}")))?;
                let n = self
                    .management_db()
                    .map_err(failed)?
                    .load_project_list_xml(&xml)
                    .map_err(|e| failed(e.to_string()))?;
                c.set(seized_core::action::RESULT, n.to_string());
                Ok(())
            }
            Some("CREATESNAPSHOTCOPY") => {
                self.require_project()?;
                let target = PathBuf::from(
                    given(c, "FILENAME").ok_or_else(|| invalid("FILENAME is needed"))?,
                );
                let name = target
                    .file_stem()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                let dir = target
                    .parent()
                    .filter(|p| !p.as_os_str().is_empty())
                    .map_or_else(|| self.projects_dir.clone(), std::path::Path::to_path_buf);
                // PDAT-041: the write-protected copy kept to compare with later.
                let made = self
                    .generate_reference(&crate::compare_ui::ReferenceDialog {
                        dir: dir.display().to_string(),
                        name,
                        temporary: false,
                        error: None,
                    })
                    .map_err(failed)?;
                c.set(seized_core::action::RESULT, made.display().to_string());
                Ok(())
            }
            Some(ty @ ("EXPORTPROPERTYPLACEMENTSSCHEMAS" | "IMPORTPROPERTYPLACEMENTSSCHEMAS")) => {
                self.require_project()?;
                let file = PathBuf::from(
                    given(c, "FILENAME").ok_or_else(|| invalid("FILENAME is needed"))?,
                );
                let n = if ty == "EXPORTPROPERTYPLACEMENTSSCHEMAS" {
                    let all = self
                        .session()
                        .map(|s| seized_core::project_arrangements::all(&s.doc))
                        .unwrap_or_default()
                        .into_iter()
                        .map(|a| a.id)
                        .collect();
                    self.export_arrangements(&all, &file)
                } else {
                    self.import_arrangements(&file, flag(c, "OVERWRITE", false)?)
                }
                .map_err(failed)?;
                c.set(seized_core::action::RESULT, n.to_string());
                Ok(())
            }
            Some("CORRECTPROJECTITEMS") => {
                use seized_core::function::Representation::{MultiLine, Overview, SingleLine};
                self.require_project()?;
                // EDT-062: the correction the program has is that of the main functions.
                let priority = coded(
                    c,
                    "SCHEME",
                    MultiLine,
                    &[MultiLine, SingleLine, Overview].map(|r| (r.label(), r)),
                )?;
                let n = self.correct_main_functions(priority).map_err(failed)?;
                c.set(seized_core::action::RESULT, n.to_string());
                Ok(())
            }
            _ => Err(invalid(
                "TYPE is LOADDIRECTORY, READPROJECTINFO, REORGANIZE, CREATESNAPSHOTCOPY, EXPORTPROPERTYPLACEMENTSSCHEMAS, IMPORTPROPERTYPLACEMENTSSCHEMAS or CORRECTPROJECTITEMS",
            )),
        }
    }
}

/// The master data category MDTYPE names (AUTO-019).
fn master_data_kind(
    c: &ActionContext,
) -> Result<seized_store::master_data_backup::Kind, ActionError> {
    use seized_store::master_data_backup::Kind;
    match c.get("MDTYPE").map(str::to_ascii_uppercase).as_deref() {
        Some("SYMBOLS") => Ok(Kind::SymbolLibraries),
        Some("FORMS") => Ok(Kind::Forms),
        Some("PLOTFRAMES") => Ok(Kind::PlotFrames),
        Some("PARTS") => Ok(Kind::PartsData),
        Some("USERDATA") => Ok(Kind::Settings),
        Some("BASICPROJECTS") => Ok(Kind::BasicProjects),
        Some(other @ ("MACROS" | "DICTIONARIES")) => Err(failed(format!(
            "{other} are not backed up as master data: they are files of their own folders"
        ))),
        _ => Err(invalid(
            "MDTYPE is SYMBOLS, FORMS, PLOTFRAMES, PARTS, USERDATA or BASICPROJECTS",
        )),
    }
}

impl AppState {
    /// backup /TYPE:MASTERDATA (AUTO-019): the items of a master data category whose file
    /// names match FILENAME, bundled into one archive.
    fn master_data_backup_action(&mut self, c: &ActionContext) -> Result<(), ActionError> {
        let kind = master_data_kind(c)?;
        let mut d = crate::master_data_backup_ui::BackupDialog {
            kind,
            directory: c.get("SOURCEPATH").unwrap_or("").to_string(),
            subdirectories: true,
            file_name: c.get("ARCHIVENAME").unwrap_or("").to_string(),
            description: c.get("COMMENT").unwrap_or("").to_string(),
            target: c.get("DESTINATIONPATH").unwrap_or("").to_string(),
            ..Default::default()
        };
        let pattern = c.get("FILENAME").filter(|f| !f.is_empty()).unwrap_or("*");
        d.chosen = self
            .backup_entries(&d)
            .map_err(failed)?
            .into_iter()
            .map(|e| e.name)
            .filter(|n| {
                let file = n.rsplit('/').next().unwrap_or(n);
                pattern == "*.*" || seized_core::filter::wildcard(pattern, file)
            })
            .collect();
        if d.chosen.is_empty() {
            return Err(failed(format!("No item matches {pattern}")));
        }
        self.back_up_master_data(&d).map(drop).map_err(failed)
    }

    /// restore (AUTO-020): a project backup restored as PROJECTNAME (its folder and name),
    /// or a master data backup into DESTINATIONPATH.
    fn restore_action(&mut self, c: &ActionContext) -> Result<(), ActionError> {
        let archive = c
            .get("ARCHIVENAME")
            .filter(|a| !a.is_empty())
            .map(PathBuf::from)
            .ok_or_else(|| invalid("ARCHIVENAME is needed"))?;
        match c.get("TYPE").map(str::to_ascii_uppercase).as_deref() {
            Some("PROJECT") => {
                let info =
                    seized_store::backup::read_info(&archive).map_err(|e| failed(e.to_string()))?;
                let (dir, name) = match c.get("PROJECTNAME").filter(|p| !p.is_empty()) {
                    Some(p) => {
                        let p = std::path::Path::new(p);
                        (
                            p.parent()
                                .map(std::path::Path::to_path_buf)
                                .unwrap_or_default(),
                            p.file_stem()
                                .map(|n| n.to_string_lossy().into_owned())
                                .unwrap_or_default(),
                        )
                    }
                    None => (self.projects_dir.clone(), info.project.clone()),
                };
                let d = crate::backup_ui::RestoreDialog {
                    backup_dir: archive
                        .parent()
                        .map(|p| p.display().to_string())
                        .unwrap_or_default(),
                    available: vec![(archive.clone(), info)],
                    selected: vec![archive],
                    target_dir: dir.display().to_string(),
                    in_subdirectory: false,
                    name,
                    confirm: None,
                    error: None,
                };
                let replaced = self.restore_projects(&d, false).map_err(failed)?;
                if !replaced.is_empty() {
                    return Err(failed(format!("{} exists already", replaced[0].display())));
                }
                Ok(())
            }
            Some("MASTERDATA") => {
                use seized_store::master_data_backup::Kind;
                let ext = archive.extension().and_then(|e| e.to_str()).unwrap_or("");
                let kind = Kind::ALL
                    .into_iter()
                    .find(|k| k.backup_extension() == ext)
                    .ok_or_else(|| {
                        failed(format!("{} is no master data backup", archive.display()))
                    })?;
                let d = crate::master_data_backup_ui::RestoreDialog {
                    kind,
                    backup: Some(archive),
                    target: c.get("DESTINATIONPATH").unwrap_or("").to_string(),
                    ..Default::default()
                };
                self.restore_master_data(&d, true)
                    .map(drop)
                    .map_err(|e| failed(e.unwrap_or_else(|e| e)))
            }
            _ => Err(invalid("TYPE is PROJECT or MASTERDATA")),
        }
    }
}

impl AppState {
    /// synchronize (AUTO-023): the representation types synchronised from MULTILINE,
    /// SINGLELINE or OVERVIEW, or parts copied between the project and the parts database.
    fn synchronize_action(&mut self, c: &ActionContext) -> Result<(), ActionError> {
        use seized_core::function::Representation;
        self.require_project()?;
        // The parts on both sides, filtered by `keep(in project, in database)`.
        let parts = |s: &mut AppState, keep: &dyn Fn(bool, bool) -> bool| {
            s.parts_sync_rows().map_err(failed).map(|rows| {
                rows.into_iter()
                    .filter(|r| keep(r.project.is_some(), r.system.is_some()))
                    .map(|r| (r.number, r.variant))
                    .collect::<Vec<_>>()
            })
        };
        match c.get("TYPE").map(str::to_ascii_uppercase).as_deref() {
            Some("MULTILINE") => self.synchronise_representations(Representation::MultiLine, &[]),
            Some("SINGLELINE") => self.synchronise_representations(Representation::SingleLine, &[]),
            Some("OVERVIEW") => self.synchronise_representations(Representation::Overview, &[]),
            Some("SYSTEMPARTSTOPROJECT") => {
                // STOREMODE 0 adds the parts the project lacks, 1 overwrites the ones it
                // has, 2 does both.
                let wanted = match c.get("STOREMODE").unwrap_or("0") {
                    "" | "0" => parts(self, &|p, d| d && !p)?,
                    "1" => parts(self, &|p, d| d && p)?,
                    "2" => parts(self, &|_, d| d)?,
                    other => {
                        return Err(invalid(format!("STOREMODE is 0, 1 or 2, not '{other}'")));
                    }
                };
                self.parts_to_project(&wanted)
            }
            // AUTO-002's "Update parts in project" and "Complete parts in project".
            Some("UPDATEPROJECTPARTS") => self.update_project_parts(),
            Some("COMPLETEPROJECTPARTS") => self.complete_project_parts(),
            Some("PARTSTOSYSTEM") => {
                let wanted = parts(self, &|p, _| p)?;
                self.parts_to_system(&wanted)
            }
            _ => {
                return Err(invalid(
                    "TYPE is MULTILINE, SINGLELINE, OVERVIEW, SYSTEMPARTSTOPROJECT, PARTSTOSYSTEM, \
                     UPDATEPROJECTPARTS or COMPLETEPROJECTPARTS",
                ));
            }
        }
        .map(drop)
        .map_err(failed)
    }
}

pub fn register(r: &mut ActionRegistry<AppState>) {
    const SYNCHRONIZE: &[Param] = &[
        Param::required(
            "TYPE",
            "MULTILINE, SINGLELINE, OVERVIEW, SYSTEMPARTSTOPROJECT, PARTSTOSYSTEM, \
             UPDATEPROJECTPARTS (newer database parts) or COMPLETEPROJECTPARTS (used parts \
             the project lacks)",
        ),
        Param::optional("PROJECTNAME", "The project, as edit finds it", ""),
        Param::optional(
            "STOREMODE",
            "SYSTEMPARTSTOPROJECT: 0 adds the parts the project lacks",
            "0",
        ),
    ];
    r.register(
        ActionDef::new(
            "synchronize",
            "Synchronize",
            "Synchronize representation types, or parts between the project and the parts database",
        )
        .params(SYNCHRONIZE)
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, c| s.synchronize_action(c),
    );
    const RESTORE: &[Param] = &[
        Param::required("TYPE", "PROJECT or MASTERDATA").one_of(&["PROJECT", "MASTERDATA"]),
        Param::required("ARCHIVENAME", "The backup, with its path"),
        Param::optional(
            "PROJECTNAME",
            "PROJECT: the project to restore as; the backup's without",
            "",
        ),
        Param::optional(
            "DESTINATIONPATH",
            "MASTERDATA: where to restore; the category's folder without",
            "",
        ),
    ];
    r.register(
        ActionDef::new(
            "restore",
            "Restore",
            "Restore a project or master data from a backup",
        )
        .params(RESTORE)
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, c| s.restore_action(c),
    );
    const MANAGEMENT: &[Param] = &[
        Param::required(
            "TYPE",
            "LOADDIRECTORY, READPROJECTINFO, REORGANIZE, CREATESNAPSHOTCOPY, EXPORTPROPERTYPLACEMENTSSCHEMAS, IMPORTPROPERTYPLACEMENTSSCHEMAS or CORRECTPROJECTITEMS",
        ),
        Param::optional("PROJECTNAME", "The project, as edit finds it", ""),
        Param::optional(
            "FILENAME",
            "The snapshot's project file, the project list or the file of the property arrangements",
            "",
        ),
        Param::optional(
            "SCHEME",
            "CORRECTPROJECTITEMS: the representation type whose function becomes main first",
            "Multi-line",
        )
        .one_of(&["Multi-line", "Single-line", "Overview"]),
        Param::optional(
            "OVERWRITE",
            "IMPORTPROPERTYPLACEMENTSSCHEMAS: 1 replaces arrangements of the same name",
            "0",
        )
        .one_of(&["0", "1"]),
        Param::optional(
            "EXTENDEDMODE",
            "REORGANIZE: 1 also removes orphaned objects",
            "0",
        )
        .one_of(&["0", "1"]),
        Param::optional(
            "PROJECTSDIRECTORY",
            "LOADDIRECTORY: the directory; the projects directory without",
            "",
        ),
        Param::optional(
            "SCANSUBDIRECTORIES",
            "LOADDIRECTORY: subdirectories too",
            "1",
        )
        .one_of(&["0", "1"]),
    ];
    r.register(
        ActionDef::new(
            "projectmanagement",
            "Project management",
            "Load a directory into project management, or reorganize a project",
        )
        .params(MANAGEMENT)
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, c| s.project_management_action(c),
    );
    const UPGRADE: &[Param] = &[
        Param::optional("Project", "One project file", ""),
        Param::optional("Folder", "Every project below this folder", ""),
        Param::optional("NoBackup", "1 makes no backup first", "0").one_of(&["0", "1"]),
        Param::optional(
            "UpgradeWriteProtectedProjects",
            "1 also upgrades completed projects and those whose project file is read-only",
            "0",
        )
        .one_of(&["0", "1"]),
        Param::optional(
            "UpdateConnections",
            "1 updates the connections of each project upgraded",
            "0",
        )
        .one_of(&["0", "1"]),
    ];
    r.register(
        ActionDef::new(
            "UpgradeProjects",
            "Upgrade projects",
            "Bring projects to the current database schema, each backed up first",
        )
        .params(UPGRADE)
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, c| s.upgrade_projects_action(c),
    );
    const SWITCH: &[Param] = &[
        Param::optional("PROJECTNAME", "The project, as edit finds it", ""),
        Param::optional(
            "PROJECTTYPE",
            "1 a schematic project, 2 a macro project; the other type without",
            "",
        ),
    ];
    r.register(
        ActionDef::new(
            "SwitchProjectType",
            "Switch project type",
            "Make the project a schematic or a macro project",
        )
        .params(SWITCH)
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, c| s.switch_project_type(c),
    );
    const COMPRESS: &[Param] = &[
        Param::optional("PROJECTNAME", "The project, as edit finds it", ""),
        Param::optional(
            "CONFIGSCHEME",
            "The compression scheme; the one used last without",
            "",
        ),
    ];
    r.register(
        ActionDef::new(
            "compress",
            "Compress",
            "Compress the project through a scheme",
        )
        .params(COMPRESS)
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, c| s.compress_action(c),
    );
    const MASTER_DATA: &[Param] = &[
        Param::required("TYPE", "UPDATEPROJECT").one_of(&["UPDATEPROJECT"]),
        Param::optional("PROJECTNAME", "The project, as edit finds it", ""),
    ];
    r.register(
        ActionDef::new(
            "masterdata",
            "Master data",
            "Update the project's master data from the master data folders",
        )
        .params(MASTER_DATA)
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, c| {
            if c.get("TYPE").map(str::to_ascii_uppercase).as_deref() != Some("UPDATEPROJECT") {
                return Err(invalid("TYPE is UPDATEPROJECT"));
            }
            s.require_project()?;
            s.update_project().map(drop).map_err(failed)
        },
    );
    const BACKUP: &[Param] = &[
        Param::required("TYPE", "PROJECT or MASTERDATA").one_of(&["PROJECT", "MASTERDATA"]),
        Param::optional("PROJECTNAME", "The project, as edit finds it", ""),
        Param::optional("ARCHIVENAME", "The backup's file name, without a path", ""),
        Param::optional("DESTINATIONPATH", "The backup directory", ""),
        Param::optional("COMMENT", "The backup's description", ""),
        Param::optional(
            "AUTOCOPYREFDATA",
            "1 copies referenced files into the project first",
            "0",
        )
        .one_of(&["0", "1"]),
        Param::optional(
            "BACKUPMETHOD",
            "BACKUP, SOURCEOUT (filed off) or ARCHIVE",
            "BACKUP",
        )
        .one_of(&["BACKUP", "SOURCEOUT", "ARCHIVE"]),
    ];
    r.register(
        ActionDef::new("backup", "Back up", "Back up a project into an archive")
            .params(BACKUP)
            .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, c| s.backup_action(c),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::action::Channel;
    use seized_store::project_file::OpenMode;

    #[test]
    fn switch_project_type_flips_a_schematic_project_to_a_macro_project() {
        // T6.31 acceptance (AUTO-023): without PROJECTTYPE the type flips; with it, it is
        // set.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        assert!(!s.is_macro_project());
        s.run_action(
            Some(Channel::CommandLine),
            "SwitchProjectType",
            &mut ActionContext::new(),
        )
        .unwrap();
        assert!(s.is_macro_project());
        let mut c = ActionContext::from([("PROJECTTYPE", "1")]);
        s.run_action(Some(Channel::CommandLine), "SwitchProjectType", &mut c)
            .unwrap();
        assert!(!s.is_macro_project());
        let mut c = ActionContext::from([("PROJECTTYPE", "3")]);
        assert!(
            s.run_action(Some(Channel::CommandLine), "SwitchProjectType", &mut c)
                .is_err()
        );
    }

    #[test]
    fn load_directory_scans_the_projects_directory_with_subdirectories() {
        // AUTO-024 acceptance: LOADDIRECTORY without parameters scans the standard
        // directory, subdirectories included; REORGANIZE runs on the project.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_management_db(&tmp.path().join("Projects.db"))
            .unwrap();
        let deep = s.projects_dir.join("plant").join("line");
        std::fs::create_dir_all(&deep).unwrap();
        s.create_project(&deep, "Deep").unwrap();
        let mut c = ActionContext::from([("TYPE", "LOADDIRECTORY")]);
        s.run_action(Some(Channel::CommandLine), "projectmanagement", &mut c)
            .unwrap();
        assert_eq!(c.get(seized_core::action::RESULT), Some("1"));
        let mut c = ActionContext::from([("TYPE", "REORGANIZE")]);
        s.run_action(Some(Channel::CommandLine), "projectmanagement", &mut c)
            .unwrap();
        assert!(s.project.is_some(), "reopened");
    }

    #[test]
    fn project_management_makes_snapshots_and_exchanges_arrangements() {
        // AUTO-024: the types beside LOADDIRECTORY and REORGANIZE.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_management_db(&tmp.path().join("Projects.db"))
            .unwrap();
        let line = s.projects_dir.join("line");
        std::fs::create_dir_all(&line).unwrap();
        s.create_project(&line, "Deep").unwrap();
        let top = s.projects_dir.clone();
        s.create_project(&top, "Top").unwrap();
        let run = |s: &mut AppState, pairs: &[(&str, &str)]| {
            let mut c: ActionContext = pairs
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect();
            s.run_action(Some(Channel::CommandLine), "projectmanagement", &mut c)
                .map(|()| c.get(seized_core::action::RESULT).unwrap_or("").to_string())
        };
        let n = run(
            &mut s,
            &[("TYPE", "LOADDIRECTORY"), ("SCANSUBDIRECTORIES", "0")],
        );
        assert_eq!(n.unwrap(), "1", "only the project in the directory itself");
        // The snapshot: a write-protected copy beside the project, which stays open.
        let target = tmp.path().join("Top_before.ssch");
        let made = run(
            &mut s,
            &[
                ("TYPE", "CREATESNAPSHOTCOPY"),
                ("FILENAME", target.to_str().unwrap()),
            ],
        );
        assert_eq!(made.unwrap(), target.display().to_string());
        assert_eq!(
            seized_store::project_file::read_project_file(&target)
                .unwrap()
                .state,
            seized_store::project_file::ProjectState::Completed
        );
        // A project without arrangements has nothing to export; a file is needed.
        let file = tmp.path().join("arrangements.xml");
        let export = |s: &mut AppState, ty: &str| {
            run(s, &[("TYPE", ty), ("FILENAME", file.to_str().unwrap())])
        };
        assert!(export(&mut s, "EXPORTPROPERTYPLACEMENTSSCHEMAS").is_err());
        assert!(run(&mut s, &[("TYPE", "IMPORTPROPERTYPLACEMENTSSCHEMAS")]).is_err());
        assert_eq!(
            run(&mut s, &[("TYPE", "CORRECTPROJECTITEMS")]).unwrap(),
            "0"
        );
        assert!(run(&mut s, &[("TYPE", "PUBLISHSMARTPRODUCTION")]).is_err());
        // The project list read back.
        let list = tmp.path().join("projects.xml");
        let xml = s.management_db().unwrap().project_list_xml().unwrap();
        std::fs::write(&list, xml).unwrap();
        let n = run(
            &mut s,
            &[
                ("TYPE", "READPROJECTINFO"),
                ("FILENAME", list.to_str().unwrap()),
            ],
        );
        assert_eq!(n.unwrap(), "1");
    }

    #[test]
    fn master_data_and_projects_go_out_and_come_back_by_action() {
        // AUTO-019 acceptance: plot frames matching FILENAME *.ext go into one archive;
        // AUTO-020 acceptance: restoring it writes the files to DESTINATIONPATH; a project
        // backup restores as the project named.
        use seized_store::master_data_backup::Kind;
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let ext = seized_core::plot_frame::EXTENSION;
        let frames = s.master_data_root(Kind::PlotFrames);
        std::fs::create_dir_all(&frames).unwrap();
        for name in ["A3", "A4"] {
            std::fs::write(frames.join(format!("{name}.{ext}")), name).unwrap();
        }
        std::fs::write(frames.join("notes.txt"), "not a frame").unwrap();
        let out = tmp.path().join("md");
        let pattern = format!("*.{ext}");
        let mut c = ActionContext::from([
            ("TYPE", "MASTERDATA"),
            ("MDTYPE", "PLOTFRAMES"),
            ("FILENAME", pattern.as_str()),
            ("ARCHIVENAME", "frames"),
            ("DESTINATIONPATH", out.to_str().unwrap()),
        ]);
        s.run_action(Some(Channel::CommandLine), "backup", &mut c)
            .unwrap();
        let archive = out.join(format!("frames.{}", Kind::PlotFrames.backup_extension()));
        assert!(archive.is_file());
        let back = tmp.path().join("restored");
        std::fs::create_dir_all(&back).unwrap();
        let mut c = ActionContext::from([
            ("TYPE", "MASTERDATA"),
            ("ARCHIVENAME", archive.to_str().unwrap()),
            ("DESTINATIONPATH", back.to_str().unwrap()),
        ]);
        s.run_action(Some(Channel::CommandLine), "restore", &mut c)
            .unwrap();
        let mut names: Vec<String> = std::fs::read_dir(&back)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        assert_eq!(names, [format!("A3.{ext}"), format!("A4.{ext}")]);

        s.create_project(tmp.path(), "P").unwrap();
        let backups = tmp.path().join("backups");
        let mut c = ActionContext::from([
            ("TYPE", "PROJECT"),
            ("ARCHIVENAME", "p"),
            ("DESTINATIONPATH", backups.to_str().unwrap()),
        ]);
        s.run_action(Some(Channel::CommandLine), "backup", &mut c)
            .unwrap();
        let backup = std::fs::read_dir(&backups)
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path();
        let target = tmp.path().join("copies").join("Q.ssch");
        std::fs::create_dir_all(target.parent().unwrap()).unwrap();
        let mut c = ActionContext::from([
            ("TYPE", "PROJECT"),
            ("ARCHIVENAME", backup.to_str().unwrap()),
            ("PROJECTNAME", target.to_str().unwrap()),
        ]);
        s.run_action(Some(Channel::CommandLine), "restore", &mut c)
            .unwrap();
        assert!(target.is_file());
    }

    #[test]
    fn an_archive_into_a_path_variable_leaves_only_the_project_file() {
        // AUTO-007 acceptance: method Archive; the archive lands in the backup directory,
        // typed with a path variable, and only the project file stays at the source.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let project = s.project.as_ref().unwrap().path.clone();
        let mut c = ActionContext::from([
            ("TYPE", "PROJECT"),
            ("BACKUPMETHOD", "ARCHIVE"),
            ("DESTINATIONPATH", "$(CONFIG)/archives"),
        ]);
        s.run_action(Some(Channel::CommandLine), "backup", &mut c)
            .unwrap();
        let archives = s.config.root.join("archives");
        assert_eq!(std::fs::read_dir(&archives).unwrap().count(), 1);
        assert!(project.is_file());
        assert!(!seized_store::project_file::data_dir_of(&project).exists());
    }

    #[test]
    fn synchronize_runs_representations_and_parts() {
        // AUTO-023: representation types synchronised; parts copied by STOREMODE.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        s.create_parts_database(&tmp.path().join("Parts")).unwrap();
        let db = s.parts.as_mut().unwrap();
        let (_, c) = seized_core::parts::new_part(&db.session.doc, db.root, "A", "").unwrap();
        db.session.commit("a", vec![c]).unwrap();
        let in_project = |s: &mut AppState| {
            s.parts_sync_rows()
                .unwrap()
                .iter()
                .any(|r| r.number == "A" && r.project.is_some())
        };
        let run = |s: &mut AppState, c: &[(&str, &str)]| {
            let mut c = c
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect::<ActionContext>();
            s.run_action(Some(Channel::CommandLine), "synchronize", &mut c)
        };
        // STOREMODE 1 overwrites only parts the project has: A is not copied.
        run(
            &mut s,
            &[("TYPE", "SYSTEMPARTSTOPROJECT"), ("STOREMODE", "1")],
        )
        .unwrap();
        assert!(!in_project(&mut s));
        for ty in [
            "MULTILINE",
            "SINGLELINE",
            "OVERVIEW",
            "PARTSTOSYSTEM",
            "SYSTEMPARTSTOPROJECT",
        ] {
            run(&mut s, &[("TYPE", ty)]).unwrap_or_else(|e| panic!("{ty}: {e}"));
        }
        assert!(in_project(&mut s), "STOREMODE 0 adds A");
        assert!(
            run(
                &mut s,
                &[("TYPE", "SYSTEMPARTSTOPROJECT"), ("STOREMODE", "3")]
            )
            .is_err()
        );
    }

    #[test]
    fn an_old_project_is_imported_only_when_confirmed_and_backed_up() {
        // NEWS-022 AC: opening asks first; declining leaves it unopened and untouched;
        // confirming keeps the old database beside it, upgrades and opens it.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let dir = tmp.path().join("Old");
        std::fs::create_dir_all(&dir).unwrap();
        s.create_project(&dir, "Old").unwrap();
        s.create_page("1", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        let path = s.project.as_ref().unwrap().path.clone();
        s.close_project();
        let db = seized_store::project_file::db_path_of(&path).unwrap();
        // The schema before multi-user editing.
        seized_store::downgrade(&db, 1).unwrap();
        s.open_project(&path, OpenMode::Default).unwrap();
        assert!(s.project.is_none());
        let Some(crate::state::Dialog::ConfirmUpgrade { path: asked, mode }) = s.dialog.take()
        else {
            panic!("the import is asked for")
        };
        assert_eq!(asked, path);
        assert_eq!(seized_store::ProjectDb::schema_version_at(&db).unwrap(), 1);
        s.open_upgraded_project(&asked, mode).unwrap();
        assert_eq!(s.project.as_ref().unwrap().path, path);
        assert_eq!(
            seized_store::ProjectDb::schema_version_at(&db).unwrap(),
            seized_store::SCHEMA_VERSION
        );
        assert!(
            dir.join("Old.schema1.sschbak").is_file(),
            "the archive appears"
        );
        // NEWS-022: it restores like any back-up, though it still has the old schema.
        let archive = dir.join("Old.schema1.sschbak");
        assert_eq!(
            seized_store::ProjectDb::schema_version_at(&archive).unwrap(),
            1
        );
        let restored = seized_store::backup::restore(
            &archive,
            &tmp.path().join("restored"),
            "Old",
            false,
            s.env.as_ref(),
        )
        .unwrap();
        let ids = |doc: &seized_core::object::Document| {
            let mut v: Vec<_> = doc.iter().map(|o| o.id).collect();
            v.sort();
            v
        };
        assert_eq!(ids(&restored.session.doc), ids(&s.session().unwrap().doc));
    }

    #[test]
    fn an_upgrade_over_a_folder_changes_only_the_old_project_and_backs_it_up() {
        // T6.31 acceptance (AUTO-025): an older project gets a backup archive and the
        // current schema; a current one is left alone.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let folder = tmp.path().join("projects");
        for name in ["Old", "New"] {
            let dir = folder.join(name);
            std::fs::create_dir_all(&dir).unwrap();
            s.create_project(&dir, name).unwrap();
            s.close_project();
        }
        // "Old": of the schema before this one.
        let old = folder
            .join("Old")
            .join(format!("Old.{}", seized_store::project_file::PROJECT_EXT));
        let db = seized_store::project_file::db_path_of(&old).unwrap();
        seized_store::downgrade(&db, 1).unwrap();
        let listing = |dir: &std::path::Path| -> Vec<String> {
            std::fs::read_dir(dir)
                .unwrap()
                .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
                .collect()
        };
        let new_before = listing(&folder.join("New"));
        // A completed project is left alone unless asked for.
        use seized_store::project_file::{ProjectState, set_state};
        set_state(&old, ProjectState::Completed).unwrap();
        let mut c = ActionContext::from([("Folder", folder.to_str().unwrap())]);
        s.run_action(Some(Channel::CommandLine), "UpgradeProjects", &mut c)
            .unwrap();
        assert_eq!(c.get(seized_core::action::RESULT), Some("0"));
        let mut c = ActionContext::from([
            ("Folder", folder.to_str().unwrap()),
            ("UpgradeWriteProtectedProjects", "1"),
        ]);
        s.run_action(Some(Channel::CommandLine), "UpgradeProjects", &mut c)
            .unwrap();
        assert_eq!(c.get(seized_core::action::RESULT), Some("1"));
        assert_eq!(
            seized_store::ProjectDb::schema_version_at(&db).unwrap(),
            seized_store::SCHEMA_VERSION
        );
        assert!(
            listing(&folder.join("Old")).contains(&"Old.schema1.sschbak".to_string()),
            "backed up beside the project"
        );
        assert_eq!(
            listing(&folder.join("New")),
            new_before,
            "the current one untouched"
        );
    }

    #[test]
    fn a_project_is_compressed_and_backed_up_by_action() {
        // AUTO-019, AUTO-023: compress through the Default scheme; a backup archive
        // written where DESTINATIONPATH says, under ARCHIVENAME.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        s.run_action(
            Some(Channel::CommandLine),
            "compress",
            &mut ActionContext::new(),
        )
        .unwrap();
        let dest = tmp.path().join("backups");
        let mut c = ActionContext::from([
            ("TYPE", "PROJECT"),
            ("ARCHIVENAME", "nightly"),
            ("DESTINATIONPATH", dest.to_str().unwrap()),
            ("COMMENT", "by action"),
        ]);
        s.run_action(Some(Channel::CommandLine), "backup", &mut c)
            .unwrap();
        let files: Vec<String> = std::fs::read_dir(&dest)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert!(files.iter().any(|f| f.starts_with("nightly")), "{files:?}");
        let mut c = ActionContext::from([("TYPE", "PROJECT"), ("ARCHIVENAME", "a/b")]);
        assert!(
            s.run_action(Some(Channel::CommandLine), "backup", &mut c)
                .is_err()
        );
    }
}
