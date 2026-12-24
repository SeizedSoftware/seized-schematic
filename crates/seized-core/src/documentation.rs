//! What the machine documentation store of the server (ADR-0305; spec CLD-051 to CLD-059) and
//! its clients both know: the lists, type plates and what a scanned code says.

use serde::{Deserialize, Serialize};

/// A documentation in the list of those somebody sees.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Documentation {
    pub id: String,
    pub name: String,
    pub location: Option<String>,
    /// The names of its location and those above it, the outermost first.
    pub place: Vec<String>,
    /// The name of its owner; whether that is the caller.
    pub owner: String,
    pub mine: bool,
    pub created: i64,
    pub modified: i64,
}

/// A place machines stand at, which may be in another one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Location {
    pub id: String,
    pub parent: Option<String>,
    pub name: String,
}

/// The documentations somebody sees and what they may do.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Documentations {
    pub documentations: Vec<Documentation>,
    pub locations: Vec<Location>,
    /// They change what they see and add more.
    pub may_change: bool,
    /// They open files.
    pub may_read: bool,
}

/// What a type plate or a component's label says.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Plate {
    pub series: String,
    pub part: String,
    pub serial: String,
    /// All that its code says, where one was read.
    pub code: String,
}

/// The names manufacturers write before the values on a plate, in lower case.
const SERIES: [&str; 5] = ["series", "type", "typ", "baureihe", "model"];
const PART: [&str; 10] = [
    "part",
    "part number",
    "part no",
    "pn",
    "p/n",
    "article",
    "article number",
    "artikelnummer",
    "order number",
    "01",
];
const SERIAL: [&str; 9] = [
    "serial",
    "serial number",
    "serial no",
    "sn",
    "s/n",
    "seriennummer",
    "fabrikationsnummer",
    "snr",
    "21",
];

impl Plate {
    /// What a code `text` says, as far as it can be told: the values of a link (its query and,
    /// as GS1 writes them, its path) or lines of names and values. A link without them names the
    /// thing as a whole (IEC 61406), and a text without them is taken for the serial number.
    pub fn read(text: &str) -> Plate {
        let text = text.trim();
        let mut plate = Plate {
            code: text.to_string(),
            ..Plate::default()
        };
        let is_link = text.starts_with("https://") || text.starts_with("http://");
        if is_link {
            let after = text.split_once("://").map_or("", |(_, a)| a);
            let (path, query) = after.split_once('?').unwrap_or((after, ""));
            let steps: Vec<&str> = path.trim_end_matches('/').split('/').skip(1).collect();
            for [name, value] in steps.as_chunks().0 {
                plate.take(name, &unescape(value));
            }
            let query = query.split('#').next().unwrap_or("");
            for (name, value) in query.split('&').filter_map(|p| p.split_once('=')) {
                plate.take(&unescape(name), &unescape(value));
            }
        } else {
            for part in text.split(['\n', '\r', ';', '|']) {
                if let Some((name, value)) = part.split_once([':', '=']) {
                    plate.take(name, value);
                }
            }
        }
        if plate.part.is_empty() && plate.serial.is_empty() {
            plate.serial = text.split_whitespace().collect::<Vec<_>>().join(" ");
        }
        plate
    }

    fn take(&mut self, name: &str, value: &str) {
        let name = name.trim().trim_end_matches('.').to_lowercase();
        let value = value.trim();
        let slot = if SERIAL.contains(&&*name) {
            &mut self.serial
        } else if PART.contains(&&*name) {
            &mut self.part
        } else if SERIES.contains(&&*name) {
            &mut self.series
        } else {
            return;
        };
        if slot.is_empty() {
            *slot = value.to_string();
        }
    }

    /// Whether both are on the same thing: the same code, or the same part with the same serial
    /// number.
    pub fn is(&self, other: &Plate) -> bool {
        let same = |a: &str, b: &str| a.trim().to_lowercase() == b.trim().to_lowercase();
        (!self.code.is_empty() && self.code == other.code)
            || (!self.serial.is_empty()
                && same(&self.serial, &other.serial)
                && same(&self.part, &other.part))
    }

    /// What it is called in a list.
    pub fn name(&self) -> String {
        [&self.series, &self.part, &self.serial]
            .into_iter()
            .filter(|t| !t.is_empty())
            .cloned()
            .collect::<Vec<_>>()
            .join(" · ")
    }
}

/// `text` of a link with its `%` and `+` read; what is no UTF-8 stays as it is.
fn unescape(text: &str) -> String {
    let mut out = Vec::with_capacity(text.len());
    let mut bytes = text.bytes();
    while let Some(b) = bytes.next() {
        match b {
            b'+' => out.push(b' '),
            b'%' => {
                let digit = |b: Option<u8>| b.and_then(|b| char::from(b).to_digit(16));
                let mut ahead = bytes.clone();
                match (digit(ahead.next()), digit(ahead.next())) {
                    (Some(a), Some(b)) => {
                        out.push((a * 16 + b) as u8);
                        bytes = ahead;
                    }
                    _ => out.push(b'%'),
                }
            }
            b => out.push(b),
        }
    }
    String::from_utf8(out).unwrap_or_else(|_| text.to_string())
}

/// Whether `text` is a day as `YYYY-MM-DD`.
pub fn is_date(text: &str) -> bool {
    text.len() == 10 && chrono::NaiveDate::parse_from_str(text, "%Y-%m-%d").is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str) -> (String, String, String) {
        let p = Plate::read(text);
        assert_eq!(p.code, text.trim());
        (p.series, p.part, p.serial)
    }

    #[test]
    fn a_code_says_what_is_on_the_plate() {
        let s = str::to_string;
        // A digital link of GS1, a query, lines, and what only names the thing.
        assert_eq!(
            read("https://id.example.com/01/04012345678901/21/S%2F77"),
            (s(""), s("04012345678901"), s("S/77"))
        );
        assert_eq!(
            read("https://example.com/p?type=VX25&pn=8806.000&sn=A+1#x"),
            (s("VX25"), s("8806.000"), s("A 1"))
        );
        assert_eq!(
            read("Series: VX25\nPart number: 8806.000\r\nS/N: 0815"),
            (s("VX25"), s("8806.000"), s("0815"))
        );
        assert_eq!(read("PN=1;SN=2"), (s(""), s("1"), s("2")));
        let link = "https://example.com/abc";
        assert_eq!(read(link), (s(""), s(""), s(link)));
        assert_eq!(read(" 4711 "), (s(""), s(""), s("4711")));
        assert_eq!(
            read("https://x.example/?sn=100%"),
            (s(""), s(""), s("100%"))
        );
    }

    #[test]
    fn plates_are_the_same_by_code_or_by_part_and_serial_number() {
        let typed = Plate {
            part: "8806.000".into(),
            serial: "a1".into(),
            ..Plate::default()
        };
        let read = Plate::read("PN=8806.000;SN=A1");
        assert!(typed.is(&read) && read.is(&typed));
        assert!(!typed.is(&Plate::read("PN=8806.001;SN=A1")));
        let part_only = Plate {
            part: "8806.000".into(),
            ..Plate::default()
        };
        assert!(!part_only.is(&part_only.clone()));
        assert_eq!(read.name(), "8806.000 · A1");
        assert!(is_date("2026-02-28") && !is_date("2026-02-30") && !is_date("2026-2-3"));
    }
}
