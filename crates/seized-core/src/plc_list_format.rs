//! Assignment list files (T4.25 part 2, ADR-0061; spec PLC-030…032, PLC-061, PLC-063): the
//! scheme's Format of assignment list, writing a CPU's list in it, reading a list back and
//! synchronising it into the project.
//!
//! A row is a sequence of elements: values (address, function text, symbolic address, …)
//! with a length mode, separators and ignored text. A variable-length value runs to the next
//! separator; a fixed one is exactly its width. The address is written by the address
//! elements (identifier, byte, bit) when the scheme has them, else as the project writes it.

use serde::{Deserialize, Serialize};

use crate::command::Change;
use crate::object::{Document, ObjectId};
use crate::plc_address::PlcScheme;
use crate::plc_list::{Edit, Row};
use crate::value::Lang;

/// How long a value is written (PLC-063).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Length {
    /// Up to the next separator.
    #[default]
    Variable,
    /// Up to the next separator, at most this many characters.
    Limited(usize),
    /// Exactly this many characters, padded with spaces (on the left when right-aligned).
    Fixed { width: usize, right: bool },
}

impl Length {
    fn write(self, v: &str) -> String {
        match self {
            Length::Variable => v.to_string(),
            Length::Limited(n) => v.chars().take(n).collect(),
            Length::Fixed { width, right } => {
                let t: String = v.chars().take(width).collect();
                if right {
                    format!("{t:>width$}")
                } else {
                    format!("{t:<width$}")
                }
            }
        }
    }

    /// The most characters a value holds; none for variable.
    fn max(self) -> Option<usize> {
        match self {
            Length::Variable => None,
            Length::Limited(n) => Some(n),
            Length::Fixed { width, .. } => Some(width),
        }
    }
}

/// An element of an assignment list row (PLC-063).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum RowElement {
    Address(Length),
    /// One part of the function text in one language; repeated for several (PLC-032).
    FunctionText(Length),
    /// The manual symbolic address, else the determined one.
    Symbolic(Length),
    /// Exported beside the manual one, never read back.
    SymbolicDetermined(Length),
    Group(Length),
    DataType(Length),
    Separator(String),
    /// A column without equivalent: empty on export, skipped on import.
    Ignored,
}

impl RowElement {
    pub fn label(&self) -> &'static str {
        match self {
            RowElement::Address(_) => "Address",
            RowElement::FunctionText(_) => "Function text",
            RowElement::Symbolic(_) => "Symbolic address",
            RowElement::SymbolicDetermined(_) => "Symbolic address (determined)",
            RowElement::Group(_) => "Symbolic address group",
            RowElement::DataType(_) => "Data type",
            RowElement::Separator(_) => "Separator",
            RowElement::Ignored => "Ignored text",
        }
    }

    fn length(&self) -> Option<Length> {
        match self {
            RowElement::Address(l)
            | RowElement::FunctionText(l)
            | RowElement::Symbolic(l)
            | RowElement::SymbolicDetermined(l)
            | RowElement::Group(l)
            | RowElement::DataType(l) => Some(*l),
            RowElement::Ignored => Some(Length::Variable),
            RowElement::Separator(_) => None,
        }
    }
}

/// An element of an assignment list address (PLC-063).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum AddressElement {
    Identifier(Length),
    Byte(Length),
    Bit(Length),
    Separator(String),
}

/// The character sets of list files (PLC-061).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Charset {
    #[default]
    Ansi,
    /// ASCII with the OEM 852 code page.
    Oem852,
    Unicode,
}

impl Charset {
    pub const ALL: [Charset; 3] = [Charset::Ansi, Charset::Oem852, Charset::Unicode];

    pub fn label(self) -> &'static str {
        match self {
            Charset::Ansi => "ANSI",
            Charset::Oem852 => "ASCII (OEM 852)",
            Charset::Unicode => "UNICODE",
        }
    }
}

/// The Format of assignment list tab (PLC-061).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ListFormat {
    pub charset: Charset,
    /// Umlauts are written; else ä becomes ae and so on.
    pub umlauts: bool,
    /// XLSX files start with a row naming the elements.
    pub header_row: bool,
    /// The file name offered, path variables allowed.
    pub file_name: String,
    /// Text written before and after the rows (not in XLSX files).
    pub header: String,
    pub footer: String,
    pub row: Vec<RowElement>,
    /// Empty: addresses as the project writes them.
    pub address: Vec<AddressElement>,
}

impl Default for ListFormat {
    /// Tab-separated: address, symbolic address, data type, function text.
    fn default() -> Self {
        let tab = || RowElement::Separator("\t".into());
        ListFormat {
            charset: Charset::Ansi,
            umlauts: true,
            header_row: true,
            file_name: String::new(),
            header: String::new(),
            footer: String::new(),
            row: vec![
                RowElement::Address(Length::Variable),
                tab(),
                RowElement::Symbolic(Length::Variable),
                tab(),
                RowElement::DataType(Length::Variable),
                tab(),
                RowElement::FunctionText(Length::Variable),
            ],
            address: Vec::new(),
        }
    }
}

impl ListFormat {
    /// Why the format is refused (PLC-063): a variable-length element needs a separator after
    /// it unless it is last.
    pub fn error(&self) -> Option<String> {
        for w in self.row.windows(2) {
            if w[0]
                .length()
                .is_some_and(|l| l.max().is_none() || matches!(l, Length::Limited(_)))
                && !matches!(w[1], RowElement::Separator(_))
            {
                return Some(format!(
                    "{} has a variable length: a separator must follow it",
                    w[0].label()
                ));
            }
        }
        None
    }

    /// Address `a` written by the address elements; as it is when there are none or it does
    /// not follow the scheme.
    pub fn write_address(&self, scheme: &PlcScheme, a: &str) -> String {
        if self.address.is_empty() {
            return a.to_string();
        }
        let Some((code, v)) = split_address(scheme, a) else {
            return a.to_string();
        };
        self.address
            .iter()
            .map(|e| match e {
                AddressElement::Identifier(l) => l.write(&code),
                AddressElement::Byte(l) => {
                    l.write(&v.first().map(u64::to_string).unwrap_or_default())
                }
                AddressElement::Bit(l) => {
                    l.write(&v.get(1).map(u64::to_string).unwrap_or_default())
                }
                AddressElement::Separator(s) => s.clone(),
            })
            .collect()
    }

    /// Address text `t` as written by the address elements, read back into the project's
    /// writing; none when it does not follow them.
    pub fn read_address(&self, scheme: &PlcScheme, t: &str) -> Option<String> {
        let t = t.trim();
        if self.address.is_empty() {
            return Some(t.to_string());
        }
        let fields = split(
            &self
                .address
                .iter()
                .map(|e| match e {
                    AddressElement::Separator(s) => Part::Sep(s.clone()),
                    AddressElement::Identifier(l)
                    | AddressElement::Byte(l)
                    | AddressElement::Bit(l) => Part::Value(*l),
                })
                .collect::<Vec<_>>(),
            t,
        )?;
        let mut code = String::new();
        let mut nums = Vec::new();
        let mut k = 0;
        for e in &self.address {
            match e {
                AddressElement::Separator(_) => {}
                AddressElement::Identifier(_) => {
                    code = fields[k].trim().to_string();
                    k += 1;
                }
                AddressElement::Byte(_) | AddressElement::Bit(_) => {
                    nums.push(fields[k].trim().parse::<u64>().ok()?);
                    k += 1;
                }
            }
        }
        let row = scheme.types.iter().find(|r| r.code == code)?;
        Some(scheme.format(row.io).render(&code, &nums))
    }
}

/// The identifier and counter values of address `a` in `scheme`.
fn split_address(scheme: &PlcScheme, a: &str) -> Option<(String, Vec<u64>)> {
    let mut types: Vec<_> = scheme.types.iter().collect();
    types.sort_by_key(|t| std::cmp::Reverse(t.code.len()));
    types.into_iter().find_map(|t| {
        scheme
            .format(t.io)
            .read(&t.code, a)
            .map(|v| (t.code.clone(), v))
    })
}

/// A value or separator of a line, for splitting.
enum Part {
    Value(Length),
    Sep(String),
}

/// `line` split by `parts`: the values in order; none when the line does not follow them.
fn split(parts: &[Part], line: &str) -> Option<Vec<String>> {
    let mut rest = line;
    let mut out = Vec::new();
    for (k, p) in parts.iter().enumerate() {
        match p {
            Part::Sep(s) => rest = rest.strip_prefix(s.as_str())?,
            Part::Value(l) => {
                let take = match l {
                    Length::Fixed { width, .. } => rest
                        .char_indices()
                        .nth(*width)
                        .map_or(rest.len(), |(i, _)| i),
                    _ => match parts[k + 1..].iter().find_map(|x| match x {
                        Part::Sep(s) => Some(s),
                        Part::Value(_) => None,
                    }) {
                        Some(s) => rest.find(s.as_str()).unwrap_or(rest.len()),
                        None => rest.len(),
                    },
                };
                let (v, after) = rest.split_at(take);
                out.push(v.to_string());
                rest = after;
            }
        }
    }
    Some(out)
}

/// Replaces umlauts when they may not be written (PLC-061).
pub fn without_umlauts(t: &str) -> String {
    let mut out = String::with_capacity(t.len());
    for c in t.chars() {
        match c {
            'ä' => out.push_str("ae"),
            'ö' => out.push_str("oe"),
            'ü' => out.push_str("ue"),
            'Ä' => out.push_str("Ae"),
            'Ö' => out.push_str("Oe"),
            'Ü' => out.push_str("Ue"),
            'ß' => out.push_str("ss"),
            c => out.push(c),
        }
    }
    out
}

/// The function text fields of a row (PLC-032): the text's parts (split at line breaks) in
/// each of `langs`, part-major and language-minor, `n` fields in all. Missing parts leave
/// fields empty; surplus parts join the language's last field with spaces; a part too long
/// for its field goes on in the next one. An empty translation is the source text.
pub fn text_fields(
    texts: &dyn Fn(&Lang) -> String,
    langs: &[Lang],
    lengths: &[Length],
) -> Vec<String> {
    let n = lengths.len();
    let l = langs.len().max(1);
    let parts_per_lang = n / l;
    let mut out = vec![String::new(); n];
    for (li, lang) in langs.iter().enumerate() {
        let text = texts(lang);
        let mut parts: Vec<String> = text.split('\n').map(str::to_string).collect();
        if parts.len() == 1 && parts[0].is_empty() {
            parts.clear();
        }
        // Surplus parts join the last field.
        if parts_per_lang > 0 && parts.len() > parts_per_lang {
            let tail = parts.split_off(parts_per_lang - 1).join(" ");
            parts.push(tail);
        }
        let mut k = 0;
        let mut carry = String::new();
        for p in 0..parts_per_lang {
            let idx = p * l + li;
            let mut v = std::mem::take(&mut carry);
            if v.is_empty() {
                v = parts.get(k).cloned().unwrap_or_default();
                k += 1;
            }
            if let Some(max) = lengths[idx].max()
                && v.chars().count() > max
            {
                carry = v.chars().skip(max).collect();
                v = v.chars().take(max).collect();
                k = k.max(p + 1);
            }
            out[idx] = v;
        }
    }
    out
}

/// The cells of the rows of a list in `f` (PLC-031): per row the value of each element but
/// separators (XLSX columns), function texts by [`text_fields`].
pub fn cells(
    f: &ListFormat,
    scheme: &PlcScheme,
    rows: &[ExportRow],
    langs: &[Lang],
) -> Vec<Vec<String>> {
    let lengths: Vec<Length> = f
        .row
        .iter()
        .filter_map(|e| match e {
            RowElement::FunctionText(l) => Some(*l),
            _ => None,
        })
        .collect();
    rows.iter()
        .map(|r| {
            let texts = text_fields(&|l| (r.texts)(l), langs, &lengths);
            let mut t = texts.into_iter();
            f.row
                .iter()
                .filter(|e| !matches!(e, RowElement::Separator(_)))
                .map(|e| match e {
                    RowElement::Address(_) => f.write_address(scheme, &r.address),
                    RowElement::FunctionText(_) => t.next().unwrap_or_default(),
                    RowElement::Symbolic(_) => r.symbolic.clone(),
                    RowElement::SymbolicDetermined(_) => r.determined.clone(),
                    RowElement::Group(_) => r.group.clone(),
                    RowElement::DataType(_) => r.data_type.clone(),
                    RowElement::Ignored | RowElement::Separator(_) => String::new(),
                })
                .collect()
        })
        .collect()
}

/// The names of the value elements, the header row of an XLSX file (PLC-061).
pub fn header_cells(f: &ListFormat) -> Vec<String> {
    f.row
        .iter()
        .filter(|e| !matches!(e, RowElement::Separator(_)))
        .map(|e| e.label().to_string())
        .collect()
}

/// A text file of the list in `f` (PLC-031): the header text, a line per row with the values
/// in their lengths between the separators, the footer text; umlauts replaced unless allowed.
pub fn text(f: &ListFormat, scheme: &PlcScheme, rows: &[ExportRow], langs: &[Lang]) -> String {
    let mut out = String::new();
    if !f.header.is_empty() {
        out.push_str(&f.header);
        out.push('\n');
    }
    for cells in cells(f, scheme, rows, langs) {
        let mut c = cells.into_iter();
        for e in &f.row {
            match e {
                RowElement::Separator(s) => out.push_str(s),
                e => out.push_str(
                    &e.length()
                        .unwrap_or_default()
                        .write(&c.next().unwrap_or_default()),
                ),
            }
        }
        out.push('\n');
    }
    if !f.footer.is_empty() {
        out.push_str(&f.footer);
        out.push('\n');
    }
    if f.umlauts {
        out
    } else {
        without_umlauts(&out)
    }
}

/// A row to export: its values and its function text in a language.
pub struct ExportRow<'a> {
    pub address: String,
    pub symbolic: String,
    pub determined: String,
    pub group: String,
    pub data_type: String,
    pub texts: Box<dyn Fn(&Lang) -> String + 'a>,
}

/// A row read from a file (PLC-030).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Imported {
    pub address: String,
    pub symbolic: String,
    pub group: String,
    pub data_type: String,
    /// Per language, the parts joined with line breaks.
    pub texts: Vec<(Lang, String)>,
}

/// The rows of `cells` (one per line, the value elements' cells) in `f` (PLC-030): parts of
/// a function text joined with line breaks per language.
pub fn read_cells(
    f: &ListFormat,
    scheme: &PlcScheme,
    rows: &[Vec<String>],
    langs: &[Lang],
) -> Vec<Imported> {
    let l = langs.len().max(1);
    rows.iter()
        .filter_map(|cells| {
            let mut out = Imported::default();
            let mut parts: Vec<Vec<String>> = vec![Vec::new(); l];
            let mut ti = 0;
            let mut c = cells.iter();
            for e in f
                .row
                .iter()
                .filter(|e| !matches!(e, RowElement::Separator(_)))
            {
                let v = c.next().map(|s| s.trim().to_string()).unwrap_or_default();
                match e {
                    RowElement::Address(_) => out.address = f.read_address(scheme, &v)?,
                    RowElement::Symbolic(_) => out.symbolic = v,
                    RowElement::Group(_) => out.group = v,
                    RowElement::DataType(_) => out.data_type = v,
                    RowElement::FunctionText(_) => {
                        parts[ti % l].push(v);
                        ti += 1;
                    }
                    RowElement::SymbolicDetermined(_)
                    | RowElement::Ignored
                    | RowElement::Separator(_) => {}
                }
            }
            out.texts = langs
                .iter()
                .zip(parts)
                .map(|(lang, p)| {
                    let mut p = p;
                    while p.last().is_some_and(String::is_empty) {
                        p.pop();
                    }
                    (lang.clone(), p.join("\n"))
                })
                .collect();
            (!out.address.is_empty() || !out.symbolic.is_empty()).then_some(out)
        })
        .collect()
}

/// The lines of a text file split into the value elements' cells (PLC-030): header and footer
/// lines skipped, lines that do not follow the format left out.
pub fn read_text(f: &ListFormat, text: &str) -> Vec<Vec<String>> {
    let lines: Vec<&str> = text.lines().collect();
    let skip_head = if f.header.is_empty() {
        0
    } else {
        f.header.lines().count()
    };
    let skip_foot = if f.footer.is_empty() {
        0
    } else {
        f.footer.lines().count()
    };
    let body = &lines[skip_head.min(lines.len())
        ..lines
            .len()
            .saturating_sub(skip_foot)
            .max(skip_head.min(lines.len()))];
    let parts: Vec<Part> = f
        .row
        .iter()
        .map(|e| match e {
            RowElement::Separator(s) => Part::Sep(s.clone()),
            e => Part::Value(e.length().unwrap_or_default()),
        })
        .collect();
    body.iter()
        .filter(|l| !l.trim().is_empty())
        .filter_map(|l| split(&parts, l))
        .collect()
}

/// What an import matches existing rows by (PLC-030).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Reference {
    #[default]
    Address,
    Symbolic,
}

/// Import options (PLC-030).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ImportOptions {
    pub reference: Reference,
    /// Every identifier, not only the scheme's.
    pub all_identifiers: bool,
    /// Function texts that differ only by line breaks and blanks stay as they are.
    pub keep_line_breaks: bool,
    /// The language the list's texts are in (PLC-030): one of the project's translation
    /// languages; empty for the dialog language.
    pub language: String,
}

fn blank_free(s: &str) -> String {
    s.chars().filter(|c| !c.is_whitespace()).collect()
}

/// Where an import goes (PLC-030): the CPU, its scheme and the list's rows as they are, and
/// the project root new free rows go under.
pub struct Target<'a> {
    pub root: ObjectId,
    pub cpu: &'a str,
    pub scheme: &'a PlcScheme,
    pub existing: &'a [Row],
}

/// The changes synchronising `imported` into CPU `cpu` (PLC-030): a row matching an existing
/// one (by address, blanks ignored, or by symbolic address) overwrites its data; others become
/// free rows. Without "all identifiers" only addresses of the scheme's identifiers count, and
/// only addresses following the scheme's formats are taken. Returns the changes and how many
/// rows were overwritten and added.
pub fn synchronise(
    doc: &Document,
    to: &Target<'_>,
    imported: &[Imported],
    o: &ImportOptions,
    lang: &Lang,
) -> (Vec<Change>, usize, usize) {
    let mut changes = Vec::new();
    let (mut overwritten, mut added) = (0, 0);
    for im in imported {
        let known = split_address(to.scheme, &im.address).is_some();
        if !o.all_identifiers && !known {
            continue;
        }
        let found = to
            .existing
            .iter()
            .filter(|r| r.cpu == to.cpu)
            .find(|r| match o.reference {
                Reference::Address => {
                    !im.address.is_empty() && blank_free(&r.address) == blank_free(&im.address)
                }
                Reference::Symbolic => !im.symbolic.is_empty() && r.symbolic == im.symbolic,
            });
        let text = im
            .texts
            .iter()
            .find(|(l, _)| l == lang)
            .or(im.texts.first())
            .map(|(_, t)| t.clone())
            .unwrap_or_default();
        match found {
            Some(r) => {
                let mut e = Edit::of(r);
                if !im.address.is_empty() {
                    e.address = im.address.clone();
                }
                e.symbolic = im.symbolic.clone();
                if !im.data_type.is_empty() {
                    e.data_type = im.data_type.clone();
                }
                e.group = im.group.clone();
                let same = blank_free(&r.function_text) == blank_free(&text);
                if !(o.keep_line_breaks && same) {
                    e.function_text = text;
                }
                let c = crate::plc_list::apply_edit(doc, r, &e, lang);
                if !c.is_empty() {
                    overwritten += 1;
                }
                changes.extend(c);
            }
            None => {
                let e = Edit {
                    address: im.address.clone(),
                    data_type: im.data_type.clone(),
                    symbolic: im.symbolic.clone(),
                    group: im.group.clone(),
                    function_text: text,
                    marked: false,
                };
                changes.push(crate::plc_list::new_free(to.root, to.cpu, &e, lang).1);
                added += 1;
            }
        }
    }
    (changes, overwritten, added)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::page::PageType;
    use crate::plc::tests::{DI, P, c, t};
    use crate::plc_list::rows;
    use seized_geom::pt;

    fn en() -> Lang {
        Lang::new("en")
    }

    fn row<'a>(address: &str, symbolic: &str, text: &'a str) -> ExportRow<'a> {
        ExportRow {
            address: address.into(),
            symbolic: symbolic.into(),
            determined: String::new(),
            group: String::new(),
            data_type: "BOOL".into(),
            texts: Box::new(move |_| text.to_string()),
        }
    }

    #[test]
    fn a_fixed_address_column_lines_up_and_reads_back() {
        // PLC-063 acceptance.
        let f = ListFormat {
            row: vec![
                RowElement::Address(Length::Fixed {
                    width: 8,
                    right: false,
                }),
                RowElement::Separator("|".into()),
                RowElement::FunctionText(Length::Variable),
            ],
            ..ListFormat::default()
        };
        assert!(f.error().is_none());
        let s = PlcScheme::default();
        let out = text(
            &f,
            &s,
            &[row("I0.0", "", "Start"), row("I10.7", "", "Stop")],
            &[en()],
        );
        assert_eq!(out, "I0.0    |Start\nI10.7   |Stop\n");
        let back = read_cells(&f, &s, &read_text(&f, &out), &[en()]);
        assert_eq!(back.len(), 2);
        assert_eq!(
            (back[1].address.as_str(), back[1].texts[0].1.as_str()),
            ("I10.7", "Stop")
        );
        // A variable element needs a separator after it.
        let bad = ListFormat {
            row: vec![
                RowElement::Address(Length::Variable),
                RowElement::FunctionText(Length::Variable),
            ],
            ..ListFormat::default()
        };
        assert!(bad.error().is_some());
    }

    #[test]
    fn three_part_texts_in_three_languages_give_nine_columns() {
        // PLC-032 acceptance: part-major, language-minor.
        let langs = [Lang::new("en"), Lang::new("de"), Lang::new("fr")];
        let lengths = vec![Length::Variable; 9];
        let f = |l: &Lang| format!("a-{0}\nb-{0}\nc-{0}", l.0);
        let cells = text_fields(&f, &langs, &lengths);
        assert_eq!(
            cells,
            [
                "a-en", "a-de", "a-fr", "b-en", "b-de", "b-fr", "c-en", "c-de", "c-fr"
            ]
        );
        // Too many parts: the last field takes the rest with spaces; too long: on to the next.
        let two = vec![Length::Variable; 2];
        assert_eq!(
            text_fields(&|_| "a\nb\nc".into(), &[en()], &two),
            ["a", "b c"]
        );
        let short = vec![Length::Limited(3), Length::Limited(3)];
        assert_eq!(
            text_fields(&|_| "abcdef".into(), &[en()], &short),
            ["abc", "def"]
        );
    }

    #[test]
    fn identifier_byte_and_bit_columns() {
        let f = ListFormat {
            address: vec![
                AddressElement::Identifier(Length::Variable),
                AddressElement::Separator(" ".into()),
                AddressElement::Byte(Length::Variable),
                AddressElement::Separator(".".into()),
                AddressElement::Bit(Length::Variable),
            ],
            ..ListFormat::default()
        };
        let s = PlcScheme::default();
        assert_eq!(f.write_address(&s, "I4.3"), "I 4.3");
        assert_eq!(f.read_address(&s, "I 4.3").as_deref(), Some("I4.3"));
        assert_eq!(without_umlauts("Füllstand groß"), "Fuellstand gross");
    }

    #[test]
    fn importing_by_symbolic_address_overwrites_the_address() {
        // PLC-030 acceptance.
        let mut p = P::new(PageType::SchematicMultiLine);
        let x = p.point(
            DI,
            "A1",
            pt(0.0, 0.0),
            "1",
            &[
                (crate::plc::ADDRESS_KEY, t("I0.0")),
                (crate::plc::SYMBOLIC_ADDRESS_KEY, t("Start")),
            ],
        );
        let s = PlcScheme::default();
        let existing = rows(&p.s.doc, &c(), &en(), &Default::default(), &|_| s.clone());
        let imported = vec![
            Imported {
                address: "I2.0".into(),
                symbolic: "Start".into(),
                ..Imported::default()
            },
            Imported {
                address: "I3.0".into(),
                symbolic: "Spare".into(),
                data_type: "BOOL".into(),
                ..Imported::default()
            },
            Imported {
                address: "M1.0".into(),
                symbolic: "Flag".into(),
                ..Imported::default()
            },
        ];
        let o = ImportOptions {
            reference: Reference::Symbolic,
            ..ImportOptions::default()
        };
        let root = p.s.doc.get(p.page).unwrap().parent.unwrap();
        let to = Target {
            root,
            cpu: "",
            scheme: &s,
            existing: &existing,
        };
        let (changes, over, added) = synchronise(&p.s.doc, &to, &imported, &o, &en());
        assert_eq!((over, added), (1, 1), "M1.0 is no identifier of the scheme");
        p.s.commit("import", changes).unwrap();
        assert_eq!(p.o(x).text(crate::plc::ADDRESS_KEY), "I2.0");
        let after = rows(&p.s.doc, &c(), &en(), &Default::default(), &|_| s.clone());
        assert!(after.iter().any(|r| r.is_free() && r.address == "I3.0"));
    }
}
