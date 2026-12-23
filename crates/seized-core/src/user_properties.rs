//! User-defined properties (T3.20; spec EDT-054…058; ADR-0032).
//!
//! A user-defined property is an object of class `user_defined_property` under the project:
//! its identifying name (the property key, unchangeable), displayed name, description, the
//! object classes it is assigned to, field type, display type, category, list values and
//! flags. The session's property registry carries a definition for each one in use, so the
//! property is read, written, validated, listed and filtered like any built-in property.
//!
//! Deleting is two-staged (EDT-058): "do not use anymore" takes the definition out of the
//! registry, hiding the property while objects keep their values; the marked properties are
//! then removed once nothing uses them.

use crate::block_format::BlockFormat;
use crate::command::Change;
use crate::object::{Document, Object, ObjectId};
use crate::props::{Editor, PropertyDef, PropertyRegistry, class};
use crate::value::{Lang, MlText, Value, ValueType};

/// The object class of user-defined properties.
pub const CLASS: &str = "user_defined_property";
pub const NAME_KEY: &str = "identifying_name";
pub const DISPLAYED_NAME_KEY: &str = "displayed_name";
pub const DESCRIPTION_KEY: &str = "description";
/// The classes the property is assigned to, comma-separated.
pub const ASSIGNMENTS_KEY: &str = "assignments";
pub const FIELD_TYPE_KEY: &str = "data_type";
pub const DISPLAY_TYPE_KEY: &str = "display_type";
pub const CATEGORY_KEY: &str = "category";
/// The list values, one per slot (1…100).
pub const LIST_KEY: &str = "default_value_for_selection_list";
pub const TRANSLATE_KEY: &str = "translate_property_value";
pub const DO_NOT_USE_KEY: &str = "do_not_use_anymore";
pub const FORMAT_KEY: &str = "block_property_format";
/// Hand-written (not in the spec catalog): the unit group of a value with unit.
pub const UNIT_GROUP_KEY: &str = "unit_group";
/// Hand-written: users may not change the value in dialogs (scripts and imports may).
pub const WRITE_PROTECTED_KEY: &str = "write_protected";
/// Hand-written: each object may rewrite the block format in its own twin property.
pub const LOCAL_FORMAT_KEY: &str = "block_format_rewritable";

/// Hand-written: a parts-database property also lives on part references (EDT-056).
pub const PART_REFERENCES_KEY: &str = "valid_for_part_references";
/// Hand-written: the project's copy of a parts-database property, read-only there (EDT-054).
pub const FROM_PARTS_KEY: &str = "from_parts_database";

/// The suffix of the twin property holding an object's own block format (EDT-057:
/// "(local format)"); a colon cannot occur in identifying names, so it never clashes.
pub const LOCAL_FORMAT_SUFFIX: &str = ":local_format";

/// The vendor's name, which identifying names may not start with (EDT-057).
pub const VENDOR: &str = "SeizedSoftware";

/// The assignments a property can have now (EDT-057): parts join with them (Phase 5),
/// pre-planning segments too (EDT-054, ADR-0113).
pub const ASSIGNABLE: [&str; 7] = [
    class::PROJECT,
    class::PAGE,
    crate::function::CLASS,
    crate::interruption::CLASS,
    crate::bundle::CLASS,
    crate::connection::CLASS,
    crate::segments::CLASS,
];

/// The assignment a parts database offers (EDT-057: "part - parts only").
pub const PART: &str = crate::parts::CLASS;

/// The classes assignment `a` puts the property on: a connection's also on connection and
/// potential definition points (EDT-057), a part's on parts, any other on its own class.
pub fn classes(a: &str) -> &[&str] {
    const PARTS: [&str; 1] = [PART];
    if a == PART {
        return &PARTS;
    }
    const CONNECTION: [&str; 3] = [
        crate::connection::CLASS,
        crate::definition_point::CLASS,
        crate::potential::CLASS,
    ];
    if a == crate::connection::CLASS {
        &CONNECTION
    } else {
        ASSIGNABLE
            .iter()
            .position(|x| *x == a)
            .map_or(&[], |n| &ASSIGNABLE[n..=n])
    }
}

/// The field type (EDT-056/057): fixed once the property exists.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldType {
    Text,
    MlText,
    Integer,
    Decimal,
    Bool,
    /// A calendar date, stored as the time of its midnight (UTC).
    Date,
    /// Text holding a value and its unit, checked against the unit group.
    ValueWithUnit,
}

impl FieldType {
    pub const ALL: [FieldType; 7] = [
        FieldType::Text,
        FieldType::MlText,
        FieldType::Integer,
        FieldType::Decimal,
        FieldType::Bool,
        FieldType::Date,
        FieldType::ValueWithUnit,
    ];

    pub fn code(self) -> i64 {
        FieldType::ALL.iter().position(|f| *f == self).unwrap_or(0) as i64
    }

    pub fn from_code(code: i64) -> FieldType {
        usize::try_from(code)
            .ok()
            .and_then(|k| FieldType::ALL.get(k).copied())
            .unwrap_or(FieldType::Text)
    }

    pub fn label(self) -> &'static str {
        match self {
            FieldType::Text => "Text",
            FieldType::MlText => "Multilingual text",
            FieldType::Integer => "Integer",
            FieldType::Decimal => "Decimal",
            FieldType::Bool => "Yes/no",
            FieldType::Date => "Date",
            FieldType::ValueWithUnit => "Value with unit",
        }
    }

    pub fn value_type(self) -> ValueType {
        match self {
            FieldType::Text | FieldType::ValueWithUnit => ValueType::Text,
            FieldType::MlText => ValueType::MlText,
            FieldType::Integer => ValueType::Int,
            FieldType::Decimal => ValueType::Dec,
            FieldType::Bool => ValueType::Bool,
            FieldType::Date => ValueType::DateTime,
        }
    }
}

/// How the value is entered and shown (EDT-057 Display tab).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DisplayType {
    FreeInput,
    /// One of the list values only.
    List,
    /// Typed freely or picked from the list.
    FreeWithList,
    /// Like free with list; a typed value joins the list.
    SelfExtendingList,
    /// Computed from the property's block format (monolingual text and value with unit).
    BlockProperty,
    /// Yes/no values named On and Off, True and False.
    OnOff,
    TrueFalse,
}

impl DisplayType {
    pub const ALL: [DisplayType; 7] = [
        DisplayType::FreeInput,
        DisplayType::List,
        DisplayType::FreeWithList,
        DisplayType::SelfExtendingList,
        DisplayType::BlockProperty,
        DisplayType::OnOff,
        DisplayType::TrueFalse,
    ];

    pub fn code(self) -> i64 {
        DisplayType::ALL
            .iter()
            .position(|d| *d == self)
            .unwrap_or(0) as i64
    }

    pub fn from_code(code: i64) -> DisplayType {
        usize::try_from(code)
            .ok()
            .and_then(|k| DisplayType::ALL.get(k).copied())
            .unwrap_or(DisplayType::FreeInput)
    }

    pub fn label(self) -> &'static str {
        match self {
            DisplayType::FreeInput => "Free input",
            DisplayType::List => "Selection list",
            DisplayType::FreeWithList => "Free input with selection list",
            DisplayType::SelfExtendingList => "Self-extending selection list",
            DisplayType::BlockProperty => "Block property",
            DisplayType::OnOff => "On/off",
            DisplayType::TrueFalse => "True/false",
        }
    }

    /// Whether field type `f` can be shown this way.
    pub fn fits(self, f: FieldType) -> bool {
        match self {
            DisplayType::FreeInput => true,
            DisplayType::List | DisplayType::FreeWithList | DisplayType::SelfExtendingList => {
                !matches!(f, FieldType::Bool | FieldType::Date)
            }
            DisplayType::BlockProperty => {
                matches!(f, FieldType::Text | FieldType::ValueWithUnit)
            }
            DisplayType::OnOff | DisplayType::TrueFalse => f == FieldType::Bool,
        }
    }
}

/// The categories a property is listed under in property dialogs.
pub const CATEGORIES: [&str; 6] = [
    "User-defined",
    "Data",
    "Technical data",
    "Texts",
    "Settings",
    PLC_DATA,
];
/// The category of properties the PLC data exchange carries as configuration values (PLC-047).
pub const PLC_DATA: &str = "PLC data";

/// A user-defined property as its object holds it.
#[derive(Debug, Clone, PartialEq)]
pub struct UserProperty {
    pub id: ObjectId,
    pub name: String,
    pub displayed: MlText,
    pub description: MlText,
    pub assignments: Vec<String>,
    pub field: FieldType,
    pub display: DisplayType,
    pub category: usize,
    pub list: Vec<String>,
    pub translate: bool,
    pub do_not_use: bool,
    pub write_protected: bool,
    pub unit_group: String,
    pub format: Option<BlockFormat>,
    pub local_format: bool,
    /// A part property also on part references (EDT-056).
    pub part_references: bool,
    /// The project's copy of a parts-database property (EDT-054): read-only there.
    pub from_parts: bool,
}

impl UserProperty {
    pub fn of(o: &Object) -> Option<UserProperty> {
        if o.class != CLASS {
            return None;
        }
        let int = |k: &str| match o.get(k) {
            Some(Value::Int(i)) => *i,
            _ => 0,
        };
        let flag = |k: &str| matches!(o.get(k), Some(Value::Bool(true)));
        let ml = |k: &str| o.get(k).and_then(Value::as_ml).cloned().unwrap_or_default();
        let mut list: Vec<(u16, String)> = o
            .props
            .iter()
            .filter(|(k, _, _)| *k == LIST_KEY)
            .map(|(_, s, v)| {
                let text = match v {
                    Value::MlText(m) => m.0.values().next().cloned().unwrap_or_default(),
                    other => other.as_text().unwrap_or("").to_string(),
                };
                (s, text)
            })
            .collect();
        list.sort();
        Some(UserProperty {
            id: o.id,
            name: o.text(NAME_KEY).to_string(),
            displayed: ml(DISPLAYED_NAME_KEY),
            description: ml(DESCRIPTION_KEY),
            assignments: o
                .text(ASSIGNMENTS_KEY)
                .split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .collect(),
            field: FieldType::from_code(int(FIELD_TYPE_KEY)),
            display: DisplayType::from_code(int(DISPLAY_TYPE_KEY)),
            category: usize::try_from(int(CATEGORY_KEY)).unwrap_or(0),
            list: list.into_iter().map(|(_, t)| t).collect(),
            translate: flag(TRANSLATE_KEY),
            do_not_use: flag(DO_NOT_USE_KEY),
            write_protected: flag(WRITE_PROTECTED_KEY),
            unit_group: o.text(UNIT_GROUP_KEY).to_string(),
            format: o
                .get(FORMAT_KEY)
                .and_then(Value::as_text)
                .and_then(|t| BlockFormat::from_text(t).ok()),
            local_format: flag(LOCAL_FORMAT_KEY),
            part_references: flag(PART_REFERENCES_KEY),
            from_parts: flag(FROM_PARTS_KEY),
        })
    }

    /// The name shown in dialogs: the displayed name in `lang` (else the source
    /// language's, else any), the identifying name without one (EDT-054).
    pub fn label(&self, lang: &Lang, source: &Lang) -> String {
        self.displayed
            .get(lang, source)
            .filter(|t| !t.is_empty())
            .map_or_else(|| self.name.clone(), str::to_string)
    }

    pub fn is_block_property(&self) -> bool {
        self.display == DisplayType::BlockProperty
    }

    /// The registry definition objects of its assigned classes get.
    pub fn definition(&self) -> PropertyDef {
        let names = |t: [&str; 2]| {
            Editor::Choice(vec![
                (Value::Bool(true), t[0].into()),
                (Value::Bool(false), t[1].into()),
            ])
        };
        let editor = match self.display {
            DisplayType::List => Editor::Choice(
                self.list
                    .iter()
                    .map(|v| (Value::Text(v.clone()), v.clone()))
                    .collect(),
            ),
            DisplayType::FreeWithList | DisplayType::SelfExtendingList => {
                Editor::Suggest(self.list.clone())
            }
            DisplayType::OnOff => names(["On", "Off"]),
            DisplayType::TrueFalse => names(["True", "False"]),
            _ if self.field == FieldType::Date => Editor::Date,
            _ => Editor::Plain,
        };
        let en = Lang::new("en");
        let mut d = PropertyDef::new(&self.name, &self.label(&en, &en), self.field.value_type())
            .category(&format!(
                "User-defined / {}",
                CATEGORIES.get(self.category).unwrap_or(&CATEGORIES[0])
            ));
        d.description = self.description.get(&en, &en).unwrap_or("").to_string();
        d.editor = editor;
        if self.write_protected || self.is_block_property() {
            d = d.read_only();
        }
        d
    }
}

/// The project's user-defined properties, in name order.
pub fn all(doc: &Document) -> Vec<UserProperty> {
    let mut v: Vec<UserProperty> = doc.of_class(CLASS).filter_map(UserProperty::of).collect();
    v.sort_by(|a, b| a.name.cmp(&b.name));
    v
}

/// The property named `name`.
pub fn find(doc: &Document, name: &str) -> Option<UserProperty> {
    doc.of_class(CLASS)
        .find(|o| o.text(NAME_KEY) == name)
        .and_then(UserProperty::of)
}

/// The registry for `doc`: `base` with a definition for each property in use, on each class
/// it is assigned to, plus the twin local-format property where objects may rewrite the
/// block format. Properties marked "do not use anymore" are left out (EDT-058).
pub fn registry(base: &PropertyRegistry, doc: &Document) -> PropertyRegistry {
    let mut r = base.clone();
    for p in all(doc).into_iter().filter(|p| !p.do_not_use) {
        let def = p.definition();
        if p.part_references {
            r.define(crate::part_reference::CLASS, def.clone());
        }
        for c in p.assignments.iter().flat_map(|a| classes(a)) {
            r.define(c, def.clone());
            if p.is_block_property() && p.local_format {
                r.define(
                    c,
                    PropertyDef::new(
                        &format!("{}{LOCAL_FORMAT_SUFFIX}", p.name),
                        &format!("{} (local format)", def.name),
                        ValueType::Text,
                    )
                    .category(&def.category),
                );
            }
        }
    }
    r
}

/// Why `name` cannot identify a new property (EDT-057): letters, digits and `.-_&` only,
/// at least one dot and none first or last, not the vendor's name first, unique.
pub fn check_name(doc: &Document, name: &str) -> Result<(), String> {
    if name.is_empty() {
        return Err("Enter the identifying name".into());
    }
    if let Some(c) = name
        .chars()
        .find(|c| !(c.is_alphanumeric() || ".-_&".contains(*c)))
    {
        return Err(format!(
            "The identifying name may hold letters, digits and . - _ & only, not '{c}'"
        ));
    }
    if !name.contains('.') {
        return Err("The identifying name needs at least one dot (Company.Property)".into());
    }
    if name.starts_with('.') || name.ends_with('.') {
        return Err("The identifying name may not start or end with a dot".into());
    }
    if name.contains("..") {
        return Err("The identifying name may not hold an empty level (..)".into());
    }
    if name.to_lowercase().starts_with(&VENDOR.to_lowercase()) {
        return Err(format!("The identifying name may not start with {VENDOR}"));
    }
    if doc
        .of_class(CLASS)
        .any(|o| o.text(NAME_KEY).eq_ignore_ascii_case(name))
    {
        return Err(format!("There is a property {name} already"));
    }
    Ok(())
}

impl UserProperty {
    /// A new property named `name`: free text input on functions, everything else empty.
    pub fn new(name: &str) -> UserProperty {
        UserProperty {
            id: ObjectId::default(),
            name: name.to_string(),
            displayed: MlText::default(),
            description: MlText::default(),
            assignments: vec![crate::function::CLASS.to_string()],
            field: FieldType::Text,
            display: DisplayType::FreeInput,
            category: 0,
            list: Vec::new(),
            translate: false,
            do_not_use: false,
            write_protected: false,
            unit_group: String::new(),
            format: None,
            local_format: false,
            part_references: false,
            from_parts: false,
        }
    }

    /// A new property of the parts database (EDT-056): assigned to parts.
    pub fn for_parts(name: &str) -> UserProperty {
        UserProperty {
            assignments: vec![PART.to_string()],
            ..UserProperty::new(name)
        }
    }

    pub fn is_part_property(&self) -> bool {
        self.assignments.iter().any(|a| a == PART)
    }

    /// What its object stores, every key (`None` where it has no value). List values
    /// beyond `old_list` entries are cleared.
    fn values(&self, old_list: usize) -> Vec<(&'static str, u16, Option<Value>)> {
        let ml = |m: &MlText| (!m.is_empty()).then(|| Value::MlText(m.clone()));
        let flag = |b: bool| b.then_some(Value::Bool(true));
        let text = |t: &str| (!t.is_empty()).then(|| Value::Text(t.to_string()));
        let mut out = vec![
            (NAME_KEY, 0, Some(Value::Text(self.name.clone()))),
            (DISPLAYED_NAME_KEY, 0, ml(&self.displayed)),
            (DESCRIPTION_KEY, 0, ml(&self.description)),
            (ASSIGNMENTS_KEY, 0, text(&self.assignments.join(","))),
            (FIELD_TYPE_KEY, 0, Some(Value::Int(self.field.code()))),
            (DISPLAY_TYPE_KEY, 0, Some(Value::Int(self.display.code()))),
            (CATEGORY_KEY, 0, Some(Value::Int(self.category as i64))),
            (TRANSLATE_KEY, 0, flag(self.translate)),
            (DO_NOT_USE_KEY, 0, flag(self.do_not_use)),
            (WRITE_PROTECTED_KEY, 0, flag(self.write_protected)),
            (UNIT_GROUP_KEY, 0, text(&self.unit_group)),
            (
                FORMAT_KEY,
                0,
                self.format.as_ref().map(|f| Value::Text(f.to_text())),
            ),
            (LOCAL_FORMAT_KEY, 0, flag(self.local_format)),
            (PART_REFERENCES_KEY, 0, flag(self.part_references)),
            (FROM_PARTS_KEY, 0, flag(self.from_parts)),
        ];
        for k in 0..self.list.len().max(old_list) {
            let v = self
                .list
                .get(k)
                .filter(|v| !v.is_empty())
                .map(|v| Value::MlText(MlText::single(Lang::new(""), v.clone())));
            out.push((LIST_KEY, k as u16 + 1, v));
        }
        out
    }

    /// Why it cannot be stored: no assignment, an unknown one, a display type that does
    /// not suit the field type, a value-list property without values.
    fn check(&self) -> Result<(), String> {
        if self.assignments.is_empty() {
            return Err("Assign the property to at least one kind of object".into());
        }
        if let Some(a) = self
            .assignments
            .iter()
            .find(|a| !ASSIGNABLE.contains(&a.as_str()) && *a != PART)
        {
            return Err(format!("Properties cannot be assigned to {a}"));
        }
        // EDT-057: a part property belongs to the parts database alone.
        if self.is_part_property() && self.assignments.len() > 1 {
            return Err("A part property is assigned to parts only".into());
        }
        if self.part_references && !self.is_part_property() {
            return Err("Only part properties can be valid for part references".into());
        }
        if self.is_part_property() && self.is_block_property() {
            return Err("Part properties cannot be block properties".into());
        }
        if !self.display.fits(self.field) {
            return Err(format!(
                "A {} property cannot be shown as {}",
                self.field.label(),
                self.display.label()
            ));
        }
        if self.list.len() > usize::from(LIST_SLOTS) {
            return Err(format!("A list holds {LIST_SLOTS} values at most"));
        }
        Ok(())
    }
}

/// The most list values a property holds.
pub const LIST_SLOTS: u16 = 100;

/// The change creating property `p` under the project `root` (EDT-056).
pub fn create(
    doc: &Document,
    root: ObjectId,
    p: &UserProperty,
) -> Result<(ObjectId, Change), String> {
    check_name(doc, &p.name)?;
    p.check()?;
    let mut o = Object::new(CLASS);
    o.parent = Some(root);
    for (k, slot, v) in p.values(0) {
        if let Some(v) = v {
            o.props.insert_raw(k, slot, v);
        }
    }
    Ok((o.id, Change::Insert(o)))
}

/// The changes giving property object `p.id` the values of `p`. Its identifying name,
/// assignments and field type are fixed once it exists (EDT-057).
pub fn update(doc: &Document, p: &UserProperty) -> Result<Vec<Change>, String> {
    let old = doc
        .get(p.id)
        .and_then(UserProperty::of)
        .ok_or("the property no longer exists")?;
    if old.from_parts {
        return Err(format!(
            "{} comes from the parts database and is changed there",
            old.name
        ));
    }
    if old.name != p.name || old.assignments != p.assignments || old.field != p.field {
        return Err(
            "The identifying name, the assignment and the field type cannot be changed".into(),
        );
    }
    p.check()?;
    Ok(p.values(old.list.len())
        .into_iter()
        .map(|(key, slot, value)| Change::SetProp {
            id: p.id,
            key: key.into(),
            slot,
            value,
        })
        .collect())
}

/// The changes importing `props` under `root` (EDT-057 Import): those whose name is new,
/// and the names skipped because the project has them already or they are invalid.
pub fn import(
    doc: &Document,
    root: ObjectId,
    props: &[UserProperty],
) -> (Vec<Change>, Vec<String>) {
    let mut scratch = doc.clone();
    let mut changes = Vec::new();
    let mut skipped = Vec::new();
    for p in props {
        match create(&scratch, root, p) {
            Ok((_, c)) => {
                if let Change::Insert(o) = &c {
                    scratch.insert(o.clone());
                }
                changes.push(c);
            }
            Err(_) => skipped.push(p.name.clone()),
        }
    }
    (changes, skipped)
}

/// How many objects hold a value of property `name` (EDT-057 usage count), its local
/// format included.
pub fn usage(doc: &Document, name: &str) -> usize {
    let local = format!("{name}{LOCAL_FORMAT_SUFFIX}");
    doc.iter()
        .filter(|o| o.class != CLASS)
        .filter(|o| o.props.iter().any(|(k, _, _)| k == name || k == local))
        .count()
}

/// The objects holding a value of property `name` (EDT-057: into the result list).
pub fn users(doc: &Document, name: &str) -> Vec<ObjectId> {
    let local = format!("{name}{LOCAL_FORMAT_SUFFIX}");
    doc.iter()
        .filter(|o| o.class != CLASS)
        .filter(|o| o.props.iter().any(|(k, _, _)| k == name || k == local))
        .map(|o| o.id)
        .collect()
}

/// The changes marking (or unmarking) properties "do not use anymore" (EDT-058, stage 1).
pub fn mark(ids: &[ObjectId], do_not_use: bool) -> Vec<Change> {
    ids.iter()
        .map(|id| Change::SetProp {
            id: *id,
            key: DO_NOT_USE_KEY.into(),
            slot: 0,
            value: do_not_use.then_some(Value::Bool(true)),
        })
        .collect()
}

/// The changes marking every property nothing uses "do not use anymore" (EDT-057 Extras).
pub fn mark_unused(doc: &Document) -> Vec<Change> {
    let ids: Vec<ObjectId> = all(doc)
        .into_iter()
        .filter(|p| !p.do_not_use && usage(doc, &p.name) == 0)
        .map(|p| p.id)
        .collect();
    mark(&ids, true)
}

/// Removes the marked properties nothing uses (EDT-058, stage 2): the changes and the
/// names kept because they are still used, with their usage.
pub fn remove_marked(doc: &Document) -> (Vec<Change>, Vec<(String, usize)>) {
    let mut changes = Vec::new();
    let mut kept = Vec::new();
    for p in all(doc).into_iter().filter(|p| p.do_not_use) {
        match usage(doc, &p.name) {
            0 => changes.push(Change::Remove(p.id)),
            n => kept.push((p.name, n)),
        }
    }
    (changes, kept)
}

/// The changes removing every value of the marked properties, then the properties
/// themselves (EDT-058: reorganising with "properties not to be used anymore").
pub fn purge_marked(doc: &Document) -> Vec<Change> {
    let marked: Vec<UserProperty> = all(doc).into_iter().filter(|p| p.do_not_use).collect();
    let mut changes = Vec::new();
    for p in &marked {
        let local = format!("{}{LOCAL_FORMAT_SUFFIX}", p.name);
        for o in doc.iter().filter(|o| o.class != CLASS) {
            for (k, s, _) in o.props.iter() {
                if k == p.name || k == local {
                    changes.push(Change::SetProp {
                        id: o.id,
                        key: k.to_string(),
                        slot: s,
                        value: None,
                    });
                }
            }
        }
        changes.push(Change::Remove(p.id));
    }
    changes
}

/// The block format giving block property `name` of `o` its value: the object's own
/// (local format) where the property allows one, else the property's.
pub fn block_format(doc: &Document, o: &Object, name: &str) -> Option<BlockFormat> {
    let p = find(doc, name).filter(|p| p.is_block_property() && !p.do_not_use)?;
    if !p
        .assignments
        .iter()
        .any(|a| classes(a).contains(&o.class.as_str()))
    {
        return None;
    }
    if p.local_format
        && let Some(t) = o
            .get(&format!("{name}{LOCAL_FORMAT_SUFFIX}"))
            .and_then(Value::as_text)
        && let Ok(f) = BlockFormat::from_text(t)
    {
        return Some(f);
    }
    p.format
}

/// The value change of a self-extending list (EDT-057): `value` joins the list of property
/// `p` when it is not on it yet.
pub fn extend_list(p: &UserProperty, value: &str) -> Option<Change> {
    if p.display != DisplayType::SelfExtendingList
        || value.trim().is_empty()
        || p.list.iter().any(|v| v == value)
    {
        return None;
    }
    Some(Change::SetProp {
        id: p.id,
        key: LIST_KEY.into(),
        slot: u16::try_from(p.list.len() + 1).ok()?,
        value: Some(Value::MlText(MlText::single(Lang::new(""), value))),
    })
}

/// The values objects hold for property `p`, when its list takes free input (free with list,
/// self-extending): only such lists follow the values in use.
fn values_in_use(doc: &Document, p: &UserProperty) -> Option<std::collections::BTreeSet<String>> {
    if !matches!(
        p.display,
        DisplayType::FreeWithList | DisplayType::SelfExtendingList
    ) {
        return None;
    }
    Some(
        doc.iter()
            .filter(|o| o.id != p.id)
            .flat_map(|o| o.props.iter().filter(|(k, _, _)| *k == p.name))
            .filter_map(|(_, _, v)| match v {
                Value::MlText(m) => m.0.values().next().cloned(),
                other => other.as_text().map(str::to_string),
            })
            .map(|t| t.trim().to_string())
            .filter(|t| !t.is_empty())
            .collect(),
    )
}

/// The changes making `list` the selection list of `p`; none when it is already.
fn set_list(p: &UserProperty, list: &[String]) -> Vec<Change> {
    if list == p.list {
        return Vec::new();
    }
    (0..list.len().max(p.list.len()))
        .map(|k| Change::SetProp {
            id: p.id,
            key: LIST_KEY.into(),
            slot: k as u16 + 1,
            value: list
                .get(k)
                .map(|v| Value::MlText(MlText::single(Lang::new(""), v.clone()))),
        })
        .collect()
}

/// The changes bringing property `p`'s selection list up to date with the values objects
/// hold (UI-032: Update selection list): values in use join it, listed values nobody uses
/// leave it; the listed ones keep their order, the new ones follow in natural order. Only
/// lists with free input (free with list, self-extending) change; empty when nothing does.
pub fn update_list(doc: &Document, p: &UserProperty) -> Vec<Change> {
    let Some(used) = values_in_use(doc, p) else {
        return Vec::new();
    };
    let mut list: Vec<String> = p
        .list
        .iter()
        .filter(|v| used.contains(*v))
        .cloned()
        .collect();
    let mut new: Vec<&String> = used.iter().filter(|v| !p.list.contains(v)).collect();
    new.sort_by(|a, b| crate::page::NaturalKey::new(a).cmp(&crate::page::NaturalKey::new(b)));
    list.extend(new.into_iter().cloned());
    set_list(p, &list)
}

/// The changes taking the values nobody uses out of `p`'s selection list (PRJ-041), and how
/// many go; values in use the list lacks are not added.
pub fn drop_unused_entries(doc: &Document, p: &UserProperty) -> (Vec<Change>, usize) {
    let Some(used) = values_in_use(doc, p) else {
        return (Vec::new(), 0);
    };
    let (list, gone): (Vec<String>, Vec<String>) =
        p.list.iter().cloned().partition(|v| used.contains(v));
    (set_list(p, &list), gone.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Session;

    /// A session with a project, a page and a function: (session, project, page, function).
    fn session() -> (Session, ObjectId, ObjectId, ObjectId) {
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        let root = Object::new(class::PROJECT);
        let root_id = root.id;
        let mut page = Object::new(class::PAGE);
        page.parent = Some(root_id);
        let page_id = page.id;
        let mut f = Object::new(crate::function::CLASS);
        f.parent = Some(page_id);
        let f_id = f.id;
        s.commit_system(
            "setup",
            vec![
                Change::Insert(root),
                Change::Insert(page),
                Change::Insert(f),
            ],
        )
        .unwrap();
        (s, root_id, page_id, f_id)
    }

    fn add(s: &mut Session, root: ObjectId, p: &UserProperty) -> ObjectId {
        let (id, c) = create(&s.doc, root, p).unwrap();
        s.commit_system("new property", vec![c]).unwrap();
        id
    }

    fn set(s: &mut Session, id: ObjectId, key: &str, v: Option<Value>) -> Result<(), String> {
        s.commit(
            "value",
            vec![Change::SetProp {
                id,
                key: key.into(),
                slot: 0,
                value: v,
            }],
        )
        .map_err(|e| e.to_string())
    }

    #[test]
    fn identifying_names_follow_the_rules() {
        // EDT-057 acceptance: a name without a dot is rejected.
        let (s, root, _, _) = session();
        assert!(check_name(&s.doc, "abc").is_err());
        assert!(check_name(&s.doc, "Acme.Pump").is_ok());
        for bad in [
            ".Acme",
            "Acme.",
            "Acme..Pump",
            "Acme.Pump rate",
            "Acme/Pump",
            "",
            "seizedsoftware.X",
        ] {
            assert!(check_name(&s.doc, bad).is_err(), "{bad}");
        }
        assert!(check_name(&s.doc, "Co_1.My-Props&.Rate").is_ok());
        let mut s = s;
        add(&mut s, root, &UserProperty::new("Acme.Pump"));
        assert!(check_name(&s.doc, "acme.pump").is_err(), "unique");
    }

    #[test]
    fn a_new_property_appears_on_its_assigned_objects() {
        // EDT-056 acceptance; undo takes it away again.
        let (mut s, root, page, f) = session();
        assert!(set(&mut s, f, "Acme.Rating", Some(Value::Text("x".into()))).is_err());
        let mut p = UserProperty::new("Acme.Rating");
        p.displayed = MlText::single(Lang::new("en"), "Rating");
        p.field = FieldType::Integer;
        add(&mut s, root, &p);
        let def = s
            .registry
            .get(crate::function::CLASS, "Acme.Rating")
            .unwrap();
        assert_eq!(def.name, "Rating");
        assert_eq!(def.value_type, ValueType::Int);
        set(&mut s, f, "Acme.Rating", Some(Value::Int(4))).unwrap();
        assert!(set(&mut s, f, "Acme.Rating", Some(Value::Text("4".into()))).is_err());
        assert!(
            set(&mut s, page, "Acme.Rating", Some(Value::Int(4))).is_err(),
            "pages are not assigned"
        );
        s.undo().unwrap();
        s.undo().unwrap();
        assert!(
            s.registry
                .get(crate::function::CLASS, "Acme.Rating")
                .is_none()
        );
        s.redo().unwrap();
        assert!(
            s.registry
                .get(crate::function::CLASS, "Acme.Rating")
                .is_some()
        );
    }

    #[test]
    fn supplementary_fields_store_text() {
        // EDT-055 acceptance: field 1 and field 999 on a function both store text.
        let (mut s, _, _, f) = session();
        for slot in [1, 999] {
            s.commit(
                "field",
                vec![Change::SetProp {
                    id: f,
                    key: "supplementary_field".into(),
                    slot,
                    value: Some(Value::MlText(MlText::single(Lang::new("en"), "note"))),
                }],
            )
            .unwrap();
        }
        let o = s.doc.get(f).unwrap();
        assert!(o.props.get("supplementary_field", 1).is_some());
        assert!(o.props.get("supplementary_field", 999).is_some());
    }

    #[test]
    fn a_connection_property_reaches_the_definition_points() {
        // EDT-057: the assignment "connection" covers connections and connection and
        // potential definition points; interruption points have their own.
        let (mut s, root, _, _) = session();
        let mut p = UserProperty::new("Acme.Wire");
        p.assignments = vec![crate::connection::CLASS.into()];
        add(&mut s, root, &p);
        let mut q = UserProperty::new("Acme.Point");
        q.assignments = vec![crate::interruption::CLASS.into()];
        add(&mut s, root, &q);
        for c in [
            crate::connection::CLASS,
            crate::definition_point::CLASS,
            crate::potential::CLASS,
        ] {
            assert!(s.registry.get(c, "Acme.Wire").is_some(), "{c}");
            assert!(s.registry.get(c, "Acme.Point").is_none(), "{c}");
        }
        assert!(
            s.registry
                .get(crate::interruption::CLASS, "Acme.Point")
                .is_some()
        );
        assert!(
            s.registry
                .get(crate::function::CLASS, "Acme.Wire")
                .is_none()
        );
        assert!(classes("segment").is_empty());
    }

    #[test]
    fn deleting_takes_two_stages_and_waits_for_the_values() {
        // EDT-058 acceptance: a property with usage 3 stays after removal until its usages
        // disappear.
        let (mut s, root, page, f) = session();
        let mut p = UserProperty::new("Acme.Note");
        p.assignments = vec![
            crate::function::CLASS.into(),
            class::PAGE.into(),
            class::PROJECT.into(),
        ];
        let id = add(&mut s, root, &p);
        for o in [root, page, f] {
            set(&mut s, o, "Acme.Note", Some(Value::Text("n".into()))).unwrap();
        }
        assert_eq!(usage(&s.doc, "Acme.Note"), 3);
        assert_eq!(users(&s.doc, "Acme.Note").len(), 3);
        s.commit_system("mark", mark(&[id], true)).unwrap();
        // Hidden: no longer defined, its values kept.
        assert!(
            s.registry
                .get(crate::function::CLASS, "Acme.Note")
                .is_none()
        );
        assert_eq!(usage(&s.doc, "Acme.Note"), 3);
        let (changes, kept) = remove_marked(&s.doc);
        assert!(changes.is_empty());
        assert_eq!(kept, [("Acme.Note".to_string(), 3)]);
        // Reorganising removes the values, then the property.
        s.commit_system("purge", purge_marked(&s.doc)).unwrap();
        assert_eq!(usage(&s.doc, "Acme.Note"), 0);
        assert!(s.doc.get(id).is_none());
        // Unused properties are marked by Extras.
        add(&mut s, root, &UserProperty::new("Acme.Spare"));
        s.commit_system("unused", mark_unused(&s.doc)).unwrap();
        assert!(find(&s.doc, "Acme.Spare").unwrap().do_not_use);
        let (changes, kept) = remove_marked(&s.doc);
        assert!(kept.is_empty());
        s.commit_system("remove", changes).unwrap();
        assert!(find(&s.doc, "Acme.Spare").is_none());
    }

    #[test]
    fn display_types_shape_the_editor() {
        let (mut s, root, _, f) = session();
        let mut list = UserProperty::new("Acme.Colour");
        list.display = DisplayType::List;
        list.list = vec!["Red".into(), "Blue".into()];
        add(&mut s, root, &list);
        let def = s
            .registry
            .get(crate::function::CLASS, "Acme.Colour")
            .unwrap();
        assert!(matches!(&def.editor, Editor::Choice(c) if c.len() == 2));
        let mut grow = UserProperty::new("Acme.Maker");
        grow.display = DisplayType::SelfExtendingList;
        grow.list = vec!["A".into()];
        let id = add(&mut s, root, &grow);
        let p = find(&s.doc, "Acme.Maker").unwrap();
        assert_eq!(p.id, id);
        let c = extend_list(&p, "B").unwrap();
        assert!(extend_list(&p, "A").is_none(), "already listed");
        s.commit_system("extend", vec![c]).unwrap();
        assert_eq!(find(&s.doc, "Acme.Maker").unwrap().list, ["A", "B"]);
        assert!(matches!(
            &s.registry.get(crate::function::CLASS, "Acme.Maker").unwrap().editor,
            Editor::Suggest(v) if v.len() == 2
        ));
        // UI-032: Update selection list: a value in use joins it, unused ones leave it.
        set(&mut s, f, "Acme.Maker", Some(Value::Text("C".into()))).unwrap();
        let p = find(&s.doc, "Acme.Maker").unwrap();
        let c = update_list(&s.doc, &p);
        s.commit_system("update", c).unwrap();
        assert_eq!(find(&s.doc, "Acme.Maker").unwrap().list, ["C"]);
        let p = find(&s.doc, "Acme.Maker").unwrap();
        assert!(update_list(&s.doc, &p).is_empty(), "up to date");
        let mut on = UserProperty::new("Acme.Lit");
        on.field = FieldType::Bool;
        on.display = DisplayType::OnOff;
        add(&mut s, root, &on);
        set(&mut s, f, "Acme.Lit", Some(Value::Bool(true))).unwrap();
        // A bool cannot be a list; a block property must be monolingual text.
        let mut bad = UserProperty::new("Acme.Bad");
        bad.field = FieldType::Bool;
        bad.display = DisplayType::List;
        assert!(create(&s.doc, root, &bad).is_err());
        bad.field = FieldType::MlText;
        bad.display = DisplayType::BlockProperty;
        assert!(create(&s.doc, root, &bad).is_err());
        // Write-protected: users cannot set it, the system can.
        let mut wp = UserProperty::new("Acme.Locked");
        wp.write_protected = true;
        add(&mut s, root, &wp);
        assert!(set(&mut s, f, "Acme.Locked", Some(Value::Text("x".into()))).is_err());
    }

    #[test]
    fn a_user_defined_block_property_is_computed_and_rewritable() {
        // EDT-048/EDT-057: a block property may be user-defined; with "rewritable" each
        // object's own format wins.
        use crate::block_format::{Element, PropertyElement};
        let (mut s, root, _, f) = session();
        let format = |text: &str| BlockFormat {
            elements: vec![
                Element::Separator { text: text.into() },
                Element::Property(PropertyElement {
                    path: Vec::new(),
                    key: "Acme.Size".into(),
                    slot: 0,
                    options: Default::default(),
                }),
            ],
            ..BlockFormat::default()
        };
        add(&mut s, root, &UserProperty::new("Acme.Size"));
        let mut b = UserProperty::new("Acme.Label");
        b.display = DisplayType::BlockProperty;
        b.format = Some(format("Size "));
        b.local_format = true;
        add(&mut s, root, &b);
        set(&mut s, f, "Acme.Size", Some(Value::Text("M".into()))).unwrap();
        assert!(set(&mut s, f, "Acme.Label", Some(Value::Text("x".into()))).is_err());
        let settings =
            crate::settings::Settings::new(crate::settings::SettingsRegistry::standard());
        let value = |s: &Session| {
            let ctx = crate::derived::Context::new(
                &s.doc,
                &settings,
                crate::value::DisplayFormat::from_settings(&settings, Lang::new("en")),
            );
            crate::derived::value(&ctx, s.doc.get(f).unwrap(), "Acme.Label", 0)
        };
        assert_eq!(value(&s), Some(Value::Text("Size M".into())));
        let local = format!("Acme.Label{LOCAL_FORMAT_SUFFIX}");
        set(&mut s, f, &local, Some(Value::Text(format("S=").to_text()))).unwrap();
        assert_eq!(value(&s), Some(Value::Text("S=M".into())));
        assert_eq!(usage(&s.doc, "Acme.Label"), 1, "the local format counts");
    }

    #[test]
    fn properties_are_updated_but_their_identity_is_fixed() {
        let (mut s, root, _, _) = session();
        let id = add(&mut s, root, &UserProperty::new("Acme.Text"));
        let mut p = find(&s.doc, "Acme.Text").unwrap();
        p.list = vec!["a".into(), "b".into()];
        p.category = 2;
        s.commit_system("edit", update(&s.doc, &p).unwrap())
            .unwrap();
        p.list = vec!["c".into()];
        s.commit_system("edit", update(&s.doc, &p).unwrap())
            .unwrap();
        let q = find(&s.doc, "Acme.Text").unwrap();
        assert_eq!(q.list, ["c"], "dropped values are cleared");
        assert_eq!(q.category, 2);
        assert_eq!(q.id, id);
        p.field = FieldType::Integer;
        assert!(update(&s.doc, &p).is_err());
        // Import skips names the project has.
        let (changes, skipped) = import(
            &s.doc,
            root,
            &[
                UserProperty::new("Acme.Text"),
                UserProperty::new("Acme.New"),
            ],
        );
        assert_eq!(changes.len(), 1);
        assert_eq!(skipped, ["Acme.Text"]);
    }
}
