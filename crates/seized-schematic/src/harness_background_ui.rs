//! Drawings and images behind harness 3D documents in the desktop (T10.34; spec HPRJ-047,
//! HPRJ-048): Import > Drawing (DXF) and Import > Image (bmp, gif, jpg, png), copied into the
//! project folder; their size with the aspect-ratio lock, border colour and removal in the
//! document panel; and their meshes in the 3D view, read from the file once per version.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use eframe::egui;
use seized_core::harness_background::{self as bg, Kind};
use seized_core::object::ObjectId;
use seized_geom::view3d::Mesh;
use seized_store::harness_files as hf;

use crate::harness_library_ui::Ask;
use crate::state::AppState;

/// The image types an image background can be (HPRJ-048).
pub const IMAGE_TYPES: [&str; 5] = ["bmp", "gif", "jpg", "jpeg", "png"];
/// An image is shown as at most this many cells across and down.
const IMAGE_CELLS: u32 = 48;

/// A line from one point to another in a drawing's unit square.
type Segment = [[f64; 2]; 2];

/// What a background file looks like, read once per file version.
#[derive(Debug, Clone)]
enum Look {
    /// A drawing's lines in its unit square.
    Lines(Vec<Segment>),
    /// An image's cells, row by row from the top.
    Cells(usize, usize, Vec<[f32; 4]>),
}

/// Background files read, by path and modification time.
#[derive(Debug, Default)]
pub struct Cache {
    entries: HashMap<PathBuf, (Option<SystemTime>, Option<Look>)>,
}

/// A DXF drawing's own size and its lines in its unit square (HPRJ-047).
fn read_drawing(bytes: &[u8]) -> Result<((f64, f64), Vec<Segment>), String> {
    let d = seized_io::dxf::import(bytes)?;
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

/// An image's own size in pixels and its cells (HPRJ-048).
fn read_image(path: &Path) -> Result<((f64, f64), Look), String> {
    let img = image::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let (w, h) = (img.width(), img.height());
    let small = img.thumbnail(IMAGE_CELLS, IMAGE_CELLS).to_rgba8();
    let cells = small
        .pixels()
        .map(|p| p.0.map(|c| f32::from(c) / 255.0))
        .collect();
    Ok((
        (f64::from(w), f64::from(h)),
        Look::Cells(small.width() as usize, small.height() as usize, cells),
    ))
}

impl Cache {
    fn look(&mut self, file: &Path, kind: Kind) -> Option<Look> {
        let modified = std::fs::metadata(file).and_then(|m| m.modified()).ok();
        if let Some((m, l)) = self.entries.get(file)
            && *m == modified
        {
            return l.clone();
        }
        let look = match kind {
            Kind::Drawing => std::fs::read(file)
                .ok()
                .and_then(|b| read_drawing(&b).ok())
                .map(|(_, lines)| Look::Lines(lines)),
            Kind::Image => read_image(file).ok().map(|(_, l)| l),
        };
        self.entries
            .insert(file.to_path_buf(), (modified, look.clone()));
        look
    }
}

/// The ink drawings are shown in.
const DRAWING_COLOR: [f32; 4] = [0.35, 0.35, 0.4, 1.0];

impl AppState {
    /// Import > Drawing (HPRJ-047): DXF `source` copied into the project, its lower-left
    /// corner at `at`, at its own size or `width` wide.
    pub fn import_harness_drawing(
        &mut self,
        document: ObjectId,
        source: &Path,
        at: [f64; 2],
        width: Option<f64>,
    ) -> Result<ObjectId, String> {
        let ext = source
            .extension()
            .map(|e| e.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        match ext.as_str() {
            "dxf" => {}
            "dwg" => return Err("DWG drawings are not read; save the drawing as DXF".into()),
            _ => return Err("A drawing is a DXF file".into()),
        }
        let bytes = std::fs::read(source).map_err(|e| format!("{}: {e}", source.display()))?;
        let (natural, _) = read_drawing(&bytes)?;
        self.add_background(
            document,
            Kind::Drawing,
            source,
            natural,
            at,
            width.unwrap_or(natural.0),
        )
    }

    /// Import > Image (HPRJ-048): `source` copied into the project, placed by two opposite
    /// corners with its aspect ratio.
    pub fn import_harness_image(
        &mut self,
        document: ObjectId,
        source: &Path,
        a: [f64; 2],
        b: [f64; 2],
    ) -> Result<ObjectId, String> {
        let ext = source
            .extension()
            .map(|e| e.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        if !IMAGE_TYPES.contains(&ext.as_str()) {
            return Err(format!("An image is a {} file", IMAGE_TYPES.join(", ")));
        }
        let (natural, _) = read_image(source)?;
        let (at, width) = bg::by_corners(a, b);
        self.add_background(document, Kind::Image, source, natural, at, width)
    }

    fn add_background(
        &mut self,
        document: ObjectId,
        kind: Kind,
        source: &Path,
        natural: (f64, f64),
        at: [f64; 2],
        width: f64,
    ) -> Result<ObjectId, String> {
        let name = source
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        // Checked before the copy, so a refused import leaves no file behind.
        bg::add(document, kind, &name, "", natural, at, width)?;
        let sep = self
            .settings
            .text(seized_core::harness_project::FILE_INDEX_SEPARATOR_SETTING);
        let file = hf::copy_in(&self.harness_folder()?, hf::BACKGROUND_DIR, source, &sep)
            .map_err(|e| e.to_string())?;
        let (id, c) = bg::add(document, kind, &name, &file, natural, at, width)?;
        self.harness_project_commit("Import background", vec![c])?;
        Ok(id)
    }

    /// Width or Height of background `id` (HPRJ-047, HPRJ-048).
    pub fn set_harness_background_size(
        &mut self,
        id: ObjectId,
        width: Option<f64>,
        height: Option<f64>,
    ) -> Result<(), String> {
        let o = self.project_doc()?.get(id).ok_or("No such background")?;
        let cs = bg::set_size(o, width, height)?;
        self.harness_project_commit("Background size", cs)
    }

    /// The aspect-ratio lock of background `id` (HPRJ-048).
    pub fn set_harness_background_locked(&mut self, id: ObjectId, on: bool) -> Result<(), String> {
        let o = self.project_doc()?.get(id).ok_or("No such background")?;
        let cs = bg::set_locked(o, on)?;
        self.harness_project_commit("Keep aspect ratio", cs)
    }

    /// The meshes of document `document`'s backgrounds, each with its key for the 3D view.
    pub(crate) fn harness_background_meshes(
        &mut self,
        document: ObjectId,
    ) -> Vec<(crate::viewport3d::ItemKey, Mesh)> {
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
                Some(Look::Lines(lines)) => bg::lines_mesh(&o, &lines, DRAWING_COLOR),
                Some(Look::Cells(cols, rows, cells)) => bg::image_mesh(&o, cols, rows, &cells),
                None => continue,
            };
            out.push((
                crate::viewport3d::mesh_key("harness_background", &mesh),
                mesh,
            ));
        }
        out
    }
}

/// What the backgrounds section holds between frames.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct BackgroundDraft {
    pub file: String,
    /// The drawing's lower-left corner, or the image's first corner, and the image's second.
    pub a: [String; 2],
    pub b: [String; 2],
}

fn number(t: &str) -> f64 {
    t.trim().replace(',', ".").parse().unwrap_or(0.0)
}

/// The backgrounds section of the 3D document panel (HPRJ-047, HPRJ-048).
pub fn section(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    document: ObjectId,
    d: &mut BackgroundDraft,
    asks: &mut Vec<Ask>,
) {
    let Ok(doc) = state.project_doc() else { return };
    egui::CollapsingHeader::new(i.tr("Drawings and images"))
        .id_salt(("harness_backgrounds", document))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut d.file)
                        .hint_text(i.tr("File"))
                        .desired_width(160.0),
                );
            });
            ui.horizontal(|ui| {
                ui.label(i.tr("Corner"));
                for t in d.a.iter_mut() {
                    ui.add(egui::TextEdit::singleline(t).desired_width(40.0));
                }
                ui.label(i.tr("Second corner"));
                for t in d.b.iter_mut() {
                    ui.add(egui::TextEdit::singleline(t).desired_width(40.0));
                }
            });
            ui.horizontal(|ui| {
                let file = PathBuf::from(d.file.trim());
                let a = d.a.clone().map(|t| number(&t));
                let b = d.b.clone().map(|t| number(&t));
                if ui.button(i.tr("Import drawing")).clicked() {
                    let file = file.clone();
                    asks.push(Box::new(move |s: &mut AppState| {
                        s.import_harness_drawing(document, &file, a, None).map(drop)
                    }));
                }
                if ui.button(i.tr("Import image")).clicked() {
                    asks.push(Box::new(move |s: &mut AppState| {
                        s.import_harness_image(document, &file, a, b).map(drop)
                    }));
                }
            });
            egui::Grid::new(("harness_background_list", document))
                .striped(true)
                .show(ui, |ui| {
                    for o in bg::backgrounds(doc, document) {
                        let id = o.id;
                        ui.label(o.text(bg::NAME_KEY));
                        for (key, width) in [(bg::WIDTH_KEY, true), (bg::HEIGHT_KEY, false)] {
                            let v = o.get(key).and_then(seized_core::value::Value::as_dec);
                            let shown = format!("{:.1}", v.unwrap_or(0.0));
                            let mut t = shown.clone();
                            if ui
                                .add(egui::TextEdit::singleline(&mut t).desired_width(50.0))
                                .lost_focus()
                                && t != shown
                            {
                                let n = number(&t);
                                asks.push(Box::new(move |s: &mut AppState| {
                                    let (w, h) = if width {
                                        (Some(n), None)
                                    } else {
                                        (None, Some(n))
                                    };
                                    s.set_harness_background_size(id, w, h)
                                }));
                            }
                        }
                        let mut locked = bg::locked(o);
                        if ui
                            .add_enabled(
                                bg::kind(o) == Kind::Image,
                                egui::Checkbox::new(&mut locked, i.tr("Keep aspect ratio")),
                            )
                            .changed()
                        {
                            asks.push(Box::new(move |s: &mut AppState| {
                                s.set_harness_background_locked(id, locked)
                            }));
                        }
                        let mut border = o.text(bg::BORDER_KEY).to_string();
                        if ui
                            .add(
                                egui::TextEdit::singleline(&mut border)
                                    .hint_text(i.tr("Border colour"))
                                    .desired_width(60.0),
                            )
                            .lost_focus()
                            && border != o.text(bg::BORDER_KEY)
                        {
                            asks.push(Box::new(move |s: &mut AppState| {
                                s.set_harness_object_text(id, bg::BORDER_KEY, &border)
                            }));
                        }
                        if ui.small_button(i.tr("Remove")).clicked() {
                            asks.push(Box::new(move |s: &mut AppState| {
                                s.harness_project_commit(
                                    "Remove background",
                                    vec![seized_core::command::Change::Remove(id)],
                                )
                            }));
                        }
                        ui.end_row();
                    }
                });
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::harness_project as hpj;
    use seized_core::value::Value;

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
        let d = s
            .import_harness_drawing(desk, &dxf, [10.0, 20.0], None)
            .unwrap();
        let o = s.session().unwrap().doc.get(d).unwrap();
        assert!(
            folder
                .join(hf::BACKGROUND_DIR)
                .join(o.text(bg::FILE_KEY))
                .exists()
        );
        // Width 500: the height follows.
        s.set_harness_background_size(d, Some(500.0), None).unwrap();
        let o = s.session().unwrap().doc.get(d).unwrap();
        assert_eq!(o.get(bg::HEIGHT_KEY).and_then(Value::as_dec), Some(250.0));
        assert!(s.set_harness_background_locked(d, false).is_err());
        assert!(
            s.import_harness_drawing(desk, &tmp.path().join("x.dwg"), [0.0; 2], None)
                .is_err()
        );
        // An image by two corners, then unlocked to a different shape.
        let png = tmp.path().join("photo.png");
        image::RgbaImage::from_pixel(64, 32, image::Rgba([200, 10, 10, 255]))
            .save(&png)
            .unwrap();
        let img = s
            .import_harness_image(desk, &png, [0.0, 0.0], [100.0, 80.0])
            .unwrap();
        let o = s.session().unwrap().doc.get(img).unwrap();
        assert_eq!(o.get(bg::HEIGHT_KEY).and_then(Value::as_dec), Some(50.0));
        s.set_harness_background_locked(img, false).unwrap();
        s.set_harness_background_size(img, Some(100.0), Some(80.0))
            .unwrap();
        let o = s.session().unwrap().doc.get(img).unwrap();
        assert_eq!(o.get(bg::HEIGHT_KEY).and_then(Value::as_dec), Some(80.0));
        // Both show in the 3D view.
        let meshes = s.harness_background_meshes(desk);
        assert_eq!(meshes.len(), 2);
        assert!(meshes.iter().all(|(_, m)| !m.triangles.is_empty()));
    }
}
