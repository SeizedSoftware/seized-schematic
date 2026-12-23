//! External editing (ADR-0097; spec PRJ-058…065, AUTO-046, API-033): one object type's
//! records as a table, one row per object keyed `<type>/<id>` in its first column, the
//! columns a scheme chooses; edited rows read back as changes, and rows keyed `<type>/0`
//! as new objects.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::command::Change;
use crate::format::Choice;
use crate::object::{Document, Object, ObjectId};
use crate::props::{PropertyDef, PropertyRegistry};
use crate::scheme::{SchemeOrigin, SchemeSet};
use crate::value::{Lang, Value, ValueType};

crate::format::choice_enum!(
    /// What one export covers (PRJ-058); the code is written in each row's key.
    ObjectType {
        Pages = 13 => "Pages",
        Functions = 17 => "Functions",
        Connections = 24 => "Connections",
        Parts = 117 => "Parts",
    }
);

impl ObjectType {
    /// The class of its objects.
    pub fn class(self) -> &'static str {
        match self {
            ObjectType::Pages => crate::props::class::PAGE,
            ObjectType::Functions => crate::function::CLASS,
            ObjectType::Connections => crate::connection::CLASS,
            ObjectType::Parts => crate::parts::CLASS,
        }
    }
}

crate::format::choice_enum!(
    /// The file an export writes (PRJ-064).
    FileType {
        Xlsx = 0 => "Spreadsheet (xlsx)",
        Text = 1 => "Tab-delimited text",
        UnicodeText = 2 => "Tab-delimited Unicode text",
        Xml = 3 => "XML exchange file",
    }
);

impl FileType {
    pub fn extension(self) -> &'static str {
        match self {
            FileType::Xlsx => "xlsx",
            FileType::Text | FileType::UnicodeText => "txt",
            FileType::Xml => "xml",
        }
    }
}

crate::format::choice_enum!(
    /// The column headers (PRJ-064's spreadsheet options).
    HeaderMode {
        None = 0 => "No",
        Name = 1 => "Only property name",
        Complete = 2 => "Complete",
    }
);

/// The scheme group of external editing schemes.
pub const GROUP: &str = "external_edit";
/// The scheme value holding the scheme (TOML).
pub const SCHEME_KEY: &str = "external_edit";

/// Informational columns: computed, exported, never read back (PRJ-058).
pub const INFO_DT_FULL: &str = "info:dt_full";
pub const INFO_DEFINITION: &str = "info:definition";
pub const INFO_POSITION: &str = "info:position";
pub const INFO_PAGE_FULL: &str = "info:page_full";
pub const INFO_PAGE_TYPE: &str = "info:page_type";

/// The informational columns of `ty`, with their labels.
pub fn info_columns(ty: ObjectType) -> &'static [(&'static str, &'static str)] {
    match ty {
        ObjectType::Functions => &[
            (INFO_DT_FULL, "DT (full)"),
            (INFO_DEFINITION, "Function definition"),
            (INFO_POSITION, "Position"),
        ],
        ObjectType::Pages => &[
            (INFO_PAGE_FULL, "Page name (full)"),
            (INFO_PAGE_TYPE, "Page type"),
        ],
        ObjectType::Connections | ObjectType::Parts => &[],
    }
}

/// An external editing scheme (PRJ-061, PRJ-064).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Scheme {
    pub object_type: i64,
    #[serde(default)]
    pub file_type: i64,
    #[serde(default)]
    pub target: String,
    #[serde(default)]
    pub template: String,
    #[serde(default = "complete_headers")]
    pub header: i64,
    /// The program edited with; empty: the system's for the file type.
    #[serde(default)]
    pub application: String,
    /// Property keys and informational column keys, in output order.
    #[serde(default)]
    pub columns: Vec<String>,
}

fn complete_headers() -> i64 {
    HeaderMode::Name.code()
}

impl Scheme {
    pub fn new(ty: ObjectType, columns: &[&str]) -> Scheme {
        Scheme {
            object_type: ty.code(),
            file_type: FileType::Xlsx.code(),
            target: String::new(),
            template: String::new(),
            header: HeaderMode::Name.code(),
            application: String::new(),
            columns: columns.iter().map(|c| c.to_string()).collect(),
        }
    }

    pub fn object_type(&self) -> ObjectType {
        ObjectType::from_code(self.object_type)
    }

    pub fn file_type(&self) -> FileType {
        FileType::from_code(self.file_type)
    }

    pub fn header_mode(&self) -> HeaderMode {
        HeaderMode::from_code(self.header)
    }

    pub fn to_values(&self) -> BTreeMap<String, Value> {
        BTreeMap::from([(
            SCHEME_KEY.to_string(),
            Value::Text(toml::to_string(self).unwrap_or_default()),
        )])
    }

    pub fn from_values(v: &BTreeMap<String, Value>) -> Option<Scheme> {
        v.get(SCHEME_KEY)
            .and_then(Value::as_text)
            .and_then(|t| toml::from_str(t).ok())
    }
}

/// The shipped schemes, one per object type (PRJ-063: a default device scheme and a parts
/// scheme); `Default` is the functions one.
pub fn default_schemes() -> SchemeSet {
    use crate::identifier::Block;
    let functions = Scheme::new(
        ObjectType::Functions,
        &[
            INFO_DT_FULL,
            Block::Device.key(),
            crate::function::FUNCTION_TEXT_KEY,
            INFO_DEFINITION,
            INFO_POSITION,
        ],
    );
    let mut set = SchemeSet::new(GROUP, functions.to_values());
    let shipped = [
        (
            "Pages",
            Scheme::new(
                ObjectType::Pages,
                &[INFO_PAGE_FULL, INFO_PAGE_TYPE, "page_description"],
            ),
        ),
        (
            "Connections",
            Scheme::new(
                ObjectType::Connections,
                &[
                    crate::connection_data::DESIGNATION_KEY,
                    crate::connection_data::COLOR_KEY,
                    crate::connection_data::CROSS_SECTION_KEY,
                ],
            ),
        ),
        (
            "Parts",
            Scheme::new(
                ObjectType::Parts,
                &[
                    crate::parts::NUMBER_KEY,
                    crate::parts::VARIANT_KEY,
                    crate::parts::MANUFACTURER_KEY,
                    "part.type_number",
                ],
            ),
        ),
    ];
    set.merge(shipped.into_iter().map(|(name, s)| crate::scheme::Scheme {
        name: name.into(),
        description: String::new(),
        origin: SchemeOrigin::Shipped,
        values: s.to_values(),
    }));
    set
}

/// A row's key (PRJ-063): `<type>/<id>`, `<type>/0` for a new object.
pub fn key(ty: ObjectType, id: Option<ObjectId>) -> String {
    match id {
        Some(id) => format!("{}/{id}", ty.code()),
        None => format!("{}/0", ty.code()),
    }
}

/// The object type and id of key `text`; a new object has none.
pub fn parse_key(text: &str) -> Option<(ObjectType, Option<ObjectId>)> {
    let (ty, id) = text.trim().split_once('/')?;
    let code: i64 = ty.trim().parse().ok()?;
    let ty = ObjectType::ALL.iter().copied().find(|t| t.code() == code)?;
    let id = id.trim();
    if id == "0" {
        return Some((ty, None));
    }
    Some((ty, Some(ObjectId(id.parse().ok()?))))
}

/// Whether a property is changeable through a file: a stored, editable, typed property.
pub fn changeable(def: &PropertyDef) -> bool {
    !def.read_only
        && !def.internal
        && !matches!(def.value_type, ValueType::Shape)
        && !(def.value_type == ValueType::DateTime && def.editor != crate::props::Editor::Date)
}

/// A value as a cell: text that `props::parse_value` reads back (multilingual texts in
/// `lang`, quantities as numbers of their base unit, dates as YYYY-MM-DD).
pub fn cell(v: Option<&Value>, lang: &Lang) -> String {
    match v {
        None => String::new(),
        Some(Value::Text(s)) => s.clone(),
        Some(Value::MlText(m)) => m.get_exact(lang).unwrap_or_default().to_string(),
        Some(Value::Int(i)) => i.to_string(),
        Some(Value::Dec(d)) | Some(Value::Coord(d)) => d.to_string(),
        Some(Value::Bool(b)) => b.to_string(),
        Some(Value::Quantity(q)) => q.value_in(q.group.base()).to_string(),
        Some(Value::DateTime(t)) => crate::datetime::iso_date(*t),
        Some(Value::Shape(_)) => String::new(),
    }
}

/// The header of column `key` labelled `label` (PRJ-064).
pub fn header(mode: HeaderMode, ty: ObjectType, label: &str) -> String {
    match mode {
        HeaderMode::None => String::new(),
        HeaderMode::Name => label.to_string(),
        HeaderMode::Complete => format!("{} / {label}", ty.name()),
    }
}

/// The table of `objects` by `scheme`: the header row (unless the scheme has none) and one
/// row per object, its key first. `info` gives an informational column's text.
pub fn export(
    doc: &Document,
    scheme: &Scheme,
    objects: &[ObjectId],
    lang: &Lang,
    label: &dyn Fn(&str) -> String,
    info: &dyn Fn(&Object, &str) -> String,
) -> Vec<Vec<String>> {
    let ty = scheme.object_type();
    let mut rows = Vec::new();
    if scheme.header_mode() != HeaderMode::None {
        let mut h = vec![header(scheme.header_mode(), ty, "Key")];
        h.extend(
            scheme
                .columns
                .iter()
                .map(|c| header(scheme.header_mode(), ty, &label(c))),
        );
        rows.push(h);
    }
    for id in objects {
        let Some(o) = doc.get(*id).filter(|o| o.class == ty.class()) else {
            continue;
        };
        let mut row = vec![key(ty, Some(o.id))];
        row.extend(scheme.columns.iter().map(|c| {
            if c.starts_with("info:") {
                info(o, c)
            } else {
                cell(o.get(c), lang)
            }
        }));
        rows.push(row);
    }
    rows
}

/// What an import found (PRJ-062): the changes, how many objects changed and were created,
/// and the rows refused with why.
#[derive(Debug, Default)]
pub struct Import {
    pub changes: Vec<Change>,
    pub changed: usize,
    pub created: Vec<ObjectId>,
    pub refused: Vec<String>,
}

/// The value column `key` of a row takes from `text`, unless it is not changeable or the
/// text is what the export writes for `current` now; `Err` for text the property does not
/// take.
fn edited(
    reg: &PropertyRegistry,
    class: &str,
    key: &str,
    text: &str,
    current: Option<&Value>,
    lang: &Lang,
) -> Result<Option<Option<Value>>, String> {
    if key.starts_with("info:") {
        return Ok(None);
    }
    let Some(def) = reg.get(class, key).filter(|d| changeable(d)) else {
        return Ok(None);
    };
    if cell(current, lang) == text {
        return Ok(None);
    }
    crate::props::parse_value(def, text, current, lang)
        .map(Some)
        .map_err(|e| format!("{}: {e}", def.name))
}

/// A row's values for complete replacement (PRJ-065): every changeable column's value as
/// the file gives it, `None` for an empty cell (which clears the property).
pub fn row_values(
    reg: &PropertyRegistry,
    class: &str,
    columns: &[String],
    cells: &[String],
    lang: &Lang,
    current: Option<&Object>,
) -> Result<Vec<(String, Option<Value>)>, String> {
    let mut out = Vec::new();
    for (key, text) in columns.iter().zip(cells) {
        let Some(def) = reg.get(class, key).filter(|d| changeable(d)) else {
            continue;
        };
        let value = crate::props::parse_value(def, text, current.and_then(|o| o.get(key)), lang)
            .map_err(|e| format!("{}: {e}", def.name))?;
        out.push((key.clone(), value));
    }
    Ok(out)
}

/// Makes a new object from a new row's values, or says why not.
pub type Create<'a> = dyn Fn(&[(String, Value)]) -> Result<Object, String> + 'a;

/// Reads `rows` (the first may be the header) back into `doc` by `scheme` (PRJ-062): each
/// keyed row's changed columns as property changes; rows keyed `<type>/0` as new objects
/// made by `create` from their values (none: refused with its reason).
pub fn import(
    doc: &Document,
    reg: &PropertyRegistry,
    scheme: &Scheme,
    rows: &[Vec<String>],
    lang: &Lang,
    create: &Create<'_>,
) -> Import {
    let ty = scheme.object_type();
    let mut out = Import::default();
    for (n, row) in rows.iter().enumerate() {
        let Some(first) = row.first() else { continue };
        let Some((row_type, id)) = parse_key(first) else {
            // A header or an empty row.
            continue;
        };
        let line = n + 1;
        if row_type != ty {
            out.refused.push(format!(
                "row {line}: {} is not a row of {}",
                first,
                ty.name()
            ));
            continue;
        }
        let cells = scheme.columns.iter().zip(row.iter().skip(1));
        match id {
            Some(id) => {
                let Some(o) = doc.get(id).filter(|o| o.class == ty.class()) else {
                    out.refused
                        .push(format!("row {line}: the project has no object {first}"));
                    continue;
                };
                let mut row_changes = Vec::new();
                let mut failed = None;
                for (key, text) in cells {
                    match edited(reg, ty.class(), key, text, o.get(key), lang) {
                        Ok(Some(value)) => row_changes.push(Change::SetProp {
                            id,
                            key: key.clone(),
                            slot: 0,
                            value,
                        }),
                        Ok(None) => {}
                        Err(e) => failed = Some(e),
                    }
                }
                match failed {
                    Some(e) => out.refused.push(format!("row {line}: {e}")),
                    None if row_changes.is_empty() => {}
                    None => {
                        out.changed += 1;
                        out.changes.extend(row_changes);
                    }
                }
            }
            None => {
                let mut values = Vec::new();
                let mut failed = None;
                for (key, text) in cells {
                    match edited(reg, ty.class(), key, text, None, lang) {
                        Ok(Some(Some(v))) => values.push((key.clone(), v)),
                        Ok(_) => {}
                        Err(e) => failed = Some(e),
                    }
                }
                match failed.map(Err).unwrap_or_else(|| create(&values)) {
                    Ok(o) => {
                        out.created.push(o.id);
                        out.changes.push(Change::Insert(o));
                    }
                    Err(e) => out.refused.push(format!("row {line}: {e}")),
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
    fn keys_round_trip_and_new_rows_have_no_id() {
        let id = ObjectId::new();
        assert_eq!(
            parse_key(&key(ObjectType::Functions, Some(id))),
            Some((ObjectType::Functions, Some(id)))
        );
        assert_eq!(parse_key("17/0"), Some((ObjectType::Functions, None)));
        assert_eq!(parse_key("Key"), None);
        assert_eq!(parse_key("99/0"), None);
    }

    #[test]
    fn schemes_survive_their_values() {
        let s = Scheme::new(ObjectType::Pages, &["page_description"]);
        assert_eq!(Scheme::from_values(&s.to_values()), Some(s));
        let set = default_schemes();
        for name in ["Default", "Pages", "Connections", "Parts"] {
            assert!(
                set.get(name)
                    .and_then(|s| Scheme::from_values(&s.values))
                    .is_some(),
                "{name}"
            );
        }
        assert_eq!(
            header(HeaderMode::Complete, ObjectType::Connections, "DT (full)"),
            "Connections / DT (full)"
        );
    }
}
