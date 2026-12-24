//! The symbol table of a PLC discipline (T14.26, ADR-0193; spec ECC-015): a symbol for each
//! sensor or actuator connected to a connection point of the plant's controllers, with the
//! point's address, written in a form the target tools read.

use std::collections::BTreeSet;

use crate::config_io as io;
use crate::config_model as cm;
use crate::object::{Document, ObjectId};

/// The discipline's symbol table format; empty: none.
pub const FORMAT_KEY: &str = "config_text_discipline.symbol_table";

/// How a symbol table is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    /// A Siemens symbol table file: quoted fields of fixed width.
    Step7,
    /// Global variables in PLCopen XML (IEC 61131-10), which CODESYS-based and other
    /// IEC 61131-3 tools import.
    PlcOpen,
    /// A table with a head line, for tools that map its columns.
    Csv,
}

impl Format {
    pub const ALL: [Format; 3] = [Format::Step7, Format::PlcOpen, Format::Csv];

    pub fn key(self) -> &'static str {
        match self {
            Format::Step7 => "step7",
            Format::PlcOpen => "plcopen",
            Format::Csv => "csv",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Format::Step7 => "STEP 7 symbol table",
            Format::PlcOpen => "PLCopen XML",
            Format::Csv => "Table (CSV)",
        }
    }

    pub fn of(key: &str) -> Option<Format> {
        Format::ALL.into_iter().find(|f| f.key() == key.trim())
    }

    /// The file a generation writes.
    pub fn file_name(self) -> &'static str {
        match self {
            Format::Step7 => "Symbols.sdf",
            Format::PlcOpen => "Symbols.xml",
            Format::Csv => "Symbols.csv",
        }
    }
}

/// A row of the symbol table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Symbol {
    pub name: String,
    pub address: String,
    pub ty: &'static str,
    pub comment: String,
}

/// An address in its parts: `I`, `Q` or another area, the width letter, the number, the bit.
struct Address<'a> {
    area: char,
    width: &'a str,
    number: &'a str,
    bit: Option<&'a str>,
}

/// Address `a` in its parts, however it is written: `I4.0`, `E 4.0`, `%QW12`.
fn parts(a: &str) -> Option<Address<'_>> {
    let a = a.trim().trim_start_matches('%');
    let digits = a.find(|c: char| c.is_ascii_digit())?;
    let (letters, rest) = a.split_at(digits);
    let mut letters = letters.trim().chars();
    let area = match letters.next()?.to_ascii_uppercase() {
        // The German areas, Eingang and Ausgang.
        'E' => 'I',
        'A' => 'Q',
        c => c,
    };
    let width = letters.as_str();
    let (number, bit) = match rest.split_once('.') {
        Some((n, b)) => (n, Some(b)),
        None => (rest, None),
    };
    let numeric = |t: &str| !t.is_empty() && t.chars().all(|c| c.is_ascii_digit());
    (area.is_ascii_uppercase()
        && ["", "X", "B", "W", "D"].contains(&width)
        && numeric(number)
        && bit.is_none_or(numeric))
    .then_some(Address {
        area,
        width,
        number,
        bit,
    })
}

/// The symbols of the plant below `root`, in its order, with a message for each address no
/// controller has: a symbol is named by the path of its sensor or actuator below the root,
/// with the connection's own name where the component has several.
pub fn symbols(doc: &Document, root: ObjectId, names: &io::Names) -> (Vec<Symbol>, Vec<String>) {
    let (points, consumers) = io::scan(doc, root, names);
    let above = format!("{}.", cm::absolute_name(doc, root));
    let mut taken = BTreeSet::new();
    let mut out = Vec::new();
    let mut messages = Vec::new();
    for c in &consumers {
        let Some(connection) = &c.connection else {
            continue;
        };
        let path = cm::absolute_name(doc, c.component);
        let point = points.iter().find(|p| p.reference(doc) == *connection);
        let Some(address) = point.and_then(|p| p.address.as_deref()) else {
            messages.push(format!(
                "{path}.{}: {connection} has no address, so no symbol",
                c.name
            ));
            continue;
        };
        let several = consumers
            .iter()
            .filter(|x| x.component == c.component)
            .count()
            > 1;
        let mut name: String = path
            .strip_prefix(&above)
            .unwrap_or(&path)
            .chars()
            .map(|c| if c.is_alphanumeric() { c } else { '_' })
            .collect();
        if several {
            name.push('_');
            name.push_str(&c.name);
        }
        // `A.B_C` and `A_B.C` read the same.
        let unique = std::iter::once(name.clone())
            .chain((2..).map(|n: u32| format!("{name}_{n}")))
            .find(|n| taken.insert(n.to_lowercase()))
            .expect("a free name");
        out.push(Symbol {
            name: unique,
            ty: match parts(address) {
                Some(Address {
                    bit: None, width, ..
                }) => match width {
                    "W" => "WORD",
                    "D" => "DWORD",
                    "B" => "BYTE",
                    _ => "BOOL",
                },
                _ => "BOOL",
            },
            address: address.trim().to_string(),
            comment: doc
                .get(c.component)
                .map(|o| o.text(cm::COMMENT_KEY).to_string())
                .unwrap_or_default(),
        });
    }
    (out, messages)
}

/// Table `rows` as a file of format `f`; `created` is the time in PLCopen's form.
pub fn write(rows: &[Symbol], f: Format, project: &str, created: &str) -> String {
    match f {
        Format::Csv => {
            let q = |t: &str| format!("\"{}\"", t.replace('"', "\"\""));
            let mut out = String::from("Name;Address;Data type;Comment\r\n");
            for r in rows {
                let cells = [&r.name, &r.address, r.ty, &r.comment].map(q);
                out.push_str(&cells.join(";"));
                out.push_str("\r\n");
            }
            out
        }
        Format::Step7 => rows
            .iter()
            .map(|r| {
                let address = parts(&r.address).map_or_else(
                    || r.address.clone(),
                    |a| {
                        let area = format!("{}{}", a.area, a.width);
                        let bit = a.bit.map(|b| format!(".{b}")).unwrap_or_default();
                        format!("{area:<4}{:>5}{bit}", a.number)
                    },
                );
                // The fields' widths; a quote inside would end one.
                let field = |t: &str, width: usize| {
                    let t: String = t.replace('"', "'").chars().take(width).collect();
                    format!("\"{t:<width$}\"")
                };
                format!(
                    "{},{},{},{}\r\n",
                    field(&r.name, 24),
                    field(&address, 12),
                    field(r.ty, 10),
                    field(&r.comment, 80)
                )
            })
            .collect(),
        Format::PlcOpen => {
            let e = crate::config_parts::escape;
            let mut vars = String::new();
            for r in rows {
                // IEC 61131-3 writes a direct address `%IX4.0`, `%QW12`.
                let address = parts(&r.address).map_or_else(String::new, |a| {
                    let width = if a.width.is_empty() { "X" } else { a.width };
                    let bit = a.bit.map(|b| format!(".{b}")).unwrap_or_default();
                    format!(" address=\"%{}{width}{}{bit}\"", a.area, a.number)
                });
                let comment = if r.comment.is_empty() {
                    String::new()
                } else {
                    format!(
                        "<documentation><xhtml xmlns=\"http://www.w3.org/1999/xhtml\">{}</xhtml></documentation>",
                        e(&r.comment)
                    )
                };
                vars.push_str(&format!(
                    "            <variable name=\"{}\"{address}><type><{}/></type>{comment}</variable>\n",
                    e(&r.name),
                    r.ty
                ));
            }
            format!(
                r#"<?xml version="1.0" encoding="utf-8"?>
<project xmlns="http://www.plcopen.org/xml/tc6_0200">
  <fileHeader companyName="" productName="SeizedSchematic" productVersion="{version}" creationDateTime="{created}"/>
  <contentHeader name="{name}">
    <coordinateInfo>
      <fbd><scaling x="1" y="1"/></fbd>
      <ld><scaling x="1" y="1"/></ld>
      <sfc><scaling x="1" y="1"/></sfc>
    </coordinateInfo>
  </contentHeader>
  <types><dataTypes/><pous/></types>
  <instances>
    <configurations>
      <configuration name="Configuration">
        <resource name="Resource">
          <globalVars name="Symbols">
{vars}          </globalVars>
        </resource>
      </configuration>
    </configurations>
  </instances>
</project>
"#,
                version = env!("CARGO_PKG_VERSION"),
                name = e(project),
            )
        }
    }
}

/// Command line `line` in its words, quotation marks keeping one with spaces together, with
/// `{name}` replaced by the value of `name` in `values`.
pub fn tool_command(line: &str, values: &[(&str, &str)]) -> Vec<String> {
    let mut words: Vec<String> = Vec::new();
    let mut quoted = false;
    let mut open = false;
    for c in line.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                if !open {
                    words.push(String::new());
                    open = true;
                }
            }
            c if c.is_whitespace() && !quoted => open = false,
            c => {
                if !open {
                    words.push(String::new());
                    open = true;
                }
                words.last_mut().expect("opened").push(c);
            }
        }
    }
    // Replaced after splitting: a folder with spaces stays one argument.
    for w in &mut words {
        for (name, v) in values {
            *w = w.replace(&format!("{{{name}}}"), v);
        }
    }
    words
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_connected_actuator_becomes_a_symbol() {
        // ECC-015: the valve's connection, made by the IO generator, is a symbol.
        let (mut doc, root) = crate::config_io::tests::plant();
        let names = io::Names::default();
        assert_eq!(symbols(&doc, root, &names), (Vec::new(), Vec::new()));
        let cs = io::run(&doc, root, &names, io::Action::Update).unwrap();
        crate::command::apply_raw(&mut doc, cs);
        let (s, m) = symbols(&doc, root, &names);
        assert!(m.is_empty(), "{m:?}");
        assert_eq!(s.len(), 1);
        assert_eq!((s[0].name.as_str(), s[0].ty), ("Plant_V1", "BOOL"));
        assert!(s[0].address.starts_with('Q'));
    }

    #[test]
    fn a_tool_command_keeps_quoted_words_and_folders_whole() {
        assert_eq!(
            tool_command(
                r#""C:\Program Files\Tool.exe" --in={folder}  "" x"#,
                &[("folder", "/a b")]
            ),
            ["C:\\Program Files\\Tool.exe", "--in=/a b", "", "x"]
        );
    }

    fn rows() -> Vec<Symbol> {
        [
            ("Feeder_B1", "E4.0", "BOOL", "Part \"here\" & now"),
            ("Drive_Speed", "%QW12", "WORD", ""),
        ]
        .into_iter()
        .map(|(n, a, ty, c)| Symbol {
            name: n.into(),
            address: a.into(),
            ty,
            comment: c.into(),
        })
        .collect()
    }

    #[test]
    fn a_table_is_written_for_each_target() {
        // ECC-015.
        let text = write(&rows(), Format::Step7, "P", "");
        let first = text.lines().next().unwrap();
        assert!(
            first.starts_with(
                "\"Feeder_B1               \",\"I       4.0 \",\"BOOL      \",\"Part 'here' & now "
            ),
            "{first}"
        );
        assert!(text.contains("\"QW     12   \",\"WORD      \""), "{text}");
        let text = write(&rows(), Format::PlcOpen, "P", "2026-01-01T00:00:00");
        assert!(text.contains("name=\"Feeder_B1\" address=\"%IX4.0\"><type><BOOL/>"));
        assert!(text.contains("name=\"Drive_Speed\" address=\"%QW12\"><type><WORD/>"));
        assert!(text.contains("&amp; now"));
        let text = write(&rows(), Format::Csv, "P", "");
        assert!(text.contains("\"Feeder_B1\";\"E4.0\";\"BOOL\";\"Part \"\"here\"\" & now\"\r\n"));
        assert_eq!(Format::of("plcopen"), Some(Format::PlcOpen));
    }
}
