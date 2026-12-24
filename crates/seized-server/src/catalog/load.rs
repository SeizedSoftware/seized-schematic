//! What the operator loads into the catalog (ADR-0151): parts packages with what belongs to
//! each part, the manufacturers' selectors, and where feedback goes.

use std::path::{Path, PathBuf};

use rusqlite::{Connection, params};
use seized_core::cloud::{DataType, Selector, SelectorWay};
use seized_core::command::Session;
use seized_core::object::Document;
use seized_core::parts::{self, Part};
use seized_core::parts_exchange::{self, Assignment, Behaviour, LengthUnit};
use seized_core::props::PropertyRegistry;
use seized_core::value::{DisplayFormat, Lang};
use serde::{Deserialize, Serialize};

use crate::program::Run;
use crate::storage::{blob, hash_file};

/// The columns the browser pages added (T14.31); a catalog loaded before knows the parts'
/// properties once it is loaded again, or here from their packages.
pub(crate) fn upgrade(c: &Connection) -> Result<(), String> {
    crate::add_columns(
        c,
        "catalog_parts",
        &[
            ("catalog", "TEXT NOT NULL DEFAULT ''"),
            ("classes", "TEXT NOT NULL DEFAULT '[]'"),
            ("properties", "TEXT NOT NULL DEFAULT '{}'"),
            ("graphics", "TEXT"),
        ],
    )
}

/// What the operator says about a part beyond its package (ADR-0151).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CatalogExtra {
    pub number: String,
    #[serde(default = "first_variant")]
    pub variant: String,
    /// The logic macro's file.
    #[serde(default)]
    pub macro_file: Option<PathBuf>,
    /// The DXF drawing's file.
    #[serde(default)]
    pub dxf_file: Option<PathBuf>,
    #[serde(default)]
    pub graphics_2d: bool,
    #[serde(default)]
    pub graphics_3d: bool,
    #[serde(default)]
    pub function_template: bool,
    #[serde(default)]
    pub data_sheet: Option<String>,
    #[serde(default)]
    pub conformant: bool,
    /// Macros and 3D macros the part's pictures are drawn from (CLD-044).
    #[serde(default)]
    pub graphics: Vec<PathBuf>,
    /// The manufacturer's catalog the part is in.
    #[serde(default)]
    pub catalog: String,
    /// Classes in standard classifications, such as "ECLASS 27-37-10-03".
    #[serde(default)]
    pub classes: Vec<String>,
}

fn first_variant() -> String {
    "1".into()
}

fn json<T: Serialize>(v: &T) -> Result<String, String> {
    serde_json::to_string(v).map_err(|e| e.to_string())
}

/// Stores file `path` as a blob of data directory `dir`; returns its SHA-256.
fn store_file(dir: &Path, path: &Path) -> Result<String, String> {
    let (sha, _) = hash_file(path).map_err(|e| e.1)?;
    let target = blob(dir, &sha);
    if !target.exists() {
        std::fs::create_dir_all(target.parent().expect("blobs dir")).map_err(|e| e.to_string())?;
        std::fs::copy(path, &target).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    Ok(sha)
}

/// Loads parts package `package` (its XML) into the catalog of data directory `dir`, every part
/// as a package of its own with what it names; `extras` add files and flags per part. A part
/// loaded again is replaced. Returns the parts loaded.
pub fn load_catalog(
    dir: &Path,
    package: &str,
    extras: &[CatalogExtra],
    program: Option<&Run>,
) -> Result<usize, String> {
    let pkg = seized_store::parts_xml::from_xml(package)?;
    let registry = PropertyRegistry::standard();
    let mut doc = Document::new();
    let root = parts::new_database("Catalog");
    let root_id = root.id;
    doc.insert(root);
    let imported = parts_exchange::import(
        &doc,
        &registry,
        root_id,
        &pkg,
        Behaviour::AddNew,
        &Assignment::default(),
    )?;
    let mut session = Session::new(doc, registry);
    session
        .commit("Catalog", imported.changes)
        .map_err(|e| e.to_string())?;
    let doc = &session.doc;
    let fmt = DisplayFormat::new(Lang("en".into()), Lang("en".into()));
    let c = crate::open(dir)?;
    let mut loaded = 0;
    for o in parts::parts(doc) {
        let p = Part(o);
        let (number, variant) = (p.number().to_string(), p.variant().to_string());
        let text = |key: &str| o.get(key).map(|v| v.display(&fmt)).unwrap_or_default();
        let single = parts_exchange::export(doc, &[o.id], true, LengthUnit::Mm);
        let xml = seized_store::parts_xml::to_xml(&single);
        let accessories: Vec<String> = seized_core::part_structure::ACCESSORIES
            .of(doc, o.id)
            .iter()
            .map(|r| {
                r.text(seized_core::part_structure::ACC_PART_KEY)
                    .to_string()
            })
            .collect();
        let extra = extras
            .iter()
            .find(|e| e.number == number && e.variant == variant)
            .cloned()
            .unwrap_or_default();
        let mut data_types = vec![DataType::CommercialData];
        let macro_sha = match &extra.macro_file {
            Some(f) => {
                data_types.push(DataType::LogicMacro);
                Some(store_file(dir, f)?)
            }
            None => None,
        };
        let dxf_sha = match &extra.dxf_file {
            Some(f) => {
                data_types.push(DataType::Dxf);
                Some(store_file(dir, f)?)
            }
            None => None,
        };
        let drawn = drawn(dir, &extra.graphics, program)?;
        let (pages, models) = drawn
            .as_ref()
            .map_or((false, false), |d| (d.pages, d.models));
        let has = |class: &str| doc.children(o.id).any(|r| r.class == class);
        for (flag, t) in [
            (
                extra.function_template || has(seized_core::function_template::CLASS),
                DataType::FunctionTemplate,
            ),
            (extra.graphics_2d || pages, DataType::Graphics2d),
            (extra.graphics_3d || models, DataType::Graphics3d),
            (
                !text("part.connection_point_pattern").is_empty(),
                DataType::ConnectionPoints,
            ),
            (
                !seized_core::drilling::REFS.of(doc, o.id).is_empty(),
                DataType::DrillingPattern,
            ),
        ] {
            if flag {
                data_types.push(t);
            }
        }
        data_types.sort();
        c.execute(
            "INSERT INTO catalog_parts (id, manufacturer, number, variant, type_number,
             order_number, product_group, designation, data_types, conformant, data_sheet,
             accessories, package, macro, dxf, catalog, classes, properties, graphics)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17,
             ?18, ?19)
             ON CONFLICT (number, variant) DO UPDATE SET manufacturer = ?2, type_number = ?5,
             order_number = ?6, product_group = ?7, designation = ?8, data_types = ?9,
             conformant = ?10, data_sheet = ?11, accessories = ?12, package = ?13, macro = ?14,
             dxf = ?15, catalog = ?16, classes = ?17, properties = ?18, graphics = ?19",
            params![
                uuid::Uuid::new_v4().to_string(),
                text(parts::MANUFACTURER_KEY),
                number,
                variant,
                text("part.type_number"),
                text("part.order_number"),
                text(parts::GROUP_KEY),
                text("part.description"),
                json(&data_types)?,
                extra.conformant,
                extra.data_sheet,
                json(&accessories)?,
                xml,
                macro_sha,
                dxf_sha,
                extra.catalog,
                json(&extra.classes)?,
                json(
                    &seized_core::cloud_library::content_of(doc, &session.registry, o).properties
                )?,
                drawn.map(|d| d.sha)
            ],
        )
        .map_err(|e| e.to_string())?;
        loaded += 1;
    }
    Ok(loaded)
}

/// The pictures of a part: a [`Form`](seized_core::viewer::Form) as a blob.
struct Drawn {
    sha: String,
    pages: bool,
    models: bool,
}

/// Draws the macros `files` with the command line program.
fn drawn(dir: &Path, files: &[PathBuf], program: Option<&Run>) -> Result<Option<Drawn>, String> {
    if files.is_empty() {
        return Ok(None);
    }
    let run = program.ok_or("The pictures of parts need the command line program")?;
    let work = crate::program::Folder::new(dir).map_err(|e| e.1)?;
    let form = work.path().join("form.json");
    let mut args = vec![
        "macro-form".into(),
        "--config".into(),
        work.path().join("config").into(),
        form.clone().into(),
    ];
    for f in files {
        args.push(
            std::path::absolute(f)
                .map_err(|e| format!("{}: {e}", f.display()))?
                .into(),
        );
    }
    run(&args, work.path())?;
    let text = std::fs::read_to_string(&form).map_err(|e| e.to_string())?;
    let read: seized_core::viewer::Form = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    Ok(Some(Drawn {
        sha: store_file(dir, &form)?,
        pages: !read.pages.is_empty(),
        models: !read.models.is_empty(),
    }))
}

/// Replaces the manufacturers' selectors (CLD-043) by `list`. Returns how many there are.
pub fn load_selectors(dir: &Path, list: &[Selector]) -> Result<usize, String> {
    for s in list {
        if s.id.trim().is_empty() || s.manufacturer.trim().is_empty() || s.name.trim().is_empty() {
            return Err("A selector needs an id, a manufacturer and a name".into());
        }
        match &s.way {
            SelectorWay::Guide(criteria) if criteria.is_empty() => {
                return Err(format!("{}: a guide needs criteria", s.id));
            }
            // A page of the server shows it as a link.
            SelectorWay::Configurator(url) if !url.starts_with("https://") => {
                return Err(format!("{}: {url} is no https address", s.id));
            }
            _ => {}
        }
    }
    let mut c = crate::open(dir)?;
    let tx = c.transaction().map_err(|e| e.to_string())?;
    let stored = |e: rusqlite::Error| e.to_string();
    tx.execute("DELETE FROM catalog_selectors", [])
        .map_err(stored)?;
    for s in list {
        tx.execute(
            "INSERT INTO catalog_selectors (id, selector) VALUES (?1, ?2)",
            params![s.id, json(s)?],
        )
        .map_err(stored)?;
    }
    tx.commit().map_err(stored)?;
    Ok(list.len())
}

/// Sets the address that gets the feedback on parts of `manufacturer` and the requests for
/// them (CLD-049, CLD-050); an empty one keeps them for the operator.
pub fn set_catalog_contact(dir: &Path, manufacturer: &str, contact: &str) -> Result<(), String> {
    let c = crate::open(dir)?;
    let (name, contact) = (manufacturer.trim(), contact.trim());
    if contact.is_empty() {
        c.execute(
            "DELETE FROM catalog_manufacturers WHERE name = ?1",
            params![name],
        )
    } else if contact.contains('@') && !contact.contains([' ', ',', '\r', '\n']) {
        c.execute(
            "INSERT INTO catalog_manufacturers (name, contact) VALUES (?1, ?2)
             ON CONFLICT (name) DO UPDATE SET contact = ?2",
            params![name, contact],
        )
    } else {
        return Err(format!("{contact} is no mail address"));
    }
    .map(drop)
    .map_err(|e| e.to_string())
}

/// The feedback and part requests kept here, newest first, each as one line of JSON.
pub fn catalog_messages(dir: &Path) -> Result<Vec<String>, String> {
    let c = crate::open(dir)?;
    let mut q = c
        .prepare(
            "SELECT json_object('id', r.id, 'created', r.created, 'from', a.email,
                 'status', r.status, 'request', json(r.request)), r.created
             FROM part_requests r JOIN accounts a ON a.id = r.account
             UNION ALL
             SELECT json_object('id', f.id, 'created', f.created, 'from', a.email,
                 'part', p.number, 'kind', f.kind, 'text', f.text), f.created
             FROM catalog_feedback f JOIN accounts a ON a.id = f.account
             LEFT JOIN catalog_parts p ON p.id = f.part
             ORDER BY 2 DESC",
        )
        .map_err(|e| e.to_string())?;
    q.query_map([], |r| r.get(0))
        .and_then(Iterator::collect)
        .map_err(|e| e.to_string())
}

/// Sets the status of part request `id`, which its organization sees (CLD-050).
pub fn set_request_status(dir: &Path, id: &str, status: &str) -> Result<(), String> {
    let c = crate::open(dir)?;
    let changed = c
        .execute(
            "UPDATE part_requests SET status = ?2 WHERE id = ?1",
            params![id, status.trim()],
        )
        .map_err(|e| e.to_string())?;
    if changed == 1 {
        Ok(())
    } else {
        Err(format!("There is no part request {id}"))
    }
}
