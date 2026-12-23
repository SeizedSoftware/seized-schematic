//! Dictionary exchange files (ADR-0091; spec TRN-014): dictionaries and missing-word lists for
//! translators, as XML (`.xdict`) or as tab-separated Unicode text (`.txt`) for spreadsheets.
//!
//! Both carry a list of languages and keywords with a text per language and a comment; a
//! missing-word list is the same with only the source texts filled. Digits are kept as they
//! are.

use std::collections::BTreeMap;

use seized_core::dictionary::Keyword;

use crate::management::xml_escape;

/// The extension of the XML exchange format.
pub const XML_EXTENSION: &str = "xdict";
/// The extension of the tab-separated text format.
pub const TEXT_EXTENSION: &str = "txt";
/// The header of the text format's comment column.
const COMMENT_COLUMN: &str = "#comment";

/// An exchange file's contents: its languages, in column order, and its keywords.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Exchange {
    pub languages: Vec<String>,
    pub keywords: Vec<Keyword>,
}

/// The two formats, by file extension.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Xml,
    Text,
}

impl Format {
    /// The format of file `path`: XML for `.xdict`, else text.
    pub fn of(path: &std::path::Path) -> Format {
        match path.extension().and_then(|e| e.to_str()) {
            Some(e) if e.eq_ignore_ascii_case(XML_EXTENSION) => Format::Xml,
            _ => Format::Text,
        }
    }

    pub fn write(self, x: &Exchange) -> String {
        match self {
            Format::Xml => to_xml(x),
            Format::Text => to_text(x),
        }
    }

    pub fn read(self, text: &str) -> Result<Exchange, String> {
        match self {
            Format::Xml => from_xml(text),
            Format::Text => from_text(text),
        }
    }
}

/// The text format: a header of language codes and the comment column, then a keyword a line.
pub fn to_text(x: &Exchange) -> String {
    let clean = |t: &str| t.replace(['\t', '\n', '\r'], " ");
    let mut out = String::from("\u{FEFF}");
    let header: Vec<&str> = x
        .languages
        .iter()
        .map(String::as_str)
        .chain([COMMENT_COLUMN])
        .collect();
    out.push_str(&header.join("\t"));
    out.push('\n');
    for k in &x.keywords {
        let row: Vec<String> = x
            .languages
            .iter()
            .map(|l| clean(k.text(l)))
            .chain([clean(&k.comment)])
            .collect();
        out.push_str(&row.join("\t"));
        out.push('\n');
    }
    out
}

/// Reads the text format; columns without a header language are refused.
pub fn from_text(text: &str) -> Result<Exchange, String> {
    let text = text.trim_start_matches('\u{FEFF}');
    let mut lines = text.lines();
    let header: Vec<String> = lines
        .next()
        .ok_or("the file is empty")?
        .split('\t')
        .map(|h| h.trim().to_string())
        .collect();
    if header.iter().any(String::is_empty) {
        return Err("the first line must name the language of every column".into());
    }
    let mut x = Exchange {
        languages: header
            .iter()
            .filter(|h| *h != COMMENT_COLUMN)
            .cloned()
            .collect(),
        keywords: Vec::new(),
    };
    for line in lines.filter(|l| !l.trim().is_empty()) {
        let mut k = Keyword::default();
        for (h, cell) in header.iter().zip(line.split('\t')) {
            let cell = cell.trim();
            if h == COMMENT_COLUMN {
                k.comment = cell.to_string();
            } else if !cell.is_empty() {
                k.texts.insert(h.clone(), cell.to_string());
            }
        }
        if !k.texts.is_empty() {
            x.keywords.push(k);
        }
    }
    Ok(x)
}

/// The XML format: `<dictionary languages="en fr"><keyword comment="…"><text lang="en">…`.
pub fn to_xml(x: &Exchange) -> String {
    let mut out = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<dictionary languages=\"{}\">\n",
        xml_escape(&x.languages.join(" "))
    );
    for k in &x.keywords {
        if k.comment.is_empty() {
            out.push_str("  <keyword>\n");
        } else {
            out.push_str(&format!(
                "  <keyword comment=\"{}\">\n",
                xml_escape(&k.comment)
            ));
        }
        for l in &x.languages {
            let t = k.text(l);
            out.push_str(&format!(
                "    <text lang=\"{}\">{}</text>\n",
                xml_escape(l),
                xml_escape(t)
            ));
        }
        out.push_str("  </keyword>\n");
    }
    out.push_str("</dictionary>\n");
    out
}

pub fn from_xml(text: &str) -> Result<Exchange, String> {
    let doc = roxmltree::Document::parse(text).map_err(|e| e.to_string())?;
    let root = doc.root_element();
    if root.tag_name().name() != "dictionary" {
        return Err("not a dictionary exchange file".into());
    }
    let mut x = Exchange {
        languages: root
            .attribute("languages")
            .unwrap_or("")
            .split_whitespace()
            .map(str::to_string)
            .collect(),
        keywords: Vec::new(),
    };
    for n in root.children().filter(|n| n.has_tag_name("keyword")) {
        let texts: BTreeMap<String, String> = n
            .children()
            .filter(|t| t.has_tag_name("text"))
            .filter_map(|t| {
                let lang = t.attribute("lang")?.to_string();
                let text = t.text().unwrap_or("").trim().to_string();
                (!text.is_empty()).then_some((lang, text))
            })
            .collect();
        for l in texts.keys() {
            if !x.languages.contains(l) {
                x.languages.push(l.clone());
            }
        }
        if !texts.is_empty() {
            x.keywords.push(Keyword {
                id: 0,
                comment: n.attribute("comment").unwrap_or("").to_string(),
                texts,
            });
        }
    }
    Ok(x)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Exchange {
        let k = |en: &str, fr: &str, c: &str| Keyword {
            id: 0,
            comment: c.into(),
            texts: [("en".to_string(), en.to_string()), ("fr".into(), fr.into())]
                .into_iter()
                .filter(|(_, t)| !t.is_empty())
                .collect(),
        };
        Exchange {
            languages: vec!["en".into(), "fr".into()],
            keywords: vec![
                k(
                    "Terminal with %0 connectors",
                    "Borne avec %0 connecteurs",
                    "",
                ),
                k("Connector & <plug>", "", "Symbol"),
                k("Motor 3", "Moteur 3", ""),
            ],
        }
    }

    #[test]
    fn both_formats_round_trip() {
        // TRN-014: digits are kept as they are; an empty target stays empty.
        for f in [Format::Xml, Format::Text] {
            assert_eq!(f.read(&f.write(&sample())).unwrap(), sample(), "{f:?}");
        }
        assert_eq!(Format::of(std::path::Path::new("a.XDICT")), Format::Xml);
        assert_eq!(Format::of(std::path::Path::new("a.txt")), Format::Text);
        assert!(from_xml("<tags/>").is_err());
        assert!(from_text("en\t\nx").is_err());
    }

    #[test]
    fn a_spreadsheet_filled_list_reads_back() {
        // TRN-014 AC: the target column filled in a spreadsheet (no BOM, CRLF lines).
        let x = from_text("en\tfr\r\nMotor\tMoteur\r\nPump\t\r\n").unwrap();
        assert_eq!(x.languages, ["en", "fr"]);
        assert_eq!(x.keywords[0].text("fr"), "Moteur");
        assert_eq!(x.keywords[1].texts.len(), 1);
    }
}
