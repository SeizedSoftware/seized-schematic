//! ECLASS-classified BMEcat catalogs (T9.6; spec PART-039, PART-036~): a catalog read by
//! `seized-io` into [`Catalog`] becomes a parts package for the PART-036 import through an
//! import scheme: the class table (ECLASS class to product classification), the class
//! structure fields (segment, main group, group, subgroup into part properties), the BMEcat
//! data fields and the ECLASS property assignments (with cardinality and conditions), and the
//! manufacturer prefix put before every part number.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::parts_exchange::{Element, LengthUnit, PACKAGE_KIND, encode};
use crate::value::{Lang, MlText, Value};

/// One feature of an article: its name (an ECLASS property id or IRDI), values and unit.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Feature {
    pub name: String,
    pub values: Vec<String>,
    pub unit: String,
}

/// One catalog article (BMEcat PRODUCT or ARTICLE).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Article {
    /// The BMEcat data fields by name (SUPPLIER_PID, MANUFACTURER_NAME, …), each by language
    /// ("" for language-neutral fields).
    pub fields: BTreeMap<String, BTreeMap<String, String>>,
    /// The ECLASS class id the article is classified with (8 digits), empty without.
    pub class: String,
    pub features: Vec<Feature>,
}

/// A BMEcat catalog: its languages and articles.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Catalog {
    pub languages: Vec<String>,
    pub articles: Vec<Article>,
}

/// The BMEcat data fields a scheme can map (PART-039: fixed names).
pub const FIELDS: [&str; 9] = [
    "SUPPLIER_PID",
    "DESCRIPTION_SHORT",
    "DESCRIPTION_LONG",
    "MANUFACTURER_NAME",
    "MANUFACTURER_PID",
    "MANUFACTURER_TYPE_DESCR",
    "INTERNATIONAL_PID",
    "ORDER_UNIT",
    "KEYWORD",
];

/// A class row (PART-039): an ECLASS class (8 characters) with its name and the product
/// classification its parts get.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ClassRow {
    pub id: String,
    pub name: String,
    pub generic: String,
    pub group: String,
    pub subgroup: String,
}

impl ClassRow {
    /// A class with the default classification (PART-039): electrical engineering, general,
    /// undefined.
    pub fn new(id: &str, name: &str) -> ClassRow {
        ClassRow {
            id: id.into(),
            name: name.into(),
            generic: "electrical_engineering".into(),
            group: "general".into(),
            subgroup: crate::product_groups::UNDEFINED.into(),
        }
    }
}

/// A property row (PART-039): an ECLASS property mapped to part properties in order (a
/// repeating property fills them one after the other, excess values are ignored), only
/// where another ECLASS property has the given value when a condition is set.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PropertyRow {
    pub eclass: String,
    /// Part property keys, with `-n` for a slot (`part.attributes-10`).
    pub targets: Vec<String>,
    pub condition: Option<(String, String)>,
}

/// An ECLASS import scheme (PART-039).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Scheme {
    pub classes: Vec<ClassRow>,
    /// The part properties segment, main group, group and subgroup go to.
    pub class_fields: [String; 4],
    /// BMEcat data field to part property.
    pub fields: Vec<(String, String)>,
    pub properties: Vec<PropertyRow>,
    /// The manufacturer short name put before part numbers (`ABC` makes `ABC.4711`).
    pub prefix: String,
}

impl Default for Scheme {
    fn default() -> Self {
        Scheme {
            classes: Vec::new(),
            // PART-039: attributes 1 to 4 preassigned.
            class_fields: [1, 2, 3, 4].map(|k| format!("part.attributes-{k}")),
            fields: vec![
                ("SUPPLIER_PID".into(), "part.part_number".into()),
                ("DESCRIPTION_SHORT".into(), "part.description".into()),
                ("MANUFACTURER_NAME".into(), "part.manufacturer".into()),
                ("MANUFACTURER_PID".into(), "part.order_number".into()),
                ("MANUFACTURER_TYPE_DESCR".into(), "part.type_number".into()),
            ],
            properties: Vec::new(),
            prefix: String::new(),
        }
    }
}

impl Scheme {
    pub const GROUP: &'static str = "parts.eclass";

    pub fn to_values(&self) -> BTreeMap<String, Value> {
        BTreeMap::from([(
            "scheme".to_string(),
            Value::Text(serde_json::to_string(self).unwrap_or_default()),
        )])
    }

    pub fn from_values(v: &BTreeMap<String, Value>) -> Option<Scheme> {
        match v.get("scheme")? {
            Value::Text(t) => serde_json::from_str(t).ok(),
            _ => None,
        }
    }
}

impl Scheme {
    /// The class table as text, one class per line: `id;name;generic;group;subgroup`.
    pub fn classes_text(&self) -> String {
        self.classes
            .iter()
            .map(|c| {
                format!(
                    "{};{};{};{};{}",
                    c.id, c.name, c.generic, c.group, c.subgroup
                )
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// Reads the class table from [`Scheme::classes_text`]'s form; missing classification
    /// columns take the defaults (PART-039), classes without an 8-character id are refused.
    pub fn set_classes_text(&mut self, text: &str) -> Result<(), String> {
        let mut out = Vec::new();
        for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
            let cols: Vec<&str> = line.split(';').map(str::trim).collect();
            let id = cols[0];
            if id.chars().count() != 8 {
                return Err(format!("The class id {id} is not 8 characters long"));
            }
            let mut c = ClassRow::new(id, cols.get(1).copied().unwrap_or(""));
            for (field, k) in [(&mut c.generic, 2), (&mut c.group, 3), (&mut c.subgroup, 4)] {
                if let Some(v) = cols.get(k).filter(|v| !v.is_empty()) {
                    *field = v.to_string();
                }
            }
            out.push(c);
        }
        self.classes = out;
        Ok(())
    }

    /// The property assignment as text, one per line:
    /// `ECLASS=target, target[ if ECLASS=value]`.
    pub fn properties_text(&self) -> String {
        self.properties
            .iter()
            .map(|p| {
                let mut l = format!("{}={}", p.eclass, p.targets.join(", "));
                if let Some((k, v)) = &p.condition {
                    l.push_str(&format!(" if {k}={v}"));
                }
                l
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// Reads the property assignment from [`Scheme::properties_text`]'s form.
    pub fn set_properties_text(&mut self, text: &str) -> Result<(), String> {
        let mut out = Vec::new();
        for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
            let (map, condition) = match line.split_once(" if ") {
                Some((m, c)) => {
                    let (k, v) = c
                        .split_once('=')
                        .ok_or_else(|| format!("The condition of {line} needs a value"))?;
                    (m, Some((k.trim().to_string(), v.trim().to_string())))
                }
                None => (line, None),
            };
            let (eclass, targets) = map
                .split_once('=')
                .ok_or_else(|| format!("{line} maps to no property"))?;
            out.push(PropertyRow {
                eclass: eclass.trim().to_string(),
                targets: targets
                    .split(',')
                    .map(str::trim)
                    .filter(|t| !t.is_empty())
                    .map(str::to_string)
                    .collect(),
                condition,
            });
        }
        self.properties = out;
        Ok(())
    }
}

/// The attribute a part property key is written as in a parts package: the key without
/// `part.`, the slot kept as `-n`.
fn attribute(key: &str) -> String {
    key.strip_prefix("part.").unwrap_or(key).to_string()
}

/// Whether feature name `name` (an id like `AAA123` or an IRDI like `0173-1#02-AAA123#005`)
/// names ECLASS property `id`.
fn names(name: &str, id: &str) -> bool {
    name == id
        || name
            .split('#')
            .any(|p| p == id || p.ends_with(&format!("-{id}")))
}

/// The class structure of an 8-digit class id (PART-039): segment, main group, group and
/// subgroup, each as the digits so far.
pub fn structure(class: &str) -> [String; 4] {
    let digits: String = class.chars().filter(|c| c.is_ascii_digit()).collect();
    [2, 4, 6, 8].map(|n| digits.get(..n).unwrap_or("").to_string())
}

/// The parts package of `catalog` under `scheme` (PART-039), and the messages raised:
/// articles without a part number are skipped, and where several mappings fill one
/// property the first wins and the collision is reported.
pub fn package(catalog: &Catalog, scheme: &Scheme) -> (Element, Vec<String>) {
    let mut root = Element::new("parts-package");
    root.set("package_kind", PACKAGE_KIND);
    let mut messages = Vec::new();
    let number_key = scheme
        .fields
        .iter()
        .find(|(_, k)| k == "part.part_number")
        .map(|(f, _)| f.clone())
        .unwrap_or_else(|| "SUPPLIER_PID".into());
    for a in &catalog.articles {
        let number = a
            .fields
            .get(&number_key)
            .and_then(|l| l.values().next())
            .map(|s| s.trim().to_string())
            .unwrap_or_default();
        if number.is_empty() {
            messages.push("An article without part number was skipped".into());
            continue;
        }
        let number = if scheme.prefix.trim().is_empty() {
            number
        } else {
            format!("{}.{number}", scheme.prefix.trim())
        };
        let mut e = Element::new("part");
        e.set("part_number", &number);
        // Filled attributes, the first value of each winning.
        let mut set: BTreeMap<String, String> = BTreeMap::new();
        let mut put = |key: &str, value: String, what: &str, messages: &mut Vec<String>| {
            let attr = attribute(key);
            if attr == "part_number" || value.is_empty() {
                return;
            }
            match set.entry(attr) {
                std::collections::btree_map::Entry::Occupied(_) => messages.push(format!(
                    "{number}: {what} also maps to {key}; the first value is kept"
                )),
                std::collections::btree_map::Entry::Vacant(e) => {
                    e.insert(value);
                }
            }
        };
        // The data fields: multilingual ones carry every catalog language.
        for (field, key) in &scheme.fields {
            let Some(by_lang) = a.fields.get(field) else {
                continue;
            };
            let value = if by_lang.keys().any(|l| !l.is_empty()) {
                let mut ml = MlText::new();
                for (l, t) in by_lang {
                    ml.set(Lang::new(l), t.clone());
                }
                encode(&Value::MlText(ml), LengthUnit::Mm).unwrap_or_default()
            } else {
                by_lang.values().next().cloned().unwrap_or_default()
            };
            put(key, value, field, &mut messages);
        }
        // The class: its structure into the class fields, its classification from the table.
        if !a.class.is_empty() {
            for (key, part) in scheme.class_fields.iter().zip(structure(&a.class)) {
                if !key.is_empty() {
                    put(key, part, "the class structure", &mut messages);
                }
            }
            if let Some(c) = scheme.classes.iter().find(|c| c.id == a.class) {
                for (key, v) in [
                    ("part.generic_product_group", &c.generic),
                    ("part.product_group", &c.group),
                    ("part.product_subgroup", &c.subgroup),
                ] {
                    put(key, v.clone(), "the class table", &mut messages);
                }
            }
        }
        // The ECLASS properties, in order to their targets, where their condition holds.
        for row in &scheme.properties {
            if let Some((other, want)) = &row.condition {
                let holds = a
                    .features
                    .iter()
                    .any(|f| names(&f.name, other) && f.values.iter().any(|v| v == want));
                if !holds {
                    continue;
                }
            }
            let values: Vec<String> = a
                .features
                .iter()
                .filter(|f| names(&f.name, &row.eclass))
                .flat_map(|f| {
                    f.values.iter().map(move |v| {
                        if f.unit.is_empty() {
                            v.clone()
                        } else {
                            format!("{v} {}", f.unit)
                        }
                    })
                })
                .collect();
            for (key, v) in row.targets.iter().zip(values) {
                put(key, v, &row.eclass, &mut messages);
            }
        }
        for (k, v) in set {
            e.set(&k, v);
        }
        root.children.push(e);
    }
    root.set("part_count", root.children.len().to_string());
    (root, messages)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::{Change, Session};
    use crate::object::Document;
    use crate::parts_exchange::{Assignment, Behaviour, import};
    use crate::props::PropertyRegistry;

    fn article(pid: &str, class: &str, features: Vec<Feature>) -> Article {
        let mut fields = BTreeMap::new();
        fields.insert(
            "SUPPLIER_PID".to_string(),
            BTreeMap::from([(String::new(), pid.to_string())]),
        );
        fields.insert(
            "DESCRIPTION_SHORT".to_string(),
            BTreeMap::from([
                ("de".to_string(), "Schütz".to_string()),
                ("en".to_string(), "Contactor".to_string()),
            ]),
        );
        Article {
            fields,
            class: class.into(),
            features,
        }
    }

    #[test]
    fn a_prefixed_catalog_imports_under_its_mapped_groups() {
        // PART-039 AC: with prefix ABC, part 4711 is created as ABC.4711 under the mapped
        // groups.
        let catalog = Catalog {
            languages: vec!["de".into(), "en".into()],
            articles: vec![
                article(
                    "4711",
                    "27371001",
                    vec![
                        Feature {
                            name: "0173-1#02-AAB123#005".into(),
                            values: vec!["400".into(), "690".into(), "1000".into()],
                            unit: "V".into(),
                        },
                        Feature {
                            name: "AAA001".into(),
                            values: vec!["2D".into()],
                            unit: String::new(),
                        },
                    ],
                ),
                article("", "27371001", Vec::new()),
            ],
        };
        let scheme = Scheme {
            classes: vec![ClassRow {
                group: "relays_contactors".into(),
                ..ClassRow::new("27371001", "Contactor")
            }],
            properties: vec![
                PropertyRow {
                    eclass: "AAB123".into(),
                    targets: vec!["part.attributes-10".into(), "part.attributes-11".into()],
                    condition: None,
                },
                PropertyRow {
                    eclass: "AAB123".into(),
                    targets: vec!["part.attributes-20".into()],
                    condition: Some(("AAA001".into(), "3D".into())),
                },
            ],
            prefix: "ABC".into(),
            ..Scheme::default()
        };
        let (pkg, messages) = package(&catalog, &scheme);
        assert_eq!(pkg.children.len(), 1);
        assert_eq!(messages, ["An article without part number was skipped"]);
        let p = &pkg.children[0];
        assert_eq!(p.attr("part_number"), Some("ABC.4711"));
        assert_eq!(p.attr("attributes-1"), Some("27"));
        assert_eq!(p.attr("attributes-4"), Some("27371001"));
        // Cardinality: two targets take the first two values; the condition fails for the
        // third mapping.
        assert_eq!(p.attr("attributes-10"), Some("400 V"));
        assert_eq!(p.attr("attributes-11"), Some("690 V"));
        assert_eq!(p.attr("attributes-20"), None);
        // Imported into a parts database: the part sits under its mapped groups.
        let mut s = Session::new(Document::new(), PropertyRegistry::standard())
            .with_rules(Box::new(crate::parts::Rules));
        let root = crate::parts::new_database("T");
        let root_id = root.id;
        s.commit_system("db", vec![Change::Insert(root)]).unwrap();
        let reg = s.registry.clone();
        let out = import(
            &s.doc,
            &reg,
            root_id,
            &pkg,
            Behaviour::AddNew,
            &Assignment::default(),
        )
        .unwrap();
        assert!(out.warnings.is_empty(), "{:?}", out.warnings);
        s.commit("import", out.changes).unwrap();
        let part = s
            .doc
            .of_class(crate::parts::CLASS)
            .find(|o| crate::parts::Part(o).number() == "ABC.4711")
            .unwrap();
        assert_eq!(part.text(crate::parts::GROUP_KEY), "relays_contactors");
        assert_eq!(
            part.text(crate::parts::GENERIC_GROUP_KEY),
            "electrical_engineering"
        );
        let Some(Value::MlText(d)) = part.get("part.description") else {
            panic!("multilingual description")
        };
        assert_eq!(d.get_exact(&Lang::new("de")), Some("Schütz"));
        assert_eq!(
            structure("27-37-10-01"),
            ["27", "2737", "273710", "27371001"]
        );
        // The text forms read back.
        let mut back = Scheme::default();
        back.set_classes_text(&scheme.classes_text()).unwrap();
        back.set_properties_text(&scheme.properties_text()).unwrap();
        assert_eq!(back.classes, scheme.classes);
        assert_eq!(back.properties, scheme.properties);
        assert!(back.set_classes_text("123;short").is_err());
    }
}
