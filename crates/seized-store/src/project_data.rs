//! Project data: reorganizing the database (PRJ-012) and synchronizing project data between
//! projects (PRJ-013) (T1.26).
//!
//! Project data is what a project holds besides its pages: the project settings, the
//! project's schemes (page structures, filters, property arrangements) and its layers
//! (ADR-0008). User-defined properties, check-run schemes and report templates join as their
//! features arrive. Settings live in one database row and each scheme group in one row, so the date
//! each item last changed is kept per item in a companion row `modified.<row>`, written by
//! [`write_row`] whenever a row is saved.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use seized_core::scheme::{Scheme, SchemeOrigin, SchemeSet};
use seized_core::value::Value;

use crate::project_file::{self, ProjectError};
use crate::settings_store::{layer_from_toml, layer_to_toml};
use crate::{ProjectDb, Result, StoreError};

/// Row of the project settings.
pub(crate) const SETTINGS_ROW: &str = "settings";
/// Prefix of the rows holding a scheme group each.
pub(crate) const SCHEMES_PREFIX: &str = "schemes.";
/// Prefix of the rows holding the modification dates of another row's items.
const MODIFIED_PREFIX: &str = "modified.";

/// What kind of project data an item is.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
    Setting,
    /// A scheme of the named group (e.g. `filter.pages`).
    Scheme(String),
    /// A layer, by name. Layers are objects of the document: [`transfer`] leaves them to
    /// the caller, who changes them through the project's session (undoable).
    Layer,
}

/// One piece of project data.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub kind: Kind,
    /// Setting key or scheme name.
    pub name: String,
    /// The value in a canonical text form; equal texts mean equal data.
    pub value: String,
    /// When it last changed (seconds); unknown for data saved before dates were kept.
    pub modified: Option<i64>,
}

/// An item compared with its counterpart in the other project (PRJ-013).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Status {
    Identical,
    /// Changed later than the counterpart.
    Newer,
    /// Changed earlier than the counterpart.
    Older,
    /// Different, with no dates to tell which is newer.
    Differing,
    /// The other project does not have it.
    Missing,
}

impl Status {
    /// English name for people (translated by the caller).
    pub fn label(self) -> &'static str {
        match self {
            Status::Identical => "identical",
            Status::Newer => "newer",
            Status::Older => "older",
            Status::Differing => "differing",
            Status::Missing => "only here",
        }
    }
}

/// How `this` compares with `other`, its counterpart in the other project.
pub fn compare(this: &Item, other: Option<&Item>) -> Status {
    let Some(other) = other else {
        return Status::Missing;
    };
    if this.value == other.value {
        return Status::Identical;
    }
    match (this.modified, other.modified) {
        (Some(a), Some(b)) if a > b => Status::Newer,
        (Some(a), Some(b)) if a < b => Status::Older,
        _ => Status::Differing,
    }
}

/// The counterpart of `item` in `items`.
pub fn find<'a>(items: &'a [Item], item: &Item) -> Option<&'a Item> {
    items
        .iter()
        .find(|o| o.kind == item.kind && o.name == item.name)
}

/// "Update project" (PRJ-013): the source items whose target counterpart is older or
/// differing. Newer target items stay.
pub fn update_selection(target: &[Item], source: &[Item]) -> Vec<Item> {
    source
        .iter()
        .filter(|s| {
            find(target, s)
                .is_some_and(|t| matches!(compare(t, Some(s)), Status::Older | Status::Differing))
        })
        .cloned()
        .collect()
}

/// "Complete project" (PRJ-013): the source items the target does not have.
pub fn complete_selection(target: &[Item], source: &[Item]) -> Vec<Item> {
    source
        .iter()
        .filter(|s| find(target, s).is_none())
        .cloned()
        .collect()
}

/// Item texts of a row: setting key or scheme name → canonical value text.
fn row_items(row: &str, text: &str) -> Result<BTreeMap<String, String>> {
    let bad = |e: String| StoreError::Corrupt(format!("{row}: {e}"));
    if row == SETTINGS_ROW {
        Ok(layer_from_toml(text)
            .map_err(bad)?
            .into_iter()
            .map(|(k, v)| (k, canonical(&v)))
            .collect())
    } else {
        Ok(SchemeSet::parse_store_toml(text, SchemeOrigin::Project)
            .map_err(|e| bad(e.to_string()))?
            .into_iter()
            .map(|s| (s.name.clone(), canonical(&s)))
            .collect())
    }
}

fn canonical(value: &impl serde::Serialize) -> String {
    serde_json::to_string(value).expect("project data serializes")
}

fn read_dates(db: &ProjectDb, row: &str) -> Result<BTreeMap<String, i64>> {
    Ok(db
        .setting(&format!("{MODIFIED_PREFIX}{row}"))?
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default())
}

fn write_dates(db: &mut ProjectDb, row: &str, dates: &BTreeMap<String, i64>) -> Result<()> {
    db.set_setting(&format!("{MODIFIED_PREFIX}{row}"), Some(&canonical(dates)))?;
    Ok(())
}

/// Saves `text` as row `row` (the project settings or a scheme group) and records when its
/// items changed: those whose value differs from what the row held get `now`, the others
/// keep their date.
pub(crate) fn write_row(db: &mut ProjectDb, row: &str, text: &str, now: i64) -> Result<()> {
    let old = match db.setting(row)? {
        Some(t) => row_items(row, &t).unwrap_or_default(),
        None => BTreeMap::new(),
    };
    let new = row_items(row, text)?;
    let mut dates = read_dates(db, row)?;
    dates.retain(|k, _| new.contains_key(k));
    for (k, v) in &new {
        if old.get(k) != Some(v) {
            dates.insert(k.clone(), now);
        }
    }
    db.set_setting(row, Some(text))?;
    write_dates(db, row, &dates)
}

/// The project data of a project database, by kind and name.
pub fn read(db: &ProjectDb) -> Result<Vec<Item>> {
    let mut out = Vec::new();
    for (row, text) in db.settings_rows()? {
        let kind = if row == SETTINGS_ROW {
            Kind::Setting
        } else if let Some(group) = row.strip_prefix(SCHEMES_PREFIX) {
            Kind::Scheme(group.to_string())
        } else {
            continue;
        };
        let dates = read_dates(db, &row)?;
        for (name, value) in row_items(&row, &text)? {
            out.push(Item {
                kind: kind.clone(),
                modified: dates.get(&name).copied(),
                name,
                value,
            });
        }
    }
    let doc = db.load()?;
    let layers = seized_core::layers::Layers::of(&doc);
    out.extend(
        seized_core::layers::sync_items(&layers)
            .into_iter()
            .map(|(name, value)| Item {
                kind: Kind::Layer,
                name,
                value,
                // Layers keep no dates: differing ones show as "differing".
                modified: None,
            }),
    );
    out.sort_by(|a, b| (&a.kind, &a.name).cmp(&(&b.kind, &b.name)));
    Ok(out)
}

/// Writes `items` (taken from another project) into the project database, replacing items
/// of the same kind and name; each keeps the modification date it had there. Settings are
/// written as they are: the caller checks the ones that need checking (page structure).
pub fn transfer(db: &mut ProjectDb, items: &[Item]) -> Result<()> {
    let mut rows: BTreeMap<String, Vec<&Item>> = BTreeMap::new();
    for item in items {
        let row = match &item.kind {
            Kind::Setting => SETTINGS_ROW.to_string(),
            Kind::Scheme(group) => format!("{SCHEMES_PREFIX}{group}"),
            Kind::Layer => continue,
        };
        rows.entry(row).or_default().push(item);
    }
    let bad = |e: serde_json::Error| StoreError::Corrupt(e.to_string());
    for (row, items) in rows {
        let current = db.setting(&row)?;
        let text = match items[0].kind.clone() {
            Kind::Setting => {
                let mut values = match &current {
                    Some(t) => layer_from_toml(t).map_err(StoreError::Corrupt)?,
                    None => Default::default(),
                };
                for item in &items {
                    values.insert(
                        item.name.clone(),
                        serde_json::from_str::<Value>(&item.value).map_err(bad)?,
                    );
                }
                layer_to_toml(&values)
            }
            Kind::Scheme(group) => {
                let mut schemes: BTreeMap<String, Scheme> = match &current {
                    Some(t) => SchemeSet::parse_store_toml(t, SchemeOrigin::Project)
                        .map_err(|e| StoreError::Corrupt(e.to_string()))?
                        .into_iter()
                        .map(|s| (s.name.clone(), s))
                        .collect(),
                    None => BTreeMap::new(),
                };
                for item in &items {
                    let mut s: Scheme = serde_json::from_str(&item.value).map_err(bad)?;
                    s.origin = SchemeOrigin::Project;
                    schemes.insert(s.name.clone(), s);
                }
                SchemeSet::store_toml(&group, schemes.into_values().collect())
            }
            Kind::Layer => unreachable!("layers are not rows"),
        };
        db.set_setting(&row, Some(&text))?;
        let mut dates = read_dates(db, &row)?;
        for item in &items {
            match item.modified {
                Some(t) => dates.insert(item.name.clone(), t),
                None => dates.remove(&item.name),
            };
        }
        write_dates(db, &row, &dates)?;
    }
    Ok(())
}

/// What a reorganization did (PRJ-012).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reorganized {
    /// Size of the database files before and after, in bytes.
    pub before: u64,
    pub after: u64,
    /// Objects removed by the advanced mode because their parent no longer exists.
    pub orphans: usize,
}

/// Size of a database with its write-ahead log.
fn db_size(db: &Path) -> u64 {
    let wal = db.with_extension("db-wal");
    [db, wal.as_path()]
        .iter()
        .filter_map(|p| fs::metadata(p).ok())
        .map(|m| m.len())
        .sum()
}

/// Reorganizes the closed project at `project` (PRJ-012): checks the database, removes the
/// space deleted data left behind and shrinks the file; duplicate and unused copies of parts
/// go from the project's parts store. The advanced mode also removes
/// objects whose parent no longer exists, which only damage leaves behind. Refused while
/// anyone has the project open, and when the check finds damage the advanced mode cannot
/// repair.
pub fn reorganize(project: &Path, advanced: bool) -> project_file::Result<Reorganized> {
    let _closed = project_file::hold_closed(project)?;
    let path = project_file::db_path_of(project)?;
    let before = db_size(&path);
    let mut db = ProjectDb::open(&path, false)?;
    let orphans = if advanced { db.remove_orphans()? } else { 0 };
    // PRJ-012: advanced mode deletes and regenerates the connections, adopting the
    // project's current settings (CON-036, the full regeneration).
    if advanced {
        let doc = db.load()?;
        let mut settings = seized_core::settings::Settings::new(
            seized_core::settings::SettingsRegistry::standard(),
        );
        crate::settings_store::load_project_layer(&mut settings, &db);
        let options = seized_core::connection::Options::from_settings(&settings);
        db.write(&seized_core::connection::regenerate(&doc, &options))?;
        // CON-050: the potentials with it, on the regenerated connections.
        let doc = db.load()?;
        db.write(&seized_core::potential::update(&doc, &options))?;
    }
    // PRJ-012: the parts store keeps one copy of each part a device uses.
    let doc = db.load()?;
    let parts = seized_core::parts_sync::reorganize(&doc);
    if !parts.is_empty() {
        db.write(&parts)?;
    }
    let problems = db.integrity_problems()?;
    if !problems.is_empty() {
        return Err(ProjectError::Store(StoreError::Corrupt(
            problems.join("; "),
        )));
    }
    db.vacuum()?;
    drop(db);
    Ok(Reorganized {
        before,
        after: db_size(&path),
        orphans,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project_file::{FixedEnv, OpenMode, create, data_dir_of, open};
    use crate::scheme_store;
    use seized_core::PageType;
    use seized_core::page::{self, NewPage, PageStructure};
    use seized_core::settings::{Layer, Settings, SettingsRegistry};

    fn env() -> FixedEnv {
        FixedEnv {
            user: "u".into(),
            host: "h".into(),
        }
    }

    fn db_of(p: &Path) -> ProjectDb {
        ProjectDb::open(&project_file::db_path_of(p).unwrap(), false).unwrap()
    }

    /// Saves project settings the way the app does.
    fn save_settings(db: &mut ProjectDb, values: &[(&str, Value)], now: i64) {
        let mut s = Settings::new(SettingsRegistry::standard());
        let mut layer = BTreeMap::new();
        for (k, v) in values {
            layer.insert(k.to_string(), v.clone());
        }
        s.load_layer(Layer::Project, layer);
        crate::settings_store::save_project_layer(&mut s, db, now).unwrap();
    }

    fn filter_set(names: &[(&str, &str)]) -> SchemeSet {
        let mut set = SchemeSet::new(
            "filter.pages",
            BTreeMap::from([("rows".to_string(), Value::Text(String::new()))]),
        );
        for (name, rows) in names {
            set.create(
                name,
                "",
                SchemeOrigin::Project,
                BTreeMap::from([("rows".to_string(), Value::Text(rows.to_string()))]),
            )
            .unwrap();
        }
        set
    }

    #[test]
    fn modification_dates_follow_changes() {
        let mut db = ProjectDb::in_memory().unwrap();
        save_settings(
            &mut db,
            &[("project.page.grid_other", Value::Dec(4.0))],
            100,
        );
        save_settings(
            &mut db,
            &[
                ("project.page.grid_other", Value::Dec(4.0)),
                ("project.page.plot_frame", Value::Text("A3".into())),
            ],
            200,
        );
        let items = read(&db).unwrap();
        let date = |name: &str| {
            items
                .iter()
                .find(|i| i.name == name)
                .and_then(|i| i.modified)
        };
        assert_eq!(date("project.page.grid_other"), Some(100), "unchanged");
        assert_eq!(date("project.page.plot_frame"), Some(200), "new");
        scheme_store::save_project(&filter_set(&[("Motors", "a")]), &mut db, 300).unwrap();
        scheme_store::save_project(
            &filter_set(&[("Motors", "a"), ("Valves", "b")]),
            &mut db,
            400,
        )
        .unwrap();
        let items = read(&db).unwrap();
        let motors = items.iter().find(|i| i.name == "Motors").unwrap();
        assert_eq!(motors.kind, Kind::Scheme("filter.pages".into()));
        assert_eq!(motors.modified, Some(300));
        assert!(
            items.iter().all(|i| !i.name.starts_with(MODIFIED_PREFIX)),
            "the date rows are not project data"
        );
    }

    #[test]
    fn update_replaces_older_items_and_complete_adds_missing_ones() {
        // PRJ-013 acceptance (with a scheme and a setting standing in for layers, which come
        // with the graphical editor): the source has a newer item; "Update project"
        // replaces the target's; "Complete project" changes no existing item.
        let mut target = ProjectDb::in_memory().unwrap();
        let mut source = ProjectDb::in_memory().unwrap();
        save_settings(
            &mut target,
            &[
                ("project.page.plot_frame", Value::Text("A3".into())),
                ("project.page.grid_other", Value::Dec(4.0)),
            ],
            100,
        );
        scheme_store::save_project(&filter_set(&[("Motors", "old")]), &mut target, 100).unwrap();
        save_settings(
            &mut source,
            &[
                ("project.page.plot_frame", Value::Text("A2".into())),
                ("project.page.grid_other", Value::Dec(2.0)),
                ("project.page.grid_pid", Value::Dec(5.0)),
            ],
            200,
        );
        scheme_store::save_project(
            &filter_set(&[("Motors", "new"), ("Valves", "v")]),
            &mut source,
            200,
        )
        .unwrap();
        // The target changes its grid after the source did: it is newer and stays.
        save_settings(
            &mut target,
            &[
                ("project.page.plot_frame", Value::Text("A3".into())),
                ("project.page.grid_other", Value::Dec(8.0)),
            ],
            300,
        );
        let (t, s) = (read(&target).unwrap(), read(&source).unwrap());
        let get = |items: &[Item], name: &str| items.iter().find(|i| i.name == name).cloned();
        let frame = get(&t, "project.page.plot_frame").unwrap();
        assert_eq!(
            compare(&frame, get(&s, "project.page.plot_frame").as_ref()),
            Status::Older
        );
        let grid = get(&t, "project.page.grid_other").unwrap();
        assert_eq!(
            compare(&grid, get(&s, "project.page.grid_other").as_ref()),
            Status::Newer
        );

        let complete = complete_selection(&t, &s);
        let names: Vec<&str> = complete.iter().map(|i| i.name.as_str()).collect();
        assert_eq!(names, ["project.page.grid_pid", "Valves"]);
        transfer(&mut target, &complete).unwrap();
        let after = read(&target).unwrap();
        assert_eq!(
            get(&after, "Motors").unwrap().value,
            get(&t, "Motors").unwrap().value,
            "complete changes no existing item"
        );
        assert_eq!(
            compare(&get(&after, "Valves").unwrap(), get(&s, "Valves").as_ref()),
            Status::Identical
        );

        let update = update_selection(&after, &s);
        let names: Vec<&str> = update.iter().map(|i| i.name.as_str()).collect();
        assert_eq!(
            names,
            ["project.page.plot_frame", "Motors"],
            "not the newer grid"
        );
        transfer(&mut target, &update).unwrap();
        let done = read(&target).unwrap();
        for name in ["project.page.plot_frame", "Motors", "Valves"] {
            assert_eq!(
                compare(&get(&done, name).unwrap(), get(&s, name).as_ref()),
                Status::Identical,
                "{name}"
            );
        }
        assert_eq!(
            get(&done, "Motors").unwrap().modified,
            Some(200),
            "the source's date travels with it"
        );
        assert_eq!(
            compare(&get(&done, "project.page.grid_other").unwrap(), None),
            Status::Missing
        );
    }

    #[test]
    fn reorganizing_shrinks_the_database_after_deletions() {
        // PRJ-012 acceptance: delete many pages, reorganize: the database file shrinks.
        let tmp = tempfile::tempdir().unwrap();
        let mut p = create(tmp.path(), "R", &env()).unwrap();
        let st = PageStructure::default();
        let mut ids = Vec::new();
        for n in 0..300 {
            let spec = NewPage {
                name: n.to_string(),
                page_type: PageType::SchematicMultiLine,
                description: Some((seized_core::value::Lang::new("en"), "x".repeat(400))),
                structure: Vec::new(),
                grid_mm: None,
                plot_frame: None,
                document: None,
                creator: "u".into(),
                now: 0,
            };
            let (id, ch) = page::create_page(&p.session.doc, p.root, &spec, &st).unwrap();
            p.session.commit("page", ch).unwrap();
            ids.push(id);
        }
        let deletes = page::delete_pages(&p.session.doc, &ids).unwrap();
        p.session.commit("delete", deletes).unwrap();
        let path = p.path.clone();
        assert!(
            matches!(reorganize(&path, false), Err(ProjectError::Locked(_))),
            "not while open"
        );
        drop(p);
        let r = reorganize(&path, false).unwrap();
        assert!(r.after < r.before, "{r:?}");
        assert_eq!(r.orphans, 0);
        let again = open(&path, OpenMode::Default, &env()).unwrap();
        assert_eq!(again.session.doc.of_class("page").count(), 0);
    }

    #[test]
    fn advanced_mode_removes_orphans() {
        let tmp = tempfile::tempdir().unwrap();
        let p = create(tmp.path(), "O", &env()).unwrap();
        let path = p.path.clone();
        drop(p);
        // Damage: an object whose parent does not exist, and its child.
        let mut db = db_of(&path);
        let mut lost = seized_core::object::Object::new("text");
        lost.parent = Some(seized_core::object::ObjectId::new());
        let mut child = seized_core::object::Object::new("text");
        child.parent = Some(lost.id);
        db.write(&[
            seized_core::command::Change::Insert(lost),
            seized_core::command::Change::Insert(child),
        ])
        .unwrap();
        drop(db);
        assert_eq!(reorganize(&path, false).unwrap().orphans, 0);
        assert_eq!(reorganize(&path, true).unwrap().orphans, 2);
        let again = open(&path, OpenMode::Default, &env()).unwrap();
        assert_eq!(again.session.doc.of_class("text").count(), 0);
        assert!(data_dir_of(&path).is_dir());
    }

    #[test]
    fn connections_are_stored_with_the_edit_that_makes_them() {
        // ADR-0037: the connection update runs inside the commit, so a reopened project
        // has the connection of two facing symbols.
        use seized_core::symbol_starter;
        let tmp = tempfile::tempdir().unwrap();
        let mut p = create(tmp.path(), "C", &env()).unwrap();
        let spec = NewPage {
            name: "1".into(),
            page_type: PageType::SchematicMultiLine,
            description: None,
            structure: Vec::new(),
            grid_mm: None,
            plot_frame: None,
            document: None,
            creator: "u".into(),
            now: 0,
        };
        let (page, ch) =
            page::create_page(&p.session.doc, p.root, &spec, &PageStructure::default()).unwrap();
        p.session.commit("page", ch).unwrap();
        for y in [100.0, 60.0] {
            let doc = &p.session.doc;
            let sym = seized_core::component::symbol(doc, symbol_starter::NAME, 1).unwrap();
            let (_, ch) = seized_core::component::place(
                doc,
                page,
                symbol_starter::NAME,
                &sym,
                seized_core::symbol::VariantName::A,
                seized_geom::pt(20.0, y),
                &Default::default(),
            )
            .unwrap();
            p.session.commit("place", ch).unwrap();
        }
        let stored: Vec<_> = seized_core::connection::connections(&p.session.doc)
            .map(|c| c.0.clone())
            .collect();
        assert_eq!(stored.len(), 1);
        let path = p.path.clone();
        drop(p);
        let again = open(&path, OpenMode::Default, &env()).unwrap();
        let reread: Vec<_> = seized_core::connection::connections(&again.session.doc)
            .map(|c| c.0.clone())
            .collect();
        assert_eq!(reread, stored);
        drop(again);
        // PRJ-012: advanced reorganizing regenerates connections with the project's
        // settings: from placement, the upper coil (placed first at y = 100) is the source.
        let mut db = db_of(&path);
        save_settings(
            &mut db,
            &[(
                seized_core::connection::FROM_PLACEMENT_SETTING,
                Value::Bool(true),
            )],
            1,
        );
        let ends = |doc: &seized_core::object::Document| {
            let c = seized_core::connection::connections(doc).next().unwrap();
            (c.source().unwrap(), c.target().unwrap())
        };
        let (s0, t0) = ends(&db.load().unwrap());
        // Make the stored direction wrong, as an older update could have left it.
        db.write(&[
            seized_core::command::Change::set(
                stored[0].id,
                seized_core::connection::SOURCE_FUNCTION_KEY,
                Value::Text(t0.function.to_string()),
            ),
            seized_core::command::Change::set(
                stored[0].id,
                seized_core::connection::TARGET_FUNCTION_KEY,
                Value::Text(s0.function.to_string()),
            ),
        ])
        .unwrap();
        drop(db);
        reorganize(&path, true).unwrap();
        let again = open(&path, OpenMode::Default, &env()).unwrap();
        assert_eq!(ends(&again.session.doc).0.function, s0.function);
    }
}
