//! Where a function goes that is connected to a placed one (PRE-060): so that its connection
//! points face the points they are connected to and autoconnect draws the wires.

use std::collections::{BTreeMap, BTreeSet};

use seized_geom::{Point, Rect, pt};

use crate::component;
use crate::connection::{self, End, PagePoint};
use crate::function::Function;
use crate::object::{Document, ObjectId};
use crate::symbol::{Direction, PlacedPoint, Symbol, Variant, VariantName};

/// The distances (mm) between two facing connection points, the best first.
const DISTANCES: std::ops::RangeInclusive<u32> = 5..=30;
/// The step of the distances and of the search for a free place.
const STEP: f64 = 4.0;

/// Where a neighbour goes, and which wires that draws.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Place {
    pub at: Point,
    pub variant: VariantName,
    /// How many of the function's connections autoconnect draws there.
    pub wires: usize,
}

/// The two ends of a connection, whatever its direction.
type Pair = BTreeSet<End>;

/// The page as it is: what a new component must not touch.
struct Surroundings {
    points: Vec<PagePoint>,
    lines: BTreeSet<Pair>,
    bodies: Vec<Rect>,
}

fn pairs(points: &[PagePoint]) -> BTreeSet<Pair> {
    connection::autoconnect_lines(points, &[])
        .into_iter()
        .map(|l| [points[l.a].end(), points[l.b].end()].into())
        .collect()
}

fn moved(points: &[PlacedPoint], at: Point) -> Vec<PlacedPoint> {
    points
        .iter()
        .map(|p| PlacedPoint {
            at: pt(p.at.x + at.x, p.at.y + at.y),
            ..*p
        })
        .collect()
}

/// The area a variant covers with its connection points, relative to its insertion point.
fn body(v: &Variant) -> Option<Rect> {
    let drawn = crate::macro_graphic::bounds(v);
    let points = v.points.iter().map(|p| Rect::from_corners(p.at, p.at));
    drawn.into_iter().chain(points).reduce(Rect::union)
}

fn overlap(a: &Rect, b: &Rect) -> bool {
    a.min.x < b.max.x && b.min.x < a.max.x && a.min.y < b.max.y && b.min.y < a.max.y
}

impl Surroundings {
    fn of(doc: &Document, page: ObjectId) -> Surroundings {
        let points = connection::page_points(doc, page);
        let bodies = doc
            .children(page)
            .filter_map(|o| body(&component::placed_variant(doc, o)?.1))
            .collect();
        Surroundings {
            lines: pairs(&points),
            points,
            bodies,
        }
    }

    /// The wanted wires drawn with variant `v` of function `f` at `at`; none when it lies on
    /// another component, cuts a line or makes one that is not wanted.
    fn wires(
        &self,
        f: Function<'_>,
        v: &Variant,
        at: Point,
        wanted: &BTreeSet<Pair>,
    ) -> Option<usize> {
        if let Some(b) = body(v) {
            let b = Rect::from_corners(
                pt(b.min.x + at.x, b.min.y + at.y),
                pt(b.max.x + at.x, b.max.y + at.y),
            );
            if self.bodies.iter().any(|o| overlap(o, &b)) {
                return None;
            }
        }
        let mut points = self.points.clone();
        points.extend(connection::points_of_component(f.0, &moved(&v.points, at)));
        let lines = pairs(&points);
        if !self.lines.is_subset(&lines) {
            return None;
        }
        let mut new = lines.difference(&self.lines);
        let count = lines.len() - self.lines.len();
        new.all(|l| wanted.contains(l)).then_some(count)
    }
}

/// The place of unplaced function `id`, drawn by `symbol`, beside placed function `source` on
/// `page`: as near as possible with the most of its connections drawn as wires; without any
/// wire that can be drawn, the next free place to the right.
pub fn place(
    doc: &Document,
    page: ObjectId,
    source: ObjectId,
    id: ObjectId,
    symbol: &Symbol,
) -> Option<Place> {
    let f = Function(doc.get(id)?);
    let around = Surroundings::of(doc, page);
    let ends: Vec<(End, End)> = connection::connections(doc)
        .filter_map(|k| {
            let (a, b) = (k.source()?, k.target()?);
            if a.function == id {
                Some((a, b))
            } else {
                (b.function == id).then_some((b, a))
            }
        })
        .collect();
    let wanted: BTreeSet<Pair> = ends.iter().map(|(a, b)| [*a, *b].into()).collect();
    let mut best: Option<Place> = None;
    for (own, other) in ends.iter().filter(|(_, o)| o.function == source) {
        let Some(from) = around.points.iter().find(|p| p.target && p.end() == *other) else {
            continue;
        };
        for (variant, v) in &symbol.variants {
            let facing = connection::points_of_component(f.0, &v.points)
                .into_iter()
                .find(|p| p.end() == *own && p.direction == opposite(from.direction));
            let Some(p) = facing else { continue };
            let d = from.direction.vector();
            let found = DISTANCES.into_iter().find_map(|n| {
                let far = f64::from(n) * STEP;
                let at = pt(
                    from.at.x + d.x * far - p.at.x,
                    from.at.y + d.y * far - p.at.y,
                );
                let wires = around.wires(f, v, at, &wanted).filter(|w| *w > 0)?;
                Some(Place {
                    at,
                    variant: *variant,
                    wires,
                })
            });
            if let Some(found) = found
                && best.is_none_or(|b| found.wires > b.wires)
            {
                best = Some(found);
            }
        }
    }
    best.or_else(|| {
        let start = component::insertion_point(doc.get(source)?)?;
        let (variant, v) = symbol.variants.first_key_value()?;
        (5..500).find_map(|n| {
            let at = pt(start.x + f64::from(n) * STEP, start.y);
            let wires = around.wires(f, v, at, &wanted)?;
            Some(Place {
                at,
                variant: *variant,
                wires,
            })
        })
    })
}

/// The unplaced connections of function `id` whose wires are drawn on `page`, each with the
/// middle of its wire: where its definition point goes (PRE-060, CON-035).
pub fn drawn(doc: &Document, page: ObjectId, id: ObjectId) -> Vec<(ObjectId, Point)> {
    let points = connection::page_points(doc, page);
    let middles: BTreeMap<Pair, Point> = connection::autoconnect_lines(&points, &[])
        .into_iter()
        .map(|l| {
            let (a, b) = (&points[l.a], &points[l.b]);
            let middle = pt((a.at.x + b.at.x) / 2.0, (a.at.y + b.at.y) / 2.0);
            ([a.end(), b.end()].into(), middle)
        })
        .collect();
    connection::connections(doc)
        .filter(|k| crate::unplaced::is_unplaced(k.0))
        .filter_map(|k| {
            let ends = [k.source()?, k.target()?];
            let own = ends.iter().any(|e| e.function == id);
            let middle = own.then(|| middles.get(&Pair::from(ends)))??;
            Some((k.0.id, *middle))
        })
        .collect()
}

fn opposite(d: Direction) -> Direction {
    d.turned().turned()
}
