//! Automatic dimensioning of model views (P3D-056): the schemes, and the dimensions they
//! give what a view shows.

use std::collections::{BTreeMap, BTreeSet};

use seized_geom::view3d::{Vec3, v3};
use seized_geom::{Chain, Dim, DimKind, Point, Rect, Shape, pt};
use serde::{Deserialize, Serialize};

use crate::devices3d::Entry;
use crate::logic3d::{self as lg, Kind};
use crate::numbering::{Schemes, read_schemes};
use crate::object::{Document, Object, ObjectId};
use crate::placement3d as p3;
use crate::settings::Settings;
use crate::value::Value;
use crate::view_schemes::{DEFAULT, Items, predefine};

pub const SETTING: &str = "project.model_view.dimensioning_schemes";

/// Told when an item to be dimensioned lies on a surface the view does not face.
pub const MISSED: &str = "Automatic dimensioning was not generated: coordinates for a basic item were not found in the model view";

/// What the first measuring point is a corner of.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Start {
    /// The first item dimensioned.
    #[default]
    Item,
    /// The enclosing rectangle of the mounting surface.
    Surface,
    /// The size the mounting surface is machined to.
    Field,
}

impl Start {
    pub const ALL: [Start; 3] = [Start::Item, Start::Surface, Start::Field];

    pub fn label(self) -> &'static str {
        match self {
            Start::Item => "First item",
            Start::Surface => "Mounting surface",
            Start::Field => "Field size",
        }
    }
}

/// A corner of an enclosing rectangle.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Corner {
    #[default]
    BottomLeft,
    BottomRight,
    TopLeft,
    TopRight,
}

impl Corner {
    pub const ALL: [Corner; 4] = [
        Corner::BottomLeft,
        Corner::BottomRight,
        Corner::TopLeft,
        Corner::TopRight,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Corner::BottomLeft => "Bottom left",
            Corner::BottomRight => "Bottom right",
            Corner::TopLeft => "Top left",
            Corner::TopRight => "Top right",
        }
    }

    fn right(self) -> bool {
        matches!(self, Corner::BottomRight | Corner::TopRight)
    }

    fn top(self) -> bool {
        matches!(self, Corner::TopLeft | Corner::TopRight)
    }

    fn of(self, r: &Rect) -> Point {
        pt(
            if self.right() { r.max.x } else { r.min.x },
            if self.top() { r.max.y } else { r.min.y },
        )
    }
}

/// Items to be dimensioned.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Row {
    #[serde(flatten)]
    pub items: Items,
    /// Down to this hierarchy level of the layout space (1: the items directly in it); 0:
    /// all.
    pub level: u32,
    /// The item's own measuring point.
    pub corner: Corner,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Dimensioning {
    pub from: Start,
    pub corner: Corner,
    /// The horizontal dimensions stand above what is dimensioned, or below it.
    pub above: bool,
    /// The vertical ones stand to the left of it, or to the right.
    pub left: bool,
    /// From the outermost item to the dimension line (paper mm).
    pub distance: f64,
    /// The help lines after the first (paper mm); 0: as far as the item.
    pub help: f64,
    /// Cut-outs are dimensioned too, by their centres. Drilling views and unfolds always
    /// dimension theirs.
    pub cutouts: bool,
    pub rows: Vec<Row>,
}

impl Default for Dimensioning {
    fn default() -> Self {
        Dimensioning {
            from: Start::Item,
            corner: Corner::BottomLeft,
            above: true,
            left: true,
            distance: 5.0,
            help: 0.0,
            cutouts: false,
            rows: Vec::new(),
        }
    }
}

/// The project's schemes. "Default" gives rails and busbars their length.
pub fn schemes(settings: &Settings) -> Schemes<Dimensioning> {
    let mut all = read_schemes(&settings.text(SETTING));
    let rows = [
        Items::of_kind(Entry::Rail),
        Items {
            kind: String::new(),
            definition: "mechanics/current_distribution/busbar".into(),
        },
    ]
    .map(|items| Row {
        items,
        ..Row::default()
    });
    let value = Dimensioning {
        rows: rows.into(),
        ..Dimensioning::default()
    };
    predefine(&mut all, DEFAULT, value);
    all
}

/// What the dimensions are read from: the items a view shows, where each lies on the paper,
/// and how a point of the layout space gets there.
pub struct Shown<'a, 'd> {
    pub items: &'a [&'d Object],
    pub bounds: &'a [Option<Rect>],
    pub to_paper: &'a dyn Fn(Vec3) -> Point,
    /// Towards the viewer.
    pub toward: Vec3,
    /// Millimetres of the layout space in one of the paper.
    pub scale: f64,
}

/// Rails and busbars, dimensioned from end to end.
fn long(o: &Object) -> bool {
    Entry::of(o) == Entry::Rail || !o.text(crate::busbars3d::BUSBAR_ROLE_KEY).is_empty()
}

fn level(doc: &Document, o: &Object) -> u32 {
    let mut n = 1;
    let mut at = o.parent.and_then(|p| doc.get(p));
    while let Some(p) = at.filter(|p| p3::is_item(p)) {
        n += 1;
        at = p.parent.and_then(|x| doc.get(x));
    }
    n
}

/// The mounting surface of what `o` stands on in the end: through rails, ducts and busbars.
fn surface<'a>(doc: &'a Document, o: &Object) -> Option<&'a Object> {
    let mut placed = doc.get(o.id)?;
    loop {
        let on = placed.parent.and_then(|p| doc.get(p))?;
        if long(on) || Entry::of(on) == Entry::WireDuct {
            placed = on;
            continue;
        }
        let at = p3::placement(placed).translation;
        return lg::of_item(doc, on.id)
            .into_iter()
            .filter(|s| lg::kind(s) == Some(Kind::MountingSurface))
            .min_by(|a, b| {
                let off = |s: &Object| p3::placement(s).inverse().apply(at).z.abs();
                off(a).total_cmp(&off(b))
            });
    }
}

/// The row of `scheme` that has item `o` dimensioned.
fn row_of<'s>(doc: &Document, scheme: &'s Dimensioning, o: &Object) -> Option<&'s Row> {
    let row = scheme.rows.iter().find(|w| w.items.matches(o))?;
    (row.level == 0 || level(doc, o) <= row.level).then_some(row)
}

/// The cut-outs in the mounting surfaces of `items`: each surface's, by their centres. Holes
/// of a drilling pattern are not among them: they have the cut-out legend.
pub fn cutouts<'d>(doc: &'d Document, items: &[&Object]) -> Vec<(&'d Object, Vec<(f64, f64)>)> {
    let surfaces: BTreeSet<ObjectId> = items
        .iter()
        .flat_map(|o| lg::of_item(doc, o.id))
        .filter(|s| lg::kind(s) == Some(Kind::MountingSurface))
        .map(|s| s.id)
        .collect();
    surfaces
        .into_iter()
        .filter_map(|id| {
            let s = doc.get(id)?;
            let own = doc.children(s.id).filter_map(crate::drilling::cutout_of);
            let made = crate::drilling::surface_holes(doc, s)
                .into_iter()
                .map(|h| h.cutout)
                .filter(|c| c.kind.turns());
            let at: Vec<_> = own.map(|(c, _)| c).chain(made).map(|c| c.at).collect();
            (!at.is_empty()).then_some((s, at))
        })
        .collect()
}

/// Whether surface `s` is seen straight on: only then do its places show true lengths.
fn faces(doc: &Document, s: &Object, toward: Vec3) -> bool {
    let normal = lg::world(doc, s).apply_direction(v3(0.0, 0.0, 1.0));
    normal.dot(toward).abs() > 0.99999
}

/// Whether something `scheme` dimensions lies on a surface that is not seen straight on.
pub fn misses(doc: &Document, scheme: &Dimensioning, items: &[&Object], toward: Vec3) -> bool {
    let aslant = |s: &Object| !faces(doc, s, toward);
    let item =
        |o: &&Object| row_of(doc, scheme, o).is_some() && surface(doc, o).is_some_and(aslant);
    items.iter().any(item) || (scheme.cutouts && cutouts(doc, items).iter().any(|(s, _)| aslant(s)))
}

/// Edges closer than this touch (mm).
const TOUCHING: f64 = 1.0;

/// The dimensions `scheme` gives `shown`. What lies on a surface not seen straight on gets
/// none: see [`misses`].
pub fn dimensions(doc: &Document, scheme: &Dimensioning, shown: &Shown<'_, '_>) -> Vec<Dim> {
    let mut out = Vec::new();
    let mut groups: BTreeMap<Option<ObjectId>, Group> = BTreeMap::new();
    for (o, r) in shown.items.iter().zip(shown.bounds) {
        let (Some(r), Some(row)) = (r, row_of(doc, scheme, o)) else {
            continue;
        };
        let on = surface(doc, o);
        if on.is_some_and(|s| !faces(doc, s, shown.toward)) {
            continue;
        }
        if long(o) {
            out.push(along(scheme, r));
        } else {
            let g = groups.entry(on.map(|s| s.id)).or_default();
            g.items.push((o.parent, *r, row.corner));
        }
    }
    if scheme.cutouts {
        for (s, at) in cutouts(doc, shown.items) {
            if !faces(doc, s, shown.toward) {
                continue;
            }
            let w = lg::world(doc, s);
            let g = groups.entry(Some(s.id)).or_default();
            let centres = at.into_iter().map(|(x, y)| w.apply(v3(x, y, 0.0)));
            g.centres.extend(centres.map(shown.to_paper));
        }
    }
    for (on, g) in groups {
        let edge = on.and_then(|s| {
            let s = doc.get(s)?;
            let (x, y, w, h) = match scheme.from {
                Start::Item => return None,
                Start::Surface => (
                    0.0,
                    0.0,
                    number(s, lg::WIDTH_KEY),
                    number(s, lg::HEIGHT_KEY),
                ),
                Start::Field => crate::machining::field_rect(doc, s)?,
            };
            let world = lg::world(doc, s);
            Rect::around(
                [(x, y), (x + w, y), (x + w, y + h), (x, y + h)]
                    .map(|(x, y)| (shown.to_paper)(world.apply(v3(x, y, 0.0)))),
            )
        });
        out.extend(g.chains(scheme, edge, TOUCHING / shown.scale));
    }
    out
}

/// The dimensions `scheme` gives a field drawn from above (MFG-017, MFG-030): `field` is its
/// rectangle on the paper, measured from a corner of it to its `places` and its far edges,
/// and to the `items` on it that the scheme names. 1:`n`.
pub fn of_field(
    doc: &Document,
    scheme: &Dimensioning,
    field: Rect,
    places: impl IntoIterator<Item = Point>,
    items: &[(&Object, Rect)],
    n: f64,
) -> Vec<Dim> {
    let mut out = Vec::new();
    let mut group = Group {
        centres: vec![field.min, field.max],
        ..Group::default()
    };
    group.centres.extend(places);
    for (o, r) in items {
        match row_of(doc, scheme, o) {
            Some(_) if long(o) => out.push(along(scheme, r)),
            Some(row) => group.items.push((o.parent, *r, row.corner)),
            None => {}
        }
    }
    out.extend(group.chains(scheme, Some(field), TOUCHING / n));
    out
}

/// Dimension `d` of a drawing at 1:`n` as an element of `page`, showing true lengths.
pub(crate) fn element(page: ObjectId, d: Dim, n: f64) -> Object {
    let mut o = Object::new(crate::props::class::DIMENSION);
    o.parent = Some(page);
    let shape = Value::Shape(Shape::Dimension(d));
    o.props.insert_raw(crate::graphics::GEOMETRY_KEY, 0, shape);
    let factor = crate::dimension::VALUE_FACTOR_KEY;
    o.props.insert_raw(factor, 0, Value::Dec(n));
    o
}

fn number(o: &Object, key: &str) -> f64 {
    match o.get(key) {
        Some(Value::Dec(x)) => *x,
        _ => 0.0,
    }
}

/// The dimension along rail or busbar `r`, above it or to its left as the scheme says.
fn along(scheme: &Dimensioning, r: &Rect) -> Dim {
    if r.width() >= r.height() {
        let y = if scheme.above { r.max.y } else { r.min.y };
        horizontal(
            scheme,
            vec![pt(r.min.x, y), pt(r.max.x, y)],
            scheme.distance,
        )
    } else {
        let x = if scheme.left { r.min.x } else { r.max.x };
        vertical(
            scheme,
            vec![pt(x, r.min.y), pt(x, r.max.y)],
            scheme.distance,
        )
    }
}

fn dim(points: Vec<Point>, angle: f64, offset: f64) -> Dim {
    Dim {
        kind: DimKind::Linear,
        chain: Chain::Incremental,
        points,
        angle,
        offset,
        radius: 0.0,
        value_at: None,
    }
}

/// `away`: from the first point to the line, outwards.
fn horizontal(scheme: &Dimensioning, points: Vec<Point>, away: f64) -> Dim {
    dim(points, 0.0, if scheme.above { away } else { -away })
}

fn vertical(scheme: &Dimensioning, points: Vec<Point>, away: f64) -> Dim {
    // Left of an upward line is to its left on the paper.
    dim(points, 90.0, if scheme.left { away } else { -away })
}

/// What is dimensioned on one mounting surface, on the paper.
#[derive(Default)]
struct Group {
    /// What each item stands on, its rectangle and its measuring corner.
    items: Vec<(Option<ObjectId>, Rect, Corner)>,
    centres: Vec<Point>,
}

impl Group {
    /// Whether item `k` stands right behind another in its row, counted from the first
    /// measuring point: a row is dimensioned where it begins, and again after a gap.
    fn follows(&self, k: usize, from: Corner, touching: f64) -> bool {
        let (on, r, _) = &self.items[k];
        self.items.iter().enumerate().any(|(j, (other, q, _))| {
            if j == k || other != on {
                return false;
            }
            let beside = q.min.y < r.max.y - touching && r.min.y < q.max.y - touching;
            let over = q.min.x < r.max.x - touching && r.min.x < q.max.x - touching;
            let x = if from.right() {
                q.min.x - r.max.x
            } else {
                r.min.x - q.max.x
            };
            let y = if from.top() {
                q.min.y - r.max.y
            } else {
                r.min.y - q.max.y
            };
            (beside && x.abs() <= touching) || (over && y.abs() <= touching)
        })
    }

    /// Its horizontal and its vertical chain.
    fn chains(&self, scheme: &Dimensioning, edge: Option<Rect>, touching: f64) -> Vec<Dim> {
        let mut points: Vec<Point> = (0..self.items.len())
            .filter(|k| !self.follows(*k, scheme.corner, touching))
            .map(|k| self.items[k].2.of(&self.items[k].1))
            .collect();
        points.extend(&self.centres);
        let corners = self
            .items
            .iter()
            .flat_map(|(_, r, _)| [r.min, r.max])
            .chain(self.centres.iter().copied())
            .chain(edge.iter().flat_map(|r| [r.min, r.max]));
        let (Some(all), Some(measured)) =
            (Rect::around(corners), Rect::around(points.iter().copied()))
        else {
            return Vec::new();
        };
        let first = scheme.corner.of(&edge.unwrap_or(measured));
        let mut out = Vec::new();
        for across in [true, false] {
            let key = |p: &Point| if across { p.x } else { p.y };
            let start = key(&first);
            let mut further: Vec<Point> = points
                .iter()
                .copied()
                .filter(|p| (key(p) - start).abs() > 0.01)
                .collect();
            further.sort_by(|a, b| (key(a) - start).abs().total_cmp(&(key(b) - start).abs()));
            further.dedup_by(|a, b| (key(a) - key(b)).abs() <= 0.01);
            if further.is_empty() {
                continue;
            }
            let line = match (across, scheme.above, scheme.left) {
                (true, true, _) => all.max.y + scheme.distance,
                (true, false, _) => all.min.y - scheme.distance,
                (false, _, true) => all.min.x - scheme.distance,
                (false, _, false) => all.max.x + scheme.distance,
            };
            // A help line of its own length starts that far from the dimension line.
            let inwards = match (across, scheme.above, scheme.left) {
                (true, true, _) | (false, _, false) => -scheme.help,
                _ => scheme.help,
            };
            if scheme.help > 0.0 {
                for p in &mut further {
                    if across {
                        p.y = line + inwards;
                    } else {
                        p.x = line + inwards;
                    }
                }
            }
            let mut chain = vec![first];
            chain.extend(further);
            out.push(if across {
                horizontal(scheme, chain, (line - first.y).abs())
            } else {
                vertical(scheme, chain, (line - first.x).abs())
            });
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: f64, y: f64, w: f64, h: f64) -> Rect {
        Rect {
            min: pt(x, y),
            max: pt(x + w, y + h),
        }
    }

    fn group(items: &[Rect]) -> Group {
        Group {
            items: items
                .iter()
                .map(|r| (None, *r, Corner::BottomLeft))
                .collect(),
            centres: Vec::new(),
        }
    }

    fn values(d: &Dim) -> Vec<f64> {
        let at = |p: &Point| if d.angle == 0.0 { p.x } else { p.y };
        let first = at(&d.points[0]);
        d.points[1..].iter().map(|p| at(p) - first).collect()
    }

    #[test]
    fn a_row_is_dimensioned_where_it_begins_and_again_after_a_gap() {
        // P3D-056: three terminals side by side, a gap, two more; from the panel's corner.
        let xs = [10.0, 16.0, 22.0, 40.0, 46.0];
        let g = group(&xs.map(|x| rect(x, 20.0, 6.0, 30.0)));
        let scheme = Dimensioning::default();
        let dims = g.chains(&scheme, Some(rect(0.0, 0.0, 100.0, 80.0)), 0.1);
        assert_eq!(dims.len(), 2);
        assert_eq!(values(&dims[0]), [10.0, 40.0]);
        assert_eq!(dims[0].offset, 85.0, "clear of the panel");
        assert_eq!(values(&dims[1]), [20.0], "one height for the row");
    }

    #[test]
    fn the_first_item_is_the_start_without_a_surface() {
        let g = group(&[rect(10.0, 20.0, 6.0, 30.0), rect(40.0, 25.0, 6.0, 30.0)]);
        let scheme = Dimensioning {
            above: false,
            help: 3.0,
            ..Dimensioning::default()
        };
        let dims = g.chains(&scheme, None, 0.1);
        assert_eq!(values(&dims[0]), [30.0]);
        assert_eq!(dims[0].offset, -5.0);
        assert_eq!(dims[0].points[1].y, 18.0, "a help line of 3 mm");
        assert_eq!(values(&dims[1]), [5.0]);
    }

    #[test]
    fn measuring_from_the_top_right_counts_rows_from_there() {
        let g = group(&[rect(10.0, 20.0, 6.0, 30.0), rect(16.0, 20.0, 6.0, 30.0)]);
        let scheme = Dimensioning {
            corner: Corner::TopRight,
            ..Dimensioning::default()
        };
        let dims = g.chains(&scheme, Some(rect(0.0, 0.0, 100.0, 80.0)), 0.1);
        assert_eq!(values(&dims[0]), [-84.0], "the right one's corner");
    }
}
