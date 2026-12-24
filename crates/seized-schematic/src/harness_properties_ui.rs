//! The Properties section of harness project nodes (T10.33; spec HPRJ-017, HPRJ-097): a
//! preview, which is an image copied into the project folder or, for a 3D document without
//! one, its parts drawn in the preview layout's view, and the node's free properties.

use std::path::{Path, PathBuf};

use eframe::egui;
use seized_core::command::Change;
use seized_core::harness_doc as hd;
use seized_core::harness_doc_prefs as prefs;
use seized_core::harness_part_extras::{self as px, Free};
use seized_core::harness_preview::{self as pv, Kept, Layout, View};
use seized_core::harness_project as hpj;
use seized_core::object::ObjectId;
use seized_core::value::Value;
use seized_store::harness_files as hf;

use crate::harness_library_ui::Ask;
use crate::state::AppState;

/// The image types a preview can be (HPRJ-017).
pub const IMAGE_TYPES: [&str; 5] = ["bmp", "png", "jpg", "jpeg", "gif"];

/// What the section holds between frames: the new free property and the image to add.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PropsDraft {
    pub free: crate::free_ui::FreeDraft,
    pub image: String,
}

impl AppState {
    /// Sets the free properties of the project root, a variant or a document (HPRJ-017).
    pub fn set_harness_node_free(&mut self, id: ObjectId, all: &[Free]) -> Result<(), String> {
        let c = px::set_free(id, hpj::FREE_KEY, all)?;
        self.harness_project_commit("Free properties", vec![c])
    }

    /// Add and Clear of a node's preview (HPRJ-017): `source` copied into the project folder,
    /// or none to go back to the drawn preview.
    pub fn set_harness_node_preview(
        &mut self,
        id: ObjectId,
        source: Option<&Path>,
    ) -> Result<(), String> {
        let value = match source {
            Some(src) => {
                let ext = src
                    .extension()
                    .map(|e| e.to_string_lossy().to_lowercase())
                    .unwrap_or_default();
                if !IMAGE_TYPES.contains(&ext.as_str()) {
                    return Err(format!("A preview is a {} image", IMAGE_TYPES.join(", ")));
                }
                let folder = self.harness_folder()?;
                let sep = self.settings.text(hpj::FILE_INDEX_SEPARATOR_SETTING);
                let name =
                    hf::copy_in(&folder, hf::PREVIEW_DIR, src, &sep).map_err(|e| e.to_string())?;
                Some(Value::Text(name))
            }
            None => None,
        };
        let c = Change::SetProp {
            id,
            key: hpj::PREVIEW_KEY.into(),
            slot: 0,
            value,
        };
        self.harness_project_commit("Preview", vec![c])
    }

    /// Node `id`'s preview image in the project folder, if it has one.
    pub fn harness_node_preview_file(&self, id: ObjectId) -> Option<PathBuf> {
        let name = self.session()?.doc.get(id)?.text(hpj::PREVIEW_KEY);
        if name.is_empty() {
            return None;
        }
        Some(self.harness_folder().ok()?.join(hf::PREVIEW_DIR).join(name))
    }

    /// The view the preview of 3D document `id` is drawn in (HDOC-073). A document that
    /// lacks what its choice needs shows everything.
    fn harness_preview_view(&self, id: ObjectId) -> View {
        let layout = Layout::of(&self.settings.text(pv::LAYOUT_SETTING));
        let Some(doc) = self.session().map(|s| &s.doc) else {
            return View::All(layout);
        };
        let choice = doc
            .get(id)
            .filter(|o| o.class == hpj::DOCUMENT_CLASS)
            .map(|o| (prefs::text(o, prefs::PREVIEW_KEY), o.text(pv::KEPT_KEY)));
        match choice {
            Some((c, kept)) if c == prefs::PREVIEW_CURRENT => Kept::parse(kept).map(View::Kept),
            Some((c, _)) if c == prefs::PREVIEW_BACKGROUND => {
                seized_core::harness_background::extent(doc, id)
                    .map(|(lo, hi)| View::Within(layout, [lo.x, lo.y, lo.z], [hi.x, hi.y, hi.z]))
            }
            _ => None,
        }
        .unwrap_or(View::All(layout))
    }

    /// Keeps the 3D view as it is now for the preview of the open document (HDOC-073).
    pub fn keep_harness_preview_view(&mut self) -> Result<(), String> {
        let id = self.required_harness_document()?;
        let c = &self.view3d.camera;
        let (right, up, _) = c.basis();
        let half = |px: u32| (f64::from(px) * c.scale / 2.0).max(1e-3);
        let size = self.view3d.size_px;
        let kept = Kept {
            right: [right.x, right.y, right.z],
            up: [up.x, up.y, up.z],
            middle: [c.target.x, c.target.y, c.target.z],
            half: [half(size.0), half(size.1)],
        };
        let changes = vec![
            prefs::set(
                id,
                prefs::of(prefs::PREVIEW_KEY),
                Value::Text(prefs::PREVIEW_CURRENT.into()),
            )?,
            seized_core::command::Change::set(id, pv::KEPT_KEY, Value::Text(kept.text())),
        ];
        self.harness_project_commit("Preview", changes)
    }

    /// The drawn preview of 3D document `id` (HPRJ-097): its shown parts' boxes, in the unit
    /// square. Empty for anything else.
    pub fn harness_node_preview_lines(&self, id: ObjectId) -> Vec<[[f64; 2]; 2]> {
        let Some(doc) = self.session().map(|s| &s.doc) else {
            return Vec::new();
        };
        let boxes: Vec<([f64; 3], [f64; 3])> = doc
            .children(id)
            .filter(|o| o.class == hd::PLACEMENT_CLASS && !hd::hidden(o))
            .map(|o| {
                let (lo, hi) = self.harness_bounds(doc, o);
                ([lo.x, lo.y, lo.z], [hi.x, hi.y, hi.z])
            })
            .collect();
        pv::lines(&boxes, &self.harness_preview_view(id))
    }

    /// Node `id`'s preview image as a texture, decoded once per file version.
    pub(crate) fn harness_node_preview_texture(
        &mut self,
        ctx: &egui::Context,
        id: ObjectId,
    ) -> Option<egui::TextureId> {
        let file = self.harness_node_preview_file(id)?;
        self.images.texture(ctx, &file)
    }
}

/// The Properties section of node `id` (HPRJ-017): the preview (`texture` when it has an
/// image) and the free properties, editable when `editable`.
#[allow(clippy::too_many_arguments)]
pub fn section(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    id: ObjectId,
    texture: Option<egui::TextureId>,
    editable: bool,
    d: &mut PropsDraft,
    asks: &mut Vec<Ask>,
) {
    let Some(o) = state.session().and_then(|s| s.doc.get(id)) else {
        return;
    };
    ui.strong(i.tr("Properties"));
    let size = egui::vec2(160.0, 120.0);
    match texture {
        Some(t) => {
            ui.add(egui::Image::new((t, size)).maintain_aspect_ratio(true));
        }
        None => {
            let lines = state.harness_node_preview_lines(id);
            let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
            let painter = ui.painter_at(rect);
            painter.rect_stroke(
                rect,
                0.0,
                ui.visuals().widgets.noninteractive.bg_stroke,
                egui::StrokeKind::Inside,
            );
            let inner = rect.shrink(6.0);
            let side = inner.width().min(inner.height());
            let origin = inner.center() - egui::vec2(side, side) / 2.0;
            let stroke = egui::Stroke::new(1.0, ui.visuals().text_color());
            for [a, b] in lines {
                let at = |p: [f64; 2]| origin + egui::vec2(p[0] as f32, p[1] as f32) * side;
                painter.line_segment([at(a), at(b)], stroke);
            }
        }
    }
    if editable {
        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut d.image)
                    .hint_text(i.tr("Image file"))
                    .desired_width(150.0),
            );
            if ui.button(i.tr("Add")).clicked() {
                let file = PathBuf::from(d.image.trim());
                asks.push(Box::new(move |s: &mut AppState| {
                    s.set_harness_node_preview(id, Some(&file))
                }));
            }
            if ui.button(i.tr("Clear")).clicked() {
                asks.push(Box::new(move |s: &mut AppState| {
                    s.set_harness_node_preview(id, None)
                }));
            }
        });
    }
    let names = state
        .session()
        .map(|s| hpj::used_free_names(&s.doc))
        .unwrap_or_default();
    if let Some(all) = crate::free_ui::editor(
        ui,
        i,
        ("harness_node_free", id),
        &px::free_list(o.text(hpj::FREE_KEY)),
        &mut d.free,
        &names,
        !editable,
    ) {
        asks.push(Box::new(move |s: &mut AppState| {
            s.set_harness_node_free(id, &all)
        }));
    }
}

#[cfg(test)]
mod tests {
    use crate::actions::tests::test_state;
    use seized_core::harness_part_extras::{self as px, FreeType};
    use seized_core::harness_preview as pv;
    use seized_core::harness_project as hpj;
    use seized_core::value::Value;

    #[test]
    fn free_properties_a_preview_image_and_the_drawn_preview_by_layout() {
        // HPRJ-017 AC: a Date free property defaults to today.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let lib = s.create_harness_library(tmp.path(), "Lib", "").unwrap();
        let folder = s
            .create_harness_project(
                &tmp.path().join("work"),
                "Car",
                &["Sedan".to_string()],
                Some(&lib.display().to_string()),
                hpj::Flavour::Harness,
            )
            .unwrap();
        let doc = &s.session().unwrap().doc;
        let variant = hpj::variants(doc)[0].id;
        let ws = hpj::documents(doc, variant, hpj::DocKind::Workspace)[0].id;
        let row = crate::free_ui::new_row("Due", FreeType::Date);
        s.set_harness_node_free(ws, &[row]).unwrap();
        let o = s.session().unwrap().doc.get(ws).unwrap();
        let free = px::free_list(o.text(hpj::FREE_KEY));
        assert_eq!(free[0].value, crate::free_ui::today());
        assert_eq!(
            hpj::used_free_names(&s.session().unwrap().doc),
            ["Due".to_string()]
        );
        // HPRJ-097 AC: the drawn preview follows the preview layout.
        crate::harness_place_ui::tests::library_connector(&mut s, "C-1");
        s.place_harness_part(
            ws,
            crate::harness_place_ui::Source::Library,
            "C-1",
            "",
            seized_core::harness_navigator::At::Free([0.0; 3]),
        )
        .unwrap();
        s.set_setting(pv::LAYOUT_SETTING, Value::Text("top".into()))
            .unwrap();
        let top = s.harness_node_preview_lines(ws);
        s.set_setting(pv::LAYOUT_SETTING, Value::Text("front".into()))
            .unwrap();
        let front = s.harness_node_preview_lines(ws);
        assert_eq!(top.len(), 12);
        assert_ne!(top, front);
        // Add copies the image into the project folder; Clear goes back to the drawing.
        let png = tmp.path().join("shot.png");
        std::fs::write(&png, b"\x89PNG").unwrap();
        s.set_harness_node_preview(ws, Some(&png)).unwrap();
        let file = s.harness_node_preview_file(ws).unwrap();
        assert!(
            file.starts_with(&folder) && file.exists(),
            "{}",
            file.display()
        );
        assert!(
            s.set_harness_node_preview(ws, Some(&tmp.path().join("x.txt")))
                .is_err()
        );
        s.set_harness_node_preview(ws, None).unwrap();
        assert!(s.harness_node_preview_file(ws).is_none());
    }
}
