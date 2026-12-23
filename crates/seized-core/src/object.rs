//! Engineering objects, property bags and the in-memory document (T1.3, ADR-0002/0004).

use serde::{Deserialize, Serialize};
use std::borrow::Borrow;
use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt;
use std::sync::atomic::{AtomicU64, Ordering as AtomicOrdering};
use uuid::Uuid;

use crate::props::PropertyRegistry;
use crate::value::{Value, ValueType};

/// Immutable identity of a persistent object: a time-ordered UUID v7 (ADR-0004).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ObjectId(pub Uuid);

impl ObjectId {
    pub fn new() -> Self {
        ObjectId(Uuid::now_v7())
    }

    /// The id written as text (its `Display` form), surrounding blanks ignored; `None` for
    /// anything else. Objects refer to each other by such text in their properties.
    pub fn parse(text: &str) -> Option<ObjectId> {
        Uuid::parse_str(text.trim()).ok().map(ObjectId)
    }
}

/// The length of an id as text.
const ID_LEN: usize = 36;

/// Points every reference in the texts of `o` at the copies (`copies`, by the original's
/// id): an id alone, in a list or in JSON. Ids are unique, so nothing else can match.
pub fn follow_copies(o: &mut Object, copies: &std::collections::HashMap<ObjectId, ObjectId>) {
    let followed = |t: &str| {
        let mut out = String::new();
        let (mut done, mut at) = (0, 0);
        while let Some(id) = t.get(at..).filter(|rest| rest.len() >= ID_LEN) {
            // A cut inside a character, or no id here: one byte on.
            let new = id
                .get(..ID_LEN)
                .filter(|x| x.as_bytes()[8] == b'-')
                .and_then(ObjectId::parse)
                .and_then(|id| copies.get(&id));
            match new {
                Some(new) => {
                    out.push_str(&t[done..at]);
                    out.push_str(&new.to_string());
                    at += ID_LEN;
                    done = at;
                }
                None => {
                    at = (at + 1..=t.len())
                        .find(|k| t.is_char_boundary(*k))
                        .unwrap_or(t.len())
                }
            }
        }
        (done > 0).then(|| out + &t[done..])
    };
    let changed: Vec<(String, u16, String)> = o
        .props
        .iter()
        .filter_map(|(k, slot, v)| match v {
            Value::Text(t) => followed(t).map(|t| (k.to_string(), slot, t)),
            _ => None,
        })
        .collect();
    for (k, slot, t) in changed {
        o.props.insert_raw(&k, slot, Value::Text(t));
    }
}

impl Default for ObjectId {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Display for ObjectId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// Why a property write was refused.
#[derive(Debug, Clone, PartialEq)]
pub enum PropError {
    UnknownProperty {
        class: String,
        key: String,
    },
    TypeMismatch {
        key: String,
        expected: ValueType,
        got: ValueType,
    },
    BadSlot {
        key: String,
        slot: u16,
    },
    ReadOnly {
        key: String,
    },
}

impl fmt::Display for PropError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PropError::UnknownProperty { class, key } => {
                write!(f, "'{class}' has no property '{key}'")
            }
            PropError::TypeMismatch { key, expected, got } => {
                write!(f, "'{key}' expects {expected:?}, got {got:?}")
            }
            PropError::BadSlot { key, slot } => write!(f, "'{key}' has no slot {slot}"),
            PropError::ReadOnly { key } => write!(f, "'{key}' is read-only"),
        }
    }
}

impl std::error::Error for PropError {}

/// Property values of one object, keyed by (property key, slot).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PropertyBag(BTreeMap<(String, u16), Value>);

/// A key and slot, owned or not: a map with owned keys answers to a borrowed one only
/// through a trait object. Values are read everywhere, and copying the key took most of it.
trait KeySlot {
    fn parts(&self) -> (&str, u16);
}

impl KeySlot for (String, u16) {
    fn parts(&self) -> (&str, u16) {
        (&self.0, self.1)
    }
}

impl KeySlot for (&str, u16) {
    fn parts(&self) -> (&str, u16) {
        *self
    }
}

impl<'a> Borrow<dyn KeySlot + 'a> for (String, u16) {
    fn borrow(&self) -> &(dyn KeySlot + 'a) {
        self
    }
}

impl PartialEq for dyn KeySlot + '_ {
    fn eq(&self, other: &Self) -> bool {
        self.parts() == other.parts()
    }
}

impl Eq for dyn KeySlot + '_ {}

impl PartialOrd for dyn KeySlot + '_ {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for dyn KeySlot + '_ {
    fn cmp(&self, other: &Self) -> Ordering {
        self.parts().cmp(&other.parts())
    }
}

impl PropertyBag {
    pub fn get(&self, key: &str, slot: u16) -> Option<&Value> {
        self.0.get(&(key, slot) as &dyn KeySlot)
    }

    /// Unvalidated write, returning the previous value. Use [`Object::set`] for user writes.
    pub fn insert_raw(&mut self, key: &str, slot: u16, value: Value) -> Option<Value> {
        self.0.insert((key.to_string(), slot), value)
    }

    pub fn remove(&mut self, key: &str, slot: u16) -> Option<Value> {
        self.0.remove(&(key, slot) as &dyn KeySlot)
    }

    pub fn iter(&self) -> impl Iterator<Item = (&str, u16, &Value)> {
        self.0.iter().map(|((k, s), v)| (k.as_str(), *s, v))
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

/// Who performs a write: users/scripts/imports may not touch read-only properties; the
/// system (computations, lifecycle stamps) may.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Writer {
    User,
    System,
}

/// Points the ids held as text in `o`'s properties at their entries in `map` (keyed by the
/// old id's text); ids not in `map` stay. Used where objects are copied with the references
/// between them (document copies, complex entities).
pub fn remap_ids(o: &mut Object, map: &std::collections::HashMap<String, ObjectId>) {
    // Ids are UUIDs: the hex-and-dash runs of 36 characters, looked up one by one, so the
    // work grows with the text, not with the number of objects copied.
    let remapped: Vec<(String, u16, String)> = o
        .props
        .iter()
        .filter_map(|(k, slot, v)| {
            let t = v.as_text()?;
            let mut changed = false;
            let mut out = String::with_capacity(t.len());
            let mut rest = t;
            while !rest.is_empty() {
                let run = rest
                    .find(|ch: char| !(ch.is_ascii_hexdigit() || ch == '-'))
                    .unwrap_or(rest.len());
                // A run of other characters is passed one character at a time.
                let len = if run == 0 {
                    rest.chars().next().map_or(1, char::len_utf8)
                } else {
                    run
                };
                let (token, tail) = rest.split_at(len);
                match map.get(token) {
                    Some(new) if run == 36 => {
                        out.push_str(&new.to_string());
                        changed = true;
                    }
                    _ => out.push_str(token),
                }
                rest = tail;
            }
            changed.then(|| (k.to_string(), slot, out))
        })
        .collect();
    for (k, slot, t) in remapped {
        o.props.insert_raw(&k, slot, Value::Text(t));
    }
}

/// One persistent engineering object.
#[derive(Debug, Clone, PartialEq)]
pub struct Object {
    pub id: ObjectId,
    pub class: String,
    pub parent: Option<ObjectId>,
    pub props: PropertyBag,
}

impl Object {
    pub fn new(class: &str) -> Self {
        Self {
            id: ObjectId::new(),
            class: class.to_string(),
            parent: None,
            props: PropertyBag::default(),
        }
    }

    pub fn get(&self, key: &str) -> Option<&Value> {
        self.props.get(key, 0)
    }

    pub fn text(&self, key: &str) -> &str {
        self.get(key).and_then(Value::as_text).unwrap_or("")
    }

    /// Validates against the registry and writes. `None` removes the value.
    /// Returns the previous value.
    pub fn set(
        &mut self,
        reg: &PropertyRegistry,
        writer: Writer,
        key: &str,
        slot: u16,
        value: Option<Value>,
    ) -> Result<Option<Value>, PropError> {
        // Removing a value needs no definition: values of a user-defined property marked
        // "do not use anymore" stay removable once its definition is gone (EDT-058).
        if value.is_none() && writer == Writer::System && reg.get(&self.class, key).is_none() {
            return Ok(self.props.remove(key, slot));
        }
        let def = reg
            .get(&self.class, key)
            .ok_or_else(|| PropError::UnknownProperty {
                class: self.class.clone(),
                key: key.to_string(),
            })?;
        if def.read_only && writer == Writer::User {
            return Err(PropError::ReadOnly {
                key: key.to_string(),
            });
        }
        if !def.slots.accepts(slot) {
            return Err(PropError::BadSlot {
                key: key.to_string(),
                slot,
            });
        }
        match value {
            Some(v) => {
                if !v.fits(def.value_type) {
                    return Err(PropError::TypeMismatch {
                        key: key.to_string(),
                        expected: def.value_type,
                        got: v.value_type(),
                    });
                }
                Ok(self.props.insert_raw(key, slot, v))
            }
            None => Ok(self.props.remove(key, slot)),
        }
    }
}

/// The in-memory model of one open project: all of its objects (ADR-0001).
#[derive(Debug, Clone, Default)]
pub struct Document {
    objects: BTreeMap<ObjectId, Object>,
    index: Index,
    revision: u64,
}

/// The objects by class and by parent. Everything done page by page asks for a page's
/// children: scanning all objects each time made work on 500 pages quadratic (SYS-003).
#[derive(Debug, Clone, Default)]
struct Index {
    by_class: HashMap<String, BTreeSet<ObjectId>>,
    by_parent: HashMap<ObjectId, BTreeSet<ObjectId>>,
    /// The object [`Document::get_mut`] gave out last, with the class and parent it is filed
    /// under: its holder may have changed them. The next edit files it again; until then
    /// reads look at it itself.
    loose: Option<(ObjectId, String, Option<ObjectId>)>,
}

impl Index {
    fn add(&mut self, o: &Object) {
        match self.by_class.get_mut(&o.class) {
            Some(ids) => ids.insert(o.id),
            None => self
                .by_class
                .entry(o.class.clone())
                .or_default()
                .insert(o.id),
        };
        if let Some(p) = o.parent {
            self.by_parent.entry(p).or_default().insert(o.id);
        }
    }

    fn remove(&mut self, id: ObjectId, class: &str, parent: Option<ObjectId>) {
        if let Some(ids) = self.by_class.get_mut(class) {
            ids.remove(&id);
            if ids.is_empty() {
                self.by_class.remove(class);
            }
        }
        if let Some(p) = parent
            && let Some(ids) = self.by_parent.get_mut(&p)
        {
            ids.remove(&id);
            if ids.is_empty() {
                self.by_parent.remove(&p);
            }
        }
    }
}

/// Documents are equal when their objects are; the revision is bookkeeping.
impl PartialEq for Document {
    fn eq(&self, other: &Self) -> bool {
        self.objects == other.objects
    }
}

impl Document {
    pub fn new() -> Self {
        Self::default()
    }

    /// Changes whenever the document may have changed: every mutable access counts, whether
    /// or not it modifies anything. Views derived from the document (page order, navigator
    /// rows) are rebuilt when it differs from the revision they were built from.
    ///
    /// Revisions come from one process-wide counter, so two documents that differ never
    /// share one: a cache keyed by revision cannot mistake a newly opened project for the
    /// previous one. Only empty, never-modified documents share revision 0.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    fn touch(&mut self) {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        self.revision = NEXT.fetch_add(1, AtomicOrdering::Relaxed);
        if let Some((id, class, parent)) = self.index.loose.take()
            && let Some(o) = self.objects.get(&id)
            && (o.class != class || o.parent != parent)
        {
            self.index.remove(id, &class, parent);
            self.index.add(o);
        }
    }

    /// The objects `matches` holds for, in id order; `filed` are the ids indexed for it.
    fn select<'a>(
        &'a self,
        filed: Option<&'a BTreeSet<ObjectId>>,
        matches: impl Fn(&Object) -> bool + Copy + 'a,
    ) -> impl Iterator<Item = &'a Object> + 'a {
        // Looking up each id costs more than passing over a few objects.
        const SCAN_COST: usize = 8;
        let scan = filed.is_some_and(|f| f.len() * SCAN_COST > self.objects.len());
        let filed = filed.filter(|_| !scan);
        let loose = self
            .index
            .loose
            .as_ref()
            .map(|l| l.0)
            .filter(|id| !scan && filed.is_none_or(|f| !f.contains(id)));
        let at = loose.unwrap_or(ObjectId(Uuid::nil()));
        let before = filed.into_iter().flat_map(move |f| f.range(..at));
        let after = filed.into_iter().flat_map(move |f| f.range(at..));
        let indexed = before.copied().chain(loose).chain(after.copied());
        scan.then(|| self.objects.values())
            .into_iter()
            .flatten()
            .chain(indexed.filter_map(|id| self.objects.get(&id)))
            .filter(move |o| matches(o))
    }

    pub fn insert(&mut self, obj: Object) -> Option<Object> {
        // The keys its functions hold are then known (ADR-0254). One that cannot be read
        // stays unknown, as a delivered key of a later version does.
        if obj.class == crate::own_definitions::CLASS {
            let _ = crate::own_definitions::register(obj.text(crate::own_definitions::DATA_KEY));
        }
        let id = obj.id;
        let old = self.remove(id);
        self.index.add(&obj);
        self.objects.insert(id, obj);
        old
    }

    pub fn remove(&mut self, id: ObjectId) -> Option<Object> {
        self.touch();
        let old = self.objects.remove(&id)?;
        self.index.remove(id, &old.class, old.parent);
        Some(old)
    }

    pub fn get(&self, id: ObjectId) -> Option<&Object> {
        self.objects.get(&id)
    }

    pub fn get_mut(&mut self, id: ObjectId) -> Option<&mut Object> {
        self.touch();
        let o = self.objects.get_mut(&id)?;
        self.index.loose = Some((id, o.class.clone(), o.parent));
        Some(o)
    }

    pub fn contains(&self, id: ObjectId) -> bool {
        self.objects.contains_key(&id)
    }

    /// All objects of a class, in id (creation) order.
    pub fn of_class<'a>(&'a self, class: &'a str) -> impl Iterator<Item = &'a Object> + 'a {
        self.select(self.index.by_class.get(class), move |o| o.class == class)
    }

    pub fn children(&self, parent: ObjectId) -> impl Iterator<Item = &Object> {
        self.select(self.index.by_parent.get(&parent), move |o| {
            o.parent == Some(parent)
        })
    }

    /// Object `root` and every object beneath it, parents before children.
    pub fn subtree(&self, root: ObjectId) -> Vec<ObjectId> {
        let mut order = vec![root];
        let mut k = 0;
        while k < order.len() {
            order.extend(self.children(order[k]).map(|c| c.id));
            k += 1;
        }
        order
    }

    /// Copies of object `root` and everything beneath it, each with a new id, the copies'
    /// parent links pointing at the copies and the root's copy under `parent`; the root's
    /// copy first, parents before children. What refers to an object of the subtree (a group
    /// member to its group, ADR-0011) refers to its copy in the copies.
    pub fn copy_subtree(&self, root: ObjectId, parent: Option<ObjectId>) -> Vec<Object> {
        let order = self.subtree(root);
        let map: std::collections::HashMap<ObjectId, ObjectId> =
            order.iter().map(|o| (*o, ObjectId::new())).collect();
        order
            .iter()
            .filter_map(|o| self.get(*o))
            .map(|src| {
                let mut c = src.clone();
                c.id = map[&src.id];
                c.parent = if src.id == root {
                    parent
                } else {
                    c.parent.map(|p| *map.get(&p).unwrap_or(&p))
                };
                crate::graphics::follow_copies(&mut c, &map);
                follow_copies(&mut c, &map);
                c
            })
            .collect()
    }

    pub fn iter(&self) -> impl Iterator<Item = &Object> {
        self.objects.values()
    }

    pub fn len(&self) -> usize {
        self.objects.len()
    }

    pub fn is_empty(&self) -> bool {
        self.objects.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::props::class;
    use crate::value::{Lang, MlText};

    #[test]
    fn classes_and_children_follow_every_edit_in_id_order() {
        let mut doc = Document::new();
        let ids: Vec<ObjectId> = (0..60)
            .map(|k| {
                let mut o = Object::new(if k % 20 == 0 { "page" } else { "function" });
                o.parent = None;
                let id = o.id;
                doc.insert(o);
                id
            })
            .collect();
        let check = |doc: &Document| {
            for class in ["page", "function", "none"] {
                let scan: Vec<_> = doc.iter().filter(|o| o.class == class).collect();
                assert_eq!(doc.of_class(class).collect::<Vec<_>>(), scan, "{class}");
            }
            for p in &ids {
                let scan: Vec<_> = doc.iter().filter(|o| o.parent == Some(*p)).collect();
                assert_eq!(doc.children(*p).collect::<Vec<_>>(), scan);
            }
        };
        check(&doc);
        // Through `get_mut`, seen at once and after the next edit; few and many of a kind.
        for k in (0..60).rev() {
            doc.get_mut(ids[k]).unwrap().parent = Some(ids[k % 7]);
            check(&doc);
        }
        for k in [3, 20, 41] {
            doc.get_mut(ids[k]).unwrap().class = "page".into();
            check(&doc);
            doc.get_mut(ids[k]).unwrap().parent = None;
            check(&doc);
            doc.get_mut(ids[k]);
            check(&doc);
        }
        // Replaced, removed while given out last, and put back.
        let mut o = doc.get(ids[5]).unwrap().clone();
        o.class = "page".into();
        assert_eq!(doc.insert(o).unwrap().class, "function");
        check(&doc);
        doc.get_mut(ids[5]).unwrap().parent = Some(ids[0]);
        let o = doc.remove(ids[5]).unwrap();
        assert_eq!(o.parent, Some(ids[0]));
        check(&doc);
        assert!(doc.remove(ids[5]).is_none());
        doc.insert(o);
        check(&doc);
    }

    #[test]
    fn ids_are_unique_and_time_ordered() {
        let a = ObjectId::new();
        let b = ObjectId::new();
        assert_ne!(a, b);
        assert!(a < b);
        assert_eq!(a.0.get_version_num(), 7);
    }

    #[test]
    fn validated_writes() {
        let reg = PropertyRegistry::builtin();
        let mut p = Object::new(class::PAGE);
        p.set(
            &reg,
            Writer::User,
            "page_name",
            0,
            Some(Value::Text("3".into())),
        )
        .unwrap();
        assert_eq!(p.text("page_name"), "3");

        let err = p
            .set(&reg, Writer::User, "page_name", 0, Some(Value::Int(3)))
            .unwrap_err();
        assert!(matches!(err, PropError::TypeMismatch { .. }));

        let err = p
            .set(
                &reg,
                Writer::User,
                "page_name_full",
                0,
                Some(Value::Text("x".into())),
            )
            .unwrap_err();
        assert_eq!(
            err,
            PropError::ReadOnly {
                key: "page_name_full".into()
            }
        );
        p.set(
            &reg,
            Writer::System,
            "page_name_full",
            0,
            Some(Value::Text("=A/3".into())),
        )
        .unwrap();

        let err = p
            .set(
                &reg,
                Writer::User,
                "does_not_exist",
                0,
                Some(Value::Bool(true)),
            )
            .unwrap_err();
        assert!(matches!(err, PropError::UnknownProperty { .. }));
    }

    #[test]
    fn indexed_slots() {
        let reg = PropertyRegistry::builtin();
        let mut p = Object::new(class::PAGE);
        let ml = Value::MlText(MlText::single(Lang::new("en"), "note"));
        p.set(
            &reg,
            Writer::User,
            "supplementary_field",
            5,
            Some(ml.clone()),
        )
        .unwrap();
        assert_eq!(p.props.get("supplementary_field", 5), Some(&ml));
        for bad in [0, 1001] {
            assert!(matches!(
                p.set(
                    &reg,
                    Writer::User,
                    "supplementary_field",
                    bad,
                    Some(ml.clone())
                ),
                Err(PropError::BadSlot { .. })
            ));
        }
        let old = p
            .set(&reg, Writer::User, "supplementary_field", 5, None)
            .unwrap();
        assert_eq!(old, Some(ml));
    }

    #[test]
    fn document_queries() {
        let mut d = Document::new();
        let proj = Object::new(class::PROJECT);
        let pid = proj.id;
        d.insert(proj);
        for _ in 0..3 {
            let mut page = Object::new(class::PAGE);
            page.parent = Some(pid);
            d.insert(page);
        }
        assert_eq!(d.of_class(class::PAGE).count(), 3);
        assert_eq!(d.children(pid).count(), 3);
        assert_eq!(d.len(), 4);
    }
}
