//! The cloud parts library's rules (T9.11, ADR-0150; spec CLD-060 … CLD-069), as plain
//! functions the server enforces and the client shows: number display, document names,
//! variants, validation and the accessory rules.

use std::collections::BTreeMap;

use crate::cloud::{ElementContent, ElementKind, LibraryElement, LibraryEntry, LibrarySettings};
use crate::command::{Change, Session};
use crate::object::{Document, Object, ObjectId};
use crate::part_structure::{
    ACC_PART_KEY, ACC_VARIANT_KEY, ACCESSORIES, IS_ACCESSORY_KEY, PLACEMENT_CLASS,
    PLACEMENT_NAME_KEY, PLACEMENT_POSITION_KEY, PLACEMENT_ROW_CLASS, PLACEMENT_ROWS,
    PLACEMENT_VARIANT_KEY,
};
use crate::parts::{self, NUMBER_KEY, VARIANT_KEY};
use crate::parts_exchange::{self, Assignment, Behaviour, Element, LengthUnit};
use crate::props::PropertyRegistry;
use crate::settings::{index_key, split_index};
use crate::value::{DisplayFormat, Lang, Value};

/// `value` as the library shows it (CLD-060): the chosen decimal separator and places.
pub fn format_number(value: f64, settings: &LibrarySettings) -> String {
    let text = format!("{value:.*}", usize::from(settings.places));
    if settings.comma {
        text.replace('.', ",")
    } else {
        text
    }
}

/// A document name as stored (CLD-068): `/ : * ? " < > |` refused, runs of slashes collapsed
/// (a slash only separates folders in the name).
pub fn document_name(name: &str) -> Result<String, String> {
    let n = name.trim();
    if n.is_empty() {
        return Err("A document needs a name".into());
    }
    if let Some(c) = n
        .chars()
        .find(|c| matches!(c, ':' | '*' | '?' | '"' | '<' | '>' | '|') || c.is_control())
    {
        return Err(format!("A document name may not contain {c}"));
    }
    let mut out = String::with_capacity(n.len());
    for c in n.chars() {
        if c == '/' && out.ends_with('/') {
            continue;
        }
        out.push(c);
    }
    let out = out.trim_matches('/').to_string();
    if out.is_empty() {
        return Err("A document needs a name".into());
    }
    Ok(out)
}

/// A part variant's name (CLD-062): the first is "1", others at most three characters.
pub fn variant(name: &str) -> Result<String, String> {
    let v = name.trim();
    if v.is_empty() {
        return Ok("1".into());
    }
    if v.chars().count() > 3 {
        return Err(format!("Variant {v} is longer than three characters"));
    }
    Ok(v.to_string())
}

/// Whether a part's content flags it as an accessory (PART-022).
pub fn is_accessory(content: &ElementContent) -> bool {
    content
        .properties
        .get(IS_ACCESSORY_KEY)
        .is_some_and(|v| matches!(v.trim().to_lowercase().as_str(), "yes" | "true" | "1"))
}

/// Why content `c` of a `kind` element cannot be stored at all (CLD-063, CLD-069): a part
/// flagged as accessory owning accessories, or a list naming a part that is not an accessory.
/// `accessory` tells whether a named part is flagged as one.
pub fn refusal(
    kind: ElementKind,
    c: &ElementContent,
    accessory: impl Fn(&LibraryEntry) -> Option<bool>,
) -> Option<String> {
    match kind {
        ElementKind::Part if is_accessory(c) && !c.entries.is_empty() => {
            Some("A part that is an accessory cannot have accessories".into())
        }
        ElementKind::AccessoryList => c.entries.iter().find_map(|e| match accessory(e) {
            Some(true) => None,
            Some(false) => Some(format!(
                "{} ({}) is not an accessory: only accessories go into a list",
                e.part, e.variant
            )),
            None => Some(format!("There is no part {} ({})", e.part, e.variant)),
        }),
        _ => None,
    }
}

/// Whether the library carries property `def` (ADR-0150): everything a person can type, not
/// the date stamps the program keeps itself (creation and modification dates), which each side
/// sets anew.
fn carried(def: &crate::props::PropertyDef) -> bool {
    !(def.value_type == crate::value::ValueType::DateTime
        && def.editor != crate::props::Editor::Date)
}

/// The language library texts are kept in.
fn language() -> Lang {
    Lang("en".into())
}

/// What the library keeps of part `part` of parts database `doc` (ADR-0150): every value a
/// person can type, one of several under `key[slot]`, and its accessories.
pub fn content_of(doc: &Document, registry: &PropertyRegistry, part: &Object) -> ElementContent {
    let format = DisplayFormat::new(language(), language());
    ElementContent {
        properties: part
            .props
            .iter()
            .filter(|(k, _, _)| {
                ![NUMBER_KEY, VARIANT_KEY].contains(k)
                    && registry.get(parts::CLASS, k).is_some_and(carried)
            })
            .map(|(k, slot, v)| (index_key(k, slot.into()), v.display(&format)))
            .collect(),
        entries: ACCESSORIES
            .of(doc, part.id)
            .iter()
            .map(|r| LibraryEntry {
                part: r.text(ACC_PART_KEY).to_string(),
                variant: r.text(ACC_VARIANT_KEY).to_string(),
            })
            .collect(),
        document: None,
    }
}

/// Writes part `number`, `variant` with `content` into the parts database of `session`: one
/// that is there gets the given values and other accessories, any other is added. Returns the
/// part and what of the content could not be read.
pub fn write_part(
    session: &mut Session,
    root: ObjectId,
    number: &str,
    variant: &str,
    content: &ElementContent,
) -> Result<(ObjectId, Vec<String>), String> {
    let named = |e: String| format!("{number} ({variant}): {e}");
    let mut problems = Vec::new();
    let mut changes = Vec::new();
    let id = match parts::find(&session.doc, number, variant) {
        Some(existing) => {
            let rows = ACCESSORIES.of(&session.doc, existing.id);
            changes.extend(rows.iter().map(|r| Change::Remove(r.id)));
            existing.id
        }
        None => {
            let (id, insert) = parts::new_part(&session.doc, root, number, variant)?;
            changes.push(insert);
            id
        }
    };
    for (key, text) in &content.properties {
        let (name, slot) = split_index(key);
        if [NUMBER_KEY, VARIANT_KEY].contains(&name) {
            continue;
        }
        match value_of(&session.registry, key, text) {
            Ok(Some(value)) => changes.push(Change::SetProp {
                id,
                key: name.to_string(),
                slot: slot as u16,
                value: Some(value),
            }),
            Ok(None) => {}
            Err(e) => problems.push(named(e)),
        }
    }
    let commit = |session: &mut Session, changes| {
        session
            .commit("Library part", changes)
            .map_err(|e| named(e.to_string()))
    };
    commit(session, changes)?;
    for entry in &content.entries {
        let (_, row) = ACCESSORIES.add(
            &session.doc,
            id,
            &[
                (ACC_PART_KEY, Value::Text(entry.part.clone())),
                (ACC_VARIANT_KEY, Value::Text(entry.variant.clone())),
            ],
        );
        commit(session, vec![row])?;
    }
    Ok((id, problems))
}

/// Writes the parts among `elements` (see [`write_part`]) and returns how many.
pub fn write_parts(
    session: &mut Session,
    root: ObjectId,
    elements: &[LibraryElement],
) -> Result<usize, String> {
    let mut problems = Vec::new();
    let mut written = 0;
    for e in elements.iter().filter(|e| e.kind == ElementKind::Part) {
        problems.extend(write_part(session, root, &e.key, &e.variant, &e.content)?.1);
        written += 1;
    }
    if problems.is_empty() {
        Ok(written)
    } else {
        Err(problems.join("; "))
    }
}

/// The value of property `key` (`key[slot]` for one of several) that `text` says.
fn value_of(registry: &PropertyRegistry, key: &str, text: &str) -> Result<Option<Value>, String> {
    let (name, slot) = split_index(key);
    let def = registry
        .get(parts::CLASS, name)
        .filter(|d| u16::try_from(slot).is_ok_and(|s| d.slots.accepts(s)))
        .ok_or_else(|| format!("{key} is no part property"))?;
    crate::props::parse_value(def, text, None, &language()).map_err(|e| format!("{key}: {e}"))
}

/// Whether `text` can be read as a value of part property `key`.
pub fn reads(registry: &PropertyRegistry, key: &str, text: &str) -> bool {
    value_of(registry, key, text).is_ok()
}

/// What the library keeps of accessory placement `placement` of `doc` (CLD-069): its
/// properties, and those of its row `n` under `key[n]`.
pub fn placement_content(
    doc: &Document,
    registry: &PropertyRegistry,
    placement: &Object,
) -> ElementContent {
    let format = DisplayFormat::new(language(), language());
    let texts = |o: &Object, row: usize| -> Vec<(String, String)> {
        o.props
            .iter()
            .filter(|(k, slot, _)| {
                *slot == 0
                    && ![PLACEMENT_NAME_KEY, PLACEMENT_POSITION_KEY].contains(k)
                    && registry.get(&o.class, k).is_some_and(|d| !d.read_only)
            })
            .map(|(k, _, v)| (index_key(k, row), v.display(&format)))
            .collect()
    };
    let mut properties: BTreeMap<String, String> = texts(placement, 0).into_iter().collect();
    for (n, row) in PLACEMENT_ROWS.of(doc, placement.id).iter().enumerate() {
        properties.extend(texts(row, n + 1));
        // A row without a value of its own still counts.
        properties
            .entry(index_key(PLACEMENT_VARIANT_KEY, n + 1))
            .or_default();
    }
    ElementContent {
        properties,
        ..Default::default()
    }
}

/// Writes accessory placement `name` with `content` into the parts database of `session`,
/// which has none of that name. Returns it and what could not be read.
pub fn write_placement(
    session: &mut Session,
    root: ObjectId,
    name: &str,
    content: &ElementContent,
) -> Result<(ObjectId, Vec<String>), String> {
    let mut problems = Vec::new();
    let mut placement = Object::new(PLACEMENT_CLASS);
    placement.parent = Some(root);
    placement
        .props
        .insert_raw(PLACEMENT_NAME_KEY, 0, Value::Text(name.into()));
    let mut rows: BTreeMap<usize, Object> = BTreeMap::new();
    for (key, text) in &content.properties {
        let (key, row) = split_index(key);
        let o = match row {
            0 => &mut placement,
            n => rows
                .entry(n)
                .or_insert_with(|| Object::new(PLACEMENT_ROW_CLASS)),
        };
        let read = session
            .registry
            .get(&o.class, key)
            .ok_or_else(|| "no property of a placement".to_string())
            .and_then(|d| crate::props::parse_value(d, text, None, &language()));
        match read {
            Ok(Some(v)) => {
                o.props.insert_raw(key, 0, v);
            }
            Ok(None) => {}
            Err(e) => problems.push(format!("{name}: {key}: {e}")),
        }
    }
    let id = placement.id;
    let mut changes = vec![Change::Insert(placement)];
    for (n, mut row) in rows.into_values().enumerate() {
        row.parent = Some(id);
        row.props
            .insert_raw(PLACEMENT_POSITION_KEY, 0, Value::Int(n as i64 + 1));
        changes.push(Change::Insert(row));
    }
    session
        .commit("Library placement", changes)
        .map_err(|e| format!("{name}: {e}"))?;
    Ok((id, problems))
}

/// The name of an element's version (CLD-062, CLD-067): its `releases`th release, or the
/// draft that follows it.
pub fn version(releases: i64, draft: bool) -> String {
    format!("{releases}.{}", u8::from(draft))
}

/// Where a document came from, when it was not uploaded: "catalog" (CLD-068).
pub const ORIGIN_KEY: &str = "library.origin";

/// What an accessory list or a document is for, in words.
pub const DESCRIPTION_KEY: &str = "library.description";

/// The user-defined properties parts `ids` of `doc` have values of, as a parts package without
/// parts.
pub fn definitions(doc: &Document, ids: &[ObjectId]) -> Element {
    let mut pkg = parts_exchange::export(doc, ids, false, LengthUnit::Mm);
    only_definitions(&mut pkg);
    pkg
}

/// Leaves only the property definitions of `pkg`.
fn only_definitions(pkg: &mut Element) {
    pkg.children
        .retain(|e| e.name == parts_exchange::DEFINITION_ELEMENT);
}

/// Adds the property definitions of `pkg` to the parts database of `session`. A property of
/// the same name stays as it is there (CLD-067).
pub fn add_definitions(session: &mut Session, root: ObjectId, pkg: &Element) -> Result<(), String> {
    let mut pkg = pkg.clone();
    only_definitions(&mut pkg);
    let import = parts_exchange::import(
        &session.doc,
        &session.registry,
        root,
        &pkg,
        Behaviour::AddNew,
        &Assignment::default(),
    )?;
    if let Some(w) = import.warnings.first() {
        return Err(w.clone());
    }
    if import.changes.is_empty() {
        return Ok(());
    }
    session
        .commit("Property definitions", import.changes)
        .map_err(|e| e.to_string())
}

/// Why `kind` element `key` with content `c` is Invalid (CLD-064); empty when Valid. Part
/// properties are read with each property's own parser, so an unknown unit is a problem.
pub fn problems(
    kind: ElementKind,
    key: &str,
    c: &ElementContent,
    registry: &PropertyRegistry,
) -> Vec<String> {
    let mut out = Vec::new();
    if key.trim().is_empty() {
        out.push(match kind {
            ElementKind::Part => "The part number is missing".to_string(),
            _ => "The name is missing".to_string(),
        });
    }
    if kind == ElementKind::Document && c.document.is_none() {
        out.push("The document has no file".into());
    }
    if kind == ElementKind::Part {
        out.extend(
            c.properties
                .iter()
                .filter_map(|(k, text)| value_of(registry, k, text).err()),
        );
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_comma_setting_shows_one_comma_five() {
        // CLD-060 AC.
        let comma = LibrarySettings {
            comma: true,
            places: 1,
            ..Default::default()
        };
        assert_eq!(format_number(1.5, &comma), "1,5");
        assert_eq!(format_number(1.5, &LibrarySettings::default()), "1.50");
    }

    #[test]
    fn document_names_and_variants() {
        // CLD-068 AC: a name containing ? is rejected.
        assert!(document_name("data?sheet.pdf").is_err());
        for bad in [":", "*", "\"", "<", ">", "|"] {
            assert!(document_name(&format!("a{bad}b")).is_err(), "{bad}");
        }
        assert_eq!(
            document_name("sheets///motor.pdf").unwrap(),
            "sheets/motor.pdf"
        );
        assert_eq!(variant("").unwrap(), "1");
        assert_eq!(variant("ABC").unwrap(), "ABC");
        assert!(variant("ABCD").is_err());
    }

    #[test]
    fn accessories_and_validity() {
        let flagged = ElementContent {
            properties: [(IS_ACCESSORY_KEY.to_string(), "yes".to_string())].into(),
            entries: vec![LibraryEntry {
                part: "X".into(),
                variant: "1".into(),
            }],
            document: None,
        };
        assert!(refusal(ElementKind::Part, &flagged, |_| Some(true)).is_some());
        // CLD-069 AC: a part that is no accessory goes into no list.
        let list = ElementContent {
            entries: flagged.entries.clone(),
            ..Default::default()
        };
        assert!(refusal(ElementKind::AccessoryList, &list, |_| Some(false)).is_some());
        assert!(refusal(ElementKind::AccessoryList, &list, |_| Some(true)).is_none());
        // CLD-064 AC: an unknown unit makes the element Invalid.
        let r = PropertyRegistry::standard();
        let odd = ElementContent {
            properties: [("part.active_power".to_string(), "12 furlongs".to_string())].into(),
            ..Default::default()
        };
        assert!(!problems(ElementKind::Part, "P1", &odd, &r).is_empty());
        let fine = ElementContent {
            properties: [("part.active_power".to_string(), "12 kW".to_string())].into(),
            ..Default::default()
        };
        let p = problems(ElementKind::Part, "P1", &fine, &r);
        assert!(p.is_empty(), "{p:?}");
        assert!(!problems(ElementKind::Part, " ", &fine, &r).is_empty());
        // Date stamps stay on each side; typed dates travel.
        let stamp = r.get("part", "part.modification_date").unwrap();
        assert!(!carried(stamp));
        assert!(carried(r.get("part", "part.type_number").unwrap()));
    }
}
