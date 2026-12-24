//! QR codes on pages (T2.20; spec GED-047): elements of class `qr_code` whose geometry is
//! their square, encoding a text that may hold page and project properties.

use seized_geom::Shape;

use crate::command::Change;
use crate::object::{Document, Object, ObjectId};
use crate::props::class;
use crate::value::{DisplayFormat, Value};

/// What the code holds (GED-047's block format): text with `{page:key}` and
/// `{project:key}` standing for those properties' values.
pub const CONTENT_KEY: &str = "qr_content";

/// Project setting: the encoding of QR codes (GED-048): UTF-8, or Shift JIS for Japanese.
pub const ENCODING_SETTING: &str = "project.graphics.qr_encoding";
pub const ENCODINGS: &[&str] = &["UTF-8", "Shift JIS"];

/// A new QR code on `page` in square `frame`, holding `content`.
pub fn new_qr(page: ObjectId, frame: Shape, content: &str) -> (ObjectId, Change) {
    let mut o = Object::new(class::QR_CODE);
    o.parent = Some(page);
    o.props
        .insert_raw(crate::graphics::GEOMETRY_KEY, 0, Value::Shape(frame));
    o.props
        .insert_raw(CONTENT_KEY, 0, Value::Text(content.to_string()));
    (o.id, Change::Insert(o))
}

/// The placeholder for property `key` of the page (`project`: of the project).
pub fn placeholder(project: bool, key: &str) -> String {
    format!("{{{}:{key}}}", if project { "project" } else { "page" })
}

/// What QR code `o` encodes now: its content with each placeholder replaced by the
/// property's value, as displayed (an empty content gives an empty code).
pub fn content(doc: &Document, o: &Object, project: ObjectId, f: &DisplayFormat) -> String {
    let format = o.get(CONTENT_KEY).and_then(Value::as_text).unwrap_or("");
    fill_placeholders(
        format,
        o.parent.and_then(|p| doc.get(p)),
        doc.get(project),
        f,
    )
}

/// `format` with each `{page:key}` and `{project:key}` replaced by that property of `page`
/// and `project` as displayed; other braces are kept as written. QR codes (GED-047) and file
/// names of exports (PAGE-033) are made this way.
pub fn fill_placeholders(
    format: &str,
    page: Option<&Object>,
    project: Option<&Object>,
    f: &DisplayFormat,
) -> String {
    let mut out = String::new();
    let mut rest = format;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let tail = &rest[open + 1..];
        let Some(close) = tail.find('}') else {
            out.push_str(&rest[open..]);
            return out;
        };
        let token = &tail[..close];
        let owner = match token.split_once(':') {
            Some(("page", key)) => page.map(|p| (p, key)),
            Some(("project", key)) => project.map(|p| (p, key)),
            _ => None,
        };
        match owner {
            Some((owner, key)) => {
                out.push_str(&owner.get(key).map(|v| v.display(f)).unwrap_or_default());
            }
            // Not a placeholder: kept as written.
            None => out.push_str(&rest[open..open + close + 2]),
        }
        rest = &tail[close + 1..];
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placeholders_take_the_page_and_project_values() {
        let mut doc = Document::new();
        let mut project = Object::new(class::PROJECT);
        project
            .props
            .insert_raw("project_name", 0, Value::Text("Plant".into()));
        let mut page = Object::new(class::PAGE);
        page.parent = Some(project.id);
        page.props
            .insert_raw("page_name", 0, Value::Text("3".into()));
        let (_, Change::Insert(mut qr)) = new_qr(
            page.id,
            Shape::rect(seized_geom::pt(0.0, 0.0), seized_geom::pt(10.0, 10.0)),
            "",
        ) else {
            panic!()
        };
        let text = format!(
            "https://plant.example/{}/{} {{x}}",
            placeholder(true, "project_name"),
            placeholder(false, "page_name")
        );
        qr.props.insert_raw(CONTENT_KEY, 0, Value::Text(text));
        let pid = project.id;
        doc.insert(project);
        doc.insert(page);
        let f = DisplayFormat {
            lang: crate::value::Lang::new("en"),
            source: crate::value::Lang::new("en"),
            date_time: Default::default(),
            unit_blank: false,
            units: Default::default(),
        };
        assert_eq!(
            content(&doc, &qr, pid, &f),
            "https://plant.example/Plant/3 {x}"
        );
    }
}
