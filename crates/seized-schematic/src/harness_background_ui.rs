//! Drawings and images behind harness 3D documents in the desktop (T10.34; spec HPRJ-047,
//! HPRJ-048): a drawing (DXF, or DWG through the converter) or an image (bmp, gif, jpg, png)
//! is chosen, then placed by its lower-left corner and its width, or by two corners, clicked
//! or typed. The project folder gets a copy, a DWG's as DXF. Their properties are those of
//! the object chosen in the tree; the 3D view reads each file once per version.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

use eframe::egui;
use seized_core::command::Change;
use seized_core::harness_background::{self as bg, Kind};
use seized_core::object::ObjectId;
use seized_core::value::Value;
use seized_geom::texture::Image;
use seized_geom::view3d::{Mesh, Vec3, v3};
use seized_store::harness_files as hf;

use crate::handles3d::PREVIEW;
use crate::harness_dimension_ui::number;
use crate::harness_library_ui::Ask;
use crate::picker::FileKind;
use crate::state::AppState;
use crate::viewport3d::{Click, Mark3d};

/// The image types an image background can be (HPRJ-048).
pub const IMAGE_TYPES: [&str; 5] = ["bmp", "gif", "jpg", "jpeg", "png"];
/// An image is drawn from at most this many pixels across and down.
const IMAGE_PIXELS: u32 = 1024;

/// A line from one point to another in a drawing's unit square.
type Segment = [[f64; 2]; 2];

/// What a background file looks like, read once per file version.
#[derive(Debug, Clone)]
enum Look {
    /// A drawing's lines in its unit square.
    Lines(Vec<Segment>),
    Image(Picture),
}

/// An image and the texture made of it for the shape it was drawn in last.
#[derive(Debug, Clone)]
struct Picture {
    pixels: Arc<Image>,
    drawn: Option<((f64, f64), Arc<Image>)>,
}

/// A drawing or image read from its file.
#[derive(Debug, Clone)]
struct Source {
    kind: Kind,
    /// The name of the project's copy, before an index makes it unique.
    name: PathBuf,
    /// What the copy holds: a DWG as the DXF the converter made of it.
    bytes: Arc<Vec<u8>>,
    /// Its own size: mm of a drawing, pixels of an image.
    natural: (f64, f64),
}

/// A drawing or image waiting for its place.
#[derive(Debug, Clone)]
pub struct Placing {
    source: Source,
    /// The corner clicked first.
    first: Option<[f64; 2]>,
    /// What is typed: X, Y, width, height.
    fields: [String; 4],
    message: Option<String>,
}

impl Placing {
    /// Lower-left corner and width of the drawing or image between the first corner and `to`.
    fn spanned(&self, to: [f64; 2]) -> Option<([f64; 2], f64)> {
        let a = self.first?;
        Some(match self.source.kind {
            // HPRJ-047: the first click is the lower-left corner.
            Kind::Drawing => (a, (to[0] - a[0]).abs()),
            Kind::Image => {
                let (at, width) = bg::by_corners(a, to);
                // Towards the second corner, whatever height the ratio gives.
                let height = width * self.source.natural.1 / self.source.natural.0;
                let y = if to[1] < a[1] { a[1] - height } else { a[1] };
                ([at[0], y], width)
            }
        })
    }
}

/// Background files read, by path and modification time.
#[derive(Debug, Default)]
pub struct Cache {
    entries: HashMap<PathBuf, (Option<SystemTime>, Option<Look>)>,
}

/// A DXF drawing's own size and its lines in its unit square (HPRJ-047).
fn read_drawing(bytes: &[u8]) -> Result<((f64, f64), Vec<Segment>), String> {
    let d = seized_io::dxf::import(bytes).map_err(|e| e.to_string())?;
    let (lo, hi) = d.bounds().ok_or("The drawing is empty")?;
    let (w, h) = (hi.x - lo.x, hi.y - lo.y);
    if w <= 0.0 || h <= 0.0 {
        return Err("The drawing has no extent".into());
    }
    let u = |p: seized_geom::Point| [(p.x - lo.x) / w, (p.y - lo.y) / h];
    let tol = w.max(h) / 500.0;
    let mut lines = Vec::new();
    for e in &d.elements {
        let runs: Vec<Vec<seized_geom::Point>> = match &e.drawn {
            seized_io::dxf::Drawn::Shape(s) => s.flatten(tol),
            seized_io::dxf::Drawn::Fill(p) => {
                let mut ring = p.clone();
                ring.extend(p.first().copied());
                vec![ring]
            }
            seized_io::dxf::Drawn::Text { .. } => Vec::new(),
        };
        for run in runs {
            lines.extend(run.windows(2).map(|w| [u(w[0]), u(w[1])]));
        }
    }
    Ok(((w, h), lines))
}

/// An image's own size in pixels and what it is drawn from (HPRJ-048).
fn read_image(bytes: &[u8]) -> Result<((f64, f64), Picture), String> {
    let img = image::load_from_memory(bytes).map_err(|e| e.to_string())?;
    let natural = (f64::from(img.width()), f64::from(img.height()));
    let small = if img.width().max(img.height()) > IMAGE_PIXELS {
        img.thumbnail(IMAGE_PIXELS, IMAGE_PIXELS)
    } else {
        img
    }
    .to_rgba8();
    let pixels = Arc::new(Image {
        width: small.width(),
        height: small.height(),
        pixels: small.pixels().map(|p| p.0).collect(),
    });
    Ok((
        natural,
        Picture {
            pixels,
            drawn: None,
        },
    ))
}

impl Picture {
    /// The texture for an area `size`, made again only when its shape changes.
    fn texture(&mut self, size: (f64, f64)) -> Arc<Image> {
        let ratio = |(w, h): (f64, f64)| w / h.max(1e-9);
        if let Some((of, t)) = &self.drawn
            && (ratio(*of) - ratio(size)).abs() < 1e-9 * ratio(size)
        {
            return t.clone();
        }
        let long = self.pixels.width.max(self.pixels.height).max(1);
        let texture = Arc::new(bg::squared(&self.pixels, size.0, size.1, long));
        self.drawn = Some((size, texture.clone()));
        texture
    }
}

impl Cache {
    fn look(&mut self, file: &Path, kind: Kind) -> Option<&mut Look> {
        let modified = std::fs::metadata(file).and_then(|m| m.modified()).ok();
        let known = self.entries.get(file).is_some_and(|(m, _)| *m == modified);
        if known {
            return self.entries.get_mut(file)?.1.as_mut();
        }
        let look = std::fs::read(file).ok().and_then(|b| match kind {
            Kind::Drawing => read_drawing(&b).ok().map(|(_, lines)| Look::Lines(lines)),
            Kind::Image => read_image(&b).ok().map(|(_, p)| Look::Image(p)),
        });
        let entry = self.entries.entry(file.to_path_buf()).or_default();
        *entry = (modified, look);
        entry.1.as_mut()
    }
}

/// The ink drawings are shown in.
const DRAWING_COLOR: [f32; 4] = [0.35, 0.35, 0.4, 1.0];

impl AppState {
    /// Import > Drawing or Image: `source` is read and waits for its place.
    pub fn start_harness_background(&mut self, kind: Kind, file: &Path) -> Result<(), String> {
        self.required_harness_document()?;
        let source = self.read_background(kind, file)?;
        let natural = source.natural;
        self.harness_clicks_anew();
        // As large as it is, an image at 96 pixels to the inch.
        let mm = bg::natural_mm(kind, 1.0);
        self.harness_background_placing = Some(Placing {
            source,
            first: None,
            fields: [0.0, 0.0, natural.0 * mm, natural.1 * mm].map(shown),
            message: None,
        });
        Ok(())
    }

    /// Asks for the file of a drawing or image to place.
    fn choose_harness_background(&mut self, kind: Kind) -> Result<(), String> {
        self.required_harness_document()?;
        let filter = match kind {
            Kind::Drawing => FileKind::Cad,
            Kind::Image => FileKind::Image,
        };
        match self.picker.open_file(&self.projects_dir.clone(), filter) {
            Some(f) => self.start_harness_background(kind, &f),
            None => Ok(()),
        }
    }

    fn read_background(&self, kind: Kind, file: &Path) -> Result<Source, String> {
        let failed = |e: String| format!("{}: {e}", file.display());
        let mut name = PathBuf::from(file.file_name().unwrap_or_default());
        let (bytes, natural) = match kind {
            Kind::Drawing => {
                let converter = self.settings.text(crate::dxf_ui::CONVERTER_SETTING);
                let bytes = crate::dxf_import_ui::dxf_bytes(file, &converter, &self.i18n)?;
                let natural = read_drawing(&bytes).map_err(failed)?.0;
                name.set_extension("dxf");
                (bytes, natural)
            }
            Kind::Image => {
                let ext = file.extension().unwrap_or_default().to_string_lossy();
                if !IMAGE_TYPES.contains(&ext.to_lowercase().as_str()) {
                    return Err(format!("An image is a {} file", IMAGE_TYPES.join(", ")));
                }
                let bytes = std::fs::read(file).map_err(|e| failed(e.to_string()))?;
                let natural = read_image(&bytes).map_err(failed)?.0;
                (bytes, natural)
            }
        };
        Ok(Source {
            kind,
            name,
            bytes: Arc::new(bytes),
            natural,
        })
    }

    /// Takes the 3D view's click while a drawing or image waits for its place. `true` when
    /// taken.
    pub(crate) fn take_harness_background_click(&mut self) -> bool {
        if self.open_harness_document_id().is_none() || self.harness_background_placing.is_none() {
            return false;
        }
        let Some(c) = self.view3d.clicked.take() else {
            return false;
        };
        if let Some(to) = self.harness_background_point(&c) {
            let Some(p) = &mut self.harness_background_placing else {
                return true;
            };
            match p.spanned(to) {
                None => {
                    p.first = Some(to);
                    p.fields[0] = shown(to[0]);
                    p.fields[1] = shown(to[1]);
                }
                Some((at, width)) => self.place_harness_background(at, width),
            }
        }
        true
    }

    /// Where `c` meets the plane the backgrounds lie on.
    fn harness_background_point(&self, c: &Click) -> Option<[f64; 2]> {
        let p = c.ray().on_plane(Vec3::default(), v3(0.0, 0.0, 1.0))?;
        Some([p.x, p.y])
    }

    /// Puts what waits at `at`, `width` wide; what is wrong stands in its window.
    fn place_harness_background(&mut self, at: [f64; 2], width: f64) {
        let Some(p) = self.harness_background_placing.clone() else {
            return;
        };
        let r = self
            .required_harness_document()
            .and_then(|document| self.add_background(document, &p.source, at, width));
        match (r, &mut self.harness_background_placing) {
            (Ok(id), placing) => {
                *placing = None;
                self.selection3d = vec![id];
            }
            (Err(e), Some(p)) => p.message = Some(e),
            (Err(_), None) => {}
        }
    }

    /// The outline of what waits, from its first corner to the pointer.
    pub(crate) fn harness_background_marks(&self, out: &mut Vec<Mark3d>, c: &Click) {
        let Some(p) = &self.harness_background_placing else {
            return;
        };
        let to = self.harness_background_point(c);
        let Some(([x, y], w)) = to.and_then(|to| p.spanned(to)) else {
            return;
        };
        let h = w * p.source.natural.1 / p.source.natural.0;
        out.push(Mark3d::Line {
            points: vec![
                v3(x, y, 0.0),
                v3(x + w, y, 0.0),
                v3(x + w, y + h, 0.0),
                v3(x, y + h, 0.0),
                v3(x, y, 0.0),
            ],
            color: PREVIEW,
            width: 2.0,
        });
        out.push(crate::handles3d::text(
            v3(x + w, y + h, 0.0),
            format!("{w:.1} × {h:.1} mm"),
        ));
    }

    /// The background made of `source`, copied into the project (HPRJ-047, HPRJ-048).
    fn add_background(
        &mut self,
        document: ObjectId,
        source: &Source,
        at: [f64; 2],
        width: f64,
    ) -> Result<ObjectId, String> {
        let title = source.name.file_stem().unwrap_or_default();
        let title = title.to_string_lossy();
        let add = |file: &str| {
            bg::add(
                document,
                source.kind,
                &title,
                file,
                source.natural,
                at,
                width,
            )
        };
        // Checked before the copy, so a refused import leaves no file behind.
        add("")?;
        let sep = self
            .settings
            .text(seized_core::harness_project::FILE_INDEX_SEPARATOR_SETTING);
        let folder = self.harness_folder()?;
        let file = hf::write_in(
            &folder,
            hf::BACKGROUND_DIR,
            &source.name,
            &source.bytes,
            &sep,
        )
        .map_err(|e| e.to_string())?;
        let (id, c) = add(&file)?;
        self.harness_project_commit("Import background", vec![c])?;
        Ok(id)
    }

    /// The changes setting property `key` of a background to `value`, where the other side
    /// follows the aspect ratio; none where it is a plain property (HPRJ-047, HPRJ-048).
    pub(crate) fn harness_background_changes(
        o: &seized_core::object::Object,
        key: &str,
        value: Option<&Value>,
    ) -> Option<Result<Vec<Change>, String>> {
        if o.class != bg::CLASS {
            return None;
        }
        let v = value.and_then(Value::as_dec);
        match key {
            bg::WIDTH_KEY => Some(bg::set_size(o, v, None)),
            bg::HEIGHT_KEY => Some(bg::set_size(o, None, v)),
            bg::SCALE_KEY => Some(match v {
                Some(v) => bg::set_scale(o, v),
                None => Err("A scale is a number".into()),
            }),
            bg::LOCKED_KEY => Some(bg::set_locked(
                o,
                value.and_then(Value::as_bool).unwrap_or(true),
            )),
            _ => None,
        }
    }

    /// The meshes of document `document`'s backgrounds, each with its key for the 3D view.
    pub(crate) fn harness_background_meshes(
        &mut self,
        document: ObjectId,
    ) -> Vec<(ObjectId, Mesh)> {
        let Ok(folder) = self.harness_folder() else {
            return Vec::new();
        };
        let Some(doc) = self.session().map(|s| &s.doc) else {
            return Vec::new();
        };
        let wanted: Vec<(seized_core::object::Object, PathBuf)> = bg::backgrounds(doc, document)
            .into_iter()
            .map(|o| {
                let f = folder.join(hf::BACKGROUND_DIR).join(o.text(bg::FILE_KEY));
                (o.clone(), f)
            })
            .collect();
        let mut out = Vec::new();
        for (o, file) in wanted {
            let mesh = match self.harness_backgrounds.look(&file, bg::kind(&o)) {
                Some(Look::Lines(lines)) => bg::lines_mesh(&o, lines, DRAWING_COLOR),
                Some(Look::Image(p)) => {
                    let texture = p.texture(bg::size(&o));
                    bg::image_mesh(&o, texture)
                }
                None => continue,
            };
            out.push((o.id, mesh));
            out.extend(bg::border_mesh(&o).map(|m| (o.id, m)));
        }
        out
    }
}

/// `v` as a field shows it.
fn shown(v: f64) -> String {
    format!("{v:.2}")
}

/// The window of the drawing or image waiting for its place: its corner and size, typed or
/// clicked.
pub fn window(state: &mut AppState, ctx: &egui::Context) {
    let Some(mut p) = state.harness_background_placing.clone() else {
        return;
    };
    let i = state.i18n.clone();
    let mut open = true;
    let mut place = false;
    egui::Window::new(i.tr("Drawing or image"))
        .id(egui::Id::unique("harness_background"))
        .open(&mut open)
        .resizable(false)
        .anchor(egui::Align2::LEFT_BOTTOM, [12.0, -40.0])
        .show(ctx, |ui| {
            ui.strong(p.source.name.to_string_lossy());
            ui.label(i.tr(match (p.source.kind, p.first) {
                (Kind::Drawing, None) => "Click its lower-left corner",
                (Kind::Drawing, Some(_)) => "Click where its right edge goes, or type a size",
                (Kind::Image, None) => "Click its first corner",
                (Kind::Image, Some(_)) => "Click the opposite corner, or type a size",
            }));
            let ratio = p.source.natural.0 / p.source.natural.1;
            egui::Grid::new("harness_background_grid").show(ui, |ui| {
                for (k, label) in ["X (mm)", "Y (mm)", "Width (mm)", "Height (mm)"]
                    .into_iter()
                    .enumerate()
                {
                    let label = ui.label(i.tr(label));
                    let field = egui::TextEdit::singleline(&mut p.fields[k]).desired_width(80.0);
                    let r = ui.add(field).labelled_by(label.id);
                    // HPRJ-047: the aspect ratio holds, so one size gives the other.
                    if r.changed()
                        && k >= 2
                        && let Ok(v) = number(&p.fields[k])
                    {
                        p.fields[5 - k] = shown(if k == 2 { v / ratio } else { v * ratio });
                    }
                    let enter = ui.input(|x| x.key_pressed(egui::Key::Enter));
                    place |= r.lost_focus() && enter;
                    ui.end_row();
                }
            });
            place |= ui.button(i.tr("Place")).clicked();
            if let Some(m) = &p.message {
                ui.colored_label(ui.visuals().warn_fg_color, m);
            }
        });
    let typed: Result<Vec<f64>, String> = p.fields.iter().map(|t| number(t)).collect();
    if place {
        match &typed {
            Ok(_) => p.message = None,
            Err(e) => p.message = Some(e.clone()),
        }
    }
    state.harness_background_placing = open.then_some(p);
    if let (true, Ok(v)) = (place && open, typed) {
        state.place_harness_background([v[0], v[1]], v[2]);
    }
}

pub fn register(r: &mut seized_core::action::ActionRegistry<AppState>) {
    use seized_core::action::{ActionDef, ActionError};
    for (id, name, desc, kind) in [
        (
            "harness.import_drawing",
            "Import drawing",
            "Lay a DXF or DWG drawing behind the open 3D document",
            Kind::Drawing,
        ),
        (
            "harness.import_image",
            "Import image",
            "Lay a picture behind the open 3D document",
            Kind::Image,
        ),
    ] {
        r.register(
            ActionDef::new(id, name, desc).ui_only(),
            move |s: &mut AppState, _| {
                s.choose_harness_background(kind)
                    .map_err(ActionError::Failed)
            },
        );
        r.enabled_when(id, |s: &AppState| s.open_harness_document_id().is_some());
    }
}

/// The backgrounds section of the 3D document panel: a click chooses one, whose properties
/// then show.
pub fn section(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    document: ObjectId,
    asks: &mut Vec<Ask>,
) {
    let Ok(doc) = state.project_doc() else { return };
    egui::CollapsingHeader::new(i.tr("Drawings and images"))
        .id_salt(("harness_backgrounds", document))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                for (label, kind) in [
                    ("Import drawing", Kind::Drawing),
                    ("Import image", Kind::Image),
                ] {
                    if ui.button(i.tr(label)).clicked() {
                        asks.push(Box::new(move |s: &mut AppState| {
                            s.choose_harness_background(kind)
                        }));
                    }
                }
            });
            for o in bg::backgrounds(doc, document) {
                let id = o.id;
                let on = state.selection3d.contains(&id);
                if ui.selectable_label(on, o.text(bg::NAME_KEY)).clicked() {
                    asks.push(Box::new(move |s: &mut AppState| {
                        s.selection3d = vec![id];
                        Ok(())
                    }));
                }
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::harness_project as hpj;

    #[test]
    fn a_dxf_and_an_image_behind_a_workdesk() {
        // HPRJ-047, HPRJ-048 AC.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let folder = s
            .create_harness_project(
                tmp.path(),
                "Car",
                &["A".to_string()],
                None,
                hpj::Flavour::Harness,
            )
            .unwrap();
        let doc = &s.session().unwrap().doc;
        let v = hpj::variants(doc)[0].id;
        let desk = hpj::documents(doc, v, hpj::DocKind::Workdesk)[0].id;
        // A 200 × 100 rectangle.
        let dxf = tmp.path().join("board.dxf");
        let mut text = String::from("0\nSECTION\n2\nENTITIES\n");
        for (a, b) in [
            ((0, 0), (200, 0)),
            ((200, 0), (200, 100)),
            ((200, 100), (0, 100)),
            ((0, 100), (0, 0)),
        ] {
            text.push_str(&format!(
                "0\nLINE\n8\n0\n10\n{}\n20\n{}\n11\n{}\n21\n{}\n",
                a.0, a.1, b.0, b.1
            ));
        }
        text.push_str("0\nENDSEC\n0\nEOF\n");
        std::fs::write(&dxf, text).unwrap();
        s.open_harness_document(desk).unwrap();
        s.start_harness_background(Kind::Drawing, &dxf).unwrap();
        s.place_harness_background([10.0, 20.0], 200.0);
        let d = s.selection3d[0];
        let o = s.session().unwrap().doc.get(d).unwrap();
        assert!(
            folder
                .join(hf::BACKGROUND_DIR)
                .join(o.text(bg::FILE_KEY))
                .exists()
        );
        // Width 500: the height follows.
        s.set_harness_object_text(d, bg::WIDTH_KEY, "500").unwrap();
        let o = s.session().unwrap().doc.get(d).unwrap();
        assert_eq!(o.get(bg::HEIGHT_KEY).and_then(Value::as_dec), Some(250.0));
        assert!(s.set_harness_object_text(d, bg::LOCKED_KEY, "no").is_err());
        assert!(
            s.start_harness_background(Kind::Drawing, &tmp.path().join("x.dwg"))
                .is_err()
        );
        // An image by two corners, then unlocked to a different shape.
        let png = tmp.path().join("photo.png");
        image::RgbaImage::from_pixel(64, 32, image::Rgba([200, 10, 10, 255]))
            .save(&png)
            .unwrap();
        s.start_harness_background(Kind::Image, &png).unwrap();
        let p = s.harness_background_placing.as_mut().unwrap();
        // Dragged down: it hangs from the first corner.
        p.first = Some([0.0, 0.0]);
        assert_eq!(p.spanned([100.0, -80.0]), Some(([0.0, -50.0], 100.0)));
        let (at, width) = p.spanned([100.0, 80.0]).unwrap();
        s.place_harness_background(at, width);
        let img = s.selection3d[0];
        let o = s.session().unwrap().doc.get(img).unwrap();
        assert_eq!(o.get(bg::HEIGHT_KEY).and_then(Value::as_dec), Some(50.0));
        s.set_harness_object_text(img, bg::LOCKED_KEY, "no")
            .unwrap();
        s.set_harness_object_text(img, bg::HEIGHT_KEY, "80")
            .unwrap();
        let o = s.session().unwrap().doc.get(img).unwrap();
        assert_eq!(o.get(bg::HEIGHT_KEY).and_then(Value::as_dec), Some(80.0));
        // Both show in the 3D view.
        let meshes = s.harness_background_meshes(desk);
        assert_eq!(meshes.len(), 2);
        assert!(meshes.iter().all(|(_, m)| !m.triangles.is_empty()));
        // A border is a frame of its own around the image.
        s.set_harness_object_text(img, bg::BORDER_KEY, "#ff0000")
            .unwrap();
        assert_eq!(s.harness_background_meshes(desk).len(), 3);
    }
}
