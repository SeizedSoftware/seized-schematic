//! ECLASS-classified BMEcat catalogs (T9.6; spec PART-039, PART-036~): a catalog read by
//! `seized-io` into [`Catalog`] becomes a parts package for the PART-036 import through an
//! import scheme: the class table (ECLASS class to product classification), the class
//! structure fields (segment, main group, group, subgroup into part properties), the BMEcat
//! data fields and the ECLASS property assignments (with cardinality and conditions), the
//! manufacturer prefix put before every part number, and the connection point and drilling
//! patterns made of the catalog's connections and mounting points (ADR-0273).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::eclass::code;
use crate::parts_exchange::{Element, LengthUnit, PACKAGE_KIND, encode};
use crate::props::PropertyRegistry;
use crate::units::{Quantity, Unit, UnitGroup};
use crate::value::{Lang, MlText, Value, ValueType};

/// One feature of an article: an ECLASS property with its values and unit.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Feature {
    /// The property's id or IRDI.
    pub name: String,
    /// What the catalog calls it, empty where it gives the id alone.
    pub label: String,
    pub values: Vec<String>,
    pub unit: String,
    /// The catalog's own number of this feature, empty without; the features of a block name
    /// their block's as `parent`.
    pub id: String,
    pub parent: String,
    /// Its place among the instances of a repeated property.
    pub order: i64,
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
    /// The ECLASS release its articles are classified with (`13.0`), empty without.
    pub release: String,
    pub languages: Vec<String>,
    pub articles: Vec<Article>,
}

/// The ECLASS releases catalogs are read of: one file type each in the import (PART-039).
pub const RELEASES: [&str; 14] = [
    "6.1", "6.2", "7.0", "7.1", "8.0", "8.1", "9.0", "9.1", "10.1", "11.0", "12.0", "13.0", "14.0",
    "15.0",
];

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
    /// The property's code, after the blocks it lies in where that matters
    /// (`AAC001/AAB123`).
    pub eclass: String,
    /// Part property keys, with `-n` for a slot (`part.attributes-10`), or the identifying
    /// name of one user-defined property.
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
    /// Whether the catalog's connections become connection point patterns, and its mounting
    /// points drilling patterns.
    #[serde(default)]
    pub connection_patterns: bool,
    #[serde(default)]
    pub drilling_patterns: bool,
    /// Where the names or codes of the ECLASS properties a pattern is read from differ from
    /// [`PatternRole::names`].
    #[serde(default)]
    pub pattern_names: BTreeMap<PatternRole, Vec<String>>,
}

/// What a pattern reads from the catalog.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PatternRole {
    Designation,
    Direction,
    Position,
    X,
    Y,
    Z,
    MinCrossSection,
    MaxCrossSection,
    MountingPoint,
    HoleDiameter,
    ThreadSize,
}

impl PatternRole {
    pub const ALL: [PatternRole; 11] = [
        PatternRole::Designation,
        PatternRole::Direction,
        PatternRole::Position,
        PatternRole::X,
        PatternRole::Y,
        PatternRole::Z,
        PatternRole::MinCrossSection,
        PatternRole::MaxCrossSection,
        PatternRole::MountingPoint,
        PatternRole::HoleDiameter,
        PatternRole::ThreadSize,
    ];

    pub fn label(self) -> &'static str {
        match self {
            PatternRole::Designation => "Connection point designation",
            PatternRole::Direction => "Connection point direction",
            PatternRole::Position => "Position of the connection",
            PatternRole::X => "X position",
            PatternRole::Y => "Y position",
            PatternRole::Z => "Z position",
            PatternRole::MinCrossSection => "Minimum cross-section",
            PatternRole::MaxCrossSection => "Maximum cross-section",
            PatternRole::MountingPoint => "Position of the mounting point",
            PatternRole::HoleDiameter => "Hole diameter",
            PatternRole::ThreadSize => "Thread size",
        }
    }

    /// The names the ECLASS guide for CAx data gives these properties, in English and German.
    pub fn names(self) -> &'static [&'static str] {
        match self {
            PatternRole::Designation => &[
                "Connection identifier",
                "Connection name",
                "Anschlussbezeichnung",
            ],
            PatternRole::Direction => &["Connection direction", "Anschlussrichtung"],
            PatternRole::Position => &["Position (in mm)", "Position"],
            PatternRole::X => &["X", "X coordinate", "X-coordinate", "X-Koordinate"],
            PatternRole::Y => &["Y", "Y coordinate", "Y-coordinate", "Y-Koordinate"],
            PatternRole::Z => &["Z", "Z coordinate", "Z-coordinate", "Z-Koordinate"],
            PatternRole::MinCrossSection => {
                &["Minimum cross-section", "Minimaler Leiterquerschnitt"]
            }
            PatternRole::MaxCrossSection => {
                &["Maximum cross-section", "Maximaler Leiterquerschnitt"]
            }
            PatternRole::MountingPoint => &["Mounting point (in mm)", "Befestigungspunkt (in mm)"],
            PatternRole::HoleDiameter => &["Hole diameter", "Lochdurchmesser"],
            PatternRole::ThreadSize => &["Thread size", "Gewindegröße"],
        }
    }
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
            connection_patterns: false,
            drilling_patterns: false,
            pattern_names: BTreeMap::new(),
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
    /// What keeps the scheme from being stored: class numbers of another length than ECLASS
    /// has, and rows with a part property and a user-defined one.
    pub fn check(&self) -> Result<(), String> {
        for (k, c) in self.classes.iter().enumerate() {
            if c.id.chars().count() != 8 {
                return Err(format!("The class id {} is not 8 characters long", c.id));
            }
            if self.classes[..k].iter().any(|o| o.id == c.id) {
                return Err(format!("The class {} is there twice", c.id));
            }
        }
        for p in &self.properties {
            let own = p.targets.iter().filter(|t| is_user_defined(t)).count();
            if own > 0 && p.targets.len() > 1 {
                return Err(format!(
                    "{} maps to part properties or to one user-defined property, not to both",
                    p.eclass
                ));
            }
        }
        Ok(())
    }

    /// The names or codes role `r` is read from.
    pub fn names_of(&self, r: PatternRole) -> Vec<String> {
        match self.pattern_names.get(&r) {
            Some(own) if !own.is_empty() => own.clone(),
            _ => r.names().iter().map(|n| n.to_string()).collect(),
        }
    }
}

/// Whether target `key` is a user-defined property's identifying name.
pub fn is_user_defined(key: &str) -> bool {
    !key.starts_with("part.")
}

/// The attribute a part property key is written as in a parts package: the key without
/// `part.`, the slot kept as `-n`.
fn attribute(key: &str) -> String {
    match key.strip_prefix("part.") {
        Some(k) => k.to_string(),
        None => format!("{USER_DEFINED}{key}"),
    }
}

/// Marks a user-defined property's name among a part's attributes, which never hold a colon.
const USER_DEFINED: &str = "user:";

/// A target's property key and slot: `part.attributes-10` is slot 10 of `part.attributes`.
fn slot_of(key: &str) -> (&str, Option<u16>) {
    key.rsplit_once('-')
        .and_then(|(k, s)| Some((k, Some(s.parse().ok()?))))
        .unwrap_or((key, None))
}

/// Whether `f` is ECLASS property `path` (`AAC001/AAB123`, or the code alone) of article `a`:
/// its code is the last one and the blocks around it are the ones before, in this order.
fn is_property(a: &Article, f: &Feature, path: &str) -> bool {
    let mut wanted = path.split('/').rev().map(code);
    if wanted.next() != Some(code(&f.name)) {
        return false;
    }
    let mut around = a.around(f);
    wanted.all(|w| around.any(|f| code(&f.name) == w))
}

impl Feature {
    /// Whether one of `names` is this feature's name or code.
    fn is_named(&self, names: &[String]) -> bool {
        names.iter().map(|n| n.trim()).any(|n| {
            !n.is_empty()
                && (n.eq_ignore_ascii_case(self.label.trim()) || code(n) == code(&self.name))
        })
    }
}

impl Article {
    /// The features around `f`, the nearest block first.
    fn around<'a>(&'a self, f: &'a Feature) -> impl Iterator<Item = &'a Feature> {
        let up = move |f: &Feature| {
            (!f.parent.is_empty())
                .then(|| self.features.iter().find(|p| p.id == f.parent))
                .flatten()
        };
        // As many steps as there are features: a block inside itself ends there.
        std::iter::successors(up(f), move |f| up(f)).take(self.features.len())
    }

    /// The features named by one of `names` (name or code).
    fn named<'a>(&'a self, names: &'a [String]) -> impl Iterator<Item = &'a Feature> {
        self.features.iter().filter(move |f| f.is_named(names))
    }
}

/// `value` with its unit as a property of type `t` holds it, for the package. A property
/// with a unit of its own gets the converted number, a text keeps the unit beside it.
fn fitted(value: &str, unit: &str, t: ValueType) -> Result<String, String> {
    let unit = crate::units::from_common_code(unit).unwrap_or(unit);
    let with_unit = || {
        if unit.is_empty() {
            value.to_string()
        } else {
            format!("{value} {unit}")
        }
    };
    let quantity = |g: UnitGroup| Quantity::parse(g, &with_unit(), None).map_err(|e| e.to_string());
    Ok(match t {
        ValueType::Quantity(g) => {
            quantity(g)?;
            with_unit()
        }
        // Coordinates and lengths without a unit of their own are millimetres.
        ValueType::Coord => millimetres(value, unit)?.to_string(),
        // Plain numbers are millimetres, kilograms or square millimetres; another measure
        // stays as the catalog gives it.
        ValueType::Dec => {
            let measured = [
                (UnitGroup::Length, "mm"),
                (UnitGroup::Mass, "kg"),
                (UnitGroup::Area, "mm²"),
            ];
            match measured
                .iter()
                .find(|(g, _)| !unit.is_empty() && g.parse_unit(unit).is_some())
            {
                Some((g, to)) => {
                    let to = g.unit(to).ok_or("unknown unit")?;
                    // Nine decimals hide what the conversion adds in the last places.
                    ((quantity(*g)?.value_in(to) * 1e9).round() / 1e9).to_string()
                }
                None => value.to_string(),
            }
        }
        ValueType::Int => value.to_string(),
        ValueType::Bool => {
            let yes = ["1", "true", "yes", "ja"];
            if yes.iter().any(|y| value.eq_ignore_ascii_case(y)) {
                "1".into()
            } else {
                "0".into()
            }
        }
        _ => with_unit(),
    })
}

/// Length `value` in `unit` (millimetres without one), in millimetres.
fn millimetres(value: &str, unit: &str) -> Result<f64, String> {
    let unit = crate::units::from_common_code(unit).unwrap_or(unit);
    let text = format!("{value} {unit}");
    Quantity::parse(UnitGroup::Length, &text, Unit::millimetre())
        .map(|q| q.base)
        .map_err(|e| e.to_string())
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
pub fn package(
    catalog: &Catalog,
    scheme: &Scheme,
    reg: &PropertyRegistry,
) -> (Element, Vec<String>) {
    let mut root = Element::new("parts-package");
    root.set("package_kind", PACKAGE_KIND);
    root.set("length_unit", LengthUnit::Mm.key());
    let mut patterns = Vec::new();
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
            let mut found: Vec<&Feature> = a
                .features
                .iter()
                .filter(|f| is_property(a, f, &row.eclass))
                .collect();
            if let Some((other, want)) = &row.condition {
                // Beside a repeated block, the condition is the one of the same instance.
                let conditions: Vec<&Feature> = a
                    .features
                    .iter()
                    .filter(|f| is_property(a, f, other))
                    .collect();
                found.retain(|f| {
                    let beside = conditions.iter().any(|c| c.parent == f.parent);
                    conditions.iter().any(|c| {
                        (!beside || c.parent == f.parent) && c.values.iter().any(|v| v == want)
                    })
                });
            }
            found.sort_by_key(|f| f.order);
            let values = found
                .iter()
                .flat_map(|f| f.values.iter().map(|v| (v.as_str(), f.unit.as_str())));
            for (key, (v, unit)) in row.targets.iter().zip(values) {
                let (name, _) = slot_of(key);
                let Some(def) = reg.get(crate::parts::CLASS, name) else {
                    messages.push(format!("{number}: there is no property {key}"));
                    continue;
                };
                match fitted(v, unit, def.value_type) {
                    Ok(v) => put(key, v, &row.eclass, &mut messages),
                    Err(err) => messages.push(format!("{number}: {}: {err}", row.eclass)),
                }
            }
        }
        // Patterns are named after the manufacturer and the part (PART-039).
        let maker = set.get("manufacturer").cloned().unwrap_or_default();
        let name = if scheme.prefix.trim().is_empty() && !maker.is_empty() {
            format!("{maker}.{number}")
        } else {
            number.clone()
        };
        if scheme.connection_patterns
            && !set.contains_key("connection_point_pattern")
            && let Some(p) = connection_pattern(a, scheme, &name, &mut messages)
        {
            set.insert("connection_point_pattern".into(), name.clone());
            patterns.push(p);
        }
        if scheme.drilling_patterns
            && let Some(p) = drilling_pattern(a, scheme, &name, &mut messages)
        {
            let mut r = Element::new("drilling-pattern-ref-item");
            r.set("name_drilling_pattern", &name);
            r.set("position", "1");
            e.children.push(r);
            patterns.push(p);
        }
        for (k, v) in set {
            if let Some(name) = k.strip_prefix(USER_DEFINED) {
                let mut u = Element::new("user-property");
                u.set("user_defined_properties_identifying_name", name);
                u.set("property_index", "0");
                u.set("user_defined_properties_value", v);
                e.children.push(u);
            } else {
                e.set(&k, v);
            }
        }
        root.children.push(e);
    }
    root.set("part_count", root.children.len().to_string());
    root.children.extend(patterns);
    (root, messages)
}

/// The coordinates of position feature `f` of `a`: its own values, or those of the X, Y and Z
/// features inside it, in millimetres.
fn coordinates(a: &Article, scheme: &Scheme, f: &Feature) -> Result<[Option<f64>; 3], String> {
    let roles = [PatternRole::X, PatternRole::Y, PatternRole::Z];
    let mut out = [None; 3];
    for (k, role) in roles.into_iter().enumerate() {
        let names = scheme.names_of(role);
        let inside = a
            .named(&names)
            .find(|c| a.around(c).any(|p| std::ptr::eq(p, f)));
        let found = match inside {
            Some(c) => c.values.first().map(|v| (v, &c.unit)),
            None => f
                .values
                .get(k)
                .filter(|_| f.values.len() > 1)
                .map(|v| (v, &f.unit)),
        };
        if let Some((v, unit)) = found {
            out[k] = Some(millimetres(v, unit)?);
        }
    }
    Ok(out)
}

/// The first value of role `r` in the block `f` lies in, at any depth.
fn beside<'a>(a: &'a Article, scheme: &Scheme, f: &Feature, r: PatternRole) -> Option<&'a Feature> {
    let names = scheme.names_of(r);
    a.features
        .iter()
        .filter(|c| {
            c.parent == f.parent || a.around(c).any(|p| !p.id.is_empty() && p.id == f.parent)
        })
        .find(|c| c.is_named(&names))
}

/// The side a catalog says a connection is reached from, as a routing direction.
fn direction(text: &str) -> crate::routing3d::RoutingDirection {
    use crate::routing3d::RoutingDirection as D;
    match text.trim().to_lowercase().as_str() {
        "above" | "from above" | "top" | "oben" | "von oben" => D::Up,
        "below" | "from below" | "bottom" | "unten" | "von unten" => D::Down,
        "left" | "from left" | "links" | "von links" => D::Left,
        "right" | "from right" | "rechts" | "von rechts" => D::Right,
        _ => D::Automatic,
    }
}

/// The connection point pattern `name` of `a`'s connections, none without connections.
fn connection_pattern(
    a: &Article,
    scheme: &Scheme,
    name: &str,
    messages: &mut Vec<String>,
) -> Option<Element> {
    use PatternRole as R;
    let names = scheme.names_of(R::Designation);
    let mut points = Vec::new();
    for f in a.named(&names) {
        let mut p = Element::new("connection-pattern-item");
        p.set("connection_point_designation", f.values.first()?);
        p.set("position", (points.len() + 1).to_string());
        if let Some(d) = beside(a, scheme, f, R::Direction).and_then(|d| d.values.first()) {
            p.set("routing_direction", direction(d).code().to_string());
        }
        if let Some(at) = beside(a, scheme, f, R::Position) {
            match coordinates(a, scheme, at) {
                Ok(at) => {
                    for (axis, v) in ["x_position", "y_position", "z_position"].iter().zip(at) {
                        if let Some(v) = v {
                            p.set(axis, v.to_string());
                        }
                    }
                }
                Err(e) => messages.push(format!("{name}: {e}")),
            }
        }
        for (role, key) in [
            (R::MinCrossSection, "min_cross_section"),
            (R::MaxCrossSection, "max_cross_section"),
        ] {
            if let Some(v) = beside(a, scheme, f, role).and_then(|c| c.values.first()) {
                p.set(key, v);
            }
        }
        points.push(p);
    }
    (!points.is_empty()).then(|| {
        let mut e = Element::new("connection-pattern");
        e.set("name_connection_point_pattern", name);
        e.children = points;
        e
    })
}

/// The drilling pattern `name` of `a`'s mounting points: a hole of the given diameter or a
/// thread of the given size at each. None without any.
fn drilling_pattern(
    a: &Article,
    scheme: &Scheme,
    name: &str,
    messages: &mut Vec<String>,
) -> Option<Element> {
    use crate::drilling::DrillType;
    use PatternRole as R;
    let names = scheme.names_of(R::MountingPoint);
    let mut holes = Vec::new();
    for f in a.named(&names) {
        let hole = beside(a, scheme, f, R::HoleDiameter)
            .and_then(|h| Some((DrillType::Drill, h.values.first()?.clone(), h.unit.clone())));
        // A metric thread names its diameter: `M5`, `M5x0.8`.
        let thread = beside(a, scheme, f, R::ThreadSize).and_then(|t| {
            let size = t.values.first()?.trim().strip_prefix(['M', 'm'])?;
            let number = size.split(['x', 'X', '×', ' ']).next()?;
            Some((DrillType::Thread, number.to_string(), "mm".to_string()))
        });
        let Some((kind, size, unit)) = hole.or(thread) else {
            messages.push(format!(
                "{name}: a mounting point without a hole was left out"
            ));
            continue;
        };
        let (at, size) = match (coordinates(a, scheme, f), millimetres(&size, &unit)) {
            (Ok(at), Ok(size)) => (at, size),
            (Err(e), _) | (_, Err(e)) => {
                messages.push(format!("{name}: {e}"));
                continue;
            }
        };
        let mut h = Element::new("drilling-pattern-item");
        h.set("drill_type", crate::format::Choice::code(kind).to_string());
        h.set("x_position", at[0].unwrap_or(0.0).to_string());
        h.set("y_position", at[1].unwrap_or(0.0).to_string());
        h.set("1st_dimension", size.to_string());
        h.set(
            "internal_position_in_drilling_pattern",
            (holes.len() + 1).to_string(),
        );
        holes.push(h);
    }
    (!holes.is_empty()).then(|| {
        let mut e = Element::new("drilling-pattern");
        e.set("name", name);
        e.children = holes;
        e
    })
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
            release: "13.0".into(),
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
                            ..Feature::default()
                        },
                        Feature {
                            name: "AAA001".into(),
                            values: vec!["2D".into()],
                            ..Feature::default()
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
        let reg = PropertyRegistry::standard();
        let (pkg, messages) = package(&catalog, &scheme, &reg);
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
    }

    /// A feature `name` called `label` in block `parent`.
    fn feature(id: &str, parent: &str, name: &str, label: &str, value: &str) -> Feature {
        Feature {
            name: name.into(),
            label: label.into(),
            values: (!value.is_empty())
                .then(|| value.into())
                .into_iter()
                .collect(),
            id: id.into(),
            parent: parent.into(),
            ..Feature::default()
        }
    }

    fn catalog(features: Vec<Feature>) -> Catalog {
        Catalog {
            articles: vec![article("1", "", features)],
            ..Catalog::default()
        }
    }

    fn imported(catalog: &Catalog, scheme: &Scheme) -> (Document, Vec<String>) {
        let mut s = Session::new(Document::new(), PropertyRegistry::standard())
            .with_rules(Box::new(crate::parts::Rules));
        let root = crate::parts::new_database("T");
        let root_id = root.id;
        s.commit_system("db", vec![Change::Insert(root)]).unwrap();
        let p = crate::user_properties::UserProperty::for_parts("Acme.Color");
        let (_, c) = crate::user_properties::create(&s.doc, root_id, &p).unwrap();
        s.commit("prop", vec![c]).unwrap();
        let reg = crate::user_properties::registry(&s.registry, &s.doc);
        let (pkg, mut messages) = package(catalog, scheme, &reg);
        let out = import(
            &s.doc,
            &reg,
            root_id,
            &pkg,
            Behaviour::AddNew,
            &Assignment::default(),
        )
        .unwrap();
        messages.extend(out.warnings);
        s.commit("import", out.changes).unwrap();
        (s.doc.clone(), messages)
    }

    fn row(eclass: &str, targets: &[&str]) -> PropertyRow {
        PropertyRow {
            eclass: eclass.into(),
            targets: targets.iter().map(|t| t.to_string()).collect(),
            condition: None,
        }
    }

    #[test]
    fn values_are_converted_and_go_to_user_defined_properties_too() {
        // PART-039: units are converted for properties with a unit of their own.
        let mut width = feature("", "", "AAA010", "Width", "4,5");
        width.unit = "CMT".into();
        let mut weight = feature("", "", "AAA011", "Weight", "250");
        weight.unit = "GRM".into();
        let c = catalog(vec![
            width,
            weight,
            feature("", "", "AAA012", "Colour", "red"),
        ]);
        let scheme = Scheme {
            properties: vec![
                row("AAA010", &["part.width"]),
                row("AAA011", &["part.weight"]),
                row("AAA012", &["Acme.Color"]),
            ],
            ..Scheme::default()
        };
        scheme.check().unwrap();
        let (doc, messages) = imported(&c, &scheme);
        assert_eq!(messages, [""; 0]);
        let part = crate::parts::find(&doc, "1", "").unwrap();
        let shown = |k: &str| {
            let v = part.get(k).unwrap_or_else(|| panic!("{k} is empty"));
            encode(v, LengthUnit::Mm).unwrap()
        };
        assert!(
            shown("part.width").starts_with("45"),
            "{}",
            shown("part.width")
        );
        assert!(
            shown("part.weight").starts_with("0.25"),
            "{}",
            shown("part.weight")
        );
        assert_eq!(part.text("Acme.Color"), "red");
        // Mutually exclusive per row.
        let both = Scheme {
            properties: vec![row("AAA012", &["Acme.Color", "part.type_number"])],
            ..Scheme::default()
        };
        assert!(both.check().is_err());
    }

    #[test]
    fn a_property_in_a_block_is_told_by_its_block_and_a_condition_by_its_instance() {
        let doc = |n: &str, order: i64| Feature {
            order,
            ..feature(n, "", "AAD001", "Document", "")
        };
        let c = catalog(vec![
            doc("2", 2),
            feature("", "2", "AAD003", "Kind", "2D"),
            feature("", "2", "AAD002", "Path", "b.dxf"),
            doc("1", 1),
            feature("", "1", "AAD003", "Kind", "PDF"),
            feature("", "1", "AAD002", "Path", "a.pdf"),
            feature("", "", "AAD002", "Path", "elsewhere"),
        ]);
        let scheme = Scheme {
            properties: vec![PropertyRow {
                condition: Some(("AAD003".into(), "2D".into())),
                ..row("AAD001/AAD002", &["part.external_document-1"])
            }],
            ..Scheme::default()
        };
        let (doc, messages) = imported(&c, &scheme);
        assert_eq!(messages, [""; 0]);
        let part = crate::parts::find(&doc, "1", "").unwrap();
        assert_eq!(crate::part_data::documents(part), ["b.dxf"]);
    }

    #[test]
    fn connections_and_mounting_points_become_patterns() {
        // PART-039: patterns are named after the manufacturer.
        let c = catalog(vec![
            feature("10", "", "AAC001", "Connection", ""),
            feature("", "10", "AAC002", "Connection identifier", "A1"),
            feature("", "10", "AAC003", "Connection direction", "above"),
            feature("11", "10", "AAC004", "Position (in mm)", ""),
            feature("", "11", "AAC005", "X", "92.5"),
            feature("", "11", "AAC006", "Y", "43.3"),
            feature("20", "", "AAC001", "Connection", ""),
            feature("", "20", "AAC002", "Connection identifier", "A2"),
            feature("30", "", "AAE001", "Mounting point", ""),
            feature("31", "30", "AAE002", "mounting point (in mm)", ""),
            feature("", "31", "AAC005", "X", "5"),
            feature("", "31", "AAC006", "Y", "7"),
            feature("32", "30", "AAE003", "Type of connection point", ""),
            feature("", "32", "AAE004", "thread size", "M5x0.8"),
        ]);
        let mut scheme = Scheme {
            prefix: "ABC".into(),
            connection_patterns: true,
            drilling_patterns: true,
            ..Scheme::default()
        };
        let (doc, messages) = imported(&c, &scheme);
        assert_eq!(messages, [""; 0]);
        let part = crate::parts::find(&doc, "ABC.1", "").unwrap();
        assert_eq!(
            crate::part_data::pattern_designations(&doc, part),
            ["A1", "A2"]
        );
        let p = crate::part_data::pattern(&doc, "ABC.1").unwrap();
        let first = crate::part_data::points(&doc, p.id)[0];
        assert_eq!(
            first.get("cpp_point.routing_direction"),
            Some(&Value::Int(1))
        );
        assert_eq!(
            encode(first.get("cpp_point.x_position").unwrap(), LengthUnit::Mm)
                .unwrap()
                .split(' ')
                .next(),
            Some("92.5")
        );
        let [reference] = crate::drilling::REFS.of(&doc, part.id)[..] else {
            panic!("the part names one drilling pattern");
        };
        let name = reference.text(crate::drilling::REF_NAME_KEY);
        let drilled = crate::drilling::pattern(&doc, name).unwrap();
        let holes = crate::drilling::holes(&doc, drilled, (0.0, 0.0), None);
        assert_eq!(holes.len(), 1);
        assert_eq!(holes[0].at, (5.0, 7.0));
        // Other names, as a catalog in another language has them.
        scheme
            .pattern_names
            .insert(PatternRole::Designation, vec!["Borne".into()]);
        scheme.drilling_patterns = false;
        let (doc, _) = imported(&c, &scheme);
        assert!(crate::part_data::pattern(&doc, "ABC.1").is_none());
    }
}
