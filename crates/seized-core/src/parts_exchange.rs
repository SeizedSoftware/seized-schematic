//! Parts exchange (T5.6; spec PART-036, FDEF-056…098; ADR-0072): a parts database's
//! records as a `parts-package` element tree, and the tree imported back with the add,
//! update and replace behaviours, a field assignment scheme and protected fields. XML and
//! CSV files are read into and written from this tree by the store.

use std::collections::BTreeMap;

use crate::command::Change;
use crate::object::{Document, Object, ObjectId};
use crate::part_data as pd;
use crate::part_structure as ps;
use crate::parts::{self, Part};
use crate::props::PropertyRegistry;
use crate::user_properties as up;
use crate::value::{Lang, MlText, Value, ValueType};

/// One element of the tree: its name, attributes in order and children.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Element {
    pub name: String,
    pub attrs: Vec<(String, String)>,
    pub children: Vec<Element>,
}

impl Element {
    pub fn new(name: &str) -> Element {
        Element {
            name: name.into(),
            ..Default::default()
        }
    }

    pub fn attr(&self, key: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }

    pub(crate) fn set(&mut self, key: &str, value: impl Into<String>) {
        let value = value.into();
        match self.attrs.iter_mut().find(|(k, _)| k == key) {
            Some((_, v)) => *v = value,
            None => self.attrs.push((key.into(), value)),
        }
    }
}

/// The package kind this program writes (FDEF-056).
pub const PACKAGE_KIND: &str = "seized-schematic-parts";

/// A user's function definition a template names (ADR-0254).
const OWN_DEFINITION: &str = "function-definition";

/// How an element's attributes map to an object class (ADR-0072): the class, the key prefix
/// stripped, and the names the spec spells differently (key without prefix, attribute).
struct Spec {
    element: &'static str,
    class: &'static str,
    prefix: &'static str,
    renames: &'static [(&'static str, &'static str)],
}

const PART: Spec = Spec {
    element: "part",
    class: parts::CLASS,
    prefix: "part.",
    renames: &[],
};
const TEMPLATE: Spec = Spec {
    element: "function-template",
    class: crate::function_template::CLASS,
    prefix: "func_tpl.",
    renames: &[("function_definition", "function_definition_function_data")],
};
const ASSEMBLY_ITEM: Spec = Spec {
    element: "assembly-item",
    class: ps::POSITION_CLASS,
    prefix: "asm_item.",
    renames: &[("dt", "device_tag"), ("dt_id", "device_tag_identifier")],
};
const MODULE_ITEM: Spec = Spec {
    element: "module-item",
    ..ASSEMBLY_ITEM
};
const ACCESSORY_ITEM: Spec = Spec {
    element: "accessory-item",
    class: ps::ACCESSORY_CLASS,
    prefix: "part_acc.",
    renames: &[],
};
/// FDEF-088: a part's safety-related values per use case.
const SAFETY_VALUE: Spec = Spec {
    element: "safety-value",
    class: ps::SAFETY_CLASS,
    prefix: "safety.",
    renames: &[],
};
/// FDEF-084…087: the mechanics part tables (PART-031).
const DOOR_ITEM: Spec = Spec {
    element: "door-item",
    class: ps::DOOR_CLASS,
    prefix: ps::DOOR_PREFIX,
    renames: &[],
};
const PANEL_ITEM: Spec = Spec {
    element: "panel-item",
    class: ps::PANEL_CLASS,
    prefix: ps::PANEL_PREFIX,
    renames: &[],
};
const RAIL_ITEM: Spec = Spec {
    element: "rail-item",
    class: ps::RAIL_CLASS,
    prefix: ps::RAIL_PREFIX,
    renames: &[],
};
const KEEP_OUT_AREA: Spec = Spec {
    element: "keep-out-area",
    class: ps::KEEP_OUT_CLASS,
    prefix: ps::KEEP_OUT_PREFIX,
    renames: &[],
};
const LIST: Spec = Spec {
    element: "accessory-list",
    class: ps::LIST_CLASS,
    prefix: "acc_list.",
    renames: &[
        ("name", "name_accessory_list"),
        ("description", "description_accessory_list"),
    ],
};
const LIST_ITEM: Spec = Spec {
    element: "accessory-list-item",
    class: ps::ENTRY_CLASS,
    prefix: "acc_list_entry.",
    renames: &[],
};
const PLACEMENT: Spec = Spec {
    element: "accessory-placement",
    class: ps::PLACEMENT_CLASS,
    prefix: "acc_placement.",
    renames: &[
        ("name", "name_accessory_placement"),
        ("description", "description_accessory_placement"),
    ],
};
const PLACEMENT_ITEM: Spec = Spec {
    element: "accessory-placement-item",
    class: ps::PLACEMENT_ROW_CLASS,
    prefix: "acc_item.",
    renames: &[],
};
const PATTERN: Spec = Spec {
    element: "connection-pattern",
    class: pd::PATTERN_CLASS,
    prefix: "cpp.",
    renames: &[
        ("name", "name_connection_point_pattern"),
        ("connection_category", "connection_category_default"),
        ("connection_dimension", "connection_dimension_default"),
        ("routing_direction", "routing_direction_default"),
        ("additional_length", "additional_length_default"),
    ],
};
const PATTERN_ITEM: Spec = Spec {
    element: "connection-pattern-item",
    class: pd::POINT_CLASS,
    prefix: "cpp_point.",
    renames: &[],
};
/// FDEF-093, FDEF-094, FDEF-079: drilling patterns, their cut-outs and the parts'
/// references to them (ADR-0138).
const DRILL_PATTERN: Spec = Spec {
    element: "drilling-pattern",
    class: crate::drilling::PATTERN_CLASS,
    prefix: crate::drilling::PATTERN_PREFIX,
    renames: &[],
};
const DRILL_ITEM: Spec = Spec {
    element: "drilling-pattern-item",
    class: crate::drilling::ITEM_CLASS,
    prefix: crate::drilling::ITEM_PREFIX,
    renames: &[],
};
const DRILL_REF: Spec = Spec {
    element: "drilling-pattern-ref-item",
    class: crate::drilling::REF_CLASS,
    prefix: crate::drilling::REF_PREFIX,
    renames: &[],
};
const ADDRESS: Spec = Spec {
    element: "address",
    class: parts::ADDRESS_CLASS,
    prefix: "address.",
    renames: &[("long_name", "full_name"), ("kind", "record_type")],
};
/// The element of a user-defined property in a package.
pub const DEFINITION_ELEMENT: &str = "property-definition";
const DEFINITION: Spec = Spec {
    element: DEFINITION_ELEMENT,
    class: up::CLASS,
    prefix: "",
    renames: &[],
};

/// Keys a part writes as row elements of their own (FDEF-077, FDEF-081).
const FREE_KEYS: [(&str, &str); 3] = [
    (
        "part.free_properties_displayed_name",
        "free_properties_displayed_name",
    ),
    ("part.free_properties_value", "free_properties_value"),
    ("part.free_properties_unit", "free_properties_unit"),
];
const ATTRIBUTE_KEY: &str = "part.attributes";

/// The package's length unit (FDEF-056): coordinates are written in it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LengthUnit {
    #[default]
    Mm,
    Inch,
}

impl LengthUnit {
    fn factor(self) -> f64 {
        match self {
            LengthUnit::Mm => 1.0,
            LengthUnit::Inch => 25.4,
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            LengthUnit::Mm => "mm",
            LengthUnit::Inch => "inch",
        }
    }
}

fn number(v: f64) -> String {
    let mut s = format!("{v:.9}");
    while s.ends_with('0') {
        s.pop();
    }
    if s.ends_with('.') {
        s.pop();
    }
    s
}

/// A value as the exchange format writes it (FDEF conventions); none for geometry.
pub fn encode(v: &Value, unit: LengthUnit) -> Option<String> {
    Some(match v {
        Value::Text(t) => t.clone(),
        Value::MlText(m) => {
            m.0.iter()
                .map(|(l, t)| format!("{}={};", l.0, t.replace(';', ";;")))
                .collect()
        }
        Value::Int(i) => i.to_string(),
        Value::Dec(d) => number(*d),
        Value::Bool(b) => if *b { "1" } else { "0" }.into(),
        Value::Quantity(q) => q.format(q.group.base(), 9),
        Value::Coord(c) => number(c / unit.factor()),
        Value::DateTime(t) => t.to_string(),
        Value::Shape(_) => return None,
    })
}

/// A multilingual text from its `lang=text;` pairs; a doubled semicolon is a literal one.
fn decode_ml(text: &str) -> MlText {
    let mut m = MlText::default();
    let mut current = String::new();
    let mut chars = text.chars().peekable();
    let mut push = |s: &mut String| {
        if let Some((l, t)) = s.split_once('=') {
            m.set(Lang::new(l.trim()), t);
        } else if !s.trim().is_empty() {
            // A bare text is language-neutral.
            m.set(Lang::new(""), s.as_str());
        }
        s.clear();
    };
    while let Some(c) = chars.next() {
        if c == ';' {
            if chars.peek() == Some(&';') {
                chars.next();
                current.push(';');
            } else {
                push(&mut current);
            }
        } else {
            current.push(c);
        }
    }
    push(&mut current);
    m
}

/// A value of type `t` from its exchange text; empty numbers and flags are zero and false.
pub fn decode(text: &str, t: ValueType, unit: LengthUnit) -> Result<Value, String> {
    let s = text.trim();
    let num = |s: &str| -> Result<f64, String> {
        if s.is_empty() {
            return Ok(0.0);
        }
        s.replace(',', ".")
            .parse()
            .map_err(|_| format!("'{s}' is not a number"))
    };
    Ok(match t {
        ValueType::Text => Value::Text(text.to_string()),
        ValueType::MlText => Value::MlText(decode_ml(text)),
        ValueType::Int => Value::Int(if s.is_empty() {
            0
        } else {
            s.parse()
                .map_err(|_| format!("'{s}' is not a whole number"))?
        }),
        ValueType::Dec => Value::Dec(num(s)?),
        ValueType::Bool => Value::Bool(matches!(s, "1" | "true" | "yes")),
        ValueType::Quantity(g) => {
            Value::Quantity(crate::units::Quantity::parse(g, s, None).map_err(|e| e.to_string())?)
        }
        ValueType::Coord => Value::Coord(num(s)? * unit.factor()),
        ValueType::DateTime => Value::DateTime(if s.is_empty() {
            0
        } else {
            s.parse().map_err(|_| format!("'{s}' is no time"))?
        }),
        ValueType::Shape => return Err("geometry is not exchanged".into()),
    })
}

fn attribute_of(spec: &Spec, key: &str, slot: u16) -> Option<String> {
    let rest = key.strip_prefix(spec.prefix)?;
    let name = spec
        .renames
        .iter()
        .find(|(k, _)| *k == rest)
        .map_or(rest, |(_, a)| *a);
    Some(if slot > 0 {
        format!("{name}-{slot}")
    } else {
        name.to_string()
    })
}

fn key_of(spec: &Spec, attribute: &str) -> (String, u16) {
    let (name, slot) = match attribute.rsplit_once('-') {
        Some((n, s)) if s.chars().all(|c| c.is_ascii_digit()) && !s.is_empty() => {
            (n, s.parse().unwrap_or(0))
        }
        _ => (attribute, 0),
    };
    let rest = spec
        .renames
        .iter()
        .find(|(_, a)| *a == name)
        .map_or(name, |(k, _)| *k);
    (format!("{}{rest}", spec.prefix), slot)
}

/// Values on parts that are not part data, so no export writes them (NEWS-005): the
/// insert center's tags and the user's favorite flag, and the list derived from the other
/// parts' replacements.
pub const NOT_PART_DATA: [&str; 3] = [
    parts::TAGS_KEY,
    parts::FAVORITE_KEY,
    parts::REPLACED_PARTS_KEY,
];

/// Attributes of object `o` by `spec`: every value whose key has the prefix, `skip` left out.
fn attrs_of(
    spec: &Spec,
    o: &Object,
    unit: LengthUnit,
    skip: &dyn Fn(&str) -> bool,
) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for (k, slot, v) in o.props.iter() {
        if skip(k) || NOT_PART_DATA.contains(&k) {
            continue;
        }
        if let (Some(a), Some(t)) = (attribute_of(spec, k, slot), encode(v, unit)) {
            out.push((a, t));
        }
    }
    out
}

fn element_of(spec: &Spec, o: &Object, unit: LengthUnit) -> Element {
    Element {
        name: spec.element.into(),
        attrs: attrs_of(spec, o, unit, &|_| false),
        children: Vec::new(),
    }
}

fn rows(
    spec: &Spec,
    rows: ps::Rows,
    doc: &Document,
    parent: ObjectId,
    unit: LengthUnit,
) -> Vec<Element> {
    rows.of(doc, parent)
        .into_iter()
        .map(|o| element_of(spec, o, unit))
        .collect()
}

/// The children every part or variant element holds: its free and user-defined properties,
/// attributes, templates, positions and accessories.
fn part_children(doc: &Document, o: &Object, unit: LengthUnit) -> Vec<Element> {
    let mut out = Vec::new();
    let mut free: BTreeMap<u16, Element> = BTreeMap::new();
    for (k, slot, v) in o.props.iter() {
        if let Some((_, a)) = FREE_KEYS.iter().find(|(key, _)| *key == k) {
            let e = free.entry(slot).or_insert_with(|| {
                let mut e = Element::new("free-property");
                e.set("property_index", slot.to_string());
                e
            });
            if let Some(t) = encode(v, unit) {
                e.set(a, t);
            }
        } else if k == ATTRIBUTE_KEY {
            let mut e = Element::new("attribute-item");
            e.set("property_index", slot.to_string());
            e.set("attribute", encode(v, unit).unwrap_or_default());
            out.push(e);
        } else if !k.starts_with("part.") && up::find(doc, k).is_some_and(|p| p.is_part_property())
        {
            // FDEF-078: a user-defined property's value, by identifying name.
            let mut e = Element::new("user-property");
            e.set("user_defined_properties_identifying_name", k);
            e.set("property_index", slot.to_string());
            e.set(
                "user_defined_properties_value",
                encode(v, unit).unwrap_or_default(),
            );
            out.push(e);
        }
    }
    out.extend(free.into_values());
    out.extend(rows(&TEMPLATE, TEMPLATES, doc, o.id, unit));
    let positions = if o.get(parts::RECORD_TYPE_KEY).and_then(Value::as_int)
        == Some(crate::format::Choice::code(parts::RecordType::Module))
    {
        &MODULE_ITEM
    } else {
        &ASSEMBLY_ITEM
    };
    out.extend(rows(positions, ps::POSITIONS, doc, o.id, unit));
    out.extend(rows(&ACCESSORY_ITEM, ps::ACCESSORIES, doc, o.id, unit));
    out.extend(rows(&SAFETY_VALUE, ps::SAFETY_VALUES, doc, o.id, unit));
    for (spec, r) in MECHANICS_ROWS {
        out.extend(rows(spec, r, doc, o.id, unit));
    }
    out.extend(rows(&DRILL_REF, crate::drilling::REFS, doc, o.id, unit));
    out
}

/// The mechanics tables and their elements (FDEF-084…087).
const MECHANICS_ROWS: [(&Spec, ps::Rows); 4] = [
    (&DOOR_ITEM, ps::DOORS),
    (&PANEL_ITEM, ps::PANELS),
    (&RAIL_ITEM, ps::RAILS),
    (&KEEP_OUT_AREA, ps::KEEP_OUT_AREAS),
];

/// Function templates as ordered rows (ADR-0064's position key).
const TEMPLATES: ps::Rows = ps::Rows {
    class: crate::function_template::CLASS,
    position: crate::function_template::POSITION_KEY,
};

/// Whether `k` is written as a row element of its own, not as an attribute of the part.
fn row_key(doc: &Document, k: &str) -> bool {
    FREE_KEYS.iter().any(|(key, _)| *key == k)
        || k == ATTRIBUTE_KEY
        || (!k.starts_with("part.") && up::find(doc, k).is_some())
}

/// What an export takes along (PART-036): the records `ids` name (a part takes every variant
/// of its number) and, `complete`, what they reference: positions' and accessories' parts,
/// accessory lists and placements, connection point patterns and addresses. The definitions
/// of the user-defined properties the parts hold always come along.
pub fn export(doc: &Document, ids: &[ObjectId], complete: bool, unit: LengthUnit) -> Element {
    let mut numbers: Vec<String> = Vec::new();
    let mut records: Vec<ObjectId> = Vec::new();
    for id in ids {
        let Some(o) = doc.get(*id) else { continue };
        if o.class == parts::CLASS {
            let n = Part(o).number().to_string();
            if !numbers.contains(&n) {
                numbers.push(n);
            }
        } else if !records.contains(id) {
            records.push(*id);
        }
    }
    if complete {
        let mut k = 0;
        while k < numbers.len() {
            let n = numbers[k].clone();
            k += 1;
            for v in parts::parts(doc).filter(|o| Part(o).number() == n) {
                let mut named: Vec<String> = Vec::new();
                for row in ps::POSITIONS.of(doc, v.id) {
                    named.push(row.text(ps::POS_PART_KEY).to_string());
                }
                for row in ps::ACCESSORIES.of(doc, v.id) {
                    let name = row.text(ps::ACC_PART_KEY);
                    match ps::list(doc, name) {
                        Some(l) => {
                            if !records.contains(&l.id) {
                                records.push(l.id);
                            }
                            for e in ps::ENTRIES.of(doc, l.id) {
                                named.push(e.text(ps::ENTRY_PART_KEY).to_string());
                            }
                        }
                        None => named.push(name.to_string()),
                    }
                    if let Some(p) = ps::placement(doc, row.text(ps::ACC_PLACEMENT_KEY))
                        && !records.contains(&p.id)
                    {
                        records.push(p.id);
                    }
                }
                if let Some(p) = pd::pattern(doc, v.text(pd::PATTERN_KEY))
                    && !records.contains(&p.id)
                {
                    records.push(p.id);
                }
                // FDEF-093: the drilling patterns its Manufacturing tab names.
                for r in crate::drilling::REFS.of(doc, v.id) {
                    if let Some(p) =
                        crate::drilling::pattern(doc, r.text(crate::drilling::REF_NAME_KEY))
                        && !records.contains(&p.id)
                    {
                        records.push(p.id);
                    }
                }
                for key in [parts::MANUFACTURER_KEY, parts::SUPPLIER_KEY] {
                    let short = v.text(key);
                    if let Some(a) = doc
                        .of_class(parts::ADDRESS_CLASS)
                        .find(|a| !short.is_empty() && a.text(parts::SHORT_NAME_KEY) == short)
                        && !records.contains(&a.id)
                    {
                        records.push(a.id);
                    }
                }
                for n in named {
                    if !n.is_empty()
                        && !numbers.contains(&n)
                        && parts::parts(doc).any(|o| Part(o).number() == n)
                    {
                        numbers.push(n);
                    }
                }
            }
        }
    }
    let mut root = Element::new("parts-package");
    root.set("part_count", numbers.len().to_string());
    root.set("length_unit", unit.key());
    root.set("package_kind", PACKAGE_KIND);
    root.set("app_version", env!("CARGO_PKG_VERSION"));
    // The definitions the parts' values need (FDEF-098).
    let mut used: Vec<String> = Vec::new();
    for n in &numbers {
        let mut variants: Vec<&Object> = parts::parts(doc)
            .filter(|o| Part(o).number() == *n)
            .collect();
        variants.sort_by(|a, b| Part(a).variant().cmp(Part(b).variant()));
        let Some((first, rest)) = variants.split_first() else {
            continue;
        };
        for v in &variants {
            for (k, _, _) in v.props.iter() {
                if !k.starts_with("part.")
                    && !used.iter().any(|u| u == k)
                    && up::find(doc, k).is_some()
                {
                    used.push(k.to_string());
                }
            }
        }
        let skip = |k: &str| row_key(doc, k);
        let mut e = Element {
            name: "part".into(),
            attrs: attrs_of(&PART, first, unit, &skip),
            children: part_children(doc, first, unit),
        };
        for v in rest {
            let all = attrs_of(&PART, v, unit, &skip);
            let differing: Vec<(String, String)> = all
                .into_iter()
                .filter(|(a, t)| e.attr(a) != Some(t.as_str()) || a == "variant")
                .collect();
            e.children.push(Element {
                name: "variant".into(),
                attrs: differing,
                children: part_children(doc, v, unit),
            });
        }
        root.children.push(e);
    }
    for name in used {
        if let Some(p) = up::find(doc, &name).and_then(|p| doc.get(p.id)) {
            root.children.push(element_of(&DEFINITION, p, unit));
        }
    }
    // The user's function definitions the templates name (ADR-0254).
    let mut own: Vec<&str> = Vec::new();
    for v in parts::parts(doc).filter(|o| numbers.iter().any(|n| n == Part(o).number())) {
        for t in crate::function_template::templates(doc, v.id) {
            let key = t.text(crate::function_template::DEFINITION_KEY);
            if let Some(text) = crate::own_definitions::text(key)
                && !own.contains(&text)
            {
                own.push(text);
            }
        }
    }
    for text in own {
        let mut e = Element::new(OWN_DEFINITION);
        e.set("data", text);
        root.children.push(e);
    }
    for id in records {
        let Some(o) = doc.get(id) else { continue };
        let e = match o.class.as_str() {
            ps::LIST_CLASS => {
                let mut e = element_of(&LIST, o, unit);
                e.children = rows(&LIST_ITEM, ps::ENTRIES, doc, id, unit);
                e
            }
            ps::PLACEMENT_CLASS => {
                let mut e = element_of(&PLACEMENT, o, unit);
                e.children = rows(&PLACEMENT_ITEM, ps::PLACEMENT_ROWS, doc, id, unit);
                e
            }
            pd::PATTERN_CLASS => {
                let mut e = element_of(&PATTERN, o, unit);
                e.children = pd::points(doc, id)
                    .into_iter()
                    .map(|p| element_of(&PATTERN_ITEM, p, unit))
                    .collect();
                e
            }
            crate::drilling::PATTERN_CLASS => {
                let mut e = element_of(&DRILL_PATTERN, o, unit);
                e.children = rows(&DRILL_ITEM, crate::drilling::ITEMS, doc, id, unit);
                e
            }
            parts::ADDRESS_CLASS => element_of(&ADDRESS, o, unit),
            _ => continue,
        };
        root.children.push(e);
    }
    root
}

/// The user-defined properties of `doc` that `wanted` picks, as a package without parts.
pub fn definitions(doc: &Document, wanted: impl Fn(&Object) -> bool) -> Element {
    let unit = LengthUnit::Mm;
    let mut root = export(doc, &[], false, unit);
    root.children = doc
        .of_class(up::CLASS)
        .filter(|o| wanted(o))
        .map(|o| element_of(&DEFINITION, o, unit))
        .collect();
    root
}

/// A value of a part in a package that cannot be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unread {
    pub number: String,
    pub variant: String,
    /// The property, as a library element's content names it.
    pub key: String,
    pub text: String,
}

/// The values of the parts of `pkg` an import leaves out because nothing can read them, such
/// as a number with an unknown unit (CLD-064).
pub fn unreadable(reg: &PropertyRegistry, pkg: &Element) -> Vec<Unread> {
    let unit = match pkg.attr("length_unit").unwrap_or("mm") {
        "inch" | "in" => LengthUnit::Inch,
        _ => LengthUnit::Mm,
    };
    let mut out = Vec::new();
    for part in pkg.children.iter().filter(|e| e.name == PART.element) {
        let mut read = |e: &Element, attrs: &[(String, String)]| {
            let own = |key: &str| {
                let named = |a: &(String, String)| key_of(&PART, &a.0) == (key.to_string(), 0);
                attrs.iter().find(|a| named(a)).map_or("", |a| a.1.as_str())
            };
            let Ok((number, variant)) =
                parts::identity(own(parts::NUMBER_KEY), own(parts::VARIANT_KEY))
            else {
                return;
            };
            for (a, text) in &e.attrs {
                let (key, slot) = key_of(&PART, a);
                if reg
                    .get(parts::CLASS, &key)
                    .is_some_and(|d| !d.read_only && decode(text, d.value_type, unit).is_err())
                {
                    out.push(Unread {
                        number: number.clone(),
                        variant: variant.clone(),
                        key: crate::settings::index_key(&key, slot.into()),
                        text: text.clone(),
                    });
                }
            }
        };
        read(part, &part.attrs);
        for v in part.children.iter().filter(|e| e.name == "variant") {
            let mut all = v.attrs.clone();
            all.extend(part.attrs.iter().cloned());
            read(v, &all);
        }
    }
    out
}

/// How an import treats records the database has (PART-036).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Behaviour {
    #[default]
    AddNew,
    UpdateExisting,
    UpdateAndAdd,
    ReplaceAndAdd,
}

impl Behaviour {
    pub const ALL: [Behaviour; 4] = [
        Behaviour::AddNew,
        Behaviour::UpdateExisting,
        Behaviour::UpdateAndAdd,
        Behaviour::ReplaceAndAdd,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Behaviour::AddNew => "Add new only",
            Behaviour::UpdateExisting => "Update existing only",
            Behaviour::UpdateAndAdd => "Update existing and add new",
            Behaviour::ReplaceAndAdd => "Replace existing and add new",
        }
    }

    fn adds(self) -> bool {
        self != Behaviour::UpdateExisting
    }

    fn updates(self) -> bool {
        self != Behaviour::AddNew
    }
}

/// A field assignment scheme (PART-036): source attributes renamed (to nothing: ignored), the
/// part keys an update must not overwrite, and whether templates and accessories are kept.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Assignment {
    pub map: Vec<(String, String)>,
    pub protected: Vec<String>,
    pub protect_templates: bool,
    pub protect_accessories: bool,
}

impl Assignment {
    /// The attributes of a part or variant element after the scheme's renames.
    fn apply(&self, attrs: &[(String, String)]) -> Vec<(String, String)> {
        attrs
            .iter()
            .filter_map(|(a, v)| match self.map.iter().find(|(s, _)| s == a) {
                Some((_, t)) if t.is_empty() => None,
                Some((_, t)) => Some((t.clone(), v.clone())),
                None => Some((a.clone(), v.clone())),
            })
            .collect()
    }

    /// The scheme as scheme values: `map` lines `source=target`, `protected` keys one per
    /// line, the two flags.
    pub fn to_values(&self) -> BTreeMap<String, Value> {
        BTreeMap::from([
            (
                "map".into(),
                Value::Text(
                    self.map
                        .iter()
                        .map(|(s, t)| format!("{s}={t}"))
                        .collect::<Vec<_>>()
                        .join("\n"),
                ),
            ),
            ("protected".into(), Value::Text(self.protected.join("\n"))),
            (
                "protect_templates".into(),
                Value::Bool(self.protect_templates),
            ),
            (
                "protect_accessories".into(),
                Value::Bool(self.protect_accessories),
            ),
        ])
    }

    pub fn from_values(v: &BTreeMap<String, Value>) -> Assignment {
        let text = |k: &str| v.get(k).and_then(Value::as_text).unwrap_or("");
        let flag = |k: &str| matches!(v.get(k), Some(Value::Bool(true)));
        Assignment {
            map: text("map")
                .lines()
                .filter_map(|l| l.split_once('='))
                .map(|(s, t)| (s.trim().to_string(), t.trim().to_string()))
                .filter(|(s, _)| !s.is_empty())
                .collect(),
            protected: text("protected")
                .lines()
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .map(str::to_string)
                .collect(),
            protect_templates: flag("protect_templates"),
            protect_accessories: flag("protect_accessories"),
        }
    }
}

/// The scheme group of field assignment schemes (PART-036), the user's.
pub const ASSIGNMENT_GROUP: &str = "parts.field_assignment";

/// What an import does: its changes, and what it reports.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Imported {
    pub changes: Vec<Change>,
    pub added: usize,
    pub updated: usize,
    pub skipped: usize,
    pub warnings: Vec<String>,
}

/// Values of `spec`'s class from `attrs`, typed by the registry; unknown attributes warned
/// once, read-only keys ignored (FDEF conventions) except for property definitions, whose
/// identifying name is read-only once made and which are only ever added.
fn values_of(
    reg: &PropertyRegistry,
    spec: &Spec,
    attrs: &[(String, String)],
    unit: LengthUnit,
    warnings: &mut Vec<String>,
) -> Vec<(String, u16, Value)> {
    let keep_read_only = spec.class == up::CLASS;
    let mut out = Vec::new();
    for (a, text) in attrs {
        let (key, slot) = key_of(spec, a);
        let Some(def) = reg.get(spec.class, &key) else {
            let w = format!("{}: unknown attribute {a} skipped", spec.element);
            if !warnings.contains(&w) {
                warnings.push(w);
            }
            continue;
        };
        if def.read_only && !keep_read_only {
            continue;
        }
        match decode(text, def.value_type, unit) {
            Ok(v) => out.push((key, slot, v)),
            Err(e) => warnings.push(format!("{}: {a}: {e}", spec.element)),
        }
    }
    out
}

fn new_object(class: &str, parent: ObjectId, values: &[(String, u16, Value)]) -> Object {
    let mut o = Object::new(class);
    o.parent = Some(parent);
    for (k, slot, v) in values {
        o.props.insert_raw(k, *slot, v.clone());
    }
    o
}

/// The rows of `parent` from row elements `children` of `spec`, as inserts.
fn row_inserts(
    reg: &PropertyRegistry,
    spec: &Spec,
    children: &[&Element],
    parent: ObjectId,
    unit: LengthUnit,
    warnings: &mut Vec<String>,
) -> Vec<Change> {
    children
        .iter()
        .map(|e| {
            let values = values_of(reg, spec, &e.attrs, unit, warnings);
            Change::Insert(new_object(spec.class, parent, &values))
        })
        .collect()
}

impl Imported {
    /// Texts brought for a property `doc` has join its other languages instead of replacing
    /// them (AUTO-032: ADDITIONAL_LANGUAGE).
    pub fn keep_languages(&mut self, doc: &Document) {
        for c in &mut self.changes {
            if let Change::SetProp {
                id,
                key,
                slot,
                value: Some(Value::MlText(new)),
            } = c
                && let Some(Value::MlText(old)) = doc.get(*id).and_then(|o| o.props.get(key, *slot))
            {
                let mut all = old.clone();
                all.0.append(&mut new.0);
                *new = all;
            }
        }
    }
}

/// Whether replacing an object leaves its value of `key`: what the program keeps itself, such
/// as the creation date, comes with no package and nobody may clear it.
fn kept_on_replacing(reg: &PropertyRegistry, class: &str, key: &str) -> bool {
    reg.get(class, key).is_some_and(|d| d.read_only)
}

/// Imports package `pkg` into the database `doc` with root `root` (PART-036): property
/// definitions added when new; records and parts added, updated or replaced by `behaviour`;
/// the part attributes renamed by `assignment`, its protected keys and rows kept on update.
pub fn import(
    doc: &Document,
    reg: &PropertyRegistry,
    root: ObjectId,
    pkg: &Element,
    behaviour: Behaviour,
    assignment: &Assignment,
) -> Result<Imported, String> {
    if pkg.name != "parts-package" {
        return Err("not a parts package".into());
    }
    let mut out = Imported::default();
    let unit = match pkg.attr("length_unit").unwrap_or("mm") {
        "inch" | "in" => LengthUnit::Inch,
        _ => LengthUnit::Mm,
    };
    if let Some(k) = pkg.attr("package_kind")
        && k != PACKAGE_KIND
    {
        out.warnings.push(format!(
            "Package kind {k} is not {PACKAGE_KIND}; read as far as possible"
        ));
    }
    // Function definitions first: the templates name them.
    for e in pkg.children.iter().filter(|e| e.name == OWN_DEFINITION) {
        if let Err(err) = crate::own_definitions::register(e.attr("data").unwrap_or("")) {
            out.warnings.push(format!("Function definition: {err}"));
        }
    }
    // Then property definitions, so the parts' values are known (FDEF-098): only added.
    let mut reg = reg.clone();
    let mut defs = Document::new();
    for e in pkg.children.iter().filter(|e| e.name == DEFINITION.element) {
        let values = values_of(&reg, &DEFINITION, &e.attrs, unit, &mut out.warnings);
        let o = new_object(up::CLASS, root, &values);
        let Some(p) = up::UserProperty::of(&o) else {
            continue;
        };
        if up::find(doc, &p.name).is_some() {
            continue;
        }
        if let Err(err) = up::check_name(doc, &p.name) {
            out.warnings.push(format!("{}: {err}", p.name));
            continue;
        }
        defs.insert(o.clone());
        out.changes.push(Change::Insert(o));
    }
    if !defs.is_empty() {
        let mut all = Document::new();
        for o in doc.of_class(up::CLASS).chain(defs.of_class(up::CLASS)) {
            all.insert(o.clone());
        }
        reg = up::registry(&reg, &all);
    }
    let reg = &reg;
    let kept = |class: &str, key: &str| kept_on_replacing(reg, class, key);
    // Package-level records, by name.
    for e in &pkg.children {
        let (spec, rows_spec, name_key, existing): (
            &Spec,
            Option<(&Spec, &str)>,
            &str,
            Option<&Object>,
        ) = match e.name.as_str() {
            "accessory-list" => {
                let n = e.attr("name_accessory_list").unwrap_or("");
                (
                    &LIST,
                    Some((&LIST_ITEM, "accessory-list-item")),
                    ps::LIST_NAME_KEY,
                    ps::list(doc, n),
                )
            }
            "accessory-placement" => {
                let n = e.attr("name_accessory_placement").unwrap_or("");
                (
                    &PLACEMENT,
                    Some((&PLACEMENT_ITEM, "accessory-placement-item")),
                    ps::PLACEMENT_NAME_KEY,
                    ps::placement(doc, n),
                )
            }
            "connection-pattern" => {
                let n = e.attr("name_connection_point_pattern").unwrap_or("");
                (
                    &PATTERN,
                    Some((&PATTERN_ITEM, "connection-pattern-item")),
                    pd::PATTERN_NAME_KEY,
                    pd::pattern(doc, n),
                )
            }
            "drilling-pattern" => {
                let n = e.attr("name").unwrap_or("");
                (
                    &DRILL_PATTERN,
                    Some((&DRILL_ITEM, "drilling-pattern-item")),
                    crate::drilling::NAME_KEY,
                    crate::drilling::pattern(doc, n),
                )
            }
            "address" => {
                let short = e.attr("short_name").unwrap_or("");
                let kind = e.attr("record_type").unwrap_or("0");
                let found = doc.of_class(parts::ADDRESS_CLASS).find(|a| {
                    a.text(parts::SHORT_NAME_KEY) == short
                        && a.get(parts::ADDRESS_KIND_KEY)
                            .and_then(Value::as_int)
                            .unwrap_or(0)
                            .to_string()
                            == kind
                });
                (&ADDRESS, None, parts::SHORT_NAME_KEY, found)
            }
            "part" | "parts-package" | "property-definition" | OWN_DEFINITION => continue,
            other => {
                let w = format!("Element {other} skipped");
                if !out.warnings.contains(&w) {
                    out.warnings.push(w);
                }
                continue;
            }
        };
        let values = values_of(reg, spec, &e.attrs, unit, &mut out.warnings);
        if values.iter().all(|(k, _, _)| k != name_key) {
            out.warnings
                .push(format!("{} without a name skipped", e.name));
            continue;
        }
        let items: Vec<&Element> = rows_spec
            .map(|(_, n)| e.children.iter().filter(|c| c.name == n).collect())
            .unwrap_or_default();
        match existing {
            Some(o) if behaviour.updates() => {
                if behaviour == Behaviour::ReplaceAndAdd {
                    for (k, slot, _) in o.props.iter() {
                        if !values.iter().any(|(x, s, _)| x == k && *s == slot)
                            && !kept(&o.class, k)
                        {
                            out.changes.push(Change::SetProp {
                                id: o.id,
                                key: k.into(),
                                slot,
                                value: None,
                            });
                        }
                    }
                }
                for (k, slot, v) in &values {
                    if o.props.get(k, *slot) != Some(v) {
                        out.changes.push(Change::SetProp {
                            id: o.id,
                            key: k.clone(),
                            slot: *slot,
                            value: Some(v.clone()),
                        });
                    }
                }
                if let Some((rs, _)) = rows_spec {
                    out.changes.extend(
                        doc.children(o.id)
                            .filter(|c| c.class == rs.class)
                            .map(|c| Change::Remove(c.id)),
                    );
                    out.changes
                        .extend(row_inserts(reg, rs, &items, o.id, unit, &mut out.warnings));
                }
                out.updated += 1;
            }
            Some(_) => out.skipped += 1,
            None if behaviour.adds() => {
                let o = new_object(spec.class, root, &values);
                let id = o.id;
                out.changes.push(Change::Insert(o));
                if let Some((rs, _)) = rows_spec {
                    out.changes
                        .extend(row_inserts(reg, rs, &items, id, unit, &mut out.warnings));
                }
                out.added += 1;
            }
            None => out.skipped += 1,
        }
    }
    // Parts and their variants.
    for e in pkg.children.iter().filter(|e| e.name == "part") {
        let base = assignment.apply(&e.attrs);
        let mut elements: Vec<(Vec<(String, String)>, &Element)> = vec![(base.clone(), e)];
        for v in e.children.iter().filter(|c| c.name == "variant") {
            let mut attrs = base.clone();
            for (a, t) in assignment.apply(&v.attrs) {
                match attrs.iter_mut().find(|(x, _)| *x == a) {
                    Some((_, old)) => *old = t,
                    None => attrs.push((a, t)),
                }
            }
            elements.push((attrs, v));
        }
        for (attrs, el) in elements {
            import_part(
                doc, reg, root, &attrs, el, unit, behaviour, assignment, &mut out,
            );
        }
    }
    Ok(out)
}

/// One part or variant element: inserted, updated, replaced or skipped.
#[allow(clippy::too_many_arguments)]
fn import_part(
    doc: &Document,
    reg: &PropertyRegistry,
    root: ObjectId,
    attrs: &[(String, String)],
    el: &Element,
    unit: LengthUnit,
    behaviour: Behaviour,
    assignment: &Assignment,
    out: &mut Imported,
) {
    let values = values_of(reg, &PART, attrs, unit, &mut out.warnings);
    let text = |k: &str| {
        values
            .iter()
            .find(|(x, s, _)| x == k && *s == 0)
            .and_then(|(_, _, v)| v.as_text())
            .unwrap_or("")
            .to_string()
    };
    let (number, variant) =
        match parts::identity(&text(parts::NUMBER_KEY), &text(parts::VARIANT_KEY)) {
            Ok(x) => x,
            Err(e) => {
                out.warnings.push(e);
                out.skipped += 1;
                return;
            }
        };
    let module = values.iter().any(|(k, _, v)| {
        k == parts::RECORD_TYPE_KEY
            && *v == Value::Int(crate::format::Choice::code(parts::RecordType::Module))
    });
    let positions = if module { &MODULE_ITEM } else { &ASSEMBLY_ITEM };
    let children =
        |name: &str| -> Vec<&Element> { el.children.iter().filter(|c| c.name == name).collect() };
    // Free and user-defined properties and attributes: values of their own (FDEF-077/078/081).
    let mut added: Vec<(String, u16, Value)> = Vec::new();
    for f in children("free-property") {
        let slot: u16 = f
            .attr("property_index")
            .and_then(|s| s.parse().ok())
            .unwrap_or(1);
        for (key, a) in FREE_KEYS {
            if let Some(t) = f.attr(a)
                && let Some(def) = reg.get(parts::CLASS, key)
                && let Ok(v) = decode(t, def.value_type, unit)
            {
                added.push((key.into(), slot, v));
            }
        }
    }
    for u in children("user-property") {
        let name = u
            .attr("user_defined_properties_identifying_name")
            .unwrap_or("");
        let slot: u16 = u
            .attr("property_index")
            .and_then(|s| s.parse().ok())
            .unwrap_or(0);
        match reg.get(parts::CLASS, name) {
            Some(def) => match decode(
                u.attr("user_defined_properties_value").unwrap_or(""),
                def.value_type,
                unit,
            ) {
                Ok(v) => added.push((name.into(), slot, v)),
                Err(e) => out.warnings.push(format!("{name}: {e}")),
            },
            None => out.warnings.push(format!(
                "User-defined property {name} has no definition; skipped"
            )),
        }
    }
    for a in children("attribute-item") {
        let slot: u16 = a
            .attr("property_index")
            .and_then(|s| s.parse().ok())
            .unwrap_or(1);
        added.push((
            ATTRIBUTE_KEY.into(),
            slot,
            Value::Text(a.attr("attribute").unwrap_or("").into()),
        ));
    }
    let mut row_sets: Vec<(&Spec, ps::Rows, Vec<&Element>, bool)> = vec![
        (
            &TEMPLATE,
            TEMPLATES,
            children("function-template"),
            assignment.protect_templates,
        ),
        (positions, ps::POSITIONS, children(positions.element), false),
        (
            &ACCESSORY_ITEM,
            ps::ACCESSORIES,
            children("accessory-item"),
            assignment.protect_accessories,
        ),
        (
            &SAFETY_VALUE,
            ps::SAFETY_VALUES,
            children(SAFETY_VALUE.element),
            false,
        ),
    ];
    for (spec, r) in MECHANICS_ROWS {
        row_sets.push((spec, r, children(spec.element), false));
    }
    row_sets.push((
        &DRILL_REF,
        crate::drilling::REFS,
        children(DRILL_REF.element),
        false,
    ));
    match parts::find(doc, &number, &variant) {
        Some(o) if behaviour.updates() => {
            let replace = behaviour == Behaviour::ReplaceAndAdd;
            let kept = |class: &str, key: &str| kept_on_replacing(reg, class, key);
            let protected = |k: &str| !replace && assignment.protected.iter().any(|p| p == k);
            if replace {
                for (k, slot, _) in o.props.iter() {
                    if !values
                        .iter()
                        .chain(&added)
                        .any(|(x, s, _)| x == k && *s == slot)
                        && !kept(&o.class, k)
                    {
                        out.changes.push(Change::SetProp {
                            id: o.id,
                            key: k.into(),
                            slot,
                            value: None,
                        });
                    }
                }
            }
            for (k, slot, v) in &values {
                if !protected(k) && o.props.get(k, *slot) != Some(v) {
                    out.changes.push(Change::SetProp {
                        id: o.id,
                        key: k.clone(),
                        slot: *slot,
                        value: Some(v.clone()),
                    });
                }
            }
            // PART-036: free and user-defined properties and attributes are only added.
            for (k, slot, v) in &added {
                if replace || o.props.get(k, *slot).is_none() {
                    out.changes.push(Change::SetProp {
                        id: o.id,
                        key: k.clone(),
                        slot: *slot,
                        value: Some(v.clone()),
                    });
                }
            }
            for (spec, rows, items, keep) in &row_sets {
                if *keep && !replace {
                    continue;
                }
                out.changes
                    .extend(rows.of(doc, o.id).iter().map(|r| Change::Remove(r.id)));
                out.changes
                    .extend(row_inserts(reg, spec, items, o.id, unit, &mut out.warnings));
            }
            out.updated += 1;
        }
        Some(_) => out.skipped += 1,
        None if behaviour.adds() => {
            let mut all = values.clone();
            all.extend(added);
            let mut o = new_object(parts::CLASS, root, &all);
            o.props
                .insert_raw(parts::NUMBER_KEY, 0, Value::Text(number));
            o.props
                .insert_raw(parts::VARIANT_KEY, 0, Value::Text(variant));
            let id = o.id;
            out.changes.push(Change::Insert(o));
            for (spec, rows, items, _) in &row_sets {
                let _ = rows;
                out.changes
                    .extend(row_inserts(reg, spec, items, id, unit, &mut out.warnings));
            }
            out.added += 1;
        }
        None => out.skipped += 1,
    }
}

/// The parts of a CSV table (SYS-008): the first row names the columns, each further row is
/// a part element with those attributes (renamed by the field assignment scheme on import).
pub fn package_from_table(rows: &[Vec<String>]) -> Element {
    let mut root = Element::new("parts-package");
    root.set("package_kind", PACKAGE_KIND);
    let Some((header, body)) = rows.split_first() else {
        return root;
    };
    for r in body {
        if r.iter().all(|c| c.trim().is_empty()) {
            continue;
        }
        let mut e = Element::new("part");
        for (h, c) in header.iter().zip(r) {
            if !h.trim().is_empty() && !c.is_empty() {
                e.set(h.trim(), c.clone());
            }
        }
        root.children.push(e);
    }
    root.set("part_count", root.children.len().to_string());
    root
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Session;
    use crate::format::Choice;

    const PRICE: &str = "part.purchase_price_price_unit_currency_1";

    fn db() -> (Session, ObjectId) {
        let mut s = Session::new(Document::new(), PropertyRegistry::standard())
            .with_rules(Box::new(parts::Rules));
        let root = parts::new_database("T");
        let root_id = root.id;
        s.commit_system("db", vec![Change::Insert(root)]).unwrap();
        (s, root_id)
    }

    fn part(s: &mut Session, root: ObjectId, n: &str, v: &str) -> ObjectId {
        let (p, c) = parts::new_part(&s.doc, root, n, v).unwrap();
        s.commit("p", vec![c]).unwrap();
        p
    }

    fn t(x: &str) -> Value {
        Value::Text(x.into())
    }

    fn imported(
        s: &mut Session,
        root: ObjectId,
        pkg: &Element,
        b: Behaviour,
        a: &Assignment,
    ) -> Imported {
        let reg = s.registry.clone();
        let out = import(&s.doc, &reg, root, pkg, b, a).unwrap();
        s.commit("import", out.changes.clone()).unwrap();
        out
    }

    #[test]
    fn an_additional_language_joins_the_ones_there() {
        // AUTO-032: with ADDITIONAL_LANGUAGE an import adds its languages to a text.
        const KEY: &str = "part.description";
        let text = |l: &str, x: &str| Value::MlText(MlText::single(Lang::new(l), x));
        let (mut s, root) = db();
        let p = part(&mut s, root, "A", "");
        s.commit("de", vec![Change::set(p, KEY, text("de", "Schütz"))])
            .unwrap();
        let pkg = export(&s.doc, &[p], true, LengthUnit::default());
        s.commit("en", vec![Change::set(p, KEY, text("en", "Contactor"))])
            .unwrap();
        let reg = s.registry.clone();
        let mut out = import(
            &s.doc,
            &reg,
            root,
            &pkg,
            Behaviour::UpdateExisting,
            &Assignment::default(),
        )
        .unwrap();
        out.keep_languages(&s.doc);
        s.commit("import", out.changes).unwrap();
        let Some(Value::MlText(all)) = s.doc.get(p).unwrap().get(KEY) else {
            panic!("no description")
        };
        assert_eq!(all.get_exact(&Lang::new("de")), Some("Schütz"));
        assert_eq!(all.get_exact(&Lang::new("en")), Some("Contactor"));
    }

    /// A database holding every kind of record the exchange carries.
    fn rich() -> (Session, ObjectId) {
        let (mut s, root) = db();
        let p = part(&mut s, root, "SIE.3RT", "");
        let v = part(&mut s, root, "SIE.3RT", "1");
        let cap = part(&mut s, root, "CAP", "");
        let lang = Lang::new("en");
        s.commit(
            "data",
            vec![
                Change::set(
                    p,
                    "part.description",
                    Value::MlText(MlText::single(lang.clone(), "Contactor; 3 pole")),
                ),
                Change::set(p, PRICE, Value::Dec(12.5)),
                Change::set(
                    p,
                    parts::RECORD_TYPE_KEY,
                    Value::Int(parts::RecordType::Assembly.code()),
                ),
                Change::set(v, "part.order_number", t("ORD-1")),
                Change::set(cap, ps::IS_ACCESSORY_KEY, Value::Bool(true)),
                Change::SetProp {
                    id: p,
                    key: "part.free_properties_displayed_name".into(),
                    slot: 2,
                    value: Some(Value::MlText(MlText::single(lang.clone(), "Weight"))),
                },
                Change::SetProp {
                    id: p,
                    key: "part.free_properties_unit".into(),
                    slot: 2,
                    value: Some(t("kg")),
                },
            ],
        )
        .unwrap();
        let prop = up::UserProperty::for_parts("Acme.Color");
        let (_, c) = up::create(&s.doc, root, &prop).unwrap();
        s.commit("prop", vec![c]).unwrap();
        s.commit("udp", vec![Change::set(p, "Acme.Color", t("red"))])
            .unwrap();
        let coil = crate::function_definitions::library()
            .definitions
            .iter()
            .find(|d| !d.general && d.key.contains("/coil/coil_2"))
            .unwrap()
            .key
            .clone();
        let (_, c) = crate::function_template::add(&s.doc, p, &coil).unwrap();
        s.commit("t", vec![c]).unwrap();
        let (_, c) = ps::POSITIONS.add(
            &s.doc,
            p,
            &[
                (ps::POS_PART_KEY, t("CAP")),
                (ps::POS_QUANTITY_KEY, Value::Int(2)),
                (ps::POS_DT_KEY, t("-S1")),
            ],
        );
        s.commit("pos", vec![c]).unwrap();
        let (l, c) = ps::new_list(&s.doc, root);
        s.commit("list", vec![c]).unwrap();
        let (_, c) = ps::ENTRIES.add(&s.doc, l, &[(ps::ENTRY_PART_KEY, t("CAP"))]);
        s.commit("entry", vec![c]).unwrap();
        let (_, c) = ps::ACCESSORIES.add(&s.doc, p, &[(ps::ACC_PART_KEY, t("New(1)"))]);
        s.commit("acc", vec![c]).unwrap();
        // FDEF-088: a use case with its range and values.
        let (_, c) = ps::SAFETY_VALUES.add(
            &s.doc,
            p,
            &[
                (
                    ps::SAFETY_LEVEL_KEYS[0],
                    Value::MlText(crate::value::MlText::single(lang.clone(), "Drive 1")),
                ),
                (ps::SAFETY_RANGE_KEYS[2], Value::Bool(true)),
                (ps::SAFETY_TEXT_KEYS[0].0, t("d")),
                (ps::SAFETY_DECIMAL_KEYS[0].0, Value::Dec(1.5e-8)),
            ],
        );
        s.commit("safety", vec![c]).unwrap();
        // FDEF-084…087: one row of each mechanics table, every key filled.
        let d = Value::Dec;
        for (rows, values) in [
            (
                ps::DOORS,
                vec![
                    (ps::DOOR_KEYS[0].0, d(10.0)),
                    (ps::DOOR_KEYS[1].0, d(20.0)),
                    (ps::DOOR_KEYS[2].0, d(-2.5)),
                    (ps::DOOR_KEYS[3].0, t("RIT.DOOR")),
                    (ps::DOOR_KEYS[4].0, t("B")),
                ],
            ),
            (
                ps::PANELS,
                vec![
                    (ps::PANEL_KEYS[0].0, d(25.0)),
                    (ps::PANEL_KEYS[1].0, d(298.0)),
                    (ps::PANEL_KEYS[2].0, d(25.0)),
                    (ps::PANEL_KEYS[3].0, Value::Int(0)),
                    (ps::PANEL_KEYS[4].0, d(90.0)),
                    (ps::PANEL_KEYS[5].0, t("RIT.8614")),
                    (ps::PANEL_KEYS[6].0, t("A")),
                ],
            ),
            (
                ps::RAILS,
                vec![
                    (ps::RAIL_KEYS[0].0, d(1.0)),
                    (ps::RAIL_KEYS[1].0, d(2.0)),
                    (ps::RAIL_KEYS[2].0, d(3.0)),
                    (ps::RAIL_KEYS[3].0, t("TS35")),
                    (ps::RAIL_KEYS[4].0, t("")),
                    (ps::RAIL_KEYS[5].0, d(500.0)),
                ],
            ),
            (
                ps::KEEP_OUT_AREAS,
                vec![
                    (ps::KEEP_OUT_KEYS[0].0, d(5.0)),
                    (ps::KEEP_OUT_KEYS[1].0, d(6.0)),
                    (ps::KEEP_OUT_KEYS[2].0, Value::Bool(true)),
                    (ps::KEEP_OUT_KEYS[3].0, d(100.0)),
                    (ps::KEEP_OUT_KEYS[4].0, d(50.0)),
                    (ps::KEEP_OUT_KEYS[5].0, Value::Int(2)),
                ],
            ),
        ] {
            let values: Vec<(&str, Value)> =
                values.into_iter().filter(|(_, v)| *v != t("")).collect();
            let (_, c) = rows.add(&s.doc, p, &values);
            s.commit("mechanics", vec![c]).unwrap();
        }
        let (_, c) = parts::new_address(
            &s.doc,
            root,
            parts::AddressKind::ManufacturerSupplier,
            "SIE",
            "",
        )
        .unwrap();
        s.commit("address", vec![c]).unwrap();
        let (pat, c) = pd::new_pattern(&s.doc, root);
        s.commit("pattern", vec![c]).unwrap();
        let (_, c) = pd::add_point(&s.doc, pat, "13");
        s.commit("point", vec![c]).unwrap();
        s.commit(
            "uses",
            vec![
                Change::set(p, pd::PATTERN_KEY, t("New(1)")),
                Change::set(p, parts::MANUFACTURER_KEY, t("SIE")),
            ],
        )
        .unwrap();
        (s, root)
    }

    #[test]
    fn every_element_round_trips() {
        // FDEF-057 acceptance: a file holding every element round-trips through import and
        // export without loss.
        let (s, _) = rich();
        let ids: Vec<ObjectId> = parts::parts(&s.doc)
            .filter(|o| Part(o).number() == "SIE.3RT")
            .map(|o| o.id)
            .collect();
        let pkg = export(&s.doc, &ids, true, LengthUnit::Mm);
        let names: Vec<&str> = pkg.children.iter().map(|e| e.name.as_str()).collect();
        for n in [
            "part",
            "property-definition",
            "accessory-list",
            "connection-pattern",
            "address",
        ] {
            assert!(names.contains(&n), "{n} in {names:?}");
        }
        assert_eq!(
            pkg.attr("part_count"),
            Some("2"),
            "the assembly's component comes along"
        );
        let p = pkg
            .children
            .iter()
            .find(|e| e.attr("part_number") == Some("SIE.3RT"))
            .unwrap();
        assert_eq!(p.attr("description"), Some("en=Contactor;; 3 pole;"));
        let kids: Vec<&str> = p.children.iter().map(|e| e.name.as_str()).collect();
        for n in [
            "variant",
            "free-property",
            "user-property",
            "function-template",
            "assembly-item",
            "accessory-item",
            "safety-value",
            "door-item",
            "panel-item",
            "rail-item",
            "keep-out-area",
        ] {
            assert!(kids.contains(&n), "{n} in {kids:?}");
        }
        // FDEF-084…087: the attributes named as the spec writes them.
        let el = |n: &str| p.children.iter().find(|e| e.name == n).unwrap();
        assert_eq!(el("door-item").attr("door_part_number"), Some("RIT.DOOR"));
        assert_eq!(el("panel-item").attr("angle"), Some("90"));
        assert_eq!(el("rail-item").attr("length"), Some("500"));
        assert_eq!(el("keep-out-area").attr("front"), Some("1"));
        assert_eq!(el("keep-out-area").attr("width"), Some("100"));
        let safety = p
            .children
            .iter()
            .find(|e| e.name == "safety-value")
            .unwrap();
        assert_eq!(safety.attr("safety_related_values_pl"), Some("d"));
        let variant = p.children.iter().find(|e| e.name == "variant").unwrap();
        assert_eq!(variant.attr("order_number"), Some("ORD-1"));
        assert!(variant.attr("description").is_none(), "only what differs");
        // Into an empty database, then out again: the same package.
        let (mut t2, root2) = db();
        let out = imported(
            &mut t2,
            root2,
            &pkg,
            Behaviour::AddNew,
            &Assignment::default(),
        );
        assert!(out.warnings.is_empty(), "{:?}", out.warnings);
        assert_eq!(
            out.added,
            3 + 3,
            "three parts, a list, a pattern, an address"
        );
        let ids2: Vec<ObjectId> = parts::parts(&t2.doc)
            .filter(|o| Part(o).number() == "SIE.3RT")
            .map(|o| o.id)
            .collect();
        let again = export(&t2.doc, &ids2, true, LengthUnit::Mm);
        assert_eq!(again, pkg);
    }

    #[test]
    fn update_only_changes_prices_and_adds_no_parts() {
        // PART-036 acceptance: "update existing only" with a price column: prices change,
        // no new parts appear. Protected fields stay.
        let (mut s, root) = db();
        let p = part(&mut s, root, "A", "");
        s.commit(
            "price",
            vec![
                Change::set(p, PRICE, Value::Dec(1.0)),
                Change::set(p, "part.order_number", t("keep")),
            ],
        )
        .unwrap();
        let rows = crate::csv::parse("Part;Price;Order\nA;2.5;changed\nB;3;new\n");
        let pkg = package_from_table(&rows);
        let a = Assignment {
            map: vec![
                ("Part".into(), "part_number".into()),
                (
                    "Price".into(),
                    "purchase_price_price_unit_currency_1".into(),
                ),
                ("Order".into(), "order_number".into()),
            ],
            protected: vec!["part.order_number".into()],
            ..Default::default()
        };
        let out = imported(&mut s, root, &pkg, Behaviour::UpdateExisting, &a);
        assert_eq!((out.updated, out.added, out.skipped), (1, 0, 1));
        let o = s.doc.get(p).unwrap();
        assert_eq!(o.get(PRICE), Some(&Value::Dec(2.5)));
        assert_eq!(o.text("part.order_number"), "keep", "protected");
        assert_eq!(parts::parts(&s.doc).count(), 1, "no new parts");
        // Both: B is added.
        let out = imported(&mut s, root, &pkg, Behaviour::UpdateAndAdd, &a);
        assert_eq!(out.added, 1);
        assert_eq!(Assignment::from_values(&a.to_values()), a);
    }

    #[test]
    fn units_kinds_and_unknown_attributes() {
        // FDEF-056 acceptance: a file without a length unit imports in millimetres; another
        // package kind and unknown attributes and elements are warnings, not errors.
        let mut pkg = Element::new("parts-package");
        pkg.set("package_kind", "other");
        let mut p = Element::new("part");
        p.set("part_number", "X");
        p.set("width", "10");
        p.set("no_such_key", "1");
        pkg.children.push(p);
        pkg.children.push(Element::new("door-item"));
        let (mut s, root) = db();
        let out = imported(
            &mut s,
            root,
            &pkg,
            Behaviour::AddNew,
            &Assignment::default(),
        );
        assert_eq!(out.added, 1);
        assert_eq!(out.warnings.len(), 3, "{:?}", out.warnings);
        let x = parts::find(&s.doc, "X", "").unwrap();
        assert!(x.get("part.width").is_some());
        // ml text with a doubled semicolon and a bare text.
        assert_eq!(
            decode_ml("de=a;;b;en=c;").get_exact(&Lang::new("de")),
            Some("a;b")
        );
        assert_eq!(decode_ml("plain").get_exact(&Lang::new("")), Some("plain"));
        assert_eq!(
            decode("1", ValueType::Coord, LengthUnit::Inch).unwrap(),
            Value::Coord(25.4)
        );
    }

    #[test]
    fn a_thousand_parts_import_quickly() {
        // T5.6 AC: 1,000 parts imported in under 2 s (measured in release builds; the debug
        // test allows more).
        let mut pkg = Element::new("parts-package");
        for n in 0..1000 {
            let mut p = Element::new("part");
            p.set("part_number", format!("P{n:04}"));
            p.set("order_number", format!("O{n}"));
            p.set("description", format!("en=Part {n};"));
            p.set("purchase_price_price_unit_currency_1", "1.5");
            pkg.children.push(p);
        }
        let (mut s, root) = db();
        let start = std::time::Instant::now();
        let out = imported(
            &mut s,
            root,
            &pkg,
            Behaviour::AddNew,
            &Assignment::default(),
        );
        let took = start.elapsed();
        assert_eq!(out.added, 1000);
        let limit = if cfg!(debug_assertions) { 20.0 } else { 2.0 };
        assert!(took.as_secs_f64() < limit, "took {took:?}");
    }

    #[test]
    fn a_second_variant_inherits_what_it_omits() {
        // NEWS-024 AC: the second variant's element carries only what differs; the
        // manufacturer it omits is the first variant's.
        let mut part = Element::new("part");
        part.set("part_number", "P");
        part.set("variant", "1");
        part.set("manufacturer", "SIE");
        let mut second = Element::new("variant");
        second.set("variant", "2");
        second.set("order_number", "ORD-2");
        part.children.push(second);
        let mut pkg = Element::new("parts-package");
        pkg.children.push(part);
        let (mut s, root) = db();
        let (_, c) = parts::new_address(
            &s.doc,
            root,
            parts::AddressKind::ManufacturerSupplier,
            "SIE",
            "",
        )
        .unwrap();
        s.commit("address", vec![c]).unwrap();
        let out = imported(
            &mut s,
            root,
            &pkg,
            Behaviour::AddNew,
            &Assignment::default(),
        );
        assert!(out.warnings.is_empty(), "{:?}", out.warnings);
        let v2 = parts::find(&s.doc, "P", "2").unwrap();
        assert_eq!(v2.text(parts::MANUFACTURER_KEY), "SIE");
        assert_eq!(v2.text("part.order_number"), "ORD-2");
        assert!(
            parts::find(&s.doc, "P", "1")
                .unwrap()
                .text("part.order_number")
                .is_empty()
        );
    }

    #[test]
    fn tags_and_favorite_are_not_exported() {
        // NEWS-005 AC: they are not part data.
        let (mut s, root) = db();
        let (id, c) = parts::new_part(&s.doc, root, "A", "").unwrap();
        s.commit("a", vec![c]).unwrap();
        s.commit_system(
            "marks",
            vec![
                Change::set(id, "part.tags", Value::Text("Motors".into())),
                Change::set(id, "part.favorite", Value::Bool(true)),
            ],
        )
        .unwrap();
        let pkg = export(&s.doc, &[id], true, LengthUnit::Mm);
        let part = pkg.children.iter().find(|e| e.name == "part").unwrap();
        assert!(part.attr("tags").is_none() && part.attr("favorite").is_none());
        assert_eq!(part.attr("part_number"), Some("A"));
    }
}

#[cfg(test)]
mod drilling_tests {
    use super::*;
    use crate::command::Session;
    use crate::drilling as dr;
    use crate::format::Choice;

    #[test]
    fn drilling_patterns_and_their_references_round_trip() {
        // FDEF-079, FDEF-093, FDEF-094 AC: every key round-trips on its element.
        let mut s = Session::new(Document::new(), PropertyRegistry::standard())
            .with_rules(Box::new(parts::Rules));
        let root = parts::new_database("T");
        let root_id = root.id;
        s.commit_system("db", vec![Change::Insert(root)]).unwrap();
        let (p, c) = parts::new_part(&s.doc, root_id, "DUCT.40", "").unwrap();
        s.commit("p", vec![c]).unwrap();
        let mut pat = Object::new(dr::PATTERN_CLASS);
        pat.parent = Some(root_id);
        let lang = Lang::new("en");
        for (k, v) in [
            (dr::NAME_KEY, Value::Text("DUCT-HOLES".into())),
            (
                dr::DESCRIPTION_KEY,
                Value::MlText(MlText::single(lang, "Duct fixing")),
            ),
            (dr::VARIANT_KEY, Value::Text("B".into())),
        ] {
            pat.props.insert_raw(k, 0, v);
        }
        let pat_id = pat.id;
        s.commit("pattern", vec![Change::Insert(pat)]).unwrap();
        let item: Vec<(&str, Value)> = vec![
            (
                dr::DRILL_TYPE_KEY,
                Value::Int(dr::DrillType::Rectangle.code()),
            ),
            (dr::SUBTYPE_KEY, Value::Int(2)),
            (dr::OUTLINE_KEY, Value::Text("slot".into())),
            (dr::X_KEY, Value::Dec(25.0)),
            (dr::Y_KEY, Value::Dec(20.0)),
            (dr::ANGLE_KEY, Value::Dec(90.0)),
            (dr::DIMENSION_KEYS[0], Value::Dec(40.0)),
            (dr::DIMENSION_KEYS[1], Value::Dec(20.0)),
            (dr::DIMENSION_KEYS[2], Value::Dec(3.0)),
            (dr::SPACING_KEY, Value::Dec(50.0)),
            (dr::END_SPACING_KEY, Value::Dec(25.0)),
            (dr::EVERY_KEY, Value::Int(4)),
            (dr::ALWAYS_KEY, Value::Bool(true)),
        ];
        let (_, c) = dr::ITEMS.add(&s.doc, pat_id, &item);
        s.commit("item", vec![c]).unwrap();
        let (_, c) = dr::REFS.add(
            &s.doc,
            p,
            &[
                (dr::REF_NAME_KEY, Value::Text("DUCT-HOLES".into())),
                (dr::REF_X_KEY, Value::Dec(5.0)),
                (dr::REF_Y_KEY, Value::Dec(-2.5)),
            ],
        );
        s.commit("ref", vec![c]).unwrap();
        let pkg = export(&s.doc, &[p], true, LengthUnit::Mm);
        let pattern = pkg
            .children
            .iter()
            .find(|e| e.name == "drilling-pattern")
            .expect("the pattern comes along");
        assert_eq!(pattern.attr("name"), Some("DUCT-HOLES"));
        assert_eq!(pattern.attr("drilling_pattern_variant"), Some("B"));
        let it = pattern
            .children
            .iter()
            .find(|e| e.name == "drilling-pattern-item")
            .unwrap();
        for (a, v) in [
            ("drill_type", "2"),
            ("subtype", "2"),
            ("outline_name", "slot"),
            ("x_position", "25"),
            ("angle", "90"),
            ("1st_dimension", "40"),
            ("3rd_dimension", "3"),
            ("repetitive_spacing", "50"),
            ("end_spacing", "25"),
            ("drill_every_n_th_hole", "4"),
            ("always_make", "1"),
            ("internal_position_in_drilling_pattern", "1"),
        ] {
            assert_eq!(it.attr(a), Some(v), "{a}");
        }
        let part_el = pkg.children.iter().find(|e| e.name == "part").unwrap();
        let r = part_el
            .children
            .iter()
            .find(|e| e.name == "drilling-pattern-ref-item")
            .unwrap();
        assert_eq!(r.attr("name_drilling_pattern"), Some("DUCT-HOLES"));
        assert_eq!(r.attr("offset_y_direction_drilling_pattern"), Some("-2.5"));
        assert_eq!(r.attr("position"), Some("1"));
        // Into an empty database and out again: the same package.
        let mut t = Session::new(Document::new(), PropertyRegistry::standard())
            .with_rules(Box::new(parts::Rules));
        let root2 = parts::new_database("T2");
        let root2_id = root2.id;
        t.commit_system("db", vec![Change::Insert(root2)]).unwrap();
        let reg = t.registry.clone();
        let out = import(
            &t.doc,
            &reg,
            root2_id,
            &pkg,
            Behaviour::AddNew,
            &Assignment::default(),
        )
        .unwrap();
        assert!(out.warnings.is_empty(), "{:?}", out.warnings);
        t.commit("import", out.changes).unwrap();
        let ids: Vec<ObjectId> = parts::parts(&t.doc).map(|o| o.id).collect();
        assert_eq!(export(&t.doc, &ids, true, LengthUnit::Mm), pkg);
    }
}
