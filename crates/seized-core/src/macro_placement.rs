//! Placing existing functions through a macro (T6.5, ADR-0086; spec FUN-028, FUN-029).
//!
//! The macro is inserted as usual (fresh copies of its objects); then each placed function
//! copy is paired with one of the existing unplaced functions being placed, and the pair
//! becomes the existing function moved onto the page with the copy's graphics. The
//! existing function keeps its identity, DT and filled data; it takes the macro's values
//! where its own are empty. Macro functions left unpaired join the device with its DT, so
//! the device is not split.

use crate::command::Change;
use crate::device_tag::Completion;
use crate::function::Function;
use crate::identifier::Block;
use crate::object::{Document, Object, ObjectId};
use crate::value::Value;

/// A function's template group (multi-line), from its part's templates (FUN-028).
pub const TEMPLATE_GROUP_KEY: &str = "function_template_template_group_multi_line";

/// What [`pair`] did to the inserted changes.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Paired {
    /// (macro copy, existing function) pairs: the copy is no longer inserted, the existing
    /// function took its place.
    pub placed: Vec<Pair>,
    /// Unpaired macro functions that took a placed function's DT (the device not split).
    pub joined: Vec<ObjectId>,
    /// Inserted copies dropped: unplaced auxiliaries of a paired device, which it already
    /// has.
    pub dropped: Vec<ObjectId>,
}

/// Keys the macro always gives (FUN-028: all graphical data come from the macro).
fn graphical(key: &str) -> bool {
    crate::component::PLACEMENT_KEYS.contains(&key)
        || key == crate::block_format::FORMAT_KEY
        || key == crate::groups::GROUP_KEY
}

fn is_empty(v: Option<&Value>) -> bool {
    match v {
        None => true,
        Some(Value::Text(t)) => t.trim().is_empty(),
        Some(_) => false,
    }
}

/// How well macro function `copy` fits existing function `f` (FUN-028): same connection
/// point designations count, a merely matching definition scores zero.
fn agreement(copy: &Object, f: &Object) -> usize {
    copy.props
        .iter()
        .filter(|(k, _, _)| *k == crate::symbol::POINT_DESIGNATION)
        .filter(|(_, slot, v)| {
            let d = v.as_text().map_or("", str::trim);
            !d.is_empty()
                && f.props
                    .get(crate::symbol::POINT_DESIGNATION, *slot)
                    .and_then(Value::as_text)
                    .is_some_and(|x| x.trim() == d)
        })
        .count()
}

fn dt(o: &Object) -> Vec<String> {
    crate::identifier::DEVICE_BLOCKS
        .iter()
        .map(|b| o.text(b.key()).to_string())
        .collect()
}

/// The connection point designations of `o`, by point, the empty ones left out.
fn designations(o: &Object) -> Vec<(u16, String)> {
    let mut v: Vec<(u16, String)> = o
        .props
        .iter()
        .filter(|(k, _, _)| *k == crate::symbol::POINT_DESIGNATION)
        .filter_map(|(_, slot, v)| {
            let d = v.as_text()?.trim();
            (!d.is_empty()).then(|| (slot, d.to_string()))
        })
        .collect();
    v.sort();
    v
}

/// The candidate best fitting macro function `copy` (FUN-028): of its definition, with the
/// most agreeing designations; with `strict` (DEV-061) only one with identical designations.
fn best<'a>(
    copy: &Object,
    candidates: &[&'a Object],
    used: &[ObjectId],
    strict: bool,
) -> Option<&'a Object> {
    let def = Function(copy).definition_key();
    let mut best: Option<(&Object, usize)> = None;
    for c in candidates {
        if used.contains(&c.id) || Function(c).definition_key() != def {
            continue;
        }
        if strict && designations(c) != designations(copy) {
            continue;
        }
        let a = agreement(copy, c);
        if best.is_none_or(|(_, b)| a > b) {
            best = Some((c, a));
        }
    }
    best.map(|(c, _)| c)
}

/// The placed functions among a macro's objects, top to bottom, left to right.
fn in_graphical_order<'a>(objects: impl Iterator<Item = &'a Object>) -> Vec<&'a Object> {
    let order = |o: &&Object| {
        let at = crate::component::insertion_point(o).unwrap_or_default();
        ((-at.y * 1000.0) as i64, (at.x * 1000.0) as i64)
    };
    let mut v: Vec<&Object> = objects
        .filter(|o| {
            o.class == crate::function::CLASS && crate::component::insertion_point(o).is_some()
        })
        .collect();
    v.sort_by_key(order);
    v
}

/// A copied function of the macro and the project function it stands for.
type Pair = (ObjectId, ObjectId);

/// The pairs of macro functions `copies` (in graphical order) and existing ones placing the
/// unplaced functions `targets` makes (FUN-028). Device by device, in the order of the
/// targets: each project device takes the device of the macro that covers most of its
/// targets, then the one agreeing most in connection point designations, then the first
/// graphically; the macro functions left there widen to the rest of the project device.
fn pairs(
    doc: &Document,
    copies: &[&Object],
    targets: &[ObjectId],
    c: &Completion,
    strict: bool,
) -> Vec<Pair> {
    let unplaced = |id: &ObjectId| {
        doc.get(*id)
            .filter(|o| o.class == crate::function::CLASS && !Function(o).is_placed(doc))
    };
    let mut in_macro: Vec<(Vec<String>, Vec<&Object>)> = Vec::new();
    for o in copies {
        let own = dt(o);
        match in_macro.iter_mut().find(|(d, _)| *d == own) {
            Some((_, v)) => v.push(o),
            None => in_macro.push((own, vec![o])),
        }
    }
    let mut in_project: Vec<(Vec<&Object>, Vec<&Object>)> = Vec::new();
    for t in targets.iter().filter_map(unplaced) {
        if in_project
            .iter()
            .any(|(wanted, _)| wanted.iter().any(|o| o.id == t.id))
        {
            continue;
        }
        let device = crate::function::device_of(doc, t.id, c);
        let of_device = |id: &&ObjectId| **id == t.id || device.contains(id);
        let wanted = targets
            .iter()
            .filter(of_device)
            .filter_map(unplaced)
            .collect();
        let rest = device
            .iter()
            .filter(|f| !targets.contains(f))
            .filter_map(unplaced)
            .collect();
        in_project.push((wanted, rest));
    }
    let walk = |copies: &[&Object], candidates: &[&Object]| {
        let mut used: Vec<ObjectId> = Vec::new();
        let mut found: Vec<Pair> = Vec::new();
        let mut agreeing = 0;
        for copy in copies {
            if let Some(t) = best(copy, candidates, &used, strict) {
                used.push(t.id);
                found.push((copy.id, t.id));
                agreeing += agreement(copy, t);
            }
        }
        (found, agreeing)
    };
    let mut out: Vec<Pair> = Vec::new();
    for (wanted, rest) in &in_project {
        let mut chosen: Option<(usize, Vec<Pair>, usize)> = None;
        for (k, (_, group)) in in_macro.iter().enumerate() {
            let (found, agreeing) = walk(group, wanted);
            let better = chosen
                .as_ref()
                .is_none_or(|(_, f, a)| (found.len(), agreeing) > (f.len(), *a));
            if !found.is_empty() && better {
                chosen = Some((k, found, agreeing));
            }
        }
        let Some((k, found, _)) = chosen else {
            continue;
        };
        // A device of the macro stands for one device of the project.
        let (_, group) = in_macro.remove(k);
        let left: Vec<&Object> = group
            .into_iter()
            .filter(|o| !found.iter().any(|(copy, _)| *copy == o.id))
            .collect();
        out.extend(found);
        out.extend(walk(&left, rest).0);
    }
    out
}

/// The representation types of the macros placed on a page of type `t` (FUN-028), the one
/// meant for it first; empty where any may go.
pub fn representations_on(t: crate::PageType) -> &'static [crate::function::Representation] {
    use crate::PageType as P;
    use crate::function::Representation as R;
    match t {
        P::SchematicMultiLine => &[R::MultiLine],
        // A macro drawn with plain functions is stored as multi-line, also on a fluid page.
        P::FluidSchematic => &[R::FluidPower, R::MultiLine],
        P::SchematicSingleLine => &[R::SingleLine],
        P::ProcessInstrumentation => &[R::PAndI],
        P::PrePlanning => &[R::PrePlanning],
        P::Overview => &[R::Overview],
        P::Topology => &[R::Topology],
        _ => &[],
    }
}

/// How a macro suits functions to be placed (FUN-028): the better one covers more of them,
/// then brings fewer functions besides.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Fit {
    pub covered: usize,
    pub others: usize,
}

impl Fit {
    /// Sorts the best first.
    pub fn rank(self) -> (std::cmp::Reverse<usize>, usize) {
        (std::cmp::Reverse(self.covered), self.others)
    }
}

/// How the macro with `objects` suits the unplaced functions `targets`.
pub fn fit(
    doc: &Document,
    objects: &[Object],
    targets: &[ObjectId],
    c: &Completion,
    strict: bool,
) -> Fit {
    let copies = in_graphical_order(objects.iter());
    let found = pairs(doc, &copies, targets, c, strict);
    let paired = |o: &Object| found.iter().any(|(copy, _)| *copy == o.id);
    let devices: Vec<Vec<String>> = copies.iter().filter(|o| paired(o)).map(|o| dt(o)).collect();
    let covered = found.iter().filter(|(_, t)| targets.contains(t)).count();
    let of_devices = copies.iter().filter(|o| devices.contains(&dt(o))).count();
    Fit {
        covered,
        others: of_devices - covered,
    }
}

/// Pairs the macro's inserted function copies in `changes` with the unplaced functions
/// `targets` and rewrites the changes accordingly (FUN-028):
/// * pairing goes device by device ([`pairs`]) in graphical order of the copies (top to
///   bottom, left to right), each to the unplaced target of its definition with the most
///   agreeing connection point designations (with `strict`, DEV-061: identical ones only);
/// * a paired copy is not inserted: the target moves to the copy's parent with its
///   placement and property formats, takes the copy's other values where its own are empty
///   and keeps its DT; the copy's children and changes go to the target, its part
///   references only when the target has none;
/// * unpaired copies with the DT of a paired copy in the macro take that target's DT; a
///   main function among them becomes auxiliary when the device has its main (PLC-052);
/// * unplaced function copies of a paired device (its managed auxiliaries) are dropped.
pub fn pair(
    doc: &Document,
    changes: &mut Vec<Change>,
    targets: &[ObjectId],
    c: &Completion,
    strict: bool,
) -> Paired {
    let copies: Vec<Object> = in_graphical_order(changes.iter().filter_map(|ch| match ch {
        Change::Insert(o) => Some(o),
        _ => None,
    }))
    .into_iter()
    .cloned()
    .collect();
    let placed = pairs(doc, &copies.iter().collect::<Vec<_>>(), targets, c, strict);
    if placed.is_empty() {
        return Paired::default();
    }
    // The macro DTs of the paired copies and the device each became.
    let by_dt: Vec<(Vec<String>, ObjectId)> = placed
        .iter()
        .filter_map(|(copy, t)| Some((dt(copies.iter().find(|o| o.id == *copy)?), *t)))
        .collect();
    let mut out = Paired {
        placed: placed.clone(),
        ..Default::default()
    };
    let target_of = |id: ObjectId| placed.iter().find(|(c, _)| *c == id).map(|(_, t)| *t);
    let has_parts = |t: ObjectId| !crate::part_reference::references(doc, t).is_empty();
    // Macro boxes and placeholder objects name the copies by id: a paired copy is now its
    // target, every other inserted object itself (ADR-0087, ADR-0088).
    let renamed: std::collections::HashMap<ObjectId, ObjectId> = changes
        .iter()
        .filter_map(|ch| match ch {
            Change::Insert(o) => Some((o.id, target_of(o.id).unwrap_or(o.id))),
            _ => None,
        })
        .collect();
    let mut rewritten: Vec<Change> = Vec::new();
    for ch in std::mem::take(changes) {
        match ch {
            Change::Insert(o) if target_of(o.id).is_some() => {
                let t = target_of(o.id).unwrap_or(o.id);
                let Some(existing) = doc.get(t) else { continue };
                rewritten.push(Change::SetParent {
                    id: t,
                    parent: o.parent,
                });
                for k in crate::component::PLACEMENT_KEYS {
                    if o.get(k).is_none() && existing.get(k).is_some() {
                        rewritten.push(Change::SetProp {
                            id: t,
                            key: k.into(),
                            slot: 0,
                            value: None,
                        });
                    }
                }
                for (key, slot, v) in o.props.iter() {
                    if Block::ALL.iter().any(|b| b.key() == key) {
                        continue;
                    }
                    let own = existing.props.get(key, slot);
                    if (graphical(key) || is_empty(own)) && own != Some(v) {
                        rewritten.push(Change::SetProp {
                            id: t,
                            key: key.to_string(),
                            slot,
                            value: Some(v.clone()),
                        });
                    }
                }
            }
            Change::Insert(mut o) => {
                crate::macro_box::remap_members(&mut o, &renamed);
                crate::multi_line::remap_pairs(&mut o, &renamed);
                if crate::placeholder::is(&o) {
                    let data = crate::placeholder::Data::of(&o).remapped(&renamed, |_| true);
                    o.props.insert_raw(
                        crate::placeholder::DATA_KEY,
                        0,
                        Value::Text(data.to_text()),
                    );
                }
                if let Some(t) = o.parent.and_then(target_of) {
                    if o.class == crate::part_reference::CLASS && has_parts(t) {
                        continue;
                    }
                    o.parent = Some(t);
                    rewritten.push(Change::Insert(o));
                    continue;
                }
                if o.class == crate::function::CLASS {
                    let own = dt(&o);
                    if let Some((_, t)) = by_dt.iter().find(|(d, _)| *d == own) {
                        if crate::component::insertion_point(&o).is_none() {
                            out.dropped.push(o.id);
                            continue;
                        }
                        // The device not split: the target's DT.
                        if let Some(existing) = doc.get(*t) {
                            for b in Block::ALL {
                                match existing.get(b.key()) {
                                    Some(v) => {
                                        o.props.insert_raw(b.key(), 0, v.clone());
                                    }
                                    None => {
                                        o.props.remove(b.key(), 0);
                                    }
                                }
                            }
                        }
                        // PLC-052: a main function joining a device that has one becomes
                        // an auxiliary function; a device keeps exactly one main function.
                        if Function(&o).is_main()
                            && crate::function::device_of(doc, *t, c)
                                .iter()
                                .filter_map(|f| doc.get(*f))
                                .any(|f| Function(f).is_main())
                        {
                            o.props
                                .insert_raw(crate::function::MAIN_KEY, 0, Value::Bool(false));
                        }
                        out.joined.push(o.id);
                    }
                }
                rewritten.push(Change::Insert(o));
            }
            Change::SetProp {
                id,
                key,
                slot,
                value,
            } => rewritten.push(Change::SetProp {
                id: target_of(id).unwrap_or(id),
                key,
                slot,
                value,
            }),
            Change::SetParent { id, parent } => rewritten.push(Change::SetParent {
                id: target_of(id).unwrap_or(id),
                parent: parent.map(|p| target_of(p).unwrap_or(p)),
            }),
            Change::Remove(id) if target_of(id).is_some() => {}
            ch @ Change::Remove(_) => rewritten.push(ch),
        }
    }
    rewritten.extend(regrouped(doc, &rewritten, &placed));
    *changes = rewritten;
    out
}

/// What placing the functions of `placed` by `changes` does to the unplaced device groups
/// they were in (FUN-021): one whose functions all joined a group of the macro is no longer
/// needed; one still holding a function comes to the page with the first of them.
fn regrouped(doc: &Document, changes: &[Change], placed: &[(ObjectId, ObjectId)]) -> Vec<Change> {
    use crate::groups;
    let joins = |id: ObjectId| {
        changes.iter().any(|c| {
            matches!(c, Change::SetProp { id: x, key, value: Some(_), .. }
                if *x == id && key == groups::GROUP_KEY)
        })
    };
    let mut old: Vec<ObjectId> = placed
        .iter()
        .filter_map(|(_, t)| groups::device_group_of(doc, *t))
        .collect();
    old.sort();
    old.dedup();
    let mut out = Vec::new();
    for g in old {
        let functions = groups::device_group_functions(doc, g);
        if functions.iter().all(|f| joins(*f)) {
            out.push(Change::Remove(g));
            continue;
        }
        let page = placed
            .iter()
            .map(|(_, t)| *t)
            .find(|t| functions.contains(t) && !joins(*t))
            .and_then(|t| {
                changes.iter().find_map(|c| match c {
                    Change::SetParent { id, parent } if *id == t => Some((t, (*parent)?)),
                    _ => None,
                })
            });
        if let Some((t, page)) = page {
            out.extend(groups::place_device_group(doc, t, page));
        }
    }
    out
}

/// `ids` with the unplaced functions of their devices sharing a template group with one of
/// them (FUN-028: placing one member places the group), in their order.
pub fn with_template_groups(doc: &Document, ids: &[ObjectId], c: &Completion) -> Vec<ObjectId> {
    let mut out = ids.to_vec();
    for id in ids {
        let Some(o) = doc.get(*id) else { continue };
        let group = o.text(TEMPLATE_GROUP_KEY).trim();
        if group.is_empty() {
            continue;
        }
        for f in crate::function::device_of(doc, *id, c) {
            let joins = doc.get(f).is_some_and(|g| {
                g.text(TEMPLATE_GROUP_KEY).trim() == group && !Function(g).is_placed(doc)
            });
            if joins && !out.contains(&f) {
                out.push(f);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::apply_raw;
    use crate::graphics::GEOMETRY_KEY;
    use seized_geom::{Point, Shape};

    fn function(def: &str, dt: &str, designations: &[&str]) -> Object {
        let mut o = Object::new(crate::function::CLASS);
        o.props
            .insert_raw(crate::function::DEFINITION_KEY, 0, Value::Text(def.into()));
        o.props
            .insert_raw(Block::Device.key(), 0, Value::Text(dt.into()));
        for (k, d) in designations.iter().enumerate() {
            o.props.insert_raw(
                crate::symbol::POINT_DESIGNATION,
                k as u16 + 1,
                Value::Text((*d).into()),
            );
        }
        o
    }

    fn add(doc: &mut Document, o: Object) -> ObjectId {
        let id = o.id;
        doc.insert(o);
        id
    }

    fn placed(mut o: Object, page: ObjectId, x: f64, y: f64) -> Object {
        o.parent = Some(page);
        o.props.insert_raw(
            GEOMETRY_KEY,
            0,
            Value::Shape(Shape::Point {
                at: Point::new(x, y),
            }),
        );
        o
    }

    #[test]
    fn existing_functions_take_the_macro_copies_places_by_designations() {
        let mut doc = Document::default();
        let page = add(&mut doc, Object::new(crate::props::class::PAGE));
        let def = "contact.no";
        let mut a = function(def, "K1", &["13", "14"]);
        a.props
            .insert_raw("function_text", 0, Value::Text("Pump".into()));
        let a = add(&mut doc, a);
        let b = add(&mut doc, function(def, "K1", &["23", "24"]));
        let c = Completion::default();
        // The macro: two contacts, 23/24 above 13/14, and a third left over, of device -Q.
        let mut upper = placed(function(def, "Q", &["23", "24"]), page, 0.0, 100.0);
        upper
            .props
            .insert_raw("function_text", 0, Value::Text("Macro".into()));
        let lower = placed(function(def, "Q", &["13", "14"]), page, 0.0, 50.0);
        let extra = placed(function(def, "Q", &["33", "34"]), page, 0.0, 0.0);
        let child = {
            let mut o = Object::new("text");
            o.parent = Some(lower.id);
            o
        };
        let (u, l, e) = (upper.id, lower.id, extra.id);
        let mut changes = vec![
            Change::Insert(upper),
            Change::Insert(lower),
            Change::Insert(extra),
            Change::Insert(child),
        ];
        // DEV-061: requiring identical designations, a 13/14 contact takes no 15/16 one.
        let mut odd = vec![Change::Insert(placed(
            function(def, "Q", &["15", "16"]),
            page,
            0.0,
            0.0,
        ))];
        assert!(pair(&doc, &mut odd.clone(), &[a], &c, false).placed.len() == 1);
        assert!(pair(&doc, &mut odd, &[a], &c, true).placed.is_empty());
        let p = pair(&doc, &mut changes, &[a, b], &c, true);
        assert_eq!(p.placed, vec![(u, b), (l, a)], "by designations");
        assert_eq!(p.joined, vec![e]);
        apply_raw(&mut doc, changes);
        let fa = doc.get(a).unwrap();
        assert_eq!(fa.parent, Some(page));
        assert_eq!(
            crate::component::insertion_point(fa),
            Some(Point::new(0.0, 50.0))
        );
        assert_eq!(fa.text("function_text"), "Pump", "filled data stay");
        assert_eq!(
            doc.get(b).unwrap().text("function_text"),
            "Macro",
            "empty data take the macro's"
        );
        assert_eq!(doc.get(e).unwrap().text(Block::Device.key()), "K1");
        assert_eq!(doc.children(a).count(), 1, "the copy's child");
        assert!(doc.get(u).is_none() && doc.get(l).is_none());
    }

    #[test]
    fn each_device_takes_the_macros_best_fitting_device() {
        // FUN-028: device within the macro: best fit, ties: graphically first; macros
        // compare by the functions covered, then by the fewest others.
        let mut doc = Document::default();
        let page = add(&mut doc, Object::new(crate::props::class::PAGE));
        let (no, nc) = ("contact.no", "contact.nc");
        let k1 = add(&mut doc, function(no, "K1", &[]));
        let k1_nc = add(&mut doc, function(nc, "K1", &[]));
        let k2 = add(&mut doc, function(no, "K2", &[]));
        let c = Completion::default();
        // Above, a device of one contact; below, one with both kinds.
        let single = placed(function(no, "Q1", &[]), page, 0.0, 100.0);
        let both = [
            placed(function(no, "Q2", &[]), page, 0.0, 50.0),
            placed(function(nc, "Q2", &[]), page, 0.0, 20.0),
        ];
        let ids = (single.id, both[0].id, both[1].id);
        let objects = [single.clone(), both[0].clone(), both[1].clone()];
        let mut changes: Vec<Change> = objects.iter().cloned().map(Change::Insert).collect();
        let p = pair(&doc, &mut changes, &[k1, k1_nc, k2], &c, false);
        assert_eq!(p.placed, vec![(ids.1, k1), (ids.2, k1_nc), (ids.0, k2)]);
        // One contact alone: the graphically first device, and the smaller macro is better.
        let mut changes: Vec<Change> = objects.iter().cloned().map(Change::Insert).collect();
        assert_eq!(
            pair(&doc, &mut changes, &[k2], &c, false).placed,
            vec![(ids.0, k2)]
        );
        let small = fit(&doc, &objects[..1], &[k2], &c, false);
        let large = fit(&doc, &objects[1..], &[k2], &c, false);
        assert_eq!((small.covered, small.others), (1, 0));
        assert_eq!((large.covered, large.others), (1, 1));
        assert!(small.rank() < large.rank());
        let more = fit(&doc, &objects[1..], &[k1, k1_nc], &c, false);
        assert!(more.rank() < fit(&doc, &objects[..1], &[k1, k1_nc], &c, false).rank());
    }

    #[test]
    fn a_template_group_member_brings_the_group() {
        let mut doc = Document::default();
        let grouped = |doc: &mut Document, dt: &str, group: &str| {
            let mut o = function("contact.no", dt, &[]);
            o.props
                .insert_raw(TEMPLATE_GROUP_KEY, 0, Value::Text(group.into()));
            add(doc, o)
        };
        let a = grouped(&mut doc, "K1", "1");
        let b = grouped(&mut doc, "K1", "1");
        let other = grouped(&mut doc, "K1", "2");
        let elsewhere = grouped(&mut doc, "K2", "1");
        let c = Completion::default();
        let ids = with_template_groups(&doc, &[a], &c);
        assert_eq!(ids, vec![a, b]);
        assert!(!ids.contains(&other) && !ids.contains(&elsewhere));
    }
}
