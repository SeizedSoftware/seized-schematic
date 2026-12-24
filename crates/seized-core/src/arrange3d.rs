//! Items on mounting surfaces (T14.8, ADR-0236; spec P3D-013, P3D-022, P3D-036, GED-018):
//! the handle an item hangs on, several items placed in a row, moving onto a surface, and
//! aligning, distributing and lining up. Everything counts in the surface's coordinates.

use crate::command::Change;
use crate::logic3d::{self as lg, Kind};
use crate::mechanics3d::{self as m3, DistanceReference};
use crate::object::{Document, Object, ObjectId};
use crate::placement3d as p3;
use seized_geom::model3d::Rigid;
use seized_geom::view3d::{Vec3, v3};

/// An item's bounds in its own coordinates.
pub type Bounds<'a> = dyn Fn(&Object) -> Option<(Vec3, Vec3)> + 'a;

/// The base point an item hangs on (P3D-013): its column and row among nine, 0 at the left
/// and at the bottom.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Handle {
    pub column: u8,
    pub row: u8,
}

impl Handle {
    pub const LOWER_LEFT: Handle = Handle { column: 0, row: 0 };

    /// Every handle: clockwise from the lower left, then the centre, as [A] cycles them.
    pub const ALL: [Handle; 9] = {
        const fn h(column: u8, row: u8) -> Handle {
            Handle { column, row }
        }
        [
            Handle::LOWER_LEFT,
            h(0, 1),
            h(0, 2),
            h(1, 2),
            h(2, 2),
            h(2, 1),
            h(2, 0),
            h(1, 0),
            h(1, 1),
        ]
    };

    pub fn next(self) -> Handle {
        let k = Self::ALL.iter().position(|h| *h == self).unwrap_or(0);
        Self::ALL[(k + 1) % Self::ALL.len()]
    }

    pub fn label(self) -> &'static str {
        match (self.column, self.row) {
            (0, 0) => "Lower left",
            (0, 1) => "Left centre",
            (0, _) => "Upper left",
            (1, 0) => "Lower centre",
            (1, 1) => "Centre",
            (1, _) => "Upper centre",
            (_, 0) => "Lower right",
            (_, 1) => "Right centre",
            _ => "Upper right",
        }
    }

    /// Where it lies on an item of size `(w, h)`, from the item's lower left.
    pub fn on(self, (w, h): (f64, f64)) -> (f64, f64) {
        (
            w * f64::from(self.column) / 2.0,
            h * f64::from(self.row) / 2.0,
        )
    }
}

/// How several items follow each other (P3D-013).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PlacingMode {
    #[default]
    LeftToRight,
    RightToLeft,
    TopToBottom,
    BottomToTop,
    /// One click for each.
    Individual,
}

impl PlacingMode {
    pub const ALL: [PlacingMode; 5] = [
        PlacingMode::LeftToRight,
        PlacingMode::RightToLeft,
        PlacingMode::TopToBottom,
        PlacingMode::BottomToTop,
        PlacingMode::Individual,
    ];

    pub fn label(self) -> &'static str {
        match self {
            PlacingMode::LeftToRight => "Left to right",
            PlacingMode::RightToLeft => "Right to left",
            PlacingMode::TopToBottom => "Top to bottom",
            PlacingMode::BottomToTop => "Bottom to top",
            PlacingMode::Individual => "Individual",
        }
    }

    fn direction(self) -> (f64, f64) {
        match self {
            PlacingMode::LeftToRight | PlacingMode::Individual => (1.0, 0.0),
            PlacingMode::RightToLeft => (-1.0, 0.0),
            PlacingMode::TopToBottom => (0.0, -1.0),
            PlacingMode::BottomToTop => (0.0, 1.0),
        }
    }
}

/// The placement options (P3D-013).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Arrangement {
    pub handle: Handle,
    /// Held by the handle its 3D macro defines instead, where it has one ("graphical macro").
    pub graphical: bool,
    /// A handle on an edge lies out by the item's mounting clearance there (P3D-013).
    pub clearances: bool,
    /// Degrees about the surface's Z, counter-clockwise.
    pub angle: f64,
    /// Added to the picked point, in the surface's axes.
    pub offset: (f64, f64, f64),
    pub mode: PlacingMode,
    pub distance: f64,
    pub reference: DistanceReference,
}

impl Default for Arrangement {
    fn default() -> Self {
        Arrangement {
            handle: Handle::LOWER_LEFT,
            graphical: false,
            clearances: false,
            angle: 0.0,
            offset: (0.0, 0.0, 0.0),
            mode: PlacingMode::LeftToRight,
            distance: 0.0,
            reference: DistanceReference::Edges,
        }
    }
}

fn frame(x: f64, y: f64, z: f64, angle: f64) -> Rigid {
    Rigid {
        translation: v3(x, y, z),
        rotation: lg::about_z(angle).rotation,
    }
}

/// What an item takes up on the surface it stands on.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Footprint {
    /// Width and height.
    pub size: (f64, f64),
    /// The handle its 3D macro defines, from its lower left.
    pub graphical: Option<(f64, f64)>,
    /// The mounting clearances of its part: left, right, above, below.
    pub clearances: [f64; 4],
}

impl Footprint {
    /// Where arrangement `a` holds it, from its lower left.
    pub fn held(&self, a: &Arrangement) -> (f64, f64) {
        if let Some(at) = self.graphical.filter(|_| a.graphical) {
            return at;
        }
        let [left, right, above, below] = if a.clearances {
            self.clearances
        } else {
            [0.0; 4]
        };
        // The middle stays the item's own, which a rail holds it by.
        let (x, y) = a.handle.on(self.size);
        (
            x + [-left, 0.0, right][usize::from(a.handle.column)],
            y + [-below, 0.0, above][usize::from(a.handle.row)],
        )
    }
}

/// The frames of `items` on a surface, in its coordinates, when the
/// first one's handle is put at `at` (P3D-013): each next one follows in the placing mode's
/// direction at the distance, all with the same handle.
pub fn row(items: &[Footprint], at: (f64, f64), a: &Arrangement) -> Vec<Rigid> {
    let (dx, dy) = a.mode.direction();
    // An item's extent along the direction, from its handle.
    let extent = |item: &Footprint| {
        let (hx, hy) = item.held(a);
        let turned = frame(0.0, 0.0, 0.0, a.angle).then_inner(&frame(-hx, -hy, 0.0, 0.0));
        along_row(rect_of(&turned, item.size), a.mode)
    };
    let mut along = 0.0;
    let mut out = Vec::with_capacity(items.len());
    for (k, item) in items.iter().enumerate() {
        if k > 0 {
            along += step(extent(&items[k - 1]), extent(item), a);
        }
        let (hx, hy) = item.held(a);
        out.push(
            frame(
                at.0 + a.offset.0 + dx * along,
                at.1 + a.offset.1 + dy * along,
                a.offset.2,
                a.angle,
            )
            .then_inner(&frame(-hx, -hy, 0.0, 0.0)),
        );
    }
    out
}

/// Where box `b` of a surface begins and ends in the direction a row in `mode` runs.
fn along_row((lo, hi): ((f64, f64), (f64, f64)), mode: PlacingMode) -> (f64, f64) {
    let (dx, dy) = mode.direction();
    let (p, q) = (lo.0 * dx + lo.1 * dy, hi.0 * dx + hi.1 * dy);
    (p.min(q), p.max(q))
}

/// How far the handle of an item reaching over `now` follows the point from which the one
/// before it reaches over `before`.
fn step(before: (f64, f64), now: (f64, f64), a: &Arrangement) -> f64 {
    match a.reference {
        DistanceReference::Edges => before.1 + a.distance - now.0,
        DistanceReference::Centers => {
            (before.0 + before.1) / 2.0 + a.distance - (now.0 + now.1) / 2.0
        }
    }
}

/// Where `row` has to start for its first item `next` to go on with the row that ends with
/// `last`, standing at a frame of the surface. The rest of a row follows another distance or
/// reference than its beginning in this way (P3D-013).
pub fn row_goes_on(
    (last, stands): (&Footprint, &Rigid),
    next: &Footprint,
    a: &Arrangement,
) -> (f64, f64) {
    let (dx, dy) = a.mode.direction();
    let before = along_row(rect_of(stands, last.size), a.mode);
    let first = row(&[*next], (0.0, 0.0), a)[0];
    let now = along_row(rect_of(&first, next.size), a.mode);
    let along = step(before, now, a);
    // Across the row, both handles lie on one line.
    let (hx, hy) = last.held(a);
    let held = stands.apply(v3(hx, hy, 0.0));
    let across = |along: f64, held: f64, offset: f64, d: f64| {
        if d == 0.0 { held - offset } else { along * d }
    };
    (
        across(along, held.x, a.offset.0, dx),
        across(along, held.y, a.offset.1, dy),
    )
}

/// The box around rectangle `size` put at `t`, in the surface's coordinates.
pub fn rect_of(t: &Rigid, size: (f64, f64)) -> ((f64, f64), (f64, f64)) {
    flat_box([(0.0, 0.0), (size.0, 0.0), size, (0.0, size.1)].map(|(x, y)| t.apply(v3(x, y, 0.0))))
}

fn flat_box(points: impl IntoIterator<Item = Vec3>) -> ((f64, f64), (f64, f64)) {
    points.into_iter().fold(
        (
            (f64::INFINITY, f64::INFINITY),
            (f64::NEG_INFINITY, f64::NEG_INFINITY),
        ),
        |(lo, hi), p| {
            (
                (lo.0.min(p.x), lo.1.min(p.y)),
                (hi.0.max(p.x), hi.1.max(p.y)),
            )
        },
    )
}

/// The mounting surfaces of item `item`.
pub fn surfaces(doc: &Document, item: ObjectId) -> Vec<&Object> {
    doc.children(item)
        .filter(|o| lg::kind(o) == Some(Kind::MountingSurface))
        .collect()
}

/// Whether surface point `(x, y)` lies on `surface`, `tol` beside its outline's box at most.
pub fn on_surface(surface: &Object, (x, y): (f64, f64), tol: f64) -> bool {
    let (w, h) = size_of(surface);
    (-tol..=w + tol).contains(&x) && (-tol..=h + tol).contains(&y)
}

/// The width and height of mounting surface `surface`.
pub fn size_of(surface: &Object) -> (f64, f64) {
    let d = |k: &str| match surface.get(k) {
        Some(crate::value::Value::Dec(x)) => *x,
        _ => 0.0,
    };
    (d(lg::WIDTH_KEY), d(lg::HEIGHT_KEY))
}

/// The mounting surface of item `item` at scene point `p` on a face with normal `normal`:
/// where a click on that face places (P3D-012).
pub fn surface_at(doc: &Document, item: ObjectId, p: Vec3, normal: Vec3) -> Option<&Object> {
    surfaces(doc, item).into_iter().find(|s| {
        let w = lg::world(doc, s);
        let q = w.inverse().apply(p);
        w.apply_direction(v3(0.0, 0.0, 1.0)).dot(normal) > 0.999
            && q.z.abs() < 0.5
            && on_surface(s, (q.x, q.y), 0.5)
    })
}

/// The mounting surface item `o` stands on: the one of its superior item in whose plane its
/// origin lies; none for an item standing free in the layout space.
pub fn carrier<'d>(doc: &'d Document, o: &Object) -> Option<&'d Object> {
    carrier_at(doc, o.parent?, p3::placement(o).translation)
}

/// The mounting surface of item `item` on which point `at` of the item's coordinates lies.
pub fn carrier_at(doc: &Document, item: ObjectId, at: Vec3) -> Option<&Object> {
    let local = |s: &Object| p3::placement(s).inverse().apply(at);
    surfaces(doc, item)
        .into_iter()
        .filter(|s| local(s).z.abs() < 0.5)
        .min_by_key(|s| {
            let q = local(s);
            // Of two surfaces in one plane the one it is on.
            !on_surface(s, (q.x, q.y), 0.5)
        })
}

/// The items standing on mounting surface `surface`, with all that is mounted on them.
pub fn standing_on(doc: &Document, surface: &Object) -> std::collections::HashSet<ObjectId> {
    crate::collision3d::items_on(doc, surface)
        .into_iter()
        .filter(|id| {
            doc.get(*id)
                .and_then(|o| carrier(doc, o))
                .is_some_and(|c| c.id == surface.id)
        })
        .flat_map(|id| doc.subtree(id))
        .collect()
}

/// Whether what stands on `surface` is held across it: on a rail or a busbar, whose centre
/// line it takes. The line's height on the surface.
pub fn centre_line(doc: &Document, surface: &Object) -> Option<f64> {
    let item = doc.get(surface.parent?)?;
    let rail = matches!(
        m3::length_kind(item),
        Some(m3::LengthKind::MountingRail | m3::LengthKind::CRail | m3::LengthKind::UserRail)
    );
    let pole = item.text(crate::busbars3d::BUSBAR_ROLE_KEY) == "pole";
    (rail || pole).then(|| size_of(surface).1 / 2.0)
}

/// Items `ids` without those mounted on another one of them, which go along with it.
pub fn roots(doc: &Document, ids: &[ObjectId]) -> Vec<ObjectId> {
    ids.iter()
        .copied()
        .filter(|id| {
            let mut at = doc.get(*id).and_then(|o| o.parent);
            while let Some(p) = at {
                if ids.contains(&p) {
                    return false;
                }
                at = doc.get(p).and_then(|o| o.parent);
            }
            true
        })
        .collect()
}

/// Where a move ends.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Target {
    /// At a point of a mounting surface, in its coordinates.
    Surface(ObjectId, (f64, f64)),
    /// By a vector of the layout space, keeping what the items stand on.
    By(Vec3),
    /// By a vector, no longer hung below any item but free in layout space `.0`.
    Free(ObjectId, Vec3),
}

impl Target {
    /// How far a point of the layout space goes that is picked up at `base` and put down here.
    pub fn from(self, doc: &Document, base: Vec3) -> Result<Vec3, String> {
        match self {
            Target::By(v) | Target::Free(_, v) => Ok(v),
            Target::Surface(s, (x, y)) => {
                let s = doc.get(s).ok_or("the mounting surface no longer exists")?;
                Ok(lg::world(doc, s).apply(v3(x, y, 0.0)) - base)
            }
        }
    }
}

/// The placements of items `ids` moved by picking them up at scene point `base` and putting
/// that point down at `target` (P3D-022, GED-025): the superior item, and the transform
/// relative to it. An item put down on a surface stands on it as it stood on its own, turned
/// with it, and belongs to that surface's item from then on.
pub fn moved(
    doc: &Document,
    ids: &[ObjectId],
    base: Vec3,
    target: Target,
) -> Result<Vec<(ObjectId, ObjectId, Rigid)>, String> {
    let mut out = Vec::new();
    for id in roots(doc, ids) {
        let o = doc
            .get(id)
            .filter(|o| p3::is_item(o))
            .ok_or("Select 3D items")?;
        let parent = o.parent.ok_or("The item is not placed")?;
        let world = p3::world(doc, o);
        let along = |v: Vec3| Rigid {
            translation: world.translation + v,
            rotation: world.rotation,
        };
        let (parent, world) = match target {
            Target::By(v) => (parent, along(v)),
            Target::Free(space, v) => (space, along(v)),
            Target::Surface(s, at) => {
                let surface = doc
                    .get(s)
                    .filter(|s| lg::kind(s) == Some(Kind::MountingSurface))
                    .ok_or("the mounting surface no longer exists")?;
                let item = surface
                    .parent
                    .ok_or("The mounting surface is not on an item")?;
                if doc.subtree(id).contains(&item) {
                    return Err("An item cannot be placed below itself".into());
                }
                let from = carrier(doc, o).map_or(
                    // Free items stand on the ground of the layout space.
                    Rigid {
                        translation: v3(0.0, 0.0, world.translation.z),
                        ..Rigid::IDENTITY
                    },
                    |c| lg::world(doc, c),
                );
                let (local, held) = (
                    from.inverse().then_inner(&world),
                    from.inverse().apply(base),
                );
                let put = Rigid {
                    translation: local.translation + v3(at.0 - held.x, at.1 - held.y, 0.0),
                    rotation: local.rotation,
                };
                (item, lg::world(doc, surface).then_inner(&put))
            }
        };
        let above = doc
            .get(parent)
            .filter(|p| p3::is_item(p))
            .map_or(Rigid::IDENTITY, |p| p3::world(doc, p));
        out.push((id, parent, above.inverse().then_inner(&world)));
    }
    Ok(out)
}

/// Move: the changes of [`moved`].
pub fn move_items(
    doc: &Document,
    ids: &[ObjectId],
    base: Vec3,
    target: Target,
) -> Result<Vec<Change>, String> {
    let mut out = Vec::new();
    for (id, parent, t) in moved(doc, ids, base, target)? {
        if doc.get(id).and_then(|o| o.parent) != Some(parent) {
            out.push(Change::SetParent {
                id,
                parent: Some(parent),
            });
        }
        out.extend(p3::set_placement(id, &t));
    }
    Ok(out)
}

/// Duplicate (P3D-022): copies of items `ids`, `total` of each in all, the first copy put
/// down as [`moved`] puts the items, each next one as much farther, numbered as `mode` says.
pub fn copy_items(
    doc: &Document,
    ids: &[ObjectId],
    base: Vec3,
    target: Target,
    total: u32,
    mode: crate::numbering::CopyMode,
) -> Result<Vec<Change>, String> {
    if total < 2 {
        return Err("The total must be at least 2".into());
    }
    let mut out = Vec::new();
    for k in 1..total {
        let k = f64::from(k);
        let target = match target {
            Target::By(v) => Target::By(v * k),
            Target::Free(space, v) => Target::Free(space, v * k),
            Target::Surface(id, at) => {
                let s = doc.get(id).ok_or("the mounting surface no longer exists")?;
                let from = lg::world(doc, s).inverse().apply(base);
                Target::Surface(
                    id,
                    (from.x + (at.0 - from.x) * k, from.y + (at.1 - from.y) * k),
                )
            }
        };
        let mut copies = Vec::new();
        for (id, parent, t) in moved(doc, ids, base, target)? {
            copies.extend(crate::edit3d::copy_to(doc, id, parent, &t));
        }
        crate::layout_space::renumber(doc, &out, &mut copies, mode);
        out.extend(copies.into_iter().map(Change::Insert));
    }
    Ok(out)
}

/// An item on a surface: its box there.
struct Standing {
    id: ObjectId,
    lo: (f64, f64),
    hi: (f64, f64),
}

impl Standing {
    fn centre(&self) -> (f64, f64) {
        ((self.lo.0 + self.hi.0) / 2.0, (self.lo.1 + self.hi.1) / 2.0)
    }
}

/// Items `ids` with their boxes on the surface they all stand on.
fn standing<'d>(
    doc: &'d Document,
    ids: &[ObjectId],
    bounds: &Bounds<'_>,
    at_least: usize,
) -> Result<(&'d Object, Vec<Standing>), String> {
    let ids = roots(doc, ids);
    if ids.len() < at_least {
        return Err(format!("Select at least {at_least} items"));
    }
    let mut surface: Option<&Object> = None;
    let mut out = Vec::new();
    for id in ids {
        let o = doc.get(id).ok_or("the item no longer exists")?;
        let same = "Select items on one mounting surface or rail";
        let s = carrier(doc, o).ok_or(same)?;
        if surface.is_some_and(|x| x.id != s.id) {
            return Err(same.into());
        }
        surface = Some(s);
        let (lo, hi) = box_on(doc, s, o, bounds).ok_or("An item has no size")?;
        out.push(Standing { id, lo, hi });
    }
    Ok((surface.ok_or("Select items")?, out))
}

/// The box of item `o` in the coordinates of `surface`, seen from its front.
pub fn box_on(
    doc: &Document,
    surface: &Object,
    o: &Object,
    bounds: &Bounds<'_>,
) -> Option<((f64, f64), (f64, f64))> {
    let (lo, hi) = bounds(o)?;
    let t = lg::world(doc, surface)
        .inverse()
        .then_inner(&p3::world(doc, o));
    Some(flat_box((0..8).map(|k| {
        t.apply(v3(
            if k & 1 == 0 { lo.x } else { hi.x },
            if k & 2 == 0 { lo.y } else { hi.y },
            if k & 4 == 0 { lo.z } else { hi.z },
        ))
    })))
}

/// The changes shifting item `id` by `(dx, dy)` in the axes of its surface.
fn shift(doc: &Document, surface: &Object, id: ObjectId, (dx, dy): (f64, f64)) -> Vec<Change> {
    let Some(o) = doc.get(id).filter(|_| dx.abs() > 1e-9 || dy.abs() > 1e-9) else {
        return Vec::new();
    };
    let t = p3::placement(o);
    p3::set_placement(
        id,
        &Rigid {
            translation: t.translation + p3::placement(surface).apply_direction(v3(dx, dy, 0.0)),
            rotation: t.rotation,
        },
    )
}

/// The value of `p` across a horizontal or along a vertical line.
fn pick(p: (f64, f64), horizontal: bool) -> f64 {
    if horizontal { p.1 } else { p.0 }
}

fn unpick(d: f64, horizontal: bool) -> (f64, f64) {
    if horizontal { (0.0, d) } else { (d, 0.0) }
}

/// Align horizontally or vertically (P3D-036): the centres of items `ids` on one line, half
/// way between those of the two items farthest apart along it.
pub fn align(
    doc: &Document,
    ids: &[ObjectId],
    bounds: &Bounds<'_>,
    horizontal: bool,
) -> Result<Vec<Change>, String> {
    let (surface, mut items) = standing(doc, ids, bounds, 2)?;
    items.sort_by(|a, b| pick(a.centre(), !horizontal).total_cmp(&pick(b.centre(), !horizontal)));
    let line = (pick(items[0].centre(), horizontal)
        + pick(items[items.len() - 1].centre(), horizontal))
        / 2.0;
    Ok(items
        .iter()
        .flat_map(|i| {
            let d = line - pick(i.centre(), horizontal);
            shift(doc, surface, i.id, unpick(d, horizontal))
        })
        .collect())
}

/// Space horizontally or vertically (P3D-036): the first and the last item stay, and those
/// between get equal gaps; wire ducts, whose widths differ, equal distances of their centres.
pub fn distribute(
    doc: &Document,
    ids: &[ObjectId],
    bounds: &Bounds<'_>,
    horizontal: bool,
) -> Result<Vec<Change>, String> {
    let (surface, mut items) = standing(doc, ids, bounds, 3)?;
    let along = |p| pick(p, !horizontal);
    items.sort_by(|a, b| along(a.centre()).total_cmp(&along(b.centre())));
    let n = items.len();
    let ducts = items
        .iter()
        .all(|i| doc.get(i.id).and_then(m3::length_kind) == Some(m3::LengthKind::WireDuct));
    let size = |i: &Standing| {
        if ducts {
            0.0
        } else {
            along(i.hi) - along(i.lo)
        }
    };
    let (first, last) = (along(items[0].centre()), along(items[n - 1].centre()));
    let between: f64 = items[1..n - 1].iter().map(size).sum();
    let free = last - first - (size(&items[0]) + size(&items[n - 1])) / 2.0 - between;
    let gap = free / (n - 1) as f64;
    let mut edge = first + size(&items[0]) / 2.0;
    let mut out = Vec::new();
    for i in &items[1..n - 1] {
        let centre = edge + gap + size(i) / 2.0;
        out.extend(shift(
            doc,
            surface,
            i.id,
            unpick(centre - along(i.centre()), !horizontal),
        ));
        edge = centre + size(i) / 2.0;
    }
    Ok(out)
}

/// Line up (P3D-036): items `ids` closed up without gaps towards `direction`, one of the
/// surface's axes: the item farthest that way stays, or with `to_end` goes to the end of the
/// surface, and the others follow it. With clearances in `bounds` they are kept.
pub fn line_up(
    doc: &Document,
    ids: &[ObjectId],
    bounds: &Bounds<'_>,
    direction: PlacingMode,
    to_end: bool,
) -> Result<Vec<Change>, String> {
    let least = if to_end { 1 } else { 2 };
    let (surface, mut items) = standing(doc, ids, bounds, least)?;
    let (dx, dy) = direction.direction();
    // Coordinates counted towards the direction.
    let span = |i: &Standing| {
        let (a, b) = (i.lo.0 * dx + i.lo.1 * dy, i.hi.0 * dx + i.hi.1 * dy);
        (a.min(b), a.max(b))
    };
    items.sort_by(|a, b| span(b).1.total_cmp(&span(a).1));
    let mut edge = if to_end {
        let (w, h) = size_of(surface);
        (w * dx).max(0.0) + (h * dy).max(0.0)
    } else {
        span(&items[0]).1
    };
    let mut out = Vec::new();
    for i in &items {
        let (near, far) = span(i);
        let d = edge - far;
        out.extend(shift(doc, surface, i.id, (dx * d, dy * d)));
        edge -= far - near;
    }
    Ok(out)
}

/// Align on grid (P3D-036, GED-018): the lower left of each item on the nearest crossing of
/// a grid of `step` mm on its surface; on a rail along the rail only.
pub fn align_on_grid(
    doc: &Document,
    ids: &[ObjectId],
    bounds: &Bounds<'_>,
    step: f64,
) -> Result<Vec<Change>, String> {
    if step <= 0.0 {
        return Err("The grid increments must be greater than 0".into());
    }
    let mut out = Vec::new();
    for id in roots(doc, ids) {
        let (surface, items) = standing(doc, &[id], bounds, 1)?;
        let on_grid = |v: f64| (v / step).round() * step - v;
        let dy = match centre_line(doc, surface) {
            Some(_) => 0.0,
            None => on_grid(items[0].lo.1),
        };
        out.extend(shift(doc, surface, id, (on_grid(items[0].lo.0), dy)));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Session;
    use crate::layout_space;
    use crate::mechanics3d::{LengthHandle, LengthKind};
    use crate::props::{PropertyRegistry, class};
    use seized_geom::model3d::{Model, Quat};

    fn store() -> impl FnMut(&Model) -> Result<String, String> {
        let mut n = 0;
        move |_m: &Model| {
            n += 1;
            Ok(format!("{n:064x}"))
        }
    }

    #[test]
    fn the_rest_of_a_row_follows_another_distance_reference() {
        // P3D-013 acceptance: 10 mm between edges first, then from centre to centre.
        let item = |w: f64| Footprint {
            size: (w, 80.0),
            graphical: None,
            clearances: [0.0; 4],
        };
        let items = [item(20.0), item(40.0), item(30.0), item(50.0)];
        for mode in [PlacingMode::LeftToRight, PlacingMode::RightToLeft] {
            let mut a = Arrangement {
                distance: 10.0,
                mode,
                offset: (3.0, 7.0, 0.0),
                ..Default::default()
            };
            let whole = row(&items, (100.0, 50.0), &a);
            let begun = row(&items[..2], (100.0, 50.0), &a);
            let at = row_goes_on((&items[1], &begun[1]), &items[2], &a);
            let rest = row(&items[2..], at, &a);
            for (one, two) in whole.iter().zip(begun.iter().chain(&rest)) {
                assert!((one.translation - two.translation).length() < 1e-9);
            }
            a.reference = DistanceReference::Centers;
            a.distance = 60.0;
            let at = row_goes_on((&items[1], &begun[1]), &items[2], &a);
            let rest = row(&items[2..], at, &a);
            let middle = |t: &Rigid, k: usize| t.translation.x + items[k].size.0 / 2.0;
            let sign = mode.direction().0;
            assert!((middle(&rest[0], 2) - middle(&begun[1], 1) - 60.0 * sign).abs() < 1e-9);
            assert!((middle(&rest[1], 3) - middle(&rest[0], 2) - 60.0 * sign).abs() < 1e-9);
            assert!((rest[0].translation.y - 57.0).abs() < 1e-9);
        }
    }

    struct P {
        s: Session,
        space: ObjectId,
        /// The panel's front surface.
        front: ObjectId,
    }

    /// An enclosure with its mounting panel, whose surface stands upright.
    fn project() -> P {
        let root = Object::new(class::PROJECT);
        let root_id = root.id;
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        s.commit_system("p", vec![Change::Insert(root)]).unwrap();
        let (space, c) = layout_space::create(&s.doc, root_id, "1", "").unwrap();
        s.commit("ls", vec![c]).unwrap();
        let (_, panel, c) = m3::enclosure(
            &s.doc,
            space,
            &Rigid::IDENTITY,
            (800.0, 300.0, 1000.0),
            m3::EnclosureType::Component,
            &mut store(),
        )
        .unwrap();
        s.commit("enclosure", c).unwrap();
        let front = surfaces(&s.doc, panel)[0].id;
        P { s, space, front }
    }

    const SIZE: (f64, f64, f64) = (45.0, 90.0, 70.0);

    fn bounds(doc: &Document) -> impl Fn(&Object) -> Option<(Vec3, Vec3)> + '_ {
        |o| crate::collision3d::stored_bounds(doc, o)
    }

    /// A device of `w` × 90 × 70 with its lower left at `at` on `surface`.
    fn device(p: &mut P, surface: ObjectId, at: (f64, f64), w: f64) -> ObjectId {
        let s = p.s.doc.get(surface).unwrap();
        let o = p3::new_item(
            s.parent.unwrap(),
            "K",
            "",
            &p3::placement(s).then_inner(&frame(at.0, at.1, 0.0, 0.0)),
            "",
        );
        let id = o.id;
        let mut c = vec![Change::Insert(o)];
        c.extend(
            crate::devices3d::device_logic(id, (w, SIZE.1, SIZE.2))
                .into_iter()
                .map(Change::Insert),
        );
        p.s.commit("device", c).unwrap();
        id
    }

    /// The box of item `id` on the surface it stands on.
    fn on(p: &P, id: ObjectId) -> ((f64, f64), (f64, f64)) {
        let o = p.s.doc.get(id).unwrap();
        let s = carrier(&p.s.doc, o).unwrap();
        let (a, b) = box_on(&p.s.doc, s, o, &bounds(&p.s.doc)).unwrap();
        let r = |v: f64| (v * 1e6).round() / 1e6;
        ((r(a.0), r(a.1)), (r(b.0), r(b.1)))
    }

    #[test]
    fn devices_follow_each_other_in_every_placing_mode() {
        // P3D-013 AC: 10 mm between edges, then centre distances, by any handle.
        let sizes = [(40.0, 90.0), (20.0, 60.0), (30.0, 90.0)];
        let boxes = |a: &Arrangement| -> Vec<((f64, f64), (f64, f64))> {
            let items = sizes.map(|size| Footprint {
                size,
                graphical: None,
                clearances: [1.0, 2.0, 3.0, 4.0],
            });
            row(&items, (100.0, 200.0), a)
                .iter()
                .zip(sizes)
                .map(|(t, s)| rect_of(t, s))
                .collect()
        };
        let mut a = Arrangement {
            distance: 10.0,
            ..Default::default()
        };
        type Rect = ((f64, f64), (f64, f64));
        let x = |b: &[Rect]| -> Vec<f64> { b.iter().map(|b| b.0.0.round()).collect() };
        assert_eq!(x(&boxes(&a)), [100.0, 150.0, 180.0]);
        a.mode = PlacingMode::RightToLeft;
        assert_eq!(x(&boxes(&a)), [100.0, 70.0, 30.0]);
        a.handle = Handle { column: 1, row: 2 };
        let b = boxes(&a);
        assert_eq!(x(&b), [80.0, 50.0, 10.0]);
        assert!(b.iter().all(|b| (b.1.1 - 200.0).abs() < 1e-9), "tops level");
        a.mode = PlacingMode::TopToBottom;
        let b = boxes(&a);
        let y: Vec<f64> = b.iter().map(|b| b.1.1.round()).collect();
        assert_eq!(y, [200.0, 100.0, 30.0]);
        // Clear of the picked point by what is to stay free there.
        a.clearances = true;
        assert!(boxes(&a).iter().all(|b| b.1.1 <= 197.0 + 1e-9));
        a.clearances = false;
        a.mode = PlacingMode::LeftToRight;
        a.reference = DistanceReference::Centers;
        a.distance = 50.0;
        let c: Vec<f64> = boxes(&a)
            .iter()
            .map(|b| (b.0.0 + b.1.0) / 2.0)
            .map(f64::round)
            .collect();
        assert_eq!(c, [100.0, 150.0, 200.0]);
        // Turned by a quarter, the height runs along the row.
        a = Arrangement {
            angle: 90.0,
            handle: Handle { column: 1, row: 1 },
            ..Default::default()
        };
        let b = boxes(&a);
        assert!((b[0].1.0 - b[1].0.0).abs() < 1e-9 && (b[0].0.0 - 55.0).abs() < 1e-9);
    }

    #[test]
    fn a_goes_round_the_nine_handles() {
        let mut h = Handle::LOWER_LEFT;
        let mut seen = Vec::new();
        for _ in 0..9 {
            seen.push(h.label());
            h = h.next();
        }
        assert_eq!(h, Handle::LOWER_LEFT);
        assert_eq!(seen[1..3], ["Left centre", "Upper left"], "clockwise");
        seen.sort_unstable();
        seen.dedup();
        assert_eq!(seen.len(), 9);
    }

    #[test]
    fn an_item_moves_over_its_surface_and_onto_a_rail() {
        let mut p = project();
        let front = p.front;
        let k = device(&mut p, front, (100.0, 100.0), 45.0);
        let base = lg::world(&p.s.doc, p.s.doc.get(front).unwrap()).apply(v3(100.0, 100.0, 0.0));
        let c = move_items(&p.s.doc, &[k], base, Target::Surface(front, (300.0, 150.0))).unwrap();
        p.s.commit("move", c).unwrap();
        assert_eq!(on(&p, k), ((300.0, 150.0), (345.0, 240.0)));
        let (rail, c) = m3::length_item(
            p.s.doc.get(front).unwrap(),
            LengthKind::MountingRail,
            (35.0, 7.5),
            ((50.0, 500.0), (650.0, 500.0)),
            LengthHandle::Center,
            &mut store(),
        )
        .unwrap();
        p.s.commit("rail", c).unwrap();
        let top = surfaces(&p.s.doc, rail)[0].id;
        assert_eq!(centre_line(&p.s.doc, p.s.doc.get(top).unwrap()), Some(17.5));
        assert_eq!(centre_line(&p.s.doc, p.s.doc.get(front).unwrap()), None);
        // Picked up at its lower left, put down on the rail.
        let base = p3::world(&p.s.doc, p.s.doc.get(k).unwrap()).translation;
        let c = move_items(&p.s.doc, &[k], base, Target::Surface(top, (10.0, -27.5))).unwrap();
        p.s.commit("onto the rail", c).unwrap();
        assert_eq!(p.s.doc.get(k).unwrap().parent, Some(rail));
        assert_eq!(on(&p, k), ((10.0, -27.5), (55.0, 62.5)));
        // With the rail it moves along, once, and never onto itself.
        let c = move_items(&p.s.doc, &[rail, k], base, Target::By(v3(0.0, 0.0, 20.0))).unwrap();
        let before = p3::world(&p.s.doc, p.s.doc.get(k).unwrap()).translation;
        p.s.commit("move the rail", c).unwrap();
        let after = p3::world(&p.s.doc, p.s.doc.get(k).unwrap()).translation;
        assert!((after - before - v3(0.0, 0.0, 20.0)).length() < 1e-9);
        assert!(move_items(&p.s.doc, &[rail], base, Target::Surface(top, (0.0, 0.0))).is_err());
        assert!(p3::items_in(&p.s.doc, p.space).len() > 4);
    }

    #[test]
    fn items_align_distribute_and_line_up_on_their_surface() {
        // P3D-036 AC, with items of different widths on an upright surface.
        let mut p = project();
        let front = p.front;
        let ids: Vec<ObjectId> = [
            (50.0, 100.0, 45.0),
            (120.0, 130.0, 20.0),
            (200.0, 90.0, 45.0),
            (400.0, 120.0, 60.0),
        ]
        .into_iter()
        .map(|(x, y, w)| device(&mut p, front, (x, y), w))
        .collect();
        let c = align(&p.s.doc, &ids, &bounds(&p.s.doc), true).unwrap();
        p.s.commit("align", c).unwrap();
        assert!(ids.iter().all(|i| on(&p, *i).0.1 == 110.0));
        let c = distribute(&p.s.doc, &ids, &bounds(&p.s.doc), true).unwrap();
        p.s.commit("space", c).unwrap();
        let gaps = |p: &P| -> Vec<f64> {
            ids.windows(2)
                .map(|w| ((on(p, w[1]).0.0 - on(p, w[0]).1.0) * 1e3).round() / 1e3)
                .collect()
        };
        assert_eq!(gaps(&p), [80.0, 80.0, 80.0]);
        assert_eq!(on(&p, ids[3]).0.0, 400.0, "the last stays");
        let c = line_up(
            &p.s.doc,
            &ids,
            &bounds(&p.s.doc),
            PlacingMode::RightToLeft,
            false,
        )
        .unwrap();
        p.s.commit("line up", c).unwrap();
        assert_eq!(gaps(&p), [0.0, 0.0, 0.0]);
        assert_eq!(on(&p, ids[0]).0.0, 50.0, "leftward the first stays");
        p.s.undo().unwrap();
        let c = line_up(
            &p.s.doc,
            &ids,
            &bounds(&p.s.doc),
            PlacingMode::LeftToRight,
            false,
        )
        .unwrap();
        p.s.commit("line up", c).unwrap();
        assert_eq!(gaps(&p), [0.0, 0.0, 0.0]);
        assert_eq!(on(&p, ids[3]).0.0, 400.0);
        // Against the surface's own end the farthest one moves too, and one alone can.
        let c = line_up(
            &p.s.doc,
            &ids,
            &bounds(&p.s.doc),
            PlacingMode::RightToLeft,
            true,
        )
        .unwrap();
        p.s.commit("end", c).unwrap();
        assert_eq!((gaps(&p), on(&p, ids[0]).0.0), (vec![0.0; 3], 0.0));
        let one = &ids[3..];
        let c = line_up(
            &p.s.doc,
            one,
            &bounds(&p.s.doc),
            PlacingMode::LeftToRight,
            true,
        )
        .unwrap();
        p.s.commit("end", c).unwrap();
        let width = size_of(p.s.doc.get(front).unwrap()).0;
        assert_eq!(on(&p, ids[3]).1.0, width);
        let c = align_on_grid(&p.s.doc, &ids[..1], &bounds(&p.s.doc), 25.0).unwrap();
        p.s.commit("grid", c).unwrap();
        let (x, y) = on(&p, ids[0]).0;
        assert_eq!((x % 25.0, y % 25.0), (0.0, 0.0));
        // Items on different surfaces have no common line.
        let free = p3::new_item(
            p.space,
            "Free",
            "",
            &Rigid {
                translation: v3(0.0, 0.0, 0.0),
                rotation: Quat::IDENTITY,
            },
            "",
        );
        let free_id = free.id;
        p.s.commit("free", vec![Change::Insert(free)]).unwrap();
        assert!(align(&p.s.doc, &[ids[0], free_id], &bounds(&p.s.doc), true).is_err());
    }
}
