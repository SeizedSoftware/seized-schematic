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
use crate::state::AppState;

/// The properties the Select visible properties list offers (HLIB-033).
pub const CANDIDATES: [(&str, &str); 7] = [
    (parts::NUMBER_KEY, "Part number"),
    ("part.description", "Description"),
    (hp::STATUS_KEY, "Status"),
    (hl::CATEGORY_KEY, "Category"),
    (hp::REVISION_KEY, "Revision counter"),
    ("part.harness_tags", "Tags"),
    ("part.manufacturer", "Manufacturer"),
];

/// The general information the part info sidebar edits for several parts (HLIB-033).
pub const GENERAL: [(&str, &str); 3] = [
    (hp::STATUS_KEY, "Status"),
    ("part.description", "Description"),
    ("part.manufacturer", "Manufacturer"),
];

/// A property's caption in the lists, the key itself when not a candidate.
pub fn caption_of(key: &str) -> &str {
    caption(key)
}

fn caption(key: &str) -> &str {
    CANDIDATES
        .iter()
        .find(|(k, _)| *k == key)
        .map_or(key, |(_, c)| c)
}

impl AppState {
    pub(crate) fn library_commit(
        &mut self,
        what: &str,
        changes: Vec<seized_core::command::Change>,
    ) -> Result<(), String> {
        let lib = self
            .harness_library
            .as_mut()
            .ok_or("Open a harness library first")?;
        lib.db
            .session
            .commit(what, changes)
            .map(drop)
            .map_err(|e| e.to_string())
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
            .and_then(|w| w.part)
            .into_iter()
            .collect()
    }

    /// Copy (HLIB-034): copies named with "Copy", the last opened for editing.
    pub fn copy_harness_parts(&mut self, ids: &[ObjectId]) -> Result<Vec<ObjectId>, String> {
        let mut made = Vec::new();
        for id in ids {
            let (c, changes) = lo::copy_part(self.library_doc()?, *id)?;
            self.library_commit("Copy part", changes)?;
            made.push(c);
        }
        if let (Some(w), Some(last)) = (&mut self.harness_window, made.last()) {
            w.part = Some(*last);
            w.fields.clear();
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
        let def = seized_core::props::PropertyRegistry::shared()
            .get(parts::CLASS, key)
            .ok_or_else(|| format!("{key} is no part property"))?;
        let value = seized_core::props::parse_value(def, text, None, &self.lang)
            .map_err(|e| format!("{}: {e}", def.name))?
            .ok_or("Enter a value")?;
        let changes = lo::set_all(ids, key, value);
        self.library_commit("Accept value", changes)
    }

    /// Save (HLIB-033): the savable parts are saved; the others come back with their issues.
    pub fn save_harness_parts(
        &mut self,
        ids: &[ObjectId],
        save_invalid: bool,
    ) -> Result<Vec<(ObjectId, Vec<lo::Issue>)>, String> {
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

/// The parts list of category `key` (HLIB-033) with its actions.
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
    let fmt = state.display_format();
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
    }
    if ctrl_f {
        w.finding = true;
    }
    if ctrl_c && !typing && !w.selected.is_empty() {
        let named: Vec<(String, String)> = cols
            .iter()
            .map(|k| (k.clone(), i.tr(caption(k)).to_string()))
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
            ui.label(i.tr("Find"));
            ui.text_edit_singleline(&mut w.find);
            if ui.small_button(i.tr("Close")).clicked() {
                w.finding = false;
                w.find.clear();
            }
        });
    }
    egui::ScrollArea::both()
        .id_salt("harness_parts_list")
        .max_height(260.0)
        .show(ui, |ui| {
            egui::Grid::new("harness_parts_grid")
                .striped(true)
                .show(ui, |ui| {
                    for k in &cols {
                        // Right-click on a header: Select visible properties.
                        let r = ui.strong(i.tr(caption(k)));
                        let Some(t) = t else { continue };
                        r.context_menu(|ui| {
                            ui.label(i.tr("Select visible properties"));
                            for (c, label) in CANDIDATES {
                                let mut on = cols.iter().any(|x| x == c);
                                if ui.checkbox(&mut on, i.tr(label)).changed() {
                                    let mut next: Vec<String> = cols.clone();
                                    if on {
                                        next.push(c.to_string());
                                    } else {
                                        next.retain(|x| x != c);
                                    }
                                    *ask = Some(Box::new(move |s: &mut AppState| {
                                        s.set_harness_columns(t, &next)
                                    }));
                                }
                            }
                        });
                    }
                    ui.end_row();
                    for id in &shown {
                        let Some(o) = doc.get(*id) else { continue };
                        for (n, k) in cols.iter().enumerate() {
                            let mut text = egui::RichText::new(lo::cell(o, k, &fmt));
                            // HPRT-004: obsolete parts struck through; drafts in italics.
                            if hp::obsolete(o) {
                                text = text.strikethrough();
                            }
                            if lo::is_draft(o) {
                                text = text.italics();
                            }
                            // HLIB-008: blue while another user has the part open.
                            if w.locked.contains(id) {
                                text = text.color(egui::Color32::from_rgb(0x3a, 0x7b, 0xd5));
                            }
                            if n == 0 {
                                let on = w.selected.contains(id);
                                let r = ui.selectable_label(on, text);
                                if r.clicked() {
                                    if ui.input(|k| k.modifiers.command) {
                                        if on {
                                            w.selected.retain(|x| x != id);
                                        } else {
                                            w.selected.push(*id);
                                        }
                                    } else {
                                        w.selected = vec![*id];
                                    }
                                    w.accept.clear();
                                }
                                if r.double_clicked() {
                                    let id = *id;
                                    *ask = Some(Box::new(move |s: &mut AppState| {
                                        s.open_harness_part(id)
                                    }));
                                }
                            } else {
                                ui.label(text);
                            }
                        }
                        ui.end_row();
                    }
                });
        });
    let sel = w.selected.clone();
    ui.horizontal_wrapped(|ui| {
        let one = sel.len() == 1;
        if ui
            .add_enabled(one, egui::Button::new(i.tr("Edit")))
            .clicked()
            && let Some(id) = sel.first().copied()
        {
            *ask = Some(Box::new(move |s: &mut AppState| s.open_harness_part(id)));
        }
        if ui
            .add_enabled(!sel.is_empty(), egui::Button::new(i.tr("Copy")))
            .clicked()
        {
            let ids = sel.clone();
            *ask = Some(Box::new(move |s: &mut AppState| {
                s.copy_harness_parts(&ids).map(drop)
            }));
        }
        if ui
            .add_enabled(!sel.is_empty(), egui::Button::new(i.tr("Delete")))
            .clicked()
        {
            let ids = sel.clone();
            *ask = Some(Box::new(move |s: &mut AppState| {
                s.delete_harness_parts(&ids)
            }));
        }
        // HLIB-036: Where used lists the parts linking to the selected one.
        if ui
            .add_enabled(one, egui::Button::new(i.tr("Where used")))
            .clicked()
            && let Some(id) = sel.first()
        {
            w.results = Some(seized_core::harness_queries::where_used(doc, *id));
        }
        let types: Vec<ItemType> = sel
            .iter()
            .filter_map(|id| doc.get(*id).and_then(hl::item_type))
            .collect();
        let t = types
            .first()
            .copied()
            .filter(|x| types.iter().all(|y| y == x));
        ui.add_enabled_ui(t.is_some(), |ui| {
            egui::ComboBox::from_id_salt("harness_change_category")
                .selected_text(i.tr("Change category"))
                .show_ui(ui, |ui| {
                    for c in hl::categories(doc)
                        .iter()
                        .filter(|c| Some(c.item_type) == t)
                    {
                        if ui.selectable_label(false, c.key()).clicked() {
                            let (ids, k) = (sel.clone(), c.key());
                            *ask = Some(Box::new(move |s: &mut AppState| {
                                s.change_harness_category(&ids, &k)
                            }));
                        }
                    }
                });
        });
    });
    // The part info sidebar for the selection (HLIB-033): one value for every part.
    if !sel.is_empty() {
        egui::CollapsingHeader::new(format!("{} ({})", i.tr("Part info"), sel.len()))
            .default_open(true)
            .show(ui, |ui| {
                egui::Grid::new("harness_part_info").show(ui, |ui| {
                    for (k, label) in GENERAL {
                        ui.label(i.tr(label));
                        let values: Vec<String> = sel
                            .iter()
                            .filter_map(|id| doc.get(*id))
                            .map(|o| lo::cell(o, k, &fmt))
                            .collect();
                        let same = values.windows(2).all(|p| p[0] == p[1]);
                        let text = w.accept.entry(k.to_string()).or_insert_with(|| {
                            if same {
                                values.first().cloned().unwrap_or_default()
                            } else {
                                String::new()
                            }
                        });
                        ui.add(egui::TextEdit::singleline(text).hint_text(if same {
                            ""
                        } else {
                            "…"
                        }));
                        if ui.small_button(i.tr("Accept value")).clicked() {
                            let (ids, t) = (sel.clone(), text.clone());
                            *ask = Some(Box::new(move |s: &mut AppState| {
                                s.set_harness_all(&ids, k, &t)
                            }));
                        }
                        ui.end_row();
                    }
                });
            });
    }
}

/// The Tools row: Save, Statistics, Compress / repair, the batch action (HLIB-011, HLIB-012,
/// HLIB-032), and the Save changes dialog.
pub fn tools(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    w: &mut LibraryWindow,
    ask: &mut Option<Ask>,
) {
    let drafts = state.harness_drafts();
    ui.horizontal_wrapped(|ui| {
        if ui
            .add_enabled(
                !drafts.is_empty(),
                egui::Button::new(format!("{} ({})", i.tr("Save"), drafts.len())),
            )
            .clicked()
        {
            w.saving = Some(drafts.clone());
        }
        ui.toggle_value(&mut w.statistics, i.tr("Statistics"));
        if ui.button(i.tr("Compress / repair")).clicked() {
            *ask = Some(Box::new(|s: &mut AppState| s.compress_harness_library()));
        }
        if ui
            .button(i.tr("Increment part version"))
            .on_hover_text(i.tr("Adds 1 to the revision counter of every part"))
            .clicked()
        {
            *ask = Some(Box::new(|s: &mut AppState| {
                s.increment_harness_revisions().map(drop)
            }));
        }
        if ui
            .button(i.tr("Upgrade special components"))
            .on_hover_text(i.tr(
                "Gives older special components their 3D sphere in the size and colour they have",
            ))
            .clicked()
        {
            *ask = Some(Box::new(|s: &mut AppState| {
                s.upgrade_special_components().map(drop)
            }));
        }
    });
    let Ok(doc) = state.library_doc() else { return };
    if w.statistics {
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
                ui.label(if state.harness_library_file().is_some() {
                    i.tr("File")
                } else {
                    i.tr("SQL Server")
                });
                ui.end_row();
            });
    }
    // The Save changes dialog (HLIB-033): each part savable or not, with its reasons.
    if let Some(ids) = w.saving.clone() {
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.strong(i.tr("Save changes"));
            for id in &ids {
                let Some(o) = doc.get(*id) else { continue };
                let is = lo::issues(doc, o);
                let ok = lo::savable(&is, w.save_invalid);
                let mark = if ok {
                    i.tr("savable")
                } else {
                    i.tr("not savable")
                };
                egui::CollapsingHeader::new(format!("{} ({mark})", parts::Part(o).label()))
                    .id_salt(("save_part", id))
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
                if ui.button(i.tr("Save")).clicked() {
                    let (ids, inv) = (ids.clone(), w.save_invalid);
                    *ask = Some(Box::new(move |s: &mut AppState| {
                        let refused = s.save_harness_parts(&ids, inv)?;
                        match refused.len() {
                            0 => Ok(()),
                            n => Err(format!("{n} parts could not be saved")),
                        }
                    }));
                    w.saving = None;
                }
                if ui.button(i.tr("Cancel")).clicked() {
                    w.saving = None;
                }
            });
        });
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
        s.harness_window.as_mut().unwrap().part = None;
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
        let (changes, r) = lx::import(self.library_doc()?, &f, &mut resolve)?;
        self.library_commit("Import library", changes)?;
        Ok(r)
    }
}

/// Export and import (HLIB-009, HLIB-010) in the tools area.
pub fn exchange(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    w: &mut LibraryWindow,
    ask: &mut Option<Ask>,
) {
    use seized_core::harness_library_exchange::{Resolution, Scope};
    ui.horizontal_wrapped(|ui| {
        ui.label(i.tr("Library export file"));
        ui.text_edit_singleline(&mut w.exchange_file);
        let path = std::path::PathBuf::from(w.exchange_file.trim());
        let export = |scope: Scope, ask: &mut Option<Ask>| {
            let p = path.clone();
            *ask = Some(Box::new(move |s: &mut AppState| {
                s.export_harness_library(&scope, &p).map(drop)
            }));
        };
        if ui.button(i.tr("Export library")).clicked() {
            export(Scope::Library, ask);
        }
        if let Some(c) = w.category.clone()
            && ui.button(i.tr("Export category")).clicked()
        {
            export(Scope::Category(c), ask);
        }
        if !w.selected.is_empty() && ui.button(i.tr("Export parts")).clicked() {
            export(Scope::Parts(w.selected.clone()), ask);
        }
        if ui.button(i.tr("Import library")).clicked() {
            match state.harness_import_dialog(&w.exchange_file) {
                Ok(d) => w.import = Some(d),
                Err(e) => w.message = Some(e),
            }
        }
    });
    if let Some(d) = &mut w.import {
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.strong(i.tr("Import library"));
            if d.conflicts.is_empty() {
                ui.label(i.tr("No part of the file is in the library yet."));
            }
            for (number, one, r) in &mut d.conflicts {
                ui.horizontal(|ui| {
                    ui.label(number.as_str());
                    ui.add_enabled_ui(*one, |ui| {
                        ui.radio_value(r, Resolution::Overwrite, i.tr("Overwrite"));
                    });
                    ui.radio_value(r, Resolution::KeepBoth, i.tr("Keep both"));
                    ui.radio_value(r, Resolution::Skip, i.tr("Skip"));
                });
            }
            if !d.conflicts.is_empty() {
                ui.checkbox(
                    &mut d.apply_all,
                    i.tr("Apply the first choice to all conflicts"),
                );
            }
            ui.horizontal(|ui| {
                if ui.button(i.tr("Import")).clicked() {
                    let d2 = d.clone();
                    *ask = Some(Box::new(move |s: &mut AppState| {
                        let r = s.import_harness_library(&d2)?;
                        if let Some(w) = &mut s.harness_window {
                            w.import_result = Some(r);
                        }
                        Ok(())
                    }));
                }
                if ui.button(i.tr("Cancel")).clicked() {
                    w.import_result = None;
                }
            });
        });
    }
    // The import result (HLIB-009): counts, messages, copy to the clipboard.
    if let Some(r) = w.import_result.clone() {
        w.import = None;
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.strong(i.tr("Import result"));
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
            for m in &r.messages {
                ui.label(m);
            }
            ui.horizontal(|ui| {
                if ui.button(i.tr("Copy to clipboard")).clicked() {
                    ui.ctx().copy_text(r.messages.join("\n"));
                }
                if ui.button(i.tr("Close")).clicked() {
                    w.import_result = None;
                }
            });
        });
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
