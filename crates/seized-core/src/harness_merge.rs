//! Merge control points (T14.23; spec HPRJ-077, HWS-010): what is chosen first goes onto what
//! is chosen second. Organizers share a point, trays meet in a junction, a clip or an inline
//! ribbon grouped pin holds a path, a bundle ends in a leading part, and a special component
//! parts the bundle it is put in; the bundle's two halves stay with it until it is taken out.

use seized_geom::view3d::{Vec3, v3};

use crate::command::{Change, apply_raw};
use crate::harness_doc as hd;
use crate::harness_organizers as ho;
use crate::harness_part_logic as lg;
use crate::harness_paths::{self as hpa, End, EndSide};
use crate::harness_pins as pn;
use crate::harness_trays as ct;
use crate::object::{Document, Object, ObjectId};
use crate::value::Value;

/// On a special component in a bundle: the bundle ends that stay with it, one
/// `bundle-id side` per line.
pub const JOINS_KEY: &str = "harness_placement.joins";

/// What was chosen.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Spot {
    /// A place on a path: the point of its own there, or a new one.
    Path { path: ObjectId, at: Vec3 },
    /// A placed part, and where it was clicked: of several ends the nearest is meant.
    Part { part: ObjectId, at: Option<Vec3> },
}

/// One of a path's points: an end, or a control point.
enum Point {
    End(EndSide, Vec3),
    Inner(ObjectId, Vec3),
}

impl Point {
    fn at(&self) -> Vec3 {
        match self {
            Point::End(_, p) | Point::Inner(_, p) => *p,
        }
    }
}

fn array(p: Vec3) -> [f64; 3] {
    [p.x, p.y, p.z]
}

/// How part `o` takes a path.
enum Holds {
    /// It is put on a point of the path, or the point on it: a clip, an inline ribbon grouped
    /// pin.
    Point(Vec3),
    /// It ends the path at one of these places.
    Ends(Vec<Vec3>),
    /// It parts the bundle.
    Parts(Vec3),
}

fn holds(doc: &Document, o: &Object) -> Result<Holds, String> {
    let refused = || format!("{} takes no path", o.text(hd::NAME_KEY));
    if let Some((_, [x, y, z])) = lg::placed_clip_points(doc, o).into_iter().next() {
        return Ok(Holds::Point(v3(x, y, z)));
    }
    let kind = hd::item_type(o).ok_or_else(refused)?;
    let [x, y, z] = hd::position(o);
    if kind.is_special_component() {
        return Ok(Holds::Parts(v3(x, y, z)));
    }
    let ends: Vec<Vec3> = crate::harness_leading::ways(doc, o)
        .iter()
        .flat_map(|w| [w.first().copied(), w.last().copied()])
        .flatten()
        .collect();
    if !ends.is_empty() {
        return Ok(Holds::Ends(ends));
    }
    let part = crate::part_reference::stored(doc, o.text(hd::PART_KEY), o.text(hd::VARIANT_KEY));
    part.and_then(|p| {
        let flag = |g: &&Object| g.get(pn::INLINE_KEY).and_then(Value::as_bool) == Some(true);
        let group = doc.children(p.id).find(flag)?;
        hpa::end_position(
            doc,
            End::Pin {
                placement: o.id,
                pin: group.id,
            },
        )
    })
    .map(|[x, y, z]| Holds::Point(v3(x, y, z)))
    .ok_or_else(refused)
}

/// The point of path `id` at `at`, made where it has none there; `doc` takes the change too.
fn point(
    doc: &mut Document,
    id: ObjectId,
    at: Vec3,
    out: &mut Vec<Change>,
) -> Result<Point, String> {
    let o = doc
        .get(id)
        .filter(|o| o.class == hd::PATH_CLASS)
        .ok_or("Choose a path")?;
    let tol = o
        .parent
        .map_or(1e-6, |d| crate::harness_routing::threshold(doc, d));
    let points = hpa::points(doc, o);
    let near = points
        .iter()
        .enumerate()
        .map(|(k, p)| (k, (p.at - at).length()))
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .filter(|(_, d)| *d <= tol);
    if let Some((k, _)) = near {
        let p = points[k].at;
        return Ok(match k {
            0 => Point::End(EndSide::A, p),
            k if k + 1 == points.len() => Point::End(EndSide::B, p),
            k => Point::Inner(hpa::control_points(doc, id)[k - 1].id, p),
        });
    }
    let made = hpa::add_control_point(doc, o, array(at));
    let cp = made.iter().find_map(|c| match c {
        Change::Insert(o) if o.class == hpa::CONTROL_POINT_CLASS => Some(o.id),
        _ => None,
    });
    let cp = cp.ok_or("No control point was made")?;
    apply_raw(doc, made.clone());
    out.extend(made);
    Ok(Point::Inner(cp, at))
}

/// Point `p` of path `id` moved to `to`.
fn moved(doc: &Document, id: ObjectId, p: &Point, to: Vec3) -> Result<Vec<Change>, String> {
    match p {
        Point::Inner(cp, _) => Ok(hpa::CP_POSITION_KEYS
            .iter()
            .zip(array(to))
            .map(|(k, v)| Change::set(*cp, k, Value::Dec(v)))
            .collect()),
        Point::End(side, _) => {
            let o = doc.get(id).ok_or("No such path")?;
            if !matches!(hpa::end(o, *side), End::Free(_)) {
                return Err("An end on a pin does not move".into());
            }
            Ok(hpa::end_changes(id, *side, End::Free(array(to))))
        }
    }
}

fn carried(o: &Object, from: Vec3, to: Vec3) -> Vec<Change> {
    let by = to - from;
    hd::TRANSFORM_KEYS[..3]
        .iter()
        .zip(hd::position(o))
        .zip(array(by))
        .map(|((k, was), by)| Change::set(o.id, k, Value::Dec(was + by)))
        .collect()
}

/// Merge control points: `first` goes onto `second`.
pub fn merge(
    doc: &Document,
    document: ObjectId,
    first: Spot,
    second: Spot,
) -> Result<Vec<Change>, String> {
    let mut work = doc.clone();
    let mut out = Vec::new();
    match (first, second) {
        (Spot::Path { path: a, .. }, Spot::Path { path: b, .. }) if a == b => {
            Err("Choose points of two organizers".into())
        }
        (Spot::Path { path: a, at: pa }, Spot::Path { path: b, at: pb }) => {
            let tray = |id| doc.get(id).is_some_and(ct::is_tray);
            if tray(a) != tray(b) {
                return Err("A cable tray joins only cable trays".into());
            }
            let from = point(&mut work, a, pa, &mut out)?;
            let to = point(&mut work, b, pb, &mut out)?;
            let shared = || {
                let points = ho::shared_points(&work, document);
                points.iter().any(|p| (*p - to.at()).length() < 1e-6)
            };
            let inner = matches!((&from, &to), (Point::Inner(..), Point::Inner(..)));
            if inner && !tray(a) && !shared() {
                return Err("An inner point merges only with an end or a shared point".into());
            }
            if tray(a) {
                // Of two trays the second comes to the first.
                out.extend(ct::join(&work, document, (a, from.at()), (b, to.at()))?);
            } else {
                out.extend(moved(&work, a, &from, to.at())?);
            }
            Ok(out)
        }
        (Spot::Path { path, at }, Spot::Part { part, at: near }) => {
            let o = doc.get(part).ok_or("No such part")?;
            let p = point(&mut work, path, at, &mut out)?;
            match holds(doc, o)? {
                Holds::Point(to) => out.extend(moved(&work, path, &p, to)?),
                Holds::Ends(ends) => {
                    if matches!(p, Point::Inner(..)) {
                        return Err("Choose an end of the path".into());
                    }
                    let near = near.unwrap_or(at);
                    let far = |e: &&Vec3| (**e - near).length();
                    let to = ends.iter().min_by(|a, b| far(a).total_cmp(&far(b)));
                    out.extend(moved(&work, path, &p, *to.expect("an end"))?);
                }
                Holds::Parts(to) => {
                    let cs = moved(&work, path, &p, to)?;
                    apply_raw(&mut work, cs.clone());
                    out.extend(cs);
                    out.extend(put_in(&work, document, part, path, &p)?);
                }
            }
            Ok(out)
        }
        (Spot::Part { part, .. }, Spot::Path { path, at }) => {
            let o = doc.get(part).ok_or("No such part")?;
            let p = point(&mut work, path, at, &mut out)?;
            match holds(doc, o)? {
                Holds::Point(from) => out.extend(carried(o, from, p.at())),
                Holds::Ends(ends) => {
                    let far = |e: &&Vec3| (**e - p.at()).length();
                    let from = ends.iter().min_by(|a, b| far(a).total_cmp(&far(b)));
                    out.extend(carried(o, *from.expect("an end"), p.at()));
                }
                Holds::Parts(from) => {
                    out.extend(carried(o, from, p.at()));
                    out.extend(put_in(&work, document, part, path, &p)?);
                }
            }
            Ok(out)
        }
        (Spot::Part { .. }, Spot::Part { .. }) => Err("Choose a point of a path".into()),
    }
}

/// The control point of path `path` at `at`, made where it has none there yet.
pub fn control_point(
    doc: &Document,
    path: ObjectId,
    at: Vec3,
) -> Result<(ObjectId, Vec<Change>), String> {
    let mut out = Vec::new();
    match point(&mut doc.clone(), path, at, &mut out)? {
        Point::Inner(cp, _) => Ok((cp, out)),
        Point::End(..) => Err("Click between the ends of the path".into()),
    }
}

/// Split (HPRJ-076, HWS-026): bundle or cable tray `path` at `at`. Returns the new one.
pub fn split(
    doc: &Document,
    document: ObjectId,
    path: ObjectId,
    at: Vec3,
) -> Result<(ObjectId, Vec<Change>), String> {
    let (cp, mut out) = control_point(doc, path, at)?;
    let mut work = doc.clone();
    apply_raw(&mut work, out.clone());
    let (new, cs) = if work.get(path).is_some_and(ct::is_tray) {
        ct::split(&work, document, path, cp)?
    } else {
        ho::split(&work, document, path, cp)?
    };
    out.extend(cs);
    Ok((new, out))
}

/// Merge bundles (HPRJ-076): the two bundles that end at `at` become the first of them.
pub fn merge_bundles(
    doc: &Document,
    document: ObjectId,
    at: Vec3,
) -> Result<(ObjectId, Vec<Change>), String> {
    let tol = crate::harness_routing::threshold(doc, document);
    let ends_there = |o: &&Object| {
        let points = hpa::points(doc, o);
        let ends = [points.first(), points.last()];
        let there = ends.iter().flatten().any(|p| (p.at - at).length() <= tol);
        o.class == hd::PATH_CLASS && o.text(hd::PATH_KIND_KEY) == "bundle" && there
    };
    let there: Vec<ObjectId> = doc
        .children(document)
        .filter(ends_there)
        .map(|o| o.id)
        .collect();
    match there[..] {
        [a, b] => Ok((a, ho::merge(doc, document, a, b)?)),
        _ => Err("Click a point where two bundles meet, and no more".into()),
    }
}

/// Special component `part` at point `p` of path `path`: a bundle is parted there, any other
/// path keeps the point the component sits on.
fn put_in(
    doc: &Document,
    document: ObjectId,
    part: ObjectId,
    path: ObjectId,
    p: &Point,
) -> Result<Vec<Change>, String> {
    let kind = doc.get(path).map_or("", |o| o.text(hd::PATH_KIND_KEY));
    let joins = |list: &[(ObjectId, &str)]| {
        let lines: Vec<String> = list.iter().map(|(b, s)| format!("{} {s}", b.0)).collect();
        Change::set(part, JOINS_KEY, Value::Text(lines.join("\n")))
    };
    match p {
        Point::Inner(cp, _) if kind == "bundle" => {
            let (new, mut out) = ho::split(doc, document, path, *cp)?;
            out.push(joins(&[(path, "b"), (new, "a")]));
            Ok(out)
        }
        Point::Inner(cp, _) => Ok(vec![Change::set(
            part,
            crate::harness_path_parts::ON_POINT_KEY,
            Value::Text(cp.0.to_string()),
        )]),
        Point::End(side, _) if kind == "bundle" => {
            let side = if *side == EndSide::A { "a" } else { "b" };
            Ok(vec![joins(&[(path, side)])])
        }
        Point::End(..) => Err("Connect the wire or cable to the component's pins".into()),
    }
}

/// The bundle ends that stay with special component `o`.
pub fn joins(o: &Object) -> Vec<(ObjectId, EndSide)> {
    o.text(JOINS_KEY)
        .lines()
        .filter_map(|l| {
            let (id, side) = l.split_once(' ')?;
            let side = match side {
                "a" => EndSide::A,
                _ => EndSide::B,
            };
            Some((ObjectId::parse(id)?, side))
        })
        .collect()
}

/// Special component `o` out of the bundle it parts (HWS-008): the halves are one bundle
/// again, a control point where it was.
pub(crate) fn taken_out(doc: &Document, document: ObjectId, o: &Object) -> Vec<Change> {
    let mut out = vec![Change::set(o.id, JOINS_KEY, Value::Text(String::new()))];
    if let [(a, _), (b, _)] = joins(o)[..] {
        // Halves that no longer meet stay as they are.
        out.extend(ho::merge(doc, document, a, b).unwrap_or_default());
    }
    out
}

/// What has to move with special components in bundles from `before` to `after`: the
/// component and the ends it holds stay together, whichever of them was moved.
pub(crate) fn follow(before: &Document, after: &Document) -> Vec<Change> {
    let mut out = Vec::new();
    for o in after.of_class(hd::PLACEMENT_CLASS) {
        let held = joins(o);
        let was = before.get(o.id).filter(|_| !held.is_empty());
        let on = crate::harness_path_parts::on_point(o);
        if let Some(cp) = on.and_then(|c| after.get(c)) {
            // On a control point: that moves with the component, or the component with it.
            let at = |c: &Object| hpa::CP_POSITION_KEYS.map(|k| c.get(k).and_then(Value::as_dec));
            let now = at(cp).map(|v| v.unwrap_or(0.0));
            let gone = |d: &Document| d.get(o.id).map(hd::position);
            if hd::position(o) != now {
                let point_moved = before.get(cp.id).is_some_and(|c| at(c) != at(cp));
                if point_moved || gone(before) == gone(after) {
                    let place = hd::TRANSFORM_KEYS[..3].iter().zip(now);
                    out.extend(place.map(|(k, v)| Change::set(o.id, k, Value::Dec(v))));
                } else {
                    let place = hpa::CP_POSITION_KEYS.iter().zip(hd::position(o));
                    out.extend(place.map(|(k, v)| Change::set(cp.id, k, Value::Dec(v))));
                }
            }
            continue;
        }
        let Some(was) = was.map(hd::position) else {
            continue;
        };
        let now = hd::position(o);
        let end = |(b, side): &(ObjectId, EndSide)| match hpa::end(after.get(*b)?, *side) {
            End::Free(p) => Some(p),
            _ => None,
        };
        let far = |p: [f64; 3]| (0..3).any(|k| (p[k] - was[k]).abs() > 1e-6);
        let to = if far(now) {
            now
        } else {
            match held.iter().filter_map(end).find(|p| far(*p)) {
                Some(p) => p,
                None => continue,
            }
        };
        let place = hd::TRANSFORM_KEYS[..3].iter().zip(to);
        out.extend(place.map(|(k, v)| Change::set(o.id, k, Value::Dec(v))));
        for h in &held {
            if end(h).is_some_and(|p| p != to) {
                out.extend(hpa::end_changes(h.0, h.1, End::Free(to)));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::harness_leading::tests::{fixture, path, placed};
    use crate::harness_library::ItemType;
    use crate::harness_paths::PathKind;

    fn on(path: ObjectId, at: [f64; 3]) -> Spot {
        Spot::Path {
            path,
            at: v3(at[0], at[1], at[2]),
        }
    }

    fn the(part: ObjectId) -> Spot {
        Spot::Part { part, at: None }
    }

    fn points(doc: &Document, id: ObjectId) -> Vec<[f64; 3]> {
        let o = doc.get(id).unwrap();
        hpa::points(doc, o).iter().map(|p| array(p.at)).collect()
    }

    /// Commits as the program does.
    fn commit(doc: &mut Document, cs: Vec<Change>) {
        let cs = crate::harness_follow::settled(doc, cs);
        apply_raw(doc, cs);
    }

    #[test]
    fn clips_hold_bundles_and_leading_parts_end_them() {
        let (mut doc, d) = fixture();
        let b = path(
            &mut doc,
            d,
            PathKind::Bundle,
            &[[0.0; 3], [300.0, 0.0, 0.0]],
        );
        let clip = placed(&mut doc, d, "CLIP", ItemType::Clip, [100.0, 50.0, 0.0]);
        // HWS-010: the bundle to the clip, at a place that had no point yet.
        let cs = merge(&doc, d, on(b, [100.0, 0.0, 0.0]), the(clip)).unwrap();
        commit(&mut doc, cs);
        assert_eq!(points(&doc, b)[1], [100.0, 50.0, 10.0]);
        // The clip to the bundle.
        let cs = merge(&doc, d, the(clip), on(b, [300.0, 0.0, 0.0])).unwrap();
        commit(&mut doc, cs);
        assert_eq!(hd::position(doc.get(clip).unwrap()), [300.0, 0.0, -10.0]);
        // A bundle's end to the nearer end of a leading part; not an inner point.
        let lead = placed(
            &mut doc,
            d,
            "LEAD",
            ItemType::LeadingPart,
            [350.0, 0.0, 0.0],
        );
        let cs = merge(&doc, d, on(b, [300.0, 0.0, 0.0]), the(lead)).unwrap();
        commit(&mut doc, cs);
        assert_eq!(points(&doc, b)[2], [350.0, 0.0, 0.0]);
        assert!(merge(&doc, d, on(b, [100.0, 50.0, 10.0]), the(lead)).is_err());
        assert!(merge(&doc, d, the(lead), the(clip)).is_err());
    }

    #[test]
    fn a_special_component_parts_its_bundle_until_it_is_taken_out() {
        let (mut doc, d) = fixture();
        let b = path(
            &mut doc,
            d,
            PathKind::Bundle,
            &[[0.0; 3], [300.0, 0.0, 0.0]],
        );
        let w = path(
            &mut doc,
            d,
            PathKind::Bundle,
            &[[0.0; 3], [300.0, 0.0, 0.0]],
        );
        let whole = crate::harness_routing::Segment {
            organizer: b,
            index: 0,
        };
        apply_raw(
            &mut doc,
            vec![crate::harness_routing::set_routed(w, &[whole])],
        );
        let fuse = placed(&mut doc, d, "FUSE", ItemType::Fuse, [120.0, 30.0, 0.0]);
        let cs = merge(&doc, d, on(b, [120.0, 0.0, 0.0]), the(fuse)).unwrap();
        commit(&mut doc, cs);
        let held = joins(doc.get(fuse).unwrap());
        assert_eq!(held.len(), 2);
        assert_eq!(points(&doc, b), [[0.0; 3], [120.0, 30.0, 0.0]]);
        assert_eq!(crate::harness_routing::routed(doc.get(w).unwrap()).len(), 2);
        // Moved, it takes both halves along; a half dragged takes it and the other.
        let up = Change::set(fuse, hd::TRANSFORM_KEYS[1], Value::Dec(60.0));
        commit(&mut doc, vec![up]);
        assert_eq!(points(&doc, held[1].0)[0], [120.0, 60.0, 0.0]);
        let cs = hpa::end_changes(b, EndSide::B, End::Free([140.0, 0.0, 0.0]));
        commit(&mut doc, cs);
        assert_eq!(hd::position(doc.get(fuse).unwrap()), [140.0, 0.0, 0.0]);
        assert_eq!(points(&doc, held[1].0)[0], [140.0, 0.0, 0.0]);
        // HWS-008: out again, only a control point is left.
        let cs = crate::harness_path_parts::remove_from_path(&doc, fuse, [0.0, 99.0, 0.0]).unwrap();
        commit(&mut doc, cs);
        assert!(doc.get(held[1].0).is_none());
        assert_eq!(
            points(&doc, b),
            [[0.0; 3], [140.0, 0.0, 0.0], [300.0, 0.0, 0.0]]
        );
        assert_eq!(hd::position(doc.get(fuse).unwrap()), [0.0, 99.0, 0.0]);
    }

    #[test]
    fn organizers_share_points_and_trays_meet_in_junctions() {
        let (mut doc, d) = fixture();
        let a = path(
            &mut doc,
            d,
            PathKind::Bundle,
            &[[0.0; 3], [200.0, 0.0, 0.0]],
        );
        let b = path(
            &mut doc,
            d,
            PathKind::Bundle,
            &[[100.0, 90.0, 0.0], [100.0, 50.0, 0.0]],
        );
        // HPRJ-077 AC: an end onto a place within the other, which has a point there then.
        let cs = merge(&doc, d, on(b, [100.0, 50.0, 0.0]), on(a, [100.0, 0.0, 0.0])).unwrap();
        commit(&mut doc, cs);
        assert_eq!(ho::shared_points(&doc, d), [v3(100.0, 0.0, 0.0)]);
        // Two inner points share nothing.
        let inner = merge(&doc, d, on(a, [50.0, 0.0, 0.0]), on(b, [100.0, 40.0, 0.0]));
        assert!(inner.is_err());
        let mut tray = |from: [f64; 3], to: [f64; 3]| {
            let (id, cs) = ct::place(&doc, d, ct::Tray::default(), &[from, to]).unwrap();
            apply_raw(&mut doc, cs);
            id
        };
        let t1 = tray([0.0, 200.0, 0.0], [400.0, 200.0, 0.0]);
        let t2 = tray([200.0, 400.0, 0.0], [200.0, 230.0, 0.0]);
        let cs = merge(
            &doc,
            d,
            on(t1, [200.0, 200.0, 0.0]),
            on(t2, [200.0, 230.0, 0.0]),
        )
        .unwrap();
        commit(&mut doc, cs);
        let j: Vec<&Object> = doc.of_class(ct::JUNCTION_CLASS).collect();
        assert_eq!(j.len(), 1);
        assert_eq!(ct::junction_trays(j[0]).len(), 3);
        assert_eq!(points(&doc, t2)[1], [200.0, 200.0, 0.0]);
        assert!(merge(&doc, d, on(t1, [0.0, 200.0, 0.0]), on(a, [0.0; 3])).is_err());
    }
}
