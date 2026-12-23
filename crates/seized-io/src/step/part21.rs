//! The clear-text encoding of ISO 10303-21: a STEP file's header and entity instances as
//! plain records, without knowledge of any schema (ADR-0244).
//!
//! The file is untrusted input. Nesting is bounded, so no file can exhaust the stack, and
//! every malformed construct is an error naming its line.

use std::collections::HashMap;

/// How deep lists and typed parameters may nest. Real files stay below ten.
const MAX_DEPTH: usize = 64;

#[derive(Debug, Clone, PartialEq)]
pub enum Param<'a> {
    /// `$`
    Unset,
    /// `*`
    Derived,
    Ref(u64),
    Integer(i64),
    Real(f64),
    Text(String),
    /// `.NAME.`, without its dots.
    Enumeration(&'a str),
    List(Vec<Param<'a>>),
    Typed(&'a str, Vec<Param<'a>>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Record<'a> {
    pub name: &'a str,
    pub params: Vec<Param<'a>>,
}

/// A parsed file. An entity has one record, or several when it is a complex instance.
#[derive(Debug, Default)]
pub struct Exchange<'a> {
    pub header: Vec<Record<'a>>,
    pub entities: HashMap<u64, Vec<Record<'a>>>,
    /// The entity numbers in file order.
    pub order: Vec<u64>,
}

struct Reader<'a> {
    text: &'a str,
    bytes: &'a [u8],
    at: usize,
}

/// Parses STEP file text. `step` is called now and then with the share read (0 to 1) and
/// ends the parse by returning an error.
pub fn parse<'a>(
    text: &'a str,
    mut step: impl FnMut(f64) -> Result<(), String>,
) -> Result<Exchange<'a>, String> {
    let mut r = Reader {
        text,
        bytes: text.as_bytes(),
        at: 0,
    };
    let start = text
        .find("ISO-10303-21")
        .ok_or("it does not begin with ISO-10303-21")?;
    r.at = start + "ISO-10303-21".len();
    r.expect(b';')?;
    let mut out = Exchange::default();
    loop {
        r.blank();
        if r.at >= r.bytes.len() || r.bytes[r.at..].starts_with(b"END-ISO-10303-21") {
            break;
        }
        match r.keyword()? {
            "HEADER" => {
                r.expect(b';')?;
                loop {
                    r.blank();
                    let rec = r.keyword()?;
                    if rec == "ENDSEC" {
                        r.expect(b';')?;
                        break;
                    }
                    let params = r.params(0)?;
                    r.expect(b';')?;
                    out.header.push(Record { name: rec, params });
                }
            }
            "DATA" => {
                r.blank();
                if r.peek() == Some(b'(') {
                    r.params(0)?;
                }
                r.expect(b';')?;
                loop {
                    r.blank();
                    if r.peek() != Some(b'#') {
                        if r.keyword()? != "ENDSEC" {
                            return Err(r.fail("an entity or ENDSEC"));
                        }
                        r.expect(b';')?;
                        break;
                    }
                    if out.order.len().is_multiple_of(4096) {
                        step(r.at as f64 / r.bytes.len() as f64)?;
                    }
                    let id = r.number_sign()?;
                    r.expect(b'=')?;
                    r.blank();
                    let records = if r.peek() == Some(b'(') {
                        r.at += 1;
                        let mut v = Vec::new();
                        loop {
                            r.blank();
                            if r.peek() == Some(b')') {
                                r.at += 1;
                                break;
                            }
                            let name = r.keyword()?;
                            let params = r.params(0)?;
                            v.push(Record { name, params });
                        }
                        v
                    } else {
                        let name = r.keyword()?;
                        let params = r.params(0)?;
                        vec![Record { name, params }]
                    };
                    r.expect(b';')?;
                    if out.entities.insert(id, records).is_none() {
                        out.order.push(id);
                    }
                }
            }
            // Edition 3 anchor, reference and signature sections hold nothing we read.
            _ => match r.text[r.at..].find("ENDSEC;") {
                Some(k) => r.at += k + "ENDSEC;".len(),
                None => return Err(r.fail("ENDSEC")),
            },
        }
    }
    if out.order.is_empty() {
        return Err("it has no data".into());
    }
    Ok(out)
}

impl<'a> Reader<'a> {
    fn fail(&self, wanted: &str) -> String {
        let end = self.at.min(self.bytes.len());
        let line = self.bytes[..end].iter().filter(|b| **b == b'\n').count() + 1;
        format!("line {line}: expected {wanted}")
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.at).copied()
    }

    /// Skips white space and comments.
    fn blank(&mut self) {
        while let Some(b) = self.peek() {
            if b.is_ascii_whitespace() {
                self.at += 1;
            } else if self.bytes[self.at..].starts_with(b"/*") {
                self.at = self.text[self.at..]
                    .find("*/")
                    .map_or(self.bytes.len(), |k| self.at + k + 2);
            } else {
                break;
            }
        }
    }

    fn expect(&mut self, b: u8) -> Result<(), String> {
        self.blank();
        if self.peek() == Some(b) {
            self.at += 1;
            Ok(())
        } else {
            Err(self.fail(&format!("'{}'", b as char)))
        }
    }

    fn keyword(&mut self) -> Result<&'a str, String> {
        let from = self.at;
        while self
            .peek()
            .is_some_and(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'!' | b'-'))
        {
            self.at += 1;
        }
        if self.at == from {
            return Err(self.fail("a keyword"));
        }
        Ok(&self.text[from..self.at])
    }

    fn number_sign(&mut self) -> Result<u64, String> {
        self.at += 1;
        let from = self.at;
        while self.peek().is_some_and(|b| b.is_ascii_digit()) {
            self.at += 1;
        }
        self.text[from..self.at]
            .parse()
            .map_err(|_| self.fail("an entity number"))
    }

    /// `( … )`
    fn params(&mut self, depth: usize) -> Result<Vec<Param<'a>>, String> {
        if depth > MAX_DEPTH {
            return Err(self.fail("less deeply nested lists"));
        }
        self.expect(b'(')?;
        let mut out = Vec::new();
        self.blank();
        if self.peek() == Some(b')') {
            self.at += 1;
            return Ok(out);
        }
        loop {
            self.blank();
            out.push(self.param(depth)?);
            self.blank();
            match self.peek() {
                Some(b',') => self.at += 1,
                Some(b')') => {
                    self.at += 1;
                    return Ok(out);
                }
                _ => return Err(self.fail("',' or ')'")),
            }
        }
    }

    fn param(&mut self, depth: usize) -> Result<Param<'a>, String> {
        match self.peek().ok_or_else(|| self.fail("a parameter"))? {
            b'$' => {
                self.at += 1;
                Ok(Param::Unset)
            }
            b'*' => {
                self.at += 1;
                Ok(Param::Derived)
            }
            b'#' => Ok(Param::Ref(self.number_sign()?)),
            b'(' => Ok(Param::List(self.params(depth + 1)?)),
            b'\'' => Ok(Param::Text(self.string()?)),
            b'"' => {
                let from = self.at + 1;
                let len = self.text[from..]
                    .find('"')
                    .ok_or_else(|| self.fail("'\"'"))?;
                self.at = from + len + 1;
                Ok(Param::Text(self.text[from..from + len].to_string()))
            }
            b'.' => {
                self.at += 1;
                let name = self.keyword()?;
                self.expect(b'.')?;
                Ok(Param::Enumeration(name))
            }
            b'+' | b'-' | b'0'..=b'9' => {
                let from = self.at;
                self.at += 1;
                while self.peek().is_some_and(|b| {
                    b.is_ascii_digit() || matches!(b, b'.' | b'E' | b'e' | b'+' | b'-')
                }) {
                    self.at += 1;
                }
                let t = &self.text[from..self.at];
                if let Ok(i) = t.parse::<i64>() {
                    return Ok(Param::Integer(i));
                }
                match t.parse::<f64>() {
                    Ok(x) if x.is_finite() => Ok(Param::Real(x)),
                    _ => Err(self.fail("a number")),
                }
            }
            _ => {
                let name = self.keyword()?;
                Ok(Param::Typed(name, self.params(depth + 1)?))
            }
        }
    }

    /// A string with its escapes: doubled quotes and backslashes, `\S\`, `\X\`, `\X2\` and
    /// `\X4\`. Line breaks inside a string are not part of it.
    fn string(&mut self) -> Result<String, String> {
        self.at += 1;
        let from = self.at;
        loop {
            match self.text[self.at..].find('\'') {
                Some(k) if self.bytes.get(self.at + k + 1) == Some(&b'\'') => self.at += k + 2,
                Some(k) => {
                    self.at += k + 1;
                    break;
                }
                None => return Err(self.fail("the string's closing quote")),
            }
        }
        let raw = &self.text[from..self.at - 1];
        if !raw.contains(['\'', '\\', '\n', '\r']) {
            return Ok(raw.to_string());
        }
        Ok(unescape(raw))
    }
}

fn unescape(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(c) = rest.chars().next() {
        if rest.starts_with("''") || rest.starts_with("\\\\") {
            out.push(c);
            rest = &rest[2..];
        } else if let Some(r) = rest.strip_prefix("\\S\\") {
            let mut it = r.chars();
            if let Some(c) = it.next() {
                out.extend(char::from_u32(c as u32 + 128));
            }
            rest = it.as_str();
        } else if let Some((r, width)) = rest
            .strip_prefix("\\X2\\")
            .map(|r| (r, 4))
            .or_else(|| rest.strip_prefix("\\X4\\").map(|r| (r, 8)))
        {
            let (hex, after) = r.split_once("\\X0\\").unwrap_or((r, ""));
            let units: Vec<u32> = hex
                .as_bytes()
                .chunks(width)
                .filter_map(|h| u32::from_str_radix(std::str::from_utf8(h).ok()?, 16).ok())
                .collect();
            if width == 4 {
                let units: Vec<u16> = units.iter().map(|u| *u as u16).collect();
                out.push_str(&String::from_utf16_lossy(&units));
            } else {
                out.extend(units.into_iter().filter_map(char::from_u32));
            }
            rest = after;
        } else if let Some(r) = rest.strip_prefix("\\X\\")
            && let Some(code) = r.get(..2).and_then(|h| u8::from_str_radix(h, 16).ok())
        {
            out.push(char::from(code));
            rest = &r[2..];
        } else {
            if !matches!(c, '\n' | '\r') {
                out.push(c);
            }
            rest = &rest[c.len_utf8()..];
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(data: &str) -> Result<Exchange<'_>, String> {
        parse(data, |_| Ok(()))
    }

    #[test]
    fn records_complex_entities_and_escapes_are_read() {
        let t = "ISO-10303-21;\nHEADER;\nFILE_SCHEMA(('X'));\nENDSEC;\nDATA;\n/* a ; comment */\n\
                 #1 = A('it''s \\X2\\00D800E9\\X0\\ \\X\\E9 \\S\\i',$,*,.T.,-1.5E+02,7,(#2,#3),LEN(2.));\n\
                 #2=(B()C(#1));\nENDSEC;\nEND-ISO-10303-21;\n";
        let f = read(t).unwrap();
        assert_eq!(f.order, [1, 2]);
        assert_eq!(
            f.entities[&1][0].params,
            [
                Param::Text("it's \u{d8}\u{e9} \u{e9} \u{e9}".into()),
                Param::Unset,
                Param::Derived,
                Param::Enumeration("T"),
                Param::Real(-150.0),
                Param::Integer(7),
                Param::List(vec![Param::Ref(2), Param::Ref(3)]),
                Param::Typed("LEN", vec![Param::Real(2.0)]),
            ]
        );
        assert_eq!(f.entities[&2].len(), 2);
    }

    #[test]
    fn malformed_files_are_errors_with_their_line_and_never_exhaust_the_stack() {
        let e = read("ISO-10303-21;\nDATA;\n#1 = A(;\nENDSEC;").unwrap_err();
        assert!(e.contains("line 3"), "{e}");
        let deep = format!("ISO-10303-21;DATA;#1=A{};ENDSEC;", "(".repeat(1_000_000));
        assert!(read(&deep).is_err());
        for t in [
            "",
            "ISO-10303-21;",
            "ISO-10303-21;DATA;#1=A('x",
            "ISO-10303-21;DATA;#",
            "ISO-10303-21;DATA;ENDSEC;",
        ] {
            assert!(read(t).is_err(), "{t}");
        }
    }

    #[test]
    fn a_parse_can_be_ended() {
        let t = "ISO-10303-21;DATA;#1=A();ENDSEC;";
        assert_eq!(parse(t, |_| Err("stop".into())).unwrap_err(), "stop");
    }
}
