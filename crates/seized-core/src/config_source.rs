//! Data and media sources of the configurator (T11.25, ADR-0183; spec ECM-025, ECM-027,
//! ECF-028, ECA-062, ECF-039): data-source library objects whose rows formulas read through the
//! formula host, and images with image registers and their extensions.

use crate::command::Change;
use crate::config_component::{self as cc, Datum, MapKind};
use crate::config_model as cm;
use crate::object::{Document, Object, ObjectId};
use crate::value::Value;

pub const SOURCE_CLASS: &str = "config_data_source";
pub const KIND_KEY: &str = "config_data_source.kind";
/// A file source's file, relative to the model file or absolute.
pub const FILE_KEY: &str = "config_data_source.file";
pub const SEPARATOR_KEY: &str = "config_data_source.separator";
pub const COMMENT_CHAR_KEY: &str = "config_data_source.comment_char";
pub const URL_KEY: &str = "config_data_source.url";
pub const USER_KEY: &str = "config_data_source.user";
pub const TABLE_KEY: &str = "config_data_source.table";
/// The encoding of a CSV file (ECM-025), by its label; UTF-8 when empty. A byte order mark wins.
pub const ENCODING_KEY: &str = "config_data_source.encoding";
/// The Java drivers of a source reached through one (ADR-0183): the paths of their jar files,
/// separated by semicolons.
pub const DRIVER_KEY: &str = "config_data_source.driver";
/// The password, encrypted (`config_secret`).
pub const PASSWORD_KEY: &str = "config_data_source.password";
/// Convert column values to Integer, Real and Boolean (else all are text).
pub const CONVERT_KEY: &str = "config_data_source.convert";

pub const IMAGE_CLASS: &str = "config_image";
pub const IMAGE_FILE_KEY: &str = "config_image.file";
pub const REGISTER_CLASS: &str = "config_image_register";
/// A register extension names the register it extends (absolute name).
pub const EXTENSION_CLASS: &str = "config_register_extension";
pub const EXTENDS_KEY: &str = "config_register_extension.extends";
/// An assignment of a register or an extension: the class, its library image and optionally
/// its project image (absolute names of image objects).
pub const ASSIGNMENT_CLASS: &str = "config_image_assignment";
pub const FOR_KEY: &str = "config_image_assignment.class";
pub const LIBRARY_IMAGE_KEY: &str = "config_image_assignment.library_image";
pub const PROJECT_IMAGE_KEY: &str = "config_image_assignment.project_image";

/// What a data source is (ECM-025).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Csv,
    Sqlite,
    /// A database document of an office suite, with its embedded HSQLDB.
    Office,
    Postgres,
    SqlServer,
    /// Any database with a Java driver: Oracle, Java DB, MySQL…
    Java,
}

impl Kind {
    pub const ALL: [Kind; 6] = [
        Kind::Csv,
        Kind::Sqlite,
        Kind::Office,
        Kind::Postgres,
        Kind::SqlServer,
        Kind::Java,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Kind::Csv => "csv",
            Kind::Sqlite => "sqlite",
            Kind::Office => "office",
            Kind::Postgres => "postgres",
            Kind::SqlServer => "sqlserver",
            Kind::Java => "java",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Kind::Csv => "CSV file",
            Kind::Sqlite => "SQLite file",
            Kind::Office => "Office database document",
            Kind::Postgres => "PostgreSQL",
            Kind::SqlServer => "SQL Server",
            Kind::Java => "Java driver (Oracle, Java DB, others)",
        }
    }

    pub fn of(key: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|k| k.key() == key)
    }

    /// Whether the source is a file managed like a resource (ECM-026).
    pub fn is_file(self) -> bool {
        matches!(self, Kind::Csv | Kind::Sqlite | Kind::Office)
    }
}

/// A data source's settings with the environment's overrides applied (ECA-062).
#[derive(Clone, PartialEq, Eq)]
pub struct Source {
    pub name: String,
    pub kind: Kind,
    pub file: String,
    pub separator: char,
    pub comment: Option<char>,
    pub encoding: String,
    pub driver: String,
    pub url: String,
    pub user: String,
    /// From the environment, else decrypted from the model (ADR-0183).
    pub password: String,
    pub table: String,
    pub convert: bool,
}

impl std::fmt::Debug for Source {
    // The password stays out of logs and test output.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Source")
            .field("name", &self.name)
            .field("kind", &self.kind)
            .field("file", &self.file)
            .field("url", &self.url)
            .field("user", &self.user)
            .field("table", &self.table)
            .finish_non_exhaustive()
    }
}

/// The environment variable overriding `field` of source `name` (ECA-062):
/// `SEIZED_CONFIG_<NAME>_<FIELD>`, the absolute name's dots as `_`, in upper case.
pub fn override_name(name: &str, field: &str) -> String {
    format!(
        "SEIZED_CONFIG_{}_{}",
        name.replace('.', "_").to_uppercase(),
        field.to_uppercase()
    )
}

/// Whether environment variable `name` holds a password or the key to those in the models.
/// Windows does not tell cases apart.
pub fn is_secret(name: &str) -> bool {
    let n = name.trim().to_uppercase();
    n == crate::config_secret::KEY_VARIABLE
        || (n.starts_with("SEIZED_CONFIG_") && n.ends_with("_PASSWORD"))
}

/// New object `name` of `class` in library or unit `parent`, with `props`.
fn add(
    doc: &Document,
    parent: ObjectId,
    class: &str,
    name: &str,
    props: &[(&str, &str)],
) -> Result<(ObjectId, Change), String> {
    let p = doc
        .get(parent)
        .filter(|o| o.class == cm::ASSEMBLY_CLASS || o.class == cm::UNIT_CLASS)
        .ok_or("Data and media sources go into a library or a unit")?;
    if cm::assembly_of(doc, p.id).and_then(cm::kind) != Some(cm::AssemblyKind::Library) {
        return Err("Data and media sources are defined in libraries".into());
    }
    let name = name.trim();
    cm::check_name(name)?;
    if doc.children(parent).any(|o| cm::name(o) == name) {
        return Err(format!("There is a {name} here already"));
    }
    let mut o = Object::new(class);
    o.parent = Some(parent);
    o.props
        .insert_raw(cm::NAME_KEY, 0, Value::Text(name.into()));
    for (k, v) in props {
        o.props.insert_raw(k, 0, Value::Text((*v).into()));
    }
    Ok((o.id, Change::Insert(o)))
}

/// New data source `name` of `kind` in library or unit `parent` (ECM-025).
pub fn add_source(
    doc: &Document,
    parent: ObjectId,
    name: &str,
    kind: Kind,
) -> Result<(ObjectId, Change), String> {
    let mut props = vec![(KIND_KEY, kind.key())];
    if kind == Kind::Csv {
        props.extend([(SEPARATOR_KEY, ";"), (COMMENT_CHAR_KEY, "#")]);
    }
    add(doc, parent, SOURCE_CLASS, name, &props)
}

/// New image object `name` of `file` in library or unit `parent` (ECM-027).
pub fn add_image(
    doc: &Document,
    parent: ObjectId,
    name: &str,
    file: &str,
) -> Result<(ObjectId, Change), String> {
    add(
        doc,
        parent,
        IMAGE_CLASS,
        name,
        &[(IMAGE_FILE_KEY, file.trim())],
    )
}

/// New image register `name` in library or unit `parent`; with `extends`, an extension of the
/// register of that absolute name (ECM-027).
pub fn add_register(
    doc: &Document,
    parent: ObjectId,
    name: &str,
    extends: Option<&str>,
) -> Result<(ObjectId, Change), String> {
    match extends {
        None => add(doc, parent, REGISTER_CLASS, name, &[]),
        Some(r) => add(doc, parent, EXTENSION_CLASS, name, &[(EXTENDS_KEY, r)]),
    }
}

/// Whether `class` is one of the data and media sources.
pub fn is_source(class: &str) -> bool {
    [SOURCE_CLASS, IMAGE_CLASS, REGISTER_CLASS, EXTENSION_CLASS].contains(&class)
}

/// A row of an image register: the class, its library image and its project image, each by
/// absolute name; the project image may be empty.
pub type Assignment = [String; 3];

/// A data or media source as its editor holds it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Draft {
    pub name: String,
    /// Its text properties by key.
    pub texts: std::collections::BTreeMap<&'static str, String>,
    pub convert: bool,
    /// An image register's rows.
    pub assignments: Vec<Assignment>,
    /// A password typed, which replaces the stored one; an empty one removes it.
    pub password: Option<String>,
}

impl Draft {
    pub fn text(&self, key: &str) -> &str {
        self.texts.get(key).map_or("", String::as_str)
    }

    pub fn kind(&self) -> Option<Kind> {
        Kind::of(self.text(KIND_KEY))
    }
}

/// The text properties of a source of class `class` its editor shows.
fn texts_of(class: &str) -> &'static [&'static str] {
    match class {
        SOURCE_CLASS => &[
            KIND_KEY,
            FILE_KEY,
            SEPARATOR_KEY,
            COMMENT_CHAR_KEY,
            ENCODING_KEY,
            DRIVER_KEY,
            URL_KEY,
            USER_KEY,
            TABLE_KEY,
        ],
        IMAGE_CLASS => &[IMAGE_FILE_KEY],
        EXTENSION_CLASS => &[EXTENDS_KEY],
        _ => &[],
    }
}

/// What the editor of data or media source `id` starts from.
pub fn draft(doc: &Document, id: ObjectId) -> Option<Draft> {
    let o = doc.get(id).filter(|o| is_source(&o.class))?;
    Some(Draft {
        name: cm::name(o).to_string(),
        texts: texts_of(&o.class)
            .iter()
            .map(|k| (*k, o.text(k).to_string()))
            .collect(),
        convert: o.get(CONVERT_KEY).and_then(Value::as_bool) == Some(true),
        assignments: doc
            .children(id)
            .filter(|a| a.class == ASSIGNMENT_CLASS)
            .map(|a| [FOR_KEY, LIBRARY_IMAGE_KEY, PROJECT_IMAGE_KEY].map(|k| a.text(k).to_string()))
            .collect(),
        password: None,
    })
}

/// The changes giving source `id` what `d` holds; a password typed is encrypted with `key`.
/// Refused when it names something that is not there.
pub fn set_draft(
    doc: &Document,
    id: ObjectId,
    d: &Draft,
    key: Option<&str>,
) -> Result<Vec<Change>, String> {
    let old = draft(doc, id).ok_or("No such data or media source")?;
    let named = |class: &str, name: &str, what: &str| {
        doc.of_class(class)
            .any(|o| cm::absolute_name(doc, o.id) == name)
            .then_some(())
            .ok_or_else(|| format!("There is no {what} {name}"))
    };
    let mut out = Vec::new();
    if d.name.trim() != old.name {
        out.extend(cc::rename(doc, id, &d.name)?);
    }
    if let Some(r) = d.texts.get(EXTENDS_KEY) {
        named(REGISTER_CLASS, r.trim(), "image register")?;
    }
    if let Some(e) = d.texts.get(ENCODING_KEY).filter(|e| !e.trim().is_empty()) {
        encoding(e)?;
    }
    for (k, v) in &d.texts {
        if old.texts.get(k) != Some(v) {
            // A tab or a blank is a separator, and no blank around one.
            let v = if *k == SEPARATOR_KEY { v } else { v.trim() };
            out.push(Change::set(id, k, Value::Text(v.into())));
        }
    }
    if d.convert != old.convert {
        out.push(Change::set(id, CONVERT_KEY, Value::Bool(d.convert)));
    }
    if let Some(p) = &d.password {
        let key = key.ok_or("There is no key to encrypt the password with")?;
        let sealed = crate::config_secret::seal(key, p)?;
        out.push(Change::set(id, PASSWORD_KEY, Value::Text(sealed)));
    }
    if d.assignments != old.assignments {
        let mut seen = std::collections::BTreeSet::new();
        for [class, library, project] in &d.assignments {
            if cc::class_named(doc, class).is_none() && !cc::is_system_type(class) {
                return Err(format!("There is no class {class}"));
            }
            if !seen.insert(class) {
                return Err(format!("{class} has two images"));
            }
            named(IMAGE_CLASS, library, "image")?;
            if !project.is_empty() {
                named(IMAGE_CLASS, project, "image")?;
            }
        }
        // The table is written anew: nothing refers to a row.
        out.extend(
            doc.children(id)
                .filter(|o| o.class == ASSIGNMENT_CLASS)
                .map(|o| Change::Remove(o.id)),
        );
        for row in &d.assignments {
            let mut o = Object::new(ASSIGNMENT_CLASS);
            o.parent = Some(id);
            for (k, v) in [FOR_KEY, LIBRARY_IMAGE_KEY, PROJECT_IMAGE_KEY]
                .into_iter()
                .zip(row)
            {
                o.props.insert_raw(k, 0, Value::Text(v.clone()));
            }
            out.push(Change::Insert(o));
        }
    }
    Ok(out)
}

/// The encoding of label `label`, UTF-8 for none.
fn encoding(label: &str) -> Result<&'static encoding_rs::Encoding, String> {
    match label.trim() {
        "" => Ok(encoding_rs::UTF_8),
        l => encoding_rs::Encoding::for_label(l.as_bytes())
            .ok_or_else(|| format!("{l} is no known encoding")),
    }
}

/// The bytes of a CSV file as text, in the encoding of label `label` unless a byte order mark
/// says otherwise (ECM-025). Bytes the encoding does not know are an error, not question marks.
pub fn decode(bytes: &[u8], label: &str) -> Result<String, String> {
    let (text, used, wrong) = encoding(label)?.decode(bytes);
    if wrong {
        return Err(format!(
            "The file is not in {}: set its encoding",
            used.name()
        ));
    }
    Ok(text.into_owned())
}

/// Data source `id`'s settings, overridden from the environment by `env` (ECA-062).
pub fn source(
    doc: &Document,
    id: ObjectId,
    env: &dyn Fn(&str) -> Option<String>,
) -> Result<Source, String> {
    use crate::config_secret as secret;
    let o = doc
        .get(id)
        .filter(|o| o.class == SOURCE_CLASS)
        .ok_or("No such data source")?;
    let name = cm::absolute_name(doc, id);
    let kind = Kind::of(o.text(KIND_KEY)).ok_or_else(|| format!("{name} has no kind"))?;
    let over = |field: &str, stored: &str| {
        env(&override_name(&name, field)).unwrap_or_else(|| stored.to_string())
    };
    let password = match env(&override_name(&name, "PASSWORD")) {
        Some(p) => p,
        None => secret::open(env(secret::KEY_VARIABLE).as_deref(), o.text(PASSWORD_KEY))
            .map_err(|e| format!("{name}: {e}"))?,
    };
    Ok(Source {
        kind,
        file: o.text(FILE_KEY).to_string(),
        separator: o.text(SEPARATOR_KEY).chars().next().unwrap_or(';'),
        comment: o.text(COMMENT_CHAR_KEY).chars().next(),
        encoding: o.text(ENCODING_KEY).to_string(),
        driver: o.text(DRIVER_KEY).to_string(),
        url: over("URL", o.text(URL_KEY)),
        user: over("USER", o.text(USER_KEY)),
        password,
        table: over("TABLE", o.text(TABLE_KEY)),
        convert: o.get(CONVERT_KEY).and_then(Value::as_bool) == Some(true),
        name,
    })
}

/// What a formula asks a data source (ECF-028).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Request {
    /// The rows of a table (the default one when none).
    Content(Option<String>),
    /// The rows of a query.
    Perform(String),
    /// Whether a connection can be made.
    Available,
}

/// A table of text values (none for SQL NULL), as a source answers.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Table {
    pub columns: Vec<String>,
    pub rows: Vec<Vec<Option<String>>>,
}

/// A CSV text as a table (ECM-025): the first line that is not a comment is the header.
pub fn parse_csv(text: &str, separator: char, comment: Option<char>) -> Result<Table, String> {
    let mut lines = text
        .lines()
        .map(|l| l.trim_end_matches('\r'))
        .filter(|l| !l.trim().is_empty())
        .filter(|l| comment.is_none_or(|c| !l.trim_start().starts_with(c)));
    let split = |l: &str| -> Vec<String> {
        let mut out = Vec::new();
        let mut cur = String::new();
        let mut quoted = false;
        let mut chars = l.chars().peekable();
        while let Some(c) = chars.next() {
            match c {
                '"' if quoted && chars.peek() == Some(&'"') => {
                    chars.next();
                    cur.push('"');
                }
                '"' if cur.is_empty() || quoted => quoted = !quoted,
                c if c == separator && !quoted => out.push(std::mem::take(&mut cur)),
                c => cur.push(c),
            }
        }
        out.push(cur);
        out.into_iter().map(|f| f.trim().to_string()).collect()
    };
    let columns = split(lines.next().ok_or("The file has no header line")?);
    let rows = lines
        .map(|l| {
            let mut v: Vec<Option<String>> = split(l).into_iter().map(Some).collect();
            v.resize(columns.len(), None);
            v
        })
        .collect();
    Ok(Table { columns, rows })
}

/// A text value, converted to Integer, Real or Boolean when the source asks (ECM-025).
fn cell(v: &Option<String>, convert: bool) -> Datum {
    let Some(s) = v else { return Datum::Null };
    if convert {
        let t = s.trim();
        if let Ok(i) = t.parse::<i32>() {
            return Datum::Int(i);
        }
        if let Ok(r) = t.parse::<f64>() {
            return Datum::Real(r);
        }
        match t.to_ascii_lowercase().as_str() {
            "true" => return Datum::Bool(true),
            "false" => return Datum::Bool(false),
            _ => {}
        }
    }
    Datum::Str(s.clone())
}

/// A table's rows as ordered maps from column to value (ADR-0183).
pub fn rows(t: &Table, convert: bool) -> Datum {
    Datum::List(
        t.rows
            .iter()
            .map(|r| {
                Datum::Map(
                    MapKind::OrderedMap,
                    t.columns
                        .iter()
                        .zip(r)
                        .map(|(c, v)| (Datum::Str(c.clone()), cell(v, convert)))
                        .collect(),
                )
            })
            .collect(),
    )
}

/// The images of an image register for class `class`, searched in the register's extensions
/// visible from `context` first, then in the register, walking up the superclasses (ECM-027):
/// the library image and the project image (the library one when none is set).
pub fn register_image(
    doc: &Document,
    register: ObjectId,
    context: ObjectId,
    class: &Object,
) -> Option<(String, String)> {
    let reg_name = cm::absolute_name(doc, register);
    let mut tables: Vec<ObjectId> = doc
        .of_class(EXTENSION_CLASS)
        .filter(|e| e.text(EXTENDS_KEY) == reg_name && cm::visible(doc, context, e.id))
        .map(|e| e.id)
        .collect();
    // Of several extensions the one of the context's own library comes first, then in the order
    // the context's library or project imports theirs, then those reached through others.
    let home = cm::assembly_of(doc, context);
    let imports = home.map(cm::imports).unwrap_or_default();
    tables.sort_by_key(|e| {
        let library = cm::assembly_of(doc, *e);
        let rank = if library.map(|l| l.id) == home.map(|h| h.id) {
            0
        } else {
            let at = library.and_then(|l| imports.iter().position(|i| i == cm::name(l)));
            at.map_or(usize::MAX, |k| k + 1)
        };
        (rank, cm::absolute_name(doc, *e))
    });
    tables.push(register);
    for c in cc::ancestors(doc, class) {
        let abs = cm::absolute_name(doc, c.id);
        for t in &tables {
            if let Some(a) = doc
                .children(*t)
                .find(|a| a.class == ASSIGNMENT_CLASS && a.text(FOR_KEY) == abs)
            {
                let lib = a.text(LIBRARY_IMAGE_KEY).to_string();
                let project = match a.text(PROJECT_IMAGE_KEY) {
                    "" => lib.clone(),
                    p => p.to_string(),
                };
                return Some((lib, project));
            }
        }
    }
    None
}

/// The key of an image value's image (ECF-039): an ordered map holding the image's absolute
/// name and its transformations.
pub const IMAGE_VALUE: &str = "@image";

/// An image value of image object `name`, untransformed (ECF-039).
pub fn image_value(name: &str) -> Datum {
    Datum::Map(
        MapKind::OrderedMap,
        vec![
            (Datum::Str(IMAGE_VALUE.into()), Datum::Str(name.into())),
            (Datum::Str("rotation".into()), Datum::Int(0)),
            (Datum::Str("scale".into()), Datum::Real(1.0)),
            (Datum::Str("flipH".into()), Datum::Bool(false)),
            (Datum::Str("flipV".into()), Datum::Bool(false)),
            (Datum::Str("disabled".into()), Datum::Bool(false)),
        ],
    )
}

/// Whether `d` is an image value.
pub fn is_image(d: &Datum) -> bool {
    matches!(d, Datum::Map(MapKind::OrderedMap, m) if m.first().is_some_and(|(k, _)| *k == Datum::Str(IMAGE_VALUE.into())))
}

/// Transformation `m` of image value `d` (ECF-039); none when `m` is no transformation.
pub fn transform(d: &Datum, m: &str, args: &[Datum]) -> Result<Option<Datum>, String> {
    let Datum::Map(k, entries) = d else {
        return Ok(None);
    };
    let mut e = entries.clone();
    let mut set = |key: &str, f: &dyn Fn(&Datum) -> Datum| {
        if let Some((_, v)) = e.iter_mut().find(|(x, _)| *x == Datum::Str(key.into())) {
            *v = f(v);
        }
    };
    let turn = |deg: i32| {
        move |v: &Datum| match v {
            Datum::Int(r) => Datum::Int((r + deg).rem_euclid(360)),
            other => other.clone(),
        }
    };
    match (m, args) {
        ("rotate90", []) => set("rotation", &turn(90)),
        ("rotate180", []) => set("rotation", &turn(180)),
        ("rotate270", []) => set("rotation", &turn(270)),
        ("scale", [f @ (Datum::Int(_) | Datum::Real(_))]) => {
            let by = match f {
                Datum::Int(i) => f64::from(*i),
                Datum::Real(r) => *r,
                _ => unreachable!("matched"),
            };
            set("scale", &move |v: &Datum| match v {
                Datum::Real(s) => Datum::Real(s * by),
                other => other.clone(),
            });
        }
        ("flipH" | "flipV", []) => set(m, &|v: &Datum| match v {
            Datum::Bool(b) => Datum::Bool(!b),
            other => other.clone(),
        }),
        ("disable" | "disabledimage" | "disabledImage", []) => {
            set("disabled", &|_: &Datum| Datum::Bool(true))
        }
        _ => return Ok(None),
    }
    Ok(Some(Datum::Map(*k, e)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csv_files_become_rows_by_column() {
        let t = parse_csv(
            "# customers\nName;Customer\nP1;ACME\n\"P;2\";\"Big \"\"B\"\"\"\n",
            ';',
            Some('#'),
        )
        .unwrap();
        assert_eq!(t.columns, ["Name", "Customer"]);
        assert_eq!(t.rows[1], [Some("P;2".into()), Some("Big \"B\"".into())]);
        let Datum::List(r) = rows(&t, false) else {
            panic!()
        };
        assert_eq!(
            r[0],
            Datum::Map(
                MapKind::OrderedMap,
                vec![
                    (Datum::Str("Name".into()), Datum::Str("P1".into())),
                    (Datum::Str("Customer".into()), Datum::Str("ACME".into())),
                ]
            )
        );
        let n = parse_csv("A,B\n1,2.5\n", ',', None).unwrap();
        let Datum::List(r) = rows(&n, true) else {
            panic!()
        };
        assert!(
            matches!(&r[0], Datum::Map(_, m) if m[0].1 == Datum::Int(1) && m[1].1 == Datum::Real(2.5))
        );
        assert_eq!(
            override_name("L.Data.Customers", "url"),
            "SEIZED_CONFIG_L_DATA_CUSTOMERS_URL"
        );
    }

    fn model() -> (Document, ObjectId) {
        use crate::command::apply_raw;
        let mut doc = Document::new();
        doc.insert(cm::new_model());
        let (lib, cs) =
            cm::add_assembly(&doc, cm::AssemblyKind::Library, "L", &["Base".into()]).unwrap();
        apply_raw(&mut doc, cs);
        (doc, lib)
    }

    #[test]
    fn a_csv_source_is_read_from_a_formula() {
        // ECF-028 AC: given P1,ACME, content().select(x|x.Name='P1').Customer.first is ACME.
        use crate::command::apply_raw;
        let (mut doc, lib) = model();
        let dir = std::env::temp_dir().join(format!("seized-csv-{}", ObjectId::new()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("customers.csv");
        std::fs::write(&file, "Name,Customer\nP1,ACME\nP2,Other\n").unwrap();
        let (src, c) = add_source(&doc, lib, "Customers", Kind::Csv).unwrap();
        apply_raw(&mut doc, vec![c]);
        apply_raw(
            &mut doc,
            vec![
                Change::set(src, FILE_KEY, Value::Text(file.display().to_string())),
                Change::set(src, SEPARATOR_KEY, Value::Text(",".into())),
            ],
        );
        let on = |f: &str| match crate::config_formula::evaluate(&doc, src, f) {
            Ok(d) => crate::config_formula::render(&doc, &d),
            Err(e) => format!("error: {e}"),
        };
        assert_eq!(
            on("=type('L.Customers').content().select(x|x.Name='P1').Customer.first"),
            "ACME"
        );
        assert_eq!(on("=type('L.Customers').content().size"), "2");
        assert_eq!(
            on("=type('L.Customers').content().first.property('Customer')"),
            "ACME"
        );
        assert_eq!(
            on("=type('L.Customers').content().first.propertyNames"),
            "[Name, Customer]"
        );
        assert_eq!(on("=type('L.Customers').isAvailable()"), "true");
        assert!(on("=type('L.Customers').perform('SELECT 1')").starts_with("error"));
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(on("=type('L.Customers').isAvailable()"), "false");
    }

    #[test]
    fn an_extension_overrides_the_register_image() {
        // ECM-027 AC: an extension's image for class X wins over the register's.
        use crate::command::apply_raw;
        let (mut doc, lib) = model();
        let (x, c) = cc::add_class(&doc, lib, "X", cc::MECHATRONIC, &[]).unwrap();
        apply_raw(&mut doc, vec![c]);
        let (y, c) = cc::add_class(&doc, lib, "Y", "L.X", &[]).unwrap();
        apply_raw(&mut doc, vec![c]);
        let object = |doc: &mut Document, class: &str, name: &str, props: &[(&str, &str)]| {
            let mut o = Object::new(class);
            o.parent = Some(lib);
            o.props
                .insert_raw(cm::NAME_KEY, 0, Value::Text(name.into()));
            for (k, v) in props {
                o.props.insert_raw(k, 0, Value::Text((*v).into()));
            }
            let id = o.id;
            apply_raw(doc, vec![Change::Insert(o)]);
            id
        };
        object(
            &mut doc,
            IMAGE_CLASS,
            "Plain",
            &[(IMAGE_FILE_KEY, "plain.png")],
        );
        object(
            &mut doc,
            IMAGE_CLASS,
            "Special",
            &[(IMAGE_FILE_KEY, "special.png")],
        );
        let reg = object(&mut doc, REGISTER_CLASS, "Icons", &[]);
        let ext = object(
            &mut doc,
            EXTENSION_CLASS,
            "MoreIcons",
            &[(EXTENDS_KEY, "L.Icons")],
        );
        let assign = |doc: &mut Document, table: ObjectId, image: &str| {
            let mut a = Object::new(ASSIGNMENT_CLASS);
            a.parent = Some(table);
            a.props.insert_raw(FOR_KEY, 0, Value::Text("L.X".into()));
            a.props
                .insert_raw(LIBRARY_IMAGE_KEY, 0, Value::Text(image.into()));
            apply_raw(doc, vec![Change::Insert(a)]);
        };
        assign(&mut doc, reg, "L.Plain");
        let lookup = |doc: &Document, key: ObjectId| -> Option<String> {
            register_image(doc, reg, key, doc.get(key).unwrap()).map(|(l, _)| l)
        };
        assert_eq!(lookup(&doc, x).as_deref(), Some("L.Plain"));
        assert_eq!(
            lookup(&doc, y).as_deref(),
            Some("L.Plain"),
            "found through the superclass"
        );
        assign(&mut doc, ext, "L.Special");
        assert_eq!(lookup(&doc, x).as_deref(), Some("L.Special"));
        let shown = crate::config_formula::render(
            &doc,
            &crate::config_formula::evaluate(
                &doc,
                x,
                "=type('L.Icons').image(type('L.X')).rotate90.scale(2)",
            )
            .unwrap(),
        );
        assert_eq!(
            shown,
            "[@image»L.Special||rotation»90||scale»2.0||flipH»false||flipV»false||disabled»false]"
        );
    }

    #[test]
    fn images_transform_in_a_chain() {
        // ECF-039 AC: rotate90.scale(2) is rotated clockwise and doubled.
        let d = image_value("L.Logo");
        let r = transform(&d, "rotate90", &[]).unwrap().unwrap();
        let s = transform(&r, "scale", &[Datum::Int(2)]).unwrap().unwrap();
        let Datum::Map(_, m) = &s else { panic!() };
        assert_eq!(m[1].1, Datum::Int(90));
        assert_eq!(m[2].1, Datum::Real(2.0));
        assert!(is_image(&s));
        assert!(transform(&s, "nothing", &[]).unwrap().is_none());
        let full = ["rotate270", "rotate180", "rotate180"]
            .iter()
            .fold(s, |d, m| transform(&d, m, &[]).unwrap().unwrap());
        let Datum::Map(_, m) = &full else { panic!() };
        assert_eq!(
            m[1].1,
            Datum::Int(0),
            "90 + 270 + 180 + 180 is two full turns"
        );
    }
}
