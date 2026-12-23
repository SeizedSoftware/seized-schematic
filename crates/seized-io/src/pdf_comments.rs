//! Comments read back from a reviewed PDF (spec PRJ-069, PRJ-072): the annotations a
//! reviewer added in a PDF viewer, on the project pages the export's page map names. A PDF
//! without the map (another program's print of the project, or one a viewer saved anew) is
//! read onto the pages its reader assigns.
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

/// A page of the PDF as its reader sees it.
#[derive(Debug, Clone, PartialEq)]
pub struct PdfPage {
    /// Its number in the file, from 1.
    pub number: usize,
    /// The comments on it, replies left out.
    pub comments: usize,
}

/// A project page a PDF page shows: the page and the size of its sheet in mm. The PDF page
/// is taken to show the whole sheet.
pub type Sheet = (ObjectId, (f64, f64));

/// Where a PDF page's points lie on a project page: measured from the corner of its box,
/// turned as the PDF shows them, then mapped.
struct Placed {
    corner: (f64, f64),
    size: (f64, f64),
    /// Quarter turns clockwise the page is shown with (`/Rotate`).
    turns: i64,
    map: MappedPage,
}

impl Placed {
    fn to_mm(&self, x: f64, y: f64) -> Point {
        let (w, h) = self.size;
        let (x, y) = (x - self.corner.0, y - self.corner.1);
        let (x, y) = match self.turns {
            1 => (y, w - x),
            2 => (w - x, h - y),
            3 => (h - y, x),
            _ => (x, y),
        };
        self.map.to_mm(x, y)
    }

    /// A page the export's map places.
    fn mapped(map: &MappedPage) -> Placed {
        Placed {
            corner: (0.0, 0.0),
            size: (0.0, 0.0),
            turns: 0,
            map: map.clone(),
        }
    }

    /// PDF page `page` of `doc`, what it shows stretched over `sheet`.
    fn over(doc: &Document, page_dict: &Dictionary, sheet: Sheet) -> Option<Placed> {
        let of = |key: &[u8]| {
            let v = inherited(doc, page_dict, key)?;
            <[f64; 4]>::try_from(list(doc, v)).ok()
        };
        let [x0, y0, x1, y1] = of(b"CropBox").or_else(|| of(b"MediaBox"))?;
        let (w, h) = ((x1 - x0).abs(), (y1 - y0).abs());
        let (page, (sheet_w, sheet_h)) = sheet;
        if [w, h, sheet_w, sheet_h].iter().any(|v| *v <= 0.0) {
            return None;
        }
        let turns = inherited(doc, page_dict, b"Rotate")
            .and_then(|o| o.as_i64().ok())
            .unwrap_or(0)
            .rem_euclid(360)
            / 90;
        let (shown_w, shown_h) = if turns % 2 == 1 { (h, w) } else { (w, h) };
        Some(Placed {
            corner: (x0.min(x1), y0.min(y1)),
            size: (w, h),
            turns,
            map: MappedPage {
                page,
                kx: shown_w / sheet_w,
                ky: shown_h / sheet_h,
                ox: 0.0,
                oy: 0.0,
            },
        })
    }
}

/// `key` of `page`, or of the page tree node it is inherited from.
fn inherited<'a>(doc: &'a Document, page: &'a Dictionary, key: &[u8]) -> Option<&'a Object> {
    let mut at = page;
    // A damaged file may hold a cycle of parents.
    for _ in 0..64 {
        if let Ok(v) = at.get(key) {
            return Some(deref(doc, v));
        }
        let Object::Dictionary(up) = deref(doc, at.get(b"Parent").ok()?) else {
            return None;
        };
        at = up;
    }
    None
}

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

/// A reviewed PDF, read once and laid on the project's pages as often as they are assigned.
pub struct Reviewed {
    doc: Document,
    map: Option<Vec<MappedPage>>,
}

impl Reviewed {
    /// Reads `bytes`; refused when they are no PDF.
    pub fn read(bytes: &[u8]) -> Result<Reviewed, String> {
        let doc = Document::load_mem(bytes).map_err(|e| format!("not a readable PDF: {e}"))?;
        if doc.get_pages().is_empty() {
            return Err("The PDF has no pages".into());
        }
        let map = doc
            .catalog()
            .ok()
            .and_then(|c| c.get(PAGE_MAP_KEY.as_bytes()).ok())
            .and_then(|o| match o {
                Object::String(s, _) => std::str::from_utf8(s).ok(),
                _ => None,
            })
            .and_then(parse_page_map);
        Ok(Reviewed { doc, map })
    }

    /// Whether the file says itself which project page each of its pages shows.
    pub fn knows_its_pages(&self) -> bool {
        self.map.is_some()
    }

    /// Its pages with how many comments each holds.
    pub fn pages(&self) -> Vec<PdfPage> {
        // Counted on a page of any size: the count does not depend on where they lie.
        let sheet = (ObjectId::new(), (100.0, 100.0));
        self.doc
            .get_pages()
            .into_values()
            .enumerate()
            .map(|(n, id)| {
                let placed = self
                    .doc
                    .get_dictionary(id)
                    .ok()
                    .and_then(|p| Placed::over(&self.doc, p, sheet));
                PdfPage {
                    number: n + 1,
                    comments: comments(&self.doc, |k| placed.as_ref().filter(|_| k == n)).len(),
                }
            })
            .collect()
    }

    /// The comments on the project pages the file's page map names.
    pub fn mapped(&self) -> Vec<PdfComment> {
        let placed: Vec<Placed> = self.map.iter().flatten().map(Placed::mapped).collect();
        comments(&self.doc, |n| placed.get(n))
    }

    /// The comments with PDF page n + 1 laid over `sheets[n]`; those of pages without a
    /// sheet are left out.
    pub fn over(&self, sheets: &[Option<Sheet>]) -> Vec<PdfComment> {
        let placed: Vec<Option<Placed>> = self
            .doc
            .get_pages()
            .into_values()
            .zip(sheets)
            .map(|(id, sheet)| {
                let page = self.doc.get_dictionary(id).ok()?;
                Placed::over(&self.doc, page, (*sheet)?)
            })
            .collect();
        comments(&self.doc, |n| placed.get(n).and_then(Option::as_ref))
    }
}

/// The comments of `doc`, each PDF page (from 0) placed as `placed` says.
fn comments<'p>(doc: &Document, placed: impl Fn(usize) -> Option<&'p Placed>) -> Vec<PdfComment> {
    let mut out: Vec<PdfComment> = Vec::new();
    // Replies and states by the object they answer, applied once every comment is read.
    let mut answers: Vec<((u32, u16), Dictionary)> = Vec::new();
    let mut by_object: BTreeMap<(u32, u16), usize> = BTreeMap::new();
    for (n, (_, page_id)) in doc.get_pages().into_iter().enumerate() {
        let Some(mapped) = placed(n) else {
            continue;
        };
        let Ok(page) = doc.get_dictionary(page_id) else {
            continue;
        };
        let annots = match page.get(b"Annots").map(|a| deref(doc, a)) {
            Ok(Object::Array(a)) => a.clone(),
            _ => Vec::new(),
        };
        for a in annots {
            let id = match a {
                Object::Reference(r) => Some(r),
                _ => None,
            };
            let Object::Dictionary(d) = deref(doc, &a) else {
                continue;
            };
            let subtype = name(d, b"Subtype");
            let hidden = int(doc, d, b"F").is_some_and(|f| f & 2 != 0);
            if hidden || matches!(subtype.as_str(), "Link" | "Popup" | "Widget") {
                continue;
            }
            if let Ok(Object::Reference(parent)) = d.get(b"IRT") {
                answers.push((*parent, d.clone()));
                continue;
            }
            let Some(c) = comment(doc, d, &subtype, mapped, page_id, id) else {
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
        let state = text(doc, &d, b"State");
        if !state.is_empty() {
            c.status = state;
            continue;
        }
        let t = text(doc, &d, b"Contents");
        if !t.is_empty() {
            c.replies.push(Reply {
                author: text(doc, &d, b"T"),
                text: t,
                date: date(&text(doc, &d, b"M")),
            });
        }
    }
    out
}

/// The comment annotation `d` of subtype `subtype` makes on its project page.
fn comment(
    doc: &Document,
    d: &Dictionary,
    subtype: &str,
    mapped: &Placed,
    page_id: (u32, u16),
    id: Option<(u32, u16)>,
) -> Option<PdfComment> {
    let rect = numbers(doc, d, b"Rect");
    let [x0, y0, x1, y1] = rect.get(..4)?.try_into().ok()?;
    // On a turned page another pair of corners is the lower left and the upper right.
    let (a, b) = (mapped.to_mm(x0, y0), mapped.to_mm(x1, y1));
    let (lo, hi) = (
        Point::new(a.x.min(b.x), a.y.min(b.y)),
        Point::new(a.x.max(b.x), a.y.max(b.y)),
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
        format!("{}:{n}:{g}", mapped.map.page)
    } else {
        nm
    };
    Some(PdfComment {
        pdf_id,
        page: mapped.map.page,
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
    d.get(key).map(|o| list(doc, o)).unwrap_or_default()
}

/// The numbers of array `o`.
fn list(doc: &Document, o: &Object) -> Vec<f64> {
    match deref(doc, o) {
        Object::Array(a) => a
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
        let r = Reviewed::read(&pdf).unwrap();
        assert!(r.knows_its_pages());
        assert_eq!(r.pages()[0].comments, 3);
        let c = r.mapped();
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
        assert!(Reviewed::read(b"no PDF").is_err());
    }

    #[test]
    fn comments_of_a_foreign_pdf_lie_where_its_page_shows_them() {
        // PRJ-072: a PDF without the page map, its page shown turned by 90 degrees and its
        // box off the origin, laid over an A4 sheet.
        let note = |x: i64, y: i64| {
            dictionary! {
                "Type" => "Annot", "Subtype" => "Text",
                "Rect" => vec![x.into(), y.into(), x.into(), y.into()],
                "Contents" => s("Here"),
            }
        };
        let bytes = |turn: i64, x: i64, y: i64| {
            let mut doc = Document::load_mem(&reviewed(ObjectId::new(), vec![note(x, y)])).unwrap();
            doc.catalog_mut().unwrap().remove(PAGE_MAP_KEY.as_bytes());
            let id = *doc.get_pages().values().next().unwrap();
            let page = doc.get_dictionary_mut(id).unwrap();
            page.set("Rotate", turn);
            page.set(
                "CropBox",
                vec![10.into(), 20.into(), 210.into(), 320.into()],
            );
            let mut out = Vec::new();
            doc.save_to(&mut out).unwrap();
            out
        };
        let page = ObjectId::new();
        let at = |turn, x, y, sheet| {
            let r = Reviewed::read(&bytes(turn, x, y)).unwrap();
            assert!(!r.knows_its_pages());
            assert!(r.over(&[None]).is_empty());
            let c = r.over(&[Some((page, sheet))]);
            assert_eq!(c[0].page, page);
            let Shape::Point { at } = c[0].shape else {
                panic!()
            };
            (at.x.round(), at.y.round())
        };
        // The box is 200 by 300 points: the sheet measures the same in mm.
        assert_eq!(at(0, 30, 60, (200.0, 300.0)), (20.0, 40.0));
        assert_eq!(at(180, 30, 60, (200.0, 300.0)), (180.0, 260.0));
        // Turned clockwise, the lower left corner shows at the upper left.
        assert_eq!(at(90, 10, 20, (300.0, 200.0)), (0.0, 200.0));
        assert_eq!(at(90, 30, 60, (300.0, 200.0)), (40.0, 180.0));
        assert_eq!(at(270, 30, 60, (300.0, 200.0)), (260.0, 20.0));
    }
}
