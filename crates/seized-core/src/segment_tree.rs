//! Working in the segment tree (T14.22, ADR-0277; spec PRE-002, PRE-005, PRE-011, PRE-012,
//! PRE-018, PRE-019): deleting, moving, renaming, copying and pasting segments with
//! everything they own, their numbers and identifiers by the rules of their definitions,
//! and exchanging their definition.

use std::collections::{BTreeMap, BTreeSet};

use crate::command::Change;
use crate::compress::apply_to;
use crate::object::{Document, Object, ObjectId};
use crate::part_reference as pr;
use crate::segment_definition::{Definition, IdentifierMode, rule_keys};
use crate::segment_template as st;
use crate::segments::{self as sg, Basic};
use crate::value::Value;
use crate::{pct, planning, segment_graphics};

/// Whether `o` lives and dies with the segment above it.
fn owned(o: &Object) -> bool {
    matches!(
        o.class.as_str(),
        sg::CLASS
            | sg::LINK_CLASS
            | planning::PLC_CLASS
            | crate::function_template::CLASS
            | pr::CLASS
    )
}

/// `ids` and everything they own, superiors before what is below them, each once.
pub fn branch(doc: &Document, ids: &[ObjectId]) -> Vec<ObjectId> {
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    let mut todo: std::collections::VecDeque<ObjectId> = ids
        .iter()
        // What lies in another one's branch comes with it.
        .filter(|id| {
            let mut at = doc.get(**id).and_then(|o| o.parent);
            while let Some(p) = at {
                if ids.contains(&p) {
                    return false;
                }
                at = doc.get(p).and_then(|o| o.parent);
            }
            true
        })
        .copied()
        .collect();
    while let Some(id) = todo.pop_front() {
        if doc.get(id).is_none() || !seen.insert(id) {
            continue;
        }
        out.push(id);
        todo.extend(doc.children(id).filter(|o| owned(o)).map(|o| o.id));
    }
    out
}

/// The changes deleting `ids` (PRE-012, PRE-018): segments with their whole sub-branch,
/// their placements and every link to them; links alone, their targets stay. Functions and
/// pages of a deleted segment keep naming it: they are non-assigned detailed planning
/// (PRE-011).
pub fn delete(doc: &Document, ids: &[ObjectId]) -> Vec<Change> {
    let mut gone = branch(doc, ids);
    let segments: BTreeSet<ObjectId> = gone
        .iter()
        .copied()
        .filter(|id| doc.get(*id).is_some_and(|o| o.class == sg::CLASS))
        .collect();
    let more: Vec<ObjectId> = doc
        .of_class(sg::LINK_CLASS)
        .filter(|l| sg::link_target(l).is_some_and(|t| segments.contains(&t)))
        .chain(
            doc.of_class(segment_graphics::CLASS)
                .filter(|p| segment_graphics::segment_of(p).is_some_and(|s| segments.contains(&s))),
        )
        .map(|o| o.id)
        .filter(|id| !gone.contains(id))
        .collect();
    gone.extend(more);
    // Children before parents.
    gone.into_iter().rev().map(Change::Remove).collect()
}

/// The functions, boxes and pages that name a segment which is gone (PRE-011,
/// "non-assigned detailed planning").
pub fn unassigned(doc: &Document) -> Vec<&Object> {
    let mut v: Vec<&Object> = doc
        .iter()
        .filter(|o| planning::linked_segment(o).is_some_and(|s| doc.get(s).is_none()))
        .collect();
    v.sort_by_key(|o| o.id);
    v
}

/// The changes moving segments and links `ids` below `parent` (PRE-011): by the insertion
/// rules, never below themselves, never while placed on a page (PRE-022).
pub fn move_to(doc: &Document, ids: &[ObjectId], parent: ObjectId) -> Result<Vec<Change>, String> {
    let p = doc.get(parent).ok_or("No such segment")?;
    let above: Vec<ObjectId> = sg::chain(doc, p).iter().map(|s| s.id).collect();
    let mut out = Vec::new();
    for id in ids {
        let o = doc.get(*id).ok_or("No such segment")?;
        if o.parent == Some(parent) {
            continue;
        }
        if sg::is_link(o) {
            let target = sg::link_target(o).ok_or("The link has no target")?;
            sg::new_link(doc, parent, target)?;
        } else {
            if above.contains(id) {
                return Err("A segment cannot be moved below itself".into());
            }
            if !segment_graphics::placements_of(doc, *id).is_empty() {
                return Err(format!(
                    "{} is placed on a page: move its box there",
                    sg::full_designation(doc, o)
                ));
            }
            if let Some(e) = sg::insert_problem(doc, parent, o.text(sg::DEFINITION_KEY)) {
                return Err(e);
            }
            let structure = |id: &ObjectId| {
                doc.get(*id)
                    .and_then(|o| sg::basic_of(doc, o))
                    .is_some_and(|b| b == Basic::StructureSegment)
            };
            if above.iter().any(|a| {
                doc.get(*a).and_then(|o| sg::basic_of(doc, o)) == Some(Basic::PlanningObject)
            }) && branch(doc, &[*id]).iter().any(structure)
            {
                return Err("A structure segment cannot be placed below a planning object".into());
            }
        }
        out.push(Change::SetParent {
            id: *id,
            parent: Some(parent),
        });
    }
    Ok(out)
}

/// Gives segment `o`, not yet or newly designated, the identifiers its definition takes
/// from the designation (PRE-006: "number of designation", "from designation").
pub fn identifiers_from_designation(d: &Definition, o: &mut Object) {
    let designation = o.text(sg::DESIGNATION_KEY).trim().to_string();
    let (head, number) = d.config.counting.split(&designation);
    // Numbers in identifiers are written by the designation numbering.
    let written = number
        .parse::<f64>()
        .map(|n| d.config.counting.write(n, number, false));
    let key_of = |k: &str| o.text(k).to_string();
    let mut set = Vec::new();
    for key in rule_keys() {
        let value = match d.config.rule(key).mode() {
            IdentifierMode::NumberOfDesignation => written.clone().unwrap_or_default(),
            IdentifierMode::FromDesignation => match &written {
                Ok(n) => format!("{head}{n}"),
                Err(_) => designation.clone(),
            },
            _ => continue,
        };
        if key_of(key) != value {
            set.push((key, value));
        }
    }
    for (k, v) in set {
        o.props.insert_raw(k, 0, Value::Text(v));
    }
}

/// How a copy is numbered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Numbers {
    /// Every number goes up (Duplicate).
    Raise,
    /// Only what is taken beside the copy goes up (Paste).
    WhenTaken,
    /// As it was (macros, templates).
    Keep,
}

/// Renumbers copy `o` of definition `d` below `parent` (PRE-006, PRE-012).
fn renumber(doc: &Document, d: &Definition, o: &mut Object, how: Numbers, zeros: bool) {
    let beside: Vec<&Object> = o
        .parent
        .map(|p| sg::children(doc, p))
        .unwrap_or_default()
        .into_iter()
        .filter(|s| s.id != o.id)
        .collect();
    let next = |key: &str, text: &str| {
        let taken = |t: &str| beside.iter().any(|s| s.text(key) == t);
        if text.is_empty() || how == Numbers::Keep || how == Numbers::WhenTaken && !taken(text) {
            text.to_string()
        } else {
            d.config.counting.next(text, zeros, &taken)
        }
    };
    let mut set = vec![(
        sg::DESIGNATION_KEY,
        next(sg::DESIGNATION_KEY, o.text(sg::DESIGNATION_KEY)),
    )];
    for key in rule_keys() {
        if d.config.rule(key).mode() == IdentifierMode::Consecutive && !o.text(key).is_empty() {
            set.push((key, next(key, o.text(key))));
        }
    }
    for (k, v) in set {
        o.props.insert_raw(k, 0, Value::Text(v));
    }
    if how != Numbers::Keep {
        identifiers_from_designation(d, o);
    }
}

/// The designation offered for a new segment of `definition` below `parent` (PRE-006,
/// "designation numbering"): the last one's of the same definition there with the next
/// number, or the start value.
pub fn proposed_designation(doc: &Document, parent: ObjectId, definition: &str) -> String {
    let Some(d) = sg::definition(doc, definition).map(Definition::of) else {
        return String::new();
    };
    let beside = sg::children(doc, parent);
    let taken = |t: &str| beside.iter().any(|s| s.text(sg::DESIGNATION_KEY) == t);
    let c = &d.config.counting;
    beside
        .iter()
        .rev()
        .filter(|s| s.text(sg::DEFINITION_KEY) == definition)
        .map(|s| s.text(sg::DESIGNATION_KEY))
        .find(|t| !c.split(t).1.is_empty())
        .map_or_else(
            || c.write(c.start, "", true),
            |last| c.next(last, true, &taken),
        )
}

/// Rename (PRE-012): the changes designating segment `id` `designation`, the identifiers
/// that follow the designation with it. A PCT loop's designation is composed (PRE-007).
pub fn rename(doc: &Document, id: ObjectId, designation: &str) -> Result<Vec<Change>, String> {
    let o = doc
        .get(id)
        .filter(|o| o.class == sg::CLASS)
        .ok_or("Rename a segment")?;
    if pct::is_loop(doc, o) || pct::is_loop_function(doc, o) {
        return Err("A PCT loop's designation follows its components: change them".into());
    }
    let mut new = o.clone();
    new.props.insert_raw(
        sg::DESIGNATION_KEY,
        0,
        Value::Text(designation.trim().into()),
    );
    if let Some(d) = sg::definition_of(doc, o).map(Definition::of) {
        identifiers_from_designation(&d, &mut new);
    }
    Ok(difference(o, &new))
}

/// The changes making `old` what `new` is.
pub fn difference(old: &Object, new: &Object) -> Vec<Change> {
    let mut out: Vec<Change> = new
        .props
        .iter()
        .filter(|(k, slot, v)| old.props.get(k, *slot) != Some(*v))
        .map(|(k, slot, v)| Change::SetProp {
            id: old.id,
            key: k.to_string(),
            slot,
            value: Some(v.clone()),
        })
        .collect();
    out.extend(
        old.props
            .iter()
            .filter(|(k, slot, _)| new.props.get(k, *slot).is_none())
            .map(|(k, slot, _)| Change::SetProp {
                id: old.id,
                key: k.to_string(),
                slot,
                value: None,
            }),
    );
    out
}

/// What a copy of segments `ids` takes along (PRE-005, PRE-018, PRE-019): their whole
/// sub-structure with PLC rows, templates and parts; links only when what they point at is
/// copied too; the user's definitions and the segment templates they use, those of
/// subordinate templates included. Pages and placements stay with the original.
pub fn contents(doc: &Document, ids: &[ObjectId]) -> Vec<Object> {
    let ids: Vec<ObjectId> = ids
        .iter()
        .copied()
        .filter(|id| doc.get(*id).is_some_and(|o| o.class == sg::CLASS))
        .collect();
    let all: Vec<ObjectId> = branch(doc, &ids)
        .into_iter()
        .filter(|id| doc.get(*id).is_some_and(|o| o.class == sg::CLASS))
        .collect();
    contents_of(doc, &all)
}

/// [`contents`] of segments `ids` alone, without the segments below them.
pub fn contents_of(doc: &Document, ids: &[ObjectId]) -> Vec<Object> {
    let mut out: Vec<Object> = Vec::new();
    for id in ids {
        let Some(o) = doc.get(*id) else { continue };
        let own = doc
            .children(*id)
            .filter(|c| owned(c) && c.class != sg::CLASS)
            .filter(|c| !sg::is_link(c) || sg::link_target(c).is_some_and(|t| ids.contains(&t)));
        out.extend(std::iter::once(o).chain(own).cloned().map(|mut o| {
            o.props.remove(planning::PAGES_KEY, 0);
            o
        }));
    }
    let mut names: Vec<String> = Vec::new();
    let mut todo: Vec<(st::Kind, String)> = Vec::new();
    for o in out.iter().filter(|o| o.class == sg::CLASS) {
        names.push(o.text(sg::DEFINITION_KEY).to_string());
        for k in st::Kind::ALL {
            todo.push((k, o.text(k.reference_key()).trim().to_string()));
        }
    }
    let mut templates: Vec<&Object> = Vec::new();
    while let Some((kind, name)) = todo.pop() {
        let Some(t) = st::find_kind(doc, kind, &name) else {
            continue;
        };
        if templates.iter().any(|x| x.id == t.id) {
            continue;
        }
        templates.push(t);
        names.push(t.text(sg::DEFINITION_KEY).to_string());
        todo.extend(
            st::children_names(t)
                .into_iter()
                .map(|c| (st::Kind::Segment, c)),
        );
    }
    for t in templates {
        out.push(t.clone());
        out.extend(pr::references(doc, t.id).into_iter().cloned());
    }
    names.sort();
    names.dedup();
    out.extend(
        names
            .iter()
            .filter_map(|n| sg::definition(doc, n))
            .filter(|d| !Definition::of(d).is_builtin())
            .cloned(),
    );
    out
}

/// Where a copied segment goes (PRE-054): the project's segment takes its place, or it is
/// inserted below one, with everything below it that goes nowhere else.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Destination {
    Same(ObjectId),
    Below(ObjectId),
}

/// What [`insert_to`] did: which object each copied one became, and the changes.
#[derive(Debug, Clone, Default)]
pub struct Inserted {
    pub map: BTreeMap<ObjectId, ObjectId>,
    pub changes: Vec<Change>,
}

/// The changes inserting [`contents`] `objects` below `parent` (PRE-012, PRE-019). Returns
/// the copies of the topmost segments.
pub fn insert(
    doc: &Document,
    parent: ObjectId,
    objects: &[Object],
    how: Numbers,
    loops: &pct::Numbering,
) -> Result<(Vec<ObjectId>, Vec<Change>), String> {
    let tops: Vec<ObjectId> = tops(objects).iter().map(|o| o.id).collect();
    if tops.is_empty() {
        return Err("There are no segments to insert".into());
    }
    let to = tops
        .iter()
        .map(|t| (*t, Destination::Below(parent)))
        .collect();
    let done = insert_to(doc, objects, &to, how, loops)?;
    Ok((tops.iter().map(|t| done.map[t]).collect(), done.changes))
}

/// The segments among `objects` whose superior is not.
pub fn tops(objects: &[Object]) -> Vec<&Object> {
    let segments: BTreeSet<ObjectId> = objects
        .iter()
        .filter(|o| o.class == sg::CLASS)
        .map(|o| o.id)
        .collect();
    objects
        .iter()
        .filter(|o| o.class == sg::CLASS && o.parent.is_none_or(|p| !segments.contains(&p)))
        .collect()
}

/// The changes inserting [`contents`] `objects` where `to` says (PRE-054): a segment
/// without a destination goes with its superior, or is left out where that is. Fresh ids,
/// links and connection ends inside the copy pointing at the copies; definitions and
/// segment templates the project lacks are added, existing ones stay as they are.
pub fn insert_to(
    doc: &Document,
    objects: &[Object],
    to: &BTreeMap<ObjectId, Destination>,
    how: Numbers,
    loops: &pct::Numbering,
) -> Result<Inserted, String> {
    let root = doc
        .of_class(crate::props::class::PROJECT)
        .next()
        .ok_or("no project")?
        .id;
    // Superiors first, so a copy's neighbours are there to be counted.
    let mut order: Vec<&Object> = tops(objects);
    let mut k = 0;
    while k < order.len() {
        let id = order[k].id;
        order.extend(objects.iter().filter(|o| o.parent == Some(id) && owned(o)));
        k += 1;
    }
    // The copies: with their parents, and whether those were there before.
    let mut map: BTreeMap<ObjectId, ObjectId> = BTreeMap::new();
    let mut below: Vec<(&Object, ObjectId, bool)> = Vec::new();
    for o in order {
        let (parent, there) = match to.get(&o.id) {
            Some(Destination::Same(id)) => {
                let t = doc.get(*id).ok_or("No such segment")?;
                if sg::basic_of(doc, t).is_none() {
                    return Err("Assign a segment to a segment".into());
                }
                map.insert(o.id, *id);
                continue;
            }
            Some(Destination::Below(p)) => (*p, true),
            None => match o.parent.and_then(|p| Some((p, *map.get(&p)?))) {
                // What a segment that takes a copy's place owns stays its own.
                Some((_, p)) if doc.get(p).is_some() && o.class != sg::CLASS => continue,
                Some((_, p)) => (p, doc.get(p).is_some()),
                None => continue,
            },
        };
        map.insert(o.id, ObjectId::new());
        below.push((o, parent, there));
    }
    let mut scratch = doc.clone();
    let mut out: Vec<Change> = Vec::new();
    // Only the definitions and templates of what is inserted come along.
    let used = contents_used(objects, below.iter().map(|(o, _, _)| *o));
    // PRE-006: definitions copied along come "not to be used anymore"; what is copied may
    // still have them, so the insertion rules look past the flag.
    let definitions: Vec<Definition> = used
        .iter()
        .filter(|o| o.class == sg::DEFINITION_CLASS)
        .map(|o| Definition::of(o))
        .collect();
    for c in sg::import(doc, root, definitions, false) {
        apply_to(&mut scratch, &c);
        out.push(c);
    }
    for t in used.iter().filter(|o| o.class == st::CLASS) {
        if st::find(&scratch, t.text(st::NAME_KEY)).is_some() {
            continue;
        }
        let mut c = (*t).clone();
        c.id = ObjectId::new();
        c.parent = Some(root);
        let parts = objects
            .iter()
            .filter(|r| r.class == pr::CLASS && r.parent == Some(t.id))
            .cloned()
            .map(|mut r| {
                r.id = ObjectId::new();
                r.parent = Some(c.id);
                r
            })
            .collect::<Vec<_>>();
        for o in std::iter::once(c).chain(parts) {
            let c = Change::Insert(o);
            apply_to(&mut scratch, &c);
            out.push(c);
        }
    }
    let mut pct_ids = Vec::new();
    for (o, parent, there) in below {
        if o.class == sg::CLASS && there {
            if let Some(e) = sg::place_problem(&scratch, parent, o.text(sg::DEFINITION_KEY)) {
                return Err(e);
            }
            let object = scratch.get(parent).is_some_and(|p| {
                p.class == sg::CLASS
                    && sg::chain(&scratch, p)
                        .iter()
                        .any(|s| sg::basic_of(&scratch, s) == Some(Basic::PlanningObject))
            });
            let structure = |x: &Object| {
                x.class == sg::CLASS && sg::basic_of(&scratch, x) == Some(Basic::StructureSegment)
            };
            let within = |x: &Object| {
                let mut at = Some(x);
                while let Some(y) = at {
                    if y.id == o.id {
                        return true;
                    }
                    at = y.parent.and_then(|p| objects.iter().find(|z| z.id == p));
                }
                false
            };
            if object && objects.iter().any(|x| structure(x) && within(x)) {
                return Err("Structure segments are not inserted below a planning object".into());
            }
        }
        let mut c = o.clone();
        c.id = map[&o.id];
        c.parent = Some(parent);
        if c.class == sg::LINK_CLASS {
            let Some(t) = sg::link_target(o).map(|t| map.get(&t).copied().unwrap_or(t)) else {
                continue;
            };
            if scratch.get(t).is_none() && !map.values().any(|m| *m == t) {
                continue;
            }
            c.props
                .insert_raw(sg::LINK_TARGET_KEY, 0, Value::Text(t.to_string()));
        }
        if c.class == sg::CLASS {
            for key in [segment_graphics::SOURCE_KEY, segment_graphics::TARGET_KEY] {
                let Some(end) = segment_graphics::end_of(o, key) else {
                    continue;
                };
                match map.get(&end).copied().or(doc.get(end).map(|e| e.id)) {
                    Some(e) => {
                        c.props.insert_raw(key, 0, Value::Text(e.to_string()));
                    }
                    None => {
                        c.props.remove(key, 0);
                    }
                }
            }
            if let Some(d) = sg::definition_of(&scratch, &c).map(Definition::of) {
                if matches!(d.basic(), Basic::PctLoop | Basic::PctLoopFunction) {
                    pct_ids.push(c.id);
                } else if there || how == Numbers::Raise {
                    renumber(&scratch, &d, &mut c, how, loops.leading_zeros);
                }
            }
        }
        let c = Change::Insert(c);
        apply_to(&mut scratch, &c);
        out.push(c);
    }
    // PRE-007: loops are renumbered by the numbering of their definitions.
    if how != Numbers::Keep {
        let again: Vec<ObjectId> = pct_ids
            .into_iter()
            .filter(|id| how == Numbers::Raise || pct::is_taken(&scratch, *id, loops))
            .collect();
        out.extend(pct::number_branch(&scratch, &again, loops));
    }
    Ok(Inserted { map, changes: out })
}

/// The definitions and segment templates among `objects` that `copied` need, directly or
/// through other templates.
fn contents_used<'a>(
    objects: &'a [Object],
    copied: impl Iterator<Item = &'a Object>,
) -> Vec<&'a Object> {
    let mut definitions: BTreeSet<&str> = BTreeSet::new();
    let mut names: BTreeSet<String> = BTreeSet::new();
    let mut todo: Vec<String> = Vec::new();
    for o in copied.filter(|o| o.class == sg::CLASS) {
        definitions.insert(o.text(sg::DEFINITION_KEY));
        todo.extend(
            st::Kind::ALL
                .iter()
                .map(|k| o.text(k.reference_key()).trim().to_string()),
        );
    }
    while let Some(n) = todo.pop() {
        if n.is_empty() || !names.insert(n.clone()) {
            continue;
        }
        for t in objects
            .iter()
            .filter(|t| t.class == st::CLASS && t.text(st::NAME_KEY) == n)
        {
            definitions.insert(t.text(sg::DEFINITION_KEY));
            todo.extend(st::children_names(t));
        }
    }
    objects
        .iter()
        .filter(|o| match o.class.as_str() {
            sg::DEFINITION_CLASS => definitions.contains(Definition::of(o).name.as_str()),
            st::CLASS => names.contains(o.text(st::NAME_KEY)),
            _ => false,
        })
        .collect()
}

/// Duplicate (PRE-012): the changes copying segment `id` with everything below it beside
/// itself, numbers raised. Links to segments outside the copy stay.
pub fn duplicate(
    doc: &Document,
    id: ObjectId,
    loops: &pct::Numbering,
) -> Result<(ObjectId, Vec<Change>), String> {
    let o = doc
        .get(id)
        .filter(|o| o.class == sg::CLASS)
        .ok_or("Duplicate a segment")?;
    let parent = o.parent.ok_or("Duplicate a segment")?;
    let mut objects = contents(doc, &[id]);
    let outside: Vec<Object> = branch(doc, &[id])
        .into_iter()
        .filter(|x| !objects.iter().any(|o| o.id == *x))
        .filter_map(|x| doc.get(x).cloned())
        .collect();
    objects.extend(outside);
    let (tops, changes) = insert(doc, parent, &objects, Numbers::Raise, loops)?;
    Ok((tops[0], changes))
}

/// The definitions segments `ids` can change to (PRE-005): of their common basic kind,
/// except one they all have; none when the kinds differ.
pub fn exchangeable(doc: &Document, ids: &[ObjectId]) -> Vec<String> {
    let segments: Vec<&Object> = ids.iter().filter_map(|id| doc.get(*id)).collect();
    let mut kinds = segments.iter().map(|o| sg::basic_of(doc, o));
    let Some(Some(basic)) = kinds.next() else {
        return Vec::new();
    };
    if !kinds.all(|k| k == Some(basic)) {
        return Vec::new();
    }
    sg::definitions(doc)
        .into_iter()
        .map(Definition::of)
        .filter(|d| d.basic() == basic && !d.do_not_use)
        .map(|d| d.name)
        .filter(|n| !segments.iter().all(|s| s.text(sg::DEFINITION_KEY) == *n))
        .collect()
}

/// Change segment definition (PRE-005): the changes giving segments `ids` definition
/// `name`, with the default values of properties they have none of. What the new definition
/// does not list stays at the segments (PRE-006). A segment template of another definition
/// is refused.
pub fn change_definition(
    doc: &Document,
    ids: &[ObjectId],
    name: &str,
) -> Result<Vec<Change>, String> {
    if !exchangeable(doc, ids).iter().any(|n| n == name) {
        return Err("Segments change to a definition of their own basic kind only".into());
    }
    let d = Definition::of(sg::definition(doc, name).ok_or("No such segment definition")?);
    let mut out = Vec::new();
    for id in ids {
        let o = doc.get(*id).ok_or("No such segment")?;
        if o.text(sg::DEFINITION_KEY) == name {
            continue;
        }
        if let Some(e) = o.parent.and_then(|p| sg::insert_problem(doc, p, name)) {
            return Err(e);
        }
        for c in sg::children(doc, *id) {
            let below = sg::definition_of(doc, c).map(Definition::of);
            if below.is_some_and(|b| !b.insert_in.iter().any(|x| x == name)) {
                return Err(format!(
                    "{} cannot be below {name}",
                    sg::full_designation(doc, c)
                ));
            }
        }
        if !o.text(st::SEGMENT_KEY).is_empty() {
            return Err(format!(
                "{} has a segment template of its definition: remove it first",
                sg::full_designation(doc, o)
            ));
        }
        let mut new = o.clone();
        new.props
            .insert_raw(sg::DEFINITION_KEY, 0, Value::Text(name.into()));
        d.give_defaults(&mut new);
        out.extend(difference(o, &new));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Session;
    use crate::identifier::Block;
    use crate::props::{PropertyRegistry, class};
    use crate::segment_definition::{IdentifierRule, PropertyRow, new_definition, set_definition};

    fn project() -> (Session, ObjectId) {
        let root = Object::new(class::PROJECT);
        let id = root.id;
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        s.commit_system("p", vec![Change::Insert(root)]).unwrap();
        let ch = sg::ensure_builtin(&s.doc, id);
        s.commit_system("defs", ch).unwrap();
        (s, id)
    }

    fn segment(s: &mut Session, parent: ObjectId, kind: Basic, designation: &str) -> ObjectId {
        let (id, ch) = sg::new_segment(&s.doc, parent, &kind.builtin_name(), designation).unwrap();
        s.commit("seg", vec![ch]).unwrap();
        id
    }

    fn set(s: &mut Session, id: ObjectId, key: &str, v: &str) {
        s.commit("set", vec![Change::set(id, key, Value::Text(v.into()))])
            .unwrap();
    }

    fn named<'a>(s: &'a Session, parent: ObjectId, name: &str) -> &'a Object {
        sg::children(&s.doc, parent)
            .into_iter()
            .find(|o| o.text(sg::DESIGNATION_KEY) == name)
            .unwrap_or_else(|| panic!("no {name}"))
    }

    #[test]
    fn a_deleted_segment_takes_what_it_owns() {
        let (mut s, root) = project();
        let a = segment(&mut s, root, Basic::StructureSegment, "A");
        let m = segment(&mut s, a, Basic::PlanningObject, "M1");
        let (_, row) = planning::new_plc_row(&s.doc, m, None).unwrap();
        let mut changes = vec![row];
        changes.extend(pr::new_references(m, &[pr::Row::new("P-1", "1")]).unwrap());
        s.commit("data", changes).unwrap();
        s.commit("delete", delete(&s.doc, &[a])).unwrap();
        assert_eq!(s.doc.of_class(planning::PLC_CLASS).count(), 0);
        assert_eq!(s.doc.of_class(pr::CLASS).count(), 0);
        assert_eq!(s.doc.of_class(sg::CLASS).count(), 0);
    }

    #[test]
    fn duplicating_increments_with_everything_owned() {
        // PRE-012 acceptance: duplicating a structure with "M1" gives "M2" with incremented
        // identifiers.
        let (mut s, root) = project();
        let b = segment(&mut s, root, Basic::StructureSegment, "B1");
        let m = segment(&mut s, b, Basic::PlanningObject, "M1");
        let key = sg::component_key(Block::Device);
        set(&mut s, m, key, "M1");
        let (_, row) = planning::new_plc_row(&s.doc, m, None).unwrap();
        s.commit("row", vec![row]).unwrap();
        let (copy, ch) = duplicate(&s.doc, b, &Default::default()).unwrap();
        s.commit("dup", ch).unwrap();
        assert_eq!(s.doc.get(copy).unwrap().text(sg::DESIGNATION_KEY), "B2");
        let inner = named(&s, copy, "M2");
        assert_eq!(inner.text(key), "M2");
        assert_eq!(planning::plc_rows(&s.doc, inner.id).len(), 1);
        // The next one passes over what is taken.
        let (again, ch) = duplicate(&s.doc, b, &Default::default()).unwrap();
        s.commit("dup", ch).unwrap();
        assert_eq!(s.doc.get(again).unwrap().text(sg::DESIGNATION_KEY), "B3");
    }

    #[test]
    fn moving_follows_the_insertion_rules() {
        // PRE-002 acceptance: no structure segment below a planning object, moved neither.
        let (mut s, root) = project();
        let a = segment(&mut s, root, Basic::StructureSegment, "A");
        let b = segment(&mut s, root, Basic::StructureSegment, "B");
        let m = segment(&mut s, a, Basic::PlanningObject, "M");
        assert!(move_to(&s.doc, &[b], m).is_err());
        assert!(move_to(&s.doc, &[a], a).is_err());
        s.commit("in b", move_to(&s.doc, &[a], b).unwrap()).unwrap();
        assert!(move_to(&s.doc, &[b], a).is_err(), "below its own branch");
        assert!(move_to(&s.doc, &[m], root).is_err());
        s.commit("m", move_to(&s.doc, &[m], b).unwrap()).unwrap();
        assert_eq!(s.doc.get(m).unwrap().parent, Some(b));
    }

    #[test]
    fn links_are_copied_only_with_their_target() {
        // PRE-018.
        let (mut s, root) = project();
        let a = segment(&mut s, root, Basic::StructureSegment, "A");
        let b = segment(&mut s, root, Basic::StructureSegment, "B");
        let to = segment(&mut s, root, Basic::StructureSegment, "To");
        let (_, l) = sg::new_link(&s.doc, a, b).unwrap();
        s.commit("link", vec![l]).unwrap();
        let alone = contents(&s.doc, &[a]);
        assert!(!alone.iter().any(sg::is_link));
        let both = contents(&s.doc, &[a, b]);
        let (tops, ch) =
            insert(&s.doc, to, &both, Numbers::WhenTaken, &Default::default()).unwrap();
        s.commit("paste", ch).unwrap();
        assert_eq!(tops.len(), 2);
        let link = s.doc.children(named(&s, to, "A").id).next().unwrap();
        assert_eq!(sg::link_target(link), Some(named(&s, to, "B").id));
    }

    #[test]
    fn copies_bring_their_definitions_to_another_project() {
        // PRE-005: "used user-defined definitions are copied along"; PRE-006: flagged.
        let (mut s, root) = project();
        let mut d = Definition::builtin(Basic::StructureSegment);
        d.name = "ACME.Hall".into();
        let (_, ch) = new_definition(root, &d);
        s.commit("def", vec![ch]).unwrap();
        let (hall, ch) = sg::new_segment(&s.doc, root, "ACME.Hall", "H1").unwrap();
        s.commit("hall", vec![ch]).unwrap();
        let t = st::Template {
            name: "Pump".into(),
            description: String::new(),
            kind: st::Kind::Segment,
            definition: Basic::PlanningObject.builtin_name(),
            values: Default::default(),
            parts: vec![("P-1".into(), "1".into())],
            children: Vec::new(),
        };
        // The hall may hold planning objects.
        let object = sg::definition(&s.doc, &Basic::PlanningObject.builtin_name()).unwrap();
        let mut od = Definition::of(object);
        od.insert_in.push("ACME.Hall".into());
        let ch = set_definition(&s.doc, object.id, &od);
        s.commit("allow", ch).unwrap();
        let (tid, ch) = st::create(&s.doc, root, &t).unwrap();
        s.commit("template", ch).unwrap();
        let p = {
            let (id, ch) =
                sg::new_segment(&s.doc, hall, &Basic::PlanningObject.builtin_name(), "P").unwrap();
            s.commit("p", vec![ch]).unwrap();
            id
        };
        let ch = st::assign(&s.doc, p, tid).unwrap();
        s.commit_system("assign", ch).unwrap();

        let objects = contents(&s.doc, &[hall]);
        let (mut other, root2) = project();
        let n = Default::default();
        let (tops, ch) = insert(&other.doc, root2, &objects, Numbers::Keep, &n).unwrap();
        other.commit_system("insert", ch).unwrap();
        let def = sg::definition(&other.doc, "ACME.Hall").unwrap();
        assert!(Definition::of(def).do_not_use);
        let copy = named(&other, tops[0], "P");
        assert_eq!(copy.text(st::SEGMENT_KEY), "Pump");
        let template = st::find(&other.doc, "Pump").unwrap();
        assert_eq!(planning::parts(&other.doc, template).len(), 1);
        // Once more: nothing is added twice.
        let (_, ch) = insert(&other.doc, root2, &objects, Numbers::WhenTaken, &n).unwrap();
        other.commit_system("insert", ch).unwrap();
        assert_eq!(st::templates(&other.doc).len(), 1);
        named(&other, root2, "H2");
    }

    #[test]
    fn identifiers_follow_the_designation_by_rule() {
        // PRE-006, "Numbering / availability".
        let (mut s, root) = project();
        let name = Basic::StructureSegment.builtin_name();
        let o = sg::definition(&s.doc, &name).unwrap();
        let mut d = Definition::of(o);
        d.config.counting.min_digits = 3;
        let place = sg::component_key(Block::LocationDesignation);
        let function = sg::component_key(Block::FunctionDesignation);
        let site = sg::component_key(Block::InstallationSite);
        for (key, mode) in [
            (place, IdentifierMode::NumberOfDesignation),
            (function, IdentifierMode::FromDesignation),
            (site, IdentifierMode::None),
        ] {
            use crate::format::Choice;
            d.config.set_rule(IdentifierRule {
                key: key.into(),
                protected: false,
                mode: mode.code(),
            });
        }
        d.config.properties.push(PropertyRow {
            default: Some(Value::Text("steel".into())),
            ..PropertyRow::new("pre_planning_item_number")
        });
        let ch = set_definition(&s.doc, o.id, &d);
        s.commit("def", ch).unwrap();
        let a = segment(&mut s, root, Basic::StructureSegment, "Hall 7");
        let o = s.doc.get(a).unwrap();
        assert_eq!(o.text(place), "007");
        assert_eq!(o.text(function), "Hall 007");
        assert_eq!(o.text("pre_planning_item_number"), "steel");
        set(&mut s, a, site, "S1");
        let (copy, ch) = duplicate(&s.doc, a, &Default::default()).unwrap();
        s.commit("dup", ch).unwrap();
        let o = s.doc.get(copy).unwrap();
        assert_eq!(o.text(sg::DESIGNATION_KEY), "Hall 008");
        assert_eq!((o.text(place), o.text(site)), ("008", "S1"));
        let ch = rename(&s.doc, copy, "Yard 2").unwrap();
        s.commit("rename", ch).unwrap();
        assert_eq!(s.doc.get(copy).unwrap().text(function), "Yard 002");
        assert_eq!(proposed_designation(&s.doc, root, &name), "Yard 003");
        assert_eq!(proposed_designation(&s.doc, a, &name), "001");
    }

    #[test]
    fn a_definition_changes_within_its_kind() {
        // PRE-005 "change segment definition".
        let (mut s, root) = project();
        let mut d = Definition::builtin(Basic::StructureSegment);
        d.name = "ACME.Hall".into();
        let (_, ch) = new_definition(root, &d);
        s.commit("def", vec![ch]).unwrap();
        let a = segment(&mut s, root, Basic::StructureSegment, "A");
        let m = segment(&mut s, a, Basic::PlanningObject, "M");
        assert!(exchangeable(&s.doc, &[a, m]).is_empty(), "kinds differ");
        assert_eq!(exchangeable(&s.doc, &[a]), ["ACME.Hall"]);
        let e = change_definition(&s.doc, &[a], "ACME.Hall").unwrap_err();
        assert!(e.contains("cannot be below"), "{e}");
        let ch = delete(&s.doc, &[m]);
        s.commit("m", ch).unwrap();
        let ch = change_definition(&s.doc, &[a], "ACME.Hall").unwrap();
        s.commit_system("change", ch).unwrap();
        assert_eq!(s.doc.get(a).unwrap().text(sg::DEFINITION_KEY), "ACME.Hall");
    }
}
