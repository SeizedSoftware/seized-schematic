//! The library view's parts list and actions (T10.14; spec HLIB-011, HLIB-012, HLIB-032,
//! HLIB-033, HLIB-034): visible properties per type, several parts selected (Ctrl, Ctrl+A),
//! Ctrl+C as text, Ctrl+F find; Edit, Copy, Delete, Change category; the part info sidebar
//! setting one value for every selected part; Save with the Save changes dialog; Compress /
//! repair, Statistics and the batch action raising every revision.

use std::path::PathBuf;

use eframe::egui;
use seized_core::harness_library::{self as hl, ItemType};
use seized_core::harness_library_ops as lo;
use seized_core::harness_part as hp;
use seized_core::object::ObjectId;
use seized_core::parts;

use crate::harness_library_ui::{Ask, LibraryWindow};
use crate::picker::FileKind;
use crate::state::AppState;
use crate::widgets::text_field;

/// The properties the Select visible properties list offers for every type (HLIB-033),
/// before the type's own and the user-defined ones.
pub const CANDIDATES: [(&str, &str); 14] = [
    (parts::NUMBER_KEY, "Part number"),
    ("part.variant", "Variant"),
    ("part.description", "Description"),
    ("part.family", "Family"),
    (hp::STATUS_KEY, "Status"),
    (hl::CATEGORY_KEY, "Category"),
    ("part.manufacturer", "Manufacturer"),
    ("part.supplier", "Supplier"),
    ("part.erp_pdm_number_n", "ERP number"),
    (hp::REVISION_KEY, "Revision counter"),
    ("part.harness_tags", "Tags"),
    ("part.weight_part", "Weight per item"),
    (parts::CREATOR_KEY, "Creator"),
    (parts::MODIFIED_KEY, "Last change"),
];

/// The general information the part info sidebar edits for several parts (HLIB-033).
pub const GENERAL: [(&str, &str); 5] = [
    (hp::STATUS_KEY, "Status"),
    ("part.family", "Family"),
    ("part.description", "Description"),
    ("part.manufacturer", "Manufacturer"),
    ("part.supplier", "Supplier"),
];

/// Property `key`'s caption in the lists, in the interface language.
pub fn caption(state: &AppState, key: &str) -> String {
    if let Some((_, c)) = CANDIDATES.iter().find(|(k, _)| *k == key) {
        return state.i18n.tr(c).to_string();
    }
    definition(state, key).map_or_else(|| key.to_string(), |d| state.i18n.tr(&d.name).to_string())
}

/// The library's definition of part property `key`: a built-in or a user-defined one.
pub fn definition<'a>(
    state: &'a AppState,
    key: &str,
) -> Option<&'a seized_core::props::PropertyDef> {
    state
        .harness_library
        .as_ref()?
        .db
        .session
        .registry
        .get(parts::CLASS, key)
}

/// The keys of the library's user-defined part properties (HLIB-022), by name.
pub fn user_keys(doc: &seized_core::object::Document) -> Vec<String> {
    let mut out: Vec<String> = seized_core::user_properties::all(doc)
        .into_iter()
        .filter(|p| p.is_part_property())
        .map(|p| p.definition().key)
        .collect();
    out.sort();
    out
}

/// The properties offered as columns for parts of type `t`, the shown ones first in their
/// order.
fn column_choices(
    doc: &seized_core::object::Document,
    t: ItemType,
    shown: &[String],
) -> Vec<String> {
    let mut out = shown.to_vec();
    let own = seized_core::harness_import::mandatory_keys(t)
        .into_iter()
        .chain(seized_core::harness_special::fields(t).iter().copied());
    let more = CANDIDATES
        .iter()
        .map(|(k, _)| *k)
        .chain(own)
        .map(String::from)
        .chain(user_keys(doc));
    for k in more {
        if !out.contains(&k) {
            out.push(k);
        }
    }
    out
}

impl AppState {
    pub(crate) fn library_commit(
        &mut self,
        what: &str,
        changes: Vec<seized_core::command::Change>,
    ) -> Result<(), String> {
        // ADR-0307: also for the mouse and the dialogs, which run no command.
        self.need_module(seized_core::features::HARNESS)?;
        self.harness_library
            .as_mut()
            .ok_or("Open a harness library first")?
            .db
            .session
            .commit(what, changes)
            .map_err(|e| e.to_string())?;
        // Writing locks what it writes; only the open parts stay locked (HLIB-008).
        let doc = self.library_doc()?;
        let keep: Vec<ObjectId> = self
            .open_parts()
            .into_iter()
            .chain(self.harness_w2d.as_ref().map(|w| w.part))
            .chain(self.harness_w3d.as_ref().map(|w| w.part))
            .flat_map(|id| doc.subtree(id))
            .collect();
        self.release_harness_locks(&keep)
    }

    pub(crate) fn library_doc(&self) -> Result<&seized_core::object::Document, String> {
        self.harness_library
            .as_ref()
            .map(|l| &l.db.session.doc)
            .ok_or_else(|| "Open a harness library first".into())
    }

    /// The open part, if any (HLIB-034: never deleted while open).
    fn open_parts(&self) -> Vec<ObjectId> {
        self.harness_window
            .as_ref()
            .map(|w| w.open.clone())
            .unwrap_or_default()
    }

    /// Copy (HLIB-034): copies named with "Copy", each opened for editing.
    pub fn copy_harness_parts(&mut self, ids: &[ObjectId]) -> Result<Vec<ObjectId>, String> {
        let mut made = Vec::new();
        for id in ids {
            let (c, changes) = lo::copy_part(self.library_doc()?, *id)?;
            self.library_commit("Copy part", changes)?;
            made.push(c);
        }
        for id in &made {
            self.open_harness_part(*id)?;
        }
        Ok(made)
    }

    /// Delete (HLIB-034): refused for an open part.
    pub fn delete_harness_parts(&mut self, ids: &[ObjectId]) -> Result<(), String> {
        let open = self.open_parts();
        let changes = lo::delete_parts(self.library_doc()?, ids, &open)?;
        self.library_commit("Delete parts", changes)
    }

    /// Change category (HLIB-033) of several parts.
    pub fn change_harness_category(&mut self, ids: &[ObjectId], key: &str) -> Result<(), String> {
        let changes = lo::change_category(self.library_doc()?, ids, key)?;
        self.library_commit("Change category", changes)
    }

    /// Accept value (HLIB-033): `key` of every part in `ids` set from `text`.
    pub fn set_harness_all(
        &mut self,
        ids: &[ObjectId],
        key: &str,
        text: &str,
    ) -> Result<(), String> {
        let def = definition(self, key)
            .cloned()
            .ok_or_else(|| format!("{key} is no part property"))?;
        let value = seized_core::props::parse_typed(&def, text, None, &self.library_format())
            .map_err(|e| format!("{}: {e}", def.name))?
            .ok_or("Enter a value")?;
        // HLIB-027: a status brings its discontinued flag along.
        let status = value.as_text().and_then(hp::Status::from_key);
        let changes = match status.filter(|_| key == hp::STATUS_KEY) {
            Some(st) => {
                let doc = self.library_doc()?;
                ids.iter()
                    .filter_map(|id| doc.get(*id))
                    .flat_map(|o| hp::set_status(o, st))
                    .collect()
            }
            None => lo::set_all(ids, key, value),
        };
        self.library_commit("Accept value", changes)
    }

    /// Save (HLIB-033): the savable parts are saved; the others come back with their issues.
    pub fn save_harness_parts(
        &mut self,
        ids: &[ObjectId],
        save_invalid: bool,
    ) -> Result<Vec<(ObjectId, Vec<lo::Issue>)>, String> {
        // What the part's function definitions say and it lacks, before it is checked.
        self.complete_harness_parts(ids)?;
        let (changes, refused) = lo::save(self.library_doc()?, ids, save_invalid);
        if !changes.is_empty() {
            self.library_commit("Save parts", changes)?;
        }
        Ok(refused)
    }

    /// The parts not saved yet.
    pub fn harness_drafts(&self) -> Vec<ObjectId> {
        self.library_doc()
            .map(|d| {
                d.of_class(parts::CLASS)
                    .filter(|o| lo::is_draft(o))
                    .map(|o| o.id)
                    .collect()
            })
            .unwrap_or_default()
    }

    /// The open library's file, for a file library.
    pub fn harness_library_file(&self) -> Option<PathBuf> {
        let l = self.harness_library.as_ref()?;
        match seized_store::harness_library::read_connection(&l.connection)
            .ok()?
            .location
        {
            seized_store::harness_library::Location::File { path } => Some(path),
            _ => None,
        }
    }

    /// Compress / repair (HLIB-011): with no part open, the file compacted.
    pub fn compress_harness_library(&mut self) -> Result<(), String> {
        if !self.open_parts().is_empty() {
            return Err("Close the open part first".into());
        }
        let path = self
            .harness_library_file()
            .ok_or("Only a file library is compressed here")?;
        let mut db = seized_store::ProjectDb::open(&path, false).map_err(|e| e.to_string())?;
        db.vacuum().map_err(|e| e.to_string())
    }

    /// The batch action Increment part version (HLIB-032).
    pub fn increment_harness_revisions(&mut self) -> Result<usize, String> {
        let changes = lo::increment_revisions(self.library_doc()?);
        let n = changes.len();
        self.library_commit("Increment part version", changes)?;
        Ok(n)
    }

    /// Upgrade special components (HPRT-018): those without their sphere get one of the size
    /// and colour they have. The number upgraded.
    pub fn upgrade_special_components(&mut self) -> Result<usize, String> {
        let changes = seized_core::harness_special::upgrade(self.library_doc()?);
        let n = changes
            .iter()
            .filter(|c| {
                matches!(c, seized_core::command::Change::SetProp { key, .. }
                    if key == seized_core::harness_special::REPRESENTATION_KEY)
            })
            .count();
        self.library_commit("Upgrade special components", changes)?;
        Ok(n)
    }

    /// Select visible properties (HLIB-033) for type `t`.
    pub fn set_harness_columns(&mut self, t: ItemType, keys: &[String]) -> Result<(), String> {
        let c = lo::set_columns(self.library_doc()?, t, keys)?;
        self.library_commit("Visible properties", vec![c])
    }
}

/// The parts list (HLIB-033) of `all`: a category's parts or a query's results. `t` is the
/// type whose visible properties it shows; mixed results show the defaults.
pub fn parts_list(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    w: &mut LibraryWindow,
    all: Vec<ObjectId>,
    t: Option<ItemType>,
    ask: &mut Option<Ask>,
) {
    let Some(lib) = state.harness_library.as_ref() else {
        return;
    };
    let doc = &lib.db.session.doc;
    let fmt = state.library_format();
    let cols = t.map_or_else(
        || lo::default_columns(ItemType::Connector),
        |t| lo::columns(doc, t),
    );
    let shown = lo::find(doc, &all, &cols, &w.find, &fmt);
    // Keys: Ctrl+A selects all, Ctrl+F finds, Ctrl+C copies the visible rows as text.
    let (ctrl_a, ctrl_f, ctrl_c) = ui.input(|k| {
        (
            k.modifiers.command && k.key_pressed(egui::Key::A),
            k.modifiers.command && k.key_pressed(egui::Key::F),
            k.events.iter().any(|e| matches!(e, egui::Event::Copy)),
        )
    });
    let typing = ui.ctx().egui_wants_keyboard_input();
    if ctrl_a && !typing {
        w.selected = shown.clone();
        w.accept.clear();
    }
    if ctrl_f {
        w.finding = true;
    }
    if ctrl_c && !typing && !w.selected.is_empty() {
        let named: Vec<(String, String)> = cols
            .iter()
            .map(|k| (k.clone(), caption(state, k)))
            .collect();
        let rows: Vec<ObjectId> = shown
            .iter()
            .copied()
            .filter(|x| w.selected.contains(x))
            .collect();
        ui.ctx().copy_text(lo::copy_text(doc, &rows, &named, &fmt));
    }
    if w.finding {
        ui.horizontal(|ui| {
            let l = ui.label(i.tr("Find"));
            ui.add(text_field(&mut w.find, 180.0)).labelled_by(l.id);
            if ui.small_button(i.tr("Close")).clicked() {
                w.finding = false;
                w.find.clear();
            }
        });
    }
    egui::ScrollArea::both()
        .id_salt("harness_parts_list")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            egui::Grid::new("harness_parts_grid")
                .striped(true)
                .show(ui, |ui| {
                    for k in &cols {
                        // Right-click on a header: Select visible properties.
                        let r = ui.add(
                            egui::Label::new(egui::RichText::new(caption(state, k)).strong())
                                .sense(egui::Sense::click()),
                        );
                        if let Some(t) = t {
                            r.context_menu(|ui| choose_columns(state, ui, i, t, &cols, ask));
                        }
                    }
                    ui.end_row();
                    for id in &shown {
                        let Some(o) = doc.get(*id) else { continue };
                        part_row(state, ui, i, w, o, &cols, ask);
                    }
                });
        });
}

/// Select visible properties (HLIB-033): the type's properties to check, the shown ones
/// first with their Move buttons.
fn choose_columns(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    t: ItemType,
    cols: &[String],
    ask: &mut Option<Ask>,
) {
    let Ok(doc) = state.library_doc() else { return };
    ui.label(format!(
        "{} ({})",
        i.tr("Select visible properties"),
        i.tr(t.label())
    ));
    let mut next: Option<Vec<String>> = None;
    egui::ScrollArea::vertical()
        .max_height(320.0)
        .show(ui, |ui| {
            for key in column_choices(doc, t, cols) {
                ui.horizontal(|ui| {
                    let at = cols.iter().position(|k| *k == key);
                    let mut on = at.is_some();
                    if ui.checkbox(&mut on, caption(state, &key)).changed() {
                        let mut c = cols.to_vec();
                        if on {
                            c.push(key.clone());
                        } else {
                            c.retain(|k| *k != key);
                        }
                        next = Some(c);
                    }
                    let Some(at) = at else { return };
                    for (by, sign, tip, can) in [
                        (-1, "⏴", "Move left", at > 0),
                        (1, "⏵", "Move right", at + 1 < cols.len()),
                    ] {
                        if ui
                            .add_enabled(can, egui::Button::new(sign).small())
                            .on_hover_text(i.tr(tip))
                            .clicked()
                        {
                            next = Some(lo::move_column(cols, &key, by));
                        }
                    }
                });
            }
        });
    if let Some(next) = next {
        *ask = Some(Box::new(move |s: &mut AppState| {
            s.set_harness_columns(t, &next)
        }));
    }
}

/// The colour of a part in `state` (the spec's part display colours), none for a normal one.
pub fn list_color(state: lo::ListState) -> Option<egui::Color32> {
    use lo::ListState::*;
    match state {
        Normal => None,
        Locked => Some(egui::Color32::from_rgb(0x3a, 0x7b, 0xd5)),
        Invalid => Some(egui::Color32::from_rgb(0xd0, 0x3a, 0x3a)),
        Waiting => Some(egui::Color32::GRAY),
        Unsupported => Some(egui::Color32::from_rgb(0xe0, 0x7b, 0x1f)),
    }
}

fn state_text(state: lo::ListState) -> Option<&'static str> {
    use lo::ListState::*;
    match state {
        Normal => None,
        Locked => Some("Another user has this part open"),
        Invalid => Some("This part has errors and cannot be placed"),
        Waiting => Some("This part is not synchronized with the master data yet"),
        Unsupported => Some("The harness library does not support this part: it is read-only."),
    }
}

fn part_row(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    w: &mut LibraryWindow,
    o: &seized_core::object::Object,
    cols: &[String],
    ask: &mut Option<Ask>,
) {
    let Ok(doc) = state.library_doc() else { return };
    let fmt = state.library_format();
    let id = o.id;
    let list_state = lo::list_state(doc, o, &w.locked, &w.waiting);
    for (n, k) in cols.iter().enumerate() {
        let mut cell = lo::cell(o, k, &fmt);
        if k == hp::STATUS_KEY {
            cell = i.tr(&cell).to_string();
        }
        let mut text = egui::RichText::new(cell);
        // HPRT-004: obsolete parts struck through; drafts in italics.
        if hp::obsolete(o) {
            text = text.strikethrough();
        }
        if lo::is_draft(o) {
            text = text.italics();
        }
        if let Some(c) = list_color(list_state) {
            text = text.color(c);
        }
        if n > 0 {
            ui.label(text);
            continue;
        }
        let on = w.selected.contains(&id);
        let mut r = ui.selectable_label(on, text);
        if let Some(why) = state_text(list_state) {
            r = r.on_hover_text(i.tr(why));
        }
        if r.clicked() {
            if !ui.input(|k| k.modifiers.command) {
                w.selected = vec![id];
            } else if on {
                w.selected.retain(|x| *x != id);
            } else {
                w.selected.push(id);
            }
            w.accept.clear();
        }
        if r.double_clicked() {
            *ask = Some(Box::new(move |s: &mut AppState| s.open_harness_part(id)));
        }
        if r.secondary_clicked() && !on {
            w.selected = vec![id];
            w.accept.clear();
        }
        r.context_menu(|ui| part_actions(state, ui, i, w, ask));
    }
    ui.end_row();
}

/// The actions on the selected parts (HLIB-034), in the list's context menu and the part
/// info sidebar.
fn part_actions(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    w: &mut LibraryWindow,
    ask: &mut Option<Ask>,
) {
    let Ok(doc) = state.library_doc() else { return };
    let ids = w.selected.clone();
    let one = (ids.len() == 1).then(|| ids[0]);
    if ui
        .add_enabled(one.is_some(), egui::Button::new(i.tr("Edit part")))
        .clicked()
        && let Some(id) = one
    {
        *ask = Some(Box::new(move |s: &mut AppState| s.open_harness_part(id)));
        ui.close();
    }
    if ui
        .add_enabled(!ids.is_empty(), egui::Button::new(i.tr("Copy parts")))
        .clicked()
    {
        let ids = ids.clone();
        *ask = Some(Box::new(move |s: &mut AppState| {
            s.copy_harness_parts(&ids).map(drop)
        }));
        ui.close();
    }
    if ui
        .add_enabled(one.is_some(), egui::Button::new(i.tr("New variant")))
        .clicked()
        && let Some(id) = one
    {
        *ask = Some(Box::new(move |s: &mut AppState| {
            s.new_harness_variant(id).map(drop)
        }));
        ui.close();
    }
    if ui
        .add_enabled(!ids.is_empty(), egui::Button::new(i.tr("Delete parts")))
        .clicked()
    {
        let ids = ids.clone();
        *ask = Some(Box::new(move |s: &mut AppState| {
            s.delete_harness_parts(&ids)
        }));
        ui.close();
    }
    if ui
        .add_enabled(!ids.is_empty(), egui::Button::new(i.tr("Export parts…")))
        .clicked()
    {
        *ask = Some(crate::harness_library_window_ui::export(
            seized_core::harness_library_exchange::Scope::Parts(ids.clone()),
        ));
        ui.close();
    }
    // HLIB-036: Where used lists the parts linking to the selected one.
    if ui
        .add_enabled(one.is_some(), egui::Button::new(i.tr("Where used")))
        .clicked()
        && let Some(id) = one
    {
        w.results = Some(seized_core::harness_queries::where_used(doc, id));
        ui.close();
    }
    let t = crate::harness_library_window_ui::common_type(doc, &ids);
    ui.add_enabled_ui(t.is_some(), |ui| {
        ui.menu_button(i.tr("Change category"), |ui| {
            egui::ScrollArea::vertical()
                .max_height(320.0)
                .show(ui, |ui| {
                    for c in hl::categories(doc) {
                        // HLIB-030: another type's category converts the parts.
                        let label = if Some(c.item_type) == t {
                            c.key()
                        } else {
                            format!("{} ({})", c.key(), i.tr(c.item_type.label()))
                        };
                        if ui.button(label).clicked() {
                            let (ids, k) = (ids.clone(), c.key());
                            *ask = Some(Box::new(move |s: &mut AppState| {
                                s.change_harness_category(&ids, &k)
                            }));
                            ui.close();
                        }
                    }
                });
        });
    });
}

/// The part info sidebar for the selection (HLIB-033): the preview, the general information
/// to set for every selected part, the type's mandatory properties, tags, user-defined and
/// free properties.
pub fn part_info(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    w: &mut LibraryWindow,
    ask: &mut Option<Ask>,
) {
    let sel = w.selected.clone();
    ui.strong(format!("{} ({})", i.tr("Part info"), sel.len()));
    if let [one] = sel.as_slice() {
        crate::harness_preview_ui::show(state, ui, &mut w.preview, *one, 200.0);
    }
    ui.horizontal_wrapped(|ui| part_actions(state, ui, i, w, ask));
    ui.separator();
    let Ok(doc) = state.library_doc() else { return };
    let fmt = state.library_format();
    let objects: Vec<&seized_core::object::Object> =
        sel.iter().filter_map(|id| doc.get(*id)).collect();
    // What every selected part shows for `key`, none when they differ.
    let common = |key: &str| -> Option<String> {
        let mut all = objects.iter().map(|o| {
            if key == hp::STATUS_KEY {
                hp::status(o).key().to_string()
            } else {
                lo::cell(o, key, &fmt)
            }
        });
        let first = all.next()?;
        all.all(|v| v == first).then_some(first)
    };
    ui.strong(i.tr("General information"));
    egui::Grid::new("harness_part_info").show(ui, |ui| {
        for (k, label) in GENERAL {
            let l = ui.label(i.tr(label));
            let now = common(k);
            let differ = now.is_none();
            let text = w
                .accept
                .entry(k.to_string())
                .or_insert_with(|| now.unwrap_or_default());
            if k == hp::STATUS_KEY {
                let shown = hp::Status::from_key(text).map_or("…", hp::Status::label);
                egui::ComboBox::from_id_salt("harness_info_status")
                    .selected_text(i.tr(shown))
                    .show_ui(ui, |ui| {
                        for s in hp::Status::ALL {
                            ui.selectable_value(text, s.key().to_string(), i.tr(s.label()));
                        }
                    })
                    .response
                    .accessible_name(i.tr(label));
            } else {
                ui.add(
                    text_field(text, 180.0)
                        .hint_text(if differ { "…" } else { "" })
                        .desired_width(110.0),
                )
                .labelled_by(l.id);
            }
            if ui
                .small_button("✔")
                .on_hover_text(i.tr("Accept value"))
                .clicked()
            {
                let (ids, t) = (sel.clone(), text.clone());
                *ask = Some(Box::new(move |s: &mut AppState| {
                    s.set_harness_all(&ids, k, &t)
                }));
            }
            ui.end_row();
        }
    });
    let show = |ui: &mut egui::Ui, title: &str, rows: Vec<(String, Option<String>)>| {
        if rows.is_empty() {
            return;
        }
        ui.separator();
        ui.strong(i.tr(title));
        egui::Grid::new(("harness_info", title)).show(ui, |ui| {
            for (name, value) in rows {
                ui.label(name);
                ui.label(value.unwrap_or_else(|| "…".into()));
                ui.end_row();
            }
        });
    };
    if let Some(t) = crate::harness_library_window_ui::common_type(doc, &sel) {
        let rows = seized_core::harness_import::mandatory_keys(t)
            .into_iter()
            .map(|k| (caption(state, k), common(k)))
            .collect();
        show(ui, "Mandatory properties", rows);
    }
    let tags = common(seized_core::harness_navigator::TAGS_KEY);
    show(
        ui,
        "Tags",
        tags.filter(|t| !t.trim().is_empty())
            .map(|t| (t.replace('\n', ", "), Some(String::new())))
            .into_iter()
            .collect(),
    );
    let rows = user_keys(doc)
        .into_iter()
        .filter(|k| objects.iter().any(|o| o.get(k).is_some()))
        .map(|k| (caption(state, &k), common(&k)))
        .collect();
    show(ui, "User-defined properties", rows);
    if let [one] = objects.as_slice() {
        let rows = seized_core::harness_part_extras::free_properties(one)
            .into_iter()
            .map(|f| (f.name, Some(f.value)))
            .collect();
        show(ui, "Free properties", rows);
    }
}

/// The batch actions of the wizard (HLIB-032).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BatchAction {
    IncrementVersion,
    UpgradeSpecial,
    Complete,
    ImportMacros,
    UpdatePatterns,
}

impl BatchAction {
    pub const ALL: [BatchAction; 5] = [
        BatchAction::IncrementVersion,
        BatchAction::UpgradeSpecial,
        BatchAction::Complete,
        BatchAction::ImportMacros,
        BatchAction::UpdatePatterns,
    ];

    fn label(self) -> &'static str {
        match self {
            BatchAction::IncrementVersion => "Increment part version",
            BatchAction::UpgradeSpecial => "Upgrade special components",
            BatchAction::Complete => "Complete from function definitions",
            BatchAction::ImportMacros => "Import 3D macros from master data",
            BatchAction::UpdatePatterns => "Update connection point pattern",
        }
    }

    fn explanation(self) -> &'static str {
        match self {
            BatchAction::IncrementVersion => "Adds 1 to the revision counter of every part",
            BatchAction::UpgradeSpecial => {
                "Gives older special components their 3D sphere in the size and colour they have"
            }
            BatchAction::Complete => {
                "Gives parts the pins and wires their function definitions name, and function definitions to parts without any"
            }
            BatchAction::ImportMacros => {
                "Gives parts without a 3D body the one of their graphical macro"
            }
            BatchAction::UpdatePatterns => {
                "Puts the pins of every part where its macro or its connection point pattern has them"
            }
        }
    }
}

/// The batch action wizard's state: the action, then what it came to.
#[derive(Debug, Clone, Default)]
pub struct Batch {
    pub action: Option<BatchAction>,
    pub result: Option<String>,
}

impl AppState {
    /// Runs batch action `a` over the library; how many parts it changed.
    pub fn run_harness_batch(&mut self, a: BatchAction) -> Result<usize, String> {
        match a {
            BatchAction::IncrementVersion => self.increment_harness_revisions(),
            BatchAction::UpgradeSpecial => self.upgrade_special_components(),
            BatchAction::Complete => self.complete_harness_library(),
            BatchAction::ImportMacros => self.import_harness_macros(),
            BatchAction::UpdatePatterns => self.update_harness_patterns(),
        }
    }

    /// Export (HLIB-010): asks for the location and writes `scope` there.
    pub fn pick_library_export(
        &mut self,
        scope: &seized_core::harness_library_exchange::Scope,
    ) -> Result<(), String> {
        use seized_core::harness_library_exchange::{EXTENSION, Scope};
        let name = match scope {
            Scope::Category(c) => c.replace('/', " - "),
            _ => self
                .harness_library
                .as_ref()
                .map(|l| l.name.clone())
                .unwrap_or_default(),
        };
        let name = format!("{name}.{EXTENSION}");
        let folder = self.harness_dir(seized_core::harness_prefs::LIBRARIES_DIR_SETTING);
        let Some(path) = self
            .picker
            .save_file(&folder, &name, FileKind::HarnessLibrary)
        else {
            return Ok(());
        };
        let path = if path.extension().is_none() {
            path.with_extension(EXTENSION)
        } else {
            path
        };
        let n = self.export_harness_library(scope, &path)?;
        self.status = format!(
            "{n} {} {}",
            self.i18n.tr("parts exported to"),
            path.display()
        );
        Ok(())
    }

    /// Import library (HLIB-009): asks for the export file and shows its conflicts.
    pub fn pick_library_import(&mut self) -> Result<(), String> {
        let folder = self.harness_dir(seized_core::harness_prefs::LIBRARIES_DIR_SETTING);
        let Some(path) = self.picker.open_file(&folder, FileKind::HarnessLibrary) else {
            return Ok(());
        };
        let d = self.harness_import_dialog(&path.display().to_string())?;
        if let Some(w) = &mut self.harness_window {
            w.import = Some(d);
            w.import_result = None;
        }
        Ok(())
    }

    /// Writes the import result's messages to a file the user names (HLIB-009).
    fn save_import_messages(&mut self, text: &str) -> Result<(), String> {
        match self
            .picker
            .save_file(&self.projects_dir, "import.txt", FileKind::Log)
        {
            Some(p) => std::fs::write(&p, text).map_err(|e| format!("{}: {e}", p.display())),
            None => Ok(()),
        }
    }
}

/// The library window's dialogs, each a window of its own.
pub fn dialogs(
    state: &AppState,
    ctx: &egui::Context,
    i: &crate::i18n::I18n,
    w: &mut LibraryWindow,
    ask: &mut Option<Ask>,
) {
    if w.statistics {
        egui::Window::new(i.tr("Statistics"))
            .id(egui::Id::unique("harness_library_statistics"))
            .open(&mut w.statistics)
            .show(ctx, |ui| statistics(state, ui, i));
    }
    if w.awg_chart {
        egui::Window::new(i.tr("AWG chart"))
            .id(egui::Id::unique("harness_awg_chart"))
            .open(&mut w.awg_chart)
            .show(ctx, |ui| awg_chart(ui, i));
    }
    save_changes(state, ctx, i, w, ask);
    batch_wizard(ctx, i, w, ask);
    import_dialog(ctx, i, w, ask);
    import_result(ctx, i, w, ask);
}

/// The AWG reference chart (HPRT-020).
fn awg_chart(ui: &mut egui::Ui, i: &crate::i18n::I18n) {
    egui::ScrollArea::vertical()
        .max_height(420.0)
        .show(ui, |ui| {
            egui::Grid::new("harness_awg").striped(true).show(ui, |ui| {
                for h in [
                    "AWG",
                    "Outside diameter, mm",
                    "Outside diameter, in",
                    "Cross-section, mm²",
                ] {
                    ui.strong(i.tr(h));
                }
                ui.end_row();
                for (gauge, d, a) in seized_core::harness_pins::awg_chart() {
                    ui.label(gauge);
                    ui.label(format!("{d:.3}"));
                    ui.label(format!("{:.4}", d / 25.4));
                    ui.label(format!("{a:.3}"));
                    ui.end_row();
                }
            });
        });
}

/// Library statistics (HLIB-012, HLIB-074).
fn statistics(state: &AppState, ui: &mut egui::Ui, i: &crate::i18n::I18n) {
    let Ok(doc) = state.library_doc() else { return };
    let st = lo::statistics(doc);
    egui::Grid::new("harness_statistics")
        .striped(true)
        .show(ui, |ui| {
            ui.strong(i.tr("Category"));
            ui.strong(i.tr("Parts"));
            ui.end_row();
            for (c, n) in &st.per_category {
                ui.label(c);
                ui.label(n.to_string());
                ui.end_row();
            }
            ui.strong(i.tr("Total"));
            ui.strong(st.total.to_string());
            ui.end_row();
            ui.label(i.tr("Database version"));
            ui.label(seized_store::SCHEMA_VERSION.to_string());
            ui.end_row();
            ui.label(i.tr("Provider"));
            let file = state.harness_library_file();
            ui.label(if file.is_some() {
                i.tr("File")
            } else {
                i.tr("SQL Server")
            });
            ui.end_row();
            // ADR-0153: without a link the library is its own master data.
            ui.label(i.tr("Master data"));
            ui.label(match state.harness_master() {
                Some(m) => crate::library_sync_ui::shown(&m),
                None => file.map_or_else(
                    || i.tr("In the library's database").to_string(),
                    |f| f.display().to_string(),
                ),
            });
            ui.end_row();
        });
}

/// The Save changes dialog (HLIB-033): each part savable or not, with its reasons.
fn save_changes(
    state: &AppState,
    ctx: &egui::Context,
    i: &crate::i18n::I18n,
    w: &mut LibraryWindow,
    ask: &mut Option<Ask>,
) {
    let (Some(ids), Ok(doc)) = (w.saving.clone(), state.library_doc()) else {
        return;
    };
    let mut open = true;
    egui::Window::new(i.tr("Save changes"))
        .id(egui::Id::unique("harness_library_save"))
        .open(&mut open)
        .collapsible(false)
        .show(ctx, |ui| {
            for id in &ids {
                let Some(o) = doc.get(*id) else { continue };
                let is = lo::issues(doc, o);
                let mark = if lo::savable(&is, w.save_invalid) {
                    i.tr("savable")
                } else {
                    i.tr("not savable")
                };
                egui::CollapsingHeader::new(format!("{} ({mark})", parts::Part(o).label()))
                    .id_salt(("save_part", id))
                    .default_open(ids.len() == 1)
                    .show(ui, |ui| {
                        for x in &is {
                            let kind = if x.error {
                                i.tr("Error")
                            } else {
                                i.tr("Warning")
                            };
                            ui.label(format!("{kind}: {}", i.tr(&x.text)));
                        }
                    });
            }
            ui.checkbox(&mut w.save_invalid, i.tr("Save invalid parts"))
                .on_hover_text(i.tr("Parts with warnings only are saved; parts with errors never"));
            ui.horizontal(|ui| {
                let closing = w.closing;
                if ui.button(i.tr("Save")).clicked() {
                    let (ids, invalid) = (ids.clone(), w.save_invalid);
                    *ask = Some(Box::new(move |s: &mut AppState| {
                        let refused = s.save_harness_parts(&ids, invalid)?;
                        if !refused.is_empty() {
                            return Err(format!("{} parts could not be saved", refused.len()));
                        }
                        closing.map_or(Ok(()), |id| s.close_harness_part(id))
                    }));
                    w.saving = None;
                }
                if let Some(id) = closing
                    && ui.button(i.tr("Close without saving")).clicked()
                {
                    *ask = Some(Box::new(move |s: &mut AppState| s.close_harness_part(id)));
                    w.saving = None;
                }
                if ui.button(i.tr("Cancel")).clicked() {
                    w.saving = None;
                }
            });
        });
    if !open {
        w.saving = None;
    }
    if w.saving.is_none() {
        w.closing = None;
    }
}

/// The batch action wizard (HLIB-032): choose the action, run it, read the result.
fn batch_wizard(
    ctx: &egui::Context,
    i: &crate::i18n::I18n,
    w: &mut LibraryWindow,
    ask: &mut Option<Ask>,
) {
    let Some(b) = &mut w.batch else { return };
    let mut open = true;
    let mut close = false;
    egui::Window::new(i.tr("Batch actions"))
        .id(egui::Id::unique("harness_library_batch"))
        .open(&mut open)
        .collapsible(false)
        .show(ctx, |ui| {
            if let Some(r) = &b.result {
                ui.label(r);
                close = ui.button(i.tr("Close")).clicked();
                return;
            }
            ui.label(i.tr("Choose what to do with all parts of the library"));
            for a in BatchAction::ALL {
                ui.radio_value(&mut b.action, Some(a), i.tr(a.label()))
                    .on_hover_text(i.tr(a.explanation()));
            }
            if let Some(a) = b.action {
                ui.weak(i.tr(a.explanation()));
            }
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(b.action.is_some(), egui::Button::new(i.tr("Run")))
                    .clicked()
                    && let Some(a) = b.action
                {
                    *ask = Some(Box::new(move |s: &mut AppState| {
                        let n = s.run_harness_batch(a)?;
                        let text = format!("{}: {n}", s.i18n.tr("Parts changed"));
                        if let Some(b) = s.harness_window.as_mut().and_then(|w| w.batch.as_mut()) {
                            b.result = Some(text);
                        }
                        Ok(())
                    }));
                }
                close |= ui.button(i.tr("Cancel")).clicked();
            });
        });
    if close || !open {
        w.batch = None;
    }
}

/// The import dialog (HLIB-009): a resolution for every conflict.
fn import_dialog(
    ctx: &egui::Context,
    i: &crate::i18n::I18n,
    w: &mut LibraryWindow,
    ask: &mut Option<Ask>,
) {
    use seized_core::harness_library_exchange::Resolution;
    let Some(d) = &mut w.import else { return };
    let mut open = true;
    let mut cancel = false;
    egui::Window::new(i.tr("Import library"))
        .id(egui::Id::unique("harness_library_import"))
        .open(&mut open)
        .collapsible(false)
        .show(ctx, |ui| {
            ui.label(&d.file);
            if d.conflicts.is_empty() {
                ui.label(i.tr("No part of the file is in the library yet."));
            } else {
                ui.label(i.tr("These parts are already in the library:"));
            }
            egui::ScrollArea::vertical()
                .max_height(320.0)
                .show(ui, |ui| {
                    egui::Grid::new("harness_import_conflicts")
                        .striped(true)
                        .show(ui, |ui| {
                            for (number, one, r) in &mut d.conflicts {
                                ui.label(number.as_str());
                                ui.add_enabled_ui(*one, |ui| {
                                    ui.radio_value(r, Resolution::Overwrite, i.tr("Overwrite"));
                                });
                                ui.radio_value(r, Resolution::KeepBoth, i.tr("Keep both"));
                                ui.radio_value(r, Resolution::Skip, i.tr("Skip"));
                                ui.end_row();
                            }
                        });
                });
            if !d.conflicts.is_empty() {
                ui.checkbox(
                    &mut d.apply_all,
                    i.tr("Apply the first choice to all conflicts"),
                );
            }
            ui.horizontal(|ui| {
                if ui.button(i.tr("Import")).clicked() {
                    let d = d.clone();
                    *ask = Some(Box::new(move |s: &mut AppState| {
                        let r = s.import_harness_library(&d)?;
                        if let Some(w) = &mut s.harness_window {
                            w.import = None;
                            w.import_result = Some(r);
                        }
                        Ok(())
                    }));
                }
                cancel = ui.button(i.tr("Cancel")).clicked();
            });
        });
    if cancel || !open {
        w.import = None;
    }
}

/// The import result (HLIB-009): counts and messages, copied or saved to a file.
fn import_result(
    ctx: &egui::Context,
    i: &crate::i18n::I18n,
    w: &mut LibraryWindow,
    ask: &mut Option<Ask>,
) {
    let Some(r) = &w.import_result else { return };
    let mut open = true;
    let mut close = false;
    egui::Window::new(i.tr("Import result"))
        .id(egui::Id::unique("harness_library_import_result"))
        .open(&mut open)
        .show(ctx, |ui| {
            ui.label(format!(
                "{} {} · {} {} · {} {} · {} {}",
                r.created,
                i.tr("created"),
                r.overwritten,
                i.tr("overwritten"),
                r.kept_both,
                i.tr("kept both"),
                r.skipped,
                i.tr("skipped")
            ));
            let text = r.messages.join("\n");
            let commands = |ui: &mut egui::Ui, ask: &mut Option<Ask>| {
                if ui.button(i.tr("Copy to clipboard")).clicked() {
                    ui.ctx().copy_text(text.clone());
                    ui.close();
                }
                if ui.button(i.tr("Save to file…")).clicked() {
                    let text = text.clone();
                    *ask = Some(Box::new(move |s: &mut AppState| {
                        s.save_import_messages(&text)
                    }));
                    ui.close();
                }
            };
            egui::ScrollArea::vertical()
                .max_height(320.0)
                .show(ui, |ui| {
                    for m in &r.messages {
                        ui.add(egui::Label::new(m).sense(egui::Sense::click()))
                            .context_menu(|ui| commands(ui, ask));
                    }
                });
            ui.horizontal(|ui| {
                if !r.messages.is_empty() {
                    commands(ui, ask);
                }
                close = ui.button(i.tr("Close")).clicked();
            });
        });
    if close || !open {
        w.import_result = None;
    }
}

/// The import dialog (HLIB-009): the file, each conflict with its resolution, apply to all.
#[derive(Debug, Clone, PartialEq)]
pub struct ImportDialog {
    pub file: String,
    /// Part number, whether the library holds exactly one variant (Overwrite offered), the
    /// resolution chosen.
    pub conflicts: Vec<(
        String,
        bool,
        seized_core::harness_library_exchange::Resolution,
    )>,
    pub apply_all: bool,
}

impl AppState {
    /// Export (HLIB-010): `scope` of the open library to `path`.
    pub fn export_harness_library(
        &self,
        scope: &seized_core::harness_library_exchange::Scope,
        path: &std::path::Path,
    ) -> Result<usize, String> {
        let f = seized_core::harness_library_exchange::export(self.library_doc()?, scope);
        std::fs::write(path, f.write()).map_err(|e| format!("{}: {e}", path.display()))?;
        Ok(f.parts.len())
    }

    /// The conflicts importing `path` meets (HLIB-009), each Keep both by default.
    pub fn harness_import_dialog(&self, path: &str) -> Result<ImportDialog, String> {
        use seized_core::harness_library_exchange as lx;
        let text =
            std::fs::read_to_string(path.trim()).map_err(|e| format!("{}: {e}", path.trim()))?;
        let f = lx::ExportFile::read(&text)?;
        let doc = self.library_doc()?;
        let mut conflicts = Vec::new();
        for n in &f.parts {
            let number = n
                .props
                .iter()
                .find(|(k, s, _)| k == parts::NUMBER_KEY && *s == 0)
                .and_then(|(_, _, v)| v.as_text().map(String::from))
                .unwrap_or_default();
            let same = doc
                .of_class(parts::CLASS)
                .filter(|p| parts::Part(p).number() == number)
                .count();
            if same > 0 {
                conflicts.push((number, same == 1, lx::Resolution::KeepBoth));
            }
        }
        Ok(ImportDialog {
            file: path.trim().to_string(),
            conflicts,
            apply_all: false,
        })
    }

    /// Import (HLIB-009) with the dialog's resolutions.
    pub fn import_harness_library(
        &mut self,
        d: &ImportDialog,
    ) -> Result<seized_core::harness_library_exchange::Imported, String> {
        use seized_core::harness_library_exchange as lx;
        let text = std::fs::read_to_string(&d.file).map_err(|e| format!("{}: {e}", d.file))?;
        let f = lx::ExportFile::read(&text)?;
        let all = d
            .apply_all
            .then(|| d.conflicts.first().map(|c| c.2))
            .flatten();
        let mut resolve = |number: &str, _one: bool| {
            all.or_else(|| d.conflicts.iter().find(|c| c.0 == number).map(|c| c.2))
                .unwrap_or(lx::Resolution::KeepBoth)
        };
        let (changes, mut r) = lx::import(self.library_doc()?, &f, &mut resolve)?;
        self.library_commit("Import library", changes)?;
        if self.harness_master().is_some() && r.created + r.overwritten + r.kept_both > 0 {
            let note = "The next synchronization makes the imported parts in the master data";
            r.messages.push(self.i18n.tr(note).to_string());
        }
        Ok(r)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;

    #[test]
    fn special_fields_ducts_and_leading_parts_from_the_app() {
        use seized_core::harness_special as hs;
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_harness_library(tmp.path(), "Lib", "").unwrap();
        let data = |n: &str, c: &str| hp::NewItem {
            number: n.into(),
            category: c.into(),
            ..hp::NewItem::default()
        };
        let splice = s
            .create_harness_item(ItemType::Splice, &data("SP", "Splices"))
            .unwrap();
        // T10.25 AC: the embedded length waits for an overlapping splice.
        assert!(
            s.set_harness_text(splice, hs::EMBEDDED_LENGTH_KEY, "3 mm")
                .is_err()
        );
        s.set_harness_text(splice, hs::SPLICE_CONNECTION_KEY, "overlapping")
            .unwrap();
        s.set_harness_text(splice, hs::EMBEDDED_LENGTH_KEY, "3 mm")
            .unwrap();
        // T10.25 AC: a solid duct refuses finger and slot widths.
        let duct = s
            .create_harness_item(ItemType::CableDuct, &data("D", "Ducts"))
            .unwrap();
        s.set_harness_text(duct, hs::FINGER_WIDTH_KEY, "5 mm")
            .unwrap();
        s.set_harness_text(duct, hs::SOLID_KEY, "true").unwrap();
        assert!(
            s.set_harness_text(duct, hs::SLOT_WIDTH_KEY, "3 mm")
                .is_err()
        );
        // New special components already have their sphere: nothing to upgrade.
        assert_eq!(s.upgrade_special_components().unwrap(), 0);
        // A leading part comes with its default 2D window, which stays.
        let lp = s
            .create_harness_item(ItemType::LeadingPart, &data("LP", "Leading"))
            .unwrap();
        let doc = s.library_doc().unwrap();
        let windows = seized_core::harness_window2d::windows(doc, lp);
        assert_eq!(windows.len(), 1);
        assert!(seized_core::harness_window2d::remove_window(doc, windows[0].id).is_err());
    }

    #[test]
    fn library_actions_from_the_app() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_harness_library(tmp.path(), "Lib", "").unwrap();
        s.harness_window = Some(LibraryWindow::default());
        let data = |n: &str| hp::NewItem {
            number: n.into(),
            category: "Connectors".into(),
            ..hp::NewItem::default()
        };
        let a = s
            .create_harness_item(ItemType::Connector, &data("A"))
            .unwrap();
        let b = s
            .create_harness_item(ItemType::Connector, &data("B"))
            .unwrap();
        // New parts are drafts until saved: not counted.
        assert_eq!(lo::statistics(s.library_doc().unwrap()).total, 0);
        let refused = s.save_harness_parts(&[a, b], true).unwrap();
        assert!(refused.is_empty());
        assert_eq!(lo::statistics(s.library_doc().unwrap()).total, 2);
        // T10.14 AC: one status for both.
        s.set_harness_all(&[a, b], hp::STATUS_KEY, "released")
            .unwrap();
        let doc = s.library_doc().unwrap();
        assert!(
            [a, b]
                .iter()
                .all(|x| doc.get(*x).unwrap().text(hp::STATUS_KEY) == "released")
        );
        // Copy opens the copy; deleting it while open is refused.
        let c = s.copy_harness_parts(&[a]).unwrap()[0];
        assert_eq!(s.harness_window.as_ref().unwrap().part, Some(c));
        assert!(s.delete_harness_parts(&[c]).is_err());
        s.close_harness_part(c).unwrap();
        s.delete_harness_parts(&[c]).unwrap();
        // T10.14 AC: compressing after deleting many parts shrinks the file.
        let many: Vec<ObjectId> = (0..300)
            .map(|k| {
                s.create_harness_item(ItemType::Connector, &data(&format!("P{k}")))
                    .unwrap()
            })
            .collect();
        for id in &many {
            s.set_harness_all(&[*id], "part.description", &"x".repeat(400))
                .unwrap();
        }
        s.delete_harness_parts(&many).unwrap();
        let file = s.harness_library_file().unwrap();
        // The file and its write-ahead log together.
        let size = || {
            let wal = std::path::PathBuf::from(format!("{}-wal", file.display()));
            std::fs::metadata(&file).unwrap().len() + std::fs::metadata(wal).map_or(0, |m| m.len())
        };
        let before = size();
        s.compress_harness_library().unwrap();
        let after = size();
        assert!(after < before, "{after} < {before}");
        assert_eq!(s.increment_harness_revisions().unwrap(), 2);
    }
}

#[cfg(test)]
mod exchange_tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::harness_library_exchange::{Resolution, Scope};

    #[test]
    fn export_import_and_a_part_locked_by_another_user() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let conn = s.create_harness_library(tmp.path(), "Lib", "").unwrap();
        s.harness_window = Some(LibraryWindow::default());
        let data = |n: &str| hp::NewItem {
            number: n.into(),
            category: "Connectors".into(),
            ..hp::NewItem::default()
        };
        let a = s
            .create_harness_item(ItemType::Connector, &data("A"))
            .unwrap();
        s.create_harness_item(ItemType::Connector, &data("B"))
            .unwrap();
        let ids = s.harness_drafts();
        s.save_harness_parts(&ids, true).unwrap();
        let file = tmp.path().join("lib.shlx");
        assert_eq!(
            s.export_harness_library(&Scope::Category("Connectors".into()), &file)
                .unwrap(),
            2
        );
        // Importing into itself: both conflict; Keep both adds bracketed copies.
        let mut d = s.harness_import_dialog(file.to_str().unwrap()).unwrap();
        assert_eq!(d.conflicts.len(), 2);
        d.conflicts[1].2 = Resolution::Skip;
        let r = s.import_harness_library(&d).unwrap();
        assert_eq!((r.kept_both, r.skipped), (1, 1));
        assert!(
            s.library_doc()
                .unwrap()
                .of_class(parts::CLASS)
                .any(|p| parts::Part(p).number() == "A [1]")
        );
        // T10.16 AC: a part opened in one session is blue and read-only in a second, on a
        // shared library.
        let root = s.harness_library.as_ref().unwrap().db.root;
        s.library_commit(
            "share",
            vec![seized_core::command::Change::set(
                root,
                seized_core::harness_library_exchange::SHARED_KEY,
                seized_core::value::Value::Bool(true),
            )],
        )
        .unwrap();
        s.harness_library = None;
        let opened = s.open_harness_library(&conn, "", false, false).unwrap();
        assert_eq!(opened, crate::harness_library_ui::Opening::Opened);
        s.harness_window = Some(LibraryWindow::default());
        s.open_harness_part(a).unwrap();
        let mut t = test_state(&tmp.path().join("other"));
        assert_eq!(
            t.open_harness_library(&conn, "", false, false).unwrap(),
            crate::harness_library_ui::Opening::Opened
        );
        assert!(!t.harness_library.as_ref().unwrap().read_only);
        assert_eq!(t.harness_locked_parts(), vec![a]);
        t.harness_window = Some(LibraryWindow::default());
        t.open_harness_part(a).unwrap();
        assert!(t.harness_window.as_ref().unwrap().message.is_some());
        // Its edits are refused while the first user holds it.
        assert!(t.set_harness_all(&[a], "part.description", "x").is_err());
    }
}
