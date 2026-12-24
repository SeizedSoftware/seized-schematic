//! Word-processor notes (ECC-028): the paragraphs of an Office Open XML text document, read
//! and written back. Only the paragraphs whose text changed are written anew, each in its own
//! paragraph format and the character format it starts with; everything else in the file
//! (styles, pictures, headers) stays byte for byte.

use crate::list_file::{unzip, zip};

const BODY: &str = "word/document.xml";
const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";

/// A paragraph as it stands in the body's XML.
struct Paragraph {
    text: String,
    /// The bytes after the paragraph format up to its end tag; none for `<w:p/>`.
    content: Option<std::ops::Range<usize>>,
    /// The first run's character format, as written.
    format: String,
    /// The prefix of the elements, with its colon.
    prefix: String,
    /// Holds something a text field cannot show (a picture, a field, a table of its own).
    fixed: bool,
}

fn body(files: &[(String, Vec<u8>)]) -> Result<&str, String> {
    let (_, b) = files
        .iter()
        .find(|(n, _)| n == BODY)
        .ok_or("The file is no Word document")?;
    std::str::from_utf8(b).map_err(|e| e.to_string())
}

fn read_paragraphs(xml: &str) -> Result<Vec<Paragraph>, String> {
    let doc = roxmltree::Document::parse(xml).map_err(|e| e.to_string())?;
    let w = |n: &roxmltree::Node<'_, '_>, name: &str| n.has_tag_name((W, name));
    let mut out = Vec::new();
    for p in doc.descendants().filter(|n| w(n, "p")) {
        let mut text = String::new();
        let mut fixed = false;
        for n in p.descendants().skip(1).filter(|n| n.is_element()) {
            match n.tag_name().name() {
                "t" if w(&n, "t") => text.push_str(n.text().unwrap_or_default()),
                // Inside a paragraph's format `tab` defines a stop.
                "tab" if !n.ancestors().any(|a| w(&a, "pPr")) => text.push('\t'),
                "br" | "cr" => text.push('\n'),
                "drawing" | "pict" | "object" | "fldChar" | "fldSimple" | "p" | "oMath"
                | "footnoteReference" | "commentReference" | "ins" | "del" => fixed = true,
                _ => {}
            }
        }
        let raw = &xml[p.range()];
        let open = raw.find('>').map_or(raw.len(), |k| k + 1);
        let content = (!raw[..open].ends_with("/>")).then(|| {
            let start = p
                .children()
                .find(|c| w(c, "pPr"))
                .map_or(p.range().start + open, |f| f.range().end);
            let end = p.range().start + raw.rfind("</").unwrap_or(raw.len());
            start..end
        });
        let format = p
            .descendants()
            .find(|n| w(n, "r"))
            .and_then(|r| r.children().find(|c| w(c, "rPr")))
            .map_or(String::new(), |f| xml[f.range()].to_string());
        let name = raw[1..].split([' ', '>', '/']).next().unwrap_or("w:p");
        let prefix = name.strip_suffix('p').unwrap_or("w:").to_string();
        out.push(Paragraph {
            text,
            content,
            format,
            prefix,
            fixed,
        });
    }
    Ok(out)
}

/// A document's paragraphs: text, and whether a text field may change it.
pub fn paragraphs(bytes: &[u8]) -> Result<Vec<(String, bool)>, String> {
    let files = unzip(bytes)?;
    Ok(read_paragraphs(body(&files)?)?
        .into_iter()
        .map(|p| (p.text, !p.fixed && p.content.is_some()))
        .collect())
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;")
}

/// The document with its paragraphs' texts replaced by `texts`, one for each there is.
pub fn with_paragraphs(bytes: &[u8], texts: &[String]) -> Result<Vec<u8>, String> {
    let mut files = unzip(bytes)?;
    let xml = body(&files)?.to_string();
    let old = read_paragraphs(&xml)?;
    if old.len() != texts.len() {
        return Err("The document changed on disk; open the note again".into());
    }
    let mut out = xml.clone();
    // From the end, so the places before stay where they are.
    for (p, t) in old.iter().zip(texts).rev() {
        let Some(at) = p.content.clone().filter(|_| *t != p.text && !p.fixed) else {
            continue;
        };
        let x = &p.prefix;
        let mut run = format!("<{x}r>{}", p.format);
        for (k, line) in t.split('\n').enumerate() {
            if k > 0 {
                run.push_str(&format!("<{x}br/>"));
            }
            for (k, part) in line.split('\t').enumerate() {
                if k > 0 {
                    run.push_str(&format!("<{x}tab/>"));
                }
                if !part.is_empty() {
                    let part = escape(part);
                    run.push_str(&format!("<{x}t xml:space=\"preserve\">{part}</{x}t>"));
                }
            }
        }
        run.push_str(&format!("</{x}r>"));
        out.replace_range(at, &run);
    }
    for (n, b) in &mut files {
        if n == BODY {
            *b = std::mem::take(&mut out).into_bytes();
        }
    }
    let files: Vec<(&str, Vec<u8>)> = files.iter().map(|(n, b)| (n.as_str(), b.clone())).collect();
    Ok(zip(&files))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_changed_paragraph_keeps_its_format_and_the_rest_stays() {
        // ECC-028.
        let xml = format!(
            "<?xml version=\"1.0\"?><w:document xmlns:w=\"{W}\"><w:body>\
             <w:p><w:pPr><w:tabs><w:tab w:val=\"left\"/></w:tabs></w:pPr>\
             <w:r><w:rPr><w:b/></w:rPr><w:t>Wire </w:t></w:r><w:r><w:t>first</w:t></w:r></w:p>\
             <w:p/><w:p><w:r><w:drawing/><w:t>Picture</w:t></w:r></w:p>\
             <w:p><w:r><w:t>Last</w:t></w:r></w:p></w:body></w:document>"
        );
        let file = zip(&[
            ("[Content_Types].xml", b"<Types/>".to_vec()),
            (BODY, xml.clone().into_bytes()),
        ]);
        let read = paragraphs(&file).unwrap();
        let of = |t: &str, may| (t.to_string(), may);
        assert_eq!(
            read,
            [
                of("Wire first", true),
                of("", false),
                of("Picture", false),
                of("Last", true)
            ]
        );
        let mut texts: Vec<String> = read.into_iter().map(|p| p.0).collect();
        texts[0] = "A < B\tC\nD".into();
        texts[2] = "not written".into();
        let new = with_paragraphs(&file, &texts).unwrap();
        let files = unzip(&new).unwrap();
        assert_eq!(files[0].1, b"<Types/>");
        let now = body(&files).unwrap();
        assert!(now.contains(
            "</w:pPr><w:r><w:rPr><w:b/></w:rPr><w:t xml:space=\"preserve\">A &lt; B</w:t><w:tab/>"
        ));
        assert!(now.contains("<w:drawing/><w:t>Picture</w:t>"));
        assert_eq!(paragraphs(&new).unwrap()[0].0, "A < B\tC\nD");
        assert!(with_paragraphs(&file, &texts[1..]).is_err());
        assert!(paragraphs(b"text").is_err());
    }
}
