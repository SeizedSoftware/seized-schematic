//! User-defined properties of parts (T5.3; spec PART-020, EDT-054…058 for the parts
//! database).
//!
//! The parts database holds `user_defined_property` objects assigned to parts (ADR-0032).
//! A part *has* a property when it holds a value of it; assigning never overwrites a value
//! a part has (EDT-054). Property schemes are the user's: each names properties with the
//! value they get, and may be assigned automatically to new parts. Legacy free properties
//! (displayed name, value and unit per slot) are migrated to user-defined properties or
//! deleted. Storing parts in a project carries their properties' definitions along, read-only
//! there.

use std::collections::BTreeMap;

use crate::command::Change;
use crate::object::{Document, Object, ObjectId};
use crate::parts;
use crate::scheme::{Scheme, SchemeSet};
use crate::user_properties::{self as up, FieldType, UserProperty};
use crate::value::{Lang, MlText, Value};

/// The scheme group of the user's property schemes (PART-020).
pub const SCHEME_GROUP: &str = "parts.user_property_schemes";
/// The scheme value saying it is assigned to new parts automatically. Property names hold a
/// dot, so this key never clashes with one.
pub const AUTO_KEY: &str = "assign_automatically";

pub const FREE_NAME_KEY: &str = "part.free_properties_displayed_name";
pub const FREE_VALUE_KEY: &str = "part.free_properties_value";
pub const FREE_UNIT_KEY: &str = "part.free_properties_unit";

/// The user's property schemes, with an empty Default.
pub fn default_schemes() -> SchemeSet {
    SchemeSet::new(SCHEME_GROUP, BTreeMap::new())
}

/// The properties scheme `s` assigns, by name, with their values.
pub fn entries(s: &Scheme) -> Vec<(String, Value)> {
    s.values
        .iter()
        .filter(|(k, _)| k.as_str() != AUTO_KEY)
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect()
}

pub fn is_automatic(s: &Scheme) -> bool {
    matches!(s.values.get(AUTO_KEY), Some(Value::Bool(true)))
}

/// What the schemes marked "assign automatically" give a new part, the first scheme's
/// value winning where two name a property.
pub fn automatic(set: &SchemeSet) -> Vec<(String, Value)> {
    let mut out: Vec<(String, Value)> = Vec::new();
    for s in set.iter().filter(|s| is_automatic(s)) {
        for (k, v) in entries(s) {
            if !out.iter().any(|(x, _)| *x == k) {
                out.push((k, v));
            }
        }
    }
    out
}

/// The value a property gets when its scheme gives none: empty text, zero, no.
pub fn empty_value(field: FieldType) -> Value {
    match field {
        FieldType::Text | FieldType::ValueWithUnit => Value::Text(String::new()),
        FieldType::MlText => Value::MlText(MlText::default()),
        FieldType::Integer => Value::Int(0),
        FieldType::Decimal => Value::Dec(0.0),
        FieldType::Bool => Value::Bool(false),
        FieldType::Date => Value::DateTime(0),
    }
}

/// The changes assigning `props` to `parts` (PART-020 Assign scheme, EDT-054): each part
/// gains the properties it lacks with their values; values it has stay. Properties the
/// database does not define, or marks "do not use anymore", are skipped.
pub fn assign(doc: &Document, part_ids: &[ObjectId], props: &[(String, Value)]) -> Vec<Change> {
    let known: Vec<(&String, &Value, UserProperty)> = props
        .iter()
        .filter_map(|(k, v)| {
            up::find(doc, k)
                .filter(|p| p.is_part_property() && !p.do_not_use)
                .map(|p| (k, v, p))
        })
        .collect();
    let mut out = Vec::new();
    for o in part_ids.iter().filter_map(|id| doc.get(*id)) {
        if o.class != parts::CLASS {
            continue;
        }
        for (k, v, p) in &known {
            if o.props.get(k, 0).is_some() {
                continue;
            }
            let value = if v.fits(p.field.value_type()) {
                (*v).clone()
            } else {
                empty_value(p.field)
            };
            out.push(Change::SetProp {
                id: o.id,
                key: (*k).clone(),
                slot: 0,
                value: Some(value),
            });
        }
    }
    out
}

/// The changes giving new part `id` (not yet in `doc`) the properties `props` (PART-020
/// "assign automatically for new parts").
pub fn for_new(doc: &Document, id: ObjectId, props: &[(String, Value)]) -> Vec<Change> {
    props
        .iter()
        .filter_map(|(k, v)| {
            let p = up::find(doc, k).filter(|p| p.is_part_property() && !p.do_not_use)?;
            let value = if v.fits(p.field.value_type()) {
                v.clone()
            } else {
                empty_value(p.field)
            };
            Some(Change::SetProp {
                id,
                key: k.clone(),
                slot: 0,
                value: Some(value),
            })
        })
        .collect()
}

/// Globally assign (PART-020): `props` to every part of the database.
pub fn assign_globally(doc: &Document, props: &[(String, Value)]) -> Vec<Change> {
    let ids: Vec<ObjectId> = parts::parts(doc).map(|o| o.id).collect();
    assign(doc, &ids, props)
}

/// The part properties `part` has: (property, value), in name order.
pub fn of_part(doc: &Document, part: &Object) -> Vec<(UserProperty, Value)> {
    up::all(doc)
        .into_iter()
        .filter(|p| p.is_part_property())
        .filter_map(|p| part.props.get(&p.name, 0).cloned().map(|v| (p, v)))
        .collect()
}

/// The values `part` holds under keys the database defines no property for, such as data
/// imported from older databases: the keys "Configure properties" is offered for.
pub fn undefined(registry: &crate::props::PropertyRegistry, part: &Object) -> Vec<String> {
    let mut v: Vec<String> = part
        .props
        .iter()
        .filter(|(k, _, _)| k.contains('.') && registry.get(parts::CLASS, k).is_none())
        .map(|(k, _, _)| k.to_string())
        .collect();
    v.sort();
    v.dedup();
    v
}

/// One legacy free property: its displayed name and unit, and the parts and positions
/// holding it with their values (PART-020).
#[derive(Debug, Clone, PartialEq)]
pub struct FreeProperty {
    pub name: String,
    pub unit: String,
    /// (part, slot, value).
    pub users: Vec<(ObjectId, u16, MlText)>,
}

impl FreeProperty {
    /// The positions it is held at, each once.
    pub fn positions(&self) -> Vec<u16> {
        let mut v: Vec<u16> = self.users.iter().map(|(_, s, _)| *s).collect();
        v.sort_unstable();
        v.dedup();
        v
    }

    /// Its distinct values in `lang`.
    pub fn values(&self, lang: &Lang) -> Vec<String> {
        let mut v: Vec<String> = self
            .users
            .iter()
            .filter_map(|(_, _, m)| m.get(lang, lang).map(str::to_string))
            .collect();
        v.sort();
        v.dedup();
        v
    }
}

fn ml_first(m: &MlText, lang: &Lang) -> String {
    m.get(lang, lang).unwrap_or("").to_string()
}

/// The free properties of the database's parts, by displayed name (in `lang`) and unit.
pub fn free_properties(doc: &Document, lang: &Lang) -> Vec<FreeProperty> {
    let mut found: BTreeMap<(String, String), FreeProperty> = BTreeMap::new();
    for o in parts::parts(doc) {
        for (k, slot, v) in o.props.iter() {
            if k != FREE_NAME_KEY {
                continue;
            }
            let name = match v {
                Value::MlText(m) => ml_first(m, lang),
                other => other.as_text().unwrap_or("").to_string(),
            };
            if name.trim().is_empty() {
                continue;
            }
            let unit = o
                .props
                .get(FREE_UNIT_KEY, slot)
                .and_then(Value::as_text)
                .unwrap_or("")
                .to_string();
            let value = match o.props.get(FREE_VALUE_KEY, slot) {
                Some(Value::MlText(m)) => m.clone(),
                Some(other) => MlText::single(lang.clone(), other.as_text().unwrap_or("")),
                None => MlText::default(),
            };
            found
                .entry((name.clone(), unit.clone()))
                .or_insert_with(|| FreeProperty {
                    name,
                    unit,
                    users: Vec::new(),
                })
                .users
                .push((o.id, slot, value));
        }
    }
    found.into_values().collect()
}

/// A free property's value as a value of `field`; `None` when it does not read as one (a
/// number that is not one, say).
fn convert(m: &MlText, unit: &str, field: FieldType, lang: &Lang) -> Option<Value> {
    let text = ml_first(m, lang);
    let t = text.trim();
    match field {
        FieldType::MlText => Some(Value::MlText(m.clone())),
        FieldType::Text => Some(Value::Text(text.clone())),
        FieldType::ValueWithUnit if unit.is_empty() => Some(Value::Text(text.clone())),
        FieldType::ValueWithUnit => Some(Value::Text(format!("{t} {unit}"))),
        FieldType::Integer => t.parse().ok().map(Value::Int),
        FieldType::Decimal => t.replace(',', ".").parse().ok().map(Value::Dec),
        FieldType::Bool => match t.to_lowercase().as_str() {
            "1" | "yes" | "true" | "on" => Some(Value::Bool(true)),
            "0" | "no" | "false" | "off" | "" => Some(Value::Bool(false)),
            _ => None,
        },
        FieldType::Date => crate::datetime::parse_date(t).map(Value::DateTime),
    }
}

/// What migrating a free property does: create `target` when the database lacks it (a new
/// identifying name), then give every part holding the free property the target's value
/// from it. Values a part has stay; the free property stays (PART-020). Also the parts
/// whose value does not read as the target's field type.
pub fn migrate(
    doc: &Document,
    root: ObjectId,
    free: &FreeProperty,
    target: &UserProperty,
    lang: &Lang,
) -> Result<(Vec<Change>, Vec<ObjectId>), String> {
    let mut out = Vec::new();
    let target = match up::find(doc, &target.name) {
        Some(p) if !p.is_part_property() => {
            return Err(format!("{} is not a part property", p.name));
        }
        Some(p) => p,
        None => {
            let (_, c) = up::create(doc, root, target)?;
            out.push(c);
            target.clone()
        }
    };
    let mut failed = Vec::new();
    for (id, _, value) in &free.users {
        let Some(o) = doc.get(*id) else { continue };
        if o.props.get(&target.name, 0).is_some() {
            continue;
        }
        match convert(value, &free.unit, target.field, lang) {
            Some(v) => out.push(Change::SetProp {
                id: *id,
                key: target.name.clone(),
                slot: 0,
                value: Some(v),
            }),
            None => failed.push(*id),
        }
    }
    Ok((out, failed))
}

/// Deleting a free property (PART-020): its name, value and unit go from every part holding
/// it.
pub fn delete_free(free: &FreeProperty) -> Vec<Change> {
    free.users
        .iter()
        .flat_map(|(id, slot, _)| {
            [FREE_NAME_KEY, FREE_VALUE_KEY, FREE_UNIT_KEY].map(|k| Change::SetProp {
                id: *id,
                key: k.into(),
                slot: *slot,
                value: None,
            })
        })
        .collect()
}

/// The definitions storing `stored` parts in `project` brings (EDT-054): each part property
/// of `central` they hold a value of that the project lacks, as a read-only copy under the
/// project `root`.
pub fn carry_definitions(
    project: &Document,
    root: ObjectId,
    central: &Document,
    stored: &[&Object],
) -> Vec<Change> {
    let mut out = Vec::new();
    for p in up::all(central)
        .into_iter()
        .filter(|p| p.is_part_property())
    {
        if up::find(project, &p.name).is_some()
            || !stored.iter().any(|o| o.props.get(&p.name, 0).is_some())
        {
            continue;
        }
        let copy = UserProperty {
            from_parts: true,
            ..p
        };
        let mut o = Object::new(up::CLASS);
        o.parent = Some(root);
        let mut scratch = Document::new();
        if let Ok((_, Change::Insert(made))) = up::create(&scratch, root, &copy) {
            o.props = made.props;
        }
        scratch.insert(o.clone());
        out.push(Change::Insert(o));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Session;
    use crate::props::PropertyRegistry;

    fn db() -> (Session, ObjectId, ObjectId) {
        let mut s = Session::new(Document::new(), PropertyRegistry::standard())
            .with_rules(Box::new(parts::Rules));
        let root = parts::new_database("Parts");
        let root_id = root.id;
        s.commit_system("db", vec![Change::Insert(root)]).unwrap();
        let (p, c) = parts::new_part(&s.doc, root_id, "P1", "").unwrap();
        s.commit("part", vec![c]).unwrap();
        (s, root_id, p)
    }

    fn property(s: &mut Session, root: ObjectId, name: &str, field: FieldType) {
        let p = UserProperty {
            field,
            ..UserProperty::for_parts(name)
        };
        let (_, c) = up::create(&s.doc, root, &p).unwrap();
        s.commit("property", vec![c]).unwrap();
    }

    #[test]
    fn part_properties_live_on_parts_only_and_on_references_when_asked() {
        // EDT-054 acceptance: a part-level property is defined for parts (and so filters
        // and lists them).
        let (mut s, root, p) = db();
        let mut both = UserProperty::for_parts("Acme.Color");
        both.assignments.push(crate::function::CLASS.into());
        assert!(up::create(&s.doc, root, &both).is_err(), "parts only");
        let mut refs = UserProperty::for_parts("Acme.Color");
        refs.part_references = true;
        let (_, c) = up::create(&s.doc, root, &refs).unwrap();
        s.commit("p", vec![c]).unwrap();
        assert!(s.registry.get(parts::CLASS, "Acme.Color").is_some());
        assert!(
            s.registry
                .get(crate::part_reference::CLASS, "Acme.Color")
                .is_some()
        );
        assert!(
            s.registry
                .get(crate::function::CLASS, "Acme.Color")
                .is_none()
        );
        s.commit(
            "v",
            vec![Change::set(p, "Acme.Color", Value::Text("red".into()))],
        )
        .unwrap();
        assert_eq!(up::usage(&s.doc, "Acme.Color"), 1);
    }

    #[test]
    fn assigning_a_scheme_never_overwrites_values() {
        // PART-020: Assign scheme appends the scheme's properties; existing properties
        // and their values stay. Globally assign reaches every part.
        let (mut s, root, p) = db();
        property(&mut s, root, "Acme.Color", FieldType::Text);
        property(&mut s, root, "Acme.Rating", FieldType::Integer);
        s.commit(
            "v",
            vec![Change::set(p, "Acme.Color", Value::Text("red".into()))],
        )
        .unwrap();
        let mut set = default_schemes();
        let values = BTreeMap::from([
            ("Acme.Color".to_string(), Value::Text("blue".into())),
            ("Acme.Rating".to_string(), Value::Text("oops".into())),
            ("Acme.Unknown".to_string(), Value::Text("x".into())),
            (AUTO_KEY.to_string(), Value::Bool(true)),
        ]);
        let sc = set
            .create("Mine", "", crate::scheme::SchemeOrigin::User, values)
            .unwrap()
            .clone();
        let changes = assign(&s.doc, &[p], &entries(&sc));
        assert_eq!(changes.len(), 1, "only the missing, known property");
        s.commit("assign", changes).unwrap();
        let o = s.doc.get(p).unwrap();
        assert_eq!(o.text("Acme.Color"), "red");
        assert_eq!(
            o.get("Acme.Rating"),
            Some(&Value::Int(0)),
            "unfit value: empty"
        );
        assert_eq!(of_part(&s.doc, o).len(), 2);
        let (p2, c) = parts::new_part(&s.doc, root, "P2", "").unwrap();
        s.commit("part", vec![c]).unwrap();
        assert_eq!(automatic(&set).len(), 3);
        let g = assign_globally(&s.doc, &automatic(&set));
        assert!(g.iter().all(|c| c.target() == p2));
        assert_eq!(g.len(), 2);
    }

    #[test]
    fn migrating_a_free_property_keeps_it_and_fills_the_new_one() {
        // PART-020 acceptance: migrate a free property to a new name: affected parts gain
        // the new property with the old value; the free property remains.
        let (mut s, root, p) = db();
        let en = Lang::new("en");
        let ml = |t: &str| Value::MlText(MlText::single(Lang::new("en"), t));
        s.commit(
            "free",
            vec![
                Change::SetProp {
                    id: p,
                    key: FREE_NAME_KEY.into(),
                    slot: 3,
                    value: Some(ml("Weight")),
                },
                Change::SetProp {
                    id: p,
                    key: FREE_VALUE_KEY.into(),
                    slot: 3,
                    value: Some(ml("12")),
                },
                Change::SetProp {
                    id: p,
                    key: FREE_UNIT_KEY.into(),
                    slot: 3,
                    value: Some(Value::Text("kg".into())),
                },
            ],
        )
        .unwrap();
        let free = free_properties(&s.doc, &en);
        assert_eq!(free.len(), 1);
        assert_eq!(
            (free[0].name.as_str(), free[0].unit.as_str()),
            ("Weight", "kg")
        );
        assert_eq!(free[0].positions(), [3]);
        assert_eq!(free[0].values(&en), ["12"]);
        let target = UserProperty {
            field: FieldType::Decimal,
            ..UserProperty::for_parts("Acme.Weight")
        };
        let (changes, failed) = migrate(&s.doc, root, &free[0], &target, &en).unwrap();
        assert!(failed.is_empty());
        s.commit("migrate", changes).unwrap();
        // One step: undone and redone whole.
        s.undo().unwrap();
        assert!(up::find(&s.doc, "Acme.Weight").is_none());
        s.redo().unwrap();
        let o = s.doc.get(p).unwrap();
        assert_eq!(o.get("Acme.Weight"), Some(&Value::Dec(12.0)));
        assert!(
            o.props.get(FREE_NAME_KEY, 3).is_some(),
            "the free property remains"
        );
        // Deleting removes it from the parts.
        s.commit("delete", delete_free(&free[0])).unwrap();
        assert!(free_properties(&s.doc, &en).is_empty());
    }

    #[test]
    fn stored_parts_bring_their_property_definitions_read_only() {
        // EDT-054: part properties appear in the project after storing, read-only.
        let (mut s, root, p) = db();
        property(&mut s, root, "Acme.Color", FieldType::Text);
        property(&mut s, root, "Acme.Unused", FieldType::Text);
        s.commit(
            "v",
            vec![Change::set(p, "Acme.Color", Value::Text("red".into()))],
        )
        .unwrap();
        let mut project = Document::new();
        let proj = Object::new(crate::props::class::PROJECT);
        let proj_id = proj.id;
        project.insert(proj);
        let part = s.doc.get(p).unwrap();
        let changes = carry_definitions(&project, proj_id, &s.doc, &[part]);
        assert_eq!(changes.len(), 1, "only the property the part holds");
        let Change::Insert(o) = &changes[0] else {
            panic!()
        };
        let copy = UserProperty::of(o).unwrap();
        assert!(copy.from_parts && copy.is_part_property());
        project.insert(o.clone());
        assert!(
            up::update(&project, &copy).is_err(),
            "read-only in the project"
        );
        assert!(carry_definitions(&project, proj_id, &s.doc, &[part]).is_empty());
    }
}
