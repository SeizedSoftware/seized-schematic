//! The 1:1 drilling template (T8.24, ADR-0126; spec MFG-015): one machining field drawn on a
//! sheet of its size plus the scheme's edges, each hole as its circle with a centre cross and
//! label, everything milled as its contour, so a print at 100 % lies on the panel.

use seized_core::drilling::DrillType;
use seized_core::machining::{Field, TemplateScheme, Vertex, contour};
use seized_geom::{Point, pt};

use crate::output::Resources;
use crate::pdf::{Mark, sheets};

/// Line width of the template's marks (mm).
const LINE: f64 = 0.18;
/// Label height (mm).
const EM: f64 = 2.5;

/// The sheet size and where field point `(x, y)` lands on it: the field's bottom left sits at
/// the left and bottom edges.
pub fn layout(field: &Field, s: &TemplateScheme) -> ((f64, f64), impl Fn(f64, f64) -> Point) {
    let [top, left, right, bottom] = s.edges.map(|e| e.max(0.0));
    let size = (field.size.0 + left + right, field.size.1 + top + bottom);
    (size, move |x: f64, y: f64| pt(x + left, y + bottom))
}

/// A contour flattened: each bulged segment sampled as its arc.
fn flatten(v: &[Vertex], at: &dyn Fn(f64, f64) -> Point) -> Vec<Point> {
    let mut out = Vec::new();
    for (k, &(x, y, b)) in v.iter().enumerate() {
        let (nx, ny, _) = v[(k + 1) % v.len()];
        out.push(at(x, y));
        if b.abs() < 1e-12 {
            continue;
        }
        // The arc's sweep is 4·atan(bulge); its centre lies off the chord's middle.
        let sweep = 4.0 * b.atan();
        let (dx, dy) = (nx - x, ny - y);
        let chord = dx.hypot(dy);
        if chord < 1e-12 {
            continue;
        }
        let r = chord / (2.0 * (sweep / 2.0).sin());
        let h = r * (sweep / 2.0).cos();
        let (mx, my) = ((x + nx) / 2.0, (y + ny) / 2.0);
        let (cx, cy) = (mx - h * dy / chord, my + h * dx / chord);
        let a0 = (y - cy).atan2(x - cx);
        let steps = ((sweep.abs() / (std::f64::consts::PI / 36.0)).ceil() as usize).max(2);
        for i in 1..steps {
            let t = a0 + sweep * i as f64 / steps as f64;
            out.push(at(cx + r.abs() * t.cos(), cy + r.abs() * t.sin()));
        }
    }
    out
}

/// The template's marks (MFG-015) and the user outlines `outline` could not resolve.
pub fn marks(
    field: &Field,
    s: &TemplateScheme,
    outline: &mut seized_core::machining::OutlineResolver<'_>,
) -> ((f64, f64), Vec<Mark>, Vec<String>) {
    let (size, at) = layout(field, s);
    let (w, h) = field.size;
    let mut out = vec![Mark::Ring(
        vec![at(0.0, 0.0), at(w, 0.0), at(w, h), at(0.0, h)],
        LINE,
    )];
    let mut unresolved = Vec::new();
    for f in &field.features {
        let c = &f.cutout;
        let (x, y) = c.at;
        let resolved = if c.kind == DrillType::Outline {
            outline(&c.outline)
        } else {
            None
        };
        let Some(v) = contour(c, f.mirrored, resolved.as_ref()) else {
            unresolved.push(c.outline.clone());
            continue;
        };
        out.push(Mark::Ring(flatten(&v, &at), LINE));
        // A centre cross to set the drill, 3 mm each way.
        out.push(Mark::Line(vec![at(x - 3.0, y), at(x + 3.0, y)], LINE));
        out.push(Mark::Line(vec![at(x, y - 3.0), at(x, y + 3.0)], LINE));
        // The label above the cut-out's top.
        let top = v.iter().map(|p| p.1).fold(y, f64::max);
        out.push(Mark::Text {
            at: at(x, top + EM),
            em: EM,
            text: s.label(c),
            font: None,
        });
    }
    (size, out, unresolved)
}

/// The template PDF of `field` (MFG-015) and the outlines left out.
pub fn pdf<R: Resources>(
    field: &Field,
    s: &TemplateScheme,
    outline: &mut seized_core::machining::OutlineResolver<'_>,
    res: &mut R,
) -> Result<(Vec<u8>, Vec<String>), String> {
    let (size, marks, unresolved) = marks(field, s, outline);
    Ok((sheets(size, &[marks], res)?, unresolved))
}

#[cfg(test)]
mod tests {
    use super::*;
    use seized_core::drilling::{Cutout, Subtype};
    use seized_core::machining::Feature;

    fn field() -> Field {
        let hole = |x, y, d| Feature {
            cutout: Cutout {
                kind: DrillType::Drill,
                subtype: Subtype::Square,
                at: (x, y),
                angle: 0.0,
                dimensions: [d, 0.0, 0.0],
                outline: String::new(),
                always: false,
            },
            item: None,
            mirrored: false,
        };
        Field {
            item: seized_core::object::ObjectId::new(),
            surface: None,
            label: "MP1".into(),
            size: (200.0, 100.0),
            features: vec![hole(50.0, 30.0, 10.0), hole(150.0, 70.0, 6.0)],
            ..Field::default()
        }
    }

    #[test]
    fn the_template_lays_holes_at_one_to_one() {
        // MFG-015 AC: at 100 % the holes lie on the panel within 0.5 mm: each hole's circle
        // centred on its position plus the edges, its radius exact.
        let s = TemplateScheme::default();
        let f = field();
        let (size, marks, unresolved) = marks(&f, &s, &mut |_| None);
        assert!(unresolved.is_empty());
        assert_eq!(size, (240.0, 140.0));
        let rings: Vec<&Vec<Point>> = marks
            .iter()
            .filter_map(|m| match m {
                Mark::Ring(p, _) => Some(p),
                _ => None,
            })
            .collect();
        assert_eq!(rings.len(), 3, "the field and two holes");
        for (ring, (x, y, d)) in rings[1..]
            .iter()
            .zip([(50.0, 30.0, 10.0), (150.0, 70.0, 6.0)])
        {
            for p in *ring {
                let r = (p.x - (x + 20.0)).hypot(p.y - (y + 20.0));
                assert!((r - d / 2.0).abs() < 0.5, "{p:?}");
            }
        }
        assert!(
            marks
                .iter()
                .any(|m| matches!(m, Mark::Text { text, .. } if text == "D10"))
        );
    }
}
