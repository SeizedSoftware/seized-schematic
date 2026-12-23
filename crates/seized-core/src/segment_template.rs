//! Segment templates, pipe classes and substances (T7.32, ADR-0113; spec PRE-030…032).
//!
//! One class holds all three kinds: a template has a unique name, a description, values,
//! parts, planned PLC addresses and function templates; a segment template also names its segment definition and its subordinate
//! templates. A segment assigned a template records which values the template filled, so
//! removing or updating the assignment never touches what was entered by hand.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::command::Change;
use crate::object::{Document, Object, ObjectId};
use crate::part_reference as pr;
use crate::segments as sg;
use crate::value::{MlText, Value};
use crate::{function_template, planning};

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
/// The classes of [`HELD`] whose objects at a segment came from its template (JSON).
pub const HELD_FILLED_KEY: &str = "segment_template.held";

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
    pub fn reference_key(self) -> &'static str {
        match self {
            Kind::Segment => SEGMENT_KEY,
            Kind::PipeClass => PIPE_CLASS_KEY,
            Kind::Substance => SUBSTANCE_KEY,
        }
    }
}

/// What a template passes on below itself: parts, planned PLC addresses and function
/// templates.
pub const HELD: [&str; 3] = [pr::CLASS, planning::PLC_CLASS, function_template::CLASS];

/// An object a template holds, as exchanged.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Held {
    pub class: String,
    pub values: Vec<HeldValue>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HeldValue {
    pub key: String,
    #[serde(default)]
    pub slot: u16,
    pub value: Value,
}

impl Held {
    fn of(o: &Object) -> Held {
        Held {
            class: o.class.clone(),
            values: o
                .props
                .iter()
                .map(|(k, slot, v)| HeldValue {
                    key: k.to_string(),
                    slot,
                    value: v.clone(),
                })
                .collect(),
        }
    }

    fn below(&self, owner: ObjectId) -> Change {
        let mut o = Object::new(&self.class);
        o.parent = Some(owner);
        for v in &self.values {
            o.props.insert_raw(&v.key, v.slot, v.value.clone());
        }
        Change::Insert(o)
    }

    pub fn text(&self, key: &str) -> &str {
        self.values
            .iter()
            .find(|v| v.key == key)
            .and_then(|v| v.value.as_text())
            .unwrap_or("")
    }
}

/// What `owner` holds of `class`, in order.
fn held_objects<'a>(doc: &'a Document, owner: ObjectId, class: &str) -> Vec<&'a Object> {
    match class {
        planning::PLC_CLASS => planning::plc_rows(doc, owner),
        function_template::CLASS => function_template::templates(doc, owner),
        _ => pr::references(doc, owner),
    }
}

fn held(doc: &Document, owner: ObjectId, class: &str) -> Vec<Held> {
    held_objects(doc, owner, class)
        .into_iter()
        .map(Held::of)
        .collect()
}

fn holds(doc: &Document, owner: ObjectId, class: &str) -> bool {
    !held_objects(doc, owner, class).is_empty()
}

/// The changes making `rows` all that `owner` holds of `class`.
fn hold(doc: &Document, owner: ObjectId, class: &str, rows: &[Held]) -> Vec<Change> {
    held_objects(doc, owner, class)
        .iter()
        .map(|o| Change::Remove(o.id))
        .chain(rows.iter().map(|r| r.below(owner)))
        .collect()
}

/// A template as exchanged and edited.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Template {
    pub name: String,
    #[serde(default)]
    pub description: MlText,
    pub kind: Kind,
    /// The segment definition (segment templates only).
    #[serde(default)]
    pub definition: String,
    #[serde(default)]
    pub values: BTreeMap<String, Value>,
    /// Parts, planned PLC addresses and function templates.
    #[serde(default)]
    pub held: Vec<Held>,
    #[serde(default)]
    pub children: Vec<String>,
}

impl Template {
    /// An empty one.
    pub fn new(kind: Kind, name: &str, definition: &str) -> Template {
        Template {
            name: name.into(),
            description: MlText::new(),
            kind,
            definition: definition.into(),
            values: BTreeMap::new(),
            held: Vec::new(),
            children: Vec::new(),
        }
    }

    /// With `parts` (number and variant) as its parts.
    pub fn with_parts(mut self, parts: &[(&str, &str)]) -> Result<Template, String> {
        let rows: Vec<pr::Row> = parts.iter().map(|(n, v)| pr::Row::new(n, v)).collect();
        self.held.retain(|h| h.class != pr::CLASS);
        for c in pr::new_references(ObjectId::new(), &rows)? {
            if let Change::Insert(o) = c {
                self.held.push(Held::of(&o));
            }
        }
        Ok(self)
    }
}

/// Keys a template never carries: what identifies a segment, links it, or protects it.
pub fn templatable(key: &str) -> bool {
    ![
        sg::DEFINITION_KEY,
        SEGMENT_KEY,
        FILLED_KEY,
        HELD_FILLED_KEY,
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

pub fn description(o: &Object) -> MlText {
    match o.get(DESCRIPTION_KEY) {
        Some(Value::MlText(m)) => m.clone(),
        _ => MlText::new(),
    }
}

/// The template `o` as data.
pub fn read(doc: &Document, o: &Object) -> Template {
    Template {
        name: o.text(NAME_KEY).to_string(),
        description: description(o),
        kind: kind(o),
        definition: o.text(sg::DEFINITION_KEY).to_string(),
        values: values(o),
        held: HELD.iter().flat_map(|c| held(doc, o.id, c)).collect(),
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
        Kind::Substance if !t.held.is_empty() => {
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

fn fill(o: &mut Object, t: &Template) {
    o.props
        .insert_raw(NAME_KEY, 0, Value::Text(t.name.trim().into()));
    if !t.description.is_empty() {
        o.props
            .insert_raw(DESCRIPTION_KEY, 0, Value::MlText(t.description.clone()));
    }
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
    out.extend(t.held.iter().map(|h| h.below(id)));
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
    if t.description.is_empty() && o.get(DESCRIPTION_KEY).is_some() {
        out.push(Change::SetProp {
            id,
            key: DESCRIPTION_KEY.into(),
            slot: 0,
            value: None,
        });
    }
    if t.held != old.held {
        for class in HELD {
            let rows: Vec<Held> = t
                .held
                .iter()
                .filter(|h| h.class == class)
                .cloned()
                .collect();
            out.extend(hold(doc, id, class, &rows));
        }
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
        for class in HELD {
            out.extend(hold(doc, *id, class, &[]));
        }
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

/// A template from segment `seg` (PRE-030 drag to the navigator): all its data, named
/// `name`; subordinate segments make no subordinate templates.
pub fn from_segment(doc: &Document, seg: &Object, name: &str) -> Template {
    let mut t = Template::new(Kind::Segment, name, seg.text(sg::DEFINITION_KEY));
    t.values = seg
        .props
        .iter()
        .filter(|(k, slot, _)| *slot == 0 && templatable(k))
        .map(|(k, _, v)| (k.to_string(), v.clone()))
        .collect();
    t.held = HELD.iter().flat_map(|c| held(doc, seg.id, c)).collect();
    t
}

/// The definition the segments of a template of `kind_` have, `definition` for segment
/// templates and the general one for the others (PRE-032).
fn definition_name(kind_: Kind, definition: &str) -> String {
    match kind_ {
        Kind::Segment => definition.to_string(),
        Kind::PipeClass => sg::Basic::PipeClass.builtin_name(),
        Kind::Substance => sg::Basic::Substance.builtin_name(),
    }
}

/// The changes inserting segment `id` standing for `t`, for a dialog on it: it is never
/// stored.
pub fn stand_in(id: ObjectId, t: &Template) -> Vec<Change> {
    let mut o = Object::new(sg::CLASS);
    o.id = id;
    for (k, v) in &t.values {
        o.props.insert_raw(k, 0, v.clone());
    }
    let definition = definition_name(t.kind, &t.definition);
    o.props
        .insert_raw(sg::DEFINITION_KEY, 0, Value::Text(definition));
    std::iter::once(Change::Insert(o))
        .chain(t.held.iter().map(|h| h.below(id)))
        .collect()
}

/// Template `o` as filters test it (PRE-031): a segment it would make, and its name.
pub fn tested(doc: &Document, o: &Object) -> Object {
    let mut t = read(doc, o);
    t.held.clear();
    let mut out = match stand_in(o.id, &t).into_iter().next() {
        Some(Change::Insert(s)) => s,
        _ => Object::new(sg::CLASS),
    };
    out.props
        .insert_raw(SEGMENT_KEY, 0, Value::Text(t.name.clone()));
    out
}

/// Whether `child` may be a subordinate template of `t`, stored as `ids` (PRE-030): the
/// definitions allow its segments below, and neither contains the other.
pub fn may_contain(doc: &Document, t: &Template, ids: &[ObjectId], child: &Object) -> bool {
    kind(child) == Kind::Segment
        && !ids.contains(&child.id)
        && sg::definition(doc, child.text(sg::DEFINITION_KEY))
            .map(sg::Definition::of)
            .is_some_and(|d| d.insert_in.contains(&t.definition))
        && !ids
            .iter()
            .filter_map(|id| doc.get(*id))
            .any(|o| reaches(doc, child, o.text(NAME_KEY)))
}

/// The keys template `name` filled at segment `seg`.
pub fn filled(seg: &Object) -> Vec<String> {
    json(seg, FILLED_KEY)
}

/// The classes of [`HELD`] a template filled at segment `seg`.
fn held_filled(seg: &Object) -> Vec<String> {
    json(seg, HELD_FILLED_KEY)
}

fn set_filled(id: ObjectId, keys: &[String], classes: &[String]) -> Vec<Change> {
    [(FILLED_KEY, keys), (HELD_FILLED_KEY, classes)]
        .into_iter()
        .map(|(key, list)| Change::SetProp {
            id,
            key: key.into(),
            slot: 0,
            value: (!list.is_empty()).then(|| json_value(&list)),
        })
        .collect()
}

fn empty(v: Option<&Value>) -> bool {
    match v {
        None => true,
        Some(Value::Text(t)) => t.is_empty(),
        _ => false,
    }
}

pub fn segment_template<'a>(doc: &'a Document, seg: &Object) -> Option<&'a Object> {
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
    let mut classes = held_filled(s);
    for class in HELD {
        if holds(doc, template, class) && !holds(doc, seg, class) {
            out.extend(hold(doc, seg, class, &held(doc, template, class)));
            if !classes.iter().any(|c| c == class) {
                classes.push(class.into());
            }
        }
    }
    out.push(Change::set(
        seg,
        SEGMENT_KEY,
        Value::Text(t.text(NAME_KEY).into()),
    ));
    out.extend(set_filled(seg, &keys, &classes));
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
    for class in held_filled(s) {
        if held(doc, seg, &class) == held(doc, t.id, &class) {
            out.extend(hold(doc, seg, &class, &[]));
        }
    }
    out.push(Change::SetProp {
        id: seg,
        key: SEGMENT_KEY.into(),
        slot: 0,
        value: None,
    });
    out.extend(set_filled(seg, &[], &[]));
    Ok(out)
}

/// Reset to segment template (PRE-030): every template value overwrites the segment's,
/// and what the template holds replaces what the segment holds of that kind. The segment
/// stays designated as it is.
pub fn reset(doc: &Document, seg: ObjectId) -> Result<Vec<Change>, String> {
    let s = doc.get(seg).ok_or("No such segment")?;
    let t = segment_template(doc, s).ok_or("The segment has no segment template")?;
    check_segment(doc, seg, t)?;
    let mut out = Vec::new();
    let mut keys = Vec::new();
    for (k, v) in values(t) {
        if k == sg::DESIGNATION_KEY {
            continue;
        }
        if s.get(&k) != Some(&v) {
            out.push(Change::set(seg, &k, v));
        }
        keys.push(k);
    }
    let mut classes = held_filled(s);
    for class in HELD {
        let rows = held(doc, t.id, class);
        if rows.is_empty() {
            continue;
        }
        if held(doc, seg, class) != rows {
            out.extend(hold(doc, seg, class, &rows));
        }
        if !classes.iter().any(|c| c == class) {
            classes.push(class.into());
        }
    }
    out.extend(set_filled(seg, &keys, &classes));
    Ok(out)
}

/// Update segments (PRE-031): every segment using template `template` takes its current
/// values where the template filled them or they are empty, and its parts, PLC addresses and
/// function templates where they came from the template; manual ones stay. A nested segment
/// gets the segments of subordinate templates it lacks.
pub fn update_segments(doc: &Document, template: ObjectId) -> Result<Vec<Change>, String> {
    let t = doc.get(template).ok_or("No such template")?;
    let name = t.text(NAME_KEY);
    let tv = values(t);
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
            if !keys.contains(k) && k != sg::DESIGNATION_KEY && empty(s.get(k)) {
                out.push(Change::set(s.id, k, v.clone()));
                keys.push(k.clone());
            }
        }
        let had = held_filled(s);
        let mut classes = Vec::new();
        for class in HELD {
            let own = held(doc, s.id, class);
            if !own.is_empty() && !had.iter().any(|c| c == class) {
                continue;
            }
            let rows = held(doc, t.id, class);
            if own != rows {
                out.extend(hold(doc, s.id, class, &rows));
            }
            if !rows.is_empty() {
                classes.push(class.to_string());
            }
        }
        if keys != was || classes != had {
            out.extend(set_filled(s.id, &keys, &classes));
        }
    }
    let mut draft = crate::draft::Draft::new(doc);
    draft.apply(out);
    for n in nesting_differences(doc, Some(name)) {
        for child in n.missing {
            let t = find_kind(doc, Kind::Segment, &child)
                .ok_or_else(|| format!("Segment template {child} does not exist"))?;
            let at = draft.doc().get(n.segment).expect("just read");
            let designation = sg::new_counter(draft.doc(), at);
            let (_, ch) = instantiate(draft.doc(), n.segment, t.id, &designation)?;
            draft.apply(ch);
        }
    }
    Ok(draft.into_changes())
}

/// Whether segment `seg`'s value of `key` differs from its template's (PRE-030
/// highlighting): only for keys the template has a value for.
pub fn differs(doc: &Document, seg: &Object, key: &str) -> bool {
    if key == sg::DESIGNATION_KEY {
        return false;
    }
    segment_template(doc, seg)
        .and_then(|t| values(t).get(key).cloned())
        .is_some_and(|v| seg.get(key) != Some(&v))
}

/// The changes creating a segment from template `template` below `parent` designated
/// `designation` (PRE-030 drag into the tree): assigned, marked generated by template, and
/// one subordinate segment per subordinate template, recursively, in the template's order.
/// A designation the template presets goes before `designation`, with the next free number.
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
    let definition = t.text(sg::DEFINITION_KEY);
    let preset = values(&t);
    let mut designation = preset
        .get(sg::DESIGNATION_KEY)
        .and_then(Value::as_text)
        .filter(|d| !d.is_empty())
        .unwrap_or(designation)
        .to_string();
    while sg::children(scratch, parent)
        .iter()
        .any(|o| o.text(sg::DESIGNATION_KEY) == designation)
    {
        designation = sg::incremented(&designation);
    }
    let (id, ch) = sg::new_segment(scratch, parent, definition, &designation)?;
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

/// The segments below `seg` that its template's subordinate templates made.
fn generated_below(doc: &Document, seg: ObjectId) -> Vec<&Object> {
    sg::children(doc, seg)
        .into_iter()
        .filter(|c| is_generated(c))
        .collect()
}

/// Whether a template made segment `o`.
fn is_generated(o: &Object) -> bool {
    o.get(crate::segment_import::AUTO_KEY)
        .and_then(Value::as_int)
        == Some(AUTO_TEMPLATE)
}

/// Whether an import made segment `o`: its nested segments come with the next update
/// (PRE-037).
fn is_imported(o: &Object) -> bool {
    use crate::segment_import::{AUTO_IMPORT, AUTO_KEY};
    o.get(AUTO_KEY).and_then(Value::as_int) == Some(AUTO_IMPORT)
}

/// How a nested segment differs from its template (PRE-030).
#[derive(Debug, Clone, PartialEq)]
pub struct Nesting {
    pub segment: ObjectId,
    /// The subordinate templates it has no segment of.
    pub missing: Vec<String>,
    /// The segments below it whose templates its template no longer lists.
    pub superfluous: Vec<ObjectId>,
}

/// Every nested segment that differs from its template in the segments below it; segments
/// added by hand do not count. With `template` only those using that one.
pub fn nesting_differences(doc: &Document, template: Option<&str>) -> Vec<Nesting> {
    let mut out: Vec<Nesting> = doc
        .of_class(sg::CLASS)
        .filter(|s| {
            (is_generated(s) || is_imported(s)) && template.is_none_or(|t| s.text(SEGMENT_KEY) == t)
        })
        .filter_map(|s| {
            let mut missing = children_names(segment_template(doc, s)?);
            let mut superfluous = Vec::new();
            for c in generated_below(doc, s.id) {
                match missing.iter().position(|n| n == c.text(SEGMENT_KEY)) {
                    Some(k) => {
                        missing.remove(k);
                    }
                    None => superfluous.push(c.id),
                }
            }
            let differs = !missing.is_empty() || !superfluous.is_empty();
            differs.then_some(Nesting {
                segment: s.id,
                missing,
                superfluous,
            })
        })
        .collect();
    out.sort_by_key(|n| n.segment);
    out
}

/// The changes giving templates `ids`, all unused and of one basic kind, segment definition
/// `name` of that kind (PRE-030 drag to another node, PRE-031 change segment definition).
pub fn change_definition(
    doc: &Document,
    ids: &[ObjectId],
    name: &str,
) -> Result<Vec<Change>, String> {
    let new = sg::definition(doc, name).ok_or("No such segment definition")?;
    let basic = sg::Definition::of(new).basic();
    let mut out = Vec::new();
    for id in ids {
        let o = doc
            .get(*id)
            .filter(|o| o.class == CLASS && kind(o) == Kind::Segment)
            .ok_or("Select segment templates")?;
        let old = sg::definition(doc, o.text(sg::DEFINITION_KEY)).map(sg::Definition::of);
        if old.is_some_and(|d| d.basic() != basic) {
            return Err("A template changes to a definition of its own basic kind only".into());
        }
        let mut t = read(doc, o);
        t.definition = name.into();
        out.extend(update(doc, *id, &t)?);
    }
    Ok(out)
}

/// Copies of templates `ids` under free names (PRE-031 paste), of definition `definition`
/// when given.
pub fn copy(
    doc: &Document,
    root: ObjectId,
    list: &[Template],
    definition: Option<&str>,
) -> Result<(Vec<ObjectId>, Vec<Change>), String> {
    let mut draft = crate::draft::Draft::new(doc);
    let mut made = Vec::new();
    for t in list {
        let mut t = t.clone();
        if find(draft.doc(), &t.name).is_some() {
            t.name = free_name(draft.doc(), &t.name);
        }
        if t.kind == Kind::Segment
            && let Some(d) = definition
        {
            let basic = |n: &str| sg::definition(doc, n).map(|o| sg::Definition::of(o).basic());
            if basic(&t.definition) != basic(d) {
                return Err("A template changes to a definition of its own basic kind only".into());
            }
            t.definition = d.into();
        }
        let (id, ch) = create(draft.doc(), root, &t)?;
        draft.apply(ch);
        made.push(id);
    }
    Ok((made, draft.into_changes()))
}

/// The subordinate templates all of templates `ids` list, in the first one's order.
pub fn common_children(doc: &Document, ids: &[ObjectId]) -> Vec<String> {
    let mut lists = ids.iter().filter_map(|id| doc.get(*id)).map(children_names);
    let mut out = lists.next().unwrap_or_default();
    for l in lists {
        out.retain(|c| l.contains(c));
    }
    out
}

/// Block editing (PRE-030): the changes that make `children` what templates `ids` share.
/// Subordinate templates only some of them list stay, before the shared ones.
pub fn set_common_children(
    doc: &Document,
    ids: &[ObjectId],
    children: &[String],
) -> Result<Vec<Change>, String> {
    let shared = common_children(doc, ids);
    let mut out = Vec::new();
    for id in ids {
        let o = doc.get(*id).ok_or("No such template")?;
        let mut t = read(doc, o);
        t.children
            .retain(|c| !shared.contains(c) && !children.contains(c));
        t.children.extend(children.iter().cloned());
        out.extend(update(doc, *id, &t)?);
    }
    Ok(out)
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

/// The templates `ids` as exchanged (PRE-031).
pub fn exported(doc: &Document, ids: &[ObjectId]) -> Vec<Template> {
    ids.iter()
        .filter_map(|id| doc.get(*id))
        .filter(|o| o.class == CLASS)
        .map(|o| read(doc, o))
        .collect()
}

/// Import (PRE-031): the changes adding the templates of `list` not yet in the project,
/// segment templates after the ones they list; existing names are kept, as with
/// pre-planning macros.
pub fn import(doc: &Document, root: ObjectId, list: Vec<Template>) -> Result<Vec<Change>, String> {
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
            values: values
                .iter()
                .map(|(k, v)| (k.to_string(), Value::Text(v.to_string())))
                .collect(),
            ..Template::new(Kind::Segment, name, &po_definition())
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
        new = new.with_parts(&[("P.1", "")]).unwrap();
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
        let list = exported(&s.doc, &ids);
        let (mut other, root2) = project();
        let ch = import(&other.doc, root2, list).unwrap();
        other.commit("import", ch).unwrap();
        assert_eq!(templates(&other.doc).len(), 3);
    }

    #[test]
    fn a_pipe_class_with_two_parts_offers_just_those() {
        // PRE-032 acceptance (the restriction; device selection applies it).
        let (mut s, root) = project();
        let mut class_ = Template::new(Kind::PipeClass, "PN16", "")
            .with_parts(&[("V.1", ""), ("V.2", "")])
            .unwrap();
        class_.values = [(
            NOMINAL_PRESSURE_KEY.to_string(),
            Value::Text("PN 16".into()),
        )]
        .into();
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
        let water = Template::new(Kind::Substance, "Water", "")
            .with_parts(&[("V.1", "")])
            .unwrap();
        assert!(create(&s.doc, root, &water).is_err());
    }

    #[test]
    fn templates_pass_on_plc_addresses_and_function_templates() {
        // PRE-030: what a template holds fills a segment that has none of the kind; what a
        // segment has of its own stays.
        let (mut s, root) = project();
        let model = segment(&mut s, root, "M1");
        let (row, c) = planning::new_plc_row(&s.doc, model, None).unwrap();
        s.commit("row", vec![c]).unwrap();
        s.commit(
            "address",
            vec![Change::set(
                row,
                planning::SYMBOLIC_COMPONENT_KEY,
                Value::Text("I1".into()),
            )],
        )
        .unwrap();
        let t = from_segment(&s.doc, s.doc.get(model).unwrap(), "Drive");
        assert_eq!(t.values[sg::DESIGNATION_KEY], Value::Text("M1".into()));
        let (id, ch) = create(&s.doc, root, &t).unwrap();
        s.commit("t", ch).unwrap();
        let parent = s.doc.get(model).unwrap().parent.unwrap();
        // The preset designation is taken: the next number.
        let (made, ch) = instantiate(&s.doc, parent, id, "X").unwrap();
        s.commit_system("make", ch).unwrap();
        let symbol = |s: &Session, seg| {
            planning::plc_rows(&s.doc, seg)
                .iter()
                .map(|r| r.text(planning::SYMBOLIC_COMPONENT_KEY).to_string())
                .collect::<Vec<_>>()
        };
        assert_eq!(s.doc.get(made).unwrap().text(sg::DESIGNATION_KEY), "M2");
        assert_eq!(symbol(&s, made), ["I1"]);
        // A changed template reaches the segment it filled, not the one with its own.
        let ch = assign(&s.doc, model, id).unwrap();
        s.commit_system("assign", ch).unwrap();
        let mut t = read(&s.doc, s.doc.get(id).unwrap());
        for v in t.held.iter_mut().flat_map(|h| &mut h.values) {
            if v.key == planning::SYMBOLIC_COMPONENT_KEY {
                v.value = Value::Text("I9".into());
            }
        }
        let ch = update(&s.doc, id, &t).unwrap();
        s.commit("t", ch).unwrap();
        let ch = update_segments(&s.doc, id).unwrap();
        s.commit_system("update", ch).unwrap();
        assert_eq!(symbol(&s, made), ["I9"]);
        assert_eq!(symbol(&s, model), ["I1"]);
    }

    #[test]
    fn nested_segments_follow_their_templates() {
        // PRE-030: a removed subordinate template leaves its segment to the user, a new one
        // makes a segment; segments added by hand do not count.
        let (mut s, root) = project();
        for n in ["Valve", "Sensor"] {
            let (_, ch) = create(&s.doc, root, &template(n, &[])).unwrap();
            s.commit("t", ch).unwrap();
        }
        let mut t = template("Loop", &[]);
        t.children = vec!["Valve".into()];
        let (id, ch) = create(&s.doc, root, &t).unwrap();
        s.commit("t", ch).unwrap();
        let parent = area(&mut s, root);
        let (seg, ch) = instantiate(&s.doc, parent, id, "L1").unwrap();
        s.commit_system("make", ch).unwrap();
        let (_, c) = sg::new_segment(&s.doc, seg, &po_definition(), "own").unwrap();
        s.commit("own", vec![c]).unwrap();
        assert!(nesting_differences(&s.doc, None).is_empty());
        t.children = vec!["Sensor".into()];
        let ch = update(&s.doc, id, &t).unwrap();
        s.commit("t", ch).unwrap();
        let d = nesting_differences(&s.doc, Some("Loop"));
        assert_eq!(d[0].missing, ["Sensor"]);
        assert_eq!(d[0].superfluous.len(), 1);
        let ch = update_segments(&s.doc, id).unwrap();
        s.commit_system("update", ch).unwrap();
        let d = nesting_differences(&s.doc, None);
        assert!(d[0].missing.is_empty());
        assert_eq!(d[0].superfluous.len(), 1, "asked about, not deleted");
    }

    #[test]
    fn several_templates_are_edited_and_moved_together() {
        // PRE-030: block editing, dragging to another definition.
        let (mut s, root) = project();
        for (n, children) in [
            ("A", vec![]),
            ("B", vec![]),
            ("C", vec![]),
            ("X", vec!["A", "B"]),
            ("Y", vec!["B"]),
        ] {
            let mut t = template(n, &[]);
            t.children = children.into_iter().map(String::from).collect();
            let (_, ch) = create(&s.doc, root, &t).unwrap();
            s.commit("t", ch).unwrap();
        }
        let id = |s: &Session, n: &str| find(&s.doc, n).unwrap().id;
        let both = [id(&s, "X"), id(&s, "Y")];
        assert_eq!(common_children(&s.doc, &both), ["B"]);
        let ch = set_common_children(&s.doc, &both, &["C".into()]).unwrap();
        s.commit("block", ch).unwrap();
        assert_eq!(children_names(find(&s.doc, "X").unwrap()), ["A", "C"]);
        assert_eq!(children_names(find(&s.doc, "Y").unwrap()), ["C"]);
        let mut own = sg::Definition::builtin(sg::Basic::PlanningObject);
        own.name = "my.pump".into();
        let (_, c) = sg::new_definition(root, &own);
        s.commit("def", vec![c]).unwrap();
        assert!(
            change_definition(&s.doc, &[id(&s, "A")], "my.pump").is_err(),
            "used"
        );
        let ch = change_definition(&s.doc, &both, "my.pump").unwrap();
        s.commit("move", ch).unwrap();
        assert_eq!(
            read(&s.doc, find(&s.doc, "X").unwrap()).definition,
            "my.pump"
        );
        let structure = sg::Basic::StructureSegment.builtin_name();
        assert!(change_definition(&s.doc, &both, &structure).is_err());
        let list = exported(&s.doc, &both);
        let (made, ch) = copy(&s.doc, root, &list, Some(&po_definition())).unwrap();
        s.commit("copy", ch).unwrap();
        assert_eq!(s.doc.get(made[0]).unwrap().text(NAME_KEY), "X1");
    }
}
