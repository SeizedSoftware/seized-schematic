//! Images on pages (T2.20; spec GED-043, GED-044, GED-027): inserting (copy or reference,
//! then a frame), their textures, and the image file dialog.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use eframe::egui;
use seized_core::files::{FileRef, Storage};
use seized_core::format::Choice;
use seized_core::image as im;
use seized_core::object::ObjectId;
use seized_core::value::Value;
use seized_geom::{Point, Shape};

use crate::i18n::I18n;
use crate::state::AppState;
use crate::tools::Tool;

/// Decoded images by file, kept while the file stays unchanged: a referenced image shows
/// its file as it is when the page is drawn again (GED-043).
#[derive(Default)]
pub struct ImageCache {
    entries: HashMap<PathBuf, (Option<SystemTime>, Option<egui::TextureHandle>)>,
    animations: HashMap<PathBuf, (Option<SystemTime>, Vec<Frame>)>,
}

/// A picture of an animation, and how long it shows.
type Frame = (egui::TextureHandle, std::time::Duration);

impl ImageCache {
    /// The texture of `file`, decoded on first use and again when it changes; `None` when
    /// it is missing or no image.
    pub fn texture(&mut self, ctx: &egui::Context, file: &Path) -> Option<egui::TextureId> {
        let modified = std::fs::metadata(file).and_then(|m| m.modified()).ok();
        if let Some((m, t)) = self.entries.get(file)
            && *m == modified
        {
            return t.as_ref().map(egui::TextureHandle::id);
        }
        let svg = file
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("svg"));
        let pixels = modified.and_then(|_| {
            if svg {
                // UI-029: a ribbon command's own image is an SVG file.
                let bytes = std::fs::read(file).ok()?;
                egui_extras::image::load_svg_bytes(&bytes, &Default::default()).ok()
            } else {
                let rgba = image::open(file).ok()?.to_rgba8();
                let size = [rgba.width() as usize, rgba.height() as usize];
                Some(egui::ColorImage::from_rgba_unmultiplied(
                    size,
                    rgba.as_raw(),
                ))
            }
        });
        let texture = pixels.map(|pixels| {
            ctx.load_texture(file.to_string_lossy(), pixels, egui::TextureOptions::LINEAR)
        });
        let id = texture.as_ref().map(egui::TextureHandle::id);
        self.entries.insert(file.to_path_buf(), (modified, texture));
        id
    }

    /// The picture an animated GIF `file` shows now, the next one asked for in time; any
    /// other image as [`Self::texture`] gives it.
    pub fn animated(&mut self, ctx: &egui::Context, file: &Path) -> Option<egui::TextureId> {
        let gif = file
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("gif"));
        if !gif {
            return self.texture(ctx, file);
        }
        let modified = std::fs::metadata(file).and_then(|m| m.modified()).ok();
        if self
            .animations
            .get(file)
            .is_none_or(|(m, _)| *m != modified)
        {
            self.animations
                .insert(file.to_path_buf(), (modified, frames(ctx, file)));
        }
        let shown = &self.animations[file].1;
        if shown.len() < 2 {
            return self.texture(ctx, file);
        }
        let total: std::time::Duration = shown.iter().map(|(_, d)| *d).sum();
        let mut left = ctx.input(|i| i.time) % total.as_secs_f64();
        for (texture, delay) in shown {
            let delay = delay.as_secs_f64();
            if left < delay {
                ctx.request_repaint_after(std::time::Duration::from_secs_f64(delay - left));
                return Some(texture.id());
            }
            left -= delay;
        }
        shown.last().map(|(t, _)| t.id())
    }
}

/// The pictures of the GIF `file`, those that read. A delay under 20 ms is what files made
/// for old programs say for "as usual"; browsers take a tenth of a second for it, and so do
/// these.
fn frames(ctx: &egui::Context, file: &Path) -> Vec<Frame> {
    use image::AnimationDecoder;
    let Some(decoder) = std::fs::File::open(file)
        .ok()
        .and_then(|f| image::codecs::gif::GifDecoder::new(std::io::BufReader::new(f)).ok())
    else {
        return Vec::new();
    };
    decoder
        .into_frames()
        .map_while(Result::ok)
        .enumerate()
        .map(|(n, frame)| {
            let delay = std::time::Duration::from(frame.delay());
            let delay = if delay.as_millis() < 20 {
                std::time::Duration::from_millis(100)
            } else {
                delay
            };
            let rgba = frame.into_buffer();
            let size = [rgba.width() as usize, rgba.height() as usize];
            let pixels = egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
            let name = format!("{}#{n}", file.display());
            let texture = ctx.load_texture(name, pixels, egui::TextureOptions::LINEAR);
            (texture, delay)
        })
        .collect()
}

/// The copy dialog of an image being inserted (GED-043): keep it where it is, or copy it into
/// the project; copying over an image of the same name asks first.
#[derive(Debug, Clone, PartialEq)]
pub struct CopyImageDialog {
    pub file: PathBuf,
    pub copy: bool,
    /// Asked whether to overwrite the stored image of the same name.
    pub asking: bool,
    /// Dropped onto the page here: placed at its own size, without a frame to drag.
    pub at: Option<(ObjectId, Point)>,
}

/// The image file dialog (GED-044): the file, the display size in mm or percent of the
/// image's own, the aspect ratio lock and the angle.
#[derive(Debug, Clone, PartialEq)]
pub struct ImageDialog {
    pub id: ObjectId,
    pub file: String,
    pub storage: Storage,
    pub width: f64,
    pub height: f64,
    pub original: (f64, f64),
    pub keep_aspect: bool,
    pub angle: f64,
    pub corner: Point,
}

/// The picture in `png` as a texture called `name`; none when it cannot be read.
pub(crate) fn png_texture(
    ctx: &egui::Context,
    name: &str,
    png: &[u8],
) -> Option<egui::TextureHandle> {
    let mut picture = image::load_from_memory(png).ok()?;
    // egui panics on a texture larger than the graphics card takes.
    let limit = ctx.input(|i| i.max_texture_side) as u32;
    if picture.width().max(picture.height()) > limit {
        picture = picture.resize(limit, limit, image::imageops::FilterType::Triangle);
    }
    let rgba = picture.to_rgba8();
    let size = [rgba.width() as usize, rgba.height() as usize];
    let pixels = egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
    Some(ctx.load_texture(name, pixels, egui::TextureOptions::LINEAR))
}

impl AppState {
    /// The file an image reference points to in the current project.
    pub fn image_path(&self, reference: &str) -> Option<PathBuf> {
        let p = self.project.as_ref()?;
        Some(seized_store::images::resolve(
            &p.path,
            reference,
            &self.project_path_vars(),
        ))
    }

    /// Insert image (GED-043): pick a file, then the copy dialog.
    pub fn insert_image(&mut self) {
        let Some(file) = self
            .picker
            .open_file(&self.projects_dir, crate::picker::FileKind::Image)
        else {
            return;
        };
        self.ask_copy_image(file, None);
    }

    pub fn ask_copy_image(&mut self, file: PathBuf, at: Option<(ObjectId, Point)>) {
        self.dialog = Some(crate::state::Dialog::CopyImage(CopyImageDialog {
            file,
            copy: true,
            asking: false,
            at,
        }));
    }

    /// The copy dialog's OK: the file copied (or not), then its frame dragged, or placed
    /// where it was dropped.
    fn image_chosen(&mut self, d: &CopyImageDialog, overwrite: bool) -> Result<(), String> {
        let size = image::image_dimensions(&d.file).map_err(|e| e.to_string())?;
        let original = (im::mm_of(size.0), im::mm_of(size.1));
        let p = self.project.as_ref().ok_or("no project is open")?;
        let source = d.file.to_string_lossy().into_owned();
        let file = if d.copy {
            let r = seized_store::images::store(&p.path, &d.file, overwrite)
                .map_err(|e| e.to_string())?;
            FileRef::manual(r, source)
        } else {
            FileRef::referenced(source)
        };
        match d.at {
            Some((page, at)) => {
                let frame = Shape::Rectangle {
                    corner: at,
                    width: original.0,
                    height: original.1,
                    angle: 0.0,
                };
                let (_, change) = im::new_image(page, frame, &file, original);
                let label = self.i18n.tr("Insert image").to_string();
                self.commit_on_page(page, label, vec![change])
            }
            None => {
                self.start_tool(Tool::PlaceImage {
                    file,
                    original,
                    first: None,
                });
                Ok(())
            }
        }
    }

    /// A frame dragged from `a` to `b` for an image `original` mm large: the original aspect
    /// ratio kept, the width taken from the drag (GED-043).
    pub fn image_frame(a: Point, b: Point, original: (f64, f64)) -> Option<Shape> {
        let w = (b.x - a.x).abs();
        if w < 1e-6 || original.0 <= 0.0 {
            return None;
        }
        let h = w * original.1 / original.0;
        let corner = seized_geom::pt(a.x.min(b.x), if b.y < a.y { a.y - h } else { a.y });
        Some(Shape::Rectangle {
            corner,
            width: w,
            height: h,
            angle: 0.0,
        })
    }

    /// Inserts an image filling `frame` on `page`.
    pub(crate) fn place_image(
        &mut self,
        page: ObjectId,
        frame: Shape,
        file: &FileRef,
        original: (f64, f64),
    ) -> Result<(), String> {
        let (_, change) = im::new_image(page, frame, file, original);
        let label = self.i18n.tr("Insert image").to_string();
        self.commit_on_page(page, label, vec![change])
    }

    /// What resting on element `id` shows, beyond its kind and size: a QR code its content
    /// (GED-047), a hyperlink its document and description (GED-045), an image its file
    /// with the folder it is in and, when stored, how (GED-043), a placed segment its full
    /// designation (PRE-022).
    pub fn element_tooltip(&self, id: ObjectId) -> Option<String> {
        let doc = &self.session()?.doc;
        let o = doc.get(id)?;
        if let Some(s) = seized_core::segment_graphics::segment_of(o).and_then(|s| doc.get(s)) {
            return Some(seized_core::segments::full_designation(doc, s));
        }
        if let Some(t) = self.qr_text(id) {
            return Some(t);
        }
        if let Some(d) = seized_core::text::hyperlink_of(o) {
            let about = o.text(seized_core::text::HYPERLINK_DESCRIPTION_KEY);
            return Some(if about.is_empty() {
                d.to_string()
            } else {
                format!("{d}\n{about}")
            });
        }
        if let Some(t) = self.source_tooltip(id) {
            return Some(t);
        }
        if o.class != seized_core::props::class::IMAGE {
            return None;
        }
        let file = im::file_of(o);
        let path = self.image_path(file)?;
        let storage = stored_as(o);
        Some(match storage {
            Storage::Referenced => path.display().to_string(),
            stored => format!("{} ({})", path.display(), self.i18n.tr(stored.name())),
        })
    }

    /// Opens the image file dialog on image `id` (double-click, GED-044).
    pub fn open_image(&mut self, id: ObjectId) {
        let Some(o) = self.session().and_then(|s| s.doc.get(id)) else {
            return;
        };
        let Some(Shape::Rectangle {
            corner,
            width,
            height,
            angle,
        }) = seized_core::graphics::shape_of(o).cloned()
        else {
            return;
        };
        let num = |k| seized_core::format::number(o, k).unwrap_or(0.0);
        self.dialog = Some(crate::state::Dialog::Image(ImageDialog {
            id,
            file: im::file_of(o).to_string(),
            storage: stored_as(o),
            width,
            height,
            original: (num(im::ORIGINAL_WIDTH_KEY), num(im::ORIGINAL_HEIGHT_KEY)),
            keep_aspect: !matches!(o.get(im::KEEP_ASPECT_KEY), Some(Value::Bool(false))),
            angle,
            corner,
        }));
    }
}

/// How image `o`'s file is stored (ADR-0013).
fn stored_as(o: &seized_core::object::Object) -> Storage {
    seized_store::referenced::reference_of(o).map_or(Storage::Referenced, |r| r.file.storage)
}

/// The copy dialog's contents; true when it closes.
pub fn copy_image_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut CopyImageDialog,
) -> bool {
    if d.asking {
        ui.label(i.tr("An image of this name is already stored. Overwrite it?"));
        let mut close = None;
        ui.horizontal(|ui| {
            if ui.button(i.tr("Yes")).clicked() {
                close = Some(true);
            }
            if ui.button(i.tr("No")).clicked() {
                close = Some(false);
            }
        });
        return match close {
            Some(overwrite) => {
                let d = d.clone();
                if let Err(e) = state.image_chosen(&d, overwrite) {
                    state.status = e;
                }
                true
            }
            None => false,
        };
    }
    ui.weak(d.file.display().to_string());
    ui.radio_value(&mut d.copy, false, i.tr("Keep source directory"));
    ui.radio_value(&mut d.copy, true, i.tr("Copy into the project"));
    match crate::app::ok_cancel(ui, i, "OK") {
        Some(true) => {
            let stored = state
                .project
                .as_ref()
                .is_some_and(|p| seized_store::images::already_stored(&p.path, &d.file));
            if d.copy && stored {
                d.asking = true;
                return false;
            }
            let d = d.clone();
            if let Err(e) = state.image_chosen(&d, false) {
                state.status = e;
            }
            true
        }
        Some(false) => true,
        None => false,
    }
}

/// The image file dialog's contents (GED-044); true when it closes.
pub fn image_dialog_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut ImageDialog,
) -> bool {
    let kept = if d.storage == Storage::Referenced {
        i.tr("referenced")
    } else {
        i.tr("copied into the project")
    };
    ui.label(format!("{}: {} ({kept})", i.tr("File"), d.file));
    let aspect = if d.width > 0.0 {
        d.height / d.width
    } else {
        1.0
    };
    let mut percent = if d.original.0 > 0.0 {
        d.width / d.original.0 * 100.0
    } else {
        100.0
    };
    egui::Grid::new("image_size").num_columns(2).show(ui, |ui| {
        let l = ui.label(i.tr("Width"));
        if ui
            .add(
                egui::DragValue::new(&mut d.width)
                    .speed(0.5)
                    .range(0.1..=10000.0)
                    .suffix(" mm"),
            )
            .labelled_by(l.id)
            .changed()
            && d.keep_aspect
        {
            d.height = d.width * aspect;
        }
        ui.end_row();
        let l = ui.label(i.tr("Height"));
        if ui
            .add(
                egui::DragValue::new(&mut d.height)
                    .speed(0.5)
                    .range(0.1..=10000.0)
                    .suffix(" mm"),
            )
            .labelled_by(l.id)
            .changed()
            && d.keep_aspect
            && aspect > 0.0
        {
            d.width = d.height / aspect;
        }
        ui.end_row();
        let l = ui.label(i.tr("Size in percent"));
        if ui
            .add(
                egui::DragValue::new(&mut percent)
                    .speed(1.0)
                    .range(1.0..=10000.0)
                    .suffix(" %"),
            )
            .labelled_by(l.id)
            .changed()
        {
            // Percent of the image's own size; with the aspect lock both sides follow.
            d.width = d.original.0 * percent / 100.0;
            d.height = if d.keep_aspect {
                d.width * aspect
            } else {
                d.original.1 * percent / 100.0
            };
        }
        ui.end_row();
        let l = ui.label(i.tr("Angle"));
        ui.add(egui::DragValue::new(&mut d.angle).speed(1.0).suffix("°"))
            .labelled_by(l.id);
        ui.end_row();
    });
    ui.checkbox(&mut d.keep_aspect, i.tr("Keep aspect ratio"));
    match crate::app::ok_cancel(ui, i, "OK") {
        Some(true) => {
            let page = state
                .session()
                .and_then(|s| s.doc.get(d.id))
                .and_then(|o| o.parent);
            if let Some(page) = page {
                let frame = Shape::Rectangle {
                    corner: d.corner,
                    width: d.width,
                    height: d.height,
                    angle: d.angle,
                };
                let changes = vec![
                    seized_core::graphics::set_shape(d.id, frame),
                    seized_core::command::Change::set(
                        d.id,
                        im::KEEP_ASPECT_KEY,
                        Value::Bool(d.keep_aspect),
                    ),
                ];
                let label = i.tr("Image file").to_string();
                if let Err(e) = state.commit_on_page(page, label, changes) {
                    state.status = e;
                }
            }
            true
        }
        Some(false) => true,
        None => false,
    }
}
