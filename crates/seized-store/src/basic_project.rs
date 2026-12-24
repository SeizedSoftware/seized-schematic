//! Basic projects: single files from which new projects are created and into which any
//! project can be saved (T1.7; spec PRJ-003, PRJ-006, PRJ-008).
//!
//! A basic project is a copy of the project database (same schema) plus a `basic_files`
//! table holding the files of the data folder (master data, stored documents). One file, no
//! archive format to maintain, and readable by the same code that opens projects.
//!
//! A project created from a basic project gets fresh object ids: two projects made from the
//! same template must not share ids, or objects of different projects could not be told apart
//! once several projects are open at once (T1.28). Ids are assigned in the template's object
//! order, so creation order (and every order that falls back to it) is kept.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use seized_core::command::Change;
use seized_core::object::{Object, ObjectId};
use seized_core::props::class;
use seized_core::settings::PathVars;
use seized_core::value::Value;

use crate::project_file::{
    DB_FILE, Environment, OpenProject, ProjectError, Result, create_with, data_dir_of,
};
use crate::{ProjectDb, documents, images};

/// File extension of basic projects.
pub const BASIC_EXT: &str = "sschb";

/// Data-folder subfolders whose files a basic project carries.
const CARRIED_FOLDERS: [&str; 4] = [
    "masterdata",
    documents::DOCUMENTS_DIR,
    images::IMAGES_DIR,
    crate::models::MODELS_DIR,
];

/// Prefix of package entries that are not project files (a backup's description, for
/// one). No data-folder file starts with it: the carried folders do not.
pub(crate) const PRIVATE_DIR: &str = ".package/";

/// Options of the Create-project dialog (PRJ-006).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CreateOptions {
    /// "Specify creator": this name; otherwise the template's creator is kept.
    pub creator: Option<String>,
    /// "Specify creation date": this date; otherwise the template's is kept.
    pub created_at: Option<i64>,
}

/// Saves a project as a basic project at `target` (PRJ-008): its database (objects,
/// properties, project settings) and the files of its data folder, with the files its pages,
/// hyperlinks and images refer to by path embedded (ADR-0013).
/// `vars` resolve references written with path variables.
pub fn save(project: &OpenProject, target: &Path, vars: &PathVars) -> Result<()> {
    package(&project.path, target, Some(vars)).map(drop)
}

/// Writes the single-file package that basic projects and backups share: a consistent copy
/// of the project database plus the carried data-folder files, and with `embed` (the path
/// variables references are resolved with) the files its objects refer to by path. Returns the package, open for
/// writing, so a caller can add entries of its own.
pub(crate) fn package(
    project_path: &Path,
    target: &Path,
    embed: Option<&PathVars>,
) -> Result<ProjectDb> {
    if target.exists() {
        return Err(ProjectError::Exists(target.to_path_buf()));
    }
    let data = data_dir_of(project_path);
    // A separate read connection: an open session keeps its own.
    ProjectDb::open_package(&data.join(DB_FILE), true)?.copy_to(target)?;
    let mut package = ProjectDb::open_package(target, false)?;
    let mut carried = Vec::new();
    for folder in CARRIED_FOLDERS {
        let root = data.join(folder);
        for file in files_below(&root)? {
            let entry = relative(&data, &file);
            package.add_basic_file(&entry, &fs::read(&file)?)?;
            carried.push(entry);
        }
    }
    if let Some(vars) = embed {
        crate::referenced::embed(&mut package, &carried, vars)?;
    }
    Ok(package)
}

/// Every file below `dir` (none if it does not exist).
fn files_below(dir: &Path) -> std::io::Result<Vec<PathBuf>> {
    let mut out = Vec::new();
    if !dir.is_dir() {
        return Ok(out);
    }
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for entry in fs::read_dir(&d)? {
            let path = entry?.path();
            if path.is_dir() {
                stack.push(path);
            } else {
                out.push(path);
            }
        }
    }
    out.sort();
    Ok(out)
}

/// Creates project `name` in `dir` from the basic project at `basic` (PRJ-003, PRJ-006):
/// every object, the project settings and the carried files are copied. The project
/// property "template" records the basic project's file name. A backup (PRJ-047) serves as
/// well: it is the same kind of package.
pub fn create_project(
    dir: &Path,
    name: &str,
    basic: &Path,
    options: &CreateOptions,
    env: &dyn Environment,
) -> Result<OpenProject> {
    let mut source = read_package(basic)?;
    source.template = basic.file_name().map(|n| n.to_string_lossy().into_owned());
    create_from(dir, name, &source, options, CopyScope::Entire, env)
}

/// Reads a package written by [`package`]. Entries below [`PRIVATE_DIR`] belong to the
/// package, not to the project, and are left out.
pub(crate) fn read_package(path: &Path) -> Result<Source> {
    let db = ProjectDb::open_package(path, true).map_err(|e| match e {
        crate::StoreError::Sql(_) if !path.exists() => ProjectError::NotFound(path.into()),
        e => ProjectError::Store(e),
    })?;
    let mut files = db.basic_files()?;
    files.retain(|(rel, _)| !rel.starts_with(PRIVATE_DIR));
    Ok(Source {
        doc: db.load()?,
        settings: db.settings_rows()?,
        files,
        template: None,
        keep_ids: false,
    })
}

/// The project settings and schemes a basic project (or backup) offers without being
/// installed (TRN-033: a change of standard takes structures and numbering formats from it).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct BasicSettings {
    pub settings: seized_core::settings::LayerValues,
    /// The store text of each scheme group.
    schemes: HashMap<String, String>,
}

impl BasicSettings {
    pub fn read(path: &Path) -> Result<BasicSettings> {
        let mut out = BasicSettings::default();
        for (key, text) in read_package(path)?.settings {
            if key == crate::project_data::SETTINGS_ROW {
                out.settings = crate::settings_store::layer_from_toml(&text).map_err(|e| {
                    ProjectError::BadProjectFile(format!("{}: {e}", path.display()))
                })?;
            } else if let Some(group) = key.strip_prefix(crate::project_data::SCHEMES_PREFIX) {
                out.schemes.insert(group.to_string(), text);
            }
        }
        Ok(out)
    }

    /// The project's schemes of `group`.
    pub fn schemes(
        &self,
        group: &str,
    ) -> std::result::Result<Vec<seized_core::scheme::Scheme>, String> {
        use seized_core::scheme::{SchemeOrigin, SchemeSet};
        self.schemes.get(group).map_or(Ok(Vec::new()), |t| {
            SchemeSet::parse_store_toml(t, SchemeOrigin::Project).map_err(|e| e.to_string())
        })
    }
}

/// How much of a project a copy takes (PRJ-019).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CopyScope {
    /// Everything, reports included.
    #[default]
    Entire,
    /// Everything but report pages.
    WithoutReports,
    /// No pages at all; settings, layers and the other project data stay.
    HeaderOnly,
    /// Pages of the interactive types and external documents, no reports. (Unplaced
    /// functions, which this scope also drops, come with devices in Phase 3.)
    InteractivePagesOnly,
}

impl CopyScope {
    pub const ALL: [CopyScope; 4] = [
        CopyScope::Entire,
        CopyScope::WithoutReports,
        CopyScope::HeaderOnly,
        CopyScope::InteractivePagesOnly,
    ];

    /// English name for people (translated by the caller).
    pub fn label(self) -> &'static str {
        match self {
            CopyScope::Entire => "Entirely, including reports",
            CopyScope::WithoutReports => "Entirely, without reports",
            CopyScope::HeaderOnly => "Only header data",
            CopyScope::InteractivePagesOnly => "Only interactive pages",
        }
    }

    fn keeps_page(self, page_type: seized_core::PageType) -> bool {
        use seized_core::PageType;
        match self {
            CopyScope::Entire => true,
            CopyScope::WithoutReports | CopyScope::InteractivePagesOnly => {
                page_type != PageType::Report
            }
            CopyScope::HeaderOnly => false,
        }
    }
}

/// Copies the project at `source` to `<dir>/<name>.ssch` (PRJ-019) with the given scope:
/// fresh object ids, the project settings and the files of its data folder. Works while
/// the source is open (it is only read).
pub fn copy_project(
    source: &Path,
    dir: &Path,
    name: &str,
    scope: CopyScope,
    options: &CreateOptions,
    env: &dyn Environment,
) -> Result<OpenProject> {
    let mut from = source_of(source, false)?;
    // PRE-006: segment properties not to be copied stay behind.
    let left = seized_core::segments::uncopied(&from.doc);
    seized_core::command::apply_raw(&mut from.doc, left);
    create_from(dir, name, &from, options, scope, env)
}

/// Copies the project at `source` as a reference project `<dir>/<name>.ssch` (PDAT-041,
/// ADR-0090): the whole project with its object ids kept, so property comparison matches
/// its objects to the original's. The caller marks it and completes its file state.
pub fn copy_reference(
    source: &Path,
    dir: &Path,
    name: &str,
    options: &CreateOptions,
    env: &dyn Environment,
) -> Result<OpenProject> {
    create_from(
        dir,
        name,
        &source_of(source, true)?,
        options,
        CopyScope::Entire,
        env,
    )
}

/// The project at `source` as the source of a copy: its objects, settings and the files of
/// its data folder; `keep_ids` keeps its object ids.
pub(crate) fn source_of(source: &Path, keep_ids: bool) -> Result<Source> {
    let data = data_dir_of(source);
    let db = ProjectDb::open(&data.join(DB_FILE), true)?;
    let mut files = Vec::new();
    for folder in CARRIED_FOLDERS {
        for file in files_below(&data.join(folder))? {
            let rel = relative(&data, &file);
            files.push((rel, fs::read(&file)?));
        }
    }
    Ok(Source {
        doc: db.load()?,
        settings: db.settings_rows()?,
        files,
        template: None,
        keep_ids,
    })
}

/// What a new project is made from: a basic project, a backup or another project.
pub(crate) struct Source {
    pub(crate) doc: seized_core::object::Document,
    pub(crate) settings: Vec<(String, String)>,
    pub(crate) files: Vec<(String, Vec<u8>)>,
    /// The basic project's file name, recorded in the new project.
    pub(crate) template: Option<String>,
    /// Keep the source's object ids (a restored backup is the same project again) instead
    /// of assigning fresh ones.
    pub(crate) keep_ids: bool,
}

/// `file` relative to `base`, with `/` separators.
fn relative(base: &Path, file: &Path) -> String {
    file.strip_prefix(base)
        .expect("below the base folder")
        .components()
        .map(|c| c.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}

pub(crate) fn create_from(
    dir: &Path,
    name: &str,
    source: &Source,
    options: &CreateOptions,
    scope: CopyScope,
    env: &dyn Environment,
) -> Result<OpenProject> {
    let doc = &source.doc;
    // Pages the scope leaves out, and everything placed on them.
    let mut dropped: std::collections::HashSet<ObjectId> = doc
        .of_class(class::PAGE)
        .filter(|p| !scope.keeps_page(seized_core::page::PageRef(p).page_type()))
        .map(|p| p.id)
        .collect();
    let mut grew = !dropped.is_empty();
    while grew {
        grew = false;
        for o in doc.iter() {
            if o.parent.is_some_and(|p| dropped.contains(&p)) && dropped.insert(o.id) {
                grew = true;
            }
        }
    }
    let project = create_with(dir, name, env, |data| {
        for (rel, bytes) in &source.files {
            let path = safe_join(data, rel)?;
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::write(path, bytes)?;
        }
        // Fresh ids in creation order (or the same ids again); parents follow their
        // objects.
        let ids: HashMap<ObjectId, ObjectId> = doc
            .iter()
            .filter(|o| !dropped.contains(&o.id))
            .map(|o| {
                (
                    o.id,
                    if source.keep_ids {
                        o.id
                    } else {
                        ObjectId::new()
                    },
                )
            })
            .collect();
        // What names another object by its id (a connection's ends, a function's segment)
        // names its copy.
        let by_text: HashMap<String, ObjectId> = ids
            .iter()
            .filter(|(old, new)| old != new)
            .map(|(old, new)| (old.to_string(), *new))
            .collect();
        let mut root = None;
        let mut changes = Vec::new();
        for o in doc.iter().filter(|o| !dropped.contains(&o.id)) {
            let id = ids[&o.id];
            if o.class == class::PROJECT && root.is_none() {
                root = Some(id);
            }
            let mut copy = Object {
                id,
                class: o.class.clone(),
                parent: o.parent.and_then(|p| ids.get(&p).copied()),
                props: o.props.clone(),
            };
            if !by_text.is_empty() {
                seized_core::object::remap_ids(&mut copy, &by_text);
            }
            changes.push(Change::Insert(copy));
        }
        let root = root.ok_or_else(|| {
            ProjectError::BadProjectFile(format!("{name}: the source contains no project"))
        })?;
        changes.push(Change::set(root, "project_name", Value::Text(name.into())));
        if let Some(template) = &source.template {
            changes.push(Change::set(
                root,
                "project_template",
                Value::Text(template.clone()),
            ));
        }
        if let Some(creator) = &options.creator {
            changes.push(Change::set(root, "creator", Value::Text(creator.clone())));
        }
        if let Some(at) = options.created_at {
            changes.push(Change::set(root, "creation_date", Value::DateTime(at)));
        }
        Ok((root, changes))
    })?;
    let mut db = ProjectDb::open(&data_dir_of(&project.path).join(DB_FILE), false)?;
    for (key, value) in &source.settings {
        db.set_setting(key, Some(value))?;
    }
    Ok(project)
}

/// Change of standard (TRN-031, ADR-0115, ADR-0263): a converted copy of the project at
/// `source` as `<dir>/<name>.ssch`, and what the conversion left as it was. The source is only
/// read, so it stays as it is. `basic` (a basic project package) supplies the project
/// properties when the options do not keep the source's.
pub fn change_standard(
    source: &Path,
    dir: &Path,
    name: &str,
    basic: Option<&Path>,
    options: &seized_core::standard_change::Options,
    env: &dyn Environment,
) -> Result<(OpenProject, seized_core::standard_change::Outcome)> {
    use crate::project_data::SETTINGS_ROW;
    use crate::settings_store::{layer_from_toml, layer_to_toml};
    use seized_core::settings::{Layer, Settings, SettingsRegistry};
    use seized_core::standard_change as sc;
    let bad = |e: String| ProjectError::BadProjectFile(format!("{}: {e}", source.display()));
    let mut src = source_of(source, false)?;
    let basic = basic.map(read_package).transpose()?;
    let row = src.settings.iter().position(|(k, _)| k == SETTINGS_ROW);
    let values = row
        .map(|k| layer_from_toml(&src.settings[k].1))
        .transpose()
        .map_err(bad)?
        .unwrap_or_default();
    let mut converted = values.clone();
    sc::convert_settings(&mut converted, options);
    let settings = |values| {
        let mut s = Settings::new(SettingsRegistry::standard());
        s.load_layer(Layer::Project, values);
        s
    };
    let new = settings(converted.clone());
    // The structure first: a target whose pages would share names is refused before
    // anything is written.
    sc::restructure(&mut src.doc, &settings(values), &new).map_err(ProjectError::Refused)?;
    let outcome = sc::convert(&mut src.doc, basic.as_ref().map(|b| &b.doc), options)
        .map_err(ProjectError::Refused)?;
    let text = layer_to_toml(&converted);
    match row {
        Some(k) => src.settings[k].1 = text,
        None => src.settings.push((SETTINGS_ROW.to_string(), text)),
    }
    let target = create_from(
        dir,
        name,
        &src,
        &CreateOptions::default(),
        CopyScope::Entire,
        env,
    )?;
    Ok((target, outcome))
}

/// `rel` below `base`, refusing absolute paths and `..` (a basic project is a file from
/// anywhere; it must not write outside the new project's data folder).
fn safe_join(base: &Path, rel: &str) -> Result<PathBuf> {
    let mut out = base.to_path_buf();
    for part in rel.split('/') {
        if part.is_empty() || part == "." || part == ".." || part.contains(['\\', ':']) {
            return Err(ProjectError::BadProjectFile(format!(
                "unsafe file path in basic project: {rel}"
            )));
        }
        out.push(part);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project_file::{FixedEnv, OpenMode, open};
    use seized_core::PageType;
    use seized_core::page::{self, NewPage};

    fn env(user: &str) -> FixedEnv {
        FixedEnv {
            user: user.into(),
            host: "h".into(),
        }
    }

    fn page_names(p: &OpenProject) -> Vec<String> {
        page::pages(&p.session.doc, &seized_core::page::PageStructure::default())
            .iter()
            .map(|p| p.full_name(&seized_core::page::PageStructure::default()))
            .collect()
    }

    /// A project with two pages, a project setting, a master-data file and a document.
    fn source(dir: &Path) -> OpenProject {
        let mut p = crate::project_file::create(dir, "Source", &env("anna")).unwrap();
        for (n, fd) in [("1", "A1"), ("2", "A2")] {
            let spec = NewPage {
                name: n.into(),
                page_type: PageType::SchematicMultiLine,
                description: None,
                structure: vec![(
                    seized_core::identifier::Block::FunctionDesignation,
                    fd.into(),
                )],
                grid_mm: None,
                plot_frame: None,
                document: None,
                creator: "anna".into(),
                now: 0,
            };
            let (_, ch) = page::create_page(
                &p.session.doc,
                p.root,
                &spec,
                &seized_core::page::PageStructure::default(),
            )
            .unwrap();
            p.session.commit("page", ch).unwrap();
        }
        let data = data_dir_of(&p.path);
        let mut db = ProjectDb::open(&data.join(DB_FILE), false).unwrap();
        db.set_setting("project.page.subpage_mode", Some("\"number\""))
            .unwrap();
        fs::write(data.join("masterdata/frame.txt"), b"plot frame").unwrap();
        fs::create_dir_all(data.join("documents/manuals")).unwrap();
        fs::write(data.join("documents/manuals/motor.pdf"), b"%PDF").unwrap();
        p
    }

    #[test]
    fn a_change_of_standard_leaves_the_source_byte_identical() {
        // TRN-031 acceptance; TRN-034: the replaced frame on every page of the target.
        use seized_core::standard_change::{MasterKind, MasterRow, Options, Rotation};
        let tmp = tempfile::tempdir().unwrap();
        let mut src = source(tmp.path());
        let pages: Vec<ObjectId> = src
            .session
            .doc
            .of_class(class::PAGE)
            .map(|p| p.id)
            .collect();
        let ch = pages
            .iter()
            .map(|p| {
                Change::set(
                    *p,
                    seized_core::plot_frame::FRAME_KEY,
                    Value::Text("IEC_A3".into()),
                )
            })
            .collect();
        src.session.commit("frames", ch).unwrap();
        // Told apart by their function designation alone.
        let ch = pages
            .iter()
            .map(|p| Change::set(*p, "page_name", Value::Text("1".into())))
            .collect();
        src.session.commit("names", ch).unwrap();
        let path = src.path.clone();
        drop(src);
        let snapshot = |root: &Path| -> Vec<(PathBuf, Vec<u8>)> {
            let mut v: Vec<(PathBuf, Vec<u8>)> = files_below(root)
                .unwrap()
                .into_iter()
                .filter(|f| !f.to_string_lossy().contains("users"))
                // SQLite's shared-memory index and an empty write-ahead log, which a
                // read-only connection leaves beside the database: not project content.
                .filter(|f| {
                    let n = f.to_string_lossy();
                    !n.ends_with("-shm") && !n.ends_with("-wal")
                })
                .map(|f| {
                    let bytes = fs::read(&f).unwrap();
                    (f, bytes)
                })
                .collect();
            v.push((path.clone(), fs::read(&path).unwrap()));
            v
        };
        let before = snapshot(&data_dir_of(&path));
        let out = tmp.path().join("out");
        fs::create_dir_all(&out).unwrap();
        let (target, _) = change_standard(
            &path,
            &out,
            "Target",
            None,
            &Options {
                source_properties: true,
                rotation: Rotation::Ccw90,
                replacements: vec![MasterRow {
                    new_name: "NFPA_B".into(),
                    ..MasterRow::new(MasterKind::PlotFrame, "IEC_A3")
                }],
                ..Default::default()
            },
            &env("anna"),
        )
        .unwrap();
        assert!(target.path.is_file());
        let after = snapshot(&data_dir_of(&path));
        assert_eq!(after, before, "the source is byte-identical");
        let frames: Vec<String> = target
            .session
            .doc
            .of_class(class::PAGE)
            .map(|p| p.text(seized_core::plot_frame::FRAME_KEY).to_string())
            .collect();
        assert_eq!(frames.len(), 2);
        assert!(frames.iter().all(|f| f == "NFPA_B"));
        drop(target);
        // TRN-037 acceptance: another page structure scheme changes the target's page
        // identifiers: with the function designation only, the page names lose the location.
        let key = "project.structure.page_blocks";
        let scheme = "function_designation:identifying";
        let run = |name: &str, scheme: &str| {
            change_standard(
                &path,
                &out,
                name,
                None,
                &Options {
                    source_properties: true,
                    settings: [(key.to_string(), Value::Text(scheme.into()))].into(),
                    ..Default::default()
                },
                &env("anna"),
            )
        };
        let (target, _) = run("Target2", scheme).unwrap();
        let db = ProjectDb::open(&data_dir_of(&target.path).join(DB_FILE), true).unwrap();
        let stored = crate::settings_store::read_project_layer(&db);
        assert_eq!(stored[key], Value::Text(scheme.into()));
        // One that gives pages the same name is refused before anything is written.
        let e = run("Target3", "location_designation:identifying")
            .map(|_| ())
            .unwrap_err();
        assert!(matches!(e, ProjectError::Refused(_)), "{e}");
        assert!(!out.join("Target3.ssch").exists());
        assert_eq!(snapshot(&data_dir_of(&path)), before);
    }

    #[test]
    fn a_project_saved_as_basic_project_is_reproduced_by_new_projects() {
        // PRJ-003 / PRJ-008 acceptance: pages, settings and carried files match.
        let tmp = tempfile::tempdir().unwrap();
        let src = source(tmp.path());
        let basic = tmp.path().join(format!("Plant.{BASIC_EXT}"));
        save(&src, &basic, &PathVars::new()).unwrap();
        assert!(basic.is_file());
        assert!(matches!(
            save(&src, &basic, &PathVars::new()),
            Err(ProjectError::Exists(_))
        ));

        let new = create_project(
            tmp.path(),
            "A",
            &basic,
            &CreateOptions::default(),
            &env("bert"),
        )
        .unwrap();
        assert_eq!(page_names(&new), page_names(&src));
        let data = data_dir_of(&new.path);
        assert_eq!(
            fs::read(data.join("masterdata/frame.txt")).unwrap(),
            b"plot frame"
        );
        assert_eq!(
            fs::read(data.join("documents/manuals/motor.pdf")).unwrap(),
            b"%PDF"
        );
        let db = ProjectDb::open(&data.join(DB_FILE), true).unwrap();
        assert_eq!(
            db.setting("project.page.subpage_mode").unwrap().as_deref(),
            Some("\"number\"")
        );
        let root = new.session.doc.get(new.root).unwrap();
        assert_eq!(root.text("project_name"), "A");
        assert_eq!(root.text("project_template"), format!("Plant.{BASIC_EXT}"));
        assert_eq!(
            root.text("creator"),
            "anna",
            "creator kept from the template"
        );
        assert!(
            src.session
                .doc
                .iter()
                .all(|o| new.session.doc.get(o.id).is_none()),
            "fresh object ids"
        );
        // The new project is a normal project: closed and reopened, everything is there.
        let path = new.path.clone();
        drop(new);
        let again = open(&path, OpenMode::Default, &env("bert")).unwrap();
        assert_eq!(page_names(&again), page_names(&src));
    }

    #[test]
    fn referenced_files_are_embedded() {
        // PRJ-003 acceptance: a basic project from a project with a linked local PDF; the
        // new project contains the PDF and its page refers to the copy. Hyperlinked files and
        // images are embedded too, each file once; web addresses stay as they are.
        let tmp = tempfile::tempdir().unwrap();
        let mut p = crate::project_file::create(tmp.path(), "Linked", &env("anna")).unwrap();
        let pdf = tmp.path().join("manual.pdf");
        fs::write(&pdf, b"%PDF-1.7").unwrap();
        let spec = NewPage {
            name: "1".into(),
            page_type: PageType::External,
            description: None,
            structure: Vec::new(),
            grid_mm: None,
            plot_frame: None,
            document: Some(seized_core::files::FileRef::referenced(
                pdf.to_string_lossy(),
            )),
            creator: "anna".into(),
            now: 0,
        };
        let st = seized_core::page::PageStructure::default();
        let (page_id, ch) = page::create_page(&p.session.doc, p.root, &spec, &st).unwrap();
        p.session.commit("page", ch).unwrap();
        // A graphics page with a hyperlink to the same PDF, one to a web page, and an image.
        let spec = NewPage {
            name: "2".into(),
            page_type: PageType::Graphics,
            document: None,
            ..spec
        };
        let (sheet, ch) = page::create_page(&p.session.doc, p.root, &spec, &st).unwrap();
        p.session.commit("page", ch).unwrap();
        let photos = tmp.path().join("photos");
        fs::create_dir_all(&photos).unwrap();
        let png = photos.join("pump.png");
        fs::write(&png, b"png").unwrap();
        let link = |d: &str| {
            seized_core::text::new_text(
                sheet,
                seized_geom::pt(10.0, 10.0),
                [(
                    seized_core::text::HYPERLINK_KEY,
                    seized_core::value::Value::Text(d.into()),
                )],
            )
        };
        let (pdf_link, a) = link(&pdf.to_string_lossy());
        let (web_link, b) = link("https://example.com");
        let (image, c) = seized_core::image::new_image(
            sheet,
            seized_geom::Shape::rect(seized_geom::pt(0.0, 0.0), seized_geom::pt(5.0, 5.0)),
            &seized_core::files::FileRef::referenced(png.to_string_lossy()),
            (5.0, 5.0),
        );
        p.session.commit("elements", vec![a, b, c]).unwrap();
        let basic = tmp.path().join("t.sschb");
        save(&p, &basic, &PathVars::new()).unwrap();
        drop(p);
        fs::remove_file(&pdf).unwrap();
        fs::remove_file(&png).unwrap();
        let made = create_project(
            tmp.path(),
            "Made",
            &basic,
            &CreateOptions::default(),
            &env("ben"),
        )
        .unwrap();
        // Fresh ids: find the objects by what they are.
        let doc = &made.session.doc;
        let refs = crate::referenced::references(doc);
        let _ = (page_id, pdf_link, image);
        let page = doc
            .of_class(class::PAGE)
            .find(|p| !p.text(documents::REFERENCE_KEY).is_empty())
            .unwrap();
        let reference = page.text(documents::REFERENCE_KEY);
        assert_eq!(reference, "manual.pdf", "a stored document now");
        assert_eq!(
            fs::read(documents::resolve(&made.path, reference, &PathVars::new())).unwrap(),
            b"%PDF-1.7"
        );
        let mut kept: Vec<_> = refs
            .iter()
            .map(|r| (r.kind, r.file.reference.as_str(), r.file.storage.code()))
            .collect();
        kept.sort();
        use crate::referenced::Kind;
        use seized_core::files::Storage;
        use seized_core::format::Choice as _;
        assert_eq!(
            kept,
            [
                (Kind::Document, "manual.pdf", Storage::Automatic.code()),
                (Kind::Document, "manual.pdf", Storage::Automatic.code()),
                (Kind::Image, "photos/pump.png", Storage::Automatic.code()),
            ],
            "the PDF once for page and hyperlink; the image under images/photos"
        );
        assert!(
            refs.iter().all(|r| r.original(&PathVars::new()).is_some()),
            "originals kept"
        );
        assert_eq!(
            fs::read(crate::images::resolve(
                &made.path,
                "photos/pump.png",
                &PathVars::new()
            ))
            .unwrap(),
            b"png"
        );
        assert!(
            doc.iter()
                .any(|o| seized_core::text::hyperlink_of(o) == Some("https://example.com")),
            "web addresses are not files"
        );
        let _ = web_link;
    }

    #[test]
    fn a_copy_points_at_its_own_objects_and_leaves_what_is_not_copied() {
        // A copy has fresh ids: what named an object by its id names the copy's. PRE-006:
        // a segment property that is not to be copied goes back to its default.
        use seized_core::segments as sg;
        let tmp = tempfile::tempdir().unwrap();
        let mut p = source(tmp.path());
        let s = &mut p.session;
        let ch = sg::ensure_builtin(&s.doc, p.root);
        s.commit_system("defs", ch).unwrap();
        let name = sg::Basic::StructureSegment.builtin_name();
        let def = sg::definition(&s.doc, &name).unwrap();
        let mut d = sg::Definition::of(def);
        for (key, copy) in [("measurand", false), ("number", true)] {
            d.config.properties.push(sg::PropertyRow {
                copy,
                ..sg::PropertyRow::new(key)
            });
        }
        let ch = sg::set_definition(&s.doc, def.id, &d);
        s.commit("def", ch).unwrap();
        let mut ids = Vec::new();
        for n in ["A", "B"] {
            let (id, ch) = sg::new_segment(&s.doc, p.root, &name, n).unwrap();
            s.commit("seg", vec![ch]).unwrap();
            ids.push(id);
        }
        let (_, link) = sg::new_link(&s.doc, ids[0], ids[1]).unwrap();
        let text = |k: &str| Change::set(ids[1], k, Value::Text("x".into()));
        s.commit("data", vec![link, text("measurand"), text("number")])
            .unwrap();
        let copy = copy_project(
            &p.path.clone(),
            tmp.path(),
            "Copy",
            CopyScope::Entire,
            &CreateOptions::default(),
            &env("ben"),
        )
        .unwrap();
        let doc = &copy.session.doc;
        let link = doc.of_class(sg::LINK_CLASS).next().unwrap();
        let b = doc.get(sg::link_target(link).unwrap()).unwrap();
        assert_eq!(b.text(sg::DESIGNATION_KEY), "B");
        assert_ne!(b.id, ids[1]);
        assert_eq!((b.text("measurand"), b.text("number")), ("", "x"));
    }

    #[test]
    fn copies_take_the_chosen_scope() {
        // PRJ-019 acceptance: "only header data" keeps settings and drops every page;
        // "without reports" drops report pages with their content; the source may be open.
        let tmp = tempfile::tempdir().unwrap();
        let mut p = source(tmp.path());
        let spec = NewPage {
            name: "90".into(),
            page_type: PageType::Report,
            description: None,
            structure: Vec::new(),
            grid_mm: None,
            plot_frame: None,
            document: None,
            creator: "anna".into(),
            now: 0,
        };
        let st = seized_core::page::PageStructure::default();
        let (report, ch) = page::create_page(&p.session.doc, p.root, &spec, &st).unwrap();
        p.session.commit("report", ch).unwrap();
        let mut on_report = Object::new("text");
        on_report.parent = Some(report);
        p.session
            .commit_system("content", vec![Change::Insert(on_report)])
            .unwrap();
        let src_path = p.path.clone();
        let count = |pr: &OpenProject| pr.session.doc.of_class(class::PAGE).count();
        let opts = CreateOptions::default();
        let header = copy_project(
            &src_path,
            tmp.path(),
            "Header",
            CopyScope::HeaderOnly,
            &opts,
            &env("ben"),
        )
        .unwrap();
        assert_eq!(count(&header), 0, "no pages");
        let db = ProjectDb::open(&data_dir_of(&header.path).join(DB_FILE), true).unwrap();
        assert_eq!(
            db.settings_rows().unwrap(),
            ProjectDb::open(&data_dir_of(&src_path).join(DB_FILE), true)
                .unwrap()
                .settings_rows()
                .unwrap(),
            "settings (layers among them) are kept"
        );
        let no_reports = copy_project(
            &src_path,
            tmp.path(),
            "NoReports",
            CopyScope::WithoutReports,
            &opts,
            &env("ben"),
        )
        .unwrap();
        assert_eq!(count(&no_reports), 2);
        assert_eq!(
            no_reports.session.doc.of_class("text").count(),
            0,
            "the report's content went with it"
        );
        let all = copy_project(
            &src_path,
            tmp.path(),
            "All",
            CopyScope::Entire,
            &opts,
            &env("ben"),
        )
        .unwrap();
        assert_eq!(count(&all), 3);
        assert_eq!(
            fs::read(data_dir_of(&all.path).join("documents/manuals/motor.pdf")).unwrap(),
            b"%PDF",
            "data folder files copied"
        );
        assert_eq!(crate::project_file::project_name(&all), "All");
        drop(p);
    }

    #[test]
    fn creator_and_creation_date_can_be_specified() {
        // PRJ-006 acceptance: "specify creator" off keeps the template's; on sets it.
        let tmp = tempfile::tempdir().unwrap();
        let basic = tmp.path().join("T.sschb");
        save(&source(tmp.path()), &basic, &PathVars::new()).unwrap();
        let options = CreateOptions {
            creator: Some("Carla".into()),
            created_at: Some(86_400),
        };
        let p = create_project(tmp.path(), "B", &basic, &options, &env("x")).unwrap();
        let root = p.session.doc.get(p.root).unwrap();
        assert_eq!(root.text("creator"), "Carla");
        assert_eq!(root.get("creation_date"), Some(&Value::DateTime(86_400)));
    }

    #[test]
    fn missing_or_hostile_basic_projects_are_refused() {
        let tmp = tempfile::tempdir().unwrap();
        let missing = tmp.path().join("none.sschb");
        assert!(
            create_project(
                tmp.path(),
                "C",
                &missing,
                &CreateOptions::default(),
                &env("x")
            )
            .is_err()
        );
        assert!(!tmp.path().join("C.ssch").exists(), "nothing is created");
        for bad in ["../evil", "/etc/passwd", "documents/../../x", "a\\b", ""] {
            assert!(safe_join(tmp.path(), bad).is_err(), "{bad}");
        }
        assert!(safe_join(tmp.path(), "documents/a.pdf").is_ok());
    }
}
