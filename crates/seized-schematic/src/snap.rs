//! Object snap (T2.10; spec GED-011): while a command runs, the cursor is drawn to the
//! points of nearby elements, shown with a marker of their kind.

use seized_geom::Point;

use seized_io::scene::PageContent;

/// What a snap target is; the marker shows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SnapKind {
    /// Start, end, corner and the like.
    ElementPoint,
    /// The middle of a line, polyline segment or arc.
    Midpoint,
    /// The centre of a circle, arc, ellipse or rectangle.
    Center,
    /// Where two elements cross.
    Intersection,
    /// The foot of the perpendicular from the command's last point.
    Perpendicular,
    /// Where a line from the command's last point touches a circle or arc.
    Tangent,
    /// Quick snap while placing: a connection point on a possible connection line
    /// (GED-019).
    QuickSnap,
    /// Quick snap: a component's insertion point (GED-019).
    InsertionPoint,
}

/// A snap target.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SnapHit {
    pub at: Point,
    pub kind: SnapKind,
}

/// The snap target nearest `cursor` within `tol` mm. `from` is the running command's last
/// point, which perpendicular and tangent points are constructed from. On equal distance
/// the kind found first wins: centre, element point, midpoint, intersection, perpendicular,
/// tangent.
pub fn find(
    content: &PageContent,
    cursor: Point,
    tol: f64,
    from: Option<Point>,
) -> Option<SnapHit> {
    let near: Vec<&seized_geom::Shape> = content
        .items
        .iter()
        .map(|it| &it.shape)
        .filter(|s| s.bounds().expand(tol).contains(cursor))
        .collect();
    let mut hits = Vec::new();
    let mut add = |points: Vec<Point>, kind| {
        hits.extend(points.into_iter().map(|at| SnapHit { at, kind }));
    };
    for s in &near {
        // A circle's or arc's centre is one of its element points too; as a centre it
        // gets the centre marker.
        add(s.center().into_iter().collect(), SnapKind::Center);
        add(s.element_points(), SnapKind::ElementPoint);
        add(s.midpoints(), SnapKind::Midpoint);
    }
    for (n, a) in near.iter().enumerate() {
        for b in &near[n + 1..] {
            add(a.intersections(b), SnapKind::Intersection);
        }
    }
    if let Some(f) = from {
        for s in &near {
            add(s.perpendicular_feet(f), SnapKind::Perpendicular);
            add(s.tangent_points(f), SnapKind::Tangent);
        }
    }
    hits.into_iter()
        .filter(|h| h.at.distance(cursor) <= tol)
        .min_by(|a, b| a.at.distance(cursor).total_cmp(&b.at.distance(cursor)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use seized_core::object::ObjectId;
    use seized_geom::{Shape, pt};
    use seized_io::scene::Item;

    fn content(shapes: Vec<Shape>) -> PageContent {
        PageContent {
            background: Vec::new(),
            connections: Vec::new(),
            items: shapes
                .into_iter()
                .map(|shape| Item {
                    id: ObjectId::new(),
                    shape,
                    format: Default::default(),
                    text: None,
                    dim: None,
                    image: None,
                    qr: None,
                    link: None,
                    layer: 0,
                    placed: None,
                    handle: false,
                    apart: false,
                    jump: None,
                })
                .collect(),
        }
    }

    #[test]
    fn a_line_drawn_near_a_circle_is_offered_a_tangent_point() {
        // GED-011 acceptance.
        let c = content(vec![Shape::Circle {
            center: pt(100.0, 100.0),
            radius: 20.0,
        }]);
        let from = pt(160.0, 100.0);
        let tangent = Shape::Circle {
            center: pt(100.0, 100.0),
            radius: 20.0,
        }
        .tangent_points(from)[0];
        let hit = find(&c, tangent + pt(0.4, -0.3), 2.0, Some(from)).unwrap();
        assert_eq!(hit.kind, SnapKind::Tangent);
        assert!(hit.at.approx_eq(tangent));
        assert!(
            find(&c, tangent + pt(0.4, -0.3), 2.0, None).is_none(),
            "no tangent without a first point"
        );
    }

    #[test]
    fn element_points_midpoints_centres_and_intersections() {
        let c = content(vec![
            Shape::Line {
                a: pt(0.0, 0.0),
                b: pt(40.0, 0.0),
            },
            Shape::Line {
                a: pt(30.0, -10.0),
                b: pt(30.0, 20.0),
            },
            Shape::rect(pt(100.0, 100.0), pt(120.0, 140.0)),
        ]);
        let kind = |p| find(&c, p, 2.0, None).map(|h| (h.kind, h.at));
        assert_eq!(
            kind(pt(39.0, 1.0)),
            Some((SnapKind::ElementPoint, pt(40.0, 0.0)))
        );
        assert_eq!(
            kind(pt(20.5, 0.5)),
            Some((SnapKind::Midpoint, pt(20.0, 0.0)))
        );
        assert_eq!(
            kind(pt(29.0, 1.0)),
            Some((SnapKind::Intersection, pt(30.0, 0.0)))
        );
        assert_eq!(
            kind(pt(110.5, 121.0)),
            Some((SnapKind::Center, pt(110.0, 120.0)))
        );
        assert_eq!(kind(pt(70.0, 70.0)), None, "nothing near");
    }
}
