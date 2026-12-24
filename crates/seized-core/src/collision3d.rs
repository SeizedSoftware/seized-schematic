//! Collision checking, clearances and updates in layout spaces (T8.12, ADR-0123; spec
//! P3D-020, P3D-037, P3D-038, P3D-041…043): oriented boxes tested by separating axes,
//! mounting clearances, locked areas, updating part placements, exchanging mounting surface
//! contents and renumbering legend items.

use crate::command::{Change, Session};
use crate::logic3d::{self as lg, Kind};
use crate::mechanics3d as m3;
use crate::object::{Document, Object, ObjectId};
use crate::placement3d::{self as p3};
use crate::value::Value;
use seized_geom::model3d::Rigid;
use seized_geom::view3d::{Vec3, v3};

/// Faces closer than this only touch (ADR-0123).
pub const TOUCH: f64 = 0.01;
/// Locked areas of mounting surfaces (P3D-020): rectangles `x,y,w,h` in surface
/// coordinates, children of the surface.
pub const LOCKED_CLASS: &str = "locked_area3d";
pub const LOCKED_KEY: &str = "locked_area3d_rect";
/// An item's legend item (P3D-043).
pub const LEGEND_KEY: &str = "legend_item3d";
/// The user setting: collision checking while editing (P3D-037).
pub const CHECK_SETTING: &str = "user.view3d.collision_check";

/// The part properties with the free space it needs: left, right, above, below, in front.
pub const CLEARANCE_KEYS: [&str; 5] = [
    "part.mounting_clearance_width_left",
    "part.mounting_clearance_width_right",
    "part.mounting_clearance_height_above",
    "part.mounting_clearance_height_below",
    "part.mounting_clearance_depth",
];

fn dec(o: &Object, key: &str) -> f64 {
    match o.get(key) {
        Some(Value::Dec(x) | Value::Coord(x)) => *x,
        Some(Value::Int(i)) => *i as f64,
        Some(Value::Text(t)) => t.replace(',', ".").trim().parse().unwrap_or(0.0),
        _ => 0.0,
    }
}

/// An item's local bounds from its stored dimensions (ADR-0123): a length-variable item's
/// length and profile, else its placement area and front surface; none otherwise.
pub fn stored_bounds(doc: &Document, o: &Object) -> Option<(Vec3, Vec3)> {
    if m3::length_kind(o).is_some() {
        return Some((
            v3(0.0, 0.0, 0.0),
            v3(
                dec(o, m3::LENGTH_KEY),
                dec(o, m3::PROFILE_WIDTH_KEY),
                dec(o, m3::PROFILE_HEIGHT_KEY),
            ),
        ));
    }
    if let Some((w, h, d)) = m3::panel_size(o) {
        return Some((v3(0.0, 0.0, 0.0), v3(w, h, d)));
    }
    let size: Vec<f64> = o
        .text(m3::ENCLOSURE_SIZE_KEY)
        .split(',')
        .filter_map(|x| x.trim().parse().ok())
        .collect();
    if let [w, d, h] = size[..] {
        return Some((v3(0.0, 0.0, 0.0), v3(w, d, h)));
    }
    let logic = lg::of_item(doc, o.id);
    let area = logic
        .iter()
        .find(|l| lg::kind(l) == Some(Kind::PlacementArea))?;
    let front = logic
        .iter()
        .find(|l| lg::kind(l) == Some(Kind::MountingSurface) && l.text(lg::NAME_KEY) == "Front")?;
    Some((
        v3(0.0, 0.0, 0.0),
        v3(
            dec(area, lg::WIDTH_KEY),
            dec(area, lg::HEIGHT_KEY),
            p3::placement(front).translation.z,
        ),
    ))
}

/// The mounting clearances of item `o`'s part (P3D-038): left, right, above, below, front.
pub fn clearances(doc: &Document, o: &Object) -> Option<[f64; 5]> {
    let p = p3::part_of(doc, o)?;
    let c = CLEARANCE_KEYS.map(|k| dec(p, k));
    c.iter().any(|x| *x > 0.0).then_some(c)
}

/// An oriented box: its centre, unit axes and half sizes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Obb {
    pub center: Vec3,
    pub axes: [Vec3; 3],
    pub half: [f64; 3],
}

impl Obb {
    /// The box of local bounds `lo..hi` placed by `t`.
    pub fn new(t: &Rigid, lo: Vec3, hi: Vec3) -> Obb {
        Obb {
            center: t.apply((lo + hi) * 0.5),
            axes: [v3(1.0, 0.0, 0.0), v3(0.0, 1.0, 0.0), v3(0.0, 0.0, 1.0)]
                .map(|a| t.apply_direction(a)),
            half: [
                (hi.x - lo.x) / 2.0,
                (hi.y - lo.y) / 2.0,
                (hi.z - lo.z) / 2.0,
            ],
        }
    }

    fn shrunk(mut self, by: f64) -> Obb {
        for h in &mut self.half {
            *h = (*h - by).max(0.0);
        }
        self
    }

    fn radius(&self, axis: Vec3) -> f64 {
        (0..3)
            .map(|k| self.half[k] * self.axes[k].dot(axis).abs())
            .sum()
    }

    /// Whether the boxes overlap: no separating axis among their 15 (ADR-0123).
    pub fn overlaps(&self, o: &Obb) -> bool {
        let d = o.center - self.center;
        let mut axes: Vec<Vec3> = self.axes.to_vec();
        axes.extend(o.axes);
        for a in self.axes {
            for b in o.axes {
                let c = a.cross(b);
                if c.length() > 1e-9 {
                    axes.push(c.normalized());
                }
            }
        }
        axes.iter()
            .all(|ax| d.dot(*ax).abs() <= self.radius(*ax) + o.radius(*ax))
    }
}

/// Whether `a` and `b` may overlap by design (ADR-0123): one mounted on the other at any
/// depth, or members of one element group.
fn exempt(doc: &Document, a: &Object, b: &Object) -> bool {
    let above = |x: &Object, y: ObjectId| {
        let mut at = x.parent.and_then(|p| doc.get(p));
        while let Some(p) = at {
            if p.id == y {
                return true;
            }
            at = p.parent.and_then(|q| doc.get(q));
        }
        false
    };
    let g = |o: &Object| o.text(crate::edit3d::GROUP_KEY).to_string();
    // An enclosure's body and door are hollow: their boxes enclose the interior, so they do
    // not collide with what lies in their own enclosure.
    let shell_of = |x: &Object, y: &Object| {
        is_shell(x)
            && x.parent
                .is_some_and(|enc| y.parent == Some(enc) || above(y, enc))
    };
    above(a, b.id)
        || above(b, a.id)
        || (!g(a).is_empty() && g(a) == g(b))
        || shell_of(a, b)
        || shell_of(b, a)
}

/// Whether `o` is a hollow enclosure part (body or door).
fn is_shell(o: &Object) -> bool {
    let d = o.text(crate::function::DEFINITION_KEY);
    d == m3::BODY_DEFINITION || d == m3::DOOR_DEFINITION || d == m3::ENCLOSURE_DEFINITION
}

/// The world box of item `o`, inflated by its clearances when `with_clearances`.
pub fn box_of(
    doc: &Document,
    o: &Object,
    bounds: &dyn Fn(&Object) -> Option<(Vec3, Vec3)>,
    with_clearances: bool,
) -> Option<Obb> {
    let (lo, hi) = bounds(o).map(|b| {
        if with_clearances {
            with_clearance(doc, o, b)
        } else {
            b
        }
    })?;
    Some(Obb::new(&p3::world(doc, o), lo, hi))
}

/// Bounds `lo..hi` of item `o` grown by its part's mounting clearances (P3D-038).
pub fn with_clearance(doc: &Document, o: &Object, (lo, hi): (Vec3, Vec3)) -> (Vec3, Vec3) {
    match clearances(doc, o) {
        Some([l, r, above, below, front]) => (lo - v3(l, below, 0.0), hi + v3(r, above, front)),
        None => (lo, hi),
    }
}

/// The colliding pairs of layout space `space` (P3D-037), each once.
pub fn collisions(
    doc: &Document,
    space: ObjectId,
    bounds: &dyn Fn(&Object) -> Option<(Vec3, Vec3)>,
    with_clearances: bool,
) -> Vec<(ObjectId, ObjectId)> {
    let items: Vec<(&Object, Obb)> = p3::items_in(doc, space)
        .into_iter()
        .filter_map(|o| Some((o, box_of(doc, o, bounds, with_clearances)?.shrunk(TOUCH))))
        .collect();
    let mut out = Vec::new();
    for i in 0..items.len() {
        for j in i + 1..items.len() {
            let ((a, ba), (b, bb)) = (&items[i], &items[j]);
            if !exempt(doc, a, b) && ba.overlaps(bb) {
                out.push((a.id, b.id));
            }
        }
    }
    out
}

/// Applies `changes` to `copy`, a document nothing is stored from; the objects they insert or
/// change.
pub fn apply(copy: &mut Document, changes: &[Change]) -> Vec<ObjectId> {
    let mut touched = Vec::new();
    for c in changes {
        match c {
            Change::Insert(o) => {
                touched.push(o.id);
                copy.insert(o.clone());
            }
            Change::SetProp {
                id,
                key,
                slot,
                value,
            } => {
                touched.push(*id);
                if let Some(o) = copy.get(*id).cloned() {
                    let mut o = o;
                    match value {
                        Some(v) => {
                            o.props.insert_raw(key, *slot, v.clone());
                        }
                        None => {
                            o.props.remove(key, *slot);
                        }
                    }
                    copy.insert(o);
                }
            }
            Change::Remove(id) => {
                copy.remove(*id);
            }
            Change::SetParent { id, parent } => {
                touched.push(*id);
                if let Some(mut o) = copy.get(*id).cloned() {
                    o.parent = *parent;
                    copy.insert(o);
                }
            }
        }
    }
    touched
}

/// The collisions `changes` would cause (P3D-037): applied to a copy, the items they insert
/// or move tested against the rest of their layout space.
pub fn check_changes(
    doc: &Document,
    changes: &[Change],
    bounds: &dyn Fn(&Object) -> Option<(Vec3, Vec3)>,
    with_clearances: bool,
) -> Vec<(ObjectId, ObjectId)> {
    let mut copy = doc.clone();
    let touched = apply(&mut copy, changes);
    let spaces: std::collections::BTreeSet<ObjectId> = touched
        .iter()
        .filter_map(|id| copy.get(*id))
        .filter_map(|o| p3::layout_space_of(&copy, o))
        .collect();
    spaces
        .into_iter()
        .flat_map(|s| collisions(&copy, s, bounds, with_clearances))
        .filter(|(a, b)| touched.contains(a) || touched.contains(b))
        .collect()
}

/// The items of layout space `space` that boxes `boxes`, mounted on `parent`, would collide
/// with (P3D-037: a preview shows it before anything is placed). Items below one of `without`
/// are not counted: they are the ones being moved.
pub fn hit_by(
    doc: &Document,
    space: ObjectId,
    parent: ObjectId,
    boxes: &[Obb],
    without: &[ObjectId],
    bounds: &dyn Fn(&Object) -> Option<(Vec3, Vec3)>,
    with_clearances: bool,
) -> Vec<ObjectId> {
    let mut new = Object::new(crate::function::CLASS);
    new.parent = Some(parent);
    let gone: std::collections::HashSet<ObjectId> =
        without.iter().flat_map(|id| doc.subtree(*id)).collect();
    p3::items_in(doc, space)
        .into_iter()
        .filter(|o| !gone.contains(&o.id) && !exempt(doc, &new, o))
        .filter(|o| {
            box_of(doc, o, bounds, with_clearances)
                .map(|b| b.shrunk(TOUCH))
                .is_some_and(|b| boxes.iter().any(|n| n.shrunk(TOUCH).overlaps(&b)))
        })
        .map(|o| o.id)
        .collect()
}

/// The check run's issues (ADR-0123, message 24001): every colliding pair of every layout
/// space once, sized from the items' stored dimensions.
pub fn collision_issues(ctx: &crate::check::CheckContext<'_>) -> Vec<crate::check::Issue> {
    let doc = ctx.doc;
    let name = |id: ObjectId| {
        doc.get(id)
            .map(|o| crate::devices3d::label(doc, o))
            .unwrap_or_default()
    };
    let bounds = |o: &Object| stored_bounds(doc, o);
    crate::layout_space::layout_spaces(doc)
        .into_iter()
        .flat_map(|s| collisions(doc, s.id, &bounds, false))
        .filter(|(a, _)| doc.get(*a).is_some_and(|o| ctx.in_scope(o)))
        .map(|(a, b)| {
            crate::check::Issue::new(
                a,
                crate::check::numbers::PLACEMENT_COLLISION,
                [name(a), name(b)],
            )
            .with([b])
        })
        .collect()
}

// --- Locked areas (P3D-020) ------------------------------------------------------------

/// A locked area of `w` × `h` at `(x, y)` on mounting surface `surface`.
pub fn locked_area(surface: &Object, x: f64, y: f64, w: f64, h: f64) -> Result<Object, String> {
    if lg::kind(surface) != Some(Kind::MountingSurface) {
        return Err("Draw locked areas on a mounting surface".into());
    }
    if w <= 0.0 || h <= 0.0 {
        return Err("A locked area needs a width and height".into());
    }
    let mut o = Object::new(LOCKED_CLASS);
    o.parent = Some(surface.id);
    o.props
        .insert_raw(LOCKED_KEY, 0, Value::Text(format!("{x},{y},{w},{h}")));
    Ok(o)
}

/// The rectangle of locked area `o` on its surface: position and size.
pub fn rect(o: &Object) -> Option<[f64; 4]> {
    let v: Vec<f64> = o
        .text(LOCKED_KEY)
        .split(',')
        .filter_map(|p| p.trim().parse().ok())
        .collect();
    <[f64; 4]>::try_from(v).ok()
}

/// Locked area `o` moved on its surface; nothing for other objects.
pub fn shift_area(o: &Object, dx: f64, dy: f64) -> Option<Change> {
    let [x, y, w, h] = rect(o)?;
    let text = format!("{},{},{w},{h}", x + dx, y + dy);
    Some(Change::set(o.id, LOCKED_KEY, Value::Text(text)))
}

/// The extent of locked area `o` on its surface.
pub fn area_limits(o: &Object) -> Option<lg::Limits> {
    let [x, y, w, h] = rect(o)?;
    Some(lg::Limits {
        min: (x, y),
        max: (x + w, y + h),
    })
}

/// The locked or restricted area of `surface` at `(x, y)`: the smallest where several are.
pub fn area_at(doc: &Document, surface: ObjectId, (x, y): (f64, f64)) -> Option<ObjectId> {
    let size = |[_, _, w, h]: [f64; 4]| w * h;
    doc.children(surface)
        .filter(|o| o.class == LOCKED_CLASS)
        .filter_map(|o| Some((o.id, rect(o)?)))
        .filter(|(_, [ax, ay, w, h])| (*ax..=ax + w).contains(&x) && (*ay..=ay + h).contains(&y))
        .min_by(|(_, a), (_, b)| size(*a).total_cmp(&size(*b)))
        .map(|(id, _)| id)
}

/// Change size (P3D-020): locked area `o` reaches over `to` on its surface.
pub fn resize_area(o: &Object, to: lg::Limits) -> Result<Change, String> {
    let (w, h) = to.size()?;
    let text = format!("{},{},{w},{h}", to.min.0, to.min.1);
    Ok(Change::set(o.id, LOCKED_KEY, Value::Text(text)))
}

/// Whether a rectangle at `(x, y)` of `w` × `h` on `surface` overlaps one of its locked
/// areas (P3D-020: such a placement is refused).
pub fn in_locked_area(
    doc: &Document,
    surface: ObjectId,
    (x, y): (f64, f64),
    (w, h): (f64, f64),
) -> bool {
    doc.children(surface)
        .filter(|o| o.class == LOCKED_CLASS && !crate::drilling::restricts_cutouts(o))
        .filter_map(rect)
        .any(|[lx, ly, lw, lh]| {
            x < lx + lw - TOUCH && lx < x + w - TOUCH && y < ly + lh - TOUCH && ly < y + h - TOUCH
        })
}

// --- Exchanges (P3D-042) ---------------------------------------------------------

/// The items on mounting surface `surface`: mounted on its item with their placement's
/// origin in the surface's plane.
pub fn items_on(doc: &Document, surface: &Object) -> Vec<ObjectId> {
    let Some(item) = surface.parent else {
        return Vec::new();
    };
    let s = p3::placement(surface);
    doc.children(item)
        .filter(|c| p3::is_item(c))
        .filter(|c| s.inverse().apply(p3::placement(c).translation).z.abs() < 0.5)
        .map(|c| c.id)
        .collect()
}

/// Exchange mounting surface (P3D-042): where the items on surfaces `a` and `b` stand once
/// swapped, each keeping its place relative to its surface: the superior item and the
/// placement on it.
pub fn exchanged(
    doc: &Document,
    a: ObjectId,
    b: ObjectId,
) -> Result<Vec<(ObjectId, ObjectId, Rigid)>, String> {
    let surface = |id: ObjectId| {
        let o = doc.get(id);
        o.filter(|o| lg::kind(o) == Some(Kind::MountingSurface))
    };
    let (Some(sa), Some(sb)) = (surface(a).filter(|_| a != b), surface(b)) else {
        return Err("Pick two mounting surfaces".into());
    };
    let mut out = Vec::new();
    for (from, to) in [(sa, sb), (sb, sa)] {
        let parent = to.parent.ok_or("Pick two mounting surfaces")?;
        for id in items_on(doc, from) {
            let o = doc.get(id).ok_or("the item no longer exists")?;
            // Of two surfaces in one plane it stands on one only.
            if crate::arrange3d::carrier(doc, o).is_none_or(|c| c.id != from.id) {
                continue;
            }
            if doc.subtree(id).contains(&to.id) {
                return Err("One of the mounting surfaces stands on the other".into());
            }
            let relative = p3::placement(from).inverse().then_inner(&p3::placement(o));
            out.push((id, parent, p3::placement(to).then_inner(&relative)));
        }
    }
    Ok(out)
}

/// The changes that swap what stands on surfaces `a` and `b`.
pub fn exchange_surfaces(doc: &Document, a: ObjectId, b: ObjectId) -> Result<Vec<Change>, String> {
    let mut changes = Vec::new();
    for (id, parent, at) in exchanged(doc, a, b)? {
        changes.push(Change::SetParent {
            id,
            parent: Some(parent),
        });
        changes.extend(p3::set_placement(id, &at));
    }
    Ok(changes)
}

/// The session `s` after `changes` would be refused for collisions: the first pair's text.
pub fn refusal(s: &Session, pairs: &[(ObjectId, ObjectId)]) -> Option<String> {
    let (a, b) = pairs.first()?;
    let name = |id: &ObjectId| {
        s.doc
            .get(*id)
            .map(|o| crate::devices3d::label(&s.doc, o))
            .unwrap_or_default()
    };
    Some(format!("{} collides with {}", name(a), name(b)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::devices3d::{self as d3, ToPlace};
    use crate::identifier::Block;
    use crate::layout_space;
    use crate::mechanics3d::{DistanceReference, LengthHandle, LengthKind};
    use crate::props::{PropertyRegistry, class};
    use seized_geom::model3d::Quat;

    fn store() -> impl FnMut(&seized_geom::model3d::Model) -> Result<String, String> {
        let mut n = 0;
        move |_m: &seized_geom::model3d::Model| {
            n += 1;
            Ok(format!("{n:064x}"))
        }
    }

    struct P {
        s: Session,
        root: ObjectId,
        space: ObjectId,
        panel: ObjectId,
        surface: ObjectId,
    }

    fn panel() -> P {
        let root = Object::new(class::PROJECT);
        let root_id = root.id;
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        s.commit_system("p", vec![Change::Insert(root)]).unwrap();
        let (space, c) = layout_space::create(&s.doc, root_id, "1", "").unwrap();
        s.commit("ls", vec![c]).unwrap();
        let (panel, c) = m3::mounting_panel(
            &s.doc,
            &[],
            space,
            &Rigid::IDENTITY,
            (600.0, 800.0, 3.0),
            &mut store(),
        )
        .unwrap();
        s.commit("panel", c).unwrap();
        let surface = lg::of_item(&s.doc, panel)
            .into_iter()
            .find(|o| lg::kind(o) == Some(Kind::MountingSurface))
            .unwrap()
            .id;
        P {
            s,
            root: root_id,
            space,
            panel,
            surface,
        }
    }

    fn device(p: &mut P, dt: &str, at: (f64, f64)) -> ObjectId {
        let mut f = Object::new(crate::function::CLASS);
        f.parent = Some(p.root);
        f.props
            .insert_raw(Block::Device.key(), 0, Value::Text(dt.into()));
        let fid = f.id;
        p.s.commit_system("f", vec![Change::Insert(f)]).unwrap();
        let (ids, c) = d3::place_devices(
            &p.s.doc,
            p.s.doc.get(p.surface).unwrap(),
            at,
            &[ToPlace {
                function: fid,
                size: (45.0, 90.0, 70.0),
                body: None,
                pattern: None,
            }],
            (0.0, DistanceReference::Edges),
            &mut store(),
        )
        .unwrap();
        p.s.commit("place", c).unwrap();
        ids[0]
    }

    #[test]
    fn a_rail_through_a_device_collides_and_the_check_run_reports_it() {
        // P3D-037 AC: the rail's changes collide with the device (both reported) and so
        // are refused; the check run reports the same pair.
        let mut p = panel();
        let dev = device(&mut p, "-K1", (200.0, 380.0));
        let (rail, c) = m3::length_item(
            p.s.doc.get(p.surface).unwrap(),
            LengthKind::MountingRail,
            (35.0, 7.5),
            ((0.0, 400.0), (500.0, 400.0)),
            LengthHandle::Center,
            &mut store(),
        )
        .unwrap();
        let bounds = |o: &Object| stored_bounds(&p.s.doc, o);
        let pairs = check_changes(&p.s.doc, &c, &bounds, false);
        assert_eq!(pairs.len(), 1);
        let (a, b) = pairs[0];
        assert!([a, b].contains(&dev) && [a, b].contains(&rail));
        assert!(
            refusal(&p.s, &[(dev, dev)])
                .unwrap()
                .contains("collides with")
        );
        // A rail clear of it does not collide; touching is no collision.
        let (_, c2) = m3::length_item(
            p.s.doc.get(p.surface).unwrap(),
            LengthKind::MountingRail,
            (35.0, 7.5),
            ((0.0, 600.0), (500.0, 600.0)),
            LengthHandle::Center,
            &mut store(),
        )
        .unwrap();
        assert!(check_changes(&p.s.doc, &c2, &bounds, false).is_empty());
        // Committed anyway, the check run finds the pair once.
        p.s.commit("rail", c).unwrap();
        let (completion, settings) = (
            crate::device_tag::Completion::default(),
            crate::settings::Settings::default(),
        );
        let ctx = crate::check::CheckContext {
            doc: &p.s.doc,
            completion: &completion,
            settings: &settings,
            pages: None,
            objects: None,
        };
        let found = collision_issues(&ctx);
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].number, crate::check::numbers::PLACEMENT_COLLISION);
        // Items on the panel do not collide with the panel they are mounted on.
        let bounds = |o: &Object| stored_bounds(&p.s.doc, o);
        assert!(
            collisions(&p.s.doc, p.space, &bounds, false)
                .iter()
                .all(|(a, b)| *a != p.panel && *b != p.panel)
        );
    }

    #[test]
    fn clearances_inflate_the_box_and_locked_areas_refuse_devices() {
        // P3D-038 AC; P3D-020 AC.
        let mut p = panel();
        let dev = device(&mut p, "-K1", (100.0, 100.0));
        let o = p.s.doc.get(dev).unwrap();
        let bounds = |o: &Object| stored_bounds(&p.s.doc, o);
        let plain = box_of(&p.s.doc, o, &bounds, true).unwrap();
        assert_eq!(plain.half, [22.5, 45.0, 35.0], "no part, no clearance");
        let surface = p.s.doc.get(p.surface).unwrap();
        let area = locked_area(surface, 300.0, 300.0, 100.0, 100.0).unwrap();
        p.s.commit("lock", vec![Change::Insert(area)]).unwrap();
        assert!(in_locked_area(
            &p.s.doc,
            p.surface,
            (280.0, 280.0),
            (45.0, 90.0)
        ));
        assert!(!in_locked_area(
            &p.s.doc,
            p.surface,
            (100.0, 280.0),
            (45.0, 90.0)
        ));
        assert!(
            !in_locked_area(&p.s.doc, p.surface, (255.0, 280.0), (45.0, 90.0)),
            "touching"
        );
        // Rotated boxes: a 45° box overlaps where its corner reaches.
        let a = Obb::new(&Rigid::IDENTITY, v3(0.0, 0.0, 0.0), v3(10.0, 10.0, 10.0));
        let turned = Rigid {
            translation: v3(18.0, 5.0, 5.0),
            rotation: Quat {
                w: (std::f64::consts::FRAC_PI_8).cos(),
                x: 0.0,
                y: 0.0,
                z: (std::f64::consts::FRAC_PI_8).sin(),
            },
        };
        let b = Obb::new(&turned, v3(-5.0, -5.0, -5.0), v3(5.0, 5.0, 5.0));
        assert!(!a.overlaps(&b));
        let closer = Obb::new(
            &Rigid {
                translation: v3(16.0, 5.0, 5.0),
                ..turned
            },
            v3(-5.0, -5.0, -5.0),
            v3(5.0, 5.0, 5.0),
        );
        assert!(a.overlaps(&closer));
    }

    #[test]
    fn a_wider_part_grows_the_cuboid_after_update() {
        // P3D-041 AC.
        let mut p = panel();
        let dev = device(&mut p, "-K1", (100.0, 100.0));
        let mut store_obj = Object::new(crate::parts::DATABASE_CLASS);
        store_obj.parent = Some(p.root);
        let sid = store_obj.id;
        p.s.commit_system("store", vec![Change::Insert(store_obj)])
            .unwrap();
        let (part, c) = crate::parts::new_part(&p.s.doc, sid, "WIDE", "").unwrap();
        p.s.commit_system("part", vec![c]).unwrap();
        p.s.commit_system(
            "dims",
            vec![
                Change::set(part, crate::part_data::WIDTH_KEY, Value::Dec(90.0)),
                Change::set(part, crate::part_data::HEIGHT_KEY, Value::Dec(90.0)),
                Change::set(part, "part.depth", Value::Dec(70.0)),
            ],
        )
        .unwrap();
        let refs = crate::part_reference::new_references(
            dev,
            &[crate::part_reference::Row::new("WIDE", "")],
        )
        .unwrap();
        p.s.commit_system("ref", refs).unwrap();
        let width = |s: &Session| stored_bounds(&s.doc, s.doc.get(dev).unwrap()).unwrap().1.x;
        assert_eq!(width(&p.s), 45.0);
        let update = |s: &Session, id: ObjectId| {
            let size = crate::devices3d::part_dimensions(&s.doc, id).unwrap();
            let to = ToPlace {
                function: id,
                size,
                body: None,
                pattern: None,
            };
            crate::devices3d::update_placement(&s.doc, id, &to, &mut store())
        };
        // What stands on it stays where it is.
        let front = crate::arrange3d::surfaces(&p.s.doc, dev)[0].clone();
        let at = lg::world(&p.s.doc, &front).translation;
        let top = p3::new_item(dev, "-K9", "", &p3::placement(&front), "");
        let top_id = top.id;
        p.s.commit("top", vec![Change::Insert(top)]).unwrap();
        let c = update(&p.s, dev).unwrap();
        p.s.commit_system("update", c).unwrap();
        let top = p.s.doc.get(top_id).unwrap();
        assert!((p3::world(&p.s.doc, top).translation - at).length() < 1e-9);
        assert_eq!(width(&p.s), 90.0);
    }

    #[test]
    fn two_panels_surfaces_swap_their_devices_and_legend_items_renumber() {
        // P3D-042 AC; P3D-043 AC.
        let mut p = panel();
        let (panel2, c) = m3::mounting_panel(
            &p.s.doc,
            &[],
            p.space,
            &Rigid {
                translation: v3(1000.0, 0.0, 0.0),
                rotation: Quat::IDENTITY,
            },
            (600.0, 800.0, 3.0),
            &mut store(),
        )
        .unwrap();
        p.s.commit("panel2", c).unwrap();
        let surface2 = lg::of_item(&p.s.doc, panel2)
            .into_iter()
            .find(|o| lg::kind(o) == Some(Kind::MountingSurface))
            .unwrap()
            .id;
        let dev = device(&mut p, "-K1", (100.0, 100.0));
        let before = p3::world(&p.s.doc, p.s.doc.get(dev).unwrap()).translation;
        let c = exchange_surfaces(&p.s.doc, p.surface, surface2).unwrap();
        p.s.commit("swap", c).unwrap();
        let o = p.s.doc.get(dev).unwrap();
        assert_eq!(o.parent, Some(panel2));
        let after = p3::world(&p.s.doc, o).translation;
        assert!(
            (after - before - v3(1000.0, 0.0, 0.0)).length() < 1e-9,
            "{after:?}"
        );
        // The device has a mounting surface on its front: not to be put on itself.
        let front = lg::of_item(&p.s.doc, dev)
            .into_iter()
            .find(|o| lg::kind(o) == Some(Kind::MountingSurface))
            .unwrap()
            .id;
        assert!(exchange_surfaces(&p.s.doc, surface2, front).is_err());
        assert!(exchange_surfaces(&p.s.doc, surface2, surface2).is_err());
        // Legend items from 10.
        let dev2 = device(&mut p, "-K2", (200.0, 100.0));
        p.s.commit(
            "legend",
            vec![
                Change::set(dev, LEGEND_KEY, Value::Text("1".into())),
                Change::set(dev2, LEGEND_KEY, Value::Text("2".into())),
            ],
        )
        .unwrap();
        // P3D-043: listed by legend item and numbered in that order.
        let listed = crate::report_panel::items_of_space(&p.s.doc, p.space);
        let ids: Vec<ObjectId> = listed.iter().map(|o| o.id).collect();
        assert_eq!(ids, [dev, dev2]);
        let n = crate::report_panel::Numbering {
            start: 10,
            increment: 10,
            ..Default::default()
        };
        let changes = crate::report_panel::number(&p.s.doc, &ids, &n);
        p.s.commit("renumber", changes).unwrap();
        let values: Vec<String> = [dev, dev2]
            .iter()
            .map(|i| p.s.doc.get(*i).unwrap().text(LEGEND_KEY).to_string())
            .collect();
        assert_eq!(values, ["10", "20"]);
        // Automatic: devices of one kind from the top down, then from the left.
        let n = crate::report_panel::Numbering {
            direction: crate::report_panel::NumberingDirection::Automatic,
            ..Default::default()
        };
        let order: Vec<ObjectId> = crate::report_panel::numbers(&p.s.doc, &[dev2, dev], &n)
            .into_iter()
            .map(|(id, _)| id)
            .collect();
        let at = |id| p3::world(&p.s.doc, p.s.doc.get(id).unwrap()).translation;
        assert!(
            (at(order[1]).z, -at(order[1]).x) < (at(order[0]).z, -at(order[0]).x),
            "{:?} before {:?}",
            at(order[0]),
            at(order[1])
        );
    }
}
