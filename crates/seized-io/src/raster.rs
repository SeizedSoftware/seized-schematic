//! Image export (T2.24; spec PAGE-041, PAGE-042; ADR-0015): a page rasterised by the shared
//! paint code, every page the same width in pixels, in colour, black and white or grey at a
//! colour depth, written as BMP, GIF, JPG, PNG or TIFF.

use std::collections::HashMap;
use std::sync::Arc;

use seized_geom::{Point, Rect, pt};
use skrifa::MetadataProvider;
use tiny_skia::{Color, FillRule, Paint, PathBuilder, Pixmap, PixmapPaint, Stroke, Transform};

use crate::output::{
    Affine, Colors, DrawOptions, FontKey, Loaded, OutputFont, Page, Resources, draw_page, runs_of,
};
use crate::paint::{Rgba, Surface, TextRun};

/// The file formats (PAGE-041).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Bmp,
    Gif,
    Jpg,
    Png,
    Tiff,
}

impl Format {
    pub const ALL: [Format; 5] = [
        Format::Bmp,
        Format::Gif,
        Format::Jpg,
        Format::Png,
        Format::Tiff,
    ];

    /// File extension, which is also the scheme's key.
    pub fn ext(self) -> &'static str {
        match self {
            Format::Bmp => "bmp",
            Format::Gif => "gif",
            Format::Jpg => "jpg",
            Format::Png => "png",
            Format::Tiff => "tif",
        }
    }

    pub fn of(ext: &str) -> Format {
        Format::ALL
            .into_iter()
            .find(|f| f.ext() == ext)
            .unwrap_or(Format::Png)
    }

    /// The compression levels it offers (PAGE-042: they depend on the type).
    pub fn compressions(self) -> &'static [&'static str] {
        match self {
            Format::Png => &["fast", "default", "best"],
            Format::Jpg => &["low", "medium", "high"],
            Format::Bmp | Format::Gif | Format::Tiff => &["none"],
        }
    }
}

/// How a page is rendered (PAGE-042).
#[derive(Debug, Clone, PartialEq)]
pub struct Options {
    /// Width in pixels; the height follows the aspect ratio of the page or its `area`.
    pub width: u32,
    /// The part of the page drawn (page mm); none draws all of it.
    pub area: Option<Rect>,
    pub format: Format,
    /// One of the format's compressions.
    pub compression: String,
    /// Bits per pixel: 1 (two colours), 4 and 8 (16 and 256 greys), 24 (colour).
    pub depth: u8,
    pub colors: Colors,
    pub draw: DrawOptions,
}

/// Renders pages one after the other, fonts and images loaded once.
pub struct Renderer<'r, R: Resources> {
    res: &'r mut R,
    builtin: Vec<Arc<Loaded>>,
    loaded: HashMap<FontKey, Option<(Arc<Loaded>, bool)>>,
    images: HashMap<String, Option<Pixmap>>,
}

impl<'r, R: Resources> Renderer<'r, R> {
    pub fn new(res: &'r mut R) -> Result<Self, String> {
        Ok(Renderer {
            builtin: crate::output::builtin(res)?,
            res,
            loaded: HashMap::new(),
            images: HashMap::new(),
        })
    }

    /// The image file of `page`.
    pub fn page(&mut self, page: &Page<'_>, o: &Options) -> Result<Vec<u8>, String> {
        let file = encode(&self.render(page, o)?, o)?;
        self.res.drawn(page)?;
        Ok(file)
    }

    /// The pixels of `page` (RGBA, width, height), e.g. for a preview.
    pub fn rgba(&mut self, page: &Page<'_>, o: &Options) -> Result<(Vec<u8>, u32, u32), String> {
        let p = self.render(page, o)?;
        let (w, h) = (p.width(), p.height());
        // On white paper every pixel is opaque: premultiplied equals straight.
        Ok((p.take(), w, h))
    }

    /// Each printed element of `page` with the rectangle (page mm) it covers as drawn.
    pub fn extents<'p>(
        &mut self,
        page: &Page<'p>,
        o: &Options,
    ) -> Vec<(&'p crate::scene::Item, Rect)> {
        let fonts = crate::output::page_fonts(page, &self.builtin, &mut self.loaded, self.res);
        crate::output::extents(page, &self.builtin, &fonts, &o.draw)
    }

    fn render(&mut self, page: &Page<'_>, o: &Options) -> Result<Pixmap, String> {
        let (w_mm, h_mm) = page.frame.size_mm;
        let area = o.area.unwrap_or(Rect {
            min: pt(0.0, 0.0),
            max: pt(w_mm, h_mm),
        });
        let (w_mm, h_mm) = (area.max.x - area.min.x, area.max.y - area.min.y);
        let width = o.width.max(1);
        let height = ((f64::from(width) * h_mm / w_mm).round() as u32).max(1);
        let mut pixmap = Pixmap::new(width, height).ok_or("the image is too large")?;
        pixmap.fill(Color::WHITE);
        let k = f64::from(width) / w_mm;
        let fonts = crate::output::page_fonts(page, &self.builtin, &mut self.loaded, self.res);
        {
            let mut s = RasterSurface {
                pixmap: &mut pixmap,
                // Page mm, y up, onto pixels, y down from the top.
                base: Affine([
                    k,
                    0.0,
                    0.0,
                    -k,
                    -k * area.min.x,
                    f64::from(height) + k * area.min.y,
                ]),
                px_per_mm: k,
                colors: o.colors,
                builtin: &self.builtin,
                res: self.res,
                images: &mut self.images,
            };
            draw_page(&mut s, page, &fonts, &o.draw, &mut Vec::new());
        }
        Ok(pixmap)
    }
}

fn transform(m: Affine) -> Transform {
    let v = m.0.map(|x| x as f32);
    Transform::from_row(v[0], v[1], v[2], v[3], v[4], v[5])
}

fn paint(c: Rgba) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color_rgba8(c[0], c[1], c[2], c[3]);
    p.anti_alias = true;
    p
}

struct RasterSurface<'s, R: Resources> {
    pixmap: &'s mut Pixmap,
    base: Affine,
    px_per_mm: f64,
    colors: Colors,
    builtin: &'s [Arc<Loaded>],
    res: &'s mut R,
    images: &'s mut HashMap<String, Option<Pixmap>>,
}

impl<R: Resources> RasterSurface<'_, R> {
    fn path(points: &[Point], close: bool) -> Option<tiny_skia::Path> {
        let mut pb = PathBuilder::new();
        let mut it = points.iter();
        let first = it.next()?;
        pb.move_to(first.x as f32, first.y as f32);
        for p in it {
            pb.line_to(p.x as f32, p.y as f32);
        }
        if close {
            pb.close();
        }
        pb.finish()
    }

    fn draw_stroke(&mut self, points: &[Point], width: f64, c: Rgba, close: bool) {
        let Some(path) = Self::path(points, close) else {
            return;
        };
        let stroke = Stroke {
            // In mm, at least one pixel.
            width: (width.max(1.0 / self.px_per_mm)) as f32,
            ..Stroke::default()
        };
        let p = paint(self.colors.apply(c));
        self.pixmap
            .stroke_path(&path, &p, &stroke, transform(self.base), None);
    }

    fn chain<'f>(&'f self, font: Option<&'f OutputFont>) -> &'f [Arc<Loaded>] {
        match font {
            Some(f) => &f.chain,
            None => self.builtin,
        }
    }
}

/// Glyph outlines into a path, in font units, x shifted by the advance so far.
struct Pen {
    pb: PathBuilder,
    dx: f32,
}

impl skrifa::outline::OutlinePen for Pen {
    fn move_to(&mut self, x: f32, y: f32) {
        self.pb.move_to(x + self.dx, y);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.pb.line_to(x + self.dx, y);
    }
    fn quad_to(&mut self, cx0: f32, cy0: f32, x: f32, y: f32) {
        self.pb.quad_to(cx0 + self.dx, cy0, x + self.dx, y);
    }
    fn curve_to(&mut self, cx0: f32, cy0: f32, cx1: f32, cy1: f32, x: f32, y: f32) {
        self.pb
            .cubic_to(cx0 + self.dx, cy0, cx1 + self.dx, cy1, x + self.dx, y);
    }
    fn close(&mut self) {
        self.pb.close();
    }
}

impl<R: Resources> Surface for RasterSurface<'_, R> {
    type Font = OutputFont;

    fn stroke(&mut self, points: &[Point], width: f64, c: Rgba) {
        self.draw_stroke(points, width, c, false);
    }

    fn outline(&mut self, ring: &[Point], width: f64, c: Rgba) {
        self.draw_stroke(ring, width, c, true);
    }

    fn fill(&mut self, polygon: &[Point], c: Rgba) {
        if let Some(path) = Self::path(polygon, true) {
            let p = paint(self.colors.apply(c));
            self.pixmap
                .fill_path(&path, &p, FillRule::Winding, transform(self.base), None);
        }
    }

    fn dot(&mut self, at: Point, r: f64, c: Rgba) {
        if let Some(path) = PathBuilder::from_circle(at.x as f32, at.y as f32, r as f32) {
            let p = paint(self.colors.apply(c));
            self.pixmap
                .fill_path(&path, &p, FillRule::Winding, transform(self.base), None);
        }
    }

    fn measure(&mut self, text: &str, font: Option<&OutputFont>, em: f64) -> (f64, f64) {
        crate::output::measure(self.chain(font), text, em)
    }

    fn text(&mut self, run: &TextRun<'_, OutputFont>) {
        let chain = self.chain(run.font).to_vec();
        let Some(first) = chain.first() else {
            return;
        };
        let em = run.em;
        let (asc, _, _) = first.vertical_metrics();
        let ascent = asc * em;
        let space = crate::output::text_space(run.top_left, run.angle, run.italic, ascent);
        let color = paint(self.colors.apply(run.color));
        let mut x = 0.0;
        for (s, f) in runs_of(&chain, run.text) {
            let Ok(font) = skrifa::FontRef::from_index(&f.data, f.index) else {
                continue;
            };
            let upem = f64::from(
                font.metrics(
                    skrifa::instance::Size::unscaled(),
                    skrifa::instance::LocationRef::default(),
                )
                .units_per_em
                .max(1),
            );
            let cmap = font.charmap();
            let outlines = font.outline_glyphs();
            let gm = font.glyph_metrics(
                skrifa::instance::Size::unscaled(),
                skrifa::instance::LocationRef::default(),
            );
            let mut pen = Pen {
                pb: PathBuilder::new(),
                dx: 0.0,
            };
            for ch in s.chars() {
                let Some(gid) = cmap.map(ch) else {
                    pen.dx += (0.5 * upem) as f32;
                    continue;
                };
                if let Some(glyph) = outlines.get(gid) {
                    let settings = skrifa::outline::DrawSettings::unhinted(
                        skrifa::instance::Size::unscaled(),
                        skrifa::instance::LocationRef::default(),
                    );
                    let _ = glyph.draw(settings, &mut pen);
                }
                pen.dx += gm.advance_width(gid).unwrap_or(0.0);
            }
            // Font units, y up from the baseline, onto the text's space: y down from its top.
            let u = em / upem;
            let glyphs = Affine([u, 0.0, 0.0, -u, x, ascent]);
            let m = self.base.then_after(space).then_after(glyphs);
            if let Some(path) = pen.pb.finish() {
                self.pixmap
                    .fill_path(&path, &color, FillRule::Winding, transform(m), None);
            }
            x += f64::from(pen.dx) * u;
        }
        if run.underline {
            let y = ascent + 0.12 * em;
            let a = space.apply(pt(0.0, y));
            let b = space.apply(pt(x, y));
            self.draw_stroke(&[a, b], 0.05 * em, run.color, false);
        }
    }

    fn image(&mut self, corners: [Point; 4], file: &str) -> bool {
        if !self.images.contains_key(file) {
            let img = self.res.image(file).and_then(|(mut data, w, h)| {
                // tiny-skia keeps colours premultiplied by their opacity.
                for px in data.as_chunks_mut::<4>().0 {
                    let a = u16::from(px[3]);
                    for c in &mut px[..3] {
                        *c = (u16::from(*c) * a / 255) as u8;
                    }
                }
                Pixmap::from_vec(data, tiny_skia::IntSize::from_wh(w, h)?)
            });
            self.images.insert(file.to_string(), img);
        }
        let Some(Some(img)) = self.images.get(file) else {
            return false;
        };
        let [ll, _, ur, ul] = corners;
        let (w, h) = (f64::from(img.width()), f64::from(img.height()));
        // Image pixels (y down) onto the frame: its top row at the top.
        let frame = Affine([
            (ur.x - ul.x) / w,
            (ur.y - ul.y) / w,
            (ll.x - ul.x) / h,
            (ll.y - ul.y) / h,
            ul.x,
            ul.y,
        ]);
        let m = self.base.then_after(frame);
        self.pixmap.draw_pixmap(
            0,
            0,
            img.as_ref(),
            &PixmapPaint {
                quality: tiny_skia::FilterQuality::Bilinear,
                ..PixmapPaint::default()
            },
            transform(m),
            None,
        );
        true
    }

    fn tolerance(&self) -> f64 {
        // Within a quarter pixel.
        0.25 / self.px_per_mm
    }
}

/// The page's pixels in the file format, at the colour depth.
fn encode(pixmap: &Pixmap, o: &Options) -> Result<Vec<u8>, String> {
    use image::{DynamicImage, GrayImage, RgbImage};
    let (w, h) = (pixmap.width(), pixmap.height());
    // On white paper every pixel is opaque: premultiplied equals straight.
    let rgb: Vec<u8> = pixmap
        .data()
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|p| [p[0], p[1], p[2]])
        .collect();
    let rgb = RgbImage::from_raw(w, h, rgb).ok_or("bad image size")?;
    let img = match o.depth {
        24 => DynamicImage::ImageRgb8(rgb),
        depth => {
            let levels: u16 = match depth {
                1 => 2,
                4 => 16,
                _ => 256,
            };
            let gray = DynamicImage::ImageRgb8(rgb).to_luma8();
            let step = 255 / (levels - 1);
            let reduced: Vec<u8> = gray
                .as_raw()
                .iter()
                .map(|v| {
                    let k = (u16::from(*v) * (levels - 1) + 127) / 255;
                    (k * step) as u8
                })
                .collect();
            DynamicImage::ImageLuma8(GrayImage::from_raw(w, h, reduced).ok_or("bad image size")?)
        }
    };
    let mut out = std::io::Cursor::new(Vec::new());
    match o.format {
        Format::Png => {
            use image::codecs::png::{CompressionType, FilterType, PngEncoder};
            let level = match o.compression.as_str() {
                "fast" => CompressionType::Fast,
                "best" => CompressionType::Best,
                _ => CompressionType::Default,
            };
            img.write_with_encoder(PngEncoder::new_with_quality(
                &mut out,
                level,
                FilterType::Adaptive,
            ))
        }
        Format::Jpg => {
            let quality = match o.compression.as_str() {
                "low" => 50,
                "high" => 95,
                _ => 75,
            };
            img.write_with_encoder(image::codecs::jpeg::JpegEncoder::new_with_quality(
                &mut out, quality,
            ))
        }
        // GIF needs colour frames.
        Format::Gif => {
            DynamicImage::ImageRgba8(img.to_rgba8()).write_to(&mut out, image::ImageFormat::Gif)
        }
        Format::Bmp => img.write_to(&mut out, image::ImageFormat::Bmp),
        Format::Tiff => img.write_to(&mut out, image::ImageFormat::Tiff),
    }
    .map_err(|e| e.to_string())?;
    Ok(out.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::output::{ColorMode, FontData};
    use crate::scene::{PageContent, SceneOptions, content_of, frame_view};
    use seized_core::object::{Document, Object};
    use seized_core::page::{PageRef, PageStructure};
    use seized_core::props::class;
    use seized_core::value::{DisplayFormat, Lang, MlText, Value};

    struct Test;

    impl Resources for Test {
        fn builtin(&mut self) -> Vec<FontData> {
            vec![FontData {
                data: Arc::new(epaint_default_fonts::UBUNTU_LIGHT.to_vec()),
                index: 0,
                italic_face: false,
            }]
        }
        fn font(&mut self, _: &str, _: bool, _: bool) -> Option<FontData> {
            None
        }
        fn image(&mut self, _: &str) -> Option<(Vec<u8>, u32, u32)> {
            None
        }
    }

    /// A page in plot frame `frame` with a line and a text, and its scene.
    fn page(frame: &str) -> (Document, ObjectIdAlias) {
        let mut doc = Document::new();
        let mut p = Object::new(class::PAGE);
        p.props.insert_raw("page_name", 0, Value::Text("1".into()));
        p.props.insert_raw(
            seized_core::plot_frame::FRAME_KEY,
            0,
            Value::Text(frame.into()),
        );
        let id = p.id;
        doc.insert(p);
        let (_, line) = seized_core::graphics::new_element(
            id,
            seized_geom::Shape::Line {
                a: pt(30.0, 30.0),
                b: pt(150.0, 150.0),
            },
        );
        let (_, text) = seized_core::text::new_text(
            id,
            pt(40.0, 200.0),
            [(
                seized_core::text::CONTENT_KEY,
                Value::MlText(MlText::single(Lang::new("en"), "Pump")),
            )],
        );
        for c in [line, text] {
            if let seized_core::command::Change::Insert(o) = c {
                doc.insert(o);
            }
        }
        (doc, id)
    }

    type ObjectIdAlias = seized_core::object::ObjectId;

    fn render(frame: &str, o: &Options) -> Vec<u8> {
        let (doc, id) = page(frame);
        let settings = seized_core::settings::Settings::new(
            seized_core::settings::SettingsRegistry::standard(),
        );
        let lang = Lang::new("en");
        let display = DisplayFormat::from_settings(&settings, lang.clone());
        let content: PageContent = content_of(
            &doc,
            id,
            &SceneOptions {
                settings: &settings,
                languages: &seized_core::translation::Display::single(lang.clone()),
                project: None,
                display: &display,
                show_invisible: false,
                hidden_color: None,
                empty_text: None,
                edit_background: false,
            },
        )
        .unwrap();
        let page = Page {
            content: &content,
            frame: frame_view(
                &doc,
                &PageRef(doc.get(id).unwrap()),
                &PageStructure::default(),
                None,
                &display,
                Some((1, 1)),
                &|c| c.to_string(),
            ),
            fonts: HashMap::new(),
            bookmark: Vec::new(),
            document: None,
            id,
            jumps: Vec::new(),
            sheet: None,
        };
        let mut res = Test;
        Renderer::new(&mut res).unwrap().page(&page, o).unwrap()
    }

    fn options(format: Format) -> Options {
        Options {
            area: None,
            width: 1000,
            format,
            compression: "default".into(),
            depth: 24,
            colors: Colors::COLOR,
            draw: DrawOptions {
                qr_shift_jis: false,
                text_box_mm: None,
            },
        }
    }

    #[test]
    fn every_page_is_as_wide_as_asked() {
        // PAGE-042 acceptance: width 1000; an A3 and an A4 page both export 1000 px wide.
        for (frame, height) in [("A3 landscape", 707), ("A4 portrait", 1414)] {
            let png = render(frame, &options(Format::Png));
            let img = image::load_from_memory(&png).unwrap();
            assert_eq!((img.width(), img.height()), (1000, height), "{frame}");
            // Something is drawn: the frame, the line, the text.
            let dark = img.to_luma8().pixels().filter(|p| p.0[0] < 128).count();
            assert!(dark > 1000, "{frame}: {dark} dark pixels");
        }
    }

    #[test]
    fn formats_and_colour_depths() {
        // PAGE-041: BMP, GIF, JPG, PNG, TIFF; PAGE-042: 1 bit per pixel is two colours.
        for f in Format::ALL {
            let bytes = render("A4 portrait", &options(f));
            let img = image::load_from_memory(&bytes).unwrap_or_else(|e| panic!("{f:?}: {e}"));
            assert_eq!(img.width(), 1000, "{f:?}");
        }
        let two = render(
            "A4 portrait",
            &Options {
                depth: 1,
                ..options(Format::Png)
            },
        );
        let img = image::load_from_memory(&two).unwrap().to_luma8();
        assert!(img.pixels().all(|p| p.0[0] == 0 || p.0[0] == 255));
    }

    #[test]
    fn white_turns_black_only_when_inverted() {
        // PAGE-041: in black and white, white elements stay white unless inverted.
        let bw = |invert_white| Colors {
            mode: ColorMode::BlackWhite,
            invert_white,
        };
        assert_eq!(bw(false).apply([255, 255, 255, 255]), [255, 255, 255, 255]);
        assert_eq!(bw(true).apply([255, 255, 255, 255]), [0, 0, 0, 255]);
        assert_eq!(bw(false).apply([200, 30, 30, 255]), [0, 0, 0, 255]);
        let grey = Colors {
            mode: ColorMode::Grayscale,
            invert_white: false,
        };
        let [r, g, b, _] = grey.apply([200, 30, 30, 255]);
        assert!(r == g && g == b);
    }
}
