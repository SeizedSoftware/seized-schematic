//! Patterns of placed parts (T10.36; spec HPRJ-061): copies of the selected parts on a
//! grid of counts and distances along X, Y and Z, named from a prefix, separator and first
//! number, kept together under a Pattern node with the originals. The node moves and turns
//! its members together; a member alone cannot be moved or turned. Deleting a member deletes
//! the whole pattern with the originals; deleting only the node leaves every member as an
//! independent part.

use seized_geom::design::Pattern;
use seized_geom::view3d::Vec3;

use crate::command::Change;
use crate::harness_accessories as ac;
use crate::harness_attached as at;
use crate::harness_doc as hd;
use crate::harness_manipulate as hm;
use crate::harness_project as hpj;
use crate::object::{Document, Object, ObjectId};
use crate::value::Value;

pub const CLASS: &str = "harness_pattern";
pub const NAME_KEY: &str = "harness_pattern.name";
/// On each member: the pattern it belongs to.
pub const MEMBER_KEY: &str = "harness.pattern";

/// Which accessories the copies get that the originals have (HPRJ-061): those their library
/// part never goes without, and the others.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Accessories {
    pub mandatory: bool,
    pub optional: bool,
}

impl Default for Accessories {
    fn default() -> Self {
        Accessories {
            mandatory: true,
            optional: true,
        }
    }
}

/// The settings a new pattern starts from.
pub fn default_pattern() -> Pattern {
    Pattern {
        counts: [2, 1, 1],
        offsets: [20.0; 3],
        prefix: "X".into(),
        ..Pattern::default()
    }
}

/// What serves placement `o` and comes along with its copies: its accessories and the parts
/// attached to its pins, those of a wire left out, with the key naming what they serve.
fn serving<'a>(
    doc: &'a Document,
    document: ObjectId,
    o: &Object,
    which: Accessories,
) -> Vec<(&'a Object, &'static str)> {
    let part = hd::stored_part(doc, o);
    let choices = part.map_or(Vec::new(), |p| ac::choices(doc, p.id));
    doc.children(document)
        .filter_map(|a| {
            let (key, number, variant) = match a.class.as_str() {
                at::CLASS if a.text(at::WIRE_KEY).is_empty() => (
                    at::PLACEMENT_KEY,
                    a.text(at::PART_KEY),
                    a.text(at::VARIANT_KEY),
                ),
                ac::CLASS => (ac::HOST_KEY, a.text(ac::PART_KEY), a.text(ac::VARIANT_KEY)),
                hd::PLACEMENT_CLASS => {
                    let (number, variant) = hd::part_of(a);
                    (ac::HOST_KEY, number, variant)
                }
                _ => return None,
            };
            if ObjectId::parse(a.text(key)) != Some(o.id) {
                return None;
            }
            let mandatory = choices
                .iter()
                .any(|c| c.mandatory && c.number == number && c.variant == variant);
            let wanted = if mandatory {
                which.mandatory
            } else {
                which.optional
            };
            wanted.then_some((a, key))
        })
        .collect()
}

/// Whether placement `o` can be patterned: a placed library part, not an imported model,
/// and not in a pattern already.
pub fn patternable(o: &Object) -> bool {
    o.class == hd::PLACEMENT_CLASS
        && !crate::harness_doc_exchange::is_imported(o)
        && pattern_of(o).is_none()
}

/// The pattern placement `o` belongs to.
pub fn pattern_of(o: &Object) -> Option<ObjectId> {
    ObjectId::parse(o.text(MEMBER_KEY))
}

/// The members of pattern `p`, the originals included.
pub fn members(doc: &Document, document: ObjectId, p: ObjectId) -> Vec<ObjectId> {
    let t = p.to_string();
    doc.children(document)
        .filter(|o| o.text(MEMBER_KEY) == t)
        .map(|o| o.id)
        .collect()
}

/// Document `document`'s patterns.
pub fn patterns(doc: &Document, document: ObjectId) -> Vec<&Object> {
    doc.children(document)
        .filter(|o| o.class == CLASS)
        .collect()
}

/// Create pattern (HPRJ-061): copies of `sources` in the cells of `p`, all of them (the
/// sources too) members of a new Pattern node. Returns the node.
pub fn create(
    doc: &Document,
    document: ObjectId,
    sources: &[ObjectId],
    p: &Pattern,
    accessories: Accessories,
) -> Result<(ObjectId, Vec<Change>), String> {
    if sources.is_empty() {
        return Err("Select the parts to pattern".into());
    }
    let cells = p.cells()?;
    if cells.len() < 2 {
        return Err("A pattern needs more than one copy".into());
    }
    let objects: Vec<&Object> = sources
        .iter()
        .map(|id| doc.get(*id).ok_or("A part is gone"))
        .collect::<Result<_, _>>()?;
    if let Some(o) = objects.iter().find(|o| !patternable(o)) {
        return Err(format!(
            "{} cannot be patterned (an imported model, or in a pattern already)",
            o.text(hd::NAME_KEY)
        ));
    }
    let mut node = Object::new(CLASS);
    node.parent = Some(document);
    let node_name = format!("Pattern {}", patterns(doc, document).len() + 1);
    node.props.insert_raw(NAME_KEY, 0, Value::Text(node_name));
    let pid = node.id;
    let member = Value::Text(pid.to_string());
    let mut out = vec![Change::Insert(node)];
    out.extend(
        sources
            .iter()
            .map(|id| Change::set(*id, MEMBER_KEY, member.clone())),
    );
    let mut n = 0;
    for d in &cells[1..] {
        for o in &objects {
            let (copy, cs) = hpj::copy_subtree(doc, o.id, &p.name(n));
            n += 1;
            out.extend(cs);
            out.extend(moved(o, copy, *d));
            out.push(Change::set(copy, MEMBER_KEY, member.clone()));
            for (a, key) in serving(doc, document, o, accessories) {
                // Selected too, it is copied as a part of its own.
                if sources.contains(&a.id) {
                    continue;
                }
                let (with, cs) = hpj::copy_subtree(doc, a.id, a.text(hd::NAME_KEY));
                out.extend(cs);
                out.push(Change::set(with, key, Value::Text(copy.to_string())));
                if a.class == hd::PLACEMENT_CLASS {
                    out.extend(moved(a, with, *d));
                }
                // One that follows its host does so in the copy too.
                for c in hm::constraints_of(doc, document, a.id) {
                    if hm::ends(c) == Some((o.id, a.id)) {
                        let (own, cs) = hpj::copy_subtree(doc, c.id, "");
                        out.extend(cs);
                        for (key, id) in [(hm::MASTER_KEY, copy), (hm::SLAVE_KEY, with)] {
                            out.push(Change::set(own, key, Value::Text(id.to_string())));
                        }
                    }
                }
            }
        }
    }
    Ok((pid, out))
}

/// The changes putting `copy`, a copy of placement `o`, `d` beside it.
fn moved(o: &Object, copy: ObjectId, d: Vec3) -> impl Iterator<Item = Change> {
    let [x, y, z] = hd::position(o);
    hd::TRANSFORM_KEYS[..3]
        .iter()
        .zip([x + d.x, y + d.y, z + d.z])
        .map(move |(key, v)| Change::set(copy, key, Value::Dec(v)))
}

/// The patterns `ids` have a member of, and all their members (HPRJ-061: deleting one
/// deletes the pattern with the originals).
pub fn whole(
    doc: &Document,
    document: ObjectId,
    ids: &[ObjectId],
) -> (Vec<ObjectId>, Vec<ObjectId>) {
    let mut nodes: Vec<ObjectId> = (ids.iter())
        .filter_map(|id| doc.get(*id).and_then(pattern_of))
        .collect();
    nodes.sort();
    nodes.dedup();
    let all = (nodes.iter())
        .flat_map(|p| members(doc, document, *p))
        .collect();
    (nodes, all)
}

/// Delete of the node only (HPRJ-061): every member stays, on its own.
pub fn delete_node(doc: &Document, document: ObjectId, p: ObjectId) -> Vec<Change> {
    let mut out: Vec<Change> = members(doc, document, p)
        .into_iter()
        .map(|m| Change::SetProp {
            id: m,
            key: MEMBER_KEY.into(),
            slot: 0,
            value: None,
        })
        .collect();
    out.push(Change::Remove(p));
    out
}
