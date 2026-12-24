//! The model exchange file and importing it (T11.17, ADR-0184; spec ECM-030, ECM-031,
//! ECC-022, ECA-069): assemblies with everything below them written as one JSON document,
//! one object per line and sorted, so files diff and merge line-wise; and the three import
//! modes (add, overwrite, a three-way merge against a common base) planned as changes with
//! the conflicts they raise, resolved per property before anything is applied.
//!
//! Objects keep their ids across exchange: an id is how an import recognises an object that
//! was renamed, moved or changed (ADR-0184).

use std::collections::{BTreeMap, BTreeSet, HashMap};

use crate::command::{Change, apply_raw};
use crate::config_component as cc;
use crate::config_model as cm;
use crate::object::{Document, Object, ObjectId, PropertyBag};
use crate::value::Value;

/// The exchange file's extension and format name.
pub const EXTENSION: &str = "sscmx";
pub const FORMAT: &str = "seized-configurator-model";
pub const VERSION: u64 = 1;

/// The unit of absolute name `name`.
fn unit_named<'d>(doc: &'d Document, name: &str) -> Option<&'d Object> {
    doc.of_class(cm::UNIT_CLASS)
        .find(|u| cm::absolute_name(doc, u.id) == name)
}

/// The contents of a model exchange file: assemblies by name and every object below them
/// (assemblies themselves without a parent).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Exchange {
    pub assemblies: Vec<String>,
    /// The units left out, by absolute name (ECA-069). An import does not take what lies in
    /// them for deleted.
    pub excluded: Vec<String>,
    pub objects: BTreeMap<ObjectId, Object>,
}

fn subtree(doc: &Document, root: ObjectId, out: &mut BTreeMap<ObjectId, Object>) {
    if let Some(o) = doc.get(root) {
        out.insert(root, o.clone());
        let kids: Vec<ObjectId> = doc.children(root).map(|c| c.id).collect();
        for k in kids {
            subtree(doc, k, out);
        }
    }
}

fn assembly_named<'d>(doc: &'d Document, name: &str) -> Option<&'d Object> {
    let r = cm::root(doc)?;
    doc.children(r.id)
        .find(|o| o.class == cm::ASSEMBLY_CLASS && cm::name(o) == name)
}

impl Exchange {
    /// Assemblies `chosen` (by name) of `doc` with the model libraries they import, directly
    /// or not (ECM-030: dependencies are included); system libraries are built in and left
    /// out.
    pub fn of(doc: &Document, chosen: &[String]) -> Result<Exchange, String> {
        // A project's imports count as well as a library's.
        let mut seeds: Vec<String> = Vec::new();
        for n in chosen {
            let a = assembly_named(doc, n)
                .ok_or_else(|| format!("There is no library or project {n}"))?;
            seeds.push(n.clone());
            seeds.extend(cm::imports(a));
        }
        let mut names: Vec<String> = cm::with_dependencies(doc, &seeds)
            .into_iter()
            .filter(|n| assembly_named(doc, n).is_some())
            .collect();
        names.sort();
        names.dedup();
        Ok(Self::of_exactly(doc, &names))
    }

    /// Assemblies `names` alone, without their dependencies.
    fn of_exactly(doc: &Document, names: &[String]) -> Exchange {
        let mut objects = BTreeMap::new();
        for n in names {
            if let Some(a) = assembly_named(doc, n) {
                subtree(doc, a.id, &mut objects);
            }
        }
        for o in objects.values_mut() {
            if o.class == cm::ASSEMBLY_CLASS {
                o.parent = None;
            }
        }
        Exchange {
            assemblies: names.to_vec(),
            excluded: Vec::new(),
            objects,
        }
    }

    /// This without units `units`, by absolute name, and all that lies in them (ECA-069).
    pub fn without(mut self, doc: &Document, units: &[String]) -> Result<Exchange, String> {
        for n in units {
            let u = unit_named(doc, n).ok_or_else(|| format!("There is no unit {n}"))?;
            let mut left_out = BTreeMap::new();
            subtree(doc, u.id, &mut left_out);
            self.objects.retain(|id, _| !left_out.contains_key(id));
            self.excluded.push(n.clone());
        }
        Ok(self)
    }

    /// The whole information model (ECA-069): every assembly.
    pub fn all(doc: &Document) -> Exchange {
        let mut names: Vec<String> = [cm::AssemblyKind::Library, cm::AssemblyKind::Project]
            .into_iter()
            .flat_map(|k| cm::assemblies(doc, k))
            .map(|a| cm::name(a).to_string())
            .collect();
        names.sort();
        Self::of_exactly(doc, &names)
    }

    /// The assembly name each object lies in.
    fn assembly_of(&self) -> HashMap<ObjectId, String> {
        let mut out = HashMap::new();
        for id in self.objects.keys() {
            let mut cur = *id;
            let mut guard = 0;
            while let Some(o) = self.objects.get(&cur) {
                if o.class == cm::ASSEMBLY_CLASS {
                    out.insert(*id, cm::name(o).to_string());
                    break;
                }
                match o.parent {
                    Some(p) if guard < 10_000 => cur = p,
                    _ => break,
                }
                guard += 1;
            }
        }
        out
    }

    /// The file's text: one object per line, sorted by assembly and id (ADR-0184).
    pub fn to_text(&self) -> String {
        let of = self.assembly_of();
        let mut ids: Vec<&ObjectId> = self.objects.keys().collect();
        ids.sort_by(|a, b| of.get(a).cmp(&of.get(b)).then(a.cmp(b)));
        let lines: Vec<String> = ids
            .into_iter()
            .map(|id| object_json(&self.objects[id]).to_string())
            .collect();
        let mut head = serde_json::json!({
            "format": FORMAT,
            "version": VERSION,
            "assemblies": self.assemblies,
        });
        if !self.excluded.is_empty() {
            head["excluded"] = self.excluded.clone().into();
        }
        let head = head.to_string();
        let head = head.strip_suffix('}').expect("a JSON object");
        format!("{head},\"objects\":[\n{}\n]}}\n", lines.join(",\n"))
    }

    /// Reads an exchange file's text.
    pub fn parse(text: &str) -> Result<Exchange, String> {
        let v: serde_json::Value =
            serde_json::from_str(text).map_err(|e| format!("Not a model exchange file: {e}"))?;
        if v["format"] != FORMAT {
            return Err("Not a model exchange file".into());
        }
        if v["version"].as_u64() != Some(VERSION) {
            return Err(format!(
                "Model exchange version {} is not supported",
                v["version"]
            ));
        }
        let names = |v: &serde_json::Value, missing: &str| {
            v.as_array()
                .ok_or(missing)?
                .iter()
                .map(|a| a.as_str().map(String::from).ok_or("A name is no text"))
                .collect::<Result<Vec<_>, _>>()
                .map_err(String::from)
        };
        let assemblies = names(&v["assemblies"], "The file names no assemblies")?;
        let excluded = match &v["excluded"] {
            serde_json::Value::Null => Vec::new(),
            v => names(v, "The units left out are no list")?,
        };
        let mut objects = BTreeMap::new();
        for o in v["objects"].as_array().ok_or("The file holds no objects")? {
            let o = object_of(o)?;
            objects.insert(o.id, o);
        }
        Ok(Exchange {
            assemblies,
            excluded,
            objects,
        })
    }
}

fn object_json(o: &Object) -> serde_json::Value {
    let props: serde_json::Map<String, serde_json::Value> = o
        .props
        .iter()
        .map(|(k, slot, v)| {
            let key = if slot == 0 {
                k.to_string()
            } else {
                format!("{k}[{slot}]")
            };
            (key, serde_json::to_value(v).expect("values serialize"))
        })
        .collect();
    serde_json::json!({
        "id": o.id.to_string(),
        "class": o.class,
        "parent": o.parent.map(|p| p.to_string()),
        "properties": props,
    })
}

fn object_of(v: &serde_json::Value) -> Result<Object, String> {
    let id = v["id"]
        .as_str()
        .and_then(ObjectId::parse)
        .ok_or("An object has no id")?;
    let class = v["class"].as_str().ok_or("An object has no class")?;
    let parent = match &v["parent"] {
        serde_json::Value::Null => None,
        p => Some(
            p.as_str()
                .and_then(ObjectId::parse)
                .ok_or("An object's parent is no id")?,
        ),
    };
    let mut props = PropertyBag::default();
    for (k, val) in v["properties"]
        .as_object()
        .ok_or("An object has no properties")?
    {
        let (key, slot) = match k.strip_suffix(']').and_then(|s| s.split_once('[')) {
            Some((key, slot)) => (key, slot.parse().map_err(|_| format!("Bad slot in {k}"))?),
            None => (k.as_str(), 0),
        };
        let value: Value = serde_json::from_value(val.clone()).map_err(|e| format!("{k}: {e}"))?;
        props.insert_raw(key, slot, value);
    }
    Ok(Object {
        id,
        class: class.to_string(),
        parent,
        props,
    })
}

/// How an import treats what exists already (ECM-030).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// New objects are added; nothing is overwritten or deleted.
    Add,
    /// Same-name assemblies are replaced by the incoming ones.
    Overwrite,
    /// A three-way merge against a common base.
    Merge,
}

/// What a conflict is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Both sides changed a property (or the parent) differently: resolved by a choice.
    Value,
    /// The model would break (a class deleted while used, two objects of one name): fixed in
    /// the model before importing again.
    Relational,
}

/// A conflict of an import (ECM-030).
#[derive(Debug, Clone, PartialEq)]
pub struct Conflict {
    pub kind: Kind,
    pub id: ObjectId,
    /// The object's absolute name.
    pub name: String,
    /// The property and slot; none for the parent (a move).
    pub key: Option<(String, u16)>,
    /// The internal model's value and the source file's.
    pub ours: Option<Value>,
    pub theirs: Option<Value>,
    pub text: String,
}

/// How a value conflict is resolved (ECM-030's strategies).
#[derive(Debug, Clone, PartialEq)]
pub enum Resolution {
    /// The source file's value.
    Source,
    /// The internal model's value.
    Internal,
    /// A value entered: merged by hand.
    Manual(Option<Value>),
}

/// A planned import: the changes without conflicts, the conflicts, and what it adds, removes
/// and modifies by absolute name (ECM-030: the console's log).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Plan {
    pub changes: Vec<Change>,
    pub conflicts: Vec<Conflict>,
    pub added: Vec<String>,
    pub removed: Vec<String>,
    pub modified: Vec<String>,
}

/// `x` with its assemblies' ids (and every parent naming them) mapped onto `doc`'s assemblies
/// of the same names, and its assemblies parented to `doc`'s root.
fn onto(doc: &Document, x: &Exchange) -> Exchange {
    let root = cm::root(doc).map(|r| r.id);
    let mut map: HashMap<ObjectId, ObjectId> = HashMap::new();
    for o in x.objects.values() {
        if o.class == cm::ASSEMBLY_CLASS
            && let Some(a) = assembly_named(doc, cm::name(o))
        {
            map.insert(o.id, a.id);
        }
    }
    let objects = x
        .objects
        .values()
        .map(|o| {
            let mut o = o.clone();
            o.id = *map.get(&o.id).unwrap_or(&o.id);
            o.parent = if o.class == cm::ASSEMBLY_CLASS {
                root
            } else {
                o.parent.map(|p| *map.get(&p).unwrap_or(&p))
            };
            (o.id, o)
        })
        .collect();
    Exchange {
        assemblies: x.assemblies.clone(),
        excluded: x.excluded.clone(),
        objects,
    }
}

fn keys(a: &Object, b: &Object) -> BTreeSet<(String, u16)> {
    a.props
        .iter()
        .chain(b.props.iter())
        .map(|(k, s, _)| (k.to_string(), s))
        .collect()
}

fn set(id: ObjectId, key: &(String, u16), value: Option<Value>) -> Change {
    Change::SetProp {
        id,
        key: key.0.clone(),
        slot: key.1,
        value,
    }
}

fn parent_value(p: Option<ObjectId>) -> Option<Value> {
    p.map(|p| Value::Text(p.to_string()))
}

fn depth(objects: &BTreeMap<ObjectId, Object>, doc: &Document, id: ObjectId) -> usize {
    let mut n = 0;
    let mut cur = Some(id);
    while let Some(c) = cur {
        cur = objects
            .get(&c)
            .map(|o| o.parent)
            .unwrap_or_else(|| doc.get(c).and_then(|o| o.parent));
        n += 1;
        if n > 10_000 {
            break;
        }
    }
    n
}

/// Plans importing assemblies `chosen` (by name; empty: all) of `incoming` into `doc` in
/// `mode` (ECM-030); `base` is the common back-end a merge compares against.
pub fn plan(
    doc: &Document,
    incoming: &Exchange,
    chosen: &[String],
    mode: Mode,
    base: Option<&Exchange>,
) -> Result<Plan, String> {
    let names: Vec<String> = if chosen.is_empty() {
        incoming.assemblies.clone()
    } else {
        for c in chosen {
            if !incoming.assemblies.contains(c) {
                return Err(format!("The file holds no library or project {c}"));
            }
        }
        chosen.to_vec()
    };
    if mode == Mode::Merge && base.is_none() {
        return Err("A merge needs a common back-end to compare with".into());
    }
    let pick = |x: &Exchange| -> BTreeMap<ObjectId, Object> {
        let of = x.assembly_of();
        x.objects
            .iter()
            .filter(|(id, _)| of.get(id).is_some_and(|a| names.contains(a)))
            .map(|(id, o)| (*id, o.clone()))
            .collect()
    };
    let theirs = pick(&onto(doc, incoming));
    let local_names: Vec<String> = names
        .iter()
        .filter(|n| assembly_named(doc, n).is_some())
        .cloned()
        .collect();
    let mut ours = Exchange::of_exactly(doc, &local_names).objects;
    // What the file leaves out it says nothing about: it is not deleted.
    for u in incoming
        .excluded
        .iter()
        .chain(base.iter().flat_map(|b| &b.excluded))
        .filter_map(|n| unit_named(doc, n))
    {
        let mut left_out = BTreeMap::new();
        subtree(doc, u.id, &mut left_out);
        ours.retain(|id, _| !left_out.contains_key(id));
    }
    let ours: BTreeMap<ObjectId, Object> = ours
        .into_values()
        .map(|mut o| {
            if o.class == cm::ASSEMBLY_CLASS {
                o.parent = cm::root(doc).map(|r| r.id);
            }
            (o.id, o)
        })
        .collect();

    let base = base.map(|b| pick(&onto(doc, b)));

    let mut p = Plan::default();
    let mut inserts: Vec<Object> = Vec::new();
    let mut removes: Vec<ObjectId> = Vec::new();
    let mut modified: BTreeSet<ObjectId> = BTreeSet::new();
    let label = |id: ObjectId| cm::absolute_name(doc, id);
    let ids: BTreeSet<ObjectId> = ours
        .keys()
        .chain(theirs.keys())
        .chain(base.iter().flat_map(|b| b.keys()))
        .copied()
        .collect();
    for id in ids {
        let (b, o, t) = (
            base.as_ref().and_then(|b| b.get(&id)),
            ours.get(&id),
            theirs.get(&id),
        );
        match (mode, b, o, t) {
            (_, _, None, Some(t)) => {
                // Missing here: added, unless a merge knows this side deleted it.
                if !(mode == Mode::Merge && b.is_some()) {
                    inserts.push(t.clone());
                }
            }
            (Mode::Overwrite, _, Some(_), None) => removes.push(id),
            (Mode::Merge, Some(b), Some(o), None) => {
                if o == b {
                    removes.push(id);
                } else {
                    p.conflicts.push(Conflict {
                        kind: Kind::Relational,
                        id,
                        name: label(id),
                        key: None,
                        ours: None,
                        theirs: None,
                        text: format!("{}: deleted in the source, changed here", label(id)),
                    });
                }
            }
            (_, _, Some(_), None) | (_, _, None, None) => {}
            (_, b, Some(o), Some(t)) => {
                // Per property; three-way when merging with a base holding the object.
                let three = if mode == Mode::Merge { b } else { None };
                for key in keys(o, t) {
                    let ov = o.props.get(&key.0, key.1).cloned();
                    let tv = t.props.get(&key.0, key.1).cloned();
                    if ov == tv {
                        continue;
                    }
                    let bv = three.map(|b| b.props.get(&key.0, key.1).cloned());
                    match (mode, bv) {
                        (Mode::Overwrite, _) => {
                            p.changes.push(set(id, &key, tv));
                            modified.insert(id);
                        }
                        (Mode::Merge, Some(bv)) if bv == ov => {
                            p.changes.push(set(id, &key, tv));
                            modified.insert(id);
                        }
                        (Mode::Merge, Some(bv)) if bv == tv => {}
                        _ => p.conflicts.push(Conflict {
                            kind: Kind::Value,
                            id,
                            name: label(id),
                            key: Some(key.clone()),
                            ours: ov,
                            theirs: tv,
                            text: format!("{}: {} differs", label(id), key.0),
                        }),
                    }
                }
                if o.parent != t.parent {
                    let bp = three.map(|b| b.parent);
                    match (mode, bp) {
                        (Mode::Overwrite, _) => {
                            p.changes.push(Change::SetParent {
                                id,
                                parent: t.parent,
                            });
                            modified.insert(id);
                        }
                        (Mode::Merge, Some(bp)) if bp == o.parent => {
                            p.changes.push(Change::SetParent {
                                id,
                                parent: t.parent,
                            });
                            modified.insert(id);
                        }
                        (Mode::Merge, Some(bp)) if bp == t.parent => {}
                        _ => p.conflicts.push(Conflict {
                            kind: Kind::Value,
                            id,
                            name: label(id),
                            key: None,
                            ours: parent_value(o.parent),
                            theirs: parent_value(t.parent),
                            text: format!("{}: moved on both sides", label(id)),
                        }),
                    }
                }
            }
        }
    }
    // Parents before children, children before parents.
    inserts.sort_by_key(|o| depth(&theirs, doc, o.id));
    removes.sort_by_key(|id| std::cmp::Reverse(depth(&ours, doc, *id)));
    let inserted: Vec<ObjectId> = inserts.iter().map(|o| o.id).collect();
    p.removed = removes.iter().map(|id| label(*id)).collect();
    p.modified = modified.iter().map(|id| label(*id)).collect();
    let mut all: Vec<Change> = inserts.into_iter().map(Change::Insert).collect();
    all.append(&mut p.changes);
    all.extend(removes.iter().map(|id| Change::Remove(*id)));
    p.changes = all;
    let mut work = doc.clone();
    apply_raw(&mut work, p.changes.clone());
    // A component its class brought goes with the class, unless it is brought still.
    for id in orphaned(doc, &work, &removes) {
        if work.get(id).is_some() {
            p.removed.push(label(id));
            let cs = cc::remove_instance(&work, id);
            apply_raw(&mut work, cs.clone());
            p.changes.extend(cs);
        }
    }
    p.added = inserted
        .iter()
        .map(|id| cm::absolute_name(&work, *id))
        .collect();
    p.conflicts.extend(relational(doc, &work, &removes));
    // ECM-030: attributes are decided before the classes they belong to, and what has to be
    // mended in the model comes last.
    p.conflicts.sort_by_cached_key(|c| {
        let class = doc
            .get(c.id)
            .is_some_and(|o| [cc::CLASS_CLASS, cm::ASSEMBLY_CLASS].contains(&o.class.as_str()));
        (c.kind == Kind::Relational, class, c.name.clone())
    });
    Ok(p)
}

/// The project components of the classes `removed` that stand where a class brought them and
/// does not bring them in the planned model `work` any more.
fn orphaned(doc: &Document, work: &Document, removed: &[ObjectId]) -> Vec<ObjectId> {
    let gone: BTreeSet<String> = removed
        .iter()
        .filter(|id| doc.get(**id).is_some_and(|o| o.class == cc::CLASS_CLASS))
        .map(|id| cm::absolute_name(doc, *id))
        .collect();
    // Whether the class of the component `i` stands in installs it, in model `d`.
    let brought = |d: &Document, i: &Object| {
        i.parent
            .and_then(|p| d.get(p))
            .and_then(|p| cc::class_named(d, p.text(cc::OF_KEY)))
            .is_some_and(|c| {
                cc::installed(d, c)
                    .iter()
                    .any(|x| cm::name(x) == cm::name(i) && x.text(cc::OF_KEY) == i.text(cc::OF_KEY))
            })
    };
    work.of_class(cc::INSTANCE_CLASS)
        .filter(|i| gone.contains(i.text(cc::OF_KEY)))
        .filter(|i| brought(doc, i) && !brought(work, i))
        .map(|i| i.id)
        .collect()
}

/// The relational conflicts the planned model `work` would have (ECM-030): classes removed
/// while project components of them remain, and two objects of one kind and name under one
/// parent.
fn relational(doc: &Document, work: &Document, removed: &[ObjectId]) -> Vec<Conflict> {
    let mut out = Vec::new();
    for id in removed {
        let Some(c) = doc.get(*id).filter(|o| o.class == cc::CLASS_CLASS) else {
            continue;
        };
        let name = cm::absolute_name(doc, c.id);
        if work
            .of_class(cc::INSTANCE_CLASS)
            .any(|i| i.text(cc::OF_KEY) == name)
        {
            out.push(Conflict {
                kind: Kind::Relational,
                id: *id,
                name: name.clone(),
                key: None,
                ours: None,
                theirs: None,
                text: format!("{name} cannot be deleted while project components of it exist"),
            });
        }
    }
    let mut seen: HashMap<(Option<ObjectId>, &str, &str), ObjectId> = HashMap::new();
    for o in work.iter() {
        let n = cm::name(o);
        if n.is_empty() || !o.class.starts_with("config_") || o.class == cc::VALUE_CLASS {
            continue;
        }
        if let Some(first) = seen.insert((o.parent, o.class.as_str(), n), o.id) {
            let name = cm::absolute_name(work, o.id);
            out.push(Conflict {
                kind: Kind::Relational,
                id: o.id,
                name: name.clone(),
                key: None,
                ours: None,
                theirs: None,
                text: format!(
                    "{name}: two different objects of this name ({first} and {})",
                    o.id
                ),
            });
        }
    }
    out
}

/// The changes of `plan` with its value conflicts resolved by `resolutions`, one per
/// conflict in order (ECM-030); refused while a relational conflict remains.
pub fn resolve(plan: &Plan, resolutions: &[Resolution]) -> Result<Vec<Change>, String> {
    if let Some(c) = plan.conflicts.iter().find(|c| c.kind == Kind::Relational) {
        return Err(format!("{}; fix the model and import again", c.text));
    }
    if resolutions.len() != plan.conflicts.len() {
        return Err(format!(
            "{} conflict(s) need a decision",
            plan.conflicts.len()
        ));
    }
    let mut out = plan.changes.clone();
    for (c, r) in plan.conflicts.iter().zip(resolutions) {
        let value = match r {
            Resolution::Internal => continue,
            Resolution::Source => c.theirs.clone(),
            Resolution::Manual(v) => v.clone(),
        };
        out.push(match &c.key {
            Some(k) => set(c.id, k, value),
            None => Change::SetParent {
                id: c.id,
                parent: value
                    .as_ref()
                    .and_then(Value::as_text)
                    .and_then(ObjectId::parse),
            },
        });
    }
    Ok(out)
}

/// What a reference comparison marks (ECT-009).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Difference {
    /// In the reference, missing in the model (a plus).
    Missing,
    /// In the model, not in the reference (a minus).
    Surplus,
    /// In both, different: an action is needed (the double arrow).
    Differs,
}

/// Compares model `doc` with reference solution `reference` (ECT-009): the assemblies
/// `chosen` (by name; empty: all of the reference) imported in Add mode, as the tutorial's
/// synchronisation view shows them. Each difference with the object's absolute name and, for
/// one that differs, what differs; sorted.
pub fn compare(
    doc: &Document,
    reference: &Exchange,
    chosen: &[String],
) -> Result<Vec<(Difference, String, String)>, String> {
    let p = plan(doc, reference, chosen, Mode::Add, None)?;
    let mut out: Vec<(Difference, String, String)> = p
        .added
        .iter()
        .map(|n| (Difference::Missing, n.clone(), String::new()))
        .chain(
            p.conflicts
                .iter()
                .map(|c| (Difference::Differs, c.name.clone(), c.text.clone())),
        )
        .collect();
    let names = if chosen.is_empty() {
        reference.assemblies.clone()
    } else {
        chosen.to_vec()
    };
    let known = onto(doc, reference).objects;
    for n in &names {
        if let Some(a) = assembly_named(doc, n) {
            let mut mine = BTreeMap::new();
            subtree(doc, a.id, &mut mine);
            for id in mine.keys().filter(|id| !known.contains_key(id)) {
                out.push((
                    Difference::Surplus,
                    cm::absolute_name(doc, *id),
                    String::new(),
                ));
            }
        }
    }
    out.sort();
    out.dedup();
    Ok(out)
}

/// Whether two models hold the same information (ECA-069): their exports are equal.
pub fn same_model(a: &Document, b: &Document) -> bool {
    Exchange::all(a).to_text() == Exchange::all(b).to_text()
}

/// A publication to the shared common model (ECM-031): one line of its history file.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Publication {
    /// Seconds since the Unix epoch.
    pub at: u64,
    pub user: String,
    pub comment: String,
    pub assemblies: Vec<String>,
}

/// The history file's entries, oldest first; unreadable lines are skipped.
pub fn history(text: &str) -> Vec<Publication> {
    text.lines()
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect()
}

/// Publication `p` as a line of the history file.
pub fn history_line(p: &Publication) -> String {
    format!(
        "{}\n",
        serde_json::to_string(p).expect("a publication serializes")
    )
}

/// What a merge of whole models has to take over besides the assemblies (ADR-0289): the
/// model's variables, users and rules. An object or property only `theirs` changed since `base`
/// is taken; where both did, `ours` stays, and its name is returned.
pub fn merge_rest(
    base: &Document,
    ours: &Document,
    theirs: &Document,
) -> (Vec<Change>, Vec<String>) {
    // Copies of one file: the same objects have the same ids.
    let outside = |doc: &Document| -> BTreeMap<ObjectId, Object> {
        doc.iter()
            .filter(|o| cm::assembly_of(doc, o.id).is_none())
            .map(|o| (o.id, o.clone()))
            .collect()
    };
    let (b, o, t) = (outside(base), outside(ours), outside(theirs));
    let (mut changes, mut kept) = (Vec::new(), Vec::new());
    // Parents first, so an inserted object finds its owner.
    let mut ids: Vec<&ObjectId> = t.keys().collect();
    let depth = |id: ObjectId| {
        std::iter::successors(Some(id), |x| theirs.get(*x).and_then(|o| o.parent)).count()
    };
    ids.sort_by_key(|id| (depth(**id), **id));
    for id in ids {
        let new = &t[id];
        match (b.get(id), o.get(id)) {
            // Ours removed it; so it stays removed.
            (Some(_), None) => {}
            (None, None) => changes.push(Change::Insert(new.clone())),
            (old, Some(mine)) => {
                let mut keys: Vec<(String, u16)> = [Some(new), old, Some(mine)]
                    .into_iter()
                    .flatten()
                    .flat_map(|x| x.props.iter().map(|(k, i, _)| (k.to_string(), i)))
                    .collect();
                keys.sort();
                keys.dedup();
                for (k, i) in keys {
                    let at = |x: Option<&Object>| x.and_then(|x| x.props.get(&k, i)).cloned();
                    let (was, now, own) = (at(old), at(Some(new)), at(Some(mine)));
                    if now == was || now == own {
                        continue;
                    }
                    if own == was {
                        changes.push(Change::SetProp {
                            id: *id,
                            key: k.clone(),
                            slot: i,
                            value: now,
                        });
                    } else {
                        kept.push(format!("{} {k}", cm::name(mine)).trim().to_string());
                    }
                }
            }
        }
    }
    for id in b.keys().filter(|id| !t.contains_key(id)) {
        if o.get(id) == b.get(id) {
            changes.push(Change::Remove(*id));
        } else if let Some(mine) = o.get(id) {
            kept.push(cm::name(mine).to_string());
        }
    }
    (changes, kept)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config_model::AssemblyKind;

    fn model() -> (Document, ObjectId) {
        let mut doc = Document::new();
        doc.insert(cm::new_model());
        let (lib, cs) =
            cm::add_assembly(&doc, AssemblyKind::Library, "L", &["Base".into()]).unwrap();
        apply_raw(&mut doc, cs);
        (doc, lib)
    }

    fn class(doc: &mut Document, lib: ObjectId, name: &str) -> ObjectId {
        let (id, c) = cc::add_class(doc, lib, name, cc::MECHATRONIC, &[]).unwrap();
        apply_raw(doc, vec![c]);
        id
    }

    fn comment(doc: &mut Document, id: ObjectId, text: &str) {
        apply_raw(
            doc,
            vec![Change::set(id, cm::COMMENT_KEY, Value::Text(text.into()))],
        );
    }

    /// A second model file holding `x` imported into an empty model.
    fn copy_of(x: &Exchange) -> Document {
        let mut d = Document::new();
        d.insert(cm::new_model());
        let p = plan(&d, x, &[], Mode::Add, None).unwrap();
        apply_raw(&mut d, resolve(&p, &[]).unwrap());
        d
    }

    #[test]
    fn what_lies_outside_the_assemblies_is_merged_by_property() {
        // ADR-0289.
        let mut base = Document::new();
        let root = base_root(&mut base);
        let set = |d: &mut Document, k: &str, v: &str| {
            crate::command::apply_raw(d, vec![Change::set(root, k, Value::Text(v.into()))]);
        };
        set(&mut base, "a", "1");
        set(&mut base, "b", "1");
        let user = |d: &mut Document, n: &str| {
            let mut o = Object::new("config_user");
            o.parent = Some(root);
            o.props.insert_raw(cm::NAME_KEY, 0, Value::Text(n.into()));
            let id = o.id;
            crate::command::apply_raw(d, vec![Change::Insert(o)]);
            id
        };
        let gone = user(&mut base, "Old");
        let (mut ours, mut theirs) = (base.clone(), base.clone());
        set(&mut ours, "a", "ours");
        set(&mut theirs, "a", "theirs");
        set(&mut theirs, "b", "theirs");
        let new = user(&mut theirs, "New");
        crate::command::apply_raw(&mut theirs, vec![Change::Remove(gone)]);
        let (cs, kept) = merge_rest(&base, &ours, &theirs);
        crate::command::apply_raw(&mut ours, cs);
        let r = ours.get(root).unwrap();
        assert_eq!((r.text("a"), r.text("b")), ("ours", "theirs"));
        assert_eq!(kept, ["a"]);
        assert!(ours.get(new).is_some() && ours.get(gone).is_none());
        // Once more changes nothing.
        assert!(merge_rest(&base, &ours, &theirs).0.is_empty());
    }

    fn base_root(d: &mut Document) -> ObjectId {
        let r = cm::new_model();
        let id = r.id;
        d.insert(r);
        id
    }

    #[test]
    fn a_reference_solution_marks_missing_surplus_and_differing_objects() {
        // ECT-009 AC (T11.63): importing a reference library into an unmodified copy shows
        // no differences; a deleted component shows a plus entry.
        let (mut doc, lib) = model();
        let motor = class(&mut doc, lib, "Motor");
        class(&mut doc, lib, "Valve");
        let reference = Exchange::of(&doc, &["L".into()]).unwrap();
        let mut copy = copy_of(&reference);
        assert_eq!(compare(&copy, &reference, &["L".into()]), Ok(Vec::new()));
        let valve = cc::class_named(&copy, "L.Valve").unwrap().id;
        let cs = crate::command::remove_subtree(&copy, valve);
        apply_raw(&mut copy, cs);
        let d = compare(&copy, &reference, &[]).unwrap();
        assert_eq!(
            d,
            [(Difference::Missing, "L.Valve".to_string(), String::new())]
        );
        // A component the student added is a minus; a changed one needs an action.
        let copy_lib = assembly_named(&copy, "L").unwrap().id;
        class(&mut copy, copy_lib, "Extra");
        comment(&mut copy, motor, "changed");
        let kinds: Vec<(Difference, String)> = compare(&copy, &reference, &[])
            .unwrap()
            .into_iter()
            .map(|(k, n, _)| (k, n))
            .collect();
        assert_eq!(
            kinds,
            [
                (Difference::Missing, "L.Valve".to_string()),
                (Difference::Surplus, "L.Extra".to_string()),
                (Difference::Differs, "L.Motor".to_string()),
            ]
        );
    }

    #[test]
    fn an_exported_and_reimported_model_compares_equal() {
        // ECA-069 AC; the text round-trips and is sorted one object per line.
        let (mut doc, lib) = model();
        let m = class(&mut doc, lib, "Motor");
        comment(&mut doc, m, "a 'quoted'\nline");
        let (_, c) = cc::add_parameter(&doc, m, "Power", "Real", "", "=1.5 * 2").unwrap();
        apply_raw(&mut doc, vec![c]);
        let (p, cs) = cm::add_assembly(&doc, AssemblyKind::Project, "P", &["L".into()]).unwrap();
        apply_raw(&mut doc, cs);
        let x = Exchange::all(&doc);
        let text = x.to_text();
        assert_eq!(Exchange::parse(&text).unwrap(), x);
        let objects = x.objects.len();
        assert_eq!(text.lines().count(), objects + 2, "{text}");
        let other = copy_of(&Exchange::parse(&text).unwrap());
        assert!(same_model(&doc, &other));
        assert!(cm::mechatronic_root_of(&other, p).is_some());
        // A project exported alone brings the libraries it imports.
        let only = Exchange::of(&doc, &["P".into()]).unwrap();
        assert_eq!(only.assemblies, ["L", "P"]);
        assert!(Exchange::parse("{}").is_err());
    }

    #[test]
    fn concurrent_comment_edits_conflict_and_either_value_resolves() {
        // ECM-031 / ECM-030 AC: two users change one comment.
        let (mut doc, lib) = model();
        let m = class(&mut doc, lib, "Motor");
        let base = Exchange::all(&doc);
        let mut theirs = copy_of(&base);
        comment(&mut doc, m, "ours");
        comment(&mut theirs, m, "theirs");
        let incoming = Exchange::all(&theirs);
        for mode in [Mode::Add, Mode::Merge] {
            let p = plan(&doc, &incoming, &[], mode, Some(&base)).unwrap();
            assert_eq!(p.conflicts.len(), 1, "{mode:?}");
            assert_eq!(p.conflicts[0].kind, Kind::Value);
            assert_eq!(p.conflicts[0].ours, Some(Value::Text("ours".into())));
            assert!(resolve(&p, &[]).is_err(), "undecided");
            for (r, want) in [
                (Resolution::Source, "theirs"),
                (Resolution::Internal, "ours"),
                (Resolution::Manual(Some(Value::Text("both".into()))), "both"),
            ] {
                let mut d = doc.clone();
                apply_raw(&mut d, resolve(&p, &[r]).unwrap());
                assert_eq!(d.get(m).unwrap().text(cm::COMMENT_KEY), want);
            }
        }
        // Overwrite replaces without asking.
        let p = plan(&doc, &incoming, &[], Mode::Overwrite, None).unwrap();
        assert!(p.conflicts.is_empty());
        let mut d = doc.clone();
        apply_raw(&mut d, resolve(&p, &[]).unwrap());
        assert_eq!(d.get(m).unwrap().text(cm::COMMENT_KEY), "theirs");
    }

    #[test]
    fn two_sites_changing_different_components_keep_both_changes() {
        // ECC-022 AC.
        let (mut a, lib) = model();
        let m = class(&mut a, lib, "Motor");
        let g = class(&mut a, lib, "Gripper");
        let base = Exchange::all(&a);
        let mut b = copy_of(&base);
        comment(&mut a, m, "site A");
        comment(&mut b, g, "site B");
        // Site B also adds a class and deletes nothing; site A deletes nothing.
        let new = class(&mut b, lib, "Feeder");
        let p = plan(&a, &Exchange::all(&b), &[], Mode::Merge, Some(&base)).unwrap();
        assert!(p.conflicts.is_empty(), "{:?}", p.conflicts);
        assert_eq!(p.added, ["L.Feeder"]);
        assert_eq!(p.modified, ["L.Gripper"]);
        apply_raw(&mut a, resolve(&p, &[]).unwrap());
        assert_eq!(a.get(m).unwrap().text(cm::COMMENT_KEY), "site A");
        assert_eq!(a.get(g).unwrap().text(cm::COMMENT_KEY), "site B");
        assert!(a.get(new).is_some());
    }

    #[test]
    fn deletions_follow_the_base_and_relational_conflicts_block() {
        let (mut ours, lib) = model();
        let m = class(&mut ours, lib, "Motor");
        let g = class(&mut ours, lib, "Gripper");
        apply_raw(&mut ours, cc::set_levels(g, &[], true));
        let base = Exchange::all(&ours);
        // The source deleted Motor: deleted here too; Add mode cannot tell and keeps it.
        let mut theirs = copy_of(&base);
        apply_raw(&mut theirs, vec![Change::Remove(m)]);
        let incoming = Exchange::all(&theirs);
        let p = plan(&ours, &incoming, &[], Mode::Merge, Some(&base)).unwrap();
        assert_eq!(p.removed, ["L.Motor"]);
        assert!(
            plan(&ours, &incoming, &[], Mode::Add, None)
                .unwrap()
                .removed
                .is_empty()
        );
        // A local deletion stays deleted.
        let mut local = ours.clone();
        apply_raw(&mut local, vec![Change::Remove(g)]);
        let p = plan(&local, &Exchange::all(&ours), &[], Mode::Merge, Some(&base)).unwrap();
        assert!(p.changes.is_empty() && p.conflicts.is_empty(), "{p:?}");
        // The source deletes Gripper while a project here uses it: a relational conflict.
        let (pr, cs) = cm::add_assembly(&ours, AssemblyKind::Project, "P", &["L".into()]).unwrap();
        apply_raw(&mut ours, cs);
        let root = cm::mechatronic_root_of(&ours, pr).unwrap();
        let (_, cs) = cc::instantiate(&ours, root, "L.Gripper", "G1", None).unwrap();
        apply_raw(&mut ours, cs);
        let mut theirs = copy_of(&base);
        apply_raw(&mut theirs, vec![Change::Remove(g)]);
        let p = plan(
            &ours,
            &Exchange::all(&theirs),
            &["L".into()],
            Mode::Merge,
            Some(&base),
        )
        .unwrap();
        assert!(p.conflicts.iter().any(|c| c.kind == Kind::Relational));
        assert!(resolve(&p, &[]).is_err());
        // Same name, different object: relational.
        let mut twin = copy_of(&base);
        class(&mut twin, lib, "Twin");
        class(&mut ours, lib, "Twin");
        let p = plan(&ours, &Exchange::all(&twin), &["L".into()], Mode::Add, None).unwrap();
        assert!(
            p.conflicts
                .iter()
                .any(|c| c.text.contains("two different objects"))
        );
        assert!(
            plan(&ours, &incoming, &[], Mode::Merge, None).is_err(),
            "needs a base"
        );
    }

    #[test]
    fn the_history_reads_back() {
        let p = Publication {
            at: 7,
            user: "ann".into(),
            comment: "Gripper added".into(),
            assemblies: vec!["L".into()],
        };
        let text = format!("{}garbage\n{}", history_line(&p), history_line(&p));
        assert_eq!(history(&text), [p.clone(), p]);
    }

    #[test]
    fn units_left_out_are_neither_written_nor_deleted() {
        // ECA-069: sub-units excluded.
        let (mut doc, lib) = model();
        let (unit, cs) = cm::add_unit(&doc, lib, "Own", "").unwrap();
        apply_raw(&mut doc, cs);
        class(&mut doc, lib, "Motor");
        let secret = class(&mut doc, unit, "Secret");
        let x = Exchange::all(&doc)
            .without(&doc, &["L.Own".into()])
            .unwrap();
        let x = Exchange::parse(&x.to_text()).unwrap();
        assert_eq!(x.excluded, ["L.Own"]);
        assert!(!x.objects.contains_key(&unit) && !x.objects.contains_key(&secret));
        let p = plan(&doc, &x, &[], Mode::Overwrite, None).unwrap();
        assert_eq!(p, Plan::default(), "nothing differs");
        assert!(
            Exchange::all(&doc)
                .without(&doc, &["L.Gone".into()])
                .is_err()
        );
    }

    #[test]
    fn components_a_class_brought_go_with_a_deleted_class() {
        // ECM-030: deleting a class whose components a class installed, and one put by hand.
        let (mut doc, lib) = model();
        let line = class(&mut doc, lib, "Line");
        let motor = class(&mut doc, lib, "Motor");
        apply_raw(&mut doc, cc::set_levels(line, &["Motor".into()], true));
        let (inst, c) = cc::add_installed(&doc, line, "M1", "L.Motor").unwrap();
        apply_raw(&mut doc, vec![c]);
        let (p, cs) = cm::add_assembly(&doc, AssemblyKind::Project, "P", &["L".into()]).unwrap();
        apply_raw(&mut doc, cs);
        let root = cm::mechatronic_root_of(&doc, p).unwrap();
        let (top, cs) = cc::instantiate(&doc, root, "L.Line", "Line", None).unwrap();
        apply_raw(&mut doc, cs);
        let base = Exchange::all(&doc);
        let mut theirs = copy_of(&base);
        apply_raw(&mut theirs, vec![Change::Remove(inst)]);
        let cs = crate::command::remove_subtree(&theirs, motor);
        apply_raw(&mut theirs, cs);
        let incoming = Exchange::all(&theirs);
        let merge =
            |doc: &Document| plan(doc, &incoming, &["L".into()], Mode::Merge, Some(&base)).unwrap();
        let p = merge(&doc);
        assert_eq!(p.conflicts, []);
        assert!(
            p.removed.contains(&"P.Line.M1".to_string()),
            "{:?}",
            p.removed
        );
        let mut merged = doc.clone();
        apply_raw(&mut merged, p.changes);
        assert!(merged.children(top).all(|o| cm::name(o) != "M1"));
        // One more, put there by hand: the deletion has to be thought over.
        let (_, cs) = cc::instantiate(&doc, top, "L.Motor", "Spare", None).unwrap();
        apply_raw(&mut doc, cs);
        let p = merge(&doc);
        assert_eq!(p.conflicts.len(), 1);
        assert_eq!(p.conflicts[0].kind, Kind::Relational);
        assert!(p.removed.contains(&"P.Line.M1".to_string()));
    }
}
