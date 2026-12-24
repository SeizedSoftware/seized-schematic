//! Boxes (T10.51; spec HWS-031): device boxes and PLC boxes grouping placed parts of a 3D
//! document into logical units. An object is in at most one box; boxes nest. A main part,
//! placed from the library, represents the box and lends it its part number. Move and
//! Rotate take a box as its placements (`harness_manipulate`); deleting a box deletes its
//! main part and leaves its members.

use crate::command::Change;
use crate::harness_doc as hd;
use crate::harness_library::ItemType;
use crate::object::{Document, Object, ObjectId};
use crate::parts::Part;
use crate::value::Value;

/// A box, under its document.
pub const CLASS: &str = "harness_box";
/// `device` or `plc`.
pub const KIND_KEY: &str = "harness_box.kind";
/// The box an object (placement or box) is in, by id.
pub const IN_KEY: &str = "harness.in_box";
/// The item of the schematic it was made from (ADR-0157), as other objects have theirs.
pub const SOURCE_KEY: &str = "harness_box.source_key";
/// On a placement: the box it is the main part of.
pub const MAIN_OF_KEY: &str = "harness_placement.main_part_of";

/// The two kinds of box (HWS-031).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Device,
    Plc,
}

impl Kind {
    pub fn key(self) -> &'static str {
        match self {
            Kind::Device => "device",
            Kind::Plc => "plc",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Kind::Device => "Device box",
            Kind::Plc => "PLC box",
        }
    }

    fn prefix(self) -> &'static str {
        match self {
            Kind::Device => "DB",
            Kind::Plc => "PB",
        }
    }

    pub fn of(o: &Object) -> Kind {
        if o.text(KIND_KEY) == "plc" {
            Kind::Plc
        } else {
            Kind::Device
        }
    }
}

/// The boxes of `document`.
pub fn boxes(doc: &Document, document: ObjectId) -> Vec<&Object> {
    doc.children(document)
        .filter(|o| o.class == CLASS)
        .collect()
}

/// The box object `o` is in, if any.
pub fn box_of(o: &Object) -> Option<ObjectId> {
    ObjectId::parse(o.text(IN_KEY))
}

/// The boxes around object `o`, outermost first.
pub fn chain(doc: &Document, o: &Object) -> Vec<ObjectId> {
    let mut out = Vec::new();
    let mut at = box_of(o);
    while let Some(b) = at {
        // A cycle cannot be made, but a damaged file must not hang the tree.
        if out.contains(&b) {
            break;
        }
        out.push(b);
        at = doc.get(b).and_then(box_of);
    }
    out.reverse();
    out
}

/// The direct members of box `b` (placements and nested boxes).
pub fn members(doc: &Document, document: ObjectId, b: ObjectId) -> Vec<ObjectId> {
    let t = b.0.to_string();
    doc.children(document)
        .filter(|o| o.text(IN_KEY) == t)
        .map(|o| o.id)
        .collect()
}

/// Every placement in box `b`, nested boxes' included.
pub fn placements(doc: &Document, document: ObjectId, b: ObjectId) -> Vec<ObjectId> {
    let mut out = Vec::new();
    for m in members(doc, document, b) {
        match doc.get(m) {
            Some(o) if o.class == CLASS => out.extend(placements(doc, document, m)),
            Some(_) => out.push(m),
            None => {}
        }
    }
    out
}

/// Box `b`'s main part, if placed.
pub fn main_part(doc: &Document, document: ObjectId, b: ObjectId) -> Option<ObjectId> {
    let t = b.0.to_string();
    doc.children(document)
        .find(|o| o.text(MAIN_OF_KEY) == t)
        .map(|o| o.id)
}

/// Box `b`'s part number: its main part's (HWS-031).
pub fn part_number(doc: &Document, document: ObjectId, b: ObjectId) -> String {
    main_part(doc, document, b)
        .and_then(|m| doc.get(m))
        .map_or(String::new(), |m| m.text(hd::PART_KEY).to_string())
}

/// Create (HWS-031): an empty box of `kind`, named DB1 … or PB1 ….
pub fn create(doc: &Document, document: ObjectId, kind: Kind) -> (ObjectId, Change) {
    let taken: Vec<&str> = boxes(doc, document)
        .iter()
        .map(|b| b.text(hd::NAME_KEY))
        .collect();
    let name = (1..)
        .map(|n| format!("{}{n}", kind.prefix()))
        .find(|c| !taken.contains(&c.as_str()))
        .expect("a free name");
    let mut b = Object::new(CLASS);
    b.parent = Some(document);
    b.props.insert_raw(hd::NAME_KEY, 0, Value::Text(name));
    b.props
        .insert_raw(KIND_KEY, 0, Value::Text(kind.key().into()));
    (b.id, Change::Insert(b))
}

/// Whether a placement of type `t` may be in a box (HWS-031): connectable objects, special
/// components, assemblies and parts.
pub fn admits(t: Option<ItemType>) -> bool {
    use ItemType::*;
    match t {
        Some(t) if t.is_connectable() => true,
        Some(
            Splice | Fuse | Light | Capacitor | Resistor | Assembly | Device | Part
            | ConnectorHousing | Backshell | HookUp | LockSystem,
        ) => true,
        _ => false,
    }
}

fn the_box(doc: &Document, id: ObjectId) -> Result<&Object, String> {
    doc.get(id)
        .filter(|o| o.class == CLASS)
        .ok_or_else(|| "Choose a box".to_string())
}

/// Add to (HWS-031): `objects` into box `b`. A placement must be of an admitted type and
/// in no other box; a box nests unless that would put a box inside itself.
pub fn add(doc: &Document, b: ObjectId, objects: &[ObjectId]) -> Result<Vec<Change>, String> {
    let target = the_box(doc, b)?;
    let mut out = Vec::new();
    for id in objects {
        let o = doc
            .get(*id)
            .filter(|o| o.parent == target.parent)
            .ok_or("Only objects of the box's document go into it")?;
        let name = o.text(hd::NAME_KEY);
        if o.class == CLASS {
            if *id == b || chain(doc, target).contains(id) {
                return Err(format!("{name} cannot go into itself"));
            }
        } else if o.class != hd::PLACEMENT_CLASS || !admits(hd::item_type(o)) {
            return Err(format!("{name} cannot go into a box"));
        }
        match box_of(o) {
            Some(x) if x == b => continue,
            Some(x) => {
                let other = doc.get(x).map_or("", |x| x.text(hd::NAME_KEY));
                return Err(format!("{name} is in box {other} already"));
            }
            None => {}
        }
        out.push(Change::set(*id, IN_KEY, Value::Text(b.0.to_string())));
    }
    Ok(out)
}

/// Remove from (HWS-031): `objects` out of their boxes, with what hangs on them in the same
/// box (graphical accessories, constraint slaves); they stay in the document. A main part
/// stays with its box, whatever it hangs on.
pub fn remove(
    doc: &Document,
    document: ObjectId,
    objects: &[ObjectId],
) -> Result<Vec<Change>, String> {
    let mut out = Vec::new();
    for id in objects {
        let o = doc.get(*id).ok_or("No such object")?;
        if !o.text(MAIN_OF_KEY).is_empty() {
            return Err(format!(
                "{} is the main part of its box",
                o.text(hd::NAME_KEY)
            ));
        }
    }
    let mut leaving = objects.to_vec();
    for id in objects {
        let from = doc.get(*id).and_then(box_of);
        for s in crate::harness_manipulate::with_slaves(doc, document, &[*id]) {
            if !leaving.contains(&s)
                && doc
                    .get(s)
                    .is_some_and(|o| box_of(o) == from && o.text(MAIN_OF_KEY).is_empty())
            {
                leaving.push(s);
            }
        }
    }
    for id in leaving {
        if doc.get(id).and_then(box_of).is_some() {
            out.push(Change::set(id, IN_KEY, Value::Text(String::new())));
        }
    }
    Ok(out)
}

/// Main part (HWS-031): library part `part` (in the project's parts copy) placed at `at`
/// as box `b`'s main part, in the box; a main part placed before is deleted.
pub fn set_main_part(
    doc: &Document,
    document: ObjectId,
    b: ObjectId,
    part: &Object,
    at: [f64; 3],
) -> Result<(ObjectId, Vec<Change>), String> {
    the_box(doc, b)?;
    let t = crate::harness_library::item_type(part);
    if !admits(t) {
        return Err(format!("{} cannot be a main part", Part(part).number()));
    }
    let mut out = Vec::new();
    if let Some(old) = main_part(doc, document, b) {
        out.extend(crate::harness_delete::delete(doc, document, &[old]));
    }
    let (id, cs) = crate::harness_navigator::place(
        doc,
        document,
        part,
        crate::harness_navigator::At::Free(at),
    )?;
    out.extend(cs);
    out.push(Change::set(id, IN_KEY, Value::Text(b.0.to_string())));
    out.push(Change::set(id, MAIN_OF_KEY, Value::Text(b.0.to_string())));
    Ok((id, out))
}

/// The changes deleting boxes `gone` (HWS-031): their main parts go, their members stay
/// and return to their categories; members of a deleted nested box do not move to its
/// parent box.
pub(crate) fn release(
    doc: &Document,
    document: ObjectId,
    gone: &[ObjectId],
) -> (Vec<ObjectId>, Vec<Change>) {
    let mut mains = Vec::new();
    let mut out = Vec::new();
    for b in gone
        .iter()
        .filter(|b| doc.get(**b).is_some_and(|o| o.class == CLASS))
    {
        if let Some(m) = main_part(doc, document, *b) {
            mains.push(m);
        }
        for m in members(doc, document, *b) {
            if !gone.contains(&m) && !mains.contains(&m) {
                out.push(Change::set(m, IN_KEY, Value::Text(String::new())));
            }
        }
    }
    (mains, out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::apply_raw;
    use crate::harness_manipulate as hm;

    fn fixture() -> (Document, ObjectId) {
        let mut doc = Document::new();
        let root = Object::new(crate::props::class::PROJECT);
        let mut store = Object::new(crate::parts::DATABASE_CLASS);
        store.parent = Some(root.id);
        let sid = store.id;
        doc.insert(root);
        doc.insert(store);
        let mut p = Object::new(crate::parts::CLASS);
        p.parent = Some(sid);
        p.props
            .insert_raw(crate::parts::NUMBER_KEY, 0, Value::Text("ECU".into()));
        p.props.insert_raw(
            crate::harness_library::TYPE_KEY,
            0,
            Value::Text(ItemType::Device.key().into()),
        );
        doc.insert(p);
        let d = Object::new(crate::harness_project::DOCUMENT_CLASS);
        let document = d.id;
        doc.insert(d);
        (doc, document)
    }

    fn placed(doc: &mut Document, document: ObjectId, t: ItemType, x: f64) -> ObjectId {
        let (id, c) = hd::new_placement(document, "P", "", t, &format!("X{x}"), [x, 0.0, 0.0]);
        apply_raw(doc, vec![c]);
        id
    }

    #[test]
    fn deleting_a_device_box_keeps_its_three_members_and_removes_the_main_part() {
        let (mut doc, document) = fixture();
        let members: Vec<ObjectId> = (0..3)
            .map(|k| placed(&mut doc, document, ItemType::Connector, f64::from(k) * 10.0))
            .collect();
        let (b, c) = create(&doc, document, Kind::Device);
        apply_raw(&mut doc, vec![c]);
        assert_eq!(doc.get(b).unwrap().text(hd::NAME_KEY), "DB1");
        let cs = add(&doc, b, &members).unwrap();
        apply_raw(&mut doc, cs);
        let part = crate::part_reference::stored(&doc, "ECU", "")
            .unwrap()
            .clone();
        let (main, cs) = set_main_part(&doc, document, b, &part, [5.0, 5.0, 0.0]).unwrap();
        apply_raw(&mut doc, cs);
        assert_eq!(part_number(&doc, document, b), "ECU");
        // Members are listed under the box in the tree, as connectable objects.
        let rows = &hd::tree(&doc, document)[0];
        assert_eq!(rows.category, hd::Category::ConnectableObjects);
        assert_eq!(rows.rows[0], b);
        let cs = crate::harness_delete::delete(&doc, document, &[b]);
        apply_raw(&mut doc, cs);
        assert!(doc.get(b).is_none() && doc.get(main).is_none());
        for m in &members {
            let o = doc.get(*m).unwrap();
            assert_eq!(box_of(o), None);
            assert_eq!(hd::category(o), hd::Category::ConnectableObjects);
        }
    }

    #[test]
    fn an_object_is_in_one_box_boxes_nest_and_move_with_their_members() {
        let (mut doc, document) = fixture();
        let x = placed(&mut doc, document, ItemType::Connector, 0.0);
        let clip = placed(&mut doc, document, ItemType::CableTie, 0.0);
        let (outer, c) = create(&doc, document, Kind::Plc);
        apply_raw(&mut doc, vec![c]);
        let (inner, c) = create(&doc, document, Kind::Device);
        apply_raw(&mut doc, vec![c]);
        assert!(add(&doc, outer, &[clip]).is_err());
        let cs = add(&doc, inner, &[x]).unwrap();
        apply_raw(&mut doc, cs);
        assert!(add(&doc, outer, &[x]).is_err());
        let cs = add(&doc, outer, &[inner]).unwrap();
        apply_raw(&mut doc, cs);
        // Not into itself, directly or through its child.
        assert!(add(&doc, inner, &[outer]).is_err());
        assert_eq!(chain(&doc, doc.get(x).unwrap()), vec![outer, inner]);
        let cs = hm::move_objects(&doc, document, &[outer], [0.0, 10.0, 0.0], false).unwrap();
        apply_raw(&mut doc, cs);
        assert_eq!(hd::position(doc.get(x).unwrap()), [0.0, 10.0, 0.0]);
        // Deleting the inner box: its member does not move up to the outer one.
        let cs = crate::harness_delete::delete(&doc, document, &[inner]);
        apply_raw(&mut doc, cs);
        assert_eq!(box_of(doc.get(x).unwrap()), None);
        let cs = add(&doc, outer, &[x]).unwrap();
        apply_raw(&mut doc, cs);
        let cs = remove(&doc, document, &[x]).unwrap();
        apply_raw(&mut doc, cs);
        assert!(members(&doc, document, outer).is_empty());
    }

    #[test]
    fn what_hangs_on_a_removed_part_leaves_the_box_with_it() {
        let (mut doc, document) = fixture();
        let [host, cap, other] =
            [0.0, 10.0, 20.0].map(|x| placed(&mut doc, document, ItemType::Connector, x));
        let (b, c) = create(&doc, document, Kind::Device);
        apply_raw(&mut doc, vec![c]);
        let mut cs = add(&doc, b, &[host, cap, other]).unwrap();
        cs.push(Change::set(
            cap,
            crate::harness_accessories::HOST_KEY,
            Value::Text(host.0.to_string()),
        ));
        apply_raw(&mut doc, cs);
        let cs = remove(&doc, document, &[host]).unwrap();
        apply_raw(&mut doc, cs);
        assert_eq!(members(&doc, document, b), [other]);
    }
}
