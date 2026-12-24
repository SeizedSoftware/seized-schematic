//! Working in the 3D view with the mouse (T14.8, ADR-0236; spec P3D-012…016, P3D-022…025,
//! P3D-036, P3D-039, P3D-040): the commands that pick in the view, their preview and options,
//! and the menus above the view that start them.

use eframe::egui;
use seized_core::arrange3d::{self as ar, Handle, PlacingMode, Target};
use seized_core::collision3d as c3;
use seized_core::devices3d as d3;
use seized_core::edit3d as e3;
use seized_core::logic3d::{self as lg, Kind};
use seized_core::mechanics3d::{self as m3, DistanceReference, LengthHandle, LengthKind};
use seized_core::object::{Document, Object, ObjectId};
use seized_core::placement3d as p3;
use seized_core::route3d;
use seized_core::routing3d as r3;
use seized_core::view3d_settings as vs;
use seized_geom::model3d::{Quat, Rigid};
use seized_geom::pick3d::SnapKind;
use seized_geom::view3d::{Vec3, v3};

use crate::collision3d_ui::TARGET_COLOR;
use crate::copper_commands3d_ui::{self as cc, Copper, CopperTools};
use crate::i18n::I18n;
use crate::mechanics3d_ui::{Corner, FromPart, part_option};
use crate::pick3d_ui::{
    HOVER_COLOR, LINE_COLOR, Limits, PREVIEW_COLOR, Pick, REFUSED_COLOR, SNAP_COLOR, Want,
    aid_marks, box_marks, line, on_grid, surface_marks,
};
use crate::state::AppState;
use crate::viewport3d::{Click, Mark3d, Only};
use crate::wiring_commands3d_ui::{self as wc, Wiring, WiringTools};

/// A command that picks in the 3D view.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    Devices,
    Length(LengthKind),
    AdoptLength,
    PlaceCentred,
    Enclosure,
    Panel,
    Busbars,
    LockedArea,
    RestrictedArea,
    Cutout,
    CutoutPattern,
    InsertMacro,
    Move,
    Copy,
    Rotate,
    ChangeLength,
    Fit,
    LineUpEnd,
    Unite,
    /// The handle of the 3D macro being saved, for its dialog (P3D-044).
    MacroHandle,
    AuxiliaryLine,
    ParallelLine,
    Measure,
    Surface,
    Area,
    /// A handle, mounting point or base point.
    Point(Kind),
    MountingLine,
    MountingGrid,
    AdjustX,
    AdjustY,
    /// The sides of a mounting surface, or of the field it is machined to.
    SurfaceSize,
    FieldSize,
    /// The sides of a locked area (P3D-020, P3D-021).
    AreaSize,
    Exchange,
    Activate,
    /// Routing (T14.9, ADR-0239).
    RoutingPath,
    PathProperties,
    DefinePoint,
    PointDirection,
    /// Route control, routing aids and pipe bending (T14.10, ADR-0243).
    Wiring(Wiring),
    /// Bent copper busbars (T14.13, ADR-0252).
    Copper(Copper),
    /// Assign a segment to an item (PRE-021); started in the pre-planning navigator.
    AssignSegment,
}

/// The nearest way to turn an item is a right angle.
const QUARTER: f64 = 90.0;

impl Command {
    /// Whether `options_ui` has fields for it.
    fn has_options(self) -> bool {
        if let Command::Wiring(w) = self {
            return w.has_options();
        }
        if let Command::Copper(c) = self {
            return c.has_options();
        }
        matches!(
            self,
            Command::Devices
                | Command::Length(_)
                | Command::Enclosure
                | Command::Panel
                | Command::Busbars
                | Command::LockedArea
                | Command::RestrictedArea
                | Command::InsertMacro
                | Command::Cutout
                | Command::CutoutPattern
                | Command::Move
                | Command::Copy
                | Command::Rotate
                | Command::Measure
                | Command::Point(_)
                | Command::MountingGrid
                | Command::RoutingPath
                | Command::DefinePoint
        )
    }

    /// Whether the offset of the options counts for its point `n`.
    fn has_offset(self, n: usize) -> bool {
        if let Command::Wiring(w) = self {
            return w.has_offset();
        }
        matches!(
            (self, n),
            (
                Command::RoutingPath
                    | Command::Point(_)
                    | Command::LockedArea
                    | Command::RestrictedArea,
                _
            ) | (Command::DefinePoint, 1)
        )
    }

    /// What it picks, in order, with the prompt of each step.
    fn steps(self) -> &'static [(Want, &'static str)] {
        use Want::*;
        match self {
            Command::Wiring(w) => w.steps(),
            Command::Copper(c) => c.steps(),
            Command::Devices => &[(Surface, "Pick where the devices go")],
            Command::Length(_) | Command::Busbars => &[
                (Surface, "Pick the start point"),
                (Surface, "Pick the end point"),
            ],
            Command::AdoptLength => &[
                (LengthItem, "Pick a rail or duct whose length to adopt"),
                (Surface, "Pick where the new one goes"),
            ],
            Command::PlaceCentred => &[
                (LengthItem, "Pick a rail or duct whose length to adopt"),
                (LengthItem, "Pick the rail or duct on the other side"),
            ],
            Command::Enclosure | Command::Panel => &[(Ground, "Pick where it stands")],
            Command::LockedArea | Command::RestrictedArea => &[
                (Surface, "Pick a corner"),
                (Surface, "Pick the opposite corner"),
            ],
            Command::Cutout | Command::CutoutPattern | Command::InsertMacro => {
                &[(Surface, "Pick the insertion point")]
            }
            Command::Move | Command::Copy => {
                &[(Point, "Pick the base point"), (Drop, "Pick the target")]
            }
            Command::Rotate => &[(Edge, "Pick an edge or a line as the axis")],
            Command::ChangeLength => &[
                (LengthItem, "Pick a rail or duct near the end to move"),
                (Point, "Pick the new end"),
            ],
            Command::Fit => &[(Point, "Pick the point to end at")],
            Command::LineUpEnd => &[(Point, "Pick an end of the rail")],
            Command::Unite | Command::MacroHandle => &[(Point, "Pick the handle")],
            Command::Measure => &[
                (PointOrEdge, "Pick the first point or edge"),
                (PointOrEdge, "Pick the second point or edge"),
            ],
            Command::AuxiliaryLine | Command::MountingLine => &[
                (Point, "Pick the start point"),
                (Point, "Pick the end point"),
            ],
            Command::ParallelLine => &[
                (Edge, "Pick an edge or a line"),
                (Point, "Pick the point the parallel goes through"),
            ],
            Command::Surface | Command::Area => &[(Face, "Pick a face")],
            Command::Point(_) => &[(Point, "Pick a point of an item")],
            Command::MountingGrid => &[(Surface, "Pick the origin of the grid")],
            Command::AdjustX | Command::AdjustY => &[
                (Surface, "Pick a mounting surface"),
                (Edge, "Pick an edge along the axis"),
            ],
            Command::SurfaceSize | Command::FieldSize => &[
                (Surface, "Pick a mounting surface"),
                (Surface, "Drag a side, or pick it"),
                (Surface, "Pick its new place, or type a change"),
            ],
            Command::AreaSize => &[
                (Surface, "Pick a locked area"),
                (Surface, "Drag a side, or pick it"),
                (Surface, "Pick its new place, or type a change"),
            ],
            Command::Exchange => &[
                (Surface, "Pick a mounting surface"),
                (Surface, "Pick the mounting surface to exchange it with"),
            ],
            Command::Activate => &[(Surface, "Pick a mounting surface")],
            Command::RoutingPath => &[
                (PathPoint, "Pick the start point"),
                (PathPoint, "Pick the end point"),
            ],
            Command::PathProperties => &[(Path, "Pick a routing path")],
            Command::DefinePoint => &[
                (Face, "Pick the face the wires leave from"),
                (Point, "Pick where the connection point lies"),
            ],
            Command::PointDirection => &[
                (
                    ConnectionPoint,
                    "Pick a connection point, or an item for all of its points",
                ),
                (Face, "Pick a face; the wires leave at right angles to it"),
            ],
            Command::AssignSegment => &[(Face, "Pick the item the segment is assigned to")],
        }
    }

    /// Whether it starts again when it is done, until it is cancelled.
    fn repeats(self) -> bool {
        if let Command::Wiring(w) = self {
            return w.repeats();
        }
        matches!(
            self,
            Command::Length(_)
                | Command::AdoptLength
                | Command::LockedArea
                | Command::RestrictedArea
                | Command::Cutout
                | Command::CutoutPattern
                | Command::InsertMacro
                | Command::AuxiliaryLine
                | Command::ParallelLine
                | Command::Measure
                | Command::Surface
                | Command::Point(_)
                | Command::MountingLine
                | Command::SurfaceSize
                | Command::FieldSize
                | Command::AreaSize
                | Command::RoutingPath
                | Command::DefinePoint
                | Command::PointDirection
                | Command::Copper(_)
        )
    }

    /// Whether it puts something new on the mounting surface under the mouse, which the mouse
    /// activates by resting on it (P3D-012).
    fn places(self) -> bool {
        matches!(
            self,
            Command::Devices
                | Command::Length(_)
                | Command::Busbars
                | Command::Enclosure
                | Command::Panel
        )
    }

    /// Whether every step is on the surface of the first.
    fn stays_on_surface(self) -> bool {
        matches!(
            self,
            Command::Length(_) | Command::Busbars | Command::LockedArea | Command::RestrictedArea
        ) || matches!(self, Command::Wiring(w) if w.stays_on_surface())
            || self.moves_sides()
    }

    /// Whether it moves the sides of a rectangle on the surface picked first, one after
    /// another.
    fn moves_sides(self) -> bool {
        matches!(
            self,
            Command::SurfaceSize | Command::FieldSize | Command::AreaSize
        )
    }

    /// Whether it works on the selected items.
    fn needs_selection(self) -> bool {
        matches!(
            self,
            Command::Move
                | Command::Copy
                | Command::Rotate
                | Command::Fit
                | Command::LineUpEnd
                | Command::Unite
        ) || matches!(self, Command::Wiring(w) if w.needs_selection())
    }

    fn edits(self) -> bool {
        if let Command::Wiring(w) = self {
            return w.edits();
        }
        !matches!(
            self,
            Command::Measure | Command::Activate | Command::PathProperties
        )
    }
}

/// What a running command follows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Held {
    /// Clicks.
    Not,
    /// Dragging the selection: it ends with the button.
    Dragged,
    /// Devices dragged here from a navigator: it ends with the button, or outside the view.
    Dropped,
}

/// The command running in the 3D view.
#[derive(Debug, Clone, PartialEq)]
pub struct Running {
    pub command: Command,
    pub picks: Vec<Pick>,
    /// The first of two points whose middle is picked (Ctrl).
    half: Option<Pick>,
    /// The devices still to place.
    devices: Vec<d3::Unit>,
    /// The items it works on.
    pub(crate) items: Vec<ObjectId>,
    /// The auxiliary lines and mounting aids moved, duplicated or turned with them.
    aids: Vec<ObjectId>,
    held: Held,
    /// What the mouse is over.
    pub under: Option<Pick>,
}

#[cfg(test)]
impl Running {
    pub fn items(&self) -> &[ObjectId] {
        &self.items
    }
}

/// The mouse commands' state and options.
#[derive(Debug, Default)]
pub struct Tools3d {
    pub running: Option<Running>,
    pub arrangement: ar::Arrangement,
    /// How many devices of a row one click places; all of them when not set (P3D-013).
    pub quantity: Option<usize>,
    /// The device placed last while others of its row are still in hand: its surface, where
    /// it stands on it and what it takes up.
    row_end: Option<(ObjectId, Rigid, ar::Footprint)>,
    /// Lines run along the axes of their surface only.
    pub free_angle: bool,
    /// Extended handle logic is switched off: devices whose handle permits certain mounting
    /// points only are placed freely as well (P3D-013).
    pub free_handles: bool,
    /// The mounting surface with grids that was clicked, and the grid to whose crossings
    /// devices on it are kept; none to place them freely (P3D-030).
    pub snap_on: Option<(ObjectId, Option<ObjectId>)>,
    /// The placements to update that wait for the user's answer, and whether to go on without
    /// asking (P3D-041).
    pub updating: Option<Vec<ObjectId>>,
    pub update_unasked: bool,
    /// The sizes typed for the devices in hand, and the dialog asking for them (P3D-018).
    pub(crate) sizes: std::collections::HashMap<d3::Unit, crate::devices3d_ui::Size>,
    pub asking: Option<crate::devices3d_ui::AskDimensions>,
    /// Where the connections of the devices in hand end on those placed already, by device
    /// (P3D-006), and whether they are not to be shown.
    ends: std::collections::HashMap<ObjectId, Vec<Vec3>>,
    pub hide_connections: bool,
    /// Panels and enclosures are hung below the item they are put on, else they stand free in
    /// the layout space (P3D-013).
    pub in_hierarchy: bool,
    /// Increments and numbers of lines of a new mounting grid (P3D-030).
    pub grid: GridUi,
    /// How far a handle, mounting point or base point being defined is turned about the
    /// direction out of its face, in degrees (P3D-029, P3D-032).
    pub point_angle: f64,
    /// Added to the points picked for routing paths, connection points and mounting aids
    /// (RTE-013, P3D-035, P3D-032).
    pub offset: (f64, f64, f64),
    /// The designation of the next connection point; empty: the next free one.
    pub designation: String,
    /// The part selection for what is placed next.
    pub part_chooser: Option<(FromPart, Box<crate::parts_editor::PartsEditor>)>,
    /// The input box with the value typed for the current step, and where the mouse was last.
    pub input: Option<crate::coord_input::InputBox>,
    input_at: Option<egui::Pos2>,
    resting: Option<Rest>,
    /// The mounting surface the mouse activated by resting on it: it stays on that one until
    /// the command ends, another node is gone to or it is released (P3D-012).
    pub held_surface: Option<ObjectId>,
    /// The placing command that waits while a mounting surface is defined (P3D-027).
    suspended: Option<Running>,
    pub merging: Option<Merging>,
    /// The mounting surface chosen with Tab for an exchange (P3D-042).
    pub(crate) previewed: Option<ObjectId>,
    /// The Alt+click list: the items at a spot, and where on the screen.
    pub list: Option<(Vec<ObjectId>, egui::Pos2)>,
    /// The list to choose from where several mounting surfaces were clicked (P3D-018).
    pub coinciding: Option<Coinciding>,
    /// What the devices being placed look like where their part has a 3D macro (P3D-018), read
    /// once for the preview.
    pub(crate) bodies: std::collections::HashMap<d3::Unit, crate::macro3d_ui::DeviceBody>,
    /// What Insert 3D macro places (P3D-044).
    pub(crate) macro_in_hand: Option<crate::macro3d_ui::MacroInHand>,
    /// The drilling patterns chosen above the view (P3D-018).
    pub(crate) patterns: crate::devices3d_ui::ChosenPatterns,
    /// The last measurement, drawn until the next command.
    pub(crate) measured: Option<(Pick, Pick)>,
    /// The window with its values was closed; measuring goes on.
    measure_hidden: bool,
    /// Of the commands for routes and routing aids (ADR-0243).
    pub wiring: WiringTools,
    /// Of the commands for copper busbars (ADR-0252).
    pub copper: CopperTools,
}

/// The mounting surface the mouse rests on while something is placed (P3D-012).
#[derive(Debug, Clone, Copy, PartialEq)]
struct Rest {
    /// None right after a click, until the mouse moves: it now lies on what was just placed.
    surface: Option<ObjectId>,
    /// Where on the screen, and since when (s).
    at: egui::Pos2,
    since: f64,
}

/// The question before a mounting surface is defined on a face that shares its plane with
/// others (P3D-027).
#[derive(Debug, Clone, PartialEq)]
pub struct Merging {
    pub item: ObjectId,
    /// The face picked, then the others.
    pub faces: Vec<usize>,
}

impl Tools3d {
    /// How what `command` holds is placed.
    fn arrangement_of(&self, command: Command) -> &ar::Arrangement {
        match &self.macro_in_hand {
            Some(m) if command == Command::InsertMacro => &m.arrangement,
            _ => &self.arrangement,
        }
    }

    fn arrangement_of_mut(&mut self, command: Command) -> &mut ar::Arrangement {
        match &mut self.macro_in_hand {
            Some(m) if command == Command::InsertMacro => &mut m.arrangement,
            _ => &mut self.arrangement,
        }
    }

    /// The handle that the 3D macro held by `r`, or of the device in hand, defines.
    fn handle_of(&self, r: &Running) -> Option<&d3::BodyHandle> {
        let body = match r.command {
            Command::InsertMacro => &self.macro_in_hand.as_ref()?.body,
            _ => self.bodies.get(r.devices.first()?)?,
        };
        body.body.handle.as_ref()
    }
}

/// A pick with more than one meaning: on each of the mounting surfaces where it lies.
#[derive(Debug, Clone, PartialEq)]
pub struct Coinciding {
    pub picks: Vec<Pick>,
    pub chosen: usize,
    /// Where on the screen the list stands.
    pub at: egui::Pos2,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GridUi {
    pub increments: (f64, f64),
    pub lines: (u32, u32),
}

impl Default for GridUi {
    fn default() -> Self {
        GridUi {
            increments: (25.0, 25.0),
            lines: (0, 0),
        }
    }
}

/// Every action of the 3D view: id, label, description, key, and the command it starts.
type Entry = (
    &'static str,
    &'static str,
    &'static str,
    Option<&'static str>,
    Command,
);

const COMMANDS: &[Entry] = &[
    (
        "view3d.place_devices",
        "Place devices",
        "Place the devices selected in the 3D mounting layout navigator with the mouse",
        None,
        Command::Devices,
    ),
    (
        "view3d.mounting_rail",
        "Mounting rail",
        "Place a mounting rail by two points of a mounting surface",
        None,
        Command::Length(LengthKind::MountingRail),
    ),
    (
        "view3d.wire_duct",
        "Wire duct",
        "Place a wire duct by two points of a mounting surface",
        None,
        Command::Length(LengthKind::WireDuct),
    ),
    (
        "view3d.c_rail",
        "C rail",
        "Place a C rail by two points of a mounting surface",
        None,
        Command::Length(LengthKind::CRail),
    ),
    (
        "view3d.user_rail",
        "User-defined rail",
        "Place a user-defined rail by two points of a mounting surface",
        None,
        Command::Length(LengthKind::UserRail),
    ),
    (
        "view3d.wiring_comb",
        "Wiring comb",
        "Place a wiring comb by two points of a mounting surface",
        None,
        Command::Length(LengthKind::WiringComb),
    ),
    (
        "view3d.adopt_length",
        "Adopt length",
        "Place a rail or duct as long as another one, beside it",
        None,
        Command::AdoptLength,
    ),
    (
        "view3d.place_centred",
        "Place centred",
        "Place a rail or duct as long as another one, half way between that one and a second",
        None,
        Command::PlaceCentred,
    ),
    (
        "view3d.enclosure",
        "Enclosure",
        "Place an enclosure with its mounting panel in the layout space",
        None,
        Command::Enclosure,
    ),
    (
        "view3d.panel",
        "Free mounting panel",
        "Place a mounting panel without an enclosure in the layout space",
        None,
        Command::Panel,
    ),
    (
        "view3d.busbars",
        "Busbar system",
        "Place a busbar system on a mounting surface",
        None,
        Command::Busbars,
    ),
    (
        "view3d.insert_macro",
        "Insert 3D macro",
        "Choose a 3D macro and insert it onto mounting surfaces with the mouse",
        None,
        Command::InsertMacro,
    ),
    (
        "view3d.locked_area",
        "Locked area",
        "Draw an area of a mounting surface in which nothing may be placed",
        None,
        Command::LockedArea,
    ),
    (
        "view3d.restricted_area",
        "Restricted cut-out area",
        "Draw an area of a mounting surface in which nothing may be cut out",
        None,
        Command::RestrictedArea,
    ),
    (
        "view3d.area_size",
        "Change size of locked area",
        "Move the sides of a locked area or a restricted cut-out area",
        None,
        Command::AreaSize,
    ),
    (
        "view3d.cutout",
        "Cut-out",
        "Place cut-outs on a mounting surface",
        None,
        Command::Cutout,
    ),
    (
        "view3d.cutout_pattern",
        "From drilling pattern",
        "Place the cut-outs of a drilling pattern on a mounting surface",
        None,
        Command::CutoutPattern,
    ),
    (
        "view3d.move",
        "Move",
        "Move the selected items: base point, target",
        Some("V"),
        Command::Move,
    ),
    (
        "view3d.duplicate",
        "Duplicate",
        "Copy the selected items: base point, target; several copies keep the distance",
        Some("D"),
        Command::Copy,
    ),
    (
        "view3d.rotate",
        "Rotate around axis",
        "Turn the selected items about an edge or a line",
        None,
        Command::Rotate,
    ),
    (
        "view3d.change_length",
        "Change length",
        "Lengthen or shorten a rail or duct at one end",
        None,
        Command::ChangeLength,
    ),
    (
        "view3d.fit",
        "Fit",
        "Make the selected rails and ducts end at a point",
        None,
        Command::Fit,
    ),
    (
        "view3d.line_up_end",
        "Line up against a rail end",
        "Close up the selected items at one end of their rail",
        None,
        Command::LineUpEnd,
    ),
    (
        "view3d.auxiliary_line",
        "Auxiliary line",
        "Draw a line whose ends and crossings are snap points",
        None,
        Command::AuxiliaryLine,
    ),
    (
        "view3d.parallel_line",
        "Parallel auxiliary line",
        "Draw an auxiliary line parallel to an edge or another line through a point",
        None,
        Command::ParallelLine,
    ),
    (
        "view3d.measure",
        "Measure",
        "Measure the distance between two points or edges",
        None,
        Command::Measure,
    ),
    (
        "view3d.mounting_surface",
        "Mounting surface",
        "Define a mounting surface on a face and those in the same plane",
        None,
        Command::Surface,
    ),
    (
        "view3d.placement_area",
        "Define placement area",
        "Define the face an item stands on when it is placed",
        None,
        Command::Area,
    ),
    (
        "view3d.handle",
        "Handle",
        "Define a point an item is placed by",
        None,
        Command::Point(Kind::Handle),
    ),
    (
        "view3d.mounting_point",
        "Mounting point",
        "Define a point handles of other items go to",
        None,
        Command::Point(Kind::MountingPoint),
    ),
    (
        "view3d.base_point",
        "Base point",
        "Define a named base point of an item",
        None,
        Command::Point(Kind::BasePoint),
    ),
    (
        "view3d.mounting_line",
        "Mounting line",
        "Define a line items are placed along",
        None,
        Command::MountingLine,
    ),
    (
        "view3d.mounting_grid",
        "Mounting grid",
        "Define a grid of mounting points on a mounting surface",
        None,
        Command::MountingGrid,
    ),
    (
        "view3d.adjust_x_axis",
        "Adjust X axis",
        "Turn a mounting surface's X axis along an edge",
        None,
        Command::AdjustX,
    ),
    (
        "view3d.adjust_y_axis",
        "Adjust Y axis",
        "Turn a mounting surface's Y axis along an edge",
        None,
        Command::AdjustY,
    ),
    (
        "view3d.surface_size",
        "Change size of mounting surface",
        "Move the sides of a mounting surface",
        None,
        Command::SurfaceSize,
    ),
    (
        "view3d.field_size",
        "Field size",
        "Move the sides of the area of a mounting surface that is machined",
        None,
        Command::FieldSize,
    ),
    (
        "view3d.exchange_surfaces",
        "Exchange mounting surface",
        "Exchange what stands on two mounting surfaces",
        None,
        Command::Exchange,
    ),
    (
        "view3d.activate_surface",
        "Activate directly",
        "Show one mounting surface with what stands on it and place there only",
        None,
        Command::Activate,
    ),
    (
        "view3d.routing_path",
        "Draw routing path",
        "Draw routing paths from point to point, on from the end of the last one until Esc",
        None,
        Command::RoutingPath,
    ),
    (
        "view3d.routing_path_properties",
        "Routing path properties",
        "Give a routing path its cross-section and its length",
        None,
        Command::PathProperties,
    ),
    (
        "view3d.connection_point",
        "Define connection point",
        "Define a connection point of an item by a face and a point",
        None,
        Command::DefinePoint,
    ),
    (
        "view3d.connection_point_direction",
        "Change connection point direction",
        "Make the wires of a connection point, or of all points of an item, leave at right angles to a picked face",
        None,
        Command::PointDirection,
    ),
    (
        "view3d.change_route",
        "Change route",
        "Move connections from one routing path to another: source path, target path, connections",
        None,
        Command::Wiring(Wiring::ChangeRoute),
    ),
    (
        "view3d.entry_point",
        "Entry point into routing path network",
        "Choose where the connections of the selected devices enter the network",
        None,
        Command::Wiring(Wiring::EntryPoint),
    ),
    (
        "view3d.routing_connection",
        "Routing connection",
        "Connect two connection points with a routing connection",
        None,
        Command::Wiring(Wiring::Connection),
    ),
    (
        "view3d.track_network",
        "Track routing path network",
        "Show everything wires can reach from a wire duct, routing path or curve",
        None,
        Command::Wiring(Wiring::Track),
    ),
    (
        "view3d.curve",
        "Curve",
        "Draw a curve by its control points; the space bar ends it",
        None,
        Command::Wiring(Wiring::Curve),
    ),
    (
        "view3d.routing_range",
        "Routing range",
        "Draw a cuboid in which wires run freely by two corners of a mounting surface",
        None,
        Command::Wiring(Wiring::Range),
    ),
    (
        "view3d.wiring_cutout",
        "Wiring cut-out",
        "Draw an opening wires run through by two corners of a mounting surface",
        None,
        Command::Wiring(Wiring::Cutout),
    ),
    (
        "view3d.clamp",
        "Clamp",
        "Place a clamp that holds wires on a mounting surface",
        None,
        Command::Wiring(Wiring::Clamp),
    ),
    (
        "view3d.tie",
        "Tie",
        "Place a tie around the wires of a routing path or curve",
        None,
        Command::Wiring(Wiring::Tie),
    ),
    (
        "view3d.protection",
        "Protection",
        "Place a protection around the wires between two points of routing paths and curves",
        None,
        Command::Wiring(Wiring::Protection),
    ),
    (
        "view3d.control_point",
        "New control point",
        "Add a control point to a curve",
        None,
        Command::Wiring(Wiring::ControlPoint),
    ),
    (
        "view3d.curve_run",
        "Change curve run",
        "Move a control point of a curve along an axis",
        None,
        Command::Wiring(Wiring::CurveRun),
    ),
    (
        "view3d.align_curve",
        "Align curve run tangentially",
        "Make an end of a curve leave parallel to an edge",
        None,
        Command::Wiring(Wiring::AlignCurve),
    ),
    (
        "view3d.aid_size",
        "Change size of range or cut-out",
        "Move a corner of a routing range or wiring cut-out along an axis",
        None,
        Command::Wiring(Wiring::AidSize),
    ),
    (
        "view3d.move_bend",
        "Change bending positions",
        "Move a segment of a piping run with the elbows at its ends",
        None,
        Command::Wiring(Wiring::MoveBend),
    ),
    (
        "view3d.new_bend",
        "New bending position",
        "Pull a new bend out of a segment of a piping run",
        None,
        Command::Wiring(Wiring::NewBend),
    ),
    (
        "view3d.delete_bend",
        "Delete bending position",
        "Take an elbow out of a piping run",
        None,
        Command::Wiring(Wiring::DeleteBend),
    ),
    (
        "view3d.bend_radius",
        "Change bend radius",
        "Give an elbow of a piping run a radius of its own",
        None,
        Command::Wiring(Wiring::BendRadius),
    ),
    (
        "view3d.bend_angle",
        "Change elbow angle",
        "Give an elbow of a piping run an angle other than 90°",
        None,
        Command::Wiring(Wiring::BendAngle),
    ),
    (
        "view3d.optimize_nets",
        "Optimize nets manually",
        "Connect the placements of a net in the order they are clicked",
        None,
        Command::Wiring(Wiring::ManualNet),
    ),
    (
        "view3d.copper_length",
        "Change busbar length",
        "Pick an end of a bent busbar and where it goes, or type how much longer it gets",
        None,
        Command::Copper(Copper::Length),
    ),
    (
        "view3d.copper_angle",
        "Change busbar angle",
        "Turn the legs of a bent busbar about one of its bends",
        None,
        Command::Copper(Copper::Angle),
    ),
    (
        "view3d.copper_positions",
        "Change busbar bending positions",
        "Move a bend or a leg of a busbar along its arrows; both ends stay where they are",
        None,
        Command::Copper(Copper::Positions),
    ),
    (
        "view3d.copper_new_position",
        "New busbar bending position",
        "Bend a busbar at the place picked: over a wide side flat, over a narrow side edgewise",
        None,
        Command::Copper(Copper::NewPosition),
    ),
    (
        "view3d.copper_cut_outs",
        "Update multiple cut-outs",
        "Work out again which cut-outs busbars take over, and give those of a busbar to others",
        None,
        Command::Copper(Copper::CutOuts),
    ),
];

/// The commands on the selected items.
pub const EDIT: &[&str] = &[
    "view3d.move",
    "view3d.duplicate",
    "view3d.rotate_90",
    "view3d.rotate",
    "view3d.change_length",
    "view3d.fit",
    "layout_space.unite",
    "view3d.group",
    "view3d.ungroup",
    "view3d.delete",
    "view3d.interpret",
    "view3d.save_macro",
];

/// The menus above the view and the actions they offer.
/// The actions applying saved views, by tile (P3D-010), for keys of the user's choice.
const SAVED_VIEWS: [(&str, &str); seized_core::saved_views3d::TILES as usize] = [
    ("view3d.saved_view_1", "Use saved view 1"),
    ("view3d.saved_view_2", "Use saved view 2"),
    ("view3d.saved_view_3", "Use saved view 3"),
    ("view3d.saved_view_4", "Use saved view 4"),
    ("view3d.saved_view_5", "Use saved view 5"),
    ("view3d.saved_view_6", "Use saved view 6"),
    ("view3d.saved_view_7", "Use saved view 7"),
    ("view3d.saved_view_8", "Use saved view 8"),
    ("view3d.saved_view_9", "Use saved view 9"),
    ("view3d.saved_view_10", "Use saved view 10"),
];

const MENUS: &[(&str, &[&str])] = &[
    (
        "Place",
        &[
            "view3d.place_devices",
            "view3d.mounting_rail",
            "view3d.wire_duct",
            "view3d.c_rail",
            "view3d.user_rail",
            "view3d.wiring_comb",
            "view3d.adopt_length",
            "view3d.place_centred",
            "view3d.enclosure",
            "view3d.panel",
            "view3d.busbars",
            "view3d.insert_macro",
            "view3d.locked_area",
            "view3d.restricted_area",
            "view3d.area_size",
            "view3d.cutout",
            "view3d.cutout_pattern",
        ],
    ),
    ("Edit", EDIT),
    (
        "Align",
        &[
            "view3d.align_horizontal",
            "view3d.align_vertical",
            "view3d.space_horizontal",
            "view3d.space_vertical",
            "view3d.line_up_left",
            "view3d.line_up_right",
            "view3d.line_up_top",
            "view3d.line_up_bottom",
            "view3d.line_up_end",
            "view3d.align_on_grid",
        ],
    ),
    (
        "Mounting aids",
        &[
            "view3d.mounting_surface",
            "view3d.adjust_x_axis",
            "view3d.adjust_y_axis",
            "view3d.surface_size",
            "view3d.field_size",
            "view3d.placement_area",
            "view3d.handle",
            "view3d.mounting_point",
            "view3d.base_point",
            "view3d.mounting_line",
            "view3d.mounting_grid",
            "view3d.exchange_surfaces",
        ],
    ),
    (
        "Routing",
        &[
            "view3d.routing_path",
            "view3d.routing_path_properties",
            "routing3d.generate",
            "routing3d.delete_automatic",
            "view3d.connection_point",
            "view3d.connection_point_direction",
            "routing3d.direction_automatic",
            "routing3d.direction_up",
            "routing3d.direction_down",
            "routing3d.direction_left",
            "routing3d.direction_right",
            "routing3d.route",
            "routing3d.free_route",
            "routing3d.delete_routes",
            "view.connection_points_3d",
            "view.connection_directions_3d",
            "view.routing_network_3d",
            "view.routing_paths_3d",
            "view.fill_3d",
            "routing3d.fill",
        ],
    ),
    (
        "Routes",
        &[
            "view3d.routing_connection",
            "view3d.change_route",
            "view3d.entry_point",
            "view3d.track_network",
            "routing3d.filter",
            "view3d.move_bend",
            "view3d.new_bend",
            "view3d.delete_bend",
            "view3d.bend_radius",
            "view3d.bend_angle",
            "routing3d.phase_busbars",
            "routing3d.optimize_nets",
            "view3d.optimize_nets",
            "routing3d.undo_net_optimization",
            "routing3d.bundle",
        ],
    ),
    (
        "Routing aids",
        &[
            "view3d.curve",
            "view3d.control_point",
            "view3d.curve_run",
            "view3d.align_curve",
            "view3d.routing_range",
            "view3d.wiring_cutout",
            "view3d.aid_size",
            "view3d.clamp",
            "view3d.tie",
            "view3d.protection",
            "routing3d.check_bundles",
        ],
    ),
    (
        "Copper",
        &[
            "insert.copper_busbar",
            "view3d.copper_length",
            "view3d.copper_angle",
            "view3d.copper_positions",
            "view3d.copper_new_position",
            "view3d.copper_cut_outs",
            "edit.copper_rail",
        ],
    ),
    (
        "Tools",
        &[
            "view3d.measure",
            "view3d.auxiliary_line",
            "view3d.parallel_line",
            "view3d.activate_surface",
            "view3d.only_mounting_panels",
            "view3d.only_doors",
            "view3d.only_copper",
            "view3d.show_all",
            "view3d.simplified",
        ],
    ),
];

/// The items a move of `ids` takes along: an item immovably attached to another, like the
/// door of an enclosure, stands for that one, and what is mounted on a moved item goes with
/// it.
fn to_move(doc: &Document, ids: &[ObjectId]) -> Vec<ObjectId> {
    let mut out: Vec<ObjectId> = Vec::new();
    for id in ids {
        let Some(o) = doc.get(*id) else { continue };
        let mut o = o;
        while let Some(above) = o
            .parent
            .filter(|_| p3::attached(o))
            .and_then(|p| doc.get(p))
            .filter(|p| p3::is_item(p))
        {
            o = above;
        }
        let id = o.id;
        if !out.contains(&id) {
            out.push(id);
        }
    }
    ar::roots(doc, &out)
}

/// Whether item `id` stands in the layout space itself and stays there when it is moved.
pub(crate) fn has_structure(doc: &Document, ids: &[ObjectId]) -> bool {
    ids.iter().filter_map(|id| doc.get(*id)).any(|o| {
        let d = o.text(seized_core::function::DEFINITION_KEY);
        d == m3::ENCLOSURE_DEFINITION || d == m3::MOUNTING_PANEL_DEFINITION
    })
}

/// Whether item `id` hangs below another item.
fn hangs(doc: &Document, id: ObjectId) -> bool {
    let above = doc.get(id).and_then(|o| doc.get(o.parent?));
    above.is_some_and(p3::is_item)
}

/// How many mm the pointer's reach may be for designations of connection points to be drawn.
const LEGIBLE_REACH: f64 = 2.5;

/// A connection point as `plug:designation`, without a plug its designation.
pub(crate) fn designation_of(p: &r3::Point) -> String {
    if p.plug.is_empty() {
        p.designation.clone()
    } else {
        format!("{}:{}", p.plug, p.designation)
    }
}

/// Where wires leaving `at` along `direction` go, as a preview.
fn arrow(at: Vec3, direction: Vec3) -> Mark3d {
    line(vec![at, at + direction * 20.0], PREVIEW_COLOR, 3.0)
}

/// "x y z" as a point.
fn xyz(text: &str) -> Option<Vec3> {
    let v: Vec<f64> = text
        .split_whitespace()
        .map(|t| t.replace(',', ".").parse().ok())
        .collect::<Option<_>>()?;
    match v[..] {
        [x, y, z] if v.iter().all(|n| n.is_finite()) => Some(v3(x, y, z)),
        _ => None,
    }
}

/// `(x, y)` put on the horizontal or the vertical through `from`, whichever is nearer.
fn straight(from: (f64, f64), (x, y): (f64, f64)) -> (f64, f64) {
    if (x - from.0).abs() >= (y - from.1).abs() {
        (x, from.1)
    } else {
        (from.0, y)
    }
}

/// Aids `ids` carried along by `t`, as a preview.
fn carried_marks(doc: &Document, ids: &[ObjectId], t: &Rigid) -> Vec<Mark3d> {
    ids.iter()
        .filter_map(|id| doc.get(*id))
        .flat_map(|o| aid_marks(doc, o, t, PREVIEW_COLOR))
        .collect()
}

/// The box around `points`; none without any.
fn around(points: impl Iterator<Item = Vec3>) -> Option<(Vec3, Vec3)> {
    points.fold(None, |b: Option<(Vec3, Vec3)>, p| {
        let (lo, hi) = b.unwrap_or((p, p));
        Some((
            v3(lo.x.min(p.x), lo.y.min(p.y), lo.z.min(p.z)),
            v3(hi.x.max(p.x), hi.y.max(p.y), hi.z.max(p.z)),
        ))
    })
}

/// The line picked with `edge`, moved so that the spot it was picked at lies at `to`
/// (P3D-039).
fn parallel(edge: &Pick, to: &Pick) -> Result<(Vec3, Vec3), String> {
    let (a, b) = edge.edge.ok_or("Pick an edge")?;
    let by = to.at - edge.at;
    Ok((a + by, b + by))
}

impl AppState {
    /// Starts `command` in the 3D view; one that runs already is given up.
    pub fn start_tool3d(&mut self, command: Command) -> Result<(), String> {
        self.mouse_space()
            .ok_or("Open a layout space in the layout space navigator")?;
        if command == Command::Surface
            && let Some(r) = self
                .tools3d
                .running
                .take_if(|r| r.command.places() && r.held == Held::Not)
        {
            // P3D-027: defined in the middle of placing, which goes on afterwards.
            self.tools3d.input = None;
            self.tools3d.running = Some(Running {
                command,
                picks: Vec::new(),
                half: None,
                devices: Vec::new(),
                under: None,
                ..r.clone()
            });
            self.tools3d.suspended = Some(r);
            return Ok(());
        }
        let moves = matches!(command, Command::Move | Command::Copy);
        let aids = if moves || command == Command::Rotate {
            self.selected_aids_3d()
        } else {
            Vec::new()
        };
        let items = if command.needs_selection() {
            let doc = &self.session().ok_or("no project is open")?.doc;
            let selected = self.selected_items_3d();
            let items = if moves {
                to_move(doc, &selected)
            } else {
                selected
            };
            if items.is_empty() && aids.is_empty() {
                return Err("Select 3D items first".into());
            }
            items
        } else {
            Vec::new()
        };
        let devices = if command == Command::Devices {
            if self.mounting_nav.selected.is_empty() {
                return Err(
                    "Select the devices to place in the 3D mounting layout navigator".into(),
                );
            }
            let devices = self.devices_to_place(&self.mounting_nav.selected);
            if devices.is_empty() {
                return Err("The selected devices are placed already".into());
            }
            devices
        } else {
            Vec::new()
        };
        if command == Command::InsertMacro {
            self.ask_insert_3d_macro();
            return Ok(());
        }
        if command == Command::LineUpEnd && self.rail_ends(&items).is_none() {
            return Err("Select items on a mounting rail or busbar".into());
        }
        if matches!(command, Command::DefinePoint | Command::PointDirection) {
            self.view3d.show_points = true;
            self.view3d.show_directions = true;
        }
        // P3D-028: a group with a handle of its own is picked up by it.
        let handle = moves
            .then(|| e3::held_by(&self.session()?.doc, &self.selected_items_3d()))
            .flatten();
        self.cancel_tool3d();
        self.tools3d.sizes.clear();
        if self.ask_dimensions(&devices, None) {
            return Ok(());
        }
        if let Command::Wiring(w) = command {
            self.wiring_started(w);
        }
        if let Command::Copper(c) = command {
            self.copper_started(c)?;
        }
        self.run_tool3d(command, items, devices, Held::Not);
        if let Some(r) = &mut self.tools3d.running {
            r.aids = aids;
            r.picks.extend(handle.map(Pick::at));
        }
        Ok(())
    }

    /// The 3D macro `m` follows the mouse (P3D-044).
    pub(crate) fn place_in_hand_3d(&mut self, m: crate::macro3d_ui::MacroInHand) {
        self.cancel_tool3d();
        self.tools3d.macro_in_hand = Some(m);
        self.run_tool3d(Command::InsertMacro, Vec::new(), Vec::new(), Held::Not);
    }

    fn run_tool3d(
        &mut self,
        command: Command,
        items: Vec<ObjectId>,
        devices: Vec<d3::Unit>,
        held: Held,
    ) {
        self.tools3d.measured = None;
        self.tools3d.measure_hidden = false;
        self.tools3d.free_handles = false;
        self.tools3d.snap_on = None;
        self.tools3d.row_end = None;
        self.tools3d.in_hierarchy = matches!(command, Command::Move | Command::Copy)
            && self
                .session()
                .is_some_and(|s| items.iter().any(|id| hangs(&s.doc, *id)));
        self.tools3d.input = None;
        self.tools3d.bodies = self.device_bodies(&devices);
        self.connections_in_hand(&devices);
        self.tools3d.running = Some(Running {
            command,
            picks: Vec::new(),
            half: None,
            devices,
            items,
            aids: Vec::new(),
            held,
            under: None,
        });
    }

    /// Places `unit` alone with the next click (PART-023).
    pub(crate) fn place_unit_3d(&mut self, unit: d3::Unit) -> Result<(), String> {
        self.view3d.layout_space.ok_or("Open a layout space")?;
        self.cancel_tool3d();
        self.tools3d.sizes.clear();
        if !self.ask_dimensions(&[unit], None) {
            self.run_tool3d(Command::Devices, Vec::new(), vec![unit], Held::Not);
        }
        Ok(())
    }

    /// Goes on placing `devices` once their `sizes` are typed: with the next click, or at
    /// `dropped`.
    pub(crate) fn place_sized_3d(
        &mut self,
        devices: Vec<d3::Unit>,
        sizes: std::collections::HashMap<d3::Unit, crate::devices3d_ui::Size>,
        dropped: Option<Pick>,
    ) {
        self.tools3d.sizes = sizes;
        let held = dropped.map_or(Held::Not, |_| Held::Dropped);
        self.run_tool3d(Command::Devices, Vec::new(), devices, held);
        if let Some(p) = dropped {
            self.tool3d_pick(p);
        }
    }

    /// Moves or duplicates what the running command holds by the offset from where it is,
    /// without a click (P3D-013: with reference to the original position).
    fn move_by_offset_3d(&mut self) -> Result<(), String> {
        let Some(r) = self.tools3d.running.clone() else {
            return Ok(());
        };
        let (x, y, z) = self.tools3d.offset;
        let by = Pick::at(v3(x, y, z));
        let doc = &self.session().ok_or("no project is open")?.doc;
        let from = Running {
            picks: vec![Pick::at(Vec3::default())],
            ..r
        };
        let (base, target) = self.drop_target(doc, &from, &by).ok_or("Pick the target")?;
        if from.command == Command::Move {
            self.move_3d(&from.items, &from.aids, base, target)?;
        } else {
            let total = self.edit3d_ui.total;
            self.duplicate_3d(&from.items, &from.aids, base, target, total)?;
        }
        // Points and paths defined next use the same fields.
        self.tools3d.offset = (0.0, 0.0, 0.0);
        self.cancel_tool3d();
        Ok(())
    }

    pub fn cancel_tool3d(&mut self) {
        self.tools3d.running = None;
        self.tools3d.suspended = None;
        self.tools3d.merging = None;
        self.release_surface_3d();
        self.tools3d.asking = None;
        self.tools3d.coinciding = None;
        self.tools3d.input = None;
        self.tools3d.previewed = None;
        self.tools3d.macro_in_hand = None;
        self.macro_handle_kept();
        self.wiring_cancelled();
    }

    /// Ends the running command; the placing command it interrupted goes on.
    pub(crate) fn end_tool3d(&mut self) {
        let waiting = self.tools3d.suspended.take();
        self.cancel_tool3d();
        self.tools3d.running = waiting;
    }

    /// Whether a placing command waits for the running one.
    pub(crate) fn placing_waits_3d(&self) -> bool {
        self.tools3d.suspended.is_some()
    }

    /// The mouse is free again to choose a mounting surface (P3D-012).
    pub(crate) fn release_surface_3d(&mut self) {
        self.tools3d.held_surface = None;
        self.tools3d.resting = None;
    }

    /// P3D-012: the mounting surface the mouse has rested on for a second while something is
    /// placed is activated: the mouse stays on it.
    fn rest_3d(&mut self, ui: &egui::Ui, r: &Running) {
        /// How long the mouse rests, s, and how far it may tremble meanwhile, points.
        const REST: f64 = 1.0;
        const TREMBLE: f32 = 3.0;
        let was = self.tools3d.resting.take();
        let waits = r.command.places()
            && r.held == Held::Not
            && self.tools3d.held_surface.is_none()
            && self.view3d.active_surface.is_none()
            && self.tools3d.coinciding.is_none()
            && self.permitted(r).is_none();
        let (Some(c), Some(p), Some(s)) =
            (self.view3d.hover.filter(|_| waits), r.under, self.session())
        else {
            return;
        };
        let was = was.filter(|w| w.at.distance(c.screen) <= TREMBLE);
        if was.is_some_and(|w| w.surface.is_none()) {
            self.tools3d.resting = was;
            return;
        }
        let Some((surface, _)) = p.surface else {
            return;
        };
        // Where several lie the list asks for one (P3D-018).
        if self.surfaces_there(&s.doc, &p).len() > 1 {
            return;
        }
        let now = ui.input(|i| i.time);
        let rest = was.filter(|w| w.surface == Some(surface)).unwrap_or(Rest {
            surface: Some(surface),
            at: c.screen,
            since: now,
        });
        let left = rest.since + REST - now;
        if left <= 0.0 {
            self.tools3d.held_surface = Some(surface);
        } else {
            self.tools3d.resting = Some(rest);
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_secs_f64(left));
        }
    }

    /// The step the running command `r` is at: what it picks, and its prompt.
    fn step_3d(&self, r: &Running) -> Option<(Want, &'static str)> {
        match r.command {
            Command::Wiring(w) => self.wiring_step(w, r),
            c => c.steps().get(r.picks.len()).copied(),
        }
    }

    /// What limits the next pick of the running command.
    pub(crate) fn limits_3d(&self, r: &Running) -> Limits {
        let mut l = Limits::default();
        if r.command.places() {
            l.surface = self.tools3d.held_surface;
        }
        if r.command.stays_on_surface()
            && let Some((surface, _)) = r.picks.first().and_then(|p| p.surface)
        {
            l.surface = Some(surface);
        }
        let (Command::Move | Command::Copy, Some(base), Some(s)) =
            (r.command, r.picks.first(), self.session())
        else {
            return l;
        };
        l.without = r.items.iter().flat_map(|id| s.doc.subtree(*id)).collect();
        // Moved along what they stand on, else over the ground.
        let normal = r
            .items
            .first()
            .and_then(|id| ar::carrier(&s.doc, s.doc.get(*id)?))
            .map_or(v3(0.0, 0.0, 1.0), |c| {
                lg::world(&s.doc, c).apply_direction(v3(0.0, 0.0, 1.0))
            });
        l.from = Some((base.at, normal));
        l
    }

    /// What the mouse at `c` picks for the running command's step.
    fn under_mouse(&self, r: &Running, c: &Click) -> Option<Pick> {
        let (mut want, _) = self.step_3d(r)?;
        let hangs = self.tools3d.in_hierarchy;
        if hangs && want == Want::Ground {
            want = Want::Surface;
        }
        let doc = &self.session()?.doc;
        if let Some(names) = self.permitted(r) {
            let ray = c.ray();
            let near = self.points_named(doc, &names).into_iter();
            return near
                .map(|p| (ray.beside(p.at), p))
                .filter(|((_, beside), _)| *beside <= self.view3d.reach())
                .min_by(|((_, a), _), ((_, b), _)| a.total_cmp(b))
                .map(|(_, p)| p);
        }
        let mut p = match want {
            Want::Wiring(target) => self.wiring_pick(r, target, c)?,
            Want::Copper(target) => self.copper_pick(r, target, c)?,
            _ => self.pick_3d(want, c, &self.limits_3d(r))?,
        };
        if let Command::Wiring(w) = r.command {
            p = self.wiring_adjust(w, r, p, c);
        }
        if want == Want::Drop && !hangs && has_structure(doc, &r.items) {
            // A panel or enclosure is hung on another one only when asked to.
            p = Pick {
                at: self.pick_3d(Want::Ground, c, &self.limits_3d(r))?.at,
                surface: None,
                ..p
            };
        }
        if let Some((s, _)) = p.surface.filter(|_| r.command == Command::Exchange) {
            // On a device: the spot of the surface below it.
            let below = doc.get(crate::collision3d_ui::below_device(doc, s))?;
            let w = lg::world(doc, below);
            let at = w.inverse().apply(p.at);
            p.item = below.parent;
            p.surface = Some((below.id, (at.x, at.y)));
            p.at = w.apply(v3(at.x, at.y, 0.0));
        }
        if let (Command::Length(_) | Command::Busbars, Some((_, from)), Some((s, at))) = (
            r.command,
            r.picks.first().and_then(|p| p.surface),
            p.surface,
        ) && !self.tools3d.free_angle
        {
            let at = straight(from, at);
            p.surface = Some((s, at));
            p.at = lg::world(doc, doc.get(s)?).apply(v3(at.0, at.1, 0.0));
        }
        if let Some(half) = &r.half {
            p = half.half_way(&p);
        }
        if let (Command::Devices | Command::InsertMacro, Some((surface, Some(grid))), Some((s, _))) =
            (r.command, self.tools3d.snap_on, p.surface)
            && s == surface
        {
            p = on_grid(doc, doc.get(grid)?, &p, f64::INFINITY)?;
        }
        Some(p)
    }

    /// `p`, picked for the running command's step, with the offset of its options.
    fn offset_3d(&self, r: &Running, p: Pick) -> Pick {
        let (x, y, z) = self.tools3d.offset;
        if (x, y, z) == (0.0, 0.0, 0.0) || !r.command.has_offset(r.picks.len()) {
            return p;
        }
        // Along the surface when the command stays on it.
        if r.command.stays_on_surface()
            && let Some((id, (sx, sy))) = p.surface
            && let Some(s) = self.session()
            && let Some(surface) = s.doc.get(id)
        {
            let at = (sx + x, sy + y);
            return Pick {
                at: lg::world(&s.doc, surface).apply(v3(at.0, at.1, 0.0)),
                surface: Some((id, at)),
                ..p
            };
        }
        Pick {
            at: p.at + v3(x, y, z),
            ..p
        }
    }

    /// A click while a command runs: its next pick, with Ctrl the first of two points whose
    /// middle it is.
    pub(crate) fn tool3d_click(&mut self, c: &Click) {
        self.tools3d.coinciding = None;
        let Some(mut r) = self.tools3d.running.take() else {
            return;
        };
        match self.under_mouse(&r, c) {
            Some(p) if c.ctrl && r.half.is_none() => r.half = Some(p),
            Some(p) => {
                let p = self.offset_3d(&r, p);
                r.half = None;
                let picks = self.coinciding_3d(&r, &p);
                self.tools3d.running = Some(r);
                if self.list_points(&p, c.screen) {
                    return;
                }
                if picks.len() > 1 {
                    self.tools3d.coinciding = Some(Coinciding {
                        picks,
                        chosen: 0,
                        at: c.screen,
                    });
                } else {
                    self.tools3d.resting = Some(Rest {
                        surface: None,
                        at: c.screen,
                        since: 0.0,
                    });
                    self.tool3d_pick(p);
                }
                return;
            }
            None => self.status = self.i18n.tr("There is nothing to pick here").to_string(),
        }
        self.tools3d.running = Some(r);
    }

    /// Takes `p` as the running command's next pick; the last one carries it out. When that
    /// fails the pick is given back and the command goes on.
    pub(crate) fn tool3d_pick(&mut self, p: Pick) {
        let Some(mut r) = self.tools3d.running.take() else {
            return;
        };
        // Dragged into the view, their size could not be asked for before.
        if r.held == Held::Dropped && self.ask_dimensions(&r.devices, Some(p)) {
            return;
        }
        r.picks.push(p);
        self.tools3d.previewed = None;
        if r.command == Command::AreaSize && self.sides_of(&r).is_none() {
            self.status = self.i18n.tr("There is no locked area here").to_string();
            r.picks.clear();
            self.tools3d.running = Some(r);
            return;
        }
        if r.command.moves_sides() {
            // A side dragged is put down, the command goes on.
            r.held = Held::Not;
        }
        self.tools3d.input = None;
        let complete = match r.command {
            Command::Wiring(w) => self.wiring_complete(w, &r),
            c => r.picks.len() >= c.steps().len(),
        };
        if !complete {
            self.tools3d.running = Some(r);
            return;
        }
        match self.finish_tool3d(&r) {
            Ok(()) if self.tools3d.suspended.is_some() && self.tools3d.merging.is_none() => {
                self.end_tool3d();
            }
            Ok(()) => {
                let placed = match r.command {
                    Command::Devices => self.devices_per_click(&r),
                    _ => r.devices.len(),
                };
                r.devices.drain(..placed);
                let more = !r.devices.is_empty();
                if (r.command.repeats() || more) && r.held == Held::Not {
                    // RTE-013: a path goes on where the last one ended.
                    let last = r.picks.pop().filter(|_| r.command == Command::RoutingPath);
                    // The next side is one of the same surface.
                    r.picks.truncate(match r.command {
                        Command::Copper(c) => c.keeps(),
                        c => usize::from(c.moves_sides()),
                    });
                    r.picks.extend(last);
                    self.connections_in_hand(&r.devices);
                    self.tools3d.running = Some(r);
                }
            }
            Err(e) => {
                self.status = e;
                if r.held == Held::Not {
                    r.picks.pop();
                    self.tools3d.running = Some(r);
                }
            }
        }
    }

    /// A value typed for the running command's step: a point of the surface or, after the
    /// first pick, a distance from it, "angle<length", or one number: a length towards the
    /// mouse, a turning angle, a change of length.
    pub(crate) fn tool3d_type(&mut self, text: &str) -> Result<(), String> {
        use crate::coord_input::{Entry, parse_entry};
        let r = self.tools3d.running.clone().ok_or("No command runs")?;
        if self.wiring_type(&r, text)? || self.copper_type(&r, text)? {
            return Ok(());
        }
        let (want, _) = self.step_3d(&r).ok_or("No command runs")?;
        let doc = &self.session().ok_or("no project is open")?.doc;
        if let Some(p) = xyz(text).filter(|_| matches!(want, Want::Point | Want::PathPoint)) {
            // A connection point's in its item's coordinates, others from the first pick.
            let first = r.picks.first();
            let item = first.and_then(|q| q.item).and_then(|id| doc.get(id));
            let at = match (r.command, item) {
                (Command::DefinePoint, Some(o)) => p3::world(doc, o).apply(p),
                _ => first.map_or(Vec3::default(), |q| q.at) + p,
            };
            self.tool3d_pick(Pick {
                item: first.and_then(|q| q.item),
                ..Pick::at(at)
            });
            return Ok(());
        }
        let entry = parse_entry(text)?;
        if r.command == Command::Rotate {
            let Entry::Number(angle) = entry else {
                return Err("Enter an angle".into());
            };
            self.edit3d_ui.angle = angle;
            return Ok(());
        }
        let first = r.picks.first();
        if let (Command::ChangeLength, Some(p), Entry::Number(by)) = (r.command, first, entry) {
            let id = p.item.ok_or("Pick a rail or duct")?;
            let near_start = self.near_start(doc, id, p.at);
            let length = m3::length_of(doc.get(id).ok_or("the item no longer exists")?);
            self.change_length_3d(id, length + by, near_start)?;
            self.cancel_tool3d();
            return Ok(());
        }
        if r.command.moves_sides() {
            let (Entry::Number(by), Some(side)) = (entry, self.held_side(&r)) else {
                return Err("Pick a side, then type by how much it moves out".into());
            };
            let (id, limits) = self.sides_of(&r).ok_or("Pick a side")?;
            self.set_sides(r.command, id, limits.grown(side, by))?;
            if let Some(r) = &mut self.tools3d.running {
                r.picks.truncate(1);
            }
            return Ok(());
        }
        // The axes the values count in: the surface's, else the layout space's.
        let surface = match want {
            Want::Surface | Want::Drop => first
                .and_then(|p| p.surface)
                .or(r.under.and_then(|p| p.surface))
                .map(|s| s.0)
                .or(self.view3d.active_surface),
            _ => None,
        };
        let frame = surface.and_then(|s| doc.get(s)).map(|s| lg::world(doc, s));
        if want == Want::Surface && frame.is_none() {
            return Err("Move the mouse over the mounting surface the point is on".into());
        }
        let frame = frame.unwrap_or(Rigid::IDENTITY);
        let start = first.map_or(Vec3::default(), |p| frame.inverse().apply(p.at));
        let by = match entry {
            Entry::Point(p) => v3(p.x, p.y, 0.0),
            Entry::Polar { angle, length } => {
                let a = angle.to_radians();
                v3(a.cos() * length, a.sin() * length, 0.0)
            }
            Entry::Number(length) => {
                let under = r.under.ok_or("Point the mouse in the direction first")?;
                let d = frame.inverse().apply(under.at) - start;
                if d.length() < 1e-6 {
                    return Err("Point the mouse in the direction first".into());
                }
                d.normalized() * length
            }
        };
        let local = start + by;
        let at = frame.apply(local);
        self.tool3d_pick(Pick {
            at,
            item: first.and_then(|p| p.item),
            surface: surface.map(|s| (s, (local.x, local.y))),
            normal: frame.apply_direction(v3(0.0, 0.0, 1.0)),
            ..Pick::at(at)
        });
        Ok(())
    }

    /// What the running command `r` moves the sides of, a surface or a locked area on it, and
    /// where they are.
    fn sides_of(&self, r: &Running) -> Option<(ObjectId, lg::Limits)> {
        let (surface, at) = r.picks.first()?.surface?;
        match r.command {
            Command::AreaSize => self.area_at(surface, at),
            c => Some((
                surface,
                self.surface_limits(surface, c == Command::FieldSize)?,
            )),
        }
    }

    /// The sides of `id`, which `command` moves, are now at `to`.
    fn set_sides(&mut self, command: Command, id: ObjectId, to: lg::Limits) -> Result<(), String> {
        match command {
            Command::AreaSize => self.resize_area_3d(id, to),
            c => self.limit_surface(id, to, c == Command::FieldSize),
        }
    }

    /// The side that the running command `r` moves.
    fn held_side(&self, r: &Running) -> Option<lg::Side> {
        let (_, at) = r.picks.get(1)?.surface?;
        Some(self.sides_of(r)?.1.nearest(at))
    }

    /// The rectangle with the side the running command `r` moves at `to`.
    fn side_moved(&self, r: &Running, to: &Pick) -> Option<lg::Limits> {
        let side = self.held_side(r)?;
        Some(self.sides_of(r)?.1.moved(side, to.surface?.1))
    }

    /// The four lines around what the sides are moved of, and the one under the mouse.
    fn side_marks(&self, doc: &Document, r: &Running, p: Option<&Pick>) -> Vec<Mark3d> {
        let Some(surface) = r.picks.first().and_then(|p| doc.get(p.surface?.0)) else {
            return Vec::new();
        };
        let w = lg::world(doc, surface);
        let moved = p.and_then(|p| self.side_moved(r, p));
        let Some(limits) = moved.or(self.sides_of(r).map(|s| s.1)) else {
            return Vec::new();
        };
        let c = limits.corners().map(|(x, y)| w.apply(v3(x, y, 0.0)));
        let side = match self.held_side(r) {
            Some(side) => Some(side),
            None => p.and_then(|p| Some(limits.nearest(p.surface?.1))),
        };
        [
            (lg::Side::Bottom, 0, 1),
            (lg::Side::Right, 1, 2),
            (lg::Side::Top, 2, 3),
            (lg::Side::Left, 3, 0),
        ]
        .map(|(s, a, b)| {
            let (color, width) = if side == Some(s) {
                (SNAP_COLOR, 4.0)
            } else {
                (PREVIEW_COLOR, 2.0)
            };
            line(vec![c[a], c[b]], color, width)
        })
        .into()
    }

    /// Whether `p` lies nearer the start of length-variable item `id` than its end.
    fn near_start(&self, doc: &Document, id: ObjectId, p: Vec3) -> bool {
        doc.get(id)
            .and_then(|o| e3::length_ends(doc, o))
            .is_some_and(|(a, b)| (p - a).length() < (p - b).length())
    }

    /// Where the picks of a move put the items.
    fn drop_target(&self, doc: &Document, r: &Running, to: &Pick) -> Option<(Vec3, Target)> {
        let base = r.picks.first()?.at;
        let Some((id, mut at)) = to.surface else {
            let by = to.at - base;
            let taken_off = !self.tools3d.in_hierarchy
                && has_structure(doc, &r.items)
                && r.items.iter().any(|id| hangs(doc, *id));
            let space = self.view3d.layout_space.filter(|_| taken_off);
            return Some((
                base,
                space.map_or(Target::By(by), |space| Target::Free(space, by)),
            ));
        };
        // Across a rail the item is held by its middle, wherever it was picked up.
        if let Some(centre) = ar::centre_line(doc, doc.get(id)?)
            && let Some(o) = r.items.first().and_then(|id| doc.get(*id))
            && let Some(from) = ar::carrier(doc, o)
            && let Some((lo, hi)) = ar::box_on(doc, from, o, &|o| self.item_bounds(doc, o))
        {
            let held = lg::world(doc, from).inverse().apply(base).y;
            at.1 = centre + held - (lo.1 + hi.1) / 2.0;
        }
        Some((base, Target::Surface(id, at)))
    }

    /// The arrangement of what is placed on `surface`: on a rail, held by its middle; by `aid`,
    /// turned as it is.
    fn arrangement_on(
        &self,
        doc: &Document,
        r: &Running,
        surface: ObjectId,
        aid: Option<ObjectId>,
    ) -> ar::Arrangement {
        let mut a = *self.tools3d.arrangement_of(r.command);
        if let (Some(aid), Some(s)) = (aid.and_then(|id| doc.get(id)), doc.get(surface)) {
            let x = lg::world(doc, aid).apply_direction(v3(1.0, 0.0, 0.0));
            let on = lg::world(doc, s).inverse().apply_direction(x);
            a.angle += on.y.atan2(on.x).to_degrees();
        }
        a.graphical |= self.permitted(r).is_some();
        if !a.graphical
            && doc
                .get(surface)
                .and_then(|s| ar::centre_line(doc, s))
                .is_some()
        {
            a.handle.row = 1;
            a.offset.1 = 0.0;
        }
        a
    }

    /// Where the devices the next click places go, picked at `at` of `surface` or on
    /// mounting aid `aid`: a phase busbar held near the connection points it joins lies down on
    /// them (RTE-010).
    fn devices_at(
        &self,
        doc: &Document,
        r: &Running,
        (surface, at): (ObjectId, (f64, f64)),
        aid: Option<ObjectId>,
    ) -> ((f64, f64), ar::Arrangement) {
        let mut a = self.arrangement_on(doc, r, surface, aid);
        let next = r.devices.first().and_then(|d| doc.get(d.function));
        let seat = next
            .filter(|o| seized_core::phase_busbar::is_busbar(o))
            .zip(doc.get(surface))
            .and_then(|(o, s)| seized_core::phase_busbar::seat(doc, o, s, &self.completion()))
            .filter(|s| {
                let near = s.length / 2.0 + self.view3d.reach() * 2.0;
                (s.at.0 - at.0).hypot(s.at.1 - at.1) <= near
            });
        let Some(seat) = seat else {
            let row = self.row_goes_on_at(doc, r, (surface, at), &a);
            return (row.filter(|_| aid.is_none()).unwrap_or(at), a);
        };
        a.graphical = false;
        a.handle = Handle { column: 1, row: 1 };
        a.angle = seat.angle;
        a.offset = (0.0, 0.0, seat.z);
        (seat.at, a)
    }

    /// Where the 3D macro in hand goes when it is put down at `at` of `surface` or on mounting
    /// aid `aid`, in the surface's coordinates.
    fn macro_frame(
        &self,
        doc: &Document,
        r: &Running,
        (surface, at): (ObjectId, (f64, f64)),
        aid: Option<ObjectId>,
    ) -> Option<Rigid> {
        let a = self.arrangement_on(doc, r, surface, aid);
        self.tools3d.macro_in_hand.as_ref()?.frame(at, &a)
    }

    /// The 3D macro in hand put down at `at` of surface `s`: its items as boxes, its handles,
    /// the current one red, and the point it was saved relative to as an orange cuboid.
    fn macro_marks(
        &self,
        doc: &Document,
        r: &Running,
        s: &Object,
        at: (f64, f64),
        aid: Option<ObjectId>,
    ) -> Vec<Mark3d> {
        let m = self.tools3d.macro_in_hand.as_ref();
        let frame = self.macro_frame(doc, r, (s.id, at), aid);
        let Some((m, frame)) = m.zip(frame) else {
            return Vec::new();
        };
        let to = lg::world(doc, s).then_inner(&frame);
        let boxes: Vec<_> = m
            .body
            .boxes
            .iter()
            .map(|(t, lo, hi)| (to.then_inner(t), *lo, *hi))
            .collect();
        let mut out = self.placed_marks(doc, &boxes, s.parent, &[]);
        let a = self.arrangement_on(doc, r, s.id, aid);
        let (x, y) = m.body.body.corner;
        for h in Handle::ALL {
            let on = h.on((m.body.size.0, m.body.size.1));
            let current = !a.graphical && a.handle == h;
            out.push(Mark3d::Point {
                at: to.apply(v3(x + on.0, y + on.1, 0.0)),
                color: if current {
                    REFUSED_COLOR
                } else {
                    PREVIEW_COLOR
                },
                filled: current,
            });
        }
        let Some(own) = &m.body.body.handle else {
            return out;
        };
        let at = seized_core::edit3d::shift(v3(x + own.at.0, y + own.at.1, 0.0));
        let half = self.view3d.reach() * 0.7;
        let color = if a.graphical {
            REFUSED_COLOR
        } else {
            SNAP_COLOR
        };
        let half = v3(half, half, half);
        out.extend(box_marks(&to.then_inner(&at), half * -1.0, half, color));
        out
    }

    /// Where the row whose first devices are placed goes on, when `at` of `surface` lies near
    /// it: within the next device of that place.
    fn row_goes_on_at(
        &self,
        doc: &Document,
        r: &Running,
        (surface, at): (ObjectId, (f64, f64)),
        a: &ar::Arrangement,
    ) -> Option<(f64, f64)> {
        let (on, stands, last) = self.tools3d.row_end.as_ref()?;
        if *on != surface || a.mode == PlacingMode::Individual {
            return None;
        }
        let next = self.next_devices(doc, r).first()?.footprint(doc);
        let to = ar::row_goes_on((last, stands), &next, a);
        let near = next.size.0.max(next.size.1) + self.view3d.reach() * 2.0;
        ((to.0 - at.0).hypot(to.1 - at.1) <= near).then_some(to)
    }

    /// The mounting points the devices in hand may go to (P3D-028); none when they go
    /// anywhere.
    fn permitted(&self, r: &Running) -> Option<Vec<String>> {
        let places = matches!(r.command, Command::Devices | Command::InsertMacro);
        if !places || self.tools3d.free_handles {
            return None;
        }
        self.tools3d.handle_of(r)?.permitted.clone()
    }

    /// The mounting points called one of `names`, with the mounting surface each lies on.
    fn points_named(&self, doc: &Document, names: &[String]) -> Vec<Pick> {
        let bodies = self.view3d.picker.bodies.iter();
        bodies
            .flat_map(|b| lg::of_item(doc, b.id).into_iter().map(|o| (b.id, o)))
            .filter(|(_, o)| lg::kind(o) == Some(Kind::MountingPoint))
            .filter(|(_, o)| names.iter().any(|n| n == o.text(lg::NAME_KEY)))
            .filter_map(|(item, o)| {
                let w = lg::world(doc, o);
                let normal = w.apply_direction(v3(0.0, 0.0, 1.0));
                let surface = ar::surface_at(doc, item, w.translation, normal)?;
                let on = lg::world(doc, surface).inverse().apply(w.translation);
                Some(Pick {
                    item: Some(item),
                    surface: Some((surface.id, (on.x, on.y))),
                    normal,
                    snap: Some(SnapKind::Aid),
                    aid: Some(o.id),
                    ..Pick::at(w.translation)
                })
            })
            .collect()
    }

    /// How many of the devices in hand the next click places.
    fn devices_per_click(&self, r: &Running) -> usize {
        // The parts of an assembly go to places of their own (PART-023).
        let n = match r.devices.iter().position(|d| d.part.is_some()) {
            Some(first) => first.max(1),
            None => r.devices.len(),
        };
        match self.tools3d.arrangement.mode {
            PlacingMode::Individual => n.min(1),
            _ => self.tools3d.quantity.unwrap_or(n).clamp(n.min(1), n),
        }
    }

    /// The devices the next click places, with their sizes.
    fn next_devices(&self, doc: &Document, r: &Running) -> Vec<d3::ToPlace> {
        r.devices
            .iter()
            .take(self.devices_per_click(r))
            .map(|f| {
                crate::devices3d_ui::to_place(
                    doc,
                    *f,
                    &self.tools3d.bodies,
                    &self.tools3d.patterns,
                    |f| self.fallback_size(doc, f),
                )
            })
            .collect()
    }

    /// The axes of a point defined at `p`: Z out of its face, X turned by the angle chosen.
    fn point_axes(&self, p: &Pick) -> Rigid {
        let z = p.normal.normalized();
        let side = if z.z.abs() > 0.9 {
            v3(1.0, 0.0, 0.0)
        } else {
            v3(0.0, 0.0, 1.0).cross(z)
        };
        let x = (side - z * side.dot(z)).normalized();
        let axes = Rigid::from_frame(p.at, x, z.cross(x), z);
        axes.then_inner(&lg::about_z(self.tools3d.point_angle))
    }

    /// What a panel or enclosure `size` wide and deep or high, put down at `p` by the corner
    /// chosen, belongs to, and where it stands there: the item of the mounting surface
    /// picked, else layout space `space`.
    fn standing_at(
        &self,
        space: ObjectId,
        p: &Pick,
        size: (f64, f64),
    ) -> Result<(ObjectId, Rigid), String> {
        let (cx, cy) = self.logic_ui.mechanics.corner.of(size);
        let at = |v: Vec3| Rigid {
            translation: v - v3(cx, cy, 0.0),
            rotation: Quat::IDENTITY,
        };
        let Some((surface, (x, y))) = p.surface else {
            return Ok((space, at(p.at)));
        };
        let doc = &self.session().ok_or("no project is open")?.doc;
        let s = doc
            .get(surface)
            .ok_or("the mounting surface no longer exists")?;
        let item = s
            .parent
            .and_then(|id| doc.get(id))
            .ok_or("The mounting surface is not on an item")?;
        let on = lg::world(doc, s).then_inner(&at(v3(x, y, 0.0)));
        Ok((item.id, p3::world(doc, item).inverse().then_inner(&on)))
    }

    /// Carries out command `r` with all its picks.
    fn finish_tool3d(&mut self, r: &Running) -> Result<(), String> {
        let space = self.view3d.layout_space.ok_or("Open a layout space")?;
        let first = r.picks[0];
        let last = r.picks[r.picks.len() - 1];
        let on = |p: &Pick| p.surface.ok_or("Pick a point of a mounting surface");
        let item_of = |p: &Pick| p.item.ok_or("Pick a point of an item");
        match r.command {
            Command::Wiring(w) => self.finish_wiring(w, r)?,
            Command::Copper(c) => self.finish_copper(c, r)?,
            Command::Devices => {
                let (surface, at) = on(&last)?;
                let doc = &self.session().ok_or("no project is open")?.doc;
                let next = self.next_devices(doc, r);
                let units: Vec<d3::Unit> = next.iter().map(|d| d.unit).collect();
                let sizes: std::collections::HashMap<_, _> =
                    next.iter().map(|d| (d.unit, d.size)).collect();
                let (at, a) = self.devices_at(doc, r, (surface, at), last.aid);
                let prints: Vec<_> = next.iter().map(|d| d.footprint(doc)).collect();
                self.place_devices_3d(surface, &units, at, &a, |u| sizes[&u])?;
                self.tools3d.row_end = ar::row(&prints, at, &a)
                    .pop()
                    .zip(prints.last())
                    .map(|(t, print)| (surface, t, *print));
                let left = &r.devices[units.len()..];
                self.mounting_nav.selected.retain(|id| {
                    units.iter().all(|u| u.function != *id)
                        || left.iter().any(|u| u.function == *id)
                });
            }
            Command::Length(kind) => {
                let ((surface, a), (_, b)) = (on(&first)?, on(&last)?);
                let profile = self.logic_ui.mechanics.profile_of(kind);
                self.place_length_item(surface, kind, profile, (a, b))?;
            }
            Command::AdoptLength => {
                let item = item_of(&first)?;
                let doc = &self.session().ok_or("no project is open")?.doc;
                let o = doc.get(item).ok_or("the item no longer exists")?;
                let y = p3::world(doc, o).inverse().apply(last.at).y;
                let width = m3::profile_of(o).0;
                self.adopt_length(item, y - width / 2.0)?;
            }
            Command::PlaceCentred => {
                self.place_centred(item_of(&first)?, item_of(&last)?)?;
            }
            Command::Enclosure => {
                let (w, d, _) = self.logic_ui.mechanics.enclosure;
                let (parent, t) = self.standing_at(space, &last, (w, d))?;
                self.place_chosen_enclosure(parent, &t)?;
            }
            Command::Panel => {
                let size = self.logic_ui.mechanics.panel;
                let (parent, t) = self.standing_at(space, &last, (size.0, size.1))?;
                self.place_free_panel_at(parent, &t, size)?;
            }
            Command::Busbars => {
                let ((surface, a), (_, b)) = (on(&first)?, on(&last)?);
                self.place_busbar_system(surface, (a, b))?;
            }
            Command::LockedArea => {
                let ((surface, a), (_, b)) = (on(&first)?, on(&last)?);
                self.locked_area_3d(surface, a, b)?;
            }
            Command::RestrictedArea => {
                let ((surface, a), (_, b)) = (on(&first)?, on(&last)?);
                self.restricted_area_3d(surface, a, b)?;
            }
            Command::Cutout | Command::CutoutPattern => {
                let (surface, at) = on(&last)?;
                self.place_cutouts(surface, at, r.command == Command::CutoutPattern)?;
            }
            Command::InsertMacro => {
                let at = on(&last)?;
                let doc = &self.session().ok_or("no project is open")?.doc;
                let frame = self.macro_frame(doc, r, at, last.aid);
                let frame = frame.ok_or("no macro is being placed")?;
                self.duplicate(crate::element_edit::Copying::Macro3d {
                    surface: at.0,
                    frame,
                })?;
            }
            Command::Move | Command::Copy => {
                let doc = &self.session().ok_or("no project is open")?.doc;
                let (base, target) = self.drop_target(doc, r, &last).ok_or("Pick the target")?;
                if r.command == Command::Move {
                    self.move_3d(&r.items, &r.aids, base, target)?;
                } else {
                    let total = self.edit3d_ui.total;
                    self.duplicate_3d(&r.items, &r.aids, base, target, total)?;
                }
            }
            Command::Rotate => {
                let edge = last.edge.ok_or("Pick an edge")?;
                let (a, b) = self.axis_through(&r.items, &r.aids, edge)?;
                self.rotate_3d(&r.items, &r.aids, a, b, self.edit3d_ui.angle)?;
            }
            Command::ChangeLength => {
                let id = item_of(&first)?;
                let doc = &self.session().ok_or("no project is open")?.doc;
                let o = doc.get(id).ok_or("the item no longer exists")?;
                let x = p3::world(doc, o).inverse().apply(last.at).x;
                let near_start = self.near_start(doc, id, first.at);
                let length = if near_start { m3::length_of(o) - x } else { x };
                self.change_length_3d(id, length, near_start)?;
            }
            Command::Fit => self.fit_3d(&r.items, last.at)?,
            Command::LineUpEnd => self.line_up_at_end(&r.items, last.at)?,
            Command::Unite => {
                let doc = &self.session().ok_or("no project is open")?.doc;
                let o = r.items.first().and_then(|id| doc.get(*id));
                let handle = p3::world(doc, o.ok_or("Select the items to unite")?)
                    .inverse()
                    .apply(last.at);
                self.unite_items(
                    &r.items,
                    &Rigid {
                        translation: handle,
                        rotation: Quat::IDENTITY,
                    },
                )?;
            }
            Command::MacroHandle => self.macro_handle_picked_3d(last.at),
            Command::AuxiliaryLine => self.auxiliary_line_3d(first.at, last.at)?,
            Command::ParallelLine => {
                let (a, b) = parallel(&first, &last)?;
                self.auxiliary_line_3d(a, b)?;
            }
            Command::Measure => {
                self.measure_3d(first, last);
            }
            Command::Surface => {
                let face = last
                    .face
                    .ok_or("The item's model has no planar face there")?;
                let item = item_of(&last)?;
                let model = self.item_model(item)?;
                let mut faces = seized_geom::pick3d::coplanar(&model, face);
                if faces.len() > 1 {
                    faces.sort_by_key(|f| *f != face);
                    self.tools3d.merging = Some(Merging { item, faces });
                } else {
                    self.define_surface_3d(item, &[face])?;
                }
            }
            Command::Area => {
                let face = last
                    .face
                    .ok_or("The item's model has no planar face there")?;
                self.placement_area_on(item_of(&last)?, face)?;
            }
            Command::Point(kind) => {
                let item = item_of(&last)?;
                let doc = &self.session().ok_or("no project is open")?.doc;
                let o = doc.get(item).ok_or("the item no longer exists")?;
                let frame = p3::world(doc, o)
                    .inverse()
                    .then_inner(&self.point_axes(&last));
                let name = self.logic_ui.base_point_name.clone();
                if kind == Kind::BasePoint {
                    let w = self.add_base_point(item, &name, &frame, false)?;
                    self.logic_ui.warning = w.map(|w| (item, name, frame, w));
                } else {
                    self.add_logic_point(item, kind, &name, &frame)?;
                }
            }
            Command::MountingLine => {
                let item = item_of(&first)?;
                self.mounting_line_on(item, first.at, last.at, first.normal)?;
            }
            Command::MountingGrid => {
                let (surface, at) = on(&last)?;
                let g = self.tools3d.grid;
                self.mounting_grid_on(surface, at, g.increments, g.lines)?;
            }
            Command::AdjustX | Command::AdjustY => {
                let (surface, _) = on(&first)?;
                let (mut a, mut b) = last.edge.ok_or("Pick an edge")?;
                if r.command == Command::AdjustY {
                    // X lies a right angle clockwise from Y.
                    let x = (b - a).cross(first.normal);
                    (a, b) = (Vec3::default(), x);
                }
                self.adjust_surface_axis(surface, a, b)?;
            }
            Command::SurfaceSize | Command::FieldSize | Command::AreaSize => {
                let (id, _) = self.sides_of(r).ok_or("Pick a side")?;
                let to = self.side_moved(r, &last).ok_or("Pick a side")?;
                self.set_sides(r.command, id, to)?;
            }
            Command::Exchange => {
                let ((a, _), (b, _)) = (on(&first)?, on(&last)?);
                self.exchange_surfaces(a, b)?;
            }
            Command::Activate => self.activate_surface(on(&last)?.0),
            Command::RoutingPath => {
                self.add_routing_path(first.at, last.at)?;
            }
            Command::PathProperties => self.layout_space_properties(item_of(&last)?),
            Command::DefinePoint => {
                let designation = self.tools3d.designation.clone();
                let item = item_of(&first)?;
                self.define_connection_point(item, &designation, last.at, first.normal)?;
                // The next point gets the next one.
                self.tools3d.designation.clear();
            }
            Command::PointDirection => {
                self.change_point_direction(item_of(&first)?, first.point, last.normal)?;
            }
            Command::AssignSegment => self.assign_next_segment(item_of(&last)?)?,
        }
        Ok(())
    }

    /// Finds where the connections of `devices` end in the open layout space.
    fn connections_in_hand(&mut self, devices: &[d3::Unit]) {
        let (Some(s), Some(space)) = (self.session(), self.view3d.layout_space) else {
            return;
        };
        let c = self.completion();
        let ends = |d: &d3::Unit| {
            let f = d.function;
            (f, route3d::connected_ends(&s.doc, f, space, &c))
        };
        self.tools3d.ends = devices.iter().map(ends).collect();
    }

    /// What the running command would do with pick `p`, drawn over the scene.
    fn preview_3d(&self, r: &Running, p: Option<&Pick>) -> Vec<Mark3d> {
        let Some(doc) = self.session().map(|s| &s.doc) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for q in r.picks.iter().chain(&r.half) {
            out.push(Mark3d::Point {
                at: q.at,
                color: PREVIEW_COLOR,
                filled: true,
            });
        }
        if r.command == Command::Exchange {
            let under = p.and_then(|p| p.surface).map(|s| s.0);
            out.extend(self.exchange_marks(doc, r, under));
            return out;
        }
        let Some(p) = p else { return out };
        if let Some(s) = p.surface.and_then(|(id, _)| doc.get(id)) {
            let color = self.colour_setting(vs::ACTIVE_SURFACE_COLOR_SETTING);
            out.extend(surface_marks(doc, s, color));
        }
        if let Some((a, b)) = p.edge {
            out.push(line(vec![a, b], SNAP_COLOR, 4.0));
        }
        out.push(Mark3d::Point {
            at: p.at,
            color: if p.snap.is_some() {
                SNAP_COLOR
            } else {
                HOVER_COLOR
            },
            filled: p.snap.is_some(),
        });
        let surface = p.surface.and_then(|(id, _)| doc.get(id));
        let world = surface.map(|s| lg::world(doc, s));
        let first = r.picks.first();
        match (r.command, surface, world) {
            (Command::Devices, Some(s), Some(w)) => {
                let devices = self.next_devices(doc, r);
                let sizes: Vec<_> = devices.iter().map(|d| d.footprint(doc)).collect();
                let at = p.surface.map_or((0.0, 0.0), |s| s.1);
                let (at, a) = self.devices_at(doc, r, (s.id, at), p.aid);
                let boxes: Vec<(Rigid, Vec3, Vec3)> = ar::row(&sizes, at, &a)
                    .iter()
                    .zip(&devices)
                    .map(|(t, d)| {
                        let (x, y, z) = d.size;
                        (w.then_inner(t), Vec3::default(), v3(x, y, z))
                    })
                    .collect();
                out.extend(self.placed_marks(doc, &boxes, s.parent, &[]));
                if !self.tools3d.hide_connections {
                    for ((t, lo, hi), d) in boxes.iter().zip(&devices) {
                        let from = t.apply((*lo + *hi) * 0.5);
                        let ends = self
                            .tools3d
                            .ends
                            .get(&d.unit.function)
                            .into_iter()
                            .flatten();
                        out.extend(ends.map(|to| line(vec![from, *to], PREVIEW_COLOR, 1.5)));
                    }
                }
            }
            (Command::InsertMacro, Some(s), _) => {
                let at = p.surface.map_or((0.0, 0.0), |s| s.1);
                out.extend(self.macro_marks(doc, r, s, at, p.aid));
            }
            (Command::Length(kind), Some(s), Some(w)) => {
                let Some((_, a)) = first.and_then(|p| p.surface) else {
                    return out;
                };
                let b = p.surface.map_or(a, |s| s.1);
                let length = (b.0 - a.0).hypot(b.1 - a.1);
                if length < 1e-6 {
                    return out;
                }
                let m = &self.logic_ui.mechanics;
                let (width, height) = m.profile_of(kind);
                let x = v3((b.0 - a.0) / length, (b.1 - a.1) / length, 0.0);
                let t =
                    Rigid::from_frame(v3(a.0, a.1, 0.0), x, v3(-x.y, x.x, 0.0), v3(0.0, 0.0, 1.0));
                let low = m.low_edge(kind);
                let boxes = [(
                    w.then_inner(&t),
                    v3(0.0, low, 0.0),
                    v3(length, low + width, height),
                )];
                out.extend(self.placed_marks(doc, &boxes, s.parent, &[]));
                out.push(Mark3d::Text {
                    at: p.at,
                    text: format!("{length:.1} mm"),
                });
            }
            (Command::AdoptLength, _, _) => {
                let Some(o) = first.and_then(|p| p.item).and_then(|id| doc.get(id)) else {
                    return out;
                };
                let t = p3::world(doc, o);
                let (width, height) = m3::profile_of(o);
                let low = t.inverse().apply(p.at).y - width / 2.0;
                out.extend(box_marks(
                    &t,
                    v3(0.0, low, 0.0),
                    v3(m3::length_of(o), low + width, height),
                    PREVIEW_COLOR,
                ));
            }
            (Command::PlaceCentred, _, _) => {
                let item = |p: &Pick| p.item.and_then(|id| doc.get(id));
                let Some((a, b)) = first.and_then(item).zip(item(p)) else {
                    return out;
                };
                let Ok(across) = m3::half_way(doc, a, b) else {
                    return out;
                };
                let (width, height) = m3::profile_of(a);
                out.extend(box_marks(
                    &p3::world(doc, a),
                    v3(0.0, across, 0.0),
                    v3(m3::length_of(a), across + width, height),
                    PREVIEW_COLOR,
                ));
            }
            (Command::Enclosure, _, _) => {
                let (w, d, h) = self.logic_ui.mechanics.enclosure;
                out.extend(self.standing_marks(doc, p, v3(w, d, h)));
            }
            (Command::Panel, _, _) => {
                let (w, h, d) = self.logic_ui.mechanics.panel;
                out.extend(self.standing_marks(doc, p, v3(w, h, d)));
            }
            (Command::Busbars, Some(s), Some(w)) => {
                let Some((_, a)) = first.and_then(|p| p.surface) else {
                    return out;
                };
                let b = p.surface.map_or(a, |s| s.1);
                let handle = self.logic_ui.mechanics.length_handle;
                let Ok((b, start, angle)) = self.place_ui.busbars.between((a, b), handle) else {
                    return out;
                };
                let t = w.then_inner(&Rigid {
                    translation: v3(start.0, start.1, 0.0),
                    rotation: Quat::axis_angle(v3(0.0, 0.0, 1.0), angle),
                });
                let mut boxes = Vec::new();
                for k in 0..b.poles {
                    let y = f64::from(k) * b.spacing - b.profile.0 / 2.0;
                    let lo = v3(0.0, y, b.support_height);
                    boxes.push((t, lo, lo + v3(b.length, b.profile.0, b.profile.1)));
                }
                for x in b.even_supports(self.place_ui.supports) {
                    let lo = v3(x, b.low(), 0.0);
                    let size = v3(b.support.along, b.across(), b.support_height);
                    boxes.push((t, lo, lo + size));
                }
                out.extend(self.placed_marks(doc, &boxes, s.parent, &[]));
                out.push(Mark3d::Text {
                    at: p.at,
                    text: format!("{:.1} mm", b.length),
                });
            }
            (Command::LockedArea | Command::RestrictedArea, _, Some(w)) => {
                let Some((_, a)) = first.and_then(|p| p.surface) else {
                    return out;
                };
                let b = p.surface.map_or(a, |s| s.1);
                let points = [(a.0, a.1), (b.0, a.1), (b.0, b.1), (a.0, b.1)]
                    .map(|(x, y)| w.apply(v3(x, y, 0.0)))
                    .to_vec();
                out.push(Mark3d::Fill {
                    points,
                    color: REFUSED_COLOR.gamma_multiply(0.25),
                });
                out.push(Mark3d::Text {
                    at: p.at,
                    text: format!("{:.1} × {:.1} mm", (b.0 - a.0).abs(), (b.1 - a.1).abs()),
                });
            }
            (Command::Cutout | Command::CutoutPattern, _, Some(w)) => {
                let at = p.surface.map_or((0.0, 0.0), |s| s.1);
                let from_pattern = r.command == Command::CutoutPattern;
                for c in self.cutouts_at(at, from_pattern).unwrap_or_default() {
                    for l in self.cutout_symbol(&c) {
                        let on = |p: &seized_geom::Point| w.apply(v3(p.x, p.y, 0.0));
                        out.push(line(l.iter().map(on).collect(), PREVIEW_COLOR, 2.0));
                    }
                }
            }
            (Command::Move | Command::Copy, _, _) if first.is_some() => {
                out.extend(self.moved_marks(doc, r, p));
            }
            (Command::Rotate, _, _) => {
                let turned = p
                    .edge
                    .and_then(|edge| self.axis_through(&r.items, &r.aids, edge).ok())
                    .and_then(|(a, b)| e3::axis_rotation(a, b, self.edit3d_ui.angle).ok());
                if let Some(turn) = turned {
                    out.extend(self.body_boxes(doc, &r.items).into_iter().flat_map(
                        |(t, lo, hi)| box_marks(&turn.then_inner(&t), lo, hi, PREVIEW_COLOR),
                    ));
                    out.extend(carried_marks(doc, &r.aids, &turn));
                }
            }
            (Command::Point(_), _, _) => {
                let axes = self.point_axes(p);
                let long = self.view3d.reach() * 4.0;
                let ends = [
                    (v3(long, 0.0, 0.0), REFUSED_COLOR),
                    (v3(0.0, long, 0.0), PREVIEW_COLOR),
                    (v3(0.0, 0.0, long), HOVER_COLOR),
                ];
                out.extend(ends.map(|(end, color)| line(vec![p.at, axes.apply(end)], color, 2.5)));
            }
            (Command::ParallelLine, _, _) => {
                if let Some(Ok((a, b))) = first.map(|q| parallel(q, p)) {
                    out.push(line(vec![a, b], LINE_COLOR, 2.0));
                }
            }
            (Command::ChangeLength, _, _) => {
                let Some(q) = first else { return out };
                let Some(o) = q.item.and_then(|id| doc.get(id)) else {
                    return out;
                };
                let t = p3::world(doc, o);
                let ((width, height), length) = (m3::profile_of(o), m3::length_of(o));
                let x = t.inverse().apply(p.at).x;
                let (a, b) = if self.near_start(doc, o.id, q.at) {
                    (x, length)
                } else {
                    (0.0, x)
                };
                if a < b {
                    out.extend(box_marks(
                        &t,
                        v3(a, 0.0, 0.0),
                        v3(b, width, height),
                        PREVIEW_COLOR,
                    ));
                    out.push(Mark3d::Text {
                        at: p.at,
                        text: format!("{:.1} mm", b - a),
                    });
                }
            }
            (Command::DefinePoint | Command::PointDirection, _, _) => match first {
                None => {
                    if p.point.is_none() {
                        out.extend(self.face_marks(p, false));
                    }
                }
                Some(q) if r.command == Command::DefinePoint => {
                    out.push(arrow(p.at, q.normal));
                }
                Some(q) => {
                    out.extend(self.face_marks(p, false));
                    let turned = self.view3d.points.iter().filter(|(item, x)| {
                        Some(*item) == q.item && q.point.is_none_or(|id| id == x.id)
                    });
                    out.extend(turned.map(|(_, x)| arrow(x.position, p.normal)));
                }
            },
            (Command::Measure, _, _) => {
                if let Some(q) = first {
                    out.extend(self.measure_marks(q, p));
                }
            }
            (Command::AuxiliaryLine | Command::MountingLine | Command::RoutingPath, _, _) => {
                let Some(q) = first else { return out };
                out.push(line(vec![q.at, p.at], LINE_COLOR, 2.0));
                out.push(Mark3d::Text {
                    at: p.at,
                    text: format!("{:.1} mm", (p.at - q.at).length()),
                });
            }
            (Command::Surface | Command::Area, _, _) => {
                out.extend(self.face_marks(p, r.command == Command::Surface));
            }
            _ => {}
        }
        out
    }

    /// The outline of the face picked, with `coplanar` of all faces in its plane.
    fn face_marks(&self, p: &Pick, coplanar: bool) -> Vec<Mark3d> {
        let body = p.item.and_then(|id| self.view3d.picker.body(id));
        let (Some(body), Some(face)) = (body, p.face) else {
            return Vec::new();
        };
        if coplanar {
            outlines(
                body,
                &seized_geom::pick3d::coplanar(&body.model, face),
                SNAP_COLOR,
            )
        } else {
            outlines(body, &[face], SNAP_COLOR)
        }
    }

    /// The routing paths with their snap points, drawn while a path is drawn or picked
    /// (RTE-013).
    fn path_marks(&self, command: Command) -> Vec<Mark3d> {
        let (Some(space), Some(s)) = (self.view3d.layout_space, self.session()) else {
            return Vec::new();
        };
        let paths = match command {
            Command::RoutingPath => r3::all_paths(&s.doc, space, self.routing_tolerance()),
            Command::PathProperties => r3::manual_paths(&s.doc, space),
            _ => return Vec::new(),
        };
        let mut out = Vec::new();
        for p in &paths {
            out.push(line(vec![p.a, p.b], HOVER_COLOR, 2.0));
            if command == Command::RoutingPath {
                out.extend(p.snap_points().map(|at| Mark3d::Point {
                    at,
                    color: HOVER_COLOR,
                    filled: false,
                }));
            }
        }
        out
    }

    /// Boxes to be mounted on `parent`, red where they would overlap an item not in
    /// `without` (P3D-037).
    fn placed_marks(
        &self,
        doc: &Document,
        boxes: &[(Rigid, Vec3, Vec3)],
        parent: Option<ObjectId>,
        without: &[ObjectId],
    ) -> Vec<Mark3d> {
        let refused = self.settings.bool(c3::CHECK_SETTING)
            && self
                .view3d
                .layout_space
                .zip(parent)
                .is_some_and(|(space, parent)| {
                    let obbs: Vec<c3::Obb> = boxes
                        .iter()
                        .map(|(t, lo, hi)| c3::Obb::new(t, *lo, *hi))
                        .collect();
                    !c3::hit_by(
                        doc,
                        space,
                        parent,
                        &obbs,
                        without,
                        &|o| self.item_bounds(doc, o),
                        self.view3d.clearances,
                    )
                    .is_empty()
                });
        let color = if refused {
            REFUSED_COLOR
        } else {
            PREVIEW_COLOR
        };
        boxes
            .iter()
            .flat_map(|(t, lo, hi)| box_marks(t, *lo, *hi, color))
            .collect()
    }

    /// A box of `size` standing at `at` in the layout space.
    fn standing_marks(&self, doc: &Document, p: &Pick, size: Vec3) -> Vec<Mark3d> {
        let space = self.view3d.layout_space;
        let Some(Ok((parent, t))) = space.map(|s| self.standing_at(s, p, (size.x, size.y))) else {
            return Vec::new();
        };
        let above = doc.get(parent).filter(|o| p3::is_item(o));
        let world = above.map_or(t, |o| p3::world(doc, o).then_inner(&t));
        self.placed_marks(doc, &[(world, Vec3::default(), size)], Some(parent), &[])
    }

    /// The boxes of the drawn items `ids` and of all mounted on them.
    pub(crate) fn body_boxes(&self, doc: &Document, ids: &[ObjectId]) -> Vec<(Rigid, Vec3, Vec3)> {
        ids.iter()
            .flat_map(|id| doc.subtree(*id))
            .filter_map(|id| self.view3d.picker.body(id))
            .filter_map(|b| b.bounds().map(|(lo, hi)| (b.at, lo, hi)))
            .collect()
    }

    /// The moved items where pick `p` puts them.
    fn moved_marks(&self, doc: &Document, r: &Running, p: &Pick) -> Vec<Mark3d> {
        let Some((base, target)) = self.drop_target(doc, r, p) else {
            return Vec::new();
        };
        let Ok(moved) = ar::moved(doc, &r.items, base, target) else {
            return Vec::new();
        };
        let without: &[ObjectId] = if r.command == Command::Move {
            &r.items
        } else {
            &[]
        };
        let by = target.from(doc, base).unwrap_or_default();
        let aids = carried_marks(doc, &r.aids, &e3::shift(by));
        let mut out = self.relocated_marks(doc, moved, without);
        out.extend(aids);
        out
    }

    /// Items at new places: each with its superior item and the placement on it.
    pub(crate) fn relocated_marks(
        &self,
        doc: &Document,
        moved: Vec<(ObjectId, ObjectId, Rigid)>,
        without: &[ObjectId],
    ) -> Vec<Mark3d> {
        let items = moved.into_iter().flat_map(|(id, parent, t)| {
            let world = |id: ObjectId| {
                doc.get(id)
                    .filter(|o| p3::is_item(o))
                    .map_or(Rigid::IDENTITY, |o| p3::world(doc, o))
            };
            let by = world(parent)
                .then_inner(&t)
                .then_inner(&world(id).inverse());
            let boxes: Vec<(Rigid, Vec3, Vec3)> = self
                .body_boxes(doc, &[id])
                .into_iter()
                .map(|(at, lo, hi)| (by.then_inner(&at), lo, hi))
                .collect();
            self.placed_marks(doc, &boxes, Some(parent), without)
        });
        items.collect()
    }

    /// The axis items `ids` and aids `aids` turn about when the line `edge` is picked for it
    /// (P3D-023): along that line, through the middle of the box around the items, without
    /// any around the aids.
    fn axis_through(
        &self,
        ids: &[ObjectId],
        aids: &[ObjectId],
        edge: (Vec3, Vec3),
    ) -> Result<(Vec3, Vec3), String> {
        let bounds = if ids.is_empty() {
            let doc = &self.session().ok_or("no project is open")?.doc;
            let shapes = aids
                .iter()
                .filter_map(|id| e3::aid_shape(doc, doc.get(*id)?));
            around(shapes.flat_map(|s| match s {
                e3::AidShape::Line(a, b) => vec![a, b],
                e3::AidShape::Points(points) => points,
            }))
        } else {
            self.bounds_3d(ids)
        };
        let (lo, hi) = bounds.ok_or("The selected items are not shown")?;
        let centre = (lo + hi) * 0.5;
        Ok((centre, centre + (edge.1 - edge.0)))
    }

    /// The box in the scene around items `ids` with what is mounted on them; none when they
    /// are not shown.
    fn bounds_3d(&self, ids: &[ObjectId]) -> Option<(Vec3, Vec3)> {
        let doc = &self.session()?.doc;
        let corners = self
            .body_boxes(doc, ids)
            .into_iter()
            // All eight: of a turned box any of them may stick out farthest.
            .flat_map(|(t, a, b)| {
                [a.z, b.z].into_iter().flat_map(move |z| {
                    [(a.x, a.y), (b.x, a.y), (b.x, b.y), (a.x, b.y)]
                        .map(|(x, y)| t.apply(v3(x, y, z)))
                })
            });
        around(corners)
    }

    /// Go to (graphic) (P3D-004): the first of the 3D items `ids` in its layout space, with
    /// those standing there too selected and in sight.
    pub fn go_to_items_3d(&mut self, ids: &[ObjectId]) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let space_of = |id: &ObjectId| p3::layout_space_of(doc, doc.get(*id)?);
        let space = ids.iter().find_map(space_of).ok_or("No such element")?;
        let here: Vec<ObjectId> = ids
            .iter()
            .filter(|id| space_of(id) == Some(space))
            .copied()
            .collect();
        self.open_layout_space(space)?;
        self.sync_view3d();
        // P3D-012: the next surface is chosen anew.
        self.release_surface_3d();
        if let Some((lo, hi)) = self.bounds_3d(&here) {
            self.view3d.zoom_to(lo, hi);
        }
        self.selection3d = here;
        Ok(())
    }

    /// Rotate 90° (P3D-025): the selected items turned on their surface about the middle of
    /// them all. While devices are being placed or a point is being defined, that turns.
    pub fn rotate_quarter_3d(&mut self) -> Result<(), String> {
        let in_hand = match self.tools3d.running.as_ref().map(|r| r.command) {
            Some(c @ (Command::Devices | Command::InsertMacro)) => {
                Some(&mut self.tools3d.arrangement_of_mut(c).angle)
            }
            Some(Command::Cutout | Command::CutoutPattern) => {
                Some(&mut self.cutout_ui.arrangement.angle)
            }
            Some(Command::Point(_)) => Some(&mut self.tools3d.point_angle),
            _ => None,
        };
        if let Some(a) = in_hand {
            *a = (*a + QUARTER) % 360.0;
            return Ok(());
        }
        let doc = &self.session().ok_or("no project is open")?.doc;
        let ids = to_move(doc, &self.selected_items_3d());
        let aids = self.selected_aids_3d();
        let first = |ids: &[ObjectId]| ids.first().and_then(|id| doc.get(*id));
        // An aid alone turns about its own Z, a line about the layout space's.
        let on = match first(&ids) {
            Some(o) => ar::carrier(doc, o),
            None => {
                Some(first(&aids).ok_or("Select 3D items first")?).filter(|o| lg::kind(o).is_some())
            }
        };
        let axis = on.map_or(v3(0.0, 0.0, 1.0), |o| {
            lg::world(doc, o).apply_direction(v3(0.0, 0.0, 1.0))
        });
        let (a, b) = self.axis_through(&ids, &aids, (Vec3::default(), axis))?;
        self.rotate_3d(&ids, &aids, a, b, QUARTER)
    }

    /// Deletes the selected items with all mounted on them.
    pub fn delete_selected_3d(&mut self) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let mut ids = to_move(doc, &self.selected_items_3d());
        ids.extend(self.selected_aids_3d());
        ids.extend(self.selected_surfaces_3d());
        ids.extend(self.selected_routing_aids_3d());
        if ids.is_empty() {
            return Err("Select 3D items first".into());
        }
        self.delete_items_3d(&ids)
    }

    /// The mouse over the view in this frame: the running command's picks and preview, else
    /// selecting and moving the selection by dragging it.
    fn mouse_3d(&mut self, ui: &egui::Ui, resp: &egui::Response) {
        let box_closed = self.input_box_3d(ui, resp);
        let typing = ui.ctx().egui_wants_keyboard_input();
        self.refresh_wiring();
        self.refresh_copper();
        if !typing && resp.hovered() {
            self.wiring_keys(ui);
            self.copper_keys(ui);
            self.exchange_keys(ui);
        }
        if self.tools3d.running.is_some()
            && !typing
            && !box_closed
            && ui.input(|i| i.key_pressed(egui::Key::Escape))
            // The list closes first, the command goes on.
            && self.tools3d.coinciding.take().is_none()
        {
            self.end_tool3d();
        }
        // P3D-027: the space bar confirms the size.
        let sized = self.tools3d.running.as_ref();
        if sized.is_some_and(|r| r.command.moves_sides())
            && !typing
            && ui.input(|i| i.key_pressed(egui::Key::Space))
        {
            self.cancel_tool3d();
        }
        let clicked = self.view3d.clicked.take();
        let dragged = self.view3d.dragged;
        let mut marks = self.standing_lines();
        self.view3d.at = self
            .view3d
            .hover
            .and_then(|c| self.view3d.picker.face(&c.ray()))
            .map(|h| h.point);
        self.drop_devices(resp);
        if self.tools3d.running.is_none()
            && let Some(d) = dragged
        {
            self.drag_selection(&d);
        }
        if let Some(mut r) = self.tools3d.running.take() {
            // Pressing on a side and dragging it picks it.
            if r.command.moves_sides()
                && r.picks.len() == 1
                && let Some(d) = dragged.filter(|d| !d.done)
                && let Some(p) = self.under_mouse(&r, &d.from)
            {
                r.picks.push(p);
                r.held = Held::Dragged;
            }
            // A command started by dragging follows the drag, others the mouse.
            let at = if r.held == Held::Dragged {
                dragged.map(|d| d.to)
            } else {
                self.view3d.hover
            };
            if let Some(c) = at {
                r.under = self.under_mouse(&r, &c).map(|p| self.offset_3d(&r, p));
            }
            self.rest_3d(ui, &r);
            if let Some(s) = self.session()
                && let Some(o) = self.tools3d.held_surface.and_then(|id| s.doc.get(id))
            {
                marks.extend(surface_marks(&s.doc, o, SNAP_COLOR));
            }
            let listed = self.tools3d.coinciding.as_ref();
            let listed = listed.map(|l| l.picks[l.chosen]);
            let listed = listed.or(self.previewed_surface());
            r.under = listed.or(r.under);
            if let (Some(aid), Some(s)) = (r.under.and_then(|p| p.aid), self.session())
                && let Some(o) = s.doc.get(aid)
            {
                marks.extend(aid_marks(&s.doc, o, &Rigid::IDENTITY, HOVER_COLOR));
            }
            marks.extend(self.path_marks(r.command));
            marks.extend(self.axis_marks(&r));
            let hinted = r.under.filter(|_| at.is_some() || listed.is_some());
            marks.extend(self.wiring_marks(Some(&r), hinted.as_ref()));
            marks.extend(self.copper_marks(&r, hinted.as_ref()));
            if let (Some(names), Some(s)) = (self.permitted(&r), self.session()) {
                let points = self.points_named(&s.doc, &names).into_iter();
                marks.extend(points.map(|p| Mark3d::Point {
                    at: p.at,
                    color: SNAP_COLOR,
                    filled: false,
                }));
            }
            let ends = (r.command == Command::LineUpEnd).then(|| self.rail_ends(&r.items));
            marks.extend(
                ends.flatten()
                    .into_iter()
                    .flatten()
                    .map(|at| Mark3d::Point {
                        at,
                        color: REFUSED_COLOR,
                        filled: true,
                    }),
            );
            if let Some(s) = self.session().filter(|_| r.command.moves_sides()) {
                marks.extend(self.side_marks(&s.doc, &r, r.under.as_ref()));
            }
            let under = r.under;
            if let Some((surface, _)) = under.and_then(|p| p.surface)
                && self.view3d.active_surface != Some(surface)
            {
                marks.extend(self.grid_lines(surface));
            }
            let ended = match r.held {
                Held::Not => false,
                Held::Dragged => dragged.is_none_or(|d| d.done),
                Held::Dropped => ui.input(|i| i.pointer.any_released()),
            };
            marks.extend(self.preview_3d(
                &r,
                under.filter(|_| at.is_some() || listed.is_some()).as_ref(),
            ));
            self.tools3d.running = Some(r);
            if ended {
                match under {
                    Some(p) => self.tool3d_pick(p),
                    None => self.cancel_tool3d(),
                }
            } else if let Some(c) = clicked {
                self.tool3d_click(&c);
            }
        } else {
            if let Some(d) = dragged {
                if d.done {
                    self.select_3d_frame(&d);
                } else {
                    let r = egui::Rect::from_two_pos(d.from.screen, d.to.screen);
                    ui.painter_at(resp.rect).rect(
                        r,
                        0.0,
                        HOVER_COLOR.gamma_multiply(0.15),
                        egui::Stroke::new(1.0, HOVER_COLOR),
                        egui::StrokeKind::Middle,
                    );
                }
            } else if let Some(c) = clicked {
                if c.alt {
                    let hits = self.view3d.picker.faces(&c.ray());
                    let ids = hits.into_iter().map(|h| h.id).collect();
                    self.tools3d.list = Some((ids, c.screen));
                } else {
                    self.select_3d_click(&c);
                }
            }
            if resp.double_clicked() {
                let under = self.view3d.hover.and_then(|c| self.cutout_under(&c.ray()));
                if let Some(cutout) = under {
                    self.open_area_properties(cutout);
                } else if let Some(id) = self.selection3d.first() {
                    self.layout_space_properties(*id);
                }
            }
            if let Some(c) = self.view3d.hover.filter(|_| dragged.is_none()) {
                marks.extend(self.hover_marks(&c));
            }
        }
        if self.tools3d.running.is_none() {
            marks.extend(self.wiring_marks(None, None));
        }
        self.point_tooltip(resp);
        marks.extend(self.marked_routes());
        if self.view3d.overlay != marks {
            self.view3d.overlay = marks;
            ui.ctx().request_repaint();
        }
    }

    /// RTE-012: the plug and connection point designations of the point under the mouse.
    fn point_tooltip(&self, resp: &egui::Response) {
        let under = self
            .view3d
            .hover
            .and_then(|c| self.connection_point_3d(&c.ray()));
        if let Some((item, p)) = under {
            let name = self.item_name_3d(*item);
            resp.clone()
                .on_hover_text_at_pointer(format!("{name}  {}", designation_of(p)));
        }
    }

    /// Devices dragged from a navigator over the view are placed where they are dropped
    /// (P3D-006).
    fn drop_devices(&mut self, resp: &egui::Response) {
        let payload = resp.dnd_hover_payload::<crate::device_nav::DraggedFunctions>();
        let dropped = |r: &Running| r.held == Held::Dropped;
        let Some(functions) = payload.filter(|_| self.can_edit()) else {
            if self.tools3d.running.as_ref().is_some_and(dropped) {
                self.cancel_tool3d();
            }
            return;
        };
        if self.tools3d.running.as_ref().is_some_and(dropped) {
            return;
        }
        let devices = self.devices_to_place(&self.devices_of(&functions.0));
        if devices.is_empty() {
            return;
        }
        self.tools3d.sizes.clear();
        self.run_tool3d(Command::Devices, Vec::new(), devices, Held::Dropped);
    }

    /// Dragging a selected item moves the selection, with Ctrl a copy of it (P3D-022).
    fn drag_selection(&mut self, d: &crate::viewport3d::Dragged) {
        let ray = d.from.ray();
        // As a click would: a line comes before the item behind it.
        let hit = self
            .aid_under(&ray)
            .or_else(|| self.view3d.picker.face(&ray).map(|h| h.id));
        if d.done || !self.can_edit() || hit.is_none_or(|id| !self.selection3d.contains(&id)) {
            return;
        }
        let command = if d.from.ctrl {
            Command::Copy
        } else {
            Command::Move
        };
        if self.start_tool3d(command).is_err() {
            return;
        }
        if let Some(base) = self.pick_3d(Want::Point, &d.from, &Limits::default()) {
            self.tool3d_pick(base);
        }
        if let Some(r) = &mut self.tools3d.running {
            r.held = Held::Dragged;
        }
    }

    /// Activate directly (P3D-012): only `surface` with what stands on it, seen from the front.
    pub fn activate_surface(&mut self, surface: ObjectId) {
        let Some(normal) = self.session().and_then(|s| {
            let frame = lg::world(&s.doc, s.doc.get(surface)?);
            Some(frame.rotation.rotate(v3(0.0, 0.0, 1.0)))
        }) else {
            return;
        };
        let animate = self.settings.bool(vs::ANIMATE_SETTING);
        self.view3d.active_surface = Some(surface);
        self.view3d.face(normal, animate);
    }

    /// The 3D grid on mounting surface `surface` (GED-018), of its increments only every
    /// tenth, hundredth … while they are too close to tell apart.
    fn grid_lines(&self, surface: ObjectId) -> Vec<Mark3d> {
        let mut step = self.settings.dec(vs::GRID_SIZE_SETTING);
        let Some(o) = self.session().and_then(|s| s.doc.get(surface)) else {
            return Vec::new();
        };
        if !self.settings.bool(vs::GRID_SHOW_SETTING) || step <= 0.0 {
            return Vec::new();
        }
        while step < self.view3d.reach() {
            step *= 10.0;
        }
        let Some(s) = self.session() else {
            return Vec::new();
        };
        let (w, h) = ar::size_of(o);
        let frame = lg::world(&s.doc, o);
        let color = LINE_COLOR.gamma_multiply(0.25);
        let along = |to: f64| (0..=(to / step) as usize).map(move |k| k as f64 * step);
        let across = along(w).map(|x| [(x, 0.0), (x, h)]);
        let up = along(h).map(|y| [(0.0, y), (w, y)]);
        across
            .chain(up)
            .map(|ends| {
                let points = ends.map(|(x, y)| frame.apply(v3(x, y, 0.0)));
                line(points.to_vec(), color, 1.0)
            })
            .collect()
    }

    /// The axes of the mounting aids while an edge or a line is to be picked (P3D-023);
    /// auxiliary lines are always drawn.
    fn axis_marks(&self, r: &Running) -> Vec<Mark3d> {
        let step = self.step_3d(r);
        let (Some((Want::Edge, _)), Some(space), Some(s)) =
            (step, self.view3d.layout_space, self.session())
        else {
            return Vec::new();
        };
        let axes = self.axes_3d(&s.doc, space).into_iter();
        axes.map(|(a, b)| line(vec![a, b], LINE_COLOR, 1.5))
            .collect()
    }

    /// What keeps items and cut-outs away: the locked areas (P3D-020, P3D-021) of the surface
    /// worked on, of all surfaces while the mounting aids show.
    fn keep_out_marks(&self) -> Vec<Mark3d> {
        let (Some(space), Some(s)) = (self.view3d.layout_space, self.session()) else {
            return Vec::new();
        };
        let doc = &s.doc;
        let picks_area = |r: &Running| r.command == Command::AreaSize;
        let all = self.view3d.show_aids || self.tools3d.running.as_ref().is_some_and(picks_area);
        let mut surfaces: Vec<ObjectId> = if all {
            crate::devices3d_ui::surfaces(doc, space)
                .into_iter()
                .map(|(id, _)| id)
                .collect()
        } else {
            let r = self.tools3d.running.as_ref();
            let under = r.and_then(|r| r.under.as_ref()).and_then(|p| p.surface);
            self.view3d
                .active_surface
                .into_iter()
                .chain(under.map(|s| s.0))
                .collect()
        };
        surfaces.dedup();
        let mut out = Vec::new();
        for surface in surfaces.into_iter().filter_map(|id| doc.get(id)) {
            let w = lg::world(doc, surface);
            for area in doc.children(surface.id) {
                if area.class != c3::LOCKED_CLASS {
                    continue;
                }
                let Some([x, y, width, height]) = c3::rect(area) else {
                    continue;
                };
                let color = if seized_core::drilling::restricts_cutouts(area) {
                    SNAP_COLOR
                } else {
                    REFUSED_COLOR
                };
                let mut points = [
                    (x, y),
                    (x + width, y),
                    (x + width, y + height),
                    (x, y + height),
                ]
                .map(|(x, y)| w.apply(v3(x, y, 0.0)))
                .to_vec();
                out.push(Mark3d::Fill {
                    points: points.clone(),
                    color: color.gamma_multiply(0.2),
                });
                points.push(points[0]);
                out.push(line(points, color, 1.5));
            }
        }
        out
    }

    /// The auxiliary lines, the last measurement and the grid of an activated surface: always
    /// drawn.
    fn standing_lines(&self) -> Vec<Mark3d> {
        let mut out = self
            .view3d
            .active_surface
            .map(|s| self.grid_lines(s))
            .unwrap_or_default();
        out.extend(self.keep_out_marks());
        if let Some(m) = &self.tools3d.merging
            && let Some(body) = self.view3d.picker.body(m.item)
        {
            out.extend(outlines(body, &m.faces, TARGET_COLOR));
        }
        if let (Some(space), Some(s)) = (self.view3d.layout_space, self.session()) {
            for o in s.doc.children(space).filter(|o| o.class == e3::AUX_CLASS) {
                let (a, b) = e3::aux_ends(o);
                out.push(line(vec![a, b], LINE_COLOR, 1.5));
            }
            for o in self.selection3d.iter().filter_map(|id| s.doc.get(*id)) {
                out.extend(aid_marks(&s.doc, o, &Rigid::IDENTITY, SNAP_COLOR));
            }
        }
        // RTE-012: the designations, once the points are large enough to tell apart.
        if self.view3d.show_points && self.view3d.reach() <= LEGIBLE_REACH {
            let named = self.view3d.points.iter().map(|(_, p)| Mark3d::Text {
                at: p.position,
                text: p.designation.clone(),
            });
            out.extend(named);
        }
        let labels = self.view3d.labels.iter().cloned();
        out.extend(labels.map(|(at, text)| Mark3d::Text { at, text }));
        if let Some((a, b)) = self.tools3d.measured {
            out.extend(self.measure_marks(&a, &b));
        }
        out
    }

    /// A measurement as drawn (P3D-040): the first element red, the second yellow, their
    /// projections onto the common mounting surface green, and the shortest way between them.
    fn measure_marks(&self, a: &Pick, b: &Pick) -> Vec<Mark3d> {
        let (m, shared) = self.measurement_3d(a, b);
        let frame = shared.filter(|_| self.edit3d_ui.on_surface);
        let drawn = |p: Vec3| frame.map_or(p, |w| w.apply(p));
        let mut out = Vec::new();
        for (p, color) in [(a, egui::Color32::RED), (b, egui::Color32::YELLOW)] {
            match p.edge {
                Some((from, to)) => out.push(line(vec![from, to], color, 3.0)),
                None => out.push(Mark3d::Point {
                    at: p.at,
                    color,
                    filled: true,
                }),
            }
        }
        let (from, to) = (drawn(m.from), drawn(m.to));
        if frame.is_some() {
            out.extend([from, to].map(|at| Mark3d::Point {
                at,
                color: egui::Color32::GREEN,
                filled: true,
            }));
        }
        out.push(line(vec![from, to], LINE_COLOR, 2.0));
        out.push(Mark3d::Text {
            at: to,
            text: format!("{:.1} mm", m.distance()),
        });
        out
    }

    /// The window with the values of the last measurement (P3D-040).
    fn measure_window(&mut self, ctx: &egui::Context, view: egui::Rect) {
        let Some((a, b)) = self
            .tools3d
            .measured
            .filter(|_| !self.tools3d.measure_hidden)
        else {
            return;
        };
        let i = self.i18n.clone();
        let (m, shared) = self.measurement_3d(&a, &b);
        let mut open = true;
        egui::Window::new(i.tr("Measurement"))
            .id(egui::Id::unique("view3d_measurement"))
            .open(&mut open)
            .pivot(egui::Align2::LEFT_BOTTOM)
            .default_pos(view.left_bottom() + egui::vec2(8.0, -40.0))
            .resizable(false)
            .show(ctx, |ui| {
                ui.add_enabled(
                    shared.is_some(),
                    egui::Checkbox::new(
                        &mut self.edit3d_ui.on_surface,
                        i.tr("Parallel to mounting surface"),
                    ),
                );
                egui::Grid::new("view3d_measurement_values")
                    .striped(true)
                    .show(ui, |ui| {
                        let mut row = |label: &str, value: String| {
                            ui.label(i.tr(label));
                            ui.monospace(value);
                            ui.end_row();
                        };
                        let by = m.by();
                        row("Length", format!("{:.2} mm", m.distance()));
                        for (label, d) in [("dx", by.x), ("dy", by.y), ("dz", by.z)] {
                            row(label, format!("{d:.2} mm"));
                        }
                        let xyz = |p: Vec3| format!("{:.2}  {:.2}  {:.2}", p.x, p.y, p.z);
                        for (label, (from, to)) in
                            [("First element", m.first), ("Second element", m.second)]
                        {
                            row(label, xyz(from));
                            if from != to {
                                row("", xyz(to));
                            }
                        }
                    });
            });
        self.tools3d.measure_hidden = !open;
    }

    /// The input box beside the mouse while a command runs (GED-013): a value for its step.
    /// Whether it took the Esc key.
    fn input_box_3d(&mut self, ui: &egui::Ui, resp: &egui::Response) -> bool {
        use crate::coord_input::{Answer, InputBox};
        let Some(r) = self.tools3d.running.clone() else {
            self.tools3d.input = None;
            return false;
        };
        // Dragged things follow the mouse, there is nothing to type.
        let Some((_, prompt)) = self.step_3d(&r).filter(|_| r.held == Held::Not) else {
            return false;
        };
        if let Some(p) = resp.hover_pos() {
            self.tools3d.input_at = Some(p);
        }
        let always = self.settings.bool(INPUT_BOX_SETTING);
        if !ui.ctx().egui_wants_keyboard_input() && (always || resp.hovered()) {
            InputBox::type_into(&mut self.tools3d.input, ui, always);
        }
        let Some(mut b) = self.tools3d.input.take() else {
            return false;
        };
        let at = self.tools3d.input_at.filter(|p| resp.rect.contains(*p));
        let i = self.i18n.clone();
        let entry = COMMANDS.iter().find(|c| c.4 == r.command);
        let label = i.tr(entry.map_or("Input box", |c| c.1)).to_string();
        let prompt = i.tr(prompt).to_string();
        let picked = r.picks.len();
        let answer = b.show(
            ui.ctx(),
            at.unwrap_or(resp.rect.center()),
            (&label, &prompt),
            &self.settings,
            &i,
        );
        if answer == Some(Answer::Closed) {
            return true;
        }
        self.tools3d.input = Some(b);
        if let Some(Answer::Entered { text, .. }) = answer
            && let Err(e) = self.tool3d_type(&text)
        {
            self.status = i.tr(&e).to_string();
            // To be put right.
            if let Some(b) = &mut self.tools3d.input {
                b.text = text;
            }
        }
        // The next value can follow at once where the next step is a point.
        let point = |r: &Running| {
            let next = self.step_3d(r).map(|(want, _)| want);
            matches!(
                next,
                Some(Want::Surface | Want::Drop | Want::Point | Want::Ground)
            ) && r.picks.len() > picked
        };
        if self.tools3d.running.as_ref().is_some_and(point) {
            self.tools3d.input = Some(InputBox {
                focus: true,
                ..InputBox::default()
            });
        }
        false
    }
}

/// Brings what the view shows up to date with the project.
fn refresh(state: &mut AppState, ctx: &egui::Context) {
    // A layout space deleted (or undone away) closes in the view.
    if let Some(id) = state.view3d.layout_space
        && state.session().is_none_or(|s| s.doc.get(id).is_none())
    {
        state.view3d.close();
    }
    state.forget_gone_3d();
    state.sync_view3d();
    state.set_label_font(ctx);
}

/// The 3D view of a window that is not worked in: it can be looked around in, and the lines
/// above it are there so that nothing moves when it is clicked.
pub fn show_waiting(state: &mut AppState, ui: &mut egui::Ui) {
    refresh(state, ui.ctx());
    let i = state.i18n.clone();
    if state.mouse_space().is_some() {
        bar(state, ui, &i);
    }
    state.view3d.ui(ui, &state.settings, &i);
}

/// The 3D view with its menus and what the mouse does in it.
pub fn show(state: &mut AppState, ui: &mut egui::Ui) {
    refresh(state, ui.ctx());
    let i = state.i18n.clone();
    if state.mouse_space().is_none() {
        state.cancel_tool3d();
        let harness = state.open_harness_document_id().is_some();
        if harness {
            crate::harness_mouse_ui::bar(state, ui, &i);
        }
        let resp = state.view3d.ui(ui, &state.settings, &i);
        if harness {
            state.harness_mouse_3d(&resp, &i);
        }
        return;
    }
    bar(state, ui, &i);
    let running = state.tools3d.running.as_ref();
    state.view3d.digits_taken = running.is_some_and(|r| r.held == Held::Not);
    let resp = state.view3d.ui(ui, &state.settings, &i);
    state.mouse_3d(ui, &resp);
    state.pick_list_3d(ui.ctx());
    state.coinciding_list_3d(ui.ctx());
    merge_window(state, ui.ctx(), &i);
    wc::windows(state, ui.ctx());
    crate::mechanics3d_ui::part_window(state, ui.ctx());
    state.measure_window(ui.ctx(), resp.rect);
    context_menu(state, &resp, &i);
}

impl AppState {
    /// Undo may take away what a command or the view holds on to.
    fn forget_gone_3d(&mut self) {
        let Some(s) = self.project.as_ref().map(|p| &p.session) else {
            return;
        };
        let gone = |id: &ObjectId| s.doc.get(*id).is_none();
        if self.view3d.active_surface.as_ref().is_some_and(gone) {
            self.view3d.active_surface = None;
        }
        if self.tools3d.held_surface.as_ref().is_some_and(gone) {
            self.tools3d.held_surface = None;
        }
        let lost = |r: &Running| {
            let functions = r.devices.iter().map(|d| &d.function);
            r.items.iter().chain(functions).any(gone)
                || r.picks.iter().any(|p| p.item.as_ref().is_some_and(gone))
        };
        if self.tools3d.suspended.as_ref().is_some_and(lost) {
            self.tools3d.suspended = None;
        }
        if self.tools3d.running.as_ref().is_some_and(lost) {
            self.tools3d.running = None;
        }
        let merging = self.tools3d.merging.as_ref();
        if merging.is_some_and(|m| gone(&m.item)) {
            self.tools3d.merging = None;
        }
        self.selection3d.retain(|id| !gone(id));
    }
}

/// The outlines of `faces` of `body`.
fn outlines(
    body: &seized_geom::pick3d::Body<ObjectId>,
    faces: &[usize],
    color: egui::Color32,
) -> Vec<Mark3d> {
    faces
        .iter()
        .flat_map(|f| seized_geom::pick3d::face_outline(&body.model, *f))
        .map(|(a, b)| line(vec![body.at.apply(a), body.at.apply(b)], color, 3.0))
        .collect()
}

/// The question whether the faces in one plane become one mounting surface (P3D-027).
fn merge_window(state: &mut AppState, ctx: &egui::Context, i: &I18n) {
    let Some(m) = state.tools3d.merging.clone() else {
        return;
    };
    let mut answer = None;
    egui::Window::new(i.tr("Merge surfaces"))
        .collapsible(false)
        .resizable(false)
        .show(ctx, |ui| {
            let text = "{n} surfaces framed in yellow lie in the same plane. Merge them into one mounting surface?";
            ui.label(i.tr(text).replace("{n}", &m.faces.len().to_string()));
            answer = crate::panel_layout_nav::yes_no(ui, i);
        });
    let Some(all) = answer else {
        return;
    };
    state.tools3d.merging = None;
    let faces = if all { &m.faces[..] } else { &m.faces[..1] };
    if let Err(e) = state.define_surface_3d(m.item, faces) {
        state.status = i.tr(&e).to_string();
    } else if state.tools3d.suspended.is_some() {
        state.end_tool3d();
    }
}

/// A button for action `id` in a menu, started once the frame is done.
fn action_button(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, id: &str) {
    let Some(label) = state.actions.get(id).map(|d| d.label) else {
        return;
    };
    let key = state.keymap.keys(id).first().cloned().unwrap_or_default();
    let button = egui::Button::new(i.tr(label)).shortcut_text(key);
    if ui.add_enabled(state.action_enabled(id), button).clicked() {
        state.pending_action = Some((id.into(), seized_core::action::ActionContext::new()));
        ui.close();
    }
}

fn context_menu(state: &mut AppState, resp: &egui::Response, i: &I18n) {
    egui::Popup::context_menu(resp).show(|ui| {
        if state.tools3d.running.is_some() {
            if ui.button(i.tr("Cancel")).clicked() {
                state.end_tool3d();
                ui.close();
            }
            return;
        }
        for id in EDIT {
            action_button(state, ui, i, id);
        }
        if let Some(id) = state.selection3d.first().copied()
            && ui.button(i.tr("Properties")).clicked()
        {
            state.layout_space_properties(id);
            ui.close();
        }
    });
}

/// The lines above the view: the menus, and the running command with its options.
fn bar(state: &mut AppState, ui: &mut egui::Ui, i: &I18n) {
    ui.horizontal_wrapped(|ui| {
        for (label, ids) in MENUS {
            ui.menu_button(i.tr(label), |ui| {
                for id in *ids {
                    action_button(state, ui, i, id);
                }
            });
        }
        ui.separator();
        let mut shown = state.settings.bool(vs::GRID_SHOW_SETTING);
        if ui.checkbox(&mut shown, i.tr("Show grid")).changed() {
            state.keep_setting_3d(
                vs::GRID_SHOW_SETTING,
                seized_core::value::Value::Bool(shown),
            );
        }
        let mut snap = state.settings.bool(vs::GRID_SNAP_SETTING);
        if ui.checkbox(&mut snap, i.tr("Snap to grid")).changed() {
            state.keep_setting_3d(vs::GRID_SNAP_SETTING, seized_core::value::Value::Bool(snap));
        }
        // GED-013: in the settings and here.
        let mut always = state.settings.bool(INPUT_BOX_SETTING);
        if ui
            .checkbox(&mut always, i.tr("Input box"))
            .on_hover_text(i.tr("Show the input box whenever a command runs"))
            .changed()
        {
            state.keep_setting_3d(INPUT_BOX_SETTING, seized_core::value::Value::Bool(always));
        }
        let mut step = state.settings.dec(vs::GRID_SIZE_SETTING);
        let before = step;
        ui.add(
            egui::DragValue::new(&mut step)
                .range(0.1..=1000.0)
                .suffix(" mm"),
        );
        ui.menu_button(i.tr("Grid sizes"), |ui| {
            for size in crate::grid::grid_sizes(&state.settings, vs::GRID_SIZES_SETTING) {
                if ui.button(format!("{size} mm")).clicked() {
                    step = size;
                    ui.close();
                }
            }
        });
        if step != before {
            state.keep_setting_3d(vs::GRID_SIZE_SETTING, seized_core::value::Value::Dec(step));
        }
    });
    ui.horizontal(|ui| match state.tools3d.running.clone() {
        Some(r) => running_ui(state, ui, i, &r),
        None => idle_ui(state, ui, i),
    });
    // On lines of their own, so that a narrow view hides none of them and the coordinates in
    // the line above do not push them about while the mouse moves.
    // Not during a drag: the view must not move under the mouse.
    if let Some((command, false)) = state
        .tools3d
        .running
        .as_ref()
        .map(|r| (r.command, r.held != Held::Not))
        && command.has_options()
    {
        ui.horizontal_wrapped(|ui| options_ui(state, ui, i, command));
    }
    ui.add_space(2.0);
}

fn idle_ui(state: &mut AppState, ui: &mut egui::Ui, i: &I18n) {
    if state.view3d.show_paths {
        wc::path_filter_menu(state, ui, i);
    }
    if let Some(only) = state.view3d.only {
        if ui.button(i.tr("Show all")).clicked() {
            state.view3d.only = None;
            state.view3d.active_surface = None;
        }
        ui.label(i.tr(only.label()));
        ui.separator();
    }
    if let Some(s) = state.view3d.active_surface {
        if state.view3d.only.is_none() && ui.button(i.tr("Show all")).clicked() {
            state.view3d.active_surface = None;
        }
        let item = state
            .session()
            .and_then(|x| x.doc.get(s))
            .and_then(|o| o.parent);
        if let Some(id) = item {
            ui.label(state.item_name_3d(id));
        }
        ui.separator();
    }
    let text = match state.selection3d.as_slice() {
        [] => {
            let prompt = state.tools3d.wiring.frame_prompt();
            i.tr(prompt.unwrap_or("Click an item to select it, drag a frame to select several"))
                .to_string()
        }
        [id] => state.item_name_3d(*id),
        ids => i
            .tr("{n} items selected")
            .replace("{n}", &ids.len().to_string()),
    };
    ui.add(egui::Label::new(text).truncate());
}

/// The room kept for the coordinates beside the prompt.
const COORDINATES_WIDTH: f32 = 150.0;

/// Whether the input box shows while a command runs, not only once a number is typed.
const INPUT_BOX_SETTING: &str = "user.graphics.input_box_3d";

fn running_ui(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, r: &Running) {
    if ui.button(i.tr("Cancel")).clicked() {
        state.end_tool3d();
        return;
    }
    if state.tools3d.held_surface.is_some()
        && ui
            .button(i.tr("Release surface"))
            .on_hover_text(i.tr(
                "The mouse rested on this mounting surface and stays on it; choose another one",
            ))
            .clicked()
    {
        state.release_surface_3d();
    }
    if state.wiring_open_ended(r)
        && ui
            .button(i.tr("Finish"))
            .on_hover_text(i.tr("What is picked so far is all (space bar)"))
            .clicked()
        && let Err(e) = state.wiring_confirm()
    {
        state.status = i.tr(&e).to_string();
    }
    if let Some((_, prompt)) = state.step_3d(r) {
        // Cut off, whole under the mouse, where the view is narrow: a line wider than the view
        // would widen it in the middle of a command, and the scene would not fit it any more.
        let room = (ui.available_width() - COORDINATES_WIDTH).max(80.0);
        ui.scope(|ui| {
            ui.set_max_width(room);
            ui.add(egui::Label::new(egui::RichText::new(i.tr(prompt)).strong()).truncate());
        });
    }
    if let Some((_, (x, y))) = r.under.and_then(|p| p.surface) {
        // GED-003: where the mouse is on the surface.
        // Cut off rather than wrapped, which would move the view while the mouse moves.
        let text = egui::RichText::new(format!("X {x:.1}  Y {y:.1}")).monospace();
        ui.add(egui::Label::new(text).truncate());
    }
}

fn number(ui: &mut egui::Ui, i: &I18n, label: &str, v: &mut f64, unit: &str) {
    let l = ui.label(i.tr(label));
    ui.add(egui::DragValue::new(v).suffix(unit.to_string()))
        .labelled_by(l.id);
}

/// The extrusion outline a user-defined rail or wiring comb is drawn from (MD-054, MD-057).
fn outline_option(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, kind: LengthKind) {
    let chosen = state.logic_ui.mechanics.outline_of(kind);
    let box_shaped = i.tr("None (box)").to_string();
    let shown = chosen.map_or_else(|| box_shaped.clone(), |(n, _)| n.clone());
    let mut picked = None;
    egui::ComboBox::from_label(i.tr("Outline"))
        .selected_text(shown.clone())
        .show_ui(ui, |ui| {
            if ui.selectable_label(chosen.is_none(), &box_shaped).clicked() {
                picked = Some(None);
            }
            // Read only while the list is open.
            for f in state.outline_files() {
                let extension = f.extension().and_then(|e| e.to_str());
                let name = f.file_stem().map(|n| n.to_string_lossy().into_owned());
                if extension != Some(seized_core::outline::Kind::Extrusion.extension()) {
                    continue;
                }
                let name = name.unwrap_or_default();
                if ui.selectable_label(shown == name, &name).clicked() {
                    picked = Some(Some((name, f)));
                }
            }
        });
    let outline = match picked {
        None => return,
        Some(None) => Ok(None),
        Some(Some((name, f))) => seized_store::outline_file::load(&f).map(|o| Some((name, o))),
    };
    let set = outline.and_then(|o| state.logic_ui.mechanics.set_outline(kind, o));
    if let Err(e) = set {
        state.status = e;
    }
}

/// The corner under the mouse of what stands there, named by `label`.
fn corner_option(
    ui: &mut egui::Ui,
    i: &I18n,
    corner: &mut Corner,
    label: impl Fn(Corner) -> &'static str,
) {
    egui::ComboBox::from_label(i.tr("Handle"))
        .selected_text(i.tr(label(*corner)))
        .show_ui(ui, |ui| {
            for c in Corner::ALL {
                ui.selectable_value(corner, c, i.tr(label(c)));
            }
        });
}

/// Whether a panel or enclosure is hung below the item it is put on (P3D-013).
fn hierarchy_option(state: &mut AppState, ui: &mut egui::Ui, i: &I18n) {
    ui.checkbox(
        &mut state.tools3d.in_hierarchy,
        i.tr("Integrate into enclosure hierarchy"),
    );
}

/// Whether the devices in hand keep to the crossings of a grid on the surface clicked last or
/// go anywhere on it (P3D-030).
fn grid_options(state: &mut AppState, ui: &mut egui::Ui, i: &I18n) {
    let (Some((surface, chosen)), Some(s)) = (state.tools3d.snap_on, state.session()) else {
        return;
    };
    let name = |grid: Option<ObjectId>| {
        let Some(o) = grid.and_then(|id| s.doc.get(id)) else {
            return i.tr("Mounting surface").to_string();
        };
        let label = i.tr("Mounting grid");
        match o.text(lg::NAME_KEY) {
            "" => label.to_string(),
            name => format!("{label}: {name}"),
        }
    };
    let grids = lg::grids_on(&s.doc, surface);
    let mut picked = chosen;
    egui::ComboBox::from_label(i.tr("Snap to"))
        .selected_text(name(chosen))
        .show_ui(ui, |ui| {
            for g in std::iter::once(None).chain(grids.into_iter().map(Some)) {
                ui.selectable_value(&mut picked, g, name(g));
            }
        });
    state.tools3d.snap_on = Some((surface, picked));
}

fn pattern_options(state: &mut AppState, ui: &mut egui::Ui, i: &I18n) {
    let mut choices: Vec<Vec<String>> = Vec::new();
    if let (Some(s), Some(r)) = (state.session(), &state.tools3d.running) {
        for d in state.next_devices(&s.doc, r) {
            let c = crate::devices3d_ui::pattern_choice(&s.doc, d.unit);
            if let Some(c) = c.filter(|c| !choices.contains(c)) {
                choices.push(c);
            }
        }
    }
    for c in choices {
        let chosen = state.tools3d.patterns.get(&c).unwrap_or(&c[0]).clone();
        let shown = |p: &str| {
            if p.is_empty() {
                i.tr("Those of the part").to_string()
            } else {
                p.to_string()
            }
        };
        let l = ui.label(i.tr("Used drilling pattern"));
        egui::ComboBox::from_id_salt(("drilling_pattern", &c))
            .selected_text(shown(&chosen))
            .show_ui(ui, |ui| {
                for p in c.iter().map(String::as_str).chain([""]) {
                    if ui.selectable_label(chosen == p, shown(p)).clicked() {
                        state.tools3d.patterns.insert(c.clone(), p.to_string());
                    }
                }
            })
            .response
            .labelled_by(l.id);
    }
}

/// How several placed together follow each other (P3D-013): the placing mode, those of
/// `without` left out, and the distance.
pub(crate) fn row_fields(
    ui: &mut egui::Ui,
    i: &I18n,
    a: &mut ar::Arrangement,
    without: &[PlacingMode],
) {
    egui::ComboBox::from_label(i.tr("Placing mode"))
        .selected_text(i.tr(a.mode.label()))
        .show_ui(ui, |ui| {
            for m in PlacingMode::ALL
                .into_iter()
                .filter(|m| !without.contains(m))
            {
                ui.selectable_value(&mut a.mode, m, i.tr(m.label()));
            }
        });
    number(ui, i, "Distance", &mut a.distance, " mm");
    let mut centres = a.reference == DistanceReference::Centers;
    if ui
        .checkbox(&mut centres, i.tr("Centre to centre"))
        .changed()
    {
        a.reference = if centres {
            DistanceReference::Centers
        } else {
            DistanceReference::Edges
        };
    }
}

/// The handle that what `command` holds hangs on; whether it is the one its 3D macro defines.
fn handle_options(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, command: Command) -> bool {
    let handle = state.handle_in_hand();
    let own = handle.is_some();
    let restricted = handle.is_some_and(|h| h.permitted.is_some());
    if restricted {
        let mut on = !state.tools3d.free_handles;
        ui.checkbox(&mut on, i.tr("Extended handle logic"));
        state.tools3d.free_handles = !on;
    }
    let fixed = restricted && !state.tools3d.free_handles;
    let a = state.tools3d.arrangement_of_mut(command);
    const GRAPHICAL: &str = "Graphical macro";
    let graphical = fixed || (a.graphical && own);
    let label = if graphical {
        GRAPHICAL
    } else {
        a.handle.label()
    };
    ui.add_enabled_ui(!fixed, |ui| {
        egui::ComboBox::from_label(i.tr("Handle"))
            .selected_text(i.tr(label))
            .show_ui(ui, |ui| {
                if own && ui.selectable_label(graphical, i.tr(GRAPHICAL)).clicked() {
                    a.graphical = true;
                }
                for h in Handle::ALL {
                    let on = !graphical && a.handle == h;
                    if ui.selectable_label(on, i.tr(h.label())).clicked() {
                        (a.handle, a.graphical) = (h, false);
                    }
                }
            });
    });
    graphical
}

/// The variant, handle, turn and offset of the 3D macro in hand (P3D-044).
fn macro_options(state: &mut AppState, ui: &mut egui::Ui, i: &I18n) {
    let Some(m) = &state.tools3d.macro_in_hand else {
        return;
    };
    let (path, before, variants) = (m.path.clone(), m.letter, m.variants.clone());
    let mut letter = before;
    ui.add_enabled_ui(variants.len() > 1, |ui| {
        egui::ComboBox::from_label(i.tr("Variant"))
            .selected_text(letter.to_string())
            .show_ui(ui, |ui| {
                for (l, description) in &variants {
                    ui.selectable_value(&mut letter, *l, format!("{l}  {description}"));
                }
            });
    });
    if letter != before {
        if let Err(e) = state.hold_3d_macro(&path, letter) {
            state.status = e;
        }
        return;
    }
    handle_options(state, ui, i, Command::InsertMacro);
    let a = state.tools3d.arrangement_of_mut(Command::InsertMacro);
    number(ui, i, "Angle", &mut a.angle, "°");
    if ui.button(i.tr("Change rotation angle")).clicked() {
        a.angle = (a.angle + QUARTER) % 360.0;
    }
    offset_options(ui, i, a);
    grid_options(state, ui, i);
}

fn offset_options(ui: &mut egui::Ui, i: &I18n, a: &mut ar::Arrangement) {
    ui.label(i.tr("Offset"));
    for v in [&mut a.offset.0, &mut a.offset.1, &mut a.offset.2] {
        ui.add(egui::DragValue::new(v));
    }
}

/// The options of `command`.
fn options_ui(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, command: Command) {
    match command {
        Command::Devices => {
            let graphical = handle_options(state, ui, i, command);
            let a = &mut state.tools3d.arrangement;
            ui.add_enabled_ui(!graphical, |ui| {
                ui.checkbox(&mut a.clearances, i.tr("With regard to mounting clearance"));
            });
            row_fields(ui, i, a, &[]);
            let in_hand = state
                .tools3d
                .running
                .as_ref()
                .map_or(0, |r| r.devices.len());
            if in_hand > 1 && a.mode != PlacingMode::Individual {
                let quantity = &mut state.tools3d.quantity;
                let mut n = quantity.unwrap_or(in_hand).min(in_hand);
                let l = ui.label(i.tr("Quantity"));
                let field = egui::DragValue::new(&mut n).range(1..=in_hand);
                let field = ui.add(field).labelled_by(l.id);
                if field.changed() {
                    *quantity = (n < in_hand).then_some(n);
                }
                let hint = "So many are placed with one click. The rest stays in hand and goes on with the row.";
                field.on_hover_text(i.tr(hint));
            }
            number(ui, i, "Angle", &mut a.angle, "°");
            offset_options(ui, i, a);
            let mut shown = !state.tools3d.hide_connections;
            ui.checkbox(&mut shown, i.tr("Connection preview"));
            state.tools3d.hide_connections = !shown;
            pattern_options(state, ui, i);
            grid_options(state, ui, i);
        }
        Command::Length(kind) => {
            if crate::mechanics3d_ui::MechanicsUi::takes_outline(kind) {
                outline_option(state, ui, i, kind);
            }
            let from_part = part_option(state, ui, i, FromPart::Length(kind));
            let m = &mut state.logic_ui.mechanics;
            let mut p = m.profile_of(kind);
            let drawn = from_part || m.outline_of(kind).is_some();
            ui.label(i.tr("Profile"));
            for v in [&mut p.0, &mut p.1] {
                ui.add_enabled(!drawn, egui::DragValue::new(v).range(1.0..=500.0));
            }
            m.set_profile(kind, p);
            length_handle_option(ui, i, &mut m.length_handle);
            ui.checkbox(&mut state.tools3d.free_angle, i.tr("Any direction"));
        }
        Command::Enclosure => {
            let typed = !part_option(state, ui, i, FromPart::Enclosure);
            let m = &mut state.logic_ui.mechanics;
            ui.label(i.tr("W × D × H"));
            for v in [&mut m.enclosure.0, &mut m.enclosure.1, &mut m.enclosure.2] {
                ui.add_enabled(typed, egui::DragValue::new(v).range(60.0..=10_000.0));
            }
            let label = i.tr("Component-type enclosure");
            ui.add_enabled(typed, egui::Checkbox::new(&mut m.component_type, label));
            corner_option(ui, i, &mut m.corner, |c| c.labels().0);
            hierarchy_option(state, ui, i);
        }
        Command::Panel => {
            let typed = !part_option(state, ui, i, FromPart::Panel);
            let m = &mut state.logic_ui.mechanics;
            ui.label(i.tr("W × H × D"));
            for v in [&mut m.panel.0, &mut m.panel.1, &mut m.panel.2] {
                ui.add_enabled(typed, egui::DragValue::new(v).range(0.5..=10_000.0));
            }
            corner_option(ui, i, &mut m.corner, |c| c.labels().1);
            hierarchy_option(state, ui, i);
        }
        Command::Busbars => {
            let had = state
                .logic_ui
                .mechanics
                .part_of(FromPart::Busbars)
                .is_some();
            let typed = !part_option(state, ui, i, FromPart::Busbars);
            let p = &mut state.place_ui;
            if had && typed {
                // What the part said goes with it.
                p.busbars = crate::devices3d_ui::PlaceUi::default().busbars;
            }
            let l = ui.label(i.tr("Poles"));
            ui.add_enabled(
                typed,
                egui::DragValue::new(&mut p.busbars.poles).range(1..=8),
            )
            .labelled_by(l.id);
            let l = ui.label(i.tr("Supports"));
            ui.add(egui::DragValue::new(&mut p.supports).range(0..=20))
                .labelled_by(l.id);
            // The handle of the supports' 3D macro goes first.
            if p.busbars.support.handle.is_none() {
                length_handle_option(ui, i, &mut state.logic_ui.mechanics.length_handle);
            }
            ui.checkbox(&mut state.tools3d.free_angle, i.tr("Any direction"));
        }
        Command::InsertMacro => macro_options(state, ui, i),
        Command::Cutout | Command::CutoutPattern => {
            crate::drilling3d_ui::options_ui(state, ui, i, command == Command::CutoutPattern);
        }
        Command::Move | Command::Copy => {
            if command == Command::Copy {
                let l = ui.label(i.tr("Total"));
                ui.add(egui::DragValue::new(&mut state.edit3d_ui.total).range(2..=100))
                    .labelled_by(l.id);
            }
            offset_fields(state, ui, i);
            let label = match command {
                Command::Copy => "Duplicate by offset",
                _ => "Move by offset",
            };
            if ui.button(i.tr(label)).clicked()
                && let Err(e) = state.move_by_offset_3d()
            {
                state.status = e;
            }
            let items = state.tools3d.running.as_ref().map(|r| &r.items[..]);
            if let (Some(items), Some(s)) = (items, state.session())
                && has_structure(&s.doc, items)
            {
                hierarchy_option(state, ui, i);
            }
        }
        Command::Rotate => number(ui, i, "Angle", &mut state.edit3d_ui.angle, "°"),
        Command::Measure => {
            let label = i.tr("Parallel to mounting surface");
            ui.checkbox(&mut state.edit3d_ui.on_surface, label);
        }
        Command::Point(kind) => {
            let l = ui.label(i.tr(if kind == Kind::BasePoint {
                "Base point name"
            } else {
                "Name"
            }));
            ui.add(
                egui::TextEdit::singleline(&mut state.logic_ui.base_point_name)
                    .desired_width(140.0),
            )
            .labelled_by(l.id);
            number(ui, i, "Angle", &mut state.tools3d.point_angle, "°");
            offset_fields(state, ui, i);
        }
        Command::MountingGrid => {
            let g = &mut state.tools3d.grid;
            ui.label(i.tr("Increments"));
            for v in [&mut g.increments.0, &mut g.increments.1] {
                ui.add(egui::DragValue::new(v).range(0.1..=1000.0).suffix(" mm"));
            }
            ui.label(i.tr("Lines (0: up to the edge)"));
            for v in [&mut g.lines.0, &mut g.lines.1] {
                ui.add(egui::DragValue::new(v).range(0..=1000));
            }
        }
        Command::RoutingPath => offset_fields(state, ui, i),
        // Both corners lie on the surface.
        Command::LockedArea | Command::RestrictedArea => {
            let o = &mut state.tools3d.offset;
            number(ui, i, "Offset X", &mut o.0, " mm");
            number(ui, i, "Offset Y", &mut o.1, " mm");
        }
        Command::Wiring(w) => {
            wc::options_ui(state, ui, i, w);
            if w.has_offset() {
                offset_fields(state, ui, i);
            }
        }
        Command::Copper(c) => cc::options_ui(state, ui, i, c),
        Command::DefinePoint => {
            let next = state.next_designation_3d();
            let l = ui.label(i.tr("Designation"));
            ui.add(
                egui::TextEdit::singleline(&mut state.tools3d.designation)
                    .desired_width(60.0)
                    .hint_text(next),
            )
            .labelled_by(l.id);
            offset_fields(state, ui, i);
        }
        // `has_options` has the same commands.
        _ => {}
    }
}

/// The offset added to what is picked (RTE-013, P3D-035).
fn offset_fields(state: &mut AppState, ui: &mut egui::Ui, i: &I18n) {
    let o = &mut state.tools3d.offset;
    for (label, v) in [
        ("Offset X", &mut o.0),
        ("Offset Y", &mut o.1),
        ("Offset Z", &mut o.2),
    ] {
        number(ui, i, label, v, " mm");
    }
}

const LENGTH_HANDLES: [LengthHandle; 3] = [
    LengthHandle::Center,
    LengthHandle::Top,
    LengthHandle::Bottom,
];

fn length_handle_option(ui: &mut egui::Ui, i: &I18n, handle: &mut LengthHandle) {
    egui::ComboBox::from_label(i.tr("Handle"))
        .selected_text(i.tr(length_handle_label(*handle)))
        .show_ui(ui, |ui| {
            for h in LENGTH_HANDLES {
                ui.selectable_value(handle, h, i.tr(length_handle_label(h)));
            }
        });
}

fn length_handle_label(h: LengthHandle) -> &'static str {
    match h {
        LengthHandle::Center => "Centre",
        LengthHandle::Top => "Top",
        LengthHandle::Bottom => "Bottom",
    }
}

pub fn register(r: &mut seized_core::action::ActionRegistry<AppState>) {
    use seized_core::action::{ActionDef, KeyScope};
    let def = |id, label, description, key| {
        ActionDef::new(id, label, description)
            .channels(crate::actions::NOT_ON_RIBBON)
            .shortcut(key)
            .scope(KeyScope::View3d)
    };
    for (id, label, description, key, command) in COMMANDS.iter().copied() {
        let mut def = def(id, label, description, key);
        // They wait for clicks in the view; ADR-0298 lists the older ones.
        def.ui_only = matches!(command, Command::Wiring(_) | Command::Copper(_));
        r.register(def, move |s: &mut AppState, _| {
            s.start_tool3d(command).map_err(crate::actions::fail)
        });
        r.enabled_when(id, move |s| {
            s.mouse_space().is_some()
                && (!command.edits() || s.can_edit())
                && (!command.needs_selection() || !s.selection3d.is_empty())
        });
    }
    r.register(
        def(
            "view3d.save_macro",
            "Save as 3D macro",
            "Save the selected items, or the whole layout space, as a variant of a 3D macro",
            None,
        )
        .ui_only(),
        |s: &mut AppState, _| s.ask_save_3d_macro().map_err(crate::actions::fail),
    );
    r.enabled_when("view3d.save_macro", |s| {
        s.mouse_space().is_some() && s.can_edit()
    });
    type Run = fn(&mut AppState) -> Result<(), String>;
    /// Id, label, description, shortcut, how many selected items it needs, and what it does.
    type OnSelection = (
        &'static str,
        &'static str,
        &'static str,
        Option<&'static str>,
        usize,
        Run,
    );
    let selection: [OnSelection; 14] = [
        (
            "view3d.delete",
            "Delete",
            "Delete the selected 3D items with all mounted on them, auxiliary lines and mounting aids",
            Some("Delete"),
            1,
            AppState::delete_selected_3d,
        ),
        (
            "view3d.rotate_90",
            "Rotate by 90°",
            "Turn the selected items, or the devices or the point in hand, by a right angle",
            Some("Ctrl+R"),
            0,
            AppState::rotate_quarter_3d,
        ),
        (
            "view3d.group",
            "Group",
            "Make the selected items one group, which is selected and moved together",
            None,
            2,
            |s| s.group_3d(&s.selected_items_3d()),
        ),
        (
            "view3d.ungroup",
            "Ungroup",
            "Take the group of the selected item apart",
            None,
            1,
            |s| {
                let id = *s.selection3d.first().ok_or("Select 3D items first")?;
                s.ungroup_3d(id)
            },
        ),
        (
            "view3d.align_horizontal",
            "Align horizontally",
            "Put the middles of the selected items on one horizontal line of their surface",
            None,
            2,
            |s| s.align_3d(&s.selected_items_3d(), true),
        ),
        (
            "view3d.align_vertical",
            "Align vertically",
            "Put the middles of the selected items on one vertical line of their surface",
            None,
            2,
            |s| s.align_3d(&s.selected_items_3d(), false),
        ),
        (
            "view3d.space_horizontal",
            "Space evenly across",
            "Make the gaps between the selected items equal from left to right",
            None,
            3,
            |s| s.distribute_3d(&s.selected_items_3d(), true),
        ),
        (
            "view3d.space_vertical",
            "Space evenly upwards",
            "Make the gaps between the selected items equal from bottom to top",
            None,
            3,
            |s| s.distribute_3d(&s.selected_items_3d(), false),
        ),
        (
            "view3d.line_up_left",
            "Line up to the left",
            "Close the gaps between the selected items towards the left one",
            None,
            2,
            |s| s.line_up_3d(&s.selected_items_3d(), PlacingMode::RightToLeft),
        ),
        (
            "view3d.line_up_right",
            "Line up to the right",
            "Close the gaps between the selected items towards the right one",
            None,
            2,
            |s| s.line_up_3d(&s.selected_items_3d(), PlacingMode::LeftToRight),
        ),
        (
            "view3d.line_up_top",
            "Line up to the top",
            "Close the gaps between the selected items towards the top one",
            None,
            2,
            |s| s.line_up_3d(&s.selected_items_3d(), PlacingMode::BottomToTop),
        ),
        (
            "view3d.line_up_bottom",
            "Line up to the bottom",
            "Close the gaps between the selected items towards the bottom one",
            None,
            2,
            |s| s.line_up_3d(&s.selected_items_3d(), PlacingMode::TopToBottom),
        ),
        (
            "view3d.align_on_grid",
            "Align on grid",
            "Move the selected items to the nearest crossing of the 3D grid",
            None,
            1,
            |s| {
                let step = s
                    .settings
                    .dec(seized_core::view3d_settings::GRID_SIZE_SETTING);
                s.align_on_grid_3d(&s.selected_items_3d(), step)
            },
        ),
        (
            "view3d.next_handle",
            "Next handle",
            "Hold what is being placed by its next handle",
            Some("A"),
            0,
            |s| {
                s.next_handle_3d();
                Ok(())
            },
        ),
    ];
    for (id, label, description, key, count, run) in selection {
        r.register(
            def(id, label, description, key),
            move |s: &mut AppState, _| run(s).map_err(crate::actions::fail),
        );
        r.enabled_when(id, move |s| {
            s.mouse_space().is_some()
                && s.can_edit()
                && s.selection3d.len() >= count
                && (count > 0 || s.tools3d.running.is_some() || !s.selection3d.is_empty())
        });
    }
    r.register(
        def(
            "view3d.show_all",
            "Show all",
            "Show the whole layout space again: no single surface or kind of item, and nothing hidden",
            None,
        ),
        |s: &mut AppState, _| s.show_all_3d().map_err(crate::actions::fail),
    );
    r.enabled_when("view3d.show_all", |s| s.mouse_space().is_some());
    for (id, only, description) in [
        (
            "view3d.only_mounting_panels",
            Only::MountingPanels,
            "Show only the mounting panels with what is mounted on them",
        ),
        (
            "view3d.only_doors",
            Only::Doors,
            "Show only the doors with what is mounted on them",
        ),
        (
            "view3d.only_copper",
            Only::Copper,
            "Show only the copper busbars with what is mounted on them",
        ),
    ] {
        r.register(
            def(id, only.label(), description, None),
            move |s: &mut AppState, _| {
                s.view3d.only = Some(only);
                Ok(())
            },
        );
        r.enabled_when(id, |s| s.mouse_space().is_some());
    }
    for (k, (id, label)) in SAVED_VIEWS.into_iter().enumerate() {
        let n = k as i64 + 1;
        r.register(
            def(
                id,
                label,
                "Use the saved view on this tile of the open layout space or harness document",
                None,
            ),
            move |s: &mut AppState, _| s.use_layout_view(n).map_err(crate::actions::fail),
        );
        r.enabled_when(id, |s| s.view3d.layout_space.is_some());
    }
}

impl AppState {
    /// The designation the connection point being defined gets when none is typed.
    fn next_designation_3d(&self) -> String {
        let item = self
            .tools3d
            .running
            .as_ref()
            .and_then(|r| r.picks.first()?.item);
        item.and_then(|id| {
            let doc = &self.session()?.doc;
            let c = self.completion();
            Some(seized_core::point_pattern3d::next_designation(
                doc,
                doc.get(id)?,
                &c,
            ))
        })
        .unwrap_or_default()
    }

    /// The handle that the 3D macro in hand, or that of the device in hand, defines.
    fn handle_in_hand(&self) -> Option<&d3::BodyHandle> {
        self.tools3d.handle_of(self.tools3d.running.as_ref()?)
    }

    fn next_handle_3d(&mut self) {
        let Some(r) = &self.tools3d.running else {
            return;
        };
        if matches!(r.command, Command::Length(_) | Command::Busbars) {
            let h = &mut self.logic_ui.mechanics.length_handle;
            let k = LENGTH_HANDLES.iter().position(|x| x == h).unwrap_or(0);
            *h = LENGTH_HANDLES[(k + 1) % LENGTH_HANDLES.len()];
        } else if matches!(r.command, Command::Enclosure | Command::Panel) {
            let corner = &mut self.logic_ui.mechanics.corner;
            *corner = corner.next();
        } else if let c @ (Command::Cutout | Command::CutoutPattern) = r.command {
            self.cutout_ui.next_handle(c == Command::CutoutPattern);
        } else {
            // The handle of the 3D macro comes after the last of the nine.
            let command = r.command;
            let own = self.handle_in_hand().is_some();
            let a = self.tools3d.arrangement_of_mut(command);
            if own && !a.graphical && a.handle.next() == Handle::LOWER_LEFT {
                a.graphical = true;
            } else {
                a.handle = a.handle.next();
                a.graphical = false;
            }
        }
    }

    pub fn keep_setting_3d(&mut self, path: &str, value: seized_core::value::Value) {
        if let Err(e) = self.set_setting(path, value) {
            self.report_error(e.to_string());
        }
    }
}
