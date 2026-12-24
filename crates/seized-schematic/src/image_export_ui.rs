//! Image export (T2.24; spec PAGE-041, PAGE-042): one image file per page, every page the
//! same width in pixels, settings kept in schemes.

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;

use eframe::egui;
use seized_core::scheme::SchemeSet;
use seized_core::value::Value;
use seized_io::output::{ColorMode, Colors};
use seized_io::raster::{self, Format};

use crate::i18n::I18n;
use crate::output_ui::{OutputResources, file_name};
use crate::state::AppState;

/// Scheme group of image export.
pub const SCHEME_GROUP: &str = "export.image";

/// What an image export scheme holds (PAGE-042).
#[derive(Debug, Clone, PartialEq)]
pub struct ImageScheme {
    /// Target folder (path variables allowed); empty: the project's documents folder.
    pub output_dir: String,
    pub format: Format,
    pub compression: String,
    /// Bits per pixel: 1, 4, 8 or 24.
    pub depth: u8,
    /// Width in pixels; the height follows each page's aspect ratio.
    pub width: u32,
    /// All elements but images black on white (PAGE-041).
    pub black_white: bool,
    /// In black and white, white elements turn black too.
    pub invert_white: bool,
}

impl Default for ImageScheme {
    fn default() -> Self {
        ImageScheme {
            output_dir: String::new(),
            format: Format::Png,
            compression: "default".into(),
            depth: 24,
            width: 2000,
            black_white: false,
            invert_white: false,
        }
    }
}

impl ImageScheme {
    pub fn to_values(&self) -> BTreeMap<String, Value> {
        BTreeMap::from([
            ("output_dir".into(), Value::Text(self.output_dir.clone())),
            ("format".into(), Value::Text(self.format.ext().into())),
            ("compression".into(), Value::Text(self.compression.clone())),
            ("depth".into(), Value::Int(i64::from(self.depth))),
            ("width".into(), Value::Int(i64::from(self.width))),
            ("black_white".into(), Value::Bool(self.black_white)),
            ("invert_white".into(), Value::Bool(self.invert_white)),
        ])
    }

    pub fn from_values(v: &BTreeMap<String, Value>) -> Self {
        let d = ImageScheme::default();
        let text = |k: &str| v.get(k).and_then(Value::as_text).map(str::to_string);
        let int = |k: &str| v.get(k).and_then(Value::as_int);
        let flag = |k: &str| v.get(k).and_then(Value::as_bool).unwrap_or(false);
        let format = text("format").map_or(d.format, |f| Format::of(&f));
        let compression = text("compression")
            .filter(|c| format.compressions().contains(&c.as_str()))
            .unwrap_or_else(|| format.compressions()[0].to_string());
        ImageScheme {
            output_dir: text("output_dir").unwrap_or_default(),
            format,
            compression,
            depth: int("depth")
                .and_then(|n| u8::try_from(n).ok())
                .filter(|n| DEPTHS.contains(n))
                .unwrap_or(d.depth),
            width: int("width")
                .and_then(|n| u32::try_from(n).ok())
                .filter(|n| *n > 0)
                .unwrap_or(d.width),
            black_white: flag("black_white"),
            invert_white: flag("invert_white"),
        }
    }
}

/// The colour depths offered (bits per pixel).
pub const DEPTHS: [u8; 4] = [1, 4, 8, 24];

/// The shipped image export scheme.
pub fn default_schemes() -> SchemeSet {
    SchemeSet::new(SCHEME_GROUP, ImageScheme::default().to_values())
}

/// The image export dialog (PAGE-041).
#[derive(Debug, Clone, PartialEq)]
pub struct ImageDialog {
    pub scheme: String,
    /// Name typed for New, Copy and Import.
    pub name: String,
    pub values: ImageScheme,
    /// Target folder, expanded.
    pub dir: String,
    /// File name of a single page; empty: named after the page.
    pub file: String,
    pub entire_project: bool,
    pub error: Option<String>,
}

impl AppState {
    /// The folder a scheme names: expanded, or the project's documents folder.
    fn image_dir_for(&self, s: &ImageScheme) -> String {
        let Some(p) = &self.project else {
            return String::new();
        };
        if s.output_dir.trim().is_empty() {
            return seized_store::documents::documents_dir(&p.path)
                .display()
                .to_string();
        }
        self.project_path_vars()
            .expand(s.output_dir.trim())
            .unwrap_or_else(|_| s.output_dir.trim().to_string())
    }

    pub fn image_dialog(&self) -> ImageDialog {
        let scheme = seized_core::scheme::DEFAULT_SCHEME.to_string();
        let values = self
            .image_schemes
            .get(&scheme)
            .map(|s| ImageScheme::from_values(&s.values))
            .unwrap_or_default();
        ImageDialog {
            dir: self.image_dir_for(&values),
            scheme,
            name: String::new(),
            values,
            file: String::new(),
            entire_project: false,
            error: None,
        }
    }

    /// Writes one image per page; returns the files.
    pub fn export_images(&mut self, d: &ImageDialog) -> Result<Vec<PathBuf>, String> {
        self.update_reports_for_output()?;
        let ids = self.export_pages(d.entire_project, "")?;
        if ids.is_empty() {
            return Err(self.i18n.tr("No pages to export").to_string());
        }
        let ext = d.values.format.ext();
        let dir = PathBuf::from(d.dir.trim());
        // PAGE-041: a file name only for a single page; otherwise files are named after
        // their pages, in a folder named after the project.
        let single = (ids.len() == 1 && !d.file.trim().is_empty()).then(|| {
            let f = d.file.trim();
            let has_ext = std::path::Path::new(f).extension().is_some();
            dir.join(if has_ext {
                f.to_string()
            } else {
                format!("{f}.{ext}")
            })
        });
        let folder = dir.join(file_name(&self.project_name()));
        let prepared = self.prepare_output(&ids, false)?;
        let options = raster::Options {
            area: None,
            width: d.values.width,
            format: d.values.format,
            compression: d.values.compression.clone(),
            depth: d.values.depth,
            colors: Colors {
                mode: if d.values.black_white {
                    ColorMode::BlackWhite
                } else {
                    ColorMode::Color
                },
                invert_white: d.values.invert_white,
            },
            draw: self.draw_options(),
        };
        let project = self
            .project
            .as_ref()
            .ok_or("no project is open")?
            .path
            .clone();
        let vars = self.project_path_vars();
        let mut res = OutputResources {
            fonts: &mut self.fonts,
            vars,
            project: &project,
            out_dir: &dir,
            copy_linked: false,
            copied: HashMap::new(),
            progress: self.progress.clone(),
        };
        let mut renderer = raster::Renderer::new(&mut res)?;
        self.progress.expect(prepared.len());
        // Written once all are drawn: a cancelled export leaves no file behind (MCP-012).
        let mut files = Vec::new();
        for p in &prepared {
            let target = single.clone().unwrap_or_else(|| {
                folder.join(format!(
                    "{}.{ext}",
                    file_name(p.full_name.trim_start_matches('/'))
                ))
            });
            files.push((target, renderer.page(&p.page(), &options)?));
        }
        // Existing files are overwritten (PAGE-041).
        let files = crate::output_ui::write_files(files)?;
        self.status = format!("Exported {} image(s) to {}", files.len(), dir.display());
        Ok(files)
    }
}

/// The width of master data preview images in pixels (MD-005).
pub const PREVIEW_WIDTH: u32 = 400;

/// Where the preview image of master data file `file` goes (MD-005): beside it, its name
/// with `.png` added.
pub fn preview_path(file: &std::path::Path) -> PathBuf {
    let mut name = file.as_os_str().to_owned();
    name.push(".png");
    PathBuf::from(name)
}

/// The area a preview of elements covering `extent` shows (mm): in the proportions of an A3
/// sheet, as pictures of pages are, with a margin, and never so small that a single symbol
/// fills it.
fn section(extent: seized_geom::Rect) -> seized_geom::Rect {
    const MARGIN: f64 = 4.0;
    const LEAST_WIDTH: f64 = 60.0;
    let proportion = 420.0 / 297.0;
    let e = extent.expand(MARGIN);
    let (w, h) = (e.max.x - e.min.x, e.max.y - e.min.y);
    let w = w.max(h * proportion).max(LEAST_WIDTH);
    let half = seized_geom::Point::new(w / 2.0, w / proportion / 2.0);
    let center = seized_geom::Point::new((e.min.x + e.max.x) / 2.0, (e.min.y + e.max.y) / 2.0);
    seized_geom::Rect {
        min: seized_geom::Point::new(center.x - half.x, center.y - half.y),
        max: seized_geom::Point::new(center.x + half.x, center.y + half.y),
    }
}

impl AppState {
    /// Writes the preview image of `page` of the open (editing) project to `target`
    /// (MD-005: forms and plot frames when saved from their editors).
    pub fn write_preview(
        &mut self,
        page: seized_core::object::ObjectId,
        target: &std::path::Path,
    ) -> Result<(), String> {
        let bytes = self.preview_png(page, None)?;
        std::fs::write(target, bytes).map_err(|e| format!("{}: {e}", target.display()))
    }

    /// The preview image of `page` as PNG; with `only`, just those elements, as large as
    /// they fit (MAC-001: a macro's preview, NEWS-007: the section that is inserted).
    pub fn preview_png(
        &mut self,
        page: seized_core::object::ObjectId,
        only: Option<&std::collections::HashSet<seized_core::object::ObjectId>>,
    ) -> Result<Vec<u8>, String> {
        let mut prepared = self.prepare_output(&[page], false)?;
        let p = prepared.first_mut().ok_or("the page is gone")?;
        let mut area = None;
        if let Some(only) = only {
            let drawn = &mut p.content;
            drawn.items.retain(|it| only.contains(&it.id));
            let extent = drawn
                .items
                .iter()
                .map(|it| it.outline().bounds())
                .reduce(seized_geom::Rect::union);
            // Lines to elements left out go; the grid step around keeps those at the rim.
            drawn.connections.retain(|it| {
                extent.is_some_and(|e| e.expand(4.0).contains_rect(it.outline().bounds()))
            });
            area = extent.map(section);
        }
        self.with_renderer(p, PREVIEW_WIDTH, |r, page, o| {
            let o = raster::Options { area, ..o.clone() };
            r.page(page, &o)
        })
    }

    /// Prepared page `p` as a PNG `width` pixels wide.
    pub(crate) fn page_png(
        &mut self,
        p: &crate::output_ui::Prepared,
        width: u32,
    ) -> Result<Vec<u8>, String> {
        self.with_renderer(p, width, |r, page, o| r.page(page, o))
    }

    /// The pixels of prepared page `p` `width` wide (RGBA, width, height): what agents see
    /// (MCP-006).
    pub(crate) fn page_rgba(
        &mut self,
        p: &crate::output_ui::Prepared,
        width: u32,
    ) -> Result<(Vec<u8>, u32, u32), String> {
        self.with_renderer(p, width, |r, page, o| r.rgba(page, o))
    }

    /// The printed elements of prepared page `p`, each with the page mm it covers as drawn.
    pub(crate) fn page_extents<'p>(
        &mut self,
        p: &'p crate::output_ui::Prepared,
    ) -> Result<Vec<(&'p seized_io::scene::Item, seized_geom::Rect)>, String> {
        self.with_renderer(p, PREVIEW_WIDTH, |r, page, o| Ok(r.extents(page, o)))
    }

    /// Runs `f` with a raster renderer and the options of a colour PNG `width` wide.
    fn with_renderer<'p, T>(
        &mut self,
        p: &'p crate::output_ui::Prepared,
        width: u32,
        f: impl FnOnce(
            &mut raster::Renderer<'_, OutputResources<'_>>,
            &seized_io::output::Page<'p>,
            &raster::Options,
        ) -> Result<T, String>,
    ) -> Result<T, String> {
        let options = raster::Options {
            area: None,
            width,
            format: Format::Png,
            compression: Format::Png
                .compressions()
                .first()
                .map(|c| c.to_string())
                .unwrap_or_default(),
            depth: 24,
            colors: Colors::COLOR,
            draw: self.draw_options(),
        };
        let project = self
            .project
            .as_ref()
            .ok_or("no project is open")?
            .path
            .clone();
        let dir = std::env::temp_dir();
        let vars = self.project_path_vars();
        let mut res = OutputResources {
            fonts: &mut self.fonts,
            vars,
            project: &project,
            out_dir: &dir,
            copy_linked: false,
            copied: HashMap::new(),
            progress: self.progress.clone(),
        };
        let mut renderer = raster::Renderer::new(&mut res)?;
        f(&mut renderer, &p.page(), &options)
    }
}

/// The dialog's contents (PAGE-041, PAGE-042); true when it closes.
pub fn image_dialog_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut ImageDialog,
) -> bool {
    use crate::widgets::{SchemeTarget, run_scheme_cmd, scheme_bar};
    use seized_core::scheme::SchemeOrigin;
    if let Some(cmd) = scheme_bar(ui, i, "image_scheme", &state.image_schemes, &d.scheme) {
        let current = d.values.to_values();
        let config_root = state.config.root.clone();
        let result = run_scheme_cmd(
            cmd,
            SchemeTarget {
                set: &mut state.image_schemes,
                selected: &d.scheme,
                origin: SchemeOrigin::User,
                config_root: &config_root,
            },
            &mut d.name,
            || current,
            i,
        )
        .and_then(|out| {
            if let Some(n) = out.selected {
                d.values = state
                    .image_schemes
                    .get(&n)
                    .map(|s| ImageScheme::from_values(&s.values))
                    .unwrap_or_default();
                d.dir = state.image_dir_for(&d.values);
                d.scheme = n;
            }
            if let Some(m) = out.status {
                state.status = m;
            }
            if out.changed {
                state.save_user_schemes(&state.image_schemes)?;
            }
            Ok(())
        });
        d.error = result.err();
    }
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Name"));
        ui.text_edit_singleline(&mut d.name).labelled_by(l.id);
    });
    ui.separator();
    let single = state.selection_len() == 1 && !d.entire_project;
    egui::Grid::new("image_export")
        .num_columns(2)
        .show(ui, |ui| {
            let l = ui.label(i.tr("Source"));
            ui.label(state.project_name()).labelled_by(l.id);
            ui.end_row();
            let l = ui.label(i.tr("Target directory"));
            let vars = state.project_path_vars();
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut d.dir).desired_width(300.0))
                    .labelled_by(l.id);
                crate::widgets::path_variable_menu(ui, i, &vars, &mut d.dir);
                if ui.button(i.tr("Browse…")).clicked()
                    && let Some(f) = state.picker.pick_folder(std::path::Path::new(d.dir.trim()))
                {
                    d.dir = f.display().to_string();
                }
            });
            ui.end_row();
            let l = ui.label(i.tr("File name"));
            ui.add_enabled(single, egui::TextEdit::singleline(&mut d.file))
                .labelled_by(l.id);
            ui.end_row();
            let l = ui.label(i.tr("File type"));
            egui::ComboBox::from_id_salt("image_format")
                .selected_text(d.values.format.ext().to_uppercase())
                .show_ui(ui, |ui| {
                    for f in Format::ALL {
                        if ui
                            .selectable_value(&mut d.values.format, f, f.ext().to_uppercase())
                            .clicked()
                        {
                            d.values.compression = f.compressions()[0].to_string();
                        }
                    }
                })
                .response
                .labelled_by(l.id);
            ui.end_row();
            let l = ui.label(i.tr("Compression"));
            egui::ComboBox::from_id_salt("image_compression")
                .selected_text(i.tr(&d.values.compression))
                .show_ui(ui, |ui| {
                    for c in d.values.format.compressions() {
                        ui.selectable_value(&mut d.values.compression, c.to_string(), i.tr(c));
                    }
                })
                .response
                .labelled_by(l.id);
            ui.end_row();
            let l = ui.label(i.tr("Colour depth"));
            egui::ComboBox::from_id_salt("image_depth")
                .selected_text(format!("{} {}", d.values.depth, i.tr("bits per pixel")))
                .show_ui(ui, |ui| {
                    for n in DEPTHS {
                        ui.selectable_value(
                            &mut d.values.depth,
                            n,
                            format!("{n} {}", i.tr("bits per pixel")),
                        );
                    }
                })
                .response
                .labelled_by(l.id);
            ui.end_row();
            let l = ui.label(i.tr("Width in pixels"));
            ui.add(egui::DragValue::new(&mut d.values.width).range(16..=20000))
                .labelled_by(l.id);
            ui.end_row();
        });
    ui.checkbox(&mut d.entire_project, i.tr("Apply to entire project"));
    ui.checkbox(&mut d.values.black_white, i.tr("Black-and-white output"));
    ui.add_enabled(
        d.values.black_white,
        egui::Checkbox::new(
            &mut d.values.invert_white,
            i.tr("Invert white graphical elements"),
        ),
    );
    if let Some(e) = &d.error {
        ui.colored_label(ui.visuals().error_fg_color, e);
    }
    match crate::app::ok_cancel(ui, i, "OK") {
        Some(true) => match state.export_images(d) {
            Ok(_) => true,
            Err(e) => {
                d.error = Some(e);
                false
            }
        },
        Some(false) => true,
        None => false,
    }
}
