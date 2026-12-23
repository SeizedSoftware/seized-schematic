//! Segment templates, pipe classes and substances (T7.32, ADR-0113; spec PRE-030…032).
//!
//! One class holds all three kinds: a template has a unique name, a description, values
//! and part rows; a segment template also names its segment definition and its subordinate
//! templates. A segment assigned a template records which values the template filled, so
//! removing or updating the assignment never touches what was entered by hand.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::command::Change;
use crate::object::{Document, Object, ObjectId};
use crate::part_reference as pr;
use crate::segments as sg;
use crate::value::Value;

pub const CLASS: &str = "segment_template";
pub const NAME_KEY: &str = "segment_template.name";
pub const DESCRIPTION_KEY: &str = "segment_template.description";
pub const KIND_KEY: &str = "segment_template.kind";
/// The template's values, a JSON map from segment property key to value.
pub const VALUES_KEY: &str = "segment_template.values";
/// The names of the subordinate templates, a JSON list in generation order.
pub const CHILDREN_KEY: &str = "segment_template.children";

/// A segment's template, by name (catalog property).
pub const SEGMENT_KEY: &str = "segment_template";
/// The keys the template filled at a segment, a JSON list.
pub const FILLED_KEY: &str = "segment_template.filled";
/// Whether a segment's parts came from its template.
pub const PARTS_FILLED_KEY: &str = "segment_template.parts";

/// An object's pipe class and substance, by template name (catalog properties).
pub const PIPE_CLASS_KEY: &str = "pipe_class";
pub const SUBSTANCE_KEY: &str = "substance";

/// The pipe class values (PRE-032).
pub const NOMINAL_PRESSURE_KEY: &str = "pipe_class.nominal_pressure_level";
pub const MATERIAL_KEY: &str = "pipe_class.material";
pub const STANDARD_KEY: &str = "pipe_class.standard";

/// The automatic generation code of segments made from templates (PRE-030).
pub const AUTO_TEMPLATE: i64 = 3;

/// What a template is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Kind {
    Segment,
    PipeClass,
    Substance,
}

impl Kind {
    pub const ALL: [Kind; 3] = [Kind::Segment, Kind::PipeClass, Kind::Substance];

    pub fn key(self) -> &'static str {
        match self {
            Kind::Segment => "segment",
            Kind::PipeClass => "pipe_class",
            Kind::Substance => "substance",
        }
    }

    pub fn from_key(k: &str) -> Kind {
        Kind::ALL
            .into_iter()
            .find(|x| x.key() == k)
            .unwrap_or(Kind::Segment)
    }

    pub fn label(self) -> &'static str {
        match self {
            Kind::Segment => "Segment template",
            Kind::PipeClass => "Pipe class",
            Kind::Substance => "Substance",
        }
    }

    /// The segment property that names a template of this kind at objects.
    fn reference_key(self) -> &'static str {
        match self {
            Kind::Segment => SEGMENT_KEY,
            Kind::PipeClass => PIPE_CLASS_KEY,
            Kind::Substance => SUBSTANCE_KEY,
        }
    }
}

/// A template as exchanged and edited.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Template {
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub kind: Kind,
    /// The segment definition (segment templates only).
    #[serde(default)]
    pub definition: String,
    #[serde(default)]
    pub values: BTreeMap<String, Value>,
    /// Part number and variant per row.
    #[serde(default)]
    pub parts: Vec<(String, String)>,
    #[serde(default)]
    pub children: Vec<String>,
}

/// Keys a template never carries: what identifies a segment, links it, or protects it.
pub fn templatable(key: &str) -> bool {
    ![
        sg::DESIGNATION_KEY,
        sg::DEFINITION_KEY,
        SEGMENT_KEY,
        FILLED_KEY,
        PARTS_FILLED_KEY,
        crate::segment_import::AUTO_KEY,
        crate::segment_graphics::SOURCE_KEY,
        crate::segment_graphics::TARGET_KEY,
    ]
    .contains(&key)
        && !key.starts_with("change_protection")
        && key != crate::protection::DEVICE_KEY
}

fn json<T: for<'de> Deserialize<'de> + Default>(o: &Object, key: &str) -> T {
    serde_json::from_str(o.text(key)).unwrap_or_default()
}

fn json_value<T: Serialize>(v: &T) -> Value {
    Value::Text(serde_json::to_string(v).expect("template data serializes"))
}

pub fn kind(o: &Object) -> Kind {
    Kind::from_key(o.text(KIND_KEY))
}

pub fn values(o: &Object) -> BTreeMap<String, Value> {
    json(o, VALUES_KEY)
}

pub fn children_names(o: &Object) -> Vec<String> {
    json(o, CHILDREN_KEY)
}

/// The template `o` as data.
pub fn read(doc: &Document, o: &Object) -> Template {
    Template {
        name: o.text(NAME_KEY).to_string(),
        description: o.text(DESCRIPTION_KEY).to_string(),
        kind: kind(o),
        definition: o.text(sg::DEFINITION_KEY).to_string(),
        values: values(o),
        parts: crate::planning::parts(doc, o),
        children: children_names(o),
    }
}

/// All templates, by name.
pub fn templates(doc: &Document) -> Vec<&Object> {
    let mut v: Vec<&Object> = doc.of_class(CLASS).collect();
    v.sort_by(|a, b| {
        crate::page::NaturalKey::new(a.text(NAME_KEY))
            .cmp(&crate::page::NaturalKey::new(b.text(NAME_KEY)))
    });
    v
}

/// The template named `name`.
pub fn find<'a>(doc: &'a Document, name: &str) -> Option<&'a Object> {
    doc.of_class(CLASS).find(|o| o.text(NAME_KEY) == name)
}

/// The template of `kind` named `name`.
pub fn find_kind<'a>(doc: &'a Document, kind_: Kind, name: &str) -> Option<&'a Object> {
    find(doc, name).filter(|o| kind(o) == kind_)
}

fn check(doc: &Document, t: &Template, except: Option<ObjectId>) -> Result<(), String> {
    let name = t.name.trim();
    if name.is_empty() {
        return Err("A template needs a name".into());
    }
    if find(doc, name).is_some_and(|o| Some(o.id) != except) {
        return Err(format!("A template named {name} exists already"));
    }
    match t.kind {
        Kind::Segment => {
            if sg::definition(doc, &t.definition).is_none() {
                return Err(format!(
                    "Segment definition {} does not exist",
                    t.definition
                ));
            }
            for c in &t.children {
                if c == name {
                    return Err("A template cannot be its own subordinate template".into());
                }
                let Some(child) = find_kind(doc, Kind::Segment, c) else {
                    return Err(format!("Segment template {c} does not exist"));
                };
                if reaches(doc, child, name) {
                    return Err(format!("Segment template {c} already contains {name}"));
                }
            }
        }
        Kind::Substance if !t.parts.is_empty() => {
            return Err("A substance holds no parts".into());
        }
        _ => {}
    }
    if let Some(k) = t.values.keys().find(|k| !templatable(k)) {
        return Err(format!("A template cannot preset {k}"));
    }
    Ok(())
}

/// Whether template `o` contains `name` among its subordinate templates, at any depth.
fn reaches(doc: &Document, o: &Object, name: &str) -> bool {
    let mut todo = children_names(o);
    let mut seen: Vec<String> = Vec::new();
    while let Some(n) = todo.pop() {
        if n == name {
            return true;
        }
        if seen.contains(&n) {
            continue;
        }
        if let Some(c) = find(doc, &n) {
            todo.extend(children_names(c));
        }
        seen.push(n);
    }
    false
}

fn part_rows(parts: &[(String, String)]) -> Vec<pr::Row> {
    parts.iter().map(|(n, v)| pr::Row::new(n, v)).collect()
}

fn fill(o: &mut Object, t: &Template) {
    o.props
        .insert_raw(NAME_KEY, 0, Value::Text(t.name.trim().into()));
    o.props
        .insert_raw(DESCRIPTION_KEY, 0, Value::Text(t.description.clone()));
    o.props
        .insert_raw(KIND_KEY, 0, Value::Text(t.kind.key().into()));
    if t.kind == Kind::Segment {
        o.props
            .insert_raw(sg::DEFINITION_KEY, 0, Value::Text(t.definition.clone()));
        o.props.insert_raw(CHILDREN_KEY, 0, json_value(&t.children));
    }
    o.props.insert_raw(VALUES_KEY, 0, json_value(&t.values));
}

/// The changes creating template `t` below the project root `root` (PRE-031, PRE-032).
pub fn create(
    doc: &Document,
    root: ObjectId,
    t: &Template,
) -> Result<(ObjectId, Vec<Change>), String> {
    check(doc, t, None)?;
    let mut o = Object::new(CLASS);
    o.parent = Some(root);
    fill(&mut o, t);
    let id = o.id;
    let mut out = vec![Change::Insert(o)];
    out.extend(pr::new_references(id, &part_rows(&t.parts))?);
    Ok((id, out))
}

/// The changes making template `id` hold `t`; a new name is carried to every reference
/// (PRE-031 rename). The kind and, while used, the definition stay.
pub fn update(doc: &Document, id: ObjectId, t: &Template) -> Result<Vec<Change>, String> {
    let o = doc
        .get(id)
        .filter(|o| o.class == CLASS)
        .ok_or("No such template")?;
    let old = read(doc, o);
    if t.kind != old.kind {
        return Err("A template's kind cannot change".into());
    }
    if t.definition != old.definition && !users(doc, o).is_empty() {
        return Err("A used template keeps its segment definition".into());
    }
    check(doc, t, Some(id))?;
    let mut scratch = Object::new(CLASS);
    fill(&mut scratch, t);
    let mut out: Vec<Change> = scratch
        .props
        .iter()
        .filter(|(k, slot, v)| o.props.get(k, *slot) != Some(*v))
        .map(|(k, slot, v)| Change::SetProp {
            id,
            key: k.to_string(),
            slot,
            value: Some(v.clone()),
        })
        .collect();
    if t.parts != old.parts {
        out.extend(pr::references(doc, id).iter().map(|r| Change::Remove(r.id)));
        out.extend(pr::new_references(id, &part_rows(&t.parts))?);
    }
    let name = t.name.trim();
    if name != old.name {
        out.extend(renamed(doc, &old.name, name, old.kind));
    }
    Ok(out)
}

/// The changes carrying a template's rename from `old` to `new` to every reference.
fn renamed(doc: &Document, old: &str, new: &str, k: Kind) -> Vec<Change> {
    let key = k.reference_key();
    let mut out: Vec<Change> = doc
        .iter()
        .filter(|o| o.class != CLASS && o.text(key) == old)
        .map(|o| Change::set(o.id, key, Value::Text(new.into())))
        .collect();
    if k == Kind::Segment {
        for t in doc.of_class(CLASS) {
            let list = children_names(t);
            if list.iter().any(|c| c == old) {
                let list: Vec<String> = list
                    .into_iter()
                    .map(|c| if c == old { new.to_string() } else { c })
                    .collect();
                out.push(Change::set(t.id, CHILDREN_KEY, json_value(&list)));
            }
        }
    }
    out
}

/// What uses template `o`: objects naming it, and templates listing it as subordinate.
pub fn users<'a>(doc: &'a Document, o: &Object) -> Vec<&'a Object> {
    let name = o.text(NAME_KEY);
    let key = kind(o).reference_key();
    doc.iter()
        .filter(|x| {
            if x.class == CLASS {
                x.id != o.id && children_names(x).iter().any(|c| c == name)
            } else {
                x.text(key) == name
            }
        })
        .collect()
}

/// The changes deleting templates `ids` (PRE-031): refused while one is used by anything
/// not deleted with it.
pub fn delete(doc: &Document, ids: &[ObjectId]) -> Result<Vec<Change>, String> {
    let mut out = Vec::new();
    for id in ids {
        let o = doc
            .get(*id)
            .filter(|o| o.class == CLASS)
            .ok_or("No such template")?;
        if users(doc, o).iter().any(|u| !ids.contains(&u.id)) {
            return Err(format!(
                "Template {} is used: it cannot be deleted",
                o.text(NAME_KEY)
            ));
        }
        out.extend(
            pr::references(doc, *id)
                .iter()
                .map(|r| Change::Remove(r.id)),
        );
        out.push(Change::Remove(*id));
    }
    Ok(out)
}

/// The first free name from `name` on, its trailing number incremented (PRE-031
/// duplicate, paste).
pub fn free_name(doc: &Document, name: &str) -> String {
    let mut n = if name.ends_with(|c: char| c.is_ascii_digit()) {
        sg::incremented(name)
    } else {
        format!("{name}1")
    };
    while find(doc, &n).is_some() {
        n = sg::incremented(&n);
    }
    n
}

/// The changes duplicating template `id` under a free name (PRE-031).
pub fn duplicate(
    doc: &Document,
    root: ObjectId,
    id: ObjectId,
) -> Result<(ObjectId, Vec<Change>), String> {
    let o = doc.get(id).ok_or("No such template")?;
    let mut t = read(doc, o);
    t.name = free_name(doc, &t.name);
    create(doc, root, &t)
}

/// A template from segment `seg` (PRE-030 drag to the navigator): its values and parts,
/// named `name`; subordinate segments make no subordinate templates.
pub fn from_segment(doc: &Document, seg: &Object, name: &str) -> Template {
    Template {
        name: name.into(),
        description: String::new(),
        kind: Kind::Segment,
        definition: seg.text(sg::DEFINITION_KEY).into(),
        values: seg
            .props
            .iter()
            .filter(|(k, slot, _)| *slot == 0 && templatable(k))
            .map(|(k, _, v)| (k.to_string(), v.clone()))
            .collect(),
        parts: crate::planning::parts(doc, seg),
        children: Vec::new(),
    }
}

/// The keys template `name` filled at segment `seg`.
pub fn filled(seg: &Object) -> Vec<String> {
    json(seg, FILLED_KEY)
}

fn parts_filled(seg: &Object) -> bool {
    matches!(seg.get(PARTS_FILLED_KEY), Some(Value::Bool(true)))
}

fn set_filled(id: ObjectId, keys: &[String], parts: bool) -> Vec<Change> {
    vec![
        Change::SetProp {
            id,
            key: FILLED_KEY.into(),
            slot: 0,
            value: (!keys.is_empty()).then(|| json_value(&keys)),
        },
        Change::SetProp {
            id,
            key: PARTS_FILLED_KEY.into(),
            slot: 0,
            value: parts.then_some(Value::Bool(true)),
        },
    ]
}

fn empty(v: Option<&Value>) -> bool {
    match v {
        None => true,
        Some(Value::Text(t)) => t.is_empty(),
        _ => false,
    }
}

fn segment_template<'a>(doc: &'a Document, seg: &Object) -> Option<&'a Object> {
    find_kind(doc, Kind::Segment, seg.text(SEGMENT_KEY))
}

fn check_segment<'a>(doc: &'a Document, seg: ObjectId, t: &Object) -> Result<&'a Object, String> {
    let s = doc
        .get(seg)
        .filter(|s| s.class == sg::CLASS)
        .ok_or("Select a segment")?;
    if kind(t) != Kind::Segment {
        return Err("Only segment templates are assigned to segments".into());
    }
    if s.text(sg::DEFINITION_KEY) != t.text(sg::DEFINITION_KEY) {
        return Err(format!(
            "Template {} is for segments of another definition",
            t.text(NAME_KEY)
        ));
    }
    if crate::protection::device(s) {
        return Err("The segment is device-protected".into());
    }
    Ok(s)
}

/// Assign (PRE-030): segment `seg` takes template `template`'s values where its own are
/// empty, and its parts when it has none; what it had stays. Only the template's own data:
/// its subordinate templates make no segments here.
pub fn assign(doc: &Document, seg: ObjectId, template: ObjectId) -> Result<Vec<Change>, String> {
    let t = doc.get(template).ok_or("No such template")?;
    let s = check_segment(doc, seg, t)?;
    let mut out = Vec::new();
    // A previous template's contributions go first.
    if segment_template(doc, s).is_some_and(|old| old.id != template) {
        let ch = unassign(doc, seg)?;
        let mut scratch = doc.clone();
        for c in &ch {
            crate::compress::apply_to(&mut scratch, c);
        }
        out.extend(ch);
        out.extend(assign(&scratch, seg, template)?);
        return Ok(out);
    }
    let mut keys = filled(s);
    for (k, v) in values(t) {
        if empty(s.get(&k)) {
            out.push(Change::set(seg, &k, v));
            if !keys.contains(&k) {
                keys.push(k);
            }
        }
    }
    let mut parts = parts_filled(s);
    let tparts = crate::planning::parts(doc, t);
    if pr::references(doc, seg).is_empty() && !tparts.is_empty() {
        out.extend(pr::new_references(seg, &part_rows(&tparts))?);
        parts = true;
    }
    out.push(Change::set(
        seg,
        SEGMENT_KEY,
        Value::Text(t.text(NAME_KEY).into()),
    ));
    out.extend(set_filled(seg, &keys, parts));
    Ok(out)
}

/// Remove the assignment (PRE-030): the values the template filled and nobody changed
/// since go, with its parts if they are still the template's; manual values stay.
pub fn unassign(doc: &Document, seg: ObjectId) -> Result<Vec<Change>, String> {
    let s = doc.get(seg).ok_or("No such segment")?;
    let Some(t) = segment_template(doc, s) else {
        return Ok(vec![Change::SetProp {
            id: seg,
            key: SEGMENT_KEY.into(),
            slot: 0,
            value: None,
        }]);
    };
    let tv = values(t);
    let mut out: Vec<Change> = filled(s)
        .into_iter()
        .filter(|k| tv.contains_key(k) && s.get(k) == tv.get(k))
        .map(|k| Change::SetProp {
            id: seg,
            key: k,
            slot: 0,
            value: None,
        })
        .collect();
    if parts_filled(s) && crate::planning::parts(doc, s) == crate::planning::parts(doc, t) {
        out.extend(
            pr::references(doc, seg)
                .iter()
                .map(|r| Change::Remove(r.id)),
        );
    }
    out.push(Change::SetProp {
        id: seg,
        key: SEGMENT_KEY.into(),
        slot: 0,
        value: None,
    });
    out.extend(set_filled(seg, &[], false));
    Ok(out)
}

/// Reset to segment template (PRE-030): every template value overwrites the segment's,
/// and the template's parts replace its parts when it has any.
pub fn reset(doc: &Document, seg: ObjectId) -> Result<Vec<Change>, String> {
    let s = doc.get(seg).ok_or("No such segment")?;
    let t = segment_template(doc, s).ok_or("The segment has no segment template")?;
    check_segment(doc, seg, t)?;
    let mut out = Vec::new();
    let mut keys = Vec::new();
    for (k, v) in values(t) {
        if s.get(&k) != Some(&v) {
            out.push(Change::set(seg, &k, v));
        }
        keys.push(k);
    }
    let tparts = crate::planning::parts(doc, t);
    let mut parts = parts_filled(s);
    if !tparts.is_empty() {
        if crate::planning::parts(doc, s) != tparts {
            out.extend(
                pr::references(doc, seg)
                    .iter()
                    .map(|r| Change::Remove(r.id)),
            );
            out.extend(pr::new_references(seg, &part_rows(&tparts))?);
        }
        parts = true;
    }
    out.extend(set_filled(seg, &keys, parts));
    Ok(out)
}

/// Update segments (PRE-031): every segment using template `template` takes its current
/// values where the template filled them or they are empty, and its parts where they came
/// from the template; manual values and parts stay.
pub fn update_segments(doc: &Document, template: ObjectId) -> Result<Vec<Change>, String> {
    let t = doc.get(template).ok_or("No such template")?;
    let name = t.text(NAME_KEY);
    let tv = values(t);
    let tparts = crate::planning::parts(doc, t);
    let mut out = Vec::new();
    for s in doc
        .of_class(sg::CLASS)
        .filter(|s| s.text(SEGMENT_KEY) == name)
    {
        if crate::protection::device(s) {
            continue;
        }
        let was = filled(s);
        let mut keys = Vec::new();
        for k in &was {
            match tv.get(k) {
                Some(v) => {
                    if s.get(k) != Some(v) {
                        out.push(Change::set(s.id, k, v.clone()));
                    }
                    keys.push(k.clone());
                }
                // The template no longer presets it.
                None => out.push(Change::SetProp {
                    id: s.id,
                    key: k.clone(),
                    slot: 0,
                    value: None,
                }),
            }
        }
        for (k, v) in &tv {
            if !keys.contains(k) && empty(s.get(k)) {
                out.push(Change::set(s.id, k, v.clone()));
                keys.push(k.clone());
            }
        }
        let own = crate::planning::parts(doc, s);
        let parts = if parts_filled(s) || own.is_empty() {
            if own != tparts {
                out.extend(
                    pr::references(doc, s.id)
                        .iter()
                        .map(|r| Change::Remove(r.id)),
                );
                out.extend(pr::new_references(s.id, &part_rows(&tparts))?);
            }
            !tparts.is_empty()
        } else {
            false
        };
        if keys != was || parts != parts_filled(s) {
            out.extend(set_filled(s.id, &keys, parts));
        }
    }
    Ok(out)
}

/// Whether segment `seg`'s value of `key` differs from its template's (PRE-030
/// highlighting): only for keys the template has a value for.
pub fn differs(doc: &Document, seg: &Object, key: &str) -> bool {
    segment_template(doc, seg)
        .and_then(|t| values(t).get(key).cloned())
        .is_some_and(|v| seg.get(key) != Some(&v))
}

/// The changes creating a segment from template `template` below `parent` designated
/// `designation` (PRE-030 drag into the tree): assigned, marked generated by template, and
/// one subordinate segment per subordinate template, recursively, in the template's order.
pub fn instantiate(
    doc: &Document,
    parent: ObjectId,
    template: ObjectId,
    designation: &str,
) -> Result<(ObjectId, Vec<Change>), String> {
    let mut scratch = doc.clone();
    let mut out = Vec::new();
    let id = instantiate_into(&mut scratch, parent, template, designation, &mut out, 0)?;
    Ok((id, out))
}

fn instantiate_into(
    scratch: &mut Document,
    parent: ObjectId,
    template: ObjectId,
    designation: &str,
    out: &mut Vec<Change>,
    depth: usize,
) -> Result<ObjectId, String> {
    // `check` refuses cycles; the bound only guards documents edited elsewhere.
    if depth > 32 {
        return Err("Subordinate templates nest too deep".into());
    }
    let t = scratch.get(template).ok_or("No such template")?.clone();
    let (id, ch) = sg::new_segment(scratch, parent, t.text(sg::DEFINITION_KEY), designation)?;
    let mut steps = vec![ch];
    steps.push(Change::set(
        id,
        crate::segment_import::AUTO_KEY,
        Value::Int(AUTO_TEMPLATE),
    ));
    for c in &steps {
        crate::compress::apply_to(scratch, c);
    }
    out.extend(steps);
    let ch = assign(scratch, id, template)?;
    for c in &ch {
        crate::compress::apply_to(scratch, c);
    }
    out.extend(ch);
    for name in children_names(&t) {
        let child = find_kind(scratch, Kind::Segment, &name)
            .ok_or_else(|| format!("Segment template {name} does not exist"))?
            .id;
        let designation = sg::new_counter(scratch, scratch.get(id).expect("just made"));
        instantiate_into(scratch, id, child, &designation, out, depth + 1)?;
    }
    Ok(id)
}

/// The parts object `o` may take under its pipe class (PRE-032), `None` when the class
/// holds no parts or `o` names none.
pub fn allowed_parts(doc: &Document, o: &Object) -> Option<Vec<(String, String)>> {
    let class = find_kind(doc, Kind::PipeClass, o.text(PIPE_CLASS_KEY).trim())?;
    let parts = crate::planning::parts(doc, class);
    (!parts.is_empty()).then_some(parts)
}

/// Objects naming a pipe class or substance no template of that kind has (PRE-032 check).
pub fn unknown_references(doc: &Document) -> Vec<(&Object, Kind, String)> {
    let mut out = Vec::new();
    for o in doc.iter().filter(|o| o.class != CLASS) {
        for k in [Kind::PipeClass, Kind::Substance] {
            let name = o.text(k.reference_key()).trim();
            if !name.is_empty() && find_kind(doc, k, name).is_none() {
                out.push((o, k, name.to_string()));
            }
        }
    }
    out.sort_by_key(|(o, _, _)| o.id);
    out
}

/// Parts at segments, functions and connections outside their pipe class (PRE-032 check):
/// the object and the part number.
pub fn parts_outside_class(doc: &Document) -> Vec<(&Object, String)> {
    let mut out = Vec::new();
    for o in doc.iter().filter(|o| o.class != CLASS) {
        let Some(allowed) = allowed_parts(doc, o) else {
            continue;
        };
        for r in pr::references(doc, o.id) {
            let key = (
                r.text(pr::NUMBER_KEY).to_string(),
                r.text(pr::VARIANT_KEY).to_string(),
            );
            if !allowed.contains(&key) {
                out.push((o, key.0));
            }
        }
    }
    out.sort_by_key(|(o, _)| o.id);
    out
}

/// Export (PRE-031): templates `ids` as a JSON document.
pub fn export(doc: &Document, ids: &[ObjectId]) -> String {
    let list: Vec<Template> = ids
        .iter()
        .filter_map(|id| doc.get(*id))
        .filter(|o| o.class == CLASS)
        .map(|o| read(doc, o))
        .collect();
    serde_json::to_string_pretty(&list).expect("templates serialize")
}

/// Import (PRE-031): the templates of `text` not yet in the project, segment templates
/// after the ones they list; existing names are kept, as with pre-planning macros.
pub fn import(doc: &Document, root: ObjectId, text: &str) -> Result<Vec<Change>, String> {
    let list: Vec<Template> =
        serde_json::from_str(text).map_err(|e| format!("Not a template file: {e}"))?;
    let mut scratch = doc.clone();
    let mut out = Vec::new();
    let mut todo: Vec<Template> = list
        .into_iter()
        .filter(|t| find(doc, &t.name).is_none())
        .collect();
    while !todo.is_empty() {
        let ready = todo
            .iter()
            .position(|t| t.children.iter().all(|c| find(&scratch, c).is_some()))
            .ok_or("A subordinate template is neither in the file nor in the project")?;
        let t = todo.remove(ready);
        let (_, ch) = create(&scratch, root, &t)?;
        for c in &ch {
            crate::compress::apply_to(&mut scratch, c);
        }
        out.extend(ch);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Session;
    use crate::props::{PropertyRegistry, class};

    // The catalogue gives segments no manufacturer of their own (it comes with their
    // parts): the technical facility stands in for "a manually set value".
    const MANUFACTURER: &str = "technical_facility";

    fn project() -> (Session, ObjectId) {
        let root = Object::new(class::PROJECT);
        let root_id = root.id;
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        s.commit_system("p", vec![Change::Insert(root)]).unwrap();
        let ch = sg::ensure_builtin(&s.doc, root_id);
        s.commit_system("defs", ch).unwrap();
        (s, root_id)
    }

    fn po_definition() -> String {
        sg::Basic::PlanningObject.builtin_name()
    }

    fn template(name: &str, values: &[(&str, &str)]) -> Template {
        Template {
            name: name.into(),
            description: String::new(),
            kind: Kind::Segment,
            definition: po_definition(),
            values: values
                .iter()
                .map(|(k, v)| (k.to_string(), Value::Text(v.to_string())))
                .collect(),
            parts: Vec::new(),
            children: Vec::new(),
        }
    }

    /// A structure segment below the root, as planning objects need one.
    fn area(s: &mut Session, root: ObjectId) -> ObjectId {
        let (id, ch) = sg::new_segment(
            &s.doc,
            root,
            &sg::Basic::StructureSegment.builtin_name(),
            "A1",
        )
        .unwrap();
        s.commit("area", vec![ch]).unwrap();
        id
    }

    fn segment(s: &mut Session, root: ObjectId, d: &str) -> ObjectId {
        let parent = area(s, root);
        let (id, ch) = sg::new_segment(&s.doc, parent, &po_definition(), d).unwrap();
        s.commit("seg", vec![ch]).unwrap();
        id
    }

    #[test]
    fn a_template_keeps_a_manually_set_manufacturer() {
        // PRE-030 acceptance.
        let (mut s, root) = project();
        let (t, ch) = create(
            &s.doc,
            root,
            &template(
                "Motor",
                &[(MANUFACTURER, "ACME"), ("measurand", "Pump drive")],
            ),
        )
        .unwrap();
        s.commit("t", ch).unwrap();
        let seg = segment(&mut s, root, "M1");
        s.commit(
            "manual",
            vec![Change::set(seg, MANUFACTURER, Value::Text("Mine".into()))],
        )
        .unwrap();
        let ch = assign(&s.doc, seg, t).unwrap();
        s.commit_system("assign", ch).unwrap();
        let o = s.doc.get(seg).unwrap();
        assert_eq!(o.text(MANUFACTURER), "Mine", "the manual value stays");
        assert_eq!(o.text("measurand"), "Pump drive", "empty ones filled");
        assert_eq!(o.text(SEGMENT_KEY), "Motor");
        assert!(differs(&s.doc, o, MANUFACTURER));
        assert!(!differs(&s.doc, o, "measurand"));
        // Removing the assignment takes the template's values, not the manual one.
        let ch = unassign(&s.doc, seg).unwrap();
        s.commit_system("unassign", ch).unwrap();
        let o = s.doc.get(seg).unwrap();
        assert_eq!(o.text(MANUFACTURER), "Mine");
        assert_eq!(o.text("measurand"), "");
        assert_eq!(o.text(SEGMENT_KEY), "");
    }

    #[test]
    fn reset_and_update_segments() {
        let (mut s, root) = project();
        let (t, ch) = create(&s.doc, root, &template("Motor", &[(MANUFACTURER, "ACME")])).unwrap();
        s.commit("t", ch).unwrap();
        let seg = segment(&mut s, root, "M1");
        s.commit(
            "manual",
            vec![Change::set(seg, MANUFACTURER, Value::Text("Mine".into()))],
        )
        .unwrap();
        let ch = assign(&s.doc, seg, t).unwrap();
        s.commit_system("assign", ch).unwrap();
        let ch = reset(&s.doc, seg).unwrap();
        s.commit_system("reset", ch).unwrap();
        assert_eq!(s.doc.get(seg).unwrap().text(MANUFACTURER), "ACME");
        // The template changes: the segment follows, its parts too.
        let mut new = read(&s.doc, s.doc.get(t).unwrap());
        new.values
            .insert(MANUFACTURER.into(), Value::Text("Other".into()));
        new.parts = vec![("P.1".into(), String::new())];
        let ch = update(&s.doc, t, &new).unwrap();
        s.commit_system("edit", ch).unwrap();
        let ch = update_segments(&s.doc, t).unwrap();
        s.commit_system("update", ch).unwrap();
        let o = s.doc.get(seg).unwrap();
        assert_eq!(o.text(MANUFACTURER), "Other");
        assert_eq!(crate::planning::parts(&s.doc, o)[0].0, "P.1");
    }

    #[test]
    fn a_used_template_cannot_be_deleted_and_a_rename_follows() {
        // PRE-031 acceptance.
        let (mut s, root) = project();
        let (t, ch) = create(&s.doc, root, &template("Motor", &[])).unwrap();
        s.commit("t", ch).unwrap();
        let seg = segment(&mut s, root, "M1");
        let ch = assign(&s.doc, seg, t).unwrap();
        s.commit_system("assign", ch).unwrap();
        assert!(delete(&s.doc, &[t]).is_err());
        let mut renamed = read(&s.doc, s.doc.get(t).unwrap());
        renamed.name = "Drive".into();
        let ch = update(&s.doc, t, &renamed).unwrap();
        s.commit_system("rename", ch).unwrap();
        assert_eq!(s.doc.get(seg).unwrap().text(SEGMENT_KEY), "Drive");
        let ch = unassign(&s.doc, seg).unwrap();
        s.commit_system("unassign", ch).unwrap();
        let ch = delete(&s.doc, &[t]).unwrap();
        s.commit("delete", ch).unwrap();
        assert!(find(&s.doc, "Drive").is_none());
        // Names are unique, duplicates numbered.
        let (a, ch) = create(&s.doc, root, &template("Valve1", &[])).unwrap();
        s.commit("a", ch).unwrap();
        assert!(create(&s.doc, root, &template("Valve1", &[])).is_err());
        let (b, ch) = duplicate(&s.doc, root, a).unwrap();
        s.commit("dup", ch).unwrap();
        assert_eq!(s.doc.get(b).unwrap().text(NAME_KEY), "Valve2");
    }

    #[test]
    fn nested_templates_make_nested_segments_in_order() {
        let (mut s, root) = project();
        let (_, ch) = create(&s.doc, root, &template("Sensor", &[])).unwrap();
        s.commit("a", ch).unwrap();
        let (_, ch) = create(&s.doc, root, &template("Valve", &[])).unwrap();
        s.commit("b", ch).unwrap();
        let mut loop_ = template("Loop", &[]);
        loop_.children = vec!["Valve".into(), "Sensor".into()];
        let (l, ch) = create(&s.doc, root, &loop_).unwrap();
        s.commit("loop", ch).unwrap();
        // A cycle is refused.
        let mut sensor = read(&s.doc, find(&s.doc, "Sensor").unwrap());
        sensor.children = vec!["Loop".into()];
        let id = find(&s.doc, "Sensor").unwrap().id;
        assert!(update(&s.doc, id, &sensor).is_err());
        let parent = area(&mut s, root);
        let (seg, ch) = instantiate(&s.doc, parent, l, "L1").unwrap();
        s.commit_system("drag", ch).unwrap();
        let kids: Vec<String> = sg::children(&s.doc, seg)
            .into_iter()
            .map(|o| o.text(SEGMENT_KEY).to_string())
            .collect();
        assert_eq!(kids, ["Valve", "Sensor"]);
        let first = sg::children(&s.doc, seg)[0];
        assert_eq!(
            first.get(crate::segment_import::AUTO_KEY),
            Some(&Value::Int(AUTO_TEMPLATE))
        );
        // Export and import into another project round-trips.
        let ids: Vec<ObjectId> = templates(&s.doc).into_iter().map(|o| o.id).collect();
        let text = export(&s.doc, &ids);
        let (mut other, root2) = project();
        let ch = import(&other.doc, root2, &text).unwrap();
        other.commit("import", ch).unwrap();
        assert_eq!(templates(&other.doc).len(), 3);
    }

    #[test]
    fn a_pipe_class_with_two_parts_offers_just_those() {
        // PRE-032 acceptance (the restriction; device selection applies it).
        let (mut s, root) = project();
        let class_ = Template {
            name: "PN16".into(),
            description: String::new(),
            kind: Kind::PipeClass,
            definition: String::new(),
            values: [(
                NOMINAL_PRESSURE_KEY.to_string(),
                Value::Text("PN 16".into()),
            )]
            .into(),
            parts: vec![("V.1".into(), String::new()), ("V.2".into(), String::new())],
            children: Vec::new(),
        };
        let (_, ch) = create(&s.doc, root, &class_).unwrap();
        s.commit("class", ch).unwrap();
        let seg = segment(&mut s, root, "V1");
        s.commit(
            "pc",
            vec![Change::set(seg, PIPE_CLASS_KEY, Value::Text("PN16".into()))],
        )
        .unwrap();
        let allowed = allowed_parts(&s.doc, s.doc.get(seg).unwrap()).unwrap();
        assert_eq!(allowed.len(), 2);
        // A part outside the class is reported; a missing substance too.
        let ch = pr::new_references(seg, &[pr::Row::new("X.9", "")]).unwrap();
        s.commit("part", ch).unwrap();
        s.commit(
            "sub",
            vec![Change::set(seg, SUBSTANCE_KEY, Value::Text("Water".into()))],
        )
        .unwrap();
        assert_eq!(parts_outside_class(&s.doc)[0].1, "X.9");
        assert_eq!(unknown_references(&s.doc)[0].2, "Water");
        // Substances hold no parts.
        let water = Template {
            name: "Water".into(),
            description: String::new(),
            kind: Kind::Substance,
            definition: String::new(),
            values: BTreeMap::new(),
            parts: vec![("V.1".into(), String::new())],
            children: Vec::new(),
        };
        assert!(create(&s.doc, root, &water).is_err());
    }
}
