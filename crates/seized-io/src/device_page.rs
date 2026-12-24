//! Device pages laid out for the PDF (ADR-0102; spec PAGE-044): a frameless A4 portrait
//! sheet with the full DT as its header and the areas below, continued on further sheets
//! when the lines do not fit. Each sheet says where its links are.

use seized_core::coords::FRAME_MARGIN_MM;
use seized_core::device_pages::{Area, DevicePage};
use seized_core::object::ObjectId;
use seized_core::text::{Alignment, TextLook};
use seized_geom::{Point, Shape, pt};

use crate::scene::{FrameView, Item, PageContent};

/// The sheet, A4 portrait (mm).
pub const SHEET: (f64, f64) = (210.0, 297.0);
const HEADER_SIZE: f64 = 5.0;
const HEADING_SIZE: f64 = 3.5;
const LINE_SIZE: f64 = 2.5;
/// The distance from one line to the next (mm).
const PITCH: f64 = 5.0;
/// Where values start, from the sheet's left edge (mm).
const VALUE_X: f64 = 80.0;

/// What a link on a sheet leads to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkTarget {
    /// The device's main function (the header's DT).
    Main,
    /// The object a line names: a function or a report entry.
    Object(ObjectId),
}

/// One sheet of a device page.
pub struct Sheet {
    pub content: PageContent,
    pub frame: FrameView,
    /// Link areas (mm, lower left and upper right) and what they lead to.
    pub links: Vec<((Point, Point), LinkTarget)>,
}

/// The frame of device pages: the A4 portrait sheet with only its border.
fn frame() -> FrameView {
    let a4 = seized_core::plot_frame::built_in()
        .iter()
        .find(|f| f.size_mm == SHEET)
        .unwrap_or(&seized_core::plot_frame::built_in()[0]);
    let mut f = a4.clone();
    f.size_mm = SHEET;
    f.lines.clear();
    f.fields.clear();
    f.images.clear();
    f.columns.count = 0;
    f.rows.count = 0;
    let path_texts = f.path_text_points();
    FrameView {
        frame: std::rc::Rc::new(f),
        scale: 1.0,
        size_mm: SHEET,
        columns: Vec::new(),
        rows: Vec::new(),
        path_texts,
        fields: Vec::new(),
        hidden: false,
    }
}

fn text(id: ObjectId, line: &str, at: Point, size: f64, bold: bool) -> Item {
    Item {
        id,
        shape: Shape::Point { at },
        format: seized_core::format::Format::default(),
        text: Some(TextLook {
            lines: vec![line.to_string()],
            at,
            size,
            font: 1,
            bold,
            italic: false,
            underline: false,
            alignment: Alignment::UpperLeft,
            angle: 0.0,
            row_spacing: 1.0,
            text_box: seized_core::layers::TextBox::None,
            align_box: None,
        }),
        dim: None,
        image: None,
        qr: None,
        link: None,
        layer: 0,
        placed: None,
        handle: false,
        apart: false,
        jump: None,
    }
}

/// `s` broken at spaces into lines of at most `width` characters; a longer word stands on a
/// line of its own.
fn wrap(s: &str, width: usize) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for paragraph in s.lines() {
        let mut line = String::new();
        for word in paragraph.split_whitespace() {
            if !line.is_empty() && line.chars().count() + 1 + word.chars().count() > width {
                out.push(std::mem::take(&mut line));
            }
            if !line.is_empty() {
                line.push(' ');
            }
            line.push_str(word);
        }
        out.push(line);
    }
    if out.is_empty() {
        out.push(String::new());
    }
    out
}

/// The rough width of `s` at `size` (mm), for link areas: a text is never measured here.
fn width(s: &str, size: f64) -> f64 {
    s.chars().count() as f64 * size * 0.75
}

/// The sheets of device page `page`. `area_name` names an area in the output language.
pub fn sheets(page: &DevicePage, area_name: &dyn Fn(Area) -> String) -> Vec<Sheet> {
    let m = FRAME_MARGIN_MM;
    let (_, h) = SHEET;
    let left = m + 5.0;
    let top = h - m - 8.0;
    let bottom = m + 8.0;
    // Characters of a value per line: what fits between the value column and the border.
    let value_chars = ((SHEET.0 - m - 5.0 - VALUE_X) / (LINE_SIZE * 0.75)).max(10.0) as usize;
    let id = page.main;
    let new_sheet = |continued: bool| {
        let mut s = Sheet {
            content: PageContent::default(),
            frame: frame(),
            links: Vec::new(),
        };
        let header = if continued {
            format!("{} …", page.tag)
        } else {
            page.tag.clone()
        };
        let at = pt(left, top);
        s.content
            .items
            .push(text(id, &header, at, HEADER_SIZE, true));
        s.links.push((
            (
                pt(left, top - HEADER_SIZE * 1.5),
                pt(left + width(&header, HEADER_SIZE), top),
            ),
            LinkTarget::Main,
        ));
        s
    };
    let mut out = vec![new_sheet(false)];
    let mut y = top - HEADER_SIZE * 1.5 - PITCH * 2.0;
    for section in &page.sections {
        // A heading never stands alone at the bottom of a sheet.
        if y - PITCH * 2.0 < bottom {
            out.push(new_sheet(true));
            y = top - HEADER_SIZE * 1.5 - PITCH * 2.0;
        }
        let sheet = out.last_mut().expect("a sheet");
        sheet.content.items.push(text(
            id,
            &area_name(section.area),
            pt(left, y),
            HEADING_SIZE,
            true,
        ));
        y -= PITCH * 1.5;
        for line in &section.lines {
            let values = wrap(&line.value, value_chars);
            let needed = PITCH * values.len() as f64;
            if y - needed < bottom {
                out.push(new_sheet(true));
                y = top - HEADER_SIZE * 1.5 - PITCH * 2.0;
            }
            let sheet = out.last_mut().expect("a sheet");
            let x = if line.heading { left } else { left + 3.0 };
            sheet
                .content
                .items
                .push(text(id, &line.name, pt(x, y), LINE_SIZE, line.heading));
            let mut vy = y;
            let mut widest: f64 = 0.0;
            for v in &values {
                sheet
                    .content
                    .items
                    .push(text(id, v, pt(VALUE_X, vy), LINE_SIZE, line.heading));
                widest = widest.max(width(v, LINE_SIZE));
                vy -= PITCH;
            }
            if let Some(target) = line.target {
                sheet.links.push((
                    (pt(x, vy + PITCH - LINE_SIZE * 1.5), pt(VALUE_X + widest, y)),
                    LinkTarget::Object(target),
                ));
            }
            y = vy;
        }
        y -= PITCH;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use seized_core::device_pages::{Line, Section};

    fn line(name: &str, value: &str, target: Option<ObjectId>) -> Line {
        Line {
            name: name.into(),
            value: value.into(),
            target,
            heading: false,
        }
    }

    fn texts(s: &Sheet) -> Vec<String> {
        s.content
            .items
            .iter()
            .filter_map(|it| it.text.as_ref().map(|t| t.lines.join(" ")))
            .collect()
    }

    #[test]
    fn a_page_has_its_header_areas_and_links() {
        let f = ObjectId::new();
        let page = DevicePage {
            main: ObjectId::new(),
            functions: vec![f],
            tag: "=A1-K1".into(),
            sections: vec![
                Section {
                    area: Area::DeviceProperties,
                    lines: vec![line("Function text", "Contactor", None)],
                },
                Section {
                    area: Area::References,
                    lines: vec![line("Multi-line", "=A1/1.2 Coil", Some(f))],
                },
            ],
        };
        let sheets = sheets(&page, &|a| a.label().to_string());
        assert_eq!(sheets.len(), 1);
        let t = texts(&sheets[0]);
        for want in [
            "=A1-K1",
            "Device properties",
            "Contactor",
            "References",
            "Coil",
        ] {
            assert!(t.iter().any(|x| x.contains(want)), "{want} in {t:?}");
        }
        assert_eq!(sheets[0].links[0].1, LinkTarget::Main);
        assert_eq!(sheets[0].links[1].1, LinkTarget::Object(f));
        assert_eq!(sheets[0].frame.size_mm, SHEET);
    }

    #[test]
    fn many_lines_continue_on_another_sheet_and_values_wrap() {
        let lines: Vec<Line> = (0..80).map(|n| line(&format!("P{n}"), "x", None)).collect();
        let page = DevicePage {
            main: ObjectId::new(),
            functions: Vec::new(),
            tag: "-K1".into(),
            sections: vec![Section {
                area: Area::PartProperties,
                lines,
            }],
        };
        let sheets = sheets(&page, &|a| a.label().to_string());
        assert!(sheets.len() >= 2);
        assert!(texts(&sheets[1])[0].starts_with("-K1"));
        let long = "word ".repeat(40);
        assert!(wrap(&long, 30).len() > 1);
        assert!(wrap(&long, 30).iter().all(|l| l.chars().count() <= 30));
    }
}
