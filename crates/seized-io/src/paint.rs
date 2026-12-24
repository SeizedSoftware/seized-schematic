//! Drawing a page once for every medium (ADR-0015): elements with their format (GED-054),
//! texts (GED-055), dimensions (GED-061), images (GED-043), QR codes (GED-047) and the plot
//! frame (ADR-0014), against a [`Surface`] in page millimetres, y up.

use seized_core::format::{EndMark, Format};
use seized_geom::{Point, Shape, pt};

use crate::scene::FrameView;

/// A colour with opacity.
pub type Rgba = [u8; 4];

/// A font as a surface resolved it for one text.
pub trait FontFace {
    /// An "@" font: East Asian characters stand upright along the line (GED-009).
    fn vertical(&self) -> bool;
    /// The face is italic itself, so the text is not slanted on top (GED-053).
    fn italic_face(&self) -> bool;
}

/// One line of text: its top-left corner, turned by `angle` degrees about it.
pub struct TextRun<'a, F> {
    pub text: &'a str,
    pub top_left: Point,
    pub angle: f64,
    /// The em size in mm.
    pub em: f64,
    /// `None`: the built-in font.
    pub font: Option<&'a F>,
    pub color: Rgba,
    /// Slanted (an upright face asked for italics).
    pub italic: bool,
    pub underline: bool,
}

/// Where a page is drawn: the editor, a PDF page, an image. Coordinates are page mm, y up.
pub trait Surface {
    type Font: FontFace;
    /// A line through `points`; `width` 0 is the thinnest the medium shows.
    fn stroke(&mut self, points: &[Point], width: f64, color: Rgba);
    /// A closed outline through `ring` (the first point not repeated).
    fn outline(&mut self, ring: &[Point], width: f64, color: Rgba);
    /// A filled polygon.
    fn fill(&mut self, polygon: &[Point], color: Rgba);
    /// A filled circle of radius `r` mm.
    fn dot(&mut self, at: Point, r: f64, color: Rgba);
    /// The width and line height of `text` in mm.
    fn measure(&mut self, text: &str, font: Option<&Self::Font>, em: f64) -> (f64, f64);
    fn text(&mut self, run: &TextRun<'_, Self::Font>);
    /// The image of file reference `file` filling the quadrilateral `corners` (lower left,
    /// lower right, upper right, upper left); false when it cannot be shown.
    fn image(&mut self, corners: [Point; 4], file: &str) -> bool;
    /// How far a flattened curve may stray from the true one, in mm.
    fn tolerance(&self) -> f64;
}

/// The colours an element is drawn in, after selection and highlighting.
pub struct Look {
    pub line: Rgba,
    pub fill: Rgba,
    /// The pattern's lines: the line colour when the fill is a colour too.
    pub pattern: Rgba,
}

/// Draws `shape` in format `f`.
pub fn element<S: Surface>(s: &mut S, shape: &Shape, f: &Format, look: &Look) {
    let rings = shape.flatten(s.tolerance());
    if shape.is_closed()
        && let Some(outline) = rings.first()
    {
        fill(s, outline, f, look);
    }
    let dashes = f.dashes();
    for ring in &rings {
        if ring.len() == 1 {
            s.dot(ring[0], 0.4, look.line);
            continue;
        }
        let ring = match shape {
            Shape::Line { a, b } => projected(*a, *b, f.projection_mm()),
            _ => ring.clone(),
        };
        for piece in seized_geom::dash(&ring, &dashes) {
            s.stroke(&piece, f.thickness, look.line);
        }
    }
    if !shape.is_closed()
        && let Some(line) = rings.first().filter(|l| l.len() >= 2)
    {
        let (start, end) = f.line_end.ends();
        let n = line.len();
        end_mark(s, start, line[0], line[1], f, look.line);
        end_mark(s, end, line[n - 1], line[n - 2], f, look.line);
    }
}

/// A line run on past both ends by `by` mm (projection).
fn projected(a: Point, b: Point, by: f64) -> Vec<Point> {
    let len = a.distance(b);
    if by <= 0.0 || len <= seized_geom::EPS {
        return vec![a, b];
    }
    let d = (b - a) * (by / len);
    vec![a - d, b + d]
}

fn fill<S: Surface>(s: &mut S, outline: &[Point], f: &Format, look: &Look) {
    // The closing point repeats the first: the polygon has it once.
    let mut poly = outline.to_vec();
    if poly.len() > 1 && poly[0].approx_eq(*poly.last().expect("not empty")) {
        poly.pop();
    }
    if f.fill.solid() {
        s.fill(&poly, look.fill);
    }
    if f.fill.pattern() {
        for (angle, spacing) in f.fill_pattern.lines {
            let gap = spacing * f.fill_scale / 100.0;
            for (a, b) in seized_geom::hatch(&poly, angle + f.fill_angle, gap) {
                s.stroke(&[a, b], 0.0, look.pattern);
            }
        }
    }
}

/// An arrow or dot at `tip`, the line coming from `from`.
fn end_mark<S: Surface>(
    s: &mut S,
    mark: EndMark,
    tip: Point,
    from: Point,
    f: &Format,
    color: Rgba,
) {
    match mark {
        EndMark::Plain => {}
        EndMark::Arrow => {
            let len = 2.5 + 4.0 * f.thickness;
            let d = tip - from;
            let l = d.length();
            if l <= seized_geom::EPS {
                return;
            }
            let u = d * (1.0 / l);
            let n = pt(-u.y, u.x) * (len * 0.35);
            let base = tip - u * len;
            s.fill(&[tip, base + n, base - n], color);
        }
        EndMark::Dot => s.dot(tip, 0.6 + f.thickness, color),
    }
}

/// Font sizes are em sizes; capitals are about this share of them.
pub const CAP_HEIGHT: f64 = 0.7;

/// Draws text `t` in `color` (GED-055): each line a pitch below the one before, placed by
/// its anchor with its measured width, turned about the insertion point; the text box
/// around the block.
pub fn text<S: Surface>(
    s: &mut S,
    t: &seized_core::text::TextLook,
    font: Option<&S::Font>,
    text_box_mm: Option<(f64, f64)>,
    color: Rgba,
) {
    use seized_core::layers::TextBox;
    // The text box: around the block, or of the project's size about its centre (GED-048,
    // GED-055), a zero side taken from the block.
    let corners = {
        let c = t.corners();
        match text_box_mm {
            None => c,
            Some((w, h)) => {
                let centre = c[0].mid(c[2]);
                let (along, across) = (c[1] - c[0], c[3] - c[0]);
                let half = |v: Point, size: f64| {
                    let len = v.length();
                    if size > 0.0 && len > 1e-9 {
                        v * (size / len / 2.0)
                    } else {
                        v * 0.5
                    }
                };
                let (u, v) = (half(along, w), half(across, h));
                [
                    centre - u - v,
                    centre + u - v,
                    centre + u + v,
                    centre - u + v,
                ]
            }
        }
    };
    match t.text_box {
        TextBox::None => {}
        TextBox::Rectangle => s.outline(&corners, 0.0, color),
        TextBox::Ellipse | TextBox::Oval => {
            // An ellipse through the block's mid-sides; an oval is the block with half
            // circles at its ends.
            let centre = corners[0].mid(corners[2]);
            let u = (corners[1] - corners[0]) * 0.5;
            let v = (corners[3] - corners[0]) * 0.5;
            let ring: Vec<Point> = (0..64)
                .map(|k| {
                    let a = f64::from(k) / 64.0 * std::f64::consts::TAU;
                    let (sn, c) = a.sin_cos();
                    if t.text_box == TextBox::Ellipse {
                        centre
                            + u * (c * std::f64::consts::SQRT_2)
                            + v * (sn * std::f64::consts::SQRT_2)
                    } else {
                        // Oval: straight sides, half circles of the block's half height.
                        let r = v.length();
                        let half = (u.length() - r).max(0.0) / u.length().max(1e-9);
                        let side = if c >= 0.0 { 1.0 } else { -1.0 };
                        centre + u * (side * half) + u * (c * r / u.length().max(1e-9)) + v * sn
                    }
                })
                .collect();
            s.outline(&ring, 0.0, color);
        }
    }
    let em = t.size / CAP_HEIGHT;
    // Slanted unless the font has an italic face.
    let italic = t.italic && !font.is_some_and(FontFace::italic_face);
    let underline = t.underline;
    fn run<'a, F>(
        text: &'a str,
        top_left: Point,
        angle: f64,
        (em, font, color, italic, underline): (f64, Option<&'a F>, Rgba, bool, bool),
    ) -> TextRun<'a, F> {
        TextRun {
            text,
            top_left,
            angle,
            em,
            font,
            color,
            italic,
            underline,
        }
    }
    let style = (em, font, color, italic, underline);
    if !font.is_some_and(FontFace::vertical) {
        let widths: Vec<f64> = t.lines.iter().map(|l| s.measure(l, font, em).0).collect();
        for (line, top) in t.lines.iter().zip(t.line_tops(&widths)) {
            s.text(&run(line, top, t.angle, style));
        }
        return;
    }
    // An "@" font (GED-009): character by character along the line, East Asian characters
    // turned a quarter to the left of it, so upright when the text runs downwards (-90).
    // An upright character advances by its height, any other by its width.
    let (sn, c) = t.angle.to_radians().sin_cos();
    let along = Point::new(c, sn);
    let up = Point::new(-sn, c);
    let runs: Vec<Vec<(String, bool, f64, f64)>> = t
        .lines
        .iter()
        .map(|line| {
            line.chars()
                .map(|ch| {
                    let g = ch.to_string();
                    let (w, h) = s.measure(&g, font, em);
                    (g, seized_core::text::is_wide(ch), w, h)
                })
                .collect()
        })
        .collect();
    let widths: Vec<f64> = runs
        .iter()
        .map(|r| {
            r.iter()
                .map(|(_, upright, w, h)| if *upright { *h } else { *w })
                .sum()
        })
        .collect();
    for (r, top) in runs.into_iter().zip(t.line_tops(&widths)) {
        let mut at = top;
        for (g, upright, w, h) in r {
            if upright {
                // Turned a quarter left: its width lies across the line, below the top.
                s.text(&run(&g, at - up * w, t.angle + 90.0, style));
                at = at + along * h;
            } else {
                s.text(&run(&g, at, t.angle, style));
                at = at + along * w;
            }
        }
    }
}

/// `text` centred on `c`, turned by `angle` degrees, in the built-in font.
fn centred<S: Surface>(s: &mut S, text: &str, c: Point, angle: f64, em: f64, color: Rgba) {
    let (w, h) = s.measure(text, None, em);
    let (sn, cs) = angle.to_radians().sin_cos();
    // The top-left corner is half the width back and half the height up, turned.
    let (dx, dy) = (-w / 2.0, h / 2.0);
    let top_left = c + pt(dx * cs - dy * sn, dx * sn + dy * cs);
    s.text(&TextRun {
        text,
        top_left,
        angle,
        em,
        font: None,
        color,
        italic: false,
        underline: false,
    });
}

/// Draws dimension `d` (GED-061): its lines and help lines in `line` (the layer's colour),
/// the terminations, and each value in `value` (the dimension's own colour).
pub fn dimension<S: Surface>(
    s: &mut S,
    d: &seized_core::dimension::DimLook,
    line: Rgba,
    value: Rgba,
) {
    use seized_core::dimension::Termination;
    use seized_geom::DimLine;
    for (k, part) in d.parts.iter().enumerate() {
        if !d.suppress_line {
            match part.line {
                DimLine::Straight(a, b) => {
                    // A value in the line leaves a gap about its centre.
                    match d.labels.get(k).filter(|_| d.interrupted) {
                        Some((text, c, _)) => {
                            let half = (text.chars().count() as f64 * 0.6 * d.text_size) / 2.0
                                + d.text_size * 0.3;
                            let len = a.distance(b).max(1e-9);
                            let u = (b - a) * (1.0 / len);
                            let along = (*c - a).dot(u);
                            if along - half > 0.0 {
                                s.stroke(&[a, a + u * (along - half)], 0.0, line);
                            }
                            if along + half < len {
                                s.stroke(&[a + u * (along + half), b], 0.0, line);
                            }
                        }
                        None => s.stroke(&[a, b], 0.0, line),
                    }
                }
                DimLine::Arc(arc) => {
                    let tol = s.tolerance();
                    let pts = Shape::Arc(arc).flatten(tol).remove(0);
                    s.stroke(&pts, 0.0, line);
                }
            }
        }
        for (n, (a, b)) in part.help.iter().enumerate() {
            let suppressed = if n == 0 {
                d.suppress_help.0
            } else {
                d.suppress_help.1
            };
            if !suppressed {
                s.stroke(&[*a, *b], 0.0, line);
            }
        }
        // Terminations point along their direction, the tip on the end.
        let size = d.end_size;
        for (at, dir) in &part.ends {
            let u = Point::ORIGIN.polar(1.0, *dir);
            let n = pt(-u.y, u.x);
            let back = *at - u * size;
            match d.termination {
                Termination::Arrow => {
                    s.fill(
                        &[*at, back + n * (size / 6.0), back - n * (size / 6.0)],
                        line,
                    );
                }
                Termination::OpenArrow => {
                    s.stroke(&[*at, back + n * (size / 4.0)], 0.0, line);
                    s.stroke(&[*at, back - n * (size / 4.0)], 0.0, line);
                }
                Termination::Slash => {
                    let h = Point::ORIGIN.polar(size / 2.0, dir + 45.0);
                    s.stroke(&[*at - h, *at + h], 0.0, line);
                }
                Termination::Dot => s.dot(*at, size / 5.0, line),
                Termination::None => {}
            }
        }
    }
    let em = d.text_size / CAP_HEIGHT;
    for (text, c, angle) in &d.labels {
        centred(s, text, *c, *angle, em, value);
    }
}

/// Draws an image filling its frame `shape` (a rectangle, turned by its angle); when it
/// cannot be shown (a missing file, GED-043) the frame and the file's path in `ink`.
pub fn image<S: Surface>(s: &mut S, shape: &Shape, file: &str, ink: Rgba) {
    let v = shape.vertices();
    let [a, b, c, d] = v[..] else {
        return;
    };
    if s.image([a, b, c, d], file) {
        return;
    }
    s.outline(&[a, b, c, d], 0.0, ink);
    centred(s, file, a.mid(c), 0.0, 2.5 / CAP_HEIGHT, ink);
}

/// Draws a QR code encoding `content` in its square `shape`: dark modules in `dark` on
/// `light`, with the quiet zone inside the square.
pub fn qr<S: Surface>(
    s: &mut S,
    shape: &Shape,
    content: &str,
    shift_jis: bool,
    dark: Rgba,
    light: Rgba,
) {
    let b = shape.bounds();
    let rect =
        |x0: f64, y0: f64, x1: f64, y1: f64| [pt(x0, y0), pt(x1, y0), pt(x1, y1), pt(x0, y1)];
    s.fill(&rect(b.min.x, b.min.y, b.max.x, b.max.y), light);
    let Some((n, modules)) = crate::qr::modules(content, shift_jis) else {
        return;
    };
    // Four modules of quiet zone around the code (the QR standard's minimum).
    let side = n + 8;
    let step = b.width().min(b.height()) / side as f64;
    let top = b.max.y;
    for (k, on) in modules.iter().enumerate() {
        if !on {
            continue;
        }
        let (x, y) = ((k % n + 4) as f64, (k / n + 4) as f64);
        s.fill(
            &rect(
                b.min.x + x * step,
                top - (y + 1.0) * step,
                b.min.x + (x + 1.0) * step,
                top - y * step,
            ),
            dark,
        );
    }
}

/// Draws the plot frame (ADR-0014): sheet edge, drawing border, column designations along
/// the top, row designations down the left, and the title block, grown with the page scale.
pub fn frame<S: Surface>(s: &mut S, f: &FrameView, ink: Rgba) {
    if f.hidden {
        return;
    }
    let k = f.scale;
    let (w, h) = f.size_mm;
    let m = seized_core::coords::FRAME_MARGIN_MM * k;
    let rect =
        |x0: f64, y0: f64, x1: f64, y1: f64| [pt(x0, y0), pt(x1, y0), pt(x1, y1), pt(x0, y1)];
    s.outline(&rect(0.0, 0.0, w, h), 0.0, ink);
    s.outline(&rect(m, m, w - m, h - m), 0.25 * k, ink);
    // MD-046: the frame's images, such as a logo; a missing file shows its frame and path.
    for img in &f.frame.images {
        let shape = Shape::rect(
            pt(img.min.x * k, img.min.y * k),
            pt(img.max.x * k, img.max.y * k),
        );
        image(s, &shape, &img.file, ink);
    }
    let em = |mm: f64| mm * k / CAP_HEIGHT;
    let cols = f.columns.len().max(1);
    let col_w = (w - 2.0 * m) / cols as f64;
    for c in 1..cols {
        let x0 = m + c as f64 * col_w;
        s.stroke(&[pt(x0, h - m), pt(x0, h - m / 2.0)], 0.0, ink);
    }
    let rows = f.rows.len().max(1);
    let row_h = (h - 2.0 * m) / rows as f64;
    for r in 1..rows {
        let y0 = h - m - r as f64 * row_h;
        s.stroke(&[pt(m / 2.0, y0), pt(m, y0)], 0.0, ink);
    }
    // MD-037: each designation where its column or row text stands.
    let t = &f.path_texts;
    for (label, at) in f
        .columns
        .iter()
        .zip(&t.columns)
        .chain(f.rows.iter().zip(&t.rows))
    {
        centred(s, label, *at * k, 0.0, em(t.height), ink);
    }
    for (a, b) in &f.frame.lines {
        s.stroke(&[*a * k, *b * k], 0.0, ink);
    }
    for (at, height, text) in &f.fields {
        // A field's corner is the lower left of its text: the top is a line height up.
        let e = em(*height);
        let (_, lh) = s.measure(text, None, e);
        s.text(&TextRun {
            text,
            top_left: *at * k + pt(0.0, lh),
            angle: 0.0,
            em: e,
            font: None,
            color: ink,
            italic: false,
            underline: false,
        });
    }
}
