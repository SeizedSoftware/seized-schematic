//! Pages as SVG (T9.14, ADR-0147): the web viewer's published form, drawn by the one drawing
//! code every medium shares (ADR-0015). Lines keep their widths and carry the class `l`, so the
//! viewer's "uniform width" can override them; texts stay text (`<text>`), so the browser
//! searches and selects them, and their contents are collected for the search index. Images
//! are left out: the viewer shows the drawing.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::sync::Arc;

use seized_geom::Point;

use crate::output::{DrawOptions, FontKey, Loaded, OutputFont, Page, Resources};
use crate::paint::{Rgba, Surface, TextRun};

/// A page drawn as SVG and the texts on it.
#[derive(Debug, Clone, PartialEq)]
pub struct SvgPage {
    pub svg: String,
    pub texts: Vec<String>,
}

/// Draws pages one after the other, fonts loaded once.
pub struct Writer<'r, R: Resources> {
    res: &'r mut R,
    builtin: Vec<Arc<Loaded>>,
    loaded: HashMap<FontKey, Option<(Arc<Loaded>, bool)>>,
}

impl<'r, R: Resources> Writer<'r, R> {
    pub fn new(res: &'r mut R) -> Result<Self, String> {
        Ok(Writer {
            builtin: crate::output::builtin(res)?,
            res,
            loaded: HashMap::new(),
        })
    }

    /// `page` as SVG, in millimetres with y down as SVG has it.
    pub fn page(&mut self, page: &Page<'_>, o: &DrawOptions) -> SvgPage {
        let (w, h) = page.frame.size_mm;
        self.draw(page, o, (0.0, 0.0, w, h))
    }

    /// What is on `page`, on paper `edge` mm wider all round; the whole page when it is empty.
    pub fn drawing(&mut self, page: &Page<'_>, edge: f64, o: &DrawOptions) -> SvgPage {
        let fonts = crate::output::page_fonts(page, &self.builtin, &mut self.loaded, self.res);
        let covered = crate::output::extents(page, &self.builtin, &fonts, o)
            .into_iter()
            .map(|(_, r)| (r.min.x, r.min.y, r.max.x, r.max.y))
            .reduce(|a, b| (a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3)));
        let Some((left, bottom, right, top)) = covered else {
            return self.page(page, o);
        };
        let area = (
            left - edge,
            page.frame.size_mm.1 - top - edge,
            right - left + 2.0 * edge,
            top - bottom + 2.0 * edge,
        );
        self.draw(page, o, area)
    }

    /// The part of `page` from (x, y), down from the upper left corner, `w` by `h` large.
    fn draw(
        &mut self,
        page: &Page<'_>,
        o: &DrawOptions,
        (x, y, w, h): (f64, f64, f64, f64),
    ) -> SvgPage {
        let fonts = crate::output::page_fonts(page, &self.builtin, &mut self.loaded, self.res);
        let mut s = SvgSurface {
            out: String::new(),
            height: page.frame.size_mm.1,
            builtin: &self.builtin,
            texts: Vec::new(),
        };
        crate::output::draw_page(&mut s, page, &fonts, o, &mut Vec::new());
        let [x, y, w, h] = [x, y, w, h].map(num);
        let svg = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"{x} {y} {w} {h}\" width=\"{w}mm\" height=\"{h}mm\">\
             <rect x=\"{x}\" y=\"{y}\" width=\"{w}\" height=\"{h}\" fill=\"#fff\"/>{}</svg>",
            s.out
        );
        SvgPage {
            svg,
            texts: s.texts,
        }
    }
}

/// A number short and exact enough for drawings in mm.
fn num(v: f64) -> String {
    let s = format!("{v:.3}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.to_string() }
}

fn color(c: Rgba) -> String {
    format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])
}

fn opacity(c: Rgba) -> String {
    if c[3] == 255 {
        String::new()
    } else {
        format!(" opacity=\"{}\"", num(f64::from(c[3]) / 255.0))
    }
}

fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out
}

struct SvgSurface<'s> {
    out: String,
    /// The page's height: page mm have y up, SVG y down.
    height: f64,
    builtin: &'s [Arc<Loaded>],
    texts: Vec<String>,
}

impl SvgSurface<'_> {
    fn points(&self, points: &[Point]) -> String {
        points
            .iter()
            .map(|p| format!("{},{}", num(p.x), num(self.height - p.y)))
            .collect::<Vec<_>>()
            .join(" ")
    }

    fn line(&mut self, tag: &str, points: &[Point], width: f64, c: Rgba) {
        if points.len() < 2 {
            return;
        }
        let _ = write!(
            self.out,
            "<{tag} class=\"l\" points=\"{}\" fill=\"none\" stroke=\"{}\" stroke-width=\"{}\" stroke-linecap=\"round\" stroke-linejoin=\"round\"{}/>",
            self.points(points),
            color(c),
            // The thinnest a medium shows: a tenth of a millimetre on paper.
            num(width.max(0.1)),
            opacity(c)
        );
    }

    fn chain<'f>(&'f self, font: Option<&'f OutputFont>) -> &'f [Arc<Loaded>] {
        match font {
            Some(f) => &f.chain,
            None => self.builtin,
        }
    }
}

impl Surface for SvgSurface<'_> {
    type Font = OutputFont;

    fn stroke(&mut self, points: &[Point], width: f64, c: Rgba) {
        self.line("polyline", points, width, c);
    }

    fn outline(&mut self, ring: &[Point], width: f64, c: Rgba) {
        self.line("polygon", ring, width, c);
    }

    fn fill(&mut self, polygon: &[Point], c: Rgba) {
        if polygon.len() < 3 {
            return;
        }
        let _ = write!(
            self.out,
            "<polygon points=\"{}\" fill=\"{}\"{}/>",
            self.points(polygon),
            color(c),
            opacity(c)
        );
    }

    fn dot(&mut self, at: Point, r: f64, c: Rgba) {
        let _ = write!(
            self.out,
            "<circle cx=\"{}\" cy=\"{}\" r=\"{}\" fill=\"{}\"{}/>",
            num(at.x),
            num(self.height - at.y),
            num(r),
            color(c),
            opacity(c)
        );
    }

    fn measure(&mut self, text: &str, font: Option<&OutputFont>, em: f64) -> (f64, f64) {
        crate::output::measure(self.chain(font), text, em)
    }

    fn text(&mut self, run: &TextRun<'_, OutputFont>) {
        if run.text.trim().is_empty() {
            return;
        }
        let ascent = self
            .chain(run.font)
            .first()
            .map_or(0.8, |f| f.vertical_metrics().0)
            * run.em;
        // The baseline lies `ascent` below the top-left corner, along the text's direction.
        let (sin, cos) = run.angle.to_radians().sin_cos();
        let base = Point::new(run.top_left.x + ascent * sin, run.top_left.y - ascent * cos);
        let (x, y) = (base.x, self.height - base.y);
        let mut style = String::new();
        if run.italic {
            style.push_str(" font-style=\"italic\"");
        }
        if run.underline {
            style.push_str(" text-decoration=\"underline\"");
        }
        let turn = if run.angle.abs() > 1e-9 {
            format!(
                " transform=\"rotate({} {} {})\"",
                num(-run.angle),
                num(x),
                num(y)
            )
        } else {
            String::new()
        };
        let _ = write!(
            self.out,
            "<text x=\"{}\" y=\"{}\" font-size=\"{}\" font-family=\"sans-serif\" fill=\"{}\"{style}{turn}{}>{}</text>",
            num(x),
            num(y),
            num(run.em),
            color(run.color),
            opacity(run.color),
            escape(run.text)
        );
        self.texts.push(run.text.to_string());
    }

    fn image(&mut self, _corners: [Point; 4], _file: &str) -> bool {
        false
    }

    fn tolerance(&self) -> f64 {
        0.05
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_short_and_texts_escaped() {
        assert_eq!(num(1.5), "1.5");
        assert_eq!(num(2.0), "2");
        assert_eq!(num(-0.0001), "0");
        assert_eq!(escape("a<b & \"c\""), "a&lt;b &amp; &quot;c&quot;");
        assert_eq!(color([255, 0, 16, 255]), "#ff0010");
        assert_eq!(opacity([0, 0, 0, 255]), "");
    }
}
