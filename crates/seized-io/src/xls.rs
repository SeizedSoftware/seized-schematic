//! Workbooks in the binary format of Excel 97 to 2003 (spec HDOC-058): one BIFF8 stream in a
//! compound file, as [MS-XLS] and [MS-CFB] describe them. Texts and numbers only.

use std::collections::HashMap;

use crate::list_file::CellValue;

/// The rows and columns a sheet of this format has.
const MAX_ROWS: usize = 65_536;
const MAX_COLUMNS: usize = 256;
/// The characters a cell holds.
const MAX_TEXT: usize = 32_767;
/// The bytes a record holds; what is longer goes on in CONTINUE records.
const MAX_RECORD: usize = 8224;

/// The format of the cells: the first after the 15 a workbook has to start with.
const CELL_FORMAT: u16 = 15;

fn record(out: &mut Vec<u8>, kind: u16, data: &[u8]) {
    out.extend(kind.to_le_bytes());
    out.extend((data.len() as u16).to_le_bytes());
    out.extend(data);
}

/// The start of a substream of kind `kind`.
fn begin(out: &mut Vec<u8>, kind: u16) {
    let mut d = Vec::new();
    for v in [0x0600, kind, 0x0dbb, 0x07cc] {
        d.extend(u16::to_le_bytes(v));
    }
    d.extend(0x41u32.to_le_bytes());
    d.extend(6u32.to_le_bytes());
    record(out, 0x0809, &d);
}

fn end(out: &mut Vec<u8>) {
    record(out, 0x000a, &[]);
}

/// The texts of the workbook, each once, in the order they are first used.
#[derive(Default)]
struct Texts {
    index: HashMap<String, u32>,
    all: Vec<Vec<u16>>,
    uses: u32,
}

impl Texts {
    fn add(&mut self, text: &str) -> Result<u32, String> {
        self.uses += 1;
        if let Some(k) = self.index.get(text) {
            return Ok(*k);
        }
        let units: Vec<u16> = text.encode_utf16().collect();
        if units.len() > MAX_TEXT {
            return Err(format!(
                "An xls file holds at most {MAX_TEXT} characters in a cell: export as xlsx"
            ));
        }
        let k = self.all.len() as u32;
        self.index.insert(text.to_string(), k);
        self.all.push(units);
        Ok(k)
    }

    /// The table of texts. A text may be cut between two characters where a record is full,
    /// and the next record then says again how its characters are stored; its head may not.
    fn write(&self, out: &mut Vec<u8>) {
        const UTF16: u8 = 1;
        let mut records = vec![Vec::new()];
        let last = |r: &mut Vec<Vec<u8>>| r.len() - 1;
        records[0].extend(self.uses.to_le_bytes());
        records[0].extend((self.all.len() as u32).to_le_bytes());
        for t in &self.all {
            let mut k = last(&mut records);
            // The head with at least one character after it.
            if records[k].len() + 5 > MAX_RECORD {
                records.push(Vec::new());
                k += 1;
            }
            records[k].extend((t.len() as u16).to_le_bytes());
            records[k].push(UTF16);
            for u in t {
                if records[k].len() + 2 > MAX_RECORD {
                    records.push(vec![UTF16]);
                    k += 1;
                }
                records[k].extend(u.to_le_bytes());
            }
        }
        for (k, r) in records.iter().enumerate() {
            record(out, if k == 0 { 0x00fc } else { 0x003c }, r);
        }
    }
}

fn sheet(rows: &[Vec<CellValue>], texts: &mut Texts) -> Result<Vec<u8>, String> {
    let columns = rows.iter().map(Vec::len).max().unwrap_or(0);
    if rows.len() > MAX_ROWS || columns > MAX_COLUMNS {
        return Err(format!(
            "An xls file holds at most {MAX_ROWS} rows and {MAX_COLUMNS} columns: export as xlsx"
        ));
    }
    let mut out = Vec::new();
    begin(&mut out, 0x0010);
    let mut size = Vec::new();
    size.extend(0u32.to_le_bytes());
    size.extend((rows.len() as u32).to_le_bytes());
    size.extend(0u16.to_le_bytes());
    size.extend((columns as u16).to_le_bytes());
    size.extend(0u16.to_le_bytes());
    record(&mut out, 0x0200, &size);
    for (r, row) in rows.iter().enumerate() {
        for (c, v) in row.iter().enumerate() {
            let mut d = Vec::new();
            d.extend((r as u16).to_le_bytes());
            d.extend((c as u16).to_le_bytes());
            d.extend(CELL_FORMAT.to_le_bytes());
            let number = match v {
                CellValue::Number(n) => n.parse::<f64>().ok(),
                CellValue::Text(_) => None,
            };
            match (number, v) {
                (Some(n), _) => {
                    d.extend(n.to_le_bytes());
                    record(&mut out, 0x0203, &d);
                }
                (None, CellValue::Text(t) | CellValue::Number(t)) if !t.is_empty() => {
                    d.extend(texts.add(t)?.to_le_bytes());
                    record(&mut out, 0x00fd, &d);
                }
                _ => {}
            }
        }
    }
    // The view: grid, headings and zeros shown.
    let mut view = Vec::new();
    for v in [0x00b6u16, 0, 0, 64, 0, 0, 0, 0, 0] {
        view.extend(v.to_le_bytes());
    }
    record(&mut out, 0x023e, &view);
    end(&mut out);
    Ok(out)
}

/// A workbook of `sheets`, each with its name (valid and unique) and its rows.
pub(crate) fn write(sheets: &[(String, &[Vec<CellValue>])]) -> Result<Vec<u8>, String> {
    let mut texts = Texts::default();
    let bodies = sheets
        .iter()
        .map(|(_, rows)| sheet(rows, &mut texts))
        .collect::<Result<Vec<_>, String>>()?;

    let mut out = Vec::new();
    begin(&mut out, 0x0005);
    // Texts are UTF-16.
    record(&mut out, 0x0042, &1200u16.to_le_bytes());
    let mut window = Vec::new();
    for v in [0u16, 0, 0x4000, 0x2000, 0x0038, 0, 0, 1, 600] {
        window.extend(v.to_le_bytes());
    }
    record(&mut out, 0x003d, &window);
    // Dates count from 1900.
    record(&mut out, 0x0022, &0u16.to_le_bytes());
    // Four fonts and fifteen style formats come first in every workbook of this format.
    for _ in 0..4 {
        let mut f = Vec::new();
        for v in [200u16, 0, 0x7fff, 400, 0] {
            f.extend(v.to_le_bytes());
        }
        f.extend([0u8; 4]);
        f.extend([5, 0]);
        f.extend(b"Arial");
        record(&mut out, 0x0031, &f);
    }
    for k in 0..=CELL_FORMAT {
        let mut x = vec![0u8; 4];
        let (kind, used) = match k {
            CELL_FORMAT => (0x0001u16, 0u8),
            0 => (0xfff5, 0),
            _ => (0xfff5, 0xf4),
        };
        x.extend(kind.to_le_bytes());
        x.extend([0x20, 0, 0, used]);
        x.extend([0u8; 8]);
        x.extend(0x20c0u16.to_le_bytes());
        record(&mut out, 0x00e0, &x);
    }
    // Format 0 is the style "Normal".
    record(&mut out, 0x0293, &[0x00, 0x80, 0x00, 0xff]);

    let mut tail = Vec::new();
    texts.write(&mut tail);
    end(&mut tail);
    let names: Vec<Vec<u16>> = sheets
        .iter()
        .map(|(n, _)| n.encode_utf16().collect())
        .collect();
    let list: usize = names.iter().map(|n| 4 + 8 + 2 * n.len()).sum();
    let mut at = out.len() + list + tail.len();
    for (n, body) in names.iter().zip(&bodies) {
        let mut b = Vec::new();
        b.extend((at as u32).to_le_bytes());
        b.extend([0, 0, n.len() as u8, 1]);
        for u in n {
            b.extend(u.to_le_bytes());
        }
        record(&mut out, 0x0085, &b);
        at += body.len();
    }
    out.extend(tail);
    for b in bodies {
        out.extend(b);
    }
    Ok(compound("Workbook", out))
}

const SECTOR: usize = 512;
/// The sector numbers that are none.
const FREE: u32 = 0xffff_ffff;
const LAST: u32 = 0xffff_fffe;
const TABLE: u32 = 0xffff_fffd;
const TABLE_LIST: u32 = 0xffff_fffc;
/// Sector numbers a sector holds, and those of the sector table the header does.
const PER_SECTOR: usize = SECTOR / 4;
const IN_HEADER: usize = 109;

/// A compound file holding `data` as its one stream `name`: the header, the stream, the
/// directory, the sector table, and the list of the table's sectors where the header has no
/// room for it.
fn compound(name: &str, mut data: Vec<u8>) -> Vec<u8> {
    // Shorter streams would have to go into a stream of small sectors.
    let size = data.len().max(4096);
    data.resize(size.next_multiple_of(SECTOR), 0);
    let stream = data.len() / SECTOR;
    let directory = stream;
    // The table covers itself and the list, so its size is found by trying.
    let (mut table, mut list) = (1, 0);
    loop {
        let sectors = stream + 1 + table + list;
        let t = sectors.div_ceil(PER_SECTOR);
        let l = t.saturating_sub(IN_HEADER).div_ceil(PER_SECTOR - 1);
        if (t, l) == (table, list) {
            break;
        }
        (table, list) = (t, l);
    }
    let first_table = directory + 1;
    let first_list = first_table + table;

    let mut next: Vec<u32> = (1..=stream as u32).collect();
    next[stream - 1] = LAST;
    next.push(LAST);
    next.extend(std::iter::repeat_n(TABLE, table));
    next.extend(std::iter::repeat_n(TABLE_LIST, list));
    next.resize(table * PER_SECTOR, FREE);

    let mut places: Vec<u32> = (first_table..first_list).map(|s| s as u32).collect();
    let beyond = places.split_off(places.len().min(IN_HEADER));
    places.resize(IN_HEADER, FREE);

    let mut out = Vec::with_capacity((stream + 2 + table + list) * SECTOR);
    out.extend([0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1]);
    out.extend([0u8; 16]);
    // Version 3, little endian, sectors of 512 and small ones of 64 bytes.
    for v in [0x003eu16, 3, 0xfffe, 9, 6, 0, 0, 0] {
        out.extend(v.to_le_bytes());
    }
    let list_start = if list == 0 { LAST } else { first_list as u32 };
    for v in [
        0,
        table as u32,
        directory as u32,
        0,
        4096,
        LAST,
        0,
        list_start,
        list as u32,
    ] {
        out.extend(v.to_le_bytes());
    }
    out.extend(places.iter().flat_map(|v| v.to_le_bytes()));
    out.extend(data);

    let entry = |out: &mut Vec<u8>, name: &str, kind: u8, child: u32, start: u32, size: usize| {
        let units: Vec<u16> = name.encode_utf16().collect();
        let mut n: Vec<u8> = units.iter().flat_map(|u| u.to_le_bytes()).collect();
        n.resize(64, 0);
        out.extend(n);
        let used = if kind == 0 { 0 } else { 2 * units.len() + 2 };
        out.extend((used as u16).to_le_bytes());
        out.extend([kind, 1]);
        for v in [FREE, FREE, child] {
            out.extend(v.to_le_bytes());
        }
        out.extend([0u8; 36]);
        out.extend(start.to_le_bytes());
        out.extend((size as u64).to_le_bytes());
    };
    entry(&mut out, "Root Entry", 5, 1, LAST, 0);
    entry(&mut out, name, 2, FREE, 0, size);
    entry(&mut out, "", 0, FREE, 0, 0);
    entry(&mut out, "", 0, FREE, 0, 0);

    out.extend(next.iter().flat_map(|v| v.to_le_bytes()));
    for (k, part) in beyond.chunks(PER_SECTOR - 1).enumerate() {
        let mut s = part.to_vec();
        s.resize(PER_SECTOR - 1, FREE);
        let last = k + 1 == list;
        s.push(if last {
            LAST
        } else {
            (first_list + k + 1) as u32
        });
        out.extend(s.iter().flat_map(|v| v.to_le_bytes()));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use calamine::{Data, Reader};

    fn read(bytes: Vec<u8>) -> Vec<(String, Vec<Vec<Data>>)> {
        let mut book = calamine::Xls::new(std::io::Cursor::new(bytes)).unwrap();
        book.worksheets()
            .into_iter()
            .map(|(n, r)| (n, r.rows().map(<[Data]>::to_vec).collect()))
            .collect()
    }

    fn text(t: &str) -> CellValue {
        CellValue::Text(t.into())
    }

    #[test]
    fn sheets_read_back_with_their_texts_and_numbers() {
        // HDOC-058.
        let first = vec![
            vec![text("Name"), text("Länge Ω 😀")],
            vec![text("W1"), CellValue::Number("12.5".into())],
            vec![text(""), text("W1")],
        ];
        let second = vec![vec![CellValue::Number("-3".into())]];
        let b = write(&[("Wire list".into(), &first), ("Zwei".into(), &second)]).unwrap();
        let back = read(b);
        assert_eq!(back[0].0, "Wire list");
        assert_eq!(back[1].0, "Zwei");
        assert_eq!(back[0].1[0][1], Data::String("Länge Ω 😀".into()));
        assert_eq!(back[0].1[1][1], Data::Float(12.5));
        assert_eq!(back[0].1[2][0], Data::Empty);
        assert_eq!(back[0].1[2][1], Data::String("W1".into()));
        assert_eq!(back[1].1, [[Data::Float(-3.0)]]);
    }

    #[test]
    fn long_texts_and_many_rows_go_on_over_records_and_sectors() {
        // More than 109 sectors of the table: over 7 MB. Texts of every length meet the ends
        // of records at every place.
        let rows: Vec<Vec<CellValue>> = (0..4000)
            .map(|k| vec![text(&format!("{k} {}", "ä".repeat(k % 1999)))])
            .collect();
        let b = write(&[("S".into(), &rows)]).unwrap();
        assert!(b.len() > IN_HEADER * PER_SECTOR * SECTOR);
        let back = read(b);
        assert_eq!(back[0].1.len(), rows.len());
        for (a, b) in rows.iter().zip(&back[0].1) {
            let CellValue::Text(t) = &a[0] else {
                unreachable!("texts were written")
            };
            assert_eq!(b[0], Data::String(t.clone()));
        }
    }

    #[test]
    fn what_the_format_cannot_hold_is_refused() {
        let wide = vec![vec![text("x"); 257]];
        assert!(write(&[("S".into(), &wide)]).unwrap_err().contains("xlsx"));
        let long = vec![vec![text(&"x".repeat(32_768))]];
        assert!(write(&[("S".into(), &long)]).unwrap_err().contains("xlsx"));
    }
}
