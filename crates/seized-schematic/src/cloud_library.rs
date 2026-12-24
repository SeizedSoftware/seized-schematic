//! The cloud parts library in the desktop client (T9.11 part 2, ADR-0150; spec CLD-065): a
//! collection used as the parts source through a generated, write-protected parts database;
//! updating it from the library; deleting the local library data; uploading local parts into
//! the library.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use seized_core::cloud::{ElementContent, ElementKind, LibraryElement, LibrarySearch, NewElement};
use seized_core::cloud_library as rules;
use seized_core::cloud_master_data::CATEGORIES;
use seized_core::part_structure::{ACC_PART_KEY, ACC_VARIANT_KEY, ACCESSORIES};
use seized_core::parts;
use seized_core::scheme::SchemeOrigin;
use seized_core::settings::split_index;
use seized_core::value::Value;
use seized_store::parts_store::{EXTENSION, PartsDb};

use crate::cloud_master_data::below;
use crate::cloud_ui::Connection;
use crate::parts_ui::{DATABASE_SETTING, SOURCE_FILE, SOURCE_SETTING};
use crate::state::AppState;

/// The parts source that is a library collection.
pub const SOURCE_LIBRARY: &str = "library";
/// The library collection used as the parts source, by id.
pub const LIBRARY_COLLECTION_SETTING: &str = "user.parts.library_collection";
/// The directory scheme its macros are downloaded into; none when empty.
pub const LIBRARY_SCHEME_SETTING: &str = "user.parts.library_scheme";

/// Writes the parts `elements` into `db` with the user-defined properties of `definitions`, a
/// parts package.
pub(crate) fn write_parts(
    db: &mut PartsDb,
    definitions: &str,
    elements: &[LibraryElement],
) -> Result<usize, String> {
    let package = seized_store::parts_xml::from_xml(definitions)?;
    let root = db.root;
    rules::add_definitions(&mut db.session, root, &package)?;
    rules::write_parts(&mut db.session, root, elements)
}

/// What a part names in the file `text` of its property `key`: a macro lies in the macros
/// folder of a directory scheme, anything else has no folder of its own.
fn is_macro(key: &str) -> bool {
    use seized_core::part_macro as pm;
    [pm::SCHEMATIC_KEY, pm::GRAPHICAL_KEY, pm::COMPANY_MACRO_KEY].contains(&split_index(key).0)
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

    /// Where the documents of collection `id`'s parts are kept.
    fn library_files(&self, id: &str) -> PathBuf {
        self.parts_library_dir().join(id)
    }

    /// Downloads collection `id`'s released parts into its parts database, and the documents
    /// they name: macros into the macros folder of directory scheme `scheme`, none without
    /// one, anything else beside the database. Returns the number of parts and of files.
    fn fetch_collection(
        &mut self,
        c: &Connection,
        id: &str,
        scheme: &str,
    ) -> Result<(usize, usize), String> {
        let client = self.cloud_client(c)?;
        let collection = client
            .collections()?
            .into_iter()
            .find(|k| k.id == id)
            .ok_or("The collection is not there, or not shared with you")?;
        let released = |kind, collection| {
            client.search_library(&LibrarySearch {
                kind: Some(kind),
                collection,
                released_only: true,
                ..Default::default()
            })
        };
        let mut parts = released(ElementKind::Part, Some(id.to_string()))?;
        let documents: BTreeMap<String, LibraryElement> = released(ElementKind::Document, None)?
            .into_iter()
            .map(|d| (d.key.clone(), d))
            .collect();
        let definitions = client.library_properties()?;
        let folder = self.library_files(id);
        let mut fetched: BTreeMap<PathBuf, &LibraryElement> = BTreeMap::new();
        for (key, text) in parts.iter_mut().flat_map(|p| &mut p.content.properties) {
            let Some(d) = documents.get(text.as_str()) else {
                continue;
            };
            if !is_macro(key) {
                let file = below(&folder, &d.key)?;
                *text = file.display().to_string();
                fetched.insert(file, d);
            } else if !scheme.is_empty() {
                fetched.insert(self.local_file(scheme, &format!("macros/{}", d.key))?, d);
            }
        }
        std::fs::create_dir_all(self.parts_library_dir()).map_err(|e| e.to_string())?;
        for (file, d) in &fetched {
            if let Some(dir) = file.parent() {
                std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
            }
            client.download_document(&d.id, file)?;
        }
        self.parts_editor = None;
        self.close_managed_parts();
        // The new one takes the place of the old one only when it is complete.
        let copy = self.library_copy(id);
        let made = copy.with_extension(format!("new.{EXTENSION}"));
        let _ = std::fs::remove_file(&made);
        {
            let mut db = PartsDb::create(&made, &collection.name).map_err(|e| e.to_string())?;
            write_parts(&mut db, &definitions, &parts)?;
        }
        std::fs::rename(&made, &copy).map_err(|e| format!("{}: {e}", copy.display()))?;
        Ok((parts.len(), fetched.len()))
    }

    /// Uses library collection `id` as the parts source (CLD-065): its released parts are
    /// downloaded into a parts database that is write-protected here, the macros they name
    /// into directory scheme `scheme`, none without one. Returns the number of parts and of
    /// files, the summary shown.
    pub fn use_library_collection(
        &mut self,
        c: &Connection,
        id: &str,
        scheme: &str,
    ) -> Result<(usize, usize), String> {
        let done = self.fetch_collection(c, id, scheme)?;
        let copy = self.library_copy(id);
        self.set_setting(SOURCE_SETTING, Value::Text(SOURCE_LIBRARY.into()))?;
        self.set_setting(LIBRARY_COLLECTION_SETTING, Value::Text(id.into()))?;
        self.set_setting(LIBRARY_SCHEME_SETTING, Value::Text(scheme.into()))?;
        self.set_setting(DATABASE_SETTING, Value::Text(copy.display().to_string()))?;
        Ok(done)
    }

    /// Creates directory scheme `name` with folders of its own below the user's documents, so
    /// that what is downloaded into it overwrites nothing (CLD-065).
    pub fn new_library_scheme(&mut self, name: &str) -> Result<(), String> {
        let name = name.trim();
        let root = below(
            Path::new(
                &self
                    .project_path_vars()
                    .expand("$(DOCUMENTS)")
                    .map_err(|e| e.to_string())?,
            ),
            name,
        )?;
        let mut values: BTreeMap<String, Value> = CATEGORIES
            .iter()
            .map(|(key, category)| {
                let dir = root.join(category).display().to_string();
                (key.to_string(), Value::Text(dir))
            })
            .collect();
        let projects = self.settings.text("user.projects_dir").to_string();
        values.insert("user.projects_dir".into(), Value::Text(projects));
        self.directory_schemes
            .create(name, "", SchemeOrigin::User, values)
            .map_err(|e| e.to_string())?;
        self.save_scheme_set(&self.directory_schemes.clone())
    }

    /// Update from library (CLD-065): the collection's current releases replace the local
    /// data. Downloaded data never updates by itself.
    pub fn update_from_library(&mut self, c: &Connection) -> Result<usize, String> {
        let id = self
            .library_collection()
            .ok_or("No library collection is the parts source")?;
        let scheme = self.settings.text(LIBRARY_SCHEME_SETTING).to_string();
        Ok(self.fetch_collection(c, &id, &scheme)?.0)
    }

    /// Delete local library data (CLD-065): the generated database goes with its documents and the parts source
    /// returns to a database file, chosen anew.
    pub fn delete_local_library_data(&mut self) -> Result<(), String> {
        let id = self.library_collection();
        self.parts_editor = None;
        self.close_managed_parts();
        if let Some(id) = id {
            let _ = std::fs::remove_file(self.library_copy(&id));
            let _ = std::fs::remove_dir_all(self.library_files(&id));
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
        let (definitions, contents): (String, Vec<(String, String, ElementContent)>) = {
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
            let ids: Vec<_> = all
                .iter()
                .filter_map(|(n, v)| parts::find(doc, n, v).map(|o| o.id))
                .collect();
            let contents = all
                .iter()
                .rev()
                .map(|(number, variant)| {
                    let o = parts::find(doc, number, variant)
                        .ok_or_else(|| format!("There is no part {number} ({variant})"))?;
                    let mut content = rules::content_of(doc, registry, o);
                    for (key, text) in &mut content.properties {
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
                    Ok((number.clone(), variant.clone(), content))
                })
                .collect::<Result<_, String>>()?;
            let definitions = seized_store::parts_xml::to_xml(&rules::definitions(doc, &ids));
            (definitions, contents)
        };
        client.add_library_properties(&definitions)?;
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
    use seized_core::cloud::{CollectionEdit, ElementState, LibraryEntry, NewAccount, Transport};
    use seized_core::cloud_access::Role;
    use seized_core::command::Change;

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
        assert_eq!(s.use_library_collection(&conn, &k.id, "").unwrap(), (2, 0));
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

    #[test]
    fn what_a_part_names_goes_along_both_ways() {
        let tmp = tempfile::tempdir().unwrap();
        let data = tmp.path().join("server");
        let token = seized_server::init(&data, "Acme", "a@example.com", "Ada")
            .unwrap()
            .secret;
        let server: Arc<dyn Transport> = Arc::new(seized_server::InProcess::new(&data).unwrap());
        let client = seized_cloud::Client::with(server.clone(), &token);
        let conn = Connection {
            url: "https://cloud.example.com".into(),
            token,
        };
        let mut s = test_state(tmp.path());
        s.config.documents = Some(tmp.path().join("documents"));
        s.cloud_transport = Some(server);
        let sheet = tmp.path().join("sheet.pdf");
        std::fs::write(&sheet, b"data sheet").unwrap();
        let drawn = tmp.path().join("coil.sschwm");
        std::fs::write(&drawn, b"macro").unwrap();
        let macro_document = client.upload_document("coil.sschwm", &drawn).unwrap();
        client.release_element(&macro_document.id, false).unwrap();
        // A part with a property of the user's own, a data sheet and a macro.
        s.create_parts_database(&tmp.path().join(format!("Local.{EXTENSION}")))
            .unwrap();
        {
            let db = s.parts_database().unwrap();
            let own = seized_core::user_properties::UserProperty::for_parts("acme.coating");
            let (_, made) =
                seized_core::user_properties::create(&db.session.doc, db.root, &own).unwrap();
            db.session.commit("property", vec![made]).unwrap();
            let (id, insert) = parts::new_part(&db.session.doc, db.root, "P.1", "1").unwrap();
            db.session.commit("part", vec![insert]).unwrap();
            let text = |t: &str| Some(Value::Text(t.into()));
            let set = |key: &str, slot, value| Change::SetProp {
                id,
                key: key.into(),
                slot,
                value,
            };
            db.session
                .commit(
                    "values",
                    vec![
                        set("acme.coating", 0, text("zinc")),
                        set(
                            seized_core::part_data::DOCUMENT_KEY,
                            1,
                            text(&sheet.display().to_string()),
                        ),
                        set(
                            seized_core::part_macro::SCHEMATIC_KEY,
                            0,
                            text("coil.sschwm"),
                        ),
                    ],
                )
                .unwrap();
        }
        let up = s
            .upload_parts_to_library(&conn, &[("P.1".into(), "1".into())], true)
            .unwrap();
        assert!(up[0].problems.is_empty(), "{:?}", up[0].problems);
        let k = client
            .create_collection(&CollectionEdit {
                name: "Coated".into(),
                parts: vec!["P.1".into()],
                ..Default::default()
            })
            .unwrap();
        s.new_library_scheme("Library").unwrap();
        let done = s.use_library_collection(&conn, &k.id, "Library").unwrap();
        assert_eq!(done, (1, 2));
        let folder = tmp.path().join("documents").join("Library").join("macros");
        assert_eq!(std::fs::read(folder.join("coil.sschwm")).unwrap(), b"macro");
        let db = s.parts_database().unwrap();
        let part = parts::find(&db.session.doc, "P.1", "1").unwrap();
        assert_eq!(part.text("acme.coating"), "zinc");
        let here = part
            .props
            .get(seized_core::part_data::DOCUMENT_KEY, 1)
            .and_then(Value::as_text)
            .unwrap()
            .to_string();
        assert_eq!(std::fs::read(here).unwrap(), b"data sheet");
    }
}
