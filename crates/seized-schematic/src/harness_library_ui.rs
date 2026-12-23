//! The harness library editor's library handling (T10.1, ADR-0153; spec HLIB-003, HLIB-005 …
//! HLIB-007): one library open at a time, created by the New wizard, opened through a
//! connection, from the recent list (pinned entries kept, deletion without a question) or from
//! the command line, and its category tree of one item type per category.

use std::path::{Path, PathBuf};

use eframe::egui;
use seized_core::command::Change;
use seized_core::harness_library::{self as hl, Category, ItemType};
use seized_core::harness_part::{self as hp, NewItem};
use seized_core::harness_pins as pn;
use seized_core::object::ObjectId;
use seized_core::value::Value;
use seized_store::harness_library as store;
use seized_store::parts_store::PartsDb;

use crate::state::AppState;

/// The user settings of the recent and pinned libraries and of remembered passwords.
pub const RECENT_SETTING: &str = "user.harness.recent_libraries";
pub const PINNED_SETTING: &str = "user.harness.pinned_libraries";
pub const REMEMBERED_SETTING: &str = "user.harness.remembered_passwords";
/// How many recent libraries are kept.
const RECENT_MAX: usize = 10;

/// The open harness library (HLIB-007: one at a time).
pub struct OpenLibrary {
    pub db: PartsDb,
    /// Its connection file.
    pub connection: PathBuf,
    pub name: String,
    /// Opened for reading only: another user had it first (HLIB-008).
    pub read_only: bool,
    /// Held while this user writes a file library (HLIB-008), and the presence file of a
    /// shared library's lease.
    pub _guard: Option<std::fs::File>,
    pub _presence: Option<std::fs::File>,
}

/// What opening a library came to (HLIB-002, HLIB-007).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Opening {
    Opened,
    /// It needs its password.
    Password,
    /// It was written by an older version: the upgrade asks first, after a backup.
    Upgrade {
        backup: PathBuf,
    },
}

/// The library window's own state.
#[derive(Debug)]
pub struct LibraryWindow {
    /// The style library's materials and hatches (ADR-0164).
    pub styles: crate::style_ui::StylePanel,
    /// The selected category, by key.
    pub category: Option<String>,
    pub new_category: Option<NewCategory>,
    /// Renaming the selected category: the name typed.
    pub rename: Option<String>,
    pub message: Option<String>,
    /// The part open in the part editor (HPRT-001: the type-specific editor).
    pub part: Option<ObjectId>,
    /// The texts typed into the part editor's fields, by property key, until committed.
    pub fields: std::collections::BTreeMap<String, String>,
    /// The external number row being added.
    pub new_number: (hp::NumberType, String, String),
    /// The parts list's selection, find text and open find panel (HLIB-033).
    pub selected: Vec<ObjectId>,
    pub find: String,
    pub finding: bool,
    /// The part info sidebar's values typed, by key, until accepted.
    pub accept: std::collections::BTreeMap<String, String>,
    /// The Save changes dialog's parts and its Save invalid parts option.
    pub saving: Option<Vec<ObjectId>>,
    pub save_invalid: bool,
    pub statistics: bool,
    /// The query being edited, and the results shown until Stop (HLIB-036, HLIB-037).
    pub query: seized_core::harness_queries::Query,
    pub results: Option<Vec<ObjectId>>,
    pub quick: String,
    pub tag: String,
    /// The parts other users of a shared library hold (HLIB-008).
    pub locked: Vec<ObjectId>,
    /// The library export file typed, the import dialog and its result (HLIB-009, HLIB-010).
    pub exchange_file: String,
    pub import: Option<crate::harness_library_view_ui::ImportDialog>,
    pub import_result: Option<seized_core::harness_library_exchange::Imported>,
    /// The part editor's further sections' typed texts (T10.17).
    pub extras: crate::harness_part_extras_ui::Form,
}

impl Default for LibraryWindow {
    fn default() -> Self {
        LibraryWindow {
            category: None,
            new_category: None,
            rename: None,
            message: None,
            part: None,
            fields: Default::default(),
            new_number: (hp::NumberType::Supplier, String::new(), String::new()),
            selected: Vec::new(),
            find: String::new(),
            finding: false,
            accept: Default::default(),
            saving: None,
            save_invalid: false,
            statistics: false,
            query: Default::default(),
            results: None,
            quick: String::new(),
            tag: String::new(),
            locked: Vec::new(),
            exchange_file: String::new(),
            import: None,
            import_result: None,
            extras: Default::default(),
            styles: Default::default(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct NewCategory {
    pub name: String,
    pub item_type: ItemType,
    /// Below the selected category, else at the top.
    pub below: bool,
}

/// The File > New and File > Open dialogs (HLIB-006, HLIB-007).
#[derive(Debug)]
pub enum Dialog {
    New {
        folder: String,
        name: String,
        password: String,
        repeat: String,
        error: Option<String>,
    },
    Connect {
        connection: String,
        password: String,
        remember: bool,
        error: Option<String>,
    },
    /// The library is of an older format (HLIB-002): upgrade it, one way, after a backup.
    Upgrade {
        connection: String,
        password: String,
        backup: PathBuf,
    },
    /// The create-part wizard (HPRT-002): a group, a subtype, the basic data. From a category
    /// with its type, the wizard starts at the basic data.
    CreatePart {
        group: Option<usize>,
        item_type: Option<ItemType>,
        data: NewItem,
        /// The type's starter data as typed (HPRT-002): a wire's cross-section and outside
        /// diameter, a prefabricated cable's fixed length, a ribbon cable's width and height.
        wire: (String, String),
        error: Option<String>,
    },
    /// Import external data (HLIB-013): files, the type and property table, the separators
    /// and ranges, the preview and existing-part handling.
    Import(Box<ImportWizard>),
}

/// The import wizard's state (HLIB-013).
#[derive(Debug)]
pub struct ImportWizard {
    pub step: usize,
    pub data: String,
    pub header: String,
    pub template: String,
    pub item_type: ItemType,
    pub columns: Vec<seized_core::harness_import::Column>,
    /// The keyword and unit of the column being added.
    pub add: (String, String),
    pub settings: seized_core::harness_import::Settings,
    /// Typed: other separator, column range, row range.
    pub other: String,
    pub column_range: String,
    pub row_range: String,
    pub preview: Option<seized_core::harness_import::Read>,
    pub file: Option<seized_core::harness_import::File>,
    pub message: Option<String>,
}

impl Default for ImportWizard {
    fn default() -> Self {
        ImportWizard {
            step: 1,
            data: String::new(),
            header: String::new(),
            template: String::new(),
            item_type: ItemType::Connector,
            columns: Vec::new(),
            add: ("PartNumber".into(), String::new()),
            settings: Default::default(),
            other: String::new(),
            column_range: String::new(),
            row_range: String::new(),
            preview: None,
            file: None,
            message: None,
        }
    }
}

/// The recent libraries, most recent first, and the pinned ones (HLIB-007).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Recent {
    pub entries: Vec<PathBuf>,
    pub pinned: Vec<PathBuf>,
}

fn lines(text: &str) -> Vec<PathBuf> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(PathBuf::from)
        .collect()
}

fn text_of(paths: &[PathBuf]) -> String {
    paths
        .iter()
        .map(|p| p.display().to_string())
        .collect::<Vec<_>>()
        .join("\n")
}

impl Recent {
    /// The list as shown: pinned first, then the others.
    pub fn shown(&self) -> Vec<(PathBuf, bool)> {
        let mut out: Vec<(PathBuf, bool)> = self.pinned.iter().map(|p| (p.clone(), true)).collect();
        out.extend(
            self.entries
                .iter()
                .filter(|p| !self.pinned.contains(p))
                .map(|p| (p.clone(), false)),
        );
        out
    }
}

impl AppState {
    /// The per-version connections directory (HLIB-005).
    pub fn harness_connections_dir(&self) -> PathBuf {
        store::connections_dir(&self.config.root)
    }

    pub fn harness_recent(&self) -> Recent {
        Recent {
            entries: lines(&self.settings.text(RECENT_SETTING)),
            pinned: lines(&self.settings.text(PINNED_SETTING)),
        }
    }

    fn save_harness_recent(&mut self, r: &Recent) -> Result<(), String> {
        self.set_setting(RECENT_SETTING, Value::Text(text_of(&r.entries)))?;
        self.set_setting(PINNED_SETTING, Value::Text(text_of(&r.pinned)))
    }

    /// Pins or unpins recent library `connection` (HLIB-007).
    pub fn toggle_harness_pin(&mut self, connection: &Path) -> Result<(), String> {
        let mut r = self.harness_recent();
        if r.pinned.iter().any(|p| p == connection) {
            r.pinned.retain(|p| p != connection);
        } else {
            r.pinned.push(connection.to_path_buf());
        }
        self.save_harness_recent(&r)
    }

    /// Removes `connection` from the recent list, pinned or not, without asking (HLIB-007).
    pub fn remove_harness_recent(&mut self, connection: &Path) -> Result<(), String> {
        let mut r = self.harness_recent();
        r.entries.retain(|p| p != connection);
        r.pinned.retain(|p| p != connection);
        self.save_harness_recent(&r)
    }

    fn harness_opened(&mut self, opened: store::Opened, connection: PathBuf, name: String) {
        let store::Opened {
            mut db,
            read_only,
            guard,
        } = opened;
        // HLIB-008: a shared library is joined so parts are locked one by one.
        let presence = if store::is_shared(&db) && !read_only {
            self.join_harness_library(&mut db, &connection)
        } else {
            None
        };
        let mut r = self.harness_recent();
        r.entries.retain(|p| p != &connection);
        r.entries.insert(0, connection.clone());
        r.entries.truncate(RECENT_MAX);
        if let Err(e) = self.save_harness_recent(&r) {
            self.report_error(format!("Saving the recent libraries failed: {e}"));
        }
        self.status = if read_only {
            format!(
                "{} {name} ({})",
                self.i18n.tr("Library opened:"),
                self.i18n.tr("read-only: another user has it open")
            )
        } else {
            format!("{} {name}", self.i18n.tr("Library opened:"))
        };
        // HLIB-007: one library is open; opening another closes the current one. Its edits
        // are written through as they are made, so there is nothing left to save.
        self.harness_library = Some(OpenLibrary {
            db,
            connection,
            name,
            read_only,
            _guard: guard,
            _presence: presence,
        });
        self.harness_window
            .get_or_insert_with(LibraryWindow::default);
    }

    /// Creates file library `name` in `folder`, with `password` when not empty, and opens it
    /// (HLIB-006).
    pub fn create_harness_library(
        &mut self,
        folder: &Path,
        name: &str,
        password: &str,
    ) -> Result<PathBuf, String> {
        let name = name.trim();
        if name.is_empty() {
            return Err("The library needs a name".into());
        }
        let stem: String = name
            .chars()
            .map(|c| if "/\\:*?\"<>|".contains(c) { '_' } else { c })
            .collect();
        let file = folder.join(format!("{stem}.{}", seized_store::parts_store::EXTENSION));
        let dir = self.harness_connections_dir();
        let (db, conn) = store::create_file_library(&file, name, password, &dir)?;
        let guard = store::claim(&file)?;
        self.harness_opened(
            store::Opened {
                db,
                read_only: false,
                guard,
            },
            conn.clone(),
            name.to_string(),
        );
        Ok(conn)
    }

    fn remembered_password(&self, connection: &Path) -> String {
        self.settings
            .text(REMEMBERED_SETTING)
            .lines()
            .find_map(|l| {
                l.split_once('\t')
                    .filter(|(p, _)| Path::new(p) == connection)
                    .map(|(_, h)| h.to_string())
            })
            .unwrap_or_default()
    }

    /// Opens the library of connection file `connection` (HLIB-007): `Ok(false)` when it asks
    /// for its password. With `remember`, later opens on this account skip the question
    /// (ADR-0153: the stored hash is remembered, never the password).
    pub fn open_harness_library(
        &mut self,
        connection: &Path,
        password: &str,
        remember: bool,
        upgrade: bool,
    ) -> Result<Opening, String> {
        let c = store::read_connection(connection)?;
        let remembered = self.remembered_password(connection);
        match store::open_library(&c, password, &remembered, upgrade)? {
            Err(store::Gate::Password) => Ok(Opening::Password),
            Err(store::Gate::Upgrade { backup }) => Ok(Opening::Upgrade { backup }),
            Ok(opened) => {
                if remember && matches!(c.location, store::Location::File { .. }) {
                    let hash = store::stored_password(&opened.db);
                    let key = connection.display().to_string();
                    let mut kept: Vec<String> = self
                        .settings
                        .text(REMEMBERED_SETTING)
                        .lines()
                        .filter(|l| l.split_once('\t').is_some_and(|(p, _)| p != key))
                        .map(String::from)
                        .collect();
                    if !hash.is_empty() {
                        kept.push(format!("{key}\t{hash}"));
                    }
                    self.set_setting(REMEMBERED_SETTING, Value::Text(kept.join("\n")))?;
                }
                self.harness_opened(opened, connection.to_path_buf(), c.name);
                Ok(Opening::Opened)
            }
        }
    }

    /// Opens parts database file `file` as the harness library, writing its connection the
    /// first time (HLIB-005, ADR-0153: any parts database is a library).
    pub fn open_harness_library_file(
        &mut self,
        file: &Path,
        password: &str,
    ) -> Result<Opening, String> {
        let name = PartsDb::open(file, true)
            .map_err(|e| format!("{}: {e}", file.display()))?
            .name();
        let dir = self.harness_connections_dir();
        let conn = store::ensure_connection(&dir, file, &name)?;
        self.open_harness_library(&conn, password, false, false)
    }

    fn harness_db(&mut self) -> Result<&mut PartsDb, String> {
        self.harness_library
            .as_mut()
            .map(|l| &mut l.db)
            .ok_or_else(|| "Open a harness library first".to_string())
    }

    /// Joins shared library `db` (HLIB-008): a lease in the library's users folder, held by
    /// the returned presence file while the library is open.
    fn join_harness_library(
        &mut self,
        db: &mut PartsDb,
        connection: &Path,
    ) -> Option<std::fs::File> {
        let file = store::read_connection(connection)
            .ok()
            .and_then(|c| match c.location {
                store::Location::File { path } => Some(path),
                _ => None,
            })?;
        let mut users = file.as_os_str().to_owned();
        users.push(".users");
        let users = PathBuf::from(users);
        std::fs::create_dir_all(&users).ok()?;
        let lease = seized_core::uuid::Uuid::new_v4().to_string();
        let presence = std::fs::File::create(users.join(format!("{lease}.lock"))).ok()?;
        presence.try_lock().ok()?;
        let who = seized_core::command::Holder {
            sign_in: lease.clone(),
            name: self.editor(),
            ..Default::default()
        };
        let joined = db
            .session
            .sink_mut::<seized_store::ProjectDb>()
            .map(|d| d.join(&lease, &who, &users));
        match joined {
            Some(Ok(())) => Some(presence),
            Some(Err(e)) => {
                self.report_error(format!("Shared library: {e}"));
                None
            }
            None => None,
        }
    }

    /// The parts other users of a shared library hold (HLIB-008: blue, read-only here).
    pub fn harness_locked_parts(&mut self) -> Vec<ObjectId> {
        self.harness_library
            .as_mut()
            .and_then(|l| l.db.session.sink_mut::<seized_store::ProjectDb>())
            .filter(|d| d.is_joined())
            .and_then(|d| d.locked_by_others().ok())
            .unwrap_or_default()
    }

    /// Opens part `id` in the part editor (HLIB-008): on a shared library it is locked for
    /// this user, the previous one released; held by another user it opens read-only.
    pub fn open_harness_part(&mut self, id: ObjectId) -> Result<(), String> {
        let mut message = None;
        if let Some(db) = self
            .harness_library
            .as_mut()
            .and_then(|l| l.db.session.sink_mut::<seized_store::ProjectDb>())
            .filter(|d| d.is_joined())
        {
            db.release_all_but(&[]).map_err(|e| e.to_string())?;
            match db.lock(&[id]) {
                Ok(()) => {}
                Err(seized_core::command::SinkError::Conflict(c)) => {
                    message = Some(format!("{c}: the part is open for viewing only"));
                }
                Err(seized_core::command::SinkError::Storage(e)) => return Err(e),
            }
        }
        if let Some(w) = &mut self.harness_window {
            w.part = Some(id);
            w.fields.clear();
            w.message = message;
        }
        Ok(())
    }

    /// The open library's category tree.
    pub fn harness_categories(&self) -> Vec<Category> {
        self.harness_library
            .as_ref()
            .map(|l| hl::categories(&l.db.session.doc))
            .unwrap_or_default()
    }

    /// Adds category `name` holding `item_type` below `parent` (HLIB-005).
    pub fn add_harness_category(
        &mut self,
        parent: &[String],
        name: &str,
        item_type: ItemType,
    ) -> Result<(), String> {
        let cats = hl::add_category(&self.harness_categories(), parent, name, item_type)?;
        let db = self.harness_db()?;
        let set = Change::set(
            db.root,
            hl::CATEGORIES_KEY,
            Value::Text(hl::categories_text(&cats)),
        );
        db.session
            .commit("New category", vec![set])
            .map(drop)
            .map_err(|e| e.to_string())
    }

    /// Renames category `path` to `name`, merging it into a sibling of that name (T10.1); its
    /// parts follow.
    pub fn rename_harness_category(&mut self, path: &[String], name: &str) -> Result<(), String> {
        let hl::Renamed { tree: cats, moves } =
            hl::rename_category(&self.harness_categories(), path, name)?;
        let db = self.harness_db()?;
        let mut changes = vec![Change::set(
            db.root,
            hl::CATEGORIES_KEY,
            Value::Text(hl::categories_text(&cats)),
        )];
        for o in db.session.doc.of_class(seized_core::parts::CLASS) {
            if let Some((_, to)) = moves
                .iter()
                .find(|(from, _)| from == o.text(hl::CATEGORY_KEY))
            {
                changes.push(Change::set(o.id, hl::CATEGORY_KEY, Value::Text(to.clone())));
            }
        }
        db.session
            .commit("Rename category", changes)
            .map(drop)
            .map_err(|e| e.to_string())
    }

    /// Puts part `part` into category `key`; refused for a category of another item type
    /// (HLIB-005).
    pub fn assign_harness_category(&mut self, part: ObjectId, key: &str) -> Result<(), String> {
        let db = self.harness_db()?;
        let set = Change::set(part, hl::CATEGORY_KEY, Value::Text(key.to_string()));
        db.session
            .commit("Assign category", vec![set])
            .map(drop)
            .map_err(|e| e.to_string())
    }

    /// The parts of item type `t` in no category, with their labels, by part number;
    /// unsupported parts are never offered (ADR-0153).
    pub fn harness_uncategorized(&self, t: Option<ItemType>) -> Vec<(ObjectId, String)> {
        let (Some(l), Some(t)) = (&self.harness_library, t) else {
            return Vec::new();
        };
        let mut out: Vec<(ObjectId, String)> =
            l.db.session
                .doc
                .of_class(seized_core::parts::CLASS)
                .filter(|o| o.text(hl::CATEGORY_KEY).is_empty() && hl::item_type(o) == Some(t))
                .map(|o| (o.id, seized_core::parts::Part(o).label()))
                .collect();
        out.sort_by(|a, b| a.1.cmp(&b.1));
        out
    }

    /// Creates harness item `t` with `data` (HPRT-002); a category typed that does not exist
    /// yet comes into existence at the top, holding `t` (HPRT-004). One commit: refused as a
    /// whole without the mandatory data.
    pub fn create_harness_item(&mut self, t: ItemType, data: &NewItem) -> Result<ObjectId, String> {
        // HLIB-072: a special component made without a size takes its type's default.
        let mut data = data.clone();
        if let Some(key) = seized_core::harness_special::size_setting(t)
            && !data
                .starters
                .iter()
                .any(|(k, _)| k == seized_core::harness_special::SIZE_KEY)
        {
            data.starters.push((
                seized_core::harness_special::SIZE_KEY.to_string(),
                Value::Quantity(seized_core::units::Quantity::in_base(
                    seized_core::units::UnitGroup::Length,
                    self.settings.dec(key),
                )),
            ));
        }
        let key = data.category.trim().to_string();
        let mut cats = self.harness_categories();
        let db = self.harness_db()?;
        let mut changes = Vec::new();
        if !key.is_empty() && !cats.iter().any(|c| c.key() == key) {
            cats = hl::add_category(&cats, &[], &key, t)?;
            changes.push(Change::set(
                db.root,
                hl::CATEGORIES_KEY,
                Value::Text(hl::categories_text(&cats)),
            ));
        }
        let (id, insert) = hp::new_item(&db.session.doc, db.root, t, &data)?;
        // HLIB-012: a new part is a draft until saved.
        let insert = match insert {
            Change::Insert(mut o) => {
                o.props.insert_raw(
                    seized_core::harness_library_ops::DRAFT_KEY,
                    0,
                    Value::Bool(true),
                );
                Change::Insert(o)
            }
            other => other,
        };
        changes.push(insert);
        db.session
            .commit("New part", changes)
            .map_err(|e| e.to_string())?;
        Ok(id)
    }

    /// Part `part`'s value of `key` as text, the way the editor shows it.
    pub fn harness_text(&self, part: ObjectId, key: &str) -> String {
        let fmt = self.display_format();
        self.harness_library
            .as_ref()
            .and_then(|l| l.db.session.doc.get(part))
            .and_then(|o| o.get(key))
            .map(|v| v.display(&fmt))
            .unwrap_or_default()
    }

    /// Sets part `part`'s `key` from `text`, typed as the property's type; refused when the
    /// part's checks fail (ADR-0154: mandatory data).
    pub fn set_harness_text(
        &mut self,
        part: ObjectId,
        key: &str,
        text: &str,
    ) -> Result<(), String> {
        let lang = self.lang.clone();
        let db = self.harness_db()?;
        let o = db.session.doc.get(part).ok_or("No such part or pin")?;
        // The session's registry: built-in definitions and the library's own user-defined
        // properties (HLIB-022).
        let def = db
            .session
            .registry
            .get(&o.class, key)
            .cloned()
            .ok_or_else(|| format!("{key} is not a property of {}", o.class))?;
        if def.read_only {
            return Err(format!("{} cannot be edited", def.name));
        }
        if o.class == seized_core::parts::CLASS {
            seized_core::harness_special::check_set(o, key)?;
        }
        let value = seized_core::props::parse_value(&def, text, o.get(key), &lang)
            .map_err(|e| format!("{}: {e}", def.name))?;
        // HLIB-027: obsolete and discontinued go together; cleared, the status before.
        // HLIB-028: a wire's two colours are its colour and stripe.
        let wire = hl::item_type(o) == Some(ItemType::Wire);
        let changes = match (key, &value) {
            ("part.color", Some(v)) if wire => pn::set_wire_color(o, v),
            (hp::STATUS_KEY, Some(Value::Text(t))) => match hp::Status::from_key(t) {
                Some(s) => hp::set_status(o, s),
                None => vec![Change::set(part, key, Value::Text(t.clone()))],
            },
            (seized_core::parts::DISCONTINUED_KEY, Some(Value::Bool(on))) => {
                hp::set_discontinued(o, *on)
            }
            _ => vec![Change::SetProp {
                id: part,
                key: key.to_string(),
                slot: 0,
                value,
            }],
        };
        db.session
            .commit(&def.name, changes)
            .map(drop)
            .map_err(|e| e.to_string())
    }

    /// Wire or cable `part`'s minimum bending radius typed in mm (HLIB-028), stored as its
    /// factor `factor_key` over the outside diameter.
    pub fn set_harness_bending_radius(
        &mut self,
        part: ObjectId,
        factor_key: &str,
        text: &str,
    ) -> Result<(), String> {
        let r: f64 = text
            .trim()
            .trim_end_matches("mm")
            .trim()
            .replace(',', ".")
            .parse()
            .map_err(|_| format!("'{}' is no length in mm", text.trim()))?;
        let db = self.harness_db()?;
        let o = db.session.doc.get(part).ok_or("No such part")?;
        let c = pn::set_bending_radius(o, factor_key, r)?;
        db.session
            .commit("Bending radius", vec![c])
            .map(drop)
            .map_err(|e| e.to_string())
    }

    /// Sets wire `part`'s cross-section from `text` (HPRT-019): an area such as `2.5 mm²`, or a
    /// gauge such as `AWG 10` or `4/0`, stored as its area.
    pub fn set_wire_cross_section(&mut self, part: ObjectId, text: &str) -> Result<(), String> {
        let t = text.trim();
        let is_awg = t.to_lowercase().starts_with("awg") || t.contains('/');
        if is_awg {
            let n = pn::parse_awg(t).ok_or_else(|| format!("'{t}' is not an AWG size"))?;
            let mm2 = pn::awg(n).1;
            return self.set_harness_text(part, pn::CROSS_SECTION_KEY, &format!("{mm2:.3} mm²"));
        }
        self.set_harness_text(part, pn::CROSS_SECTION_KEY, t)
    }

    /// Applies `f` to the open library's document, as one commit named `what`.
    pub fn harness_commit(
        &mut self,
        what: &str,
        f: impl FnOnce(&seized_core::object::Document) -> Result<Vec<Change>, String>,
    ) -> Result<(), String> {
        let db = self.harness_db()?;
        let changes = f(&db.session.doc)?;
        db.session
            .commit(what, changes)
            .map(drop)
            .map_err(|e| e.to_string())
    }

    /// Imports `data` read with the wizard's `columns` and `settings` into the open library
    /// (HLIB-013), one commit.
    pub fn import_harness_data(
        &mut self,
        data: &seized_core::harness_import::File,
        columns: &[seized_core::harness_import::Column],
        settings: &seized_core::harness_import::Settings,
    ) -> Result<seized_store::harness_library::Imported, String> {
        use seized_core::harness_import as hi;
        let read = hi::read_with(data, columns, settings)?;
        let db = self.harness_db()?;
        let (changes, counts) = hi::apply(&db.session.doc, db.root, &read, settings.existing)?;
        if !changes.is_empty() {
            db.session
                .commit("Import external data", changes)
                .map_err(|e| e.to_string())?;
        }
        Ok(seized_store::harness_library::Imported {
            counts,
            rejected: read.rejected,
        })
    }

    /// Adds an external number to part `part` (HPRT-004).
    pub fn add_harness_number(
        &mut self,
        part: ObjectId,
        kind: hp::NumberType,
        company: &str,
        number: &str,
    ) -> Result<(), String> {
        let db = self.harness_db()?;
        let (_, c) = hp::new_external_number(part, kind, company, number);
        db.session
            .commit("External number", vec![c])
            .map(drop)
            .map_err(|e| e.to_string())
    }

    /// Removes external number row `row`.
    pub fn remove_harness_number(&mut self, row: ObjectId) -> Result<(), String> {
        let db = self.harness_db()?;
        db.session
            .commit("External number", vec![Change::Remove(row)])
            .map(drop)
            .map_err(|e| e.to_string())
    }

    /// The parts of category `key`, by part number.
    pub fn harness_category_parts(&self, key: &str) -> Vec<ObjectId> {
        let Some(l) = &self.harness_library else {
            return Vec::new();
        };
        let mut out: Vec<&seized_core::object::Object> =
            l.db.session
                .doc
                .of_class(seized_core::parts::CLASS)
                .filter(|o| o.text(hl::CATEGORY_KEY) == key)
                .collect();
        out.sort_by(|a, b| {
            a.text(seized_core::parts::NUMBER_KEY)
                .cmp(b.text(seized_core::parts::NUMBER_KEY))
        });
        out.into_iter().map(|o| o.id).collect()
    }
}

/// A change the window asks of the state once its frame is drawn.
pub(crate) type Ask = Box<dyn FnOnce(&mut AppState) -> Result<(), String>>;

/// The library editor window, the New and Connect dialogs.
pub fn window(state: &mut AppState, ctx: &egui::Context) {
    dialog(state, ctx);
    let Some(mut w) = state.harness_window.take() else {
        return;
    };
    w.locked = state.harness_locked_parts();
    let i = state.i18n.clone();
    let title = match &state.harness_library {
        Some(l) if l.read_only => format!(
            "{} – {} ({})",
            i.tr("Harness library"),
            l.name,
            i.tr("read-only")
        ),
        Some(l) => format!("{} – {}", i.tr("Harness library"), l.name),
        None => i.tr("Harness library").to_string(),
    };
    let mut open = true;
    let mut ask: Option<Ask> = None;
    egui::Window::new(title)
        .id(egui::Id::unique("harness_library"))
        .open(&mut open)
        .default_width(640.0)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                // HLIB-073: the plug-ins that target the library editor.
                crate::plugins::module_menu(state, ui, &i, "library");
                if ui.button(i.tr("New library…")).clicked() {
                    state.harness_dialog = Some(new_dialog(state));
                }
                if ui.button(i.tr("Connect to library…")).clicked() {
                    state.harness_dialog = Some(Dialog::Connect {
                        connection: String::new(),
                        password: String::new(),
                        remember: false,
                        error: None,
                    });
                }
                ui.menu_button(i.tr("Recent libraries"), |ui| {
                    for (path, pinned) in state.harness_recent().shown() {
                        let label = path
                            .file_stem()
                            .map(|s| s.to_string_lossy().into_owned())
                            .unwrap_or_default();
                        ui.horizontal(|ui| {
                            if ui
                                .button(&label)
                                .on_hover_text(path.display().to_string())
                                .clicked()
                            {
                                let p = path.clone();
                                ask = Some(Box::new(move |s: &mut AppState| connect(s, &p)));
                                ui.close();
                            }
                            let pin = if pinned { i.tr("Unpin") } else { i.tr("Pin") };
                            if ui.small_button(pin).clicked() {
                                let p = path.clone();
                                ask = Some(Box::new(move |s: &mut AppState| {
                                    s.toggle_harness_pin(&p)
                                }));
                            }
                            // HLIB-007: Delete removes the entry without asking.
                            if ui.small_button(i.tr("Delete")).clicked() {
                                let p = path.clone();
                                ask = Some(Box::new(move |s: &mut AppState| {
                                    s.remove_harness_recent(&p)
                                }));
                            }
                        });
                    }
                });
            });
            ui.separator();
            let Some(lib) = &state.harness_library else {
                ui.label(i.tr("No library is open."));
                return;
            };
            ui.label(format!(
                "{} {}",
                i.tr("Connection"),
                lib.connection.display()
            ));
            let cats = state.harness_categories();
            ui.columns(2, |cols| {
                egui::ScrollArea::vertical()
                    .id_salt("harness_categories")
                    .show(&mut cols[0], |ui| {
                        for c in &cats {
                            let indent = (c.path.len() - 1) as f32 * 14.0;
                            ui.horizontal(|ui| {
                                ui.add_space(indent);
                                let on = w.category.as_deref() == Some(c.key().as_str());
                                if ui
                                    .selectable_label(
                                        on,
                                        format!("{} ({})", c.name(), i.tr(c.item_type.label())),
                                    )
                                    .clicked()
                                {
                                    w.category = Some(c.key());
                                    w.rename = None;
                                }
                            });
                        }
                    });
                let ui = &mut cols[1];
                // A running query, quick search or Where used shows its results until Stop
                // (HLIB-036, HLIB-037).
                if let Some(results) = w.results.clone() {
                    crate::harness_library_view_ui::parts_list(
                        state, ui, &i, &mut w, results, None, &mut ask,
                    );
                } else if let Some(key) = w.category.clone() {
                    let t = cats.iter().find(|c| c.key() == key).map(|c| c.item_type);
                    if t.is_some() {
                        let all = state.harness_category_parts(&key);
                        crate::harness_library_view_ui::parts_list(
                            state, ui, &i, &mut w, all, t, &mut ask,
                        );
                    }
                    // Parts of the category's type in no category yet, to add (HLIB-005).
                    let loose = state.harness_uncategorized(t);
                    if !loose.is_empty() {
                        ui.separator();
                        ui.label(i.tr("Parts in no category"));
                        for (id, label) in loose {
                            ui.horizontal(|ui| {
                                ui.label(&label);
                                if ui.small_button(i.tr("Add")).clicked() {
                                    let k = key.clone();
                                    ask = Some(Box::new(move |s: &mut AppState| {
                                        s.assign_harness_category(id, &k)
                                    }));
                                }
                            });
                        }
                    }
                }
            });
            ui.separator();
            crate::harness_query_ui::panel(state, ui, &i, &mut w, &mut ask);
            ui.separator();
            crate::harness_library_view_ui::tools(state, ui, &i, &mut w, &mut ask);
            if let Ok(doc) = state.library_doc() {
                let mut asks = Vec::new();
                crate::style_ui::library_panel(ui, &i, doc, &mut w.styles, &mut asks);
                if let Some(a) = asks.pop() {
                    ask = Some(a);
                }
            }
            crate::harness_library_view_ui::exchange(state, ui, &i, &mut w, &mut ask);
            crate::harness_part_extras_ui::lists(state, ui, &i, &mut w, &mut ask);
            ui.separator();
            ui.horizontal(|ui| {
                if ui.button(i.tr("Import external data…")).clicked() {
                    state.harness_dialog = Some(Dialog::Import(Box::default()));
                }
                // HLIB-022: the library's own user-defined properties.
                if ui.button(i.tr("User-defined properties…")).clicked() {
                    ask = Some(Box::new(|s: &mut AppState| {
                        s.open_user_properties(crate::property_panel::GridDoc::Library)
                    }));
                }
                if ui.button(i.tr("New part…")).clicked() {
                    // HPRT-002: in a category with its type the wizard starts at the data.
                    let in_cat = w
                        .category
                        .as_ref()
                        .and_then(|k| cats.iter().find(|c| &c.key() == k));
                    state.harness_dialog = Some(Dialog::CreatePart {
                        group: None,
                        item_type: in_cat.map(|c| c.item_type),
                        data: NewItem {
                            category: in_cat.map(Category::key).unwrap_or_default(),
                            ..NewItem::default()
                        },
                        wire: Default::default(),
                        error: None,
                    });
                }
                if ui.button(i.tr("New category…")).clicked() {
                    let item_type = w
                        .category
                        .as_ref()
                        .and_then(|k| cats.iter().find(|c| &c.key() == k))
                        .map_or(ItemType::Connector, |c| c.item_type);
                    w.new_category = Some(NewCategory {
                        name: String::new(),
                        item_type,
                        below: w.category.is_some(),
                    });
                }
                if w.category.is_some() && ui.button(i.tr("Rename category…")).clicked() {
                    w.rename = w
                        .category
                        .as_ref()
                        .and_then(|k| cats.iter().find(|c| &c.key() == k))
                        .map(|c| c.name().to_string());
                }
            });
            if let Some(n) = &mut w.new_category {
                ui.horizontal(|ui| {
                    ui.label(i.tr("Name"));
                    ui.text_edit_singleline(&mut n.name);
                    egui::ComboBox::from_id_salt("harness_category_type")
                        .selected_text(i.tr(n.item_type.label()))
                        .show_ui(ui, |ui| {
                            for t in ItemType::ALL {
                                ui.selectable_value(&mut n.item_type, *t, i.tr(t.label()));
                            }
                        });
                    if w.category.is_some() {
                        ui.checkbox(&mut n.below, i.tr("Below the selected category"));
                    }
                    if ui.button(i.tr("Add")).clicked() {
                        let parent: Vec<String> = match (&w.category, n.below) {
                            (Some(k), true) => k.split('/').map(String::from).collect(),
                            _ => Vec::new(),
                        };
                        let (name, t) = (n.name.clone(), n.item_type);
                        ask = Some(Box::new(move |s: &mut AppState| {
                            s.add_harness_category(&parent, &name, t)
                        }));
                    }
                });
            }
            if let (Some(name), Some(key)) = (&mut w.rename, w.category.clone()) {
                ui.horizontal(|ui| {
                    ui.label(i.tr("New name"));
                    ui.text_edit_singleline(name);
                    if ui.button(i.tr("Rename")).clicked() {
                        let path: Vec<String> = key.split('/').map(String::from).collect();
                        let n = name.clone();
                        ask = Some(Box::new(move |s: &mut AppState| {
                            s.rename_harness_category(&path, &n)
                        }));
                    }
                });
            }
            if let Some(m) = &w.message {
                ui.colored_label(ui.visuals().error_fg_color, m);
            }
            if let Some(part) = w.part {
                ui.separator();
                if let Some(f) = part_editor(state, ui, &i, &mut w, part) {
                    ask = Some(f);
                }
                crate::harness_cable_ui::sections(state, ui, &i, &mut w, part, &mut ask);
                crate::harness_part_extras_ui::sections(state, ui, &i, &mut w, part, &mut ask);
            }
        });
    if let Some(f) = ask {
        match f(state) {
            Ok(()) => {
                w.message = None;
                w.new_category = None;
                if w.rename.take().is_some() {
                    w.category = None;
                }
            }
            Err(e) => w.message = Some(e),
        }
    }
    if open {
        state.harness_window = Some(w);
    }
}

fn new_dialog(state: &AppState) -> Dialog {
    Dialog::New {
        folder: state.projects_dir.display().to_string(),
        name: String::new(),
        password: String::new(),
        repeat: String::new(),
        error: None,
    }
}

/// Opens a recent library, asking for its password when it has one.
fn connect(state: &mut AppState, connection: &Path) -> Result<(), String> {
    let o = state.open_harness_library(connection, "", false, false)?;
    ask_after(state, &connection.display().to_string(), "", o);
    Ok(())
}

/// What follows an opening that did not open (HLIB-002, HLIB-007): the password dialog, or
/// the upgrade dialog.
pub(crate) fn ask_after(state: &mut AppState, connection: &str, password: &str, o: Opening) {
    state.harness_dialog = match o {
        Opening::Opened => return,
        Opening::Password => Some(Dialog::Connect {
            connection: connection.to_string(),
            password: String::new(),
            remember: false,
            error: None,
        }),
        Opening::Upgrade { backup } => Some(Dialog::Upgrade {
            connection: connection.to_string(),
            password: password.to_string(),
            backup,
        }),
    };
}

fn dialog(state: &mut AppState, ctx: &egui::Context) {
    let Some(mut d) = state.harness_dialog.take() else {
        return;
    };
    let i = state.i18n.clone();
    let mut open = true;
    let mut done = false;
    let mut upgrade: Option<(String, String, PathBuf)> = None;
    // HLIB-002: the upgrade asks first and names its backup.
    if let Dialog::Upgrade {
        connection,
        password,
        backup,
    } = &d
    {
        egui::Window::new(i.tr("Upgrade library"))
            .id(egui::Id::unique("harness_library_upgrade"))
            .open(&mut open)
            .collapsible(false)
            .show(ctx, |ui| {
                ui.label(i.tr("The library was written by an older version. Opening it upgrades it; the upgrade cannot be undone and must not be interrupted, and older versions cannot open it afterwards."));
                ui.label(format!("{} {}", i.tr("A backup is written to"), backup.display()));
                ui.horizontal(|ui| {
                    if ui.button(i.tr("Back up and upgrade")).clicked() {
                        let (c, p) = (PathBuf::from(connection), password.clone());
                        match state.open_harness_library(&c, &p, false, true) {
                            Ok(_) => done = true,
                            Err(e) => state.report_error(e),
                        }
                    }
                    if ui.button(i.tr("Cancel")).clicked() {
                        done = true;
                    }
                });
            });
    }
    match &mut d {
        Dialog::Upgrade { .. } => {}
        Dialog::New {
            folder,
            name,
            password,
            repeat,
            error,
        } => {
            egui::Window::new(i.tr("New library"))
                .open(&mut open)
                .show(ctx, |ui| {
                    egui::Grid::new("harness_new").show(ui, |ui| {
                        ui.label(i.tr("Storage folder"));
                        ui.text_edit_singleline(folder);
                        ui.end_row();
                        ui.label(i.tr("Library name"));
                        ui.text_edit_singleline(name);
                        ui.end_row();
                        ui.label(i.tr("Password (optional)"));
                        ui.add(egui::TextEdit::singleline(password).password(true));
                        ui.end_row();
                        ui.label(i.tr("Repeat password"));
                        ui.add(egui::TextEdit::singleline(repeat).password(true));
                        ui.end_row();
                    });
                    // ADR-0153: the password is a gate, not encryption.
                    ui.label(i.tr(
                        "The password keeps the library from being opened here without it; it does not encrypt the file.",
                    ));
                    if let Some(e) = error {
                        ui.colored_label(ui.visuals().error_fg_color, e.as_str());
                    }
                    if ui.button(i.tr("Create")).clicked() {
                        let r = if password != repeat {
                            Err("The passwords differ".to_string())
                        } else {
                            state
                                .create_harness_library(Path::new(folder.trim()), name, password)
                                .map(drop)
                        };
                        match r {
                            Ok(()) => done = true,
                            Err(e) => *error = Some(e),
                        }
                    }
                });
        }
        Dialog::CreatePart { .. } => {}
        Dialog::Import(wz) => {
            egui::Window::new(i.tr("Import external data"))
                .open(&mut open)
                .default_width(640.0)
                .show(ctx, |ui| {
                    if import_wizard(state, ui, &i, wz) {
                        done = true;
                    }
                });
        }
        Dialog::Connect {
            connection,
            password,
            remember,
            error,
        } => {
            egui::Window::new(i.tr("Connect to library"))
                .open(&mut open)
                .show(ctx, |ui| {
                    ui.label(i.tr("Connection"));
                    egui::ComboBox::from_id_salt("harness_connections")
                        .width(420.0)
                        .selected_text(connection.as_str())
                        .show_ui(ui, |ui| {
                            for (path, c) in store::connections(&state.harness_connections_dir()) {
                                let p = path.display().to_string();
                                ui.selectable_value(connection, p, c.name);
                            }
                        });
                    ui.horizontal(|ui| {
                        ui.label(i.tr("or connection or library file"));
                        ui.text_edit_singleline(connection);
                    });
                    ui.horizontal(|ui| {
                        ui.label(i.tr("Password"));
                        ui.add(egui::TextEdit::singleline(password).password(true));
                        ui.checkbox(remember, i.tr("Remember password"));
                    });
                    if let Some(e) = error {
                        ui.colored_label(ui.visuals().error_fg_color, e.as_str());
                    }
                    if ui.button(i.tr("Open")).clicked() {
                        let p = PathBuf::from(connection.trim());
                        let r = if p
                            .extension()
                            .is_some_and(|x| x == seized_store::parts_store::EXTENSION)
                        {
                            state.open_harness_library_file(&p, password)
                        } else {
                            state.open_harness_library(&p, password, *remember, false)
                        };
                        match r {
                            Ok(Opening::Opened) => done = true,
                            Ok(Opening::Password) => {
                                *error = Some(i.tr("The library needs its password").to_string())
                            }
                            Ok(Opening::Upgrade { backup }) => {
                                upgrade = Some((connection.clone(), password.clone(), backup));
                                done = true;
                            }
                            Err(e) => *error = Some(e),
                        }
                    }
                });
        }
    }
    if let Dialog::CreatePart {
        group,
        item_type,
        data,
        wire,
        error,
    } = &mut d
    {
        egui::Window::new(i.tr("New part"))
            .open(&mut open)
            .show(ctx, |ui| match (*group, *item_type) {
                (_, Some(t)) => {
                    ui.label(format!("{}: {}", i.tr("Part type"), i.tr(t.label())));
                    egui::Grid::new("harness_new_part").show(ui, |ui| {
                        ui.label(i.tr("Part number"));
                        ui.text_edit_singleline(&mut data.number);
                        ui.end_row();
                        ui.label(i.tr("Variant"));
                        ui.text_edit_singleline(&mut data.variant);
                        ui.end_row();
                        ui.label(i.tr("Category"));
                        egui::ComboBox::from_id_salt("harness_new_part_category")
                            .selected_text(data.category.as_str())
                            .show_ui(ui, |ui| {
                                for c in state
                                    .harness_categories()
                                    .into_iter()
                                    .filter(|c| c.item_type == t)
                                {
                                    ui.selectable_value(&mut data.category, c.key(), c.key());
                                }
                            });
                        ui.end_row();
                        // HPRT-004: a category or family comes into existence when typed.
                        ui.label(i.tr("or a new category"));
                        ui.text_edit_singleline(&mut data.category);
                        ui.end_row();
                        ui.label(i.tr("Family"));
                        ui.text_edit_singleline(&mut data.family);
                        ui.end_row();
                        // HPRT-002: the type's starter properties (HPRT-023, HPRT-024: the
                        // prefabricated cable's fixed length and the ribbon cable's size are
                        // mandatory).
                        for (k, label) in starter_labels(t).iter().enumerate() {
                            ui.label(i.tr(label));
                            ui.text_edit_singleline(if k == 0 { &mut wire.0 } else { &mut wire.1 });
                            ui.end_row();
                        }
                    });
                    if let Some(e) = error {
                        ui.colored_label(ui.visuals().error_fg_color, e.as_str());
                    }
                    ui.horizontal(|ui| {
                        if ui.button(i.tr("Back")).clicked() {
                            *item_type = None;
                        }
                        if ui.button(i.tr("Finish")).clicked() {
                            let made = starters(&wire.0, &wire.1, t).and_then(|starters| {
                                let item = NewItem {
                                    starters,
                                    ..data.clone()
                                };
                                state.create_harness_item(t, &item)
                            });
                            match made {
                                Ok(id) => {
                                    let w = state
                                        .harness_window
                                        .get_or_insert_with(LibraryWindow::default);
                                    w.part = Some(id);
                                    w.category = Some(data.category.trim().to_string());
                                    w.fields.clear();
                                    done = true;
                                }
                                Err(e) => *error = Some(e),
                            }
                        }
                    });
                }
                (Some(g), None) => {
                    ui.label(i.tr("Choose the subtype"));
                    for t in hp::GROUPS[g].1 {
                        if ui.button(i.tr(t.label())).clicked() {
                            *item_type = Some(*t);
                        }
                    }
                    if ui.button(i.tr("Back")).clicked() {
                        *group = None;
                    }
                }
                (None, None) => {
                    ui.label(i.tr("Choose the part type"));
                    for (k, (name, types)) in hp::GROUPS.iter().enumerate() {
                        if ui.button(i.tr(name)).clicked() {
                            if types.len() == 1 {
                                *item_type = Some(types[0]);
                            } else {
                                *group = Some(k);
                            }
                        }
                    }
                }
            });
    }
    if let Some((connection, password, backup)) = upgrade {
        state.harness_dialog = Some(Dialog::Upgrade {
            connection,
            password,
            backup,
        });
        return;
    }
    if open && !done {
        state.harness_dialog = Some(d);
    }
}

/// The part editor (HPRT-001, HPRT-004, HPRT-005): the sections its type offers. Fields are
/// committed when they lose focus; a refused change shows its reason.
fn part_editor(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    w: &mut LibraryWindow,
    part: ObjectId,
) -> Option<Ask> {
    let lib = state.harness_library.as_ref()?;
    let doc = &lib.db.session.doc;
    let o = doc.get(part)?;
    let Some(t) = hl::item_type(o) else {
        ui.label(i.tr("The harness library does not support this part: it is read-only."));
        return None;
    };
    let sec = hp::sections(t);
    let mut ask: Option<Ask> = None;
    ui.heading(format!(
        "{} – {}",
        seized_core::parts::Part(o).label(),
        i.tr(t.label())
    ));
    // The windows the type has (HPRT-001); the windows themselves come with T10.21 and T10.24.
    let avail = |a: hp::Avail| match a {
        hp::Avail::None => i.tr("none"),
        hp::Avail::Optional => i.tr("optional"),
        hp::Avail::Required => i.tr("always"),
    };
    ui.label(format!(
        "{} {} · {} {}",
        i.tr("3D window:"),
        avail(sec.window_3d),
        i.tr("2D window:"),
        avail(sec.window_2d)
    ));
    let field = |ui: &mut egui::Ui, w: &mut LibraryWindow, label: &str, key: &str| -> Option<Ask> {
        ui.label(i.tr(label));
        let shown = state.harness_text(part, key);
        let text = w.fields.entry(key.to_string()).or_insert(shown.clone());
        let r = ui.text_edit_singleline(text);
        ui.end_row();
        if r.lost_focus() && *text != shown {
            let (k, v) = (key.to_string(), text.clone());
            return Some(Box::new(move |s: &mut AppState| {
                s.set_harness_text(part, &k, &v)
            }));
        }
        None
    };
    egui::CollapsingHeader::new(i.tr("Global properties"))
        .default_open(true)
        .show(ui, |ui| {
            egui::Grid::new("harness_global").show(ui, |ui| {
                if let Some(a) = field(ui, w, "Category", hl::CATEGORY_KEY) {
                    ask = Some(a);
                }
                if let Some(a) = field(ui, w, "Family", "part.family") {
                    ask = Some(a);
                }
                if let Some(a) = field(ui, w, "ERP number", "part.erp_pdm_number_n") {
                    ask = Some(a);
                }
                ui.label(i.tr("Part status"));
                let current = hp::status(o);
                egui::ComboBox::from_id_salt("harness_status")
                    .selected_text(i.tr(current.label()))
                    .show_ui(ui, |ui| {
                        for st in hp::Status::ALL {
                            if ui
                                .selectable_label(*st == current, i.tr(st.label()))
                                .clicked()
                                && *st != current
                            {
                                let key = st.key().to_string();
                                ask = Some(Box::new(move |s: &mut AppState| {
                                    s.set_harness_text(part, hp::STATUS_KEY, &key)
                                }));
                            }
                        }
                    });
                ui.end_row();
            });
            ui.label(i.tr("External numbers"));
            egui::Grid::new("harness_numbers").show(ui, |ui| {
                for n in hp::external_numbers(doc, part) {
                    ui.label(i.tr(n.kind.label()));
                    ui.label(&n.company);
                    ui.label(&n.number);
                    if ui.small_button(i.tr("Delete")).clicked() {
                        ask = Some(Box::new(move |s: &mut AppState| {
                            s.remove_harness_number(n.id)
                        }));
                    }
                    ui.end_row();
                }
                let (kind, company, number) = &mut w.new_number;
                egui::ComboBox::from_id_salt("harness_number_type")
                    .selected_text(i.tr(kind.label()))
                    .show_ui(ui, |ui| {
                        for k in hp::NumberType::ALL {
                            ui.selectable_value(kind, *k, i.tr(k.label()));
                        }
                    });
                ui.text_edit_singleline(company);
                ui.text_edit_singleline(number);
                if ui.small_button(i.tr("Add")).clicked() {
                    let (k, c, n) = (*kind, company.clone(), number.clone());
                    ask = Some(Box::new(move |s: &mut AppState| {
                        s.add_harness_number(part, k, &c, &n)
                    }));
                }
                ui.end_row();
            });
        });
    if sec.manufacturing {
        egui::CollapsingHeader::new(i.tr("Manufacturing"))
            .default_open(true)
            .show(ui, |ui| {
                let mut bom = hp::in_bill_of_materials(o);
                if ui
                    .checkbox(&mut bom, i.tr("Use in bill of materials"))
                    .changed()
                {
                    let v = if bom { "false" } else { "true" };
                    ask = Some(Box::new(move |s: &mut AppState| {
                        s.set_harness_text(part, "part.suppress_in_bill_of_materials", v)
                    }));
                }
                egui::Grid::new("harness_manufacturing").show(ui, |ui| {
                    if let Some(a) = field(ui, w, "Cost per item", hp::COST_KEY) {
                        ask = Some(a);
                    }
                    if let Some(a) = field(ui, w, "Cost currency", hp::CURRENCY_KEY) {
                        ask = Some(a);
                    }
                    if let Some(a) = field(ui, w, "Weight per item", "part.weight_part") {
                        ask = Some(a);
                    }
                    if let Some(a) = field(ui, w, "Lead time (days)", hp::LEAD_TIME_KEY) {
                        ask = Some(a);
                    }
                    if let Some(a) = field(ui, w, "Temperature min", "part.temperature_min") {
                        ask = Some(a);
                    }
                    if let Some(a) = field(ui, w, "Temperature max", "part.temperature_max") {
                        ask = Some(a);
                    }
                    if let Some(a) = field(ui, w, "Product color", "part.color") {
                        ask = Some(a);
                    }
                    if let Some(a) =
                        field(ui, w, "Quantity per packaging", "part.quantity_packaging")
                    {
                        ask = Some(a);
                    }
                });
            });
    }
    egui::CollapsingHeader::new(i.tr("Attributes"))
        .default_open(true)
        .show(ui, |ui| {
            egui::Grid::new("harness_attributes").show(ui, |ui| {
                if let Some(a) = field(ui, w, "Creator", seized_core::parts::CREATOR_KEY) {
                    ask = Some(a);
                }
                if let Some(a) = field(ui, w, "Version", "part.version") {
                    ask = Some(a);
                }
                // HPRT-005: the dates are the system's.
                for (label, key) in [
                    ("Created", seized_core::parts::CREATED_KEY),
                    ("Last change", seized_core::parts::MODIFIED_KEY),
                ] {
                    ui.label(i.tr(label));
                    ui.label(state.harness_text(part, key));
                    ui.end_row();
                }
            });
        });
    if sec.special || sec.pins {
        egui::CollapsingHeader::new(format!(
            "{} ({})",
            i.tr("Type-specific properties"),
            i.tr(t.label())
        ))
        .default_open(true)
        .show(ui, |ui| {
            let fields = seized_core::harness_special::fields(t);
            if t == ItemType::Wire
                && let Some(a) = wire_section(state, ui, i, w, part, o)
            {
                ask = Some(a);
            }
            if !fields.is_empty()
                && let Some(a) = special_section(state, ui, i, w, part, o, fields)
            {
                ask = Some(a);
            }
            if sec.pins
                && let Some(a) = pin_section(state, ui, i, w, part, o, t)
            {
                ask = Some(a);
            }
            if t != ItemType::Wire && fields.is_empty() && !sec.pins {
                ui.label(i.tr("Edited with the type's own fields (later tasks of phase 10)."));
            }
        });
    }
    for p in hp::problems(doc, o) {
        let color = if p.error {
            ui.visuals().error_fg_color
        } else {
            ui.visuals().warn_fg_color
        };
        ui.colored_label(color, i.tr(&p.text));
    }
    ask
}

/// The labels of type `t`'s two starter texts in the create-part wizard (HPRT-002), none
/// for types that start without.
fn starter_labels(t: ItemType) -> &'static [&'static str] {
    match t {
        ItemType::Wire => &["Cross-section (mm² or AWG)", "Outside diameter"],
        ItemType::PrefabricatedCable => &["Fixed length"],
        ItemType::RibbonCable => &["Width", "Height"],
        _ => &[],
    }
}

/// A new part's starter properties from the texts typed (HPRT-002): a wire's cross-section
/// in mm² or AWG and outside diameter; a prefabricated cable's fixed length (HPRT-023); a
/// ribbon cable's width and height, mm (HPRT-024). Other types start without.
pub fn starters(first: &str, second: &str, t: ItemType) -> Result<Vec<(String, Value)>, String> {
    use seized_core::harness_cable_map as cm;
    use seized_core::units::{Quantity, UnitGroup};
    let length = |text: &str| {
        Quantity::parse(UnitGroup::Length, text.trim(), UnitGroup::Length.unit("mm"))
            .map_err(|e| e.to_string())
    };
    let mm = |text: &str| {
        text.trim()
            .replace(',', ".")
            .parse::<f64>()
            .map_err(|_| format!("'{}' is no length in mm", text.trim()))
    };
    match t {
        ItemType::Wire => {}
        ItemType::PrefabricatedCable if !first.trim().is_empty() => {
            return Ok(vec![(
                seized_core::harness_cable::FIXED_LENGTH_KEY.to_string(),
                Value::Quantity(length(first)?),
            )]);
        }
        ItemType::RibbonCable if !first.trim().is_empty() && !second.trim().is_empty() => {
            return Ok(vec![
                (cm::WIDTH_KEY.to_string(), Value::Dec(mm(first)?)),
                (cm::HEIGHT_KEY.to_string(), Value::Dec(mm(second)?)),
            ]);
        }
        _ => return Ok(Vec::new()),
    }
    let (cross_section, diameter) = (first, second);
    let mut out = Vec::new();
    let cs = cross_section.trim();
    if !cs.is_empty() {
        let q = if cs.to_lowercase().starts_with("awg") || cs.contains('/') {
            let n = pn::parse_awg(cs).ok_or_else(|| format!("'{cs}' is not an AWG size"))?;
            Quantity::in_base(UnitGroup::Area, pn::awg(n).1)
        } else {
            Quantity::parse(UnitGroup::Area, cs, UnitGroup::Area.unit("mm²"))
                .map_err(|e| e.to_string())?
        };
        out.push((pn::CROSS_SECTION_KEY.to_string(), Value::Quantity(q)));
    }
    let d = diameter.trim();
    if !d.is_empty() {
        let q = Quantity::parse(UnitGroup::Length, d, UnitGroup::Length.unit("mm"))
            .map_err(|e| e.to_string())?;
        out.push((pn::OUTSIDE_DIAMETER_KEY.to_string(), Value::Quantity(q)));
    }
    Ok(out)
}

/// A text field committed on losing focus through `set`, the change returned.
fn text_field(
    ui: &mut egui::Ui,
    w: &mut LibraryWindow,
    id: ObjectId,
    key: &str,
    shown: String,
    enabled: bool,
) -> Option<(String, String)> {
    let field_key = format!("{}#{key}", id.0);
    let text = w.fields.entry(field_key).or_insert(shown.clone());
    let r = ui.add_enabled(enabled, egui::TextEdit::singleline(text));
    (r.lost_focus() && *text != shown).then(|| (key.to_string(), text.clone()))
}

fn set_ask(id: ObjectId, change: Option<(String, String)>) -> Option<Ask> {
    change.map(|(k, v)| -> Ask { Box::new(move |s: &mut AppState| s.set_harness_text(id, &k, &v)) })
}

/// The type-specific fields of special components and cable ducts (HPRT-018, HPRT-026),
/// each by its catalogue definition: a checkbox, a choice or a typed value; fields that do
/// not apply now (an abutting splice's embedded length, a solid duct's finger and slot
/// widths) read-only.
fn special_section(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    w: &mut LibraryWindow,
    part: ObjectId,
    o: &seized_core::object::Object,
    fields: &[&'static str],
) -> Option<Ask> {
    use seized_core::props::{Editor, PropertyRegistry};
    let mut ask: Option<Ask> = None;
    let reg = PropertyRegistry::shared();
    egui::Grid::new("harness_special").show(ui, |ui| {
        for key in fields.iter().copied() {
            let Some(def) = reg.get(seized_core::parts::CLASS, key) else {
                continue;
            };
            let enabled = seized_core::harness_special::enabled(o, key);
            ui.label(i.tr(&def.name));
            let set = |v: String| -> Ask {
                Box::new(move |s: &mut AppState| s.set_harness_text(part, key, &v))
            };
            // ADR-0164: a surface protection's material and hatch are chosen from the style
            // library.
            let style_class = match key {
                seized_core::harness_special::MATERIAL_KEY => {
                    Some(seized_core::harness_style::MATERIAL_CLASS)
                }
                seized_core::harness_special::HATCH_KEY => {
                    Some(seized_core::harness_style::HATCH_CLASS)
                }
                _ => None,
            };
            if let Some(class) = style_class {
                let current = o.text(key).to_string();
                egui::ComboBox::from_id_salt(("harness_style_field", key))
                    .selected_text(current.clone())
                    .show_ui(ui, |ui| {
                        if ui
                            .selectable_label(current.is_empty(), i.tr("None"))
                            .clicked()
                        {
                            ask = Some(set(String::new()));
                        }
                        let styles = state
                            .library_doc()
                            .map(|d| seized_core::harness_style::styles(d, class))
                            .unwrap_or_default();
                        for st in styles {
                            let name = st.text(seized_core::harness_style::NAME_KEY).to_string();
                            if ui.selectable_label(current == name, &name).clicked() {
                                ask = Some(set(name));
                            }
                        }
                    });
                ui.end_row();
                continue;
            }
            match (&def.editor, def.value_type) {
                (Editor::Choice(options), _) => {
                    let current = o.get(key).cloned();
                    let shown = options
                        .iter()
                        .find(|(v, _)| Some(v) == current.as_ref())
                        .map(|(_, n)| i.tr(n))
                        .unwrap_or_default();
                    ui.add_enabled_ui(enabled, |ui| {
                        egui::ComboBox::from_id_salt(("harness_special", key))
                            .selected_text(shown)
                            .show_ui(ui, |ui| {
                                for (v, n) in options {
                                    let on = Some(v) == current.as_ref();
                                    if ui.selectable_label(on, i.tr(n)).clicked() && !on {
                                        let text = v.as_text().unwrap_or_default().to_string();
                                        ask = Some(set(text));
                                    }
                                }
                            });
                    });
                }
                (_, seized_core::value::ValueType::Bool) => {
                    let mut on = o.get(key).and_then(Value::as_bool) == Some(true);
                    if ui
                        .add_enabled(enabled, egui::Checkbox::without_text(&mut on))
                        .changed()
                    {
                        ask = Some(set(on.to_string()));
                    }
                }
                _ => {
                    let shown = state.harness_text(part, key);
                    let r = ui.horizontal(|ui| text_field(ui, w, part, key, shown, enabled));
                    if let Some((_, v)) = r.inner {
                        ask = Some(set(v));
                    }
                    // HPRT-032: the variables a label text may hold.
                    if key == seized_core::harness_special::LABEL_TEXT_KEY {
                        let help: Vec<String> = seized_core::harness_special::LABEL_VARIABLES
                            .iter()
                            .map(|(v, what)| format!("{v}  {}", i.tr(what)))
                            .collect();
                        r.response.on_hover_text(help.join("\n"));
                    }
                }
            }
            ui.end_row();
        }
    });
    ask
}

/// A wire's fields (HPRT-019): the cross-section in mm² or AWG with the AWG shown, the
/// insulation and outside diameter (computed without insulation), ratings and looks.
fn wire_section(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    w: &mut LibraryWindow,
    part: ObjectId,
    o: &seized_core::object::Object,
) -> Option<Ask> {
    let mut ask: Option<Ask> = None;
    egui::Grid::new("harness_wire").show(ui, |ui| {
        ui.label(i.tr("Cross-section (mm² or AWG)"));
        if let Some((_, v)) = text_field(
            ui,
            w,
            part,
            pn::CROSS_SECTION_KEY,
            state.harness_text(part, pn::CROSS_SECTION_KEY),
            true,
        ) {
            ask = Some(Box::new(move |s: &mut AppState| {
                s.set_wire_cross_section(part, &v)
            }));
        }
        ui.end_row();
        ui.label(i.tr("AWG"));
        ui.label(o.text(pn::AWG_KEY));
        ui.end_row();
        let insulated = o.get(pn::INSULATED_KEY).and_then(Value::as_bool) != Some(false);
        let mut on = insulated;
        ui.label(i.tr("With insulation"));
        if ui.checkbox(&mut on, "").changed() {
            let v = if on { "true" } else { "false" };
            ask = Some(Box::new(move |s: &mut AppState| {
                s.set_harness_text(part, pn::INSULATED_KEY, v)
            }));
        }
        ui.end_row();
        ui.label(i.tr("Outside diameter"));
        if insulated {
            let shown = state.harness_text(part, pn::OUTSIDE_DIAMETER_KEY);
            if let Some(a) = set_ask(
                part,
                text_field(ui, w, part, pn::OUTSIDE_DIAMETER_KEY, shown, true),
            ) {
                ask = Some(a);
            }
        } else {
            // HPRT-019: computed without insulation.
            ui.label(pn::outside_diameter(o).map_or_else(String::new, |d| format!("{d:.3} mm")));
        }
        ui.end_row();
        for (label, key) in [
            ("Minimum bending radius factor", pn::BENDING_FACTOR_KEY),
            ("Maximum resistance", "part.harness_max_resistance"),
            ("Maximum voltage", "part.harness_max_voltage"),
            ("Maximum current", "part.harness_max_current"),
            ("Electrical class", pn::ELECTRICAL_CLASS_KEY),
            ("Material code", "part.harness_material_code"),
            ("Wire strands", "part.harness_strands"),
            ("Color", "part.color"),
            ("Imprint", "part.harness_imprint"),
        ] {
            ui.label(i.tr(label));
            let shown = state.harness_text(part, key);
            if let Some(a) = set_ask(part, text_field(ui, w, part, key, shown, true)) {
                ask = Some(a);
            }
            ui.end_row();
        }
        // HLIB-028: the factor as the radius master data keep, typed either way.
        ui.label(i.tr("Minimum bending radius (mm)"));
        let shown = pn::bending_radius(o, pn::BENDING_FACTOR_KEY)
            .map(|r| format!("{r}"))
            .unwrap_or_default();
        if let Some((_, text)) = text_field(ui, w, part, "bending_radius_mm", shown, true) {
            ask = Some(Box::new(move |s: &mut AppState| {
                s.set_harness_bending_radius(part, pn::BENDING_FACTOR_KEY, &text)
            }));
        }
        ui.end_row();
        // HPRT-021: multi-colour enables the stripe colour.
        let multi = o.get(pn::MULTI_COLOR_KEY).and_then(Value::as_bool) == Some(true);
        ui.label(i.tr("Multi-color"));
        let mut on = multi;
        if ui.checkbox(&mut on, "").changed() {
            let v = on.to_string();
            ask = Some(Box::new(move |s: &mut AppState| {
                s.set_harness_text(part, pn::MULTI_COLOR_KEY, &v)
            }));
        }
        ui.end_row();
        ui.label(i.tr("Stripe color"));
        let shown = state.harness_text(part, pn::STRIPE_COLOR_KEY);
        if let Some(a) = set_ask(
            part,
            text_field(ui, w, part, pn::STRIPE_COLOR_KEY, shown, multi),
        ) {
            ask = Some(a);
        }
        ui.end_row();
    });
    ask
}

/// A connectable object's fields (HPRT-012 … HPRT-016): the required flags, the global pin
/// settings, gender and mating component of connectors, and the per-pin table.
fn pin_section(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    w: &mut LibraryWindow,
    part: ObjectId,
    o: &seized_core::object::Object,
    t: ItemType,
) -> Option<Ask> {
    let mut ask: Option<Ask> = None;
    let doc = &state.harness_library.as_ref()?.db.session.doc;
    ui.label(format!(
        "{} {}",
        i.tr("Connectable object type:"),
        i.tr(pn::connectable_type(doc, part))
    ));
    if t == ItemType::Connector {
        ui.horizontal(|ui| {
            ui.label(i.tr("Gender"));
            let g = pn::gender(doc, o);
            egui::ComboBox::from_id_salt("harness_gender")
                .selected_text(i.tr(g.label()))
                .show_ui(ui, |ui| {
                    for x in [pn::Gender::NotSet, pn::Gender::Male, pn::Gender::Female] {
                        if ui.selectable_label(x == g, i.tr(x.label())).clicked() && x != g {
                            let k = x.key().to_string();
                            ask = Some(Box::new(move |s: &mut AppState| {
                                s.set_harness_text(part, pn::GENDER_KEY, &k)
                            }));
                        }
                    }
                });
            ui.label(i.tr("Mating component"));
            let shown = state.harness_text(part, pn::MATING_KEY);
            if let Some(a) = set_ask(part, text_field(ui, w, part, pn::MATING_KEY, shown, true)) {
                ask = Some(a);
            }
        });
    }
    ui.horizontal_wrapped(|ui| {
        ui.label(i.tr("Required:"));
        for (key, label) in pn::REQUIRED_KEYS {
            let mut on = o.get(key).and_then(Value::as_bool) == Some(true);
            if ui.checkbox(&mut on, i.tr(label)).changed() {
                let v = if on { "true" } else { "false" };
                ask = Some(Box::new(move |s: &mut AppState| {
                    s.set_harness_text(part, key, v)
                }));
            }
        }
    });
    egui::Grid::new("harness_global_pins").show(ui, |ui| {
        for (key, _, label) in pn::SETTINGS {
            ui.label(i.tr(label));
            let shown = state.harness_text(part, key);
            if let Some(a) = set_ask(part, text_field(ui, w, part, key, shown, true)) {
                ask = Some(a);
            }
            ui.end_row();
        }
        for (key, _, label) in pn::LISTS {
            ui.label(format!(
                "{} ({})",
                i.tr(label),
                i.tr("part numbers, separated by ;")
            ));
            let shown = o.text(key).replace('\n', "; ");
            if let Some((k, v)) = text_field(ui, w, part, key, shown, true) {
                let v = v
                    .split(';')
                    .map(str::trim)
                    .filter(|x| !x.is_empty())
                    .collect::<Vec<_>>()
                    .join("\n");
                ask = Some(Box::new(move |s: &mut AppState| {
                    s.set_harness_text(part, &k, &v)
                }));
            }
            ui.end_row();
        }
    });
    ui.horizontal(|ui| {
        if pn::container(doc, part).is_none() {
            if ui.button(i.tr("Add grouped pin")).clicked() {
                ask = Some(Box::new(move |s: &mut AppState| {
                    s.harness_commit("Grouped pin", |d| {
                        pn::add_group(d, part, None).map(|(_, c)| c)
                    })
                }));
            }
            if ui.button(i.tr("Add pin")).clicked() {
                let n = pn::pins(doc, part).len() + 1;
                ask = Some(Box::new(move |s: &mut AppState| {
                    s.harness_commit("Pin", |d| {
                        pn::add_pin(d, part, &n.to_string(), [0.0, 0.0, 0.0], 0.5)
                            .map(|(_, c)| vec![c])
                    })
                }));
            }
        } else if ui.button(i.tr("Add pins")).clicked() {
            // HPRT-013: pins are added in the table only under a grouped pin.
            ask = Some(Box::new(move |s: &mut AppState| {
                s.harness_commit("Pins", |d| pn::add_table_pins(d, part, 1))
            }));
        }
    });
    let terminal = t == ItemType::Terminal;
    let relay = t == ItemType::RelayContactor;
    let designation = if t == ItemType::ConnectableObject {
        "Plug designation"
    } else if terminal {
        "Terminal designation"
    } else {
        "Pin designation"
    };
    egui::ScrollArea::horizontal()
        .id_salt("harness_pin_table")
        .show(ui, |ui| {
            egui::Grid::new("harness_pins")
                .striped(true)
                .show(ui, |ui| {
                    ui.strong(i.tr("Customize"));
                    ui.strong(i.tr("Full pin name"));
                    ui.strong(i.tr(designation));
                    ui.strong(i.tr("Connection point designations"));
                    if terminal {
                        ui.strong(i.tr("Level"));
                    }
                    if relay {
                        ui.strong(i.tr("Contact or coil index"));
                    }
                    for (_, _, label) in pn::SETTINGS {
                        ui.strong(i.tr(label));
                    }
                    ui.end_row();
                    for p in pn::pins(doc, part) {
                        let id = p.id;
                        let mut on =
                            p.get(pn::CUSTOMIZE_KEY).and_then(Value::as_bool) == Some(true);
                        if ui.checkbox(&mut on, "").changed() {
                            let v = if on { "true" } else { "false" };
                            ask = Some(Box::new(move |s: &mut AppState| {
                                s.set_harness_text(id, pn::CUSTOMIZE_KEY, v)
                            }));
                        }
                        ui.label(pn::full_name(t, p));
                        let dkey = if terminal {
                            pn::TERMINAL_KEY
                        } else {
                            pn::DESIGNATION_KEY
                        };
                        let mut keys = vec![dkey, pn::CP_KEY];
                        if terminal {
                            keys.push(pn::LEVEL_KEY);
                        }
                        if relay {
                            keys.push(pn::INDEX_KEY);
                        }
                        keys.extend(pn::SETTINGS.iter().map(|(_, k, _)| *k));
                        for key in keys {
                            let shown = state.harness_text(id, key);
                            if let Some(a) = set_ask(id, text_field(ui, w, id, key, shown, true)) {
                                ask = Some(a);
                            }
                        }
                        ui.end_row();
                    }
                });
        });
    ask
}

/// A 1-based inclusive range typed `a-b`, none when empty.
fn range(text: &str) -> Result<Option<(usize, usize)>, String> {
    let t = text.trim();
    if t.is_empty() {
        return Ok(None);
    }
    let (a, b) = t.split_once('-').unwrap_or((t, t));
    let n = |x: &str| {
        x.trim()
            .parse::<usize>()
            .map_err(|_| format!("'{t}' is not a range like 2-10"))
    };
    let (a, b) = (n(a)?, n(b)?);
    if a == 0 || b < a {
        return Err(format!("'{t}' is not a range like 2-10"));
    }
    Ok(Some((a, b)))
}

/// One frame of the import wizard (HLIB-013); true when the import ran.
fn import_wizard(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    wz: &mut ImportWizard,
) -> bool {
    use seized_core::harness_import as hi;
    let read_file = |p: &str| -> Result<hi::File, String> {
        let text = std::fs::read_to_string(p.trim()).map_err(|e| format!("{p}: {e}"))?;
        hi::parse(&text)
    };
    ui.label(format!("{} {} / 4", i.tr("Step"), wz.step));
    let mut finished = false;
    match wz.step {
        1 => {
            egui::Grid::new("import_files").show(ui, |ui| {
                ui.label(i.tr("Data file"));
                ui.text_edit_singleline(&mut wz.data);
                ui.end_row();
                ui.label(i.tr("Header file (optional)"));
                ui.text_edit_singleline(&mut wz.header);
                ui.end_row();
                ui.label(i.tr("Template file (optional)"));
                ui.text_edit_singleline(&mut wz.template);
                ui.end_row();
            });
            if ui.button(i.tr("Next")).clicked() {
                let r = (|| -> Result<(), String> {
                    let file = read_file(&wz.data)?;
                    let header = if wz.header.trim().is_empty() {
                        None
                    } else {
                        Some(read_file(&wz.header)?)
                    };
                    if !wz.template.trim().is_empty() {
                        let text = std::fs::read_to_string(wz.template.trim())
                            .map_err(|e| format!("{}: {e}", wz.template))?;
                        wz.settings = hi::apply_template(&wz.settings, &text)?;
                    }
                    // The type defaults to the head section; the columns to the file's.
                    let head = file
                        .head
                        .clone()
                        .or(header.as_ref().and_then(|h| h.head.clone()));
                    if let Some(t) = head.as_deref().and_then(hi::item_type_keyword) {
                        wz.item_type = t;
                    }
                    wz.columns = if file.columns.is_empty() {
                        header.map(|h| h.columns).unwrap_or_default()
                    } else {
                        file.columns.clone()
                    };
                    wz.file = Some(file);
                    Ok(())
                })();
                match r {
                    Ok(()) => {
                        wz.step = 2;
                        wz.message = None;
                    }
                    Err(e) => wz.message = Some(e),
                }
            }
        }
        2 => {
            ui.horizontal(|ui| {
                ui.label(i.tr("Part type"));
                egui::ComboBox::from_id_salt("import_type")
                    .selected_text(i.tr(wz.item_type.label()))
                    .show_ui(ui, |ui| {
                        for t in ItemType::ALL {
                            ui.selectable_value(&mut wz.item_type, *t, i.tr(t.label()));
                        }
                    });
            });
            let mut remove = None;
            egui::Grid::new("import_columns")
                .striped(true)
                .show(ui, |ui| {
                    ui.strong(i.tr("Name"));
                    ui.strong(i.tr("Unit"));
                    ui.strong(i.tr("Property"));
                    ui.end_row();
                    for (k, c) in wz.columns.iter_mut().enumerate() {
                        ui.text_edit_singleline(&mut c.name);
                        ui.text_edit_singleline(&mut c.unit);
                        ui.label(&c.keyword);
                        if ui.small_button(i.tr("Delete")).clicked() {
                            remove = Some(k);
                        }
                        ui.end_row();
                    }
                });
            if let Some(k) = remove {
                wz.columns.remove(k);
            }
            ui.horizontal(|ui| {
                egui::ComboBox::from_id_salt("import_add")
                    .selected_text(wz.add.0.as_str())
                    .show_ui(ui, |ui| {
                        for k in hi::keywords() {
                            ui.selectable_value(&mut wz.add.0, k.to_string(), k);
                        }
                    });
                ui.label(i.tr("Unit"));
                ui.add(egui::TextEdit::singleline(&mut wz.add.1).desired_width(60.0));
                if ui.button(i.tr("Add")).clicked() {
                    match hi::column_for(&wz.add.0, &wz.add.1) {
                        Ok(c) => wz.columns.push(c),
                        Err(e) => wz.message = Some(e),
                    }
                }
                if ui.button(i.tr("Mandatory")).clicked() {
                    for c in hi::mandatory(wz.item_type) {
                        if !wz.columns.iter().any(|x| x.target == c.target) {
                            wz.columns.push(c);
                        }
                    }
                }
                if ui.button(i.tr("Save header file")).clicked() {
                    let path = if wz.header.trim().is_empty() {
                        format!("{}.header.txt", wz.data.trim())
                    } else {
                        wz.header.trim().to_string()
                    };
                    wz.message = Some(
                        match std::fs::write(&path, hi::header_text(wz.item_type, &wz.columns)) {
                            Ok(()) => format!("{} {path}", i.tr("Saved")),
                            Err(e) => format!("{path}: {e}"),
                        },
                    );
                }
            });
            ui.horizontal(|ui| {
                if ui.button(i.tr("Back")).clicked() {
                    wz.step = 1;
                }
                if ui.button(i.tr("Next")).clicked() {
                    wz.step = 3;
                }
            });
        }
        3 => {
            ui.horizontal(|ui| {
                ui.label(i.tr("Separator"));
                for (c, label) in [
                    (';', "Semicolon"),
                    (',', "Comma"),
                    ('\t', "Tab"),
                    ('|', "Bar"),
                ] {
                    ui.radio_value(&mut wz.settings.separator, c, i.tr(label));
                }
                ui.label(i.tr("other"));
                if ui
                    .add(egui::TextEdit::singleline(&mut wz.other).desired_width(24.0))
                    .changed()
                    && let Some(c) = wz.other.chars().next()
                {
                    wz.settings.separator = c;
                }
            });
            egui::Grid::new("import_ranges").show(ui, |ui| {
                ui.label(i.tr("Ignore rows starting with"));
                let mut ig = wz.settings.ignore.map(String::from).unwrap_or_default();
                if ui
                    .add(egui::TextEdit::singleline(&mut ig).desired_width(24.0))
                    .changed()
                {
                    wz.settings.ignore = ig.chars().next();
                }
                ui.end_row();
                ui.label(i.tr("Columns (e.g. 1-5)"));
                ui.text_edit_singleline(&mut wz.column_range);
                ui.end_row();
                ui.label(i.tr("Rows (e.g. 2-100)"));
                ui.text_edit_singleline(&mut wz.row_range);
                ui.end_row();
            });
            ui.horizontal(|ui| {
                if ui.button(i.tr("Back")).clicked() {
                    wz.step = 2;
                }
                if ui.button(i.tr("Next")).clicked() {
                    let r = (|| -> Result<hi::Read, String> {
                        wz.settings.columns = range(&wz.column_range)?;
                        wz.settings.rows = range(&wz.row_range)?;
                        wz.settings.item_type = Some(wz.item_type);
                        let file = wz.file.as_ref().ok_or("No data file")?;
                        hi::read_with(file, &wz.columns, &wz.settings)
                    })();
                    match r {
                        Ok(p) => {
                            wz.preview = Some(p);
                            wz.step = 4;
                            wz.message = None;
                        }
                        Err(e) => wz.message = Some(e),
                    }
                }
            });
        }
        _ => {
            if let Some(p) = &wz.preview {
                egui::ScrollArea::vertical()
                    .id_salt("import_preview")
                    .max_height(240.0)
                    .show(ui, |ui| {
                        egui::Grid::new("import_preview_rows")
                            .striped(true)
                            .show(ui, |ui| {
                                ui.strong(i.tr("Row"));
                                ui.strong(i.tr("Part number"));
                                ui.strong(i.tr("Variant"));
                                ui.strong(i.tr("Category"));
                                ui.end_row();
                                for r in &p.rows {
                                    ui.label(r.line.to_string());
                                    ui.label(&r.number);
                                    ui.label(&r.variant);
                                    ui.label(&r.category);
                                    ui.end_row();
                                }
                            });
                        for (line, why) in &p.rejected {
                            ui.colored_label(
                                ui.visuals().warn_fg_color,
                                format!("{} {line}: {why}", i.tr("Rejected row")),
                            );
                        }
                    });
            }
            ui.horizontal(|ui| {
                ui.label(i.tr("Existing parts"));
                use hi::Existing::*;
                for (e, label) in [
                    (Overwrite, "Overwrite existing"),
                    (DoNotChange, "Do not change"),
                    (DeleteExisting, "Delete existing"),
                ] {
                    ui.radio_value(&mut wz.settings.existing, e, i.tr(label));
                }
            });
            ui.horizontal(|ui| {
                if ui.button(i.tr("Save settings")).clicked() {
                    let path = if wz.template.trim().is_empty() {
                        format!("{}.template.txt", wz.data.trim())
                    } else {
                        wz.template.trim().to_string()
                    };
                    wz.message = Some(
                        match std::fs::write(&path, hi::template_text(&wz.settings)) {
                            Ok(()) => format!("{} {path}", i.tr("Saved")),
                            Err(e) => format!("{path}: {e}"),
                        },
                    );
                }
                if ui.button(i.tr("Back")).clicked() {
                    wz.step = 3;
                }
                if ui.button(i.tr("Import")).clicked() {
                    let file = wz.file.clone().unwrap_or_default();
                    match state.import_harness_data(&file, &wz.columns, &wz.settings) {
                        Ok(r) => {
                            let c = r.counts;
                            state.status = format!(
                                "{} {}, {} {}, {} {}, {} {}",
                                i.tr("Created"),
                                c.created,
                                i.tr("changed"),
                                c.changed,
                                i.tr("kept"),
                                c.unchanged,
                                i.tr("deleted"),
                                c.deleted
                            );
                            finished = true;
                        }
                        Err(e) => wz.message = Some(e),
                    }
                }
            });
        }
    }
    if let Some(m) = &wz.message {
        ui.label(m.as_str());
    }
    finished
}

pub fn register(r: &mut seized_core::action::ActionRegistry<AppState>) {
    use seized_core::action::{ActionDef, ActionError, Param};
    const NEW: &[Param] = &[
        Param::required("Folder", "The folder the library file is created in"),
        Param::required("Name", "The library's name"),
        Param::optional("Password", "A password the library opens with", ""),
    ];
    r.register(
        ActionDef::new(
            "harness.library_new",
            "New harness library",
            "Create a harness component library and its connection file, and open it",
        )
        .params(NEW),
        |s: &mut AppState, ctx| {
            let folder = PathBuf::from(ctx.get("Folder").unwrap_or(""));
            let name = ctx.get("Name").unwrap_or("").to_string();
            let password = ctx.get("Password").unwrap_or("").to_string();
            s.create_harness_library(&folder, &name, &password)
                .map(drop)
                .map_err(ActionError::Failed)
        },
    );
    const OPEN: &[Param] = &[
        Param::required(
            "Library",
            "The connection file, or a parts database file, of the library",
        ),
        Param::optional("Password", "The library's password", ""),
    ];
    r.register(
        ActionDef::new(
            "harness.library_open",
            "Open harness library",
            "Open a harness component library through its connection file, closing the open one",
        )
        .params(OPEN),
        |s: &mut AppState, ctx| {
            let p = PathBuf::from(ctx.get("Library").unwrap_or(""));
            let password = ctx.get("Password").unwrap_or("");
            let opened = if p
                .extension()
                .is_some_and(|x| x == seized_store::parts_store::EXTENSION)
            {
                s.open_harness_library_file(&p, password)
            } else {
                s.open_harness_library(&p, password, false, false)
            }
            .map_err(ActionError::Failed)?;
            match opened {
                Opening::Opened => Ok(()),
                Opening::Password => Err(ActionError::Failed("The library needs its password".into())),
                Opening::Upgrade { .. } => Err(ActionError::Failed(
                    "The library was written by an older version; open it in the desktop to upgrade it".into(),
                )),
            }
        },
    );
    r.register(
        ActionDef::new(
            "harness.library_window",
            "Harness library",
            "Show the harness library editor's library window",
        ),
        |s: &mut AppState, _| {
            s.harness_window.get_or_insert_with(LibraryWindow::default);
            Ok(())
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;

    #[test]
    fn libraries_are_created_opened_and_listed() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let folder = tmp.path().join("libs");
        std::fs::create_dir_all(&folder).unwrap();
        // HLIB-005 AC: creating a library writes its connection file.
        let conn = s.create_harness_library(&folder, "Cars", "pw").unwrap();
        assert!(conn.starts_with(s.harness_connections_dir()));
        assert_eq!(s.harness_library.as_ref().unwrap().name, "Cars");
        // HLIB-006 AC: reopened with and without the password.
        s.harness_library = None;
        assert_eq!(
            s.open_harness_library(&conn, "", false, false).unwrap(),
            Opening::Password
        );
        assert!(s.harness_library.is_none());
        assert_eq!(
            s.open_harness_library(&conn, "pw", true, false).unwrap(),
            Opening::Opened
        );
        // Remembered: no question the next time.
        s.harness_library = None;
        assert_eq!(
            s.open_harness_library(&conn, "", false, false).unwrap(),
            Opening::Opened
        );
        // HLIB-007 AC: a pinned entry is kept in the settings; deleting asks nothing.
        let other = s.create_harness_library(&folder, "Trucks", "").unwrap();
        s.toggle_harness_pin(&conn).unwrap();
        let shown = s.harness_recent().shown();
        assert_eq!(shown[0], (conn.clone(), true));
        assert_eq!(shown[1], (other.clone(), false));
        // As after a restart: a fresh state reads the stored settings.
        assert_eq!(
            test_state(tmp.path()).harness_recent().pinned,
            vec![conn.clone()]
        );
        s.remove_harness_recent(&conn).unwrap();
        assert_eq!(s.harness_recent().shown(), vec![(other, false)]);
    }

    #[test]
    fn categories_hold_one_type_and_follow_renames() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_harness_library(tmp.path(), "Lib", "").unwrap();
        s.add_harness_category(&[], "Connectors", ItemType::Connector)
            .unwrap();
        s.add_harness_category(&[], "Plugs", ItemType::Connector)
            .unwrap();
        s.add_harness_category(&[], "Wires", ItemType::Wire)
            .unwrap();
        let db = &mut s.harness_library.as_mut().unwrap().db;
        let (plug, c) =
            seized_core::parts::new_part(&db.session.doc, db.root, "PLUG-1", "").unwrap();
        db.session.commit("part", vec![c]).unwrap();
        // A schematic-side plug: its type is implied by its classification and it is in no
        // category yet.
        db.session
            .commit(
                "classify",
                vec![
                    Change::set(
                        plug,
                        seized_core::parts::GENERIC_GROUP_KEY,
                        Value::Text("electrical_engineering".into()),
                    ),
                    Change::set(
                        plug,
                        seized_core::parts::GROUP_KEY,
                        Value::Text("plugs".into()),
                    ),
                ],
            )
            .unwrap();
        // HLIB-005 AC: a category refuses a part of a second type.
        assert_eq!(s.harness_uncategorized(Some(ItemType::Connector)).len(), 1);
        assert!(s.harness_uncategorized(Some(ItemType::Wire)).is_empty());
        assert!(s.assign_harness_category(plug, "Wires").is_err());
        s.assign_harness_category(plug, "Plugs").unwrap();
        // Renaming onto a sibling merges and moves the parts.
        s.rename_harness_category(&["Plugs".to_string()], "Connectors")
            .unwrap();
        assert_eq!(s.harness_categories().len(), 2);
        assert_eq!(s.harness_category_parts("Connectors"), vec![plug]);
    }

    #[test]
    fn a_parts_database_opens_as_a_library_and_gets_a_connection() {
        // ADR-0153: any parts database is a library; the cable-assembly flavour shares the
        // store, so a library made elsewhere opens and a part is edited (HLIB-003 AC).
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("Other.spdb");
        let mut db = PartsDb::create(&file, "Other").unwrap();
        let (part, c) = seized_core::parts::new_part(&db.session.doc, db.root, "W-1", "").unwrap();
        db.session.commit("part", vec![c]).unwrap();
        drop(db);
        let mut s = test_state(tmp.path());
        assert_eq!(
            s.open_harness_library_file(&file, "").unwrap(),
            Opening::Opened
        );
        assert_eq!(store::connections(&s.harness_connections_dir()).len(), 1);
        let db = &mut s.harness_library.as_mut().unwrap().db;
        db.session
            .commit(
                "edit",
                vec![Change::set(part, "part.family", Value::Text("Door".into()))],
            )
            .unwrap();
        drop(s);
        let db = PartsDb::open(&file, true).unwrap();
        assert_eq!(
            db.session.doc.get(part).unwrap().text("part.family"),
            "Door"
        );
    }

    #[test]
    fn a_fuse_made_without_a_size_takes_the_default_size_of_fuses() {
        // HLIB-072 AC; a resistor keeps its own type's default.
        use seized_core::harness_special as hs;
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_harness_library(tmp.path(), "Lib", "").unwrap();
        s.settings
            .set(hs::size_setting(ItemType::Fuse).unwrap(), Value::Dec(12.0))
            .unwrap();
        let size = |s: &mut crate::actions::tests::Checked, t: ItemType, n: &str| {
            s.add_harness_category(&[], n, t).unwrap();
            let id = s
                .create_harness_item(
                    t,
                    &NewItem {
                        number: n.into(),
                        category: n.into(),
                        ..NewItem::default()
                    },
                )
                .unwrap();
            let lib = &s.harness_library.as_ref().unwrap().db.session.doc;
            hs::representation(lib.get(id).unwrap()).unwrap().0 * 2.0
        };
        assert_eq!(size(&mut s, ItemType::Fuse, "F"), 12.0);
        assert_eq!(size(&mut s, ItemType::Resistor, "R"), hs::DEFAULT_SIZE);
        // Only special components have a default size.
        for t in ItemType::ALL.iter().copied() {
            assert_eq!(
                hs::size_setting(t).is_some(),
                t.is_special_component(),
                "{t:?}"
            );
        }
    }

    #[test]
    fn parts_are_created_through_the_wizard_and_in_a_category() {
        // HPRT-002 AC: a connector through the wizard (its category typed, so created) and a
        // wire in a wire category; neither is saved without its mandatory data.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_harness_library(tmp.path(), "Lib", "").unwrap();
        let none = NewItem {
            number: "CON-1".into(),
            ..NewItem::default()
        };
        assert!(s.create_harness_item(ItemType::Connector, &none).is_err());
        let con = s
            .create_harness_item(
                ItemType::Connector,
                &NewItem {
                    category: "Sealed".into(),
                    ..none
                },
            )
            .unwrap();
        assert_eq!(s.harness_categories()[0].item_type, ItemType::Connector);
        s.add_harness_category(&[], "Wires", ItemType::Wire)
            .unwrap();
        let wire = s
            .create_harness_item(
                ItemType::Wire,
                &NewItem {
                    number: "W-1".into(),
                    category: "Wires".into(),
                    starters: starters("1.5", "2.8", ItemType::Wire).unwrap(),
                    ..NewItem::default()
                },
            )
            .unwrap();
        assert_eq!(s.harness_category_parts("Wires"), vec![wire]);
        // HLIB-028 AC: green-yellow is green with a yellow stripe; the bending radius is
        // typed in mm and kept as the factor.
        s.set_harness_text(wire, "part.color", "green-yellow")
            .unwrap();
        assert_eq!(s.harness_text(wire, pn::STRIPE_COLOR_KEY), "YE");
        s.set_harness_bending_radius(wire, pn::BENDING_FACTOR_KEY, "14 mm")
            .unwrap();
        let lib = &s.harness_library.as_ref().unwrap().db.session.doc;
        let w = lib.get(wire).unwrap();
        let r = pn::bending_radius(w, pn::BENDING_FACTOR_KEY).unwrap();
        assert!((r - 14.0).abs() < 1e-9, "{r}");
        // Clearing a mandatory field is refused; a family typed is offered afterwards.
        assert!(s.set_harness_text(con, hl::CATEGORY_KEY, "").is_err());
        s.set_harness_text(con, "part.family", "Door").unwrap();
        let lib = &s.harness_library.as_ref().unwrap().db.session.doc;
        assert_eq!(hp::families(lib), vec!["Door".to_string()]);
        // HPRT-005 AC: the creator is the login; the dates cannot be edited.
        assert_eq!(
            s.harness_text(con, seized_core::parts::CREATOR_KEY),
            seized_core::parts::login_name()
        );
        assert!(
            s.set_harness_text(con, seized_core::parts::CREATED_KEY, "2020-01-01")
                .is_err()
        );
        // External numbers: one internal number only.
        s.add_harness_number(con, hp::NumberType::Internal, "", "I-1")
            .unwrap();
        assert!(
            s.add_harness_number(con, hp::NumberType::Internal, "", "I-2")
                .is_err()
        );
        // HPRT-004 AC: an obsolete part is struck through.
        s.set_harness_text(con, hp::STATUS_KEY, "obsolete").unwrap();
        let lib = &s.harness_library.as_ref().unwrap().db.session.doc;
        assert!(hp::obsolete(lib.get(con).unwrap()));
    }

    #[test]
    fn wires_take_awg_and_pins_their_settings() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_harness_library(tmp.path(), "Lib", "").unwrap();
        // HPRT-002: a wire without its cross-section is refused; with an AWG size it is made.
        let data = NewItem {
            number: "W-1".into(),
            category: "Wires".into(),
            ..NewItem::default()
        };
        assert!(s.create_harness_item(ItemType::Wire, &data).is_err());
        let starters = starters("AWG 10", "3.5 mm", ItemType::Wire).unwrap();
        let w = s
            .create_harness_item(
                ItemType::Wire,
                &NewItem {
                    starters,
                    ..data.clone()
                },
            )
            .unwrap();
        assert_eq!(s.harness_text(w, pn::AWG_KEY), "10");
        // HPRT-019 AC: 2.5 mm² fills the AWG field.
        s.set_wire_cross_section(w, "2.5 mm²").unwrap();
        assert_eq!(s.harness_text(w, pn::AWG_KEY), "13");
        assert!(s.set_wire_cross_section(w, "AWG 99").is_err());
        // A connector's pins and their settings.
        let c = s
            .create_harness_item(
                ItemType::Connector,
                &NewItem {
                    number: "C-1".into(),
                    category: "Connectors".into(),
                    ..NewItem::default()
                },
            )
            .unwrap();
        s.harness_commit("group", |d| pn::add_group(d, c, None).map(|(_, x)| x))
            .unwrap();
        s.harness_commit("pins", |d| pn::add_table_pins(d, c, 3))
            .unwrap();
        s.set_harness_text(c, "part.harness_extra_length", "20")
            .unwrap();
        let pins: Vec<ObjectId> = {
            let doc = &s.harness_library.as_ref().unwrap().db.session.doc;
            pn::pins(doc, c).iter().map(|p| p.id).collect()
        };
        assert_eq!(pins.len(), 3);
        s.set_harness_text(pins[0], "harness_pin.extra_length", "35")
            .unwrap();
        let doc = &s.harness_library.as_ref().unwrap().db.session.doc;
        let part = doc.get(c).unwrap();
        let eff = |k: usize| {
            pn::setting(part, doc.get(pins[k]).unwrap(), "part.harness_extra_length").cloned()
        };
        let mm = |v: Option<Value>| v.and_then(|v| v.as_quantity()).map(|q| q.base);
        assert_eq!(mm(eff(0)), Some(35.0));
        assert_eq!(mm(eff(1)), Some(20.0));
    }

    #[test]
    fn the_import_wizard_reads_with_its_own_columns() {
        use seized_core::harness_import as hi;
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_harness_library(tmp.path(), "Lib", "").unwrap();
        let file = hi::parse("W-1;Wires;AWG 20;1.6\n").unwrap();
        let mut columns = hi::mandatory(ItemType::Wire);
        columns[3].unit = "mm".into();
        let settings = hi::Settings {
            item_type: Some(ItemType::Wire),
            ..hi::Settings::default()
        };
        let r = s.import_harness_data(&file, &columns, &settings).unwrap();
        assert_eq!(r.counts.created, 1);
        let doc = &s.harness_library.as_ref().unwrap().db.session.doc;
        let w = seized_core::parts::find(doc, "W-1", "").unwrap();
        assert_eq!(w.text(pn::AWG_KEY), "20");
        assert_eq!(range("2-10").unwrap(), Some((2, 10)));
        assert!(range("5-2").is_err());
    }
}
