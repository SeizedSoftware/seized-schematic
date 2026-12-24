//! What a project prefers in its harness documents (spec HDOC-069, HDOC-070, HDOC-071,
//! HDOC-072): the settings, declared here, and the values the windows and drawings ask for.

use crate::format::{Choice as _, LineType};
use crate::harness_reports::ReportType;
use crate::harness_tags as ht;
use crate::object::{Document, Object};
use crate::settings::{Layer, SettingDef, SettingType, Settings};
use crate::value::{DisplayFormat, Value};

/// The electrical classes offered where a class is typed, separated by semicolons.
pub const CLASSES_SETTING: &str = "project.harness.electrical_classes";
/// Which paths show their length in the 3D view ([`ANNOTATED`]), and how it is written.
pub const ANNOTATED_SETTING: &str = "project.harness.length_annotation.shown";
pub const ANNOTATED: [&str; 3] = ["fixed lengths", "all", "none"];
pub const ANNOTATION_FONT_SETTING: &str = "project.harness.length_annotation.font";
pub const ANNOTATION_SIZE_SETTING: &str = "project.harness.length_annotation.size";
pub const ANNOTATION_COLOR_SETTING: &str = "project.harness.length_annotation.color";
/// What new fixed lengths tolerate where the document says nothing.
pub const RELATIVE_SETTING: &str = "project.harness.length_tolerance.relative";
pub const ABSOLUTE_SETTING: &str = "project.harness.length_tolerance.absolute";
/// What each kind of rapid prototype starts with (JSON of the prototype panel's drafts).
pub const PROTOTYPES_SETTING: &str = "project.harness.prototypes";

/// How a workdesk's active dimensions are written.
pub const DIMENSION_FONT_SETTING: &str = "project.harness.workdesk.dimension_font";
pub const DIMENSION_SIZE_SETTING: &str = "project.harness.workdesk.dimension_size";
pub const DIMENSION_COLOR_SETTING: &str = "project.harness.workdesk.dimension_color";
/// The workdesk's global grid.
pub const GRID_SHOW_SETTING: &str = "project.harness.workdesk.grid_show";
/// Whether points on a workdesk land on it.
pub const GRID_SNAP_SETTING: &str = "project.harness.workdesk.grid_snap";
/// A template of the project keeps the free properties of its parts (HDOC-068).
pub const TEMPLATE_FREE_SETTING: &str = "project.harness.template_free_properties";
pub const GRID_COLOR_SETTING: &str = "project.harness.workdesk.grid_color";
pub const GRID_LINE_COLOR_SETTING: &str = "project.harness.workdesk.grid_line_color";
/// The radial grid shown while polar coordinates are typed.
pub const RADIAL_COLOR_SETTING: &str = "project.harness.workdesk.radial_color";
pub const RADIAL_LINE_COLOR_SETTING: &str = "project.harness.workdesk.radial_line_color";
pub const RADIAL_SEGMENTS_SETTING: &str = "project.harness.workdesk.radial_segments";
pub const RADIAL_STEPPING_SETTING: &str = "project.harness.workdesk.radial_stepping";
pub const STEPPINGS: [&str; 2] = ["fixed distance", "relative to the initial distance"];
pub const RADIAL_DISTANCE_SETTING: &str = "project.harness.workdesk.radial_distance";
pub const RADIAL_CIRCLES_SETTING: &str = "project.harness.workdesk.radial_circles";

/// The cell of the global grid of new 2D documents (mm).
pub const GRID_SETTING: &str = "project.harness.drawing.grid";
/// The font slot of texts typed on 2D documents.
pub const FONT_SETTING: &str = "project.harness.drawing.font";
/// The look of dimensions the user draws on 2D documents; empty or 0: as the display
/// configuration says.
pub const DIM_COLOR_SETTING: &str = "project.harness.drawing.dimension_color";
pub const DIM_FONT_SETTING: &str = "project.harness.drawing.dimension_font";
pub const DIM_LINE_SETTING: &str = "project.harness.drawing.dimension_line";
pub const DIM_LINES: [&str; 7] = [
    "as the display configuration",
    "Solid",
    "Dashed",
    "Dotted",
    "Dash dot",
    "Dash dot dot",
    "Long dash",
];
pub const DIM_THICKNESS_SETTING: &str = "project.harness.drawing.dimension_thickness";
/// A nailboard's local grids where the nailboard has no values of its own.
pub const ROTATION_STEP_SETTING: &str = "project.harness.nailboard.rotation_step";
/// The gap grid's circles, percent of the segment's length apart; 0: the distance.
pub const GAP_PERCENT_SETTING: &str = "project.harness.nailboard.gap_percent";
pub const GAP_ANGLE_SETTING: &str = "project.harness.nailboard.gap_angle";

/// The property tag schemes of the integration hub (JSON) and the one shown at first.
pub const SCHEMES_SETTING: &str = "project.harness.hub.tag_schemes";
pub const DEFAULT_SCHEME_SETTING: &str = "project.harness.hub.default_tag_scheme";
/// Pins no connection ends on come along from the source.
pub const UNCONNECTED_PINS_SETTING: &str = "project.harness.hub.unconnected_pins";
/// Of a function's pins, the hub lists those with something on them.
pub const ACCESSORY_PINS_SETTING: &str = "project.harness.hub.accessory_pins";
/// Cable ends go on a part's grouped pin.
pub const GROUPED_PIN_SETTING: &str = "project.harness.hub.grouped_pin";

/// The kinds of documents whose trees have name templates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tree {
    Workspace,
    Workdesk,
    Nailboard,
    CableDrawing,
}

impl Tree {
    /// The tree of document `o`.
    pub fn of(o: &Object) -> Option<Tree> {
        use crate::harness_project::DocKind;
        match crate::harness_project::kind(o)? {
            DocKind::Workspace => Some(Tree::Workspace),
            DocKind::Workdesk => Some(Tree::Workdesk),
            DocKind::Nailboard => Some(Tree::Nailboard),
            DocKind::CableDrawing => Some(Tree::CableDrawing),
            _ => None,
        }
    }

    /// The settings of its placed objects' and its paths' names.
    fn settings(self) -> [&'static str; 2] {
        match self {
            Tree::Workspace => [
                "project.harness.tree_names.workspace_objects",
                "project.harness.tree_names.workspace_paths",
            ],
            Tree::Workdesk => [
                "project.harness.tree_names.workdesk_objects",
                "project.harness.tree_names.workdesk_paths",
            ],
            Tree::Nailboard => [
                "project.harness.tree_names.nailboard_objects",
                "project.harness.tree_names.nailboard_paths",
            ],
            Tree::CableDrawing => [
                "project.harness.tree_names.cable_drawing_objects",
                "project.harness.tree_names.cable_drawing_paths",
            ],
        }
    }
}

/// How the rows of a document's tree are named (HDOC-070, HDOC-072).
pub struct TreeNames<'d> {
    doc: &'d Document,
    document: &'d Object,
    objects: Option<ht::Template>,
    paths: Option<ht::Template>,
    format: DisplayFormat,
}

impl<'d> TreeNames<'d> {
    pub fn new(
        doc: &'d Document,
        document: &'d Object,
        settings: &Settings,
        format: DisplayFormat,
    ) -> TreeNames<'d> {
        let read = |k: usize| {
            Tree::of(document).and_then(|t| ht::Template::parse(&settings.text(t.settings()[k])))
        };
        TreeNames {
            doc,
            document,
            objects: read(0),
            paths: read(1),
            format,
        }
    }

    /// The name object `o` has in the tree: what its template gives, else its own.
    pub fn of(&self, o: &Object) -> String {
        use crate::harness_doc as hd;
        let own = || o.text(hd::NAME_KEY).to_string();
        let (template, part) = if o.class == hd::PLACEMENT_CLASS {
            (&self.objects, (hd::PART_KEY, hd::VARIANT_KEY))
        } else if o.class == hd::PATH_CLASS {
            use crate::harness_paths as hpa;
            (&self.paths, (hpa::PART_KEY, hpa::VARIANT_KEY))
        } else {
            return own();
        };
        let Some(t) = template else { return own() };
        let part = crate::part_reference::stored(self.doc, o.text(part.0), o.text(part.1));
        let env = crate::harness_drawing::formula_env(
            self.doc,
            self.document,
            Some(o),
            part,
            &self.format,
        );
        Some(t.text(&env))
            .filter(|t| !t.trim().is_empty())
            .unwrap_or_else(own)
    }
}

/// What 2D or 3D document `o`, just made, takes from the settings (HDOC-069, HDOC-070,
/// HDOC-072): later changes of the settings leave it as it is. A workdesk's radial grid has
/// the user's rays and distance (HLIB-067) until the project says otherwise.
pub fn fill_new(s: &Settings, o: &mut Object) {
    use crate::harness_board_layers as bl;
    use crate::harness_fixed_length as fl;
    use crate::harness_workdesk as wd;
    let tree = Tree::of(o);
    let mut set = |key: &'static str, v: Value| {
        o.props.insert_raw(key, 0, v);
    };
    let changed = |path: &str| s.stored(path, 0);
    let mut set_changed = |key: &'static str, path: &str| {
        if changed(path) {
            set(key, Value::Dec(s.dec(path)));
        }
    };
    match tree {
        Some(Tree::Workspace | Tree::Workdesk) => {
            set_changed(fl::RELATIVE_KEY, RELATIVE_SETTING);
            set_changed(fl::ABSOLUTE_KEY, ABSOLUTE_SETTING);
        }
        Some(Tree::Nailboard) => {
            set_changed(bl::ROTATION_STEP_KEY, ROTATION_STEP_SETTING);
            set_changed(bl::GAP_PERCENT_KEY, GAP_PERCENT_SETTING);
            set_changed(bl::GAP_ANGLE_KEY, GAP_ANGLE_SETTING);
        }
        _ => {}
    }
    if tree != Some(Tree::Workdesk) {
        return;
    }
    let rays = if changed(RADIAL_SEGMENTS_SETTING) {
        s.int(RADIAL_SEGMENTS_SETTING)
    } else {
        s.int(wd::RAYS_SETTING)
    };
    set(wd::RADIAL_SEGMENTS_KEY, Value::Int(rays));
    let relative = s.text(RADIAL_STEPPING_SETTING) == STEPPINGS[1];
    let circles = if relative {
        set(
            wd::RADIAL_STEPPING_KEY,
            Value::Text(wd::STEP_RELATIVE.into()),
        );
        s.int(RADIAL_CIRCLES_SETTING) as f64
    } else if changed(RADIAL_DISTANCE_SETTING) {
        s.dec(RADIAL_DISTANCE_SETTING)
    } else {
        s.dec(crate::harness_prefs::CIRCLES_SETTING)
    };
    set(wd::RADIAL_CIRCLES_KEY, Value::Dec(circles));
}

/// The electrical classes the project offers (HDOC-069).
pub fn electrical_classes(s: &Settings) -> Vec<String> {
    s.text(CLASSES_SETTING)
        .split(';')
        .map(str::trim)
        .filter(|c| !c.is_empty())
        .map(str::to_string)
        .collect()
}

/// The look the project gives the dimensions a user draws on 2D documents (HDOC-072).
pub fn dimension_look(s: &Settings) -> Vec<(&'static str, Value)> {
    let mut out = Vec::new();
    if let Some(c) = crate::harness_drawing::page_color(&s.text(DIM_COLOR_SETTING)) {
        out.push((crate::format::COLOR_KEY, Value::Int(c)));
    }
    if s.int(DIM_FONT_SETTING) > 0 {
        out.push((crate::text::FONT_KEY, Value::Int(s.int(DIM_FONT_SETTING))));
    }
    let line = s.text(DIM_LINE_SETTING);
    if let Some(t) = LineType::ALL.iter().find(|t| t.name() == line) {
        out.push((crate::format::LINE_TYPE_KEY, Value::Int(t.code())));
    }
    if s.dec(DIM_THICKNESS_SETTING) > 0.0 {
        out.push((
            crate::graphics::LINE_THICKNESS_KEY,
            Value::Coord(s.dec(DIM_THICKNESS_SETTING)),
        ));
    }
    out
}

/// The setting of report type `t`'s own style sheet.
pub fn style_sheet_setting(t: ReportType) -> &'static str {
    STYLE_SHEETS
        .iter()
        .find(|(r, ..)| *r == t)
        .expect("every type has one")
        .1
}

macro_rules! sheets {
    ($($t:ident $k:literal $l:literal;)*) => {
        const STYLE_SHEETS: [(ReportType, &str, &str); 11] = [
            $((ReportType::$t, concat!("project.harness.report_style_sheet.", $k), $l)),*
        ];
    };
}

sheets! {
    Accessory "accessory" "Accessory: style sheet";
    AssemblyDevice "assembly_device" "Assembly/device: style sheet";
    BomAggregated "bom_aggregated" "BOM aggregated: style sheet";
    BomSingleLine "bom_single_line" "BOM single-line: style sheet";
    Cable "cable" "Cable: style sheet";
    CableUnits "cable_units" "Cable units: style sheet";
    ConnectableObject "connectable_object" "Connectable object: style sheet";
    SpecialComponents "special_components" "Special components: style sheet";
    SurfaceProtection "surface_protection" "Surface protection: style sheet";
    WireHarnesses "wire_harnesses" "Wire harnesses: style sheet";
    WireList "wire_list" "Wire list: style sheet";
}

/// Whether setting `path` says something as the others stand: a workdesk's circles are a
/// distance apart or a number, not both (HDOC-070 AC).
pub fn applies(s: &Settings, path: &str) -> bool {
    let relative = s.text(RADIAL_STEPPING_SETTING) == STEPPINGS[1];
    match path {
        RADIAL_DISTANCE_SETTING => !relative,
        RADIAL_CIRCLES_SETTING => relative,
        _ => true,
    }
}

pub fn defs() -> Vec<SettingDef> {
    use SettingType::*;
    let def = |path, page, kind, default, label, description| SettingDef {
        path,
        layer: Layer::Project,
        kind,
        default,
        label,
        description,
        page,
        indexed: false,
    };
    let t = |s: &str| Value::Text(s.into());
    const SPACE: &str = "Harness projects/3D documents";
    const DESK: &str = "Harness projects/Workdesk";
    const NAMES: &str = "Harness projects/Names in trees";
    const DRAWING: &str = "Harness projects/2D documents";
    const BOARD: &str = "Harness projects/Nailboard";
    const HUB: &str = "Harness projects/Integration hub";
    const REPORTS: &str = "Harness projects/Reports";
    const TEMPLATE: &str = "Put together from properties, free properties and texts; without a template, or where it gives nothing, the object's name (HDOC-070, HDOC-072)";
    let mut out = vec![
        def(
            CLASSES_SETTING,
            SPACE,
            Text,
            t(""),
            "Electrical classes",
            "Offered where a path's classes or an organizer's routing filter are chosen, separated by semicolons (HDOC-069)",
        ),
        def(
            RELATIVE_SETTING,
            SPACE,
            Dec,
            Value::Dec(crate::harness_fixed_length::DEFAULT_RELATIVE),
            "Relative tolerance of fixed lengths (%)",
            "For new 3D documents; the larger of the two tolerances holds (HDOC-069)",
        ),
        def(
            ABSOLUTE_SETTING,
            SPACE,
            Dec,
            Value::Dec(crate::harness_fixed_length::DEFAULT_ABSOLUTE),
            "Absolute tolerance of fixed lengths (mm)",
            "For new 3D documents; the larger of the two tolerances holds (HDOC-069)",
        ),
        def(
            crate::harness_fixed_length::SNAP_SETTING,
            SPACE,
            Bool,
            Value::Bool(true),
            "Snap to fixed lengths",
            "For lengths fixed from now on: what is dragged stops where the length is exactly the required one",
        ),
        def(
            crate::harness_fixed_length::ANNOTATION_SETTING,
            SPACE,
            Bool,
            Value::Bool(true),
            "Show fixed lengths while dragging",
            "The length and the required length of every fixed length that the motion changes",
        ),
        def(
            ANNOTATED_SETTING,
            SPACE,
            Choice(&ANNOTATED),
            t(ANNOTATED[0]),
            "Lengths in the 3D view",
            "Which paths have their length written beside them; a fixed length also shows what is required (HDOC-069)",
        ),
        def(
            ANNOTATION_FONT_SETTING,
            SPACE,
            Font,
            t(""),
            "Font of the lengths",
            "Empty: the program's own font (HDOC-069)",
        ),
        def(
            ANNOTATION_SIZE_SETTING,
            SPACE,
            Int { min: 6, max: 72 },
            Value::Int(13),
            "Text size of the lengths",
            "In points of the screen (HDOC-069)",
        ),
        def(
            ANNOTATION_COLOR_SETTING,
            SPACE,
            Color,
            t("#1f4e9c"),
            "Color of the lengths",
            "The text of the lengths written beside paths (HDOC-069)",
        ),
        // Edited in the Rapid prototypes section, which saves its values here.
        def(
            PROTOTYPES_SETTING,
            "",
            Text,
            t(""),
            "Rapid prototype defaults",
            "What each kind of rapid prototype starts with (HDOC-069)",
        ),
        def(
            DIMENSION_FONT_SETTING,
            DESK,
            Font,
            t(""),
            "Font of active dimensions",
            "Empty: the program's own font (HDOC-070)",
        ),
        def(
            DIMENSION_SIZE_SETTING,
            DESK,
            Int { min: 6, max: 72 },
            Value::Int(13),
            "Text size of active dimensions",
            "In points of the screen (HDOC-070)",
        ),
        def(
            DIMENSION_COLOR_SETTING,
            DESK,
            Color,
            t("#a03c00"),
            "Color of active dimensions",
            "The lines and values of the selected path's dimensions (HDOC-070)",
        ),
        def(
            TEMPLATE_FREE_SETTING,
            "Harness projects",
            Bool,
            Value::Bool(false),
            "Free properties in project templates",
            "Save as template keeps the free properties of the project's parts (HDOC-068)",
        ),
        def(
            GRID_SHOW_SETTING,
            DESK,
            Bool,
            Value::Bool(true),
            "Show the global grid",
            "Under the paths of every workdesk (HDOC-070)",
        ),
        def(
            GRID_SNAP_SETTING,
            DESK,
            Bool,
            Value::Bool(true),
            "Snap to the global grid",
            "Points on every workdesk land on the grid (HPRJ-005)",
        ),
        def(
            GRID_COLOR_SETTING,
            DESK,
            OptionalColor,
            t(""),
            "Background of the global grid",
            "As #rrggbb; empty: none; a workdesk can have its own (HDOC-070)",
        ),
        def(
            GRID_LINE_COLOR_SETTING,
            DESK,
            Color,
            t("#4a5668"),
            "Line color of the global grid",
            "Where a workdesk has none of its own (HDOC-070)",
        ),
        def(
            RADIAL_COLOR_SETTING,
            DESK,
            OptionalColor,
            t(""),
            "Background of the radial grid",
            "As #rrggbb; empty: none; a workdesk can have its own (HDOC-070)",
        ),
        def(
            RADIAL_LINE_COLOR_SETTING,
            DESK,
            Color,
            t("#5a82be"),
            "Line color of the radial grid",
            "Where a workdesk has none of its own (HDOC-070)",
        ),
        def(
            RADIAL_SEGMENTS_SETTING,
            DESK,
            Int { min: 1, max: 360 },
            Value::Int(crate::harness_workdesk::DEFAULT_SEGMENTS),
            "Segments of the radial grid",
            "For new workdesks of this project; until it is changed here, the rays of the user settings count (HDOC-070)",
        ),
        def(
            RADIAL_STEPPING_SETTING,
            DESK,
            Choice(&STEPPINGS),
            t(STEPPINGS[0]),
            "Stepping of the radial grid",
            "Circles a fixed distance apart, or as many across the path drawn so far; for new workdesks (HDOC-070)",
        ),
        def(
            RADIAL_DISTANCE_SETTING,
            DESK,
            Dec,
            Value::Dec(crate::harness_workdesk::DEFAULT_CIRCLES),
            "Distance of the circles (mm)",
            "For new workdesks of this project; until it is changed here, the user settings count (HDOC-070)",
        ),
        def(
            RADIAL_CIRCLES_SETTING,
            DESK,
            Int { min: 1, max: 1000 },
            Value::Int(10),
            "Number of circles",
            "Across the path drawn so far; for new workdesks (HDOC-070)",
        ),
        def(
            GRID_SETTING,
            DRAWING,
            Dec,
            Value::Dec(crate::page::PageType::Graphics.default_grid_mm()),
            "Global grid (mm)",
            "The cells of the grid of new nailboards and cable drawings (HDOC-072)",
        ),
        def(
            FONT_SETTING,
            DRAWING,
            Int { min: 1, max: 10 },
            Value::Int(1),
            "Font of texts",
            "The font slot of texts typed on nailboards and cable drawings (HDOC-072)",
        ),
        def(
            DIM_COLOR_SETTING,
            DRAWING,
            OptionalColor,
            t(""),
            "Color of dimensions",
            "Of the dimensions drawn by hand, as #rrggbb; empty: as the display configuration says (HDOC-072)",
        ),
        def(
            DIM_FONT_SETTING,
            DRAWING,
            Int { min: 0, max: 10 },
            Value::Int(0),
            "Font of dimensions",
            "The font slot of the dimensions drawn by hand; 0: as the display configuration says (HDOC-072)",
        ),
        def(
            DIM_LINE_SETTING,
            DRAWING,
            Choice(&DIM_LINES),
            t(DIM_LINES[0]),
            "Line type of dimensions",
            "Of the dimensions drawn by hand (HDOC-072)",
        ),
        def(
            DIM_THICKNESS_SETTING,
            DRAWING,
            Dec,
            Value::Dec(0.0),
            "Line thickness of dimensions (mm)",
            "Of the dimensions drawn by hand; 0: as the display configuration says (HDOC-072)",
        ),
        def(
            ROTATION_STEP_SETTING,
            BOARD,
            Dec,
            Value::Dec(crate::harness_board_layers::ROTATION_STEP),
            "Angle of the rotation grid (°)",
            "What a moved segment turns by, on new nailboards (HDOC-072)",
        ),
        def(
            GAP_PERCENT_SETTING,
            BOARD,
            Dec,
            Value::Dec(0.0),
            "Distance of the gap grid's circles (%)",
            "Of the segment's length, on new nailboards: 10 gives ten steps; 0: the distance in mm (HDOC-072)",
        ),
        def(
            GAP_ANGLE_SETTING,
            BOARD,
            Dec,
            Value::Dec(0.0),
            "Angle of the gap grid's segments (°)",
            "Between the rays of the grid shown while a segment of a new nailboard is shrunk; 0: no rays (HDOC-072)",
        ),
        def(
            UNCONNECTED_PINS_SETTING,
            HUB,
            Bool,
            Value::Bool(true),
            "Take over unconnected pins",
            "Pins no connection ends on come along from the electrical project, from the next update on (HDOC-071)",
        ),
        def(
            ACCESSORY_PINS_SETTING,
            HUB,
            Bool,
            Value::Bool(true),
            "Show only pins with accessories",
            "Below the functions of the hub; off: all their pins (HDOC-071)",
        ),
        def(
            GROUPED_PIN_SETTING,
            HUB,
            Bool,
            Value::Bool(true),
            "Prefer the grouped pin for cable ends",
            "A cable drawn to a part with a grouped pin is offered that pin first (HDOC-071)",
        ),
        // Edited in the hub's additional settings.
        def(
            SCHEMES_SETTING,
            "",
            Text,
            t(""),
            "Property tag schemes",
            "What the integration hub shows beside its items (HDOC-071)",
        ),
        def(
            DEFAULT_SCHEME_SETTING,
            "",
            Text,
            t(""),
            "Default property tag scheme",
            "The scheme the hub shows until another is chosen (HDOC-071)",
        ),
    ];
    for (tree, labels) in [
        (
            Tree::Workspace,
            ["Workspace: placed objects", "Workspace: paths"],
        ),
        (
            Tree::Workdesk,
            ["Workdesk: placed objects", "Workdesk: paths"],
        ),
        (
            Tree::Nailboard,
            ["Nailboard: placed objects", "Nailboard: paths"],
        ),
        (
            Tree::CableDrawing,
            ["Cable drawing: placed objects", "Cable drawing: paths"],
        ),
    ] {
        for (k, label) in labels.into_iter().enumerate() {
            out.push(def(
                tree.settings()[k],
                NAMES,
                Template { paths: k == 1 },
                t(""),
                label,
                TEMPLATE,
            ));
        }
    }
    for (_, path, label) in STYLE_SHEETS {
        out.push(def(
            path,
            REPORTS,
            Path,
            t(""),
            label,
            "An XSLT file copied beside the XML exports of this type in place of the delivered one; empty: the delivered one (HDOC-072)",
        ));
    }
    out
}
