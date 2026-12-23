//! Property comparison (T6.14, ADR-0090; spec PDAT-042, PDAT-043, PDAT-045, PDAT-046): the
//! current project against a reference, object by object, property by property, as a
//! comparison scheme chooses; the differences as rows, stored in the project as
//! `comparison_result` objects so the results dialog shows them again and can reset a
//! changed property to its old value.

use std::collections::{BTreeMap, BTreeSet};

use crate::command::Change;
use crate::format::Choice;
use crate::identifier::Block;
use crate::object::{Document, Object, ObjectId};
use crate::props::class;
use crate::value::Value;

/// A stored comparison result (PDAT-042: results persisted in the current project).
pub const RESULT_CLASS: &str = "comparison_result";
pub const OBJECT_KEY: &str = "comparison.object";
pub const OBJECT_CLASS_KEY: &str = "comparison.class";
pub const PAGE_KEY: &str = "comparison.page";
pub const KIND_KEY: &str = "comparison.kind";
pub const PROPERTY_KEY: &str = "comparison.property";
pub const SLOT_KEY: &str = "comparison.slot";
pub const OLD_KEY: &str = "comparison.old";
pub const NEW_KEY: &str = "comparison.new";
/// Project setting (PDAT-053): how many results the results dialog shows; all are stored.
pub const MAX_SHOWN_SETTING: &str = "project.comparison.max_shown";

crate::format::choice_enum!(
    /// What a difference is (PDAT-046).
    Kind {
        Changed = 0 => "Changed",
        New = 1 => "New",
        Deleted = 2 => "Deleted",
    }
);

/// One difference (PDAT-046): the object (the project's, or the reference's for a deleted
/// one), its class and page, the kind, and for a change the property, slot and values.
#[derive(Debug, Clone, PartialEq)]
pub struct Diff {
    pub object: ObjectId,
    pub class: String,
    pub page: Option<ObjectId>,
    pub kind: Kind,
    pub key: String,
    pub slot: u16,
    pub old: Option<Value>,
    pub new: Option<Value>,
}

/// What a scheme compares of one class (PDAT-043).
#[derive(Debug, Clone, PartialEq, Default, serde::Serialize, serde::Deserialize)]
pub struct Rule {
    /// The compared properties; empty: all.
    #[serde(default)]
    pub keys: Vec<String>,
    /// New and deleted objects count as differences.
    #[serde(default = "yes")]
    pub new_deleted: bool,
}

fn yes() -> bool {
    true
}

/// A comparison scheme (PDAT-043): a rule per compared class. Without rules every property
/// of every object is compared.
#[derive(Debug, Clone, PartialEq, Default, serde::Serialize, serde::Deserialize)]
pub struct Scheme {
    #[serde(default)]
    pub rules: BTreeMap<String, Rule>,
}

/// The scheme value key that holds a comparison scheme's rules (TOML).
pub const SCHEME_KEY: &str = "rules";

impl Scheme {
    /// As scheme values (UI-041: comparison schemes are named schemes).
    pub fn to_values(&self) -> BTreeMap<String, Value> {
        BTreeMap::from([(
            SCHEME_KEY.to_string(),
            Value::Text(toml::to_string(self).unwrap_or_default()),
        )])
    }

    pub fn from_values(v: &BTreeMap<String, Value>) -> Scheme {
        v.get(SCHEME_KEY)
            .and_then(Value::as_text)
            .and_then(|t| toml::from_str(t).ok())
            .unwrap_or_default()
    }

    fn rule(&self, class: &str) -> Option<Rule> {
        if self.rules.is_empty() {
            return Some(Rule {
                keys: Vec::new(),
                new_deleted: true,
            });
        }
        self.rules.get(class).cloned()
    }
}

/// A structure identifier replacement scheme (PDAT-045): an identifier of the reference that
/// is named differently in the project, per block.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Replacements {
    pub rows: Vec<(Block, String, String)>,
}

/// Project setting (PDAT-045): the structure identifier replacement scheme, one row per line
/// as `block key`, a tab, the reference's designation, a tab, the project's.
pub const REPLACEMENTS_SETTING: &str = "project.comparison.replacements";

impl Replacements {
    pub fn to_text(&self) -> String {
        self.rows
            .iter()
            .map(|(b, old, new)| format!("{}\t{old}\t{new}", b.key()))
            .collect::<Vec<_>>()
            .join("\n")
    }

    pub fn from_text(text: &str) -> Replacements {
        Replacements {
            rows: text
                .lines()
                .filter_map(|l| {
                    let mut it = l.split('\t');
                    let block = Block::from_key(it.next()?)?;
                    Some((block, it.next()?.to_string(), it.next()?.to_string()))
                })
                .collect(),
        }
    }

    /// Reference value `v` of property `key` as the project names it.
    fn apply(&self, key: &str, v: &Value) -> Value {
        let Some(block) = Block::ALL.iter().find(|b| b.key() == key) else {
            return v.clone();
        };
        match v {
            Value::Text(t) => self
                .rows
                .iter()
                .find(|(b, old, _)| b == block && old == t)
                .map(|(_, _, new)| Value::Text(new.clone()))
                .unwrap_or_else(|| v.clone()),
            _ => v.clone(),
        }
    }
}

/// Classes never compared: the results themselves and the revision objects.
fn skipped(class: &str) -> bool {
    matches!(class, RESULT_CLASS | crate::revision::CLASS)
}

/// The page `o` lies on in `doc`: itself for a page.
pub fn page_of(doc: &Document, o: &Object) -> Option<ObjectId> {
    let mut cur = Some(o);
    for _ in 0..8 {
        let x = cur?;
        if x.class == class::PAGE {
            return Some(x.id);
        }
        cur = x.parent.and_then(|p| doc.get(p));
    }
    None
}

/// How the objects of the two projects are matched (PDAT-042, PDAT-044).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Matching {
    /// By internal object id: the reference is a copy of the project.
    #[default]
    Id,
    /// By candidate keys (alternative identification, PDAT-044): for projects whose ids
    /// change, such as generated ones.
    Alternative,
}

/// A page's candidate key (PDAT-044): its identifier blocks, name and type.
fn page_key(p: &Object, replacements: &Replacements) -> String {
    let mut k: Vec<String> = Block::ALL
        .iter()
        .map(|b| {
            p.get(b.key())
                .map(|v| replacements.apply(b.key(), v))
                .and_then(|v| v.as_text().map(str::to_string))
                .unwrap_or_default()
        })
        .collect();
    k.push(p.text("page_name").to_string());
    k.push(p.text("page_type").to_string());
    k.join("\u{1}")
}

/// A function's candidate key (PDAT-044): its DT, representation, definition and connection
/// point designations.
fn function_key(f: &Object, replacements: &Replacements) -> String {
    let mut k: Vec<String> = crate::identifier::DEVICE_BLOCKS
        .iter()
        .map(|b| {
            f.get(b.key())
                .map(|v| replacements.apply(b.key(), v))
                .and_then(|v| v.as_text().map(str::to_string))
                .unwrap_or_default()
        })
        .collect();
    let func = crate::function::Function(f);
    k.push(func.representation().code().to_string());
    k.push(func.definition_key().to_string());
    let mut points: Vec<(u16, String)> = f
        .props
        .iter()
        .filter(|(key, _, _)| *key == crate::symbol::POINT_DESIGNATION)
        .filter_map(|(_, slot, v)| Some((slot, v.as_text()?.trim().to_string())))
        .collect();
    points.sort();
    k.extend(points.into_iter().map(|(_, d)| d));
    k.join("\u{1}")
}

/// Another object's candidate key: its class and its position (PDAT-044: graphical
/// position last).
fn position_key(o: &Object) -> String {
    let at = crate::graphics::shape_of(o)
        .map(|s| s.bounds())
        .map(|b| format!("{:.1},{:.1}", b.min.x, b.min.y))
        .unwrap_or_default();
    format!("{}\u{1}{at}", o.class)
}

/// The reference's objects matched to the project's by candidate keys (PDAT-044): the
/// project, pages by their identifiers, name and type; on matched pages (and unplaced)
/// functions by DT, representation, definition and designations; other page objects by
/// class and position. Each object matches once; what finds no partner stays unmatched.
fn alternative(
    current: &Document,
    reference: &Document,
    replacements: &Replacements,
) -> std::collections::HashMap<ObjectId, ObjectId> {
    use std::collections::HashMap;
    let mut out: HashMap<ObjectId, ObjectId> = HashMap::new();
    if let (Some(c), Some(r)) = (
        current.of_class(class::PROJECT).next(),
        reference.of_class(class::PROJECT).next(),
    ) {
        out.insert(r.id, c.id);
    }
    let pages = |doc: &Document, repl: &Replacements| -> HashMap<String, ObjectId> {
        let mut m = HashMap::new();
        for p in doc.of_class(class::PAGE) {
            m.entry(page_key(p, repl)).or_insert(p.id);
        }
        m
    };
    let cur_pages = pages(current, &Replacements::default());
    for (k, r) in pages(reference, replacements) {
        if let Some(c) = cur_pages.get(&k) {
            out.insert(r, *c);
        }
    }
    // The objects of each matched page (and of none: unplaced), by key.
    let keyed = |o: &Object, repl: &Replacements| -> String {
        if o.class == crate::function::CLASS {
            function_key(o, repl)
        } else {
            position_key(o)
        }
    };
    let mut cur_by: HashMap<(Option<ObjectId>, String), Vec<ObjectId>> = HashMap::new();
    for o in current.iter() {
        if o.class == class::PROJECT || o.class == class::PAGE || skipped(&o.class) {
            continue;
        }
        cur_by
            .entry((page_of(current, o), keyed(o, &Replacements::default())))
            .or_default()
            .push(o.id);
    }
    for v in cur_by.values_mut() {
        v.sort();
        v.reverse();
    }
    let mut refs: Vec<&Object> = reference
        .iter()
        .filter(|o| o.class != class::PROJECT && o.class != class::PAGE && !skipped(&o.class))
        .collect();
    refs.sort_by_key(|o| o.id);
    for r in refs {
        let page = match page_of(reference, r) {
            Some(p) => match out.get(&p) {
                Some(c) => Some(*c),
                None => continue,
            },
            None => None,
        };
        if let Some(c) = cur_by
            .get_mut(&(page, keyed(r, replacements)))
            .and_then(Vec::pop)
        {
            out.insert(r.id, c);
        }
    }
    out
}

/// The differences of `current` against `reference` (PDAT-042), objects paired as
/// `matching` says, compared as `scheme` chooses with `replacements` applied to the
/// reference's identifiers. Rows go in the project's object order, a changed object's
/// properties by key and slot; deleted objects last.
pub fn compare(
    current: &Document,
    reference: &Document,
    scheme: &Scheme,
    replacements: &Replacements,
    matching: Matching,
) -> Vec<Diff> {
    // Pairs (project object, reference object).
    let pairs: Vec<(Option<&Object>, Option<&Object>)> = match matching {
        Matching::Id => {
            let ids: BTreeSet<ObjectId> = current
                .iter()
                .map(|o| o.id)
                .chain(reference.iter().map(|o| o.id))
                .collect();
            ids.into_iter()
                .map(|id| (current.get(id), reference.get(id)))
                .collect()
        }
        Matching::Alternative => {
            let map = alternative(current, reference, replacements);
            let back: std::collections::HashMap<ObjectId, ObjectId> =
                map.iter().map(|(r, c)| (*c, *r)).collect();
            let mut v: Vec<(Option<&Object>, Option<&Object>)> = current
                .iter()
                .map(|c| (Some(c), back.get(&c.id).and_then(|r| reference.get(*r))))
                .collect();
            v.extend(
                reference
                    .iter()
                    .filter(|r| !map.contains_key(&r.id))
                    .map(|r| (None, Some(r))),
            );
            v
        }
    };
    let mut out = Vec::new();
    for pair in pairs {
        match pair {
            (Some(c), Some(r)) => {
                if skipped(&c.class) {
                    continue;
                }
                let Some(rule) = scheme.rule(&c.class) else {
                    continue;
                };
                out.extend(changed(current, c, r, &rule, replacements));
            }
            (Some(c), None) => {
                if skipped(&c.class) || !scheme.rule(&c.class).is_some_and(|r| r.new_deleted) {
                    continue;
                }
                out.push(Diff {
                    object: c.id,
                    class: c.class.clone(),
                    page: page_of(current, c),
                    kind: Kind::New,
                    key: String::new(),
                    slot: 0,
                    old: None,
                    new: None,
                });
            }
            (None, Some(r)) => {
                if skipped(&r.class) || !scheme.rule(&r.class).is_some_and(|x| x.new_deleted) {
                    continue;
                }
                out.push(Diff {
                    object: r.id,
                    class: r.class.clone(),
                    page: page_of(reference, r),
                    kind: Kind::Deleted,
                    key: String::new(),
                    slot: 0,
                    old: None,
                    new: None,
                });
            }
            (None, None) => {}
        }
    }
    out
}

fn changed(
    current: &Document,
    c: &Object,
    r: &Object,
    rule: &Rule,
    replacements: &Replacements,
) -> Vec<Diff> {
    let registry = crate::props::PropertyRegistry::shared();
    // Data the system keeps (internal and read-only: connection fingerprints, derived
    // lists) and the revision bookkeeping are no change anyone made.
    let derived = |k: &str| {
        registry
            .get(&c.class, k)
            .is_some_and(|d| d.internal && d.read_only)
    };
    let mut keys: BTreeSet<(String, u16)> = BTreeSet::new();
    for o in [c, r] {
        for (k, slot, _) in o.props.iter() {
            if crate::revision::is_bookkeeping(k) || derived(k) {
                continue;
            }
            if rule.keys.is_empty() || rule.keys.iter().any(|x| x == k) {
                keys.insert((k.to_string(), slot));
            }
        }
    }
    let mut out = Vec::new();
    for (key, slot) in keys {
        let new = c.props.get(&key, slot).cloned();
        let old = r.props.get(&key, slot).map(|v| replacements.apply(&key, v));
        if new != old {
            out.push(Diff {
                object: c.id,
                class: c.class.clone(),
                page: page_of(current, c),
                kind: Kind::Changed,
                key,
                slot,
                old,
                new,
            });
        }
    }
    out
}

fn encode(v: &Option<Value>) -> Value {
    Value::Text(
        v.as_ref()
            .and_then(|v| serde_json::to_string(v).ok())
            .unwrap_or_default(),
    )
}

fn decode(o: &Object, key: &str) -> Option<Value> {
    let t = o.text(key);
    if t.is_empty() {
        return None;
    }
    serde_json::from_str(t).ok()
}

/// The changes storing `diffs` as the project's comparison results (PDAT-042): replacing
/// the stored ones, or after them when `collect`.
pub fn store(doc: &Document, root: ObjectId, diffs: &[Diff], collect: bool) -> Vec<Change> {
    let mut out: Vec<Change> = if collect {
        Vec::new()
    } else {
        doc.of_class(RESULT_CLASS)
            .map(|o| Change::Remove(o.id))
            .collect()
    };
    for d in diffs {
        let mut o = Object::new(RESULT_CLASS);
        o.parent = Some(root);
        let p = &mut o.props;
        p.insert_raw(OBJECT_KEY, 0, Value::Text(d.object.to_string()));
        p.insert_raw(OBJECT_CLASS_KEY, 0, Value::Text(d.class.clone()));
        if let Some(page) = d.page {
            p.insert_raw(PAGE_KEY, 0, Value::Text(page.to_string()));
        }
        p.insert_raw(KIND_KEY, 0, Value::Int(d.kind.code()));
        p.insert_raw(PROPERTY_KEY, 0, Value::Text(d.key.clone()));
        p.insert_raw(SLOT_KEY, 0, Value::Int(i64::from(d.slot)));
        p.insert_raw(OLD_KEY, 0, encode(&d.old));
        p.insert_raw(NEW_KEY, 0, encode(&d.new));
        out.push(Change::Insert(o));
    }
    out
}

/// The project's stored comparison results (PDAT-046), in the order they were stored.
pub fn results(doc: &Document) -> Vec<(ObjectId, Diff)> {
    let mut v: Vec<(ObjectId, Diff)> = doc
        .of_class(RESULT_CLASS)
        .filter_map(|o| {
            Some((
                o.id,
                Diff {
                    object: ObjectId::parse(o.text(OBJECT_KEY))?,
                    class: o.text(OBJECT_CLASS_KEY).to_string(),
                    page: ObjectId::parse(o.text(PAGE_KEY)),
                    kind: Kind::from_code(o.get(KIND_KEY).and_then(Value::as_int).unwrap_or(0)),
                    key: o.text(PROPERTY_KEY).to_string(),
                    slot: o
                        .get(SLOT_KEY)
                        .and_then(Value::as_int)
                        .and_then(|s| u16::try_from(s).ok())
                        .unwrap_or(0),
                    old: decode(o, OLD_KEY),
                    new: decode(o, NEW_KEY),
                },
            ))
        })
        .collect();
    v.sort_by_key(|(id, _)| *id);
    v
}

/// The revision markers of comparison rows (PDAT-042, PDAT-050: also "Add revision
/// markers" from the stored results): a changed object marked changed, a new one added,
/// both with `text` when given; only page elements carry markers. Deleted objects are no
/// longer in the project to mark.
pub fn markers(doc: &Document, diffs: &[Diff], text: &str) -> Vec<Change> {
    use crate::revision as rv;
    let mut out = Vec::new();
    let mut seen = BTreeSet::new();
    for d in diffs {
        let m = match d.kind {
            Kind::Changed => rv::Marker::Changed,
            Kind::New => rv::Marker::Added,
            Kind::Deleted => continue,
        };
        let Some(o) = doc.get(d.object) else { continue };
        if !crate::graphics::ELEMENT_CLASSES.contains(&o.class.as_str())
            || o.class == rv::DELETION_CLASS
            || !seen.insert(o.id)
        {
            continue;
        }
        out.push(Change::set(o.id, rv::MARKER_KEY, Value::Int(m.code())));
        if !text.trim().is_empty() {
            out.push(Change::set(
                o.id,
                rv::MARKER_TEXT_KEY,
                Value::Text(text.trim().to_string()),
            ));
        }
    }
    out
}

/// Reset to old value (PDAT-046): the change writing a changed property's old value back;
/// refused for other rows, for an object no longer there, and for a property the registry
/// keeps to the system (automatic values).
pub fn reset(
    doc: &Document,
    d: &Diff,
    registry: &crate::props::PropertyRegistry,
) -> Result<Change, String> {
    if d.kind != Kind::Changed {
        return Err("Only a changed property has an old value".into());
    }
    let o = doc
        .get(d.object)
        .ok_or("The object is no longer in the project")?;
    if registry
        .get(&o.class, &d.key)
        .is_some_and(|def| def.read_only)
    {
        return Err(format!(
            "'{}' is set automatically and cannot be reset",
            d.key
        ));
    }
    Ok(Change::SetProp {
        id: d.object,
        key: d.key.clone(),
        slot: d.slot,
        value: d.old.clone(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Session;
    use crate::props::PropertyRegistry;
    use crate::value::{Lang, MlText};

    fn text(s: &str) -> Value {
        Value::MlText(MlText::single(Lang::new("en"), s))
    }

    fn project() -> (Session, ObjectId, ObjectId, ObjectId) {
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        let root = Object::new(class::PROJECT);
        let r = root.id;
        let mut page = Object::new(class::PAGE);
        page.parent = Some(r);
        let p = page.id;
        let mut f = Object::new(crate::function::CLASS);
        f.parent = Some(p);
        f.props
            .insert_raw(crate::function::FUNCTION_TEXT_KEY, 0, text("Pump"));
        f.props
            .insert_raw(Block::Device.key(), 0, Value::Text("K1".into()));
        let fid = f.id;
        s.commit_system(
            "root",
            vec![
                Change::Insert(root),
                Change::Insert(page),
                Change::Insert(f),
            ],
        )
        .unwrap();
        (s, r, p, fid)
    }

    #[test]
    fn one_changed_function_text_is_one_row() {
        // T6.14 AC (PDAT-042): two projects differing by one function text give exactly one
        // change row; PDAT-046: resetting it writes the old value back.
        let (mut s, root, page, fid) = project();
        let reference = s.doc.clone();
        s.commit(
            "edit",
            vec![Change::set(
                fid,
                crate::function::FUNCTION_TEXT_KEY,
                text("Fan"),
            )],
        )
        .unwrap();
        let diffs = compare(
            &s.doc,
            &reference,
            &Scheme::default(),
            &Replacements::default(),
            Matching::Id,
        );
        assert_eq!(diffs.len(), 1, "{diffs:?}");
        let d = &diffs[0];
        assert_eq!(
            (d.kind, d.key.as_str()),
            (Kind::Changed, crate::function::FUNCTION_TEXT_KEY)
        );
        assert_eq!(d.page, Some(page));
        assert_eq!(
            (d.old.clone(), d.new.clone()),
            (Some(text("Pump")), Some(text("Fan")))
        );
        // Stored and read back.
        let c = store(&s.doc, root, &diffs, false);
        s.commit_system("results", c).unwrap();
        let stored = results(&s.doc);
        assert_eq!(stored.len(), 1);
        assert_eq!(stored[0].1, diffs[0]);
        // A new comparison replaces them; the results are no difference themselves.
        let again = compare(
            &s.doc,
            &reference,
            &Scheme::default(),
            &Replacements::default(),
            Matching::Id,
        );
        assert_eq!(again.len(), 1);
        // PDAT-050: markers from the results.
        let c = markers(&s.doc, &diffs, "ECN-7");
        s.commit_system("markers", c).unwrap();
        let f = s.doc.get(fid).unwrap();
        assert_eq!(
            crate::revision::marker(f),
            Some(crate::revision::Marker::Changed)
        );
        assert_eq!(f.text(crate::revision::MARKER_TEXT_KEY), "ECN-7");
        let c = reset(&s.doc, &stored[0].1, PropertyRegistry::shared()).unwrap();
        s.commit("reset", vec![c]).unwrap();
        assert_eq!(
            s.doc
                .get(fid)
                .unwrap()
                .get(crate::function::FUNCTION_TEXT_KEY),
            Some(&text("Pump"))
        );
    }

    #[test]
    fn schemes_and_replacements_round_trip() {
        let mut sc = Scheme::default();
        sc.rules.insert(
            "function".into(),
            Rule {
                keys: vec!["function_text".into()],
                new_deleted: false,
            },
        );
        assert_eq!(Scheme::from_values(&sc.to_values()), sc);
        let r = Replacements {
            rows: vec![(Block::Device, "A1".into(), "A3".into())],
        };
        assert_eq!(Replacements::from_text(&r.to_text()), r);
    }

    #[test]
    fn alternative_identification_ignores_new_ids() {
        // PDAT-044 AC: a project regenerated with new ids compares without spurious changes
        // by candidate keys; by id everything is new and deleted. A changed text still shows.
        let (mut s, _, _, fid) = project();
        let mut regenerated = Document::new();
        let ids: std::collections::HashMap<ObjectId, ObjectId> =
            s.doc.iter().map(|o| (o.id, ObjectId::new())).collect();
        for o in s.doc.iter() {
            let mut c = o.clone();
            c.id = ids[&o.id];
            c.parent = o.parent.map(|p| ids[&p]);
            regenerated.insert(c);
        }
        let by_id = compare(
            &s.doc,
            &regenerated,
            &Scheme::default(),
            &Replacements::default(),
            Matching::Id,
        );
        assert!(by_id.iter().all(|d| d.kind != Kind::Changed) && by_id.len() == 6);
        let alt = |s: &Session| {
            compare(
                &s.doc,
                &regenerated,
                &Scheme::default(),
                &Replacements::default(),
                Matching::Alternative,
            )
        };
        assert!(alt(&s).is_empty(), "{:?}", alt(&s));
        s.commit(
            "edit",
            vec![Change::set(
                fid,
                crate::function::FUNCTION_TEXT_KEY,
                text("Fan"),
            )],
        )
        .unwrap();
        let rows = alt(&s);
        assert_eq!(rows.len(), 1);
        assert_eq!((rows[0].object, rows[0].kind), (fid, Kind::Changed));
    }

    #[test]
    fn schemes_choose_properties_and_new_and_deleted_objects() {
        // PDAT-043 AC: only the function text of functions compared: other edits are ignored;
        // "include deleted and new objects" counts an added page.
        let (mut s, root, _, fid) = project();
        let reference = s.doc.clone();
        let mut page = Object::new(class::PAGE);
        page.parent = Some(root);
        s.commit_system(
            "edit",
            vec![
                Change::set(fid, Block::Device.key(), Value::Text("K2".into())),
                Change::Insert(page),
            ],
        )
        .unwrap();
        let mut only_text = Scheme::default();
        only_text.rules.insert(
            crate::function::CLASS.into(),
            Rule {
                keys: vec![crate::function::FUNCTION_TEXT_KEY.into()],
                new_deleted: false,
            },
        );
        assert!(
            compare(
                &s.doc,
                &reference,
                &only_text,
                &Replacements::default(),
                Matching::Id
            )
            .is_empty()
        );
        let all = compare(
            &s.doc,
            &reference,
            &Scheme::default(),
            &Replacements::default(),
            Matching::Id,
        );
        assert_eq!(all.iter().filter(|d| d.kind == Kind::New).count(), 1);
        assert_eq!(all.iter().filter(|d| d.kind == Kind::Changed).count(), 1);
        // PDAT-045 AC: K1 renamed K2, declared: no difference for it.
        let renamed = Replacements {
            rows: vec![(Block::Device, "K1".into(), "K2".into())],
        };
        let with = compare(
            &s.doc,
            &reference,
            &Scheme::default(),
            &renamed,
            Matching::Id,
        );
        assert!(with.iter().all(|d| d.kind != Kind::Changed), "{with:?}");
    }
}
