//! Segment definitions and segment templates as XML files (PRE-006, PRE-031; ADR-0277).
//!
//! The elements are the fields of the exchanged data, list entries are `item` elements, and
//! an attribute says what is not text:
//!
//! ```xml
//! <segment_definitions>
//!   <item>
//!     <name>ACME.Pump</name>
//!     <basic type="number">1</basic>
//!     <do_not_use type="bool">false</do_not_use>
//!     <insert_in type="list"><item>ACME.Hall</item></insert_in>
//!   </item>
//! </segment_definitions>
//! ```

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Map, Number, Value};

use seized_core::segment_template::Template;
use seized_core::segments::Definition;

use crate::management::xml_escape;

const DEFINITIONS: &str = "segment_definitions";
const TEMPLATES: &str = "segment_templates";

/// `list` as an XML document, leaving out the ones marked "do not use anymore" (PRE-006).
pub fn definitions_to_xml(list: &[Definition]) -> String {
    let used: Vec<&Definition> = list.iter().filter(|d| !d.do_not_use).collect();
    to_xml(DEFINITIONS, &used)
}

/// The definitions of an XML document written by [`definitions_to_xml`].
pub fn definitions_from_xml(text: &str) -> Result<Vec<Definition>, String> {
    from_xml(DEFINITIONS, text).map_err(|e| format!("Not a segment definitions file: {e}"))
}

/// `list` as an XML document.
pub fn templates_to_xml(list: &[Template]) -> String {
    to_xml(TEMPLATES, &list)
}

/// The templates of an XML document written by [`templates_to_xml`].
pub fn templates_from_xml(text: &str) -> Result<Vec<Template>, String> {
    from_xml(TEMPLATES, text).map_err(|e| format!("Not a segment templates file: {e}"))
}

fn to_xml(root: &str, list: &impl Serialize) -> String {
    let mut out = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    out.push_str(&format!("<{root}>\n"));
    if let Ok(Value::Array(items)) = serde_json::to_value(list) {
        for v in &items {
            write(&mut out, "item", v, 1);
        }
    }
    out.push_str(&format!("</{root}>\n"));
    out
}

/// Writes `v` as element `tag`; a name no element can have goes into an attribute.
fn write(out: &mut String, tag: &str, v: &Value, depth: usize) {
    let pad = "  ".repeat(depth);
    let plain = tag
        .chars()
        .enumerate()
        .all(|(k, c)| c == '_' || c.is_ascii_alphabetic() || k > 0 && c.is_ascii_digit());
    let (open, tag) = if plain && !tag.is_empty() {
        (tag.to_string(), tag)
    } else {
        (format!("entry key=\"{}\"", xml_escape(tag)), "entry")
    };
    let mut one = |kind: &str, text: &str| {
        let kind = if kind.is_empty() {
            String::new()
        } else {
            format!(" type=\"{kind}\"")
        };
        out.push_str(&format!("{pad}<{open}{kind}>{text}</{tag}>\n"));
    };
    match v {
        Value::Null => one("none", ""),
        Value::Bool(b) => one("bool", if *b { "true" } else { "false" }),
        Value::Number(n) => one("number", &n.to_string()),
        Value::String(s) => one("", &xml_escape(s)),
        Value::Array(items) => {
            out.push_str(&format!("{pad}<{open} type=\"list\">\n"));
            for i in items {
                write(out, "item", i, depth + 1);
            }
            out.push_str(&format!("{pad}</{tag}>\n"));
        }
        Value::Object(fields) => {
            out.push_str(&format!("{pad}<{open} type=\"fields\">\n"));
            for (k, f) in fields {
                write(out, k, f, depth + 1);
            }
            out.push_str(&format!("{pad}</{tag}>\n"));
        }
    }
}

fn from_xml<T: DeserializeOwned>(root: &str, text: &str) -> Result<Vec<T>, String> {
    let doc = roxmltree::Document::parse(text).map_err(|e| e.to_string())?;
    let r = doc.root_element();
    if r.tag_name().name() != root {
        return Err(format!("its root is {}", r.tag_name().name()));
    }
    r.children()
        .filter(|n| n.is_element())
        .map(|n| serde_json::from_value(read(n)?).map_err(|e| e.to_string()))
        .collect()
}

fn read(n: roxmltree::Node<'_, '_>) -> Result<Value, String> {
    let text = || n.text().unwrap_or("");
    let below = || n.children().filter(|c| c.is_element());
    let bad = || format!("{} does not read: {}", n.tag_name().name(), text());
    Ok(match n.attribute("type").unwrap_or("") {
        "none" => Value::Null,
        "bool" => Value::Bool(text().trim() == "true"),
        "number" => Value::Number(text().trim().parse::<Number>().map_err(|_| bad())?),
        "list" => Value::Array(below().map(read).collect::<Result<_, _>>()?),
        "fields" => {
            let mut m = Map::new();
            for c in below() {
                let key = c.attribute("key").unwrap_or(c.tag_name().name());
                m.insert(key.to_string(), read(c)?);
            }
            Value::Object(m)
        }
        "" => Value::String(text().to_string()),
        other => return Err(format!("unknown type {other}")),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use seized_core::segment_template::Kind;
    use seized_core::segments::{Basic, PropertyRow};
    use seized_core::value::{Lang, MlText, Value as V};

    #[test]
    fn definitions_round_trip_without_the_deprecated() {
        // PRE-006: "export (selected definitions to XML, deprecated ones skipped)".
        let mut d = Definition::builtin(Basic::PlanningObject);
        d.name = "ACME.Pump".into();
        d.displayed = MlText::single(Lang::new("de"), "Pumpe <groß> & \"rot\"");
        d.sign = " ".into();
        d.format = "[[elements]]\nkind = \"separator\"\n".into();
        d.config.counting.increment = 0.5;
        d.config.properties.push(PropertyRow {
            default: Some(V::Dec(1.5)),
            ..PropertyRow::new("calculation_value")
        });
        let mut old = d.clone();
        old.name = "ACME.Old".into();
        old.do_not_use = true;
        let text = definitions_to_xml(&[d.clone(), old]);
        assert_eq!(definitions_from_xml(&text).unwrap(), [d]);
        assert!(definitions_from_xml("<segment_templates/>").is_err());
        assert!(definitions_from_xml("[]").is_err());
    }

    #[test]
    fn templates_round_trip() {
        let t = Template {
            name: "Pump 1".into(),
            description: "line 1\nline 2".into(),
            kind: Kind::Segment,
            definition: "ACME.Pump".into(),
            values: [
                ("ACME.my-value".to_string(), V::Bool(true)),
                ("material".to_string(), V::Text(String::new())),
            ]
            .into(),
            parts: vec![("P-1".into(), "2".into())],
            children: vec!["Motor".into()],
        };
        let back = templates_from_xml(&templates_to_xml(std::slice::from_ref(&t))).unwrap();
        assert_eq!(back, [t]);
    }
}
