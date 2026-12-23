//! The part editor's variants, additional info, attached documents, accessories and
//! alternatives, and the library's accessory lists (T10.17; spec HPRT-003, HPRT-006, HPRT-007,
//! HPRT-010, HLIB-035, HLIB-075).

use eframe::egui;
use seized_core::command::Change;
use seized_core::harness_part_extras::{self as px, DocKind, Free, LinkKind};
use seized_core::object::ObjectId;
use seized_core::value::Value;

use crate::harness_library_ui::{Ask, LibraryWindow};
use crate::state::AppState;

/// The texts typed into the sections until added.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Form {
    pub variant: String,
    pub free: crate::free_ui::FreeDraft,
    pub new_tag: String,
    pub preview: String,
    pub doc_kind: Option<DocKind>,
    pub doc_path: String,
    pub doc_description: String,
    pub link_number: String,
    pub link_variant: String,
    pub link_amount: String,
    pub list_name: String,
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
        let c = px::set_free_properties(&o, all)?;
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

    /// Sets a link's flag or amount.
    pub fn set_harness_link(
        &mut self,
        id: ObjectId,
        key: &str,
        value: Value,
    ) -> Result<(), String> {
        self.library_commit("Accessory", vec![Change::set(id, key, value)])
    }
}

/// A table of the links of `kind` under `owner`, with Add and the Delete key (HPRT-010).
fn links_table(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    f: &mut Form,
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
                let on = f.selected_link == Some(r.id);
                if ui
                    .selectable_label(on, r.text(px::LINK_NUMBER_KEY))
                    .clicked()
                {
                    f.selected_link = Some(r.id);
                }
                ui.label(r.text(px::LINK_VARIANT_KEY));
                if kind == LinkKind::Accessory {
                    let mut v =
                        r.get(px::LINK_MANDATORY_KEY).and_then(Value::as_bool) == Some(true);
                    if ui.checkbox(&mut v, "").changed() {
                        let id = r.id;
                        *ask = Some(Box::new(move |s: &mut AppState| {
                            s.set_harness_link(id, px::LINK_MANDATORY_KEY, Value::Bool(v))
                        }));
                    }
                    ui.label(r.text(px::LINK_AMOUNT_KEY));
                    let mut g =
                        r.get(px::LINK_GRAPHICAL_KEY).and_then(Value::as_bool) == Some(true);
                    if ui.checkbox(&mut g, "").changed() {
                        let id = r.id;
                        *ask = Some(Box::new(move |s: &mut AppState| {
                            s.set_harness_link(id, px::LINK_GRAPHICAL_KEY, Value::Bool(g))
                        }));
                    }
                }
                ui.end_row();
            }
        });
    ui.horizontal(|ui| {
        ui.add(
            egui::TextEdit::singleline(&mut f.link_number)
                .hint_text(i.tr("Part number"))
                .desired_width(110.0),
        );
        ui.add(
            egui::TextEdit::singleline(&mut f.link_variant)
                .hint_text(i.tr("Variant"))
                .desired_width(40.0),
        );
        if kind == LinkKind::Accessory {
            ui.add(
                egui::TextEdit::singleline(&mut f.link_amount)
                    .hint_text(i.tr("Count or length"))
                    .desired_width(70.0),
            );
        }
        if ui.button(i.tr("Add")).clicked() {
            let (n, v, a) = (
                f.link_number.clone(),
                f.link_variant.clone(),
                f.link_amount.clone(),
            );
            *ask = Some(Box::new(move |s: &mut AppState| {
                s.add_harness_link(owner, kind, &n, &v, &a).map(drop)
            }));
        }
    });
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
    let f = &mut w.extras;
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
        ui.horizontal(|ui| {
            if ui.button(i.tr("New variant")).clicked() {
                *ask = Some(Box::new(move |s: &mut AppState| {
                    s.new_harness_variant(part).map(drop)
                }));
            }
            ui.add(
                egui::TextEdit::singleline(&mut f.variant)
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
        let names = px::used_names(doc.of_class(seized_core::parts::CLASS), px::FREE_KEY);
        if let Some(all) = crate::free_ui::editor(
            ui,
            i,
            ("harness_part_free", part),
            &px::free_properties(o),
            &mut f.free,
            &names,
            false,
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
                egui::TextEdit::singleline(&mut f.new_tag)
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
            ui.label(o.text(px::PREVIEW_KEY));
            ui.add(egui::TextEdit::singleline(&mut f.preview).desired_width(140.0));
            if ui.button(i.tr("Load")).clicked() {
                let p = f.preview.clone();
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
        for d in px::documents(doc, part) {
            ui.horizontal(|ui| {
                let kind = DocKind::of(d.text(px::DOC_KIND_KEY)).unwrap_or(DocKind::Linked);
                let shown = if kind == DocKind::Embedded {
                    d.text(px::DOC_NAME_KEY)
                } else {
                    d.text(px::DOC_PATH_KEY)
                };
                ui.label(shown);
                ui.weak(d.text(px::DOC_DESCRIPTION_KEY));
                if kind == DocKind::Embedded {
                    ui.weak(i.tr("attached"));
                }
                if ui.small_button(i.tr("Remove")).clicked() {
                    let id = d.id;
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
                egui::TextEdit::singleline(&mut f.doc_path)
                    .hint_text(i.tr("File or web address"))
                    .desired_width(180.0),
            );
            ui.add(
                egui::TextEdit::singleline(&mut f.doc_description)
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
        links_table(state, ui, i, f, part, LinkKind::Accessory, ask);
        for l in px::links(doc, part, LinkKind::List) {
            ui.label(format!(
                "{} {}",
                i.tr("Accessory list"),
                l.text(px::LINK_NUMBER_KEY)
            ));
        }
    });
    egui::CollapsingHeader::new(i.tr("Alternative parts")).show(ui, |ui| {
        links_table(state, ui, i, f, part, LinkKind::Alternative, ask);
    });
    // The Delete key removes the selected accessory or alternative.
    if !ui.ctx().egui_wants_keyboard_input()
        && ui.input(|k| k.key_pressed(egui::Key::Delete))
        && let Some(id) = f.selected_link.take()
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
                links_table(state, ui, i, &mut w.extras, l.id, LinkKind::Accessory, ask);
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
                egui::TextEdit::singleline(&mut w.extras.list_name)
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
