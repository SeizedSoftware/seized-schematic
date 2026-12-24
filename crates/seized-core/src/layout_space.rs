//! Layout spaces (T8.2, ADR-0119; spec P3D-001, P3D-002): page-independent 3D containers
//! under the project, holding their placements as their subtree.

use crate::command::Change;
use crate::identifier::{Block, DEVICE_BLOCKS};
use crate::numbering::CopyMode;
use crate::object::{Document, Object, ObjectId};
use crate::value::Value;

pub const CLASS: &str = "layout_space";
pub const NAME_KEY: &str = "layout_space_name";
/// Free text, shown in the navigator tree too (P3D-002).
pub const DESCRIPTION_KEY: &str = "layout_space_description";
/// The item labeling of the layout space (P3D-057): property keys, one per line, used by
/// model views labelled "from layout space".
pub const LABELS_KEY: &str = "layout_space_labels";

/// The structure identifier blocks a layout space carries (P3D-002: the device tags' set,
/// without the device identifier itself).
pub fn structure_blocks() -> impl Iterator<Item = Block> {
    DEVICE_BLOCKS.into_iter().filter(|b| *b != Block::Device)
}

/// The project's layout spaces, by name (numbers in numeric order).
pub fn layout_spaces(doc: &Document) -> Vec<&Object> {
    let mut v: Vec<&Object> = doc.of_class(CLASS).collect();
    v.sort_by(|a, b| {
        let key = |o: &Object| {
            let n = o.text(NAME_KEY);
            (n.parse::<u64>().ok(), n.to_string())
        };
        match (key(a), key(b)) {
            ((Some(x), _), (Some(y), _)) => x.cmp(&y),
            ((Some(_), _), _) => std::cmp::Ordering::Less,
            (_, (Some(_), _)) => std::cmp::Ordering::Greater,
            ((_, x), (_, y)) => x.cmp(&y),
        }
    });
    v
}

/// The name proposed for a new layout space (P3D-002): the number after the highest
/// numeric name.
pub fn next_name(doc: &Document) -> String {
    let highest = doc
        .of_class(CLASS)
        .filter_map(|o| o.text(NAME_KEY).trim().parse::<u64>().ok())
        .max()
        .unwrap_or(0);
    (highest + 1).to_string()
}

/// A new layout space named `name` under the project `root` (P3D-001).
pub fn create(
    doc: &Document,
    root: ObjectId,
    name: &str,
    description: &str,
) -> Result<(ObjectId, Change), String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("A layout space needs a name".into());
    }
    if doc.of_class(CLASS).any(|o| o.text(NAME_KEY) == name) {
        return Err(format!("A layout space {name} exists"));
    }
    let mut o = Object::new(CLASS);
    o.parent = Some(root);
    o.props.insert_raw(NAME_KEY, 0, Value::Text(name.into()));
    if !description.trim().is_empty() {
        o.props
            .insert_raw(DESCRIPTION_KEY, 0, Value::Text(description.trim().into()));
    }
    Ok((o.id, Change::Insert(o)))
}

/// Deleting layout space `id` (P3D-001): it and everything in it. A device with a function
/// elsewhere (a schematic, the 2D panel layout) keeps it; an item only in the layout space
/// goes (ADR-0119).
pub fn delete(doc: &Document, id: ObjectId) -> Vec<Change> {
    crate::command::remove_subtree(doc, id)
}

/// How many layout spaces the project has (PRJ-025).
pub fn count(doc: &Document) -> usize {
    doc.of_class(CLASS).count()
}

/// The text the navigator shows for layout space `o` (P3D-002): its name and description.
pub fn label(o: &Object) -> String {
    let d = o.text(DESCRIPTION_KEY);
    if d.is_empty() {
        o.text(NAME_KEY).to_string()
    } else {
        format!("{} - {d}", o.text(NAME_KEY))
    }
}

// --- Copying (P3D-007, ADR-0129) -----------------------------------------------------------

/// A copied layout space: the layout space object first, then its subtree, parents before
/// children, without its saved views (P3D-010).
#[derive(Debug, Clone, PartialEq)]
pub struct LayoutSpaceCopy {
    pub objects: Vec<Object>,
}

impl LayoutSpaceCopy {
    pub fn name(&self) -> &str {
        self.objects[0].text(NAME_KEY)
    }

    /// The model hashes the copy's items draw (ADR-0120): stored in a target project
    /// before pasting there.
    pub fn models(&self) -> std::collections::BTreeSet<String> {
        crate::placement3d::models(&self.objects)
    }
}

/// Copies layout space `id` with everything in it (P3D-007), saved views excepted.
pub fn copy(doc: &Document, id: ObjectId) -> Option<LayoutSpaceCopy> {
    let space = doc.get(id).filter(|o| o.class == CLASS)?;
    let mut objects = vec![space.clone()];
    let mut k = 0;
    while k < objects.len() {
        let at = objects[k].id;
        objects.extend(
            doc.children(at)
                .filter(|c| c.class != crate::saved_views3d::CLASS)
                .cloned(),
        );
        k += 1;
    }
    Some(LayoutSpaceCopy { objects })
}

/// A layout space to paste (P3D-007): what it is called where it comes from, and its name and
/// structure identifiers as pasted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PasteRow {
    pub source: String,
    pub target: String,
    pub structure: Vec<(Block, String)>,
}

/// The rows proposed for `copies`: their own names and structure identifiers, those of
/// `blocks` and any other they use.
pub fn paste_rows(copies: &[LayoutSpaceCopy], blocks: &[Block]) -> Vec<PasteRow> {
    let used = |b: &Block| {
        let key = b.key();
        blocks.contains(b) || copies.iter().any(|c| !c.objects[0].text(key).is_empty())
    };
    let shown: Vec<Block> = structure_blocks().filter(used).collect();
    copies
        .iter()
        .map(|c| PasteRow {
            source: c.name().to_string(),
            target: c.name().to_string(),
            structure: shown
                .iter()
                .map(|b| (*b, c.objects[0].text(b.key()).to_string()))
                .collect(),
        })
        .collect()
}

/// Automatic layout space name (P3D-007): the rows numbered on from the highest number.
pub fn automatic_names(doc: &Document, rows: &mut [PasteRow]) {
    let first: u64 = next_name(doc).parse().unwrap_or(1);
    for (row, n) in rows.iter_mut().zip(first..) {
        row.target = n.to_string();
    }
}

/// The number at the end of `tag` and the text before it.
fn split_number(tag: &str) -> (&str, Option<u64>) {
    let digits = tag.chars().rev().take_while(char::is_ascii_digit).count();
    let (stem, n) = tag.split_at(tag.len() - digits);
    (stem, n.parse().ok())
}

/// Clones of `objects` (parents before children) with fresh ids (ADR-0129): parents inside
/// the set remapped, the others replaced by `top_parent`; text properties naming a cloned
/// object follow it, and other UUID tags (element groups) become the clones' own.
pub fn clone_objects(doc: &Document, objects: &[Object], top_parent: ObjectId) -> Vec<Object> {
    let ids: std::collections::HashMap<String, ObjectId> = objects
        .iter()
        .map(|o| (o.id.to_string(), ObjectId::new()))
        .collect();
    let remap = |id: ObjectId| ids.get(&id.to_string()).copied();
    let mut fresh: std::collections::HashMap<String, String> = Default::default();
    let mut out = Vec::with_capacity(objects.len());
    for src in objects {
        let mut o = src.clone();
        o.id = remap(src.id).expect("every copied object has a new id");
        o.parent = Some(src.parent.and_then(remap).unwrap_or(top_parent));
        let texts: Vec<(String, u16, String)> = o
            .props
            .iter()
            .filter_map(|(key, slot, v)| match v {
                Value::Text(t) => Some((key.to_string(), slot, t.clone())),
                _ => None,
            })
            .collect();
        for (key, slot, t) in texts {
            let new = match ids.get(&t) {
                Some(id) => Some(id.to_string()),
                None => fresh_tag(doc, &t, &mut fresh),
            };
            if let Some(new) = new {
                o.props.insert_raw(&key, slot, Value::Text(new));
            }
        }
        out.push(o);
    }
    out
}

/// A UUID tag that is no object's id, such as an element group (P3D-023), replaced by a
/// fresh one, the same for every use within one paste, so the copy forms its own groups.
fn fresh_tag(
    doc: &Document,
    t: &str,
    fresh: &mut std::collections::HashMap<String, String>,
) -> Option<String> {
    let u = ObjectId::parse(t)?;
    if doc.get(u).is_some() {
        return None;
    }
    Some(
        fresh
            .entry(t.to_string())
            .or_insert_with(|| ObjectId::new().to_string())
            .clone(),
    )
}

/// Numbers the device tags and grouping signs of copies `objects` anew as `mode` says
/// (ADR-0129): the same tag gets one new number throughout the copy. `pending` are the copies
/// made with them.
pub fn renumber(doc: &Document, pending: &[Change], objects: &mut [Object], mode: CopyMode) {
    if mode == CopyMode::Keep {
        return;
    }
    let device = Block::Device.key();
    // A flagged tag has its number too.
    let plain = |t: &str| t.strip_prefix('?').unwrap_or(t).to_string();
    let copied = pending.iter().filter_map(|c| match c {
        Change::Insert(o) => Some(o),
        _ => None,
    });
    let mut taken: Vec<String> = doc
        .iter()
        .chain(copied)
        .map(|o| plain(o.text(device)))
        .filter(|t| !t.is_empty())
        .collect();
    let mut tags: std::collections::HashMap<String, String> = Default::default();
    for o in objects.iter_mut() {
        let t = plain(o.text(device));
        if t.is_empty() {
            continue;
        }
        let new = tags.entry(t).or_insert_with_key(|t| {
            let (stem, _) = split_number(t);
            let highest = taken
                .iter()
                .filter_map(|x| match split_number(x) {
                    (s, n) if s == stem => n,
                    _ => None,
                })
                .max()
                .unwrap_or(0);
            let n = format!("{stem}{}", highest + 1);
            taken.push(n.clone());
            match mode {
                CopyMode::Flag => format!("?{n}"),
                _ => n,
            }
        });
        o.props.insert_raw(device, 0, Value::Text(new.clone()));
    }
    let mut signed = pending.to_vec();
    for o in objects.iter_mut() {
        let sign = o.text(crate::mechanics3d::GROUPING_KEY).to_string();
        if sign.is_empty() {
            continue;
        }
        let (prefix, _) = split_number(&sign);
        let new = crate::mechanics3d::next_sign(doc, &signed, prefix);
        let key = crate::mechanics3d::GROUPING_KEY;
        o.props.insert_raw(key, 0, Value::Text(new));
        signed.push(Change::Insert(o.clone()));
    }
}

/// Whether [`renumber`] would change `o`.
pub fn is_numbered(o: &Object) -> bool {
    !o.text(Block::Device.key()).is_empty() || !o.text(crate::mechanics3d::GROUPING_KEY).is_empty()
}

/// The layout spaces of `doc` that pasting `rows` replaces: refused without `overwrite`, and
/// so are a row without a name and two with the same.
pub fn check_names(
    doc: &Document,
    rows: &[PasteRow],
    overwrite: bool,
) -> Result<Vec<ObjectId>, String> {
    let mut names: Vec<&str> = Vec::new();
    let mut replaced = Vec::new();
    for row in rows {
        let name = row.target.trim();
        if name.is_empty() {
            return Err("A layout space needs a name".into());
        }
        if names.contains(&name) {
            return Err(format!("Two layout spaces would be called {name}"));
        }
        names.push(name);
        match doc.of_class(CLASS).find(|o| o.text(NAME_KEY) == name) {
            Some(_) if !overwrite => return Err(format!("A layout space {name} exists")),
            Some(o) => replaced.push(o.id),
            None => {}
        }
    }
    Ok(replaced)
}

/// Pastes `copies` under project `root` as `rows` say (P3D-007, ADR-0129): fresh ids, the
/// references inside each remapped, a namesake replaced only with `overwrite`, tags and
/// grouping signs numbered as `mode` says. An item with a structure identifier of its layout
/// space gets the new one with it.
pub fn paste(
    doc: &Document,
    root: ObjectId,
    copies: &[LayoutSpaceCopy],
    rows: &[PasteRow],
    overwrite: bool,
    mode: CopyMode,
) -> Result<(Vec<ObjectId>, Vec<Change>), String> {
    let mut changes = Vec::new();
    for old in check_names(doc, rows, overwrite)? {
        changes.extend(delete(doc, old));
    }
    let mut ids = Vec::new();
    for (copy, row) in copies.iter().zip(rows) {
        let mut out = clone_objects(doc, &copy.objects, root);
        crate::placeholder::follow(&copy.objects, &mut out, None, Some(root));
        renumber(doc, &changes, &mut out, mode);
        for (block, value) in &row.structure {
            let was = copy.objects[0].text(block.key());
            let now = value.trim();
            if now == was {
                continue;
            }
            let (space, items) = out.split_first_mut().expect("the layout space itself");
            let follow = items
                .iter_mut()
                .filter(|o| !was.is_empty() && o.text(block.key()) == was);
            for o in std::iter::once(space).chain(follow) {
                if now.is_empty() {
                    o.props.remove(block.key(), 0);
                } else {
                    let now = Value::Text(now.to_string());
                    o.props.insert_raw(block.key(), 0, now);
                }
            }
        }
        let name = Value::Text(row.target.trim().to_string());
        out[0].props.insert_raw(NAME_KEY, 0, name);
        ids.push(out[0].id);
        changes.extend(out.into_iter().map(Change::Insert));
    }
    Ok((ids, changes))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Session;
    use crate::function::{self, Representation};
    use crate::props::{PropertyRegistry, class};

    const COIL: &str = "electrical_engineering/coils_contacts_and_protective_circuits/coil/coil_2_connection_points/coil_general";

    fn project() -> (Session, ObjectId, ObjectId) {
        let root = Object::new(class::PROJECT);
        let root_id = root.id;
        let mut page = Object::new(class::PAGE);
        page.parent = Some(root_id);
        let page_id = page.id;
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        s.commit_system("p", vec![Change::Insert(root), Change::Insert(page)])
            .unwrap();
        (s, root_id, page_id)
    }

    fn function_at(s: &mut Session, parent: ObjectId, dt: &str, r: Representation) -> ObjectId {
        let mut f = Object::new(function::CLASS);
        f.parent = Some(parent);
        f.props
            .insert_raw(Block::Device.key(), 0, Value::Text(dt.into()));
        f.props
            .insert_raw(function::DEFINITION_KEY, 0, Value::Text(COIL.into()));
        f.props
            .insert_raw(function::REPRESENTATION_KEY, 0, Value::Int(r.code()));
        let id = f.id;
        s.commit_system("f", vec![Change::Insert(f)]).unwrap();
        id
    }

    #[test]
    fn names_are_consecutive_numbers() {
        // P3D-002 AC: two new layout spaces get consecutive numbers.
        let (mut s, root, _) = project();
        assert_eq!(next_name(&s.doc), "1");
        let (_, c) = create(&s.doc, root, &next_name(&s.doc), "").unwrap();
        s.commit("ls", vec![c]).unwrap();
        assert_eq!(next_name(&s.doc), "2");
        let (_, c) = create(&s.doc, root, &next_name(&s.doc), "Enclosure A").unwrap();
        s.commit("ls", vec![c]).unwrap();
        let names: Vec<&str> = layout_spaces(&s.doc)
            .iter()
            .map(|o| o.text(NAME_KEY))
            .collect();
        assert_eq!(names, ["1", "2"]);
        assert_eq!(label(layout_spaces(&s.doc)[1]), "2 - Enclosure A");
        assert!(create(&s.doc, root, "2", "").is_err(), "names are unique");
        assert_eq!(count(&s.doc), 2);
    }

    #[test]
    fn deleting_keeps_devices_placed_elsewhere() {
        // P3D-001 AC: a panel also placed in a schematic stays; a rail-only item goes.
        let (mut s, root, page) = project();
        let (ls, c) = create(&s.doc, root, "1", "").unwrap();
        s.commit("ls", vec![c]).unwrap();
        function_at(&mut s, page, "U1", Representation::MultiLine);
        let panel = function_at(&mut s, ls, "U1", Representation::MountingLayout3d);
        let rail = function_at(&mut s, ls, "R1", Representation::MountingLayout3d);
        s.commit("delete", delete(&s.doc, ls)).unwrap();
        assert!(s.doc.get(ls).is_none());
        assert!(s.doc.get(panel).is_none() && s.doc.get(rail).is_none());
        let tags: Vec<String> = function::devices(&s.doc, &Default::default())
            .into_iter()
            .map(|d| d.tag)
            .collect();
        assert!(tags.iter().any(|t| t.contains("U1")), "{tags:?}");
        assert!(!tags.iter().any(|t| t.contains("R1")), "{tags:?}");
    }
    /// An item `dt` under `parent` with grouping sign `sign`.
    fn item(s: &mut Session, parent: ObjectId, dt: &str, sign: &str) -> ObjectId {
        let mut o = crate::placement3d::new_item(
            parent,
            dt,
            "hash",
            &seized_geom::model3d::Rigid::IDENTITY,
            COIL,
        );
        if !dt.is_empty() {
            o.props
                .insert_raw(Block::Device.key(), 0, Value::Text(dt.into()));
        }
        if !sign.is_empty() {
            o.props.insert_raw(
                crate::mechanics3d::GROUPING_KEY,
                0,
                Value::Text(sign.into()),
            );
        }
        let id = o.id;
        s.commit_system("i", vec![Change::Insert(o)]).unwrap();
        id
    }

    #[test]
    fn a_flagged_copy_takes_the_next_number_and_a_question_mark() {
        let (mut s, root, _) = project();
        let (space, c) = create(&s.doc, root, "1", "").unwrap();
        s.commit("ls", vec![c]).unwrap();
        for dt in ["K1", "K1", "K2"] {
            item(&mut s, space, dt, "");
        }
        let mut copies = copy(&s.doc, space).unwrap().objects;
        let device = Block::Device.key();
        let tags = |o: &[Object]| -> Vec<String> {
            let all = o.iter().map(|o| o.text(device).to_string());
            let mut all: Vec<String> = all.filter(|t| !t.is_empty()).collect();
            all.sort();
            all
        };
        renumber(&s.doc, &[], &mut copies, CopyMode::Flag);
        assert_eq!(tags(&copies), ["?K3", "?K3", "?K4"], "one number a device");
        // The next copies count on from there, also from a flagged one.
        let pending: Vec<Change> = copies.iter().cloned().map(Change::Insert).collect();
        renumber(&s.doc, &pending, &mut copies, CopyMode::Number);
        assert_eq!(tags(&copies), ["K5", "K5", "K6"]);
    }

    #[test]
    fn copying_space_1_of_three_gives_space_4_with_renumbered_tags() {
        // P3D-007 AC.
        let (mut s, root, _) = project();
        let mut spaces = Vec::new();
        for n in ["1", "2", "3"] {
            let (id, c) = create(&s.doc, root, n, "").unwrap();
            s.commit("ls", vec![c]).unwrap();
            spaces.push(id);
        }
        let panel = item(&mut s, spaces[0], "", "MP1");
        let k1 = item(&mut s, panel, "K1", "");
        // A second item of the same device, grouped with the first.
        let k1b = item(&mut s, panel, "K1", "");
        s.commit("group", crate::edit3d::group(&[k1, k1b]).unwrap())
            .unwrap();
        item(&mut s, spaces[1], "K2", "");
        let (v, c) = crate::saved_views3d::save(&s.doc, spaces[0], 1, &Default::default()).unwrap();
        s.commit_system("v", c).unwrap();
        let copy = copy(&s.doc, spaces[0]).unwrap();
        assert!(copy.objects.iter().all(|o| o.id != v), "views stay behind");
        let copies = [copy];
        let mut rows = paste_rows(&copies, &[]);
        automatic_names(&s.doc, &mut rows);
        let (new, c) = paste(&s.doc, root, &copies, &rows, false, CopyMode::Number).unwrap();
        let new = new[0];
        s.commit("paste", c).unwrap();
        let o = s.doc.get(new).unwrap();
        assert_eq!(o.text(NAME_KEY), "4");
        let items = crate::placement3d::items_in(&s.doc, new);
        let tags: Vec<&str> = items.iter().map(|i| i.text(Block::Device.key())).collect();
        assert_eq!(tags, ["", "K3", "K3"], "K1 and K2 are taken");
        assert_eq!(items[0].text(crate::mechanics3d::GROUPING_KEY), "MP2");
        // The copies form a group of their own.
        let g = items[1].text(crate::edit3d::GROUP_KEY);
        assert_eq!(g, items[2].text(crate::edit3d::GROUP_KEY));
        assert_ne!(g, s.doc.get(k1).unwrap().text(crate::edit3d::GROUP_KEY));
        assert!(s.doc.get(k1).is_some(), "the source stays");
        assert!(crate::saved_views3d::views(&s.doc, new).is_empty());
        // A typed name that exists is refused unless overwritten.
        rows[0].target = "2".into();
        let paste =
            |overwrite| super::paste(&s.doc, root, &copies, &rows, overwrite, CopyMode::Keep);
        assert!(paste(false).is_err());
        let (over, c) = paste(true).unwrap();
        let over = over[0];
        s.commit("paste", c).unwrap();
        assert!(s.doc.get(spaces[1]).is_none());
        let tags: Vec<&str> = crate::placement3d::items_in(&s.doc, over)
            .iter()
            .map(|i| i.text(Block::Device.key()))
            .collect();
        assert_eq!(tags, ["", "K1", "K1"], "without numbering the tags stay");
    }

    #[test]
    fn several_spaces_are_pasted_with_structure_identifiers_of_their_own() {
        // P3D-007: the table with several sources.
        let (mut s, root, _) = project();
        let plant = Block::FunctionDesignation.key();
        let mut copies = Vec::new();
        for n in ["1", "2"] {
            let (space, c) = create(&s.doc, root, n, "").unwrap();
            s.commit(
                "ls",
                vec![c, Change::set(space, plant, Value::Text("A".into()))],
            )
            .unwrap();
            for (dt, own) in [("K1", "A"), ("K2", "B")] {
                let id = item(&mut s, space, dt, "");
                s.commit("s", vec![Change::set(id, plant, Value::Text(own.into()))])
                    .unwrap();
            }
            copies.push(copy(&s.doc, space).unwrap());
        }
        let mut rows = paste_rows(&copies, &[]);
        assert_eq!(
            rows[1].structure,
            [(Block::FunctionDesignation, "A".to_string())]
        );
        let refused = paste(&s.doc, root, &copies, &rows, false, CopyMode::Keep);
        assert!(refused.unwrap_err().contains("exists"));
        automatic_names(&s.doc, &mut rows);
        rows[1].structure[0].1 = "C".into();
        let (new, c) = paste(&s.doc, root, &copies, &rows, false, CopyMode::Number).unwrap();
        s.commit("paste", c).unwrap();
        let seen = |id: ObjectId| -> Vec<(String, String)> {
            let items = crate::placement3d::items_in(&s.doc, id);
            let space = s.doc.get(id).unwrap();
            std::iter::once((space.text(NAME_KEY).into(), space.text(plant).into()))
                .chain(
                    items
                        .iter()
                        .map(|o| (o.text(Block::Device.key()).into(), o.text(plant).into())),
                )
                .collect()
        };
        let pairs = |v: &[(&str, &str)]| -> Vec<(String, String)> {
            v.iter()
                .map(|(a, b)| (a.to_string(), b.to_string()))
                .collect()
        };
        assert_eq!(seen(new[0]), pairs(&[("3", "A"), ("K3", "A"), ("K4", "B")]));
        assert_eq!(seen(new[1]), pairs(&[("4", "C"), ("K5", "C"), ("K6", "B")]));
        rows[0].target = "7".into();
        rows[1].target = "7 ".into();
        let twice = paste(&s.doc, root, &copies, &rows, false, CopyMode::Keep);
        assert!(twice.unwrap_err().contains("7"));
    }
}
