//! Exchange parts of an enclosure (P3D-042): another enclosure drawn in its place, with
//! everything mounted in the old one on the same spots of the new one's surfaces.
//!
//! What both enclosures have, by function definition and name, stays the same object, so its
//! properties, its signs and what refers to it are kept. What stood on a surface the new
//! enclosure lacks is collected below an "Incorrectly placed" entry of the enclosure, where
//! it was, until the user moves it to its place.

use std::collections::{HashMap, HashSet};

use crate::arrange3d as ar;
use crate::catalogue3d::{self as cat, Drawing, EQUIPMENT_KEY};
use crate::command::{Change, remove_subtree};
use crate::devices3d as d3;
use crate::function;
use crate::logic3d::{self as lg, Kind};
use crate::mechanics3d::{self as m3, Store};
use crate::object::{Document, Object, ObjectId};
use crate::part_reference::{self as pr, Row};
use crate::part_structure as ps;
use crate::placement3d as p3;
use crate::value::Value;
use seized_geom::model3d::Rigid;

/// Marks the entry below an enclosure that collects what cannot be placed in it.
pub const MISPLACED_KEY: &str = "misplaced3d";

/// The enclosure put in the old one's place.
pub struct NewEnclosure<'a> {
    /// Its part, in parts database `db`.
    pub db: &'a Document,
    pub part: ObjectId,
    /// What the part's 3D macro draws; without one it is built from its sizes and tables.
    pub drawing: Option<Drawing<'a>>,
}

/// An exchange, to be committed as a system change since sizes are read-only.
pub struct Exchanged {
    pub changes: Vec<Change>,
    /// The part numbers of accessories the new part does not have.
    pub without: Vec<String>,
    /// The items that have no place in the new enclosure.
    pub unplaced: Vec<ObjectId>,
}

/// Whether item `o` is an enclosure.
pub fn is_enclosure(o: &Object) -> bool {
    p3::is_item(o) && o.text(function::DEFINITION_KEY) == m3::ENCLOSURE_DEFINITION
}

/// Whether item `o` collects what is incorrectly placed.
pub fn is_misplaced(o: &Object) -> bool {
    matches!(o.get(MISPLACED_KEY), Some(Value::Bool(true)))
}

/// Whether `o` came with its enclosure's part.
fn is_equipment(o: &Object) -> bool {
    matches!(o.get(EQUIPMENT_KEY), Some(Value::Bool(true)))
}

fn definition(o: &Object) -> &str {
    o.text(function::DEFINITION_KEY)
}

fn name(o: &Object) -> &str {
    o.text(p3::NAME_KEY)
}

/// The items drawing enclosure `o`, itself first, with their transforms relative to it, and
/// the front left corner of its base.
fn drawn(doc: &Document, o: &Object) -> Result<(Vec<(ObjectId, Rigid)>, Rigid), String> {
    let equipment = |c: &&Object| p3::is_item(c) && is_equipment(c);
    if let Some(corner) = p3::corner(o) {
        let mut out = d3::drawing_of(doc, o);
        let equipped = doc.children(o.id).filter(equipment);
        out.extend(equipped.map(|c| (c.id, p3::placement(c))));
        return Ok((out, corner));
    }
    if !o.text(crate::macros::INSTANCE_KEY).is_empty() {
        return Err("The enclosure was placed without its corner: place it again".into());
    }
    // Built from its size: one body, door and mounting panel each, or as many as its part
    // has. Any more were added.
    let mut out = vec![(o.id, Rigid::IDENTITY)];
    for d in [
        m3::BODY_DEFINITION,
        m3::DOOR_DEFINITION,
        m3::MOUNTING_PANEL_DEFINITION,
    ] {
        let mut parts = doc
            .children(o.id)
            .filter(|c| p3::is_item(c) && definition(c) == d);
        if !doc
            .children(o.id)
            .any(|c| equipment(&c) && definition(c) == d)
        {
            out.extend(parts.next().map(|c| (c.id, p3::placement(c))));
        }
    }
    let equipped = doc.children(o.id).filter(equipment);
    out.extend(equipped.map(|c| (c.id, p3::placement(c))));
    Ok((out, Rigid::IDENTITY))
}

/// Whether an old item and a new one match.
type Same<'a> = &'a dyn Fn(&Object, &Object) -> bool;

/// Pairs `old` with `new`, each once: first those `same` in every respect, then those alike.
fn pair<'a>(
    old: &[&'a Object],
    new: &[&'a Object],
    tests: &[Same<'_>],
) -> Vec<(&'a Object, &'a Object)> {
    let mut out: Vec<(&Object, &Object)> = Vec::new();
    for test in tests {
        for a in old {
            if out.iter().any(|(x, _)| x.id == a.id) {
                continue;
            }
            let free = new
                .iter()
                .find(|b| out.iter().all(|(_, y)| y.id != b.id) && test(a, b));
            out.extend(free.map(|b| (*a, *b)));
        }
    }
    out
}

/// The mounting surfaces among `all` that belong to item `item`.
fn surfaces<'a>(all: impl Iterator<Item = &'a Object>, item: ObjectId) -> Vec<&'a Object> {
    all.filter(|o| o.parent == Some(item) && lg::kind(o) == Some(Kind::MountingSurface))
        .collect()
}

/// Exchange parts (P3D-042): enclosure `id` drawn anew as `to`, on the corner it stands on.
pub fn enclosure(
    doc: &Document,
    id: ObjectId,
    to: &NewEnclosure<'_>,
    store: &mut Store<'_>,
) -> Result<Exchanged, String> {
    let o = doc
        .get(id)
        .filter(|o| is_enclosure(o))
        .ok_or("Select an enclosure")?;
    let space = o.parent.ok_or("the enclosure is in no layout space")?;
    let was = p3::placement(o);
    let (old, corner) = drawn(doc, o)?;
    let base = was.then_inner(&corner);

    let placed = cat::enclosure(doc, (space, &base), to.db, to.part, to.drawing, store)?;
    let mut made: Vec<Object> = placed
        .items
        .into_iter()
        .filter_map(|c| match c {
            Change::Insert(n) => Some(n),
            _ => None,
        })
        .collect();
    let new_root = placed.enclosure;
    // A door gets its surfaces with what is first put on it: the new one needs them too.
    let fitted_door = |i: &ObjectId| {
        doc.get(*i)
            .is_some_and(|d| definition(d) == m3::DOOR_DEFINITION)
            && !surfaces(doc.children(*i), *i).is_empty()
    };
    if old.iter().any(|(i, _)| fitted_door(i)) {
        let bare = made
            .iter()
            .filter(|n| surfaces(made.iter(), n.id).is_empty());
        let added: Vec<Change> = bare.flat_map(|n| m3::door_surfaces(doc, n)).collect();
        made.extend(added.into_iter().filter_map(|c| match c {
            Change::Insert(n) => Some(n),
            _ => None,
        }));
    }

    // What both have.
    let before: Vec<&Object> = old.iter().filter_map(|(i, _)| doc.get(*i)).collect();
    let after: Vec<&Object> = made.iter().filter(|n| p3::is_item(n)).collect();
    let root = |a: &Object, b: &Object| a.id == id && b.id == new_root;
    let inner = |a: &Object, b: &Object| a.id != id && b.id != new_root;
    let kept = pair(
        &before,
        &after,
        &[
            &root,
            &|a, b| inner(a, b) && definition(a) == definition(b) && name(a) == name(b),
            &|a, b| inner(a, b) && definition(a) == definition(b),
        ],
    );
    let stays: HashMap<ObjectId, ObjectId> = kept.iter().map(|(a, b)| (b.id, a.id)).collect();
    let now = |n: ObjectId| stays.get(&n).copied().unwrap_or(n);

    let mut out = placed.stored;
    // Before anything is moved below them.
    for mut n in made.iter().filter(|n| !stays.contains_key(&n.id)).cloned() {
        n.parent = n.parent.map(now);
        out.push(Change::Insert(n));
    }

    let olds: HashSet<ObjectId> = old.iter().map(|(i, _)| *i).collect();
    let from_macro = p3::corner(o).is_some();
    let mut lost: Vec<(ObjectId, Rigid)> = Vec::new();
    for (item, t) in &old {
        let twin = kept.iter().find(|(a, _)| a.id == *item).map(|(_, b)| *b);
        let mine = surfaces(doc.children(*item), *item);
        let theirs = twin.map_or(Vec::new(), |b| surfaces(made.iter(), b.id));
        let same = pair(
            &mine,
            &theirs,
            &[
                &|a, b| a.text(lg::NAME_KEY) == b.text(lg::NAME_KEY),
                &|_, _| mine.len() == 1 && theirs.len() == 1,
            ],
        );
        for c in doc.children(*item) {
            if olds.contains(&c.id) {
                continue;
            }
            // The logic of a macro is the macro's; else all but what was built is the user's.
            let of_drawing = match lg::kind(c) {
                Some(Kind::PlacementArea | Kind::MountingSurface) => true,
                Some(_) => from_macro || twin.is_none(),
                None => false,
            };
            if of_drawing {
                // The user's locked areas and cut-outs go over to the surface in its place.
                let to = same.iter().find(|(a, _)| a.id == c.id && !from_macro);
                let mut goes = remove_subtree(doc, c.id);
                for own in doc.children(c.id).filter(|x| !is_equipment(x)) {
                    if let Some((_, b)) = to {
                        let below: HashSet<ObjectId> = doc.subtree(own.id).into_iter().collect();
                        goes.retain(|g| !matches!(g, Change::Remove(id) if below.contains(id)));
                        out.push(Change::SetParent {
                            id: own.id,
                            parent: Some(b.id),
                        });
                    }
                }
                out.extend(goes);
                continue;
            }
            if !p3::is_item(c) {
                // What belongs to a removed item goes with it.
                if twin.is_none() {
                    out.extend(remove_subtree(doc, c.id));
                }
                continue;
            }
            let surface = ar::carrier(doc, c);
            let match_ = surface.and_then(|s| same.iter().find(|(a, _)| a.id == s.id));
            match (match_, surface, twin) {
                // On the same spot of the same surface.
                (Some((a, b)), ..) => {
                    let on = p3::placement(a).inverse().then_inner(&p3::placement(c));
                    out.extend(p3::set_placement(c.id, &p3::placement(b).then_inner(&on)));
                }
                // On no surface: as far from the item as it was.
                (None, None, Some(_)) => {}
                _ => lost.push((c.id, was.then_inner(t).then_inner(&p3::placement(c)))),
            }
        }
    }

    // The parts of the drawing both have take the new one's shape.
    for (a, b) in &kept {
        if a.id != id {
            let parent = b.parent.map(now);
            if parent != a.parent {
                out.push(Change::SetParent { id: a.id, parent });
            }
        }
        out.extend(p3::set_placement(a.id, &p3::placement(b)));
        let shape = [
            p3::MODEL_KEY,
            p3::CORNER_KEY,
            crate::macros::INSTANCE_KEY,
            crate::macros::SOURCE_FILE_KEY,
            m3::DOOR_SIZE_KEY,
            EQUIPMENT_KEY,
        ];
        for key in shape.iter().chain(&m3::PANEL_SIZE_KEYS) {
            out.push(Change::SetProp {
                id: a.id,
                key: (*key).into(),
                slot: 0,
                value: b.get(key).cloned(),
            });
        }
    }
    let (w, d, h) = placed.size;
    out.push(Change::set(
        id,
        m3::ENCLOSURE_SIZE_KEY,
        Value::Text(format!("{w},{d},{h}")),
    ));

    if !lost.is_empty() {
        let held = doc.children(id).find(|c| is_misplaced(c)).map(|c| c.id);
        let holder = held.unwrap_or_else(|| {
            let mut n = p3::new_item(id, "Incorrectly placed", "", &Rigid::IDENTITY, "");
            n.props.insert_raw(MISPLACED_KEY, 0, Value::Bool(true));
            let holder = n.id;
            out.push(Change::Insert(n));
            holder
        });
        let stands = made
            .iter()
            .find(|n| n.id == new_root)
            .map_or(was, p3::placement);
        for (c, at) in &lost {
            out.push(Change::SetParent {
                id: *c,
                parent: Some(holder),
            });
            out.extend(p3::set_placement(*c, &stands.inverse().then_inner(at)));
        }
    }
    // The rest of the old drawing, what is deepest first.
    for (item, _) in old.iter().rev() {
        if kept.iter().all(|(a, _)| a.id != *item) {
            out.push(Change::Remove(*item));
        }
    }

    // The parts: the enclosure keeps those of its accessories that the new part has too.
    let mut copy = doc.clone();
    crate::collision3d::apply(&mut copy, &out);
    let holder = p3::part_holder(doc, o).id;
    let record = to.db.get(to.part).ok_or("the part no longer exists")?;
    let provided = ps::accessory_parts(to.db, record);
    let mut without = Vec::new();
    let mut given: Vec<(ObjectId, Vec<Row>)> = Vec::new();
    for (item, mut rows) in placed.rows {
        if item != new_root {
            given.push((now(item), rows));
            continue;
        }
        for r in pr::rows(doc, holder).into_iter().skip(1) {
            if rows.iter().any(|n| n.number == r.number) {
                continue;
            }
            if provided.contains(&r.number) {
                rows.push(r);
            } else {
                without.push(r.number);
            }
        }
        given.push((holder, rows));
    }
    // A door or panel of the old part that the new one leaves without a part.
    for (a, _) in &kept {
        if a.id != id && is_equipment(a) && given.iter().all(|(i, _)| *i != a.id) {
            given.push((a.id, Vec::new()));
        }
    }
    for (item, rows) in given {
        if !rows.is_empty() {
            // As a mounting panel, each is its device's main function, which carries parts.
            let main = Change::set(item, function::MAIN_KEY, Value::Bool(true));
            crate::collision3d::apply(&mut copy, std::slice::from_ref(&main));
            out.push(main);
        }
        out.extend(pr::set_rows(&copy, item, &rows)?);
    }
    Ok(Exchanged {
        changes: out,
        without,
        unplaced: lost.into_iter().map(|(c, _)| c).collect(),
    })
}

/// Removes the "Incorrectly placed" entries that `changes` leave empty.
pub fn emptied(doc: &Document, changes: &[Change]) -> Vec<Change> {
    let mut gone: HashSet<ObjectId> = HashSet::new();
    let mut from: HashSet<ObjectId> = HashSet::new();
    for c in changes {
        let id = match c {
            Change::Remove(id) => *id,
            Change::SetParent { id, .. } => *id,
            _ => continue,
        };
        gone.insert(id);
        from.extend(doc.get(id).and_then(|o| o.parent));
    }
    from.into_iter()
        .filter(|p| !gone.contains(p) && doc.get(*p).is_some_and(is_misplaced))
        .filter(|p| doc.children(*p).all(|c| gone.contains(&c.id)))
        .map(Change::Remove)
        .collect()
}

/// Check rule 24015: placements without a mounting surface since their enclosure was
/// exchanged.
pub(crate) fn misplaced_issues(ctx: &crate::check::CheckContext) -> Vec<crate::check::Issue> {
    let doc = ctx.doc;
    doc.of_class(function::CLASS)
        .filter(|o| ctx.in_scope(o))
        .filter(|o| o.parent.and_then(|p| doc.get(p)).is_some_and(is_misplaced))
        .map(|o| {
            let number = crate::check::numbers::PLACEMENT_WITHOUT_SURFACE;
            crate::check::Issue::new(o.id, number, [d3::label(doc, o)])
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalogue3d::tests::{Db, cabinet, store};
    use crate::collision3d::apply;
    use crate::command::Session;
    use crate::devices3d::Body;
    use crate::mechanics3d::EnclosureType;
    use crate::props::{PropertyRegistry, class};
    use seized_geom::view3d::{Vec3, v3};

    /// A project with an enclosure 800 × 300 × 1000 standing at (500, 0, 0), a rail on its
    /// mounting panel and another one on a second panel added to it.
    struct P {
        s: Session,
        enclosure: ObjectId,
        panel: ObjectId,
        rail: ObjectId,
        added: ObjectId,
    }

    fn front(doc: &Document, item: ObjectId) -> &Object {
        surfaces(doc.children(item), item)[0]
    }

    fn rail(s: &mut Session, panel: ObjectId) -> ObjectId {
        let ends = ((100.0, 200.0), (400.0, 200.0));
        let (rail, c) = m3::length_item(
            front(&s.doc, panel),
            m3::LengthKind::MountingRail,
            (35.0, 7.5),
            ends,
            m3::LengthHandle::Center,
            &mut store(),
        )
        .unwrap();
        s.commit("rail", c).unwrap();
        rail
    }

    fn project(kind: EnclosureType) -> P {
        let root = Object::new(class::PROJECT);
        let root_id = root.id;
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        s.commit_system("p", vec![Change::Insert(root)]).unwrap();
        let (space, c) = crate::layout_space::create(&s.doc, root_id, "1", "").unwrap();
        s.commit("ls", vec![c]).unwrap();
        let mut at = Rigid::IDENTITY;
        at.translation = v3(500.0, 0.0, 0.0);
        let size = (800.0, 300.0, 1000.0);
        let (enclosure, panel, c) =
            m3::enclosure(&s.doc, space, &at, size, kind, &mut store()).unwrap();
        s.commit_system("e", c).unwrap();
        let size = (500.0, 500.0, 3.0);
        let (added, c) =
            m3::mounting_panel(&s.doc, &[], enclosure, &at, size, &mut store()).unwrap();
        s.commit_system("a", c).unwrap();
        let rail = rail(&mut s, panel);
        P {
            s,
            enclosure,
            panel,
            rail,
            added,
        }
    }

    /// Where item `id` stands on the panel below it, and in the layout space.
    fn stands(doc: &Document, id: ObjectId) -> (Vec3, Vec3) {
        let o = doc.get(id).unwrap();
        let on = p3::placement(ar::carrier(doc, o).unwrap()).inverse();
        let on = on.then_inner(&p3::placement(o)).translation;
        (on, p3::world(doc, o).translation)
    }

    #[test]
    fn a_larger_enclosure_keeps_what_is_mounted_in_it() {
        // P3D-042: properties and equipment move over unchanged.
        for kind in [EnclosureType::Component, EnclosureType::Body] {
            let mut p = project(kind);
            let before = stands(&p.s.doc, p.rail);
            let sign =
                p.s.doc
                    .get(p.panel)
                    .unwrap()
                    .text(m3::GROUPING_KEY)
                    .to_string();
            let items = |s: &Session| s.doc.iter().filter(|o| p3::is_item(o)).count();
            let n = items(&p.s);
            let mut db = Db::new();
            let part = db.part("New", Some([1000.0, 1200.0, 400.0]));
            if kind == EnclosureType::Body {
                db.set(part, crate::parts::SUBGROUP_KEY, Value::Text("body".into()));
            }
            // The user's locked area on the panel.
            let area =
                crate::collision3d::locked_area(front(&p.s.doc, p.panel), 10.0, 20.0, 30.0, 40.0);
            let area = area.unwrap();
            let area_id = area.id;
            p.s.commit_system("l", vec![Change::Insert(area)]).unwrap();
            let to = NewEnclosure {
                db: &db.0.doc,
                part,
                drawing: None,
            };
            let x = enclosure(&p.s.doc, p.enclosure, &to, &mut store()).unwrap();
            p.s.commit_system("x", x.changes).unwrap();
            let doc = &p.s.doc;
            assert!(x.unplaced.is_empty());
            let on = doc.get(area_id).unwrap().parent;
            assert_eq!(on, Some(front(doc, p.panel).id));
            assert_eq!(items(&p.s), n);
            let panel = doc.get(p.panel).unwrap();
            assert_eq!(m3::panel_size(panel), Some((950.0, 1150.0, 3.0)));
            assert_eq!(panel.text(m3::GROUPING_KEY), sign);
            let o = doc.get(p.enclosure).unwrap();
            assert_eq!(o.text(m3::ENCLOSURE_SIZE_KEY), "1000,400,1200");
            assert_eq!(p3::placement(o).translation.x, 500.0);
            assert_eq!(doc.get(p.rail).unwrap().parent, Some(p.panel));
            // On the same spot of the panel, which stands 100 farther back.
            let after = stands(doc, p.rail);
            assert!((after.0 - before.0).length() < 1e-9);
            assert!((after.1 - before.1 - v3(0.0, 100.0, 0.0)).length() < 1e-9);
            // The panel added by the user is left as it is.
            let added = doc.get(p.added).unwrap();
            assert_eq!(m3::panel_size(added), Some((500.0, 500.0, 3.0)));
            // One surface each, not the old one too.
            assert_eq!(surfaces(doc.children(p.panel), p.panel).len(), 1);
        }
    }

    #[test]
    fn what_has_no_surface_is_listed_as_incorrectly_placed_until_it_is_moved() {
        // P3D-042: a 3D macro without a mounting panel, then back to a built enclosure.
        let mut p = project(EnclosureType::Component);
        let hash = "1".repeat(64);
        let shell = p3::new_item(
            ObjectId::new(),
            "Shell",
            &hash,
            &Rigid::IDENTITY,
            m3::ENCLOSURE_DEFINITION,
        );
        let body = Body {
            elements: vec![shell],
            corner: (0.0, 0.0),
            handle: None,
            source: ("Shell".into(), 'A'),
        };
        let size = (800.0, 300.0, 1000.0);
        let mut db = Db::new();
        let part = db.part("New", Some([800.0, 1000.0, 300.0]));
        let to = NewEnclosure {
            db: &db.0.doc,
            part,
            drawing: Some(Drawing { body: &body, size }),
        };
        let was = stands(&p.s.doc, p.rail).1;
        let x = enclosure(&p.s.doc, p.enclosure, &to, &mut store()).unwrap();
        p.s.commit_system("x", x.changes).unwrap();
        assert_eq!(x.unplaced, [p.rail]);
        let doc = &p.s.doc;
        assert!(doc.get(p.panel).is_none());
        assert!(doc.get(p.added).is_some());
        assert_eq!(doc.get(p.enclosure).unwrap().text(p3::MODEL_KEY), hash);
        let o = doc.get(p.rail).unwrap();
        let holder = doc.get(o.parent.unwrap()).unwrap();
        assert!(is_misplaced(holder) && holder.parent == Some(p.enclosure));
        assert!(
            (p3::world(doc, o).translation - was).length() < 1e-9,
            "where it was"
        );

        // Back: the holder stays while something is in it, and goes with the last.
        let to = NewEnclosure {
            drawing: None,
            ..to
        };
        let x = enclosure(doc, p.enclosure, &to, &mut store()).unwrap();
        assert!(x.unplaced.is_empty());
        let mut copy = doc.clone();
        apply(&mut copy, &x.changes);
        assert!(copy.get(holder.id).is_some());
        let moved = [Change::SetParent {
            id: p.rail,
            parent: Some(p.added),
        }];
        let gone = emptied(doc, &moved);
        assert!(matches!(gone[..], [Change::Remove(id)] if id == holder.id));
        assert!(emptied(doc, &[Change::Remove(p.added)]).is_empty());
    }

    #[test]
    fn the_equipment_of_the_old_part_goes_with_it() {
        // P3D-042, PART-031: to a part with doors, panels and areas of its own, and back.
        let mut p = project(EnclosureType::Component);
        let door_of = |doc: &Document| -> Vec<ObjectId> {
            doc.children(p.enclosure)
                .filter(|c| definition(c) == m3::DOOR_DEFINITION)
                .map(|c| c.id)
                .collect()
        };
        // A lamp on the door, whose surfaces came with it.
        let door = door_of(&p.s.doc)[0];
        let c = m3::door_surfaces(&p.s.doc, p.s.doc.get(door).unwrap());
        p.s.commit_system("d", c).unwrap();
        let on = p3::placement(front(&p.s.doc, door));
        let lamp = p3::new_item(door, "Lamp", &"2".repeat(64), &on, "");
        let lamp_id = lamp.id;
        p.s.commit_system("l", vec![Change::Insert(lamp)]).unwrap();

        let mut db = Db::new();
        let part = cabinet(&mut db);
        let plain = db.part("Plain", Some([800.0, 1000.0, 300.0]));
        let to = |part| NewEnclosure {
            db: &db.0.doc,
            part,
            drawing: None,
        };
        let x = enclosure(&p.s.doc, p.enclosure, &to(part), &mut store()).unwrap();
        assert!(x.unplaced.is_empty());
        p.s.commit_system("x", x.changes).unwrap();
        let doc = &p.s.doc;
        assert_eq!(door_of(doc).len(), 2);
        assert_eq!(doc.get(lamp_id).unwrap().parent, Some(door));
        assert_eq!(pr::rows(doc, door)[0].number, "DOOR");
        let areas = |doc: &Document| doc.of_class(crate::collision3d::LOCKED_CLASS).count();
        assert_eq!(areas(doc), 2);

        let x = enclosure(doc, p.enclosure, &to(plain), &mut store()).unwrap();
        p.s.commit_system("x", x.changes).unwrap();
        let doc = &p.s.doc;
        assert_eq!(door_of(doc), [door]);
        assert!(pr::rows(doc, door).is_empty());
        assert_eq!(areas(doc), 0);
        // The generated panel and the one the user added.
        let panels = doc
            .children(p.enclosure)
            .filter(|c| definition(c) == m3::MOUNTING_PANEL_DEFINITION);
        assert_eq!(panels.count(), 2);
        assert!(doc.get(p.added).is_some() && doc.get(p.rail).is_some());
        assert_eq!(pr::rows(doc, p.enclosure)[0].number, "Plain");
    }
}
