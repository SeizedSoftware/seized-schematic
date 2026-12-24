//! Forms as pages of the form-editing project (T5.16, ADR-0075; spec MD-025, MD-035…040,
//! MD-044): a form's static graphics become graphical elements and texts, and each of its
//! own items becomes an element of its own class: placeholder texts, special texts, next-form
//! insertion points, dynamic areas and the static form's reporting origin. Each keeps its
//! data as TOML and its position as its geometry, so the graphical editor's tools move,
//! copy and delete them. The rest of the form (type, rows, columns, separators...) is a
//! property of the page. [`form_of`] reads the page back, so a form survives the round trip.

use seized_geom::{Point, Shape};
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::command::Change;
use crate::form::{Area, AreaKind, Form, NextForm, PlaceholderText, SpecialText};
use crate::format::Choice;
use crate::object::{Document, Object, ObjectId};
use crate::symbol::Label;
use crate::value::{Lang, Value};

/// A placeholder text of the form being edited (MD-036).
pub const PLACEHOLDER_CLASS: &str = "form_placeholder";
/// A special text (MD-037).
pub const SPECIAL_CLASS: &str = "form_special_text";
/// A next form's insertion point (MD-040).
pub const NEXT_FORM_CLASS: &str = "form_next_form";
/// A dynamic area (MD-039), drawn as its rectangle.
pub const AREA_CLASS: &str = "form_area";
/// Where a static form starts reporting (its first data row's top, MD-030): moved, never
/// deleted.
pub const ORIGIN_CLASS: &str = "form_origin";

/// The element's own data, as TOML: everything but its position.
pub const DATA_KEY: &str = "form_element_data";
/// On a form page: the form without its graphics and elements, as TOML.
pub const FORM_KEY: &str = "form_editor_form";

/// User settings of the form editor's view (MD-044): placeholder texts hidden; the rows and
/// columns drawn. "Properties as numbers" is the symbol editor's setting
/// ([`crate::symbol_page::NUMBERS_SETTING`]), which form pages follow too.
pub const HIDE_PLACEHOLDERS_SETTING: &str = "user.forms.hide_placeholders";
pub const PATHS_SETTING: &str = "user.forms.show_paths";

/// The classes of the form editor's own elements.
pub const CLASSES: [&str; 5] = [
    PLACEHOLDER_CLASS,
    SPECIAL_CLASS,
    NEXT_FORM_CLASS,
    AREA_CLASS,
    ORIGIN_CLASS,
];

/// Whether `o` is one of the form editor's own elements.
pub fn is_form_element(o: &Object) -> bool {
    CLASSES.contains(&o.class.as_str())
}

/// The width an area takes when the form gives none: a common report table's.
const DEFAULT_AREA_WIDTH: f64 = 180.0;

fn data<T: Serialize>(v: &T) -> Value {
    Value::Text(toml::to_string(v).expect("form elements serialise"))
}

fn read<T: DeserializeOwned>(o: &Object) -> Result<T, String> {
    toml::from_str(o.text(DATA_KEY)).map_err(|e| format!("{}: {e}", o.class))
}

fn at(o: &Object) -> Option<Point> {
    match crate::graphics::shape_of(o)? {
        Shape::Point { at } => Some(*at),
        _ => None,
    }
}

fn element(class: &str, page: ObjectId, shape: Shape, value: Option<Value>) -> Change {
    let mut o = Object::new(class);
    o.parent = Some(page);
    o.props
        .insert_raw(crate::graphics::GEOMETRY_KEY, 0, Value::Shape(shape));
    if let Some(v) = value {
        o.props.insert_raw(DATA_KEY, 0, v);
    }
    Change::Insert(o)
}

/// A new placeholder text element on `page` (MD-036), at `p.at`.
pub fn new_placeholder(page: ObjectId, p: &PlaceholderText) -> Change {
    element(
        PLACEHOLDER_CLASS,
        page,
        Shape::Point { at: p.at },
        Some(data(p)),
    )
}

/// A new special text element on `page` (MD-037), at `s.at`.
pub fn new_special(page: ObjectId, s: &SpecialText) -> Change {
    element(
        SPECIAL_CLASS,
        page,
        Shape::Point { at: s.at },
        Some(data(s)),
    )
}

/// A new next-form insertion point on `page` (MD-040), at `n.at`.
pub fn new_next_form(page: ObjectId, n: &NextForm) -> Change {
    element(
        NEXT_FORM_CLASS,
        page,
        Shape::Point { at: n.at },
        Some(data(n)),
    )
}

/// A new dynamic area on `page` (MD-039): its rectangle from its top, left, width and
/// height.
pub fn new_area(page: ObjectId, a: &Area) -> Change {
    element(AREA_CLASS, page, area_shape(a), Some(data(a)))
}

fn area_shape(a: &Area) -> Shape {
    let width = if a.width > 0.0 {
        a.width
    } else {
        DEFAULT_AREA_WIDTH
    };
    Shape::Rectangle {
        corner: Point::new(a.left, a.top - a.height),
        width,
        height: a.height,
        angle: 0.0,
    }
}

/// Area `a` with its top, left, width and height taken from rectangle `shape`; any
/// rectangle drawn from any corner counts (MD-039: start and end point).
pub fn area_from(a: &Area, shape: &Shape) -> Area {
    let b = shape.bounds();
    Area {
        top: b.max.y,
        height: b.max.y - b.min.y,
        left: b.min.x,
        width: b.max.x - b.min.x,
        ..a.clone()
    }
}

/// The changes putting `form` on empty `page`.
pub fn page_changes(page: ObjectId, form: &Form, lang: &Lang) -> Vec<Change> {
    let header = Form {
        graphics: Default::default(),
        areas: Vec::new(),
        placeholders: Vec::new(),
        special_texts: Vec::new(),
        next_forms: Vec::new(),
        ..form.clone()
    };
    let mut out = vec![
        Change::set(page, FORM_KEY, data(&header)),
        element(ORIGIN_CLASS, page, Shape::Point { at: form.origin }, None),
    ];
    out.extend(
        form.graphics
            .shapes
            .iter()
            .map(|s| crate::graphics::new_element(page, s.clone()).1),
    );
    out.extend(
        form.graphics
            .labels
            .iter()
            .map(|l| label_change(page, l, lang)),
    );
    out.extend(form.areas.iter().map(|a| new_area(page, a)));
    out.extend(form.placeholders.iter().map(|p| new_placeholder(page, p)));
    out.extend(form.special_texts.iter().map(|s| new_special(page, s)));
    out.extend(form.next_forms.iter().map(|n| new_next_form(page, n)));
    out
}

fn label_change(page: ObjectId, l: &Label, lang: &Lang) -> Change {
    crate::text::new_text(
        page,
        l.at,
        [
            (
                crate::text::CONTENT_KEY,
                Value::MlText(crate::value::MlText::single(lang.clone(), l.text.clone())),
            ),
            (crate::text::SIZE_KEY, Value::Coord(l.size)),
            (crate::text::ALIGNMENT_KEY, Value::Int(l.align)),
        ],
    )
    .1
}

/// The form header kept on `page`: the form without its graphics and elements.
pub fn header_of(doc: &Document, page: ObjectId) -> Result<Form, String> {
    let p = doc.get(page).ok_or("the form page is gone")?;
    Form::from_toml(p.text(FORM_KEY)).map_err(|e| format!("The form page: {e}"))
}

/// The change storing header `form` on `page` (the form properties dialog, MD-038).
pub fn set_header(page: ObjectId, form: &Form) -> Change {
    let header = Form {
        graphics: Default::default(),
        areas: Vec::new(),
        placeholders: Vec::new(),
        special_texts: Vec::new(),
        next_forms: Vec::new(),
        ..form.clone()
    };
    Change::set(page, FORM_KEY, data(&header))
}

/// The form drawn on `page` (ADR-0075): its header with the page's graphics and elements,
/// in stacking order. Texts are read in `lang`, the language they were written in.
pub fn form_of(doc: &Document, page: ObjectId, lang: &Lang) -> Result<Form, String> {
    let mut form = header_of(doc, page)?;
    for o in crate::graphics::elements(doc, page) {
        match o.class.as_str() {
            crate::props::class::GRAPHICAL_ELEMENT => {
                if let Some(s) = crate::graphics::shape_of(o) {
                    form.graphics.shapes.push(s.clone());
                }
            }
            crate::props::class::TEXT => {
                let Some(p) = at(o) else { continue };
                form.graphics.labels.push(Label {
                    text: crate::text::content_of(o, lang),
                    at: p,
                    size: crate::format::number(o, crate::text::SIZE_KEY).unwrap_or(2.5),
                    align: o
                        .get(crate::text::ALIGNMENT_KEY)
                        .and_then(Value::as_int)
                        .unwrap_or(0),
                });
            }
            ORIGIN_CLASS => {
                if let Some(p) = at(o) {
                    form.origin = p;
                }
            }
            // MD-025: a symbol placed on a form is plain graphics there, without its
            // property texts.
            crate::function::CLASS => {
                if let Some((_, v)) = crate::component::placed_variant(doc, o) {
                    form.graphics.shapes.extend(v.shapes);
                    form.graphics.labels.extend(v.labels);
                }
            }
            PLACEHOLDER_CLASS => {
                let mut p: PlaceholderText = read(o)?;
                p.at = at(o).unwrap_or(p.at);
                form.placeholders.push(p);
            }
            SPECIAL_CLASS => {
                let mut s: SpecialText = read(o)?;
                s.at = at(o).unwrap_or(s.at);
                form.special_texts.push(s);
            }
            NEXT_FORM_CLASS => {
                let mut n: NextForm = read(o)?;
                n.at = at(o).unwrap_or(n.at);
                form.next_forms.push(n);
            }
            AREA_CLASS => {
                let a: Area = read(o)?;
                form.areas.push(match crate::graphics::shape_of(o) {
                    Some(s) => area_from(&a, s),
                    None => a,
                });
            }
            _ => {}
        }
    }
    Ok(form)
}

/// The elements on `page` a form does not keep (images, dimensions, components...), by
/// kind with their count: saving leaves them out, so the editor says so (ADR-0075).
pub fn not_kept(doc: &Document, page: ObjectId) -> Vec<(&'static str, usize)> {
    let mut out: Vec<(&'static str, usize)> = Vec::new();
    for o in crate::graphics::elements(doc, page) {
        let kept = is_form_element(o)
            || o.class == crate::props::class::GRAPHICAL_ELEMENT
            || (o.class == crate::function::CLASS
                && crate::component::placed_variant(doc, o).is_some())
            || (o.class == crate::props::class::TEXT && at(o).is_some());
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

/// Element `o`'s data with `edit` applied, as the change storing it; none when `o` is no
/// form element of type `T`.
pub fn edit<T: Serialize + DeserializeOwned>(
    o: &Object,
    edit: impl FnOnce(&mut T),
) -> Result<Change, String> {
    let mut v: T = read(o)?;
    edit(&mut v);
    Ok(Change::set(o.id, DATA_KEY, data(&v)))
}

/// Placeholder text element `o`'s data.
pub fn placeholder(o: &Object) -> Result<PlaceholderText, String> {
    let mut p: PlaceholderText = read(o)?;
    p.at = at(o).unwrap_or(p.at);
    Ok(p)
}

/// Special text element `o`'s data.
pub fn special(o: &Object) -> Result<SpecialText, String> {
    let mut s: SpecialText = read(o)?;
    s.at = at(o).unwrap_or(s.at);
    Ok(s)
}

/// Next-form element `o`'s data.
pub fn next_form(o: &Object) -> Result<NextForm, String> {
    let mut n: NextForm = read(o)?;
    n.at = at(o).unwrap_or(n.at);
    Ok(n)
}

/// Area element `o`'s data, its extent from its rectangle.
pub fn area(o: &Object) -> Result<Area, String> {
    let a: Area = read(o)?;
    Ok(match crate::graphics::shape_of(o) {
        Some(s) => area_from(&a, s),
        None => a,
    })
}

/// The changes storing `p`, `s`, `n` or `a` on existing element `o`: its data and position.
pub fn replace<T: Serialize>(o: &Object, value: &T, shape: Shape) -> Vec<Change> {
    vec![
        Change::set(o.id, DATA_KEY, data(value)),
        Change::set(o.id, crate::graphics::GEOMETRY_KEY, Value::Shape(shape)),
    ]
}

/// The text the editor shows for element `o` (MD-036, MD-037, MD-039, MD-040): a placeholder
/// as its data element and the properties it formats in angle brackets, a special text as
/// its owner and property, a next form as its report type and form, an area as its kind.
/// None for the origin and unreadable elements.
pub fn label(o: &Object, form_type: &str) -> Option<String> {
    let reg = crate::props::PropertyRegistry::shared();
    let prop_name = |class: &str, key: &str| {
        reg.get(class, key)
            .map_or_else(|| key.to_string(), |d| d.name.clone())
    };
    match o.class.as_str() {
        PLACEHOLDER_CLASS => {
            let p = placeholder(o).ok()?;
            // Any form type naming the element serves when the form's own is unknown (an
            // element copied off its form).
            let element = crate::form::form_type(form_type)
                .into_iter()
                .chain(crate::form::form_types())
                .find_map(|t| t.elements.iter().find(|e| e.key == p.element))
                .map_or_else(|| p.element.clone(), |e| e.name.clone());
            let class = crate::form::element_class(form_type, &p.element);
            let props: Vec<String> = p
                .format
                .elements
                .iter()
                .filter_map(|e| match e {
                    crate::block_format::Element::Property(pe) if pe.slot > 0 => {
                        Some(format!("{}[{}]", prop_name(class, &pe.key), pe.slot))
                    }
                    crate::block_format::Element::Property(pe) => Some(prop_name(class, &pe.key)),
                    crate::block_format::Element::Number { value } => Some(value.to_string()),
                    crate::block_format::Element::Operator { op } => Some(op.symbol().into()),
                    crate::block_format::Element::Separator { .. } => None,
                })
                .collect();
            let element = if p.index > 0 {
                format!("{element} {}", p.index)
            } else {
                element
            };
            // MD-041: a graphic placeholder names its assignment.
            let shown = match p.graphic {
                Some(crate::form::GraphicSource::Index(n)) => format!("index to graphic [{n}]"),
                Some(crate::form::GraphicSource::Definition) => {
                    "function definition to graphic".to_string()
                }
                Some(crate::form::GraphicSource::Property(n)) => {
                    format!("property/value to graphic [{n}]")
                }
                Some(crate::form::GraphicSource::Symbol) => "symbol graphic".to_string(),
                Some(crate::form::GraphicSource::PartMacro) => "macro of the part".to_string(),
                None => props.join(", "),
            };
            Some(format!("<{element}: {shown}>"))
        }
        SPECIAL_CLASS => {
            let s = special(o).ok()?;
            let (owner, class) = if s.page {
                ("Page", crate::props::class::PAGE)
            } else {
                ("Project", crate::props::class::PROJECT)
            };
            Some(format!("<{owner}: {}>", prop_name(class, &s.key)))
        }
        NEXT_FORM_CLASS => {
            let n = next_form(o).ok()?;
            let t = crate::form::form_type(&n.report_type)
                .map_or_else(|| n.report_type.clone(), |t| t.name.clone());
            Some(format!("Next form: {t} / {}", n.form))
        }
        AREA_CLASS => Some(
            AreaKind::from_code(read::<Area>(o).ok()?.kind)
                .name()
                .to_string(),
        ),
        _ => None,
    }
}

/// Form element `o` as plain graphics, for pasting it outside a form (MD-025: across editor
/// types the content becomes simple graphics): a placeholder text, special text or next-form
/// insertion point becomes a text showing what it outputs, an area its rectangle; the
/// origin is left out. Other objects stay as they are.
pub fn as_plain(o: &Object) -> Option<Object> {
    if !is_form_element(o) {
        return Some(o.clone());
    }
    let shape = crate::graphics::shape_of(o)?.clone();
    let mut plain = match o.class.as_str() {
        ORIGIN_CLASS => return None,
        AREA_CLASS => {
            let mut g = Object::new(crate::props::class::GRAPHICAL_ELEMENT);
            g.props
                .insert_raw(crate::graphics::GEOMETRY_KEY, 0, Value::Shape(shape));
            g
        }
        _ => {
            let Shape::Point { at } = shape else {
                return None;
            };
            let Change::Insert(t) = crate::text::new_text(
                ObjectId::new(),
                at,
                [(
                    crate::text::CONTENT_KEY,
                    Value::Text(label(o, "").unwrap_or_default()),
                )],
            )
            .1
            else {
                return None;
            };
            t
        }
    };
    plain.id = o.id;
    plain.parent = o.parent;
    Some(plain)
}

/// The placeholder texts on `page` lying in area element `area` (MD-039: "select associated
/// objects"): those whose insertion point is within its rectangle's height. Only the area's
/// top and height count (MD-028).
pub fn in_area(doc: &Document, page: ObjectId, area_id: ObjectId) -> Vec<ObjectId> {
    let Some(a) = doc.get(area_id).and_then(|o| area(o).ok()) else {
        return Vec::new();
    };
    crate::graphics::elements(doc, page)
        .into_iter()
        .filter(|o| o.class == PLACEHOLDER_CLASS)
        .filter(|o| at(o).is_some_and(|p| a.holds(p.y)))
        .map(|o| o.id)
        .collect()
}

/// The elements of area kind `kind` on `page` (MD-039 mark commands): the area and its
/// placeholder texts.
pub fn mark(doc: &Document, page: ObjectId, kind: AreaKind) -> Vec<ObjectId> {
    let areas: Vec<&Object> = crate::graphics::elements(doc, page)
        .into_iter()
        .filter(|o| o.class == AREA_CLASS)
        .filter(|o| read::<Area>(o).is_ok_and(|a| a.kind() == kind))
        .collect();
    // MD-039: of several areas of a kind only the first is used.
    let Some(a) = areas.first() else {
        return Vec::new();
    };
    let mut out = vec![a.id];
    out.extend(in_area(doc, page, a.id));
    out
}

/// The changes assigning placeholder elements `ids` to area `area_id` (MD-039): each moves
/// vertically into the area by as little as it takes, keeping its offset from the others
/// where they fit together.
pub fn assign_to_area(
    doc: &Document,
    ids: &[ObjectId],
    area_id: ObjectId,
) -> Result<Vec<Change>, String> {
    let a = doc
        .get(area_id)
        .filter(|o| o.class == AREA_CLASS)
        .ok_or_else(|| "Select a dynamic area".to_string())
        .and_then(area)?;
    let points: Vec<(ObjectId, Point)> = ids
        .iter()
        .filter_map(|id| doc.get(*id))
        .filter(|o| o.class == PLACEHOLDER_CLASS)
        .filter_map(|o| Some((o.id, at(o)?)))
        .collect();
    if points.is_empty() {
        return Err("Select placeholder texts to assign".into());
    }
    let bottom = a.top - a.height;
    let lo = points
        .iter()
        .map(|(_, p)| p.y)
        .fold(f64::INFINITY, f64::min);
    let hi = points
        .iter()
        .map(|(_, p)| p.y)
        .fold(f64::NEG_INFINITY, f64::max);
    // Together when they fit; else each is clamped on its own.
    let shift = if hi - lo <= a.height {
        if hi > a.top {
            a.top - hi
        } else if lo < bottom {
            bottom - lo
        } else {
            0.0
        }
    } else {
        f64::NAN
    };
    Ok(points
        .into_iter()
        .map(|(id, p)| {
            let y = if shift.is_nan() {
                p.y.clamp(bottom, a.top)
            } else {
                p.y + shift
            };
            Change::set(
                id,
                crate::graphics::GEOMETRY_KEY,
                Value::Shape(Shape::Point {
                    at: Point::new(p.x, y),
                }),
            )
        })
        .collect())
}

/// The lines of the form's rows and columns (MD-044 "schematic paths"): from the origin,
/// the signed row height and column width, as many as the form has.
pub fn path_lines(form: &Form, extent: f64) -> Vec<(Point, Point)> {
    let o = form.origin;
    let mut out = Vec::new();
    let rows = form.rows.min(500);
    let columns = form.columns.min(500);
    let width = if form.column_width != 0.0 {
        form.column_width * f64::from(columns)
    } else {
        extent
    };
    for r in 0..=rows {
        let y = o.y - form.row_height * f64::from(r);
        out.push((Point::new(o.x, y), Point::new(o.x + width, y)));
    }
    if form.column_width != 0.0 {
        let height = form.row_height * f64::from(rows);
        for c in 0..=columns {
            let x = o.x + form.column_width * f64::from(c);
            out.push((Point::new(x, o.y), Point::new(x, o.y - height)));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block_format::BlockFormat;
    use crate::command::Session;
    use crate::form::{AlignmentBox, Handling, Summation};
    use seized_geom::pt;

    fn format(key: &str) -> BlockFormat {
        BlockFormat::of_property(key)
    }

    fn placeholder_at(at: Point, element: &str, key: &str) -> PlaceholderText {
        PlaceholderText {
            at,
            element: element.into(),
            index: 0,
            format: format(key),
            size: 2.5,
            align: 0,
            angle: 0.0,
            summation: Summation::None.code(),
            add_up_in_row: false,
            replace_identical: true,
            all_connections: false,
            form_positions: 0,
            alignment_box: Some(AlignmentBox {
                width: 30.0,
                height: 4.0,
                remove_breaks: true,
                draw: false,
                wrap: false,
            }),
            display: 0,
            graphic: None,
        }
    }

    fn sample() -> Form {
        let mut f = Form::new("Parts", "parts_list");
        f.handling = Handling::Dynamic.code();
        f.rows = 30;
        f.origin = pt(10.0, 250.0);
        f.graphics.shapes.push(Shape::Line {
            a: pt(0.0, 0.0),
            b: pt(100.0, 0.0),
        });
        f.graphics.labels.push(Label {
            text: "Part number".into(),
            at: pt(10.0, 260.0),
            size: 3.0,
            align: 0,
        });
        f.areas.push(Area {
            kind: AreaKind::Data.code(),
            top: 250.0,
            height: 5.0,
            reuse_for_new_column: false,
            no_line_feed: false,
            sort_headers: 0,
            new_column_per_device: false,
            left: 10.0,
            width: 170.0,
            distribution: 0,
            condition: Default::default(),
        });
        f.placeholders
            .push(placeholder_at(pt(12.0, 248.0), "part", "part.part_number"));
        f.special_texts.push(SpecialText {
            at: pt(150.0, 20.0),
            page: true,
            key: "page_name".into(),
            size: 2.5,
            align: 0,
        });
        f.next_forms.push(NextForm {
            at: pt(10.0, 30.0),
            report_type: "parts_list".into(),
            form: "Accessories".into(),
            filter: None,
            sort: vec!["part.part_number".into()],
            new_page: true,
        });
        f
    }

    fn session_with_page() -> (Session, ObjectId) {
        let mut s = Session::new(Document::new(), crate::props::PropertyRegistry::standard());
        let page = Object::new(crate::props::class::PAGE);
        let id = page.id;
        s.commit_system("p", vec![Change::Insert(page)]).unwrap();
        (s, id)
    }

    #[test]
    fn a_form_survives_its_page() {
        // ADR-0075: everything a form holds comes back from its editing page.
        let f = sample();
        let (mut s, page) = session_with_page();
        let lang = Lang::new("en");
        s.commit("open", page_changes(page, &f, &lang)).unwrap();
        assert_eq!(form_of(&s.doc, page, &lang).unwrap(), f);
    }

    #[test]
    fn moved_elements_and_a_redrawn_area_are_read_from_their_geometry() {
        // MD-039: an area counts by its rectangle; the editor's tools move placeholders.
        let f = sample();
        let (mut s, page) = session_with_page();
        let lang = Lang::new("en");
        s.commit("open", page_changes(page, &f, &lang)).unwrap();
        let ph = s
            .doc
            .children(page)
            .find(|o| o.class == PLACEHOLDER_CLASS)
            .unwrap()
            .id;
        let area_id = s
            .doc
            .children(page)
            .find(|o| o.class == AREA_CLASS)
            .unwrap()
            .id;
        s.commit(
            "move",
            vec![
                Change::set(
                    ph,
                    crate::graphics::GEOMETRY_KEY,
                    Value::Shape(Shape::Point {
                        at: pt(50.0, 120.0),
                    }),
                ),
                Change::set(
                    area_id,
                    crate::graphics::GEOMETRY_KEY,
                    Value::Shape(Shape::Rectangle {
                        corner: pt(200.0, 130.0),
                        width: -190.0,
                        height: -10.0,
                        angle: 0.0,
                    }),
                ),
            ],
        )
        .unwrap();
        let back = form_of(&s.doc, page, &lang).unwrap();
        assert_eq!(back.placeholders[0].at, pt(50.0, 120.0));
        let a = &back.areas[0];
        assert_eq!(
            (a.top, a.height, a.left, a.width),
            (130.0, 10.0, 10.0, 190.0)
        );
        assert_eq!(in_area(&s.doc, page, area_id), [ph]);
    }

    #[test]
    fn assigning_placeholders_moves_them_into_the_area() {
        // MD-039 acceptance: "assign objects to area" then "select associated objects"
        // highlights the same placeholders.
        let mut f = sample();
        f.placeholders
            .push(placeholder_at(pt(40.0, 100.0), "part", "part.type_number"));
        f.placeholders
            .push(placeholder_at(pt(80.0, 102.0), "device", "device_tag"));
        let (mut s, page) = session_with_page();
        let lang = Lang::new("en");
        s.commit("open", page_changes(page, &f, &lang)).unwrap();
        let ids: Vec<ObjectId> = s
            .doc
            .children(page)
            .filter(|o| o.class == PLACEHOLDER_CLASS)
            .filter(|o| at(o).unwrap().y < 200.0)
            .map(|o| o.id)
            .collect();
        let area_id = s
            .doc
            .children(page)
            .find(|o| o.class == AREA_CLASS)
            .unwrap()
            .id;
        let changes = assign_to_area(&s.doc, &ids, area_id).unwrap();
        s.commit("assign", changes).unwrap();
        let mut inside = in_area(&s.doc, page, area_id);
        inside.sort();
        let mut want = ids.clone();
        want.push(
            s.doc
                .children(page)
                .filter(|o| o.class == PLACEHOLDER_CLASS)
                .find(|o| !ids.contains(&o.id))
                .unwrap()
                .id,
        );
        want.sort();
        assert_eq!(inside, want);
        let mut ys: Vec<f64> = ids
            .iter()
            .map(|id| at(s.doc.get(*id).unwrap()).unwrap().y)
            .collect();
        ys.sort_by(f64::total_cmp);
        assert_eq!(ys, [245.0, 247.0], "moved together, 2 mm apart");
        assert_eq!(mark(&s.doc, page, AreaKind::Data).len(), 4);
        assert!(mark(&s.doc, page, AreaKind::Header).is_empty());
    }

    #[test]
    fn elements_show_what_they_output() {
        let f = sample();
        let (mut s, page) = session_with_page();
        s.commit("open", page_changes(page, &f, &Lang::new("en")))
            .unwrap();
        let mut labels: Vec<String> = s
            .doc
            .children(page)
            .filter_map(|o| label(o, "parts_list"))
            .collect();
        labels.sort();
        assert_eq!(labels.len(), 4, "{labels:?}");
        assert!(
            labels.iter().any(|l| l.starts_with("<Part: ")),
            "{labels:?}"
        );
        assert!(
            labels.iter().any(|l| l.starts_with("<Page: ")),
            "{labels:?}"
        );
        assert!(labels.contains(&"Data area".to_string()));
        assert!(labels.contains(&"Next form: Parts list / Accessories".to_string()));
    }

    #[test]
    fn elements_a_form_cannot_keep_are_named() {
        let (mut s, page) = session_with_page();
        s.commit("open", page_changes(page, &sample(), &Lang::new("en")))
            .unwrap();
        assert!(not_kept(&s.doc, page).is_empty());
        let mut img = Object::new(crate::props::class::IMAGE);
        img.parent = Some(page);
        img.props.insert_raw(
            crate::graphics::GEOMETRY_KEY,
            0,
            Value::Shape(Shape::Rectangle {
                corner: pt(0.0, 0.0),
                width: 10.0,
                height: 10.0,
                angle: 0.0,
            }),
        );
        s.commit("img", vec![Change::Insert(img)]).unwrap();
        assert_eq!(not_kept(&s.doc, page), [("Image", 1)]);
    }

    #[test]
    fn form_elements_pasted_elsewhere_become_plain_graphics() {
        // MD-025: across editor types the content becomes simple graphics.
        let (mut s, page) = session_with_page();
        s.commit("open", page_changes(page, &sample(), &Lang::new("en")))
            .unwrap();
        let mut classes: Vec<String> = s
            .doc
            .children(page)
            .filter_map(as_plain)
            .map(|o| o.class)
            .collect();
        classes.sort();
        classes.dedup();
        assert_eq!(classes, ["graphical_element", "text"]);
        let texts: Vec<String> = s
            .doc
            .children(page)
            .filter(|o| o.class == PLACEHOLDER_CLASS)
            .filter_map(as_plain)
            .map(|o| crate::text::content_of(&o, &Lang::new("en")))
            .collect();
        assert_eq!(texts, ["<Part: Part number>"]);
    }

    #[test]
    fn path_lines_follow_the_signed_row_height() {
        // MD-044: the rows and columns from the origin.
        let mut f = Form::new("P", "parts_list");
        f.origin = pt(0.0, 100.0);
        f.rows = 2;
        f.columns = 2;
        f.row_height = 5.0;
        f.column_width = 40.0;
        let lines = path_lines(&f, 180.0);
        assert_eq!(lines.len(), 6);
        assert_eq!(lines[2], (pt(0.0, 90.0), pt(80.0, 90.0)));
        assert_eq!(lines[5], (pt(80.0, 100.0), pt(80.0, 90.0)));
    }
}
