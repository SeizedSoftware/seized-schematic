//! Spreadsheet templates (T5.28 part 2, ADR-0083; spec RPT-042): a workbook the user made
//! (XLSX or, with macros, XLSM) filled at its marker cells, everything else of it kept.
//!
//! The header, label and footer each start at the cell holding their marker. Values go
//! left to right from there, label rows downwards; the columns written are fitted to their
//! widest value. The sheet named after the output language is filled, else the first.
//! Several pages (a page break at each device tag change) each fill a copy of that sheet,
//! named after the page's device tag.

use std::collections::BTreeMap;

use crate::list_file::{CellValue, unzip, xml_escape, xml_unescape, zip};

/// The marker of the header's first cell.
pub const HEADER_MARKER: &str = "#header";
/// The marker of the first label's first cell.
pub const LABEL_MARKER: &str = "#label";
/// The marker of the footer's first cell.
pub const FOOTER_MARKER: &str = "#footer";

/// The marker cells a template is filled at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Markers {
    pub header: &'static str,
    pub label: &'static str,
    pub footer: &'static str,
}

/// Labeling templates (RPT-042).
pub const LABELING: Markers = Markers {
    header: HEADER_MARKER,
    label: LABEL_MARKER,
    footer: FOOTER_MARKER,
};

/// External editing templates (PRJ-059): the headers at `#H#`, the data rows at `###`,
/// the footers at `#F#`.
pub const EXTERNAL_EDITING: Markers = Markers {
    header: "#H#",
    label: "###",
    footer: "#F#",
};

/// One page's values: the header's, a row per label row, the footer's.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PageValues {
    /// The sheet's name for a page of its own (the device tag); empty: the template's.
    pub name: String,
    pub header: Vec<String>,
    pub labels: Vec<Vec<String>>,
    pub footer: Vec<String>,
    /// PRJ-059: the marker of each label column's format, where the template's format sheet
    /// defines it.
    pub formats: Vec<&'static str>,
    /// The first label rows that are automatic header data, in the `#HD#` format.
    pub header_rows: usize,
}

/// The formats an external editing template's format sheet can define (PRJ-059): the
/// objects' keys, properties a file cannot change and those it can, automatic header data.
pub const KEY_FORMAT: &str = "#ID#";
pub const READ_ONLY_FORMAT: &str = "#RO#";
pub const CHANGEABLE_FORMAT: &str = "#RW#";
pub const HEADER_DATA_FORMAT: &str = "#HD#";

/// The cell styles of the format sheet's markers: the first sheet but the filled one that
/// holds any, none when there is no such sheet.
fn formats_of(
    files: &[(String, Vec<u8>)],
    all: &[Sheet],
    filled: &Sheet,
    shared: &[String],
) -> BTreeMap<String, String> {
    all.iter()
        .filter(|s| s.path != filled.path)
        .filter_map(|s| {
            let (_, xml) = files.iter().find(|(n, _)| *n == s.path)?;
            let sheet = parse_sheet(&String::from_utf8_lossy(xml)).ok()?;
            let mut out = BTreeMap::new();
            for (r, (_, cells)) in &sheet.rows.rows {
                for (c, xml) in cells {
                    let text = cell_text(xml, shared).trim().to_uppercase();
                    let format = [
                        KEY_FORMAT,
                        READ_ONLY_FORMAT,
                        CHANGEABLE_FORMAT,
                        HEADER_DATA_FORMAT,
                    ];
                    if format.contains(&text.as_str())
                        && let Some(style) = sheet.rows.style(*r, *c)
                    {
                        out.insert(text, style);
                    }
                }
            }
            (!out.is_empty()).then_some(out)
        })
        .next()
        .unwrap_or_default()
}

/// A worksheet of the template: its name, its part's path and its relationship id.
#[derive(Debug, Clone)]
struct Sheet {
    name: String,
    path: String,
    sheet_id: u32,
}

fn attr(tag: &str, name: &str) -> Option<String> {
    let k = tag.find(&format!(" {name}=\""))? + name.len() + 3;
    let end = tag[k..].find('"')?;
    Some(xml_unescape(&tag[k..k + end]))
}

/// The tags `<name …>` in `xml`, each with its text up to `>`.
fn tags<'a>(xml: &'a str, name: &str) -> Vec<&'a str> {
    let open = format!("<{name} ");
    let mut out = Vec::new();
    let mut rest = xml;
    while let Some(k) = rest.find(&open) {
        let tail = &rest[k..];
        let end = tail.find('>').map_or(tail.len(), |e| e + 1);
        out.push(&tail[..end]);
        rest = &tail[end..];
    }
    out
}

fn sheets(files: &[(String, Vec<u8>)]) -> Result<Vec<Sheet>, String> {
    let text = |n: &str| {
        files
            .iter()
            .find(|(x, _)| x == n)
            .map(|(_, d)| String::from_utf8_lossy(d).into_owned())
    };
    let workbook = text("xl/workbook.xml").ok_or("the template has no workbook")?;
    let rels = text("xl/_rels/workbook.xml.rels").ok_or("the template has no relationships")?;
    let targets: BTreeMap<String, String> = tags(&rels, "Relationship")
        .into_iter()
        .filter_map(|t| Some((attr(t, "Id")?, attr(t, "Target")?)))
        .collect();
    let mut out = Vec::new();
    for t in tags(&workbook, "sheet") {
        let (Some(name), Some(id)) = (attr(t, "name"), attr(t, "r:id")) else {
            continue;
        };
        let Some(target) = targets.get(&id) else {
            continue;
        };
        let path = match target.strip_prefix('/') {
            Some(abs) => abs.to_string(),
            None => format!("xl/{target}"),
        };
        out.push(Sheet {
            name,
            path,
            sheet_id: attr(t, "sheetId").and_then(|s| s.parse().ok()).unwrap_or(0),
        });
    }
    if out.is_empty() {
        return Err("the template has no worksheet".into());
    }
    Ok(out)
}

fn col_of(r: &str) -> u32 {
    r.chars()
        .take_while(char::is_ascii_alphabetic)
        .fold(0u32, |n, ch| {
            n * 26 + (ch.to_ascii_uppercase() as u32 - 'A' as u32 + 1)
        })
}

fn col_name(mut k: u32) -> String {
    let mut s = String::new();
    while k > 0 {
        let r = (k - 1) % 26;
        s.insert(0, (b'A' + r as u8) as char);
        k = (k - 1) / 26;
    }
    s
}

/// A worksheet's rows: each row's own tag and its cells by column (1-based), as XML.
#[derive(Debug, Clone, Default)]
struct Rows {
    rows: BTreeMap<u32, (String, BTreeMap<u32, String>)>,
}

/// The parts of a worksheet: what precedes `<sheetData>`, the rows, what follows.
struct SheetXml {
    before: String,
    rows: Rows,
    after: String,
}

fn parse_sheet(xml: &str) -> Result<SheetXml, String> {
    let (before, rest) = if let Some(k) = xml.find("<sheetData/>") {
        (&xml[..k], ("", &xml[k + "<sheetData/>".len()..]))
    } else {
        let start = xml
            .find("<sheetData>")
            .ok_or("the worksheet has no sheet data")?;
        let end = xml
            .find("</sheetData>")
            .ok_or("the worksheet's data is not closed")?;
        (
            &xml[..start],
            (
                &xml[start + "<sheetData>".len()..end],
                &xml[end + "</sheetData>".len()..],
            ),
        )
    };
    let (data, after) = rest;
    let mut rows = Rows::default();
    let mut rest = data;
    while let Some(k) = rest.find("<row") {
        let tail = &rest[k..];
        let tag_end = tail.find('>').ok_or("broken row")? + 1;
        let tag = &tail[..tag_end];
        let (body, len) = if tag.ends_with("/>") {
            ("", tag_end)
        } else {
            let close = tail.find("</row>").ok_or("broken row")?;
            (&tail[tag_end..close], close + "</row>".len())
        };
        let r = attr(tag, "r").and_then(|r| r.parse().ok()).unwrap_or(0);
        let mut cells = BTreeMap::new();
        let mut cb = body;
        while let Some(c) = cb.find("<c") {
            let ct = &cb[c..];
            let ctag_end = ct.find('>').ok_or("broken cell")? + 1;
            let ctag = &ct[..ctag_end];
            let clen = if ctag.ends_with("/>") {
                ctag_end
            } else {
                ct.find("</c>").ok_or("broken cell")? + "</c>".len()
            };
            let col = attr(ctag, "r").map_or(0, |r| col_of(&r));
            cells.insert(col, ct[..clen].to_string());
            cb = &ct[clen..];
        }
        // The row's tag without its span, which the new cells may exceed.
        let own = tag.trim_end_matches("/>").trim_end_matches('>').to_string();
        let own = match own.find(" spans=\"") {
            Some(s) => {
                let e = own[s + 8..].find('"').map_or(own.len(), |e| s + 8 + e + 1);
                format!("{}{}", &own[..s], &own[e..])
            }
            None => own,
        };
        rows.rows.insert(r, (own, cells));
        rest = &tail[len..];
    }
    // A stale dimension would mislead the reader; spreadsheets recompute it.
    let before = match (before.find("<dimension "), before.find("<dimension")) {
        (Some(k), _) | (None, Some(k)) => {
            let e = before[k..].find("/>").map_or(before.len(), |e| k + e + 2);
            format!("{}{}", &before[..k], &before[e..])
        }
        _ => before.to_string(),
    };
    Ok(SheetXml {
        before,
        rows,
        after: after.to_string(),
    })
}

/// The text of a cell's XML, its shared string resolved.
fn cell_text(cell: &str, shared: &[String]) -> String {
    let tag_end = cell.find('>').unwrap_or(cell.len());
    let tag = &cell[..tag_end];
    let body = &cell[tag_end..];
    let v = || {
        body.split("<v>")
            .nth(1)
            .and_then(|v| v.split("</v>").next())
            .unwrap_or("")
    };
    match attr(tag, "t").as_deref() {
        Some("s") => v()
            .trim()
            .parse::<usize>()
            .ok()
            .and_then(|k| shared.get(k).cloned())
            .unwrap_or_default(),
        Some("inlineStr") => crate::list_file::texts_in(body),
        _ => xml_unescape(v()),
    }
}

impl Rows {
    /// Where `marker` stands, as (row, column); an error when it stands more than once.
    fn find(&self, marker: &str, shared: &[String]) -> Result<Option<(u32, u32)>, String> {
        self.find_by(marker, shared, |t| t.eq_ignore_ascii_case(marker))
    }

    /// [`Rows::find`] with the case kept: report markers are words a template's own texts
    /// use ("End").
    fn find_exact(&self, marker: &str, shared: &[String]) -> Result<Option<(u32, u32)>, String> {
        self.find_by(marker, shared, |t| t == marker)
    }

    fn find_by(
        &self,
        marker: &str,
        shared: &[String],
        is: impl Fn(&str) -> bool,
    ) -> Result<Option<(u32, u32)>, String> {
        let mut found = None;
        for (r, (_, cells)) in &self.rows {
            for (c, xml) in cells {
                if is(cell_text(xml, shared).trim()) {
                    if found.is_some() {
                        return Err(format!("The template holds {marker} more than once"));
                    }
                    found = Some((*r, *c));
                }
            }
        }
        Ok(found)
    }

    /// The style of the cell at `(r, c)`, if any.
    fn style(&self, r: u32, c: u32) -> Option<String> {
        let xml = self.rows.get(&r)?.1.get(&c)?;
        let tag_end = xml.find('>').unwrap_or(xml.len());
        attr(&xml[..tag_end], "s")
    }

    /// Gives the cell at `(r, c)` style `style`.
    fn set_style(&mut self, r: u32, c: u32, style: &str) {
        let Some(xml) = self.rows.get_mut(&r).and_then(|row| row.1.get_mut(&c)) else {
            return;
        };
        let tag_end = xml.find('>').unwrap_or(xml.len());
        *xml = match attr(&xml[..tag_end], "s") {
            Some(old) => xml.replacen(&format!(" s=\"{old}\""), &format!(" s=\"{style}\""), 1),
            None => xml.replacen("<c ", &format!("<c s=\"{style}\" "), 1),
        };
    }

    /// `values` from `(r, c)` rightwards, each cell keeping its style, else `style`.
    fn put(&mut self, r: u32, c: u32, values: &[String], style: Option<&str>) {
        for (k, v) in values.iter().enumerate() {
            self.put_cell(r, c + k as u32, &CellValue::Text(v.clone()), style);
        }
    }

    fn put_cell(&mut self, r: u32, col: u32, v: &CellValue, style: Option<&str>) {
        let s = self.style(r, col).or_else(|| style.map(str::to_string));
        let s = s.map_or_else(String::new, |s| format!(" s=\"{s}\""));
        let xml = v.to_xml(&format!("{}{r}", col_name(col)), &s);
        let row = self
            .rows
            .entry(r)
            .or_insert_with(|| (format!("<row r=\"{r}\""), BTreeMap::new()));
        row.1.insert(col, xml);
    }

    /// Moves row `from` to row `to`, its cells' references with it; `to` must be free.
    fn move_row(&mut self, from: u32, to: u32) {
        let Some((own, cells)) = self.rows.remove(&from) else {
            return;
        };
        let moved: BTreeMap<u32, String> = cells
            .into_iter()
            .map(|(col, xml)| {
                (
                    col,
                    xml.replacen(
                        &format!("{}{from}\"", col_name(col)),
                        &format!("{}{to}\"", col_name(col)),
                        1,
                    ),
                )
            })
            .collect();
        self.rows.insert(
            to,
            (
                own.replacen(&format!("r=\"{from}\""), &format!("r=\"{to}\""), 1),
                moved,
            ),
        );
    }

    fn to_xml(&self) -> String {
        let mut s = String::from("<sheetData>");
        for (own, cells) in self.rows.values() {
            s.push_str(own);
            s.push('>');
            for xml in cells.values() {
                s.push_str(xml);
            }
            s.push_str("</row>");
        }
        s.push_str("</sheetData>");
        s
    }
}

/// `before` with the columns in `widths` (1-based, in characters) fitted: template columns
/// overlapping them give way.
fn fit_columns(before: &str, widths: &BTreeMap<u32, usize>) -> String {
    if widths.is_empty() {
        return before.to_string();
    }
    let mut kept: Vec<String> = Vec::new();
    let (head, tail) = match (before.find("<cols>"), before.find("</cols>")) {
        (Some(s), Some(e)) => {
            for t in tags(&before[s..e], "col") {
                let min = attr(t, "min")
                    .and_then(|v| v.parse::<u32>().ok())
                    .unwrap_or(0);
                let max = attr(t, "max")
                    .and_then(|v| v.parse::<u32>().ok())
                    .unwrap_or(0);
                if !widths.keys().any(|c| (min..=max).contains(c)) {
                    kept.push(t.to_string());
                }
            }
            (
                before[..s].to_string(),
                before[e + "</cols>".len()..].to_string(),
            )
        }
        _ => (before.to_string(), String::new()),
    };
    let mut cols = String::from("<cols>");
    for t in kept {
        cols.push_str(&t);
    }
    for (c, w) in widths {
        cols.push_str(&format!(
            "<col min=\"{c}\" max=\"{c}\" width=\"{}\" customWidth=\"1\"/>",
            (*w).clamp(4, 120) + 2
        ));
    }
    cols.push_str("</cols>");
    format!("{head}{cols}{tail}")
}

/// The sheet `values` fill: the template sheet `xml` with the markers' values written.
fn fill_sheet(
    xml: &str,
    shared: &[String],
    values: &PageValues,
    markers: &Markers,
    formats: &BTreeMap<String, String>,
) -> Result<String, String> {
    let mut s = parse_sheet(xml)?;
    let header = s.rows.find(markers.header, shared)?;
    let label = s.rows.find(markers.label, shared)?;
    let footer = s.rows.find(markers.footer, shared)?;
    for (used, at, marker) in [
        (!values.header.is_empty(), header, markers.header),
        (!values.labels.is_empty(), label, markers.label),
        (!values.footer.is_empty(), footer, markers.footer),
    ] {
        if used && at.is_none() {
            return Err(format!("The template lacks the marker {marker}"));
        }
    }
    let mut widths: BTreeMap<u32, usize> = BTreeMap::new();
    let mut note = |c: u32, vals: &[String]| {
        for (k, v) in vals.iter().enumerate() {
            let w = v.lines().map(|l| l.chars().count()).max().unwrap_or(0);
            let e = widths.entry(c + k as u32).or_default();
            *e = (*e).max(w);
        }
    };
    // Markers of unused groups are cleared.
    for (at, vals) in [(header, &values.header), (footer, &values.footer)] {
        if let Some((r, c)) = at {
            let style = s.rows.style(r, c);
            let vals = if vals.is_empty() {
                vec![String::new()]
            } else {
                vals.clone()
            };
            s.rows.put(r, c, &vals, style.as_deref());
            note(c, &vals);
        }
    }
    if let Some((r, c)) = label {
        let style = s.rows.style(r, c);
        // A footer below the labels moves down with them.
        if let Some((fr, _)) = footer.filter(|(fr, _)| *fr > r)
            && values.labels.len() > 1
        {
            let shift = values.labels.len() as u32 - 1;
            s.rows.move_row(fr, fr + shift);
        }
        if values.labels.is_empty() {
            s.rows.put(r, c, &[String::new()], style.as_deref());
        }
        for (k, row) in values.labels.iter().enumerate() {
            let r = r + k as u32;
            s.rows.put(r, c, row, style.as_deref());
            for col in 0..row.len() {
                let format = if k < values.header_rows {
                    Some(&HEADER_DATA_FORMAT)
                } else {
                    values.formats.get(col)
                };
                if let Some(style) = format.and_then(|f| formats.get(*f)) {
                    s.rows.set_style(r, c + col as u32, style);
                }
            }
            note(c, row);
        }
    }
    Ok(format!(
        "{}{}{}",
        fit_columns(&s.before, &widths),
        s.rows.to_xml(),
        s.after
    ))
}

/// The workbook's shared strings, in order.
fn shared_strings(files: &[(String, Vec<u8>)]) -> Vec<String> {
    files
        .iter()
        .find(|(x, _)| x == "xl/sharedStrings.xml")
        .map(|(_, d)| {
            String::from_utf8_lossy(d)
                .split("<si")
                .skip(1)
                .map(crate::list_file::texts_in)
                .collect()
        })
        .unwrap_or_default()
}

/// The sheet of the template the output language fills (RPT-042): the first sheet named
/// one of `langs` in their order, else the first sheet.
fn sheet_for<'a>(all: &'a [Sheet], langs: &[String]) -> &'a Sheet {
    langs
        .iter()
        .find_map(|l| {
            all.iter().find(|s| {
                s.name.eq_ignore_ascii_case(l)
                    || s.name
                        .replace('-', "_")
                        .eq_ignore_ascii_case(&l.replace('-', "_"))
            })
        })
        .unwrap_or(&all[0])
}

/// Template `template` filled with `pages` (RPT-042): the sheet of the first of `langs`
/// found gets the first page; every further page fills a copy of it, after it, named after
/// the page's device tag.
pub fn fill(template: &[u8], pages: &[PageValues], langs: &[String]) -> Result<Vec<u8>, String> {
    fill_with(template, pages, langs, &LABELING)
}

/// [`fill`] at `markers`.
pub fn fill_with(
    template: &[u8],
    pages: &[PageValues],
    langs: &[String],
    markers: &Markers,
) -> Result<Vec<u8>, String> {
    let mut files = unzip(template)?;
    let all = sheets(&files)?;
    let target = sheet_for(&all, langs).clone();
    let get = |files: &[(String, Vec<u8>)], n: &str| {
        files
            .iter()
            .find(|(x, _)| x == n)
            .map(|(_, d)| String::from_utf8_lossy(d).into_owned())
    };
    let shared = shared_strings(&files);
    let xml = get(&files, &target.path).ok_or("the template's worksheet is missing")?;
    let empty = [PageValues::default()];
    let pages = if pages.is_empty() { &empty[..] } else { pages };
    let formats = formats_of(&files, &all, &target, &shared);
    let filled: Vec<String> = pages
        .iter()
        .map(|p| fill_sheet(&xml, &shared, p, markers, &formats))
        .collect::<Result<_, _>>()?;
    let set = |files: &mut Vec<(String, Vec<u8>)>, n: &str, data: Vec<u8>| match files
        .iter_mut()
        .find(|(x, _)| x == n)
    {
        Some(f) => f.1 = data,
        None => files.push((n.to_string(), data)),
    };
    set(&mut files, &target.path, filled[0].clone().into_bytes());
    if pages.len() > 1 {
        let mut workbook = get(&files, "xl/workbook.xml").unwrap_or_default();
        let mut rels = get(&files, "xl/_rels/workbook.xml.rels").unwrap_or_default();
        let mut types = get(&files, "[Content_Types].xml").unwrap_or_default();
        let mut next_id = all.iter().map(|s| s.sheet_id).max().unwrap_or(0) + 1;
        let mut taken: Vec<String> = all.iter().map(|s| s.name.to_lowercase()).collect();
        let mut entries = String::new();
        let name_of = |p: &PageValues, k: usize, taken: &mut Vec<String>| {
            let base: String = if p.name.trim().is_empty() {
                format!("{} {}", target.name, k + 1)
            } else {
                p.name.clone()
            }
            .chars()
            .filter(|c| !matches!(c, '[' | ']' | ':' | '*' | '?' | '/' | '\\'))
            .take(31)
            .collect();
            let mut n = base.clone();
            let mut m = 2;
            while taken.contains(&n.to_lowercase()) {
                let suffix = format!(" ({m})");
                n = format!(
                    "{}{suffix}",
                    base.chars().take(31 - suffix.len()).collect::<String>()
                );
                m += 1;
            }
            taken.push(n.to_lowercase());
            n
        };
        // The first page renames the template's sheet after its device tag.
        if !pages[0].name.trim().is_empty() {
            taken.retain(|t| *t != target.name.to_lowercase());
            let n = name_of(&pages[0], 0, &mut taken);
            workbook = workbook.replacen(
                &format!("name=\"{}\"", xml_escape(&target.name)),
                &format!("name=\"{}\"", xml_escape(&n)),
                1,
            );
        }
        for (k, (p, xml)) in pages.iter().zip(&filled).enumerate().skip(1) {
            let path = format!("xl/worksheets/labeling{k}.xml");
            let rid = format!("rIdLabeling{k}");
            let n = name_of(p, k, &mut taken);
            entries.push_str(&format!(
                "<sheet name=\"{}\" sheetId=\"{next_id}\" r:id=\"{rid}\"/>",
                xml_escape(&n)
            ));
            next_id += 1;
            rels = rels.replace(
                "</Relationships>",
                &format!("<Relationship Id=\"{rid}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet\" Target=\"worksheets/labeling{k}.xml\"/></Relationships>"),
            );
            types = types.replace(
                "</Types>",
                &format!("<Override PartName=\"/{path}\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml\"/></Types>"),
            );
            set(&mut files, &path, xml.clone().into_bytes());
            // The copies share the template sheet's relationships (drawings, printer
            // settings) where it has some.
            let own_rels = format!(
                "xl/worksheets/_rels/{}.rels",
                target.path.rsplit('/').next().unwrap_or("")
            );
            if let Some(r) = get(&files, &own_rels) {
                set(
                    &mut files,
                    &format!("xl/worksheets/_rels/labeling{k}.xml.rels"),
                    r.into_bytes(),
                );
            }
        }
        // The copies follow the filled sheet.
        let anchor = format!("r:id=\"{}\"", {
            let rels_now = get(&files, "xl/_rels/workbook.xml.rels").unwrap_or_default();
            tags(&rels_now, "Relationship")
                .into_iter()
                .find(|t| {
                    attr(t, "Target").is_some_and(|x| {
                        target
                            .path
                            .ends_with(x.trim_start_matches('/').trim_start_matches("xl/"))
                    })
                })
                .and_then(|t| attr(t, "Id"))
                .unwrap_or_default()
        });
        if let Some(k) = workbook.find(&anchor) {
            let end = workbook[k..]
                .find("/>")
                .map_or(workbook.len(), |e| k + e + 2);
            workbook.insert_str(end, &entries);
        } else {
            workbook = workbook.replace("</sheets>", &format!("{entries}</sheets>"));
        }
        set(&mut files, "xl/workbook.xml", workbook.into_bytes());
        set(&mut files, "xl/_rels/workbook.xml.rels", rels.into_bytes());
        set(&mut files, "[Content_Types].xml", types.into_bytes());
    }
    // Formulas computed for the template would be stale.
    files.retain(|(n, _)| n != "xl/calcChain.xml");
    let refs: Vec<(&str, Vec<u8>)> = files.iter().map(|(n, d)| (n.as_str(), d.clone())).collect();
    Ok(zip(&refs))
}

/// A report as the processing XML holds it (ADR-0170): the project's name, the export's
/// date and time, and each row's keywords.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ReportData {
    /// The report type's key (`wire_list`, ...).
    pub kind: String,
    pub project: String,
    pub date: String,
    pub time: String,
    pub rows: Vec<BTreeMap<String, String>>,
}

/// Reads a report's processing XML (ADR-0170).
pub fn report_data(xml: &str) -> Result<ReportData, String> {
    let d = roxmltree::Document::parse(xml).map_err(|e| e.to_string())?;
    let root = d.root_element();
    if root.tag_name().name() != "report" {
        return Err("not a report's processing XML".into());
    }
    let a = |n: &str| root.attribute(n).unwrap_or_default().to_string();
    Ok(ReportData {
        kind: a("type"),
        project: a("project"),
        date: a("date"),
        time: a("time"),
        rows: root
            .children()
            .filter(|r| r.has_tag_name("row"))
            .map(|r| {
                r.children()
                    .filter(roxmltree::Node::is_element)
                    .map(|c| {
                        (
                            c.tag_name().name().to_string(),
                            c.text().unwrap_or_default().to_string(),
                        )
                    })
                    .collect()
            })
            .collect(),
    })
}

/// The start and end markers of a report template's data columns (ADR-0170).
pub const START_MARKER: &str = "START";
pub const END_MARKER: &str = "END";

/// `text` with each `$keyword$` replaced: `$project$`, `$date$` and `$time$` from `data`,
/// any other from `row`, as empty text when the row lacks it; outside the data row
/// (`row` none) other keywords stay as they are.
fn substitute(text: &str, data: &ReportData, row: Option<&BTreeMap<String, String>>) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(k) = rest.find('$') {
        out.push_str(&rest[..k]);
        let tail = &rest[k + 1..];
        let token = tail
            .find('$')
            .map(|e| &tail[..e])
            .filter(|t| !t.is_empty() && t.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'));
        let Some(t) = token else {
            out.push('$');
            rest = tail;
            continue;
        };
        let value = match t {
            "project" => Some(data.project.clone()),
            "date" => Some(data.date.clone()),
            "time" => Some(data.time.clone()),
            _ => row.map(|r| r.get(t).cloned().unwrap_or_default()),
        };
        match value {
            Some(v) => out.push_str(&v),
            None => {
                out.push('$');
                out.push_str(t);
                out.push('$');
            }
        }
        rest = &tail[t.len() + 1..];
    }
    out.push_str(rest);
    out
}

/// Report template `template` filled with `data` (ADR-0170; spec HDOC-051): the first
/// sheet's `$project$`, `$date$` and `$time$` replaced; the row below the `START` and `END`
/// markers repeated for each report row between their columns, its `$keyword$`s filled; the
/// markers cleared and the rows below moved down.
pub fn fill_report(template: &[u8], data: &ReportData) -> Result<Vec<u8>, String> {
    let mut files = unzip(template)?;
    let sheet = sheets(&files)?.remove(0);
    let shared = shared_strings(&files);
    let xml = files
        .iter()
        .find(|(x, _)| *x == sheet.path)
        .map(|(_, d)| String::from_utf8_lossy(d).into_owned())
        .ok_or("the template's worksheet is missing")?;
    let mut s = parse_sheet(&xml)?;
    let (Some((mr, first)), Some((er, last))) = (
        s.rows.find_exact(START_MARKER, &shared)?,
        s.rows.find_exact(END_MARKER, &shared)?,
    ) else {
        return Err(format!(
            "The template needs the markers {START_MARKER} and {END_MARKER}"
        ));
    };
    if mr != er || last < first {
        return Err(format!(
            "{START_MARKER} must stand left of {END_MARKER} in the same row"
        ));
    }
    let data_row = mr + 1;
    // The data row's cells: their text and style.
    let cells: Vec<(u32, String, Option<String>)> = (first..=last)
        .map(|c| {
            let text = s
                .rows
                .rows
                .get(&data_row)
                .and_then(|r| r.1.get(&c))
                .map(|x| cell_text(x, &shared))
                .unwrap_or_default();
            (c, text, s.rows.style(data_row, c))
        })
        .collect();
    // The variables elsewhere.
    let mut fixed: Vec<(u32, u32, String)> = Vec::new();
    for (r, (_, row)) in &s.rows.rows {
        for (c, x) in row {
            if *r == data_row && (first..=last).contains(c) {
                continue;
            }
            let t = cell_text(x, &shared);
            if t.contains('$') {
                let v = substitute(&t, data, None);
                if v != t {
                    fixed.push((*r, *c, v));
                }
            }
        }
    }
    for (r, c, v) in fixed {
        s.rows.put(r, c, &[v], None);
    }
    if let Some(row) = s.rows.rows.get_mut(&mr) {
        row.1.remove(&first);
        row.1.remove(&last);
    }
    // The rows below the data row make room for the further report rows.
    let extra = data.rows.len().saturating_sub(1) as u32;
    if extra > 0 {
        let below: Vec<u32> = s
            .rows
            .rows
            .range(data_row + 1..)
            .map(|(r, _)| *r)
            .rev()
            .collect();
        for r in below {
            s.rows.move_row(r, r + extra);
        }
    }
    if data.rows.is_empty()
        && let Some(row) = s.rows.rows.get_mut(&data_row)
    {
        row.1.retain(|c, _| !(first..=last).contains(c));
    }
    for (k, row) in data.rows.iter().enumerate() {
        let r = data_row + k as u32;
        for (c, text, style) in &cells {
            let v = substitute(text, data, Some(row));
            // A cell of one keyword that is a number can be reckoned with in the workbook.
            let alone = text
                .strip_prefix('$')
                .and_then(|t| t.strip_suffix('$'))
                .is_some_and(seized_core::harness_report_cells::numeric);
            let v = if alone {
                CellValue::number(v)
            } else {
                CellValue::Text(v)
            };
            s.rows.put_cell(r, *c, &v, style.as_deref());
        }
    }
    let filled = format!("{}{}{}", s.before, s.rows.to_xml(), s.after);
    for f in files.iter_mut().filter(|(n, _)| *n == sheet.path) {
        f.1 = filled.clone().into_bytes();
    }
    files.retain(|(n, _)| n != "xl/calcChain.xml");
    let refs: Vec<(&str, Vec<u8>)> = files.iter().map(|(n, d)| (n.as_str(), d.clone())).collect();
    Ok(zip(&refs))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::list_file::{read_xlsx, write_xlsx};

    #[test]
    fn a_bom_template_is_filled_with_the_project_and_a_row_per_report_row() {
        // HDOC-051 AC, HDOC-052 AC.
        let template = write_xlsx(&[(
            "BOM",
            vec![
                vec!["Project".into(), "$project$".into(), "$date$ $time$".into()],
                vec![String::new(), START_MARKER.into(), END_MARKER.into()],
                vec![
                    "Part".into(),
                    "$part_number$".into(),
                    "$cross_section$ mm²".into(),
                ],
                vec!["Price in $".into(), "End".into()],
            ],
        )]);
        let xml = "<?xml version=\"1.0\"?><report type=\"cable\" name=\"C\" project=\"Car\" date=\"2026-11-24\" time=\"17:05\">\
            <row kind=\"main\"><part_number>C-2</part_number><cross_section></cross_section></row>\
            <row kind=\"sub\"><part_number></part_number><cross_section>0.5</cross_section></row>\
            <row kind=\"sub\"><part_number></part_number><cross_section>0.75</cross_section></row>\
            </report>";
        let data = report_data(xml).unwrap();
        let out = read_xlsx(&fill_report(&template, &data).unwrap()).unwrap();
        assert_eq!(out[0], ["Project", "Car", "2026-11-24 17:05"]);
        assert!(out[1].iter().all(String::is_empty), "{:?}", out[1]);
        // Only the columns from START to END repeat.
        assert_eq!(out[2], ["Part", "C-2", " mm²"]);
        assert_eq!(out[3], ["", "", "0.5 mm²"]);
        assert_eq!(out[4], ["", "", "0.75 mm²"]);
        assert_eq!(out[5], ["Price in $", "End"], "the rows below move down");
        // HDOC-052: a keyword alone in its cell is a number there, a part number is text.
        let row = |cells: [&str; 3]| cells.map(String::from).to_vec();
        let plain = write_xlsx(&[(
            "BOM",
            vec![
                row([START_MARKER, "", END_MARKER]),
                row(["$cross_section$", "$part_number$", "$cross_section$ mm²"]),
            ],
        )]);
        let digits = xml.replace("C-2", "4711");
        let filled = fill_report(&plain, &report_data(&digits).unwrap()).unwrap();
        let files = unzip(&filled).unwrap();
        let sheet = files
            .iter()
            .find(|(n, _)| n.ends_with("sheet1.xml"))
            .unwrap();
        let sheet = String::from_utf8_lossy(&sheet.1);
        assert!(sheet.contains("<c r=\"A3\"><v>0.5</v></c>"), "{sheet}");
        assert!(sheet.contains(">4711</t>"), "{sheet}");
        assert!(sheet.contains(">0.5 mm²</t>"), "{sheet}");
        let none = write_xlsx(&[("BOM", vec![vec!["$project$".to_string()]])]);
        assert!(fill_report(&none, &data).is_err());
    }

    #[test]
    fn the_format_sheet_formats_the_columns_and_the_header_data() {
        // PRJ-059: styles 1 to 4 stand on the format sheet at the four markers.
        let row = |cells: &[&str]| cells.iter().map(|c| c.to_string()).collect::<Vec<_>>();
        let book = write_xlsx(&[
            ("Data", vec![row(&["#H#"]), row(&["###"])]),
            (
                "Formats",
                vec![row(&[
                    KEY_FORMAT,
                    READ_ONLY_FORMAT,
                    CHANGEABLE_FORMAT,
                    HEADER_DATA_FORMAT,
                ])],
            ),
        ]);
        let files: Vec<(String, Vec<u8>)> = unzip(&book)
            .unwrap()
            .into_iter()
            .map(|(n, d)| {
                if n != "xl/worksheets/sheet2.xml" {
                    return (n, d);
                }
                let mut xml = String::from_utf8(d).unwrap();
                for (style, cell) in ["A1", "B1", "C1", "D1"].iter().enumerate() {
                    let tag = format!("<c r=\"{cell}\"");
                    assert!(xml.contains(&tag), "{xml}");
                    let from = xml.find(&tag).unwrap() + tag.len();
                    xml.insert_str(from, &format!(" s=\"{}\"", style + 1));
                }
                (n, xml.into_bytes())
            })
            .collect();
        let refs: Vec<(&str, Vec<u8>)> =
            files.iter().map(|(n, d)| (n.as_str(), d.clone())).collect();
        let page = PageValues {
            header: row(&["Key", "DT", "Text"]),
            labels: vec![row(&["#keys", "a", "b"]), row(&["17/1", "-K1", "Motor"])],
            formats: vec![KEY_FORMAT, READ_ONLY_FORMAT, CHANGEABLE_FORMAT],
            header_rows: 1,
            ..PageValues::default()
        };
        let out = fill_with(&zip(&refs), &[page], &[], &EXTERNAL_EDITING).unwrap();
        let files = unzip(&out).unwrap();
        let (_, xml) = files
            .iter()
            .find(|(n, _)| n == "xl/worksheets/sheet1.xml")
            .unwrap();
        let sheet = parse_sheet(&String::from_utf8_lossy(xml)).unwrap();
        let styles = |r: u32| -> Vec<Option<String>> {
            let (_, cells) = &sheet.rows.rows[&r];
            cells.keys().map(|c| sheet.rows.style(r, *c)).collect()
        };
        let s = |n: &str| Some(n.to_string());
        let (first, _) = sheet.rows.rows.first_key_value().unwrap();
        assert_eq!(styles(first + 1), [s("4"), s("4"), s("4")]);
        assert_eq!(styles(first + 2), [s("1"), s("2"), s("3")]);
    }

    fn template() -> Vec<u8> {
        // Five language sheets, each with its markers (RPT-042 acceptance).
        let sheet = |title: &str| {
            (
                title.to_string(),
                vec![
                    vec!["Title".to_string(), HEADER_MARKER.to_string()],
                    vec![String::new(), LABEL_MARKER.to_string()],
                    vec![String::new(), FOOTER_MARKER.to_string()],
                ],
            )
        };
        write_xlsx(&[
            sheet("de_DE"),
            sheet("en_US"),
            sheet("fr_FR"),
            sheet("es_ES"),
            sheet("it_IT"),
        ])
    }

    fn sheet_rows(bytes: &[u8], path: &str) -> Vec<Vec<String>> {
        // The first sheet's reader, pointed at another sheet by renaming it.
        let files: Vec<(String, Vec<u8>)> = unzip(bytes)
            .unwrap()
            .into_iter()
            .map(|(n, d)| {
                if n == path {
                    ("xl/worksheets/sheet1.xml".to_string(), d)
                } else if n == "xl/worksheets/sheet1.xml" {
                    ("xl/worksheets/original.xml".to_string(), d)
                } else {
                    (n, d)
                }
            })
            .collect();
        let refs: Vec<(&str, Vec<u8>)> =
            files.iter().map(|(n, d)| (n.as_str(), d.clone())).collect();
        read_xlsx(&zip(&refs)).unwrap()
    }

    #[test]
    fn the_language_sheet_is_filled_at_its_markers() {
        let page = PageValues {
            name: String::new(),
            header: vec!["Project P".into()],
            labels: vec![
                vec!["-K1".into(), "A1".into()],
                vec!["-K2".into(), "A2".into()],
            ],
            footer: vec!["end".into()],
            ..PageValues::default()
        };
        let out = fill(&template(), &[page], &["en_US".into()]).unwrap();
        let en = sheet_rows(&out, "xl/worksheets/sheet2.xml");
        assert_eq!(en[0], ["Title", "Project P"]);
        assert_eq!(en[1], ["", "-K1", "A1"]);
        assert_eq!(en[2], ["", "-K2", "A2"]);
        assert_eq!(en[3], ["", "end"], "the footer moved below the labels");
        // The other language sheets keep their markers.
        let de = sheet_rows(&out, "xl/worksheets/sheet1.xml");
        assert_eq!(de[1][1], LABEL_MARKER);
        // An unknown language fills the first sheet.
        let out = fill(&template(), &[PageValues::default()], &["xx".into()]).unwrap();
        assert_eq!(
            sheet_rows(&out, "xl/worksheets/sheet1.xml")[1]
                .get(1)
                .map(String::as_str),
            Some("")
        );
    }

    #[test]
    fn pages_fill_copies_named_after_their_device_tags() {
        let page = |dt: &str| PageValues {
            name: dt.into(),
            header: Vec::new(),
            labels: vec![vec![dt.into()]],
            footer: Vec::new(),
            ..PageValues::default()
        };
        let out = fill(&template(), &[page("-X1"), page("-X2")], &["de_DE".into()]).unwrap();
        let files = unzip(&out).unwrap();
        let workbook = files
            .iter()
            .find(|(n, _)| n == "xl/workbook.xml")
            .map(|(_, d)| String::from_utf8_lossy(d).into_owned())
            .unwrap();
        assert!(workbook.contains("name=\"-X1\""), "{workbook}");
        assert!(workbook.contains("name=\"-X2\""));
        let copy = sheet_rows(&out, "xl/worksheets/labeling1.xml");
        assert_eq!(copy[1][1], "-X2");
        // A marker twice, or missing for a used group, is refused.
        let twice = write_xlsx(&[(
            "s",
            vec![vec![LABEL_MARKER.to_string(), LABEL_MARKER.to_string()]],
        )]);
        assert!(fill(&twice, &[page("-X1")], &[]).is_err());
        let none = write_xlsx(&[("s", vec![vec!["x".to_string()]])]);
        assert!(fill(&none, &[page("-X1")], &[]).is_err());
    }
}
