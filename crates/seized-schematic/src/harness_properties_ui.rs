//! The Properties section of harness project nodes (T10.33; spec HPRJ-017, HPRJ-097): a
//! preview, which is an image copied into the project folder or, for a document without one,
//! what it shows now, a 3D document in the preview layout's view, and the node's free properties.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use eframe::egui;
use seized_core::command::Change;
use seized_core::harness_doc_prefs as prefs;
use seized_core::harness_part_extras::{self as px, Free};
use seized_core::harness_preview::{self as pv, Kept, Layout, View};
use seized_core::harness_project as hpj;
use seized_core::object::ObjectId;
use seized_core::value::Value;
use seized_store::harness_files as hf;

use crate::harness_library_ui::Ask;
use crate::picker::FileKind;
use crate::render3d::{Frame3d, Scene};
use crate::state::AppState;

/// The image types a preview can be (HPRJ-017).
pub const IMAGE_TYPES: [&str; 5] = ["bmp", "png", "jpg", "jpeg", "gif"];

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

    /// Node `id`'s preview (HPRJ-017): its image, else what the document shows now.
    pub(crate) fn harness_node_picture(&mut self, ctx: &egui::Context, id: ObjectId) -> Picture {
        if let Some(file) = self.harness_node_preview_file(id)
            && let Some(t) = self.images.texture(ctx, &file)
        {
            return Picture::Image(t);
        }
        let Some(doc) = self.session().map(|s| &s.doc) else {
            return Picture::Empty;
        };
        let revision = doc.revision();
        let of = doc.get(id).filter(|o| o.class == hpj::DOCUMENT_CLASS);
        let space = of.and_then(hpj::kind).is_some_and(|k| k.is_3d());
        let page = hpj::page_of(doc, id);
        if !space && page.is_none() {
            return Picture::Empty;
        }
        if let Some((r, p)) = self.harness_pictures.made.get(&id)
            && *r == revision
        {
            return p.clone();
        }
        let picture = match page {
            Some(page) => Picture::Page(Arc::new(self.page_lines(page))),
            None => {
                self.harness_pictures.scenes += 1;
                let meshes = self.harness_document_meshes(id);
                let scene = Scene::new(meshes, Vec::new(), self.harness_pictures.scenes);
                Picture::Space(Arc::new(scene))
            }
        };
        let made = &mut self.harness_pictures.made;
        made.retain(|_, (r, _)| *r == revision);
        made.insert(id, (revision, picture.clone()));
        picture
    }

    /// The lines on page `page`, its width and height taken as 1, from the top left.
    fn page_lines(&self, page: ObjectId) -> PageLines {
        let mut out = PageLines {
            ratio: 1.4,
            lines: Vec::new(),
        };
        let Some(doc) = self.session().map(|s| &s.doc) else {
            return out;
        };
        let (Some(o), Some(content)) = (doc.get(page), self.page_content(page)) else {
            return out;
        };
        let (w, h) = seized_core::plot_frame::of(doc, o).size_mm;
        out.ratio = (w / h) as f32;
        let at = |p: seized_geom::Point| [(p.x / w) as f32, (1.0 - p.y / h) as f32];
        // Finer than a pixel of a small picture shows nothing.
        let tolerance = w / 200.0;
        for item in content.items.iter().chain(&content.connections) {
            if item.handle || item.text.is_some() {
                continue;
            }
            for run in item.shape.flatten(tolerance) {
                out.lines
                    .extend(run.windows(2).map(|p| [at(p[0]), at(p[1])]));
            }
        }
        out
    }
}

/// The lines of a drawing's page for a small picture.
#[derive(Debug)]
pub struct PageLines {
    /// Width over height.
    ratio: f32,
    lines: Vec<[[f32; 2]; 2]>,
}

/// What stands for a node.
#[derive(Debug, Clone)]
pub enum Picture {
    Image(egui::TextureId),
    /// A 3D document as it is.
    Space(Arc<Scene>),
    /// A drawing as it is.
    Page(Arc<PageLines>),
    Empty,
}

/// The pictures made of documents, each for the project's state it shows.
#[derive(Debug, Default)]
pub struct Pictures {
    made: HashMap<ObjectId, (u64, Picture)>,
    /// Counts the scenes made, so the renderer never takes a new one for an old one.
    scenes: u64,
}

/// Draws `picture` of node `id` in a frame.
fn show(state: &AppState, ui: &mut egui::Ui, id: ObjectId, picture: &Picture) {
    let size = egui::vec2(160.0, 120.0);
    if let Picture::Image(t) = picture {
        ui.add(egui::Image::new((*t, size)).maintain_aspect_ratio(true));
        return;
    }
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    let painter = ui.painter_at(rect);
    match picture {
        Picture::Space(scene) => {
            let px = rect.size() * ui.ctx().pixels_per_point();
            let bounds = scene
                .bounds
                .map(|(lo, hi)| ([lo.x, lo.y, lo.z], [hi.x, hi.y, hi.z]));
            let view = state.harness_preview_view(id);
            if let Some(camera) = view.camera(bounds, (f64::from(px.x), f64::from(px.y))) {
                let frame = Frame3d {
                    key: egui::Id::unique(("harness_picture", id)),
                    size_px: [px.x.round() as u32, px.y.round() as u32],
                    quality: seized_core::view3d_settings::quality(&state.settings),
                    depth: scene.depth(&camera),
                    camera,
                    background: crate::viewport3d::background(&state.settings),
                    scene: scene.clone(),
                };
                painter.add(eframe::egui_wgpu::Callback::new_paint_callback(rect, frame));
            }
        }
        Picture::Page(page) => {
            let fit = egui::vec2(page.ratio, 1.0) * (size.x / page.ratio).min(size.y);
            let sheet = egui::Rect::from_center_size(rect.center(), fit).shrink(2.0);
            painter.rect_filled(sheet, 0.0, egui::Color32::WHITE);
            let stroke = egui::Stroke::new(0.7, egui::Color32::BLACK);
            for line in &page.lines {
                let ends = line.map(|[x, y]| sheet.min + sheet.size() * egui::vec2(x, y));
                painter.line_segment(ends, stroke);
            }
        }
        Picture::Image(_) | Picture::Empty => {}
    }
    let edge = ui.visuals().widgets.noninteractive.bg_stroke;
    painter.rect_stroke(rect, 0.0, edge, egui::StrokeKind::Inside);
}

/// The Properties section of node `id` (HPRJ-017): the preview `picture` and the free properties, editable when `editable`.
#[allow(clippy::too_many_arguments)]
pub fn section(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    id: ObjectId,
    picture: Picture,
    editable: bool,
    draft: &mut crate::free_ui::FreeDraft,
    asks: &mut Vec<Ask>,
) {
    let Some(o) = state.session().and_then(|s| s.doc.get(id)) else {
        return;
    };
    ui.strong(i.tr("Properties"));
    show(state, ui, id, &picture);
    if editable {
        ui.horizontal(|ui| {
            if ui.button(i.tr("Choose image…")).clicked()
                && let Some(file) = state.picker.open_file(&state.projects_dir, FileKind::Image)
            {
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
        draft,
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
        let ctx = egui::Context::default();
        let super::Picture::Space(scene) = s.harness_node_picture(&ctx, ws) else {
            panic!("a workspace shows its scene");
        };
        assert!(scene.bounds.is_some(), "the connector is in it");
        let again = s.harness_node_picture(&ctx, ws);
        assert!(matches!(again, super::Picture::Space(a) if std::sync::Arc::ptr_eq(&a, &scene)));
        let (lo, hi) = scene.bounds.unwrap();
        let bounds = Some(([lo.x, lo.y, lo.z], [hi.x, hi.y, hi.z]));
        let camera = |s: &crate::state::AppState| {
            let c = s.harness_preview_view(ws).camera(bounds, (160.0, 120.0));
            format!("{:?}", c.unwrap())
        };
        let top = camera(&s);
        s.set_setting(pv::LAYOUT_SETTING, Value::Text("front".into()))
            .unwrap();
        assert_ne!(top, camera(&s));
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
