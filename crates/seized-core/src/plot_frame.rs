//! Plot frames and path designations (T2.21; spec PAGE-024, PRJ-007, MD-047; ADR-0014).
//!
//! A plot frame gives a page its sheet size, its division into columns and rows (paths) and a
//! title block whose texts show page and project properties. Plot frames are master data
//! files (`<name>.sschframe`, ADR-0076); a project keeps a copy of each frame its pages use,
//! and the delivered frames are built in, so a page always has one.
//!
//! Path designations (the numbers of a page's columns) are stored on the page and computed
//! from the pages in page order and the project's path numbering settings: per page, through
//! the project, or per structure identifier.

use std::collections::HashSet;
use std::rc::Rc;
use std::sync::LazyLock;

use seized_geom::{Point, pt};
use serde::{Deserialize, Serialize};

use crate::command::Change;
use crate::coords::FRAME_MARGIN_MM;
use crate::object::{Document, Object, ObjectId};
use crate::page::{PageName, PageRef, PageStructure, PageType};
use crate::settings::Settings;
use crate::value::Value;

/// Page property naming the plot frame.
pub const FRAME_KEY: &str = "plot_frame_name";
/// Page properties holding the page's path designations: the first column's number and a
/// suffix (`.A` on subpages with subnumbers).
pub const FIRST_PATH_KEY: &str = "first_path";
pub const PATH_SUFFIX_KEY: &str = "path_suffix";
/// A page's own coordinates for property texts placed automatically in the path (DEV-056,
/// mm); they override the plot frame's.
pub const AUTO_Y_KEY: &str = "automatic_property_y";
pub const AUTO_X_KEY: &str = "automatic_property_x";

/// The file extension of plot frame files.
pub const EXTENSION: &str = "sschframe";

/// How a row or column is designated (MD-047).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Numbering {
    /// 0, 1, 2, ...
    Numeric,
    /// A, B, C, ...: 0 and 1 show A, 2 shows B.
    Letters,
    /// No designations shown.
    None,
}

/// The columns or rows of a frame: how many, how designated, from which value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Axis {
    pub count: u32,
    pub numbering: Numbering,
    pub start: i64,
    /// Numbered the other way (MD-034, GOST): columns right to left, rows bottom to top.
    #[serde(default)]
    pub inverse: bool,
}

/// What a title block field shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum Source {
    /// A fixed caption (translated when drawn).
    Caption(String),
    /// A property of the page.
    Page(String),
    /// A property of the project.
    Project(String),
    /// A property of the pre-planning segment the page belongs to (PRE-014).
    Segment(String),
    /// The full page name (`=A1+K1/3`).
    FullName,
    /// The sheet number and count (`3 / 12`).
    Sheet,
}

/// A text of the title block: its lower-left corner and height in mm on the 1:1 sheet.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Field {
    pub at: Point,
    pub height: f64,
    pub source: Source,
}

/// A plot frame (ADR-0014, ADR-0076).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlotFrame {
    pub name: String,
    #[serde(default)]
    pub description: String,
    /// Sheet width and height in mm at 1:1.
    pub size_mm: (f64, f64),
    pub columns: Axis,
    pub rows: Axis,
    /// Lines of the title block, from the sheet's lower left at 1:1.
    #[serde(default)]
    pub lines: Vec<(Point, Point)>,
    #[serde(default)]
    pub fields: Vec<Field>,
    /// Where property texts placed automatically in the path go (DEV-056, mm at 1:1): Y
    /// for path-wise placement below the drawing, X for line-wise beside it (NFPA).
    #[serde(default)]
    pub auto_y: Option<f64>,
    #[serde(default)]
    pub auto_x: Option<f64>,
    /// Paths run vertically (IEC: reporting in columns), else horizontally (NFPA), and DT
    /// adoption searches the GOST way (DEV-033).
    #[serde(default = "yes")]
    pub vertical: bool,
    #[serde(default)]
    pub gost: bool,
    /// Where the column and row designations stand (MD-037: row and column texts), centres
    /// in mm at 1:1; none: along the drawing border, centred in each path.
    #[serde(default)]
    pub path_texts: Option<PathTexts>,
    /// DT adoption on its pages takes the DT only from the surrounding box (DEV-033).
    #[serde(default)]
    pub adopt_only_from_boxes: bool,
    /// Show column designation on non-logical pages (MD-047): with path numbering counting
    /// only logic pages, pages of other types with this frame count too.
    #[serde(default)]
    pub non_logical_paths: bool,
    /// The definitions of the user-defined properties the frame's fields use, as exchange
    /// XML (EDT-058).
    #[serde(default)]
    pub properties: String,
    /// Images such as a company logo (MD-046, GED-043): referenced files, refreshed when a
    /// page shows the frame.
    #[serde(default)]
    pub images: Vec<FrameImage>,
}

/// An image of a plot frame (MD-046): its file (a full path, path variables allowed) filling
/// the rectangle from `min` to `max`, mm on the 1:1 sheet.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FrameImage {
    pub file: String,
    pub min: Point,
    pub max: Point,
}

/// Placed column and row texts (MD-037). Designation `k` stands at the `k`th point; one
/// without a point is not shown.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PathTexts {
    pub columns: Vec<Point>,
    pub rows: Vec<Point>,
    #[serde(default = "path_text_height")]
    pub height: f64,
}

fn path_text_height() -> f64 {
    2.2
}

fn yes() -> bool {
    true
}

impl PlotFrame {
    /// The column and row texts along the drawing border, centred in each path (MD-037:
    /// "place column and row text again" puts them exactly there).
    pub fn default_path_texts(&self) -> PathTexts {
        let (w, h) = self.size_mm;
        let m = FRAME_MARGIN_MM;
        let cols = self.columns.count.max(1);
        let col_w = (w - 2.0 * m) / f64::from(cols);
        let rows = self.rows.count.max(1);
        let row_h = (h - 2.0 * m) / f64::from(rows);
        PathTexts {
            columns: (0..cols)
                .map(|c| pt(m + (f64::from(c) + 0.5) * col_w, h - 0.75 * m))
                .collect(),
            rows: (0..rows)
                .map(|r| pt(0.75 * m, h - m - (f64::from(r) + 0.5) * row_h))
                .collect(),
            height: path_text_height(),
        }
    }

    /// Where the column and row texts stand (centres, mm at 1:1): the placed ones, else the
    /// default ones.
    pub fn path_text_points(&self) -> PathTexts {
        self.path_texts
            .clone()
            .unwrap_or_else(|| self.default_path_texts())
    }

    pub fn to_toml(&self) -> Result<String, String> {
        toml::to_string(self).map_err(|e| e.to_string())
    }

    pub fn from_toml(text: &str) -> Result<PlotFrame, String> {
        toml::from_str(text).map_err(|e| e.to_string())
    }
}

/// The frame of pages without one, and the project default until one is chosen.
pub const DEFAULT_FRAME: &str = "A3 landscape";

/// A title block 180 mm wide and 30 mm high, its left edge at `x`, on the drawing border.
fn title_block(x: f64) -> (Vec<(Point, Point)>, Vec<Field>) {
    let (y0, y1, ym) = (
        FRAME_MARGIN_MM,
        FRAME_MARGIN_MM + 30.0,
        FRAME_MARGIN_MM + 15.0,
    );
    let lines = vec![
        (pt(x, y0), pt(x, y1)),
        (pt(x, y1), pt(x + 180.0, y1)),
        (pt(x, ym), pt(x + 180.0, ym)),
        (pt(x + 70.0, y0), pt(x + 70.0, y1)),
        (pt(x + 140.0, y0), pt(x + 140.0, y1)),
    ];
    let cell = |dx: f64, top: f64, caption: &str, value: Source, height: f64| {
        [
            Field {
                at: pt(x + dx + 2.0, top - 4.0),
                height: 2.0,
                source: Source::Caption(caption.into()),
            },
            Field {
                at: pt(x + dx + 2.0, top - 11.0),
                height,
                source: value,
            },
        ]
    };
    let fields = [
        cell(
            0.0,
            y1,
            "Project",
            Source::Project("project_name".into()),
            3.5,
        ),
        cell(
            70.0,
            y1,
            "Project description",
            Source::Project("project_description".into()),
            3.5,
        ),
        cell(
            140.0,
            y1,
            "Modified",
            Source::Page("modification_date_automatic".into()),
            2.5,
        ),
        cell(0.0, ym, "Page", Source::FullName, 3.5),
        cell(
            70.0,
            ym,
            "Page description",
            Source::Page("page_description".into()),
            3.5,
        ),
        cell(140.0, ym, "Sheet", Source::Sheet, 3.5),
    ]
    .into_iter()
    .flatten()
    .collect();
    (lines, fields)
}

/// The title block of GOST 2.104, form 1: 185 mm wide and 55 mm high, its lower right corner at
/// `x1` on the drawing border.
fn gost_title_block(x1: f64) -> (Vec<(Point, Point)>, Vec<Field>) {
    let (x0, y0) = (x1 - 185.0, FRAME_MARGIN_MM);
    let at = |x: f64, y: f64| pt(x0 + x, y0 + y);
    let across = |x: f64, to: f64, y: f64| (at(x, y), at(to, y));
    let up = |x: f64, y: f64, to: f64| (at(x, y), at(x, to));
    let mut lines = vec![
        up(0.0, 0.0, 55.0),
        across(0.0, 185.0, 55.0),
        // The signatures, 7, 10, 23, 15 and 10 mm wide; the first column ends above the names.
        up(7.0, 30.0, 55.0),
        up(17.0, 0.0, 55.0),
        up(40.0, 0.0, 55.0),
        up(55.0, 0.0, 55.0),
        up(65.0, 0.0, 55.0),
        // The designation above, the title and the material between, the numbers at the right.
        across(65.0, 185.0, 40.0),
        across(65.0, 185.0, 15.0),
        up(135.0, 0.0, 40.0),
        across(135.0, 185.0, 35.0),
        across(135.0, 185.0, 20.0),
        up(150.0, 20.0, 40.0),
        up(167.0, 20.0, 40.0),
    ];
    lines.extend((1..11).map(|k| across(0.0, 65.0, f64::from(k) * 5.0)));
    let text = |x: f64, y: f64, height: f64, source: Source| Field {
        at: at(x, y),
        height,
        source,
    };
    let caption = |x: f64, y: f64, s: &str| text(x, y, 2.0, Source::Caption(s.into()));
    let fields = vec![
        caption(1.0, 31.0, "Изм."),
        caption(8.0, 31.0, "Лист"),
        caption(18.0, 31.0, "№ докум."),
        caption(41.0, 31.0, "Подп."),
        caption(56.0, 31.0, "Дата"),
        caption(1.0, 26.0, "Разраб."),
        caption(1.0, 21.0, "Пров."),
        caption(1.0, 16.0, "Т. контр."),
        caption(1.0, 6.0, "Н. контр."),
        caption(1.0, 1.0, "Утв."),
        text(18.0, 26.0, 2.0, Source::Page("creator".into())),
        text(68.0, 45.0, 5.0, Source::Project("project_name".into())),
        text(68.0, 31.0, 3.5, Source::Page("page_description".into())),
        text(
            68.0,
            22.0,
            2.5,
            Source::Project("project_description".into()),
        ),
        caption(136.0, 36.0, "Лит."),
        caption(151.0, 36.0, "Масса"),
        caption(168.0, 36.0, "Масштаб"),
        caption(136.0, 16.5, "Лист"),
        text(145.0, 16.5, 2.0, Source::Sheet),
        text(68.0, 6.0, 3.5, Source::FullName),
        text(
            137.0,
            6.0,
            2.5,
            Source::Page("modification_date_automatic".into()),
        ),
    ];
    (lines, fields)
}

static FRAMES: LazyLock<Vec<PlotFrame>> = LazyLock::new(|| {
    let axis = |count: u32, numbering: Numbering, start: i64| Axis {
        count,
        numbering,
        start,
        inverse: false,
    };
    // A frame with IEC paths: 10 columns from 0, rows from A; its title block at the lower
    // edge, automatically placed texts path-wise just above it.
    let frame = |name: &str,
                 description: &str,
                 size_mm: (f64, f64),
                 (columns, rows): (Axis, Axis),
                 (lines, fields): (Vec<(Point, Point)>, Vec<Field>),
                 auto_y: Option<f64>| PlotFrame {
        name: name.into(),
        description: description.into(),
        size_mm,
        columns,
        rows,
        lines,
        fields,
        auto_y,
        auto_x: None,
        vertical: true,
        gost: false,
        path_texts: None,
        adopt_only_from_boxes: false,
        non_logical_paths: false,
        properties: String::new(),
        images: Vec::new(),
    };
    let above = |title: f64| Some(FRAME_MARGIN_MM + title + 8.0);
    let (a3, a4) = ((420.0, 297.0), (210.0, 297.0));
    let right = |w: f64| title_block(w - FRAME_MARGIN_MM - 180.0);
    let ansi_b = (431.8, 279.4);
    vec![
        frame(
            DEFAULT_FRAME,
            "",
            a3,
            (
                axis(10, Numbering::Numeric, 0),
                axis(6, Numbering::Letters, 1),
            ),
            right(a3.0),
            above(30.0),
        ),
        frame(
            "A4 portrait",
            "",
            a4,
            (
                axis(6, Numbering::Numeric, 0),
                axis(8, Numbering::Letters, 1),
            ),
            title_block(FRAME_MARGIN_MM + 5.0),
            above(30.0),
        ),
        // Ladder diagrams: numbered lines, reported line-wise beside the drawing.
        PlotFrame {
            auto_x: Some(ansi_b.0 - FRAME_MARGIN_MM - 60.0),
            vertical: false,
            ..frame(
                "ANSI B landscape, NFPA",
                "Ladder diagrams after NFPA 79: numbered lines, reported line-wise",
                ansi_b,
                (
                    axis(8, Numbering::Letters, 1),
                    axis(20, Numbering::Numeric, 1),
                ),
                right(ansi_b.0),
                None,
            )
        },
        PlotFrame {
            gost: true,
            ..frame(
                "GOST A3 landscape, form 1",
                "Title block of GOST 2.104, form 1",
                a3,
                (
                    axis(8, Numbering::Numeric, 1),
                    axis(6, Numbering::Letters, 1),
                ),
                gost_title_block(a3.0 - FRAME_MARGIN_MM),
                above(55.0),
            )
        },
        PlotFrame {
            gost: true,
            ..frame(
                "GOST A4 portrait, form 1",
                "Title block of GOST 2.104, form 1",
                a4,
                (
                    axis(4, Numbering::Numeric, 1),
                    axis(6, Numbering::Letters, 1),
                ),
                gost_title_block(a4.0 - FRAME_MARGIN_MM),
                above(55.0),
            )
        },
        frame(
            "A3 title page",
            "Cover sheet with the project data, without paths",
            a3,
            (axis(1, Numbering::None, 1), axis(1, Numbering::None, 1)),
            cover(),
            None,
        ),
    ]
});

/// The texts of the title page: the project large in the middle, what it is and who made it
/// below.
fn cover() -> (Vec<(Point, Point)>, Vec<Field>) {
    let line = |y: f64| (pt(60.0, y), pt(360.0, y));
    let mut fields = vec![
        Field {
            at: pt(62.0, 196.0),
            height: 10.0,
            source: Source::Project("project_name".into()),
        },
        Field {
            at: pt(62.0, 178.0),
            height: 5.0,
            source: Source::Project("project_description".into()),
        },
    ];
    for (k, (caption, source)) in [
        ("Creator", Source::Project("creator".into())),
        ("Created", Source::Project("creation_date".into())),
        (
            "Modified",
            Source::Page("modification_date_automatic".into()),
        ),
        ("Sheet", Source::Sheet),
    ]
    .into_iter()
    .enumerate()
    {
        let y = 90.0 - 12.0 * k as f64;
        fields.push(Field {
            at: pt(62.0, y),
            height: 3.5,
            source: Source::Caption(caption.into()),
        });
        fields.push(Field {
            at: pt(120.0, y),
            height: 3.5,
            source,
        });
    }
    (vec![line(190.0), line(170.0)], fields)
}

/// The delivered plot frames, built in: the default first (ADR-0076).
pub fn built_in() -> &'static [PlotFrame] {
    &FRAMES
}

/// The class of a project's copy of a plot frame (ADR-0076).
pub const CLASS: &str = "plot_frame";
/// Its name and its definition (the frame file's text).
pub const NAME_KEY: &str = crate::form::NAME_KEY;
pub const DEFINITION_KEY: &str = "plot_frame_definition";

thread_local! {
    /// Frames parsed once per text, and the built-in ones, shared: pages ask for their frame
    /// whenever they are drawn or measured.
    static PARSED: std::cell::RefCell<std::collections::HashMap<u64, Rc<PlotFrame>>> =
        Default::default();
    static BUILT_IN: Vec<Rc<PlotFrame>> = FRAMES.iter().cloned().map(Rc::new).collect();
}

fn parsed(text: &str) -> Option<Rc<PlotFrame>> {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    text.hash(&mut h);
    let key = h.finish();
    PARSED.with(|m| {
        if let Some(f) = m.borrow().get(&key) {
            return Some(f.clone());
        }
        let f = Rc::new(PlotFrame::from_toml(text).ok()?);
        m.borrow_mut().insert(key, f.clone());
        Some(f)
    })
}

fn built_in_named(name: &str) -> Option<Rc<PlotFrame>> {
    BUILT_IN.with(|v| v.iter().find(|f| f.name == name).cloned())
}

/// The project's copy of frame `name`.
pub fn project_copy(doc: &Document, name: &str) -> Option<Rc<PlotFrame>> {
    doc.of_class(CLASS)
        .find(|o| o.text(NAME_KEY) == name)
        .and_then(|o| parsed(o.text(DEFINITION_KEY)))
}

/// The frame named `name` (ADR-0076): the project's copy, else the built-in one, else the
/// default for an empty or unknown name.
pub fn named(doc: &Document, name: &str) -> Rc<PlotFrame> {
    let name = name.trim();
    project_copy(doc, name)
        .or_else(|| built_in_named(name))
        .unwrap_or_else(|| BUILT_IN.with(|v| v[0].clone()))
}

/// The frame of page `o`.
pub fn of(doc: &Document, o: &Object) -> Rc<PlotFrame> {
    named(doc, o.text(FRAME_KEY))
}

/// The frames a page can take: the project's copies, then the built-in ones it does not
/// replace, by name.
pub fn frames(doc: &Document) -> Vec<String> {
    // The plot frame editor's editing copies (ADR-0076) are no frames to choose.
    let mut names: Vec<String> = doc
        .of_class(CLASS)
        .map(|o| o.text(NAME_KEY).to_string())
        .filter(|n| !n.starts_with(crate::frame_page::EDIT_PREFIX))
        .collect();
    names.sort();
    for f in built_in() {
        if !names.contains(&f.name) {
            names.push(f.name.clone());
        }
    }
    names
}

/// The changes storing `frame` in the project (ADR-0076): its copy replaced, or a new one
/// under the project root.
pub fn store_copy(doc: &Document, frame: &PlotFrame) -> Result<Vec<Change>, String> {
    let text = frame.to_toml()?;
    if let Some(o) = doc.of_class(CLASS).find(|o| o.text(NAME_KEY) == frame.name) {
        if o.text(DEFINITION_KEY) == text {
            return Ok(Vec::new());
        }
        return Ok(vec![Change::set(o.id, DEFINITION_KEY, Value::Text(text))]);
    }
    let root = doc
        .of_class(crate::props::class::PROJECT)
        .next()
        .ok_or("No project")?
        .id;
    let mut o = Object::new(CLASS);
    o.parent = Some(root);
    o.props
        .insert_raw(NAME_KEY, 0, Value::Text(frame.name.clone()));
    o.props.insert_raw(DEFINITION_KEY, 0, Value::Text(text));
    Ok(vec![Change::Insert(o)])
}

/// The coordinates for property texts placed automatically on page `o` (DEV-056): the
/// page's own, else its plot frame's.
pub fn auto_coordinates(doc: &Document, o: &Object) -> (Option<f64>, Option<f64>) {
    let frame = of(doc, o);
    let own = |key| o.get(key).and_then(Value::as_dec);
    (
        own(AUTO_X_KEY).or(frame.auto_x),
        own(AUTO_Y_KEY).or(frame.auto_y),
    )
}

/// The designation of path `n` (MD-047).
pub fn designation(numbering: Numbering, n: i64) -> String {
    match numbering {
        Numbering::Numeric => n.to_string(),
        Numbering::None => String::new(),
        Numbering::Letters => {
            // 0 and 1 show A; after Z come AA, AB, ...
            let mut k = n.max(1) - 1;
            let mut s = String::new();
            loop {
                s.insert(0, char::from(b'A' + (k % 26) as u8));
                if k < 26 {
                    break;
                }
                k = k / 26 - 1;
            }
            s
        }
    }
}

impl PlotFrame {
    /// The designations of the columns of a page whose first path is `first` with `suffix`,
    /// left to right (MD-034: inverse numbering puts the first at the right edge).
    pub fn column_designations(&self, first: i64, suffix: &str) -> Vec<String> {
        let mut v: Vec<String> = (0..i64::from(self.columns.count))
            .map(|i| {
                let d = designation(self.columns.numbering, first + i);
                if d.is_empty() { d } else { d + suffix }
            })
            .collect();
        if self.columns.inverse {
            v.reverse();
        }
        v
    }

    /// The designations of the rows, top to bottom (MD-034: inverse numbering puts the
    /// first at the bottom).
    pub fn row_designations(&self) -> Vec<String> {
        let mut v: Vec<String> = (0..i64::from(self.rows.count))
            .map(|i| designation(self.rows.numbering, self.rows.start + i))
            .collect();
        if self.rows.inverse {
            v.reverse();
        }
        v
    }
}

/// How paths are numbered (PAGE-024).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PathMode {
    /// Every page starts again at its frame's start value.
    Page,
    /// Continuing through the project.
    Project,
    /// Continuing within each structure identifier group.
    Structure,
}

/// The project's path numbering settings (PAGE-024).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PathOptions {
    pub mode: PathMode,
    /// Only logic pages count; the others are numbered per page.
    pub logic_only: bool,
    /// Missing page numbers reserve the paths of the standard plot frame.
    pub missing_pages: bool,
    /// Subpages repeat their main page's paths with their own suffix.
    pub subnumbers: bool,
    /// Columns of the standard plot frame (for missing pages).
    pub standard_columns: u32,
}

/// The settings of path numbering.
pub const MODE_SETTING: &str = "project.page.path_numbering";
pub const LOGIC_ONLY_SETTING: &str = "project.page.paths_logic_only";
pub const MISSING_PAGES_SETTING: &str = "project.page.paths_missing_pages";
pub const SUBNUMBERS_SETTING: &str = "project.page.path_subnumbers";
pub const STANDARD_FRAME_SETTING: &str = "project.page.plot_frame";

impl PathOptions {
    pub fn from_settings(doc: &Document, s: &Settings) -> Self {
        PathOptions {
            mode: match s.text(MODE_SETTING).as_str() {
                "project" => PathMode::Project,
                "structure" => PathMode::Structure,
                _ => PathMode::Page,
            },
            logic_only: s.bool(LOGIC_ONLY_SETTING),
            missing_pages: s.bool(MISSING_PAGES_SETTING),
            subnumbers: s.bool(SUBNUMBERS_SETTING),
            standard_columns: named(doc, &s.text(STANDARD_FRAME_SETTING)).columns.count,
        }
    }
}

/// The path designations of `pages`, which are in page order: each page's first path and
/// suffix.
pub fn designations(
    doc: &Document,
    pages: &[PageRef<'_>],
    st: &PageStructure,
    o: &PathOptions,
) -> Vec<(ObjectId, i64, String)> {
    let mut out = Vec::with_capacity(pages.len());
    // The running count, the group it runs in, the last main page and its first path.
    let mut next: Option<i64> = None;
    let mut group: Option<String> = None;
    let mut last: Option<(String, i64)> = None;
    for p in pages {
        let frame = of(doc, p.0);
        let t = p.page_type();
        let counted = o.mode != PathMode::Page
            && t != PageType::External
            && (!o.logic_only || t.is_logical() || frame.non_logical_paths);
        if !counted {
            out.push((p.id(), frame.columns.start, String::new()));
            continue;
        }
        if o.mode == PathMode::Structure {
            let g = p.structure_prefix(st);
            if group.as_ref() != Some(&g) {
                next = None;
                last = None;
                group = Some(g);
            }
        }
        let (main, sub) = PageName::split(p.name()).unwrap_or((p.name(), None));
        if o.subnumbers
            && let Some(sub) = sub
            && let Some((m, first)) = &last
            && m == main
        {
            out.push((p.id(), *first, format!(".{sub}")));
            continue;
        }
        let mut first = next.unwrap_or(frame.columns.start);
        if o.missing_pages
            && let Ok(n) = main.parse::<i64>()
            && let Some(prev) = last.as_ref().and_then(|(m, _)| m.parse::<i64>().ok())
            && n > prev + 1
        {
            first += (n - prev - 1) * i64::from(o.standard_columns);
        }
        out.push((p.id(), first, String::new()));
        last = Some((main.to_string(), first));
        next = Some(first + i64::from(frame.columns.count));
    }
    out
}

/// The designation of the column of page `page` holding `x` (mm on the page): what
/// cross-references name (EDT-016). Empty outside the frame's columns.
pub fn column_at(doc: &Document, page: &Object, x: f64) -> String {
    let p = crate::page::PageRef(page);
    let frame = of(doc, page);
    let (w, _) = p.sheet_mm(doc);
    let m = crate::coords::FRAME_MARGIN_MM * p.scale();
    let count = frame.columns.count.max(1);
    let width = (w - 2.0 * m) / f64::from(count);
    let k = ((x - m) / width).floor();
    if !(0.0..f64::from(count)).contains(&k) {
        return String::new();
    }
    let (first, suffix) = stored(doc, page);
    frame
        .column_designations(first, &suffix)
        .into_iter()
        .nth(k as usize)
        .unwrap_or_default()
}

/// The height (mm on the page) of the middle of the row named `line` of page `page`'s plot
/// frame: the line a ladder number means (BLD-012). None when the frame has no such row.
pub fn row_middle(doc: &Document, page: &Object, line: &str) -> Option<f64> {
    let p = crate::page::PageRef(page);
    let rows = of(doc, page).row_designations();
    let k = rows.iter().position(|r| r == line.trim())?;
    let (_, h) = p.sheet_mm(doc);
    let m = crate::coords::FRAME_MARGIN_MM * p.scale();
    let height = (h - 2.0 * m) / rows.len() as f64;
    Some(h - m - (k as f64 + 0.5) * height)
}

/// The designation of the row of page `page`'s plot frame holding height `y` (EDT-001); empty
/// outside the frame or when its rows are not numbered.
pub fn row_at(doc: &Document, page: &Object, y: f64) -> String {
    let p = crate::page::PageRef(page);
    let frame = of(doc, page);
    let (_, h) = p.sheet_mm(doc);
    let m = crate::coords::FRAME_MARGIN_MM * p.scale();
    let count = frame.rows.count.max(1);
    let height = (h - 2.0 * m) / f64::from(count);
    let k = ((h - m - y) / height).floor();
    if !(0.0..f64::from(count)).contains(&k) {
        return String::new();
    }
    frame
        .row_designations()
        .into_iter()
        .nth(k as usize)
        .unwrap_or_default()
}

/// The stored path designations of page `o`; its frame's start value if it has none.
pub fn stored(doc: &Document, o: &Object) -> (i64, String) {
    let first = o
        .get(FIRST_PATH_KEY)
        .and_then(Value::as_int)
        .unwrap_or_else(|| of(doc, o).columns.start);
    (first, o.text(PATH_SUFFIX_KEY).to_string())
}

/// The changes that bring the stored designations of `only` (all pages if `None`) in line
/// with the settings ("Update path designations", PRJ-007).
pub fn update(
    doc: &Document,
    st: &PageStructure,
    o: &PathOptions,
    only: Option<&HashSet<ObjectId>>,
) -> Vec<Change> {
    let pages = crate::page::pages(doc, st);
    designations(doc, &pages, st, o)
        .into_iter()
        .filter(|(id, _, _)| only.is_none_or(|s| s.contains(id)))
        .filter_map(|(id, first, suffix)| {
            let page = doc.get(id)?;
            let has = page.get(FIRST_PATH_KEY).and_then(Value::as_int) == Some(first)
                && page.text(PATH_SUFFIX_KEY) == suffix;
            (!has).then(|| {
                [
                    Change::set(id, FIRST_PATH_KEY, Value::Int(first)),
                    Change::set(id, PATH_SUFFIX_KEY, Value::Text(suffix)),
                ]
            })
        })
        .flatten()
        .collect()
}

/// Gives `new`, a page about to be inserted into `doc`, its path designations (PAGE-024: a
/// new page is numbered where it lands; the pages after it keep theirs until updated).
pub fn designate_new(doc: &Document, st: &PageStructure, o: &PathOptions, new: &mut Object) {
    let mut pages: Vec<PageRef<'_>> = doc
        .of_class(crate::props::class::PAGE)
        .map(PageRef)
        .collect();
    let probe = new.clone();
    pages.push(PageRef(&probe));
    crate::page::sort_pages(doc, &mut pages, st);
    let Some((_, first, suffix)) = designations(doc, &pages, st, o)
        .into_iter()
        .find(|(id, _, _)| *id == probe.id)
    else {
        return;
    };
    new.props.insert_raw(FIRST_PATH_KEY, 0, Value::Int(first));
    new.props
        .insert_raw(PATH_SUFFIX_KEY, 0, Value::Text(suffix));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::identifier::Block;
    use crate::props::class;

    /// Pages `(structure, name, type)` in a document, and their designations as
    /// `first + suffix` in page order.
    fn numbered(pages: &[(&str, &str, PageType)], o: PathOptions) -> Vec<String> {
        let mut doc = Document::new();
        for (structure, name, t) in pages {
            let mut p = Object::new(class::PAGE);
            p.props
                .insert_raw("page_name", 0, Value::Text((*name).into()));
            p.props
                .insert_raw("page_type", 0, Value::Text(t.key().into()));
            if !structure.is_empty() {
                p.props.insert_raw(
                    Block::FunctionalAssignment.key(),
                    0,
                    Value::Text((*structure).into()),
                );
            }
            doc.insert(p);
        }
        let st = PageStructure::default();
        let pages = crate::page::pages(&doc, &st);
        designations(&doc, &pages, &st, &o)
            .into_iter()
            .map(|(_, first, suffix)| format!("{first}{suffix}"))
            .collect()
    }

    fn options(mode: PathMode) -> PathOptions {
        PathOptions {
            mode,
            logic_only: false,
            missing_pages: false,
            subnumbers: false,
            standard_columns: 10,
        }
    }

    const ML: PageType = PageType::SchematicMultiLine;

    #[test]
    fn project_numbering_continues_from_page_to_page() {
        // PAGE-024 acceptance: project by project with 10 paths per page, page 2 starts at
        // path 10. Page by page every page starts at 0.
        let pages = [("", "1", ML), ("", "2", ML), ("", "3", ML)];
        assert_eq!(
            numbered(&pages, options(PathMode::Project)),
            ["0", "10", "20"]
        );
        assert_eq!(numbered(&pages, options(PathMode::Page)), ["0", "0", "0"]);
        let a3 = named(&Document::new(), DEFAULT_FRAME);
        assert_eq!(a3.column_designations(10, "")[..3], ["10", "11", "12"]);
    }

    #[test]
    fn subpages_missing_pages_and_page_kinds() {
        // PAGE-024: subnumbers repeat the main page's paths (0..9, 0.A..9.A, 10..19,
        // 10.A..19.A); two missing pages reserve 20 paths; only logic pages count with the
        // option, and external documents never.
        let sub = PathOptions {
            subnumbers: true,
            ..options(PathMode::Project)
        };
        let pages = [
            ("", "1", ML),
            ("", "1.A", ML),
            ("", "2", ML),
            ("", "2.A", ML),
        ];
        assert_eq!(numbered(&pages, sub), ["0", "0.A", "10", "10.A"]);
        assert_eq!(
            numbered(&pages, options(PathMode::Project)),
            ["0", "10", "20", "30"],
            "without subnumbers subpages count like pages"
        );

        let missing = PathOptions {
            missing_pages: true,
            ..options(PathMode::Project)
        };
        let pages = [("", "1", ML), ("", "2", ML), ("", "5", ML)];
        assert_eq!(numbered(&pages, missing), ["0", "10", "40"]);

        let logic = PathOptions {
            logic_only: true,
            ..options(PathMode::Project)
        };
        let pages = [
            ("", "1", ML),
            ("", "2", PageType::Graphics),
            ("", "3", ML),
            ("", "4", PageType::External),
            ("", "5", ML),
        ];
        assert_eq!(numbered(&pages, logic), ["0", "0", "10", "0", "20"]);
        assert_eq!(
            numbered(&pages, options(PathMode::Project)),
            ["0", "10", "20", "0", "30"],
            "external documents are never counted"
        );
    }

    #[test]
    fn a_frame_showing_paths_on_non_logical_pages_counts_them() {
        // MD-047: counting only logic pages, a graphics page whose frame shows column
        // designations on non-logical pages counts too.
        let mut doc = Document::new();
        let root = Object::new(class::PROJECT);
        doc.insert(root.clone());
        let mut frame = built_in()[0].clone();
        frame.name = "Shown".into();
        frame.non_logical_paths = true;
        for c in store_copy(&doc, &frame).unwrap() {
            if let Change::Insert(o) = c {
                doc.insert(o);
            }
        }
        for (name, t, framed) in [
            ("1", ML, false),
            ("2", PageType::Graphics, true),
            ("3", ML, false),
        ] {
            let mut p = Object::new(class::PAGE);
            p.parent = Some(root.id);
            p.props.insert_raw("page_name", 0, Value::Text(name.into()));
            p.props
                .insert_raw("page_type", 0, Value::Text(t.key().into()));
            if framed {
                p.props
                    .insert_raw(FRAME_KEY, 0, Value::Text("Shown".into()));
            }
            doc.insert(p);
        }
        let st = PageStructure::default();
        let pages = crate::page::pages(&doc, &st);
        let o = PathOptions {
            logic_only: true,
            ..options(PathMode::Project)
        };
        let firsts: Vec<i64> = designations(&doc, &pages, &st, &o)
            .into_iter()
            .map(|(_, first, _)| first)
            .collect();
        assert_eq!(firsts, [0, 10, 20]);
    }

    #[test]
    fn structure_numbering_restarts_per_identifier() {
        let pages = [
            ("A1", "1", ML),
            ("A1", "2", ML),
            ("A2", "1", ML),
            ("A2", "2", ML),
        ];
        assert_eq!(
            numbered(&pages, options(PathMode::Structure)),
            ["0", "10", "0", "10"]
        );
        assert_eq!(
            numbered(&pages, options(PathMode::Project)),
            ["0", "10", "20", "30"]
        );
    }

    #[test]
    fn inverse_numbering_starts_at_the_right_edge_and_the_bottom() {
        // MD-034 acceptance: inverse column numbering shows column 1 at the right edge.
        let mut f = built_in()[0].clone();
        f.columns.count = 3;
        f.columns.inverse = true;
        assert_eq!(f.column_designations(1, ""), ["3", "2", "1"]);
        f.rows.count = 2;
        f.rows.inverse = true;
        assert_eq!(f.row_designations(), ["B", "A"]);
    }

    #[test]
    fn designations_in_letters() {
        // MD-047 acceptance: letters with start value 2 begin at B; 0 and 1 show A.
        assert_eq!(designation(Numbering::Letters, 2), "B");
        assert_eq!(designation(Numbering::Letters, 0), "A");
        assert_eq!(designation(Numbering::Letters, 1), "A");
        assert_eq!(designation(Numbering::Letters, 26), "Z");
        assert_eq!(designation(Numbering::Letters, 27), "AA");
        assert_eq!(designation(Numbering::None, 5), "");
        let doc = Document::new();
        assert_eq!(named(&doc, DEFAULT_FRAME).row_designations()[0], "A");
        assert_eq!(named(&doc, "unknown").name, DEFAULT_FRAME);
        assert_eq!(named(&doc, "A4 portrait").size_mm, (210.0, 297.0));
    }

    #[test]
    fn updating_writes_only_what_differs() {
        // PRJ-007: designations are stored; an update changes those that differ.
        let mut doc = Document::new();
        let mut ids = Vec::new();
        for name in ["1", "2"] {
            let mut p = Object::new(class::PAGE);
            p.props.insert_raw("page_name", 0, Value::Text(name.into()));
            ids.push(p.id);
            doc.insert(p);
        }
        let st = PageStructure::default();
        let project = options(PathMode::Project);
        let changes = update(&doc, &st, &project, None);
        assert_eq!(changes.len(), 4, "both pages get first path and suffix");
        for c in changes {
            if let Change::SetProp { id, key, value, .. } = c {
                let o = doc.get_mut(id).unwrap();
                if let Some(v) = value {
                    o.props.insert_raw(&key, 0, v);
                }
            }
        }
        assert_eq!(stored(&doc, doc.get(ids[1]).unwrap()), (10, String::new()));
        assert!(update(&doc, &st, &project, None).is_empty(), "up to date");

        // A new page "3" lands after page 2: path 20.
        let mut new = Object::new(class::PAGE);
        new.props
            .insert_raw("page_name", 0, Value::Text("3".into()));
        designate_new(&doc, &st, &project, &mut new);
        assert_eq!(stored(&doc, &new), (20, String::new()));
    }

    #[test]
    fn a_projects_copy_replaces_the_built_in_frame_and_round_trips() {
        // ADR-0076: frames are files; a project's copy is what its pages use.
        use crate::command::Session;
        let mut s = Session::new(Document::new(), crate::props::PropertyRegistry::standard());
        let root = Object::new(class::PROJECT);
        s.commit_system("p", vec![Change::Insert(root)]).unwrap();
        let mut f = (*named(&s.doc, DEFAULT_FRAME)).clone();
        let text = f.to_toml().unwrap();
        assert_eq!(PlotFrame::from_toml(&text).unwrap(), f);
        f.columns.count = 8;
        s.commit("store", store_copy(&s.doc, &f).unwrap()).unwrap();
        assert!(store_copy(&s.doc, &f).unwrap().is_empty(), "unchanged");
        let mut page = Object::new(class::PAGE);
        page.props
            .insert_raw(FRAME_KEY, 0, Value::Text(DEFAULT_FRAME.into()));
        assert_eq!(of(&s.doc, &page).columns.count, 8);
        let mut mine = f.clone();
        mine.name = "Mine".into();
        s.commit("store", store_copy(&s.doc, &mine).unwrap())
            .unwrap();
        let names = frames(&s.doc);
        assert_eq!(names[..3], ["A3 landscape", "Mine", "A4 portrait"]);
        assert_eq!(names.len(), built_in().len() + 1, "each built-in one once");
        assert_eq!(s.doc.of_class(CLASS).count(), 2);
    }
}
