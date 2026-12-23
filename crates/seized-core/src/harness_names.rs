//! Name templates with counters (T10.77; spec HDOC-075): per document and item type, a
//! pattern of fixed characters and `?` places, a start value and the next value to give.
//! Each placed object of the type takes the next free value and moves the counter on; Reset
//! moves it back to the start.
//!
//! A `?` place holds a digit or a letter and counts in its own kind: digits roll 9 to 0,
//! letters Z to A (z to a), each carrying into the place on its left, so `sp_000AA3` is
//! followed by `sp_000AA4` and `sp_000AA9` by `sp_000AB0`.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::command::Change;
use crate::harness_library::ItemType;
use crate::object::{Document, Object, ObjectId};
use crate::value::Value;

/// A document's name templates, JSON by item type key.
pub const TEMPLATES_KEY: &str = "harness_document.name_templates";

/// One type's template.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Template {
    pub pattern: String,
    pub start: String,
    pub next: String,
}

/// Document `o`'s templates.
pub fn templates(o: &Object) -> BTreeMap<String, Template> {
    serde_json::from_str(o.text(TEMPLATES_KEY)).unwrap_or_default()
}

fn store(document: ObjectId, all: &BTreeMap<String, Template>) -> Change {
    Change::set(
        document,
        TEMPLATES_KEY,
        Value::Text(serde_json::to_string(all).expect("templates serialize")),
    )
}

/// Whether `value` fills `pattern`: its fixed characters as they are, a digit or a letter
/// in each `?` place.
pub fn fits(pattern: &str, value: &str) -> bool {
    pattern.chars().count() == value.chars().count()
        && pattern.chars().zip(value.chars()).all(|(p, v)| {
            if p == '?' {
                v.is_ascii_alphanumeric()
            } else {
                p == v
            }
        })
}

/// The value after `value` in `pattern`'s `?` places; none when every place has rolled over.
pub fn increment(pattern: &str, value: &str) -> Option<String> {
    let mut chars: Vec<char> = value.chars().collect();
    let places: Vec<usize> = pattern
        .chars()
        .enumerate()
        .filter(|(_, c)| *c == '?')
        .map(|(k, _)| k)
        .collect();
    for &k in places.iter().rev() {
        let (c, rolled) = match chars[k] {
            '9' => ('0', true),
            'Z' => ('A', true),
            'z' => ('a', true),
            c if c.is_ascii_alphanumeric() => (char::from(c as u8 + 1), false),
            _ => return None,
        };
        chars[k] = c;
        if !rolled {
            return Some(chars.into_iter().collect());
        }
    }
    None
}

/// Set (HDOC-075): type `t`'s template of `document` to `pattern` starting at `start`, its
/// counter at the start. An empty pattern removes the template.
pub fn set_template(
    doc: &Document,
    document: ObjectId,
    t: ItemType,
    pattern: &str,
    start: &str,
) -> Result<Change, String> {
    let d = doc.get(document).ok_or("No such document")?;
    let mut all = templates(d);
    let (pattern, start) = (pattern.trim(), start.trim());
    if pattern.is_empty() {
        all.remove(t.key());
        return Ok(store(document, &all));
    }
    if !pattern.contains('?') {
        return Err("A name template needs at least one ? place".into());
    }
    if !fits(pattern, start) {
        return Err(format!("{start} does not fill {pattern}"));
    }
    all.insert(
        t.key().to_string(),
        Template {
            pattern: pattern.to_string(),
            start: start.to_string(),
            next: start.to_string(),
        },
    );
    Ok(store(document, &all))
}

/// Reset (HDOC-075): type `t`'s counter back to its start.
pub fn reset(doc: &Document, document: ObjectId, t: ItemType) -> Option<Change> {
    let mut all = templates(doc.get(document)?);
    let tpl = all.get_mut(t.key())?;
    tpl.next = tpl.start.clone();
    Some(store(document, &all))
}

/// The name a new object of type `t` in `document` takes from its template, the first value
/// from the counter on that `taken` refuses not, and the change moving the counter past it;
/// none without a template or when the template has run out.
pub fn designate(
    doc: &Document,
    document: ObjectId,
    t: ItemType,
    taken: impl Fn(&str) -> bool,
) -> Option<(String, Change)> {
    let mut all = templates(doc.get(document)?);
    let tpl = all.get_mut(t.key())?;
    let mut name = tpl.next.clone();
    while taken(&name) {
        name = increment(&tpl.pattern, &name)?;
    }
    // At the last value the counter stays: the next object finds it taken and gets none.
    tpl.next = increment(&tpl.pattern, &name).unwrap_or_else(|| name.clone());
    Some((name, store(document, &all)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_count_in_their_own_kind_and_carry() {
        assert_eq!(
            increment("sp_???A??", "sp_000AA3").as_deref(),
            Some("sp_000AA4")
        );
        assert_eq!(
            increment("sp_??????", "sp_000AA9").as_deref(),
            Some("sp_000AB0")
        );
        assert_eq!(
            increment("cn_?????", "cn_00009").as_deref(),
            Some("cn_00010")
        );
        assert_eq!(increment("?", "9"), None);
        assert!(fits("cn_?????", "cn_00000"));
        assert!(!fits("cn_?????", "cn_0000"));
        assert!(!fits("cn_?????", "cx_00000"));
    }

    #[test]
    fn connectors_named_cn_00000_count_on_and_reset_returns_the_counter() {
        // HDOC-075 AC.
        let mut doc = Document::new();
        let d = Object::new(crate::harness_project::DOCUMENT_CLASS);
        let id = d.id;
        doc.insert(d);
        let c = set_template(&doc, id, ItemType::Connector, "cn_?????", "cn_00000").unwrap();
        crate::command::apply_raw(&mut doc, vec![c]);
        assert!(set_template(&doc, id, ItemType::Connector, "cn_?????", "x").is_err());
        let mut names = Vec::new();
        for _ in 0..3 {
            let (n, c) = designate(&doc, id, ItemType::Connector, |n| n == "cn_00001").unwrap();
            crate::command::apply_raw(&mut doc, vec![c]);
            names.push(n);
        }
        assert_eq!(names, ["cn_00000", "cn_00002", "cn_00003"]);
        assert!(designate(&doc, id, ItemType::Fuse, |_| false).is_none());
        let c = reset(&doc, id, ItemType::Connector).unwrap();
        crate::command::apply_raw(&mut doc, vec![c]);
        let (n, _) = designate(&doc, id, ItemType::Connector, |_| false).unwrap();
        assert_eq!(n, "cn_00000");
    }
}
