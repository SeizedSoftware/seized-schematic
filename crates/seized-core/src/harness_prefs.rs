//! What a user prefers in harness windows and drawings (spec HDOC-064, HDOC-066, HLIB-067,
//! HLIB-068): the settings, declared here, and the values the windows ask for.

use crate::command::Change;
use crate::harness_pins as pn;
use crate::settings::{Layer, SettingDef, SettingType, Settings};
use crate::value::Value;

/// The colours of harness 3D views.
/// Whether a prototype's settings are asked for before it is placed (HWS-052).
pub const PROTOTYPE_SHOW_SETTING: &str = "user.harness.prototype.show_first";
pub const SELECTED_SETTING: &str = "user.harness.view3d.selected_color";
pub const HIGHLIGHT_SETTING: &str = "user.harness.view3d.highlight_color";
pub const PERMANENT_SETTING: &str = "user.harness.view3d.permanent_color";
pub const ITEM_SETTING: &str = "user.harness.view3d.item_color";
pub const END_POINT_SETTING: &str = "user.harness.view3d.end_point_color";
/// The XY, XZ and YZ planes through the origin, and their edge (mm).
pub const PLANES_SETTING: &str = "user.harness.view3d.planes";
pub const PLANE_SIZE_SETTING: &str = "user.harness.view3d.plane_size";
/// The axis drawn upwards ([`UP_AXES`]).
pub const UP_AXIS_SETTING: &str = "user.harness.view3d.up_axis";
pub const UP_AXES: [&str; 2] = ["z", "y"];
/// Pins grow while the mouse is on them or they are selected.
pub const ENLARGE_PINS_SETTING: &str = "user.harness.view3d.enlarge_pins";
/// How new pins of a part are named and drawn.
pub const PIN_PREFIX_SETTING: &str = "user.harness.pins.prefix";
pub const PIN_COLOR_SETTING: &str = "user.harness.pins.color";
pub const PIN_SIZE_SETTING: &str = "user.harness.pins.size";
pub const CONNECTION_PIN_COLOR_SETTING: &str = "user.harness.pins.connection_color";
pub const GROUPED_PIN_COLOR_SETTING: &str = "user.harness.pins.grouped_color";
pub const RIBBON_PIN_SIZE_SETTING: &str = "user.harness.pins.ribbon_size";
pub const NOTCH_COLOR_SETTING: &str = "user.harness.pins.notch_color";
/// The texts of measurements, in 3D views and part windows.
pub const MEASURE_FONT_SETTING: &str = "user.harness.measure.font";
pub const MEASURE_SIZE_SETTING: &str = "user.harness.measure.size";
/// The size new annotations are written in.
pub const ANNOTATION_SIZE_SETTING: &str = "user.harness.annotation.size";
pub const ANNOTATION_COLOR_SETTING: &str = "user.harness.annotation.color";
/// The grid of a part's new 2D window.
pub const GRID_WIDTH_SETTING: &str = "user.harness.window2d.grid_width";
pub const GRID_HEIGHT_SETTING: &str = "user.harness.window2d.grid_height";
/// And its paper (mm).
pub const PAPER_WIDTH_SETTING: &str = "user.harness.window2d.width";
pub const PAPER_HEIGHT_SETTING: &str = "user.harness.window2d.height";
/// The circles of a new radial grid lie this far apart (mm).
pub const CIRCLES_SETTING: &str = "user.harness.radial_circle_distance";
/// The font and size (mm) new texts, tables and dimensions of a 2D window start with.
pub const FONT2D_SETTING: &str = "user.harness.window2d.font";
pub const TEXT_SIZE2D_SETTING: &str = "user.harness.window2d.text_size";
/// What new library wires, cables and their content start with; an empty colour gives none.
pub const WIRE_COLOR_SETTING: &str = "user.harness.connections.wire_color";
pub const INSULATION_COLOR_SETTING: &str = "user.harness.connections.insulation_color";
pub const SHIELD_COLOR_SETTING: &str = "user.harness.connections.shield_color";
pub const TWIST_FACTOR_SETTING: &str = "user.harness.connections.twist_factor";
/// The file drawing notes are read from at first, and what separates its fields.
pub const NOTES_FILE_SETTING: &str = "user.harness.drawing.notes_file";
pub const NOTES_SEPARATOR_SETTING: &str = "user.harness.drawing.notes_separator";
/// Dimension points of a part's 2D window are drawn in this colour.
pub const DIMENSION_POINT_SETTING: &str = "user.harness.window2d.dimension_point_color";
/// The paper of a part's 2D window on the screen; empty: the colour scheme's.
pub const WINDOW2D_SETTING: &str = "user.harness.window2d.background";
/// The paper of nailboards and cable drawings on the screen; empty: the colour scheme's.
pub const NAILBOARD_SETTING: &str = "user.harness.drawing.nailboard_background";
pub const CABLE_DRAWING_SETTING: &str = "user.harness.drawing.cable_background";

/// How a tab of a panel names it: [`TAB_LOOKS`].
pub const TABS_SETTING: &str = "user.gui.panel_tabs";
pub const TAB_LOOKS: [&str; 3] = ["names", "icons", "names and icons"];
/// The handles that move and turn objects of a part's 3D window, in points of the screen.
pub const HANDLE_REACH_SETTING: &str = "user.harness.view3d.handle_reach";
/// The key points of the object the mouse was on: their size, and how long they stay (s).
pub const KEY_POINT_SIZE_SETTING: &str = "user.harness.view3d.key_point_size";
pub const KEY_POINT_TIME_SETTING: &str = "user.harness.view3d.key_point_time";
/// The handle at a part's width.
pub const WIDTH_HANDLE_SETTING: &str = "user.harness.handles.width_name";
/// Selecting an object leaves the tree as it is.
pub const KEEP_TREE_SETTING: &str = "user.harness.keep_tree";
/// The language typed library texts are in, and whether they are the text in all languages.
pub const TEXT_LANGUAGE_SETTING: &str = "user.harness.library.text_language";
pub const NEUTRAL_TEXTS_SETTING: &str = "user.harness.library.neutral_texts";

/// The folders file dialogs of harness work start in; empty: the projects folder.
pub const LIBRARIES_DIR_SETTING: &str = "user.harness.paths.libraries";
pub const CONNECTIONS_DIR_SETTING: &str = "user.harness.paths.library_connections";
pub const TEMPLATES_DIR_SETTING: &str = "user.harness.paths.templates";
pub const PROJECT_TEMPLATES_DIR_SETTING: &str = "user.harness.paths.project_templates";
pub const DISPLAY_DIR_SETTING: &str = "user.harness.paths.display_configurations";
pub const HTML_DIR_SETTING: &str = "user.harness.paths.html_export";

pub const PIN_SEPARATOR_SETTING: &str = "user.harness.separators.device_pin";
pub const POINT_SEPARATOR_SETTING: &str = "user.harness.separators.connection_point";
pub const LEVEL_SEPARATOR_SETTING: &str = "user.harness.separators.level";
pub const INDEX_SEPARATOR_SETTING: &str = "user.harness.separators.name_index";
pub const VALUES_SEPARATOR_SETTING: &str = "user.harness.separators.values";
pub const ACCESSORY_SEPARATOR_SETTING: &str = "user.harness.separators.accessory";

/// How names are put together (HDOC-061): what stands between their parts, and the width
/// handle's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Naming {
    /// A device and its pin: `X1:2`.
    pub pin: String,
    /// A pin or terminal and its connection points.
    pub point: String,
    /// The terminal and the level of a full pin name.
    pub level: String,
    /// A name and the number that makes it unique.
    pub index: String,
    /// Several values in one cell.
    pub values: String,
    /// A part and its accessory.
    pub accessory: String,
    pub width_handle: String,
}

impl Default for Naming {
    fn default() -> Self {
        Naming {
            pin: ":".into(),
            point: ":".into(),
            level: " - ".into(),
            index: "_".into(),
            values: ", ".into(),
            accessory: " / ".into(),
            width_handle: crate::harness_part_logic::WIDTH_HANDLE.into(),
        }
    }
}

impl Naming {
    pub fn of(s: &Settings) -> Naming {
        Naming {
            pin: s.text(PIN_SEPARATOR_SETTING),
            point: s.text(POINT_SEPARATOR_SETTING),
            level: s.text(LEVEL_SEPARATOR_SETTING),
            index: s.text(INDEX_SEPARATOR_SETTING),
            values: s.text(VALUES_SEPARATOR_SETTING),
            accessory: s.text(ACCESSORY_SEPARATOR_SETTING),
            width_handle: match s.text(WIDTH_HANDLE_SETTING).trim() {
                "" => crate::harness_part_logic::WIDTH_HANDLE.into(),
                n => n.into(),
            },
        }
    }
}

thread_local! {
    /// Names are put together deep inside trees, tables, reports and drawings; this is
    /// one choice of the user for all of them, so it is not passed along.
    static NAMING: std::cell::RefCell<Naming> = std::cell::RefCell::default();
}

/// The naming in force on this thread.
pub fn naming() -> Naming {
    NAMING.with(|s| s.borrow().clone())
}

/// Puts the naming of `s` in force on this thread.
pub fn use_naming(s: &Settings) {
    let new = Naming::of(s);
    NAMING.with(|old| {
        if *old.borrow() != new {
            *old.borrow_mut() = new;
        }
    });
}

/// The name of pin `pin` of device `device` (HDOC-061: `X1:2` unless the user has another
/// separator).
pub fn device_pin(device: &str, pin: &str) -> String {
    NAMING.with(|s| format!("{device}{}{pin}", s.borrow().pin))
}

/// Several values as one text.
pub fn list(values: &[impl std::borrow::Borrow<str>]) -> String {
    NAMING.with(|s| values.join(&s.borrow().values))
}

const VIEW: &str = "Harness projects/3D view";
const DRAWINGS: &str = "Harness projects/Drawings";
const LIBRARY: &str = "Harness library";
const SEPARATORS_PAGE: &str = "Harness projects/Naming";
const PATHS: &str = "Harness projects/Paths";

/// The settings of this module.
pub fn defs() -> Vec<SettingDef> {
    use SettingType::*;
    let def = |path, page, kind, default, label, description| SettingDef {
        path,
        layer: Layer::User,
        kind,
        default,
        label,
        description,
        page,
        indexed: false,
    };
    let t = |s: &str| Value::Text(s.into());
    vec![
        def(
            SELECTED_SETTING,
            VIEW,
            Color,
            t("#f28c1a"),
            "Selected objects",
            "The colour of selected objects in harness 3D documents and part windows (HDOC-064)",
        ),
        def(
            HIGHLIGHT_SETTING,
            VIEW,
            Color,
            t("#33b3f2"),
            "Objects under the mouse",
            "The colour objects are highlighted in while the mouse is on them (HDOC-064)",
        ),
        def(
            PERMANENT_SETTING,
            VIEW,
            Color,
            t("#33b3f2"),
            "Permanently highlighted objects",
            "The colour of permanent highlights without a project colour (HDOC-064)",
        ),
        def(
            ITEM_SETTING,
            VIEW,
            Color,
            t("#9ea8b8"),
            "Objects without a colour",
            "The colour of objects that have no material and no colour of their own (HDOC-064)",
        ),
        def(
            END_POINT_SETTING,
            VIEW,
            Color,
            t("#1a1a1f"),
            "Path end points",
            "The colour path ends and control points are marked in (HLIB-067)",
        ),
        def(
            PLANES_SETTING,
            VIEW,
            Bool,
            Value::Bool(false),
            "Show reference planes",
            "The three planes through the origin, see-through (HDOC-064)",
        ),
        def(
            PLANE_SIZE_SETTING,
            VIEW,
            Dec,
            Value::Dec(100.0),
            "Size of the reference planes (mm)",
            "The edge of each reference plane (HDOC-064)",
        ),
        def(
            UP_AXIS_SETTING,
            VIEW,
            Choice(&UP_AXES),
            t(UP_AXES[0]),
            "Axis pointing up",
            "The axis harness 3D documents and part windows show upwards (HDOC-064)",
        ),
        def(
            ENLARGE_PINS_SETTING,
            VIEW,
            Bool,
            Value::Bool(true),
            "Enlarge highlighted pins",
            "A pin of a part window is drawn larger while it is selected or under the mouse (HDOC-064)",
        ),
        def(
            MEASURE_FONT_SETTING,
            VIEW,
            Font,
            t(""),
            "Font of measurements",
            "The lengths shown while measuring; empty: the program's own font (HDOC-064, HDOC-066)",
        ),
        def(
            MEASURE_SIZE_SETTING,
            VIEW,
            Int { min: 6, max: 72 },
            Value::Int(13),
            "Text size of measurements",
            "In points of the screen (HDOC-064, HDOC-066)",
        ),
        def(
            CIRCLES_SETTING,
            "Harness projects",
            Dec,
            Value::Dec(crate::harness_workdesk::DEFAULT_CIRCLES),
            "Circle distance of new radial grids (mm)",
            "How far apart the circles of a new workdesk's radial grid lie (HLIB-067)",
        ),
        def(
            NAILBOARD_SETTING,
            DRAWINGS,
            OptionalColor,
            t(""),
            "Nailboard background",
            "The colour of a nailboard's page on the screen as #rrggbb; empty: as every page (HDOC-066)",
        ),
        def(
            CABLE_DRAWING_SETTING,
            DRAWINGS,
            OptionalColor,
            t(""),
            "Cable drawing background",
            "The colour of a cable drawing's page on the screen as #rrggbb; empty: as every page (HDOC-066)",
        ),
        def(
            PIN_PREFIX_SETTING,
            LIBRARY,
            Text,
            t(""),
            "Prefix of pins",
            "New single pins are named with this prefix and a number (HLIB-067)",
        ),
        def(
            PIN_COLOR_SETTING,
            LIBRARY,
            Color,
            t("#d9b333"),
            "Color of pins",
            "The colour new single pins are drawn in (HLIB-067)",
        ),
        def(
            PIN_SIZE_SETTING,
            LIBRARY,
            Dec,
            Value::Dec(1.0),
            "Diameter of pins (mm)",
            "The diameter of new single pins (HLIB-067)",
        ),
        def(
            CONNECTION_PIN_COLOR_SETTING,
            LIBRARY,
            Color,
            t("#d9b333"),
            "Color of connection pins",
            "The colour new connection pins are drawn in (HLIB-067)",
        ),
        def(
            GROUPED_PIN_COLOR_SETTING,
            LIBRARY,
            Color,
            t("#d9b333"),
            "Color of grouped pins",
            "The colour new grouped pins are drawn in (HLIB-067)",
        ),
        def(
            RIBBON_PIN_SIZE_SETTING,
            LIBRARY,
            Dec,
            Value::Dec(1.0),
            "Size of ribbon grouped pins (mm)",
            "Width, height and length a new ribbon grouped pin starts with (HLIB-067)",
        ),
        def(
            NOTCH_COLOR_SETTING,
            LIBRARY,
            Color,
            t("#e6261a"),
            "Color of the ribbon notch",
            "The mark at the first wire of a new ribbon grouped pin (HLIB-067)",
        ),
        def(
            ANNOTATION_SIZE_SETTING,
            LIBRARY,
            Int { min: 4, max: 200 },
            Value::Int(12),
            "Text size of annotations",
            "The size new annotations are written in (HLIB-067)",
        ),
        def(
            ANNOTATION_COLOR_SETTING,
            LIBRARY,
            Color,
            t("#1a1a1a"),
            "Color of annotations",
            "The colour new annotations are written in (HLIB-067)",
        ),
        def(
            DIMENSION_POINT_SETTING,
            LIBRARY,
            Color,
            t("#c8325a"),
            "Color of dimension points",
            "The crosses cable drawings measure their dimensions to, in 2D windows (HDOC-066)",
        ),
        def(
            FONT2D_SETTING,
            LIBRARY,
            Int {
                min: 1,
                max: crate::text::FONT_SLOTS,
            },
            Value::Int(1),
            "Font in 2D windows",
            "The number of the font new texts, annotations, tables and dimensions of 2D windows are written in (HLIB-068)",
        ),
        def(
            TEXT_SIZE2D_SETTING,
            LIBRARY,
            Dec,
            Value::Dec(3.5),
            "Text size in 2D windows (mm)",
            "The size new texts, annotations, tables and dimensions of 2D windows are written in (HLIB-068)",
        ),
        def(
            WIRE_COLOR_SETTING,
            LIBRARY,
            Text,
            t(""),
            "Color of new wires",
            "A colour code such as BK or a #rrggbb value for new wires and the wires of a cable; empty: none (HLIB-072)",
        ),
        def(
            INSULATION_COLOR_SETTING,
            LIBRARY,
            Text,
            t(""),
            "Color of new insulations",
            "A colour code or #rrggbb value for new cables and insulators in them; empty: none (HLIB-072)",
        ),
        def(
            SHIELD_COLOR_SETTING,
            LIBRARY,
            Text,
            t(""),
            "Color of new shields",
            "A colour code or #rrggbb value for new shields in cables; empty: none (HLIB-072)",
        ),
        def(
            TWIST_FACTOR_SETTING,
            LIBRARY,
            Dec,
            Value::Dec(1.0),
            "Twist factor of new twists",
            "How much longer the wires of a new twist in a cable are than the cable (HLIB-072)",
        ),
        def(
            NOTES_FILE_SETTING,
            DRAWINGS,
            Text,
            t(""),
            "Drawing notes file",
            "The text file a new notes table starts with (HDOC-066)",
        ),
        def(
            NOTES_SEPARATOR_SETTING,
            DRAWINGS,
            Text,
            t(";"),
            "Separator of drawing notes",
            "The character between a note's name and its text in the notes file (HDOC-066)",
        ),
        def(
            WINDOW2D_SETTING,
            LIBRARY,
            OptionalColor,
            t(""),
            "Background of 2D windows",
            "The colour of a part's 2D window as #rrggbb; empty: as every page (HLIB-068)",
        ),
        def(
            PAPER_WIDTH_SETTING,
            LIBRARY,
            Dec,
            Value::Dec(crate::harness_window2d::PRESETS[0].1),
            "Width of new 2D windows (mm)",
            "The width of the paper a part's new 2D window starts with (HLIB-068)",
        ),
        def(
            PAPER_HEIGHT_SETTING,
            LIBRARY,
            Dec,
            Value::Dec(crate::harness_window2d::PRESETS[0].2),
            "Height of new 2D windows (mm)",
            "The height of the paper a part's new 2D window starts with (HLIB-068)",
        ),
        def(
            GRID_WIDTH_SETTING,
            LIBRARY,
            Dec,
            Value::Dec(5.0),
            "Grid width of new 2D windows (mm)",
            "The width of a grid cell in a part's new 2D window (HLIB-068)",
        ),
        def(
            GRID_HEIGHT_SETTING,
            LIBRARY,
            Dec,
            Value::Dec(5.0),
            "Grid height of new 2D windows (mm)",
            "The height of a grid cell in a part's new 2D window (HLIB-068)",
        ),
        def(
            TABS_SETTING,
            "User interface",
            Choice(&TAB_LOOKS),
            t(TAB_LOOKS[0]),
            "Tabs of panels",
            "What the tabs of docked panels show (HDOC-061)",
        ),
        def(
            HANDLE_REACH_SETTING,
            VIEW,
            Int { min: 30, max: 300 },
            Value::Int(90),
            "Size of move and rotate handles",
            "How far the handles of selected objects reach in part windows, in points of the screen (HDOC-061)",
        ),
        def(
            KEY_POINT_SIZE_SETTING,
            VIEW,
            Int { min: 3, max: 30 },
            Value::Int(9),
            "Size of key points",
            "The size key points are marked in, in points of the screen (HDOC-061)",
        ),
        def(
            KEY_POINT_TIME_SETTING,
            VIEW,
            Dec,
            Value::Dec(0.0),
            "Show key points for (s)",
            "How long the key points of an object stay visible in part windows after the mouse has left it; 0 never shows them (HDOC-061)",
        ),
        def(
            PROTOTYPE_SHOW_SETTING,
            VIEW,
            Bool,
            Value::Bool(true),
            "Show a prototype's settings before placing",
            "Off: a rapid prototype is placed with the project's defaults at once",
        ),
        def(
            KEEP_TREE_SETTING,
            VIEW,
            Bool,
            Value::Bool(false),
            "Keep the tree closed on selection",
            "Selecting an object in the 3D view does not open its group in the tree (HDOC-061)",
        ),
        def(
            WIDTH_HANDLE_SETTING,
            LIBRARY,
            Text,
            t(crate::harness_part_logic::WIDTH_HANDLE),
            "Name of the width handle",
            "The handle at the width of a mounting object, set on import and by the program (HDOC-061)",
        ),
        def(
            TEXT_LANGUAGE_SETTING,
            LIBRARY,
            Text,
            t(""),
            "Language of typed texts",
            "The language code multi-language texts of parts are entered in; empty: the language of the program (HDOC-061)",
        ),
        def(
            NEUTRAL_TEXTS_SETTING,
            LIBRARY,
            Bool,
            Value::Bool(false),
            "Ignore multi-language texts",
            "A typed text of a part replaces the texts of all languages (HDOC-061)",
        ),
        def(
            LIBRARIES_DIR_SETTING,
            PATHS,
            Path,
            t(""),
            "Folder of libraries",
            "Where dialogs for harness library files start; empty: the projects folder (HDOC-061)",
        ),
        def(
            CONNECTIONS_DIR_SETTING,
            PATHS,
            Path,
            t(""),
            "Folder of library connections",
            "Where dialogs for library connections start; empty: the projects folder (HDOC-061)",
        ),
        def(
            TEMPLATES_DIR_SETTING,
            PATHS,
            Path,
            t(""),
            "Folder of drawing templates",
            "Where dialogs for templates of nailboards, cable drawings and reports start; empty: the projects folder (HDOC-061)",
        ),
        def(
            PROJECT_TEMPLATES_DIR_SETTING,
            PATHS,
            Path,
            t(""),
            "Folder of project templates",
            "The templates of harness projects listed under New in the start view; empty: the projects folder (HPRJ-007)",
        ),
        def(
            DISPLAY_DIR_SETTING,
            PATHS,
            Path,
            t(""),
            "Folder of display configurations",
            "Where dialogs for display configurations start; empty: the projects folder (HDOC-061)",
        ),
        def(
            HTML_DIR_SETTING,
            PATHS,
            Path,
            t(""),
            "Folder of HTML exports",
            "Where dialogs for HTML exports start; empty: the projects folder (HDOC-061)",
        ),
        def(
            PIN_SEPARATOR_SETTING,
            SEPARATORS_PAGE,
            Text,
            t(":"),
            "Between device and pin",
            "As in X1:2 (HDOC-061)",
        ),
        def(
            POINT_SEPARATOR_SETTING,
            SEPARATORS_PAGE,
            Text,
            t(":"),
            "Between pin and connection point",
            "In the full name of a pin (HDOC-061)",
        ),
        def(
            LEVEL_SEPARATOR_SETTING,
            SEPARATORS_PAGE,
            Text,
            t(" - "),
            "Between terminal and level",
            "In the full name of a pin (HDOC-061)",
        ),
        def(
            INDEX_SEPARATOR_SETTING,
            SEPARATORS_PAGE,
            Text,
            t("_"),
            "Between name and index",
            "When a copy or an imported document gets a number (HDOC-061)",
        ),
        def(
            VALUES_SEPARATOR_SETTING,
            SEPARATORS_PAGE,
            Text,
            t(", "),
            "Between several values",
            "In one cell of a report or table (HDOC-061)",
        ),
        def(
            ACCESSORY_SEPARATOR_SETTING,
            SEPARATORS_PAGE,
            Text,
            t(" / "),
            "Between part and accessory",
            "In the names of accessories (HDOC-061)",
        ),
        def(
            crate::harness_category_tree::SETTING,
            crate::harness_category_tree::PAGE,
            Text,
            t(crate::harness_category_tree::DEFAULT),
            "Levels of the category tree",
            "What the category tree of the harness library is divided by, from the top (HDOC-062)",
        ),
    ]
}

/// The colours harness 3D documents and part windows are drawn in (HDOC-064).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Colors {
    pub selected: [f32; 4],
    pub hovered: [f32; 4],
    pub permanent: [f32; 4],
    pub item: [f32; 4],
    pub end_point: [f32; 4],
}

impl Colors {
    pub fn of(s: &Settings) -> Colors {
        let c = |setting| {
            crate::connection_data::rgba(&s.text(setting)).unwrap_or([0.6, 0.6, 0.6, 1.0])
        };
        Colors {
            selected: c(SELECTED_SETTING),
            hovered: c(HIGHLIGHT_SETTING),
            permanent: c(PERMANENT_SETTING),
            item: c(ITEM_SETTING),
            end_point: c(END_POINT_SETTING),
        }
    }
}

impl Default for Colors {
    fn default() -> Self {
        Colors::of(&Settings::new(crate::settings::SettingsRegistry::standard()))
    }
}

/// How new pins look (HLIB-067). Pins that exist, imported ones included, keep theirs.
#[derive(Debug, Clone, PartialEq)]
pub struct PinLook {
    prefix: String,
    single: String,
    connection: String,
    grouped: String,
    notch: String,
}

impl PinLook {
    pub fn of(s: &Settings) -> PinLook {
        PinLook {
            prefix: s.text(PIN_PREFIX_SETTING),
            single: s.text(PIN_COLOR_SETTING),
            connection: s.text(CONNECTION_PIN_COLOR_SETTING),
            grouped: s.text(GROUPED_PIN_COLOR_SETTING),
            notch: s.text(NOTCH_COLOR_SETTING),
        }
    }

    /// `changes` with the pins they insert named and coloured.
    pub fn dress(&self, mut changes: Vec<Change>) -> Vec<Change> {
        for c in &mut changes {
            let Change::Insert(o) = c else { continue };
            if o.class != pn::PIN_CLASS {
                continue;
            }
            let kind = pn::kind(o);
            let color = match kind {
                pn::PinKind::Single => &self.single,
                pn::PinKind::Connection => &self.connection,
                pn::PinKind::Grouped | pn::PinKind::RibbonGrouped => &self.grouped,
            };
            let mut set = |key, v: String| o.props.insert_raw(key, 0, Value::Text(v));
            set(pn::COLOR_KEY, color.clone());
            if kind == pn::PinKind::RibbonGrouped {
                set(pn::NOTCH_COLOR_KEY, self.notch.clone());
            }
            if kind == pn::PinKind::Single && !self.prefix.is_empty() {
                let name = format!("{}{}", self.prefix, o.text(pn::DESIGNATION_KEY));
                o.props
                    .insert_raw(pn::DESIGNATION_KEY, 0, Value::Text(name));
            }
        }
        changes
    }
}

/// The colour setting `path` holds; none while it is empty.
pub fn optional_color(s: &Settings, path: &str) -> Option<[u8; 3]> {
    crate::config_prefs::parse_colour(&s.text(path))
}

/// How new texts of a 2D window look (HLIB-068).
pub fn text2d(s: &Settings) -> crate::harness_table::TextStyle {
    let plain = crate::harness_table::TextStyle::default();
    crate::harness_table::TextStyle {
        font: s.int(FONT2D_SETTING),
        size: Some(s.dec(TEXT_SIZE2D_SETTING))
            .filter(|x| *x > 0.0)
            .unwrap_or(plain.size),
        ..plain
    }
}

/// The properties a new node of kind `kind` in a cable starts with (HLIB-072).
pub fn cable_node(s: &Settings, kind: crate::harness_cable::Node) -> Vec<(&'static str, Value)> {
    use crate::harness_cable::{self as hc, Node};
    let color = match kind {
        Node::Wire => WIRE_COLOR_SETTING,
        Node::Insulator => INSULATION_COLOR_SETTING,
        Node::Shield => SHIELD_COLOR_SETTING,
        Node::Twisted => {
            let f = s.dec(TWIST_FACTOR_SETTING).max(1.0);
            return vec![(hc::NODE_TWIST_KEY, Value::Dec(f))];
        }
        Node::StrengthMember => return Vec::new(),
    };
    new_color(s, color)
        .map(|v| (hc::NODE_COLOR_KEY, v))
        .into_iter()
        .collect()
}

/// The colour of `setting` for a new item; none where it is empty.
pub fn new_color(s: &Settings, setting: &str) -> Option<Value> {
    let c = s.text(setting);
    (!c.trim().is_empty()).then(|| Value::Text(c.trim().to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::SettingsRegistry;

    #[test]
    fn new_pins_and_drawings_take_their_look_from_the_settings() {
        let mut s = Settings::new(SettingsRegistry::standard());
        s.set(PIN_PREFIX_SETTING, Value::Text("P".into())).unwrap();
        s.set(PIN_COLOR_SETTING, Value::Text("#102030".into()))
            .unwrap();
        let mut o = crate::object::Object::new(pn::PIN_CLASS);
        let mut set = |k, v: &str| o.props.insert_raw(k, 0, Value::Text(v.into()));
        set(pn::PIN_KIND_KEY, pn::PinKind::Single.key());
        set(pn::DESIGNATION_KEY, "3");
        let moved = Change::set(o.id, pn::X_KEY, Value::Dec(1.0));
        let dressed = PinLook::of(&s).dress(vec![Change::Insert(o), moved.clone()]);
        let Change::Insert(o) = &dressed[0] else {
            panic!("{dressed:?}")
        };
        assert_eq!(o.text(pn::DESIGNATION_KEY), "P3");
        assert_eq!(o.text(pn::COLOR_KEY), "#102030");
        assert_eq!(dressed[1], moved, "a pin that exists keeps its look");

        assert_eq!(optional_color(&s, CABLE_DRAWING_SETTING), None);
        s.set(CABLE_DRAWING_SETTING, Value::Text("#ffffe0".into()))
            .unwrap();
        assert_eq!(
            optional_color(&s, CABLE_DRAWING_SETTING),
            Some([255, 255, 224])
        );
        assert_eq!(optional_color(&s, NAILBOARD_SETTING), None);
    }

    #[test]
    fn names_are_put_together_as_the_user_wants() {
        // HDOC-061; what is stored keeps the usual separators.
        use crate::harness_library::ItemType;
        let mut o = crate::object::Object::new(pn::PIN_CLASS);
        for (k, v) in [
            (pn::TERMINAL_KEY, "4"),
            (pn::CP_KEY, "2"),
            (pn::LEVEL_KEY, "1"),
        ] {
            o.props.insert_raw(k, 0, Value::Text(v.into()));
        }
        let mut s = Settings::new(SettingsRegistry::standard());
        use_naming(&s);
        assert_eq!(naming(), Naming::default(), "the settings' defaults");
        assert_eq!(pn::full_name(ItemType::Terminal, &o), "4:2 - 1");
        for (k, v) in [
            (PIN_SEPARATOR_SETTING, "/"),
            (POINT_SEPARATOR_SETTING, "."),
            (LEVEL_SEPARATOR_SETTING, "^"),
            (VALUES_SEPARATOR_SETTING, "; "),
        ] {
            s.set(k, Value::Text(v.into())).unwrap();
        }
        use_naming(&s);
        assert_eq!(pn::full_name(ItemType::Terminal, &o), "4.2^1");
        assert_eq!(device_pin("X1", "2"), "X1/2");
        assert_eq!(list(&["a", "b"]), "a; b");
        let stored = pn::full_name_by(ItemType::Terminal, &o, &Naming::default());
        assert_eq!(stored, "4:2 - 1");
    }
}
