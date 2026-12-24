//! The cloud parts library's rules (T9.11, ADR-0150; spec CLD-060 … CLD-069), as plain
//! functions the server enforces and the client shows: number display, document names,
//! variants, validation and the accessory rules.

use crate::cloud::{ElementContent, ElementKind, LibraryEntry, LibrarySettings};
use crate::part_structure::IS_ACCESSORY_KEY;
use crate::props::PropertyRegistry;
use crate::value::Lang;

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
pub fn carried(def: &crate::props::PropertyDef) -> bool {
    !(def.value_type == crate::value::ValueType::DateTime
        && def.editor != crate::props::Editor::Date)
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
        let lang = Lang("en".into());
        for (k, text) in &c.properties {
            // An indexed property's value lies under `key[slot]`.
            match registry.get(crate::parts::CLASS, crate::settings::split_index(k).0) {
                None => out.push(format!("{k} is no part property")),
                Some(def) => {
                    if let Err(e) = crate::props::parse_value(def, text, None, &lang) {
                        out.push(format!("{k}: {e}"));
                    }
                }
            }
        }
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
