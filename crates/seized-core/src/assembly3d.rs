//! Mechanical assemblies in 3D (P3D-044): items of a macro project below one assembly node,
//! which a 3D macro stores and the assembly's part is placed with. Its items stand for the
//! part's positions by their DT IDs, so they can be removed or replaced one by one.

use std::collections::HashSet;

use seized_geom::model3d::{Quat, Rigid};

use crate::command::Change;
use crate::object::{Document, Object, ObjectId};
use crate::part_reference::{self as pr, Row};
use crate::part_structure as ps;
use crate::placement3d as p3;
use crate::value::Value;
use crate::{arrange3d, devices3d, function};

/// On an item: it is an assembly node.
pub(crate) const NODE_KEY: &str = "assembly3d";
/// On a placed assembly node: the DT IDs of the positions that became items of their own,
/// one per line.
pub(crate) const POSITIONS_KEY: &str = "assembly3d_positions";
const DT_ID_KEY: &str = "dt_id";

/// Whether item `o` is an assembly node.
pub fn is(o: &Object) -> bool {
    matches!(o.get(NODE_KEY), Some(Value::Bool(true)))
}

/// The assembly item `o` belongs to; none for an assembly node itself.
pub fn of(doc: &Document, o: &Object) -> Option<ObjectId> {
    let mut at = o.parent.and_then(|p| doc.get(p));
    let mut depth = 0;
    while let Some(p) = at.filter(|p| p3::is_item(p) && depth < 256) {
        if is(p) {
            return Some(p.id);
        }
        at = p.parent.and_then(|q| doc.get(q));
        depth += 1;
    }
    None
}

/// Create assembly (P3D-044): items `ids`, with what lies below them, go below a new assembly
/// node named `name` and stay where they are. Each needs a mechanical function definition;
/// assemblies are not nested.
pub fn create(
    doc: &Document,
    ids: &[ObjectId],
    name: &str,
    macro_project: bool,
) -> Result<(ObjectId, Vec<Change>), String> {
    if !macro_project {
        return Err("Assemblies are made in macro projects".into());
    }
    let roots = arrange3d::roots(doc, ids);
    let items: Vec<&Object> = roots.iter().filter_map(|id| doc.get(*id)).collect();
    let first = *items.first().ok_or("Select the items of the assembly")?;
    let space = p3::layout_space_of(doc, first).ok_or("The item lies in no layout space")?;
    for o in &items {
        if p3::layout_space_of(doc, o) != Some(space) {
            return Err("Select items of one layout space".into());
        }
        let inside = doc.subtree(o.id);
        let nested = inside.iter().filter_map(|id| doc.get(*id)).any(is);
        if nested || of(doc, o).is_some() {
            return Err("An assembly cannot hold another one".into());
        }
        if !devices3d::is_mechanical(o) {
            return Err(format!(
                "{} needs a mechanical function definition first",
                devices3d::label(doc, o)
            ));
        }
    }
    let frame = Rigid {
        translation: p3::world(doc, first).translation,
        rotation: Quat::IDENTITY,
    };
    let definition = first.text(function::DEFINITION_KEY);
    let mut node = p3::new_item(space, name, "", &frame, definition);
    node.props.insert_raw(NODE_KEY, 0, Value::Bool(true));
    let id = node.id;
    let mut out = vec![Change::Insert(node)];
    for o in items {
        out.push(Change::SetParent {
            id: o.id,
            parent: Some(id),
        });
        let local = frame.inverse().then_inner(&p3::world(doc, o));
        out.extend(p3::set_placement(o.id, &local));
    }
    Ok((id, out))
}

/// Break up assembly (P3D-044): the node of `id` goes, its items stay where they are.
pub fn break_up(doc: &Document, id: ObjectId) -> Result<Vec<Change>, String> {
    let node = doc
        .get(id)
        .filter(|o| is(o))
        .ok_or("Select an assembly in the layout space navigator")?;
    let t = p3::placement(node);
    let mut out = Vec::new();
    for o in doc.children(id) {
        if p3::is_item(o) {
            out.push(Change::SetParent {
                id: o.id,
                parent: node.parent,
            });
            out.extend(p3::set_placement(o.id, &t.then_inner(&p3::placement(o))));
        } else {
            out.extend(crate::command::remove_subtree(doc, o.id));
        }
    }
    out.push(Change::Remove(id));
    Ok(out)
}

/// The changes giving the items among `placed`, the drawing of a device whose part is the
/// assembly `part` of `doc`, the parts of the positions that name them by DT ID; none for a
/// part placed distributed (PART-023).
pub fn parts_on_items(
    doc: &Document,
    part: &Object,
    placed: &[Change],
) -> Result<Vec<Change>, String> {
    let apart = matches!(
        part.get(ps::DISTRIBUTED_ASSEMBLY_KEY),
        Some(Value::Bool(true))
    );
    let items: Vec<&Object> = placed
        .iter()
        .filter_map(|c| match c {
            Change::Insert(o) if p3::is_item(o) => Some(o),
            _ => None,
        })
        .collect();
    let Some(node) = items.iter().find(|o| is(o)).filter(|_| !apart) else {
        return Ok(Vec::new());
    };
    let mut out = Vec::new();
    let mut taken = Vec::new();
    for o in &items {
        let id = o.text(DT_ID_KEY).trim();
        if id.is_empty() || o.id == node.id {
            continue;
        }
        let rows: Vec<Row> = positions(doc, part)
            .filter(|(d, ..)| *d == id)
            .map(|(_, p, count)| Row {
                count,
                ..Row::new(
                    p.text(crate::parts::NUMBER_KEY),
                    p.text(crate::parts::VARIANT_KEY),
                )
            })
            .collect();
        if rows.is_empty() {
            continue;
        }
        out.extend(pr::new_references(o.id, &rows)?);
        taken.push(id);
    }
    if !taken.is_empty() {
        let text = Value::Text(taken.join("\n"));
        out.push(Change::set(node.id, POSITIONS_KEY, text));
    }
    Ok(out)
}

/// The positions of `part`: DT ID, part and quantity.
fn positions<'a>(
    doc: &'a Document,
    part: &Object,
) -> impl Iterator<Item = (&'a str, &'a Object, i64)> {
    ps::components(doc, part).into_iter().map(|(row, p)| {
        let count = row.get(ps::POS_QUANTITY_KEY).and_then(Value::as_int);
        (
            row.text(ps::POS_DT_ID_KEY).trim(),
            p,
            count.unwrap_or(1).max(1),
        )
    })
}

/// The positions of `part`, the part of placed assembly `o`, that no item of its own stands
/// for (supplemental parts), with their quantities; none when `o` is weighed by its part.
pub fn supplements<'a>(
    doc: &'a Document,
    o: &Object,
    part: &Object,
) -> Option<Vec<(&'a Object, i64)>> {
    let taken: HashSet<&str> = o.text(POSITIONS_KEY).lines().collect();
    if taken.is_empty() {
        return None;
    }
    let left = positions(doc, part).filter(|(id, ..)| !taken.contains(id));
    Some(left.map(|(_, p, n)| (p, n)).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Session;
    use crate::parts::{self, RecordType};
    use crate::props::{PropertyRegistry, class};
    use seized_geom::view3d::{Vec3, v3};

    const PLATE: &str = crate::mechanics3d::WALL_PANEL_DEFINITION;

    fn at(x: f64) -> Rigid {
        crate::edit3d::shift(v3(x, 10.0, 5.0))
    }

    /// Two plates of a layout space, 100 mm apart.
    fn plates() -> (Session, ObjectId, [ObjectId; 2]) {
        let root = Object::new(class::PROJECT);
        let root_id = root.id;
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        s.commit_system("p", vec![Change::Insert(root)]).unwrap();
        let (space, c) = crate::layout_space::create(&s.doc, root_id, "1", "").unwrap();
        s.commit("ls", vec![c]).unwrap();
        let ids = [0.0, 100.0].map(|x| {
            let o = p3::new_item(space, "Plate", &"0".repeat(64), &at(x), PLATE);
            let id = o.id;
            s.commit("plate", vec![Change::Insert(o)]).unwrap();
            id
        });
        (s, space, ids)
    }

    fn places(s: &Session, ids: &[ObjectId]) -> Vec<Vec3> {
        let world = |id: &ObjectId| p3::world(&s.doc, s.doc.get(*id).unwrap()).translation;
        ids.iter().map(world).collect()
    }

    #[test]
    fn an_assembly_takes_items_where_they_stand_and_gives_them_back() {
        let (mut s, space, ids) = plates();
        let before = places(&s, &ids);
        assert!(create(&s.doc, &ids, "Frame", false).is_err());
        let (node, c) = create(&s.doc, &ids, "Frame", true).unwrap();
        s.commit("Create assembly", c).unwrap();
        assert_eq!(places(&s, &ids), before);
        let item = |s: &Session| s.doc.get(ids[1]).unwrap().clone();
        assert_eq!(of(&s.doc, &item(&s)), Some(node));
        // No assembly in another one, and none out of its items.
        for ids in [&[node][..], &ids[..1]] {
            assert!(create(&s.doc, ids, "Frame", true).is_err());
        }
        s.commit("Break up", break_up(&s.doc, node).unwrap())
            .unwrap();
        assert_eq!(places(&s, &ids), before);
        assert_eq!(item(&s).parent, Some(space));
        assert!(s.doc.get(node).is_none());
        // An item without a mechanical definition has to get one first.
        let electrical = crate::panel_layout::PLACEMENT.into();
        let c = Change::set(ids[0], function::DEFINITION_KEY, Value::Text(electrical));
        s.commit("d", vec![c]).unwrap();
        let e = create(&s.doc, &ids, "Frame", true).unwrap_err();
        assert!(e.contains("mechanical"), "{e}");
    }

    #[test]
    fn a_placed_assembly_weighs_what_its_items_and_supplements_do() {
        let (mut s, _, ids) = plates();
        for (id, dt) in ids.iter().zip(["1", "2"]) {
            let c = Change::set(*id, DT_ID_KEY, Value::Text(dt.into()));
            s.commit("dt", vec![c]).unwrap();
        }
        let (node, c) = create(&s.doc, &ids, "Frame", true).unwrap();
        s.commit("a", c).unwrap();
        let drawn: Vec<Change> = s
            .doc
            .subtree(node)
            .into_iter()
            .map(|id| Change::Insert(s.doc.get(id).unwrap().clone()))
            .collect();
        // The assembly: two plates of 2 and 3 kg by DT ID, and a supplemental part of 0.5 kg.
        let root = s.doc.of_class(class::PROJECT).next().unwrap().id;
        let mut part = |number: &str, weight: f64| {
            let (id, c) = parts::new_part(&s.doc, root, number, "").unwrap();
            s.commit("part", vec![c]).unwrap();
            let w = Change::set(
                id,
                crate::enclosure_weight::PART_WEIGHT_KEY,
                Value::Dec(weight),
            );
            s.commit_system("w", vec![w]).unwrap();
            id
        };
        for (n, w) in [("P1", 2.0), ("P2", 3.0), ("SEAL", 0.5)] {
            part(n, w);
        }
        let frame = part("FRAME", 5.5);
        let kind = Value::Int(RecordType::Assembly as i64);
        s.commit_system("k", vec![Change::set(frame, parts::RECORD_TYPE_KEY, kind)])
            .unwrap();
        for (number, dt) in [("P1", "1"), ("P2", "2"), ("SEAL", "")] {
            let (row, c) = ps::POSITIONS.add(&s.doc, frame, &[]);
            let mut c = vec![c];
            c.push(Change::set(
                row,
                ps::POS_PART_KEY,
                Value::Text(number.into()),
            ));
            c.push(Change::set(row, ps::POS_DT_ID_KEY, Value::Text(dt.into())));
            s.commit_system("row", c).unwrap();
        }
        let part = s.doc.get(frame).unwrap().clone();
        assert!(supplements(&s.doc, s.doc.get(node).unwrap(), &part).is_none());
        let c = parts_on_items(&s.doc, &part, &drawn).unwrap();
        s.commit_system("place", c).unwrap();
        let of_item = |id| pr::rows(&s.doc, id)[0].number.clone();
        assert_eq!(ids.map(of_item), ["P1", "P2"]);
        let left = supplements(&s.doc, s.doc.get(node).unwrap(), &part).unwrap();
        let left: Vec<_> = left
            .iter()
            .map(|(p, n)| (parts::Part(p).number(), *n))
            .collect();
        assert_eq!(left, [("SEAL", 1)]);
    }
}
