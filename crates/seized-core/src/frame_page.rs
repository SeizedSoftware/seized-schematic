//! Plot frames as pages of the plot-frame-editing project (T5.17, ADR-0076; spec MD-046):
//! the title block's lines become line elements, its captions plain texts, and its property
//! fields (page or project property, full page name, sheet) elements of their own; the rest
//! of the frame is a property of the page. The page itself shows the frame stripped of its
//! title block (an editing copy), so the sheet, its border and its paths are drawn while the
//! title block is edited. [`frame_of`] reads the page back.

use seized_geom::{Point, Shape};

use crate::command::Change;
use crate::object::{Document, Object, ObjectId};
use crate::plot_frame::{self, Field, PlotFrame, Source};
use crate::value::{Lang, Value};

/// A property field of the title block (MD-046: special texts).
pub const FIELD_CLASS: &str = "frame_field";
/// The field's source and height, as TOML.
pub const DATA_KEY: &str = "frame_field_data";
/// A column or row text (MD-037): where a path's designation stands.
pub const PATH_TEXT_CLASS: &str = "frame_path_text";
/// Its axis (`column` or `row`), index from 0 and height, as TOML.
pub const PATH_TEXT_KEY: &str = "frame_path_text_data";

/// What a column or row text element holds.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct PathText {
    pub column: bool,
    pub index: u32,
    pub height: f64,
}

/// A new column or row text on `page` at `at`.
pub fn new_path_text(page: ObjectId, at: Point, t: PathText) -> Change {
    let mut o = Object::new(PATH_TEXT_CLASS);
    o.parent = Some(page);
    o.props.insert_raw(
        crate::graphics::GEOMETRY_KEY,
        0,
        Value::Shape(Shape::Point { at }),
    );
    o.props.insert_raw(
        PATH_TEXT_KEY,
        0,
        Value::Text(toml::to_string(&t).expect("path texts serialise")),
    );
    Change::Insert(o)
}

/// Column or row text element `o`: what it is and where it stands.
pub fn path_text(o: &Object) -> Option<(PathText, Point)> {
    let at = match crate::graphics::shape_of(o)? {
        Shape::Point { at } => *at,
        _ => return None,
    };
    Some((toml::from_str(o.text(PATH_TEXT_KEY)).ok()?, at))
}

/// The changes placing the column and row texts of the frame on `page` again (MD-037):
/// every one removed, and one per column and row placed exactly at the edges of the paths.
pub fn replace_path_texts(doc: &Document, page: ObjectId) -> Result<Vec<Change>, String> {
    let header = header_of(doc, page)?;
    let height = doc
        .children(page)
        .filter_map(path_text)
        .map(|(t, _)| t.height)
        .next();
    let mut out: Vec<Change> = doc
        .children(page)
        .filter(|o| o.class == PATH_TEXT_CLASS)
        .map(|o| Change::Remove(o.id))
        .collect();
    let mut texts = header.default_path_texts();
    if let Some(h) = height {
        texts.height = h;
    }
    out.extend(path_text_changes(page, &texts));
    Ok(out)
}

fn path_text_changes(page: ObjectId, t: &plot_frame::PathTexts) -> Vec<Change> {
    let one = |column: bool, k: usize, at: &Point| {
        new_path_text(
            page,
            *at,
            PathText {
                column,
                index: k as u32,
                height: t.height,
            },
        )
    };
    t.columns
        .iter()
        .enumerate()
        .map(|(k, at)| one(true, k, at))
        .chain(t.rows.iter().enumerate().map(|(k, at)| one(false, k, at)))
        .collect()
}
/// On a frame page: the frame without its title block, as TOML.
pub const FRAME_KEY: &str = "plot_frame_editor_frame";
/// The name of the editing copy of frame `name`, which the editing page shows.
pub const EDIT_PREFIX: &str = "~edit:";

/// The editing copy's name for frame `name`.
pub fn editing_name(name: &str) -> String {
    format!("{EDIT_PREFIX}{name}")
}

#[derive(serde::Serialize, serde::Deserialize)]
struct FieldData {
    height: f64,
    source: Source,
}

/// The frame without its title block and path texts: what the editing page shows (its
/// designations stand where the page's column and row text elements are).
fn stripped(frame: &PlotFrame) -> PlotFrame {
    PlotFrame {
        lines: Vec::new(),
        fields: Vec::new(),
        images: Vec::new(),
        path_texts: Some(plot_frame::PathTexts {
            columns: Vec::new(),
            rows: Vec::new(),
            height: 2.2,
        }),
        ..frame.clone()
    }
}

/// A new field element on `page` showing `source` at `at`, `height` mm high.
pub fn new_field(page: ObjectId, at: Point, height: f64, source: Source) -> Change {
    let mut o = Object::new(FIELD_CLASS);
    o.parent = Some(page);
    o.props.insert_raw(
        crate::graphics::GEOMETRY_KEY,
        0,
        Value::Shape(Shape::Point { at }),
    );
    o.props.insert_raw(
        DATA_KEY,
        0,
        Value::Text(toml::to_string(&FieldData { height, source }).expect("fields serialise")),
    );
    Change::Insert(o)
}

/// Field element `o` as a field of the frame.
pub fn field(o: &Object) -> Option<Field> {
    let at = match crate::graphics::shape_of(o)? {
        Shape::Point { at } => *at,
        _ => return None,
    };
    let d: FieldData = toml::from_str(o.text(DATA_KEY)).ok()?;
    Some(Field {
        at,
        height: d.height,
        source: d.source,
    })
}

/// The changes storing `height` and `source` on field element `id`.
pub fn set_field(id: ObjectId, height: f64, source: &Source) -> Change {
    Change::set(
        id,
        DATA_KEY,
        Value::Text(
            toml::to_string(&FieldData {
                height,
                source: source.clone(),
            })
            .expect("fields serialise"),
        ),
    )
}

/// The changes putting `frame` on empty `page` (scale 1:1, so sheet and frame coordinates
/// agree), with the editing copy the page shows stored in the project.
pub fn page_changes(
    doc: &Document,
    page: ObjectId,
    frame: &PlotFrame,
    lang: &Lang,
) -> Result<Vec<Change>, String> {
    let header = stripped(frame);
    let editing = PlotFrame {
        name: editing_name(&frame.name),
        ..header.clone()
    };
    let mut out = plot_frame::store_copy(doc, &editing)?;
    out.push(Change::set(page, FRAME_KEY, Value::Text(header.to_toml()?)));
    out.push(Change::set(
        page,
        plot_frame::FRAME_KEY,
        Value::Text(editing.name.clone()),
    ));
    out.extend(
        frame
            .lines
            .iter()
            .map(|(a, b)| crate::graphics::new_element(page, Shape::Line { a: *a, b: *b }).1),
    );
    out.extend(path_text_changes(page, &frame.path_text_points()));
    // MD-046: the frame's images as image elements, referring to their files.
    for img in &frame.images {
        let rect = Shape::rect(img.min, img.max);
        out.push(
            crate::image::new_image(
                page,
                rect,
                &crate::files::FileRef::referenced(&img.file),
                (img.max.x - img.min.x, img.max.y - img.min.y),
            )
            .1,
        );
    }
    for f in &frame.fields {
        out.push(match &f.source {
            Source::Caption(text) => {
                crate::text::new_text(
                    page,
                    f.at,
                    [
                        (
                            crate::text::CONTENT_KEY,
                            Value::MlText(crate::value::MlText::single(lang.clone(), text.clone())),
                        ),
                        (crate::text::SIZE_KEY, Value::Coord(f.height)),
                    ],
                )
                .1
            }
            source => new_field(page, f.at, f.height, source.clone()),
        });
    }
    Ok(out)
}

/// The frame header kept on `page`: the frame without its title block.
pub fn header_of(doc: &Document, page: ObjectId) -> Result<PlotFrame, String> {
    let p = doc.get(page).ok_or("the plot frame page is gone")?;
    PlotFrame::from_toml(p.text(FRAME_KEY)).map_err(|e| format!("The plot frame page: {e}"))
}

/// The changes storing header `frame` on `page` (the properties dialog, MD-046), with the
/// editing copy the page shows following it.
pub fn set_header(
    doc: &Document,
    page: ObjectId,
    frame: &PlotFrame,
) -> Result<Vec<Change>, String> {
    let header = stripped(frame);
    let mut out = plot_frame::store_copy(
        doc,
        &PlotFrame {
            name: editing_name(&frame.name),
            ..header.clone()
        },
    )?;
    out.push(Change::set(page, FRAME_KEY, Value::Text(header.to_toml()?)));
    Ok(out)
}

/// Whether `o` is a plot frame page of the editing project.
pub fn is_frame_page(o: &Object) -> bool {
    !o.text(FRAME_KEY).is_empty()
}

/// The plot frame drawn on `page` (ADR-0076): its header with the page's lines (rectangles
/// and polylines as their sides), plain texts as captions and field elements, in stacking
/// order. Texts are read in `lang`.
pub fn frame_of(doc: &Document, page: ObjectId, lang: &Lang) -> Result<PlotFrame, String> {
    let mut frame = header_of(doc, page)?;
    // MD-037: the column and row texts as placed; a designation without one is not shown.
    let defaults = frame.default_path_texts();
    let mut placed = plot_frame::PathTexts {
        columns: Vec::new(),
        rows: Vec::new(),
        height: defaults.height,
    };
    let mut texts: Vec<(PathText, Point)> = doc.children(page).filter_map(path_text).collect();
    texts.sort_by_key(|(t, _)| (!t.column, t.index));
    for (t, at) in texts {
        placed.height = t.height;
        let v = if t.column {
            &mut placed.columns
        } else {
            &mut placed.rows
        };
        if v.len() == t.index as usize {
            v.push(at);
        }
    }
    frame.path_texts = (placed != defaults).then_some(placed);
    for o in crate::graphics::elements(doc, page) {
        match o.class.as_str() {
            crate::props::class::GRAPHICAL_ELEMENT => {
                if let Some(s) = crate::graphics::shape_of(o) {
                    frame.lines.extend(segments(s));
                }
            }
            crate::props::class::TEXT => {
                let Some(Shape::Point { at }) = crate::graphics::shape_of(o) else {
                    continue;
                };
                frame.fields.push(Field {
                    at: *at,
                    height: crate::format::number(o, crate::text::SIZE_KEY).unwrap_or(2.5),
                    source: Source::Caption(crate::text::content_of(o, lang)),
                });
            }
            FIELD_CLASS => frame.fields.extend(field(o)),
            crate::props::class::IMAGE => {
                if let Some(s) = crate::graphics::shape_of(o) {
                    let (min, max) = bounds(s);
                    frame.images.push(plot_frame::FrameImage {
                        file: crate::image::file_of(o).to_string(),
                        min,
                        max,
                    });
                }
            }
            _ => {}
        }
    }
    Ok(frame)
}

/// The axis-parallel box of `s`'s points.
fn bounds(s: &Shape) -> (Point, Point) {
    let v = s.vertices();
    let (mut min, mut max) = (v[0], v[0]);
    for p in &v {
        min = Point::new(min.x.min(p.x), min.y.min(p.y));
        max = Point::new(max.x.max(p.x), max.y.max(p.y));
    }
    (min, max)
}

/// The straight sides of `s` a title block keeps: a line, a rectangle's four sides, a
/// polyline's straight segments; none for curves.
fn segments(s: &Shape) -> Vec<(Point, Point)> {
    match s {
        Shape::Line { a, b } => vec![(*a, *b)],
        Shape::Rectangle { .. } | Shape::Polyline { .. } => {
            let pts = s.element_points();
            let closed = matches!(s, Shape::Rectangle { .. })
                || matches!(s, Shape::Polyline { closed: true, .. });
            let curved =
                matches!(s, Shape::Polyline { bulges, .. } if bulges.iter().any(|b| *b != 0.0));
            if curved || pts.len() < 2 {
                return Vec::new();
            }
            let mut v: Vec<(Point, Point)> = pts.windows(2).map(|w| (w[0], w[1])).collect();
            if closed {
                v.push((pts[pts.len() - 1], pts[0]));
            }
            v
        }
        _ => Vec::new(),
    }
}

/// The elements on `page` a plot frame does not keep (curves, images, components...), by
/// kind with their count: saving leaves them out, so the editor says so.
pub fn not_kept(doc: &Document, page: ObjectId) -> Vec<(&'static str, usize)> {
    let mut out: Vec<(&'static str, usize)> = Vec::new();
    for o in crate::graphics::elements(doc, page) {
        let kept = match o.class.as_str() {
            crate::props::class::GRAPHICAL_ELEMENT => {
                crate::graphics::shape_of(o).is_some_and(|s| !segments(s).is_empty())
            }
            crate::props::class::TEXT => {
                matches!(crate::graphics::shape_of(o), Some(Shape::Point { .. }))
            }
            FIELD_CLASS | PATH_TEXT_CLASS | crate::props::class::IMAGE => true,
            _ => false,
        };
        if kept {
            continue;
        }
        let kind = crate::graphics::kind_name(o);
        match out.iter_mut().find(|(k, _)| *k == kind) {
            Some((_, n)) => *n += 1,
            None => out.push((kind, 1)),
        }
    }
    out
}

/// What field element `o` shows in the editor: its source in angle brackets.
pub fn label(o: &Object) -> Option<String> {
    if let Some((t, _)) = path_text(o) {
        let axis = if t.column { "Column" } else { "Row" };
        return Some(format!("<{axis} {}>", t.index + 1));
    }
    let f = field(o)?;
    let reg = crate::props::PropertyRegistry::shared();
    let name = |class: &str, key: &str| {
        reg.get(class, key)
            .map_or_else(|| key.to_string(), |d| d.name.clone())
    };
    Some(match &f.source {
        Source::Caption(t) => t.clone(),
        Source::Page(k) => format!("<Page: {}>", name(crate::props::class::PAGE, k)),
        Source::Project(k) => format!("<Project: {}>", name(crate::props::class::PROJECT, k)),
        Source::Segment(k) => format!("<Segment: {}>", name(crate::segments::CLASS, k)),
        Source::FullName => "<Full page name>".into(),
        Source::Sheet => "<Sheet>".into(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Session;
    use seized_geom::pt;

    fn session_with_page() -> (Session, ObjectId) {
        let mut s = Session::new(Document::new(), crate::props::PropertyRegistry::standard());
        let root = Object::new(crate::props::class::PROJECT);
        let mut page = Object::new(crate::props::class::PAGE);
        page.parent = Some(root.id);
        let id = page.id;
        s.commit_system("p", vec![Change::Insert(root), Change::Insert(page)])
            .unwrap();
        (s, id)
    }

    #[test]
    fn a_frame_survives_its_page() {
        // ADR-0076: everything a frame holds comes back from its editing page; the page
        // shows the frame without its title block.
        // MD-046: a logo comes back too.
        let mut frame = plot_frame::built_in()[0].clone();
        frame.images.push(plot_frame::FrameImage {
            file: "$(DOCUMENTS)/logo.png".into(),
            min: pt(300.0, 10.0),
            max: pt(340.0, 30.0),
        });
        let (mut s, page) = session_with_page();
        let lang = Lang::new("en");
        let c = page_changes(&s.doc, page, &frame, &lang).unwrap();
        s.commit("open", c).unwrap();
        assert_eq!(frame_of(&s.doc, page, &lang).unwrap(), frame);
        let shown = plot_frame::of(&s.doc, s.doc.get(page).unwrap());
        assert_eq!(shown.name, editing_name(&frame.name));
        assert!(shown.lines.is_empty() && shown.fields.is_empty() && shown.images.is_empty());
        assert!(
            shown
                .path_texts
                .as_ref()
                .is_some_and(|t| t.columns.is_empty())
        );
        assert_eq!(shown.columns, frame.columns);
        assert!(not_kept(&s.doc, page).is_empty());
        let labels: Vec<String> = s.doc.children(page).filter_map(label).collect();
        assert!(labels.contains(&"<Sheet>".to_string()), "{labels:?}");
    }

    #[test]
    fn rectangles_become_sides_and_curves_are_named() {
        let (mut s, page) = session_with_page();
        let lang = Lang::new("en");
        let mut frame = plot_frame::built_in()[0].clone();
        frame.lines.clear();
        frame.fields.clear();
        let mut c = page_changes(&s.doc, page, &frame, &lang).unwrap();
        c.push(
            crate::graphics::new_element(
                page,
                Shape::Rectangle {
                    corner: pt(10.0, 10.0),
                    width: 20.0,
                    height: 10.0,
                    angle: 0.0,
                },
            )
            .1,
        );
        c.push(
            crate::graphics::new_element(
                page,
                Shape::Circle {
                    center: pt(0.0, 0.0),
                    radius: 1.0,
                },
            )
            .1,
        );
        s.commit("open", c).unwrap();
        let f = frame_of(&s.doc, page, &lang).unwrap();
        assert_eq!(f.lines.len(), 4);
        assert_eq!(not_kept(&s.doc, page), [("Circle", 1)]);
    }

    #[test]
    fn placing_column_and_row_texts_again_puts_one_on_each_edge() {
        // MD-037 acceptance: re-placing on a 3-column, 3-row frame leaves exactly 3 column
        // and 3 row texts on the edges; a moved text is saved where it stands.
        let (mut s, page) = session_with_page();
        let lang = Lang::new("en");
        let mut frame = plot_frame::built_in()[0].clone();
        frame.columns.count = 3;
        frame.rows.count = 3;
        let c = page_changes(&s.doc, page, &frame, &lang).unwrap();
        s.commit("open", c).unwrap();
        let first = s
            .doc
            .children(page)
            .find(|o| o.class == PATH_TEXT_CLASS)
            .unwrap()
            .id;
        s.commit(
            "move",
            vec![Change::set(
                first,
                crate::graphics::GEOMETRY_KEY,
                Value::Shape(Shape::Point { at: pt(5.0, 5.0) }),
            )],
        )
        .unwrap();
        let moved = frame_of(&s.doc, page, &lang).unwrap();
        assert_eq!(moved.path_texts.unwrap().columns[0], pt(5.0, 5.0));
        let c = replace_path_texts(&s.doc, page).unwrap();
        s.commit("again", c).unwrap();
        let texts: Vec<(PathText, Point)> = s.doc.children(page).filter_map(path_text).collect();
        assert_eq!(texts.iter().filter(|(t, _)| t.column).count(), 3);
        assert_eq!(texts.iter().filter(|(t, _)| !t.column).count(), 3);
        let back = frame_of(&s.doc, page, &lang).unwrap();
        assert_eq!(back.path_texts, None, "back on the edges");
        assert_eq!(back.path_text_points(), frame.default_path_texts());
    }
}
