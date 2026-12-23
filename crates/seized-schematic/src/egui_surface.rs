//! The editor as a drawing surface (ADR-0015): page millimetres to screen points, so the
//! editor draws pages with the same code as PDF and image output.

use std::collections::HashMap;

use eframe::egui::{Color32, Painter, Pos2, Shape as EShape, Stroke, epaint::Mesh};
use seized_geom::Point;
use seized_io::paint::{FontFace, Rgba, Surface, TextRun};

use crate::fonts::TextFont;

/// An egui colour as a paint colour.
pub fn rgba(c: Color32) -> Rgba {
    c.to_srgba_unmultiplied()
}

fn color(c: Rgba) -> Color32 {
    Color32::from_rgba_unmultiplied(c[0], c[1], c[2], c[3])
}

impl FontFace for TextFont {
    fn vertical(&self) -> bool {
        self.vertical
    }

    fn italic_face(&self) -> bool {
        self.italic_face
    }
}

/// A page editor's painter: `zoom` screen points per mm, `to_screen` from page mm.
pub struct EguiSurface<'a> {
    pub painter: &'a Painter,
    pub zoom: f32,
    pub to_screen: &'a dyn Fn(Point) -> Pos2,
    /// The texture of each image file reference; `None` when the file is missing (GED-043).
    pub images: &'a HashMap<String, Option<eframe::egui::TextureId>>,
    /// Texts drawn smaller than this many screen points are blocks (HDOC-066); 0 draws all.
    pub greeking: f32,
}

impl EguiSurface<'_> {
    fn px(&self, mm: f64) -> f32 {
        mm as f32 * self.zoom
    }

    fn font_id(&self, font: Option<&TextFont>, em: f64) -> eframe::egui::FontId {
        eframe::egui::FontId::new(
            self.px(em),
            font.map_or(eframe::egui::FontFamily::Proportional, |f| f.family.clone()),
        )
    }
}

/// The block a greeked text is drawn as (HDOC-066): its line's estimated width (0.6 em per
/// character, as [`Surface::measure`] estimates below a point) by one em, down from its top
/// left corner, turned by `angle` degrees.
pub fn greek_block(text: &str, top_left: Point, angle: f64, em: f64) -> [Point; 4] {
    let w = text.chars().count() as f64 * 0.6 * em;
    let (s, c) = angle.to_radians().sin_cos();
    let at =
        |x: f64, y: f64| seized_geom::pt(top_left.x + x * c - y * s, top_left.y + x * s + y * c);
    [at(0.0, 0.0), at(w, 0.0), at(w, -em), at(0.0, -em)]
}

impl Surface for EguiSurface<'_> {
    type Font = TextFont;

    fn stroke(&mut self, points: &[Point], width: f64, c: Rgba) {
        // The thinnest line is one screen point, at any zoom.
        let stroke = Stroke::new(self.px(width).max(1.0), color(c));
        self.painter.line(
            points.iter().map(|p| (self.to_screen)(*p)).collect(),
            stroke,
        );
    }

    fn outline(&mut self, ring: &[Point], width: f64, c: Rgba) {
        let stroke = Stroke::new(self.px(width).max(1.0), color(c));
        self.painter.add(EShape::closed_line(
            ring.iter().map(|p| (self.to_screen)(*p)).collect(),
            stroke,
        ));
    }

    fn fill(&mut self, polygon: &[Point], c: Rgba) {
        let c = color(c);
        let mut mesh = Mesh::default();
        for p in polygon {
            mesh.colored_vertex((self.to_screen)(*p), c);
        }
        for [a, b, d] in seized_geom::triangulate(polygon) {
            mesh.add_triangle(a as u32, b as u32, d as u32);
        }
        self.painter.add(EShape::mesh(mesh));
    }

    fn dot(&mut self, at: Point, r: f64, c: Rgba) {
        self.painter
            .circle_filled((self.to_screen)(at), self.px(r).max(1.0), color(c));
    }

    fn measure(&mut self, text: &str, font: Option<&TextFont>, em: f64) -> (f64, f64) {
        // Below a screen point a text is not drawn; its size is then estimated.
        if self.px(em) < 1.0 {
            return (text.chars().count() as f64 * 0.6 * em, em);
        }
        let galley =
            self.painter
                .layout_no_wrap(text.to_string(), self.font_id(font, em), Color32::WHITE);
        let size = galley.size();
        (f64::from(size.x / self.zoom), f64::from(size.y / self.zoom))
    }

    fn text(&mut self, run: &TextRun<'_, TextFont>) {
        use eframe::egui::{TextFormat, text::LayoutJob};
        if self.px(run.em) < 1.0 {
            return;
        }
        let c = color(run.color);
        if self.px(run.em) < self.greeking {
            // HDOC-066: a block where the text would be, in its colour, faded.
            let block: Vec<Pos2> = greek_block(run.text, run.top_left, run.angle, run.em)
                .iter()
                .map(|p| (self.to_screen)(*p))
                .collect();
            self.painter.add(EShape::convex_polygon(
                block,
                c.gamma_multiply(0.4),
                Stroke::NONE,
            ));
            return;
        }
        let format = TextFormat {
            font_id: self.font_id(run.font, run.em),
            color: c,
            italics: run.italic,
            underline: if run.underline {
                Stroke::new(1.0, c)
            } else {
                Stroke::NONE
            },
            ..Default::default()
        };
        let mut job = LayoutJob::default();
        job.append(run.text, 0.0, format);
        let galley = self.painter.layout_job(job);
        // Screen y runs down: a turn to the left is a negative screen angle.
        self.painter.add(
            eframe::egui::epaint::TextShape::new((self.to_screen)(run.top_left), galley, c)
                .with_angle(-(run.angle.to_radians()) as f32),
        );
    }

    fn image(&mut self, corners: [Point; 4], file: &str) -> bool {
        use eframe::egui::{epaint::Vertex, pos2};
        let Some(Some(tex)) = self.images.get(file) else {
            return false;
        };
        // Corners lower left, lower right, upper right, upper left; the image's top row at
        // the top.
        let mut mesh = Mesh::with_texture(*tex);
        for (p, uv) in corners.iter().zip([
            pos2(0.0, 1.0),
            pos2(1.0, 1.0),
            pos2(1.0, 0.0),
            pos2(0.0, 0.0),
        ]) {
            mesh.vertices.push(Vertex {
                pos: (self.to_screen)(*p),
                uv,
                color: Color32::WHITE,
            });
        }
        mesh.indices.extend([0, 1, 2, 0, 2, 3]);
        self.painter.add(EShape::mesh(mesh));
        true
    }

    fn tolerance(&self) -> f64 {
        // Chords within a third of a screen point of the true curve.
        f64::from(0.3 / self.zoom)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_greeked_text_is_a_block_of_its_line() {
        // HDOC-066: "ABCD" at 2 mm is 4.8 mm by 2 mm below its top left; turned 90° it
        // stands up.
        let b = greek_block("ABCD", seized_geom::pt(10.0, 20.0), 0.0, 2.0);
        assert_eq!(b[1], seized_geom::pt(14.8, 20.0));
        assert_eq!(b[3], seized_geom::pt(10.0, 18.0));
        let up = greek_block("ABCD", seized_geom::pt(0.0, 0.0), 90.0, 2.0);
        assert!((up[1].x).abs() < 1e-9 && (up[1].y - 4.8).abs() < 1e-9);
    }
}
