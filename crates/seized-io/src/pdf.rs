//! PDF export (T2.23; spec PAGE-043, PAGE-045..047, PAGE-051, PAGE-052; ADR-0015): one file
//! of vector pages with searchable text in embedded fonts, bookmarks of the page tree, links
//! of hyperlinks and QR codes, at original size or fitted to a paper format, in colour, black
//! and white or grey, optionally as PDF/A-1b.

use std::collections::HashMap;
use std::sync::Arc;

use krilla::Document;
use krilla::geom::{PathBuilder, Point as KPoint, Rect as KRect, Size, Transform};
use krilla::paint::{Fill, FillRule, LineCap, LineJoin, Stroke};
use krilla::surface::Surface as KSurface;
use krilla::text::TextDirection;
use seized_geom::{Point, pt};

use crate::output::{
    Affine, Colors, DrawOptions, Loaded, OutputFont, Page, Resources, draw_page, runs_of,
};
use crate::paint::{Rgba, Surface, TextRun};

/// Points per millimetre.
const PT: f64 = 72.0 / 25.4;

/// The paper and how a page sits on it (PAGE-052, PAGE-055).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum OutputSize {
    /// The paper of each page's plot frame.
    Original,
    /// Pages scaled to fit this paper (mm), never turned: keeping their aspect ratio, or
    /// stretched to cover it.
    Fit {
        width: f64,
        height: f64,
        keep_aspect: bool,
    },
    /// Pages at a fixed scale on this paper: `factor` paper mm per sheet mm across and up
    /// (1:1 with adjustment factors, PAGE-055), placed at `position`; what does not fit the
    /// printable area is cut off. With `frame_size` a page of scale 1:n prints its frame at
    /// the frame's own size (its sheet shrunk by n); without, sheet mm print as paper mm.
    Exact {
        width: f64,
        height: f64,
        factor: (f64, f64),
        position: Position,
        frame_size: bool,
    },
}

/// Where an exactly scaled page sits in the printable area (PAGE-055).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Position {
    Center,
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

/// Where a sheet goes on its paper, in paper mm from its lower left.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placement {
    pub paper: (f64, f64),
    /// Paper mm per sheet mm, across and up.
    pub scale: (f64, f64),
    /// The sheet's lower left corner.
    pub offset: (f64, f64),
    /// The printable area (inside the margins), lower left and upper right.
    pub area: ((f64, f64), (f64, f64)),
}

/// Blank borders the page is fitted inside (PAGE-051), mm.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Margins {
    pub left: f64,
    pub right: f64,
    pub top: f64,
    pub bottom: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Options {
    pub title: String,
    pub colors: Colors,
    pub size: OutputSize,
    /// `None`: no print margins.
    pub margins: Option<Margins>,
    /// PDF/A-1b for long-term archiving (PAGE-047).
    pub pdfa: bool,
    /// The file can be read, printed and copied from, not changed (PAGE-047). Not with
    /// PDF/A, which allows no encryption.
    pub read_only: bool,
    /// Laid out so that a browser shows the first page while the rest loads (PAGE-047).
    pub quick_web: bool,
    pub draw: DrawOptions,
    /// When the document was made (seconds since the Unix epoch); PDF/A requires it.
    pub created: i64,
    /// PAGE-047 "use zoom": a jump shows this many mm of its target's height; none shows
    /// the viewer's zoom unchanged.
    pub jump_zoom_mm: Option<f64>,
    /// Bookmarks besides the pages' own, added after them (ADR-0102: the device tree).
    pub tree: Vec<Bookmark>,
}

/// An extra bookmark: its path, the page it opens and the point (page mm) it shows.
#[derive(Debug, Clone, PartialEq)]
pub struct Bookmark {
    pub path: Vec<String>,
    pub page: seized_core::object::ObjectId,
    pub at: Point,
}

/// The viewer zoom (1 = 100 %) at which a section `mm` high fills a screen: about 250 mm
/// of page show at 100 % on a common screen.
pub fn zoom_factor(mm: f64) -> f64 {
    (250.0 / mm.max(1.0)).clamp(0.1, 99.9)
}

/// The classic cross-reference table krilla writes: each object's offset, where the table
/// and the `startxref` pointer to it lie.
struct Xref {
    /// Offsets by object number (0 is the free head).
    offsets: Vec<usize>,
    /// Where `xref` starts.
    table: usize,
    /// Where the first entry starts.
    entries: usize,
    /// Where `startxref` starts.
    start: usize,
}

fn find(hay: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    hay.get(from..)?
        .windows(needle.len())
        .position(|w| w == needle)
        .map(|k| k + from)
}

fn number(bytes: &[u8]) -> Option<usize> {
    std::str::from_utf8(bytes).ok()?.trim().parse().ok()
}

impl Xref {
    fn read(pdf: &[u8]) -> Option<Xref> {
        let start = pdf.windows(9).rposition(|w| w == b"startxref")?;
        let table = number(pdf.get(start + 9..)?.split(|b| *b == b'%').next()?)?;
        let entries = find(pdf, b"\n", find(pdf, b"\n", table)? + 1)? + 1;
        let count = number(pdf[find(pdf, b" ", table + 5)? + 1..entries].trim_ascii())?;
        let offsets = (0..count)
            .map(|k| {
                let at = entries + k * 20;
                number(pdf.get(at..at + 10)?)
            })
            .collect::<Option<_>>()?;
        Some(Xref {
            offsets,
            table,
            entries,
            start,
        })
    }

    /// The text of object `n` between `obj` and `endobj`.
    fn object<'a>(&self, pdf: &'a [u8], n: usize) -> Option<&'a [u8]> {
        let at = *self.offsets.get(n)?;
        let body = find(pdf, b"obj", at)? + 3;
        Some(pdf.get(body..find(pdf, b"endobj", body)?)?.trim_ascii())
    }

    /// The link annotations that jump inside the document, in file order: their number and
    /// the number of their destination object.
    fn jump_links(&self, pdf: &[u8]) -> Vec<(usize, usize)> {
        let mut out: Vec<(usize, usize, usize)> = Vec::new();
        for n in 1..self.offsets.len() {
            let Some(text) = self.object(pdf, n) else {
                continue;
            };
            if find(text, b"/Subtype/Link", 0).is_none() {
                continue;
            }
            if let Some(d) = find(text, b"/Dest ", 0)
                && let Some(sp) = find(text, b" ", d + 6)
                && let Some(dest) = number(&text[d + 6..sp])
            {
                out.push((self.offsets[n], n, dest));
            }
        }
        out.sort_unstable();
        out.into_iter().map(|(_, n, d)| (n, d)).collect()
    }
}

/// Gives the jumps' destinations (the link annotations', not the bookmarks') the zoom
/// `factor` (PAGE-047). krilla writes each destination as an object `[page /XYZ x y 0]`
/// (0: keep the zoom) and a classic cross-reference table; the zoom is written in and the
/// table's offsets moved by what the edits added before them. `None` when the file is not
/// laid out so; it is then left as it is.
fn zoom_jumps(pdf: &[u8], factor: f64) -> Option<Vec<u8>> {
    let x = Xref::read(pdf)?;
    let zoom = format!("{:.3}", factor.clamp(0.1, 99.9));
    // Each destination's last number (the zoom) replaced: (where, how long, by what).
    let mut edits: Vec<(usize, usize, Vec<u8>)> = Vec::new();
    for (_, n) in x.jump_links(pdf) {
        let obj = *x.offsets.get(n)?;
        let end = find(pdf, b"endobj", obj)?;
        let xyz = find(&pdf[..end], b"/XYZ", obj)?;
        let close = find(&pdf[..end], b"]", xyz)?;
        let space = pdf[xyz..close].iter().rposition(|b| *b == b' ')? + xyz + 1;
        edits.push((space, close - space, zoom.as_bytes().to_vec()));
    }
    Some(rewrite(pdf, &x, edits))
}

/// `pdf` with `edits` (where, how long, the bytes replacing them) made in place: the
/// cross-reference table's offsets and the pointer to it move by what the edits before
/// them added.
fn rewrite(pdf: &[u8], x: &Xref, mut edits: Vec<(usize, usize, Vec<u8>)>) -> Vec<u8> {
    edits.sort_by_key(|(p, _, _)| *p);
    edits.dedup_by_key(|(p, _, _)| *p);
    let shift = |old: usize| -> usize {
        let moved: isize = edits
            .iter()
            .filter(|(p, _, _)| *p < old)
            .map(|(_, len, by)| by.len() as isize - *len as isize)
            .sum();
        (old as isize + moved) as usize
    };
    let mut out = Vec::with_capacity(pdf.len() + edits.iter().map(|e| e.2.len()).sum::<usize>());
    let mut from = 0;
    for (p, len, by) in &edits {
        out.extend_from_slice(&pdf[from..*p]);
        out.extend_from_slice(by);
        from = p + len;
    }
    out.extend_from_slice(&pdf[from..]);
    let table = shift(x.entries);
    for (k, old) in x.offsets.iter().enumerate().skip(1) {
        let text = format!("{:010}", shift(*old));
        out[table + k * 20..table + k * 20 + 10].copy_from_slice(text.as_bytes());
    }
    out.truncate(shift(x.start));
    out.extend_from_slice(format!("startxref\n{}\n%%EOF", shift(x.table)).as_bytes());
    out
}

/// The catalog entry naming the project page each PDF page shows and how its page mm map
/// onto the PDF's points (PRJ-072): a reviewed file's annotations come back as comments on
/// their pages. Viewers keep entries they do not know when they save.
pub const PAGE_MAP_KEY: &str = "SeizedPages";

/// One PDF page in the page map: the project page, and page mm onto PDF user space points
/// (y up): `x_pt = kx * x + ox`, `y_pt = ky * y + oy`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MappedPage {
    pub page: seized_core::object::ObjectId,
    pub kx: f64,
    pub ky: f64,
    pub ox: f64,
    pub oy: f64,
}

impl MappedPage {
    /// The page mm of PDF point `(x, y)`.
    pub fn to_mm(&self, x: f64, y: f64) -> Point {
        pt(
            (x - self.ox) / self.kx.max(1e-9),
            (y - self.oy) / self.ky.max(1e-9),
        )
    }
}

/// The page map as written: one `id kx ky ox oy` a page, `;` between.
pub fn page_map_text(pages: &[MappedPage]) -> String {
    pages
        .iter()
        .map(|p| format!("{} {:.6} {:.6} {:.4} {:.4}", p.page, p.kx, p.ky, p.ox, p.oy))
        .collect::<Vec<_>>()
        .join(";")
}

/// The page map read back; `None` when it is not one.
pub fn parse_page_map(text: &str) -> Option<Vec<MappedPage>> {
    text.split(';')
        .filter(|e| !e.trim().is_empty())
        .map(|e| {
            let f: Vec<&str> = e.split_whitespace().collect();
            let num = |k: usize| f.get(k)?.parse::<f64>().ok();
            Some(MappedPage {
                page: seized_core::object::ObjectId(f.first()?.parse().ok()?),
                kx: num(1)?,
                ky: num(2)?,
                ox: num(3)?,
                oy: num(4)?,
            })
        })
        .collect()
}

/// `pdf` with the page map in its catalog (PRJ-072), in place; `None` when the file is not
/// laid out as krilla writes it.
fn add_page_map(pdf: &[u8], map: &str) -> Option<Vec<u8>> {
    let x = Xref::read(pdf)?;
    let root = find(pdf, b"/Root", x.table)? + 5;
    let end = find(pdf, b"0 R", root)?;
    let catalog = number(&pdf[root..end])?;
    let at = *x.offsets.get(catalog)?;
    let close = find(pdf, b"endobj", at)?;
    let dict_end = pdf[at..close].windows(2).rposition(|w| w == b">>")? + at;
    let entry = format!("/{PAGE_MAP_KEY} ({map})\n");
    Some(rewrite(pdf, &x, vec![(dict_end, 0, entry.into_bytes())]))
}

/// The red frame of jump targets (PAGE-043) and the jump area shown while the button is
/// held. Each jump's target gets a hidden red square annotation on its page, and the link
/// goes there by a GoTo action followed by JavaScript that shows the frame for a moment
/// (viewers without JavaScript just jump); the link's highlight mode inverts its area while
/// pressed. `frames` are the targets' rectangles in PDF points, one per jump link in file
/// order. Written as an incremental update; `None` (the file left as it is) when the file
/// is not laid out as expected.
fn frame_jumps(pdf: &[u8], frames: &[(Point, Point)]) -> Option<Vec<u8>> {
    let x = Xref::read(pdf)?;
    let links = x.jump_links(pdf);
    if links.len() != frames.len() {
        return None;
    }
    let text = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
    let mut next = x.offsets.len();
    // Objects written anew: number and body.
    let mut objects: Vec<(usize, String)> = Vec::new();
    let mut page_frames: std::collections::BTreeMap<usize, Vec<usize>> = Default::default();
    for (k, ((link, dest), (lo, hi))) in links.iter().zip(frames).enumerate() {
        let target = text(x.object(pdf, *dest)?);
        let page: usize = number(target.trim_start_matches('[').split(' ').next()?.as_bytes())?;
        let name = format!("seized_jump_{k}");
        let frame = next;
        next += 1;
        objects.push((
            frame,
            format!(
                "<</Type/Annot/Subtype/Square/Rect[{:.3} {:.3} {:.3} {:.3}]/C[1 0 0]\
                 /BS<</W 2>>/F 2/NM({name})/P {page} 0 R>>",
                lo.x, lo.y, hi.x, hi.y
            ),
        ));
        page_frames.entry(page).or_default().push(frame);
        let js = format!(
            "var a=this.getAnnot(this.pageNum,'{name}');if(a){{a.hidden=false;\
             app.setTimeOut(\"var b=this.getAnnot(this.pageNum,'{name}');\
             if(b)b.hidden=true;\",1500);}}"
        );
        let body = text(x.object(pdf, *link)?).replacen(
            &format!("/Dest {dest} 0 R"),
            &format!("/H/I/A<</S/GoTo/D {dest} 0 R/Next<</S/JavaScript/JS({js})>>>>"),
            1,
        );
        objects.push((*link, body));
    }
    for (page, added) in page_frames {
        let refs: String = added.iter().map(|n| format!(" {n} 0 R")).collect();
        let body = text(x.object(pdf, page)?);
        let body = if let Some(at) = body.find("/Annots[") {
            format!("{}{refs} {}", &body[..at + 8], &body[at + 8..])
        } else if body.contains("/Annots") {
            // An indirect annotation array: not what krilla writes.
            return None;
        } else {
            body.replacen("<<", &format!("<</Annots[{}]", refs.trim_start()), 1)
        };
        objects.push((page, body));
    }
    // The update: the objects, their cross-reference section and a trailer pointing back.
    let trailer = text(pdf.get(find(pdf, b"trailer", x.table)? + 7..x.start)?);
    let size = find(trailer.as_bytes(), b"/Size ", 0)?;
    let size_end = size
        + 6
        + trailer[size + 6..]
            .find(|c: char| !c.is_ascii_digit())
            .unwrap_or(trailer.len() - size - 6);
    let trailer = format!(
        "{}/Size {next}/Prev {}{}",
        trailer[..size].trim(),
        x.table,
        trailer[size_end..].trim_end()
    );
    let mut out = pdf.to_vec();
    if !out.ends_with(b"\n") {
        out.push(b'\n');
    }
    objects.sort_by_key(|(n, _)| *n);
    let mut entries = Vec::new();
    for (n, body) in &objects {
        entries.push((*n, out.len()));
        out.extend_from_slice(format!("{n} 0 obj\n{body}\nendobj\n").as_bytes());
    }
    let table = out.len();
    // The free list's head first, as readers expect each section to start at 0.
    out.extend_from_slice(b"xref\n0 1\n0000000000 65535 f \n");
    for (n, at) in entries {
        out.extend_from_slice(format!("{n} 1\n{at:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(format!("trailer\n{trailer}\nstartxref\n{table}\n%%EOF").as_bytes());
    Some(out)
}

fn krilla_transform(m: Affine) -> Transform {
    let v = m.0.map(|x| x as f32);
    Transform::from_row(v[0], v[1], v[2], v[3], v[4], v[5])
}

/// An image without an alpha channel: PDF/A-1 allows no transparency, not even an unused one.
#[derive(Clone, Hash)]
struct Opaque {
    rgb: Arc<[u8]>,
    size: (u32, u32),
}

impl Opaque {
    /// The RGBA pixels `data`, laid on white.
    fn on_white(data: &[u8], width: u32, height: u32) -> Opaque {
        let rgb = data
            .as_chunks::<4>()
            .0
            .iter()
            .flat_map(|[r, g, b, alpha]| {
                let alpha = u32::from(*alpha);
                [r, g, b].map(|c| ((u32::from(*c) * alpha + 255 * (255 - alpha) + 127) / 255) as u8)
            })
            .collect();
        Opaque {
            rgb,
            size: (width, height),
        }
    }
}

impl krilla::image::CustomImage for Opaque {
    fn color_channel(&self) -> &[u8] {
        &self.rgb
    }
    fn alpha_channel(&self) -> Option<&[u8]> {
        None
    }
    fn bits_per_component(&self) -> krilla::image::BitsPerComponent {
        krilla::image::BitsPerComponent::Eight
    }
    fn size(&self) -> (u32, u32) {
        self.size
    }
    fn icc_profile(&self) -> Option<&[u8]> {
        None
    }
    fn color_space(&self) -> krilla::image::ImageColorspace {
        krilla::image::ImageColorspace::Rgb
    }
}

/// A PDF page as a drawing surface, in page mm.
struct PdfSurface<'s, 'p, R: Resources> {
    surface: &'s mut KSurface<'p>,
    res: &'s mut R,
    colors: Colors,
    builtin: &'s [Arc<Loaded>],
    images: &'s mut HashMap<String, Option<krilla::image::Image>>,
    /// Images lose their transparency on white: PDF/A-1 allows none.
    opaque: bool,
}

impl<R: Resources> PdfSurface<'_, '_, R> {
    fn paint(&self, c: Rgba) -> krilla::color::rgb::Color {
        let [r, g, b, _] = self.colors.apply(c);
        krilla::color::rgb::Color::new(r, g, b)
    }

    fn path(points: &[Point], close: bool) -> Option<krilla::geom::Path> {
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
        self.surface.set_fill(None);
        self.surface.set_stroke(Some(Stroke {
            paint: self.paint(c).into(),
            // The thinnest line a printer shows well.
            width: width.max(0.1) as f32,
            miter_limit: 4.0,
            line_cap: LineCap::Butt,
            line_join: LineJoin::Miter,
            opacity: krilla::num::NormalizedF32::ONE,
            dash: None,
        }));
        self.surface.draw_path(&path);
        self.surface.set_stroke(None);
    }

    fn fill_path(&mut self, path: &krilla::geom::Path, c: Rgba) {
        self.surface.set_stroke(None);
        self.surface.set_fill(Some(Fill {
            paint: self.paint(c).into(),
            opacity: krilla::num::NormalizedF32::ONE,
            rule: FillRule::NonZero,
        }));
        self.surface.draw_path(path);
        self.surface.set_fill(None);
    }

    fn chain<'f>(&'f self, font: Option<&'f OutputFont>) -> std::borrow::Cow<'f, [Arc<Loaded>]> {
        match font {
            Some(f) => std::borrow::Cow::Borrowed(&f.chain),
            None => std::borrow::Cow::Borrowed(self.builtin),
        }
    }
}

impl<R: Resources> Surface for PdfSurface<'_, '_, R> {
    type Font = OutputFont;

    fn stroke(&mut self, points: &[Point], width: f64, c: Rgba) {
        self.draw_stroke(points, width, c, false);
    }

    fn outline(&mut self, ring: &[Point], width: f64, c: Rgba) {
        self.draw_stroke(ring, width, c, true);
    }

    fn fill(&mut self, polygon: &[Point], c: Rgba) {
        if let Some(path) = Self::path(polygon, true) {
            self.fill_path(&path, c);
        }
    }

    fn dot(&mut self, at: Point, r: f64, c: Rgba) {
        let ring: Vec<Point> = (0..32)
            .map(|k| at + Point::ORIGIN.polar(r, f64::from(k) * 360.0 / 32.0))
            .collect();
        self.fill(&ring, c);
    }

    fn measure(&mut self, text: &str, font: Option<&OutputFont>, em: f64) -> (f64, f64) {
        crate::output::measure(&self.chain(font), text, em)
    }

    fn text(&mut self, run: &TextRun<'_, OutputFont>) {
        let chain = self.chain(run.font).into_owned();
        let Some(first) = chain.first() else {
            return;
        };
        let (asc, _, _) = first.vertical_metrics();
        let em = run.em;
        let ascent = asc * em;
        let m = crate::output::text_space(run.top_left, run.angle, run.italic, ascent);
        let color = self.paint(run.color);
        self.surface.push_transform(&krilla_transform(m));
        self.surface.set_stroke(None);
        self.surface.set_fill(Some(Fill {
            paint: color.into(),
            opacity: krilla::num::NormalizedF32::ONE,
            rule: FillRule::NonZero,
        }));
        let mut x = 0.0;
        for (s, f) in runs_of(&chain, run.text) {
            self.surface.draw_text(
                KPoint::from_xy(x as f32, ascent as f32),
                f.font.clone(),
                em as f32,
                s,
                false,
                TextDirection::Auto,
            );
            x += f.advance(s) * em;
        }
        self.surface.set_fill(None);
        if run.underline {
            let y = ascent + 0.12 * em;
            self.draw_stroke(&[pt(0.0, y), pt(x, y)], 0.05 * em, run.color, false);
        }
        self.surface.pop();
    }

    fn image(&mut self, corners: [Point; 4], file: &str) -> bool {
        if !self.images.contains_key(file) {
            let opaque = self.opaque;
            let img = self.res.image(file).and_then(|(data, w, h)| {
                if opaque {
                    let image = Opaque::on_white(&data, w, h);
                    krilla::image::Image::from_custom(image, false).ok()
                } else {
                    Some(krilla::image::Image::from_rgba8(data, w, h))
                }
            });
            self.images.insert(file.to_string(), img);
        }
        let Some(Some(img)) = self.images.get(file).cloned() else {
            return false;
        };
        let [ll, _, ur, ul] = corners;
        // The unit square, y down, onto the frame: its top row at the top.
        let m = Affine([
            ur.x - ul.x,
            ur.y - ul.y,
            ll.x - ul.x,
            ll.y - ul.y,
            ul.x,
            ul.y,
        ]);
        let Some(size) = Size::from_wh(1.0, 1.0) else {
            return false;
        };
        self.surface.push_transform(&krilla_transform(m));
        self.surface.draw_image(img, size);
        self.surface.pop();
        true
    }

    fn tolerance(&self) -> f64 {
        0.02
    }
}

/// Where a page of `sheet` mm at scale 1:`page_scale` goes on its paper.
pub fn placement(
    sheet: (f64, f64),
    page_scale: f64,
    size: OutputSize,
    margins: Option<Margins>,
) -> Placement {
    let paper = match size {
        OutputSize::Original => sheet,
        OutputSize::Fit { width, height, .. } | OutputSize::Exact { width, height, .. } => {
            (width, height)
        }
    };
    let m = margins.unwrap_or_default();
    let lo = (m.left, m.bottom);
    let area = (
        (paper.0 - m.left - m.right).max(1.0),
        (paper.1 - m.top - m.bottom).max(1.0),
    );
    let scale = match size {
        OutputSize::Fit {
            keep_aspect: false, ..
        } => (area.0 / sheet.0, area.1 / sheet.1),
        OutputSize::Exact {
            factor, frame_size, ..
        } => {
            let k = if frame_size {
                1.0 / page_scale.max(1e-9)
            } else {
                1.0
            };
            (factor.0 * k, factor.1 * k)
        }
        _ => {
            let s = (area.0 / sheet.0).min(area.1 / sheet.1);
            (s, s)
        }
    };
    let used = (sheet.0 * scale.0, sheet.1 * scale.1);
    let (fx, fy) = match size {
        OutputSize::Exact { position, .. } => match position {
            Position::Center => (0.5, 0.5),
            Position::TopLeft => (0.0, 1.0),
            Position::TopRight => (1.0, 1.0),
            Position::BottomLeft => (0.0, 0.0),
            Position::BottomRight => (1.0, 0.0),
        },
        _ => (0.5, 0.5),
    };
    Placement {
        paper,
        scale,
        offset: (lo.0 + (area.0 - used.0) * fx, lo.1 + (area.1 - used.1) * fy),
        area: (lo, (lo.0 + area.0, lo.1 + area.1)),
    }
}

/// One page of a work instruction PDF (T10.82; spec HPRJ-068): its title, its text lines
/// and its picture (RGBA, width, height).
pub struct InstructionPage {
    pub title: String,
    pub lines: Vec<String>,
    pub image: Option<(Vec<u8>, u32, u32)>,
}

/// A4 in mm, and the margin round what is written on it.
const A4: (f64, f64) = (210.0, 297.0);
const MARGIN: f64 = 15.0;

/// The PDF of work instruction `pages`, one A4 page each: the title, the text below it and
/// the picture filling the rest, its proportions kept. Written with the built-in font.
pub fn instructions<R: Resources>(
    title: &str,
    pages: &[InstructionPage],
    res: &mut R,
) -> Result<Vec<u8>, String> {
    use crate::paint::Surface as _;
    let mut doc = Document::new();
    let builtin = crate::output::builtin(res)?;
    let mut images: HashMap<String, Option<krilla::image::Image>> = HashMap::new();
    for (k, page) in pages.iter().enumerate() {
        let settings = krilla::page::PageSettings::from_wh((A4.0 * PT) as f32, (A4.1 * PT) as f32)
            .ok_or("the page has no size")?;
        let mut p = doc.start_page_with(settings);
        {
            let mut surface = p.surface();
            // Page mm, y up, onto PDF points, y down from the top.
            surface.push_transform(&krilla_transform(Affine([
                PT,
                0.0,
                0.0,
                -PT,
                0.0,
                A4.1 * PT,
            ])));
            let key = format!("instruction-{k}");
            if let Some((data, w, h)) = &page.image {
                let img = krilla::image::Image::from_rgba8(data.clone(), *w, *h);
                images.insert(key.clone(), Some(img));
            }
            let mut s = PdfSurface {
                surface: &mut surface,
                res,
                colors: Colors::COLOR,
                builtin: &builtin,
                images: &mut images,
                opaque: false,
            };
            let black = [0, 0, 0, 255];
            let mut y = A4.1 - MARGIN;
            let write = |s: &mut PdfSurface<'_, '_, R>, text: &str, em: f64, y: &mut f64| {
                s.text(&TextRun {
                    text,
                    top_left: pt(MARGIN, *y),
                    angle: 0.0,
                    em,
                    font: None,
                    color: black,
                    italic: false,
                    underline: false,
                });
                *y -= em * 1.4;
            };
            write(&mut s, &page.title, 6.0, &mut y);
            for l in &page.lines {
                write(&mut s, l, 4.0, &mut y);
            }
            if let Some((_, w, h)) = &page.image {
                // The picture fills the rest of the page, its proportions kept.
                let (bw, bh) = (A4.0 - 2.0 * MARGIN, (y - MARGIN - 4.0).max(10.0));
                let k = (bw / f64::from(*w)).min(bh / f64::from(*h));
                let (iw, ih) = (f64::from(*w) * k, f64::from(*h) * k);
                let top = y - 4.0;
                let corners = [
                    pt(MARGIN, top - ih),
                    pt(MARGIN + iw, top - ih),
                    pt(MARGIN + iw, top),
                    pt(MARGIN, top),
                ];
                s.image(corners, &key);
            }
            surface.pop();
            surface.finish();
        }
        p.finish();
    }
    doc.set_metadata(
        krilla::metadata::Metadata::new()
            .title(title.to_string())
            .creator(seized_core::APP_NAME.to_string()),
    );
    doc.finish().map_err(|e| format!("{e:?}"))
}

/// Builds the PDF of `pages`.
pub fn export<R: Resources>(
    pages: &[Page<'_>],
    o: &Options,
    res: &mut R,
) -> Result<Vec<u8>, String> {
    use krilla::configure::{Archival, ConfigurationBuilder};
    let mut settings = krilla::SerializeSettings::default();
    if o.pdfa {
        settings.configuration = ConfigurationBuilder::new()
            .with_archival_validator(Archival::A1_B)
            .finish()
            .map_err(|e| format!("{e:?}"))?;
    }
    let mut doc = Document::new_with(settings);
    let builtin = crate::output::builtin(res)?;
    let mut loaded = HashMap::new();
    let mut images = HashMap::new();
    let mut outline = Outline::default();
    // Every page's mapping first: a jump lands on a page written later (PAGE-043).
    let places: Vec<(Placement, Affine)> = pages
        .iter()
        .map(|page| {
            let place = match &page.sheet {
                Some(s) => s.place,
                None => placement(page.frame.size_mm, page.frame.scale, o.size, o.margins),
            };
            // Page mm, y up, onto PDF points, y down from the top.
            let (kx, ky) = (place.scale.0 * PT, place.scale.1 * PT);
            let (paper, offset) = (place.paper, place.offset);
            let base = Affine([kx, 0.0, 0.0, -ky, offset.0 * PT, (paper.1 - offset.1) * PT]);
            (place, base)
        })
        .collect();
    // The jumps' target frames in PDF points, in the order their links are written.
    let mut frames: Vec<(Point, Point)> = Vec::new();
    for (n, page) in pages.iter().enumerate() {
        let (place, base) = &places[n];
        let (place, base) = (*place, *base);
        let paper = place.paper;
        let settings =
            krilla::page::PageSettings::from_wh((paper.0 * PT) as f32, (paper.1 * PT) as f32)
                .ok_or("the page has no size")?;
        let mut p = doc.start_page_with(settings);
        let fonts = crate::output::page_fonts(page, &builtin, &mut loaded, res);
        let mut links: Vec<(Vec<Point>, String)> = Vec::new();
        {
            let mut surface = p.surface();
            // Nothing outside the printable area (an exactly scaled page may not fit).
            let ((x0, y0), (x1, y1)) = place.area;
            let clip = KRect::from_ltrb(
                (x0 * PT) as f32,
                ((paper.1 - y1) * PT) as f32,
                (x1 * PT) as f32,
                ((paper.1 - y0) * PT) as f32,
            )
            .and_then(|r| {
                let mut pb = PathBuilder::new();
                pb.push_rect(r);
                pb.finish()
            });
            if let Some(c) = &clip {
                surface.push_clip_path(c, &FillRule::NonZero);
            }
            surface.push_transform(&krilla_transform(base));
            let mut s = PdfSurface {
                surface: &mut surface,
                res,
                colors: o.colors,
                builtin: &builtin,
                images: &mut images,
                opaque: o.pdfa,
            };
            draw_page(&mut s, page, &fonts, &o.draw, &mut links);
            surface.pop();
            if clip.is_some() {
                surface.pop();
            }
            if let Some(sheet) = page.sheet.as_ref().filter(|s| !s.notes.is_empty()) {
                // Paper mm, y up.
                let paper_mm = Affine([PT, 0.0, 0.0, -PT, 0.0, paper.1 * PT]);
                surface.push_transform(&krilla_transform(paper_mm));
                let mut s = PdfSurface {
                    surface: &mut surface,
                    res,
                    colors: o.colors,
                    builtin: &builtin,
                    images: &mut images,
                    opaque: o.pdfa,
                };
                for n in &sheet.notes {
                    s.text(&TextRun {
                        text: &n.text,
                        top_left: n.at,
                        angle: 0.0,
                        em: n.em,
                        font: None,
                        color: [0, 0, 0, 255],
                        italic: false,
                        underline: false,
                    });
                }
                surface.pop();
            }
            surface.finish();
        }
        // Links: hyperlinks and QR codes with an address, an external document's file.
        for (outline_pts, target) in links {
            let Some(url) = res.link(&target) else {
                continue;
            };
            let mapped: Vec<Point> = outline_pts.iter().map(|q| base.apply(*q)).collect();
            let (lo, hi) = bounds(&mapped);
            if let Some(rect) = KRect::from_ltrb(lo.x as f32, lo.y as f32, hi.x as f32, hi.y as f32)
            {
                p.add_annotation(
                    krilla::annotation::LinkAnnotation::new(
                        rect,
                        krilla::annotation::Target::Action(
                            krilla::action::LinkAction::new(url).into(),
                        ),
                    )
                    .into(),
                );
            }
        }
        // Jumps to other exported pages (PAGE-043).
        for j in &page.jumps {
            let Some(k) = pages.iter().position(|q| q.id == j.page) else {
                continue;
            };
            let (lo, hi) = bounds(&[base.apply(j.area.0), base.apply(j.area.1)]);
            let at = places[k].1.apply(j.at);
            if let Some(rect) = KRect::from_ltrb(lo.x as f32, lo.y as f32, hi.x as f32, hi.y as f32)
            {
                let target = &places[k].1;
                frames.push(bounds(&[target.apply(j.frame.0), target.apply(j.frame.1)]));
                p.add_annotation(
                    krilla::annotation::LinkAnnotation::new(
                        rect,
                        krilla::annotation::Target::Destination(
                            krilla::destination::XyzDestination::new(
                                k,
                                KPoint::from_xy(at.x as f32, at.y as f32),
                            )
                            .into(),
                        ),
                    )
                    .into(),
                );
            }
        }
        p.finish();
        outline.add(&page.bookmark, n, KPoint::from_xy(0.0, 0.0));
        res.drawn(page)?;
    }
    // ADR-0102: a bookmark to a page left out of this file is left out too.
    for b in &o.tree {
        let Some(k) = pages.iter().position(|q| q.id == b.page) else {
            continue;
        };
        let at = places[k].1.apply(b.at);
        outline.add(&b.path, k, KPoint::from_xy(at.x as f32, at.y as f32));
    }
    doc.set_outline(outline.build());
    let (y, mo, d, h, mi, s) = seized_core::datetime::utc(o.created);
    let date = krilla::metadata::DateTime::new(y.clamp(0, 9999) as u16)
        .month(mo as u8)
        .day(d as u8)
        .hour(h as u8)
        .minute(mi as u8)
        .second(s as u8)
        .utc_offset_hour(0)
        .utc_offset_minute(0);
    doc.set_metadata(
        krilla::metadata::Metadata::new()
            .title(o.title.clone())
            .creator(seized_core::APP_NAME.to_string())
            .creation_date(date),
    );
    let pdf = doc.finish().map_err(|e| format!("{e:?}"))?;
    // PRJ-072: which project page each PDF page is, to read reviewers' comments back.
    let map: Vec<MappedPage> = pages
        .iter()
        .zip(&places)
        .map(|(page, (place, _))| {
            let (kx, ky) = (place.scale.0 * PT, place.scale.1 * PT);
            MappedPage {
                page: page.id,
                kx,
                ky,
                ox: place.offset.0 * PT,
                oy: place.offset.1 * PT,
            }
        })
        .collect();
    let pdf = add_page_map(&pdf, &page_map_text(&map)).unwrap_or(pdf);
    let pdf = match o.jump_zoom_mm {
        Some(mm) => zoom_jumps(&pdf, zoom_factor(mm)).unwrap_or(pdf),
        None => pdf,
    };
    // PAGE-043: no red frames in PDF/A, which allows no JavaScript, nor in a file that may
    // not be changed: showing one changes its annotation.
    let read_only = o.read_only && !o.pdfa;
    let pdf = if o.pdfa || read_only || frames.is_empty() {
        pdf
    } else {
        frame_jumps(&pdf, &frames).unwrap_or(pdf)
    };
    if read_only || o.quick_web {
        return crate::pdf_finish::finish(&pdf, read_only, o.quick_web);
    }
    Ok(pdf)
}

fn bounds(points: &[Point]) -> (Point, Point) {
    points.iter().fold(
        (pt(f64::MAX, f64::MAX), pt(f64::MIN, f64::MIN)),
        |(lo, hi), p| {
            (
                pt(lo.x.min(p.x), lo.y.min(p.y)),
                pt(hi.x.max(p.x), hi.y.max(p.y)),
            )
        },
    )
}

/// Bookmarks: a tree of the pages' bookmark paths, in page order.
#[derive(Default)]
struct Outline {
    roots: Vec<Node>,
}

struct Node {
    title: String,
    page: usize,
    /// Where on the page it opens (PDF points).
    at: KPoint,
    children: Vec<Node>,
}

impl Outline {
    /// Adds `path`; a node it creates opens `page` at `at`, one that exists keeps its own.
    fn add(&mut self, path: &[String], page: usize, at: KPoint) {
        let mut level = &mut self.roots;
        for title in path {
            let k = match level.iter().position(|n| &n.title == title) {
                Some(k) => k,
                None => {
                    level.push(Node {
                        title: title.clone(),
                        page,
                        at,
                        children: Vec::new(),
                    });
                    level.len() - 1
                }
            };
            level = &mut level[k].children;
        }
    }

    fn build(self) -> krilla::outline::Outline {
        fn node(n: Node) -> krilla::outline::OutlineNode {
            let mut o = krilla::outline::OutlineNode::new(
                n.title,
                krilla::destination::XyzDestination::new(n.page, n.at),
            );
            for c in n.children {
                o.push_child(node(c));
            }
            o
        }
        let mut out = krilla::outline::Outline::new();
        for n in self.roots {
            out.push_child(node(n));
        }
        out
    }
}

/// One mark of [`sheets`]: page mm, y up.
#[derive(Debug, Clone, PartialEq)]
pub enum Mark {
    /// An open line through the points, `width` mm wide.
    Line(Vec<Point>, f64),
    /// A closed ring through the points.
    Ring(Vec<Point>, f64),
    /// A text of em size `em` mm centred on `at`, in `font` or the built-in one.
    Text {
        at: Point,
        em: f64,
        text: String,
        font: Option<String>,
    },
}

/// A PDF of pages of exactly `size_mm`, each with its marks of `pages` drawn black at 1:1
/// (MFG-015): printed at 100 %, a millimetre of the drawing is a millimetre on the paper.
pub fn sheets<R: Resources>(
    size_mm: (f64, f64),
    pages: &[Vec<Mark>],
    res: &mut R,
) -> Result<Vec<u8>, String> {
    let mut doc = Document::new();
    let builtin = crate::output::builtin(res)?;
    let mut images = HashMap::new();
    let mut fonts: HashMap<&str, OutputFont> = HashMap::new();
    for m in pages.iter().flatten() {
        if let Mark::Text { font: Some(f), .. } = m
            && !fonts.contains_key(f.as_str())
            && let Some(face) = res.font(f, false, false).as_ref().and_then(Loaded::new)
        {
            let chain = std::iter::once(Arc::new(face)).chain(builtin.iter().cloned());
            fonts.insert(
                f,
                OutputFont {
                    chain: chain.collect(),
                    vertical: false,
                    italic_face: false,
                },
            );
        }
    }
    for marks in pages {
        let settings =
            krilla::page::PageSettings::from_wh((size_mm.0 * PT) as f32, (size_mm.1 * PT) as f32)
                .ok_or("the sheet has no size")?;
        let mut p = doc.start_page_with(settings);
        let mut surface = p.surface();
        // Page mm, y up, onto PDF points, y down from the top.
        surface.push_transform(&krilla_transform(Affine([
            PT,
            0.0,
            0.0,
            -PT,
            0.0,
            size_mm.1 * PT,
        ])));
        let mut s = PdfSurface {
            surface: &mut surface,
            res,
            colors: Colors::COLOR,
            builtin: &builtin,
            images: &mut images,
            opaque: false,
        };
        const BLACK: Rgba = [0, 0, 0, 255];
        for m in marks {
            match m {
                Mark::Line(points, width) => s.stroke(points, *width, BLACK),
                Mark::Ring(points, width) => s.outline(points, *width, BLACK),
                Mark::Text { at, em, text, font } => {
                    let font = font.as_deref().and_then(|f| fonts.get(f));
                    let (w, h) = s.measure(text, font, *em);
                    s.text(&TextRun {
                        text,
                        top_left: pt(at.x - w / 2.0, at.y + h / 2.0),
                        angle: 0.0,
                        em: *em,
                        font,
                        color: BLACK,
                        italic: false,
                        underline: false,
                    });
                }
            }
        }
        surface.pop();
        surface.finish();
        p.finish();
    }
    doc.finish().map_err(|e| format!("{e:?}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::output::{ColorMode, FontData, Page};
    use crate::scene::PageContent;
    use crate::scene::{SceneOptions, content_of, frame_view};
    use seized_core::object::{Document, Object};
    use seized_core::page::{PageRef, PageStructure};
    use seized_core::props::class;
    use seized_core::value::{DisplayFormat, Lang, MlText, Value};
    use std::sync::Arc;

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
        /// Eight red pixels, half transparent.
        fn image(&mut self, _: &str) -> Option<(Vec<u8>, u32, u32)> {
            Some(([255, 0, 0, 128].repeat(8), 4, 2))
        }
        fn link(&mut self, target: &str) -> Option<String> {
            target.starts_with("https://").then(|| target.to_string())
        }
    }

    #[test]
    fn a_work_instruction_has_a_page_per_step_with_its_picture() {
        // HPRJ-068 AC: a two-step scenario exports both steps.
        let pages: Vec<InstructionPage> = ["Front", "Top"]
            .iter()
            .map(|t| InstructionPage {
                title: format!("Step: {t}"),
                lines: vec!["Fit the connector".into()],
                image: Some((vec![200; 4 * 8 * 6], 8, 6)),
            })
            .collect();
        let pdf = instructions("Scenario 1", &pages, &mut Test).unwrap();
        let doc = lopdf::Document::load_mem(&pdf).unwrap();
        assert_eq!(doc.get_pages().len(), 2);
        let images = doc
            .objects
            .values()
            .filter(|o| {
                o.as_stream()
                    .ok()
                    .and_then(|s| s.dict.get(b"Subtype").ok())
                    .and_then(|v| v.as_name().ok())
                    == Some(b"Image".as_slice())
            })
            .count();
        assert!(images >= 2, "{images}");
    }

    #[test]
    fn a_sheet_is_exactly_its_size() {
        // MFG-015: the template's page is the field plus its edges at 1:1.
        let marks = [
            Mark::Ring(vec![pt(20.0, 20.0), pt(220.0, 20.0), pt(220.0, 120.0)], 0.2),
            Mark::Text {
                at: pt(50.0, 50.0),
                em: 2.5,
                text: "D10".into(),
                font: None,
            },
        ];
        let pdf = sheets((240.0, 140.0), &[marks.to_vec()], &mut Test).unwrap();
        let text = String::from_utf8_lossy(&pdf);
        // 240 mm and 140 mm in points.
        let k = text.find("MediaBox").expect("a media box");
        let media = &text[k..k + 40];
        assert!(
            media.contains("680.31") && media.contains("396.85"),
            "{media}"
        );
    }

    fn count(haystack: &[u8], needle: &[u8]) -> usize {
        haystack
            .windows(needle.len())
            .filter(|w| *w == needle)
            .count()
    }

    #[test]
    fn pages_become_one_file_with_bookmarks_links_and_text() {
        // PAGE-045 acceptance: export 2 pages; one PDF with two pages and bookmarks.
        // GED-045: a hyperlink is a link in the PDF.
        let mut doc = Document::new();
        let mut ids = Vec::new();
        for name in ["1", "2"] {
            let mut p = Object::new(class::PAGE);
            p.props.insert_raw("page_name", 0, Value::Text(name.into()));
            ids.push(p.id);
            doc.insert(p);
        }
        let (_, line) = seized_core::graphics::new_element(
            ids[0],
            seized_geom::Shape::Line {
                a: pt(20.0, 20.0),
                b: pt(200.0, 150.0),
            },
        );
        let lang = Lang::new("en");
        let (_, text) = seized_core::text::new_text(
            ids[1],
            pt(50.0, 100.0),
            [
                (
                    seized_core::text::CONTENT_KEY,
                    Value::MlText(MlText::single(lang.clone(), "Pump P1")),
                ),
                (
                    seized_core::text::HYPERLINK_KEY,
                    Value::Text("https://example.com/pump".into()),
                ),
            ],
        );
        let (_, picture) = seized_core::image::new_image(
            ids[0],
            seized_geom::Shape::rect(pt(20.0, 200.0), pt(60.0, 220.0)),
            &seized_core::files::FileRef::referenced("logo.png"),
            (40.0, 20.0),
        );
        for c in [line, text, picture] {
            if let seized_core::command::Change::Insert(o) = c {
                doc.insert(o);
            }
        }
        let settings = seized_core::settings::Settings::new(
            seized_core::settings::SettingsRegistry::standard(),
        );
        let display = DisplayFormat::from_settings(&settings, lang.clone());
        let st = PageStructure::default();
        let contents: Vec<PageContent> = ids
            .iter()
            .map(|id| {
                content_of(
                    &doc,
                    *id,
                    &SceneOptions {
                        settings: &settings,
                        languages: &seized_core::translation::Display::single(lang.clone()),
                        project: None,
                        display: &display,
                        show_invisible: false,
                        empty_text: None,
                        edit_background: false,
                    },
                )
                .unwrap()
            })
            .collect();
        assert_eq!(
            contents[1].items[0].link.as_deref(),
            Some("https://example.com/pump")
        );
        let pages: Vec<Page<'_>> = ids
            .iter()
            .zip(&contents)
            .enumerate()
            .map(|(n, (id, content))| Page {
                content,
                frame: frame_view(
                    &doc,
                    &PageRef(doc.get(*id).unwrap()),
                    &st,
                    None,
                    &display,
                    Some((n + 1, 2)),
                    &|c| c.to_string(),
                ),
                fonts: HashMap::new(),
                bookmark: vec![format!("Page {}", n + 1)],
                document: None,
                id: *id,
                // PAGE-043: page 1 jumps to page 2.
                jumps: if n == 0 {
                    vec![crate::output::Jump {
                        area: (pt(20.0, 20.0), pt(40.0, 40.0)),
                        page: ids[1],
                        at: pt(30.0, 30.0),
                        frame: (pt(25.0, 25.0), pt(45.0, 35.0)),
                    }]
                } else {
                    Vec::new()
                },
                sheet: None,
            })
            .collect();
        let options = Options {
            title: "Plant".into(),
            colors: Colors {
                mode: ColorMode::Color,
                invert_white: false,
            },
            size: OutputSize::Original,
            margins: None,
            pdfa: false,
            read_only: false,
            quick_web: false,
            draw: DrawOptions {
                qr_shift_jis: false,
                text_box_mm: None,
            },
            created: 1_793_000_000,
            jump_zoom_mm: None,
            tree: Vec::new(),
        };
        let pdf = export(&pages, &options, &mut Test).unwrap();
        assert!(pdf.starts_with(b"%PDF-"));
        let live = objects(&pdf);
        let in_live = |needle: &[u8]| live.values().map(|o| count(o, needle)).sum::<usize>();
        assert_eq!(
            in_live(b"/Type/Page") - in_live(b"/Type/Pages"),
            2,
            "two pages"
        );
        assert!(count(&pdf, b"/Outlines") > 0, "bookmarks");
        assert!(count(&pdf, b"/URI") > 0, "the hyperlink");
        // Two bookmarks and the jump land somewhere; the hyperlink and the jump are links.
        assert_eq!(count(&pdf, b"/XYZ"), 3, "the jump to page 2");
        // PAGE-047: with a zoom only the jump's destination gets it; the file still reads.
        let zoomed = export(
            &pages,
            &Options {
                jump_zoom_mm: Some(20.0),
                tree: Vec::new(),
                ..options.clone()
            },
            &mut Test,
        )
        .unwrap();
        assert_eq!(
            count(&zoomed, b" 12.500]"),
            1,
            "one jump zoomed to 250 / 20"
        );
        assert_eq!(
            count(&zoomed, b" 0]"),
            count(&pdf, b" 0]") - 1,
            "the bookmarks keep theirs"
        );
        // ADR-0102: extra bookmarks under a path of their own, one to a page outside the
        // file left out.
        let with_tree = export(
            &pages,
            &Options {
                tree: vec![
                    Bookmark {
                        path: vec!["Devices".into(), "-K1".into()],
                        page: pages[1].id,
                        at: pt(20.0, 30.0),
                    },
                    Bookmark {
                        path: vec!["Devices".into(), "-K2".into()],
                        page: seized_core::object::ObjectId::new(),
                        at: pt(0.0, 0.0),
                    },
                ],
                ..options.clone()
            },
            &mut Test,
        )
        .unwrap();
        // Both new nodes open the same point: the library writes that destination once.
        assert_eq!(count(&with_tree, b"/XYZ"), count(&pdf, b"/XYZ") + 1);
        assert_eq!(count(&with_tree, b"/Title(Devices)"), 1);
        assert_eq!(count(&with_tree, b"(-K1)"), 1);
        assert_eq!(count(&with_tree, b"(-K2)"), 0);
        // Every entry of the cross-reference tables still points at its object.
        assert_eq!(objects(&zoomed).len(), live.len());
        assert_eq!(in_live(b"/Subtype/Link"), 2);
        // PAGE-043: the jump's target gets a hidden red frame on page 2, which the jump shows
        // by JavaScript after going there; the link inverts its area while pressed.
        assert_eq!(in_live(b"/Subtype/Square"), 1);
        let frame = live
            .values()
            .find(|o| count(o, b"/Subtype/Square") == 1)
            .unwrap();
        let frame = String::from_utf8_lossy(frame);
        assert!(
            frame.contains("/C[1 0 0]") && frame.contains("/F 2"),
            "{frame}"
        );
        let link = live
            .values()
            .find(|o| count(o, b"/S/GoTo") == 1)
            .map(|o| String::from_utf8_lossy(o).into_owned())
            .unwrap();
        assert!(
            link.contains("/H/I") && link.contains("/S/JavaScript"),
            "{link}"
        );
        assert!(!link.contains("/Dest "), "{link}");
        let name = frame
            .split("/NM(")
            .nth(1)
            .unwrap()
            .split(')')
            .next()
            .unwrap();
        assert!(link.contains(name));
        let frame_number = live
            .iter()
            .find(|(_, o)| count(o, b"/Subtype/Square") == 1)
            .map(|(n, _)| *n)
            .unwrap();
        let link_number = live
            .iter()
            .find(|(_, o)| count(o, b"/S/GoTo") == 1)
            .map(|(n, _)| *n)
            .unwrap();
        // The frame lies on the other page than the link.
        let pages_with = |n: usize| -> Vec<String> {
            live.values()
                .map(|o| String::from_utf8_lossy(o).into_owned())
                .filter(|o| {
                    let annots = o.split("/Annots[").nth(1).unwrap_or("");
                    let annots = annots.split(']').next().unwrap_or("");
                    o.contains("/Type/Page/")
                        && annots.split(" R").any(|r| r.trim() == format!("{n} 0"))
                })
                .collect()
        };
        let (on_target, on_source) = (pages_with(frame_number), pages_with(link_number));
        assert_eq!((on_target.len(), on_source.len()), (1, 1));
        assert_ne!(on_target, on_source);
        assert!(count(&pdf, b"/ToUnicode") > 0, "searchable text");

        // PDF/A-1b: the same pages pass its validation, the picture without its transparency.
        assert_eq!(count(&pdf, b"/SMask"), 1);
        let archived = export(
            &pages,
            &Options {
                pdfa: true,
                read_only: false,
                quick_web: false,
                ..options
            },
            &mut Test,
        );
        let archived = archived.unwrap();
        assert_eq!(count(&archived, b"/JavaScript"), 0, "PDF/A: no red frames");
        assert_eq!(count(&archived, b"/SMask"), 0);
        assert_eq!(count(&archived, b"/Subtype/Image"), 1);
        let red = Opaque::on_white(&[255, 0, 0, 128, 9, 9, 9, 0], 2, 1);
        assert_eq!(red.rgb[..], [255, 127, 127, 255, 255, 255]);
    }

    /// The objects of a PDF as its cross-reference sections give them, the latest update
    /// first: number and body. Asserts every entry points at its object.
    fn objects(pdf: &[u8]) -> std::collections::BTreeMap<usize, Vec<u8>> {
        let mut out = std::collections::BTreeMap::new();
        let tail = pdf.windows(9).rposition(|w| w == b"startxref").unwrap();
        let mut start: Option<usize> = String::from_utf8_lossy(&pdf[tail..])
            .lines()
            .nth(1)
            .and_then(|l| l.trim().parse().ok());
        while let Some(at) = start {
            assert!(pdf[at..].starts_with(b"xref"), "a table at {at}");
            let rest = String::from_utf8_lossy(&pdf[at..]).into_owned();
            let (table, trailer) = rest.split_once("trailer").unwrap();
            let mut lines = table.lines().skip(1);
            while let Some(head) = lines.next() {
                let mut h = head.split_whitespace();
                let (Some(first), Some(n)) = (h.next(), h.next()) else {
                    break;
                };
                let (first, n): (usize, usize) = (first.parse().unwrap(), n.parse().unwrap());
                for k in first..first + n {
                    let line = lines.next().unwrap();
                    if !line.contains(" n") || out.contains_key(&k) {
                        continue;
                    }
                    let off: usize = line[..10].parse().unwrap();
                    let body = &pdf[off..];
                    assert!(
                        body.starts_with(format!("{k} 0 obj").as_bytes()),
                        "object {k}"
                    );
                    let end = body.windows(6).position(|w| w == b"endobj").unwrap();
                    out.insert(k, body[..end].to_vec());
                }
            }
            let trailer = trailer.split("startxref").next().unwrap();
            start = trailer
                .split("/Prev ")
                .nth(1)
                .and_then(|v| v.split(|c: char| !c.is_ascii_digit()).next())
                .and_then(|v| v.parse().ok());
        }
        out
    }

    /// Counts what is drawn.
    #[derive(Default)]
    struct Counting {
        strokes: usize,
    }

    impl Surface for Counting {
        type Font = OutputFont;
        fn stroke(&mut self, _: &[Point], _: f64, _: Rgba) {
            self.strokes += 1;
        }
        fn outline(&mut self, _: &[Point], _: f64, _: Rgba) {}
        fn fill(&mut self, _: &[Point], _: Rgba) {}
        fn dot(&mut self, _: Point, _: f64, _: Rgba) {}
        fn measure(&mut self, _: &str, _: Option<&OutputFont>, em: f64) -> (f64, f64) {
            (em, em)
        }
        fn text(&mut self, _: &TextRun<'_, OutputFont>) {}
        fn image(&mut self, _: [Point; 4], _: &str) -> bool {
            true
        }
        fn tolerance(&self) -> f64 {
            0.1
        }
    }

    #[test]
    fn elements_on_unprinted_layers_stay_out() {
        // PDAT-016: the layer's Print switch decides whether its elements are output.
        let mut doc = Document::new();
        let page = Object::new(class::PAGE);
        let id = page.id;
        doc.insert(page);
        let (_, line) = seized_core::graphics::new_element(
            id,
            seized_geom::Shape::Line {
                a: pt(20.0, 20.0),
                b: pt(200.0, 20.0),
            },
        );
        if let seized_core::command::Change::Insert(o) = line {
            doc.insert(o);
        }
        let settings = seized_core::settings::Settings::new(
            seized_core::settings::SettingsRegistry::standard(),
        );
        let lang = Lang::new("en");
        let display = DisplayFormat::from_settings(&settings, lang.clone());
        let mut content = content_of(
            &doc,
            id,
            &SceneOptions {
                settings: &settings,
                languages: &seized_core::translation::Display::single(lang.clone()),
                project: None,
                display: &display,
                show_invisible: false,
                empty_text: None,
                edit_background: false,
            },
        )
        .unwrap();
        let frame = frame_view(
            &doc,
            &PageRef(doc.get(id).unwrap()),
            &PageStructure::default(),
            None,
            &display,
            None,
            &|c| c.to_string(),
        );
        let options = Options {
            title: String::new(),
            colors: Colors {
                mode: ColorMode::Color,
                invert_white: false,
            },
            size: OutputSize::Original,
            margins: None,
            pdfa: false,
            read_only: false,
            quick_web: false,
            draw: DrawOptions {
                qr_shift_jis: false,
                text_box_mm: None,
            },
            created: 0,
            jump_zoom_mm: None,
            tree: Vec::new(),
        };
        let strokes = |content: &PageContent| {
            let page = Page {
                content,
                frame: frame.clone(),
                fonts: HashMap::new(),
                bookmark: Vec::new(),
                document: None,
                id: seized_core::object::ObjectId::new(),
                jumps: Vec::new(),
                sheet: None,
            };
            let mut s = Counting::default();
            draw_page(
                &mut s,
                &page,
                &HashMap::new(),
                &options.draw,
                &mut Vec::new(),
            );
            s.strokes
        };
        let printed = strokes(&content);
        content.items[0].format.print = false;
        assert_eq!(strokes(&content), printed - 1, "the line is left out");
    }

    #[test]
    fn pages_fit_the_paper_without_turning() {
        // PAGE-052: an A4 page scaled to A3 grows by the paper ratio; an A4 landscape page
        // on A4 portrait shrinks to fit (effectively A5); margins leave a blank border.
        let fit = |width, height| OutputSize::Fit {
            width,
            height,
            keep_aspect: true,
        };
        let p = placement((210.0, 297.0), 1.0, fit(297.0, 420.0), None);
        // 420 / 297 and 297 / 210 both about the square root of 2: the smaller fits.
        assert!((p.scale.0 - 420.0 / 297.0).abs() < 1e-9 && p.scale.0 == p.scale.1);
        let p = placement((297.0, 210.0), 1.0, fit(210.0, 297.0), None);
        assert_eq!(p.paper, (210.0, 297.0));
        assert!((p.scale.0 - 210.0 / 297.0).abs() < 1e-9);
        assert!(p.offset.1 > 0.0, "centred vertically");
        let m = Margins {
            left: 20.0,
            ..Default::default()
        };
        let p = placement((420.0, 297.0), 1.0, OutputSize::Original, Some(m));
        assert_eq!(p.paper, (420.0, 297.0));
        assert!(p.scale.0 < 1.0 && p.offset.0 >= 20.0);
        assert_eq!(p.area.0, (20.0, 0.0));
    }

    #[test]
    fn printing_stretches_or_keeps_an_exact_scale() {
        // PAGE-055: without the aspect ratio the page covers the paper; at 1:1 a vertical
        // factor of 200 / 199 brings a line printing 199 mm to 200 mm.
        let p = placement(
            (420.0, 297.0),
            1.0,
            OutputSize::Fit {
                width: 210.0,
                height: 297.0,
                keep_aspect: false,
            },
            None,
        );
        assert!((p.scale.0 - 0.5).abs() < 1e-9 && (p.scale.1 - 1.0).abs() < 1e-9);
        let exact = |factor, position| OutputSize::Exact {
            width: 297.0,
            height: 210.0,
            factor,
            position,
            frame_size: true,
        };
        let p = placement(
            (420.0, 297.0),
            1.0,
            exact((1.0, 200.0 / 199.0), Position::TopLeft),
            None,
        );
        assert!((199.0 * p.scale.1 - 200.0).abs() < 1e-9);
        assert_eq!(p.offset.0, 0.0, "at the left");
        assert!(
            p.offset.1 < 0.0,
            "the top at the top: the rest is cut off below"
        );
        let p = placement(
            (210.0, 148.0),
            1.0,
            exact((1.0, 1.0), Position::Center),
            None,
        );
        assert!((p.offset.0 - 43.5).abs() < 1e-9 && (p.offset.1 - 31.0).abs() < 1e-9);
        // A 1:2 page (its sheet twice the frame) prints its frame at the frame's size.
        let p = placement(
            (840.0, 594.0),
            2.0,
            exact((1.0, 1.0), Position::Center),
            None,
        );
        assert!((p.scale.0 - 0.5).abs() < 1e-9);
    }
}
