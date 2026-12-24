//! Complex entities (T10.51; spec HWS-034): reusable groups of harness objects. Members
//! come with their mandatory dependencies (the objects they reference: a path's end
//! placements, a tie's path, a protection's bundles …); removing a member takes the
//! members depending on it along. An entity moves and turns as a whole; deleting it leaves
//! its objects. Copied as a [`Fragment`] (with the parts its members need) it is pasted
//! into the same or another document or project, and written to and read from its own
//! file format.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::command::Change;
use crate::harness_doc as hd;
use crate::harness_project as hpj;
use crate::harness_routing as hr;
use crate::object::{Document, Object, ObjectId};
use crate::value::Value;

/// A complex entity, under its document.
pub const CLASS: &str = "harness_complex_entity";
/// Its members, ids one per line.
pub const MEMBERS_KEY: &str = "harness_complex_entity.members";
/// The extension of complex entity files.
pub const FILE_EXTENSION: &str = "sscx";
/// The format version of [`Fragment`].
pub const FORMAT_VERSION: u32 = 1;

/// The references that group objects rather than tie them (wire harnesses, boxes,
/// patterns, routes, units, entities): not mandatory, and cleared on paste where they
/// point at nothing.
fn grouping(key: &str) -> bool {
    [
        crate::harness_groups::MEMBER_KEY,
        crate::harness_boxes::IN_KEY,
        crate::harness_boxes::MAIN_OF_KEY,
        crate::harness_pattern::MEMBER_KEY,
        hr::ROUTED_KEY,
        MEMBERS_KEY,
        crate::harness_cable_units::CONTENT_KEY,
        crate::harness_ducts::CONNECTED_KEY,
    ]
    .contains(&key)
}

/// How a new entity is named (HWS-034).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Naming {
    /// After the source document.
    Document,
    /// After the first object added.
    FirstObject,
    /// Complex entity:1, :2 …
    #[default]
    Index,
}

/// The ids held as text in `o`'s properties, grouping references left out.
fn references(o: &Object) -> Vec<ObjectId> {
    let mut out = Vec::new();
    for (k, _, v) in o.props.iter() {
        if grouping(k) {
            continue;
        }
        let Some(t) = v.as_text() else { continue };
        for token in t.split(|c: char| !(c.is_ascii_hexdigit() || c == '-')) {
            if token.len() == 36
                && let Some(id) = ObjectId::parse(token)
            {
                out.push(id);
            }
        }
    }
    out
}

/// The object of `document` that `id` is or lies under (a control point's path).
fn top(doc: &Document, document: ObjectId, id: ObjectId) -> Option<ObjectId> {
    let mut cur = doc.get(id)?;
    loop {
        match cur.parent {
            Some(p) if p == document => return Some(cur.id),
            Some(p) => cur = doc.get(p)?,
            None => return None,
        }
    }
}

/// The mandatory dependencies of object `id` of `document`: the document's objects it or
/// anything below it references (HWS-034: a cable needs its connectors).
pub fn dependencies(doc: &Document, document: ObjectId, id: ObjectId) -> Vec<ObjectId> {
    let mut out = Vec::new();
    for x in doc.subtree(id) {
        let Some(o) = doc.get(x) else { continue };
        for r in references(o) {
            if let Some(t) = top(doc, document, r)
                && t != id
                && !out.contains(&t)
            {
                out.push(t);
            }
        }
    }
    out
}

/// `ids` with everything they depend on, in order found.
pub fn closure(doc: &Document, document: ObjectId, ids: &[ObjectId]) -> Vec<ObjectId> {
    let mut out: Vec<ObjectId> = Vec::new();
    let mut queue: Vec<ObjectId> = ids.to_vec();
    queue.reverse();
    while let Some(id) = queue.pop() {
        if out.contains(&id) {
            continue;
        }
        out.push(id);
        let mut deps = dependencies(doc, document, id);
        deps.reverse();
        queue.extend(deps);
    }
    out
}

/// What goes along when objects are added to an entity (HWS-034).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Related {
    /// Needed by the objects: they come whether wanted or not.
    pub mandatory: Vec<ObjectId>,
    /// Lying on or ending at them: they come when chosen.
    pub optional: Vec<ObjectId>,
}

/// What is related to `objects` and not in entity `id` yet (HWS-034: Add to lists it).
pub fn related(doc: &Document, document: ObjectId, id: ObjectId, objects: &[ObjectId]) -> Related {
    let there = doc.get(id).map(members).unwrap_or_default();
    let all = closure(doc, document, objects);
    let new = |x: &ObjectId| !objects.contains(x) && !there.contains(x);
    Related {
        mandatory: all.iter().copied().filter(new).collect(),
        optional: doc
            .children(document)
            .map(|o| o.id)
            .filter(|x| new(x) && !all.contains(x) && addable(doc, document, *x).is_ok())
            .filter(|x| {
                dependencies(doc, document, *x)
                    .iter()
                    .any(|d| all.contains(d))
            })
            .collect(),
    }
}

/// The entities of `document`.
pub fn entities(doc: &Document, document: ObjectId) -> Vec<&Object> {
    doc.children(document)
        .filter(|o| o.class == CLASS)
        .collect()
}

/// Entity `e`'s members.
pub fn members(e: &Object) -> Vec<ObjectId> {
    e.text(MEMBERS_KEY)
        .lines()
        .filter_map(ObjectId::parse)
        .collect()
}

fn set_members(id: ObjectId, ids: &[ObjectId]) -> Change {
    let t: Vec<String> = ids.iter().map(|i| i.0.to_string()).collect();
    Change::set(id, MEMBERS_KEY, Value::Text(t.join("\n")))
}

fn addable(doc: &Document, document: ObjectId, id: ObjectId) -> Result<(), String> {
    match doc.get(id) {
        Some(o)
            if o.parent == Some(document)
                && o.class != CLASS
                && o.class != crate::harness_groups::HARNESS_CLASS =>
        {
            Ok(())
        }
        _ => Err("Only objects of the document go into a complex entity".into()),
    }
}

fn free_name(doc: &Document, document: ObjectId, base: &str) -> String {
    let taken: Vec<&str> = entities(doc, document)
        .iter()
        .map(|e| e.text(hd::NAME_KEY))
        .collect();
    if !taken.contains(&base) {
        return base.to_string();
    }
    (2..)
        .map(|n| format!("{base} ({n})"))
        .find(|c| !taken.contains(&c.as_str()))
        .expect("a free name")
}

/// Create (HWS-034): an entity of `objects` with their mandatory dependencies, or an empty
/// one, named as `naming` says.
pub fn create(
    doc: &Document,
    document: ObjectId,
    objects: &[ObjectId],
    naming: Naming,
) -> Result<(ObjectId, Change), String> {
    for o in objects {
        addable(doc, document, *o)?;
    }
    let base = match (naming, objects.first().and_then(|o| doc.get(*o))) {
        (Naming::Document, _) => doc
            .get(document)
            .map_or(String::new(), |d| d.text(hpj::NAME_KEY).to_string()),
        (Naming::FirstObject, Some(o)) => o.text(hd::NAME_KEY).to_string(),
        _ => String::new(),
    };
    let name = if base.trim().is_empty() {
        let taken = entities(doc, document).len();
        (taken + 1..)
            .map(|n| format!("Complex entity:{n}"))
            .find(|c| {
                !entities(doc, document)
                    .iter()
                    .any(|e| e.text(hd::NAME_KEY) == c)
            })
            .expect("a free name")
    } else {
        free_name(doc, document, base.trim())
    };
    let mut e = Object::new(CLASS);
    e.parent = Some(document);
    e.props.insert_raw(hd::NAME_KEY, 0, Value::Text(name));
    let ids = closure(doc, document, objects);
    let t: Vec<String> = ids.iter().map(|i| i.0.to_string()).collect();
    e.props
        .insert_raw(MEMBERS_KEY, 0, Value::Text(t.join("\n")));
    Ok((e.id, Change::Insert(e)))
}

fn entity(doc: &Document, id: ObjectId) -> Result<&Object, String> {
    doc.get(id)
        .filter(|o| o.class == CLASS)
        .ok_or_else(|| "Choose a complex entity".to_string())
}

/// Add to (HWS-034): `objects` with their mandatory dependencies into entity `id`.
pub fn add(
    doc: &Document,
    document: ObjectId,
    id: ObjectId,
    objects: &[ObjectId],
) -> Result<Change, String> {
    let e = entity(doc, id)?;
    for o in objects {
        addable(doc, document, *o)?;
    }
    let mut all = members(e);
    for x in closure(doc, document, objects) {
        if !all.contains(&x) {
            all.push(x);
        }
    }
    Ok(set_members(id, &all))
}

/// Remove from (HWS-034): `objects` out of entity `id`, with the members that depend on
/// them; the objects stay in the document.
pub fn remove(
    doc: &Document,
    document: ObjectId,
    id: ObjectId,
    objects: &[ObjectId],
) -> Result<Change, String> {
    let e = entity(doc, id)?;
    let kept: Vec<ObjectId> = members(e)
        .into_iter()
        .filter(|m| {
            !closure(doc, document, &[*m])
                .iter()
                .any(|x| objects.contains(x))
        })
        .collect();
    Ok(set_members(id, &kept))
}

/// The changes taking deleted objects `gone` out of the entities of `document`.
pub(crate) fn forget(doc: &Document, document: ObjectId, gone: &[ObjectId]) -> Vec<Change> {
    entities(doc, document)
        .into_iter()
        .filter(|e| !gone.contains(&e.id))
        .filter(|e| members(e).iter().any(|m| gone.contains(m)))
        .map(|e| {
            let kept: Vec<ObjectId> = members(e)
                .into_iter()
                .filter(|m| !gone.contains(m))
                .collect();
            set_members(e.id, &kept)
        })
        .collect()
}

/// One object of a [`Fragment`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    pub id: ObjectId,
    pub class: String,
    pub parent: Option<ObjectId>,
    pub props: Vec<(String, u16, Value)>,
}

impl Entry {
    pub(crate) fn of(o: &Object) -> Entry {
        Entry {
            id: o.id,
            class: o.class.clone(),
            parent: o.parent,
            props: o
                .props
                .iter()
                .map(|(k, s, v)| (k.to_string(), s, v.clone()))
                .collect(),
        }
    }

    pub(crate) fn object(&self) -> Object {
        let mut o = Object::new(&self.class);
        o.id = self.id;
        o.parent = self.parent;
        for (k, s, v) in &self.props {
            o.props.insert_raw(k, *s, v.clone());
        }
        o
    }
}

/// A complex entity as copied or written to a file (HWS-034): its members with everything
/// below them, the kind of document it comes from, and the parts its members are of with
/// all they need, as a small parts store of their own.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Fragment {
    pub version: u32,
    pub name: String,
    pub source_kind: String,
    pub members: Vec<ObjectId>,
    pub objects: Vec<Entry>,
    pub parts: Vec<(String, String)>,
    pub library: Vec<Entry>,
}

/// The part numbers and variants objects `ids` (and what is below them) are of.
fn parts_of(doc: &Document, ids: &[ObjectId]) -> Vec<(String, String)> {
    let keys = [
        (hd::PART_KEY, hd::VARIANT_KEY),
        (
            crate::harness_paths::PART_KEY,
            crate::harness_paths::VARIANT_KEY,
        ),
        (
            crate::harness_protection::PART_KEY,
            crate::harness_protection::VARIANT_KEY,
        ),
        (
            crate::harness_accessories::PART_KEY,
            crate::harness_accessories::VARIANT_KEY,
        ),
    ];
    let mut out: Vec<(String, String)> = Vec::new();
    for o in ids.iter().filter_map(|i| doc.get(*i)) {
        for (n, v) in keys {
            let p = (o.text(n).to_string(), o.text(v).to_string());
            if !p.0.is_empty() && !out.contains(&p) {
                out.push(p);
            }
        }
    }
    out
}

/// Copy (HWS-034): entity `id` of `document` as a fragment.
pub fn export(doc: &Document, document: ObjectId, id: ObjectId) -> Result<Fragment, String> {
    let e = entity(doc, id)?;
    fragment(doc, document, e.text(hd::NAME_KEY), members(e))
}

/// Copy (HWS-034): `objects` of `document` as a fragment, entities among them by their
/// members, what they need added without asking. A single entity keeps its name.
pub fn copy(doc: &Document, document: ObjectId, objects: &[ObjectId]) -> Result<Fragment, String> {
    if let [id] = objects
        && let Ok(e) = export(doc, document, *id)
    {
        return Ok(e);
    }
    let mut ids = Vec::new();
    for id in objects {
        match entity(doc, *id) {
            Ok(e) => ids.extend(members(e)),
            // A chosen control point stands for its path.
            Err(_) => ids.extend(top(doc, document, *id)),
        }
    }
    for id in &ids {
        addable(doc, document, *id)?;
    }
    if ids.is_empty() {
        return Err("Choose what to copy first".into());
    }
    let name = doc
        .get(document)
        .map_or(String::new(), |d| d.text(hpj::NAME_KEY).to_string());
    fragment(doc, document, &name, closure(doc, document, &ids))
}

fn fragment(
    doc: &Document,
    document: ObjectId,
    name: &str,
    members: Vec<ObjectId>,
) -> Result<Fragment, String> {
    let all: Vec<ObjectId> = members.iter().flat_map(|m| doc.subtree(*m)).collect();
    let (stored, library) = pack_parts(doc, &all)?;
    Ok(Fragment {
        version: FORMAT_VERSION,
        name: name.to_string(),
        source_kind: doc
            .get(document)
            .map_or(String::new(), |d| d.text(hpj::KIND_KEY).to_string()),
        members,
        objects: all
            .iter()
            .filter_map(|i| doc.get(*i))
            .map(Entry::of)
            .collect(),
        parts: stored,
        library,
    })
}

/// Packed parts: the part numbers and variants, and the small parts store holding them.
pub(crate) type Packed = (Vec<(String, String)>, Vec<Entry>);

/// The stored parts objects `ids` are of, and those parts with all they need as a small
/// parts store of their own, through the one copying function the projects use (HWS-034,
/// HPRJ-049).
pub(crate) fn pack_parts(doc: &Document, ids: &[ObjectId]) -> Result<Packed, String> {
    let mut library = Document::new();
    library.insert(Object::new(crate::props::class::PROJECT));
    let stored: Vec<(String, String)> = parts_of(doc, ids)
        .into_iter()
        .filter(|(n, v)| crate::part_reference::stored(doc, n, v).is_some())
        .collect();
    let cs = crate::part_reference::store_parts(&library, doc, &stored)?;
    crate::command::apply_raw(&mut library, cs);
    Ok((stored, library.iter().map(Entry::of).collect()))
}

/// The changes storing `parts` from packed `library` in `doc` where it lacks them.
pub(crate) fn unpack_parts(
    doc: &Document,
    parts: &[(String, String)],
    library: &[Entry],
) -> Result<Vec<Change>, String> {
    if parts.is_empty() {
        return Ok(Vec::new());
    }
    let mut lib = Document::new();
    for e in library {
        lib.insert(e.object());
    }
    crate::part_reference::store_parts(doc, &lib, parts)
}

/// Whether a fragment from a document of kind `source` may go into one of kind `target`
/// (HWS-034): workspace entities into workspaces, workdesk entities into workdesks and
/// workspaces, cablespace entities into cablespaces.
pub fn may_paste(source: &str, target: &str) -> bool {
    use hpj::DocKind::*;
    match (hpj::DocKind::of(source), hpj::DocKind::of(target)) {
        (Some(Workdesk), Some(Workdesk | Workspace)) => true,
        (Some(s), Some(t)) => s == t,
        _ => false,
    }
}

/// `name` counted on until `taken` does not know it: X1 gives X2, Door gives Door (2).
fn counted_on(name: &str, taken: impl Fn(&str) -> bool) -> String {
    let stem = name.trim_end_matches(|c: char| c.is_ascii_digit());
    let from = name[stem.len()..].parse::<u64>();
    (1..)
        .map(|k| match &from {
            Ok(n) => format!("{stem}{}", n.saturating_add(k)),
            Err(_) => format!("{name} ({})", k + 1),
        })
        .find(|c| !taken(c))
        .expect("a free name")
}

/// New names for the objects of `f` whose names `document` has given to others of their
/// kind (HWS-034), by the objects' old ids. Terminals are told apart by their strip, so
/// they keep their designation, behind the strip's new name where they carry it.
fn renamed(doc: &Document, document: ObjectId, f: &Fragment) -> HashMap<ObjectId, String> {
    use crate::harness_terminal_strips as ts;
    let own = |e: &Entry| {
        !e.parent
            .is_some_and(|p| f.objects.iter().any(|x| x.id == p))
    };
    let text = |e: &Entry, key: &str| -> String {
        e.props
            .iter()
            .find(|(k, ..)| k == key)
            .and_then(|(_, _, v)| v.as_text())
            .unwrap_or_default()
            .to_string()
    };
    let strip_of = |e: &Entry| {
        let s = ObjectId::parse(&text(e, ts::STRIP_KEY))?;
        f.objects.iter().find(|x| x.id == s)
    };
    let named: Vec<(&Entry, String)> = f
        .objects
        .iter()
        .filter(|e| own(e))
        .map(|e| (e, text(e, hd::NAME_KEY)))
        .filter(|(_, n)| !n.is_empty())
        .collect();
    // Names given in the document, and those the copies keep.
    let mut taken: std::collections::HashSet<(String, String)> = doc
        .children(document)
        .map(|o| (o.class.clone(), o.text(hd::NAME_KEY).to_string()))
        .collect();
    let clash: Vec<&(&Entry, String)> = named
        .iter()
        .filter(|(e, n)| taken.contains(&(e.class.clone(), n.clone())))
        .collect();
    taken.extend(named.iter().map(|(e, n)| (e.class.clone(), n.clone())));
    let mut out: HashMap<ObjectId, String> = HashMap::new();
    for (e, n) in &clash {
        if strip_of(e).is_none() {
            let new = counted_on(n, |c| taken.contains(&(e.class.clone(), c.to_string())));
            taken.insert((e.class.clone(), new.clone()));
            out.insert(e.id, new);
        }
    }
    for (e, n) in &named {
        if let Some(s) = strip_of(e)
            && let Some(new) = out.get(&s.id)
            && let Some(rest) = n.strip_prefix(&format!("{}:", text(s, hd::NAME_KEY)))
        {
            let new = format!("{new}:{rest}");
            out.insert(e.id, new);
        }
    }
    out
}

/// The keys by which the hub finds an object's item in the schematic: a copy beside the
/// original must not be taken for it.
const SOURCE_KEYS: [&str; 3] = [
    crate::harness_boxes::SOURCE_KEY,
    crate::harness_hub::PLACEMENT_SOURCE_KEY,
    crate::harness_hub::PATH_SOURCE_KEY,
];

/// Paste (HWS-034): fragment `f` into `document` of `doc` as a new entity, on the original
/// coordinates: fresh ids, names given already counted on, references between the pasted objects kept, grouping references
/// to objects missing here dropped, parts the project lacks stored from the fragment.
pub fn paste(
    doc: &Document,
    document: ObjectId,
    f: &Fragment,
) -> Result<(ObjectId, Vec<Change>), String> {
    if f.version > FORMAT_VERSION {
        return Err("The complex entity was written by a newer version".into());
    }
    let target = doc
        .get(document)
        .map_or(String::new(), |d| d.text(hpj::KIND_KEY).to_string());
    if !may_paste(&f.source_kind, &target) {
        return Err(format!(
            "A complex entity of a {} does not go into a {}",
            f.source_kind, target
        ));
    }
    let mut out = unpack_parts(doc, &f.parts, &f.library)?;
    let map: HashMap<String, ObjectId> = f
        .objects
        .iter()
        .map(|e| (e.id.0.to_string(), ObjectId::new()))
        .collect();
    let new_of = |old: ObjectId| map.get(&old.0.to_string()).copied();
    let exists = |id: ObjectId| {
        new_of(id).is_some() || doc.get(id).is_some_and(|o| o.parent == Some(document))
    };
    let names = renamed(doc, document, f);
    for e in &f.objects {
        let mut o = e.object();
        if let Some(n) = names.get(&e.id) {
            o.props.insert_raw(hd::NAME_KEY, 0, Value::Text(n.clone()));
        }
        for k in SOURCE_KEYS {
            let source = o.text(k).to_string();
            if !source.is_empty() && doc.children(document).any(|x| x.text(k) == source) {
                o.props.remove(k, 0);
            }
        }
        o.id = new_of(e.id).expect("every entry is mapped");
        o.parent = Some(e.parent.and_then(new_of).unwrap_or(document));
        // Grouping references to what is neither pasted nor here are dropped.
        let stale: Vec<(String, u16, Value)> = o
            .props
            .iter()
            .filter(|(k, ..)| grouping(k))
            .filter_map(|(k, s, v)| {
                let t = v.as_text()?;
                let kept: Vec<&str> = t
                    .lines()
                    .filter(|l| {
                        let id = l.split_whitespace().next().and_then(ObjectId::parse);
                        id.is_none_or(exists)
                    })
                    .collect();
                (kept.len() != t.lines().count())
                    .then(|| (k.to_string(), s, Value::Text(kept.join("\n"))))
            })
            .collect();
        for (k, s, v) in stale {
            o.props.insert_raw(&k, s, v);
        }
        crate::object::remap_ids(&mut o, &map);
        out.push(Change::Insert(o));
    }
    let mut e = Object::new(CLASS);
    e.parent = Some(document);
    e.props.insert_raw(
        hd::NAME_KEY,
        0,
        Value::Text(free_name(doc, document, &f.name)),
    );
    let ids: Vec<String> = f
        .members
        .iter()
        .filter_map(|m| new_of(*m))
        .map(|m| m.0.to_string())
        .collect();
    e.props
        .insert_raw(MEMBERS_KEY, 0, Value::Text(ids.join("\n")));
    let id = e.id;
    out.push(Change::Insert(e));
    Ok((id, out))
}

/// Export (HWS-034): fragment `f` as file text.
pub fn to_file(f: &Fragment) -> String {
    serde_json::to_string_pretty(f).expect("fragments serialize")
}

/// Import (HWS-034): a fragment from file text.
pub fn from_file(text: &str) -> Result<Fragment, String> {
    serde_json::from_str(text).map_err(|e| format!("This is no complex entity file: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::apply_raw;
    use crate::harness_library::{self as hl, ItemType};
    use crate::harness_paths::{self as hpa, Draft, End, EndSide, PathKind};
    use seized_geom::harness_path::Interpolation;

    /// A project with connector part C in its store and one workspace.
    fn project(with_part: bool) -> (Document, ObjectId) {
        let mut doc = Document::new();
        let root = Object::new(crate::props::class::PROJECT);
        let rid = root.id;
        doc.insert(root);
        if with_part {
            let mut store = Object::new(crate::parts::DATABASE_CLASS);
            store.parent = Some(rid);
            let sid = store.id;
            doc.insert(store);
            let mut p = Object::new(crate::parts::CLASS);
            p.parent = Some(sid);
            p.props
                .insert_raw(crate::parts::NUMBER_KEY, 0, Value::Text("C".into()));
            p.props.insert_raw(
                hl::TYPE_KEY,
                0,
                Value::Text(ItemType::Connector.key().into()),
            );
            doc.insert(p);
        }
        let mut d = Object::new(hpj::DOCUMENT_CLASS);
        d.parent = Some(rid);
        d.props
            .insert_raw(hpj::KIND_KEY, 0, Value::Text("workspace".into()));
        let document = d.id;
        doc.insert(d);
        (doc, document)
    }

    /// A cable from connector X1 to connector X2 with a control point, and a stray connector.
    fn cable_with_connectors(doc: &mut Document, document: ObjectId) -> (ObjectId, [ObjectId; 3]) {
        let mut xs = [ObjectId::new(); 3];
        for (k, x) in xs.iter_mut().enumerate() {
            let (id, c) = hd::new_placement(
                document,
                "C",
                "",
                ItemType::Connector,
                &format!("X{}", k + 1),
                [k as f64 * 100.0, 0.0, 0.0],
            );
            apply_raw(doc, vec![c]);
            *x = id;
        }
        let mut d = Draft::new(PathKind::Cable, Interpolation::Spline);
        d.start = Some(End::Free([0.0; 3]));
        d.points = vec![[50.0, 20.0, 0.0]];
        let (cable, cs) =
            hpa::finish(doc, document, &d, End::Free([100.0, 0.0, 0.0]), None).unwrap();
        apply_raw(doc, cs);
        // Its ends on a pin of each (the pins are the parts', outside the document).
        let pin = ObjectId::new();
        for (side, x) in [(EndSide::A, xs[0]), (EndSide::B, xs[1])] {
            apply_raw(
                doc,
                hpa::end_changes(cable, side, End::Pin { placement: x, pin }),
            );
        }
        (cable, xs)
    }

    #[test]
    fn a_cable_entity_brings_its_connectors_and_removing_one_takes_the_cable_along() {
        let (mut doc, document) = project(true);
        let (cable, xs) = cable_with_connectors(&mut doc, document);
        let (e, c) = create(&doc, document, &[cable], Naming::FirstObject).unwrap();
        apply_raw(&mut doc, vec![c]);
        let o = doc.get(e).unwrap();
        assert_eq!(
            o.text(hd::NAME_KEY),
            doc.get(cable).unwrap().text(hd::NAME_KEY)
        );
        assert_eq!(members(o), vec![cable, xs[0], xs[1]]);
        let (empty, c) = create(&doc, document, &[], Naming::Index).unwrap();
        apply_raw(&mut doc, vec![c]);
        assert_eq!(
            doc.get(empty).unwrap().text(hd::NAME_KEY),
            "Complex entity:2"
        );
        let c = add(&doc, document, empty, &[xs[2]]).unwrap();
        apply_raw(&mut doc, vec![c]);
        // Removing X1: the cable depending on it leaves too; X2 stays.
        let c = remove(&doc, document, e, &[xs[0]]).unwrap();
        apply_raw(&mut doc, vec![c]);
        assert_eq!(members(doc.get(e).unwrap()), vec![xs[1]]);
        // Deleting the entity leaves the objects; deleting an object leaves the entity.
        let cs = crate::harness_delete::delete(&doc, document, &[e]);
        apply_raw(&mut doc, cs);
        assert!(doc.get(cable).is_some() && doc.get(xs[1]).is_some());
        let cs = crate::harness_delete::delete(&doc, document, &[xs[2]]);
        apply_raw(&mut doc, cs);
        assert!(members(doc.get(empty).unwrap()).is_empty());
    }

    #[test]
    fn a_cable_entity_pasted_into_another_project_brings_its_connectors_and_their_part() {
        let (mut doc, document) = project(true);
        let (cable, _) = cable_with_connectors(&mut doc, document);
        let (e, c) = create(&doc, document, &[cable], Naming::Index).unwrap();
        apply_raw(&mut doc, vec![c]);
        // Through a file, as between running instances.
        let f = from_file(&to_file(&export(&doc, document, e).unwrap())).unwrap();
        assert_eq!(f.parts, vec![("C".to_string(), String::new())]);
        let (mut other, target) = project(false);
        let (pasted, cs) = paste(&other, target, &f).unwrap();
        apply_raw(&mut other, cs);
        let ms = members(other.get(pasted).unwrap());
        assert_eq!(ms.len(), 3);
        // The connectors arrived, with fresh ids, and the cable's ends point at them.
        let new_cable = other.get(ms[0]).unwrap();
        for (side, x) in [(EndSide::A, ms[1]), (EndSide::B, ms[2])] {
            assert!(
                matches!(hpa::end(new_cable, side), End::Pin { placement, .. } if placement == x)
            );
            assert_eq!(other.get(x).unwrap().parent, Some(target));
        }
        assert!(ms.iter().all(|m| doc.get(*m).is_none()));
        // Its control point came along under it; the part is in the project's store now.
        assert_eq!(hpa::control_points(&other, ms[0]).len(), 1);
        assert!(crate::part_reference::stored(&other, "C", "").is_some());
        // A workspace entity does not go into a workdesk.
        assert!(!may_paste("workspace", "workdesk") && may_paste("workdesk", "workspace"));
        // Pasted twice, the second gets its own name.
        let (again, cs) = paste(&other, target, &f).unwrap();
        apply_raw(&mut other, cs);
        assert_ne!(
            other.get(again).unwrap().text(hd::NAME_KEY),
            other.get(pasted).unwrap().text(hd::NAME_KEY)
        );
    }

    #[test]
    fn copies_beside_the_originals_get_names_of_their_own() {
        use crate::harness_terminal_strips as ts;
        let (mut doc, document) = project(true);
        let (cable, xs) = cable_with_connectors(&mut doc, document);
        let (strip, c) = ts::create(&doc, document, Some("X9")).unwrap();
        apply_raw(&mut doc, vec![c]);
        let (t, c) = hd::new_placement(document, "C", "", ItemType::Terminal, "X9:1", [0.0; 3]);
        apply_raw(&mut doc, vec![c]);
        let mut cs = ts::add(&doc, document, strip, &[t]).unwrap();
        let source = crate::harness_hub::PLACEMENT_SOURCE_KEY;
        cs.push(Change::set(t, source, Value::Text("-X9:1".into())));
        apply_raw(&mut doc, cs);
        // Copied from the objects themselves: the cable brings its connectors unasked.
        let f = copy(&doc, document, &[cable, strip, t]).unwrap();
        assert_eq!(f.members.len(), 5);
        let before: Vec<String> = f
            .members
            .iter()
            .map(|m| doc.get(*m).unwrap().text(hd::NAME_KEY).to_string())
            .collect();
        let (e, cs) = paste(&doc, document, &f).unwrap();
        apply_raw(&mut doc, cs);
        let copies: Vec<&Object> = members(doc.get(e).unwrap())
            .iter()
            .map(|m| doc.get(*m).unwrap())
            .collect();
        assert!(
            copies
                .iter()
                .all(|o| !before.contains(&o.text(hd::NAME_KEY).to_string()))
        );
        let pasted = |t: ItemType| copies.iter().find(|o| hd::item_type(o) == Some(t)).unwrap();
        assert_eq!(pasted(ItemType::Terminal).text(hd::NAME_KEY), "X10:1");
        // The hub knows the original only as the schematic's item.
        assert_eq!(pasted(ItemType::Terminal).text(source), "");
        // One more connector there: what ends at it can come along when chosen.
        let r = related(&doc, document, e, &[xs[0]]);
        assert_eq!((r.mandatory, r.optional), (vec![], vec![cable]));
        assert_eq!(counted_on("Door", |n| n == "Door (2)"), "Door (3)");
    }
}
