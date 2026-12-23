//! Parts data assignment for macros (T6.6; spec MAC-014, ADR-0086).
//!
//! A macro variant may bind properties of its objects to data of the part it is inserted
//! for: each assignment names an object of the variant, one of its properties (and slot) and
//! a value made of elements, literal text and part properties, a part property element
//! padded on the left with a filler to a minimum number of digits. Inserting a part through
//! the macro writes the values onto the inserted copies; an empty result leaves the
//! property as the macro has it. Entering a part number later stores the part but does not
//! copy its data again.
//!
//! The assignments are stored as TOML text on the variant, keyed by the ids of the
//! variant's stored objects; saving and inserting map them to the copies' ids.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::command::Change;
use crate::object::{Object, ObjectId};
use crate::props::PropertyRegistry;
use crate::value::{Lang, MlText, Value, ValueType};

/// One element of an assigned value (MAC-014).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Element {
    Text {
        text: String,
    },
    /// A part property (free properties included), padded on the left with `filler` to at
    /// least `digits` characters; 0 keeps its width.
    Part {
        key: String,
        #[serde(default)]
        slot: u16,
        #[serde(default)]
        digits: u32,
        #[serde(default = "default_filler")]
        filler: char,
    },
}

fn default_filler() -> char {
    '0'
}

impl Element {
    /// A part property element of variable width.
    pub fn part(key: &str) -> Element {
        Element::Part {
            key: key.to_string(),
            slot: 0,
            digits: 0,
            filler: default_filler(),
        }
    }
}

/// One property of one macro object bound to part data (MAC-014).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Assignment {
    pub object: ObjectId,
    pub key: String,
    #[serde(default)]
    pub slot: u16,
    pub elements: Vec<Element>,
}

/// The parts data assignment of a macro variant (MAC-014).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Assignments {
    #[serde(default)]
    pub rows: Vec<Assignment>,
}

/// Text of `v` in language `lang` (a multilingual value: that language, else its first).
fn text_of(v: &Value, lang: Option<&Lang>) -> String {
    match v {
        Value::Text(t) => t.clone(),
        Value::MlText(m) => lang
            .and_then(|l| m.get_exact(l))
            .or_else(|| m.languages().next().and_then(|l| m.get_exact(l)))
            .unwrap_or("")
            .to_string(),
        Value::Int(n) => n.to_string(),
        Value::Dec(d) | Value::Coord(d) => d.to_string(),
        Value::Bool(b) => if *b { "1" } else { "0" }.to_string(),
        Value::Quantity(q) => q.base.to_string(),
        _ => String::new(),
    }
}

/// The value elements `elements` give for `part`, in language `lang` for multilingual part
/// properties (MAC-014).
pub fn evaluate(elements: &[Element], part: &Object, lang: Option<&Lang>) -> String {
    let mut out = String::new();
    for e in elements {
        match e {
            Element::Text { text } => out.push_str(text),
            Element::Part {
                key,
                slot,
                digits,
                filler,
            } => {
                let v = part
                    .props
                    .get(key, *slot)
                    .map(|v| text_of(v, lang))
                    .unwrap_or_default();
                let width = *digits as usize;
                let n = v.chars().count();
                if n < width {
                    out.extend(std::iter::repeat_n(*filler, width - n));
                }
                out.push_str(&v);
            }
        }
    }
    out
}

/// Elements as typed in the Assignment column (MAC-014): literal text, a part property as
/// `{key}`, with a minimum number of digits and a filler as `{key:digits:filler}`; braces
/// in text doubled.
pub fn to_text(elements: &[Element]) -> String {
    let mut out = String::new();
    for e in elements {
        match e {
            Element::Text { text } => out.push_str(&text.replace('{', "{{").replace('}', "}}")),
            Element::Part {
                key,
                slot,
                digits,
                filler,
            } => {
                let key = if *slot == 0 {
                    key.clone()
                } else {
                    format!("{key}[{slot}]")
                };
                if *digits == 0 {
                    out.push_str(&format!("{{{key}}}"));
                } else {
                    out.push_str(&format!("{{{key}:{digits}:{filler}}}"));
                }
            }
        }
    }
    out
}

/// [`to_text`]'s syntax read back.
pub fn parse(text: &str) -> Result<Vec<Element>, String> {
    let mut out = Vec::new();
    let mut lit = String::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '{' if chars.peek() == Some(&'{') => {
                chars.next();
                lit.push('{');
            }
            '}' if chars.peek() == Some(&'}') => {
                chars.next();
                lit.push('}');
            }
            '{' => {
                let mut inner = String::new();
                loop {
                    match chars.next() {
                        Some('}') => break,
                        Some(x) => inner.push(x),
                        None => return Err(format!("'{{{inner}' is not closed with }}")),
                    }
                }
                if !lit.is_empty() {
                    out.push(Element::Text {
                        text: std::mem::take(&mut lit),
                    });
                }
                let mut parts = inner.splitn(3, ':');
                let name = parts.next().unwrap_or("").trim();
                let (key, slot) = match name.strip_suffix(']').and_then(|n| n.split_once('[')) {
                    Some((k, n)) => (
                        k.trim(),
                        n.trim()
                            .parse::<u16>()
                            .map_err(|_| format!("'{n}' is no slot"))?,
                    ),
                    None => (name, 0),
                };
                if key.is_empty() {
                    return Err("A part property element names no property".into());
                }
                let digits = match parts.next() {
                    Some(d) => d
                        .trim()
                        .parse::<u32>()
                        .map_err(|_| format!("'{d}' is not a number of digits"))?,
                    None => 0,
                };
                let filler = parts
                    .next()
                    .and_then(|f| f.chars().next())
                    .unwrap_or_else(default_filler);
                out.push(Element::Part {
                    key: key.to_string(),
                    slot,
                    digits,
                    filler,
                });
            }
            '}' => return Err("A '}' opens no element; write '}}' for the character".into()),
            x => lit.push(x),
        }
    }
    if !lit.is_empty() {
        out.push(Element::Text { text: lit });
    }
    Ok(out)
}

/// The languages the multilingual part properties among `elements` hold.
fn languages(elements: &[Element], part: &Object) -> Vec<Lang> {
    let mut out: Vec<Lang> = Vec::new();
    for e in elements {
        if let Element::Part { key, slot, .. } = e
            && let Some(Value::MlText(m)) = part.props.get(key, *slot)
        {
            for l in m.languages() {
                if !out.contains(l) {
                    out.push(l.clone());
                }
            }
        }
    }
    out
}

impl Assignments {
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    pub fn to_text(&self) -> String {
        toml::to_string(self).unwrap_or_default()
    }

    /// Stored text read back; unreadable text holds no assignment.
    pub fn from_text(text: &str) -> Assignments {
        toml::from_str(text).unwrap_or_default()
    }

    /// The assignment of `object`'s property `key`/`slot`.
    pub fn get(&self, object: ObjectId, key: &str, slot: u16) -> Option<&Assignment> {
        self.rows
            .iter()
            .find(|a| a.object == object && a.key == key && a.slot == slot)
    }

    /// Sets the assignment of `object`'s property `key`/`slot`; no elements clear it.
    pub fn set(&mut self, object: ObjectId, key: &str, slot: u16, elements: Vec<Element>) {
        self.rows
            .retain(|a| !(a.object == object && a.key == key && a.slot == slot));
        if !elements.is_empty() {
            self.rows.push(Assignment {
                object,
                key: key.to_string(),
                slot,
                elements,
            });
        }
    }

    /// Delete object (MAC-014): `object` and all its assignments go.
    pub fn remove_object(&mut self, object: ObjectId) {
        self.rows.retain(|a| a.object != object);
    }

    /// The assignments of the objects `map` has, keyed by their copies; the others go.
    pub fn remapped(&self, map: &HashMap<ObjectId, ObjectId>) -> Assignments {
        Assignments {
            rows: self
                .rows
                .iter()
                .filter_map(|a| {
                    Some(Assignment {
                        object: *map.get(&a.object)?,
                        ..a.clone()
                    })
                })
                .collect(),
        }
    }

    /// Writes the values for part `part` onto the inserted objects among `changes`
    /// (MAC-014): each assignment whose object is inserted there gets its property set,
    /// parsed by the property's type (a multilingual one per language of the part's
    /// multilingual properties); an empty value leaves the macro's. These run after
    /// whatever else fills the inserted objects, so the part data win. Returns the
    /// properties written, (object, key, slot), which a value set assigned after the
    /// insertion leaves alone (ADR-0088).
    pub fn apply(
        &self,
        part: &Object,
        changes: &mut [Change],
        reg: &PropertyRegistry,
    ) -> Result<Vec<(ObjectId, String, u16)>, String> {
        let mut written = Vec::new();
        for a in &self.rows {
            let Some(o) = changes.iter_mut().find_map(|c| match c {
                Change::Insert(o) if o.id == a.object => Some(o),
                _ => None,
            }) else {
                continue;
            };
            let Some(def) = reg.get(&o.class, &a.key) else {
                continue;
            };
            let value = if def.value_type == ValueType::MlText {
                let langs = languages(&a.elements, part);
                let mut m = MlText::default();
                if langs.is_empty() {
                    let t = evaluate(&a.elements, part, None);
                    if !t.is_empty() {
                        m.set(Lang::new("en"), t);
                    }
                }
                for l in langs {
                    let t = evaluate(&a.elements, part, Some(&l));
                    if !t.is_empty() {
                        m.set(l, t);
                    }
                }
                (!m.is_empty()).then_some(Value::MlText(m))
            } else {
                let t = evaluate(&a.elements, part, None);
                crate::props::parse_value(def, &t, None, &Lang::new("en"))
                    .map_err(|e| format!("{}: {e}", def.name))?
            };
            if let Some(v) = value {
                o.props.insert_raw(&a.key, a.slot, v);
                written.push((o.id, a.key.clone(), a.slot));
            }
        }
        Ok(written)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part() -> Object {
        let mut p = Object::new(crate::parts::CLASS);
        p.props
            .insert_raw(crate::parts::NUMBER_KEY, 0, Value::Text("SIE.3RT".into()));
        let mut m = MlText::default();
        m.set(Lang::new("en"), "Contactor");
        m.set(Lang::new("de"), "Schütz");
        p.props.insert_raw("part.description", 0, Value::MlText(m));
        p.props
            .insert_raw("part.free_property", 0, Value::Text("7".into()));
        p
    }

    #[test]
    fn elements_pad_and_join() {
        // MAC-014: minimum number of digits, left-padded with the filler; 0 is variable.
        let p = part();
        let v = evaluate(
            &[
                Element::Text { text: "N".into() },
                Element::Part {
                    key: "part.free_property".into(),
                    slot: 0,
                    digits: 3,
                    filler: '0',
                },
                Element::Text { text: "/".into() },
                Element::part("part.description"),
            ],
            &p,
            Some(&Lang::new("de")),
        );
        assert_eq!(v, "N007/Schütz");
        assert_eq!(
            evaluate(&[Element::part("part.missing")], &p, None),
            "",
            "no value"
        );
    }

    #[test]
    fn the_assignment_column_reads_back() {
        let elements = vec![
            Element::Text {
                text: "Q{1}".into(),
            },
            Element::Part {
                key: "part.erp".into(),
                slot: 2,
                digits: 4,
                filler: ' ',
            },
            Element::part("part.description"),
        ];
        let t = to_text(&elements);
        assert_eq!(t, "Q{{1}}{part.erp[2]:4: }{part.description}");
        assert_eq!(parse(&t).unwrap(), elements);
        assert!(parse("{open").is_err());
        assert!(parse("x}").is_err());
        assert!(parse("{p:x}").is_err());
        assert_eq!(parse("").unwrap(), Vec::<Element>::new());
    }

    #[test]
    fn assigned_part_description_fills_the_function_text() {
        // MAC-014 AC: the part description assigned to a function's text fills it on
        // insertion, in every language; assignments survive storing and follow the copies.
        let p = part();
        let mut f = Object::new(crate::function::CLASS);
        f.props.insert_raw(
            crate::function::FUNCTION_TEXT_KEY,
            0,
            Value::MlText(MlText::single(Lang::new("en"), "placeholder")),
        );
        let mut a = Assignments::default();
        a.set(
            f.id,
            crate::function::FUNCTION_TEXT_KEY,
            0,
            vec![Element::part("part.description")],
        );
        let a = Assignments::from_text(&a.to_text());
        assert_eq!(a.rows.len(), 1);
        let copy = ObjectId::new();
        let a = a.remapped(&HashMap::from([(f.id, copy)]));
        f.id = copy;
        let mut changes = vec![Change::Insert(f)];
        a.apply(&p, &mut changes, PropertyRegistry::shared())
            .unwrap();
        let Change::Insert(f) = &changes[0] else {
            panic!()
        };
        let m = f
            .get(crate::function::FUNCTION_TEXT_KEY)
            .and_then(Value::as_ml)
            .unwrap();
        assert_eq!(m.get_exact(&Lang::new("en")), Some("Contactor"));
        assert_eq!(m.get_exact(&Lang::new("de")), Some("Schütz"));
        let mut cleared = a.clone();
        cleared.remove_object(copy);
        assert!(cleared.is_empty());
    }
}
