//! How pipings are drawn on P&I diagrams (PRE-042, PRE-049, PRE-051): gaps where two of them
//! cross, lines interrupted behind a container, and the arrows of the flow direction. The
//! lines themselves stay whole: all of this is graphics.

use seized_geom::{Point, Shape};

use crate::command::Change;
use crate::connection::{self, Segment};
use crate::connection_symbol::{self as cs, Kind};
use crate::object::{Document, Object, ObjectId};
use crate::settings::Settings as ProjectSettings;
use crate::symbol::{Symbol, Variant, VariantName};
use crate::value::Value;

/// Project setting: pipings crossing without a junction leave a gap (EN ISO 10628-1).
pub const GAPS_SETTING: &str = "project.pandi.junction_gaps";
/// Project settings of the direction arrows.
pub const ARROWS_SETTING: &str = "project.pandi.direction_arrows";
pub const ARROW_SYMBOL_SETTING: &str = "project.pandi.direction_arrow_symbol";
pub const ARROW_PLACEMENT_SETTING: &str = "project.pandi.direction_arrow_placement";
pub const ARROW_DISTANCE_SETTING: &str = "project.pandi.direction_arrow_distance";

/// The values of [`ARROW_PLACEMENT_SETTING`].
pub const PLACEMENTS: [&str; 3] = ["Begin", "End", "Begin and end"];

/// How far an arrow stands from the end of its line, mm.
const INSET: f64 = 4.0;
const SAME: f64 = 1e-6;

/// Where direction arrows go (PRE-042).
#[derive(Debug, Clone, PartialEq)]
pub struct Arrows {
    /// The symbol, as `library:number`.
    pub symbol: String,
    pub at_begin: bool,
    pub at_end: bool,
    /// Arrows of one piping closer than this are thinned out, mm.
    pub distance: f64,
}

impl Arrows {
    /// None where the project draws no arrows.
    pub fn from_settings(s: &ProjectSettings) -> Option<Arrows> {
        if !s.bool(ARROWS_SETTING) || !s.bool(crate::piping::LOGIC_SETTING) {
            return None;
        }
        let placement = s.text(ARROW_PLACEMENT_SETTING);
        Some(Arrows {
            symbol: s.text(ARROW_SYMBOL_SETTING),
            at_begin: placement != PLACEMENTS[1],
            at_end: placement != PLACEMENTS[0],
            distance: s.dec(ARROW_DISTANCE_SETTING),
        })
    }

    /// The symbol's variant pointing along `d`.
    pub fn variant(&self, doc: &Document, d: Point) -> Option<Variant> {
        let (library, number) = self.symbol.rsplit_once(':')?;
        let number = number.parse().ok()?;
        let symbol = if library == cs::LIBRARY {
            cs::symbol(doc, number)
        } else {
            crate::component::symbol(doc, library, number)
        }?;
        symbol.variants.get(&pointing(&symbol, d)?).cloned()
    }
}

/// The variant of arrow symbol `symbol` along `d`. Variant A points right, B to D are A turned
/// by a quarter each.
fn pointing(symbol: &Symbol, d: Point) -> Option<VariantName> {
    use VariantName::*;
    let v = if d.x.abs() >= d.y.abs() {
        if d.x >= 0.0 { A } else { C }
    } else if d.y >= 0.0 {
        B
    } else {
        D
    };
    symbol.variants.contains_key(&v).then_some(v)
}

/// The placed symbols of `kind` on `page`, with where they lie.
fn placed(doc: &Document, page: ObjectId, kind: Kind) -> Vec<(&Object, Shape)> {
    doc.children(page)
        .filter(|o| cs::kind_of(doc, o) == Some(kind))
        .filter_map(|o| Some((o, crate::graphics::shape_of(o)?.clone())))
        .collect()
}

/// An arrow of the flow: where, along which direction, and on whose line.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Arrow {
    pub at: Point,
    pub direction: Point,
    pub connection: ObjectId,
}

/// The direction arrows of `page` (PRE-042): at the begin and end of every line of a
/// piping, as `a` says. Where two would be closer than the distance, those at angles and
/// junctions go first; those at the start and end of a connection stay. A line with an arrow
/// placed by hand takes none.
pub fn arrows(doc: &Document, page: ObjectId, a: &Arrows) -> Vec<Arrow> {
    let by_hand: Vec<Point> = placed(doc, page, Kind::DirectionArrow)
        .into_iter()
        .filter_map(|(_, s)| point_of(&s))
        .collect();
    let mut out: Vec<Arrow> = Vec::new();
    for (o, lines) in crate::piping::directed_courses(doc, page) {
        let long = |l: &Segment| l.0.distance(l.1) > SAME;
        let total: f64 = lines.iter().map(|l| l.0.distance(l.1)).sum();
        let (first, last) = (lines.iter().position(long), lines.iter().rposition(long));
        // Each with its way along the course, and whether it is one of the two that stay.
        let mut found: Vec<(f64, bool, Arrow)> = Vec::new();
        let mut way = 0.0;
        for (k, l) in lines.iter().enumerate() {
            let length = l.0.distance(l.1);
            if length <= SAME {
                continue;
            }
            let direction = Point::new((l.1.x - l.0.x) / length, (l.1.y - l.0.y) / length);
            let inset = INSET.min(length / 2.0);
            let mut add = |along: f64, stays: bool| {
                found.push((
                    way + along,
                    stays,
                    Arrow {
                        at: Point::new(l.0.x + direction.x * along, l.0.y + direction.y * along),
                        direction,
                        connection: o.id,
                    },
                ));
            };
            if !by_hand
                .iter()
                .any(|p| cs::nearest_on_segment(l.0, l.1, *p).distance(*p) < SAME)
            {
                if a.at_begin {
                    add(inset, Some(k) == first);
                }
                if a.at_end {
                    add(length - inset, Some(k) == last);
                }
            }
            way += length;
        }
        // The nearest arrow kept before, and the one that stays behind.
        let mut before = f64::NEG_INFINITY;
        for k in 0..found.len() {
            let (at, stays, arrow) = found[k];
            let next = found[k + 1..]
                .iter()
                .find(|f| f.1)
                .map_or(total + a.distance, |f| f.0);
            let room = at - before >= a.distance && next - at >= a.distance;
            if !(stays || room) || out.iter().any(|x| x.at.distance(arrow.at) < SAME) {
                continue;
            }
            before = at;
            out.push(arrow);
        }
    }
    out
}

fn point_of(s: &Shape) -> Option<Point> {
    match s {
        Shape::Point { at } => Some(*at),
        _ => None,
    }
}

/// The changes turning the direction arrows placed by hand along the flow of their lines, as
/// the connections are after `changes` (PRE-047: their variant is adjusted by the update).
pub(crate) fn turned_arrows(doc: &Document, changes: &[Change]) -> Vec<Change> {
    let arrows: Vec<&Object> = doc
        .of_class(cs::CLASS)
        .filter(|o| cs::kind_of(doc, o) == Some(Kind::DirectionArrow))
        .collect();
    if arrows.is_empty() {
        return Vec::new();
    }
    let mut after = doc.clone();
    for c in changes {
        crate::compress::apply_to(&mut after, c);
    }
    let mut out = Vec::new();
    for o in arrows {
        let (Some(page), Some(at)) = (o.parent, cs::ConnectionSymbol(o).insertion_point()) else {
            continue;
        };
        let (Some(d), Some(symbol)) = (
            direction_at(&after, page, at, SAME),
            cs::ConnectionSymbol(o).symbol(doc),
        ) else {
            continue;
        };
        if let Some(v) = pointing(&symbol, d)
            && o.text(crate::component::VARIANT_KEY) != v.label()
        {
            out.push(Change::set(
                o.id,
                crate::component::VARIANT_KEY,
                Value::Text(v.label().into()),
            ));
        }
    }
    out
}

/// The direction the connections of `page` have at `at`, as last updated.
pub fn direction_at(doc: &Document, page: ObjectId, at: Point, tol: f64) -> Option<Point> {
    crate::piping::directed_courses(doc, page)
        .into_iter()
        .flat_map(|(_, lines)| lines)
        .find(|(a, b)| {
            a.distance(*b) > SAME && cs::nearest_on_segment(*a, *b, at).distance(at) <= tol
        })
        .map(|(a, b)| Point::new(b.x - a.x, b.y - a.y))
}

/// Place symbol `number` of the special library, a direction arrow or a gap, on the line of
/// `page` nearest `at` within `capture` mm: a direction arrow along the flow where it is
/// known, a gap where two lines cross, interrupting the line `variant` says.
pub fn place_on_line(
    doc: &Document,
    page: ObjectId,
    number: u32,
    variant: VariantName,
    at: Point,
    capture: f64,
) -> Result<Option<(ObjectId, Vec<Change>)>, String> {
    let symbol = cs::symbol(doc, number).ok_or("no such connection symbol")?;
    let lines = connection::page_lines(doc, page);
    let gap = symbol
        .connection
        .as_ref()
        .is_some_and(|c| c.kind == Kind::Gap);
    let nearest = |points: Vec<Point>| {
        points
            .into_iter()
            .filter(|p| p.distance(at) <= capture)
            .min_by(|p, q| p.distance(at).total_cmp(&q.distance(at)))
    };
    let (on, variant) = if gap {
        let mut crossings = Vec::new();
        for (k, l) in lines.iter().enumerate() {
            crossings.extend(lines[k + 1..].iter().filter_map(|m| crossing(*l, *m)));
        }
        (nearest(crossings), variant)
    } else {
        let on = nearest(
            lines
                .iter()
                .map(|(a, b)| cs::nearest_on_segment(*a, *b, at))
                .collect(),
        );
        let along = on
            .and_then(|p| direction_at(doc, page, p, SAME))
            .and_then(|d| pointing(&symbol, d));
        (on, along.unwrap_or(variant))
    };
    let Some(on) = on else { return Ok(None) };
    let mut changes = cs::ensure_symbol(doc, number)?;
    let p = cs::Placement {
        number,
        variant,
        target_variant: 1,
        specify_targets: true,
        draw_as_point: false,
    };
    let (id, c) = cs::place(doc, page, &p, on)?;
    changes.extend(c);
    Ok(Some((id, changes)))
}

/// Where two lines cross inside both, neither ending there.
fn crossing(l: Segment, m: Segment) -> Option<Point> {
    let (d, e) = (
        Point::new(l.1.x - l.0.x, l.1.y - l.0.y),
        Point::new(m.1.x - m.0.x, m.1.y - m.0.y),
    );
    let det = d.x * e.y - d.y * e.x;
    if det.abs() < 1e-9 {
        return None;
    }
    let r = Point::new(m.0.x - l.0.x, m.0.y - l.0.y);
    let (t, u) = ((r.x * e.y - r.y * e.x) / det, (r.x * d.y - r.y * d.x) / det);
    let inside = |t: f64| t > 1e-9 && t < 1.0 - 1e-9;
    (inside(t) && inside(u)).then(|| Point::new(l.0.x + t * d.x, l.0.y + t * d.y))
}

/// A line's steepness: the vertical one of two is interrupted.
fn is_steeper(l: Segment, m: Segment) -> bool {
    let slope = |(a, b): Segment| (b.y - a.y).abs().atan2((b.x - a.x).abs());
    slope(l) > slope(m)
}

/// What is left to draw of `lines`, each with its line width, on P&I page `page` (PRE-042,
/// PRE-051): with `gaps`, of two crossing lines of one width the steeper one is interrupted,
/// of different widths the thinner one; gap symbols interrupt the line they say, and
/// interruptions everything between their two points.
pub fn visible_parts(
    doc: &Document,
    page: ObjectId,
    lines: &[(Segment, f64)],
    gaps: bool,
) -> Vec<Vec<Segment>> {
    // Per line, the ways along it that are hidden, in mm.
    let mut hidden: Vec<Vec<(f64, f64)>> = vec![Vec::new(); lines.len()];
    let by_hand: Vec<(Point, VariantName)> = placed(doc, page, Kind::Gap)
        .into_iter()
        .filter_map(|(o, s)| Some((point_of(&s)?, crate::component::SymbolRef::of(o)?.variant)))
        .collect();
    // The gap is wide enough to be seen beside the line left whole.
    let mut cut = |k: usize, at: Point, other: f64| {
        let way = lines[k].0.0.distance(at);
        let half = (1.0 + other / 2.0).max(3.0 * other);
        hidden[k].push((way - half, way + half));
    };
    if gaps || !by_hand.is_empty() {
        for (k, (l, w)) in lines.iter().enumerate() {
            for (n, (m, v)) in lines.iter().enumerate().skip(k + 1) {
                let Some(at) = crossing(*l, *m) else { continue };
                let steep = if is_steeper(*l, *m) { (k, *v) } else { (n, *w) };
                let flat = if steep.0 == k { (n, *w) } else { (k, *v) };
                match by_hand.iter().find(|(p, _)| p.distance(at) < 1e-3) {
                    // Variant A interrupts the vertical line, B the horizontal one, C both.
                    Some((_, variant)) => {
                        if *variant != VariantName::B {
                            cut(steep.0, at, steep.1);
                        }
                        if *variant != VariantName::A {
                            cut(flat.0, at, flat.1);
                        }
                    }
                    None if !gaps => {}
                    None if (w - v).abs() < SAME => cut(steep.0, at, steep.1),
                    None if w < v => cut(k, at, *v),
                    None => cut(n, at, *w),
                }
            }
        }
    }
    for (_, shape) in placed(doc, page, Kind::Interruption) {
        let Shape::Line { a, b } = shape else {
            continue;
        };
        for (k, (l, _)) in lines.iter().enumerate() {
            let on = |p: Point| cs::nearest_on_segment(l.0, l.1, p);
            if on(a).distance(a) < 1e-3 && on(b).distance(b) < 1e-3 {
                let (p, q) = (l.0.distance(a), l.0.distance(b));
                hidden[k].push((p.min(q), p.max(q)));
            }
        }
    }
    lines
        .iter()
        .zip(hidden)
        .map(|((l, _), mut gone)| {
            if gone.is_empty() {
                return vec![*l];
            }
            gone.sort_by(|p, q| p.0.total_cmp(&q.0));
            let length = l.0.distance(l.1);
            let at = |way: f64| {
                Point::new(
                    l.0.x + (l.1.x - l.0.x) * way / length,
                    l.0.y + (l.1.y - l.0.y) * way / length,
                )
            };
            let mut out = Vec::new();
            let mut from = 0.0_f64;
            for (p, q) in gone {
                if p - from > SAME {
                    out.push((at(from), at(p)));
                }
                from = from.max(q);
            }
            if length - from > SAME {
                out.push((at(from), l.1));
            }
            out
        })
        .collect()
}

/// Interrupt a piping between two points of one line of `page` (PRE-051): the points of the
/// line nearest `a` and `b`, both within `capture` mm of it.
pub fn interrupt(
    doc: &Document,
    page: ObjectId,
    a: Point,
    b: Point,
    capture: f64,
) -> Result<(ObjectId, Vec<Change>), String> {
    let (p, q) = connection::page_lines(doc, page)
        .into_iter()
        .map(|(s, t)| {
            (
                cs::nearest_on_segment(s, t, a),
                cs::nearest_on_segment(s, t, b),
            )
        })
        .filter(|(p, q)| p.distance(a) <= capture && q.distance(b) <= capture)
        .min_by(|x, y| {
            let off = |(p, q): &(Point, Point)| p.distance(a) + q.distance(b);
            off(x).total_cmp(&off(y))
        })
        .ok_or("Click two points of one line")?;
    cs::place_interruption(doc, page, p, q)
}

#[cfg(test)]
mod tests {
    use super::*;
    use seized_geom::pt;

    /// A page of one piping: K1 above K2 above K3, the definition point on the upper line.
    fn drawn() -> (Document, ObjectId) {
        crate::piping::tests::column_with_point()
    }

    fn settings(distance: f64) -> Arrows {
        Arrows {
            symbol: "Special:21".into(),
            at_begin: true,
            at_end: true,
            distance,
        }
    }

    #[test]
    fn a_long_distance_leaves_the_arrows_at_start_and_end() {
        // PRE-042 acceptance. An angle in the line gives it two lines.
        let (doc, page) = drawn();
        let all = arrows(&doc, page, &settings(1.0));
        assert_eq!(all.len(), 4, "both ends of both lines");
        assert!(all.iter().all(|a| a.direction.y.abs() == 1.0));
        let few = arrows(&doc, page, &settings(500.0));
        assert_eq!(few.len(), 4, "each connection keeps its two");
        let one = Arrows {
            at_begin: false,
            ..settings(1.0)
        };
        assert_eq!(arrows(&doc, page, &one).len(), 2);
        assert!(settings(1.0).variant(&doc, pt(0.0, -1.0)).is_some());
    }

    #[test]
    fn an_arrow_placed_by_hand_follows_the_flow_and_takes_the_place_of_the_automatic_one() {
        let (mut doc, page) = drawn();
        let first = arrows(&doc, page, &settings(1.0))[0];
        let line = connection::page_lines(&doc, page)[0];
        let at = pt(line.0.x, (line.0.y + line.1.y) / 2.0);
        let (id, ch) = place_on_line(&doc, page, cs::DIRECTION_ARROW, VariantName::A, at, 1.0)
            .unwrap()
            .unwrap();
        for c in &ch {
            crate::compress::apply_to(&mut doc, c);
        }
        let v = crate::component::SymbolRef::of(doc.get(id).unwrap()).unwrap();
        let wanted = if first.direction.y > 0.0 {
            VariantName::B
        } else {
            VariantName::D
        };
        assert_eq!(v.variant, wanted, "along the flow");
        assert_eq!(arrows(&doc, page, &settings(1.0)).len(), 2);
        // Turned the wrong way, the update turns it back.
        crate::compress::apply_to(
            &mut doc,
            &Change::set(id, crate::component::VARIANT_KEY, Value::Text("A".into())),
        );
        assert_eq!(turned_arrows(&doc, &[]).len(), 1);
    }

    #[test]
    fn crossing_lines_leave_a_gap() {
        // PRE-042: the vertical one of two lines of one width, else the thinner one.
        let (doc, page) = drawn();
        let across = (pt(0.0, 50.0), pt(100.0, 50.0));
        let down = (pt(50.0, 100.0), pt(50.0, 0.0));
        let cut = |w: f64, v: f64, gaps| -> Vec<usize> {
            visible_parts(&doc, page, &[(across, w), (down, v)], gaps)
                .iter()
                .map(Vec::len)
                .collect()
        };
        assert_eq!(cut(0.25, 0.25, true), [1, 2]);
        assert_eq!(cut(0.25, 0.5, true), [2, 1]);
        assert_eq!(cut(0.25, 0.25, false), [1, 1]);
        let touching = (pt(50.0, 50.0), pt(50.0, 0.0));
        let parts = visible_parts(&doc, page, &[(across, 0.25), (touching, 0.25)], true);
        assert!(parts.iter().all(|p| p.len() == 1), "a line ending there");
    }

    #[test]
    fn an_interrupted_piping_keeps_its_connection() {
        // PRE-051 acceptance.
        let (mut doc, page) = drawn();
        let line = connection::page_lines(&doc, page)[0];
        let x = line.0.x;
        let (top, low) = (line.0.y.max(line.1.y), line.0.y.min(line.1.y));
        let (a, b) = (pt(x, top - 5.0), pt(x, low + 5.0));
        let pages = [page].into_iter().collect();
        let before = connection::derive(&doc, &pages, &Default::default());
        let (_, ch) = interrupt(&doc, page, a, b, 1.0).unwrap();
        for c in &ch {
            crate::compress::apply_to(&mut doc, c);
        }
        assert_eq!(
            connection::derive(&doc, &pages, &Default::default()),
            before
        );
        let parts = visible_parts(&doc, page, &[(line, 0.25)], true);
        assert_eq!(parts[0].len(), 2);
        let length: f64 = parts[0].iter().map(|(a, b)| a.distance(*b)).sum();
        assert!((length - 10.0).abs() < 1e-6, "{length}");
        assert!(interrupt(&doc, page, a, pt(x + 40.0, low), 1.0).is_err());
    }
}
