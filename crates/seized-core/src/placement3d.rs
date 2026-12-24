//! 3D items (T8.3, ADR-0119, ADR-0120; spec P3D-048, P3D-026): functions of the
//! representation type *3D mounting layout* placed in a layout space, each with a rigid
//! transform relative to what it is mounted on and a stored part model.

use crate::command::Change;
use crate::function::{self, Representation};
use crate::identifier::{Block, DEVICE_BLOCKS};
use crate::layout_space;
use crate::object::{Document, Object, ObjectId};
use crate::protection::{self, Source};
use crate::value::Value;
use seized_geom::model3d::{Quat, Rigid};
use seized_geom::view3d::v3;

/// The hash of the item's stored part model (ADR-0120).
pub const MODEL_KEY: &str = "model3d";
/// The item's name, from the imported object (P3D-048).
pub const NAME_KEY: &str = "item3d_name";
/// The transform's properties: translation (mm), then rotation (unit quaternion).
pub const PLACEMENT_KEYS: [&str; 7] = [
    TRANSLATION_KEYS[0],
    TRANSLATION_KEYS[1],
    TRANSLATION_KEYS[2],
    ROTATION_KEYS[0],
    ROTATION_KEYS[1],
    ROTATION_KEYS[2],
    ROTATION_KEYS[3],
];
/// Translation (mm) and rotation (unit quaternion) relative to the parent (ADR-0119).
const TRANSLATION_KEYS: [&str; 3] = ["placement3d_x", "placement3d_y", "placement3d_z"];
const ROTATION_KEYS: [&str; 4] = [
    "placement3d_qw",
    "placement3d_qx",
    "placement3d_qy",
    "placement3d_qz",
];

/// The STEP import settings (P3D-048), project settings.
pub const IMPORT_DEFINITION_SETTING: &str = "project.import3d.function_definition";
pub const IMPORT_DETAIL_SETTING: &str = "project.import3d.detail";
pub const IMPORT_SEPARATE_SETTING: &str = "project.import3d.separate_items";
pub const IMPORT_CORRECT_NORMALS_SETTING: &str = "project.import3d.correct_normals";

/// On every item that draws a placed device: the lower left corner of the device on the
/// surface it was put on, as a transform relative to the item. Whatever replaces the drawing
/// (P3D-041) goes to the same corner, however the item was moved and turned since.
pub const CORNER_KEY: &str = "device3d_corner";

/// On an item that is one of several of its device: the number and variant of the part it
/// stands for, when that is not the device's own (PART-023: a part of an assembly placed
/// separately). The device keeps its part references, so the lists count nothing twice.
pub const OWN_PART_KEYS: [&str; 2] = ["placed_part3d_number", "placed_part3d_variant"];

/// The corner stored on item `o`, see [`CORNER_KEY`].
pub fn corner(o: &Object) -> Option<Rigid> {
    let text = o.text(CORNER_KEY);
    let n: Vec<f64> = text.split(' ').filter_map(|x| x.parse().ok()).collect();
    let [x, y, z, qw, qx, qy, qz] = n[..] else {
        return None;
    };
    Some(Rigid {
        translation: v3(x, y, z),
        rotation: Quat {
            w: qw,
            x: qx,
            y: qy,
            z: qz,
        },
    })
}

/// Stores `t` as the corner of item `o`, see [`CORNER_KEY`].
pub fn put_corner(o: &mut Object, t: &Rigid) {
    let (v, q) = (t.translation, t.rotation);
    let text = [v.x, v.y, v.z, q.w, q.x, q.y, q.z].map(|x| x.to_string());
    o.props
        .insert_raw(CORNER_KEY, 0, Value::Text(text.join(" ")));
}

/// Whether an item is immovably attached to its superior item (P3D-045): moved, it takes that
/// one along.
pub const ATTACHED_KEY: &str = "immovably_attached3d";

/// Whether item `o` is immovably attached to its superior item: as set, else the body and the
/// door of an enclosure are.
pub fn attached(o: &Object) -> bool {
    match o.get(ATTACHED_KEY) {
        Some(Value::Bool(b)) => *b,
        _ => {
            let d = o.text(function::DEFINITION_KEY);
            d == crate::mechanics3d::BODY_DEFINITION || d == crate::mechanics3d::DOOR_DEFINITION
        }
    }
}

/// Whether `o` is a 3D item.
pub fn is_item(o: &Object) -> bool {
    o.class == function::CLASS
        && matches!(
            o.get(function::REPRESENTATION_KEY),
            Some(Value::Int(c)) if *c == Representation::MountingLayout3d.code()
        )
}

/// What the arrangements of 3D placements are bound to (DEV-040): their function definition,
/// after this in the place of a symbol library.
const ARRANGEMENT: &str = "<3D part placement> ";

/// What the arrangements of 3D placement `o` are bound to.
pub fn arrangement_subject(o: &Object) -> Option<crate::component::SymbolRef> {
    is_item(o).then(|| crate::component::SymbolRef {
        library: format!("{ARRANGEMENT}{}", o.text(function::DEFINITION_KEY)),
        number: 0,
        variant: crate::symbol::VariantName::A,
    })
}

/// The function definition an arrangement bound to `library` is for, when it is one of 3D
/// placements.
pub fn arranged_definition(library: &str) -> Option<&str> {
    library.strip_prefix(ARRANGEMENT)
}

/// The "Default setting" of 3D placement `o`: the properties its layout space labels items
/// with (P3D-057).
pub fn default_arrangement(doc: &Document, o: &Object) -> crate::arrangement::Arrangement {
    layout_space_of(doc, o)
        .and_then(|id| doc.get(id))
        .map_or_else(
            || crate::view_schemes::block(&[]),
            crate::view_schemes::space_arrangement,
        )
}

fn dec(o: &Object, key: &str, default: f64) -> f64 {
    match o.get(key) {
        Some(Value::Dec(x)) => *x,
        _ => default,
    }
}

/// The item's transform relative to its parent.
pub fn placement(o: &Object) -> Rigid {
    let [x, y, z] = TRANSLATION_KEYS.map(|k| dec(o, k, 0.0));
    let [qw, qx, qy, qz] = ROTATION_KEYS.map(|k| dec(o, k, 0.0));
    let rotation = if qw == 0.0 && qx == 0.0 && qy == 0.0 && qz == 0.0 {
        Quat::IDENTITY
    } else {
        Quat {
            w: qw,
            x: qx,
            y: qy,
            z: qz,
        }
        .normalized()
    };
    Rigid {
        translation: v3(x, y, z),
        rotation,
    }
}

/// Puts item or logic element `o`, not stored yet, at `t` relative to its parent.
pub fn put(o: &mut Object, t: &Rigid) {
    for c in set_placement(o.id, t) {
        if let Change::SetProp {
            key,
            value: Some(v),
            ..
        } = c
        {
            o.props.insert_raw(&key, 0, v);
        }
    }
}

/// The changes giving item `id` the transform `t` relative to its parent.
pub fn set_placement(id: ObjectId, t: &Rigid) -> Vec<Change> {
    let q = t.rotation;
    let values = [
        t.translation.x,
        t.translation.y,
        t.translation.z,
        q.w,
        q.x,
        q.y,
        q.z,
    ];
    PLACEMENT_KEYS
        .iter()
        .zip(values)
        .map(|(k, v)| Change::set(id, k, Value::Dec(v)))
        .collect()
}

/// The item's transform in its layout space: its own composed with those of the items it
/// is mounted on (ADR-0119: world transforms are derived, never stored).
pub fn world(doc: &Document, o: &Object) -> Rigid {
    let mut t = placement(o);
    let mut at = o.parent.and_then(|p| doc.get(p));
    let mut depth = 0;
    while let Some(p) = at.filter(|p| is_item(p)) {
        t = placement(p).then_inner(&t);
        at = p.parent.and_then(|q| doc.get(q));
        depth += 1;
        if depth > 256 {
            break;
        }
    }
    t
}

/// The layout space item `o` lies in.
pub fn layout_space_of(doc: &Document, o: &Object) -> Option<ObjectId> {
    let mut at = o.parent.and_then(|p| doc.get(p));
    while let Some(p) = at {
        if p.class == layout_space::CLASS {
            return Some(p.id);
        }
        at = p.parent.and_then(|q| doc.get(q));
    }
    None
}

/// The frame of the 3D item `o` hangs below; the layout space's own without one.
pub fn carrier(doc: &Document, o: &Object) -> Rigid {
    let mut above = o.parent.and_then(|p| doc.get(p));
    while let Some(p) = above {
        if is_item(p) {
            return world(doc, p);
        }
        above = p.parent.and_then(|q| doc.get(q));
    }
    Rigid::IDENTITY
}

/// The items of layout space `space`, at every depth, parents before children.
pub fn items_in(doc: &Document, space: ObjectId) -> Vec<&Object> {
    fn walk<'d>(doc: &'d Document, id: ObjectId, depth: usize, out: &mut Vec<&'d Object>) {
        if depth > 256 {
            return;
        }
        let mut kids: Vec<&Object> = doc.children(id).filter(|c| is_item(c)).collect();
        kids.sort_by(|a, b| (a.text(NAME_KEY), a.id).cmp(&(b.text(NAME_KEY), b.id)));
        for c in kids {
            out.push(c);
            walk(doc, c.id, depth + 1, out);
        }
    }
    let mut out = Vec::new();
    walk(doc, space, 0, &mut out);
    out
}

/// What holds the parts of 3D item `o`: the item, or the function of its device that has them.
/// A device placed from the 3D mounting layout navigator is a second representation of the
/// device, whose parts stay with the function in the schematic; giving the item parts of its
/// own would count them twice in the lists. Both have the same tag in every block, so the
/// project's device structure need not be known here.
pub fn part_holder<'a>(doc: &'a Document, o: &'a Object) -> &'a Object {
    let has = |f: &Object| !crate::part_reference::references(doc, f.id).is_empty();
    let device = Block::Device.key();
    if !is_item(o) || o.text(device).is_empty() || has(o) {
        return o;
    }
    let mut same: Vec<&Object> = function::with_identifier(doc, o.text(device))
        .into_iter()
        .filter(|f| {
            !is_item(f)
                && DEVICE_BLOCKS
                    .iter()
                    .all(|b| f.text(b.key()) == o.text(b.key()))
        })
        .collect();
    same.sort_by_key(|f| !function::Function(f).is_main());
    same.into_iter().find(|f| has(f)).unwrap_or(o)
}

/// The part of item or function `o`, from the project's stored copies: the first one its
/// [`part_holder`] names, or the one of them it stands for alone ([`OWN_PART_KEYS`]).
pub fn part_of<'a>(doc: &'a Document, o: &'a Object) -> Option<&'a Object> {
    let [number, variant] = OWN_PART_KEYS.map(|k| o.text(k));
    if !number.is_empty()
        && let Some(part) = crate::part_reference::stored(doc, number, variant)
    {
        return Some(part);
    }
    let r = crate::part_reference::references(doc, part_holder(doc, o).id)
        .into_iter()
        .next()?;
    crate::part_reference::stored(
        doc,
        r.text(crate::part_reference::NUMBER_KEY),
        r.text(crate::part_reference::VARIANT_KEY),
    )
}

/// The model hashes `objects` draw (ADR-0120): what a copy or a 3D macro carries into
/// another project.
pub fn models(objects: &[Object]) -> std::collections::BTreeSet<String> {
    objects
        .iter()
        .map(|o| o.text(MODEL_KEY))
        .filter(|h| !h.is_empty())
        .map(String::from)
        .collect()
}

/// A new item under `parent`, with function definition `definition`, model `hash` and
/// transform `t`.
pub fn new_item(parent: ObjectId, name: &str, hash: &str, t: &Rigid, definition: &str) -> Object {
    let mut o = Object::new(function::CLASS);
    o.parent = Some(parent);
    o.props.insert_raw(
        function::REPRESENTATION_KEY,
        0,
        Value::Int(Representation::MountingLayout3d.code()),
    );
    o.props
        .insert_raw(function::DEFINITION_KEY, 0, Value::Text(definition.into()));
    o.props.insert_raw(NAME_KEY, 0, Value::Text(name.into()));
    o.props.insert_raw(MODEL_KEY, 0, Value::Text(hash.into()));
    put(&mut o, t);
    o
}

/// One imported object: its name, stored model and placement.
#[derive(Debug, Clone, PartialEq)]
pub struct Imported {
    pub name: String,
    pub hash: String,
    pub placement: Rigid,
}

/// The import of a 3D file named `file_name` (P3D-048): a new layout space named after the
/// file, holding one item per imported object with the function definition `definition`,
/// each protected automatically (DEV-062). The layout space itself is not protected, so
/// components can still be added to it (ADR-0120).
pub fn import(
    doc: &Document,
    root: ObjectId,
    file_name: &str,
    items: &[Imported],
    definition: &str,
) -> Result<(ObjectId, Vec<Change>), String> {
    if items.is_empty() {
        return Err("The file has nothing to import".into());
    }
    let base = file_name.trim();
    let base = if base.is_empty() { "3D import" } else { base };
    let taken = |n: &str| {
        doc.of_class(layout_space::CLASS)
            .any(|o| o.text(layout_space::NAME_KEY) == n)
    };
    let mut name = base.to_string();
    let mut k = 2;
    while taken(&name) {
        name = format!("{base} ({k})");
        k += 1;
    }
    let (space, insert) = layout_space::create(doc, root, &name, "")?;
    let mut changes = vec![insert];
    for i in items {
        let mut o = new_item(space, &i.name, &i.hash, &i.placement, definition);
        if let Change::SetProp {
            key,
            value: Some(v),
            ..
        } = protection::set_source(&o, Source::Import3d, true)
        {
            o.props.insert_raw(&key, 0, v);
        }
        changes.push(Change::Insert(o));
    }
    Ok((space, changes))
}

/// The transform taking item `to`'s coordinates into item `from`'s, for uniting.
pub fn relative(doc: &Document, from: &Object, to: &Object) -> Rigid {
    world(doc, from).inverse().then_inner(&world(doc, to))
}

/// Unite (P3D-026): items `ids` of one layout space become one item with the model `hash`
/// (theirs, concatenated in the coordinates of `handle`, a frame in the first item's). It
/// takes the first item's name, definition and protection and has its origin at the handle;
/// the others go in the same command, so undo straight afterwards separates them again.
pub fn unite(
    doc: &Document,
    ids: &[ObjectId],
    hash: &str,
    handle: &Rigid,
) -> Result<(ObjectId, Vec<Change>), String> {
    let items: Vec<&Object> = ids
        .iter()
        .filter_map(|id| doc.get(*id))
        .filter(|o| is_item(o))
        .collect();
    if items.len() < 2 || items.len() != ids.len() {
        return Err("Select at least two items of a layout space to unite".into());
    }
    let first = items[0];
    let space = layout_space_of(doc, first);
    if space.is_none() || items.iter().any(|o| layout_space_of(doc, o) != space) {
        return Err("Only items of one layout space can be united".into());
    }
    if items.iter().any(|o| {
        doc.children(o.id)
            .any(|c| is_item(c) && !ids.contains(&c.id))
    }) {
        return Err("Items with other items mounted on them cannot be united".into());
    }
    let parent = first.parent.ok_or("The item is not placed")?;
    let mut united = new_item(
        parent,
        first.text(NAME_KEY),
        hash,
        &placement(first).then_inner(handle),
        first.text(function::DEFINITION_KEY),
    );
    for key in [protection::SOURCES_KEY, protection::SUSPENDED_KEY] {
        if let Some(v) = first.get(key) {
            united.props.insert_raw(key, 0, v.clone());
        }
    }
    let id = united.id;
    let mut changes = vec![Change::Insert(united)];
    changes.extend(ids.iter().map(|i| Change::Remove(*i)));
    Ok((id, changes))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Session;
    use crate::props::{PropertyRegistry, class};

    fn project() -> (Session, ObjectId) {
        let root = Object::new(class::PROJECT);
        let id = root.id;
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        s.commit_system("p", vec![Change::Insert(root)]).unwrap();
        (s, id)
    }

    fn at(x: f64) -> Rigid {
        Rigid {
            translation: v3(x, 0.0, 0.0),
            rotation: Quat::IDENTITY,
        }
    }

    fn imported(s: &mut Session, root: ObjectId) -> (ObjectId, Vec<ObjectId>) {
        let items = [
            Imported {
                name: "Block".into(),
                hash: "a".repeat(64),
                placement: at(0.0),
            },
            Imported {
                name: "Pin".into(),
                hash: "b".repeat(64),
                placement: at(20.0),
            },
        ];
        let (space, changes) = import(
            &s.doc,
            root,
            "Bracket",
            &items,
            crate::panel_layout::PLACEMENT,
        )
        .unwrap();
        s.commit("import", changes).unwrap();
        let ids = items_in(&s.doc, space).iter().map(|o| o.id).collect();
        (space, ids)
    }

    #[test]
    fn imports_make_a_named_layout_space_of_protected_items() {
        // P3D-048, DEV-062: imported items refuse edits until their protection is lifted.
        let (mut s, root) = project();
        let (space, ids) = imported(&mut s, root);
        assert_eq!(
            s.doc.get(space).unwrap().text(layout_space::NAME_KEY),
            "Bracket"
        );
        assert_eq!(ids.len(), 2);
        let pin = s.doc.get(ids[1]).unwrap();
        assert_eq!(pin.text(NAME_KEY), "Pin");
        assert_eq!(world(&s.doc, pin).translation, v3(20.0, 0.0, 0.0));
        assert!(protection::protected(&s.doc, pin));
        assert!(s.commit("move", set_placement(ids[1], &at(30.0))).is_err());
        s.commit_system("lift", vec![protection::set_suspended(ids[1], true)])
            .unwrap();
        s.commit("move", set_placement(ids[1], &at(30.0))).unwrap();
        // The layout space itself takes new components.
        let extra = new_item(space, "Extra", &"c".repeat(64), &at(0.0), "");
        s.commit("add", vec![Change::Insert(extra)]).unwrap();
        // A second import of the same file gets its own name.
        let (_, ids2) = imported(&mut s, root);
        let space2 = layout_space_of(&s.doc, s.doc.get(ids2[0]).unwrap()).unwrap();
        assert_eq!(
            s.doc.get(space2).unwrap().text(layout_space::NAME_KEY),
            "Bracket (2)"
        );
    }

    #[test]
    fn united_items_are_one_item_until_undone() {
        // P3D-026 AC: two united solids are one item; undo separates them.
        let (mut s, root) = project();
        let (space, ids) = imported(&mut s, root);
        assert!(
            unite(&s.doc, &ids, &"d".repeat(64), &at(5.0))
                .and_then(|(_, c)| s.commit("unite", c).map_err(|e| e.to_string()))
                .is_err(),
            "protected items refuse"
        );
        s.commit_system(
            "lift",
            ids.iter()
                .map(|i| protection::set_suspended(*i, true))
                .collect(),
        )
        .unwrap();
        let rel = relative(
            &s.doc,
            s.doc.get(ids[0]).unwrap(),
            s.doc.get(ids[1]).unwrap(),
        );
        assert_eq!(rel.translation, v3(20.0, 0.0, 0.0));
        let (one, changes) = unite(&s.doc, &ids, &"d".repeat(64), &at(5.0)).unwrap();
        s.commit("unite", changes).unwrap();
        let items: Vec<ObjectId> = items_in(&s.doc, space).iter().map(|o| o.id).collect();
        assert_eq!(items, [one]);
        let o = s.doc.get(one).unwrap();
        assert_eq!(o.text(NAME_KEY), "Block");
        assert_eq!(o.text(MODEL_KEY), "d".repeat(64));
        assert_eq!(protection::sources(o), [Source::Import3d]);
        s.undo().unwrap();
        assert_eq!(items_in(&s.doc, space).len(), 2);
        assert!(unite(&s.doc, &ids[..1], "x", &at(5.0)).is_err());
    }

    #[test]
    fn world_transforms_compose_along_the_mounting_chain() {
        // ADR-0119: moving what an item is mounted on moves the item.
        let (mut s, root) = project();
        let (space, c) = layout_space::create(&s.doc, root, "1", "").unwrap();
        let panel = new_item(space, "Panel", "", &at(100.0), "");
        let pid = panel.id;
        let quarter = Rigid::from_frame(
            v3(0.0, 10.0, 0.0),
            v3(0.0, 1.0, 0.0),
            v3(-1.0, 0.0, 0.0),
            v3(0.0, 0.0, 1.0),
        );
        let device = new_item(pid, "Device", "", &quarter, "");
        let did = device.id;
        s.commit("x", vec![c, Change::Insert(panel), Change::Insert(device)])
            .unwrap();
        let w = world(&s.doc, s.doc.get(did).unwrap());
        let p = w.apply(v3(1.0, 0.0, 0.0));
        assert!((p - v3(100.0, 11.0, 0.0)).length() < 1e-9, "{p:?}");
        assert_eq!(
            items_in(&s.doc, space)
                .iter()
                .map(|o| o.id)
                .collect::<Vec<_>>(),
            [pid, did]
        );
    }
}
