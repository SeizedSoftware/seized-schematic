//! Comments read back from a reviewed PDF export (spec PRJ-069, PRJ-072): the annotations a
//! reviewer added in a PDF viewer, on the project pages the export's page map names.
//!
//! Notes and free texts become text comments, polygons and polylines polygon comments,
//! anything else (squares, circles, highlights, ink) a rectangle comment around it. An
//! annotation replying to another (`/IRT`) is a reply to that comment; one carrying a
//! review state (`/State`) sets its status. Links, pop-ups, form fields and hidden
//! annotations (the export's own jump frames) are not comments.

use std::collections::BTreeMap;

use lopdf::{Dictionary, Document, Object};
use seized_core::comment::Kind;
use seized_core::object::ObjectId;
use seized_geom::{Point, Shape};

use crate::pdf::{MappedPage, PAGE_MAP_KEY, parse_page_map};

/// A reply to a PDF comment.
#[derive(Debug, Clone, PartialEq)]
pub struct Reply {
    pub author: String,
    pub text: String,
    pub date: Option<i64>,
}

/// A comment as the PDF holds it, on its project page in page mm.
#[derive(Debug, Clone, PartialEq)]
pub struct PdfComment {
    /// The annotation's unique name (`/NM`), else its page and object number: a comment
    /// imported again is recognised by it.
    pub pdf_id: String,
    pub page: ObjectId,
    pub kind: Kind,
    pub shape: Shape,
    pub text: String,
    pub author: String,
    pub date: Option<i64>,
    pub status: String,
    pub replies: Vec<Reply>,
}

/// The comments of reviewed PDF `bytes`. Refused when the file is no PDF, or no export of
/// Seized Schematic (it has no page map).
pub fn read(bytes: &[u8]) -> Result<Vec<PdfComment>, String> {
    let doc = Document::load_mem(bytes).map_err(|e| format!("not a readable PDF: {e}"))?;
    let map = doc
        .catalog()
        .ok()
        .and_then(|c| c.get(PAGE_MAP_KEY.as_bytes()).ok())
        .and_then(|o| match o {
            Object::String(s, _) => std::str::from_utf8(s).ok(),
            _ => None,
        })
        .and_then(parse_page_map)
        .ok_or("The PDF was not exported by Seized Schematic: its pages are unknown")?;
    let mut out: Vec<PdfComment> = Vec::new();
    // Replies and states by the object they answer, applied once every comment is read.
    let mut answers: Vec<((u32, u16), Dictionary)> = Vec::new();
    let mut by_object: BTreeMap<(u32, u16), usize> = BTreeMap::new();
    for (n, (_, page_id)) in doc.get_pages().into_iter().enumerate() {
        let Some(mapped) = map.get(n) else {
            continue;
        };
        let Ok(page) = doc.get_dictionary(page_id) else {
            continue;
        };
        let annots = match page.get(b"Annots").map(|a| deref(&doc, a)) {
            Ok(Object::Array(a)) => a.clone(),
            _ => Vec::new(),
        };
        for a in annots {
            let id = match a {
                Object::Reference(r) => Some(r),
                _ => None,
            };
            let Object::Dictionary(d) = deref(&doc, &a) else {
                continue;
            };
            let subtype = name(d, b"Subtype");
            let hidden = int(&doc, d, b"F").is_some_and(|f| f & 2 != 0);
            if hidden || matches!(subtype.as_str(), "Link" | "Popup" | "Widget") {
                continue;
            }
            if let Ok(Object::Reference(parent)) = d.get(b"IRT") {
                answers.push((*parent, d.clone()));
                continue;
            }
            let Some(c) = comment(&doc, d, &subtype, mapped, page_id, id) else {
                continue;
            };
            if let Some(id) = id {
                by_object.insert(id, out.len());
            }
            out.push(c);
        }
    }
    for (parent, d) in answers {
        let Some(c) = by_object.get(&parent).and_then(|k| out.get_mut(*k)) else {
            continue;
        };
        let state = text(&doc, &d, b"State");
        if !state.is_empty() {
            c.status = state;
            continue;
        }
        let t = text(&doc, &d, b"Contents");
        if !t.is_empty() {
            c.replies.push(Reply {
                author: text(&doc, &d, b"T"),
                text: t,
                date: date(&text(&doc, &d, b"M")),
            });
        }
    }
    Ok(out)
}

/// The comment annotation `d` of subtype `subtype` makes on its project page.
fn comment(
    doc: &Document,
    d: &Dictionary,
    subtype: &str,
    mapped: &MappedPage,
    page_id: (u32, u16),
    id: Option<(u32, u16)>,
) -> Option<PdfComment> {
    let rect = numbers(doc, d, b"Rect");
    let [x0, y0, x1, y1] = rect.get(..4)?.try_into().ok()?;
    let (lo, hi) = (
        mapped.to_mm(x0.min(x1), y0.min(y1)),
        mapped.to_mm(x0.max(x1), y0.max(y1)),
    );
    let (kind, shape) = match subtype {
        "Text" | "FreeText" => (Kind::Text, Shape::Point { at: lo }),
        "Polygon" | "PolyLine" => {
            let v = numbers(doc, d, b"Vertices");
            let points: Vec<Point> = v
                .as_chunks::<2>()
                .0
                .iter()
                .map(|[x, y]| mapped.to_mm(*x, *y))
                .collect();
            if points.len() < 3 {
                (Kind::Rectangle, seized_core::comment::rectangle(lo, hi))
            } else {
                (
                    Kind::Polygon,
                    Shape::Polyline {
                        points,
                        bulges: Vec::new(),
                        closed: true,
                    },
                )
            }
        }
        _ => (Kind::Rectangle, seized_core::comment::rectangle(lo, hi)),
    };
    let nm = text(doc, d, b"NM");
    let pdf_id = if nm.is_empty() {
        let (n, g) = id.unwrap_or(page_id);
        format!("{}:{n}:{g}", mapped.page)
    } else {
        nm
    };
    Some(PdfComment {
        pdf_id,
        page: mapped.page,
        kind,
        shape,
        text: text(doc, d, b"Contents"),
        author: text(doc, d, b"T"),
        date: date(&text(doc, d, b"M")).or_else(|| date(&text(doc, d, b"CreationDate"))),
        status: String::new(),
        replies: Vec::new(),
    })
}

fn deref<'a>(doc: &'a Document, o: &'a Object) -> &'a Object {
    doc.dereference(o).map(|(_, o)| o).unwrap_or(o)
}

fn name(d: &Dictionary, key: &[u8]) -> String {
    match d.get(key) {
        Ok(Object::Name(n)) => String::from_utf8_lossy(n).into_owned(),
        _ => String::new(),
    }
}

fn int(doc: &Document, d: &Dictionary, key: &[u8]) -> Option<i64> {
    match deref(doc, d.get(key).ok()?) {
        Object::Integer(i) => Some(*i),
        Object::Real(r) => Some(*r as i64),
        _ => None,
    }
}

fn numbers(doc: &Document, d: &Dictionary, key: &[u8]) -> Vec<f64> {
    match d.get(key).map(|o| deref(doc, o)) {
        Ok(Object::Array(a)) => a
            .iter()
            .filter_map(|o| match deref(doc, o) {
                Object::Integer(i) => Some(*i as f64),
                Object::Real(r) => Some(f64::from(*r)),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    }
}

/// A text string (UTF-16 with its byte order mark, else PDFDocEncoding) or a name.
fn text(doc: &Document, d: &Dictionary, key: &[u8]) -> String {
    match d.get(key).map(|o| deref(doc, o)) {
        Ok(o @ Object::String(..)) => lopdf::decode_text_string(o).unwrap_or_default(),
        Ok(Object::Name(n)) => String::from_utf8_lossy(n).into_owned(),
        _ => String::new(),
    }
}

/// A PDF date `D:YYYYMMDDHHmmSS` (its time zone left aside) in seconds since the epoch.
pub fn date(text: &str) -> Option<i64> {
    let t = text.strip_prefix("D:").unwrap_or(text);
    let field = |a: usize, b: usize, default: i64| {
        t.get(a..b)
            .and_then(|s| s.parse::<i64>().ok())
            .unwrap_or(default)
    };
    let year = t.get(0..4)?.parse::<i64>().ok()?;
    let (month, day) = (field(4, 6, 1), field(6, 8, 1));
    let (h, m, s) = (field(8, 10, 0), field(10, 12, 0), field(12, 14, 0));
    // Days from the civil date (Howard Hinnant's algorithm).
    let (y, mo) = if month <= 2 {
        (year - 1, month + 9)
    } else {
        (year, month - 3)
    };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * mo + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some(days * 86_400 + h * 3600 + m * 60 + s)
}

#[cfg(test)]
mod tests {
    use super::*;
    use lopdf::{StringFormat, dictionary};

    /// A one-page PDF as an export writes it (A4 landscape at 1:1 from mm), with the
    /// annotations `annots` on its page.
    fn reviewed(page: ObjectId, annots: Vec<Dictionary>) -> Vec<u8> {
        let mut doc = Document::with_version("1.7");
        let pages_id = doc.new_object_id();
        let mut refs = Vec::new();
        for a in annots {
            refs.push(Object::Reference(doc.add_object(a)));
        }
        // Make the replies point at the first annotation.
        let first = match refs.first() {
            Some(Object::Reference(r)) => Some(*r),
            _ => None,
        };
        for r in refs.iter().skip(1) {
            if let (Object::Reference(id), Some(first)) = (r, first)
                && let Ok(d) = doc.get_dictionary_mut(*id)
                && d.has(b"IRT")
            {
                d.set("IRT", Object::Reference(first));
            }
        }
        let page_id = doc.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => pages_id,
            "MediaBox" => vec![0.into(), 0.into(), 842.into(), 595.into()],
            "Annots" => refs,
        });
        doc.objects.insert(
            pages_id,
            Object::Dictionary(dictionary! {
                "Type" => "Pages",
                "Kids" => vec![page_id.into()],
                "Count" => 1,
            }),
        );
        let k = 72.0 / 25.4;
        let map = crate::pdf::page_map_text(&[MappedPage {
            page,
            kx: k,
            ky: k,
            ox: 0.0,
            oy: 0.0,
        }]);
        let catalog = doc.add_object(dictionary! {
            "Type" => "Catalog",
            "Pages" => pages_id,
            PAGE_MAP_KEY => Object::String(map.into_bytes(), StringFormat::Literal),
        });
        doc.trailer.set("Root", catalog);
        let mut out = Vec::new();
        doc.save_to(&mut out).unwrap();
        out
    }

    fn s(t: &str) -> Object {
        lopdf::text_string(t)
    }

    #[test]
    fn three_pdf_comments_give_three_comments() {
        // PRJ-072 AC: a PDF with three comments gives three; a reply and a review state
        // join the comment they answer; the export's hidden frames and links are none.
        let page = ObjectId::new();
        let k = 72.0 / 25.4;
        let at = |mm: f64| Object::Real((mm * k) as f32);
        let pdf = reviewed(
            page,
            vec![
                dictionary! {
                    "Type" => "Annot", "Subtype" => "Text",
                    "Rect" => vec![at(100.0), at(50.0), at(105.0), at(55.0)],
                    "Contents" => s("Check K1"), "T" => s("Reviewer"),
                    "NM" => s("note-1"), "M" => s("D:20261117120000Z"),
                },
                dictionary! {
                    "Type" => "Annot", "Subtype" => "Text", "IRT" => Object::Null,
                    "Rect" => vec![at(0.0), at(0.0), at(1.0), at(1.0)],
                    "Contents" => s("Fixed"), "T" => s("Editor"),
                },
                dictionary! {
                    "Type" => "Annot", "Subtype" => "Text", "IRT" => Object::Null,
                    "Rect" => vec![at(0.0), at(0.0), at(1.0), at(1.0)],
                    "State" => s("Accepted"), "StateModel" => s("Review"),
                },
                dictionary! {
                    "Type" => "Annot", "Subtype" => "Square",
                    "Rect" => vec![at(10.0), at(20.0), at(60.0), at(40.0)],
                    "Contents" => s("Wrong cable"),
                },
                dictionary! {
                    "Type" => "Annot", "Subtype" => "Polygon",
                    "Rect" => vec![at(0.0), at(0.0), at(50.0), at(50.0)],
                    "Vertices" => vec![at(0.0), at(0.0), at(50.0), at(0.0), at(25.0), at(50.0)],
                    "Contents" => s("Area"),
                },
                dictionary! {
                    "Type" => "Annot", "Subtype" => "Square", "F" => 2,
                    "Rect" => vec![at(0.0), at(0.0), at(5.0), at(5.0)],
                },
                dictionary! {
                    "Type" => "Annot", "Subtype" => "Link",
                    "Rect" => vec![at(0.0), at(0.0), at(5.0), at(5.0)],
                },
            ],
        );
        let c = read(&pdf).unwrap();
        assert_eq!(c.len(), 3);
        assert_eq!(c[0].kind, Kind::Text);
        assert_eq!(c[0].text, "Check K1");
        assert_eq!(c[0].author, "Reviewer");
        assert_eq!(c[0].pdf_id, "note-1");
        assert_eq!(c[0].page, page);
        let Shape::Point { at } = c[0].shape else {
            panic!()
        };
        assert!(
            (at.x - 100.0).abs() < 0.01 && (at.y - 50.0).abs() < 0.01,
            "{at:?}"
        );
        assert_eq!(c[0].status, "Accepted");
        assert_eq!(c[0].replies.len(), 1);
        assert_eq!(c[0].replies[0].text, "Fixed");
        assert_eq!(c[1].kind, Kind::Rectangle);
        assert!((c[1].shape.bounds().max.x - 60.0).abs() < 0.01);
        assert_eq!(c[2].kind, Kind::Polygon);
        assert_eq!(date("D:19700102000000"), Some(86_400));
        // A PDF without the page map is refused.
        let mut plain = Document::with_version("1.7");
        let mut bytes = Vec::new();
        let cat = plain.add_object(dictionary! { "Type" => "Catalog" });
        plain.trailer.set("Root", cat);
        plain.save_to(&mut bytes).unwrap();
        assert!(read(&bytes).is_err());
    }
}
