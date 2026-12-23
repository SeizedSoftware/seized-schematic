//! The preview of a harness library part (spec HLIB-033, HPRT-006): the image chosen in its
//! additional info, else its 3D window seen from the front right, else its first 2D window.

use eframe::egui;
use seized_core::graphics;
use seized_core::harness_part_extras as px;
use seized_core::harness_symbol::{self as hs, Derivation};
use seized_core::harness_window2d as w2;
use seized_core::object::{Document, ObjectId};
use seized_geom::Point;
use seized_geom::projection::Basis;
use seized_geom::view3d::v3;

use crate::state::AppState;

/// The drawn preview of the part shown last: projecting a model takes too long for every
/// frame.
#[derive(Debug, Default)]
pub struct Cache {
    /// The part and the document's revision the lines belong to.
    of: Option<(ObjectId, u64)>,
    lines: Vec<Vec<Point>>,
}

/// Part `part`'s drawn preview: its 3D window's visible edges, for a part without one its
/// first 2D window.
pub fn lines(doc: &Document, part: ObjectId) -> Vec<Vec<Point>> {
    let d = Derivation {
        basis: Basis::facing(v3(1.0, -1.0, 0.8), v3(1.0, 1.0, 0.0)),
        ..Derivation::default()
    };
    let shapes: Vec<_> = hs::project(doc, part, &d)
        .into_iter()
        .map(|(s, _)| s)
        .collect();
    let shapes = if shapes.is_empty() {
        w2::windows(doc, part)
            .first()
            .map(|w| {
                graphics::elements(doc, w.id)
                    .into_iter()
                    .filter_map(graphics::shape_of)
                    .cloned()
                    .collect()
            })
            .unwrap_or_default()
    } else {
        shapes
    };
    shapes.iter().flat_map(|s| s.flatten(0.1)).collect()
}

/// Draws `lines` fitted into `rect`.
pub fn draw(ui: &egui::Ui, rect: egui::Rect, lines: &[Vec<Point>]) {
    let painter = ui.painter_at(rect);
    painter.rect_stroke(
        rect,
        0.0,
        ui.visuals().widgets.noninteractive.bg_stroke,
        egui::StrokeKind::Inside,
    );
    let points = || lines.iter().flatten();
    let Some(first) = points().next() else { return };
    let (lo, hi) = points().fold((*first, *first), |(lo, hi), p| {
        (
            Point::new(lo.x.min(p.x), lo.y.min(p.y)),
            Point::new(hi.x.max(p.x), hi.y.max(p.y)),
        )
    });
    let inner = rect.shrink(8.0);
    let scale = (f64::from(inner.width()) / (hi.x - lo.x).max(1e-9))
        .min(f64::from(inner.height()) / (hi.y - lo.y).max(1e-9));
    let mid = Point::new((lo.x + hi.x) / 2.0, (lo.y + hi.y) / 2.0);
    let stroke = egui::Stroke::new(1.0, ui.visuals().text_color());
    for l in lines {
        // The drawing's Y runs up, the screen's down.
        let at = |p: &Point| {
            inner.center()
                + egui::vec2(
                    ((p.x - mid.x) * scale) as f32,
                    ((mid.y - p.y) * scale) as f32,
                )
        };
        painter.line(l.iter().map(at).collect(), stroke);
    }
}

/// The preview of part `part`, `width` wide.
pub fn show(
    state: &mut AppState,
    ui: &mut egui::Ui,
    cache: &mut Cache,
    part: ObjectId,
    width: f32,
) {
    let size = egui::vec2(width, width * 0.7);
    let file = state
        .library_doc()
        .ok()
        .and_then(|d| d.get(part))
        .map(|o| o.text(px::PREVIEW_KEY).to_string())
        .and_then(|r| state.part_image_path(&r));
    if let Some(t) = file.and_then(|f| state.images.texture(ui.ctx(), &f)) {
        ui.add(egui::Image::new((t, size)).maintain_aspect_ratio(true));
        return;
    }
    let Ok(doc) = state.library_doc() else { return };
    let of = Some((part, doc.revision()));
    if cache.of != of {
        cache.of = of;
        cache.lines = lines(doc, part);
    }
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    draw(ui, rect, &cache.lines);
}

#[cfg(test)]
mod tests {
    use super::*;
    use seized_core::harness_library::ItemType;
    use seized_core::harness_part::NewItem;

    #[test]
    fn a_part_shows_its_model_or_its_drawing() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = crate::actions::tests::test_state(tmp.path());
        s.create_harness_library(tmp.path(), "Lib", "").unwrap();
        let data = |n: &str, c: &str| NewItem {
            number: n.into(),
            category: c.into(),
            ..NewItem::default()
        };
        // A splice comes with its sphere, a leading part with its 2D window.
        let sp = s
            .create_harness_item(ItemType::Splice, &data("S", "Splices"))
            .unwrap();
        let con = s
            .create_harness_item(ItemType::Connector, &data("C", "Connectors"))
            .unwrap();
        let doc = s.library_doc().unwrap();
        assert!(!lines(doc, sp).is_empty());
        assert!(lines(doc, con).is_empty());
    }
}
