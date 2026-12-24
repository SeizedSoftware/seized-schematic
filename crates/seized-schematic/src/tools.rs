//! Commands of the graphical editor (T2.4, T2.7, T2.12; spec GED-001, GED-005, GED-024,
//! GED-029, GED-033).
//!
//! One command is active at a time, and stays with its steps while the view is zoomed or
//! panned (GED-001). Drawing commands repeat until cancelled (Esc or "Cancel action"); edit
//! commands act once on the selected elements and end.

use seized_core::object::ObjectId;
use seized_core::value::Value;
use seized_geom::{Point, Rect, Shape, Transform};

use crate::state::AppState;

/// While pasting, X or Y keeps the copy level with the original (GED-024).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Align {
    #[default]
    Free,
    /// Same height as the original: moves along x only.
    Horizontal,
    /// Same x as the original: moves along y only.
    Vertical,
}

impl Align {
    fn offset(self, d: Point) -> Point {
        match self {
            Align::Free => d,
            Align::Horizontal => Point { y: 0.0, ..d },
            Align::Vertical => Point { x: 0.0, ..d },
        }
    }
}

/// What a definition line drawn across connections is (CAB-003, CAB-005).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineKind {
    Cable,
    Shield,
    /// RTE-010: the connections it crosses become phase busbar connections.
    PhaseBusbar,
}

/// The active command.
#[derive(Debug, Clone, PartialEq, Default)]
pub enum Tool {
    /// No command: pointing and selecting.
    #[default]
    Idle,
    /// Lines: start point, end point; repeats (GED-033).
    Line { start: Option<Point> },
    /// A cable definition line or shield (CAB-003, CAB-005): start point, end point; of an
    /// unplaced cable when `existing` (CAB-001).
    CableLine {
        kind: LineKind,
        start: Option<Point>,
        existing: Option<ObjectId>,
    },
    /// Polylines, or polygons when `closed`: points until Space or "Complete polyline".
    Polyline { points: Vec<Point>, closed: bool },
    /// Rectangles from two corners, or from the centre and a corner.
    Rectangle {
        first: Option<Point>,
        from_center: bool,
    },
    /// Move the selection from a base point to a target (GED-024).
    Move { base: Option<Point> },
    /// Rotate the selection about a pivot towards the picked direction (GED-029).
    Rotate { pivot: Option<Point> },
    /// Mirror the selection about the axis through two points (GED-029).
    Mirror { first: Option<Point> },
    /// Scale the selection about an origin; the factor is asked in a dialog (GED-029).
    Scale,
    /// Duplicate the selection: base point, first copy; the count is asked (GED-024).
    Duplicate { base: Option<Point> },
    /// Stretch: a window over element points, then base and target (GED-029).
    Stretch {
        corner: Option<Point>,
        window: Option<Rect>,
        base: Option<Point>,
    },
    /// Paste: the clipboard follows the cursor from `anchor`, its place on the original page.
    Place { anchor: Point, align: Align },
    /// Base point shift: the picked point becomes the origin of relative coordinates (GED-017).
    BasePoint,
    /// Embedded reports (RPT-017), one after the other: the picked point becomes the first
    /// one's form's top left on the page. `outline` is what that form looks like about it.
    PlaceReport {
        reports: Vec<crate::reports_ui::NewReport>,
        outline: Vec<Shape>,
    },
    /// The 2D drawing of library part `part` of the project (HPRT-038, HDOC-029): the picked
    /// point becomes its lower left corner, bound to control point `bound` when given.
    PlaceDrawing {
        part: ObjectId,
        bound: Option<ObjectId>,
        outline: Vec<Shape>,
    },
    /// Highlight area by keyboard (GED-023): Enter sets a corner, Enter ends.
    SelectArea { first: Option<Point> },
    /// Window zoom (GED-008): two corners; the command it interrupted resumes (GED-001).
    ZoomWindow { first: Option<Point> },
    /// Circles, arcs, sectors, ellipses and splines (GED-034, GED-036).
    Curve(crate::curves::Curve),
    /// A new polyline corner at a segment's midpoint (Enter on it; GED-033): it follows the
    /// cursor and the next pick places it.
    InsertCorner {
        element: ObjectId,
        index: usize,
        at: Point,
    },
    /// A text from the text dialog, placed with a click (GED-041).
    PlaceText { props: Vec<(&'static str, Value)> },
    /// A text comment placed with each click until cancelled (PRJ-070), or the unplaced
    /// comments `existing`, one a click (PRJ-071).
    PlaceComment {
        text: seized_core::value::MlText,
        existing: Vec<ObjectId>,
    },
    /// A symbol of the project's libraries, placed with each click until cancelled; Tab
    /// turns it (DEV-022, DEV-025).
    PlaceSymbol {
        library: String,
        number: u32,
        variant: seized_core::symbol::VariantName,
        /// Screen points the mouse moved with Ctrl held since the last variant change.
        ctrl_travel: f32,
        /// Where the first symbol went: a guide line from there helps align a row (DEV-022).
        first: Option<Point>,
        /// Unplaced functions the clicks place, in order (FUN-029); none places new ones.
        /// The command ends with the last.
        existing: Vec<ObjectId>,
    },
    /// A connection symbol of the special library, placed with each click until cancelled
    /// (CON-007, ADR-0042); Ctrl and mouse movement page its variants.
    PlaceConnectionSymbol {
        choice: seized_core::connection_symbol::Placement,
        ctrl_travel: f32,
    },
    /// Break points on the autoconnect lines clicked, until cancelled (CON-008).
    InterruptConnection,
    /// Connection definition points on the autoconnect lines clicked, or on every line a
    /// press-drag crosses, until cancelled (CON-027, ADR-0043); `variant` none takes the
    /// one matching each line (CON-044).
    PlaceDefinitionPoint {
        variant: Option<seized_core::symbol::VariantName>,
    },
    /// Potential definition points on lines (a drag places one per line crossed) or potential
    /// connection points, one per click (CON-049).
    PlacePotentialPoint {
        connection_point: bool,
        variant: seized_core::symbol::VariantName,
        ctrl_travel: f32,
        /// The potential data the points get: Place in the navigator (CON-051); empty from
        /// the insert commands, which open the properties instead.
        data: Vec<(String, seized_core::value::Value)>,
    },
    /// Potential, signal or net tracking: a click picks the connection whose potential or signal
    /// is highlighted (CON-050).
    Track(crate::potential_ui::Tracked),
    /// Net definition points on lines, one per click (CON-047, ADR-0112).
    PlaceNetPoint,
    /// Function `function` placed functionally, one per click (GED-089, ADR-0116).
    PlaceFunctional {
        function: ObjectId,
        graphic: Option<crate::sequence_ui::FunctionalGraphic>,
    },
    /// GRAFCET elements and branches, one per click (GED-089): a click below an element
    /// hangs the new one under it; Tab steps through the variants.
    PlaceGrafcet(crate::sequence_ui::GrafcetPlace),
    /// The signs of a functional diagram's process, one per click (GED-089); Tab steps
    /// through the variants.
    PlaceSign {
        sign: seized_core::sequence::Sign,
        variant: usize,
    },
    /// Piping definition points on lines, one per click (PRE-046, ADR-0114): for piping
    /// planning object `object` when given, or as another point `object` of its piping.
    PlacePipingPoint { object: Option<ObjectId> },
    /// Route editing of the piping of definition point `pdp` (PRE-047): a click on a line
    /// takes it out of the piping, or back in.
    EditPipingRoute { pdp: ObjectId },
    /// A piping hidden between two points of a line (PRE-051), until cancelled.
    InterruptPiping { first: Option<Point> },
    /// A piping (`cable` false) or cable planning object drawn as an open polyline from
    /// one segment box to another (PRE-009); a click inside another box ends it.
    ConnectionObjectLine {
        cable: bool,
        points: Vec<Point>,
        /// The connection planning object placed, none for a new one.
        existing: Option<ObjectId>,
    },
    /// Interruption points, one per click until cancelled (CON-017); Ctrl and mouse
    /// movement turn them.
    PlaceInterruptionPoint {
        /// Its symbol in the special library.
        number: u32,
        variant: seized_core::symbol::VariantName,
        ctrl_travel: f32,
        /// The name the points get: Place in the navigator (CON-020); empty from the
        /// insert command, which opens the properties instead.
        name: Vec<(seized_core::identifier::Block, String)>,
    },
    /// Bundle connection points, one per click until cancelled (FLU-007); Ctrl and mouse
    /// movement turn them.
    PlaceBundlePoint {
        number: u32,
        variant: seized_core::symbol::VariantName,
        ctrl_travel: f32,
    },
    /// Connections placed from the connections navigator, one per click on a line, in
    /// order; the command ends with the last (CON-035).
    PlaceConnections { queue: Vec<ObjectId> },
    /// Diagonal connections: a start point, then an end point; repeats (CON-011).
    PlaceDiagonal {
        variant: seized_core::symbol::VariantName,
        first: Option<Point>,
        ctrl_travel: f32,
    },
    /// Dock a text to a main text: the text, then the main text (GED-031).
    DockText { text: Option<ObjectId> },
    /// Assign functions to components, one per click, in order (FUN-016); ends with the
    /// last.
    AssignFunction { queue: Vec<ObjectId> },
    /// Add a part (number, variant) to the devices of the components clicked (FUN-016 from
    /// the device list, FUN-027: a part dropped with Ctrl+Shift).
    AssignPart { part: (String, String) },
    /// Assign a segment, a template or a PLC address to the component clicked (PRE-021), in
    /// order; ends with the last of [`AppState::assigning`].
    AssignSegment,
    /// Parts placed on a mounting panel one per click, in queue order (GED-076, GED-077);
    /// with `rail`, along that rail element, which the first click picks when none is
    /// chosen yet (GED-078).
    PlacePart {
        queue: Vec<crate::panel_layout_ui::Pending>,
        rail: Option<Option<ObjectId>>,
    },
    /// Routing points, one per click until cancelled (CAB-053); structure ones with
    /// `structure`.
    RoutingPoint { structure: bool },
    /// A routing path through the points clicked (CAB-053): it starts and ends on an end
    /// object; clicking one after the start ends it, as does Space.
    RoutingPath {
        points: Vec<Point>,
        /// The unplaced path drawn, instead of a new one (CAB-058).
        existing: Option<ObjectId>,
    },
    /// Partial routing paths on routing points, running up or down (CAB-047).
    PartialPath { up: bool },
    /// The topology functions of the functions queued, or the unplaced topology functions
    /// and routing points queued themselves, one per click (CAB-044, CAB-063).
    TopologyFunction { queue: Vec<ObjectId> },
    /// A device, PLC or structure box, drawn as a rectangle from two corners (EDT-024,
    /// EDT-029, PLC-011); its properties follow. With `existing`, that unplaced box is
    /// placed instead of a new one (PLC-012).
    PlaceBox {
        kind: BoxKind,
        first: Option<Point>,
        existing: Option<ObjectId>,
    },
    /// Connection points of the symbol being edited, one per click, numbered on; Tab turns
    /// the direction counter-clockwise (MD-020, ADR-0027).
    SymbolPoint {
        direction: seized_core::symbol::Direction,
    },
    /// A placed property of the symbol being edited, one per click (MD-021): `property` of
    /// the future component, `slot` its index (a connection point's number) or 0.
    SymbolProperty { property: String, slot: u16 },
    /// An element of the form being edited, one per click until cancelled (MD-036, MD-037,
    /// MD-040, ADR-0075): a placeholder text, special text or next-form insertion point.
    FormElement(Box<crate::form_editor::FormItem>),
    /// A dynamic area of the form being edited (MD-039): two corners.
    FormArea {
        kind: seized_core::form::AreaKind,
        first: Option<Point>,
    },
    /// Cut off the clicked section of an element; repeats (GED-015).
    CutOff,
    /// Change length (GED-015): the end of a line or arc, then where it goes; repeats.
    ChangeLength {
        target: Option<(ObjectId, seized_geom::End)>,
    },
    /// Fillet or chamfer corners (GED-015): a corner, then the size by the mouse's distance
    /// (or the input box); the size stays for the next corners until the command ends.
    Round {
        fillet: bool,
        size: Option<f64>,
        corner: Option<Point>,
    },
    /// Dimensions of every kind (GED-062..065); repeat until cancelled.
    Dimension(crate::dimension_ui::DimTool),
    /// A QR code's square, dragged from its first corner (GED-047).
    PlaceQr {
        content: String,
        first: Option<Point>,
    },
    /// An image's frame, dragged from corner to corner keeping its aspect ratio (GED-043).
    PlaceImage {
        file: seized_core::files::FileRef,
        original: (f64, f64),
        first: Option<Point>,
    },
    /// The content of model view `view` hangs centred on the cursor until placed (P3D-052).
    MoveViewContents { view: ObjectId },
    /// An interaction a plugin contributes, asking for its points (ADR-0220).
    Contributed {
        interaction: &'static crate::plugin_contributions::Interaction,
        points: Vec<Point>,
    },
}

/// Construction modes of the pop-up menu (GED-035).
/// The kinds of box drawn by the box commands (EDT-024, EDT-029, PLC-011).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BoxKind {
    Device,
    Plc,
    Structure,
    /// MAC-003: a macro box, in macro projects.
    Macro,
    /// GED-075: a free mounting panel, on panel layout pages.
    MountingPanel,
    /// GED-079: a locked area, on panel layout pages.
    LockedArea,
    /// PRE-022: a structure segment's box, on pre-planning pages.
    PrePlanningStructure,
    /// PRE-022: a planning object's box, on pre-planning pages.
    PrePlanningObject,
    /// MFG-037: a drilling pattern frame, in macro projects.
    DrillingFrame,
    /// PRE-052: a container of any size.
    Container,
    /// PRE-044: the symbol of a PCT loop.
    Loop,
    /// CAB-071: a wire harness or cable unit definition.
    Harness(seized_core::harness::Kind),
    /// P3D-050: the frame of a model view, 2D drilling view or copper unfold.
    ModelView(seized_core::model_view::Kind),
}

impl BoxKind {
    /// The kind unplaced function `o` is drawn as; none for one placed as a symbol.
    pub fn of(o: &seized_core::object::Object) -> Option<BoxKind> {
        if seized_core::plc::is_box(o) {
            Some(BoxKind::Plc)
        } else if seized_core::boxes::is_device_box(o) {
            Some(BoxKind::Device)
        } else {
            seized_core::harness::definition_kind(o).map(BoxKind::Harness)
        }
    }

    pub fn label(self) -> &'static str {
        use seized_core::harness::Kind;
        match self {
            BoxKind::Device => "Device box",
            BoxKind::Plc => "PLC box",
            BoxKind::Structure => "Structure box",
            BoxKind::Macro => "Macro box",
            BoxKind::MountingPanel => "Mounting panel",
            BoxKind::LockedArea => "Locked area",
            BoxKind::PrePlanningStructure => "Structure segment box",
            BoxKind::PrePlanningObject => "Planning object box",
            BoxKind::DrillingFrame => "Drilling pattern frame",
            BoxKind::Container => "Container box",
            BoxKind::Loop => "PCT loop",
            BoxKind::Harness(Kind::Harness) => "Wire harness definition",
            BoxKind::Harness(Kind::CableUnit) => "Cable unit definition",
            BoxKind::ModelView(kind) => kind.label(),
        }
    }

    pub(crate) fn insert_label(self) -> &'static str {
        match self {
            BoxKind::Device => "Insert device box",
            BoxKind::Plc => "Insert PLC box",
            BoxKind::Structure => "Insert structure box",
            BoxKind::Macro => "Insert macro box",
            BoxKind::MountingPanel => "Insert mounting panel",
            BoxKind::LockedArea => "Insert locked area",
            BoxKind::PrePlanningStructure => "Insert structure segment box",
            BoxKind::PrePlanningObject => "Insert planning object box",
            BoxKind::DrillingFrame => "Insert drilling pattern frame",
            BoxKind::Container => "Insert container box",
            BoxKind::Loop => "Insert PCT loop",
            BoxKind::Harness(_) => "Insert wire harness definition",
            BoxKind::ModelView(_) => "Insert model view",
        }
    }

    /// The function definition of a box that is a function; none for a structure box.
    fn definition(self) -> Option<&'static str> {
        match self {
            BoxKind::Device => Some(seized_core::boxes::DEVICE_BOX_KEY),
            BoxKind::Plc => Some(seized_core::plc::BOX_DEFINITION),
            BoxKind::Harness(kind) => Some(kind.definition_key()),
            BoxKind::Structure
            | BoxKind::Macro
            | BoxKind::MountingPanel
            | BoxKind::LockedArea
            | BoxKind::PrePlanningStructure
            | BoxKind::PrePlanningObject
            | BoxKind::DrillingFrame
            | BoxKind::Container
            | BoxKind::Loop
            | BoxKind::ModelView(_) => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConstructionMode {
    /// A line starting perpendicular on the target.
    Perpendicular,
    /// A line starting tangent on the target, or a radius touching it.
    Tangential,
}

/// A construction in progress: the mode and, once clicked, the element it works from.
#[derive(Debug, Clone, PartialEq)]
pub struct Construction {
    pub mode: ConstructionMode,
    pub target: Option<Shape>,
}

impl Construction {
    /// The start of a line ending at `end`: on the target, perpendicular or tangent; the one
    /// nearest `end`.
    pub fn line_start(&self, end: Point) -> Option<Point> {
        let target = self.target.as_ref()?;
        let candidates = match self.mode {
            ConstructionMode::Perpendicular => target.perpendicular_feet(end),
            ConstructionMode::Tangential => target.tangent_points(end),
        };
        nearest(candidates, end)
    }

    /// The point on the target a radius from `center` touches: the foot of the
    /// perpendicular from the centre nearest `cursor` (GED-035: radius through tangent).
    pub fn radius_point(&self, center: Point, cursor: Point) -> Option<Point> {
        nearest(self.target.as_ref()?.perpendicular_feet(center), cursor)
    }
}

fn nearest(points: Vec<Point>, to: Point) -> Option<Point> {
    points
        .into_iter()
        .min_by(|a, b| a.distance(to).total_cmp(&b.distance(to)))
}

/// What a picked point does.
#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    /// A step taken, nothing changes yet.
    Step,
    /// New elements.
    Draw(Vec<Shape>),
    /// Insert a device or structure box with this outline (EDT-024, EDT-029).
    Box {
        kind: BoxKind,
        shape: Shape,
        existing: Option<ObjectId>,
    },
    /// Insert a cable definition line or shield from `a` to `b` (CAB-003, CAB-005), or place
    /// the unplaced `existing` one there.
    CableLine {
        kind: LineKind,
        a: Point,
        b: Point,
        existing: Option<ObjectId>,
    },
    /// Insert a connection point of the symbol being edited (MD-020).
    SymbolPoint {
        at: Point,
        direction: seized_core::symbol::Direction,
    },
    /// Insert a placed property of the symbol being edited (MD-021).
    SymbolProperty {
        at: Point,
        property: String,
        slot: u16,
    },
    /// Place an embedded report with its form's origin at `at` (RPT-017).
    PlaceReport {
        at: Point,
        reports: Vec<crate::reports_ui::NewReport>,
    },
    /// Place a library part's 2D drawing with its lower left corner at `at` (HDOC-029).
    PlaceDrawing {
        at: Point,
        part: ObjectId,
        bound: Option<ObjectId>,
    },
    /// Insert an element of the form being edited at `at` (ADR-0075).
    FormElement {
        at: Point,
        item: Box<crate::form_editor::FormItem>,
    },
    /// Insert a dynamic area with this rectangle (MD-039).
    FormArea {
        kind: seized_core::form::AreaKind,
        shape: Shape,
    },
    /// The selection moved, rotated or mirrored; a copy when Ctrl is held.
    Transform(Transform),
    /// Element points inside `window` move by `d`.
    Stretch { window: Rect, d: Point },
    /// The clipboard placed, moved by this offset from its original place.
    Place(Point),
    /// The middle of model view `view`'s content goes to `to` (P3D-052).
    MoveViewContents { view: ObjectId, to: Point },
    /// Ask the scaling factor about this origin.
    AskScale(Point),
    /// Ask how many in all, the first copy at this offset.
    AskDuplicate(Point),
    /// The new base point.
    Base(Point),
    /// Select the elements in the window between two corners.
    Select(Point, Point),
    /// Show the area between two corners.
    Zoom(Point, Point),
    /// Insert a polyline corner.
    Corner {
        element: ObjectId,
        index: usize,
        at: Point,
    },
    /// Insert a QR code in this square.
    Qr { frame: Shape, content: String },
    /// Insert an image in this frame.
    Image {
        frame: Shape,
        file: seized_core::files::FileRef,
        original: (f64, f64),
    },
    /// Insert a text at this point.
    Text {
        at: Point,
        props: Vec<(&'static str, Value)>,
    },
    /// Place a text comment at this point: a new one, or the unplaced `existing` one
    /// (PRJ-070, PRJ-071).
    Comment {
        at: Point,
        text: seized_core::value::MlText,
        existing: Option<ObjectId>,
    },
    /// Place a symbol at this point, for an existing unplaced function or a new one.
    Symbol {
        at: Point,
        library: String,
        number: u32,
        variant: seized_core::symbol::VariantName,
        existing: Option<ObjectId>,
    },
}

impl Tool {
    /// English name for the status bar (translated by the caller).
    pub fn label(&self) -> &'static str {
        match self {
            Tool::Idle => "",
            Tool::Line { .. } => "Line",
            Tool::CableLine {
                kind: LineKind::Cable,
                ..
            } => "Cable definition line",
            Tool::CableLine {
                kind: LineKind::Shield,
                ..
            } => "Shield",
            Tool::CableLine {
                kind: LineKind::PhaseBusbar,
                ..
            } => "Phase busbar",
            Tool::Polyline { closed: false, .. } => "Polyline",
            Tool::Polyline { closed: true, .. } => "Polygon",
            Tool::Rectangle {
                from_center: false, ..
            } => "Rectangle",
            Tool::Rectangle {
                from_center: true, ..
            } => "Rectangle through centre",
            Tool::Move { .. } => "Move",
            Tool::MoveViewContents { .. } => "Move contents",
            Tool::Rotate { .. } => "Rotate",
            Tool::Mirror { .. } => "Mirror",
            Tool::Scale => "Scale",
            Tool::Duplicate { .. } => "Duplicate",
            Tool::Stretch { .. } => "Stretch",
            Tool::Place { .. } => "Paste",
            Tool::BasePoint => "Base point shift",
            Tool::PlaceReport { .. } => "Place report",
            Tool::PlaceDrawing { .. } => "Place 2D drawing",
            Tool::SelectArea { .. } => "Highlight area",
            Tool::ZoomWindow { .. } => "Zoom window",
            Tool::Curve(c) => c.label(),
            Tool::InsertCorner { .. } => "Insert corner",
            Tool::PlaceText { .. } => "Text",
            Tool::PlaceComment { .. } => "Comment",
            Tool::PlaceSymbol { .. } => "Symbol",
            Tool::PlaceConnectionSymbol { .. } => "Connection symbol",
            Tool::InterruptConnection => "Interrupt connection",
            Tool::PlaceDefinitionPoint { .. } => "Connection definition point",
            Tool::PlaceConnections { .. } => "Place connection",
            Tool::PlaceInterruptionPoint { .. } => "Interruption point",
            Tool::PlaceBundlePoint { .. } => "Bundle connection point",
            Tool::PlacePotentialPoint {
                connection_point: false,
                ..
            } => "Potential definition point",
            Tool::PlacePotentialPoint { .. } => "Potential connection point",
            Tool::Track(crate::potential_ui::Tracked::Potential) => "Potential tracking",
            Tool::Track(crate::potential_ui::Tracked::Signal) => "Signal tracking",
            Tool::Track(crate::potential_ui::Tracked::Net) => "Net tracking",
            Tool::PlaceNetPoint => "Net definition point",
            Tool::PlaceFunctional { .. } => "Place functional",
            Tool::PlaceGrafcet(place) => place.label(),
            Tool::PlaceSign { sign, .. } => seized_core::format::Choice::name(*sign),
            Tool::PlacePipingPoint { .. } => "Piping definition point",
            Tool::EditPipingRoute { .. } => "Edit piping route",
            Tool::InterruptPiping { .. } => "Interrupt piping",
            Tool::ConnectionObjectLine { cable: false, .. } => "Piping planning object",
            Tool::ConnectionObjectLine { .. } => "Cable planning object",
            Tool::PlaceDiagonal { .. } => "Diagonal connection",
            Tool::DockText { .. } => "Dock text",
            Tool::AssignFunction { .. } | Tool::AssignPart { .. } | Tool::AssignSegment => "Assign",
            Tool::PlacePart { .. } => "Place on mounting panel",
            Tool::RoutingPoint { structure: false } => "Routing point",
            Tool::RoutingPoint { structure: true } => "Structure routing point",
            Tool::RoutingPath { .. } => "Routing path",
            Tool::PartialPath { up: true } => "Partial routing path upwards",
            Tool::PartialPath { up: false } => "Partial routing path downwards",
            Tool::TopologyFunction { .. } => "Topology function",
            Tool::PlaceBox { kind, .. } => kind.label(),
            Tool::CutOff => "Cut off",
            Tool::SymbolPoint { .. } => "Connection point",
            Tool::SymbolProperty { .. } => "Place property",
            Tool::FormElement(item) => item.label(),
            Tool::FormArea { kind, .. } => seized_core::format::Choice::name(*kind),
            Tool::ChangeLength { .. } => "Change length",
            Tool::Round { fillet: true, .. } => "Fillet",
            Tool::Round { fillet: false, .. } => "Chamfer",
            Tool::Dimension(d) => d.label(),
            Tool::PlaceImage { .. } => "Image",
            Tool::PlaceQr { .. } => "QR code",
            Tool::Contributed { interaction, .. } => interaction.label,
        }
    }

    /// What the next click asks for (status bar prompt).
    pub fn prompt(&self) -> &'static str {
        match self {
            Tool::Idle => "",
            Tool::Line { start: None } | Tool::CableLine { start: None, .. } => {
                "Pick the start point"
            }
            Tool::Line { .. } | Tool::CableLine { .. } => "Pick the end point",
            Tool::Polyline { points, .. } if points.is_empty() => "Pick the first point",
            Tool::Polyline { .. } => "Pick the next point; Space completes",
            Tool::Rectangle {
                first: None,
                from_center: false,
            } => "Pick the first corner",
            Tool::Rectangle {
                first: None,
                from_center: true,
            } => "Pick the centre",
            Tool::Rectangle { .. } => "Pick the opposite corner",
            Tool::Move { base: None }
            | Tool::Duplicate { base: None }
            | Tool::Stretch {
                window: Some(_),
                base: None,
                ..
            } => "Pick the base point",
            Tool::Move { .. } => "Pick the target point; Ctrl copies",
            Tool::MoveViewContents { .. } => "Pick the middle of the content",
            Tool::Rotate { pivot: None } => "Pick the pivot",
            Tool::Rotate { .. } => "Pick the direction; Ctrl copies",
            Tool::Mirror { first: None } => "Pick the first point of the mirror axis",
            Tool::Mirror { .. } => "Pick the second point of the mirror axis; Ctrl copies",
            Tool::Scale => "Pick the origin",
            Tool::Duplicate { .. } => "Place the first copy",
            Tool::Stretch { corner: None, .. } => "Pick the first corner of the window",
            Tool::Stretch { window: None, .. } => "Pick the opposite corner",
            Tool::Stretch { .. } => "Pick the target point",
            Tool::Place { .. } => "Place the elements; X or Y aligns them with the original",
            Tool::BasePoint => "Pick the new base point",
            Tool::PlaceReport { .. } => "Pick where the report's form begins",
            Tool::PlaceDrawing { .. } => "Pick where the drawing's lower left corner goes",
            Tool::SelectArea { first: None } => "Pick the first corner",
            Tool::SelectArea { .. } => "Pick the opposite corner; Tab switches corners",
            Tool::ZoomWindow { first: None } => "Pick a corner of the area to show",
            Tool::ZoomWindow { .. } => "Pick the opposite corner",
            Tool::Curve(c) => c.prompt(),
            Tool::InsertCorner { .. } => "Place the new corner",
            Tool::PlaceText { .. } => "Place the text",
            Tool::PlaceComment { .. } => "Place the comment",
            Tool::PlaceSymbol { .. } => "Place the symbol; Tab turns it",
            Tool::PlaceConnectionSymbol { .. } => {
                "Place the connection symbol; Ctrl and mouse movement page its variants"
            }
            Tool::InterruptConnection => "Click the autoconnect line to interrupt",
            Tool::PlaceDefinitionPoint { .. } => {
                "Click a connection line; drag across lines for one point on each"
            }
            Tool::PlaceConnections { .. } => "Click the line the connection is placed on",
            Tool::PlaceInterruptionPoint { .. } => {
                "Place the interruption point; Ctrl and mouse movement turn it"
            }
            Tool::PlaceBundlePoint { .. } => {
                "Place the bundle connection point; Ctrl and mouse movement turn it"
            }
            Tool::PlacePotentialPoint {
                connection_point: false,
                ..
            } => "Click a connection line; drag across lines for one point on each",
            Tool::PlacePotentialPoint { .. } => {
                "Place the potential connection point; Ctrl and mouse movement turn it"
            }
            Tool::Track(crate::potential_ui::Tracked::Net) => {
                "Click a connection line to highlight its net"
            }
            Tool::Track(_) => "Click a connection to highlight its potential",
            Tool::PlaceNetPoint => "Click a connection line of the net",
            Tool::PlaceFunctional { .. } => {
                "Click the top left of a table row to place the function's property texts"
            }
            Tool::PlaceGrafcet(place) => place.prompt(),
            Tool::PlaceSign { .. } => "Click where the sign goes; Tab: next variant",
            Tool::PlacePipingPoint { .. } => "Click a line of the piping",
            Tool::EditPipingRoute { .. } => {
                "Click a line to take it out of the piping, or back in; Shift goes past components; Space ends"
            }
            Tool::InterruptPiping { first: None } => {
                "Click where the piping is no longer to be drawn"
            }
            Tool::InterruptPiping { .. } => "Click where the piping goes on",
            Tool::ConnectionObjectLine { points, .. } if points.is_empty() => {
                "Click inside the source segment's box"
            }
            Tool::ConnectionObjectLine { .. } => {
                "Click the next point; a click inside the target segment's box ends it"
            }
            Tool::PlaceDiagonal { first: None, .. } => {
                "Pick the start point; Ctrl and mouse movement turn its directions"
            }
            Tool::PlaceDiagonal { .. } => "Pick the end point",
            Tool::DockText { text: None } => "Pick the text to dock",
            Tool::DockText { .. } => "Pick the main text",
            Tool::AssignFunction { .. } => "Click the component that takes the function",
            Tool::AssignPart { .. } => "Click the components whose devices take the part",
            Tool::AssignSegment => "Click the component the segment is assigned to",
            Tool::PlacePart {
                rail: Some(None), ..
            } => "Pick the mounting rail",
            Tool::PlacePart { rail: Some(_), .. } => "Point along the rail where the part goes",
            Tool::PlacePart { .. } => "Click where the part's handle goes on the mounting panel",
            Tool::RoutingPoint { .. } => "Click where the routing point goes",
            Tool::TopologyFunction { .. } => "Click where the topology function goes",
            Tool::PartialPath { .. } => "Click the routing point the partial path starts at",
            Tool::RoutingPath { points, .. } if points.is_empty() => {
                "Click the routing point or topology function the path starts at"
            }
            Tool::RoutingPath { .. } => {
                "Click the path's next point, or the object it ends at; Space completes it"
            }
            Tool::PlaceBox { first: None, .. } => "Pick a corner of the box",
            Tool::PlaceBox { .. } => "Pick the opposite corner",
            Tool::CutOff => "Pick the section to cut off",
            Tool::SymbolPoint { .. } => "Pick where the connection point goes; Tab turns it",
            Tool::SymbolProperty { .. } => "Pick where the property goes",
            Tool::FormElement(_) => "Pick where it goes",
            Tool::FormArea { first: None, .. } => "Pick a corner of the area",
            Tool::FormArea { .. } => "Pick the opposite corner",
            Tool::ChangeLength { target: None } => "Pick the end of a line or arc",
            Tool::ChangeLength { .. } => "Pick the new end; the input box takes a difference",
            Tool::Round { corner: None, .. } => "Pick a corner",
            Tool::Round { fillet: true, .. } => "Pick the radius",
            Tool::Round { fillet: false, .. } => "Pick the chamfer width",
            Tool::Dimension(d) => d.prompt(),
            Tool::PlaceImage { first: None, .. } | Tool::PlaceQr { first: None, .. } => {
                "Pick the first corner of the frame"
            }
            Tool::PlaceQr { .. } => "Pick the opposite corner of the square",
            Tool::PlaceImage { .. } => "Pick the opposite corner; the aspect ratio is kept",
            Tool::Contributed {
                interaction,
                points,
            } => interaction.prompts.get(points.len()).copied().unwrap_or(""),
        }
    }

    /// Whether the command picks elements rather than points: its clicks are not snapped
    /// (a snap would land on the boundary between the sections it chooses from).
    pub fn picks_elements(&self) -> bool {
        matches!(
            self,
            Tool::DockText { .. }
                | Tool::AssignFunction { .. }
                | Tool::AssignPart { .. }
                | Tool::AssignSegment
                | Tool::CutOff
                | Tool::ChangeLength { target: None }
        )
    }

    /// Whether the command places an object with connection points. Those stay on the
    /// grid, which is what lets them autoconnect: object snap would pull a symbol placed
    /// one grid step beside another onto its neighbour's connection point (refused as
    /// coinciding) or onto an off-grid end of its graphics. Quick snap (Q) still aligns
    /// them on purpose.
    pub fn places_connection_points(&self) -> bool {
        matches!(
            self,
            Tool::PlaceSymbol { .. }
                | Tool::PlaceConnectionSymbol { .. }
                | Tool::PlacePotentialPoint { .. }
                | Tool::PlaceInterruptionPoint { .. }
                | Tool::PlaceBundlePoint { .. }
        )
    }

    /// Whether a command runs.
    pub fn is_running(&self) -> bool {
        *self != Tool::Idle
    }

    /// Whether the command works on the selected elements.
    pub fn edits_selection(&self) -> bool {
        matches!(
            self,
            Tool::Move { .. }
                | Tool::Rotate { .. }
                | Tool::Mirror { .. }
                | Tool::Scale
                | Tool::Duplicate { .. }
        )
    }

    /// The command's last point, which orthogonal mode keeps the next one level with or
    /// above (GED-021).
    pub fn reference(&self) -> Option<Point> {
        match self {
            Tool::Line { start } | Tool::CableLine { start, .. } => *start,
            Tool::Polyline { points, .. } => points.last().copied(),
            Tool::Rectangle { first, .. }
            | Tool::PlaceBox { first, .. }
            | Tool::FormArea { first, .. } => *first,
            Tool::Move { base } | Tool::Duplicate { base } | Tool::Stretch { base, .. } => *base,
            Tool::Rotate { pivot } => *pivot,
            Tool::Mirror { first } => *first,
            Tool::Curve(c) => c.reference(),
            Tool::InsertCorner { at, .. } => Some(*at),
            Tool::Idle
            | Tool::Scale
            | Tool::Place { .. }
            | Tool::BasePoint
            | Tool::PlaceReport { .. }
            | Tool::PlaceDrawing { .. }
            | Tool::SelectArea { .. }
            | Tool::ZoomWindow { .. }
            | Tool::PlaceText { .. }
            | Tool::PlaceComment { .. }
            | Tool::PlaceSymbol { .. }
            | Tool::PlaceConnectionSymbol { .. }
            | Tool::InterruptConnection
            | Tool::PlaceDefinitionPoint { .. }
            | Tool::PlaceConnections { .. }
            | Tool::PlaceInterruptionPoint { .. }
            | Tool::PlaceBundlePoint { .. }
            | Tool::PlacePotentialPoint { .. }
            | Tool::Track(_)
            | Tool::PlaceNetPoint
            | Tool::PlaceFunctional { .. }
            | Tool::PlaceGrafcet(_)
            | Tool::PlaceSign { .. }
            | Tool::PlacePipingPoint { .. }
            | Tool::EditPipingRoute { .. }
            | Tool::ConnectionObjectLine { .. }
            | Tool::DockText { .. }
            | Tool::AssignFunction { .. }
            | Tool::AssignPart { .. }
            | Tool::AssignSegment
            | Tool::PlacePart { .. }
            | Tool::RoutingPoint { .. }
            | Tool::PartialPath { .. }
            | Tool::TopologyFunction { .. }
            | Tool::CutOff
            | Tool::SymbolPoint { .. }
            | Tool::SymbolProperty { .. }
            | Tool::FormElement(_)
            | Tool::ChangeLength { .. } => None,
            Tool::Round { corner, .. } => *corner,
            Tool::RoutingPath { points, .. } | Tool::Contributed { points, .. } => {
                points.last().copied()
            }
            Tool::Dimension(d) => d.points.last().copied(),
            Tool::PlaceImage { first, .. }
            | Tool::PlaceQr { first, .. }
            | Tool::InterruptPiping { first }
            | Tool::PlaceDiagonal { first, .. } => *first,
            Tool::MoveViewContents { .. } => None,
        }
    }

    /// Whether a step has been taken that Esc would throw away.
    fn in_progress(&self) -> bool {
        match self {
            Tool::Idle
            | Tool::Scale
            | Tool::Place { .. }
            | Tool::BasePoint
            | Tool::PlaceReport { .. }
            | Tool::PlaceDrawing { .. }
            | Tool::PlaceText { .. }
            | Tool::PlaceComment { .. }
            | Tool::PlaceSymbol { .. }
            | Tool::PlaceConnectionSymbol { .. }
            | Tool::InterruptConnection
            | Tool::PlaceDefinitionPoint { .. }
            | Tool::PlaceConnections { .. }
            | Tool::PlaceInterruptionPoint { .. }
            | Tool::PlaceBundlePoint { .. }
            | Tool::PlacePotentialPoint { .. }
            | Tool::Track(_)
            | Tool::PlaceNetPoint
            | Tool::PlaceFunctional { .. }
            | Tool::PlaceSign { .. }
            | Tool::PlacePipingPoint { .. }
            | Tool::EditPipingRoute { .. } => false,
            Tool::PlaceGrafcet(crate::sequence_ui::GrafcetPlace::Convergence(from)) => {
                !from.is_empty()
            }
            Tool::PlaceGrafcet(_) => false,
            Tool::ConnectionObjectLine { points, .. } => !points.is_empty(),
            Tool::PlaceDiagonal { first, .. } | Tool::InterruptPiping { first } => first.is_some(),
            Tool::SelectArea { first } | Tool::ZoomWindow { first } => first.is_some(),
            Tool::Curve(c) => c.in_progress(),
            Tool::InsertCorner { .. } => true,
            Tool::DockText { text } => text.is_some(),
            Tool::AssignFunction { .. }
            | Tool::AssignPart { .. }
            | Tool::AssignSegment
            | Tool::PlacePart { .. }
            | Tool::RoutingPoint { .. }
            | Tool::PartialPath { .. }
            | Tool::TopologyFunction { .. }
            | Tool::CutOff
            | Tool::SymbolPoint { .. }
            | Tool::SymbolProperty { .. }
            | Tool::MoveViewContents { .. }
            | Tool::FormElement(_) => false,
            Tool::ChangeLength { target } => target.is_some(),
            Tool::RoutingPath { points, .. } | Tool::Contributed { points, .. } => {
                !points.is_empty()
            }
            Tool::Round { corner, .. } => corner.is_some(),
            Tool::Dimension(d) => d.in_progress(),
            Tool::PlaceImage { first, .. } | Tool::PlaceQr { first, .. } => first.is_some(),
            Tool::Line { start } | Tool::CableLine { start, .. } => start.is_some(),
            Tool::Polyline { points, .. } => !points.is_empty(),
            Tool::Rectangle { first, .. }
            | Tool::PlaceBox { first, .. }
            | Tool::FormArea { first, .. } => first.is_some(),
            Tool::Move { base } | Tool::Duplicate { base } => base.is_some(),
            Tool::Rotate { pivot } => pivot.is_some(),
            Tool::Mirror { first } => first.is_some(),
            Tool::Stretch { corner, .. } => corner.is_some(),
        }
    }

    /// The command without its steps, as it starts.
    fn fresh(&self) -> Tool {
        match self {
            Tool::Line { .. } => Tool::Line { start: None },
            Tool::CableLine { kind, existing, .. } => Tool::CableLine {
                kind: *kind,
                start: None,
                existing: *existing,
            },
            Tool::Polyline { closed, .. } => Tool::Polyline {
                points: Vec::new(),
                closed: *closed,
            },
            Tool::PlaceBox { kind, existing, .. } => Tool::PlaceBox {
                kind: *kind,
                first: None,
                existing: *existing,
            },
            Tool::Rectangle { from_center, .. } => Tool::Rectangle {
                first: None,
                from_center: *from_center,
            },
            Tool::Move { .. } => Tool::Move { base: None },
            Tool::Rotate { .. } => Tool::Rotate { pivot: None },
            Tool::Mirror { .. } => Tool::Mirror { first: None },
            Tool::Duplicate { .. } => Tool::Duplicate { base: None },
            Tool::Stretch { .. } => Tool::Stretch {
                corner: None,
                window: None,
                base: None,
            },
            Tool::SelectArea { .. } => Tool::SelectArea { first: None },
            Tool::ZoomWindow { .. } => Tool::ZoomWindow { first: None },
            Tool::Curve(c) => Tool::Curve(c.fresh()),
            // A corner belongs to its element on its page: elsewhere the command ends.
            Tool::InsertCorner { .. } => Tool::Idle,
            Tool::DockText { .. } => Tool::DockText { text: None },
            Tool::AssignFunction { queue } => Tool::AssignFunction {
                queue: queue.clone(),
            },
            Tool::AssignPart { part } => Tool::AssignPart { part: part.clone() },
            Tool::AssignSegment => Tool::AssignSegment,
            Tool::PlacePart { queue, rail } => Tool::PlacePart {
                queue: queue.clone(),
                rail: *rail,
            },
            Tool::RoutingPoint { structure } => Tool::RoutingPoint {
                structure: *structure,
            },
            Tool::RoutingPath { existing, .. } => Tool::RoutingPath {
                points: Vec::new(),
                existing: *existing,
            },
            Tool::PartialPath { up } => Tool::PartialPath { up: *up },
            Tool::Contributed { interaction, .. } => Tool::Contributed {
                interaction,
                points: Vec::new(),
            },
            Tool::TopologyFunction { queue } => Tool::TopologyFunction {
                queue: queue.clone(),
            },
            Tool::CutOff => Tool::CutOff,
            Tool::PlaceConnectionSymbol { choice, .. } => Tool::PlaceConnectionSymbol {
                choice: *choice,
                ctrl_travel: 0.0,
            },
            Tool::InterruptConnection => Tool::InterruptConnection,
            Tool::PlaceDefinitionPoint { variant } => {
                Tool::PlaceDefinitionPoint { variant: *variant }
            }
            Tool::PlaceConnections { queue } => Tool::PlaceConnections {
                queue: queue.clone(),
            },
            Tool::PlaceInterruptionPoint {
                number,
                variant,
                name,
                ..
            } => Tool::PlaceInterruptionPoint {
                number: *number,
                variant: *variant,
                ctrl_travel: 0.0,
                name: name.clone(),
            },
            Tool::PlaceBundlePoint {
                number, variant, ..
            } => Tool::PlaceBundlePoint {
                number: *number,
                variant: *variant,
                ctrl_travel: 0.0,
            },
            Tool::PlacePotentialPoint {
                connection_point,
                variant,
                data,
                ..
            } => Tool::PlacePotentialPoint {
                connection_point: *connection_point,
                variant: *variant,
                ctrl_travel: 0.0,
                data: data.clone(),
            },
            Tool::Track(tracked) => Tool::Track(*tracked),
            Tool::PlaceNetPoint => Tool::PlaceNetPoint,
            Tool::PlaceFunctional { .. } | Tool::PlaceSign { .. } => self.clone(),
            Tool::PlaceGrafcet(place) => Tool::PlaceGrafcet(place.fresh()),
            Tool::PlacePipingPoint { object } => Tool::PlacePipingPoint { object: *object },
            Tool::EditPipingRoute { pdp } => Tool::EditPipingRoute { pdp: *pdp },
            Tool::InterruptPiping { .. } => Tool::InterruptPiping { first: None },
            Tool::ConnectionObjectLine {
                cable, existing, ..
            } => Tool::ConnectionObjectLine {
                cable: *cable,
                points: Vec::new(),
                existing: *existing,
            },
            Tool::PlaceDiagonal { variant, .. } => Tool::PlaceDiagonal {
                variant: *variant,
                first: None,
                ctrl_travel: 0.0,
            },
            Tool::SymbolPoint { direction } => Tool::SymbolPoint {
                direction: *direction,
            },
            Tool::FormElement(item) => Tool::FormElement(item.clone()),
            Tool::FormArea { kind, .. } => Tool::FormArea {
                kind: *kind,
                first: None,
            },
            Tool::SymbolProperty { property, slot } => Tool::SymbolProperty {
                property: property.clone(),
                slot: *slot,
            },
            Tool::ChangeLength { .. } => Tool::ChangeLength { target: None },
            Tool::Dimension(d) => {
                Tool::Dimension(crate::dimension_ui::DimTool::new(d.kind, d.chain))
            }
            Tool::PlaceQr { content, .. } => Tool::PlaceQr {
                content: content.clone(),
                first: None,
            },
            Tool::PlaceImage { file, original, .. } => Tool::PlaceImage {
                file: file.clone(),
                original: *original,
                first: None,
            },
            // The size stays for the next corners (GED-015).
            Tool::Round { fillet, size, .. } => Tool::Round {
                fillet: *fillet,
                size: *size,
                corner: None,
            },
            Tool::Idle
            | Tool::Scale
            | Tool::Place { .. }
            | Tool::BasePoint
            | Tool::PlaceReport { .. }
            | Tool::PlaceDrawing { .. }
            | Tool::PlaceText { .. }
            | Tool::PlaceComment { .. }
            | Tool::MoveViewContents { .. }
            | Tool::PlaceSymbol { .. } => self.clone(),
        }
    }

    /// How the command moves the selection with the cursor at `cursor`, while it does:
    /// the autoconnect preview follows it (DEV-022).
    pub fn moving_selection(&self, cursor: Point) -> Option<Transform> {
        match self {
            Tool::Move { base: Some(b) } => Some(Transform::translate(cursor - *b)),
            _ => None,
        }
    }

    /// The rubber band from the steps taken to `cursor`. `subject` are the shapes the command
    /// works on: the selection, the clipboard (paste) or the page's elements (stretch).
    pub fn preview(&self, cursor: Point, subject: &[Shape]) -> Vec<Shape> {
        let moved = |t: Transform| subject.iter().map(|s| s.transform(&t)).collect();
        match self {
            Tool::Line { start: Some(a) } | Tool::CableLine { start: Some(a), .. } => {
                vec![Shape::Line { a: *a, b: cursor }]
            }
            Tool::Polyline { points, closed } if !points.is_empty() => {
                let mut pts = points.clone();
                pts.push(cursor);
                vec![Shape::polyline(pts, *closed && points.len() >= 2)]
            }
            Tool::Rectangle {
                first: Some(f),
                from_center,
            } => vec![rectangle(*f, cursor, *from_center)],
            Tool::PlaceBox { first: Some(f), .. } | Tool::FormArea { first: Some(f), .. } => {
                vec![rectangle(*f, cursor, false)]
            }
            Tool::FormElement(_) => vec![Shape::Circle {
                center: cursor,
                radius: 0.5,
            }],
            // The shapes given lie about the origin.
            Tool::MoveViewContents { .. } => moved(Transform::translate(cursor)),
            Tool::Move { base: Some(b) } | Tool::Duplicate { base: Some(b) } => {
                moved(Transform::translate(cursor - *b))
            }
            Tool::Rotate { pivot: Some(c) } => {
                let mut v: Vec<Shape> = rotation(*c, cursor).map(moved).unwrap_or_default();
                v.push(Shape::Line { a: *c, b: cursor });
                v
            }
            Tool::Mirror { first: Some(a) } if !a.approx_eq(cursor) => {
                let mut v: Vec<Shape> = moved(Transform::mirror(*a, cursor));
                v.push(Shape::Line { a: *a, b: cursor });
                v
            }
            Tool::Stretch {
                corner: Some(c),
                window: None,
                ..
            } => vec![Shape::rect(*c, cursor)],
            Tool::Stretch {
                window: Some(w),
                base,
                ..
            } => {
                let d = base.map_or(Point::ORIGIN, |b| cursor - b);
                let mut v: Vec<Shape> = subject
                    .iter()
                    .filter(|s| s.crosses(*w))
                    .map(|s| s.stretch(*w, d))
                    .collect();
                v.push(Shape::rect(w.min, w.max));
                v
            }
            Tool::Place { anchor, align } => {
                moved(Transform::translate(align.offset(cursor - *anchor)))
            }
            Tool::SelectArea { first: Some(a) } | Tool::ZoomWindow { first: Some(a) } => {
                vec![Shape::rect(*a, cursor)]
            }
            Tool::Dimension(d) => d.preview(cursor),
            Tool::PlaceImage {
                first: Some(a),
                original,
                ..
            } => AppState::image_frame(*a, cursor, *original)
                .into_iter()
                .collect(),
            Tool::PlaceQr { first: Some(a), .. } => {
                AppState::qr_square(*a, cursor).into_iter().collect()
            }
            // `subject` is the text's outline about the origin.
            Tool::PlaceText { .. }
            | Tool::PlaceFunctional { .. }
            | Tool::PlaceGrafcet(_)
            | Tool::PlaceSign { .. }
            | Tool::PlacePart { .. }
            | Tool::PlaceDrawing { .. }
            | Tool::PlaceReport { .. } => moved(Transform::translate(cursor)),
            Tool::PlaceSymbol { first, .. } => {
                let mut v: Vec<Shape> = moved(Transform::translate(cursor));
                if let Some(a) = first {
                    v.push(Shape::Line { a: *a, b: cursor });
                }
                v
            }
            Tool::Curve(c) => c.preview(cursor),
            Tool::PlaceBundlePoint {
                number, variant, ..
            } => {
                // The strokes of the variant being placed.
                let lib = seized_core::connection_symbol::library();
                lib.symbols
                    .get(number)
                    .and_then(|s| s.variants.get(variant))
                    .map(|v| {
                        v.shapes
                            .iter()
                            .map(|s| s.transform(&seized_geom::Transform::translate(cursor)))
                            .collect()
                    })
                    .unwrap_or_default()
            }
            Tool::PlaceInterruptionPoint {
                number, variant, ..
            } => {
                // The shape of the variant being placed.
                let lib = seized_core::connection_symbol::library();
                lib.symbols
                    .get(number)
                    .and_then(|s| s.variants.get(variant))
                    .map(|v| {
                        v.shapes
                            .iter()
                            .map(|s| s.transform(&seized_geom::Transform::translate(cursor)))
                            .collect()
                    })
                    .unwrap_or_default()
            }
            Tool::PlaceDefinitionPoint { .. } => {
                let d = 0.6;
                vec![Shape::Polyline {
                    points: vec![
                        Point::new(cursor.x, cursor.y + d),
                        Point::new(cursor.x + d, cursor.y),
                        Point::new(cursor.x, cursor.y - d),
                        Point::new(cursor.x - d, cursor.y),
                    ],
                    closed: true,
                    bulges: Vec::new(),
                }]
            }
            Tool::PlaceConnectionSymbol { choice, .. } => {
                use seized_core::connection_symbol as cs;
                // PRE-050: which way a piping junction branches shows while it is placed; an
                // arrow and a gap show as they will be.
                let own = cs::library()
                    .symbols
                    .get(&choice.number)
                    .filter(|_| choice.number >= cs::DIRECTION_ARROW)
                    .and_then(|s| Some(s.variants.get(&choice.variant)?.shapes.clone()))
                    .unwrap_or_default();
                let mut out: Vec<Shape> = own
                    .iter()
                    .map(|s| s.transform(&seized_geom::Transform::translate(cursor)))
                    .collect();
                out.push(Shape::Circle {
                    center: cursor,
                    radius: cs::DOT_RADIUS * 2.0,
                });
                out
            }
            Tool::PlaceDiagonal { first: Some(a), .. }
            | Tool::InterruptPiping { first: Some(a) } => {
                vec![Shape::Line { a: *a, b: cursor }]
            }
            Tool::SymbolPoint { direction } => {
                let d = direction.vector();
                vec![
                    Shape::Circle {
                        center: cursor,
                        radius: 0.5,
                    },
                    Shape::Line {
                        a: cursor,
                        b: Point::new(cursor.x + d.x * 2.0, cursor.y + d.y * 2.0),
                    },
                ]
            }
            // `subject` is the polyline the corner goes into.
            Tool::InsertCorner { index, .. } => subject
                .iter()
                .filter_map(|s| s.insert_corner(*index, cursor))
                .collect(),
            _ => Vec::new(),
        }
    }

    /// A point picked (click or Enter). Drawing continues with the same command (continuous
    /// placement, GED-033); an edit command ends with its outcome.
    pub fn pick(&mut self, p: Point) -> Outcome {
        let outcome = match self {
            // AppState::connection_symbol_pick takes these picks.
            Tool::Idle
            | Tool::PlaceConnectionSymbol { .. }
            | Tool::InterruptConnection
            | Tool::PlaceDefinitionPoint { .. }
            | Tool::PlaceConnections { .. }
            | Tool::PlaceInterruptionPoint { .. }
            | Tool::PlaceBundlePoint { .. }
            | Tool::PlacePotentialPoint { .. }
            | Tool::Track(_)
            | Tool::PlaceNetPoint
            | Tool::PlaceFunctional { .. }
            | Tool::PlaceGrafcet(_)
            | Tool::PlaceSign { .. }
            | Tool::PlacePipingPoint { .. }
            | Tool::EditPipingRoute { .. }
            | Tool::InterruptPiping { .. }
            | Tool::ConnectionObjectLine { .. }
            | Tool::PlaceDiagonal { .. }
            | Tool::Contributed { .. } => Outcome::Step,
            Tool::SymbolPoint { direction } => {
                return Outcome::SymbolPoint {
                    at: p,
                    direction: *direction,
                };
            }
            Tool::SymbolProperty { property, slot } => {
                return Outcome::SymbolProperty {
                    at: p,
                    property: property.clone(),
                    slot: *slot,
                };
            }
            Tool::FormElement(item) => {
                return Outcome::FormElement {
                    at: p,
                    item: item.clone(),
                };
            }
            Tool::FormArea { kind, first } => match first.take() {
                None => {
                    *first = Some(p);
                    return Outcome::Step;
                }
                Some(f) => {
                    let r = rectangle(f, p, false);
                    let b = r.bounds();
                    if b.width() < seized_geom::EPS || b.height() < seized_geom::EPS {
                        *first = Some(f);
                        return Outcome::Step;
                    }
                    return Outcome::FormArea {
                        kind: *kind,
                        shape: r,
                    };
                }
            },
            Tool::CableLine {
                kind,
                start,
                existing,
            } => match start.take() {
                None => {
                    *start = Some(p);
                    return Outcome::Step;
                }
                Some(a) if a.approx_eq(p) => {
                    *start = Some(a);
                    return Outcome::Step;
                }
                Some(a) => {
                    return Outcome::CableLine {
                        kind: *kind,
                        a,
                        b: p,
                        existing: *existing,
                    };
                }
            },
            Tool::Line { start } => match start.take() {
                None => {
                    *start = Some(p);
                    return Outcome::Step;
                }
                Some(a) if a.approx_eq(p) => {
                    *start = Some(a); // no zero-length lines
                    return Outcome::Step;
                }
                // The next line starts where this one ends.
                Some(a) => {
                    *start = Some(p);
                    return Outcome::Draw(vec![Shape::Line { a, b: p }]);
                }
            },
            Tool::Polyline { points, .. } => {
                if points.last().is_none_or(|l| !l.approx_eq(p)) {
                    points.push(p);
                }
                return Outcome::Step;
            }
            Tool::Rectangle { first, from_center } => match first.take() {
                None => {
                    *first = Some(p);
                    return Outcome::Step;
                }
                Some(f) => {
                    let r = rectangle(f, p, *from_center);
                    let b = r.bounds();
                    if b.width() < seized_geom::EPS || b.height() < seized_geom::EPS {
                        *first = Some(f); // no flat rectangle
                        return Outcome::Step;
                    }
                    return Outcome::Draw(vec![r]);
                }
            },
            Tool::PlaceBox {
                kind,
                first,
                existing,
            } => match first.take() {
                None => {
                    *first = Some(p);
                    return Outcome::Step;
                }
                Some(f) => {
                    let r = rectangle(f, p, false);
                    let b = r.bounds();
                    if b.width() < seized_geom::EPS || b.height() < seized_geom::EPS {
                        *first = Some(f);
                        return Outcome::Step;
                    }
                    return Outcome::Box {
                        kind: *kind,
                        shape: r,
                        existing: *existing,
                    };
                }
            },
            Tool::Move { base } => match base {
                None => return step(base, p),
                Some(b) => Outcome::Transform(Transform::translate(p - *b)),
            },
            Tool::MoveViewContents { view } => Outcome::MoveViewContents { view: *view, to: p },
            Tool::Rotate { pivot } => match pivot {
                None => return step(pivot, p),
                Some(c) => match rotation(*c, p) {
                    Some(t) => Outcome::Transform(t),
                    None => return Outcome::Step,
                },
            },
            Tool::Mirror { first } => match first {
                None => return step(first, p),
                Some(a) if a.approx_eq(p) => return Outcome::Step,
                Some(a) => Outcome::Transform(Transform::mirror(*a, p)),
            },
            Tool::Scale => Outcome::AskScale(p),
            Tool::Duplicate { base } => match base {
                None => return step(base, p),
                Some(b) if b.approx_eq(p) => return Outcome::Step,
                Some(b) => Outcome::AskDuplicate(p - *b),
            },
            Tool::Stretch {
                corner,
                window,
                base,
            } => match (*corner, *window, *base) {
                (None, ..) => return step(corner, p),
                (Some(c), None, _) => {
                    *window = Some(Rect::from_corners(c, p));
                    return Outcome::Step;
                }
                (_, Some(_), None) => return step(base, p),
                (_, Some(w), Some(b)) => Outcome::Stretch {
                    window: w,
                    d: p - b,
                },
            },
            Tool::Place { anchor, align } => Outcome::Place(align.offset(p - *anchor)),
            Tool::BasePoint => Outcome::Base(p),
            Tool::PlaceReport { reports, .. } => Outcome::PlaceReport {
                at: p,
                reports: reports.clone(),
            },
            Tool::PlaceDrawing { part, bound, .. } => Outcome::PlaceDrawing {
                at: p,
                part: *part,
                bound: *bound,
            },
            Tool::SelectArea { first } => match first {
                None => return step(first, p),
                Some(a) => Outcome::Select(*a, p),
            },
            Tool::ZoomWindow { first } => match first {
                None => return step(first, p),
                Some(a) => Outcome::Zoom(*a, p),
            },
            // Curves repeat: the command stays (GED-034).
            Tool::Curve(c) => {
                return c
                    .pick(p)
                    .map_or(Outcome::Step, |shape| Outcome::Draw(vec![shape]));
            }
            Tool::InsertCorner { element, index, .. } => Outcome::Corner {
                element: *element,
                index: *index,
                at: p,
            },
            Tool::PlaceText { props } => Outcome::Text {
                at: p,
                props: std::mem::take(props),
            },
            Tool::PlaceComment { text, existing } => Outcome::Comment {
                at: p,
                text: text.clone(),
                existing: (!existing.is_empty()).then(|| existing.remove(0)),
            },
            // Repeats until cancelled (DEV-025).
            Tool::PlaceSymbol {
                library,
                number,
                variant,
                first,
                existing,
                ..
            } => {
                first.get_or_insert(p);
                return Outcome::Symbol {
                    at: p,
                    library: library.clone(),
                    number: *number,
                    variant: *variant,
                    existing: (!existing.is_empty()).then(|| existing.remove(0)),
                };
            }
            Tool::PlaceQr { content, first } => match *first {
                None => return step(first, p),
                Some(a) => match AppState::qr_square(a, p) {
                    Some(frame) => Outcome::Qr {
                        frame,
                        content: std::mem::take(content),
                    },
                    None => return Outcome::Step,
                },
            },
            Tool::PlaceImage {
                file,
                original,
                first,
            } => match *first {
                None => return step(first, p),
                Some(a) => match AppState::image_frame(a, p, *original) {
                    Some(frame) => Outcome::Image {
                        frame,
                        file: file.clone(),
                        original: *original,
                    },
                    None => return Outcome::Step,
                },
            },
            // Picks elements, not points: see `AppState::pick_with`.
            Tool::DockText { .. }
            | Tool::AssignFunction { .. }
            | Tool::AssignPart { .. }
            | Tool::AssignSegment
            | Tool::PlacePart { .. }
            | Tool::RoutingPoint { .. }
            | Tool::RoutingPath { .. }
            | Tool::PartialPath { .. }
            | Tool::TopologyFunction { .. }
            | Tool::CutOff
            | Tool::ChangeLength { .. }
            | Tool::Round { .. }
            | Tool::Dimension(_) => return Outcome::Step,
        };
        *self = Tool::Idle;
        outcome
    }

    /// Space or "Complete polyline": the polyline so far becomes an element; a polygon
    /// closes from the last point to the first (GED-033 acceptance).
    pub fn complete(&mut self) -> Vec<Shape> {
        let Tool::Polyline { points, closed } = self else {
            return Vec::new();
        };
        let needed = if *closed { 3 } else { 2 };
        let done = std::mem::take(points);
        if done.len() < needed {
            return Vec::new();
        }
        vec![Shape::polyline(done, *closed)]
    }
}

/// Records the first point of a two-point step.
fn step(slot: &mut Option<Point>, p: Point) -> Outcome {
    *slot = Some(p);
    Outcome::Step
}

/// Rotation about `pivot` towards `p` (the angle of the direction from the pivot); none when
/// `p` is the pivot.
fn rotation(pivot: Point, p: Point) -> Option<Transform> {
    (!pivot.approx_eq(p)).then(|| Transform::rotate((p - pivot).angle(), pivot))
}

fn rectangle(first: Point, second: Point, from_center: bool) -> Shape {
    if from_center {
        Shape::rect(first * 2.0 - second, second)
    } else {
        Shape::rect(first, second)
    }
}

/// The editor's command, with the page it is working on.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Tools {
    pub active: Tool,
    /// The page the steps taken so far belong to.
    pub page: Option<ObjectId>,
    /// The last point placed, or the base point when it was set later: where relative
    /// entries start (GED-017, GED-037).
    pub last_point: Option<(ObjectId, Point)>,
    /// Design mode (GED-020): the command first asks for the element to work on.
    pub pick_element: bool,
    /// Perpendicular or tangential construction (GED-035).
    pub construction: Option<Construction>,
    /// The command a window zoom interrupted, with its page: it resumes afterwards
    /// (GED-001).
    pub suspended: Option<(Tool, Option<ObjectId>)>,
    /// The polygon drawn is a box of this kind (EDT-026).
    pub polygon_box: Option<BoxKind>,
    /// The rectangle or polygon drawn is a comment (PRJ-070): its kind, text and line.
    pub comment: Option<CommentDraft>,
}

/// A rectangle or polygon comment being drawn (PRJ-070).
#[derive(Debug, Clone, PartialEq)]
pub struct CommentDraft {
    pub kind: seized_core::comment::Kind,
    pub text: seized_core::value::MlText,
    pub cloud: bool,
}

impl Tools {
    /// Starts `tool`; the running command ends.
    pub fn start(&mut self, tool: Tool) {
        self.active = tool;
        self.page = None;
        self.pick_element = false;
        self.construction = None;
        self.suspended = None;
        self.polygon_box = None;
        self.comment = None;
    }

    /// Starts `tool` (a window zoom) in the middle of the running command, which waits with
    /// its steps until [`Tools::resume`] (GED-001).
    pub fn interrupt(&mut self, tool: Tool) {
        let page = self.page.take();
        let was = std::mem::replace(&mut self.active, tool);
        if was.is_running() && self.suspended.is_none() {
            self.suspended = Some((was, page));
        }
    }

    /// The interrupted command continues where it stopped, else none runs.
    pub fn resume(&mut self) {
        match self.suspended.take() {
            Some((tool, page)) => {
                self.active = tool;
                self.page = page;
            }
            None => self.active = Tool::Idle,
        }
    }

    /// Esc or "Cancel action": ends the command (GED-033: drawing repeats until cancelled);
    /// a window zoom ends and the command it interrupted continues.
    pub fn cancel(&mut self) {
        if matches!(self.active, Tool::ZoomWindow { .. }) {
            self.resume();
        } else {
            self.start(Tool::Idle);
        }
    }

    /// What the next pick asks for (status bar, input box).
    pub fn prompt(&self) -> &'static str {
        if self.pick_element {
            "Pick the element"
        } else if self
            .construction
            .as_ref()
            .is_some_and(|c| c.target.is_none())
        {
            "Pick the element to construct from"
        } else {
            self.active.prompt()
        }
    }

    /// Steps already taken on another page do not continue on this one.
    pub(crate) fn on_page(&mut self, page: ObjectId) {
        if self.page != Some(page) && self.active.in_progress() {
            self.active = self.active.fresh();
        }
        self.page = Some(page);
    }
}

impl AppState {
    /// Starts a command in the graphical editor. In design mode an edit command first asks
    /// for the element, whatever is selected (GED-020).
    pub fn start_tool(&mut self, tool: Tool) {
        let label = self.i18n.tr(tool.label()).to_string();
        let pick_element = self.design_mode && tool.edits_selection();
        // Another command ends inserting a device (FUN-027); placing its functions with
        // other symbols (the Insert device options) goes on with it.
        if !matches!(&tool, Tool::PlaceSymbol { existing, .. } if !existing.is_empty()) {
            self.inserting_device = None;
            self.inserting_functions = false;
        }
        // CAB-012: a cable insertion starts its own tools; any other command ends it.
        if !self.starting_cable_step {
            self.inserting_cable = None;
        }
        self.tools.start(tool);
        self.placing_distributed = false;
        if pick_element {
            self.tools.pick_element = true;
            self.element_selection.clear();
        }
        self.status = label;
    }

    /// A point picked on `page` with `tol` mm to hit an element: in design mode the first
    /// pick chooses the element, every other one steps the command.
    pub fn pick_with(
        &mut self,
        page: ObjectId,
        p: Point,
        tol: f64,
        ctrl: bool,
    ) -> Result<(), String> {
        if self.tools.pick_element {
            self.select_at(page, p, tol, false, false);
            self.tools.pick_element = self.element_selection.is_empty();
            return Ok(());
        }
        if let Tool::DockText { text } = self.tools.active {
            self.tools.on_page(page);
            return self.dock_pick(page, p, tol, text);
        }
        if self.tools.active == Tool::CutOff {
            self.tools.on_page(page);
            return self.cut_off(page, p, tol);
        }
        if let Some(done) = self.connection_symbol_pick(page, p, tol) {
            return done;
        }
        if let Some(done) = self.sequence_pick(page, p, tol) {
            return done;
        }
        // FUN-016, FUN-027: the device of the component under the click takes the part;
        // one with parts already asks whether to extend or replace them.
        if let Tool::AssignPart { part } = &self.tools.active {
            let part = part.clone();
            let target = self.page_content(page).and_then(|c| {
                let id = c.hit(p, tol)?.id;
                let doc = &self.session()?.doc;
                (doc.get(id)?.class == seized_core::function::CLASS).then_some(id)
            });
            let Some(target) = target else {
                return Err("Click a component".into());
            };
            let main = self.device_main(target);
            let has_parts = self
                .session()
                .is_some_and(|s| !seized_core::part_reference::rows(&s.doc, main).is_empty());
            if has_parts {
                self.dialog = Some(crate::state::Dialog::AddPart(
                    crate::device_list_ui::AddPart {
                        function: main,
                        part,
                    },
                ));
                return Ok(());
            }
            return self.add_part_to_device(main, &part.0, &part.1, false);
        }
        if matches!(self.tools.active, Tool::PlacePart { .. }) {
            return self.place_part_pick(page, p, tol);
        }
        if matches!(
            self.tools.active,
            Tool::RoutingPoint { .. }
                | Tool::RoutingPath { .. }
                | Tool::PartialPath { .. }
                | Tool::TopologyFunction { .. }
        ) {
            return self.topology_pick(page, p, tol);
        }
        if matches!(self.tools.active, Tool::ConnectionObjectLine { .. }) {
            return self.connection_object_pick(page, p);
        }
        if self.tools.active == Tool::AssignSegment {
            let target = self
                .segment_target(page, p, tol)
                .ok_or("Click a component")?;
            return self.assign_next_segment(target);
        }
        if let Tool::AssignFunction { queue } = &self.tools.active {
            let Some(source) = queue.first().copied() else {
                self.tools.cancel();
                return Ok(());
            };
            // FUN-016: the component under the click takes the next function.
            let target = self.page_content(page).and_then(|c| {
                let id = c.hit(p, tol)?.id;
                let doc = &self.session()?.doc;
                (doc.get(id)?.class == seized_core::function::CLASS).then_some(id)
            });
            let Some(target) = target else {
                return Err("Click a component".into());
            };
            self.assign_function(page, source, target)?;
            if let Tool::AssignFunction { queue } = &mut self.tools.active {
                queue.remove(0);
                if queue.is_empty() {
                    self.tools.cancel();
                }
            }
            return Ok(());
        }
        if let Tool::Dimension(_) = self.tools.active {
            self.tools.on_page(page);
            let p = self.constrain(p);
            return self.dimension_pick(page, p, tol, ctrl);
        }
        if matches!(
            self.tools.active,
            Tool::ChangeLength { .. } | Tool::Round { .. }
        ) {
            self.tools.on_page(page);
            let p = self.constrain(p);
            return self.construct_pick(page, p, tol);
        }
        if let Some(con) = self.tools.construction.clone() {
            return self.construct(page, con, p, tol, ctrl);
        }
        self.pick_point(page, p, ctrl)
    }

    /// Starts a perpendicular or tangential construction (GED-035): a line or polyline
    /// starts afresh from the element clicked next; a circle, arc or sector about a centre
    /// takes its radius from it.
    pub fn start_construction(&mut self, mode: ConstructionMode) {
        if matches!(self.tools.active, Tool::Line { .. } | Tool::Polyline { .. }) {
            self.tools.active = self.tools.active.fresh();
        }
        self.tools.construction = Some(Construction { mode, target: None });
    }

    /// Whether the running command can take a construction of `mode`.
    pub fn can_construct(&self, mode: ConstructionMode) -> bool {
        match &self.tools.active {
            Tool::Line { .. } | Tool::Polyline { .. } => true,
            Tool::Curve(c) => mode == ConstructionMode::Tangential && c.radius_center().is_some(),
            _ => false,
        }
    }

    /// A pick during a construction: first the element, then the point it leads to.
    fn construct(
        &mut self,
        page: ObjectId,
        con: Construction,
        p: Point,
        tol: f64,
        ctrl: bool,
    ) -> Result<(), String> {
        if con.target.is_none() {
            let hit = self
                .page_content(page)
                .and_then(|c| c.hit(p, tol).map(|it| it.shape.clone()))
                .ok_or("pick the element to construct from")?;
            self.tools.construction = Some(Construction {
                target: Some(hit),
                ..con
            });
            return Ok(());
        }
        if let Tool::Curve(c) = &self.tools.active
            && let Some(center) = c.radius_center()
        {
            let q = con
                .radius_point(center, p)
                .ok_or("no radius from the centre touches that element")?;
            self.tools.construction = None;
            return self.pick_point(page, q, ctrl);
        }
        let start = con.line_start(p).ok_or(match con.mode {
            ConstructionMode::Perpendicular => "no perpendicular from that element reaches here",
            ConstructionMode::Tangential => "no tangent from that element reaches here",
        })?;
        self.tools.construction = None;
        self.pick_point(page, start, false)?;
        self.pick_point(page, p, ctrl)
    }

    /// The rubber band of a construction whose element is chosen.
    pub fn construction_preview(&self, cursor: Point) -> Option<Vec<Shape>> {
        let con = self.tools.construction.as_ref()?;
        con.target.as_ref()?;
        if let Tool::Curve(c) = &self.tools.active
            && let Some(center) = c.radius_center()
        {
            let q = con.radius_point(center, cursor)?;
            return Some(vec![Shape::Circle {
                center,
                radius: center.distance(q),
            }]);
        }
        let start = con.line_start(cursor)?;
        Some(vec![Shape::Line {
            a: start,
            b: cursor,
        }])
    }

    /// Inserts a corner into polyline `element` before point `index` (GED-033).
    fn insert_corner(
        &mut self,
        page: ObjectId,
        element: ObjectId,
        index: usize,
        at: Point,
    ) -> Result<(), String> {
        let shape = self
            .session()
            .and_then(|s| s.doc.get(element))
            .and_then(seized_core::graphics::shape_of)
            .cloned();
        let Some(new) = shape.and_then(|s| s.insert_corner(index, at)) else {
            return Err("the polyline no longer exists".into());
        };
        let label = self.i18n.tr("Insert corner").to_string();
        let change = seized_core::graphics::set_shape(element, new);
        self.commit_on_page(page, label, vec![change])
    }

    /// A point picked on `page`: steps the command and carries out what it completes. With
    /// `ctrl` a move, rotation or mirror leaves the original and makes a copy (GED-024,
    /// GED-029).
    pub fn pick_point(&mut self, page: ObjectId, p: Point, ctrl: bool) -> Result<(), String> {
        self.tools.on_page(page);
        let p = self.constrain(p);
        // A window zoom's corners are no points of the command it interrupted.
        if !matches!(self.tools.active, Tool::ZoomWindow { .. }) {
            self.tools.last_point = Some((page, p));
        }
        match self.tools.active.pick(p) {
            Outcome::Step => Ok(()),
            Outcome::Draw(shapes) => self.draw(page, shapes),
            Outcome::Box {
                existing: Some(id),
                shape,
                ..
            } => self.place_existing_box(page, id, shape),
            Outcome::Box { kind, shape, .. } => self.insert_box(page, kind, shape),
            Outcome::CableLine {
                existing: Some(id),
                a,
                b,
                ..
            } => {
                self.tools.cancel();
                self.place_cable(page, id, a, b)
            }
            Outcome::CableLine { kind, a, b, .. } => self.insert_cable_line(page, kind, a, b),
            Outcome::SymbolPoint { at, direction } => self.insert_symbol_point(page, at, direction),
            Outcome::SymbolProperty { at, property, slot } => {
                self.insert_symbol_property(page, at, &property, slot)
            }
            Outcome::FormElement { at, item } => self.insert_form_item(page, at, &item),
            Outcome::FormArea { kind, shape } => {
                self.tools.cancel();
                self.insert_form_area(page, kind, &shape)
            }
            Outcome::Transform(by) if ctrl => {
                self.duplicate(crate::element_edit::Copying::Transformed { page, by })
            }
            Outcome::Transform(t) => self.transform_elements(page, &t, false),
            Outcome::Stretch { window, d } => self.stretch_elements(page, window, d),
            Outcome::Place(offset) => self.place_clipboard(page, offset),
            Outcome::MoveViewContents { view, to } => {
                self.tools.cancel();
                self.place_view_contents(view, to)
            }
            Outcome::AskScale(origin) => {
                self.ask_scale(page, origin);
                Ok(())
            }
            Outcome::AskDuplicate(offset) => {
                self.ask_duplicate(page, offset);
                Ok(())
            }
            Outcome::Base(p) => {
                // MAC-013: Define handle borrows the point.
                if !self.macro_handle_picked(p) && !self.macro_box_handle_picked(p) {
                    self.base_point = Some((page, p));
                }
                Ok(())
            }
            Outcome::PlaceReport { at, reports } => self.place_report(page, at, reports),
            Outcome::PlaceDrawing { at, part, bound } => self.place_drawing(page, at, part, bound),
            Outcome::Select(a, b) => {
                self.select_window(page, a, b, false);
                Ok(())
            }
            Outcome::Zoom(a, b) => {
                // The page's editor holds its view while it draws: it zooms there.
                self.zoom_request = Some((page, a, b));
                self.tools.resume();
                self.status.clear();
                Ok(())
            }
            Outcome::Corner { element, index, at } => self.insert_corner(page, element, index, at),
            Outcome::Text { at, props } => self.insert_text(page, at, props),
            Outcome::Comment { at, text, existing } => self.place_comment(page, at, text, existing),
            Outcome::Symbol {
                at,
                library,
                number,
                variant,
                existing: Some(id),
            } => {
                // FUN-029: the function keeps its data; the command ends with the last one.
                let placed = self.place_existing(page, id, at, &library, number, variant);
                let done = matches!(
                    &self.tools.active,
                    crate::tools::Tool::PlaceSymbol { existing, .. } if existing.is_empty()
                );
                // FUN-027: after a device's last function the next device of the part
                // hangs on the cursor.
                if placed.is_ok() && done && self.inserting_device.is_some() {
                    return self.insert_device_again();
                }
                if placed.is_err() || done {
                    self.tools.cancel();
                }
                placed
            }
            Outcome::Symbol {
                at,
                library,
                number,
                variant,
                existing: None,
            } => {
                // DEV-022: the properties dialog follows each placement; GED-051: for
                // splicers and line connectors only when the user setting says so.
                let id = self.place_symbol(page, at, &library, number, variant)?;
                if self.dialog_after_insert(id) {
                    self.open_component(id);
                }
                Ok(())
            }
            Outcome::Image {
                frame,
                file,
                original,
            } => self.place_image(page, frame, &file, original),
            Outcome::Qr { frame, content } => self.place_qr(page, frame, &content),
        }
    }

    /// Completes a polyline or polygon.
    pub fn complete_tool(&mut self) -> Result<(), String> {
        // CAB-053: Space completes a routing path.
        if let (Tool::RoutingPath { .. }, Some(page)) = (&self.tools.active, self.tools.page) {
            return self.complete_routing_path(page);
        }
        // PRE-047: Space ends editing a route.
        if matches!(self.tools.active, Tool::EditPipingRoute { .. }) {
            self.highlight = None;
            self.tools.cancel();
            return Ok(());
        }
        let shapes = self.tools.active.complete();
        match (self.tools.page, self.tools.polygon_box) {
            // EDT-026: a polygonal box.
            (Some(page), Some(kind)) => match shapes.into_iter().next() {
                Some(shape) => {
                    self.tools.cancel();
                    self.insert_box(page, kind, shape)
                }
                None => Ok(()),
            },
            (Some(page), None) => self.draw(page, shapes),
            (None, _) => Ok(()),
        }
    }

    /// What the running command works on, for its rubber band.
    pub fn tool_subject(&mut self, page: ObjectId) -> Vec<Shape> {
        match &self.tools.active {
            Tool::Place { .. } => self
                .placing()
                .into_iter()
                .flatten()
                .filter_map(seized_core::graphics::shape_of)
                .cloned()
                .collect(),
            Tool::Stretch { .. } => self
                .page_content(page)
                .map(|c| c.items.iter().map(|it| it.shape.clone()).collect())
                .unwrap_or_default(),
            t if t.edits_selection() => self.selected_shapes(page),
            Tool::MoveViewContents { view } => self.view_contents(*view),
            Tool::InsertCorner { element, .. } => self
                .session()
                .and_then(|s| s.doc.get(*element))
                .and_then(seized_core::graphics::shape_of)
                .cloned()
                .into_iter()
                .collect(),
            Tool::PlaceText { props } => self
                .text_look(page, Point::ORIGIN, props.clone())
                .map(|look| look.outline())
                .into_iter()
                .collect(),
            Tool::PlaceSymbol {
                library,
                number,
                variant,
                ..
            } => self
                .session()
                .and_then(|s| seized_core::component::symbol(&s.doc, library, *number))
                .and_then(|s| s.variants.get(variant).map(|v| v.shapes.clone()))
                .unwrap_or_default(),
            Tool::PlaceFunctional { .. } | Tool::PlaceGrafcet(_) | Tool::PlaceSign { .. } => {
                self.sequence_outline()
            }
            Tool::PlacePart { .. } => self.panel_outline(),
            Tool::PlaceReport { outline, .. } | Tool::PlaceDrawing { outline, .. } => {
                outline.clone()
            }
            _ => Vec::new(),
        }
    }

    /// How a text with `props` at `at` on `page` looks, on the layer it would go to.
    fn text_look(
        &self,
        page: ObjectId,
        at: Point,
        props: Vec<(&'static str, Value)>,
    ) -> Option<seized_core::text::TextLook> {
        let doc = &self.session()?.doc;
        let (_, seized_core::command::Change::Insert(o)) =
            seized_core::text::new_text(page, at, props)
        else {
            return None;
        };
        let layers = seized_core::layers::Layers::of(doc);
        seized_core::text::TextLook::of(&o, layers.of_element(&o), &self.lang)
    }

    /// Inserts a free text on `page` at `at` as one undoable step (GED-041).
    /// Places a symbol as a new component (DEV-022, FUN-005).
    pub fn place_symbol(
        &mut self,
        page: ObjectId,
        at: Point,
        library: &str,
        number: u32,
        variant: seized_core::symbol::VariantName,
    ) -> Result<ObjectId, String> {
        use seized_core::component;
        let c = self.completion();
        let doc = &self.session().ok_or("no project is open")?.doc;
        let symbol = component::symbol(doc, library, number)
            .ok_or_else(|| format!("Symbol {number} of {library} is not in the project"))?;
        // PRE-049: pumps, compressors, fans, check and control valves and crushers placed on
        // a piping line face its flow.
        let fitting = self.variants_on_line(page, at, &symbol, None);
        let variant = match fitting.first() {
            Some(first) if !fitting.contains(&variant) => *first,
            _ => variant,
        };
        let (id, mut changes) = component::place(doc, page, library, &symbol, variant, at, &c)?;
        // TRM-022: Shift inverts the strip choice of a terminal: a strip of its own where it
        // would join one, else the strip the last terminal went to.
        if self.shift_held
            && let Some(seized_core::command::Change::Insert(o)) = changes.first_mut()
            && (seized_core::terminal::is_terminal(o) || seized_core::plug::is_pin(o))
            && let Some(page_obj) = doc.get(page)
        {
            let definition = symbol.function.as_deref().unwrap_or("");
            let tag = if seized_core::terminal::strip_along(doc, page, at, definition).is_some() {
                Some(component::numbered_tag(doc, page_obj, &symbol, at, &c))
            } else {
                self.last_strip.clone()
            };
            for (b, v) in tag.into_iter().flatten() {
                o.props.insert_raw(b.key(), 0, Value::Text(v));
            }
        }
        let placed_blocks = match changes.first() {
            Some(seized_core::command::Change::Insert(o))
                if seized_core::terminal::is_terminal(o) || seized_core::plug::is_pin(o) =>
            {
                Some(seized_core::device_tag::blocks_of(o))
            }
            _ => None,
        };
        // TRM-024: a distributed terminal takes the project's definition for them and no
        // connection point designations (optimization fills them in).
        if self.placing_distributed
            && let Some(seized_core::command::Change::Insert(o)) = changes.first_mut()
            && seized_core::terminal::is_terminal(o)
        {
            o.props
                .insert_raw(seized_core::distributed::FLAG_KEY, 0, Value::Bool(true));
            let definition = self
                .settings
                .text(seized_core::distributed::DEFINITION_SETTING);
            if seized_core::function_definitions::library()
                .get(&definition)
                .is_some_and(|d| {
                    d.report == seized_core::function_definitions::ReportRole::Terminal
                })
            {
                o.props.insert_raw(
                    seized_core::function::DEFINITION_KEY,
                    0,
                    Value::Text(definition),
                );
            }
            for k in 1..=seized_core::function::Function(o).point_count() {
                o.props
                    .remove(seized_core::symbol::POINT_DESIGNATION, k as u16);
            }
        }
        // PLC-018: a new PLC point takes the next free address of its CPU's scheme.
        if c.online.plc_addresses
            && let Some(seized_core::command::Change::Insert(o)) = changes.first_mut()
            && seized_core::plc::is_active_io(o)
            && o.text(seized_core::plc::ADDRESS_KEY).is_empty()
        {
            use seized_core::plc_address as pa;
            let cpu = seized_core::plc::cpu(doc, o, &c);
            let cpu_box = cpu.as_deref().and_then(|n| pa::cpu_box(doc, n));
            let (_, scheme) = pa::scheme_for(&self.settings, cpu_box);
            if let Some(a) = pa::next_free(doc, &c, &scheme, o) {
                o.props
                    .insert_raw(seized_core::plc::ADDRESS_KEY, 0, Value::Text(a));
            }
        }
        let label = self.i18n.tr("Insert symbol").to_string();
        self.commit_on_page(page, label, changes)?;
        if placed_blocks.is_some() {
            self.last_strip = placed_blocks;
        }
        // DEV-005: whatever way it came, a placed symbol is a recent one.
        self.remember_inserted(library, number, variant);
        self.retain_variant(id, variant);
        Ok(id)
    }

    /// Notes `variant` for the function category of `id` (DEV-061), when the user keeps
    /// variants.
    pub(crate) fn retain_variant(
        &mut self,
        id: ObjectId,
        variant: seized_core::symbol::VariantName,
    ) {
        if !self
            .settings
            .bool(seized_core::function::RETAIN_VARIANT_SETTING)
        {
            return;
        }
        if let Some(key) = self.session().and_then(|s| s.doc.get(id)).map(|o| {
            seized_core::function::Function(o)
                .definition_key()
                .to_string()
        }) {
            self.retained_variants
                .insert(seized_core::function::category_key(&key), variant);
        }
    }

    /// The variant to place function `id` with by `symbol` (DEV-061): the one kept for its
    /// function category when the user keeps variants and the symbol has it, else the
    /// symbol's default.
    pub fn variant_for(
        &self,
        id: ObjectId,
        symbol: &seized_core::symbol::Symbol,
    ) -> seized_core::symbol::VariantName {
        let kept = self
            .settings
            .bool(seized_core::function::RETAIN_VARIANT_SETTING)
            .then(|| {
                let o = self.session()?.doc.get(id)?;
                let key = seized_core::function::Function(o)
                    .definition_key()
                    .to_string();
                self.retained_variants
                    .get(&seized_core::function::category_key(&key))
                    .copied()
            })
            .flatten()
            .filter(|v| symbol.variants.contains_key(v));
        kept.unwrap_or_else(|| symbol.default_variant(None))
    }

    /// Inserts a cable definition line or shield from `a` to `b` (CAB-003, CAB-005), then
    /// its properties.
    pub fn insert_cable_line(
        &mut self,
        page: ObjectId,
        kind: LineKind,
        a: Point,
        b: Point,
    ) -> Result<(), String> {
        let shield = kind == LineKind::Shield;
        let c = self.completion();
        let s = self.session().ok_or("no project is open")?;
        // RTE-010: a phase busbar is no cable: no standard cable, no cable to join.
        if kind == LineKind::PhaseBusbar {
            let (id, changes) = seized_core::cable::new_phase_busbar_line(&s.doc, page, a, b, &c)?;
            let label = self.i18n.tr("Insert phase busbar").to_string();
            self.commit_on_page(page, label, changes)?;
            self.tools.cancel();
            self.open_component(id);
            return Ok(());
        }
        // CAB-013: with a standard cable, a line over connections of a cable joins it.
        let adopted = (!shield
            && !self
                .settings
                .text(seized_core::cable_parts::STANDARD_SETTING)
                .trim()
                .is_empty())
        .then(|| seized_core::cable::crossed_cable(&s.doc, page, a, b, &s.connections, &c))
        .flatten();
        let (id, mut changes) = seized_core::cable::new_line(&s.doc, page, a, b, shield, &c)?;
        if let Some(tag) = &adopted
            && let Some(seized_core::command::Change::Insert(o)) = changes.first_mut()
        {
            for (bl, v) in tag {
                o.props.insert_raw(bl.key(), 0, Value::Text(v.clone()));
            }
            // The cable has its main function already.
            o.props
                .insert_raw(seized_core::function::MAIN_KEY, 0, Value::Bool(false));
        }
        let label = self
            .i18n
            .tr(if shield {
                "Insert shield"
            } else {
                "Insert cable definition line"
            })
            .to_string();
        self.commit_on_page(page, label, changes)?;
        // CAB-012: a step of inserting a cable part.
        if self.inserting_cable.is_some() {
            return self.cable_line_placed(id);
        }
        if !shield {
            self.apply_standard_cable(id)?;
        }
        if seized_core::cable::diagonal(a, b) {
            self.status = self
                .i18n
                .tr("The cable definition line runs diagonally")
                .to_string();
        }
        self.tools.cancel();
        self.open_component(id);
        Ok(())
    }

    /// Places unplaced box `id` on `page` with outline `shape` (PLC-012); the command ends.
    pub fn place_existing_box(
        &mut self,
        page: ObjectId,
        id: ObjectId,
        shape: Shape,
    ) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        // PRE-022: an existing segment's placement.
        if doc
            .get(id)
            .is_some_and(|o| o.class == seized_core::segments::CLASS)
        {
            if let Tool::PlaceBox {
                kind: BoxKind::Loop,
                ..
            } = self.tools.active
            {
                return self.insert_loop(page, shape, Some(id));
            }
            let changes = seized_core::segment_graphics::place(doc, id, page, shape)?;
            let label = self.i18n.tr("Place segment").to_string();
            self.commit_on_page(page, label, changes)?;
            self.tools.cancel();
            return Ok(());
        }
        let changes = seized_core::boxes::place_existing(doc, id, page, shape)?;
        let label = self.i18n.tr("Place function").to_string();
        self.commit_on_page(page, label, changes)?;
        self.tools.cancel();
        Ok(())
    }

    /// Inserts a device or PLC box (then its properties) or a structure box (then its
    /// identifiers) with outline `shape` (EDT-024, EDT-029, PLC-011).
    pub fn insert_box(
        &mut self,
        page: ObjectId,
        kind: BoxKind,
        shape: Shape,
    ) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        if kind == BoxKind::Loop {
            self.insert_loop(page, shape, None)?;
        } else if kind == BoxKind::Container {
            self.insert_container(page, shape)?;
        } else if let Some(definition) = kind.definition() {
            let (id, changes) = seized_core::boxes::new_device_box(
                doc,
                page,
                definition,
                shape,
                &self.completion(),
            )?;
            let label = self.i18n.tr(kind.insert_label()).to_string();
            self.commit_on_page(page, label, changes)?;
            self.open_component(id);
        } else if kind == BoxKind::MountingPanel {
            self.insert_mounting_panel(page, &shape)?;
        } else if kind == BoxKind::LockedArea {
            self.insert_locked_area(page, &shape)?;
        } else if matches!(
            kind,
            BoxKind::PrePlanningStructure | BoxKind::PrePlanningObject
        ) {
            // PRE-022: a new segment below the box drawn around it; its properties follow.
            let basic = if kind == BoxKind::PrePlanningObject {
                seized_core::segments::Basic::PlanningObject
            } else {
                seized_core::segments::Basic::StructureSegment
            };
            self.draw_segment(crate::preplanning_ui::Drawn {
                page,
                shape,
                basic,
                parent: None,
            })?;
        } else if kind == BoxKind::DrillingFrame {
            self.insert_drilling_frame(page, shape)?;
        } else if let BoxKind::ModelView(kind) = kind {
            self.new_model_view(page, kind, &shape)?;
        } else if kind == BoxKind::Macro {
            // MAC-003: a box drawn in a macro project is defining.
            let (id, change) =
                seized_core::macro_box::new(page, shape, seized_core::macro_box::Usage::Defining);
            let label = self.i18n.tr(kind.insert_label()).to_string();
            self.commit_on_page(page, label, vec![change])?;
            self.open_macro_box(id);
        } else {
            let (id, change) = seized_core::boxes::new_structure_box(page, shape);
            let label = self.i18n.tr("Insert structure box").to_string();
            self.commit_on_page(page, label, vec![change])?;
            self.open_structure_box(id);
        }
        Ok(())
    }

    /// Places unplaced function `id` with a symbol (FUN-029).
    pub fn place_existing(
        &mut self,
        page: ObjectId,
        id: ObjectId,
        at: Point,
        library: &str,
        number: u32,
        variant: seized_core::symbol::VariantName,
    ) -> Result<(), String> {
        use seized_core::command::Change;
        use seized_core::component;
        let doc = &self.session().ok_or("no project is open")?.doc;
        // FLU-001: the symbol of the page's representation, where it has a counterpart.
        let (library, number) = component::symbol_for_page(doc, page, library, number);
        let library = library.as_str();
        let symbol = component::symbol(doc, library, number)
            .ok_or_else(|| format!("Symbol {number} of {library} is not in the project"))?;
        let variant = if symbol.variants.contains_key(&variant) {
            variant
        } else {
            seized_core::symbol::VariantName::A
        };
        // The symbol reference is Seized Schematic's to write (read-only to users).
        let mut changes = component::place_existing(doc, page, id, library, &symbol, variant, at)?;
        // PRE-020: the representation type chosen for it, whatever the page's type is.
        if let Some((ids, r)) = &self.placed_as
            && ids.contains(&id)
        {
            let key = seized_core::function::REPRESENTATION_KEY;
            changes.retain(|c| !matches!(c, Change::SetProp { key: k, .. } if k == key));
            changes.push(Change::set(id, key, Value::Int(r.code())));
        }
        let label = self.i18n.tr("Place function").to_string();
        self.commit_on_page_with(page, label, Vec::new(), changes)?;
        self.retain_variant(id, variant);
        // DEV-061: the next function placed takes the kept variant of its category, or the
        // symbol's default when variants are not kept.
        let next = match &self.tools.active {
            crate::tools::Tool::PlaceSymbol { existing, .. } => existing.first().copied(),
            _ => None,
        };
        if let Some(next) = next {
            // FUN-027: a function of another definition takes its own symbol.
            let symbol = self.switch_symbol_for(next).unwrap_or(symbol);
            let v = self.variant_for(next, &symbol);
            let keep = self
                .settings
                .bool(seized_core::function::RETAIN_VARIANT_SETTING)
                && self.same_category(id, next);
            if let crate::tools::Tool::PlaceSymbol { variant, .. } = &mut self.tools.active
                && !keep
            {
                *variant = v;
            }
        }
        Ok(())
    }

    /// Gives the placing command the symbol of function `next` when the symbol in hand is of
    /// another definition (FUN-027): the new symbol, if one changed.
    pub fn switch_symbol_for(
        &mut self,
        next: ObjectId,
    ) -> Option<std::rc::Rc<seized_core::symbol::Symbol>> {
        let doc = &self.session()?.doc;
        let def = seized_core::function::Function(doc.get(next)?)
            .definition_key()
            .to_string();
        let (lib, num) = match &self.tools.active {
            crate::tools::Tool::PlaceSymbol {
                library, number, ..
            } => (library.clone(), *number),
            _ => return None,
        };
        let current = seized_core::component::symbol(doc, &lib, num)?;
        if current.function.as_deref() == Some(def.as_str()) {
            return None;
        }
        let (l, n) = self.symbol_for_function(next)?;
        let s = seized_core::component::symbol(&self.session()?.doc, &l, n)?;
        if let crate::tools::Tool::PlaceSymbol {
            library, number, ..
        } = &mut self.tools.active
        {
            *library = l;
            *number = n;
        }
        Some(s)
    }

    /// Whether functions `a` and `b` have the same function category (DEV-061).
    fn same_category(&self, a: ObjectId, b: ObjectId) -> bool {
        let cat = |id| {
            self.session().and_then(|s| s.doc.get(id)).map(|o| {
                seized_core::function::category_key(
                    seized_core::function::Function(o).definition_key(),
                )
            })
        };
        cat(a).is_some() && cat(a) == cat(b)
    }

    /// Assigns function `source` to component `target` as one step (FUN-016).
    pub fn assign_function(
        &mut self,
        page: ObjectId,
        source: ObjectId,
        target: ObjectId,
    ) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let changes = seized_core::component::assign(doc, source, target, &self.completion())?;
        let label = self.i18n.tr("Assign function").to_string();
        // The placement taken over is Seized Schematic's to write.
        self.commit_on_page_with(page, label, Vec::new(), changes)?;
        self.element_selection.ids.retain(|id| *id != target);
        Ok(())
    }

    /// Returns the placements of the selected functions (FUN-055): returnable ones become
    /// unplaced, keeping their data; others stay.
    pub fn delete_placements(&mut self, ids: &[ObjectId]) -> Result<usize, String> {
        if !self.can_edit() {
            return Err("the project is open read-only".into());
        }
        let p = self.project.as_ref().ok_or("no project is open")?;
        let doc = &p.session.doc;
        // CON-035: definition points become unplaced connections with their data; a
        // connection of components unplaced with them then joins the unplaced functions.
        let points: Vec<seized_core::object::ObjectId> = ids
            .iter()
            .copied()
            .filter(|id| {
                doc.get(*id)
                    .is_some_and(|o| o.class == seized_core::definition_point::CLASS)
            })
            .collect();
        let mut changes =
            seized_core::unplaced::delete_placements(doc, &points, &p.session.connections)?;
        // FUN-021: with Grouping on, a device group's placement goes as a whole.
        let ids = &if self.settings.bool(seized_core::groups::GROUPING_SETTING) {
            seized_core::groups::with_device_groups(doc, ids)
        } else {
            ids.to_vec()
        };
        let unplaced_components = seized_core::component::unplace(doc, p.root, ids);
        let n = unplaced_components
            .iter()
            .filter(|c| matches!(c, seized_core::command::Change::SetParent { .. }))
            .count()
            + points.len();
        changes.extend(unplaced_components);
        changes.extend(seized_core::groups::unplace_device_groups(doc, p.root, ids));
        if n == 0 {
            return Ok(0);
        }
        // The placement's symbol reference is read-only to users: Seized Schematic removes it.
        let label = self.i18n.tr("Delete placement").to_string();
        let p = self.project.as_mut().ok_or("no project is open")?;
        p.session
            .commit_system(&label, changes)
            .map_err(|e| e.to_string())?;
        self.element_selection.ids.retain(|id| !ids.contains(id));
        Ok(n)
    }

    fn insert_text(
        &mut self,
        page: ObjectId,
        at: Point,
        props: Vec<(&'static str, Value)>,
    ) -> Result<(), String> {
        let path_text = props
            .iter()
            .any(|(k, v)| *k == seized_core::path_text::KEY && *v == Value::Bool(true));
        if path_text {
            let t = self
                .session()
                .and_then(|s| s.doc.get(page))
                .map(|p| seized_core::page::PageRef(p).page_type());
            if !t.is_some_and(seized_core::path_text::insertable_on) {
                return Err(self
                    .i18n
                    .tr("Path function texts go on multi-line or single-line pages")
                    .to_string());
            }
        }
        let (_, change) = seized_core::text::new_text(page, at, props);
        let label = self.i18n.tr("Insert text").to_string();
        self.commit_on_page(page, label, vec![change])
    }

    /// Adds `shapes` to `page` as one undoable step.
    pub(crate) fn draw(&mut self, page: ObjectId, shapes: Vec<Shape>) -> Result<(), String> {
        let Some(first) = shapes.first() else {
            return Ok(());
        };
        // PRJ-070: a rectangle or polygon drawn for a comment.
        if let Some(d) = self.tools.comment.clone() {
            return self.insert_shape_comment(page, &d, first.clone());
        }
        let label = format!(
            "{} {}",
            self.i18n.tr("Draw"),
            self.i18n.tr(first.kind_name())
        );
        let changes = shapes
            .into_iter()
            .map(|s| seized_core::graphics::new_element(page, s).1)
            .collect();
        self.commit_on_page(page, label, changes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use seized_geom::pt;

    fn drawn(o: Outcome) -> Vec<Shape> {
        match o {
            Outcome::Draw(v) => v,
            Outcome::Step => Vec::new(),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn lines_repeat_from_the_last_end_point() {
        let mut t = Tool::Line { start: None };
        assert!(drawn(t.pick(pt(0.0, 0.0))).is_empty());
        assert_eq!(t.preview(pt(5.0, 0.0), &[]).len(), 1, "rubber band");
        let first = drawn(t.pick(pt(10.0, 0.0)));
        assert_eq!(
            first,
            [Shape::Line {
                a: pt(0.0, 0.0),
                b: pt(10.0, 0.0)
            }]
        );
        let second = drawn(t.pick(pt(10.0, 10.0)));
        assert_eq!(
            second,
            [Shape::Line {
                a: pt(10.0, 0.0),
                b: pt(10.0, 10.0)
            }],
            "continues from the end"
        );
        assert!(
            drawn(t.pick(pt(10.0, 10.0))).is_empty(),
            "no zero-length line"
        );
    }

    #[test]
    fn a_polygon_closes_itself_on_completion() {
        // GED-033 acceptance: four clicks and Space give a polygon with a closing segment.
        let mut t = Tool::Polyline {
            points: Vec::new(),
            closed: true,
        };
        for p in [pt(0.0, 0.0), pt(10.0, 0.0), pt(10.0, 10.0), pt(0.0, 10.0)] {
            assert!(drawn(t.pick(p)).is_empty());
        }
        let done = t.complete();
        let [Shape::Polyline { points, closed, .. }] = done.as_slice() else {
            panic!("{done:?}")
        };
        assert!(*closed && points.len() == 4);
        let outline = done[0].flatten(0.1).remove(0);
        assert!(
            outline.last().unwrap().approx_eq(pt(0.0, 0.0)),
            "closing segment"
        );
        assert!(t.complete().is_empty(), "started afresh");
        let mut open = Tool::Polyline {
            points: Vec::new(),
            closed: false,
        };
        open.pick(pt(0.0, 0.0));
        assert!(open.complete().is_empty(), "one point is no polyline");
    }

    #[test]
    fn rectangles_by_corners_or_through_the_centre() {
        let mut t = Tool::Rectangle {
            first: None,
            from_center: false,
        };
        t.pick(pt(10.0, 10.0));
        assert_eq!(
            drawn(t.pick(pt(0.0, 4.0))),
            [Shape::rect(pt(0.0, 4.0), pt(10.0, 10.0))]
        );
        let mut c = Tool::Rectangle {
            first: None,
            from_center: true,
        };
        c.pick(pt(5.0, 5.0));
        assert_eq!(
            drawn(c.pick(pt(8.0, 7.0))),
            [Shape::rect(pt(2.0, 3.0), pt(8.0, 7.0))]
        );
        c.pick(pt(1.0, 1.0));
        assert!(drawn(c.pick(pt(1.0, 5.0))).is_empty(), "no flat rectangle");
    }

    #[test]
    fn starting_another_command_drops_the_steps() {
        let mut tools = Tools::default();
        tools.start(Tool::Line { start: None });
        tools.active.pick(pt(3.0, 4.0));
        tools.start(Tool::Rectangle {
            first: None,
            from_center: false,
        });
        assert_eq!(tools.active.preview(pt(1.0, 1.0), &[]), Vec::<Shape>::new());
        tools.cancel();
        assert_eq!(tools.active, Tool::Idle, "Esc ends the command");
    }

    #[test]
    fn edit_commands_end_with_their_outcome() {
        let square = [Shape::rect(pt(0.0, 0.0), pt(10.0, 10.0))];
        let mut m = Tool::Move { base: None };
        assert_eq!(m.pick(pt(0.0, 0.0)), Outcome::Step);
        assert_eq!(
            m.preview(pt(5.0, 0.0), &square),
            [Shape::rect(pt(5.0, 0.0), pt(15.0, 10.0))],
            "the selection follows the cursor"
        );
        assert_eq!(
            m.pick(pt(5.0, 0.0)),
            Outcome::Transform(Transform::translate(pt(5.0, 0.0)))
        );
        assert_eq!(m, Tool::Idle, "a move ends");

        let mut r = Tool::Rotate { pivot: None };
        r.pick(pt(1.0, 1.0));
        assert_eq!(r.pick(pt(1.0, 1.0)), Outcome::Step, "no direction yet");
        let Outcome::Transform(t) = r.pick(pt(1.0, 5.0)) else {
            panic!()
        };
        assert!(
            t.apply(pt(2.0, 1.0)).approx_eq(pt(1.0, 2.0)),
            "90° about the pivot"
        );

        let mut f = Tool::Mirror { first: None };
        f.pick(pt(0.0, 0.0));
        let Outcome::Transform(t) = f.pick(pt(0.0, 3.0)) else {
            panic!()
        };
        assert!(t.mirrors() && t.apply(pt(2.0, 1.0)).approx_eq(pt(-2.0, 1.0)));

        assert_eq!(
            Tool::Scale.pick(pt(4.0, 4.0)),
            Outcome::AskScale(pt(4.0, 4.0))
        );

        let mut d = Tool::Duplicate { base: None };
        d.pick(pt(0.0, 0.0));
        assert_eq!(d.pick(pt(20.0, 0.0)), Outcome::AskDuplicate(pt(20.0, 0.0)));
    }

    #[test]
    fn stretching_takes_a_window_then_base_and_target() {
        let mut s = Tool::Stretch {
            corner: None,
            window: None,
            base: None,
        };
        s.pick(pt(5.0, -1.0));
        assert_eq!(s.prompt(), "Pick the opposite corner");
        s.pick(pt(12.0, 12.0));
        assert_eq!(s.prompt(), "Pick the base point");
        s.pick(pt(10.0, 0.0));
        assert_eq!(
            s.pick(pt(15.0, 0.0)),
            Outcome::Stretch {
                window: Rect::from_corners(pt(5.0, -1.0), pt(12.0, 12.0)),
                d: pt(5.0, 0.0)
            }
        );
    }

    #[test]
    fn pasting_aligns_with_the_original_on_x_or_y() {
        let mut p = Tool::Place {
            anchor: pt(10.0, 10.0),
            align: Align::Horizontal,
        };
        assert_eq!(p.pick(pt(30.0, 17.0)), Outcome::Place(pt(20.0, 0.0)));
        let mut v = Tool::Place {
            anchor: pt(10.0, 10.0),
            align: Align::Vertical,
        };
        assert_eq!(v.pick(pt(30.0, 17.0)), Outcome::Place(pt(0.0, 7.0)));
    }
}
