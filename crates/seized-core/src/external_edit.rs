//! External editing (ADR-0097, ADR-0261; spec PRJ-058…065, AUTO-046, API-033): one object
//! type's records as a table, one row per object keyed `<type>/<id>` in its first column,
//! the columns a scheme chooses; edited rows read back as changes, and rows keyed
//! `<type>/0` as new objects. The rows of an object's sub-objects (a part's function
//! templates) follow it, keyed in the second column.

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
        StructureBoxes = 18 => "Structure boxes",
        PathFunctionTexts = 19 => "Path function texts",
        Cables = 20 => "Cables",
        Connections = 24 => "Connections",
        GraphicalConnections = 25 => "Graphical connections",
        PotentialDefinitions = 26 => "Potential definitions",
        PipelineDefinitions = 27 => "Pipeline definitions",
        Parts = 117 => "Parts",
        Addresses = 118 => "Addresses",
        DrillingPatterns = 119 => "Drilling patterns",
        AccessoryLists = 120 => "Accessory lists",
        AccessoryPlacements = 121 => "Accessory placements",
    }
);

impl ObjectType {
    /// The class of its objects.
    pub fn class(self) -> &'static str {
        match self {
            ObjectType::Pages => crate::props::class::PAGE,
            ObjectType::Functions | ObjectType::Cables => crate::function::CLASS,
            ObjectType::StructureBoxes => crate::boxes::STRUCTURE_BOX_CLASS,
            ObjectType::PathFunctionTexts => crate::props::class::TEXT,
            ObjectType::Connections | ObjectType::GraphicalConnections => crate::connection::CLASS,
            ObjectType::PotentialDefinitions => crate::potential::CLASS,
            ObjectType::PipelineDefinitions => crate::piping::CLASS,
            ObjectType::Parts => crate::parts::CLASS,
            ObjectType::Addresses => crate::parts::ADDRESS_CLASS,
            ObjectType::DrillingPatterns => crate::drilling::PATTERN_CLASS,
            ObjectType::AccessoryLists => crate::part_structure::LIST_CLASS,
            ObjectType::AccessoryPlacements => crate::part_structure::PLACEMENT_CLASS,
        }
    }

    /// Whether `o` is one of its objects.
    pub fn covers(self, o: &Object) -> bool {
        use crate::connection::{ConnectionRef, ConnectionRepresentation};
        let graphic = || ConnectionRef(o).representation() == ConnectionRepresentation::Graphic;
        o.class == self.class()
            && match self {
                ObjectType::Cables => crate::cable::is_cable(o),
                ObjectType::PathFunctionTexts => crate::path_text::is(o),
                ObjectType::Connections => !graphic(),
                ObjectType::GraphicalConnections => graphic(),
                _ => true,
            }
    }

    /// Whether its objects are the parts database's, not the project's.
    pub fn in_parts(self) -> bool {
        self.code() >= ObjectType::Parts.code()
    }

    /// What names a record in data from another system (PRJ-065).
    pub fn name_keys(self) -> &'static [&'static str] {
        match self {
            ObjectType::Parts => &[crate::parts::NUMBER_KEY, crate::parts::VARIANT_KEY],
            ObjectType::Addresses => &[crate::parts::SHORT_NAME_KEY],
            ObjectType::DrillingPatterns => &[crate::drilling::NAME_KEY],
            ObjectType::AccessoryLists => &[crate::part_structure::LIST_NAME_KEY],
            ObjectType::AccessoryPlacements => &[crate::part_structure::PLACEMENT_NAME_KEY],
            _ => &[],
        }
    }

    /// The kinds of sub-objects its objects have (PRJ-063, PRJ-064).
    pub fn subs(self) -> &'static [SubType] {
        match self {
            ObjectType::Parts => &[
                SubType::FunctionTemplates,
                SubType::Accessories,
                SubType::DrillingPatternUses,
                SubType::Components,
                SubType::SafetyValues,
            ],
            ObjectType::DrillingPatterns => &[SubType::CutOuts],
            ObjectType::AccessoryLists => &[SubType::ListEntries],
            ObjectType::AccessoryPlacements => &[SubType::PlacementEntries],
            _ => &[],
        }
    }
}

crate::format::choice_enum!(
    /// A kind of sub-object (PRJ-063); the code is written in its row's key.
    SubType {
        PlacementEntries = 92 => "Accessory placement entries",
        ListEntries = 93 => "Accessory list entries",
        CutOuts = 94 => "Cut-outs",
        SafetyValues = 95 => "Safety-related values",
        Components = 96 => "Assembly and module components",
        DrillingPatternUses = 97 => "Drilling patterns",
        Accessories = 98 => "Accessories",
        FunctionTemplates = 99 => "Function templates",
    }
);

impl SubType {
    /// Its class and what orders its rows.
    pub fn rows(self) -> crate::part_structure::Rows {
        use crate::part_structure as ps;
        let row = |class, position| ps::Rows { class, position };
        match self {
            SubType::PlacementEntries => ps::PLACEMENT_ROWS,
            SubType::ListEntries => ps::ENTRIES,
            SubType::CutOuts => row(
                crate::drilling::ITEM_CLASS,
                crate::drilling::ITEM_POSITION_KEY,
            ),
            SubType::SafetyValues => ps::SAFETY_VALUES,
            SubType::Components => ps::POSITIONS,
            SubType::DrillingPatternUses => row(
                crate::drilling::REF_CLASS,
                crate::drilling::REF_POSITION_KEY,
            ),
            SubType::Accessories => ps::ACCESSORIES,
            SubType::FunctionTemplates => row(
                crate::function_template::CLASS,
                crate::function_template::POSITION_KEY,
            ),
        }
    }
}

/// What a column shows (PRJ-064): a property of the row's object, or of its sub-objects:
/// of each in a row of its own, or of the `index`th beside the object's own properties.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Column {
    pub sub: Option<(SubType, Option<usize>)>,
    pub key: String,
    /// The language of a multilingual text; none: the export's.
    pub lang: Option<Lang>,
}

impl Column {
    /// Reads `key`, `99:key`, `99[4]:key`, each with `@language` where it names one.
    pub fn parse(text: &str) -> Column {
        let (rest, lang) = match text.rsplit_once('@') {
            Some((k, l)) => (k, Some(Lang::new(l))),
            None => (text, None),
        };
        let sub = rest.split_once(':').and_then(|(s, key)| {
            let (code, index) = match s.strip_suffix(']').and_then(|s| s.split_once('[')) {
                Some((c, n)) => (c, Some(n.parse().ok().filter(|n| *n > 0)?)),
                None => (s, None),
            };
            let code: i64 = code.parse().ok()?;
            let sub = SubType::ALL.iter().copied().find(|t| t.code() == code)?;
            Some(((sub, index), key.to_string()))
        });
        let (sub, key) = match sub {
            Some((s, k)) => (Some(s), k),
            None => (None, rest.to_string()),
        };
        Column { sub, key, lang }
    }

    /// Whether it belongs to sub-objects in rows of their own.
    fn own_rows(&self) -> Option<SubType> {
        match self.sub {
            Some((t, None)) => Some(t),
            _ => None,
        }
    }

    fn is_info(&self) -> bool {
        self.key.starts_with("info:")
    }

    /// The class whose property it is, in an export of `ty`.
    pub fn class(&self, ty: ObjectType) -> &'static str {
        self.sub.map_or(ty.class(), |(t, _)| t.rows().class)
    }

    /// Whether a file can change it.
    pub fn changeable(&self, reg: &PropertyRegistry, ty: ObjectType) -> bool {
        reg.get(self.class(ty), &self.key).is_some_and(changeable)
    }
}

impl std::fmt::Display for Column {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.sub {
            Some((t, Some(n))) => write!(f, "{}[{n}]:", t.code())?,
            Some((t, None)) => write!(f, "{}:", t.code())?,
            None => {}
        }
        f.write_str(&self.key)?;
        match &self.lang {
            Some(l) => write!(f, "@{}", l.0),
            None => Ok(()),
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
/// The function text as its component shows it, own or from its path or main function.
pub const INFO_FUNCTION_TEXT: &str = "info:function_text";
pub const INFO_SYMBOL: &str = "info:symbol";

/// The informational columns of `ty`, with their labels.
pub fn info_columns(ty: ObjectType) -> &'static [(&'static str, &'static str)] {
    match ty {
        ObjectType::Functions | ObjectType::Cables => &[
            (INFO_DT_FULL, "DT (full)"),
            (INFO_DEFINITION, "Function definition"),
            (INFO_POSITION, "Position"),
            (INFO_SYMBOL, "Symbol"),
            (INFO_FUNCTION_TEXT, "Function text (automatic)"),
        ],
        ObjectType::StructureBoxes => &[(INFO_DT_FULL, "DT (full)"), (INFO_POSITION, "Position")],
        ObjectType::PathFunctionTexts
        | ObjectType::PotentialDefinitions
        | ObjectType::PipelineDefinitions => &[(INFO_POSITION, "Position")],
        ObjectType::Pages => &[
            (INFO_PAGE_FULL, "Page name (full)"),
            (INFO_PAGE_TYPE, "Page type"),
        ],
        _ => &[],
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
    /// The spreadsheet program calculates the template's formulas when it opens the file.
    #[serde(default)]
    pub calculate: bool,
    /// The columns as [`Column::parse`] reads them, in output order.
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
            calculate: false,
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

/// The shipped schemes (PRJ-063: a default device scheme, one of parts and one of parts with
/// their function templates); `Default` is the functions one.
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
    let templates = |key: &str| format!("{}:{key}", SubType::FunctionTemplates.code());
    let part = [
        crate::parts::NUMBER_KEY,
        crate::parts::VARIANT_KEY,
        crate::parts::MANUFACTURER_KEY,
        "part.type_number",
    ];
    let shipped = [
        (
            "Pages",
            Scheme::new(
                ObjectType::Pages,
                &[INFO_PAGE_FULL, INFO_PAGE_TYPE, "page_description"],
            ),
        ),
        (
            "Cables",
            Scheme::new(
                ObjectType::Cables,
                &[
                    INFO_DT_FULL,
                    Block::Device.key(),
                    crate::function::FUNCTION_TEXT_KEY,
                    INFO_POSITION,
                ],
            ),
        ),
        (
            "Path function texts",
            Scheme::new(
                ObjectType::PathFunctionTexts,
                &[INFO_POSITION, crate::text::CONTENT_KEY],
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
        ("Parts", Scheme::new(ObjectType::Parts, &part)),
        (
            "Parts with function templates",
            Scheme {
                columns: part
                    .iter()
                    .map(|k| k.to_string())
                    .chain([
                        templates(crate::function_template::DEFINITION_KEY),
                        templates(crate::function_template::DESCRIPTION_KEY),
                        templates(crate::function_template::TECHNICAL_KEY),
                    ])
                    .collect(),
                ..Scheme::new(ObjectType::Parts, &[])
            },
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

/// A sub-object's row key (PRJ-063): `<sub type>/<type>/<sub id>/<id>`, then the same in
/// words a reader follows: `(<type>/<id>:<sub type>/<sub id>)`; no ids for a new one.
pub fn sub_key(sub: SubType, ty: ObjectType, ids: Option<(ObjectId, ObjectId)>) -> String {
    let (s, t) = (sub.code(), ty.code());
    match ids {
        Some((id, parent)) => format!("{s}/{t}/{id}/{parent} ({t}/{parent}:{s}/{id})"),
        None => format!("{s}/{t}/0/0 ({t}/0:{s}/0)"),
    }
}

/// The kind and id of the sub-object key `text`; a new sub-object has none.
pub fn parse_sub_key(text: &str) -> Option<(SubType, Option<ObjectId>)> {
    let key = text.trim().split(' ').next()?;
    let mut parts = key.split('/');
    let code: i64 = parts.next()?.parse().ok()?;
    let sub = SubType::ALL.iter().copied().find(|t| t.code() == code)?;
    let _type: i64 = parts.next()?.parse().ok()?;
    match parts.next()? {
        "0" => Some((sub, None)),
        id => Some((sub, Some(ObjectId(id.parse().ok()?)))),
    }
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

/// The first cell of the row naming the columns: what an import reads the columns by, so a
/// file needs no scheme to come back.
pub const KEYS_MARKER: &str = "#keys";
/// The second cell of that row when the second column holds the keys of sub-objects.
pub const SUB_KEYS_MARKER: &str = "#subkeys";

/// The columns of `scheme` as a file has them: with several `langs`, a multilingual text
/// once for each (PRJ-065, all languages).
pub fn columns(scheme: &Scheme, reg: &PropertyRegistry, langs: &[Lang]) -> Vec<Column> {
    let ty = scheme.object_type();
    scheme
        .columns
        .iter()
        .map(|c| Column::parse(c))
        .flat_map(|c| {
            let multilingual = c.lang.is_none()
                && reg
                    .get(c.class(ty), &c.key)
                    .is_some_and(|d| d.value_type == ValueType::MlText);
            if multilingual && langs.len() > 1 {
                langs
                    .iter()
                    .map(|l| Column {
                        lang: Some(l.clone()),
                        ..c.clone()
                    })
                    .collect()
            } else {
                vec![c]
            }
        })
        .collect()
}

/// The header of column `c` labelled `label` (PRJ-064); `tr` translates the type's name.
pub fn header(
    mode: HeaderMode,
    ty: ObjectType,
    c: &Column,
    label: &str,
    tr: &dyn Fn(&str) -> String,
) -> String {
    let lang = c
        .lang
        .as_ref()
        .map_or_else(String::new, |l| format!(" ({})", l.0));
    let sub = match c.sub {
        Some((t, Some(n))) => format!("{} [{n}] / ", tr(t.name())),
        Some((t, None)) => format!("{} / ", tr(t.name())),
        None => String::new(),
    };
    match mode {
        HeaderMode::None => String::new(),
        HeaderMode::Name => format!("{label}{lang}"),
        HeaderMode::Complete => format!("{} / {sub}{label}{lang}", tr(ty.name())),
    }
}

/// How an export words its cells.
pub struct Words<'a> {
    /// The language of texts whose column names none.
    pub lang: &'a Lang,
    /// A column's label.
    pub label: &'a dyn Fn(&Column) -> String,
    /// An informational column's text.
    pub info: &'a dyn Fn(&Object, &str) -> String,
    pub tr: &'a dyn Fn(&str) -> String,
}

/// The table of `objects` by `scheme` with `columns`: the row naming the columns, the
/// header row (unless the scheme has none), then a row per object, its key first, each
/// followed by the rows of its sub-objects.
pub fn export(
    doc: &Document,
    scheme: &Scheme,
    columns: &[Column],
    objects: &[ObjectId],
    w: &Words<'_>,
) -> Vec<Vec<String>> {
    let ty = scheme.object_type();
    let subs: Vec<SubType> = ty
        .subs()
        .iter()
        .copied()
        .filter(|t| columns.iter().any(|c| c.own_rows() == Some(*t)))
        .collect();
    let lead = |first: String, second: &str| {
        let mut row = vec![first];
        if !subs.is_empty() {
            row.push(second.to_string());
        }
        row
    };
    let mut names = lead(KEYS_MARKER.into(), SUB_KEYS_MARKER);
    names.extend(columns.iter().map(Column::to_string));
    let mut rows = vec![names];
    let mode = scheme.header_mode();
    if mode != HeaderMode::None {
        let key = |text: &str| {
            let none = Column::parse("");
            header(mode, ty, &none, &(w.tr)(text), w.tr)
        };
        let mut h = lead(key("Key"), &key("Sub-object key"));
        h.extend(
            columns
                .iter()
                .map(|c| header(mode, ty, c, &(w.label)(c), w.tr)),
        );
        rows.push(h);
    }
    let text = |o: &Object, c: &Column| {
        if c.is_info() {
            (w.info)(o, &c.key)
        } else {
            cell(o.get(&c.key), c.lang.as_ref().unwrap_or(w.lang))
        }
    };
    for o in objects
        .iter()
        .filter_map(|id| doc.get(*id))
        .filter(|o| ty.covers(o))
    {
        let mut row = lead(key(ty, Some(o.id)), "");
        row.extend(columns.iter().map(|c| {
            match c.sub {
                None => text(o, c),
                Some((t, Some(n))) => t
                    .rows()
                    .of(doc, o.id)
                    .get(n - 1)
                    .map_or_else(String::new, |s| text(s, c)),
                Some((_, None)) => String::new(),
            }
        }));
        rows.push(row);
        for t in &subs {
            for s in t.rows().of(doc, o.id) {
                let mut row = lead(String::new(), &sub_key(*t, ty, Some((s.id, o.id))));
                row.extend(columns.iter().map(|c| {
                    if c.own_rows() == Some(*t) {
                        text(s, c)
                    } else {
                        String::new()
                    }
                }));
                rows.push(row);
            }
        }
    }
    rows
}

crate::format::choice_enum!(
    /// How an import treats new and existing records (PRJ-065, AUTO-046 `IMPORTMODE`).
    ImportMode {
        AddOnly = 0 => "Add new records only",
        UpdateOnly = 1 => "Replace existing records only",
        Both = 2 => "Replace existing records and add new ones",
    }
);

/// A new record's cells by column: values its properties take, and every cell's text.
#[derive(Debug, Default)]
pub struct NewRecord {
    pub values: Vec<(String, Value)>,
    pub texts: BTreeMap<String, String>,
}

impl NewRecord {
    pub fn text(&self, column: &str) -> &str {
        self.texts.get(column).map_or("", String::as_str).trim()
    }
}

/// Makes a new record of an object type (the object and what comes with it), or says why
/// not. The document has the records made before it.
pub type Create<'a> = dyn Fn(&Document, &NewRecord) -> Result<(Object, Vec<Change>), String> + 'a;

/// How a file is read back.
pub struct Options<'a> {
    pub mode: ImportMode,
    /// Records are found by name, not by object id (PRJ-065).
    pub by_name: bool,
    /// The rows of the named import range, from 0, both included (PRJ-062).
    pub range: Option<(usize, usize)>,
    /// The language of texts whose column names none.
    pub lang: &'a Lang,
    pub create: &'a Create<'a>,
}

/// What an import found (PRJ-062): the changes, how many records changed, were created or
/// were present already, and the rows refused with why.
#[derive(Debug, Default)]
pub struct Import {
    pub changes: Vec<Change>,
    pub changed: usize,
    pub created: usize,
    pub present: usize,
    pub refused: Vec<String>,
}

/// Puts the cells of one row that differ from what the export would write into `o`;
/// whether any did.
fn take(
    reg: &PropertyRegistry,
    o: &mut Object,
    cells: &[(&Column, &str)],
    lang: &Lang,
) -> Result<bool, String> {
    let mut any = false;
    for (c, text) in cells {
        let Some(def) = reg.get(&o.class, &c.key).filter(|d| changeable(d)) else {
            continue;
        };
        let lang = c.lang.as_ref().unwrap_or(lang);
        if cell(o.get(&c.key), lang) == *text {
            continue;
        }
        let value = crate::props::parse_value(def, text, o.get(&c.key), lang)
            .map_err(|e| format!("{}: {e}", def.name))?;
        if o.get(&c.key) == value.as_ref() {
            continue;
        }
        any = true;
        match value {
            Some(v) => {
                o.props.insert_raw(&c.key, 0, v);
            }
            None => {
                o.props.remove(&c.key, 0);
            }
        }
    }
    Ok(any)
}

/// The changes making `old` into `new`, in the columns `cells` names.
fn difference(old: &Object, new: &Object, cells: &[(&Column, &str)]) -> Vec<Change> {
    let mut keys: Vec<&str> = cells.iter().map(|(c, _)| c.key.as_str()).collect();
    keys.sort_unstable();
    keys.dedup();
    keys.into_iter()
        .filter(|k| old.get(k) != new.get(k))
        .map(|k| Change::SetProp {
            id: old.id,
            key: k.to_string(),
            slot: 0,
            value: new.get(k).cloned(),
        })
        .collect()
}

/// Where the rows of an import belong while they are read.
enum Main {
    /// Its sub-objects are read too; with how many of each kind came.
    Taken(ObjectId, BTreeMap<i64, usize>),
    /// Refused, or left alone by the mode: its sub-objects with it.
    Skipped,
}

/// Reads `rows` back into `doc` (PRJ-062): each keyed row's changed columns as property
/// changes, rows keyed `<type>/0` as new records made by `create`, sub-objects below the
/// record they follow. The columns are those the file names, else the scheme's.
pub fn import(
    doc: &Document,
    reg: &PropertyRegistry,
    scheme: &Scheme,
    rows: &[Vec<String>],
    opts: &Options<'_>,
) -> Import {
    let ty = scheme.object_type();
    let named = rows
        .iter()
        .find(|r| r.first().is_some_and(|c| c == KEYS_MARKER));
    let with_subs = named.is_some_and(|r| r.get(1).is_some_and(|c| c == SUB_KEYS_MARKER));
    let lead = if with_subs { 2 } else { 1 };
    let columns: Vec<Column> = match named {
        Some(r) => r.iter().skip(lead).map(|c| Column::parse(c)).collect(),
        None => scheme.columns.iter().map(|c| Column::parse(c)).collect(),
    };
    // Each record is read into a copy: a row may name what an earlier one made.
    let mut doc = doc.clone();
    let mut out = Import::default();
    let mut main = Main::Skipped;
    for (n, row) in rows.iter().enumerate() {
        let line = n + 1;
        let first = row.first().map_or("", String::as_str);
        let sub = with_subs
            .then(|| row.get(1).and_then(|c| parse_sub_key(c)))
            .flatten();
        let (row_type, id) = match (parse_key(first), sub) {
            (Some(k), _) => k,
            (None, Some((kind, id))) => {
                if opts.range.is_some_and(|(a, b)| n < a || n > b) {
                    out.refused.push(outside(line));
                    continue;
                }
                let cells: Vec<(&Column, &str)> = columns
                    .iter()
                    .zip(row.iter().skip(lead).map(String::as_str))
                    .filter(|(c, _)| c.own_rows() == Some(kind))
                    .collect();
                match take_sub(&mut doc, reg, &mut main, (kind, id), &cells, opts) {
                    Ok(changes) => out.changes.extend(changes),
                    Err(e) => out.refused.push(format!("row {line}: {e}")),
                }
                continue;
            }
            // A header or an empty row.
            (None, None) => continue,
        };
        main = Main::Skipped;
        if opts.range.is_some_and(|(a, b)| n < a || n > b) {
            out.refused.push(outside(line));
            continue;
        }
        if row_type != ty {
            out.refused
                .push(format!("row {line}: {first} is not a row of {}", ty.name()));
            continue;
        }
        let all: Vec<(&Column, &str)> = columns
            .iter()
            .zip(row.iter().skip(lead).map(String::as_str))
            .collect();
        let own: Vec<(&Column, &str)> = all
            .iter()
            .copied()
            .filter(|(c, _)| c.sub.is_none())
            .collect();
        let existing = if opts.by_name {
            by_name(&doc, ty, &own)
        } else {
            id.and_then(|id| doc.get(id))
                .filter(|o| ty.covers(o))
                .map(|o| o.id)
        };
        // In a project an unknown id is an object deleted since; a parts database takes
        // the parts of another.
        if existing.is_none() && id.is_some() && !ty.in_parts() {
            out.refused
                .push(format!("row {line}: the project has no object {first}"));
            continue;
        }
        match (existing, opts.mode) {
            (Some(_), ImportMode::AddOnly) => out.present += 1,
            (None, ImportMode::UpdateOnly) => {}
            (Some(id), _) => match update(&mut doc, reg, id, &all, opts.lang) {
                Ok(changes) => {
                    out.changed += usize::from(!changes.is_empty());
                    out.changes.extend(changes);
                    main = Main::Taken(id, BTreeMap::new());
                }
                Err(e) => out.refused.push(format!("row {line}: {e}")),
            },
            (None, _) => match create(&mut doc, reg, ty, &own, opts) {
                Ok((id, changes)) => {
                    out.created += 1;
                    out.changes.extend(changes);
                    main = Main::Taken(id, BTreeMap::new());
                }
                Err(e) => out.refused.push(format!("row {line}: {e}")),
            },
        }
    }
    out
}

fn outside(line: usize) -> String {
    format!("row {line}: outside the named import range {IMPORT_RANGE} of the workbook")
}

/// The name of the workbook's range an import reads (PRJ-062, PRJ-063).
pub const IMPORT_RANGE: &str = "ImportRange";

/// The record of `ty` the cells name (PRJ-065: data from another system).
fn by_name(doc: &Document, ty: ObjectType, cells: &[(&Column, &str)]) -> Option<ObjectId> {
    let text = |key: &str| {
        cells
            .iter()
            .find(|(c, _)| c.key == key)
            .map_or("", |(_, t)| t.trim())
    };
    if ty == ObjectType::Parts {
        let find = crate::parts::find;
        return find(
            doc,
            text(crate::parts::NUMBER_KEY),
            text(crate::parts::VARIANT_KEY),
        )
        .map(|o| o.id);
    }
    let keys = ty.name_keys();
    if keys.iter().all(|k| text(k).is_empty()) {
        return None;
    }
    doc.of_class(ty.class())
        .find(|o| {
            keys.iter()
                .all(|k| o.text(k).trim().eq_ignore_ascii_case(text(k)))
        })
        .map(|o| o.id)
}

/// The changes of an existing record's row: its own properties and those of the sub-objects
/// its columns point at.
fn update(
    doc: &mut Document,
    reg: &PropertyRegistry,
    id: ObjectId,
    cells: &[(&Column, &str)],
    lang: &Lang,
) -> Result<Vec<Change>, String> {
    let mut targets: Vec<(ObjectId, Vec<(&Column, &str)>)> = vec![(
        id,
        cells
            .iter()
            .copied()
            .filter(|(c, _)| c.sub.is_none())
            .collect(),
    )];
    for cell in cells {
        let Some((t, Some(n))) = cell.0.sub else {
            continue;
        };
        let Some(sub) = t.rows().of(doc, id).get(n - 1).map(|o| o.id) else {
            if cell.1.trim().is_empty() {
                continue;
            }
            return Err(format!("it has no {} [{n}]", t.name()));
        };
        match targets.iter_mut().find(|(o, _)| *o == sub) {
            Some((_, cells)) => cells.push(*cell),
            None => targets.push((sub, vec![*cell])),
        }
    }
    let mut out = Vec::new();
    for (id, cells) in targets {
        let Some(old) = doc.get(id) else { continue };
        let mut new = old.clone();
        if take(reg, &mut new, &cells, lang)? {
            out.extend(difference(old, &new, &cells));
        }
    }
    crate::command::apply_raw(doc, out.clone());
    Ok(out)
}

fn create(
    doc: &mut Document,
    reg: &PropertyRegistry,
    ty: ObjectType,
    cells: &[(&Column, &str)],
    opts: &Options<'_>,
) -> Result<(ObjectId, Vec<Change>), String> {
    let mut o = Object::new(ty.class());
    take(reg, &mut o, cells, opts.lang)?;
    let record = NewRecord {
        values: o
            .props
            .iter()
            .map(|(k, _, v)| (k.to_string(), v.clone()))
            .collect(),
        texts: cells
            .iter()
            .map(|(c, t)| (c.key.clone(), t.to_string()))
            .collect(),
    };
    let (object, mut changes) = (opts.create)(doc, &record)?;
    let id = object.id;
    changes.insert(0, Change::Insert(object));
    crate::command::apply_raw(doc, changes.clone());
    Ok((id, changes))
}

/// The changes of a sub-object's row below the record `main`.
fn take_sub(
    doc: &mut Document,
    reg: &PropertyRegistry,
    main: &mut Main,
    (kind, id): (SubType, Option<ObjectId>),
    cells: &[(&Column, &str)],
    opts: &Options<'_>,
) -> Result<Vec<Change>, String> {
    let Main::Taken(parent, seen) = main else {
        return Ok(Vec::new());
    };
    let parent = *parent;
    let rows = kind.rows();
    let n = seen.entry(kind.code()).or_default();
    *n += 1;
    let list = rows.of(doc, parent);
    // By name the ids are another system's: the rows are the record's in their order.
    let existing = if opts.by_name {
        list.get(*n - 1).map(|o| o.id)
    } else {
        id.filter(|id| list.iter().any(|o| o.id == *id))
    };
    let changes = match existing.and_then(|id| doc.get(id)) {
        Some(old) => {
            let mut new = old.clone();
            take(reg, &mut new, cells, opts.lang)?;
            difference(old, &new, cells)
        }
        None => {
            if kind == SubType::FunctionTemplates {
                let key = crate::function_template::DEFINITION_KEY;
                let definition = cells
                    .iter()
                    .find(|(c, _)| c.key == key)
                    .map_or("", |(_, t)| t.trim());
                let (new, insert) = crate::function_template::add(doc, parent, definition)?;
                let Change::Insert(mut o) = insert else {
                    return Err(format!("{new} is no new function template"));
                };
                take(reg, &mut o, cells, opts.lang)?;
                vec![Change::Insert(o)]
            } else {
                let (_, insert) = rows.add(doc, parent, &[]);
                let Change::Insert(mut o) = insert else {
                    return Err(format!("no new row of {}", kind.name()));
                };
                take(reg, &mut o, cells, opts.lang)?;
                vec![Change::Insert(o)]
            }
        }
    };
    crate::command::apply_raw(doc, changes.clone());
    Ok(changes)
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
        assert_eq!(parse_key("99/0"), None, "a sub-object's type");
        let sub = SubType::FunctionTemplates;
        let text = sub_key(sub, ObjectType::Parts, Some((id, ObjectId::new())));
        assert_eq!(parse_sub_key(&text), Some((sub, Some(id))));
        assert_eq!(parse_sub_key("99/117/0/0"), Some((sub, None)));
    }

    #[test]
    fn columns_say_which_sub_object_and_language_they_show() {
        for text in [
            "page_description",
            "info:dt_full",
            "99:ft.definition",
            "99[4]:ft.definition",
            "page_description@de_DE",
            "99[4]:ft.definition@de_DE",
        ] {
            assert_eq!(Column::parse(text).to_string(), text);
        }
        let c = Column::parse("99[4]:k@de_DE");
        assert_eq!(c.sub, Some((SubType::FunctionTemplates, Some(4))));
        assert_eq!((c.key.as_str(), c.lang), ("k", Some(Lang::new("de_DE"))));
    }

    #[test]
    fn schemes_survive_their_values() {
        let s = Scheme::new(ObjectType::Pages, &["page_description"]);
        assert_eq!(Scheme::from_values(&s.to_values()), Some(s));
        let set = default_schemes();
        for name in [
            "Default",
            "Pages",
            "Cables",
            "Path function texts",
            "Connections",
            "Parts",
            "Parts with function templates",
        ] {
            assert!(
                set.get(name)
                    .and_then(|s| Scheme::from_values(&s.values))
                    .is_some(),
                "{name}"
            );
        }
    }

    #[test]
    fn a_complete_header_names_the_type_and_the_sub_object() {
        // PRJ-064 acceptance.
        let words = |t: &str| t.to_string();
        let shown =
            |ty, c: &str, label| header(HeaderMode::Complete, ty, &Column::parse(c), label, &words);
        assert_eq!(
            shown(ObjectType::Cables, INFO_DT_FULL, "DT (full)"),
            "Cables / DT (full)"
        );
        assert_eq!(
            shown(ObjectType::Parts, "99[2]:k@de_DE", "Definition"),
            "Parts / Function templates [2] / Definition (de_DE)"
        );
    }

    /// A part with the function templates `texts`, in a database.
    fn part(texts: &[&str]) -> (Document, ObjectId, ObjectId) {
        let mut doc = Document::default();
        let root = crate::parts::new_database("db");
        let db = root.id;
        doc.insert(root);
        let (part, c) = crate::parts::new_part(&doc, db, "A", "1").unwrap();
        crate::command::apply_raw(&mut doc, vec![c]);
        let definition = &crate::function_definitions::library()
            .definitions
            .iter()
            .find(|d| !d.general)
            .unwrap()
            .key;
        for t in texts {
            let (id, c) = crate::function_template::add(&doc, part, definition).unwrap();
            let text = Change::SetProp {
                id,
                key: crate::function_template::TECHNICAL_KEY.into(),
                slot: 0,
                value: Some(Value::Text(t.to_string())),
            };
            crate::command::apply_raw(&mut doc, vec![c, text]);
        }
        (doc, db, part)
    }

    fn table(doc: &Document, scheme: &Scheme, objects: &[ObjectId]) -> Vec<Vec<String>> {
        let reg = PropertyRegistry::standard();
        let lang = Lang::new("en_US");
        let words = Words {
            lang: &lang,
            label: &|c| c.key.clone(),
            info: &|_, _| String::new(),
            tr: &|t| t.to_string(),
        };
        let columns = columns(scheme, &reg, std::slice::from_ref(&lang));
        export(doc, scheme, &columns, objects, &words)
    }

    fn read(
        doc: &Document,
        scheme: &Scheme,
        rows: &[Vec<String>],
        range: Option<(usize, usize)>,
    ) -> Import {
        let options = Options {
            mode: ImportMode::Both,
            by_name: false,
            range,
            lang: &Lang::new("en_US"),
            create: &|_, _| Err("nothing is made here".into()),
        };
        import(doc, &PropertyRegistry::standard(), scheme, rows, &options)
    }

    #[test]
    fn sub_objects_follow_their_object_and_a_new_row_adds_one() {
        // PRJ-063: `99/117/0/0` below a part is a new function template of it.
        let (mut doc, _, part) = part(&["10 A", "16 A"]);
        let key = crate::function_template::TECHNICAL_KEY;
        let scheme = Scheme {
            columns: vec![
                format!("99:{}", crate::function_template::DEFINITION_KEY),
                format!("99:{key}"),
            ],
            ..Scheme::new(ObjectType::Parts, &[])
        };
        let mut rows = table(&doc, &scheme, &[part]);
        assert_eq!(rows.len(), 5, "names, header, the part, two templates");
        assert_eq!(rows[3][3], "10 A");
        rows[3][3] = "20 A".into();
        let mut copy = rows[4].clone();
        copy[1] = "99/117/0/0".into();
        copy[3] = "25 A".into();
        rows.push(copy);
        let out = read(&doc, &scheme, &rows, None);
        assert_eq!(out.refused, Vec::<String>::new());
        crate::command::apply_raw(&mut doc, out.changes);
        let texts: Vec<&str> = SubType::FunctionTemplates
            .rows()
            .of(&doc, part)
            .iter()
            .map(|o| o.text(key))
            .collect();
        assert_eq!(texts, ["20 A", "16 A", "25 A"]);
    }

    #[test]
    fn an_indexed_column_shows_one_sub_object_beside_its_object() {
        // PRJ-064: "function template [2]".
        let (mut doc, _, part) = part(&["10 A", "16 A"]);
        let key = crate::function_template::TECHNICAL_KEY;
        let scheme = Scheme {
            columns: vec![format!("99[2]:{key}"), format!("99[4]:{key}")],
            ..Scheme::new(ObjectType::Parts, &[])
        };
        let mut rows = table(&doc, &scheme, &[part]);
        assert_eq!(rows.len(), 3, "no rows of their own");
        assert_eq!(rows[2][1..], ["16 A", ""]);
        rows[2][1] = "20 A".into();
        let out = read(&doc, &scheme, &rows, None);
        assert_eq!((out.changed, out.refused.len()), (1, 0));
        crate::command::apply_raw(&mut doc, out.changes);
        assert_eq!(table(&doc, &scheme, &[part])[2][1], "20 A");
        rows[2][2] = "?".into();
        assert_eq!(read(&doc, &scheme, &rows, None).refused.len(), 1);
    }

    #[test]
    fn rows_outside_the_named_range_are_refused() {
        // PRJ-062: only the named import range is read.
        let (doc, _, part) = part(&[]);
        let scheme = Scheme::new(ObjectType::Parts, &["part.type_number"]);
        let mut rows = table(&doc, &scheme, &[part]);
        rows[2][1] = "T".into();
        assert_eq!(read(&doc, &scheme, &rows, Some((0, 2))).changed, 1);
        let out = read(&doc, &scheme, &rows, Some((0, 1)));
        assert_eq!((out.changed, out.refused.len()), (0, 1));
    }
}
