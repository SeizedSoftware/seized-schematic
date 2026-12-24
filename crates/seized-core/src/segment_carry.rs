//! Segments travelling with what is drawn for them (T14.22, ADR-0279; spec PRE-022, PRE-029,
//! PRE-054, PRE-056): copies and macros take along the segments their placements, linked
//! functions and piping definition points name, and sort them into the project's structure
//! where they are inserted.

use std::collections::{BTreeMap, BTreeSet};

use crate::command::Change;
use crate::object::{Document, Object, ObjectId};
use crate::segment_graphics as graphics;
use crate::segment_tree::{self as tree, Destination, Numbers};
use crate::segments::{self as sg, Basic};
use crate::value::Value;
use crate::{pct, piping, planning, planning_place};

/// The changes pasting `copies` (`changes`, as [`crate::page_copy::paste_pages`] gives
/// them) with the segments drawn on those pages (PRE-022, PRE-056).
pub fn paste(
    doc: &Document,
    copies: &[crate::page_copy::PageCopy],
    changes: Vec<Change>,
    loops: &pct::Numbering,
) -> Result<Vec<Change>, String> {
    let mut objects: Vec<Object> = Vec::new();
    for o in copies.iter().flat_map(|c| &c.segments) {
        if !objects.iter().any(|x| x.id == o.id) {
            objects.push(o.clone());
        }
    }
    if objects.is_empty() {
        return Ok(changes);
    }
    objects.extend(copies.iter().flat_map(|c| &c.objects).cloned());
    let to = propose(doc, &objects, None);
    insert(doc, &objects, &to, true, changes, loops)
}

/// The keys by which drawn objects name segments.
const NAMING: [&str; 3] = [
    graphics::SEGMENT_KEY,
    planning::LINK_KEY,
    piping::PLANNING_OBJECT_KEY,
];

/// The segments drawn object `o` names.
fn named_by(o: &Object) -> impl Iterator<Item = ObjectId> {
    NAMING
        .iter()
        .filter_map(|k| o.text(k).parse().ok().map(ObjectId))
}

/// The segments the drawn ones among `objects` name.
pub fn named(objects: &[Object]) -> BTreeSet<ObjectId> {
    objects.iter().flat_map(named_by).collect()
}

/// What goes along with a copy of the drawn `objects` of `doc`: the segments they name with
/// their parts, templates and PLC addresses, the segments above them, and the user's
/// definitions and segment templates of all these. Segments nothing drawn names stay, and
/// functions on other pages than pre-planning and P&I ones only name theirs: a planning
/// object may have any number of them (PRE-020).
pub fn with(doc: &Document, objects: &[Object]) -> Vec<Object> {
    let mut ids: Vec<ObjectId> = Vec::new();
    let drawn: Vec<Object> = objects
        .iter()
        .filter(|o| graphics::on_segment_page(doc, o))
        .cloned()
        .collect();
    for id in named(&drawn) {
        let Some(o) = doc.get(id).filter(|o| o.class == sg::CLASS) else {
            continue;
        };
        for s in sg::chain(doc, o) {
            if !ids.contains(&s.id) {
                ids.push(s.id);
            }
        }
    }
    tree::contents_of(doc, &ids)
}

/// The copies `drawn` and the structure among `objects` going along with them, to be stored
/// beside others of the same segments (a macro's variants): the structure gets ids of its
/// own, and whatever names it follows.
pub fn detached(drawn: Vec<Object>, objects: &[Object]) -> Vec<Object> {
    let carried: Vec<&Object> = objects.iter().filter(|o| is_carried(o, objects)).collect();
    let ids: BTreeMap<String, ObjectId> = carried
        .iter()
        .map(|o| (o.id.to_string(), ObjectId::new()))
        .collect();
    let mut out: Vec<Object> = drawn;
    out.extend(carried.into_iter().map(|o| {
        let mut o = o.clone();
        o.id = ids[&o.id.to_string()];
        if let Some(p) = o.parent.and_then(|p| ids.get(&p.to_string())) {
            o.parent = Some(*p);
        }
        o
    }));
    for o in &mut out {
        let named: Vec<(String, u16, ObjectId)> = o
            .props
            .iter()
            .filter_map(|(k, slot, v)| Some((k.to_string(), slot, *ids.get(v.as_text()?)?)))
            .collect();
        for (k, slot, id) in named {
            o.props.insert_raw(&k, slot, Value::Text(id.to_string()));
        }
    }
    out
}

/// Whether `o` is part of a structure going along, not drawn itself.
pub fn is_carried(o: &Object, objects: &[Object]) -> bool {
    match o.class.as_str() {
        sg::CLASS | sg::LINK_CLASS | sg::DEFINITION_CLASS | crate::segment_template::CLASS => true,
        planning::PLC_CLASS | crate::function_template::CLASS | crate::part_reference::CLASS => {
            o.parent.is_some_and(|p| {
                objects.iter().any(|x| {
                    x.id == p && [sg::CLASS, crate::segment_template::CLASS].contains(&&*x.class)
                })
            })
        }
        _ => false,
    }
}

/// Where the segments of `objects` go when nobody says otherwise: those drawn below
/// `below`, the segment around the place they are inserted at, if any; else below the
/// project's segments that are, or are designated as, the ones above them, which are made
/// where they are missing. A segment the insertion rules refuse there is left out: the user
/// says where it goes.
pub fn propose(
    doc: &Document,
    objects: &[Object],
    below: Option<ObjectId>,
) -> BTreeMap<ObjectId, Destination> {
    let drawn = named(objects);
    let root = doc
        .of_class(crate::props::class::PROJECT)
        .next()
        .map(|o| o.id);
    // Where the copies of what lies below a segment go: none where that itself is new.
    let mut under: BTreeMap<ObjectId, Option<ObjectId>> = BTreeMap::new();
    let mut out = BTreeMap::new();
    let mut order: Vec<&Object> = tree::tops(objects);
    let mut k = 0;
    while k < order.len() {
        let id = order[k].id;
        order.extend(
            objects
                .iter()
                .filter(|o| o.class == sg::CLASS && o.parent == Some(id)),
        );
        k += 1;
    }
    for o in order {
        let parent = match o.parent.and_then(|p| under.get(&p)) {
            Some(None) => {
                under.insert(o.id, None);
                continue;
            }
            Some(Some(p)) => Some(*p),
            None => below.or(root),
        };
        let Some(parent) = parent else { continue };
        // What was cut takes its segment along; a copy gets one of its own.
        if drawn.contains(&o.id)
            && doc.get(o.id).is_some_and(|s| s.class == sg::CLASS)
            && !is_drawn(doc, o.id)
        {
            out.insert(o.id, Destination::Same(o.id));
            under.insert(o.id, Some(o.id));
            continue;
        }
        if !drawn.contains(&o.id) {
            if below.is_some() {
                under.insert(o.id, Some(parent));
                continue;
            }
            let basic = basic_among(doc, objects, o);
            let twin = doc
                .get(o.id)
                .filter(|t| t.class == sg::CLASS)
                .or_else(|| {
                    sg::children(doc, parent).into_iter().find(|t| {
                        t.text(sg::DESIGNATION_KEY) == o.text(sg::DESIGNATION_KEY)
                            && sg::basic_of(doc, t) == basic
                    })
                })
                .map(|t| t.id);
            if let Some(t) = twin {
                out.insert(o.id, Destination::Same(t));
                under.insert(o.id, Some(t));
                continue;
            }
        }
        // A definition the project lacks comes along; the rules know it only then.
        let refused = sg::definition(doc, o.text(sg::DEFINITION_KEY)).is_some()
            && sg::place_problem(doc, parent, o.text(sg::DEFINITION_KEY)).is_some();
        if refused {
            under.insert(o.id, Some(parent));
            continue;
        }
        out.insert(o.id, Destination::Below(parent));
        under.insert(o.id, None);
    }
    out
}

/// Whether anything drawn on a pre-planning or P&I page names segment `id`.
fn is_drawn(doc: &Document, id: ObjectId) -> bool {
    let of = id.to_string();
    doc.iter()
        .filter(|o| NAMING.iter().any(|k| o.text(k) == of))
        .any(|o| graphics::on_segment_page(doc, o))
}

/// The basic kind of segment `o` of `objects`, by the definitions coming along, else the
/// project's.
pub fn basic_among(doc: &Document, objects: &[Object], o: &Object) -> Option<Basic> {
    let name = o.text(sg::DEFINITION_KEY);
    objects
        .iter()
        .filter(|d| d.class == sg::DEFINITION_CLASS)
        .map(crate::segment_definition::Definition::of)
        .find(|d| d.name == name)
        .map(|d| d.basic())
        .or_else(|| sg::basic_of(doc, o))
}

/// PRE-029 on pre-planning pages: the structure of a macro dropped for segment `seg`. Its
/// topmost segment becomes `seg`, which must be of the same basic kind; the ones below
/// become those of `seg` with the same macro ID, or kind and designation; the rest are new.
pub fn onto(
    doc: &Document,
    objects: &[Object],
    seg: ObjectId,
) -> Result<BTreeMap<ObjectId, Destination>, String> {
    let s = doc.get(seg).ok_or("No such segment")?;
    let drawn = named(objects);
    // The topmost drawn segment stands for `seg`; what is above it stays behind.
    let mut top: Vec<&Object> = objects
        .iter()
        .filter(|o| o.class == sg::CLASS && drawn.contains(&o.id))
        .filter(|o| {
            let mut at = o.parent;
            while let Some(p) = at.and_then(|p| objects.iter().find(|x| x.id == p)) {
                if drawn.contains(&p.id) {
                    return false;
                }
                at = p.parent;
            }
            true
        })
        .collect();
    let first = top
        .iter()
        .position(|o| basic_among(doc, objects, o) == sg::basic_of(doc, s))
        .ok_or("The macro has no segment of this kind to stand for it")?;
    let mut out = matching(doc, objects, top.remove(first).id, seg);
    // What the macro draws beside its top segment goes beside `seg`.
    for o in top {
        if let Some(p) = s.parent {
            out.insert(o.id, Destination::Below(p));
        }
    }
    Ok(out)
}

/// The structure of `objects` from segment `from` down sorted onto that of the project's
/// segment `to` (PRE-029, PRE-054): each segment takes the place of the one on its level with
/// the same basic kind and macro ID or, without an ID, designation. What has no counterpart
/// has no entry: it is made below its superior's.
pub fn matching(
    doc: &Document,
    objects: &[Object],
    from: ObjectId,
    to: ObjectId,
) -> BTreeMap<ObjectId, Destination> {
    let mut out = BTreeMap::from([(from, Destination::Same(to))]);
    let mut todo = vec![(from, to)];
    while let Some((from, to)) = todo.pop() {
        let mut free = sg::children(doc, to);
        for c in objects
            .iter()
            .filter(|c| c.class == sg::CLASS && c.parent == Some(from))
        {
            let kind = basic_among(doc, objects, c);
            let id = c.text(planning::MACRO_ID_FUNCTION_KEY).trim();
            let twin = free.iter().position(|t| {
                sg::basic_of(doc, t) == kind
                    && if id.is_empty() {
                        t.text(sg::DESIGNATION_KEY) == c.text(sg::DESIGNATION_KEY)
                    } else {
                        t.text(planning::MACRO_ID_FUNCTION_KEY).trim() == id
                    }
            });
            if let Some(n) = twin {
                let t = free.remove(n).id;
                out.insert(c.id, Destination::Same(t));
                todo.push((c.id, t));
            }
        }
    }
    out
}

/// Where the first of `objects` naming segment `id` lies.
fn position(objects: &[&Object], id: ObjectId) -> Option<seized_geom::Point> {
    objects
        .iter()
        .filter(|o| named_by(o).any(|s| s == id))
        .find_map(|o| crate::graphics::shape_of(o))
        .map(|s| s.bounds().center())
}

/// PRE-054: the segments of a macro variant's `objects` that take the place of the ones the
/// variant it replaces placed: `placed`, its objects in the project, which lie moved by
/// `by`. They match by macro ID, else by definition, the nearest first.
pub fn exchanged(
    doc: &Document,
    objects: &[Object],
    placed: &[ObjectId],
    by: seized_geom::Point,
) -> BTreeMap<ObjectId, Destination> {
    let old: Vec<&Object> = placed.iter().filter_map(|id| doc.get(*id)).collect();
    let mut old_segments: Vec<&Object> = old
        .iter()
        .flat_map(|o| named_by(o))
        .collect::<BTreeSet<_>>()
        .into_iter()
        .filter_map(|id| doc.get(id))
        .filter(|o| o.class == sg::CLASS)
        .collect();
    let drawn = named(objects);
    let mut new: Vec<&Object> = objects
        .iter()
        .filter(|o| o.class == sg::CLASS && drawn.contains(&o.id))
        .collect();
    let mut out = BTreeMap::new();
    let id_of = |o: &Object| o.text(planning::MACRO_ID_FUNCTION_KEY).trim().to_string();
    new.retain(|n| {
        let id = id_of(n);
        let twin = old_segments.iter().position(|o| {
            !id.is_empty() && id_of(o) == id && sg::basic_of(doc, o) == basic_among(doc, objects, n)
        });
        let Some(k) = twin else { return true };
        out.insert(n.id, Destination::Same(old_segments.remove(k).id));
        false
    });
    let all: Vec<&Object> = objects.iter().collect();
    let mut pairs: Vec<(f64, ObjectId, ObjectId)> = Vec::new();
    for n in &new {
        let Some(at) = position(&all, n.id) else {
            continue;
        };
        for o in &old_segments {
            if o.text(sg::DEFINITION_KEY) != n.text(sg::DEFINITION_KEY) {
                continue;
            }
            if let Some(p) = position(&old, o.id) {
                pairs.push(((p - (at + by)).length(), n.id, o.id));
            }
        }
    }
    pairs.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut taken: BTreeSet<ObjectId> = BTreeSet::new();
    for (_, n, o) in pairs {
        if !out.contains_key(&n) && taken.insert(o) {
            out.insert(n, Destination::Same(o));
        }
    }
    out
}

/// Whether segment `id` of `objects` has a place in the project by `to`: its own, or below
/// a superior that has one.
pub fn is_sorted(objects: &[Object], to: &BTreeMap<ObjectId, Destination>, id: ObjectId) -> bool {
    let mut at = Some(id);
    while let Some(k) = at {
        if to.contains_key(&k) {
            return true;
        }
        at = objects.iter().find(|o| o.id == k).and_then(|o| o.parent);
    }
    false
}

/// The changes inserting the structure of `objects` as `to` says, and `copies`, the changes
/// inserting the copies of what is drawn, naming their segments there. A placement whose
/// segment is left out and not in the project goes with it; other objects lose the link.
/// With `number`, designations and identifiers taken already are raised.
pub fn insert(
    doc: &Document,
    objects: &[Object],
    to: &BTreeMap<ObjectId, Destination>,
    number: bool,
    copies: Vec<Change>,
    loops: &pct::Numbering,
) -> Result<Vec<Change>, String> {
    let how = if number {
        Numbers::WhenTaken
    } else {
        Numbers::Keep
    };
    let done = tree::insert_to(doc, objects, to, how, loops)?;
    let mut out = done.changes;
    out.extend(renamed(doc, &done.map, copies));
    Ok(out)
}

/// `copies` with the segments, templates and PLC addresses they name renamed by `map`, and
/// the first placement of each segment made its main one (PRE-022).
fn renamed(doc: &Document, map: &BTreeMap<ObjectId, ObjectId>, copies: Vec<Change>) -> Vec<Change> {
    let there = |id: ObjectId| map.values().any(|x| *x == id) || doc.get(id).is_some();
    let mut placed: BTreeSet<ObjectId> = BTreeSet::new();
    let mut dropped: BTreeSet<ObjectId> = BTreeSet::new();
    let mut out = Vec::new();
    for c in copies {
        let Change::Insert(mut o) = c else {
            if !dropped.contains(&c.target()) {
                out.push(c);
            }
            continue;
        };
        for key in NAMING
            .into_iter()
            .chain([planning_place::ITEM_KEY, graphics::PAGE_SEGMENT_KEY])
        {
            let Some(id) = o.text(key).parse().ok().map(ObjectId) else {
                continue;
            };
            let id = map.get(&id).copied().unwrap_or(id);
            if there(id) {
                o.props.insert_raw(key, 0, Value::Text(id.to_string()));
            } else {
                o.props.remove(key, 0);
            }
        }
        if graphics::is(&o) {
            let Some(seg) = graphics::segment_of(&o) else {
                dropped.insert(o.id);
                continue;
            };
            let first = graphics::placements_of(doc, seg).is_empty() && placed.insert(seg);
            o.props
                .insert_raw(graphics::MAIN_KEY, 0, Value::Bool(first));
        }
        out.push(Change::Insert(o));
    }
    out
}
