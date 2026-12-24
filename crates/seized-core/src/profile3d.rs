//! Extrusion outlines as the cross-sections of 3D items (MD-054…057, ADR-0250): what a
//! user-defined rail or a wiring comb is drawn from, and the logic its outline definition
//! points give it along its length. The outline's x runs across the item, its y away from
//! the surface it is mounted on, from its origin.

use seized_geom::view3d::v3;
use seized_geom::{Point, pt};

use crate::logic3d as lg;
use crate::object::{Object, ObjectId};
use crate::outline::{self as ol, DefinitionPoint, Kind, Outline, PointKind};
use crate::value::Value;

/// An extrusion outline as a cross-section.
pub struct Profile {
    outline: Outline,
    /// The outline's coordinates of the section's zero point: its left edge, at the height
    /// of the origin.
    zero: Point,
    /// The closed contours, in the section's coordinates.
    contours: Vec<Vec<Point>>,
    width: f64,
    height: f64,
}

impl Profile {
    /// The section `outline` gives; refused when the outline cannot be drawn to length.
    pub fn new(outline: &Outline) -> Result<Profile, String> {
        if outline.kind() != Kind::Extrusion {
            return Err("Only an extrusion outline is drawn to length".into());
        }
        let contours = outline.contours();
        if contours.is_empty() || contours.iter().any(|c| !c.closed) {
            return Err("The outline is not closed: check it in the outline editor".into());
        }
        let raw: Vec<Vec<Point>> = contours
            .iter()
            .map(|c| {
                let mut p = c.polyline();
                // The walk ends where it starts.
                if p.len() > 1 && p[0].distance(p[p.len() - 1]) < ol::CHAIN_TOLERANCE {
                    p.pop();
                }
                p
            })
            .collect();
        let all = || raw.iter().flatten();
        let min_x = all().map(|p| p.x).fold(f64::MAX, f64::min);
        let max_x = all().map(|p| p.x).fold(f64::MIN, f64::max);
        let max_y = all().map(|p| p.y).fold(f64::MIN, f64::max);
        let zero = pt(min_x, outline.origin.y);
        Ok(Profile {
            contours: raw
                .iter()
                .map(|c| c.iter().map(|p| *p - zero).collect())
                .collect(),
            width: max_x - min_x,
            height: max_y - zero.y,
            zero,
            outline: outline.clone(),
        })
    }

    pub fn outline(&self) -> &Outline {
        &self.outline
    }

    pub fn contours(&self) -> &[Vec<Point>] {
        &self.contours
    }

    /// Its width, and its height above the surface it is mounted on.
    pub fn size(&self) -> (f64, f64) {
        (self.width, self.height)
    }

    /// The origin's distance from the left edge.
    pub fn origin_across(&self) -> f64 {
        self.outline.origin.x - self.zero.x
    }

    /// What the definition points make along an item `length` long (MD-055): pairs of
    /// mounting surfaces and comb fronts surfaces facing out of the outline, guide rails
    /// mounting lines; an NC mounting surface carries the field its field size points
    /// describe, projected onto it.
    pub fn logic(&self, item: ObjectId, length: f64) -> Vec<Object> {
        let mut out = Vec::new();
        for p in &self.outline.points {
            match p.kind {
                PointKind::MountingSurface
                | PointKind::MountingSurfaceNc
                | PointKind::WiringCombFront
                    if p.sub == 1 =>
                {
                    out.extend(self.surface(item, p, length));
                }
                PointKind::GuideRail | PointKind::GuideRailAligned => {
                    let at = p.at - self.zero;
                    let out_of = Point::ORIGIN.polar(1.0, p.direction.unwrap_or(90.0));
                    out.push(lg::mounting_line(
                        item,
                        &p.name(),
                        v3(0.0, at.x, at.y),
                        v3(length, at.x, at.y),
                        v3(0.0, out_of.x, out_of.y),
                    ));
                }
                _ => {}
            }
        }
        out
    }

    /// Where the cut-out of a wiring comb lies in the section, its low corner, and its width
    /// and depth (MD-057): below the line between the front points, down to the rear point.
    pub(crate) fn comb_cutout(&self) -> Option<crate::routing_aids3d::CombCutout> {
        let (width, depth) = ol::comb_cutout(&self.outline)?;
        let front = |sub: u8| {
            let mut points = self.outline.points.iter();
            points
                .find(|p| (p.kind, p.counter, p.sub) == (PointKind::WiringCombFront, 1, sub))
                .map(|p| p.at - self.zero)
        };
        let (a, b) = (front(1)?, front(2)?);
        Some(((a.x.min(b.x), a.y.min(b.y) - depth), (width, depth)))
    }

    fn partner(&self, p: &DefinitionPoint) -> Option<&DefinitionPoint> {
        self.outline
            .points
            .iter()
            .find(|q| (q.kind, q.counter, q.sub) == (p.kind, p.counter, 2))
    }

    fn surface(&self, item: ObjectId, p: &DefinitionPoint, length: f64) -> Option<Object> {
        let (a, b) = (p.at, self.partner(p)?.at);
        let width = a.distance(b);
        if width < 1e-9 {
            return None;
        }
        let along = (b - a) * (1.0 / width);
        let from = a - self.zero;
        // Points run clockwise: the outside lies to their left.
        let frame = seized_geom::model3d::Rigid::from_frame(
            v3(0.0, from.x, from.y),
            v3(1.0, 0.0, 0.0),
            v3(0.0, along.x, along.y),
            v3(0.0, -along.y, along.x),
        );
        let corners = [(0.0, 0.0), (length, 0.0), (length, width), (0.0, width)];
        let name = format!("{} {}", p.kind.label(), p.counter);
        let mut o = lg::mounting_surface(item, &name, &frame, &corners);
        if p.kind == PointKind::MountingSurfaceNc {
            let on_line = |q: Point| (q - a).dot(along);
            let field: Vec<f64> = self
                .outline
                .points
                .iter()
                .filter(|q| q.kind == PointKind::FieldSize && q.counter == p.counter)
                .map(|q| on_line(q.at))
                .collect();
            let (low, high) = match field.as_slice() {
                [f1, f2] => (f1.min(*f2), f1.max(*f2)),
                _ => (0.0, width),
            };
            o.props.insert_raw(
                lg::FIELD_KEY,
                0,
                Value::Text(format!("0,{low},{length},{}", high - low)),
            );
        }
        Some(o)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::outline::Element;

    /// A 40 × 20 profile whose origin lies 10 above its bottom edge, in the middle.
    fn outline() -> Outline {
        let mut o = Outline::new(Kind::Extrusion);
        o.elements.push(Element::Rectangle {
            corner: pt(-20.0, 0.0),
            width: 40.0,
            height: 20.0,
        });
        o.origin = pt(0.0, 10.0);
        o
    }

    #[test]
    fn definition_points_become_surfaces_and_lines_along_the_item() {
        // MD-055: clockwise pairs face outwards; the NC field is projected onto its line.
        let mut o = outline();
        for (kind, at) in [
            (PointKind::MountingSurface, pt(-20.0, 20.0)),
            (PointKind::MountingSurface, pt(20.0, 20.0)),
            (PointKind::MountingSurfaceNc, pt(20.0, 20.0)),
            (PointKind::MountingSurfaceNc, pt(20.0, 0.0)),
            (PointKind::FieldSize, pt(20.0, 25.0)),
            (PointKind::FieldSize, pt(20.0, -5.0)),
        ] {
            ol::add_point(&mut o, kind, at, None).unwrap();
        }
        ol::add_point(
            &mut o,
            PointKind::GuideRailAligned,
            pt(-20.0, 5.0),
            Some(180.0),
        )
        .unwrap();
        let p = Profile::new(&o).unwrap();
        assert_eq!(p.size(), (40.0, 10.0));
        assert_eq!(p.origin_across(), 20.0);
        let logic = p.logic(ObjectId::default(), 500.0);
        assert_eq!(logic.len(), 3);
        let z = |o: &Object| crate::placement3d::placement(o).apply_direction(v3(0.0, 0.0, 1.0));
        let close = |a: seized_geom::view3d::Vec3, b| (a - b).length() < 1e-9;
        assert!(close(z(&logic[0]), v3(0.0, 0.0, 1.0)), "up");
        assert!(close(z(&logic[1]), v3(0.0, 1.0, 0.0)), "to the side");
        assert!(
            close(z(&logic[2]), v3(0.0, -1.0, 0.0)),
            "where it is turned"
        );
        assert_eq!(logic[1].text(lg::FIELD_KEY), "0,-5,500,30");
        assert!(Profile::new(&Outline::new(Kind::Extrusion)).is_err());
        assert!(Profile::new(&Outline::new(Kind::Nc)).is_err());
    }
}
