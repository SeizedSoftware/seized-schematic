//! A cable's ends branched (HWS-003, HWS-005, HWS-006): level by level its content goes from
//! where the level above it ends to pins of its own, along control points of its own. A level
//! takes everything in it along; what is taken to a grouped or connection pin is assigned to
//! its virtual pins in the connections editor.

use crate::command::Change;
use crate::harness_cable::{self as hc, Node};
use crate::harness_cable_map as cm;
use crate::harness_cable_place as cp;
use crate::harness_course as course;
use crate::harness_doc as hd;
use crate::harness_paths::{self as hpa, End, EndSide, PathKind};
use crate::harness_pins as pn;
use crate::harness_ribbon as rb;
use crate::harness_routing as hr;
use crate::object::{Document, Object, ObjectId};
use crate::value::Value;

/// One end of a cable's level, to be connected.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Level {
    pub path: ObjectId,
    pub side: EndSide,
}

/// The level path `o` lies in: the cable itself for what is directly in it.
pub fn above(doc: &Document, o: &Object) -> Option<ObjectId> {
    let cable = cp::cable_of(o)?;
    hr::routed(o)
        .last()
        .map(|s| s.organizer)
        .filter(|p| *p != o.id && doc.get(*p).and_then(cp::cable_of) == Some(cable))
}

/// Everything in level `level` of `document`, down to the wires.
pub fn within(doc: &Document, document: ObjectId, level: ObjectId) -> Vec<ObjectId> {
    let mut out = vec![level];
    let mut k = 0;
    while let Some(id) = out.get(k).copied() {
        let next: Vec<ObjectId> = hr::content(doc, document, id)
            .into_iter()
            .filter(|c| !out.contains(c))
            .filter(|c| doc.get(*c).and_then(|c| above(doc, c)) == Some(id))
            .collect();
        out.extend(next);
        k += 1;
    }
    out.remove(0);
    out
}

/// Whether end `side` of the cable `o` belongs to is one of an object the part maps there:
/// such an end cannot be branched (HWS-003).
pub fn mapped(doc: &Document, o: &Object, side: EndSide) -> bool {
    cp::cable_of(o)
        .and_then(|c| doc.get(c))
        .and_then(|c| {
            crate::part_reference::stored(doc, c.text(hpa::PART_KEY), c.text(hpa::VARIANT_KEY))
        })
        .is_some_and(|part| cm::end_object(part, side).is_some())
}

/// The ends of cable `cable` still to be connected, the outer levels first and end A before
/// end B: what hangs free where the level above it ends. Latent wires and shields that do not
/// conduct are connected to nothing, the end of a level that was taken somewhere is done.
pub fn open_ends(doc: &Document, document: ObjectId, cable: ObjectId) -> Vec<Level> {
    let mut out = Vec::new();
    // HWS-005: a ribbon cable is taken along whole, and so is each of its branches.
    if doc.get(cable).is_some_and(|c| rb::is_ribbon(doc, c)) {
        let free = |id: ObjectId, side| {
            let o = doc.get(id)?;
            let open = matches!(hpa::end(o, side), End::Free(_)) && !mapped(doc, o, side);
            open.then_some(Level { path: id, side })
        };
        out.extend([EndSide::A, EndSide::B].map(|side| free(cable, side)));
        out.extend(rb::branches(doc, document, cable).map(|b| free(b, EndSide::B)));
        return out.into_iter().flatten().collect();
    }
    let mut out = Vec::new();
    for side in [EndSide::A, EndSide::B] {
        let mut from = vec![cable];
        while !from.is_empty() {
            let mut next = Vec::new();
            for level in from {
                for id in within(doc, document, level) {
                    let Some(o) = doc.get(id).filter(|o| above(doc, o) == Some(level)) else {
                        continue;
                    };
                    if !matches!(hpa::end(o, side), End::Free(_)) {
                        continue;
                    }
                    if !cp::latent(o) && cp::can_connect(doc, o) && !mapped(doc, o, side) {
                        out.push(Level { path: id, side });
                    }
                    next.push(id);
                }
            }
            from = next;
        }
    }
    out
}

/// Where `level` leaves the level above it.
pub fn start(doc: &Document, level: Level) -> Option<[f64; 3]> {
    let o = doc.get(level.path)?;
    let from = match above(doc, o) {
        Some(up) => hpa::end(doc.get(up)?, level.side),
        // A cable, or a branch of one, goes on from where it ends.
        None => hpa::end(o, level.side),
    };
    hpa::end_position(doc, from)
}

fn insulator(doc: &Document, o: &Object) -> bool {
    let kind = ObjectId::parse(o.text(cp::NODE_KEY))
        .and_then(|n| doc.get(n))
        .and_then(hc::node_kind);
    matches!(kind, Some(Node::Insulator | Node::Twisted))
        || o.text(hd::PATH_KIND_KEY) == PathKind::Cable.key()
}

/// Takes `level` along `points` to `end`, a pin, an auxiliary pin or a free place, with
/// everything in it. An insulator or a twisted group goes to grouped and connection pins
/// only, a shield that does not conduct to none.
pub fn connect(
    doc: &Document,
    document: ObjectId,
    level: Level,
    points: &[[f64; 3]],
    end: End,
) -> Result<Vec<Change>, String> {
    let Level { path, side } = level;
    let o = doc.get(path).ok_or("No such level")?;
    let cable = cp::cable_of(o).ok_or("This is no cable")?;
    if mapped(doc, o, side) {
        return Err("The cable has a mapped object here: this end cannot be branched".into());
    }
    let free = matches!(end, End::Free(_));
    let gathers = match end {
        End::Pin { pin, .. } => {
            let p = doc.get(pin).ok_or("No such pin")?;
            let k = pn::kind(p);
            if doc.get(cable).is_some_and(|c| rb::is_ribbon(doc, c)) && !rb::takes(doc, pin) {
                return Err("A ribbon cable goes onto a ribbon grouped pin".into());
            }
            k.is_container() || k == pn::PinKind::Connection
        }
        _ => false,
    };
    if !free && !cp::can_connect(doc, o) {
        return Err(crate::harness_connections::NON_CONDUCTIVE.into());
    }
    let conductor = cp::conductor(doc, o);
    if !free && !gathers && insulator(doc, o) && !conductor {
        return Err("This level goes onto a grouped or a connection pin".into());
    }
    if above(doc, o).is_none() {
        return whole(doc, document, o, side, points, end);
    }
    let last = hpa::end_position(doc, end).ok_or("The end has no place")?;
    let mut out = lead(doc, o, side, points);
    out.extend(hpa::end_changes(path, side, end));
    for id in within(doc, document, path) {
        let Some(c) = doc.get(id) else { continue };
        let there = gathers && cp::can_connect(doc, c) && !cp::latent(c);
        let to = if there { end } else { End::Free(last) };
        out.extend(hpa::end_changes(id, side, to));
        // What was laid from here before starts over from the new end.
        out.extend(lead(doc, c, side, &[]));
    }
    Ok(out)
}

/// Takes the cable `o`, or a branch of one, on from its end `side` along `points` to `end`,
/// with all that is in it.
fn whole(
    doc: &Document,
    document: ObjectId,
    o: &Object,
    side: EndSide,
    points: &[[f64; 3]],
    end: End,
) -> Result<Vec<Change>, String> {
    let last = hpa::end_position(doc, end).ok_or("The end has no place")?;
    let old = hpa::control_points(doc, o.id);
    let from = hpa::end_position(doc, hpa::end(o, side)).ok_or("The end has no place")?;
    // Where it ended it now bends, unless a branch only begins there.
    let begins = hpa::end(o, side) == hpa::end(o, side.other());
    let mut way: Vec<[f64; 3]> = if begins { Vec::new() } else { vec![from] };
    way.extend(points);
    let mut out = Vec::new();
    if side == EndSide::A {
        way.reverse();
        for (n, c) in old.iter().enumerate() {
            let order = Value::Int((way.len() + n) as i64);
            out.push(Change::set(c.id, hpa::CP_ORDER_KEY, order));
        }
    }
    let first = if side == EndSide::A { 0 } else { old.len() };
    for (n, p) in way.iter().enumerate() {
        out.push(Change::Insert(hpa::control_point(o.id, first + n, *p)));
    }
    for id in hr::content(doc, document, o.id) {
        let Some(c) = doc.get(id) else { continue };
        let mut route = hr::routed(c);
        let ends_here = |s: &hr::Segment| {
            s.organizer == o.id
                && (side == EndSide::A && s.index == 0
                    || side == EndSide::B && s.index == old.len())
        };
        let Some(at) = route.iter().position(ends_here) else {
            continue;
        };
        if side == EndSide::A {
            for s in route.iter_mut().filter(|s| s.organizer == o.id) {
                s.index += way.len();
            }
        }
        let more = (0..way.len()).map(|k| hr::Segment {
            organizer: o.id,
            index: first + k + usize::from(side == EndSide::B),
        });
        let at = if side == EndSide::A { at } else { at + 1 };
        route.splice(at..at, more);
        out.push(hr::set_routed(id, &route));
        if matches!(end, End::Free(_)) {
            out.extend(hpa::end_changes(id, side, End::Free(last)));
        }
    }
    match end {
        End::Pin { placement, pin } => {
            out.extend(cp::attach(doc, document, o.id, side, placement, pin)?);
        }
        _ => out.extend(hpa::end_changes(o.id, side, end)),
    }
    Ok(out)
}

/// The changes giving routed path `o` the control points `points` of its own at end `side`,
/// outwards, in the place of those it has there.
fn lead(doc: &Document, o: &Object, side: EndSide, points: &[[f64; 3]]) -> Vec<Change> {
    let old = hpa::control_points(doc, o.id);
    let before = o
        .get(course::LEAD_KEY)
        .and_then(Value::as_int)
        .map_or(0, |n| (n.max(0) as usize).min(old.len()));
    // Points it was drawn with before it was routed mean nothing beside its organizers.
    let kept: &[&Object] = match (o.get(course::LEAD_KEY).is_some(), side) {
        (false, _) => &[],
        (true, EndSide::A) => &old[before..],
        (true, EndSide::B) => &old[..before],
    };
    if points.is_empty() && kept.len() == old.len() {
        return Vec::new();
    }
    let mut out: Vec<Change> = old
        .iter()
        .filter(|c| !kept.iter().any(|k| k.id == c.id))
        .map(|c| Change::Remove(c.id))
        .collect();
    let (first, own) = match side {
        EndSide::A => (points.len(), 0),
        EndSide::B => (0, kept.len()),
    };
    for (n, c) in kept.iter().enumerate() {
        let order = Value::Int((first + n) as i64);
        out.push(Change::set(c.id, hpa::CP_ORDER_KEY, order));
    }
    for (n, p) in points.iter().enumerate() {
        // Laid outwards from the cable, stored from end A to end B.
        let k = match side {
            EndSide::A => points.len() - 1 - n,
            EndSide::B => own + n,
        };
        out.push(Change::Insert(hpa::control_point(o.id, k, *p)));
    }
    let count = match side {
        EndSide::A => points.len(),
        EndSide::B => kept.len(),
    };
    out.push(Change::set(
        o.id,
        course::LEAD_KEY,
        Value::Int(count as i64),
    ));
    out
}

/// The parts cable `cable` has wires on whose virtual pins are still to be assigned: the
/// Assign wires to pins dialog opens for them (HWS-003).
pub fn to_assign(doc: &Document, document: ObjectId, cable: ObjectId) -> Vec<ObjectId> {
    let mut out = Vec::new();
    for c in cp::content(doc, document, cable) {
        if !cp::conductor(doc, c) || cp::latent(c) {
            continue;
        }
        for side in [EndSide::A, EndSide::B] {
            if let End::Pin { placement, pin } = hpa::end(c, side)
                && doc.get(pin).is_some_and(|p| pn::kind(p).is_container())
                && !out.contains(&placement)
            {
                out.push(placement);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::apply_raw;
    use crate::harness_cable_place::tests::{fixture, placed};

    #[test]
    fn a_pair_leaves_the_jacket_and_its_wires_leave_the_pair() {
        let (mut doc, document, x1, group) = fixture();
        let cable = placed(&mut doc, document);
        let by = |doc: &Document, n: &str| {
            let all = cp::content(doc, document, cable);
            let o = all.into_iter().find(|o| o.text(hd::NAME_KEY) == n);
            o.unwrap().id
        };
        let (pair, a, b, s) = (
            by(&doc, "Pair"),
            by(&doc, "a"),
            by(&doc, "b"),
            by(&doc, "S"),
        );
        // The pair before what is in it; the shield does not conduct and is not asked for.
        let paths = |doc: &Document, side| -> Vec<ObjectId> {
            let all = open_ends(doc, document, cable);
            all.iter()
                .filter(|l| l.side == side)
                .map(|l| l.path)
                .collect()
        };
        assert_eq!(paths(&doc, EndSide::B)[0], pair);
        let mut rest = paths(&doc, EndSide::B)[1..].to_vec();
        rest.sort();
        let mut want = vec![a, b];
        want.sort();
        assert_eq!(rest, want);

        let level = Level {
            path: pair,
            side: EndSide::B,
        };
        let on = End::Pin {
            placement: x1,
            pin: group,
        };
        let one = doc.children(group).next().unwrap().id;
        let single = End::Pin {
            placement: x1,
            pin: one,
        };
        assert!(connect(&doc, document, level, &[], single).is_err());
        let shield = Level { path: s, ..level };
        assert!(connect(&doc, document, shield, &[], on).is_err());

        // To a free place along a point of its own, its wires with it.
        let way = [[230.0, 0.0, 0.0]];
        let free = End::Free([260.0, 0.0, 0.0]);
        let cs = connect(&doc, document, level, &way, free).unwrap();
        apply_raw(&mut doc, cs);
        assert_eq!(hpa::end(doc.get(a).unwrap(), EndSide::B), free);
        let line = course::course(&doc, doc.get(pair).unwrap());
        assert!(line.iter().any(|p| (p.x - 230.0).abs() < 1e-6));
        // A wire of it then goes to one pin alone, and the other onto the grouped pin.
        let of = |path| Level { path, ..level };
        let from = start(&doc, of(a)).unwrap();
        assert_eq!(from, [260.0, 0.0, 0.0]);
        for (w, to) in [(a, single), (b, on)] {
            let cs = connect(&doc, document, of(w), &[], to).unwrap();
            apply_raw(&mut doc, cs);
        }
        assert_eq!(to_assign(&doc, document, cable), [x1]);
        assert!(!paths(&doc, EndSide::B).contains(&a));
        // Taken over the grouped pin as a whole, the way it had is gone.
        let cs = connect(&doc, document, level, &[], on).unwrap();
        apply_raw(&mut doc, cs);
        assert_eq!(hpa::end(doc.get(a).unwrap(), EndSide::B), on);
        assert!(hpa::control_points(&doc, pair).is_empty());
        assert!(paths(&doc, EndSide::B).is_empty());
    }
}
