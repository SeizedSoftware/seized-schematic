//! Tabular and XML imports (T11.30, ADR-0179; spec ECF-049 to ECF-052, ECM-006, ECM-007,
//! ECT-033): CSV and workbooks read into sheets of text cells and written as the neutral XML
//! table, XSLT run by an external processor, the spreadsheet schema (mapping) file and the
//! built-in schemes turned natively into an IMX fragment, and JSON turned into a value.

use std::collections::BTreeMap;
use std::path::Path;

use seized_core::config_component::{Datum, MapKind};

/// The sheet name of a CSV file in the neutral table (ECM-007).
pub const CSV_SHEET: &str = "Table1";

/// One worksheet: its name and its rows of cells, missing cells empty.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sheet {
    pub name: String,
    pub rows: Vec<Vec<String>>,
}

/// The rows of CSV text `text` separated by `sep` (ECF-052): a cell in double quotes may
/// hold the separator and doubled quotes; an empty line is an empty row.
pub fn read_csv(text: &str, sep: char) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    for line in text.lines() {
        let mut cells = Vec::new();
        let mut cell = String::new();
        let mut quoted = false;
        let mut chars = line.chars().peekable();
        while let Some(c) = chars.next() {
            match c {
                '"' if quoted && chars.peek() == Some(&'"') => {
                    cell.push('"');
                    chars.next();
                }
                '"' if quoted => quoted = false,
                '"' if cell.is_empty() => quoted = true,
                c if c == sep && !quoted => cells.push(std::mem::take(&mut cell)),
                c => cell.push(c),
            }
        }
        cells.push(cell);
        rows.push(cells);
    }
    rows
}

/// Where the header block of a table for a built-in scheme ends (ECT-033, ECF-053).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Header {
    /// There is none: every row is data.
    #[default]
    None,
    /// The header is this many rows.
    Rows(usize),
    /// The header ends with the first row that has a cell reading this.
    Until(String),
}

impl Header {
    /// The header `text` names: nothing (or 0) for none, a number of rows, else the end marker.
    pub fn parse(text: &str) -> Header {
        match (text.trim(), text.trim().parse()) {
            ("", _) | (_, Ok(0)) => Header::None,
            (_, Ok(n)) => Header::Rows(n),
            (marker, Err(_)) => Header::Until(marker.to_string()),
        }
    }

    /// The rows of `rows` below the header.
    pub fn skip<'r>(&self, rows: &'r [Vec<String>]) -> Result<&'r [Vec<String>], String> {
        match self {
            Header::None => Ok(rows),
            Header::Rows(n) => Ok(rows.get(*n..).unwrap_or_default()),
            Header::Until(marker) => rows
                .iter()
                .position(|r| r.iter().any(|c| c.trim() == marker))
                .map(|k| &rows[k + 1..])
                .ok_or_else(|| format!("No row has a cell reading {marker}, the header's end")),
        }
    }
}

/// The sheets of a binary Excel workbook (`.xls`), their cells as the text a formula would
/// make of them: whole numbers without a decimal point, dates as Excel's day numbers, as the
/// reader of `.xlsx` files gives them.
fn read_xls(bytes: Vec<u8>) -> Result<Vec<Sheet>, String> {
    use calamine::{Data, Reader};
    let mut book = calamine::Xls::new(std::io::Cursor::new(bytes)).map_err(|e| e.to_string())?;
    let text = |c: &Data| match c {
        Data::Empty => String::new(),
        Data::DateTime(d) => d.as_f64().to_string(),
        other => other.to_string(),
    };
    Ok(book
        .worksheets()
        .into_iter()
        .map(|(name, range)| {
            // A range begins at its first cell that holds something; rows and columns count
            // from the sheet's.
            let (top, left) = range.start().unwrap_or_default();
            let mut rows = vec![Vec::new(); top as usize];
            rows.extend(range.rows().map(|r| {
                let mut cells = vec![String::new(); left as usize];
                cells.extend(r.iter().map(text));
                cells
            }));
            Sheet { name, rows }
        })
        .collect())
}

/// The sheets of tabular file `path` (ECM-006): CSV (`.csv`, `.txt`) as one sheet, xls, xlsx
/// and xlsm workbooks sheet by sheet.
pub fn read_table(path: &Path, sep: char) -> Result<Vec<Sheet>, String> {
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let bytes = || std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()));
    match ext.as_str() {
        "xls" => read_xls(bytes()?).map_err(|e| format!("{}: {e}", path.display())),
        "xlsx" | "xlsm" => crate::list_file::read_xlsx_sheets(&bytes()?)
            .map(|v| {
                v.into_iter()
                    .map(|(name, rows)| Sheet { name, rows })
                    .collect()
            })
            .map_err(|e| format!("{}: {e}", path.display())),
        _ => {
            let b = bytes()?;
            let text = String::from_utf8(b)
                .map_err(|_| format!("{}: the file is not UTF-8 text", path.display()))?;
            Ok(vec![Sheet {
                name: CSV_SHEET.into(),
                rows: read_csv(&text, sep),
            }])
        }
    }
}

fn escape(s: &str) -> String {
    crate::list_file::xml_escape(s)
}

/// The neutral XML table (ECF-052): `<xmlTable>`, a `<row number>` per row and a
/// `<col number>` per cell, numbered from 1; a workbook's sheets in `<sheet name>`.
pub fn xml_table(sheets: &[Sheet], workbook: bool) -> String {
    let mut out = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<xmlTable>\n");
    for s in sheets {
        if workbook {
            out.push_str(&format!("<sheet name=\"{}\">\n", escape(&s.name)));
        }
        for (r, row) in s.rows.iter().enumerate() {
            out.push_str(&format!("<row number=\"{}\">", r + 1));
            for (c, cell) in row.iter().enumerate() {
                out.push_str(&format!("<col number=\"{}\">{}</col>", c + 1, escape(cell)));
            }
            out.push_str("</row>\n");
        }
        if workbook {
            out.push_str("</sheet>\n");
        }
    }
    out.push_str("</xmlTable>\n");
    out
}

/// XML `input` transformed by stylesheet `stylesheet` with external processor `processor`
/// (ADR-0179: `xsltproc` unless the settings name another), called as
/// `processor <stylesheet> <input file>`; its output. Input with a document type is refused:
/// `xsltproc` resolves the entities it declares, so a file from outside could pull any file
/// of this computer into the import.
pub fn xslt(processor: &str, stylesheet: &Path, input: &str) -> Result<String, String> {
    let processor = if processor.trim().is_empty() {
        "xsltproc"
    } else {
        processor.trim()
    };
    roxmltree::Document::parse(input).map_err(|e| format!("The XML does not read: {e}"))?;
    let dir = std::env::temp_dir().join(format!("seized-xslt-{}", std::process::id()));
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let file = dir.join(format!(
        "input-{}.xml",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos())
    ));
    std::fs::write(&file, input).map_err(|e| format!("{}: {e}", file.display()))?;
    let out = std::process::Command::new(processor)
        .arg(stylesheet)
        .arg(&file)
        .output();
    let _ = std::fs::remove_file(&file);
    let out = out.map_err(|e| {
        format!("The XSLT processor {processor} could not be started ({e}); install it or name another in the preferences")
    })?;
    if !out.status.success() {
        return Err(format!(
            "{processor} {}: {}",
            stylesheet.display(),
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    String::from_utf8(out.stdout).map_err(|_| format!("{processor} wrote no UTF-8 text"))
}

/// A built-in scheme for two- or three-column tables (ECM-007, ECT-033).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BuiltIn {
    /// Every row into map parameter `parameter`: first column key, second value, as text.
    KeyValue { parameter: String },
    /// First column a parameter's name, second its value as a text formula (`='1'`).
    Parameter,
    /// As `Parameter`, the third column the value's type (String, Boolean, Integer, Double).
    Typed,
}

/// The IMX fragment of built-in scheme `scheme` over `rows`: rows with an empty first cell
/// are left out.
pub fn built_in(scheme: &BuiltIn, rows: &[Vec<String>]) -> String {
    let cell = |r: &[String], k: usize| r.get(k).cloned().unwrap_or_default();
    let rows = rows.iter().filter(|r| !cell(r, 0).trim().is_empty());
    match scheme {
        BuiltIn::KeyValue { parameter } => {
            let puts: String = rows
                .map(|r| {
                    format!(
                        "<put key=\"{}\" value=\"{}\"/>",
                        escape(cell(r, 0).trim()),
                        escape(&cell(r, 1))
                    )
                })
                .collect();
            format!(
                "<fragment><parameter name=\"{}\"><value><hashMap>{puts}</hashMap></value></parameter></fragment>",
                escape(parameter)
            )
        }
        BuiltIn::Parameter => {
            let ps: String = rows
                .map(|r| {
                    // ECM-007: the value as a text formula, apostrophes doubled.
                    let f = format!("='{}'", cell(r, 1).replace('\'', "''"));
                    format!(
                        "<parameter name=\"{}\" type=\"Formula\" value=\"{}\"/>",
                        escape(cell(r, 0).trim()),
                        escape(&f)
                    )
                })
                .collect();
            format!("<fragment>{ps}</fragment>")
        }
        BuiltIn::Typed => {
            let ps: String = rows
                .map(|r| {
                    let ty = match cell(r, 2).trim() {
                        "" => "String".to_string(),
                        t => t.to_string(),
                    };
                    format!(
                        "<parameter name=\"{}\" type=\"{}\" value=\"{}\"/>",
                        escape(cell(r, 0).trim()),
                        escape(&ty),
                        escape(&cell(r, 1))
                    )
                })
                .collect();
            format!("<fragment>{ps}</fragment>")
        }
    }
}

/// A spreadsheet schema (mapping) file (ECF-050, ECF-051).
#[derive(Debug, Clone, PartialEq)]
pub struct Schema {
    pub table: String,
    pub separator: String,
    pub node: Node,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    pub id: String,
    pub name: String,
    pub type_class: String,
    pub nodes: Vec<Node>,
    pub properties: Vec<Properties>,
}

/// A `<properties>`: with a name a map parameter, else plain `<property>` parameters.
#[derive(Debug, Clone, PartialEq)]
pub struct Properties {
    pub name: Option<String>,
    pub multi_row_key: Option<String>,
    pub multi_row_entry_key: Option<String>,
    pub properties: Vec<(String, String)>,
}

/// Reads schema file text `text`.
pub fn parse_schema(text: &str) -> Result<Schema, String> {
    let doc = roxmltree::Document::parse(text).map_err(|e| e.to_string())?;
    let root = doc.root_element();
    if root.tag_name().name() != "schema" {
        return Err("A schema file's root element is <schema>".into());
    }
    let need = |n: roxmltree::Node<'_, '_>, k: &str| {
        n.attribute(k)
            .map(str::to_string)
            .ok_or_else(|| format!("<{}> needs {k}", n.tag_name().name()))
    };
    fn node(
        n: roxmltree::Node<'_, '_>,
        need: &dyn Fn(roxmltree::Node<'_, '_>, &str) -> Result<String, String>,
    ) -> Result<Node, String> {
        let mut out = Node {
            id: need(n, "id")?,
            name: need(n, "name")?,
            type_class: need(n, "typeClass")?,
            nodes: Vec::new(),
            properties: Vec::new(),
        };
        for c in n.children().filter(roxmltree::Node::is_element) {
            match c.tag_name().name() {
                "node" => out.nodes.push(node(c, need)?),
                "properties" => out.properties.push(Properties {
                    name: c.attribute("name").map(str::to_string),
                    multi_row_key: c.attribute("multiRowKey").map(str::to_string),
                    multi_row_entry_key: c.attribute("multiRowEntryKey").map(str::to_string),
                    properties: c
                        .children()
                        .filter(|p| p.is_element() && p.tag_name().name() == "property")
                        .map(|p| Ok((need(p, "key")?, need(p, "value")?)))
                        .collect::<Result<_, String>>()?,
                }),
                other => return Err(format!("<node> holds no <{other}>")),
            }
        }
        Ok(out)
    }
    let nodes: Vec<_> = root
        .children()
        .filter(|c| c.is_element() && c.tag_name().name() == "node")
        .collect();
    let [n] = nodes.as_slice() else {
        return Err("<schema> holds exactly one <node>".into());
    };
    Ok(Schema {
        table: need(root, "tableName")?,
        separator: root
            .attribute("columnKeySeparator")
            .unwrap_or("_")
            .to_string(),
        node: node(*n, &need)?,
    })
}

/// `${Column}` placeholders of `s` replaced by the row's cells.
fn substitute(s: &str, header: &[String], row: &[String]) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(k) = rest.find("${") {
        out.push_str(&rest[..k]);
        let Some(e) = rest[k..].find('}') else {
            out.push_str(&rest[k..]);
            return out;
        };
        let col = &rest[k + 2..k + e];
        let v = header
            .iter()
            .position(|h| h.trim() == col)
            .and_then(|i| row.get(i))
            .map_or("", |c| c.as_str());
        out.push_str(v.trim());
        rest = &rest[k + e + 1..];
    }
    out.push_str(rest);
    out
}

/// A component the schema builds, rows merged by name.
#[derive(Default)]
struct Built {
    type_class: String,
    children: Vec<(String, Built)>,
    /// Plain parameters, the last row's value winning.
    values: BTreeMap<String, String>,
    /// Map parameters: their keys and values, in order; nested maps by key.
    maps: Vec<(String, MapBuild)>,
}

#[derive(Default)]
struct MapBuild {
    flat: Vec<(String, String)>,
    /// The multi-row key's entries: entry key, its fields.
    entries: Vec<(String, Vec<(String, String)>)>,
    multi_key: Option<String>,
}

fn add_row(b: &mut Built, n: &Node, sep: &str, header: &[String], row: &[String]) {
    for ps in &n.properties {
        match &ps.name {
            None => {
                for (k, v) in &ps.properties {
                    let k = substitute(k, header, row);
                    if !k.is_empty() {
                        b.values.insert(k, substitute(v, header, row));
                    }
                }
            }
            Some(name) => {
                let at = match b.maps.iter().position(|(n, _)| n == name) {
                    Some(at) => at,
                    None => {
                        b.maps.push((name.clone(), MapBuild::default()));
                        b.maps.len() - 1
                    }
                };
                let m = &mut b.maps[at].1;
                let prefix = format!("{}{sep}", n.id);
                let multi = ps.multi_row_key.as_ref().map(|k| format!("{k}{sep}"));
                let mut fields = Vec::new();
                for (h, c) in header.iter().zip(row) {
                    let Some(field) = h.trim().strip_prefix(&prefix) else {
                        continue;
                    };
                    match multi.as_deref().and_then(|p| field.strip_prefix(p)) {
                        Some(inner) => fields.push((inner.to_string(), c.trim().to_string())),
                        None => {
                            if !m.flat.iter().any(|(k, _)| k == field) && !c.trim().is_empty() {
                                m.flat.push((field.to_string(), c.trim().to_string()));
                            }
                        }
                    }
                }
                if let (Some(key), Some(entry)) = (&ps.multi_row_key, &ps.multi_row_entry_key) {
                    m.multi_key = Some(key.clone());
                    let e = header
                        .iter()
                        .position(|h| h.trim() == entry.trim())
                        .and_then(|i| row.get(i))
                        .map(|c| c.trim().to_string())
                        .unwrap_or_default();
                    // A row with a blank entry key adds no entry (ECF-051).
                    if !e.is_empty() {
                        m.entries.push((e, fields));
                    }
                }
            }
        }
    }
    for child in &n.nodes {
        let name = substitute(&child.name, header, row);
        if name.is_empty() {
            continue;
        }
        let at = match b.children.iter().position(|(n, _)| *n == name) {
            Some(at) => at,
            None => {
                b.children.push((
                    name.clone(),
                    Built {
                        type_class: substitute(&child.type_class, header, row),
                        ..Built::default()
                    },
                ));
                b.children.len() - 1
            }
        };
        add_row(&mut b.children[at].1, child, sep, header, row);
    }
}

fn write_mo(name: &str, b: &Built, out: &mut String) {
    out.push_str(&format!(
        "<mo name=\"{}\" typeClass=\"{}\">",
        escape(name),
        escape(&b.type_class)
    ));
    for (k, v) in &b.values {
        out.push_str(&format!(
            "<parameter name=\"{}\" value=\"{}\"/>",
            escape(k),
            escape(v)
        ));
    }
    for (name, m) in &b.maps {
        let put =
            |k: &str, v: &str| format!("<put key=\"{}\" value=\"{}\"/>", escape(k), escape(v));
        let mut puts: String = m.flat.iter().map(|(k, v)| put(k, v)).collect();
        if let Some(key) = &m.multi_key {
            let inner: String = m
                .entries
                .iter()
                .map(|(e, fields)| {
                    let f: String = fields.iter().map(|(k, v)| put(k, v)).collect();
                    format!(
                        "<put><key value=\"{}\"/><value><hashMap>{f}</hashMap></value></put>",
                        escape(e)
                    )
                })
                .collect();
            puts.push_str(&format!(
                "<put><key value=\"{}\"/><value><hashMap>{inner}</hashMap></value></put>",
                escape(key)
            ));
        }
        out.push_str(&format!(
            "<parameter name=\"{}\"><value><hashMap>{puts}</hashMap></value></parameter>",
            escape(name)
        ));
    }
    for (n, c) in &b.children {
        write_mo(n, c, out);
    }
    out.push_str("</mo>");
}

/// The IMX fragment schema `schema` makes of its worksheet in `sheets` (ECF-050): the first
/// row is the header; every other row builds the node hierarchy, components of the same name
/// merged, levels whose name is blank left out.
pub fn schema_fragment(schema: &Schema, sheets: &[Sheet]) -> Result<String, String> {
    let sheet = sheets
        .iter()
        .find(|s| s.name == schema.table)
        .or_else(|| (sheets.len() == 1).then(|| &sheets[0]))
        .ok_or_else(|| format!("There is no worksheet {}", schema.table))?;
    let Some((header, rows)) = sheet.rows.split_first() else {
        return Ok("<fragment/>".into());
    };
    let mut top: Vec<(String, Built)> = Vec::new();
    let wrapper = Node {
        id: String::new(),
        name: String::new(),
        type_class: String::new(),
        nodes: vec![schema.node.clone()],
        properties: Vec::new(),
    };
    let mut root = Built::default();
    for row in rows
        .iter()
        .filter(|r| r.iter().any(|c| !c.trim().is_empty()))
    {
        add_row(&mut root, &wrapper, &schema.separator, header, row);
    }
    top.append(&mut root.children);
    let mut out = String::from("<fragment>");
    for (n, b) in &top {
        write_mo(n, b, &mut out);
    }
    out.push_str("</fragment>");
    Ok(out)
}

/// JSON text `text` as a value (ECU-082): objects maps, arrays lists, whole numbers Integers
/// where they fit, other numbers Doubles.
pub fn json(text: &str) -> Result<Datum, String> {
    fn conv(v: &serde_json::Value) -> Datum {
        match v {
            serde_json::Value::Null => Datum::Null,
            serde_json::Value::Bool(b) => Datum::Bool(*b),
            serde_json::Value::Number(n) => n
                .as_i64()
                .and_then(|i| i32::try_from(i).ok())
                .map_or_else(|| Datum::Real(n.as_f64().unwrap_or(f64::NAN)), Datum::Int),
            serde_json::Value::String(s) => Datum::Str(s.clone()),
            serde_json::Value::Array(a) => Datum::List(a.iter().map(conv).collect()),
            serde_json::Value::Object(o) => Datum::Map(
                MapKind::Map,
                o.iter()
                    .map(|(k, v)| (Datum::Str(k.clone()), conv(v)))
                    .collect(),
            ),
        }
    }
    let v: serde_json::Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
    Ok(conv(&v))
}

#[cfg(test)]
mod tests {
    use super::*;
    use seized_core::config_imx::{Value, ValueType};

    fn rows(t: &[&[&str]]) -> Vec<Vec<String>> {
        t.iter()
            .map(|r| r.iter().map(|c| (*c).to_string()).collect())
            .collect()
    }

    #[test]
    fn csv_becomes_the_neutral_xml_table() {
        // ECF-052 AC: `A;1` and `B;2` after a header are rows 2 and 3.
        let sheets = vec![Sheet {
            name: CSV_SHEET.into(),
            rows: read_csv("Name;Value\nA;1\nB;2\n", ';'),
        }];
        let x = xml_table(&sheets, false);
        assert!(
            x.contains(r#"<row number="2"><col number="1">A</col><col number="2">1</col></row>"#),
            "{x}"
        );
        assert!(
            x.contains(r#"<row number="3"><col number="1">B</col><col number="2">2</col></row>"#)
        );
        assert!(!x.contains("<sheet"));
        assert!(xml_table(&sheets, true).contains(r#"<sheet name="Table1">"#));
        // ECM-007: a missing cell is empty; quotes hold the separator.
        assert_eq!(
            read_csv("GripperC;;\n\"a;b\";\"say \"\"hi\"\"\"", ';'),
            rows(&[&["GripperC", "", ""], &["a;b", "say \"hi\""]])
        );
        assert_eq!(read_csv("x,y", ','), rows(&[&["x", "y"]]));
    }

    #[test]
    fn xml_with_a_document_type_reaches_no_stylesheet() {
        let e = xslt(
            "true",
            Path::new("x.xsl"),
            r#"<!DOCTYPE a [<!ENTITY f SYSTEM "file:///etc/hostname">]><a>&f;</a>"#,
        )
        .unwrap_err();
        assert!(e.contains("DTD"), "{e}");
    }

    #[test]
    fn a_header_block_is_skipped_by_its_end_marker_or_its_length() {
        // ECT-033: rows of a header, its end, then name, value and type.
        let t = read_csv(
            "#start;Parameters\n;Version 3\n;#end\nFlag;true;Boolean",
            ';',
        );
        let data = |h: &str| Header::parse(h).skip(&t).map(<[_]>::to_vec);
        assert_eq!(data("").unwrap(), t);
        assert_eq!(data("0").unwrap(), t);
        assert_eq!(data("3").unwrap(), t[3..]);
        assert_eq!(data("#end").unwrap(), t[3..]);
        assert_eq!(data("9").unwrap(), Vec::<Vec<String>>::new());
        assert!(data("#stop").unwrap_err().contains("#stop"));
        assert!(
            built_in(&BuiltIn::Typed, &data("#end").unwrap())
                .contains(r#"<parameter name="Flag" type="Boolean" value="true"/>"#)
        );
    }

    #[test]
    fn workbooks_are_read_by_sheet() {
        let tmp = tempfile::tempdir().unwrap();
        let book = crate::list_file::write_xlsx(&[
            ("First", rows(&[&["a"]])),
            ("Parts", rows(&[&["Machine_Name", "x"], &["M1", "1"]])),
        ]);
        let f = tmp.path().join("b.xlsx");
        std::fs::write(&f, book).unwrap();
        let s = read_table(&f, ';').unwrap();
        assert_eq!(s.len(), 2);
        assert_eq!(
            (s[1].name.as_str(), s[1].rows[1][0].as_str()),
            ("Parts", "M1")
        );
        // The binary format of Excel 97 to 2003: tests/data/table.xls, written with xlwt.
        let s = read_table(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/table.xls"),
            ';',
        )
        .unwrap();
        let names: Vec<&str> = s.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, ["Notes", "Parts"]);
        assert_eq!(s[0].rows, Vec::<Vec<String>>::new());
        assert_eq!(
            s[1].rows,
            rows(&[&[], &["", "Größe", "12", "2.5"], &["", "true", "46019", ""],])
        );
        let broken = tmp.path().join("b.xls");
        std::fs::write(&broken, b"x").unwrap();
        assert!(read_table(&broken, ';').unwrap_err().contains("b.xls"));
    }

    #[test]
    fn a_stylesheet_makes_a_component_per_station() {
        // ECF-049 AC, through the external processor (ADR-0179).
        let tmp = tempfile::tempdir().unwrap();
        let xsl = tmp.path().join("plant.xsl");
        std::fs::write(
            &xsl,
            r#"<?xml version="1.0"?>
<xsl:stylesheet version="1.0" xmlns:xsl="http://www.w3.org/1999/XSL/Transform">
  <xsl:output method="xml"/>
  <xsl:template match="/">
    <imx version="1.0"><mapping/>
      <project name="P"><libraries><add type="String" value="L"/></libraries>
        <xsl:apply-templates select="Plant/Station"/>
      </project>
    </imx>
  </xsl:template>
  <xsl:template match="Station">
    <xsl:element name="mo">
      <xsl:attribute name="name"><xsl:value-of select="@NAME"/></xsl:attribute>
      <xsl:attribute name="typeClass">L.Feeder</xsl:attribute>
    </xsl:element>
  </xsl:template>
</xsl:stylesheet>"#,
        )
        .unwrap();
        let input = r#"<Plant><Station NAME="S1"/><Station NAME="S2"/><Other/></Plant>"#;
        match xslt("", &xsl, input) {
            Ok(out) => {
                let x = crate::config_imx::parse(&out, tmp.path()).unwrap();
                let names: Vec<&str> = x.projects[0].mos.iter().map(|m| m.name.as_str()).collect();
                assert_eq!(names, ["S1", "S2"]);
            }
            // Without xsltproc the refusal names the processor and how to go on.
            Err(e) => assert!(e.contains("xsltproc") && e.contains("preferences"), "{e}"),
        }
        let e = xslt("no-such-xslt-processor", &xsl, input).unwrap_err();
        assert!(e.contains("no-such-xslt-processor"), "{e}");
    }

    const SCHEMA: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<!-- the tutorial's machine sheet -->
<schema tableName="Machines" columnKeySeparator="_">
  <node id="Machine" name="${Machine_Name}" typeClass="${Machine_Type}">
    <node id="Functiongroup" name="${Functiongroup_Name}" typeClass="${Functiongroup_Type}">
      <properties><property key="Comment" value="${Functiongroup_Comment}"/></properties>
      <node id="Axis" name="${Axis_Name}" typeClass="L.Axis">
        <properties name="Data" multiRowKey="Key" multiRowEntryKey="Axis_Key_Position"/>
      </node>
    </node>
  </node>
</schema>"#;

    #[test]
    fn a_schema_builds_one_station_with_its_groups_and_maps() {
        // ECF-050 AC: five rows of one machine give one station with five groups; ECF-051 AC:
        // Key_Position 1..4 gives a four-entry Key map with Function and Position.
        let s = parse_schema(SCHEMA).unwrap();
        let header = [
            "Machine_Name",
            "Machine_Type",
            "Functiongroup_Name",
            "Functiongroup_Type",
            "Functiongroup_Comment",
            "Axis_Name",
            "Axis_Type",
            "Axis_Key_Position",
            "Axis_Key_Function",
        ];
        let mut table = vec![header.iter().map(|h| (*h).to_string()).collect::<Vec<_>>()];
        for g in 1..=5 {
            table.push(
                [
                    "Feeder_2",
                    "L.Station",
                    &format!("G{g}"),
                    "L.Group",
                    &format!("group {g}"),
                    "",
                    "",
                    "",
                    "",
                ]
                .iter()
                .map(|c| (*c).to_string())
                .collect(),
            );
        }
        for k in 1..=4 {
            table.push(
                [
                    "Feeder_2",
                    "L.Station",
                    "G1",
                    "L.Group",
                    "group 1",
                    "Axis_2",
                    "L.Axis",
                    &k.to_string(),
                    &format!("F{k}"),
                ]
                .iter()
                .map(|c| (*c).to_string())
                .collect(),
            );
        }
        let sheets = vec![Sheet {
            name: "Machines".into(),
            rows: table,
        }];
        let fragment = schema_fragment(&s, &sheets).unwrap();
        let x = crate::config_imx::fragment_only(&fragment).unwrap();
        let mos = &x.projects[0].mos;
        assert_eq!(mos.len(), 1, "one station");
        assert_eq!(
            (mos[0].name.as_str(), mos[0].type_class.as_str()),
            ("Feeder_2", "L.Station")
        );
        let groups: Vec<&str> = mos[0].children.iter().map(|m| m.name.as_str()).collect();
        assert_eq!(groups, ["G1", "G2", "G3", "G4", "G5"]);
        let g1 = &mos[0].children[0];
        assert_eq!(g1.parameters[0].name, "Comment");
        let axis = &g1.children[0];
        assert_eq!(axis.name, "Axis_2");
        let Some(Value::Map(outer)) = &axis.parameters[0].value else {
            panic!("{:?}", axis.parameters);
        };
        let s = |t: &str| Value::Scalar(ValueType::String, t.into());
        assert!(outer.contains(&(s("Name"), s("Axis_2"))), "{outer:?}");
        let (_, Value::Map(entries)) = outer.iter().find(|(k, _)| *k == s("Key")).unwrap() else {
            panic!("no Key map");
        };
        assert_eq!(entries.len(), 4);
        let (k, Value::Map(inner)) = &entries[1] else {
            panic!()
        };
        assert_eq!(k, &s("2"));
        assert_eq!(
            inner,
            &vec![(s("Position"), s("2")), (s("Function"), s("F2"))]
        );
        assert!(
            schema_fragment(
                &parse_schema(&SCHEMA.replace("Machines", "Other")).unwrap(),
                &[
                    sheets[0].clone(),
                    Sheet {
                        name: "X".into(),
                        rows: Vec::new()
                    }
                ]
            )
            .is_err()
        );
    }

    #[test]
    fn the_built_in_schemes() {
        // ECM-007 AC: `GripperA;1` with the parameter scheme gives `='1'`; an empty value
        // `=''`; the key/value scheme a text map; ECT-033: the typed scheme typed values.
        let t = rows(&[
            &["GripperA", "1"],
            &["GripperC", "", ""],
            &["", "skipped"],
            &["Count", "3", "Integer"],
        ]);
        let x = crate::config_imx::fragment_only(&built_in(&BuiltIn::Parameter, &t)).unwrap();
        let p = &x.projects[0].parameters;
        assert_eq!(p.len(), 3);
        assert_eq!(
            p[0].value,
            Some(Value::Scalar(ValueType::Formula, "='1'".into()))
        );
        assert_eq!(
            p[1].value,
            Some(Value::Scalar(ValueType::Formula, "=''".into()))
        );
        let x = crate::config_imx::fragment_only(&built_in(&BuiltIn::Typed, &t)).unwrap();
        assert_eq!(
            x.projects[0].parameters[2].value,
            Some(Value::Scalar(ValueType::Integer, "3".into()))
        );
        let kv = BuiltIn::KeyValue {
            parameter: "Pairs".into(),
        };
        let x = crate::config_imx::fragment_only(&built_in(&kv, &t)).unwrap();
        let p = &x.projects[0].parameters[0];
        assert_eq!(p.name, "Pairs");
        let Some(Value::Map(m)) = &p.value else {
            panic!()
        };
        assert_eq!(m.len(), 3);
    }

    #[test]
    fn json_becomes_maps_and_lists() {
        let d = json(r#"{"positions": [{"pos": 1, "part": "Motor"}, {"pos": 2, "part": "Fuse", "w": 0.5}], "ok": true, "n": null}"#).unwrap();
        let Datum::Map(_, m) = &d else { panic!() };
        let positions = m
            .iter()
            .find(|(k, _)| *k == Datum::Str("positions".into()))
            .unwrap();
        let Datum::List(l) = &positions.1 else {
            panic!()
        };
        assert_eq!(l.len(), 2);
        assert!(json("{").is_err());
    }
}
