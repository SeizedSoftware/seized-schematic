//! Patterns of placed parts (T10.36; spec HPRJ-061): copies of the selected parts on a
//! grid of counts and distances along X, Y and Z, named from a prefix, separator and first
//! number, kept together under a Pattern node with the originals. The node moves and turns
//! its members together; a member alone cannot be moved or turned. Deleting a member deletes
//! the whole pattern with the originals; deleting only the node leaves every member as an
//! independent part.

use crate::command::Change;
use crate::harness_doc as hd;
use crate::harness_project as hpj;
use crate::object::{Document, Object, ObjectId};
use crate::value::Value;

pub const CLASS: &str = "harness_pattern";
pub const NAME_KEY: &str = "harness_pattern.name";
/// On each member: the pattern it belongs to.
pub const MEMBER_KEY: &str = "harness.pattern";

/// What a pattern is made of (HPRJ-061).
#[derive(Debug, Clone, PartialEq)]
pub struct Pattern {
    /// Copies along X, Y and Z, the original included (at least 1 each).
    pub counts: [usize; 3],
    /// The step along each axis, mm; negative goes the other way.
    pub distance: [f64; 3],
    pub prefix: String,
    pub separator: String,
    /// The number of the first copy's name.
    pub first: usize,
}

impl Default for Pattern {
    fn default() -> Self {
        Pattern {
            counts: [2, 1, 1],
            distance: [20.0, 20.0, 20.0],
            prefix: "X".into(),
            separator: String::new(),
            first: 1,
        }
    }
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

/// Create pattern (HPRJ-061): copies of `sources` on the grid of `p`, all of them (the
/// sources too) members of a new Pattern node. Returns the node.
pub fn create(
    doc: &Document,
    document: ObjectId,
    sources: &[ObjectId],
    p: &Pattern,
) -> Result<(ObjectId, Vec<Change>), String> {
    if sources.is_empty() {
        return Err("Select the parts to pattern".into());
    }
    if p.counts.contains(&0) {
        return Err("Each direction needs at least one copy".into());
    }
    if p.counts.iter().product::<usize>() < 2 {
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
    let mut n = p.first;
    for k in 0..p.counts[2] {
        for j in 0..p.counts[1] {
            for i in 0..p.counts[0] {
                if (i, j, k) == (0, 0, 0) {
                    continue;
                }
                let d = [
                    p.distance[0] * i as f64,
                    p.distance[1] * j as f64,
                    p.distance[2] * k as f64,
                ];
                for o in &objects {
                    let name = format!("{}{}{n}", p.prefix, p.separator);
                    n += 1;
                    let (copy, mut cs) = hpj::copy_subtree(doc, o.id, &name);
                    for c in &mut cs {
                        if let Change::Insert(x) = c
                            && x.id == copy
                        {
                            let at = hd::position(o);
                            for (key, v) in hd::TRANSFORM_KEYS[..3].iter().zip([0, 1, 2]) {
                                x.props.insert_raw(key, 0, Value::Dec(at[v] + d[v]));
                            }
                            x.props.insert_raw(MEMBER_KEY, 0, member.clone());
                        }
                    }
                    out.extend(cs);
                }
            }
        }
    }
    Ok((pid, out))
}

/// Delete of a member (HPRJ-061): the whole pattern goes, the originals and the node too.
pub fn delete_whole(doc: &Document, document: ObjectId, member: ObjectId) -> Vec<Change> {
    let Some(p) = doc.get(member).and_then(pattern_of) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for m in members(doc, document, p) {
        out.extend(crate::command::remove_subtree(doc, m));
    }
    out.push(Change::Remove(p));
    out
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
