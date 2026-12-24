//! Groups and blocks of page elements (T2.18; spec GED-025, GED-028, GED-056; ADR-0011):
//! objects of class `group` or `block` under the page, joined by their members' `group`
//! property, nesting as groups name their own group.

use std::collections::HashSet;

use crate::command::Change;
use crate::object::{Document, Object, ObjectId};
use crate::props::class;
use crate::value::Value;

/// The group (or block) an element, group or block belongs to.
pub const GROUP_KEY: &str = "group";
/// User setting: whether groups are honoured (GED-025).
pub const GROUPING_SETTING: &str = "user.graphics.grouping";
/// A block's name, written to DXF (GED-056).
pub const BLOCK_NAME_KEY: &str = "block_name";
/// A protected group (MAC-004): made when a macro is inserted; its members keep editable
/// properties but are neither moved, nor deleted, nor ungrouped one by one, whatever the
/// grouping setting says. Removing the flag first (project compression) lifts it.
pub const PROTECTED_KEY: &str = "protected_group";

/// A device group (FUN-021): a group made in a macro project joining a multi-line (or P&I)
/// main function and a pair cross-reference main function of other DTs into one device,
/// with graphical components and elements beside them.
pub const DEVICE_GROUP_KEY: &str = "device_group";

/// Whether `o` is a device group (FUN-021).
pub fn is_device_group(o: &Object) -> bool {
    o.class == class::GROUP && matches!(o.get(DEVICE_GROUP_KEY), Some(Value::Bool(true)))
}

/// Whether pair cross-reference function `o` may head its device in a device group (FUN-021):
/// it is its main function, or none is, as with a solenoid just placed on a fluid schematic
/// (FLU-025).
fn heads_pair(doc: &Document, o: &Object) -> bool {
    use crate::function::Function;
    let blocks = crate::device_tag::blocks_of(o);
    Function(o).is_main()
        || !doc.of_class(crate::function::CLASS).any(|x| {
            x.id != o.id && Function(x).is_main() && crate::device_tag::blocks_of(x) == blocks
        })
}

/// Why elements `ids` cannot be a device group (FUN-021): exactly one main function in
/// multi-line or P&I representation and exactly one in pair cross-reference representation;
/// besides them only graphical components and graphic elements.
pub fn check_device_group(doc: &Document, ids: &[ObjectId]) -> Result<(), String> {
    use crate::function::{Function, Representation as R};
    let mut schematic = 0;
    let mut pair = 0;
    for o in ids.iter().filter_map(|id| doc.get(*id)) {
        if o.class != crate::function::CLASS {
            continue;
        }
        let f = Function(o);
        match f.representation() {
            R::Graphical => {}
            R::MultiLine | R::PAndI if f.is_main() => schematic += 1,
            R::PairCrossReference if heads_pair(doc, o) => pair += 1,
            r => {
                return Err(format!(
                    "A device group takes only main functions and graphical components: {} is a{} {} function",
                    crate::device_tree::function_label(o),
                    if f.is_main() { "" } else { "n auxiliary" },
                    r.label()
                ));
            }
        }
    }
    if schematic != 1 {
        return Err(format!(
            "A device group needs exactly one main function in multi-line or P&I representation, not {schematic}"
        ));
    }
    if pair != 1 {
        return Err(format!(
            "A device group needs exactly one main function in pair cross-reference representation, not {pair}"
        ));
    }
    Ok(())
}

/// A new device group on `page` of `units` (FUN-021); check the elements first.
pub fn device_group(doc: &Document, page: ObjectId, units: &[ObjectId]) -> (ObjectId, Vec<Change>) {
    use crate::function::{CLASS, Function, MAIN_KEY, Representation};
    let (id, mut changes) = group(page, units, None);
    if let Some(Change::Insert(g)) = changes.first_mut() {
        g.props.insert_raw(DEVICE_GROUP_KEY, 0, Value::Bool(true));
    }
    // The solenoid becomes the main function the group takes it for.
    changes.extend(
        units
            .iter()
            .flat_map(|u| members(doc, *u))
            .filter_map(|m| doc.get(m))
            .filter(|o| {
                o.class == CLASS
                    && Function(o).representation() == Representation::PairCrossReference
                    && !Function(o).is_main()
            })
            .map(|o| Change::set(o.id, MAIN_KEY, Value::Bool(true))),
    );
    (id, changes)
}

/// The device group element `id` is in, if any (FUN-021).
pub fn device_group_of(doc: &Document, id: ObjectId) -> Option<ObjectId> {
    chain(doc, id)
        .into_iter()
        .find(|g| is_device_group(g))
        .map(|g| g.id)
}

/// The functions of device group `group`, placed or not: its multi-line (or P&I) main
/// function first, then the pair cross-reference one. Its graphical components and graphics
/// are not among them.
pub fn device_group_functions(doc: &Document, group: ObjectId) -> Vec<ObjectId> {
    use crate::function::{Function, Representation as R};
    let mut found: Vec<(u8, ObjectId)> = doc
        .of_class(crate::function::CLASS)
        .filter(|o| Function(o).is_logical() && chain(doc, o.id).iter().any(|g| g.id == group))
        .map(|o| {
            let rank = match Function(o).representation() {
                R::MultiLine | R::PAndI => 0,
                R::PairCrossReference => 1,
                _ => 2,
            };
            (rank, o.id)
        })
        .collect();
    found.sort();
    found.into_iter().map(|(_, id)| id).collect()
}

/// The main functions of the device group `group`: its multi-line (or P&I) main function and
/// its pair cross-reference one.
pub fn device_group_mains(doc: &Document, group: ObjectId) -> Option<(ObjectId, ObjectId)> {
    use crate::function::{Function, Representation as R};
    let mains: Vec<Function<'_>> = device_group_functions(doc, group)
        .into_iter()
        .filter_map(|id| doc.get(id))
        .map(Function)
        .filter(Function::is_main)
        .collect();
    let of = |wanted: &[R]| {
        mains
            .iter()
            .find(|f| wanted.contains(&f.representation()))
            .map(|f| f.0.id)
    };
    Some((
        of(&[R::MultiLine, R::PAndI])?,
        of(&[R::PairCrossReference])?,
    ))
}

/// `ids` with the other functions of the device groups they are in (FUN-021: a group's
/// placement is removed, and an unplaced group placed, as a whole).
pub fn with_device_groups(doc: &Document, ids: &[ObjectId]) -> Vec<ObjectId> {
    let mut out = ids.to_vec();
    for g in ids.iter().filter_map(|id| device_group_of(doc, *id)) {
        for f in device_group_functions(doc, g) {
            if !out.contains(&f) {
                out.push(f);
            }
        }
    }
    out
}

/// What removing the placement of functions `unplaced` does to their device groups
/// (FUN-021): a group none of whose functions stays placed goes below `root` with them, so
/// they remain one device, and its graphics go. A group keeping a placed function stays.
pub fn unplace_device_groups(doc: &Document, root: ObjectId, unplaced: &[ObjectId]) -> Vec<Change> {
    use crate::function::Function;
    let mut groups: Vec<ObjectId> = unplaced
        .iter()
        .filter_map(|id| device_group_of(doc, *id))
        .collect();
    groups.sort();
    groups.dedup();
    let mut changes = Vec::new();
    for g in groups {
        let functions = device_group_functions(doc, g);
        let stays = |id: &ObjectId| {
            !unplaced.contains(id) && doc.get(*id).is_some_and(|o| Function(o).is_placed(doc))
        };
        if functions.iter().any(stays) {
            continue;
        }
        changes.extend(
            members(doc, g)
                .into_iter()
                .filter(|m| !functions.contains(m))
                .map(Change::Remove),
        );
        changes.push(Change::SetParent {
            id: g,
            parent: Some(root),
        });
    }
    changes
}

/// The change bringing the unplaced device group of function `id` to `page`, where the
/// function is being placed (FUN-021).
pub fn place_device_group(doc: &Document, id: ObjectId, page: ObjectId) -> Option<Change> {
    let g = device_group_of(doc, id)?;
    let on_page = doc
        .get(g)?
        .parent
        .and_then(|p| doc.get(p))
        .is_some_and(|p| p.class == class::PAGE);
    (!on_page).then_some(Change::SetParent {
        id: g,
        parent: Some(page),
    })
}

/// Whether `o` is a protected group (MAC-004).
pub fn is_protected(o: &Object) -> bool {
    is_group(o) && matches!(o.get(PROTECTED_KEY), Some(Value::Bool(true)))
}

/// Whether `o` is a group or block.
pub fn is_group(o: &Object) -> bool {
    o.class == class::GROUP || o.class == class::BLOCK
}

/// The group `o` belongs to.
pub fn group_of(o: &Object) -> Option<ObjectId> {
    let id = o.get(GROUP_KEY)?.as_text()?;
    ObjectId::parse(id)
}

/// The groups above `id`, innermost first (stops at a cycle or a missing group).
fn chain(doc: &Document, id: ObjectId) -> Vec<&Object> {
    let mut out: Vec<&Object> = Vec::new();
    let mut at = doc.get(id).and_then(group_of);
    while let Some(g) = at.and_then(|g| doc.get(g)).filter(|g| is_group(g)) {
        if out.iter().any(|o| o.id == g.id) {
            break;
        }
        out.push(g);
        at = group_of(g);
    }
    out
}

/// The outermost named block element `id` is in, with its name: what DXF writes as a block
/// (GED-056).
pub fn named_block_of(doc: &Document, id: ObjectId) -> Option<(ObjectId, &str)> {
    chain(doc, id)
        .into_iter()
        .rev()
        .find(|g| g.class == class::BLOCK && !g.text(BLOCK_NAME_KEY).trim().is_empty())
        .map(|g| (g.id, g.text(BLOCK_NAME_KEY).trim()))
}

/// What picking element `id` picks (GED-025, GED-028): with Grouping on the outermost group
/// or block it is in; with Grouping off (or Shift) the outermost block, else the element.
pub fn unit_of(doc: &Document, id: ObjectId, grouping: bool) -> ObjectId {
    let chain = chain(doc, id);
    if grouping {
        return chain.last().map_or(id, |g| g.id);
    }
    // A protected group is picked as one, as blocks are (MAC-004: it cannot be bypassed).
    chain
        .iter()
        .rev()
        .find(|g| g.class == class::BLOCK || is_protected(g))
        .map_or(id, |g| g.id)
}

/// The elements of `unit`: itself when it is an element, else every element in it, nested
/// groups included.
pub fn members(doc: &Document, unit: ObjectId) -> Vec<ObjectId> {
    match doc.get(unit) {
        Some(o) if !is_group(o) => vec![unit],
        Some(g) => {
            let page = g.parent;
            doc.iter()
                .filter(|o| o.parent == page && crate::graphics::is_element(o))
                .filter(|o| chain(doc, o.id).iter().any(|c| c.id == unit))
                .map(|o| o.id)
                .collect()
        }
        None => Vec::new(),
    }
}

/// The rank of a representation type when a group's properties pick one function (GED-012):
/// multi-line first, then overview, pair cross-reference, fluid power, single-line, P&I and
/// external; graphical components never take part.
fn rank(r: crate::function::Representation) -> Option<usize> {
    use crate::function::Representation as R;
    [
        R::MultiLine,
        R::Overview,
        R::PairCrossReference,
        R::FluidPower,
        R::SingleLine,
        R::PAndI,
        R::External,
        R::Topology,
        R::Functional,
    ]
    .iter()
    .position(|x| *x == r)
}

/// The function a group's properties edit (GED-012): the function `clicked`, when it is
/// one of the group's and not graphical; else the group's function of the highest-ranking
/// representation type. None when the group holds no such function (it is edited as a
/// block).
pub fn property_target(
    doc: &Document,
    unit: ObjectId,
    clicked: Option<ObjectId>,
) -> Option<ObjectId> {
    let functions: Vec<&Object> = members(doc, unit)
        .into_iter()
        .filter_map(|id| doc.get(id))
        .filter(|o| o.class == crate::function::CLASS)
        .filter(|o| rank(crate::function::Function(o).representation()).is_some())
        .collect();
    if let Some(c) = clicked
        && functions.iter().any(|o| o.id == c)
    {
        return Some(c);
    }
    functions
        .into_iter()
        .min_by_key(|o| (rank(crate::function::Function(o).representation()), o.id))
        .map(|o| o.id)
}

/// A new group (or `block`, with its name) on `page` of `units` (elements, groups or blocks
/// not in any other group): its id and the changes.
pub fn group(page: ObjectId, units: &[ObjectId], block: Option<&str>) -> (ObjectId, Vec<Change>) {
    let mut g = Object::new(if block.is_some() {
        class::BLOCK
    } else {
        class::GROUP
    });
    g.parent = Some(page);
    if let Some(name) = block {
        g.props
            .insert_raw(BLOCK_NAME_KEY, 0, Value::Text(name.to_string()));
    }
    let id = g.id;
    let mut changes = vec![Change::Insert(g)];
    changes.extend(
        units
            .iter()
            .map(|u| Change::set(*u, GROUP_KEY, Value::Text(id.to_string()))),
    );
    (id, changes)
}

/// Block `name` around `elements` before they are on a page: added to them.
pub fn block_of(elements: &mut Vec<Object>, name: &str) {
    let Some(first) = elements.first() else {
        return;
    };
    let mut b = Object::new(class::BLOCK);
    b.parent = first.parent;
    b.props
        .insert_raw(BLOCK_NAME_KEY, 0, Value::Text(name.to_string()));
    for e in elements.iter_mut().filter(|e| group_of(e).is_none()) {
        e.props
            .insert_raw(GROUP_KEY, 0, Value::Text(b.id.to_string()));
    }
    elements.push(b);
}

/// Ungroup or break up (GED-025, GED-028): one level goes; its members join the group it was
/// in, if any.
pub fn dissolve(doc: &Document, group: ObjectId) -> Vec<Change> {
    let Some(g) = doc.get(group).filter(|g| is_group(g)) else {
        return Vec::new();
    };
    let above = group_of(g).map(|a| Value::Text(a.to_string()));
    let mut changes: Vec<Change> = doc
        .iter()
        .filter(|o| o.parent == g.parent && group_of(o) == Some(group))
        .map(|o| Change::SetProp {
            id: o.id,
            key: GROUP_KEY.into(),
            slot: 0,
            value: above.clone(),
        })
        .collect();
    changes.push(Change::Remove(group));
    changes
}

/// The groups and blocks on `page` left without elements once `removed` are gone.
pub fn emptied(doc: &Document, page: ObjectId, removed: &HashSet<ObjectId>) -> Vec<ObjectId> {
    let mut alive: HashSet<ObjectId> = HashSet::new();
    for o in doc
        .children(page)
        .filter(|o| crate::graphics::is_element(o))
    {
        if !removed.contains(&o.id) {
            alive.extend(chain(doc, o.id).iter().map(|g| g.id));
        }
    }
    doc.children(page)
        .filter(|o| is_group(o) && !alive.contains(&o.id))
        .map(|o| o.id)
        .collect()
}

/// The groups and blocks above `elements`, for copying with them (ADR-0011): with Grouping on
/// all of them, else only blocks (and the blocks' own groups do not go along).
pub fn groups_of(
    doc: &Document,
    elements: impl IntoIterator<Item = ObjectId>,
    grouping: bool,
) -> Vec<&Object> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for e in elements {
        for g in chain(doc, e) {
            if !grouping && g.class != class::BLOCK && !is_protected(g) {
                break;
            }
            if seen.insert(g.id) {
                out.push(g);
            }
        }
    }
    out
}

/// Refuses `changes` that move, delete or ungroup part of a protected group (MAC-004): its
/// members' geometry changes only when all of them change, a member leaves the group or the
/// project only with the whole group. Clearing the protection in the same changes lifts it.
pub fn guard_protected(doc: &Document, changes: &[Change]) -> Result<(), String> {
    use std::collections::HashMap;
    let lifted: HashSet<ObjectId> = changes
        .iter()
        .filter_map(|c| match c {
            Change::SetProp {
                id,
                key,
                value: None,
                ..
            } if key == PROTECTED_KEY => Some(*id),
            _ => None,
        })
        .collect();
    let protected_of = |id: ObjectId| {
        chain(doc, id)
            .into_iter()
            .rev()
            .find(|g| is_protected(g) && !lifted.contains(&g.id))
            .map(|g| g.id)
    };
    // Per protected group: the members moved, the members deleted (or moved to another
    // page), and those leaving the group; the protected groups removed.
    let mut moved: HashMap<ObjectId, HashSet<ObjectId>> = HashMap::new();
    let mut gone: HashMap<ObjectId, HashSet<ObjectId>> = HashMap::new();
    let mut regrouped: Vec<ObjectId> = Vec::new();
    let mut removed_groups: HashSet<ObjectId> = HashSet::new();
    for c in changes {
        match c {
            Change::SetProp { id, key, .. } if key == crate::graphics::GEOMETRY_KEY => {
                if let Some(g) = protected_of(*id) {
                    moved.entry(g).or_default().insert(*id);
                }
            }
            Change::SetProp { id, key, .. } if key == GROUP_KEY => {
                if protected_of(*id).is_some() {
                    regrouped.push(*id);
                }
            }
            Change::Remove(id) | Change::SetParent { id, .. } => {
                if doc.get(*id).is_some_and(is_protected) && !lifted.contains(id) {
                    removed_groups.insert(*id);
                } else if let Some(g) = protected_of(*id) {
                    gone.entry(g).or_default().insert(*id);
                }
            }
            _ => {}
        }
    }
    let refused = || {
        Err("Part of a protected group cannot be changed graphically: the macro's objects move and go together".to_string())
    };
    let all = |g: ObjectId| -> HashSet<ObjectId> { members(doc, g).into_iter().collect() };
    for (g, touched) in &moved {
        if !all(*g).is_subset(touched) {
            return refused();
        }
    }
    // Ungrouping keeps the members: only their deletion with the whole group lets them go.
    let deleted: HashSet<ObjectId> = gone.values().flatten().copied().collect();
    if regrouped.iter().any(|id| !deleted.contains(id)) {
        return refused();
    }
    for (g, touched) in &gone {
        if !removed_groups.contains(g) || !all(*g).is_subset(touched) {
            return refused();
        }
    }
    for g in &removed_groups {
        if !all(*g).is_subset(gone.get(g).unwrap_or(&HashSet::new())) {
            return refused();
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::apply_raw;

    fn page_with(n: usize) -> (Document, ObjectId, Vec<ObjectId>) {
        let mut doc = Document::new();
        let page = Object::new(class::PAGE);
        let pid = page.id;
        doc.insert(page);
        let ids = (0..n)
            .map(|k| {
                let (id, Change::Insert(o)) = crate::graphics::new_element(
                    pid,
                    seized_geom::Shape::Point {
                        at: seized_geom::pt(k as f64, 0.0),
                    },
                ) else {
                    unreachable!()
                };
                doc.insert(o);
                id
            })
            .collect();
        (doc, pid, ids)
    }

    #[test]
    fn nested_groups_pick_the_outermost_and_dissolve_one_level() {
        // GED-025: groups nest; Ungroup dissolves one level, sub-groups remain.
        let (mut doc, page, e) = page_with(3);
        let (inner, c) = group(page, &e[..2], None);
        apply_raw(&mut doc, c);
        let (outer, c) = group(page, &[inner, e[2]], None);
        apply_raw(&mut doc, c);
        assert_eq!(unit_of(&doc, e[0], true), outer);
        assert_eq!(
            unit_of(&doc, e[0], false),
            e[0],
            "Grouping off: the element"
        );
        let mut all = members(&doc, outer);
        all.sort();
        let mut want = e.clone();
        want.sort();
        assert_eq!(all, want);
        let c = dissolve(&doc, outer);
        apply_raw(&mut doc, c);
        assert!(doc.get(outer).is_none());
        assert_eq!(unit_of(&doc, e[0], true), inner, "the inner group remains");
        assert_eq!(unit_of(&doc, e[2], true), e[2]);
    }

    #[test]
    fn blocks_stay_whole_and_empty_groups_are_found() {
        let (mut doc, page, e) = page_with(3);
        let (block, c) = group(page, &e[..2], Some("Motor"));
        apply_raw(&mut doc, c);
        assert_eq!(
            unit_of(&doc, e[1], false),
            block,
            "a block, Grouping off or not"
        );
        assert_eq!(doc.get(block).unwrap().text(BLOCK_NAME_KEY), "Motor");
        let gone: HashSet<ObjectId> = e[..2].iter().copied().collect();
        assert_eq!(emptied(&doc, page, &gone), [block]);
        assert!(emptied(&doc, page, &HashSet::from([e[0]])).is_empty());
        assert_eq!(groups_of(&doc, [e[0]], false).len(), 1, "blocks copy along");
    }
}

#[cfg(test)]
mod priority_tests {
    use super::*;
    use crate::command::Session;
    use crate::function::{REPRESENTATION_KEY, Representation};
    use crate::props::PropertyRegistry;

    #[test]
    fn a_groups_properties_go_to_its_multi_line_function() {
        // GED-012 acceptance: in a group with a multi-line and a pair cross-reference
        // function, the properties edit the multi-line one; a function clicked wins; a group
        // of graphics only has none. GED-025: symbols can be grouped.
        const COIL: &str = "electrical_engineering/coils_contacts_and_protective_circuits/coil/coil_2_connection_points/coil_general";
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        let mut page = Object::new(class::PAGE);
        let page_id = page.id;
        page.props
            .insert_raw("page_name", 0, Value::Text("1".into()));
        s.commit_system("page", vec![Change::Insert(page)]).unwrap();
        let c = crate::device_tag::Completion::default();
        let mut ids = Vec::new();
        for r in [
            Representation::PairCrossReference,
            Representation::MultiLine,
            Representation::Graphical,
        ] {
            let (id, ch) = crate::function::create(&s.doc, page_id, COIL, &[], &c).unwrap();
            s.commit_system("f", ch).unwrap();
            s.commit_system(
                "r",
                vec![Change::set(id, REPRESENTATION_KEY, Value::Int(r.code()))],
            )
            .unwrap();
            ids.push(id);
        }
        let line = crate::graphics::new_element(
            page_id,
            seized_geom::Shape::Line {
                a: seized_geom::pt(0.0, 0.0),
                b: seized_geom::pt(1.0, 0.0),
            },
        );
        let line_id = line.0;
        s.commit_system("line", vec![line.1]).unwrap();
        let (g, changes) = group(page_id, &[ids[0], ids[1], ids[2], line_id], None);
        s.commit("group", changes).unwrap();
        assert_eq!(unit_of(&s.doc, ids[0], true), g, "symbols join groups");
        assert_eq!(
            property_target(&s.doc, g, None),
            Some(ids[1]),
            "multi-line first"
        );
        assert_eq!(
            property_target(&s.doc, g, Some(line_id)),
            Some(ids[1]),
            "a graphic picks the first"
        );
        assert_eq!(
            property_target(&s.doc, g, Some(ids[2])),
            Some(ids[1]),
            "graphical components never"
        );
        assert_eq!(
            property_target(&s.doc, g, Some(ids[0])),
            Some(ids[0]),
            "the one clicked"
        );
        // A group of graphics only is edited as a block: no function to open.
        let other = crate::graphics::new_element(
            page_id,
            seized_geom::Shape::Line {
                a: seized_geom::pt(0.0, 5.0),
                b: seized_geom::pt(1.0, 5.0),
            },
        );
        s.commit_system("line", vec![other.1]).unwrap();
        let (only, changes) = group(page_id, &[other.0], None);
        s.commit("group", changes).unwrap();
        assert_eq!(property_target(&s.doc, only, None), None);
    }
}
