//! What every output medium shares (ADR-0015): the page to output, fonts from the app with
//! fallbacks for missing characters, colour modes, and drawing a page without editing marks.

use std::collections::HashMap;
use std::sync::Arc;

use krilla::text::Font;
use seized_geom::{Point, Rect, pt};
use skrifa::MetadataProvider;

use crate::paint::{self, FontFace, Rgba, Surface};
use crate::scene::{FrameView, PageContent};

/// How colours are output (PAGE-041, PAGE-045).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorMode {
    /// Colour on white.
    Color,
    /// Everything but images black on white.
    BlackWhite,
    /// Grey values of the colours on white.
    Grayscale,
}

/// The colours of an output: the mode, and whether white elements turn black in black and
/// white (PAGE-041: else they stay white, unseen on the paper).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Colors {
    pub mode: ColorMode,
    pub invert_white: bool,
}

impl Colors {
    pub const COLOR: Colors = Colors {
        mode: ColorMode::Color,
        invert_white: false,
    };

    /// `c` as output.
    pub fn apply(&self, c: Rgba) -> Rgba {
        let [r, g, b, a] = c;
        match self.mode {
            ColorMode::Color => c,
            ColorMode::BlackWhite => {
                // The near-white palette entries count as white.
                let white = r >= 240 && g >= 240 && b >= 240;
                if white && !self.invert_white {
                    [255, 255, 255, a]
                } else {
                    [0, 0, 0, a]
                }
            }
            ColorMode::Grayscale => {
                let l = (0.299 * f64::from(r) + 0.587 * f64::from(g) + 0.114 * f64::from(b)).round()
                    as u8;
                [l, l, l, a]
            }
        }
    }
}

/// What drawing a page for output needs besides the page.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DrawOptions {
    /// QR codes encode Shift JIS (GED-048).
    pub qr_shift_jis: bool,
    /// The project's size of text boxes (GED-048).
    pub text_box_mm: Option<(f64, f64)>,
}

/// A font as the app loaded it.
#[derive(Clone)]
pub struct FontData {
    pub data: Arc<Vec<u8>>,
    pub index: u32,
    /// The face is italic itself.
    pub italic_face: bool,
}

/// A text's font: an installed family in a style, or the built-in font when `family` is
/// `None`; `vertical` for "@" fonts (GED-009).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct FontKey {
    pub family: Option<String>,
    pub bold: bool,
    pub italic: bool,
    pub vertical: bool,
}

/// What the export needs from outside: fonts, image pixels and where links go.
pub trait Resources {
    /// The built-in fonts: the first draws texts in the built-in font, the others stand in
    /// for characters a font lacks.
    fn builtin(&mut self) -> Vec<FontData>;
    /// An installed family in a style.
    fn font(&mut self, family: &str, bold: bool, italic: bool) -> Option<FontData>;
    /// The pixels (RGBA, width, height) of an image file reference.
    fn image(&mut self, file: &str) -> Option<(Vec<u8>, u32, u32)>;
    /// The URL a hyperlink's document or a QR code's content opens, if any (PDF).
    fn link(&mut self, _target: &str) -> Option<String> {
        None
    }
    /// `page` is drawn: where a long export tells how far it is and can be stopped.
    fn drawn(&mut self, _page: &Page<'_>) -> Result<(), String> {
        Ok(())
    }
}

/// One page to export.
#[derive(Clone)]
pub struct Page<'a> {
    pub content: &'a PageContent,
    pub frame: FrameView,
    /// The font of each text not in the built-in font.
    pub fonts: HashMap<seized_core::object::ObjectId, FontKey>,
    /// Where it sits in the bookmarks: structure levels, then the page.
    pub bookmark: Vec<String>,
    /// An external document page: its file, linked over the drawing area (PAGE-011).
    pub document: Option<String>,
    /// The page it is (where jumps to it land).
    pub id: seized_core::object::ObjectId,
    /// Areas that jump to other pages (PAGE-043).
    pub jumps: Vec<Jump>,
    /// The sheet of a print frame it is (HDOC-047); none: the options lay the page out.
    pub sheet: Option<Sheet>,
}

/// One sheet of a print frame (HDOC-047): a part of a page on its own paper.
#[derive(Debug, Clone, PartialEq)]
pub struct Sheet {
    pub place: crate::pdf::Placement,
    /// What stands in the margins: page number and scale.
    pub notes: Vec<seized_core::harness_board_print::Note>,
}

impl Sheet {
    /// The sheets of print frame `f`.
    pub fn of(f: &seized_core::harness_board_print::PrintFrame) -> Vec<Sheet> {
        let paper = f.sheet();
        let [l, r, t, b] = f.margins;
        f.tiles()
            .into_iter()
            .map(|tile| Sheet {
                place: crate::pdf::Placement {
                    paper,
                    scale: (f.scale, f.scale),
                    offset: (l - tile.area.0.x * f.scale, b - tile.area.0.y * f.scale),
                    area: ((l, b), (paper.0 - r, paper.1 - t)),
                },
                notes: tile.notes,
            })
            .collect()
    }
}

/// A link inside the document (PAGE-043): the rectangle `area` (page mm) of one page jumps
/// to point `at` of page `page`, if that page is exported too; `frame` (that page's mm) is
/// the target's area, framed red for a moment after the jump.
#[derive(Debug, Clone, PartialEq)]
pub struct Jump {
    pub area: (Point, Point),
    pub page: seized_core::object::ObjectId,
    pub at: Point,
    pub frame: (Point, Point),
}

/// A loaded font: krilla's handle and what measuring needs.
pub(crate) struct Loaded {
    pub(crate) font: Font,
    pub(crate) data: Arc<Vec<u8>>,
    pub(crate) index: u32,
}

impl Loaded {
    pub(crate) fn new(f: &FontData) -> Option<Self> {
        let font = Font::new(f.data.clone().into(), f.index)?;
        Some(Loaded {
            font,
            data: f.data.clone(),
            index: f.index,
        })
    }

    fn with<R>(&self, f: impl FnOnce(&skrifa::FontRef<'_>) -> R) -> Option<R> {
        skrifa::FontRef::from_index(&self.data, self.index)
            .ok()
            .map(|r| f(&r))
    }

    fn has(&self, ch: char) -> bool {
        self.with(|r| r.charmap().map(ch).is_some())
            .unwrap_or(false)
    }

    /// Advance of `text` and ascent, descent and line gap, in em.
    pub(crate) fn advance(&self, text: &str) -> f64 {
        self.with(|r| {
            let upem = f64::from(
                r.metrics(
                    skrifa::instance::Size::unscaled(),
                    skrifa::instance::LocationRef::default(),
                )
                .units_per_em
                .max(1),
            );
            let gm = r.glyph_metrics(
                skrifa::instance::Size::unscaled(),
                skrifa::instance::LocationRef::default(),
            );
            let cmap = r.charmap();
            text.chars()
                .map(|c| {
                    cmap.map(c)
                        .and_then(|g| gm.advance_width(g))
                        .map_or(0.5, |a| f64::from(a) / upem)
                })
                .sum()
        })
        .unwrap_or(0.0)
    }

    pub(crate) fn vertical_metrics(&self) -> (f64, f64, f64) {
        self.with(|r| {
            let m = r.metrics(
                skrifa::instance::Size::unscaled(),
                skrifa::instance::LocationRef::default(),
            );
            let upem = f64::from(m.units_per_em.max(1));
            (
                f64::from(m.ascent) / upem,
                f64::from(-m.descent) / upem,
                f64::from(m.leading) / upem,
            )
        })
        .unwrap_or((0.8, 0.2, 0.0))
    }
}

/// The font chain of a text: its own font first, then the built-in ones.
pub struct OutputFont {
    pub(crate) chain: Vec<Arc<Loaded>>,
    pub(crate) vertical: bool,
    pub(crate) italic_face: bool,
}

impl FontFace for OutputFont {
    fn vertical(&self) -> bool {
        self.vertical
    }

    fn italic_face(&self) -> bool {
        self.italic_face
    }
}

impl OutputFont {
    /// `text` cut into runs each drawn by the first font that has its characters.
    fn runs<'t>(&self, text: &'t str) -> Vec<(&'t str, &Arc<Loaded>)> {
        let mut out: Vec<(&'t str, &Arc<Loaded>)> = Vec::new();
        let mut start = 0;
        let mut current: Option<usize> = None;
        for (i, ch) in text.char_indices() {
            let k = self.chain.iter().position(|f| f.has(ch)).unwrap_or(0);
            if current.is_some_and(|c| c != k) {
                out.push((&text[start..i], &self.chain[current.expect("set")]));
                start = i;
            }
            current = Some(k);
        }
        if let Some(c) = current {
            out.push((&text[start..], &self.chain[c]));
        }
        out
    }
}

/// An affine map: x' = a x + c y + e, y' = b x + d y + f.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Affine(pub(crate) [f64; 6]);

impl Affine {
    /// First `other`, then `self`.
    pub(crate) fn then_after(self, other: Affine) -> Affine {
        let [a, b, c, d, e, f] = self.0;
        let [a2, b2, c2, d2, e2, f2] = other.0;
        Affine([
            a * a2 + c * b2,
            b * a2 + d * b2,
            a * c2 + c * d2,
            b * c2 + d * d2,
            a * e2 + c * f2 + e,
            b * e2 + d * f2 + f,
        ])
    }

    pub(crate) fn apply(&self, p: Point) -> Point {
        let [a, b, c, d, e, f] = self.0;
        pt(a * p.x + c * p.y + e, b * p.x + d * p.y + f)
    }
}

pub(crate) fn runs_of<'t, 'f>(
    chain: &'f [Arc<Loaded>],
    text: &'t str,
) -> Vec<(&'t str, &'f Arc<Loaded>)> {
    OutputFont {
        chain: chain.to_vec(),
        vertical: false,
        italic_face: false,
    }
    .runs(text)
    .into_iter()
    .map(|(s, f)| {
        let k = chain.iter().position(|c| Arc::ptr_eq(c, f)).unwrap_or(0);
        (s, &chain[k])
    })
    .collect()
}

/// Ink on white paper.
pub(crate) const INK: Rgba = [0, 0, 0, 255];
pub(crate) const PAPER: Rgba = [255, 255, 255, 255];

fn rgb(index: u8) -> Rgba {
    let [r, g, b] = seized_core::color::rgb(index, seized_core::color::Background::White);
    [r, g, b, 255]
}

/// Draws one page as the editor does, without editing marks, and collects its links.
pub(crate) fn draw_page<S: Surface<Font = OutputFont>>(
    s: &mut S,
    page: &Page<'_>,
    fonts: &HashMap<seized_core::object::ObjectId, OutputFont>,
    o: &DrawOptions,
    links: &mut Vec<(Vec<Point>, String)>,
) {
    paint::frame(s, &page.frame, INK);
    if let Some(file) = &page.document {
        let (w, h) = page.frame.size_mm;
        let m = seized_core::coords::FRAME_MARGIN_MM * page.frame.scale;
        links.push((vec![pt(m, m), pt(w - m, h - m)], file.clone()));
    }
    // PDAT-016: elements on layers that are not printed stay out of output.
    for it in page.content.drawn().filter(|it| it.format.print) {
        draw_item(s, it, fonts, o, links);
    }
}

/// Draws one element of a page, and collects its link.
fn draw_item<S: Surface<Font = OutputFont>>(
    s: &mut S,
    it: &crate::scene::Item,
    fonts: &HashMap<seized_core::object::ObjectId, OutputFont>,
    o: &DrawOptions,
    links: &mut Vec<(Vec<Point>, String)>,
) {
    let line = rgb(it.format.color);
    let look = paint::Look {
        line,
        fill: rgb(it.format.fill_color),
        pattern: if it.format.fill.solid() {
            line
        } else {
            rgb(it.format.fill_color)
        },
    };
    if let Some(t) = &it.text {
        paint::text(s, t, fonts.get(&it.id), o.text_box_mm, line);
        if let Some(target) = &it.link {
            links.push((it.outline().vertices(), target.clone()));
        }
        return;
    }
    if let Some(content) = &it.qr {
        paint::qr(s, &it.shape, content, o.qr_shift_jis, INK, PAPER);
        // GED-047: a code of a web or mail address links to it; other content does not.
        if matches!(
            seized_core::text::Link::of(content),
            seized_core::text::Link::Web(_) | seized_core::text::Link::Mail(_)
        ) {
            links.push((it.shape.vertices(), content.clone()));
        }
        return;
    }
    if let Some(file) = &it.image {
        paint::image(s, &it.shape, file, INK);
        return;
    }
    if let Some((d, layer_color)) = &it.dim {
        paint::dimension(s, d, rgb(*layer_color), line);
        return;
    }
    paint::element(s, &it.shape, &it.format, &look);
}

/// A surface that draws nothing and remembers what would have been covered.
struct Extent<'a> {
    builtin: &'a [Arc<Loaded>],
    covered: Option<Rect>,
}

impl Extent<'_> {
    fn cover(&mut self, points: &[Point], by: f64) {
        for p in points {
            let r = Rect::from_corners(pt(p.x - by, p.y - by), pt(p.x + by, p.y + by));
            self.covered = Some(self.covered.map_or(r, |c| c.union(r)));
        }
    }
}

impl Surface for Extent<'_> {
    type Font = OutputFont;

    fn stroke(&mut self, points: &[Point], width: f64, _: Rgba) {
        self.cover(points, width / 2.0);
    }

    fn outline(&mut self, ring: &[Point], width: f64, _: Rgba) {
        self.cover(ring, width / 2.0);
    }

    fn fill(&mut self, polygon: &[Point], _: Rgba) {
        self.cover(polygon, 0.0);
    }

    fn dot(&mut self, at: Point, r: f64, _: Rgba) {
        self.cover(&[at], r);
    }

    fn measure(&mut self, text: &str, font: Option<&OutputFont>, em: f64) -> (f64, f64) {
        measure(font.map_or(self.builtin, |f| &f.chain), text, em)
    }

    fn text(&mut self, run: &paint::TextRun<'_, OutputFont>) {
        let (w, h) = self.measure(run.text, run.font, run.em);
        if w <= 0.0 {
            return;
        }
        let space = text_space(run.top_left, run.angle, false, 0.0);
        let corners = [(0.0, 0.0), (w, 0.0), (w, h), (0.0, h)].map(|(x, y)| space.apply(pt(x, y)));
        self.cover(&corners, 0.0);
    }

    fn image(&mut self, corners: [Point; 4], _: &str) -> bool {
        self.cover(&corners, 0.0);
        true
    }

    fn tolerance(&self) -> f64 {
        0.05
    }
}

/// Each printed element of `page` with the rectangle (page mm) it covers as drawn.
pub(crate) fn extents<'p>(
    page: &Page<'p>,
    builtin: &[Arc<Loaded>],
    fonts: &HashMap<seized_core::object::ObjectId, OutputFont>,
    o: &DrawOptions,
) -> Vec<(&'p crate::scene::Item, Rect)> {
    page.content
        .drawn()
        .filter(|it| it.format.print)
        .filter_map(|it| {
            let mut s = Extent {
                builtin,
                covered: None,
            };
            draw_item(&mut s, it, fonts, o, &mut Vec::new());
            Some((it, s.covered?))
        })
        .collect()
}

/// The fonts of a page's texts: each text's own font first, then the built-in ones. Fonts
/// load once per output (`loaded`).
pub(crate) fn page_fonts<R: Resources>(
    page: &Page<'_>,
    builtin: &[Arc<Loaded>],
    loaded: &mut HashMap<FontKey, Option<(Arc<Loaded>, bool)>>,
    res: &mut R,
) -> HashMap<seized_core::object::ObjectId, OutputFont> {
    let mut fonts = HashMap::new();
    for (id, key) in &page.fonts {
        let own = loaded
            .entry(key.clone())
            .or_insert_with(|| {
                let family = key.family.as_deref()?;
                let f = res.font(family, key.bold, key.italic)?;
                Loaded::new(&f).map(|l| (Arc::new(l), f.italic_face))
            })
            .clone();
        let italic_face = own.as_ref().is_some_and(|(_, i)| *i);
        let mut chain: Vec<Arc<Loaded>> = own.into_iter().map(|(l, _)| l).collect();
        chain.extend(builtin.iter().cloned());
        fonts.insert(
            *id,
            OutputFont {
                chain,
                vertical: key.vertical,
                italic_face,
            },
        );
    }
    fonts
}

/// The built-in fonts as loaded.
pub(crate) fn builtin<R: Resources>(res: &mut R) -> Result<Vec<Arc<Loaded>>, String> {
    let fonts: Vec<Arc<Loaded>> = res
        .builtin()
        .iter()
        .filter_map(Loaded::new)
        .map(Arc::new)
        .collect();
    if fonts.is_empty() {
        return Err("no font to write texts with".into());
    }
    Ok(fonts)
}

/// Where a text's line is drawn from: x along the text, y down from its top, mm on the
/// page; a slanted text leans about its baseline `ascent` below the top.
pub(crate) fn text_space(top_left: Point, angle: f64, italic: bool, ascent: f64) -> Affine {
    let (s, c) = angle.to_radians().sin_cos();
    let local = Affine([c, s, s, -c, top_left.x, top_left.y]);
    let slant = if italic {
        Affine([1.0, 0.0, -0.2, 1.0, 0.2 * ascent, 0.0])
    } else {
        Affine([1.0, 0.0, 0.0, 1.0, 0.0, 0.0])
    };
    local.then_after(slant)
}

/// The width and line height of `text` in mm, drawn by `chain` at `em`.
pub(crate) fn measure(chain: &[Arc<Loaded>], text: &str, em: f64) -> (f64, f64) {
    let Some(first) = chain.first() else {
        return (0.0, em);
    };
    let w: f64 = runs_of(chain, text).iter().map(|(s, f)| f.advance(s)).sum();
    let (asc, desc, gap) = first.vertical_metrics();
    (w * em, (asc + desc + gap) * em)
}
