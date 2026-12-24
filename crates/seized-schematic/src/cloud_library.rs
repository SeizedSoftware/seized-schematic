//! The cloud parts library in the desktop client (T9.11 part 2, ADR-0150; spec CLD-065): a
//! collection used as the parts source through a generated, write-protected parts database;
//! updating it from the library; deleting the local library data; uploading local parts into
//! the library.

use std::collections::BTreeMap;
use std::path::PathBuf;

use seized_core::cloud::{
    ElementContent, ElementKind, LibraryElement, LibraryEntry, LibrarySearch, NewElement,
};
use seized_core::command::Change;
use seized_core::part_structure::{ACC_PART_KEY, ACC_VARIANT_KEY, ACCESSORIES};
use seized_core::parts::{self, NUMBER_KEY, VARIANT_KEY};
use seized_core::settings::{index_key, split_index};
use seized_core::value::{DisplayFormat, Lang, Value};
use seized_store::parts_store::{EXTENSION, PartsDb};

use crate::cloud_ui::Connection;
use crate::parts_ui::{DATABASE_SETTING, SOURCE_FILE, SOURCE_SETTING};
use crate::state::AppState;

/// The parts source that is a library collection.
pub const SOURCE_LIBRARY: &str = "library";
/// The library collection used as the parts source, by id.
pub const LIBRARY_COLLECTION_SETTING: &str = "user.parts.library_collection";

/// The language library texts are exchanged in.
fn lang() -> Lang {
    Lang("en".into())
}

/// Writes the parts among `elements` into `db` (ADR-0150): a part of the same number and
/// variant is overwritten (the given values set, its accessories replaced), any other is
/// added. Each value is read by its property's parser. Returns the parts written.
pub(crate) fn write_parts(db: &mut PartsDb, elements: &[LibraryElement]) -> Result<usize, String> {
    let registry = db.session.registry.clone();
    let mut problems = Vec::new();
    let mut written = 0;
    for e in elements.iter().filter(|e| e.kind == ElementKind::Part) {
        let mut scratch = db.session.doc.clone();
        let mut changes = Vec::new();
        let id = match parts::find(&db.session.doc, &e.key, &e.variant) {
            Some(existing) => {
                let id = existing.id;
                for row in ACCESSORIES.of(&db.session.doc, id) {
                    changes.push(Change::Remove(row.id));
                    scratch.remove(row.id);
                }
                id
            }
            None => {
                let (id, insert) = parts::new_part(&db.session.doc, db.root, &e.key, &e.variant)?;
                if let Change::Insert(o) = &insert {
                    scratch.insert(o.clone());
                }
                changes.push(insert);
                id
            }
        };
        for (key, text) in &e.content.properties {
            if key == NUMBER_KEY || key == VARIANT_KEY {
                continue;
            }
            let (name, slot) = split_index(key);
            let Some(def) = registry.get(parts::CLASS, name) else {
                problems.push(format!(
                    "{} ({}): {key} is no part property",
                    e.key, e.variant
                ));
                continue;
            };
            match seized_core::props::parse_value(def, text, None, &lang()) {
                Ok(Some(v)) => changes.push(Change::SetProp {
                    id,
                    key: name.to_string(),
                    slot: slot as u16,
                    value: Some(v),
                }),
                Ok(None) => {}
                Err(err) => problems.push(format!("{} ({}): {key}: {err}", e.key, e.variant)),
            }
        }
        for entry in &e.content.entries {
            let (_, row) = ACCESSORIES.add(
                &scratch,
                id,
                &[
                    (ACC_PART_KEY, Value::Text(entry.part.clone())),
                    (ACC_VARIANT_KEY, Value::Text(entry.variant.clone())),
                ],
            );
            if let Change::Insert(o) = &row {
                scratch.insert(o.clone());
            }
            changes.push(row);
        }
        db.session
            .commit("Library part", changes)
            .map_err(|err| format!("{} ({}): {err}", e.key, e.variant))?;
        written += 1;
    }
    if problems.is_empty() {
        Ok(written)
    } else {
        Err(problems.join("; "))
    }
}

/// Writes the released parts `elements` into a new parts database at `path` named `name`.
fn build(path: &std::path::Path, name: &str, elements: &[LibraryElement]) -> Result<(), String> {
    let _ = std::fs::remove_file(path);
    let mut db = PartsDb::create(path, name).map_err(|e| e.to_string())?;
    write_parts(&mut db, elements).map(drop)
}

impl AppState {
    fn parts_library_dir(&self) -> PathBuf {
        self.config.root.join("cloud").join("library")
    }

    /// The generated parts database of collection `id`.
    pub fn library_copy(&self, id: &str) -> PathBuf {
        self.parts_library_dir().join(format!("{id}.{EXTENSION}"))
    }

    /// The collection used as the parts source, if one is.
    pub fn library_collection(&self) -> Option<String> {
        (self.settings.text(SOURCE_SETTING) == SOURCE_LIBRARY)
            .then(|| self.settings.text(LIBRARY_COLLECTION_SETTING).to_string())
            .filter(|id| !id.is_empty())
    }

    /// Whether the parts source is a library collection: its parts are not edited here
    /// (CLD-065).
    pub fn parts_from_library(&self) -> bool {
        self.settings.text(SOURCE_SETTING) == SOURCE_LIBRARY
    }

    /// Downloads collection `id`'s released parts into its parts database. Returns the
    /// number of parts.
    fn fetch_collection(&mut self, c: &Connection, id: &str) -> Result<usize, String> {
        let client = self.cloud_client(c)?;
        let collection = client
            .collections()?
            .into_iter()
            .find(|k| k.id == id)
            .ok_or("The collection is not there, or not shared with you")?;
        let parts = client.search_library(&LibrarySearch {
            kind: Some(ElementKind::Part),
            collection: Some(id.to_string()),
            released_only: true,
            ..Default::default()
        })?;
        std::fs::create_dir_all(self.parts_library_dir()).map_err(|e| e.to_string())?;
        self.parts_editor = None;
        self.close_managed_parts();
        build(&self.library_copy(id), &collection.name, &parts)?;
        Ok(parts.len())
    }

    /// Uses library collection `id` as the parts source (CLD-065): its released parts are
    /// downloaded into a parts database that is write-protected here. Returns the number of
    /// parts, the summary shown.
    pub fn use_library_collection(&mut self, c: &Connection, id: &str) -> Result<usize, String> {
        let n = self.fetch_collection(c, id)?;
        let copy = self.library_copy(id);
        self.set_setting(SOURCE_SETTING, Value::Text(SOURCE_LIBRARY.into()))?;
        self.set_setting(LIBRARY_COLLECTION_SETTING, Value::Text(id.into()))?;
        self.set_setting(DATABASE_SETTING, Value::Text(copy.display().to_string()))?;
        Ok(n)
    }

    /// Update from library (CLD-065): the collection's current releases replace the local
    /// data. Downloaded data never updates by itself.
    pub fn update_from_library(&mut self, c: &Connection) -> Result<usize, String> {
        let id = self
            .library_collection()
            .ok_or("No library collection is the parts source")?;
        self.fetch_collection(c, &id)
    }

    /// Delete local library data (CLD-065): the generated database goes and the parts source
    /// returns to a database file, chosen anew.
    pub fn delete_local_library_data(&mut self) -> Result<(), String> {
        let id = self.library_collection();
        self.parts_editor = None;
        self.close_managed_parts();
        if let Some(id) = id {
            let _ = std::fs::remove_file(self.library_copy(&id));
        }
        self.set_setting(SOURCE_SETTING, Value::Text(SOURCE_FILE.into()))?;
        self.set_setting(LIBRARY_COLLECTION_SETTING, Value::Text(String::new()))?;
        self.set_setting(DATABASE_SETTING, Value::Text(String::new()))
    }

    /// Uploads local part variants `which` into the library (CLD-065, Designers): each a new
    /// Draft, or a new Draft of the library part of the same number and variant, or their
    /// release. What a part names goes along: its accessories that are parts here, and its
    /// documents, which it then names by their library name. Returns the parts written.
    pub fn upload_parts_to_library(
        &mut self,
        c: &Connection,
        which: &[(String, String)],
        release: bool,
    ) -> Result<Vec<LibraryElement>, String> {
        let client = self.cloud_client(c)?;
        let vars = self.project_path_vars();
        let mut documents: BTreeMap<String, PathBuf> = BTreeMap::new();
        let fmt = DisplayFormat::new(lang(), lang());
        let contents: Vec<(String, String, ElementContent)> = {
            let db = self.parts_database()?;
            let doc = &db.session.doc;
            let registry = &db.session.registry;
            // Accessories first, so that a part's entries are there when it comes.
            let mut all: Vec<(String, String)> = which.to_vec();
            let mut k = 0;
            while k < all.len() {
                let named: Vec<_> = parts::find(doc, &all[k].0, &all[k].1)
                    .map(|o| ACCESSORIES.of(doc, o.id))
                    .unwrap_or_default()
                    .into_iter()
                    .filter_map(|r| parts::find(doc, r.text(ACC_PART_KEY), r.text(ACC_VARIANT_KEY)))
                    .map(|o| {
                        let p = parts::Part(o);
                        (p.number().to_string(), p.variant().to_string())
                    })
                    .collect();
                for n in named {
                    if !all.contains(&n) {
                        all.push(n);
                    }
                }
                k += 1;
            }
            all.iter()
                .rev()
                .map(|(number, variant)| {
                    let o = parts::find(doc, number, variant)
                        .ok_or_else(|| format!("There is no part {number} ({variant})"))?;
                    let mut properties: BTreeMap<String, String> = o
                        .props
                        .iter()
                        .filter(|(k, _, _)| {
                            *k != NUMBER_KEY
                                && *k != VARIANT_KEY
                                && registry
                                    .get(parts::CLASS, k)
                                    .is_some_and(seized_core::cloud_library::carried)
                        })
                        .map(|(k, slot, v)| (index_key(k, slot.into()), v.display(&fmt)))
                        .collect();
                    for (key, text) in &mut properties {
                        if split_index(key).0 != seized_core::part_data::DOCUMENT_KEY {
                            continue;
                        }
                        let file = PathBuf::from(vars.expand_reference(text));
                        if let Some(name) = file.file_name().and_then(|n| n.to_str())
                            && file.is_file()
                        {
                            let name = name.to_string();
                            documents.insert(name.clone(), file);
                            *text = name;
                        }
                    }
                    let entries = ACCESSORIES
                        .of(doc, o.id)
                        .iter()
                        .map(|r| LibraryEntry {
                            part: r.text(ACC_PART_KEY).to_string(),
                            variant: r.text(ACC_VARIANT_KEY).to_string(),
                        })
                        .collect();
                    Ok((
                        number.clone(),
                        variant.clone(),
                        ElementContent {
                            properties,
                            entries,
                            document: None,
                        },
                    ))
                })
                .collect::<Result<_, String>>()?
        };
        let library = client.search_library(&LibrarySearch {
            kind: Some(ElementKind::Part),
            ..Default::default()
        })?;
        for (name, file) in &documents {
            let e = client.upload_document(name, file)?;
            if release {
                client.release_element(&e.id, false)?;
            }
        }
        let mut out = Vec::new();
        for (number, variant, content) in contents {
            let existing = library
                .iter()
                .find(|e| e.key == number && e.variant == variant);
            let written = match existing {
                Some(e) => client.edit_element(&e.id, &content)?,
                None => client.create_element(&NewElement {
                    kind: ElementKind::Part,
                    key: number,
                    variant,
                    content,
                })?,
            };
            out.push(if release {
                client.release_element(&written.id, true)?
            } else {
                written
            });
        }
        Ok(out)
    }
}

/// The kept connection, or the refusal to work without one.
fn kept(s: &AppState) -> Result<Connection, seized_core::action::ActionError> {
    crate::cloud_ui::load_connection(&s.config.root).ok_or_else(|| {
        seized_core::action::ActionError::Failed(
            "Connect to the data management server first".into(),
        )
    })
}

pub fn register(r: &mut seized_core::action::ActionRegistry<AppState>) {
    use seized_core::action::{ActionDef, ActionError, Param};
    r.register(
        ActionDef::new(
            "parts.library_update",
            "Update from library",
            "Replace the local data of the library collection in use with its current releases",
        ),
        |s: &mut AppState, _| {
            let c = kept(s)?;
            let n = s.update_from_library(&c).map_err(ActionError::Failed)?;
            s.status = format!("{n} {}", s.i18n.tr("parts updated from the library"));
            Ok(())
        },
    );
    r.register(
        ActionDef::new(
            "parts.library_delete_local",
            "Delete local library data",
            "Remove the downloaded library collection; the parts source is chosen anew",
        ),
        |s: &mut AppState, _| s.delete_local_library_data().map_err(ActionError::Failed),
    );
    const UPLOAD: &[Param] = &[Param::optional(
        "Parts",
        "Part variants as number:variant, separated by semicolons; empty for every part",
        "",
    )];
    r.register(
        ActionDef::new(
            "parts.upload_to_library",
            "Upload parts to the library",
            "Upload parts of the parts database as library drafts (Designers)",
        )
        .params(UPLOAD),
        |s: &mut AppState, ctx| {
            let c = kept(s)?;
            let given = ctx.get("Parts").unwrap_or("").trim().to_string();
            let which: Vec<(String, String)> = if given.is_empty() {
                let db = s.parts_database().map_err(ActionError::Failed)?;
                parts::parts(&db.session.doc)
                    .map(|o| {
                        let p = parts::Part(o);
                        (p.number().to_string(), p.variant().to_string())
                    })
                    .collect()
            } else {
                given
                    .split(';')
                    .filter(|t| !t.trim().is_empty())
                    .map(|t| match t.split_once(':') {
                        Some((n, v)) => (n.trim().to_string(), v.trim().to_string()),
                        None => (t.trim().to_string(), "1".to_string()),
                    })
                    .collect()
            };
            let n = s
                .upload_parts_to_library(&c, &which, false)
                .map_err(ActionError::Failed)?
                .len();
            s.status = format!("{n} {}", s.i18n.tr("parts uploaded to the library"));
            Ok(())
        },
    );
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::cloud::{CollectionEdit, ElementState, NewAccount, Transport};
    use seized_core::cloud_access::Role;

    #[test]
    fn a_collection_is_the_parts_source_and_its_parts_are_not_edited_here() {
        let tmp = tempfile::tempdir().unwrap();
        let data = tmp.path().join("server");
        let token = seized_server::init(&data, "Acme", "a@example.com", "Ada")
            .unwrap()
            .secret;
        let server: Arc<dyn Transport> = Arc::new(seized_server::InProcess::new(&data).unwrap());
        let admin = seized_cloud::Client::with(server.clone(), &token);
        let designer_token = {
            let a = admin
                .add_account(&NewAccount {
                    email: "d@example.com".into(),
                    name: "D".into(),
                    role: Role::Designer,
                })
                .unwrap();
            admin.token_for(&a.id, None).unwrap().secret
        };
        let lib = seized_cloud::Client::with(server.clone(), &designer_token);
        let props = |pairs: &[(&str, &str)]| ElementContent {
            properties: pairs
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
            ..Default::default()
        };
        lib.create_element(&NewElement {
            kind: ElementKind::Part,
            key: "CLIP".into(),
            variant: String::new(),
            content: props(&[("part.part_is_accessory", "yes")]),
        })
        .unwrap();
        let main = lib
            .create_element(&NewElement {
                kind: ElementKind::Part,
                key: "MAIN".into(),
                variant: String::new(),
                content: ElementContent {
                    entries: vec![LibraryEntry {
                        part: "CLIP".into(),
                        variant: "1".into(),
                    }],
                    ..props(&[("part.type_number", "T-MAIN")])
                },
            })
            .unwrap();
        lib.release_element(&main.id, true).unwrap();
        let k = lib
            .create_collection(&CollectionEdit {
                name: "Contactors".into(),
                description: String::new(),
                shared: true,
                parts: vec!["MAIN".into(), "CLIP".into()],
            })
            .unwrap();
        // A Draft in the collection is not downloaded, even by a Designer.
        lib.edit_element(&main.id, &props(&[("part.type_number", "DRAFT")]))
            .unwrap();
        let conn = Connection {
            url: "https://cloud.example.com".into(),
            token: designer_token,
        };
        let mut s = test_state(tmp.path());
        s.cloud_transport = Some(server.clone());
        // CLD-065: the collection becomes the parts source, with the summary.
        assert_eq!(s.use_library_collection(&conn, &k.id).unwrap(), 2);
        assert!(s.parts_from_library());
        let db = s.parts_database().unwrap();
        assert_eq!(db.name(), "Contactors");
        let part = parts::find(&db.session.doc, "MAIN", "1").unwrap().clone();
        assert_eq!(part.text("part.type_number"), "T-MAIN");
        assert_eq!(ACCESSORIES.of(&db.session.doc, part.id).len(), 1);
        // CLD-065 AC: editing a library-sourced part locally is blocked.
        let edit = db.session.commit(
            "edit",
            vec![Change::set(
                part.id,
                "part.type_number",
                Value::Text("LOCAL".into()),
            )],
        );
        assert!(edit.is_err());
        // Update from library brings the new release.
        lib.release_element(&main.id, false).unwrap();
        s.update_from_library(&conn).unwrap();
        let db = s.parts_database().unwrap();
        assert_eq!(
            parts::find(&db.session.doc, "MAIN", "1")
                .unwrap()
                .text("part.type_number"),
            "DRAFT"
        );
        // Upload from another database: a local part becomes a library Draft.
        s.delete_local_library_data().unwrap();
        assert!(!s.parts_from_library());
        let local = tmp.path().join(format!("Local.{EXTENSION}"));
        s.create_parts_database(&local).unwrap();
        {
            let db = s.parts_database().unwrap();
            let (id, insert) = parts::new_part(&db.session.doc, db.root, "LOC.1", "1").unwrap();
            db.session.commit("part", vec![insert]).unwrap();
            db.session
                .commit(
                    "type",
                    vec![Change::set(
                        id,
                        "part.type_number",
                        Value::Text("L1".into()),
                    )],
                )
                .unwrap();
        }
        let up = s
            .upload_parts_to_library(&conn, &[("LOC.1".into(), "1".into())], false)
            .unwrap();
        assert_eq!(up[0].state, ElementState::Draft);
        assert_eq!(up[0].content.properties["part.type_number"], "L1");
        assert!(up[0].problems.is_empty(), "{:?}", up[0].problems);
    }
}
