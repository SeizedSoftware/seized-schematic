//! The forms delivered with Seized Schematic (ADR-0191, ADR-0233): one plain table form for
//! each report type (`content/forms.toml`), so reports can be generated before anyone has
//! drawn a form, and the two forms of functional diagrams. They are built in, as the delivered plot frames are (ADR-0076), and
//! written into the forms folder when it lacks them, where they are edited and copied like
//! any other form.

use std::sync::OnceLock;

use seized_geom::{Point, Shape, pt};

use crate::block_format::BlockFormat;
use crate::form::{
    AlignmentBox, DescriptionElement, Display, Form, Handling, Orientation, PlaceholderText,
    Summation,
};
use crate::format::Choice;
use serde::Deserialize;

use crate::symbol::Label;
use crate::text::Alignment;

/// The left edge of the tables: inside the border of the delivered plot frames.
const LEFT: f64 = 20.0;
/// The top of the column titles on an A3 landscape sheet.
const TOP: f64 = 268.0;
const TITLE_HEIGHT: f64 = 6.0;
const ROW_HEIGHT: f64 = 5.0;
/// Rows down to just above the title block of the delivered plot frames.
const ROWS: u32 = 42;
const TEXT_SIZE: f64 = 2.5;
/// The room a text keeps from the lines of its column.
const PADDING: f64 = 1.0;

/// What a column shows of its data element's object.
#[derive(Clone)]
enum Shows {
    /// One property.
    Property(String),
    /// The object as the end of a connection: its DT and the connection point reached
    /// (`-K1:2`); a terminal by its designation in the strip (`-X1:3`). The row hands the
    /// point down as the slot of the element's indexed properties.
    End,
    /// The object's symbol (RPT-015).
    Symbol,
}

impl Shows {
    fn format(&self) -> BlockFormat {
        use crate::block_format::{Element, Hide, Options, PropertyElement};
        let property = |key: &str, hide: Hide| {
            Element::Property(PropertyElement {
                path: Vec::new(),
                key: key.into(),
                slot: 0,
                options: Options {
                    hide,
                    ..Options::default()
                },
            })
        };
        match self {
            Shows::Property(key) => BlockFormat::of_property(key),
            // The placeholder's graphic source says which one.
            Shows::Symbol => BlockFormat::default(),
            Shows::End => BlockFormat {
                elements: vec![
                    property(crate::derived::DT_FULL_KEY, Hide::Empty),
                    Element::Separator { text: ":".into() },
                    property(crate::terminal::DESIGNATION_KEY, Hide::Empty),
                    // The point's designation, unless the terminal designation named it.
                    property(crate::symbol::POINT_DESIGNATION, Hide::PreviousShown),
                ],
                ..Default::default()
            },
        }
    }
}

/// The delivered table forms as `content/forms.toml` has them.
#[derive(Deserialize)]
struct Tables {
    form: Vec<Table>,
}

#[derive(Deserialize)]
struct Table {
    name: String,
    #[serde(rename = "type")]
    form_type: String,
    /// The records of a part come together in one line (MD-051).
    #[serde(default)]
    combine: bool,
    columns: Vec<Row>,
}

/// A column as written: its title, its width in mm, the data element (with an index after a
/// colon), the property shown or `@end`, and `sum` when a combined line adds it up.
#[derive(Deserialize)]
#[serde(untagged)]
enum Row {
    Shown(String, f64, String, String),
    Added(String, f64, String, String, Sum),
}

#[derive(Deserialize, Clone, Copy)]
#[serde(rename_all = "snake_case")]
enum Sum {
    Sum,
}

/// A column of a delivered form.
struct Column {
    title: String,
    width: f64,
    element: String,
    index: u16,
    shows: Shows,
    added_up: bool,
}

impl From<Row> for Column {
    fn from(row: Row) -> Column {
        let (title, width, element, shown, added_up) = match row {
            Row::Shown(t, w, e, s) => (t, w, e, s, false),
            Row::Added(t, w, e, s, Sum::Sum) => (t, w, e, s, true),
        };
        let (element, index) = match element.split_once(':') {
            Some((e, n)) => (e.to_string(), n.parse().expect("an index")),
            None => (element, 0),
        };
        Column {
            title,
            width,
            element,
            index,
            shows: if shown == "@end" {
                Shows::End
            } else {
                Shows::Property(shown)
            },
            added_up,
        }
    }
}

fn line(a: Point, b: Point) -> Shape {
    Shape::Line { a, b }
}

/// A static table form: its name above, a row of column titles, one record per row.
/// Texts too long for their column are made smaller rather than cut (MD-045).
fn table(name: &str, form_type: &str, columns: &[Column]) -> Form {
    sheet(name, form_type, columns, &Rows::LIST)
}

/// The rows of a sheet: where the first one starts, how many there are and how high.
struct Rows {
    left: f64,
    top: f64,
    count: u32,
    height: f64,
}

impl Rows {
    const LIST: Rows = Rows {
        left: LEFT,
        top: TOP - TITLE_HEIGHT,
        count: ROWS,
        height: ROW_HEIGHT,
    };
}

fn sheet(name: &str, form_type: &str, columns: &[Column], rows: &Rows) -> Form {
    let width: f64 = columns.iter().map(|c| c.width).sum();
    let (left, data_top) = (rows.left, rows.top);
    let top = data_top + TITLE_HEIGHT;
    let bottom = data_top - f64::from(rows.count) * rows.height;
    let mut form = Form::new(name, form_type);
    form.description = name.into();
    form.handling = Handling::Static.code();
    form.orientation = Orientation::ByRow.code();
    form.columns = 1;
    form.rows = rows.count;
    form.column_width = width;
    form.row_height = rows.height;
    form.origin = pt(left, data_top);
    // The generated pages are named after their report in the page navigator and in the
    // title block.
    form.page_description = vec![DescriptionElement::PageType];

    let shapes = &mut form.graphics.shapes;
    shapes.push(line(pt(left, top), pt(left + width, top)));
    shapes.push(line(pt(left, data_top), pt(left + width, data_top)));
    shapes.push(line(pt(left, bottom), pt(left + width, bottom)));
    form.graphics.labels.push(Label {
        text: name.into(),
        at: pt(left, top + 4.0),
        size: 5.0,
        align: Alignment::LowerLeft.code(),
    });
    let mut x = left;
    for c in columns {
        shapes.push(line(pt(x, top), pt(x, bottom)));
        form.graphics.labels.push(Label {
            text: c.title.clone(),
            at: pt(x + PADDING, top - TITLE_HEIGHT / 2.0),
            size: TEXT_SIZE,
            align: Alignment::MiddleLeft.code(),
        });
        form.placeholders.push(PlaceholderText {
            at: pt(
                x + PADDING,
                data_top - ROW_HEIGHT.max(rows.height.min(6.0)) / 2.0,
            ),
            element: c.element.clone(),
            index: c.index,
            format: c.shows.format(),
            size: TEXT_SIZE,
            align: Alignment::MiddleLeft.code(),
            angle: 0.0,
            summation: Summation::None.code(),
            add_up_in_row: c.added_up,
            replace_identical: false,
            all_connections: false,
            alignment_box: Some(AlignmentBox {
                width: c.width - 2.0 * PADDING,
                height: ROW_HEIGHT.max(rows.height.min(6.0)),
                remove_breaks: true,
                draw: false,
                wrap: false,
            }),
            display: Display::Text.code(),
            graphic: None,
            form_positions: 0,
        });
        x += c.width;
    }
    shapes.push(line(pt(x, top), pt(x, bottom)));
    form
}

/// The rows of the functional diagram forms lie on the 3 mm grid of their pages (GED-089).
const FUNCTIONAL_LEFT: f64 = 21.0;
const FUNCTIONAL_TOP: f64 = 261.0;
/// A step of the diagram's scale, and where the part that represents the process starts.
const STEP: f64 = 12.0;

/// A functional diagram form (GED-087): the describing columns on the left, where functional
/// placing puts the texts of its special symbol, and the steps of the process on the right.
fn functional(name: &str, described: &[(&str, f64, Shows)], count: u32, height: f64) -> Form {
    let columns: Vec<Column> = described
        .iter()
        .map(|(title, width, shows)| Column {
            title: (*title).into(),
            width: *width,
            element: "device".into(),
            index: 0,
            shows: shows.clone(),
            added_up: false,
        })
        .collect();
    let rows = Rows {
        left: FUNCTIONAL_LEFT,
        top: FUNCTIONAL_TOP,
        count,
        height,
    };
    let mut form = sheet(name, crate::sequence::FUNCTIONAL_DIAGRAM, &columns, &rows);
    for (p, c) in form.placeholders.iter_mut().zip(&columns) {
        if let Shows::Symbol = c.shows {
            // RPT-015: the device's symbol in the middle of its cell, reduced to it.
            p.at = pt(p.at.x + c.width / 2.0 - PADDING, rows.top - height / 2.0);
            p.align = Alignment::MiddleCentre.code();
            p.alignment_box = Some(AlignmentBox {
                height: height - 2.0 * PADDING,
                ..p.alignment_box.take().expect("a sheet's columns are boxes")
            });
            p.graphic = Some(crate::form::GraphicSource::Symbol);
        }
    }
    for p in &mut form.placeholders {
        for e in &mut p.format.elements {
            if let crate::block_format::Element::Property(e) = e
                && e.key == crate::sequence::STATE_KEY
            {
                // The state functional placing shows (GED-089): State 1.
                e.slot = 1;
            }
        }
    }
    let start = FUNCTIONAL_LEFT + form.column_width;
    let bottom = FUNCTIONAL_TOP - f64::from(count) * height;
    let steps = ((399.0 - start) / STEP).floor() as u32;
    let end = start + f64::from(steps) * STEP;
    let shapes = &mut form.graphics.shapes;
    let top = FUNCTIONAL_TOP + TITLE_HEIGHT;
    for y in [top, FUNCTIONAL_TOP] {
        shapes.push(line(pt(start, y), pt(end, y)));
    }
    for r in 1..=count {
        let y = FUNCTIONAL_TOP - f64::from(r) * height;
        shapes.push(line(pt(FUNCTIONAL_LEFT, y), pt(end, y)));
    }
    for n in 1..=steps {
        let x = start + f64::from(n) * STEP;
        shapes.push(line(pt(x, top), pt(x, bottom)));
        form.graphics.labels.push(Label {
            text: n.to_string(),
            at: pt(x - STEP / 2.0, FUNCTIONAL_TOP + TITLE_HEIGHT / 2.0),
            size: TEXT_SIZE,
            align: Alignment::MiddleCentre.code(),
        });
    }
    form
}

/// The function list of building automation (PRE-036): a row per planning object, a narrow
/// column per function, numbered by section as the standard does, what the numbers mean below
/// the table. `below` counts the PLC addresses of the segments below an object with it.
fn function_list(name: &str, below: bool) -> Form {
    use crate::block_format::{Element, Hide};
    use crate::building_automation::{SECTIONS, key};
    const NARROW: f64 = 6.0;
    const SECTION_HEIGHT: f64 = 6.0;
    const LEGEND_SIZE: f64 = 1.8;
    let column = |title: &str, width: f64, property: String| Column {
        title: title.into(),
        width,
        element: "planning_object".into(),
        index: 0,
        shows: Shows::Property(property),
        added_up: false,
    };
    let mut columns = vec![
        column("Planning object", 40.0, "designation".into()),
        column("Description", 52.0, "description_segment".into()),
    ];
    let described = columns.len();
    for (s, section) in SECTIONS.iter().enumerate() {
        for c in 0..section.columns.len() {
            let property = if below && s == 0 {
                crate::planning::Io::ALL[c].keys().1.to_string()
            } else {
                key(s, c)
            };
            columns.push(column(&(c + 1).to_string(), NARROW, property));
        }
    }
    let rows = Rows {
        left: LEFT,
        top: TOP - TITLE_HEIGHT - SECTION_HEIGHT,
        count: 24,
        height: ROW_HEIGHT,
    };
    let form_type = crate::report_preplanning::PLANNING_OVERVIEW;
    let mut form = sheet(name, form_type, &columns, &rows);
    // The name moves above the row of section titles.
    form.graphics.labels[0].at.y += SECTION_HEIGHT;
    let top = rows.top + TITLE_HEIGHT;
    let sums = rows.top - f64::from(rows.count) * rows.height;
    let bottom = sums - ROW_HEIGHT;
    // An object without a function leaves its field blank.
    for p in &mut form.placeholders[described..] {
        for e in &mut p.format.elements {
            if let Element::Property(e) = e {
                e.options.hide = Hide::HasValue;
                e.options.hide_value = "0".into();
            }
        }
    }
    let totals: Vec<PlaceholderText> = form.placeholders[described..]
        .iter()
        .map(|p| PlaceholderText {
            at: pt(p.at.x, sums - ROW_HEIGHT / 2.0),
            summation: Summation::SubtotalCarry.code(),
            ..p.clone()
        })
        .collect();
    form.placeholders.extend(totals);
    let shapes = &mut form.graphics.shapes;
    let labels = &mut form.graphics.labels;
    let mut label = |text: String, at: Point, size: f64| {
        labels.push(Label {
            text,
            at,
            size,
            align: Alignment::MiddleLeft.code(),
        });
    };
    label(
        "Total".into(),
        pt(LEFT + PADDING, sums - ROW_HEIGHT / 2.0),
        TEXT_SIZE,
    );
    let start = LEFT + columns[..described].iter().map(|c| c.width).sum::<f64>();
    let mut x = start;
    // The legend's columns share the sheet's width.
    let share = form.column_width / SECTIONS.len() as f64;
    for (s, section) in SECTIONS.iter().enumerate() {
        shapes.push(line(pt(x, top + SECTION_HEIGHT), pt(x, bottom)));
        label(
            format!("{} {}", s + 1, section.title),
            pt(x + PADDING, top + SECTION_HEIGHT / 2.0),
            TEXT_SIZE.min(section.columns.len() as f64 * NARROW / 9.0),
        );
        x += section.columns.len() as f64 * NARROW;
        let left = LEFT + s as f64 * share;
        label(
            format!("{} {}", s + 1, section.title),
            pt(left, bottom - 6.0),
            LEGEND_SIZE + 0.4,
        );
        for (c, text) in section.columns.iter().enumerate() {
            label(
                format!("{}.{} {text}", s + 1, c + 1),
                pt(left, bottom - 10.0 - c as f64 * 3.2),
                LEGEND_SIZE,
            );
        }
    }
    shapes.push(line(pt(x, top + SECTION_HEIGHT), pt(x, bottom)));
    shapes.push(line(pt(LEFT, sums), pt(LEFT, bottom)));
    shapes.push(line(pt(LEFT, bottom), pt(x, bottom)));
    shapes.push(line(
        pt(start, top + SECTION_HEIGHT),
        pt(x, top + SECTION_HEIGHT),
    ));
    form
}

/// The hook-up form (PRE-035): a page per assembly with its drawing, the schematic macro of
/// the part, above the table of its parts.
fn hook_up() -> Form {
    use crate::form::{Area, AreaKind, GraphicSource};
    use crate::part_structure as ps;
    const DRAWING: f64 = 130.0;
    const HEAD: f64 = 12.0;
    const PART_ROWS: u32 = 15;
    let column = |title: &str, width: f64, element: &str, property: &str| Column {
        title: title.into(),
        width,
        element: element.into(),
        index: 0,
        shows: Shows::Property(property.into()),
        added_up: false,
    };
    let columns = [
        column("Item", 25.0, "record", ps::POS_POSITION_KEY),
        column("Quantity", 25.0, "record", ps::POS_QUANTITY_KEY),
        column("Part number", 90.0, "part", crate::parts::NUMBER_KEY),
        column("Description", 150.0, "part", "part.description"),
        column("Manufacturer", 90.0, "part", "part.manufacturer"),
    ];
    let top = TOP + TITLE_HEIGHT;
    let rows = Rows {
        left: LEFT,
        top: top - HEAD - DRAWING - TITLE_HEIGHT,
        count: PART_ROWS,
        height: ROW_HEIGHT,
    };
    let mut form = sheet(
        "Hook-up",
        crate::report::ASSEMBLY_MODULE_OVERVIEW,
        &columns,
        &rows,
    );
    form.handling = Handling::Dynamic.code();
    let area = |kind: AreaKind, top: f64, height: f64| Area {
        kind: kind.code(),
        top,
        height,
        reuse_for_new_column: false,
        no_line_feed: false,
        sort_headers: 0,
        new_column_per_device: false,
        left: LEFT,
        width: form.column_width,
        distribution: 0,
        condition: Default::default(),
    };
    let areas = vec![
        area(AreaKind::Header, top, top - rows.top),
        area(AreaKind::Data, rows.top, ROW_HEIGHT),
    ];
    let width = form.column_width;
    form.areas = areas;
    let graphics = &mut form.graphics;
    graphics.labels[0].at.y = top + 1.0;
    graphics.shapes.push(Shape::Rectangle {
        corner: pt(LEFT, rows.top + TITLE_HEIGHT),
        width,
        height: DRAWING + HEAD,
        angle: 0.0,
    });
    graphics
        .shapes
        .push(line(pt(LEFT, top - HEAD), pt(LEFT + width, top - HEAD)));
    let shown = |property: &str| Shows::Property(property.into()).format();
    let base = PlaceholderText {
        element: "part_header_object".into(),
        ..form.placeholders[0].clone()
    };
    for (x, w, property) in [
        (0.0, 110.0, crate::parts::NUMBER_KEY),
        (110.0, width - 110.0, "part.description"),
    ] {
        form.placeholders.push(PlaceholderText {
            at: pt(LEFT + x + PADDING, top - HEAD / 2.0),
            format: shown(property),
            size: 3.5,
            alignment_box: Some(AlignmentBox {
                width: w - 2.0 * PADDING,
                height: HEAD - 2.0 * PADDING,
                remove_breaks: true,
                draw: false,
                wrap: false,
            }),
            ..base.clone()
        });
    }
    form.placeholders.push(PlaceholderText {
        at: pt(LEFT + width / 2.0, top - HEAD - DRAWING / 2.0),
        format: BlockFormat::default(),
        align: Alignment::MiddleCentre.code(),
        graphic: Some(GraphicSource::PartMacro),
        alignment_box: Some(AlignmentBox {
            width: width - 10.0,
            height: DRAWING - 10.0,
            remove_breaks: true,
            draw: false,
            wrap: false,
        }),
        ..base
    });
    form
}

/// The delivered forms: the first of a form type is the one a report of that type uses
/// while its project names none.
pub fn delivered() -> &'static [Form] {
    static FORMS: OnceLock<Vec<Form>> = OnceLock::new();
    FORMS.get_or_init(|| {
        let tables: Tables =
            toml::from_str(include_str!("../content/forms.toml")).expect("the delivered forms");
        let mut forms: Vec<Form> = tables
            .form
            .into_iter()
            .map(|t| {
                let columns: Vec<Column> = t.columns.into_iter().map(Column::from).collect();
                let mut form = table(&t.name, &t.form_type, &columns);
                if t.combine {
                    form.combine_by = vec![crate::parts::NUMBER_KEY.into()];
                }
                form
            })
            .collect();
        use crate::building_automation as ba;
        forms.push(function_list(ba::FUNCTION_LIST, false));
        forms.push(function_list(ba::FUNCTION_LIST_SUMS, true));
        forms.push(hook_up());
        // The columns are where functional placing puts the texts (`sequence::library`).
        let (dt, text) = (
            crate::derived::DT_FULL_KEY,
            crate::function::FUNCTION_TEXT_KEY,
        );
        forms.push(functional(
            "Functional diagram, text-based",
            &[
                ("Device tag", 24.0, Shows::Property(dt.into())),
                ("Function text", 48.0, Shows::Property(text.into())),
                (
                    "State",
                    24.0,
                    Shows::Property(crate::sequence::STATE_KEY.into()),
                ),
            ],
            34,
            6.0,
        ));
        forms.push(functional(
            "Functional diagram, symbol-based",
            &[
                ("Device tag", 24.0, Shows::Property(dt.into())),
                ("Function text", 48.0, Shows::Property(text.into())),
                ("Symbol", 24.0, Shows::Symbol),
            ],
            11,
            18.0,
        ));
        forms
    })
}

/// The delivered form named `name`.
pub fn named(name: &str) -> Option<&'static Form> {
    delivered().iter().find(|f| f.name == name)
}

/// The delivered form of report type `form_type`.
pub fn of_type(form_type: &str) -> Option<&'static Form> {
    delivered().iter().find(|f| f.form_type == form_type)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_report_type_has_a_form() {
        // T14.7 acceptance.
        for t in crate::form::form_types() {
            assert!(of_type(&t.key).is_some(), "{} has no form", t.key);
        }
    }

    #[test]
    fn every_column_shows_a_property_that_exists() {
        let registry = crate::props::PropertyRegistry::shared();
        // The values of a pipe class are the template's own (PRE-032), not catalog
        // properties.
        use crate::segment_template as st;
        let pipe_class = [st::NOMINAL_PRESSURE_KEY, st::MATERIAL_KEY, st::STANDARD_KEY];
        let user = crate::building_automation::properties();
        let known = |key: &str| {
            pipe_class.contains(&key)
                || user.iter().any(|p| p.name == key)
                || registry.classes().any(|c| registry.get(c, key).is_some())
        };
        for f in delivered() {
            for p in &f.placeholders {
                for e in &p.format.elements {
                    if let crate::block_format::Element::Property(e) = e {
                        assert!(known(&e.key), "{}: no property {}", f.name, e.key);
                    }
                }
            }
        }
    }

    #[test]
    fn delivered_forms_are_valid_forms_of_known_types() {
        let mut names = std::collections::BTreeSet::new();
        for f in delivered() {
            assert!(names.insert(&f.name), "{}: named twice", f.name);
            let t = crate::form::form_type(&f.form_type)
                .unwrap_or_else(|| panic!("{}: no form type {}", f.name, f.form_type));
            // Every column reads a data element its form type offers (FDEF-047).
            for p in &f.placeholders {
                assert!(
                    t.elements.iter().any(|e| e.key == p.element),
                    "{}: {} is no element of {}",
                    f.name,
                    p.element,
                    f.form_type
                );
            }
            // The form's own check finds nothing to repair, and it survives its file.
            let mut checked = f.clone();
            assert_eq!(checked.check(), [""; 0], "{}", f.name);
            assert_eq!(&checked, f);
            assert_eq!(&Form::from_toml(&f.to_toml().unwrap()).unwrap(), f);
        }
    }
}
