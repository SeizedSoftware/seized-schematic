//! The part editor's variants, additional info, attached documents, accessories and
//! alternatives, and the library's accessory lists (T10.17; spec HPRT-003, HPRT-006, HPRT-007,
//! HPRT-010, HLIB-035, HLIB-075).

use eframe::egui;
use seized_core::command::Change;
use seized_core::harness_part_extras::{self as px, DocKind, Free, LinkKind};
use seized_core::object::ObjectId;
use seized_core::value::Value;

use crate::harness_chooser_ui::{Chooser, Purpose};
use crate::harness_library_ui::{Ask, LibraryWindow};
use crate::state::AppState;
use crate::widgets::text_field;

/// The texts typed into the sections until added.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Form {
    pub variant: String,
    pub free: crate::free_ui::FreeDraft,
    pub new_tag: String,
    pub doc_kind: Option<DocKind>,
    pub doc_path: String,
    pub doc_description: String,
    /// The user-defined property chosen to be added (HPRT-006).
    pub add_property: String,
    pub list_name: String,
    /// The crimp applicator row selected (HPRT-034).
    pub applicator: Option<String>,
    /// The accessory or alternative row selected (the Delete key removes it, HPRT-010).
    pub selected_link: Option<ObjectId>,
}

impl AppState {
    /// New variant (HPRT-003): opened for editing.
    pub fn new_harness_variant(&mut self, id: ObjectId) -> Result<ObjectId, String> {
        let (v, changes) = px::new_variant(self.library_doc()?, id)?;
        self.library_commit("New variant", changes)?;
        self.open_harness_part(v)?;
        Ok(v)
    }

    pub fn set_harness_variant(&mut self, id: ObjectId, v: &str) -> Result<(), String> {
        let c = px::set_variant(self.library_doc()?, id, v)?;
        self.library_commit("Variant", vec![c])
    }

    pub fn set_harness_free(&mut self, id: ObjectId, all: &[Free]) -> Result<(), String> {
        let o = self.library_doc()?.get(id).ok_or("No such part")?.clone();
        let all = px::mark_edited(&px::free_properties(&o), all);
        let c = px::set_free_properties(&o, &all)?;
        self.library_commit("Free properties", vec![c])
    }

    /// Tags (HPRT-006): one per line.
    pub fn set_harness_tags(&mut self, id: ObjectId, tags: &[String]) -> Result<(), String> {
        let mut v: Vec<String> = tags
            .iter()
            .map(|t| t.trim().to_string())
            .filter(|t| !t.is_empty())
            .collect();
        v.sort();
        v.dedup();
        self.library_commit(
            "Tags",
            vec![Change::set(
                id,
                seized_core::harness_navigator::TAGS_KEY,
                Value::Text(v.join("\n")),
            )],
        )
    }

    /// Load and Clear of the preview (HPRT-006): a bmp, png, jpg or gif image, or none.
    pub fn set_harness_preview(&mut self, id: ObjectId, path: &str) -> Result<(), String> {
        let p = path.trim();
        let ok = p.is_empty()
            || ["bmp", "png", "jpg", "jpeg", "gif"]
                .iter()
                .any(|e| p.to_lowercase().ends_with(&format!(".{e}")));
        if !ok {
            return Err("The preview is a bmp, png, jpg or gif image".into());
        }
        self.library_commit(
            "Preview",
            vec![Change::set(id, px::PREVIEW_KEY, Value::Text(p.into()))],
        )
    }

    /// Add (HPRT-007): an embedded document reads its file now.
    pub fn attach_part_document(
        &mut self,
        id: ObjectId,
        kind: DocKind,
        path: &str,
        description: &str,
    ) -> Result<(), String> {
        let data = if kind == DocKind::Embedded {
            Some(std::fs::read(path.trim()).map_err(|e| format!("{}: {e}", path.trim()))?)
        } else {
            None
        };
        let (_, c) = px::add_document(id, kind, path, data.as_deref(), description)?;
        self.library_commit("Attach document", vec![c])
    }

    /// Removes a document, an accessory or an alternative (HPRT-010: the Delete key).
    pub fn remove_harness_child(&mut self, id: ObjectId) -> Result<(), String> {
        self.library_commit("Remove", vec![Change::Remove(id)])
    }

    pub fn add_harness_link(
        &mut self,
        owner: ObjectId,
        kind: LinkKind,
        number: &str,
        variant: &str,
        amount: &str,
    ) -> Result<ObjectId, String> {
        let doc = self.library_doc()?;
        let (id, c) = match kind {
            LinkKind::Accessory => {
                px::add_accessory(doc, owner, number.trim(), variant.trim(), amount)?
            }
            LinkKind::Alternative => {
                px::add_alternative(doc, owner, number.trim(), variant.trim())?
            }
            LinkKind::List => {
                let list = px::lists(doc)
                    .into_iter()
                    .find(|l| l.text(px::LIST_NAME_KEY) == number.trim())
                    .ok_or_else(|| format!("There is no accessory list {}", number.trim()))?
                    .id;
                px::attach_list(doc, owner, list)?
            }
        };
        self.library_commit("Add", vec![c])?;
        Ok(id)
    }

    /// Create accessory list (HLIB-035).
    pub fn create_accessory_list(&mut self, name: &str) -> Result<ObjectId, String> {
        let root = self
            .harness_library
            .as_ref()
            .map(|l| l.db.root)
            .ok_or("Open a harness library first")?;
        let (id, c) = px::add_list(self.library_doc()?, root, name)?;
        self.library_commit("Accessory list", vec![c])?;
        Ok(id)
    }

    /// An accessory's count or length (HPRT-010).
    pub fn set_harness_link_amount(&mut self, id: ObjectId, amount: &str) -> Result<(), String> {
        let c = px::set_link_amount(id, amount)?;
        self.library_commit("Accessory", vec![c])
    }

    /// Opens an attached document with the program of its type (HPRT-007): an embedded one
    /// from a copy in the temporary folder, a web link in the browser.
    pub fn open_part_document(&self, id: ObjectId) -> Result<(), String> {
        let d = self.library_doc()?.get(id).ok_or("No such document")?;
        let path = match DocKind::of(d.text(px::DOC_KIND_KEY)).unwrap_or(DocKind::Linked) {
            DocKind::Web => {
                let url = d.text(px::DOC_PATH_KEY).trim();
                // Only a web address goes to the browser: a library from someone else must
                // not start a program through a made-up address.
                if !(url.starts_with("https://") || url.starts_with("http://")) {
                    return Err(format!("{url} is no web address"));
                }
                std::path::PathBuf::from(url)
            }
            DocKind::Linked => std::path::PathBuf::from(d.text(px::DOC_PATH_KEY)),
            DocKind::Embedded => px::unpack_document(d, &std::env::temp_dir())?,
        };
        crate::session::open_with_system(&path)
    }

    /// Sets a link's flag.
    pub fn set_harness_link(
        &mut self,
        id: ObjectId,
        key: &str,
        value: Value,
    ) -> Result<(), String> {
        self.library_commit("Accessory", vec![Change::set(id, key, value)])
    }
}

/// A checkbox for yes/no property `key` of link `r`.
fn link_flag(
    ui: &mut egui::Ui,
    r: &seized_core::object::Object,
    (key, name): (&'static str, &str),
    ask: &mut Option<Ask>,
) {
    let id = r.id;
    let mut v = r.get(key).and_then(Value::as_bool) == Some(true);
    if ui.checkbox(&mut v, "").accessible_name(name).changed() {
        *ask = Some(Box::new(move |s: &mut AppState| {
            s.set_harness_link(id, key, Value::Bool(v))
        }));
    }
}

/// A table of the links of `kind` under `owner`; Add opens the component navigator, the
/// Delete key and the context menu remove a row (HPRT-010).
fn links_table(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    w: &mut LibraryWindow,
    owner: ObjectId,
    kind: LinkKind,
    ask: &mut Option<Ask>,
) {
    let Ok(doc) = state.library_doc() else { return };
    let rows = px::links(doc, owner, kind);
    egui::Grid::new(("harness_links", owner, kind.key()))
        .striped(true)
        .show(ui, |ui| {
            ui.strong(i.tr("Part number"));
            ui.strong(i.tr("Variant"));
            if kind == LinkKind::Accessory {
                ui.strong(i.tr("Mandatory"));
                ui.strong(i.tr("Number/units"));
                ui.strong(i.tr("Place graphically"));
            }
            ui.end_row();
            for r in &rows {
                let id = r.id;
                let on = w.extras.selected_link == Some(id);
                let row = ui.selectable_label(on, r.text(px::LINK_NUMBER_KEY));
                if row.clicked() || row.secondary_clicked() {
                    w.extras.selected_link = Some(id);
                }
                row.context_menu(|ui| {
                    if ui.button(i.tr("Delete")).clicked() {
                        *ask = Some(Box::new(move |s: &mut AppState| s.remove_harness_child(id)));
                        ui.close();
                    }
                });
                ui.label(r.text(px::LINK_VARIANT_KEY));
                if kind == LinkKind::Accessory {
                    link_flag(ui, r, (px::LINK_MANDATORY_KEY, i.tr("Mandatory")), ask);
                    let shown = r.text(px::LINK_AMOUNT_KEY).to_string();
                    let field = format!("{}#{}", id.0, px::LINK_AMOUNT_KEY);
                    let text = w.fields.entry(field.clone()).or_insert(shown.clone());
                    let edit = ui
                        .add(text_field(text, 70.0))
                        .accessible_name(i.tr("Number/units"))
                        .on_hover_text(i.tr("A count, or a length such as 150 mm"));
                    if edit.lost_focus() && *text != shown {
                        let t = text.clone();
                        w.fields.remove(&field);
                        *ask = Some(Box::new(move |s: &mut AppState| {
                            s.set_harness_link_amount(id, &t)
                        }));
                    }
                    link_flag(
                        ui,
                        r,
                        (px::LINK_GRAPHICAL_KEY, i.tr("Place graphically")),
                        ask,
                    );
                }
                ui.end_row();
            }
        });
    if ui.button(i.tr("Add…")).clicked() {
        w.chooser = Some(Chooser::new(Purpose::Link(owner, kind)));
    }
}

/// Add of a user-defined property (HPRT-006): one the library defines and the part does not
/// have yet, with its value.
fn user_properties(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    w: &mut LibraryWindow,
    part: ObjectId,
    ask: &mut Option<Ask>,
) {
    let Ok(doc) = state.library_doc() else { return };
    let Some(o) = doc.get(part) else { return };
    let keys = crate::harness_library_view_ui::user_keys(doc);
    let caption = |k: &str| crate::harness_library_view_ui::caption(state, k);
    ui.strong(i.tr("User-defined properties"));
    let chosen = w.extras.add_property.clone();
    egui::Grid::new(("harness_user_properties", part)).show(ui, |ui| {
        for k in keys.iter().filter(|k| o.get(k).is_some() || **k == chosen) {
            ui.label(caption(k));
            let shown = state.harness_text(part, k);
            let text = w
                .fields
                .entry(format!("{}#{k}", part.0))
                .or_insert(shown.clone());
            if ui
                .add(text_field(text, 180.0))
                .accessible_name(caption(k))
                .lost_focus()
                && *text != shown
            {
                let (k, v) = (k.clone(), text.clone());
                *ask = Some(Box::new(move |s: &mut AppState| {
                    s.set_harness_text(part, &k, &v)
                }));
            }
            if ui.small_button(i.tr("Remove")).clicked() {
                if o.get(k).is_some() {
                    let k = k.clone();
                    *ask = Some(Box::new(move |s: &mut AppState| {
                        s.set_harness_text(part, &k, "")
                    }));
                }
                w.extras.add_property.clear();
            }
            ui.end_row();
        }
    });
    let free: Vec<&String> = keys.iter().filter(|k| o.get(k).is_none()).collect();
    if keys.is_empty() {
        ui.weak(i.tr("The library defines no properties of its own."));
    } else if !free.is_empty() {
        ui.menu_button(i.tr("Add property"), |ui| {
            for k in free {
                if ui.button(caption(k)).on_hover_text(k.as_str()).clicked() {
                    w.extras.add_property = k.clone();
                    ui.close();
                }
            }
        });
    }
}

/// The part editor's further sections for part `part`.
pub fn sections(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    w: &mut LibraryWindow,
    part: ObjectId,
    ask: &mut Option<Ask>,
) {
    let Ok(doc) = state.library_doc() else { return };
    let Some(o) = doc.get(part) else { return };
    // HLIB-040, HLIB-057: the part's 3D window and 2D windows.
    ui.horizontal(|ui| {
        if ui.button(i.tr("3D window")).clicked() {
            *ask = Some(Box::new(move |s: &mut AppState| s.open_part_window3d(part)));
        }
        if ui.button(i.tr("2D windows")).clicked() {
            *ask = Some(Box::new(move |s: &mut AppState| s.open_part_window2d(part)));
        }
    });
    // HPRT-003: variants.
    egui::CollapsingHeader::new(i.tr("Variants")).show(ui, |ui| {
        ui.horizontal(|ui| {
            for v in px::variants(doc, o) {
                ui.label(format!(
                    "{} {}",
                    seized_core::parts::Part(v).number(),
                    seized_core::parts::Part(v).variant()
                ));
            }
        });
        let f = &mut w.extras;
        ui.horizontal(|ui| {
            if ui.button(i.tr("New variant")).clicked() {
                *ask = Some(Box::new(move |s: &mut AppState| {
                    s.new_harness_variant(part).map(drop)
                }));
            }
            ui.add(
                text_field(&mut f.variant, 180.0)
                    .hint_text(i.tr("Variant identifier"))
                    .desired_width(50.0),
            );
            if ui.button(i.tr("Set")).clicked() {
                let v = f.variant.clone();
                *ask = Some(Box::new(move |s: &mut AppState| {
                    s.set_harness_variant(part, &v)
                }));
            }
        });
    });
    // HPRT-006: additional info.
    egui::CollapsingHeader::new(i.tr("Additional info")).show(ui, |ui| {
        user_properties(state, ui, i, w, part, ask);
        ui.separator();
        ui.strong(i.tr("Free properties"));
        let f = &mut w.extras;
        let names = px::used_names(doc.of_class(seized_core::parts::CLASS), px::FREE_KEY);
        if let Some(all) = crate::free_ui::editor(
            ui,
            i,
            ("harness_part_free", part),
            &px::free_properties(o),
            &mut f.free,
            &names,
            !state.settings.bool(px::EDIT_FREE_SETTING),
        ) {
            *ask = Some(Box::new(move |s: &mut AppState| {
                s.set_harness_free(part, &all)
            }));
        }
        // Tags: new tag, and the library's tags to check.
        let mine: Vec<String> = o
            .text(seized_core::harness_navigator::TAGS_KEY)
            .lines()
            .map(|l| l.trim().to_string())
            .filter(|l| !l.is_empty())
            .collect();
        ui.horizontal_wrapped(|ui| {
            ui.label(i.tr("Tags"));
            for t in seized_core::harness_queries::tags(doc) {
                let mut on = mine.contains(&t);
                if ui.checkbox(&mut on, &t).changed() {
                    let mut next = mine.clone();
                    if on {
                        next.push(t.clone());
                    } else {
                        next.retain(|x| x != &t);
                    }
                    *ask = Some(Box::new(move |s: &mut AppState| {
                        s.set_harness_tags(part, &next)
                    }));
                }
            }
            ui.add(
                text_field(&mut f.new_tag, 180.0)
                    .hint_text(i.tr("New tag"))
                    .desired_width(80.0),
            );
            if ui.button(i.tr("Add")).clicked() {
                let mut next = mine.clone();
                next.push(f.new_tag.clone());
                *ask = Some(Box::new(move |s: &mut AppState| {
                    s.set_harness_tags(part, &next)
                }));
            }
        });
        ui.horizontal(|ui| {
            ui.label(i.tr("Preview"));
            let image = o.text(px::PREVIEW_KEY);
            ui.label(if image.is_empty() {
                i.tr("the part's drawing")
            } else {
                image
            });
            if ui.button(i.tr("Load…")).clicked()
                && let Some(p) = state
                    .picker
                    .open_file(&state.projects_dir, crate::picker::FileKind::Image)
            {
                let p = p.display().to_string();
                *ask = Some(Box::new(move |s: &mut AppState| {
                    s.set_harness_preview(part, &p)
                }));
            }
            if ui.button(i.tr("Clear")).clicked() {
                *ask = Some(Box::new(move |s: &mut AppState| {
                    s.set_harness_preview(part, "")
                }));
            }
        });
    });
    // HPRT-007: attached documents.
    egui::CollapsingHeader::new(i.tr("Attached documents")).show(ui, |ui| {
        let f = &mut w.extras;
        for d in px::documents(doc, part) {
            ui.horizontal(|ui| {
                let kind = DocKind::of(d.text(px::DOC_KIND_KEY)).unwrap_or(DocKind::Linked);
                let shown = if kind == DocKind::Embedded {
                    d.text(px::DOC_NAME_KEY)
                } else {
                    d.text(px::DOC_PATH_KEY)
                };
                let id = d.id;
                if ui
                    .selectable_label(false, shown)
                    .on_hover_text(i.tr("Double-click opens the document"))
                    .double_clicked()
                {
                    *ask = Some(Box::new(move |s: &mut AppState| s.open_part_document(id)));
                }
                ui.weak(d.text(px::DOC_DESCRIPTION_KEY));
                if kind == DocKind::Embedded {
                    ui.weak(i.tr("attached"));
                }
                if ui.small_button(i.tr("Remove")).clicked() {
                    *ask = Some(Box::new(move |s: &mut AppState| s.remove_harness_child(id)));
                }
            });
        }
        ui.horizontal(|ui| {
            let kind = f.doc_kind.unwrap_or(DocKind::Linked);
            for (k, label) in [
                (DocKind::Linked, "Link"),
                (DocKind::Embedded, "Download file"),
                (DocKind::Web, "Web link"),
            ] {
                if ui.radio(kind == k, i.tr(label)).clicked() {
                    f.doc_kind = Some(k);
                }
            }
        });
        ui.horizontal(|ui| {
            ui.add(
                text_field(&mut f.doc_path, 180.0)
                    .hint_text(i.tr("File or web address"))
                    .desired_width(180.0),
            );
            if f.doc_kind != Some(DocKind::Web)
                && ui.button(i.tr("Browse…")).clicked()
                && let Some(p) = state
                    .picker
                    .open_file(&state.projects_dir, crate::picker::FileKind::Document)
            {
                f.doc_path = p.display().to_string();
            }
            ui.add(
                text_field(&mut f.doc_description, 180.0)
                    .hint_text(i.tr("Description"))
                    .desired_width(100.0),
            );
            if ui.button(i.tr("Add")).clicked() {
                let (k, p, d) = (
                    f.doc_kind.unwrap_or(DocKind::Linked),
                    f.doc_path.clone(),
                    f.doc_description.clone(),
                );
                *ask = Some(Box::new(move |s: &mut AppState| {
                    s.attach_part_document(part, k, &p, &d)
                }));
            }
        });
    });
    // HPRT-010: accessories (with accessory lists) and alternatives.
    egui::CollapsingHeader::new(i.tr("Accessories")).show(ui, |ui| {
        links_table(state, ui, i, w, part, LinkKind::Accessory, ask);
        for l in px::links(doc, part, LinkKind::List) {
            ui.label(format!(
                "{} {}",
                i.tr("Accessory list"),
                l.text(px::LINK_NUMBER_KEY)
            ));
        }
    });
    egui::CollapsingHeader::new(i.tr("Alternative parts")).show(ui, |ui| {
        links_table(state, ui, i, w, part, LinkKind::Alternative, ask);
    });
    // The Delete key removes the selected accessory or alternative.
    if !ui.ctx().egui_wants_keyboard_input()
        && ui.input(|k| k.key_pressed(egui::Key::Delete))
        && let Some(id) = w.extras.selected_link.take()
    {
        *ask = Some(Box::new(move |s: &mut AppState| s.remove_harness_child(id)));
    }
}

/// The accessory lists tab of the library view (HLIB-035).
pub fn lists(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    w: &mut LibraryWindow,
    ask: &mut Option<Ask>,
) {
    let Ok(doc) = state.library_doc() else { return };
    egui::CollapsingHeader::new(i.tr("Accessory lists")).show(ui, |ui| {
        for l in px::lists(doc) {
            let missing = px::missing_members(doc, l.id).len();
            egui::CollapsingHeader::new(if missing > 0 {
                format!(
                    "{} ({} {})",
                    l.text(px::LIST_NAME_KEY),
                    missing,
                    i.tr("missing")
                )
            } else {
                l.text(px::LIST_NAME_KEY).to_string()
            })
            .id_salt(("harness_list", l.id))
            .show(ui, |ui| {
                links_table(state, ui, i, w, l.id, LinkKind::Accessory, ask);
                if let Some(part) = w.part
                    && ui.button(i.tr("Attach to the open part")).clicked()
                {
                    let name = l.text(px::LIST_NAME_KEY).to_string();
                    *ask = Some(Box::new(move |s: &mut AppState| {
                        s.add_harness_link(part, LinkKind::List, &name, "", "")
                            .map(drop)
                    }));
                }
            });
        }
        ui.horizontal(|ui| {
            ui.add(
                text_field(&mut w.extras.list_name, 180.0)
                    .hint_text(i.tr("Name"))
                    .desired_width(160.0),
            );
            if ui.button(i.tr("Create accessory list")).clicked() {
                let n = w.extras.list_name.clone();
                *ask = Some(Box::new(move |s: &mut AppState| {
                    s.create_accessory_list(&n).map(drop)
                }));
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::harness_library::ItemType;
    use seized_core::harness_part as hp;

    #[test]
    fn variants_documents_and_accessories_from_the_app() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_harness_library(tmp.path(), "Lib", "").unwrap();
        s.harness_window = Some(LibraryWindow::default());
        let data = |n: &str, c: &str| hp::NewItem {
            number: n.into(),
            category: c.into(),
            ..hp::NewItem::default()
        };
        let a = s
            .create_harness_item(ItemType::Connector, &data("C-1", "Connectors"))
            .unwrap();
        s.create_harness_item(ItemType::CavitySeal, &data("S-1", "Seals"))
            .unwrap();
        let v = s.new_harness_variant(a).unwrap();
        assert_eq!(s.harness_window.as_ref().unwrap().part, Some(v));
        assert!(s.set_harness_variant(v, "ABCD").is_err());
        // T10.17 AC: one document of each kind survives export and re-import.
        let file = tmp.path().join("sheet.txt");
        std::fs::write(&file, b"sheet").unwrap();
        s.attach_part_document(a, DocKind::Linked, "/net/c1.pdf", "")
            .unwrap();
        s.attach_part_document(a, DocKind::Embedded, file.to_str().unwrap(), "")
            .unwrap();
        s.attach_part_document(a, DocKind::Web, "https://example.com", "")
            .unwrap();
        let ids = s.harness_drafts();
        s.save_harness_parts(&ids, true).unwrap();
        let out = tmp.path().join("c.shlx");
        s.export_harness_library(
            &seized_core::harness_library_exchange::Scope::Parts(vec![a]),
            &out,
        )
        .unwrap();
        let s2_dir = tmp.path().join("second");
        std::fs::create_dir_all(&s2_dir).unwrap();
        let mut t = test_state(&s2_dir);
        t.create_harness_library(&s2_dir, "Empty", "").unwrap();
        t.harness_window = Some(LibraryWindow::default());
        let d = t.harness_import_dialog(out.to_str().unwrap()).unwrap();
        t.import_harness_library(&d).unwrap();
        let doc = t.library_doc().unwrap();
        let copy = doc
            .of_class(seized_core::parts::CLASS)
            .find(|p| seized_core::parts::Part(p).number() == "C-1")
            .unwrap();
        let docs = px::documents(doc, copy.id);
        assert_eq!(docs.len(), 3);
        let emb = docs
            .iter()
            .find(|d| d.text(px::DOC_KIND_KEY) == "embedded")
            .unwrap();
        assert_eq!(px::embedded_bytes(emb).unwrap(), b"sheet");
        // T10.17 AC: an accessory of 150 mm removed again; another type refused as an
        // alternative.
        let acc = s
            .add_harness_link(a, LinkKind::Accessory, "S-1", "", "150 mm")
            .unwrap();
        s.remove_harness_child(acc).unwrap();
        assert!(px::links(s.library_doc().unwrap(), a, LinkKind::Accessory).is_empty());
        assert!(
            s.add_harness_link(a, LinkKind::Alternative, "S-1", "", "")
                .is_err()
        );
        assert!(s.create_accessory_list(&"n".repeat(41)).is_err());
    }
}
