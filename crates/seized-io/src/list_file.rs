//! Assignment list files (T4.25 part 2, ADR-0061; spec PLC-030, PLC-031, PLC-061): text in
//! the scheme's character set, and XLSX workbooks of one sheet.

use seized_core::plc_list_format::Charset;

/// OEM code page 852, bytes 0x80–0xFF.
const CP852: [char; 128] = [
    '\u{00c7}', '\u{00fc}', '\u{00e9}', '\u{00e2}', '\u{00e4}', '\u{016f}', '\u{0107}', '\u{00e7}',
    '\u{0142}', '\u{00eb}', '\u{0150}', '\u{0151}', '\u{00ee}', '\u{0179}', '\u{00c4}', '\u{0106}',
    '\u{00c9}', '\u{0139}', '\u{013a}', '\u{00f4}', '\u{00f6}', '\u{013d}', '\u{013e}', '\u{015a}',
    '\u{015b}', '\u{00d6}', '\u{00dc}', '\u{0164}', '\u{0165}', '\u{0141}', '\u{00d7}', '\u{010d}',
    '\u{00e1}', '\u{00ed}', '\u{00f3}', '\u{00fa}', '\u{0104}', '\u{0105}', '\u{017d}', '\u{017e}',
    '\u{0118}', '\u{0119}', '\u{00ac}', '\u{017a}', '\u{010c}', '\u{015f}', '\u{00ab}', '\u{00bb}',
    '\u{2591}', '\u{2592}', '\u{2593}', '\u{2502}', '\u{2524}', '\u{00c1}', '\u{00c2}', '\u{011a}',
    '\u{015e}', '\u{2563}', '\u{2551}', '\u{2557}', '\u{255d}', '\u{017b}', '\u{017c}', '\u{2510}',
    '\u{2514}', '\u{2534}', '\u{252c}', '\u{251c}', '\u{2500}', '\u{253c}', '\u{0102}', '\u{0103}',
    '\u{255a}', '\u{2554}', '\u{2569}', '\u{2566}', '\u{2560}', '\u{2550}', '\u{256c}', '\u{00a4}',
    '\u{0111}', '\u{0110}', '\u{010e}', '\u{00cb}', '\u{010f}', '\u{0147}', '\u{00cd}', '\u{00ce}',
    '\u{011b}', '\u{2518}', '\u{250c}', '\u{2588}', '\u{2584}', '\u{0162}', '\u{016e}', '\u{2580}',
    '\u{00d3}', '\u{00df}', '\u{00d4}', '\u{0143}', '\u{0144}', '\u{0148}', '\u{0160}', '\u{0161}',
    '\u{0154}', '\u{00da}', '\u{0155}', '\u{0170}', '\u{00fd}', '\u{00dd}', '\u{0163}', '\u{00b4}',
    '\u{00ad}', '\u{02dd}', '\u{02db}', '\u{02c7}', '\u{02d8}', '\u{00a7}', '\u{00f7}', '\u{00b8}',
    '\u{00b0}', '\u{00a8}', '\u{02d9}', '\u{0171}', '\u{0158}', '\u{0159}', '\u{25a0}', '\u{00a0}',
];

/// `text` in character set `c` (PLC-061): Windows-1252 for ANSI, code page 852 for ASCII
/// (OEM 852), UTF-8 for Unicode. Characters a set lacks become "?".
pub fn encode(text: &str, c: Charset) -> Vec<u8> {
    match c {
        Charset::Unicode => text.as_bytes().to_vec(),
        // encoding_rs writes unmappable characters as HTML entities: "?" instead.
        Charset::Ansi => text
            .chars()
            .map(|ch| {
                let mut buf = [0u8; 4];
                let (one, _, bad) = encoding_rs::WINDOWS_1252.encode(ch.encode_utf8(&mut buf));
                if bad { b'?' } else { one[0] }
            })
            .collect(),
        Charset::Oem852 => text
            .chars()
            .map(|ch| {
                if (ch as u32) < 0x80 {
                    ch as u8
                } else {
                    CP852
                        .iter()
                        .position(|x| *x == ch)
                        .map_or(b'?', |k| 0x80 + k as u8)
                }
            })
            .collect(),
    }
}

/// `bytes` read in character set `c` (PLC-030); a UTF-8 byte order mark is dropped.
pub fn decode(bytes: &[u8], c: Charset) -> String {
    match c {
        Charset::Unicode => {
            let b = bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(bytes);
            String::from_utf8_lossy(b).into_owned()
        }
        Charset::Ansi => encoding_rs::WINDOWS_1252.decode(bytes).0.into_owned(),
        Charset::Oem852 => bytes
            .iter()
            .map(|b| {
                if *b < 0x80 {
                    *b as char
                } else {
                    CP852[(*b - 0x80) as usize]
                }
            })
            .collect(),
    }
}

fn crc32(data: &[u8]) -> u32 {
    let mut c = !0u32;
    for b in data {
        c ^= u32::from(*b);
        for _ in 0..8 {
            c = if c & 1 != 0 {
                (c >> 1) ^ 0xedb8_8320
            } else {
                c >> 1
            };
        }
    }
    !c
}

/// A ZIP archive of `files`, stored without compression.
pub fn zip(files: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut central = Vec::new();
    for (name, data) in files {
        let offset = out.len() as u32;
        let crc = crc32(data);
        let size = data.len() as u32;
        let header = |sig: u32, central: bool| {
            let mut h = Vec::new();
            h.extend(sig.to_le_bytes());
            if central {
                h.extend(20u16.to_le_bytes());
            }
            h.extend(20u16.to_le_bytes()); // version needed
            h.extend(0u16.to_le_bytes()); // flags
            h.extend(0u16.to_le_bytes()); // stored
            h.extend(0u32.to_le_bytes()); // time and date
            h.extend(crc.to_le_bytes());
            h.extend(size.to_le_bytes());
            h.extend(size.to_le_bytes());
            h.extend((name.len() as u16).to_le_bytes());
            h.extend(0u16.to_le_bytes()); // extra
            if central {
                h.extend(0u16.to_le_bytes()); // comment
                h.extend(0u16.to_le_bytes()); // disk
                h.extend(0u16.to_le_bytes()); // internal attributes
                h.extend(0u32.to_le_bytes()); // external attributes
                h.extend(offset.to_le_bytes());
            }
            h.extend(name.as_bytes());
            h
        };
        out.extend(header(0x0403_4b50, false));
        out.extend(data);
        central.extend(header(0x0201_4b50, true));
    }
    let start = out.len() as u32;
    let size = central.len() as u32;
    out.extend(central);
    out.extend(0x0605_4b50u32.to_le_bytes());
    out.extend([0u8; 4]);
    out.extend((files.len() as u16).to_le_bytes());
    out.extend((files.len() as u16).to_le_bytes());
    out.extend(size.to_le_bytes());
    out.extend(start.to_le_bytes());
    out.extend(0u16.to_le_bytes());
    out
}

/// The entries of ZIP archive `bytes` by name (stored or deflated).
pub fn unzip(bytes: &[u8]) -> Result<Vec<(String, Vec<u8>)>, String> {
    unzip_within(bytes, bytes.len() + MAX_GROWTH)
}

/// How much larger than the archive its unpacked contents may be. A few megabytes of ZIP can
/// unpack to any size, and an archive comes from outside.
const MAX_GROWTH: usize = 512 << 20;

/// The contents of gzip file `bytes`, within the same limit.
pub fn gunzip(bytes: &[u8]) -> Result<Vec<u8>, String> {
    use std::io::Read;
    let room = bytes.len() + MAX_GROWTH;
    let mut out = Vec::new();
    flate2::read::MultiGzDecoder::new(bytes)
        .take(room as u64 + 1)
        .read_to_end(&mut out)
        .map_err(|e| e.to_string())?;
    if out.len() > room {
        return Err("The compressed file unpacks to too much data".into());
    }
    Ok(out)
}

fn unzip_within(bytes: &[u8], mut room: usize) -> Result<Vec<(String, Vec<u8>)>, String> {
    let u16_at = |k: usize| {
        bytes
            .get(k..k + 2)
            .map(|b| u16::from_le_bytes([b[0], b[1]]) as usize)
    };
    let u32_at = |k: usize| {
        bytes
            .get(k..k + 4)
            .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize)
    };
    let eocd = (0..bytes.len().saturating_sub(21))
        .rev()
        .find(|k| u32_at(*k) == Some(0x0605_4b50))
        .ok_or("not a ZIP file")?;
    let n = u16_at(eocd + 10).ok_or("broken ZIP")?;
    let mut at = u32_at(eocd + 16).ok_or("broken ZIP")?;
    let mut out = Vec::new();
    for _ in 0..n {
        if u32_at(at) != Some(0x0201_4b50) {
            return Err("broken ZIP directory".into());
        }
        let method = u16_at(at + 10).ok_or("broken ZIP")?;
        let csize = u32_at(at + 20).ok_or("broken ZIP")?;
        let (nl, el, cl) = (
            u16_at(at + 28).ok_or("broken ZIP")?,
            u16_at(at + 30).ok_or("broken ZIP")?,
            u16_at(at + 32).ok_or("broken ZIP")?,
        );
        let local = u32_at(at + 42).ok_or("broken ZIP")?;
        let name = String::from_utf8_lossy(bytes.get(at + 46..at + 46 + nl).ok_or("broken ZIP")?)
            .into_owned();
        let (lnl, lel) = (
            u16_at(local + 26).ok_or("broken ZIP")?,
            u16_at(local + 28).ok_or("broken ZIP")?,
        );
        let data_at = local + 30 + lnl + lel;
        let raw = bytes
            .get(data_at..data_at + csize)
            .ok_or("broken ZIP entry")?;
        const TOO_LARGE: &str = "The ZIP file unpacks to too much data";
        let data = match method {
            0 if raw.len() > room => return Err(TOO_LARGE.into()),
            0 => raw.to_vec(),
            8 => {
                use std::io::Read;
                let mut v = Vec::new();
                flate2::read::DeflateDecoder::new(raw)
                    .take(room as u64 + 1)
                    .read_to_end(&mut v)
                    .map_err(|e| e.to_string())?;
                if v.len() > room {
                    return Err(TOO_LARGE.into());
                }
                v
            }
            m => return Err(format!("ZIP compression method {m} is not supported")),
        };
        room -= data.len();
        out.push((name, data));
        at += 46 + nl + el + cl;
    }
    Ok(out)
}

pub fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

pub fn xml_unescape(s: &str) -> String {
    s.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

/// What a workbook's cell holds.
#[derive(Debug, Clone, PartialEq)]
pub enum CellValue {
    Text(String),
    /// A number, written with the digits it has here, so nothing is rounded on the way.
    Number(String),
}

impl CellValue {
    /// `v` as a number when it is one, written with a decimal point; else as text.
    pub fn number(v: String) -> CellValue {
        let digits = v
            .trim_start_matches('-')
            .starts_with(|c: char| c.is_ascii_digit());
        if digits && v.parse::<f64>().is_ok_and(f64::is_finite) {
            CellValue::Number(v)
        } else {
            CellValue::Text(v)
        }
    }

    /// The XML of the cell at `reference`, with the attributes `attrs` it has besides.
    pub(crate) fn to_xml(&self, reference: &str, attrs: &str) -> String {
        match self {
            CellValue::Text(t) => format!(
                "<c r=\"{reference}\"{attrs} t=\"inlineStr\"><is><t xml:space=\"preserve\">{}</t></is></c>",
                xml_escape(t)
            ),
            CellValue::Number(n) => format!("<c r=\"{reference}\"{attrs}><v>{n}</v></c>"),
        }
    }
}

/// An XLSX workbook (PLC-031, SYS-008): one sheet per `(name, rows)`, its rows as text
/// cells. Names are made valid and unique (31 characters, none of `[]:*?/\\`).
pub fn write_xlsx<S: AsRef<str>>(sheets: &[(S, Vec<Vec<String>>)]) -> Vec<u8> {
    let cells: Vec<(&str, Vec<Vec<CellValue>>)> = sheets
        .iter()
        .map(|(n, rows)| {
            let text = |r: &Vec<String>| r.iter().cloned().map(CellValue::Text).collect();
            (n.as_ref(), rows.iter().map(text).collect())
        })
        .collect();
    write_workbook(&cells)
}

/// The names of `sheets` as a workbook takes them: valid and unique.
fn sheet_names<S: AsRef<str>, T>(sheets: &[(S, T)]) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for (k, (name, _)) in sheets.iter().enumerate() {
        let mut n: String = name
            .as_ref()
            .chars()
            .filter(|c| !matches!(c, '[' | ']' | ':' | '*' | '?' | '/' | '\\'))
            .take(31)
            .collect();
        if n.trim().is_empty() {
            n = format!("Sheet{}", k + 1);
        }
        let mut unique = n.clone();
        let mut m = 2;
        while names.iter().any(|x| x.eq_ignore_ascii_case(&unique)) {
            let suffix = format!(" ({m})");
            unique = format!(
                "{}{suffix}",
                n.chars().take(31 - suffix.len()).collect::<String>()
            );
            m += 1;
        }
        names.push(unique);
    }
    names
}

/// [`write_workbook`] in the binary format of Excel 97 to 2003, which holds less: refused
/// when a sheet has more than it can.
pub fn write_xls<S: AsRef<str>>(sheets: &[(S, Vec<Vec<CellValue>>)]) -> Result<Vec<u8>, String> {
    let named: Vec<(String, &[Vec<CellValue>])> = sheet_names(sheets)
        .into_iter()
        .zip(sheets.iter().map(|(_, rows)| rows.as_slice()))
        .collect();
    crate::xls::write(&named)
}

/// [`write_xlsx`] with cells that may be numbers.
pub fn write_workbook<S: AsRef<str>>(sheets: &[(S, Vec<Vec<CellValue>>)]) -> Vec<u8> {
    let col = |mut k: usize| {
        let mut s = String::new();
        k += 1;
        while k > 0 {
            let r = (k - 1) % 26;
            s.insert(0, (b'A' + r as u8) as char);
            k = (k - 1) / 26;
        }
        s
    };
    let sheet_xml = |rows: &[Vec<CellValue>]| {
        let mut sheet = String::from(
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><sheetData>",
        );
        for (r, row) in rows.iter().enumerate() {
            sheet.push_str(&format!("<row r=\"{}\">", r + 1));
            for (c, v) in row.iter().enumerate() {
                sheet.push_str(&v.to_xml(&format!("{}{}", col(c), r + 1), ""));
            }
            sheet.push_str("</row>");
        }
        sheet.push_str("</sheetData></worksheet>");
        sheet
    };
    let names = sheet_names(sheets);
    let count = sheets.len().max(1);
    let overrides: String = (1..=count)
        .map(|k| format!("<Override PartName=\"/xl/worksheets/sheet{k}.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml\"/>"))
        .collect();
    let types = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/><Override PartName=\"/xl/workbook.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml\"/>{overrides}</Types>"
    );
    let rels = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"xl/workbook.xml\"/></Relationships>";
    let mut sheet_list = String::new();
    let mut wb_rels = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">",
    );
    for k in 1..=count {
        let name = names.get(k - 1).cloned().unwrap_or_else(|| "Sheet1".into());
        sheet_list.push_str(&format!(
            "<sheet name=\"{}\" sheetId=\"{k}\" r:id=\"rId{k}\"/>",
            xml_escape(&name)
        ));
        wb_rels.push_str(&format!("<Relationship Id=\"rId{k}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet\" Target=\"worksheets/sheet{k}.xml\"/>"));
    }
    wb_rels.push_str("</Relationships>");
    let workbook = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<workbook xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"><sheets>{sheet_list}</sheets></workbook>"
    );
    let mut files: Vec<(String, Vec<u8>)> = vec![
        ("[Content_Types].xml".into(), types.into_bytes()),
        ("_rels/.rels".into(), rels.as_bytes().to_vec()),
        ("xl/workbook.xml".into(), workbook.into_bytes()),
        ("xl/_rels/workbook.xml.rels".into(), wb_rels.into_bytes()),
    ];
    if sheets.is_empty() {
        files.push((
            "xl/worksheets/sheet1.xml".into(),
            sheet_xml(&[]).into_bytes(),
        ));
    }
    for (k, (_, rows)) in sheets.iter().enumerate() {
        files.push((
            format!("xl/worksheets/sheet{}.xml", k + 1),
            sheet_xml(rows).into_bytes(),
        ));
    }
    let refs: Vec<(&str, Vec<u8>)> = files.iter().map(|(n, b)| (n.as_str(), b.clone())).collect();
    zip(&refs)
}

/// The text of every `<t>` inside `xml`, joined.
pub(crate) fn texts_in(xml: &str) -> String {
    let mut out = String::new();
    let mut rest = xml;
    while let Some(k) = rest.find("<t") {
        let after = &rest[k + 2..];
        // "<t>" or "<t ...>", not "<tag…>" of another name.
        if !(after.starts_with('>') || after.starts_with(' ')) {
            rest = after;
            continue;
        }
        let Some(open) = after.find('>') else { break };
        if after[..open].ends_with('/') {
            rest = &after[open + 1..];
            continue;
        }
        let body = &after[open + 1..];
        let Some(close) = body.find("</t>") else {
            break;
        };
        out.push_str(&xml_unescape(&body[..close]));
        rest = &body[close + 4..];
    }
    out
}

/// A sheet's cells as text, row by row.
pub type Rows = Vec<Vec<String>>;

/// The cells of the first sheet of XLSX workbook `bytes` as text, row by row (PLC-030):
/// inline and shared strings and plain values; empty cells keep their columns.
pub fn read_xlsx(bytes: &[u8]) -> Result<Rows, String> {
    first_sheet(unzip(bytes)?, MOST_CELLS)
}

/// [`read_xlsx`] for a workbook that is small by its nature, which a server reads for many: one
/// that unpacks to more than 16 MB or a million cells is refused.
pub fn read_small_xlsx(bytes: &[u8]) -> Result<Rows, String> {
    first_sheet(unzip_within(bytes, 16 << 20)?, 1_000_000)
}

/// What the sheets of a workbook hold at most, each, empty cells before the last included.
const MOST_CELLS: usize = 50_000_000;

fn first_sheet(files: Vec<(String, Vec<u8>)>, most: usize) -> Result<Rows, String> {
    let get = |n: &str| {
        files
            .iter()
            .find(|(x, _)| x == n)
            .map(|(_, d)| String::from_utf8_lossy(d).into_owned())
    };
    let sheet = get("xl/worksheets/sheet1.xml").ok_or("the workbook has no first sheet")?;
    let shared = shared_strings(get("xl/sharedStrings.xml"));
    sheet_rows(&sheet, &shared, most)
}

/// The shared strings of a workbook's `xl/sharedStrings.xml`, if it has one.
fn shared_strings(xml: Option<String>) -> Vec<String> {
    xml.map(|x| x.split("<si").skip(1).map(texts_in).collect())
        .unwrap_or_default()
}

/// The value of attribute `name` in `tag`, still escaped.
fn attr(tag: &str, name: &str) -> Option<String> {
    let k = tag.find(&format!(" {name}=\""))? + name.len() + 3;
    let end = tag[k..].find('"')?;
    Some(tag[k..k + end].to_string())
}

/// A workbook taken apart: its sheets' names and worksheet parts in order, its shared
/// strings, and its `xl/workbook.xml`.
struct Workbook {
    sheets: Vec<(String, String)>,
    shared: Vec<String>,
    xml: String,
}

fn workbook(bytes: &[u8]) -> Result<Workbook, String> {
    let files = unzip(bytes)?;
    let get = |n: &str| {
        files
            .iter()
            .find(|(x, _)| x == n)
            .map(|(_, d)| String::from_utf8_lossy(d).into_owned())
    };
    let shared = shared_strings(get("xl/sharedStrings.xml"));
    // The sheets' names and parts: workbook.xml names them, its relationships locate them.
    let rels: Vec<(String, String)> = get("xl/_rels/workbook.xml.rels")
        .map(|x| {
            x.split("<Relationship")
                .skip(1)
                .filter_map(|r| {
                    let tag = &r[..r.find('>').unwrap_or(r.len())];
                    Some((attr(tag, "Id")?, attr(tag, "Target")?))
                })
                .collect()
        })
        .unwrap_or_default();
    let xml = get("xl/workbook.xml").unwrap_or_default();
    let mut parts: Vec<(String, String)> = xml
        .split("<sheet ")
        .skip(1)
        .filter_map(|s| {
            let tag = format!(" {}", &s[..s.find('>').unwrap_or(s.len())]);
            let name = xml_unescape(&attr(&tag, "name")?);
            let id = attr(&tag, "r:id")?;
            let target = rels.iter().find(|(i, _)| *i == id)?.1.clone();
            let part = match target.strip_prefix('/') {
                Some(abs) => abs.to_string(),
                None => format!("xl/{target}"),
            };
            Some((name, part))
        })
        .collect();
    if parts.is_empty() {
        parts.push(("Sheet1".into(), "xl/worksheets/sheet1.xml".into()));
    }
    let mut sheets = Vec::new();
    for (name, part) in parts {
        let sheet = get(&part).ok_or_else(|| format!("the workbook has no part {part}"))?;
        sheets.push((name, sheet));
    }
    Ok(Workbook {
        sheets,
        shared,
        xml,
    })
}

/// Every sheet of XLSX workbook `bytes` in the workbook's order, with its name and its cells
/// as [`read_xlsx`] reads them (T11.30: a schema file names its worksheet).
pub fn read_xlsx_sheets(bytes: &[u8]) -> Result<Vec<(String, Rows)>, String> {
    let w = workbook(bytes)?;
    let read = |(name, sheet): &(String, String)| {
        Ok((name.clone(), sheet_rows(sheet, &w.shared, MOST_CELLS)?))
    };
    w.sheets.iter().map(read).collect()
}

/// What a table of a workbook is (PRE-037).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TableKind {
    Sheet,
    /// A named range.
    Range,
    /// The rows a sheet's filter shows.
    Filter,
}

/// Every table XLSX workbook `bytes` offers (PRE-037): its sheets, its named ranges, and per
/// filtered sheet the rows its filter shows, named after the sheet.
pub fn read_xlsx_tables(bytes: &[u8]) -> Result<Vec<(TableKind, String, Rows)>, String> {
    let w = workbook(bytes)?;
    let mut out: Vec<_> = w
        .sheets
        .iter()
        .map(|(n, xml)| {
            let rows = sheet_rows(xml, &w.shared, MOST_CELLS)?;
            Ok((TableKind::Sheet, n.clone(), rows))
        })
        .collect::<Result<_, String>>()?;
    for d in w.xml.split("<definedName ").skip(1) {
        let Some((tag, rest)) = d.split_once('>') else {
            continue;
        };
        let tag = format!(" {tag}");
        let name = attr(&tag, "name").map(|n| xml_unescape(&n));
        let area = rest.split("</definedName>").next().unwrap_or("");
        let (Some(name), Some((sheet, from, to))) = (name, area_of(&xml_unescape(area))) else {
            continue;
        };
        let filter = name == "_xlnm._FilterDatabase";
        // Print areas and titles are no data.
        if name.starts_with("_xlnm.") && !filter {
            continue;
        }
        let Some((_, xml)) = w.sheets.iter().find(|(n, _)| *n == sheet) else {
            continue;
        };
        let hidden = if filter {
            hidden_rows(xml)
        } else {
            Default::default()
        };
        let rows = sheet_rows(xml, &w.shared, MOST_CELLS)?
            .into_iter()
            .enumerate()
            .skip(from.1)
            .take(to.1 - from.1 + 1)
            .filter(|(k, _)| !hidden.contains(k))
            .map(|(_, r)| {
                (from.0..=to.0)
                    .map(|c| r.get(c).cloned().unwrap_or_default())
                    .collect()
            })
            .collect();
        out.push(if filter {
            (TableKind::Filter, sheet, rows)
        } else {
            (TableKind::Range, name, rows)
        });
    }
    Ok(out)
}

/// A cell's column and row from 0.
type Cell = (usize, usize);

/// The sheet and corner cells of `'My sheet'!$A$1:$C$9`, a reference to one area.
fn area_of(text: &str) -> Option<(String, Cell, Cell)> {
    let (sheet, area) = text.trim().rsplit_once('!')?;
    let sheet = match sheet.strip_prefix('\'').and_then(|s| s.strip_suffix('\'')) {
        Some(quoted) => quoted.replace("''", "'"),
        None => sheet.to_string(),
    };
    let cell = |s: &str| {
        let s = s.replace('$', "");
        let row: usize = s
            .trim_start_matches(|c: char| c.is_ascii_alphabetic())
            .parse()
            .ok()?;
        s.starts_with(|c: char| c.is_ascii_alphabetic())
            .then(|| (column_of(&s), row.saturating_sub(1)))
    };
    let (a, b) = area.split_once(':').unwrap_or((area, area));
    let (a, b) = (cell(a)?, cell(b)?);
    (a.0 <= b.0 && a.1 <= b.1).then_some((sheet, a, b))
}

/// The column, from 0, of cell reference `r` (`C4`).
fn column_of(r: &str) -> usize {
    r.chars()
        .take_while(char::is_ascii_alphabetic)
        .fold(0_usize, |n, ch| {
            n.saturating_mul(26)
                .saturating_add(ch.to_ascii_uppercase() as usize - 'A' as usize + 1)
        })
        .saturating_sub(1)
}

/// The hidden rows of worksheet part `sheet`, from 0.
fn hidden_rows(sheet: &str) -> std::collections::BTreeSet<usize> {
    sheet
        .split("<row")
        .skip(1)
        .map(|row| &row[..row.find('>').unwrap_or(row.len())])
        .filter(|tag| matches!(attr(tag, "hidden").as_deref(), Some("1" | "true")))
        .filter_map(|tag| attr(tag, "r")?.parse::<usize>().ok()?.checked_sub(1))
        .collect()
}

/// The rows of worksheet part `sheet`.
fn sheet_rows(sheet: &str, shared: &[String], most: usize) -> Result<Rows, String> {
    // A row or a cell names its place, which makes the empty ones before it: a few letters can
    // ask for more than any memory holds.
    let mut room = most;
    let mut take = |n: usize| {
        room = room
            .checked_sub(n)
            .ok_or("The workbook holds too many cells")?;
        Ok::<(), String>(())
    };
    let mut rows: Rows = Vec::new();
    for row in sheet.split("<row").skip(1) {
        // Rows keep their numbers as cells keep their columns: a workbook leaves empty rows
        // out, and a blank row can mean something (BLD-026: it ends an instance block).
        let row_tag = &row[..row.find('>').unwrap_or(row.len())];
        if let Some(n) = attr(row_tag, "r").and_then(|r| r.parse::<usize>().ok())
            && n > rows.len() + 1
        {
            take(n - 1 - rows.len())?;
            rows.resize(n - 1, Vec::new());
        }
        let row = row.split("</row>").next().unwrap_or("");
        let mut cells: Vec<String> = Vec::new();
        for cell in row.split("<c").skip(1) {
            let tag_end = cell.find('>').unwrap_or(cell.len());
            let tag = &cell[..tag_end];
            let body = if tag.ends_with('/') {
                ""
            } else {
                cell[tag_end..].split("</c>").next().unwrap_or("")
            };
            let col = attr(tag, "r").map_or(cells.len(), |r| column_of(&r));
            let value = match attr(tag, "t").as_deref() {
                Some("inlineStr") => texts_in(body),
                Some("s") => {
                    let v = body
                        .split("<v>")
                        .nth(1)
                        .and_then(|v| v.split("</v>").next())
                        .unwrap_or("");
                    v.trim()
                        .parse::<usize>()
                        .ok()
                        .and_then(|k| shared.get(k).cloned())
                        .unwrap_or_default()
                }
                _ => body
                    .split("<v>")
                    .nth(1)
                    .and_then(|v| v.split("</v>").next())
                    .map(xml_unescape)
                    .unwrap_or_default(),
            };
            // One shared text can stand in every cell.
            take(value.len() / size_of::<String>())?;
            if cells.len() <= col {
                take(col.saturating_add(1) - cells.len())?;
                cells.resize(col + 1, String::new());
            }
            cells[col] = value;
        }
        rows.push(cells);
    }
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_zip_file_unpacks_only_within_its_limit() {
        let stored = zip(&[("a", vec![1; 60]), ("b", vec![2; 60])]);
        assert_eq!(unzip_within(&stored, 120).unwrap().len(), 2);
        assert!(unzip_within(&stored, 119).is_err());

        // The same archive with its first entry deflated: 1 MB of zeros in about 1 kB.
        use std::io::Write;
        let mut e = flate2::write::DeflateEncoder::new(Vec::new(), Default::default());
        e.write_all(&vec![0; 1 << 20]).unwrap();
        let mut bomb = zip(&[("a", e.finish().unwrap())]);
        let central = bomb.windows(4).position(|w| w == b"PK\x01\x02").unwrap();
        bomb[central + 10] = 8;
        assert_eq!(unzip_within(&bomb, 1 << 20).unwrap()[0].1.len(), 1 << 20);
        assert!(unzip_within(&bomb, (1 << 20) - 1).is_err());
    }

    #[test]
    fn named_ranges_and_filtered_rows_are_tables_of_their_own() {
        // PRE-037: all sheets and named ranges; a filter's entry holds what it shows.
        let sheet = "<worksheet><sheetData>\
            <row r=\"1\"><c r=\"A1\" t=\"inlineStr\"><is><t>x</t></is></c></row>\
            <row r=\"2\"><c r=\"B2\"><v>1</v></c><c r=\"C2\"><v>2</v></c></row>\
            <row r=\"3\" hidden=\"1\"><c r=\"B3\"><v>3</v></c></row>\
            <row r=\"4\"><c r=\"B4\"><v>5</v></c><c r=\"C4\"><v>6</v></c></row>\
            </sheetData></worksheet>";
        let book = "<workbook><sheets><sheet name=\"My data\" r:id=\"r1\"/></sheets>\
            <definedNames><definedName name=\"_xlnm._FilterDatabase\" localSheetId=\"0\" \
            hidden=\"1\">'My data'!$B$2:$C$4</definedName>\
            <definedName name=\"Loops\">'My data'!$B$2:$C$3</definedName>\
            <definedName name=\"_xlnm.Print_Area\">'My data'!$A$1:$C$3</definedName>\
            <definedName name=\"Broken\">#REF!</definedName></definedNames></workbook>";
        let rels =
            "<Relationships><Relationship Id=\"r1\" Target=\"worksheets/s.xml\"/></Relationships>";
        let bytes = zip(&[
            ("xl/workbook.xml", book.into()),
            ("xl/_rels/workbook.xml.rels", rels.into()),
            ("xl/worksheets/s.xml", sheet.into()),
        ]);
        let t = read_xlsx_tables(&bytes).unwrap();
        let named: Vec<_> = t
            .iter()
            .map(|(k, n, r)| (*k, n.as_str(), r.len()))
            .collect();
        assert_eq!(
            named,
            [
                (TableKind::Sheet, "My data", 4),
                (TableKind::Filter, "My data", 2),
                (TableKind::Range, "Loops", 2),
            ]
        );
        assert_eq!(t[1].2, [["1", "2"], ["5", "6"]]);
        assert_eq!(t[2].2, [["1", "2"], ["3", ""]]);
    }

    #[test]
    fn character_sets_round_trip() {
        let t = "Füllstand Łódź ½";
        assert_eq!(decode(&encode(t, Charset::Unicode), Charset::Unicode), t);
        assert_eq!(
            decode(&encode("Füllstand", Charset::Ansi), Charset::Ansi),
            "Füllstand"
        );
        assert_eq!(
            decode(&encode("Łódź", Charset::Oem852), Charset::Oem852),
            "Łódź"
        );
        assert_eq!(encode("Ł", Charset::Ansi), b"?");
    }

    #[test]
    fn a_workbook_round_trips_with_its_header_row() {
        // PLC-061 acceptance: the header row comes first.
        let rows = vec![
            vec!["Address".to_string(), "Function text".to_string()],
            vec!["I0.0".to_string(), "Start <1> & go".to_string()],
            vec!["I0.1".to_string(), String::new()],
        ];
        let x = write_xlsx(&[("Sheet", rows.clone())]);
        let back = read_xlsx(&x).unwrap();
        assert_eq!(back[0], rows[0]);
        assert_eq!(back[1], rows[1]);
        assert_eq!(back[2][0], "I0.1");
        assert!(read_xlsx(b"nonsense").is_err());
    }

    #[test]
    fn a_cell_far_out_does_not_fill_the_memory() {
        let far = |at: &str, row: &str| {
            let sheet = format!("<row r=\"{row}\"><c r=\"{at}\"><v>1</v></c></row>");
            sheet_rows(&sheet, &[], 1000)
        };
        assert_eq!(far("C2", "2").unwrap()[1][2], "1");
        assert!(far("A1", "99999999999999").is_err());
        assert!(far("ZZZZZZZZZZZZZZZZZZZZZZZZ1", "1").is_err());
        let one = "x".repeat(10_000);
        let cells = "<c t=\"s\"><v>0</v></c>".repeat(10);
        assert!(sheet_rows(&format!("<row>{cells}</row>"), &[one], 1000).is_err());
    }

    #[test]
    fn rows_left_out_come_back_empty() {
        // A workbook writes no element for an empty row.
        let sheet = "<sheetData><row r=\"1\"><c r=\"A1\"><v>1</v></c></row>\
                     <row r=\"3\"><c r=\"B3\"><v>3</v></c></row></sheetData>";
        assert_eq!(
            sheet_rows(sheet, &[], 100).unwrap(),
            vec![
                vec!["1".to_string()],
                vec![],
                vec![String::new(), "3".into()]
            ]
        );
    }
}
