//! Autoconnect lines and connections (T4.1, T4.3, ADR-0037, ADR-0042; spec CON-001,
//! CON-003, CON-008, CON-023, CON-024, CON-029, DEV-037).
//!
//! An autoconnect line joins two connection points of a schematic page that face each other
//! exactly horizontally or vertically. Lines are derived from the placed components and
//! connection symbols and never stored; break points cut them. A connection is a data object
//! under the project root naming its two ends (function and function connection point); the
//! connection update produces connections by tracking from each function's points along the
//! lines and through connection symbols to the functions they reach, and keeps an existing
//! connection's object, and whatever was set on it, while its pair of ends stays connected.

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet, HashMap};

use crate::command::Change;
use crate::format::{Choice, choice_enum};
use crate::function::{self, Function, Representation};
use crate::identifier::{Block, DEVICE_BLOCKS};
use crate::identifier_db::IdentifierOrder;
use crate::object::{Document, Object, ObjectId};
use crate::page::{NaturalKey, PageRef, PageType};
use crate::point_logic::{PointKind, SourceTarget};
use crate::symbol::{Direction, POINT_DESIGNATION, PlacedPoint};
use crate::value::Value;
use seized_geom::Point;

pub const CLASS: &str = "connection";
pub const SOURCE_FUNCTION_KEY: &str = "source_function";
pub const SOURCE_POINT_KEY: &str = "source_point";
pub const TARGET_FUNCTION_KEY: &str = "target_function";
pub const TARGET_POINT_KEY: &str = "target_point";
/// The connection point type the connection inherits from its ends (CON-023).
pub const KIND_KEY: &str = "connection_kind";
/// The connection definition (CON-029); a function's key is the same property.
pub const DEFINITION_KEY: &str = function::DEFINITION_KEY;
pub const ADMINISTRATION_KEY: &str = "type_of_administration";
pub const REPRESENTATION_KEY: &str = "representation_type";
pub const EXCHANGE_KEY: &str = "exchange_source_and_target";
/// The connection belongs in a cable (from the terminal targets, CON-028, TRM-027).
pub const CABLE_CONNECTION_KEY: &str = "cable_connection";
/// The pages the connection was produced from, as ids separated by spaces.
pub const PAGES_KEY: &str = "connection_pages";
/// Project option (CON-024): the end placed first graphically is the source.
pub const FROM_PLACEMENT_SETTING: &str = "project.connections.from_placement";
/// User option (CON-036): update connections after each edit step and on switching pages.
pub const AUTO_UPDATE_SETTING: &str = "user.connections.update_automatically";
/// User option (CON-036): a manual update covers the whole project; off, the selection.
pub const UPDATE_PROJECT_SETTING: &str = "user.connections.update_whole_project";
/// The connection definition points a placed connection was resolved from, as ids separated
/// by spaces (T4.7: the potential update resolves it again without its course).
pub const DEFINITION_POINTS_KEY: &str = "connection_definition_point_ids";
/// The mechanical feedthroughs a connection passes (CON-014), in order, separated by spaces:
/// each a function's id and its two points, `id:1:2`.
pub const FEEDTHROUGHS_KEY: &str = "connection_feedthrough_ids";
/// On a page: the fingerprint of the content its connections were last produced from
/// (ADR-0037); absent while it has nothing to connect.
pub const FINGERPRINT_KEY: &str = "connection_fingerprint";

/// Coordinates closer than this (mm) are equal: 1 µm.
const TOLERANCE: f64 = 1e-3;

choice_enum!(
    /// Type of administration (CON-029, CON shared rules).
    Administration {
        Placed = 1 => "Placed",
        Unplaced = 2 => "Unplaced",
        NetBased = 3 => "Net-based",
        Jumper = 4 => "Jumper (automatic)",
        Direct = 5 => "Direct (automatic)",
        MultiLine = 6 => "Multi-line (automatic)",
        Unrouted = 7 => "Unrouted",
    }
);

choice_enum!(
    /// Representation type of a connection (DEV-037, CON shared rules). "Not defined"
    /// derives it from the targets.
    ConnectionRepresentation {
        NotDefined = 0 => "Not defined",
        MultiLine = 1 => "Multi-line",
        SingleLine = 2 => "Single-line",
        PAndI = 3 => "P&I diagram",
        FunctionOverview = 4 => "Function overview (fluid power)",
        External = 5 => "External",
        Graphic = 6 => "Graphic",
    }
);

impl ConnectionRepresentation {
    /// Graphic and external connections take no part in reports, numbering and checks.
    pub fn is_logical(self) -> bool {
        !matches!(
            self,
            ConnectionRepresentation::Graphic | ConnectionRepresentation::External
        )
    }
}

/// What the update needs besides the document. The app sets it from its settings.
#[derive(Debug, Clone, PartialEq)]
pub struct Options {
    /// Run the update after each edit step (CON-036, user option).
    pub auto: bool,
    /// CON-024: source and target from placement instead of the device tags.
    pub from_placement: bool,
    /// CON-042: the project's defaults of new connections.
    pub defaults: crate::connection_data::Defaults,
    /// CON-030: the project's colour table.
    pub colors: Vec<crate::connection_data::ColorEntry>,
    /// The project's source language: an unknown colour code is kept in it (CON-030).
    pub source: crate::value::Lang,
    /// CON-031: the project's length unit.
    pub length_unit: crate::connection_data::LengthUnit,
    /// CON-043: PE terminals with rail contact are joined in strip order.
    pub pe_rail: bool,
    /// CON-043: a net definition point with daisy chains also takes over its net's straight
    /// lines, and the saddle jumpers between its points.
    pub net_manage_all: bool,
    pub net_saddle_jumpers: bool,
    /// CON-043: pins' direct connection points always make direct connections.
    pub direct_pins: bool,
    /// TRM-019: associated distributed terminals connected, and jumper optimization.
    pub distributed: crate::distributed::Settings,
    /// CAB-019: lines coloured by potential, not by cable.
    pub line_by_potential: bool,
    /// CAB-019: the symbols of definition points placed for cables and shields.
    pub cable_points: crate::cable::PointSymbols,
    /// MAC-002: a macro project makes connections within pages only: none joined through
    /// interruption points, no bus links.
    pub macro_project: bool,
    /// FLU-029: what each fluid trade's and process engineering's connections default to, in
    /// place of `defaults`: their function definition among them.
    pub trade_defaults: Vec<(crate::trade::Trade, crate::connection_data::Defaults)>,
    /// PRE-042: the connections of a piping run in its flow direction.
    pub piping_logic: bool,
}

impl Default for Options {
    fn default() -> Self {
        use crate::connection_data as cd;
        Self {
            auto: true,
            from_placement: false,
            defaults: Default::default(),
            colors: cd::parse_color_table(cd::DEFAULT_COLOR_TABLE),
            source: crate::value::Lang::new("en"),
            length_unit: cd::LengthUnit::M,
            pe_rail: false,
            net_manage_all: false,
            net_saddle_jumpers: false,
            direct_pins: true,
            distributed: crate::distributed::Settings {
                connect: true,
                optimize: false,
            },
            line_by_potential: false,
            cable_points: Default::default(),
            macro_project: false,
            trade_defaults: Vec::new(),
            piping_logic: true,
        }
    }
}

impl Options {
    pub fn from_settings(s: &crate::settings::Settings) -> Self {
        use crate::connection_data as cd;
        Self {
            auto: s.bool(AUTO_UPDATE_SETTING),
            from_placement: s.bool(FROM_PLACEMENT_SETTING),
            defaults: cd::Defaults::from_settings(s, cd::DEFAULTS_PREFIX),
            colors: cd::parse_color_table(&s.text(cd::COLOR_TABLE_SETTING)),
            source: crate::value::Lang::new(s.text("project.language.source")),
            length_unit: cd::project_length_unit(s),
            pe_rail: s.bool(crate::jumper::PE_RAIL_SETTING),
            net_manage_all: s.bool(crate::net::MANAGE_ALL_SETTING),
            // CON-043: the optimization decides about saddle jumpers itself.
            net_saddle_jumpers: s.bool(crate::net::MANAGE_SADDLE_SETTING)
                && !crate::distributed::Settings::from_settings(s).optimize,
            direct_pins: s.bool(crate::jumper::DIRECT_PINS_SETTING),
            distributed: crate::distributed::Settings::from_settings(s),
            line_by_potential: s.bool(cd::LINE_BY_POTENTIAL_SETTING),
            cable_points: crate::cable::PointSymbols::from_settings(s),
            macro_project: crate::macro_box::is_macro_project(s),
            trade_defaults: crate::fluid_line::defaults(s),
            piping_logic: s.bool(crate::piping::LOGIC_SETTING),
        }
    }
}

/// A connection's Source and Target properties: its ends by name (`-K1:A1`, `-X1:3`),
/// derived from the ends it joins.
pub const SOURCE_KEY: &str = "source";
pub const TARGET_KEY: &str = "target";

/// How connection point `point` of function `f`, whose device tag reads `dt`, is named:
/// the DT, then the point's designation (its number where it has none). A terminal is
/// named by its designation within the strip (TRM-026), a multi-level terminal's level
/// beside it (CON-039).
pub fn end_name(dt: &str, f: &Object, point: usize) -> String {
    let terminal = crate::terminal::designation(f);
    if crate::terminal::is_terminal(f) && !terminal.is_empty() {
        return match crate::terminal::level(f) {
            level if level > 0 => format!("{dt}:{terminal} ({level})"),
            _ => format!("{dt}:{terminal}"),
        };
    }
    let designation = u16::try_from(point)
        .ok()
        .and_then(|slot| f.props.get(crate::symbol::POINT_DESIGNATION, slot))
        .and_then(Value::as_text)
        .filter(|d| !d.is_empty())
        .map_or_else(|| point.to_string(), str::to_string);
    format!("{dt}:{designation}")
}

/// One end of a connection: a function and its connection point (1-based).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct End {
    pub function: ObjectId,
    pub point: usize,
}

/// A placed connection point that can take part in autoconnecting: a component's, or a
/// connection symbol's (ADR-0042).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PagePoint {
    /// The component (function) or connection symbol.
    pub object: ObjectId,
    /// The function connection point (FUN-009), or the connection symbol's point.
    pub point: usize,
    pub at: Point,
    pub direction: Direction,
    /// A function's point: a connection end. Connection symbols are never targets.
    pub target: bool,
}

impl PagePoint {
    /// The connection end it is; meaningful for target points only.
    pub fn end(&self) -> End {
        End {
            function: self.object,
            point: self.point,
        }
    }
}

/// The placed connection points of component `o` with `points` (its variant's, in place),
/// each with the function point it stands for (FUN-009); symbol points without one take no
/// part.
pub fn points_of_component(o: &Object, points: &[PlacedPoint]) -> Vec<PagePoint> {
    let mapping = crate::component::point_mapping(Function(o), points.len());
    points
        .iter()
        .zip(mapping)
        .filter_map(|(p, fp)| {
            Some(PagePoint {
                object: o.id,
                point: fp?,
                at: p.at,
                direction: p.direction,
                target: true,
            })
        })
        .collect()
}

/// The points of placed object `o`: a component's or a connection symbol's; none for
/// anything else.
pub fn object_points(doc: &Document, o: &Object) -> Vec<PagePoint> {
    // ADR-0045, ADR-0046, ADR-0107: an interruption point's or a potential connection point's
    // one point, a bundle connection point's points: open ends, never targets.
    if crate::interruption::is(o)
        || crate::potential::is_connection_point(o)
        || crate::bundle::is(o)
    {
        return crate::component::placed_variant(doc, o)
            .map(|(_, v)| {
                v.points
                    .iter()
                    .enumerate()
                    .map(|(k, q)| PagePoint {
                        object: o.id,
                        point: k + 1,
                        at: q.at,
                        direction: q.direction,
                        target: false,
                    })
                    .collect()
            })
            .unwrap_or_default();
    }
    if o.class == function::CLASS {
        return crate::component::placed_variant(doc, o)
            .map(|(_, v)| points_of_component(o, &v.points))
            .unwrap_or_default();
    }
    let Some(p) = crate::connection_symbol::placed(doc, o) else {
        return Vec::new();
    };
    p.points
        .iter()
        .enumerate()
        .map(|(k, q)| PagePoint {
            object: o.id,
            point: k + 1,
            at: q.at,
            direction: q.direction,
            // PRE-050: at the branch of a piping junction a connection starts.
            target: p.kind == crate::connection_symbol::Kind::PipingJunction
                && k + 1 == crate::connection_symbol::PIPING_BRANCH_POINT,
        })
        .collect()
}

/// The connection points of the components on `page` the view toggles mark (GED-022):
/// with `cable`, the cable connection points (their logic says so, as automatic cable
/// generation reads it, CAB-021); with `external`, the external ones.
pub fn marked_points(
    doc: &Document,
    page: ObjectId,
    cable: bool,
    external: bool,
) -> Vec<PagePoint> {
    if !cable && !external {
        return Vec::new();
    }
    let hidden = crate::options::Hidden::of(doc);
    doc.children(page)
        .filter(|o| o.class == function::CLASS && !hidden.hides(doc, o))
        .flat_map(|o| {
            let logic = Function(o).logic();
            // TRM-016: a terminal's sides follow its position unless its logic sets them.
            let sides = crate::terminal::internal_sides(doc, o);
            object_points(doc, o).into_iter().filter(move |p| {
                let k = p.point.wrapping_sub(1);
                logic.get(k).is_some_and(|l| {
                    (cable && l.cable) || (external && !sides.get(k).copied().unwrap_or(false))
                })
            })
        })
        .collect()
}

/// The connection points of the components and connection symbols placed on `page`; those
/// of switched-off project options take no part (ADR-0089).
pub fn page_points(doc: &Document, page: ObjectId) -> Vec<PagePoint> {
    let hidden = crate::options::Hidden::of(doc);
    doc.children(page)
        .filter(|o| !hidden.hides(doc, o))
        .flat_map(|o| object_points(doc, o))
        .collect()
}

/// Whether `page` autoconnects.
pub fn autoconnects(doc: &Document, page: ObjectId) -> bool {
    doc.get(page)
        .filter(|p| p.class == crate::props::class::PAGE)
        .is_some_and(|p| PageRef(p).page_type().autoconnects())
}

/// An autoconnect line: indices into the points it was computed from, `a` facing right or
/// down towards `b`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Line {
    pub a: usize,
    pub b: usize,
}

fn quantized(v: f64) -> i64 {
    (v / TOLERANCE).round() as i64
}

/// The autoconnect lines between `points` (CON-001), less those a break point at one of
/// `breaks` cuts (CON-008). Along a row (equal y) a point facing right connects to a point
/// of another object facing left at the same place (symbols placed point to point: a line
/// of length zero), else to one at the nearest place further right; there, a point of a
/// junction, whose points all lie at its centre (ADR-0042), is preferred to another object's.
/// Any place in between holding a point blocks the line. Columns work the same way,
/// down-facing above up-facing. Points of one object never connect.
pub fn autoconnect_lines(points: &[PagePoint], breaks: &[Point]) -> Vec<Line> {
    let mut lines = Vec::new();
    // (row, position along it, facing back, index).
    let mut rows: Vec<(i64, i64, bool, usize)> = Vec::new();
    let mut columns: Vec<(i64, i64, bool, usize)> = Vec::new();
    for (i, p) in points.iter().enumerate() {
        let (x, y) = (quantized(p.at.x), quantized(p.at.y));
        match p.direction {
            Direction::Right => rows.push((y, x, false, i)),
            Direction::Left => rows.push((y, x, true, i)),
            // Columns run top-down: the position is −y.
            Direction::Down => columns.push((x, -y, false, i)),
            Direction::Up => columns.push((x, -y, true, i)),
        }
    }
    for list in [&mut rows, &mut columns] {
        list.sort_unstable();
        let place = |line: i64, at: i64| {
            let from = list.partition_point(|e| (e.0, e.1) < (line, at));
            let to = list.partition_point(|e| (e.0, e.1) <= (line, at));
            &list[from..to]
        };
        for &(line, at, back, a) in list.iter() {
            if back {
                continue;
            }
            let object = points[a].object;
            let facing = |group: &[(i64, i64, bool, usize)]| {
                let candidates = || group.iter().filter(|e| e.2 && points[e.3].object != object);
                // A junction's backward point, whose forward point carries on from there.
                candidates()
                    .find(|e| {
                        group
                            .iter()
                            .any(|f| !f.2 && points[f.3].object == points[e.3].object)
                    })
                    .or_else(|| candidates().next())
                    .map(|e| e.3)
            };
            let here = place(line, at);
            if let Some(b) = facing(here) {
                lines.push(Line { a, b });
                continue;
            }
            let after = list.partition_point(|e| (e.0, e.1) <= (line, at));
            if let Some(&(line_b, at_b, ..)) = list.get(after)
                && line_b == line
                && let Some(b) = facing(place(line, at_b))
            {
                lines.push(Line { a, b });
            }
        }
    }
    lines.retain(|l| {
        let (a, b) = (points[l.a].at, points[l.b].at);
        !breaks.iter().any(|p| {
            crate::connection_symbol::nearest_on_segment(a, b, *p).distance(*p) < TOLERANCE
        })
    });
    lines
}

/// The autoconnect lines of `page` as segments, for drawing: none on pages that do not
/// autoconnect.
pub fn page_lines(doc: &Document, page: ObjectId) -> Vec<(Point, Point)> {
    if !autoconnects(doc, page) {
        return Vec::new();
    }
    let points = page_points(doc, page);
    autoconnect_lines(&points, &crate::connection_symbol::break_points(doc, page))
        .into_iter()
        .map(|l| (points[l.a].at, points[l.b].at))
        .collect()
}

/// The lines `page` would have with the components and connection symbols `moved`
/// transformed by `t` and `added` points of a symbol not yet placed: the live preview while
/// placing and moving (DEV-022). Only the lines touching a moved or added point are
/// returned; the others are drawn already. Moved break points move along.
pub fn preview_lines(
    doc: &Document,
    page: ObjectId,
    moved: &[ObjectId],
    t: &seized_geom::Transform,
    added: &[(Point, Direction)],
) -> Vec<(Point, Point)> {
    if !autoconnects(doc, page) {
        return Vec::new();
    }
    let moving: BTreeSet<ObjectId> = moved.iter().copied().collect();
    let mut points: Vec<PagePoint> = page_points(doc, page)
        .into_iter()
        .map(|mut p| {
            if moving.contains(&p.object) {
                p.at = t.apply(p.at);
                p.direction = p.direction.transformed(t);
            }
            p
        })
        .collect();
    // The symbol being placed has no object yet: a fresh id stands for it, and every point
    // counts.
    let new = ObjectId::new();
    points.extend(
        added
            .iter()
            .enumerate()
            .map(|(k, (at, direction))| PagePoint {
                object: new,
                point: k + 1,
                at: *at,
                direction: *direction,
                target: true,
            }),
    );
    let breaks: Vec<Point> = crate::connection_symbol::break_point_objects(doc, page)
        .filter_map(|o| {
            let at = crate::connection_symbol::ConnectionSymbol(o).insertion_point()?;
            Some(if moving.contains(&o.id) {
                t.apply(at)
            } else {
                at
            })
        })
        .collect();
    let touches = |p: &PagePoint| moving.contains(&p.object) || p.object == new;
    autoconnect_lines(&points, &breaks)
        .into_iter()
        .filter(|l| touches(&points[l.a]) || touches(&points[l.b]))
        .map(|l| (points[l.a].at, points[l.b].at))
        .collect()
}

/// Multi-connect (DEV-022): the insertion points on row `y` between `x0` and `x1` at which
/// a symbol with connection points `points` (relative to its insertion point) would connect
/// to what lies above or below it, from left to right: one per column a facing point of
/// the page leads to, kept only where the symbol, placed alone, really gets a line.
pub fn multi_connect(
    doc: &Document,
    page: ObjectId,
    points: &[(Point, Direction)],
    y: f64,
    x0: f64,
    x1: f64,
) -> Vec<Point> {
    if !autoconnects(doc, page) {
        return Vec::new();
    }
    let (lo, hi) = (x0.min(x1) - TOLERANCE, x0.max(x1) + TOLERANCE);
    let mut xs: BTreeSet<i64> = BTreeSet::new();
    for q in page_points(doc, page) {
        for (off, d) in points {
            let row = y + off.y;
            let faces = match d {
                Direction::Up => q.direction == Direction::Down && q.at.y >= row,
                Direction::Down => q.direction == Direction::Up && q.at.y <= row,
                _ => false,
            };
            let x = q.at.x - off.x;
            if faces && (lo..=hi).contains(&x) {
                xs.insert(quantized(x));
            }
        }
    }
    let identity = seized_geom::Transform::translate(Point::new(0.0, 0.0));
    xs.into_iter()
        .map(|x| Point::new(x as f64 * TOLERANCE, y))
        .filter(|at| {
            let added: Vec<(Point, Direction)> = points
                .iter()
                .map(|(off, d)| (Point::new(at.x + off.x, at.y + off.y), *d))
                .collect();
            !preview_lines(doc, page, &[], &identity, &added).is_empty()
        })
        .collect()
}

/// Quick snap while placing (GED-019): the insertion point near `cursor` at which one of
/// the symbol's connection points (`points`, relative to the insertion point) lies on an
/// existing or possible autoconnect line of `page`, i.e. exactly opposite a facing point of
/// another component. Horizontal points align the row, vertical ones the column; each
/// within `capture` mm, the nearest. None when nothing is that close.
pub fn quick_snap(
    doc: &Document,
    page: ObjectId,
    points: &[(Point, Direction)],
    cursor: Point,
    capture: f64,
) -> Option<Point> {
    if !autoconnects(doc, page) {
        return None;
    }
    let page_points = page_points(doc, page);
    let mut best: (Option<f64>, Option<f64>) = (None, None);
    let consider = |slot: &mut Option<f64>, d: f64| {
        if d.abs() <= capture && slot.is_none_or(|b| d.abs() < b.abs()) {
            *slot = Some(d);
        }
    };
    for (offset, direction) in points {
        let at = Point::new(cursor.x + offset.x, cursor.y + offset.y);
        for q in &page_points {
            // `q` faces this point and lies on the side it faces.
            match (direction, q.direction) {
                (Direction::Right, Direction::Left) if q.at.x >= at.x => {
                    consider(&mut best.1, q.at.y - at.y)
                }
                (Direction::Left, Direction::Right) if q.at.x <= at.x => {
                    consider(&mut best.1, q.at.y - at.y)
                }
                (Direction::Up, Direction::Down) if q.at.y >= at.y => {
                    consider(&mut best.0, q.at.x - at.x)
                }
                (Direction::Down, Direction::Up) if q.at.y <= at.y => {
                    consider(&mut best.0, q.at.x - at.x)
                }
                _ => {}
            }
        }
    }
    match best {
        (None, None) => None,
        (dx, dy) => Some(Point::new(
            cursor.x + dx.unwrap_or(0.0),
            cursor.y + dy.unwrap_or(0.0),
        )),
    }
}

/// A connection read from its object.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ConnectionRef<'a>(pub &'a Object);

fn id_of(o: &Object, key: &str) -> Option<ObjectId> {
    ObjectId::parse(o.text(key))
}

fn point_of(o: &Object, key: &str) -> Option<usize> {
    match o.get(key) {
        Some(Value::Int(n)) => usize::try_from(*n).ok(),
        _ => None,
    }
}

impl<'a> ConnectionRef<'a> {
    pub fn of(o: &'a Object) -> Option<Self> {
        (o.class == CLASS).then_some(Self(o))
    }

    pub fn source(&self) -> Option<End> {
        Some(End {
            function: id_of(self.0, SOURCE_FUNCTION_KEY)?,
            point: point_of(self.0, SOURCE_POINT_KEY)?,
        })
    }

    pub fn target(&self) -> Option<End> {
        Some(End {
            function: id_of(self.0, TARGET_FUNCTION_KEY)?,
            point: point_of(self.0, TARGET_POINT_KEY)?,
        })
    }

    pub fn kind(&self) -> PointKind {
        match self.0.get(KIND_KEY) {
            Some(Value::Int(c)) => PointKind::from_code(*c).unwrap_or_default(),
            _ => PointKind::Undefined,
        }
    }

    pub fn administration(&self) -> Administration {
        match self.0.get(ADMINISTRATION_KEY) {
            Some(Value::Int(c)) => Administration::from_code(*c),
            _ => Administration::Placed,
        }
    }

    /// Whether the pages' connection update makes it: from their lines, or from the daisy
    /// chains of a net definition point.
    pub fn on_pages(&self) -> bool {
        matches!(
            self.administration(),
            Administration::Placed | Administration::NetBased
        )
    }

    pub fn representation(&self) -> ConnectionRepresentation {
        match self.0.get(REPRESENTATION_KEY) {
            Some(Value::Int(c)) => ConnectionRepresentation::from_code(*c),
            _ => ConnectionRepresentation::NotDefined,
        }
    }

    pub fn exchanged(&self) -> bool {
        matches!(self.0.get(EXCHANGE_KEY), Some(Value::Bool(true)))
    }

    /// The pages it was produced from.
    pub fn pages(&self) -> Vec<ObjectId> {
        self.0
            .text(PAGES_KEY)
            .split_whitespace()
            .filter_map(ObjectId::parse)
            .collect()
    }

    /// Its unordered pair of ends: what identifies it across updates.
    pub fn key(&self) -> Option<(End, End)> {
        Some(pair(self.source()?, self.target()?))
    }
}

fn pair(a: End, b: End) -> (End, End) {
    if a <= b { (a, b) } else { (b, a) }
}

/// All connections of the project.
pub fn connections(doc: &Document) -> impl Iterator<Item = ConnectionRef<'_>> {
    doc.of_class(CLASS).map(ConnectionRef)
}

/// The connections between `a` and `b`, either way round.
pub fn between(doc: &Document, a: ObjectId, b: ObjectId) -> Vec<ConnectionRef<'_>> {
    connections(doc)
        .filter(|c| {
            let ends = (
                c.source().map(|e| e.function),
                c.target().map(|e| e.function),
            );
            ends == (Some(a), Some(b)) || ends == (Some(b), Some(a))
        })
        .collect()
}

/// The connection definition of a connection point type (CON-029): one of the general
/// "Connection definition" group.
pub fn definition_for(kind: PointKind) -> String {
    let name = match kind {
        PointKind::Conductor => "conductor_wire",
        PointKind::Jumper => "jumper",
        PointKind::SaddleJumper => "saddle_jumper",
        PointKind::Direct => "direct_connection",
        PointKind::OpticalFiber => "optical_fiber",
        PointKind::Wireless => "transmission_path",
        PointKind::NonElectrical => "non_electrical_connection",
        PointKind::Functional => "functional_connection_software",
        PointKind::Fluid => "tube",
        PointKind::Internal => "internal",
        PointKind::Process => "process_engineering",
        PointKind::Undefined | PointKind::MechanicalFeedthrough => "connection_general",
    };
    format!("general/general_special_functions/connection/connection_definition/{name}")
}

/// What an end needs for deciding direction.
struct EndFacts<'a> {
    end: End,
    at: Point,
    logic: SourceTarget,
    kind: PointKind,
    /// Device tag blocks in `DEVICE_BLOCKS` order, then the point designation.
    dt: Vec<&'a str>,
    designation: &'a str,
}

fn facts<'a>(doc: &'a Document, p: &PagePoint) -> Option<EndFacts<'a>> {
    let o = doc.get(p.object)?;
    let f = Function(o);
    let logic = f.logic().get(p.point - 1).cloned().unwrap_or_default();
    Some(EndFacts {
        end: p.end(),
        at: p.at,
        logic: logic.source_target,
        kind: logic.kind,
        dt: DEVICE_BLOCKS.iter().map(|b| f.block(*b)).collect(),
        designation: o
            .props
            .get(POINT_DESIGNATION, p.point as u16)
            .and_then(Value::as_text)
            .unwrap_or(""),
    })
}

/// Source and target of a connection between function points `a` and `b` that is not
/// derived from a page (CON-024: unplaced connections take part): the point logic, then
/// placement when the option asks for it and both ends lie on one page, else the device
/// tags. Returns `(source, target)`.
pub fn orient(doc: &Document, a: End, b: End, options: &Options) -> (End, End) {
    let fact = |e: End| {
        let o = doc.get(e.function)?;
        facts(
            doc,
            &PagePoint {
                object: e.function,
                point: e.point,
                at: crate::component::insertion_point(o).unwrap_or_default(),
                direction: Direction::Right,
                target: true,
            },
        )
    };
    let (Some(fa), Some(fb)) = (fact(a), fact(b)) else {
        return (a, b);
    };
    if let Some(a_first) = logic_decides(fa.logic, fb.logic) {
        return if a_first { (a, b) } else { (b, a) };
    }
    let page = |e: End| doc.get(e.function).and_then(|o| o.parent);
    let same_page =
        page(a).is_some() && page(a) == page(b) && autoconnects(doc, page(a).unwrap_or(a.function));
    let order = if options.from_placement && same_page {
        placement_order(&fa, &fb)
    } else {
        dt_order(&IdentifierOrder::build(doc), &fa, &fb)
    };
    if order == Ordering::Greater {
        (b, a)
    } else {
        (a, b)
    }
}

/// A course: the lines a connection runs along, as pairs of point indices.
pub type Course = Vec<(usize, usize)>;

/// Points reached by tracking, each with its course.
pub type Reached = Vec<(usize, Course)>;

/// A segment of an autoconnect line, from its first point to its second.
pub type Segment = (Point, Point);

/// How the lines of a net on a page name their targets (CON-045).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wiring {
    /// Without a junction: a line from point to point.
    Direct,
    /// Every junction specifies its targets.
    Targets,
    /// A junction leaves them open: the net is drawn with points.
    Points,
}

/// A net as the lines of one page show it: what they join, whatever the tracking.
#[derive(Debug, Clone, PartialEq)]
pub struct GraphicalNet {
    /// The function points it joins, in page order.
    pub ends: Vec<End>,
    /// Its open ends: interruption, potential connection and bundle connection points.
    pub open: Vec<End>,
    pub lines: Vec<Segment>,
    /// The junctions that specify targets.
    pub specified: Vec<ObjectId>,
}

/// The nets the lines of `page` show (CON-045).
pub fn graphical_nets(doc: &Document, page: ObjectId) -> Vec<GraphicalNet> {
    if !autoconnects(doc, page) {
        return Vec::new();
    }
    let g = PageGraph::of(doc, page);
    g.nets()
        .into_iter()
        .filter(|net| net.len() > 1)
        .map(|net| {
            let ends = |open: bool| {
                net.iter()
                    .map(|i| &g.points[*i])
                    .filter(|p| {
                        p.target != open && (p.target || g.interruptions.contains(&p.object))
                    })
                    .map(PagePoint::end)
                    .collect()
            };
            let mut specified: Vec<ObjectId> = net
                .iter()
                .filter_map(|i| g.junction(*i))
                .filter(|(_, targets)| *targets)
                .map(|(id, _)| id)
                .collect();
            specified.sort_unstable();
            specified.dedup();
            GraphicalNet {
                ends: ends(false),
                open: ends(true),
                lines: net
                    .iter()
                    .filter_map(|i| Some((*i, g.partner[*i]?)))
                    .filter(|(i, j)| i < j)
                    .map(|(i, j)| (g.points[i].at, g.points[j].at))
                    .collect(),
                specified,
            }
        })
        .collect()
}

/// Whether `at` lies on one of `lines`.
pub(crate) fn on_lines(lines: &[Segment], at: Point) -> bool {
    lines.iter().any(|(a, b)| {
        crate::connection_symbol::nearest_on_segment(*a, *b, at).distance(at) < TOLERANCE
    })
}

/// The page the function of `e` is placed on.
pub(crate) fn page_of(doc: &Document, e: End) -> Option<ObjectId> {
    let page = doc.get(e.function)?.parent?;
    (doc.get(page)?.class == crate::props::class::PAGE).then_some(page)
}

/// The connection point type of `e` (FUN-007).
pub(crate) fn point_kind(doc: &Document, e: End) -> PointKind {
    doc.get(e.function)
        .and_then(|f| {
            Function(f)
                .logic()
                .get(e.point.checked_sub(1)?)
                .map(|l| l.kind)
        })
        .unwrap_or_default()
}

/// A page's points, lines and connection symbols: what tracking walks (ADR-0037, ADR-0042).
pub struct PageGraph {
    pub points: Vec<PagePoint>,
    /// The point each point's autoconnect line leads to: a point has at most one line.
    partner: Vec<Option<usize>>,
    symbols: HashMap<ObjectId, crate::connection_symbol::Placed>,
    /// A connection symbol's point by (symbol, point number).
    index: HashMap<(ObjectId, usize), usize>,
    /// The interruption points among the points' objects: open ends (ADR-0045).
    interruptions: BTreeSet<ObjectId>,
}

impl PageGraph {
    pub fn of(doc: &Document, page: ObjectId) -> PageGraph {
        let points = page_points(doc, page);
        let lines = autoconnect_lines(&points, &crate::connection_symbol::break_points(doc, page));
        let mut partner = vec![None; points.len()];
        for l in lines {
            partner[l.a] = Some(l.b);
            partner[l.b] = Some(l.a);
        }
        let mut symbols = HashMap::new();
        let mut index = HashMap::new();
        let mut interruptions = BTreeSet::new();
        for (i, p) in points.iter().enumerate() {
            if p.target {
                continue;
            }
            // Interruption points, potential connection points and bundle connection points
            // end lines (open ends).
            if doc.get(p.object).is_some_and(|o| {
                crate::interruption::is(o)
                    || crate::potential::is_connection_point(o)
                    || crate::bundle::is(o)
            }) {
                interruptions.insert(p.object);
                continue;
            }
            index.insert((p.object, p.point), i);
            if let std::collections::hash_map::Entry::Vacant(e) = symbols.entry(p.object)
                && let Some(placed) = doc
                    .get(p.object)
                    .and_then(|o| crate::connection_symbol::placed(doc, o))
            {
                e.insert(placed);
            }
        }
        PageGraph {
            points,
            partner,
            symbols,
            index,
            interruptions,
        }
    }

    /// The target points reached from target point `start` (CON-003): along its line, and
    /// through connection symbols by their tracking, first targets before second ones and
    /// each branch followed to its end before the next. A junction without target
    /// specification ends the search; [`PageGraph::pairs`] wires its net.
    pub fn reach(&self, start: usize) -> Vec<usize> {
        self.reach_lines(start)
            .into_iter()
            .map(|(j, _)| j)
            .collect()
    }

    /// [`PageGraph::reach`] with the course to each target: the lines it runs along, as
    /// pairs of point indices (T4.4: what decides which definition points lie on it).
    pub fn reach_lines(&self, start: usize) -> Vec<(usize, Vec<(usize, usize)>)> {
        self.reach_all(start).0
    }

    /// [`PageGraph::reach_lines`] with the open ends reached: the interruption points'
    /// points, with their courses (ADR-0045).
    pub fn reach_all(&self, start: usize) -> (Reached, Reached) {
        let mut out = Vec::new();
        let mut open = Vec::new();
        let mut seen = BTreeSet::new();
        if let Some(j) = self.partner[start] {
            let mut path = vec![(start, j)];
            self.arrive(start, j, &mut seen, &mut path, &mut out, &mut open);
        }
        (out, open)
    }

    fn arrive(
        &self,
        start: usize,
        j: usize,
        seen: &mut BTreeSet<usize>,
        path: &mut Vec<(usize, usize)>,
        out: &mut Vec<(usize, Course)>,
        open: &mut Vec<(usize, Course)>,
    ) {
        let p = &self.points[j];
        if p.target {
            if j != start && !out.iter().any(|(k, _)| *k == j) {
                out.push((j, path.clone()));
            }
            return;
        }
        if self.interruptions.contains(&p.object) {
            if !open.iter().any(|(k, _)| *k == j) {
                open.push((j, path.clone()));
            }
            return;
        }
        if !seen.insert(j) {
            return;
        }
        let Some(s) = self.symbols.get(&p.object) else {
            return;
        };
        for q in s.links.get(p.point - 1).into_iter().flatten() {
            let Some(&k) = self.index.get(&(p.object, usize::from(*q))) else {
                continue;
            };
            if let Some(m) = self.partner[k] {
                path.push((k, m));
                self.arrive(start, m, seen, path, out, open);
                path.pop();
            }
        }
    }

    /// The lines between points `a` and `b` of one net, ignoring tracking: the course of a
    /// point-wired connection, the shortest way through the net's lines and junctions.
    fn course(&self, a: usize, b: usize) -> Vec<(usize, usize)> {
        let mut by_object: HashMap<ObjectId, Vec<usize>> = HashMap::new();
        for (i, p) in self.points.iter().enumerate() {
            if !p.target {
                by_object.entry(p.object).or_default().push(i);
            }
        }
        // Breadth first; each point remembers the point it was reached from and whether
        // by a line.
        let mut from: HashMap<usize, (usize, bool)> = HashMap::new();
        let mut queue = std::collections::VecDeque::from([a]);
        from.insert(a, (a, false));
        while let Some(i) = queue.pop_front() {
            if i == b {
                break;
            }
            let p = &self.points[i];
            let mut next: Vec<(usize, bool)> =
                self.partner[i].map(|j| (j, true)).into_iter().collect();
            if !p.target {
                next.extend(by_object[&p.object].iter().map(|j| (*j, false)));
            }
            for (j, line) in next {
                if let std::collections::hash_map::Entry::Vacant(e) = from.entry(j) {
                    e.insert((i, line));
                    queue.push_back(j);
                }
            }
        }
        let mut lines = Vec::new();
        let mut k = b;
        while k != a {
            let Some(&(prev, line)) = from.get(&k) else {
                return Vec::new();
            };
            if line {
                lines.push((prev, k));
            }
            k = prev;
        }
        lines.reverse();
        lines
    }

    /// The groups of points joined by lines and connection symbols, ignoring their tracking:
    /// one electrical net each. Indices in page order, groups by their first point.
    fn nets(&self) -> Vec<Vec<usize>> {
        let mut parent: Vec<usize> = (0..self.points.len()).collect();
        fn find(parent: &mut [usize], i: usize) -> usize {
            let mut r = i;
            while parent[r] != r {
                r = parent[r];
            }
            let mut k = i;
            while parent[k] != r {
                let next = parent[k];
                parent[k] = r;
                k = next;
            }
            r
        }
        let union = |parent: &mut Vec<usize>, a: usize, b: usize| {
            let (ra, rb) = (find(parent, a), find(parent, b));
            if ra != rb {
                parent[ra.max(rb)] = ra.min(rb);
            }
        };
        for (i, p) in self.partner.iter().enumerate() {
            if let Some(j) = p {
                union(&mut parent, i, *j);
            }
        }
        let mut first: HashMap<ObjectId, usize> = HashMap::new();
        for (i, p) in self.points.iter().enumerate() {
            if !p.target {
                match first.get(&p.object) {
                    Some(&f) => union(&mut parent, f, i),
                    None => {
                        first.insert(p.object, i);
                    }
                }
            }
        }
        let mut groups: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for i in 0..self.points.len() {
            let r = find(&mut parent, i);
            groups.entry(r).or_default().push(i);
        }
        groups.into_values().collect()
    }

    /// The pairs of target points the page connects (CON-003, ADR-0042), each once, in
    /// tracking order: from each target point in page order, the targets it reaches. A net
    /// holding a junction without target specification leaves the order to the update: its
    /// target points, sorted by `order`, are chained one to the next. A net left to a net
    /// definition point (`managed`, given its target points) connects nothing (CON-045).
    pub fn pairs(
        &self,
        order: impl Fn(usize, usize) -> Ordering,
        managed: impl Fn(&[End], Wiring) -> bool,
    ) -> Vec<(usize, usize, Course)> {
        let mut out = Vec::new();
        let mut found: BTreeSet<(usize, usize)> = BTreeSet::new();
        for net in self.nets() {
            let wiring = self.wiring(&net);
            let ends: Vec<End> = net
                .iter()
                .map(|i| &self.points[*i])
                .filter(|p| p.target)
                .map(PagePoint::end)
                .collect();
            if managed(&ends, wiring) {
                continue;
            }
            if wiring == Wiring::Points {
                let mut targets: Vec<usize> =
                    net.into_iter().filter(|i| self.points[*i].target).collect();
                targets.sort_by(|a, b| order(*a, *b));
                out.extend(
                    targets
                        .windows(2)
                        .map(|w| (w[0], w[1], self.course(w[0], w[1]))),
                );
                continue;
            }
            for a in net.into_iter().filter(|i| self.points[*i].target) {
                for (b, lines) in self.reach_lines(a) {
                    if found.insert((a.min(b), a.max(b))) {
                        out.push((a, b, lines));
                    }
                }
            }
        }
        out.sort_by_key(|(a, ..)| *a);
        out
    }

    /// The open ends of the page (ADR-0045): per function point, the interruption points it
    /// reaches with the course there, and how its net is wired. A net wired as a chain hands
    /// its interruption points to its first function point in `order`.
    pub fn halves(
        &self,
        order: impl Fn(usize, usize) -> Ordering,
    ) -> Vec<(usize, usize, Course, Wiring)> {
        let mut out = Vec::new();
        for net in self.nets() {
            let ips: Vec<usize> = net
                .iter()
                .copied()
                .filter(|i| self.interruptions.contains(&self.points[*i].object))
                .collect();
            if ips.is_empty() {
                continue;
            }
            let wiring = self.wiring(&net);
            let mut targets: Vec<usize> = net
                .iter()
                .copied()
                .filter(|i| self.points[*i].target)
                .collect();
            if wiring == Wiring::Points {
                targets.sort_by(|a, b| order(*a, *b));
                if let Some(first) = targets.first() {
                    out.extend(
                        ips.iter()
                            .map(|ip| (*first, *ip, self.course(*first, *ip), wiring)),
                    );
                }
                continue;
            }
            for a in targets {
                for (ip, course) in self.reach_all(a).1 {
                    out.push((a, ip, course, wiring));
                }
            }
        }
        out
    }

    /// The junction point `i` belongs to, and whether it specifies its targets.
    fn junction(&self, i: usize) -> Option<(ObjectId, bool)> {
        let p = &self.points[i];
        let s = self.symbols.get(&p.object).filter(|_| !p.target)?;
        s.kind
            .is_junction()
            .then_some((p.object, s.specify_targets))
    }

    fn wiring(&self, net: &[usize]) -> Wiring {
        let mut out = Wiring::Direct;
        for (_, targets) in net.iter().filter_map(|i| self.junction(*i)) {
            if !targets {
                return Wiring::Points;
            }
            out = Wiring::Targets;
        }
        out
    }

    /// The point standing for `end`, if it is placed on the page.
    pub fn point_of(&self, end: End) -> Option<usize> {
        self.points.iter().position(|p| p.target && p.end() == end)
    }
}

/// The ends tracking reaches from `end` on `page`, first target first (CON-003): the order
/// of a generated connection list.
pub fn targets_from(doc: &Document, page: ObjectId, end: End) -> Vec<End> {
    let g = PageGraph::of(doc, page);
    g.point_of(end)
        .map(|i| g.reach(i).into_iter().map(|j| g.points[j].end()).collect())
        .unwrap_or_default()
}

/// CON-024 step 3: device tag order. Structure identifiers by their position in the
/// identifier management (PDAT-002), the device identifier and the point designation
/// naturally; the function id and point number make the order total.
fn dt_order(order: &IdentifierOrder<'_>, a: &EndFacts<'_>, b: &EndFacts<'_>) -> Ordering {
    for (k, block) in DEVICE_BLOCKS.iter().enumerate() {
        let o = if *block == Block::Device {
            NaturalKey::new(a.dt[k]).cmp(&NaturalKey::new(b.dt[k]))
        } else {
            order.key(*block, a.dt[k]).cmp(&order.key(*block, b.dt[k]))
        };
        if o != Ordering::Equal {
            return o;
        }
    }
    NaturalKey::new(a.designation)
        .cmp(&NaturalKey::new(b.designation))
        .then(a.end.cmp(&b.end))
}

/// CON-024 step 2: graphical order, higher first, then further left. Ends of one update
/// share a page; across pages (T4.3) page order comes first.
fn placement_order(a: &EndFacts<'_>, b: &EndFacts<'_>) -> Ordering {
    quantized(b.at.y)
        .cmp(&quantized(a.at.y))
        .then(quantized(a.at.x).cmp(&quantized(b.at.x)))
        .then(a.end.cmp(&b.end))
}

/// CON-024 step 1: what the point logic decides, `Some(true)` when `a` is the source.
fn logic_decides(a: SourceTarget, b: SourceTarget) -> Option<bool> {
    use SourceTarget::*;
    match (a, b) {
        (Source, Source) | (Target, Target) => None,
        (Source, _) | (_, Target) => Some(true),
        (_, Source) | (Target, _) => Some(false),
        _ => None,
    }
}

/// A mechanical feedthrough (CON-014): two points of a function a connection passes between
/// without being attached.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Feedthrough {
    pub function: ObjectId,
    pub points: (usize, usize),
}

/// The mechanical feedthroughs connection `k` passes (CON-014), in order.
pub fn feedthroughs(k: &Object) -> Vec<Feedthrough> {
    k.text(FEEDTHROUGHS_KEY)
        .split_whitespace()
        .filter_map(|t| {
            let mut parts = t.split(':');
            Some(Feedthrough {
                function: ObjectId::parse(parts.next()?)?,
                points: (parts.next()?.parse().ok()?, parts.next()?.parse().ok()?),
            })
        })
        .collect()
}

/// A connection as the update wants it.
#[derive(Debug, Clone, PartialEq)]
pub struct Wanted {
    pub source: End,
    pub target: End,
    pub kind: PointKind,
    pub representation: ConnectionRepresentation,
    pub pages: Vec<ObjectId>,
    /// Its course: the autoconnect lines it runs along, in order from the source end as
    /// tracked (T4.4).
    pub lines: Vec<(Point, Point)>,
    /// The connection definition points on its course, graphically first first (CON-026).
    pub definition_points: Vec<ObjectId>,
    /// The potential definition points on its course (CON-048).
    pub potential_points: Vec<ObjectId>,
    /// The function definition the update decides for it (jumpers, TRM-011, TRM-015); a
    /// definition point's beats it.
    pub definition: Option<&'static str>,
    /// A connection whose data a generated jumper takes (CON-028: the jumper generation
    /// layer, TRM-019).
    pub layer: Option<ObjectId>,
    /// The net definition point whose daisy chains make it (CON-045).
    pub net: Option<ObjectId>,
    /// The mechanical feedthroughs it passes (CON-014).
    pub feedthroughs: Vec<Feedthrough>,
}

/// The representation a connection between `ends` on a page of type `page` takes when it
/// is not defined (DEV-037): graphic with a graphical end, else external with an external
/// end, else the page's.
fn derived_representation(
    doc: &Document,
    ends: [End; 2],
    page: PageType,
) -> ConnectionRepresentation {
    let reps: Vec<Representation> = ends
        .iter()
        .filter_map(|e| doc.get(e.function))
        .map(|o| Function(o).representation())
        .collect();
    if reps.contains(&Representation::Graphical) {
        ConnectionRepresentation::Graphic
    } else if reps.contains(&Representation::External) {
        ConnectionRepresentation::External
    } else {
        match page {
            PageType::SchematicSingleLine => ConnectionRepresentation::SingleLine,
            PageType::ProcessInstrumentation => ConnectionRepresentation::PAndI,
            PageType::FluidFunctionOverview => ConnectionRepresentation::FunctionOverview,
            _ => ConnectionRepresentation::MultiLine,
        }
    }
}

/// The definition points of `page` with their places.
fn definition_point_places(doc: &Document, page: ObjectId) -> Vec<(ObjectId, Point)> {
    crate::definition_point::on_page(doc, page)
        .filter_map(|o| Some((o.id, crate::definition_point::insertion_point(o)?)))
        .collect()
}

/// The definition points of `points` lying on `course`, graphically first first: higher,
/// then further left (CON-026).
fn on_course(points: &[(ObjectId, Point)], course: &[Segment]) -> Vec<ObjectId> {
    let mut on: Vec<(ObjectId, Point)> = points
        .iter()
        .filter(|(_, at)| on_lines(course, *at))
        .copied()
        .collect();
    on.sort_by(|(i, a), (j, b)| {
        quantized(b.y)
            .cmp(&quantized(a.y))
            .then(quantized(a.x).cmp(&quantized(b.x)))
            .then(i.cmp(j))
    });
    on.into_iter().map(|(id, _)| id).collect()
}

/// A function point's course to an open end on its page (an interruption point, a
/// potential connection point or a bundle connection point): half of a connection spanning
/// pages or a bundle (ADR-0037, ADR-0045, ADR-0107).
#[derive(Debug, Clone, PartialEq)]
pub struct Half {
    pub end: End,
    /// The object of the open end, and its point (from 1).
    pub open_end: ObjectId,
    pub open_point: usize,
    pub page: ObjectId,
    pub lines: Vec<Segment>,
    pub definition_points: Vec<ObjectId>,
    pub potential_points: Vec<ObjectId>,
    pub wiring: Wiring,
}

/// The potential definition points of `page` lying on lines, with their places.
/// The potential definition points and net definition points of `page` (ADR-0112: a net
/// definition point is a layer as a potential definition point is).
fn potential_point_places(doc: &Document, page: ObjectId) -> Vec<(ObjectId, Point)> {
    crate::potential::on_page(doc, page)
        .filter(|o| !crate::potential::is_connection_point(o))
        .chain(crate::net::on_page(doc, page))
        .chain(crate::piping::on_page(doc, page))
        .filter_map(|o| Some((o.id, crate::component::insertion_point(o)?)))
        .collect()
}

/// The halves of `page`: from each function point to the interruption points it reaches.
pub fn page_halves(doc: &Document, page: ObjectId, options: &Options) -> Vec<Half> {
    if !autoconnects(doc, page) {
        return Vec::new();
    }
    let graph = PageGraph::of(doc, page);
    let order = IdentifierOrder::build(doc);
    let all: Vec<Option<EndFacts<'_>>> = graph
        .points
        .iter()
        .map(|p| p.target.then(|| facts(doc, p)).flatten())
        .collect();
    let places = definition_point_places(doc, page);
    let potentials = potential_point_places(doc, page);
    graph
        .halves(|a, b| match (&all[a], &all[b]) {
            (Some(x), Some(y)) if options.from_placement => placement_order(x, y),
            (Some(x), Some(y)) => dt_order(&order, x, y),
            _ => a.cmp(&b),
        })
        .into_iter()
        .map(|(a, ip, course, wiring)| {
            let lines: Vec<Segment> = course
                .into_iter()
                .map(|(i, j)| (graph.points[i].at, graph.points[j].at))
                .collect();
            Half {
                end: graph.points[a].end(),
                open_end: graph.points[ip].object,
                open_point: graph.points[ip].point,
                page,
                definition_points: on_course(&places, &lines),
                potential_points: on_course(&potentials, &lines),
                lines,
                wiring,
            }
        })
        .collect()
}

/// The pages whose connections hang together with those of `pages` (ADR-0045): `pages`
/// and the pages of every interruption point named like one on them.
pub fn expand(doc: &Document, pages: &BTreeSet<ObjectId>) -> BTreeSet<ObjectId> {
    let names: BTreeSet<Vec<(Block, String)>> = crate::interruption::all(doc)
        .filter(|o| o.parent.is_some_and(|p| pages.contains(&p)))
        .map(crate::interruption::name)
        .filter(|n| n.iter().any(|(_, v)| !v.is_empty()))
        .collect();
    let mut out = pages.clone();
    if names.is_empty() {
        return out;
    }
    out.extend(
        crate::interruption::all(doc)
            .filter(|o| names.contains(&crate::interruption::name(o)))
            .filter_map(|o| o.parent),
    );
    out
}

/// The connections joined through paired interruption points (CON-016, ADR-0045): for
/// every pair among the points named like those on `pages`, each function point reaching
/// one side connected to each reaching the other. Source and target by the rules of
/// CON-024; the pages, courses and definition points of both halves.
pub fn assembled(doc: &Document, pages: &BTreeSet<ObjectId>, options: &Options) -> Vec<Wanted> {
    let managed = crate::net::Managed::of(doc);
    let pages = expand(doc, pages);
    let mut halves: HashMap<ObjectId, Vec<Half>> = HashMap::new();
    for page in &pages {
        for h in page_halves(doc, *page, options) {
            halves.entry(h.open_end).or_default().push(h);
        }
    }
    let mut done: BTreeSet<ObjectId> = BTreeSet::new();
    let mut out = Vec::new();
    for o in crate::interruption::all(doc).filter(|o| o.parent.is_some_and(|p| pages.contains(&p)))
    {
        if done.contains(&o.id) {
            continue;
        }
        let group = crate::interruption::group(doc, o);
        done.extend(group.iter().map(|g| g.id));
        for (a, b) in crate::interruption::pairs(&group) {
            for ha in halves.get(&a.id).into_iter().flatten() {
                for hb in halves.get(&b.id).into_iter().flatten() {
                    // ADR-0267: a net that is left to its definition point on one page is
                    // on the others too, unless their junctions name targets.
                    let wiring = match (ha.wiring, hb.wiring) {
                        (Wiring::Targets, _) | (_, Wiring::Targets) => Wiring::Targets,
                        (Wiring::Points, _) | (_, Wiring::Points) => Wiring::Points,
                        _ => Wiring::Direct,
                    };
                    if managed.together(ha.end, hb.end)
                        && managed.manages([ha.end], wiring, options.net_manage_all)
                    {
                        continue;
                    }
                    out.extend(joined(doc, ha, hb, options));
                }
            }
        }
    }
    out
}

/// The connections of `pages` that end at an interruption point: a macro project joins no
/// pages, so there the point itself is the target (MAC-002), and the wire a macro leads out
/// of its page takes data like any other.
fn ending_at_interruptions(
    doc: &Document,
    pages: &BTreeSet<ObjectId>,
    options: &Options,
) -> Vec<Wanted> {
    pages
        .iter()
        .flat_map(|page| page_halves(doc, *page, options))
        .filter(|h| doc.get(h.open_end).is_some_and(crate::interruption::is))
        .map(|h| {
            let target = End {
                function: h.open_end,
                point: h.open_point,
            };
            let page_type = doc
                .get(h.page)
                .map_or(PageType::SchematicMultiLine, |p| PageRef(p).page_type());
            Wanted {
                source: h.end,
                target,
                kind: doc
                    .get(h.end.function)
                    .and_then(|f| Function(f).logic().get(h.end.point - 1).map(|l| l.kind))
                    .unwrap_or_default(),
                representation: derived_representation(doc, [h.end, target], page_type),
                pages: vec![h.page],
                lines: h.lines,
                definition_points: h.definition_points,
                potential_points: h.potential_points,
                definition: None,
                layer: None,
                net: None,
                feedthroughs: Vec::new(),
            }
        })
        .collect()
}

/// The connection two halves at paired open ends make (ADR-0045, ADR-0107): source and
/// target by the rules of CON-024, the pages, courses and definition points of both; none
/// when both halves start at one point.
fn joined(doc: &Document, ha: &Half, hb: &Half, options: &Options) -> Option<Wanted> {
    if ha.end == hb.end {
        return None;
    }
    let (s, t) = orient(doc, ha.end, hb.end, options);
    let kind = match point_kind(doc, s) {
        PointKind::Undefined => point_kind(doc, t),
        k => k,
    };
    let page_type = doc
        .get(ha.page)
        .map_or(PageType::SchematicMultiLine, |p| PageRef(p).page_type());
    let mut pages_of = vec![ha.page];
    if hb.page != ha.page {
        pages_of.push(hb.page);
    }
    Some(Wanted {
        source: s,
        target: t,
        kind,
        representation: derived_representation(doc, [s, t], page_type),
        pages: pages_of,
        lines: ha.lines.iter().chain(&hb.lines).copied().collect(),
        definition_points: ha
            .definition_points
            .iter()
            .chain(&hb.definition_points)
            .copied()
            .collect(),
        potential_points: ha
            .potential_points
            .iter()
            .chain(&hb.potential_points)
            .copied()
            .collect(),
        definition: None,
        layer: None,
        net: None,
        feedthroughs: Vec::new(),
    })
}

/// The connections joined through the bundles on `pages` (FLU-007, FLU-008, ADR-0107): for
/// each pair of bundle connection points of one designation, each function point reaching
/// one connected to each reaching the other. A bundle continued through interruption points
/// joins the points on the pages it reaches.
pub fn bundled(doc: &Document, pages: &BTreeSet<ObjectId>, options: &Options) -> Vec<Wanted> {
    let pairs = crate::bundle::pairs(doc, pages);
    if pairs.is_empty() {
        return Vec::new();
    }
    let on: BTreeSet<ObjectId> = pairs
        .iter()
        .flat_map(|(a, b)| [*a, *b])
        .filter_map(|id| doc.get(id)?.parent)
        .collect();
    let mut halves: HashMap<ObjectId, Vec<Half>> = HashMap::new();
    for h in on.iter().flat_map(|page| page_halves(doc, *page, options)) {
        // A thin point's halves only: a function point facing a thick one joins nothing.
        let thin = doc.get(h.open_end).is_some_and(|o| {
            crate::bundle::is(o) && crate::bundle::is_thin(crate::bundle::number(o), h.open_point)
        });
        if thin {
            halves.entry(h.open_end).or_default().push(h);
        }
    }
    let mut out = Vec::new();
    for (a, b) in pairs {
        for ha in halves.get(&a).into_iter().flatten() {
            for hb in halves.get(&b).into_iter().flatten() {
                out.extend(joined(doc, ha, hb, options));
            }
        }
    }
    out
}

/// Every connection `pages` produce (ADR-0037, ADR-0045): those complete on each page, and
/// those joined through interruption points with the pages they hang together with.
pub fn derive(doc: &Document, pages: &BTreeSet<ObjectId>, options: &Options) -> Vec<Wanted> {
    let managed = crate::net::Managed::of(doc);
    let mut out: Vec<Wanted> = pages
        .iter()
        .flat_map(|p| derive_page(doc, *p, options, &managed))
        .collect();
    let mut keys: BTreeSet<(End, End)> = out.iter().map(|w| pair(w.source, w.target)).collect();
    // ADR-0107: the connections through the pages' bundles.
    for w in bundled(doc, pages, options) {
        if keys.insert(pair(w.source, w.target)) {
            out.push(w);
        }
    }
    if !options.macro_project {
        for w in assembled(doc, pages, options) {
            if keys.insert(pair(w.source, w.target)) {
                out.push(w);
            }
        }
    } else {
        out.extend(ending_at_interruptions(doc, pages, options));
    }
    let mut out = continuous(doc, out, options);
    chained(doc, pages, options, &managed, &mut out);
    jumpers(doc, pages, options, &managed, &mut out);
    if !options.macro_project {
        bus_links(doc, pages, &mut out);
    }
    out
}

/// Where the connection of a daisy chain runs: per page its lines there. Along the lines
/// between its ends on one page, or through a pair of interruption points; without either
/// (through a net-connecting function) it has no lines, only the pages of its ends.
fn chain_course(
    doc: &Document,
    graphs: &mut HashMap<ObjectId, PageGraph>,
    interruptions: &[(ObjectId, ObjectId)],
    a: End,
    b: End,
) -> Vec<(ObjectId, Vec<Segment>)> {
    let (Some(pa), Some(pb)) = (page_of(doc, a), page_of(doc, b)) else {
        return Vec::new();
    };
    for p in [pa, pb] {
        graphs.entry(p).or_insert_with(|| PageGraph::of(doc, p));
    }
    let (ga, gb) = (&graphs[&pa], &graphs[&pb]);
    let lines = |g: &PageGraph, from: Option<usize>, to: Option<usize>| -> Vec<Segment> {
        let (Some(i), Some(j)) = (from, to) else {
            return Vec::new();
        };
        g.course(i, j)
            .into_iter()
            .map(|(i, j)| (g.points[i].at, g.points[j].at))
            .collect()
    };
    let (ia, ib) = (ga.point_of(a), gb.point_of(b));
    if pa == pb {
        let direct = lines(ga, ia, ib);
        if !direct.is_empty() {
            return vec![(pa, direct)];
        }
    }
    let open = |g: &PageGraph, id: ObjectId| g.points.iter().position(|p| p.object == id);
    for (x, y) in interruptions.iter().flat_map(|(x, y)| [(*x, *y), (*y, *x)]) {
        let first = lines(ga, ia, open(ga, x));
        if first.is_empty() {
            continue;
        }
        let second = lines(gb, open(gb, y), ib);
        if !second.is_empty() {
            return vec![(pa, first), (pb, second)];
        }
    }
    let mut out = vec![(pa, Vec::new())];
    if pb != pa {
        out.push((pb, Vec::new()));
    }
    out
}

/// The connections of the daisy chains with an end on `pages` (CON-045, ADR-0267), added to
/// `out`; one the lines make too becomes the net definition point's.
fn chained(
    doc: &Document,
    pages: &BTreeSet<ObjectId>,
    options: &Options,
    managed: &crate::net::Managed,
    out: &mut Vec<Wanted>,
) {
    if managed.pairs.is_empty() {
        return;
    }
    let interruptions = crate::interruption::all_pairs(doc);
    let mut graphs = HashMap::new();
    let mut by_key: HashMap<(End, End), usize> = out
        .iter()
        .enumerate()
        .map(|(k, w)| (pair(w.source, w.target), k))
        .collect();
    for (a, b, ndp) in &managed.pairs {
        if ![*a, *b]
            .into_iter()
            .any(|e| page_of(doc, e).is_some_and(|p| pages.contains(&p)))
        {
            continue;
        }
        if let Some(k) = by_key.get(&pair(*a, *b)) {
            out[*k].net = Some(*ndp);
            continue;
        }
        let course = chain_course(doc, &mut graphs, &interruptions, *a, *b);
        let half = |end: End, (page, lines): (ObjectId, Vec<Segment>)| Half {
            end,
            open_end: *ndp,
            open_point: 1,
            page,
            definition_points: on_course(&definition_point_places(doc, page), &lines),
            potential_points: on_course(&potential_point_places(doc, page), &lines),
            lines,
            wiring: Wiring::Points,
        };
        let mut course = course.into_iter();
        // An end without a page of its own: nothing shows where it runs.
        let Some(first) = course.next() else { continue };
        let second = course.next().unwrap_or((first.0, Vec::new()));
        if let Some(w) = joined(doc, &half(*a, first), &half(*b, second), options) {
            by_key.insert(pair(*a, *b), out.len());
            out.push(Wanted {
                net: Some(*ndp),
                feedthroughs: Vec::new(),
                ..w
            });
        }
    }
}

/// PLC-007: the bus ports of one device and bus system (switch connection points of one
/// physical network) are connected internally, on the page of the first of each pair.
fn bus_links(doc: &Document, pages: &BTreeSet<ObjectId>, out: &mut Vec<Wanted>) {
    let links = crate::plc::bus_links(doc, &crate::device_tag::Completion::default());
    if links.is_empty() {
        return;
    }
    let mut keys: BTreeSet<(End, End)> = out.iter().map(|w| pair(w.source, w.target)).collect();
    for (a, b) in links {
        let Some(page) = doc.get(a.function).and_then(|o| o.parent) else {
            continue;
        };
        if !pages.contains(&page) || !keys.insert(pair(a, b)) {
            continue;
        }
        let page_type = doc
            .get(page)
            .map_or(PageType::SchematicMultiLine, |p| PageRef(p).page_type());
        out.push(Wanted {
            source: a,
            target: b,
            kind: PointKind::Internal,
            representation: derived_representation(doc, [a, b], page_type),
            pages: vec![page],
            lines: Vec::new(),
            definition_points: Vec::new(),
            potential_points: Vec::new(),
            definition: Some(crate::jumper::INTERNAL_CONNECTION),
            layer: None,
            net: None,
            feedthroughs: Vec::new(),
        });
    }
}

/// The jumper rules of the update (TRM-011…015, CON-043): connections between terminals take
/// the jumper kind their terminals decide; terminals decide the point type over the other
/// end, and pins' direct points make direct connections with the project setting; closed
/// switching jumpers, pins' manual saddle jumpers and, with the project setting, PE terminals
/// with rail contact add jumpers of their own on the pages of their first terminal.
fn jumpers(
    doc: &Document,
    pages: &BTreeSet<ObjectId>,
    options: &Options,
    managed: &crate::net::Managed,
    out: &mut Vec<Wanted>,
) {
    let terminals = doc
        .of_class(function::CLASS)
        .any(crate::terminal::is_terminal);
    let role = |e: End| {
        doc.get(e.function)
            .and_then(|f| Function(f).definition().map(|d| d.report))
    };
    use crate::function_definitions::ReportRole;
    for w in out.iter_mut() {
        let (rs, rt) = (role(w.source), role(w.target));
        let (ks, kt) = (point_kind(doc, w.source), point_kind(doc, w.target));
        if options.direct_pins
            && ((rs == Some(ReportRole::Pin) && ks == PointKind::Direct)
                || (rt == Some(ReportRole::Pin) && kt == PointKind::Direct))
        {
            w.kind = PointKind::Direct;
        } else if rs != Some(ReportRole::Terminal)
            && rt == Some(ReportRole::Terminal)
            && kt != PointKind::Undefined
        {
            w.kind = kt;
        }
    }
    // TRM-012: pins' saddle jumpers from start over center to end.
    let pin_jumpers = crate::plug::jumpers(doc, &crate::device_tag::Completion::default());
    if !terminals && pin_jumpers.is_empty() {
        return;
    }
    let index = crate::jumper::Index::of(doc, &crate::device_tag::Completion::default());
    for w in out.iter_mut() {
        w.definition = crate::jumper::kind_between(doc, &index, w.source, w.target);
    }
    let mut keys: BTreeSet<(End, End)> = out.iter().map(|w| pair(w.source, w.target)).collect();
    let mut generated: Vec<(End, End, &'static str, Option<ObjectId>)> =
        crate::jumper::generated(doc, &index, options.pe_rail)
            .into_iter()
            .map(|(a, b, d)| (a, b, d, None))
            .collect();
    generated.extend(distributed_jumpers(doc, &index, options, out));
    generated.extend(
        pin_jumpers
            .into_iter()
            .map(|(a, b)| (a, b, crate::jumper::SADDLE, None)),
    );
    for (a, b, definition, layer) in generated {
        // CON-043: the net definition point says which saddle jumpers its net has.
        if options.net_saddle_jumpers
            && definition == crate::jumper::SADDLE
            && managed.together(a, b)
        {
            continue;
        }
        let Some(page) = doc.get(a.function).and_then(|o| o.parent) else {
            continue;
        };
        if !pages.contains(&page) || !keys.insert(pair(a, b)) {
            continue;
        }
        let page_type = doc
            .get(page)
            .map_or(PageType::SchematicMultiLine, |p| PageRef(p).page_type());
        let (s, t) = orient(doc, a, b, options);
        out.push(Wanted {
            source: s,
            target: t,
            kind: PointKind::Jumper,
            representation: derived_representation(doc, [s, t], page_type),
            pages: vec![page],
            lines: Vec::new(),
            definition_points: Vec::new(),
            potential_points: Vec::new(),
            definition: Some(definition),
            layer,
            net: None,
            feedthroughs: Vec::new(),
        });
    }
}

/// The jumpers of distributed terminals (TRM-019): with automatic connection (or jumper
/// optimization) each associated terminal joined to the next by an internal jumper at their
/// last points; with jumper optimization the drawn connections between distributed terminals
/// of one strip are no jumpers, and neighbouring terminals they join get a saddle jumper from
/// the first distributed terminal's last point to the next one's, with a drawn connection's
/// data (the jumper generation layer, CON-028).
fn distributed_jumpers(
    doc: &Document,
    index: &crate::jumper::Index,
    options: &Options,
    out: &mut [Wanted],
) -> Vec<(End, End, &'static str, Option<ObjectId>)> {
    use crate::distributed as d;
    let settings = options.distributed;
    let mut jumpers = Vec::new();
    if !settings.connect && !settings.optimize {
        return jumpers;
    }
    let last = |id: ObjectId| End {
        function: id,
        point: doc.get(id).map_or(1, |o| Function(o).point_count().max(1)),
    };
    for g in d::groups(doc).iter().filter(|g| g.len() > 1) {
        for w in g.windows(2) {
            jumpers.push((last(w[0]), last(w[1]), crate::jumper::INTERNAL, None));
        }
    }
    if !settings.optimize {
        return jumpers;
    }
    let distributed_at = |e: End| {
        doc.get(e.function)
            .filter(|o| d::is_distributed(o))
            .and_then(|o| index.place(o.id))
    };
    // The terminals drawn connections join, per strip: (strip, device) pairs in components.
    let mut parent: std::collections::HashMap<(usize, usize), (usize, usize)> = Default::default();
    fn find(
        p: &mut std::collections::HashMap<(usize, usize), (usize, usize)>,
        x: (usize, usize),
    ) -> (usize, usize) {
        let up = *p.entry(x).or_insert(x);
        if up == x {
            return x;
        }
        let r = find(p, up);
        p.insert(x, r);
        r
    }
    let mut via: std::collections::HashMap<(usize, usize), ObjectId> = Default::default();
    for w in out.iter_mut().filter(|w| !w.lines.is_empty()) {
        let (Some(a), Some(b)) = (distributed_at(w.source), distributed_at(w.target)) else {
            continue;
        };
        if a.0 != b.0 || a.1 == b.1 {
            continue;
        }
        // Drawn connections only show that the terminals are connected.
        w.definition = None;
        let (ra, rb) = (find(&mut parent, a), find(&mut parent, b));
        if ra != rb {
            parent.insert(ra.max(rb), ra.min(rb));
        }
        if let Some(c) = connections(doc).find(|c| c.key() == Some(pair(w.source, w.target))) {
            via.entry(a).or_insert(c.0.id);
            via.entry(b).or_insert(c.0.id);
        }
    }
    for (s, devices) in index.devices.iter().enumerate() {
        for k in 0..devices.len().saturating_sub(1) {
            let (x, y) = ((s, k), (s, k + 1));
            if !parent.contains_key(&x) || !parent.contains_key(&y) {
                continue;
            }
            if find(&mut parent, x) != find(&mut parent, y) {
                continue;
            }
            let (Some(fx), Some(fy)) = (d::first(doc, &devices[k]), d::first(doc, &devices[k + 1]))
            else {
                continue;
            };
            jumpers.push((
                last(fx),
                last(fy),
                crate::jumper::SADDLE,
                via.get(&x).copied(),
            ));
        }
    }
    jumpers
}

/// A function's pairs of connection points through which connections continue (CON-013):
/// `1-2;3-4` on a splicer or line connector.
pub const CONTINUOUS_KEY: &str = "continuous_connection_points";

/// The point pairs of function `o` that continue connections.
pub fn continuous_pairs(o: &Object) -> Vec<(usize, usize)> {
    o.text(CONTINUOUS_KEY)
        .split(';')
        .filter_map(|p| {
            let (a, b) = p.split_once('-')?;
            Some((a.trim().parse().ok()?, b.trim().parse().ok()?))
        })
        .filter(|(a, b): &(usize, usize)| a != b && *a > 0 && *b > 0)
        .collect()
}

/// Joins the connections meeting at a continuing pair of a splicer's points, or at the two
/// points of a mechanical feedthrough (CON-014), into one continuous connection between
/// their outer ends (CON-013), repeatedly, so a chain of splicers gives one connection.
/// Pages, courses and definition points are both parts'.
fn continuous(doc: &Document, mut out: Vec<Wanted>, options: &Options) -> Vec<Wanted> {
    // Whether the function is a mechanical feedthrough, last.
    type Splicer = (ObjectId, Vec<(usize, usize)>, bool);
    let mut splicers: Vec<Splicer> = doc
        .of_class(function::CLASS)
        .filter(|o| !o.text(CONTINUOUS_KEY).is_empty())
        .map(|o| (o.id, continuous_pairs(o), false))
        .collect();
    let ends: BTreeSet<ObjectId> = out
        .iter()
        .flat_map(|w| [w.source.function, w.target.function])
        .collect();
    splicers.extend(ends.into_iter().filter_map(|id| {
        let pairs = Function(doc.get(id)?).feedthroughs();
        (!pairs.is_empty()).then_some((id, pairs, true))
    }));
    if splicers.is_empty() {
        return out;
    }
    let other = |w: &Wanted, e: End| if w.source == e { w.target } else { w.source };
    loop {
        let mut merged = false;
        'search: for (f, pairs, feedthrough) in &splicers {
            for (p, q) in pairs {
                let (ep, eq) = (
                    End {
                        function: *f,
                        point: *p,
                    },
                    End {
                        function: *f,
                        point: *q,
                    },
                );
                let at = |e: End| out.iter().position(|w| w.source == e || w.target == e);
                let (Some(i), Some(j)) = (at(ep), at(eq)) else {
                    continue;
                };
                if i == j {
                    continue;
                }
                let (a, b) = (out[i].clone(), out[j].clone());
                let (oa, ob) = (other(&a, ep), other(&b, eq));
                if oa == ob {
                    continue;
                }
                let (s, t) = orient(doc, oa, ob, options);
                let mut pages = a.pages.clone();
                for p in &b.pages {
                    if !pages.contains(p) {
                        pages.push(*p);
                    }
                }
                let w = Wanted {
                    source: s,
                    target: t,
                    // What passes a feedthrough is what its outer ends make it.
                    kind: match (*feedthrough, a.kind) {
                        (true, _) => match point_kind(doc, s) {
                            PointKind::Undefined => point_kind(doc, t),
                            k => k,
                        },
                        (false, PointKind::Undefined) => b.kind,
                        (false, k) => k,
                    },
                    representation: a.representation,
                    pages,
                    lines: a.lines.iter().chain(&b.lines).copied().collect(),
                    definition_points: a
                        .definition_points
                        .iter()
                        .chain(&b.definition_points)
                        .copied()
                        .collect(),
                    potential_points: a
                        .potential_points
                        .iter()
                        .chain(&b.potential_points)
                        .copied()
                        .collect(),
                    definition: None,
                    layer: None,
                    net: None,
                    feedthroughs: a
                        .feedthroughs
                        .iter()
                        .copied()
                        .chain(feedthrough.then_some(Feedthrough {
                            function: *f,
                            points: (*p, *q),
                        }))
                        .chain(b.feedthroughs.iter().copied())
                        .collect(),
                };
                let (hi, lo) = (i.max(j), i.min(j));
                out.remove(hi);
                out.remove(lo);
                out.push(w);
                merged = true;
                break 'search;
            }
        }
        if !merged {
            return out;
        }
    }
}

/// The connections the autoconnect lines of `page` stand for, with source and target
/// decided (CON-024) and the connection point type inherited (CON-023).
fn derive_page(
    doc: &Document,
    page: ObjectId,
    options: &Options,
    managed: &crate::net::Managed,
) -> Vec<Wanted> {
    if !autoconnects(doc, page) {
        return Vec::new();
    }
    let page_type = PageRef(doc.get(page).expect("autoconnecting page exists")).page_type();
    let graph = PageGraph::of(doc, page);
    let order = IdentifierOrder::build(doc);
    let cmp = |a: &EndFacts<'_>, b: &EndFacts<'_>| {
        if options.from_placement {
            placement_order(a, b)
        } else {
            dt_order(&order, a, b)
        }
    };
    let all: Vec<Option<EndFacts<'_>>> = graph
        .points
        .iter()
        .map(|p| p.target.then(|| facts(doc, p)).flatten())
        .collect();
    let definition_points = definition_point_places(doc, page);
    let potentials = potential_point_places(doc, page);
    let on_points = |course: &[Segment]| on_course(&potentials, course);
    let on_course = |course: &[Segment]| on_course(&definition_points, course);
    let lines: Vec<(&EndFacts<'_>, &EndFacts<'_>, Vec<Segment>)> = graph
        .pairs(
            |a, b| match (&all[a], &all[b]) {
                (Some(x), Some(y)) => cmp(x, y),
                _ => a.cmp(&b),
            },
            |ends, wiring| managed.manages(ends.iter().copied(), wiring, options.net_manage_all),
        )
        .into_iter()
        .filter_map(|(a, b, course)| {
            let course = course
                .into_iter()
                .map(|(i, j)| (graph.points[i].at, graph.points[j].at))
                .collect();
            Some((all[a].as_ref()?, all[b].as_ref()?, course))
        })
        .collect();
    // Steps 2 and 3 per function pair: the function owning the smallest end of the pair's
    // undecided connections is the source of all of them.
    let mut smallest: BTreeMap<(ObjectId, ObjectId), &EndFacts<'_>> = BTreeMap::new();
    for &(a, b, _) in &lines {
        if logic_decides(a.logic, b.logic).is_some() {
            continue;
        }
        let key = pair_of(a.end.function, b.end.function);
        for e in [a, b] {
            let slot = smallest.entry(key).or_insert(e);
            if cmp(e, slot) == Ordering::Less {
                *slot = e;
            }
        }
    }
    lines
        .into_iter()
        .map(|(a, b, course)| {
            let a_is_source = logic_decides(a.logic, b.logic).unwrap_or_else(|| {
                smallest[&pair_of(a.end.function, b.end.function)]
                    .end
                    .function
                    == a.end.function
            });
            let (s, t) = if a_is_source { (a, b) } else { (b, a) };
            // CON-028: an undefined source point takes the target point's value.
            let kind = if s.kind == PointKind::Undefined {
                t.kind
            } else {
                s.kind
            };
            Wanted {
                source: s.end,
                target: t.end,
                kind,
                representation: derived_representation(doc, [s.end, t.end], page_type),
                pages: vec![page],
                definition_points: on_course(&course),
                potential_points: on_points(&course),
                lines: course,
                definition: None,
                layer: None,
                net: None,
                feedthroughs: Vec::new(),
            }
        })
        .collect()
}

fn pair_of(a: ObjectId, b: ObjectId) -> (ObjectId, ObjectId) {
    if a <= b { (a, b) } else { (b, a) }
}

fn pages_text(pages: &[ObjectId]) -> String {
    pages
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(" ")
}

/// Every property a placed connection gets from the update (ADR-0037, ADR-0043), with
/// `None` for those it must not have: its ends in their orientation (CON-024 step 4: an
/// exchange flag from a definition point swaps them), what it inherits from the project
/// defaults and its definition points (CON-028), and what is derived from that (CON-030,
/// CON-031). A definition point's function definition and representation type override the
/// ones from the connection point type and the targets.
fn derived_props(
    doc: &Document,
    w: &Wanted,
    options: &Options,
    existing: Option<&Object>,
) -> BTreeMap<&'static str, Option<Value>> {
    use crate::connection_data as cd;
    // ADR-0267: the net-based connection's own data, below the points on its lines.
    let own = w
        .net
        .and_then(|ndp| crate::net::own_point(doc, ndp, w.source, w.target));
    let points: Vec<&Object> = w
        .definition_points
        .iter()
        .filter_map(|id| doc.get(*id))
        .chain(own.as_ref())
        .collect();
    // CON-028: the potential and signal layers, as the last project-wide update named them,
    // then the potential definition points on the connection's own course.
    let mut layers: Vec<&Object> = existing
        .map(|o| crate::potential::layers(doc, o))
        .unwrap_or_default();
    layers.extend(w.potential_points.iter().filter_map(|id| doc.get(*id)));
    // The net's data also where the connection does not run under its definition point.
    if let Some(ndp) = w.net.filter(|id| !layers.iter().any(|o| o.id == *id)) {
        layers.extend(doc.get(ndp));
    }
    // CON-028: the jumper generation layer, after the potential's.
    layers.extend(w.layer.and_then(|id| doc.get(id)));
    // FLU-028: the trade from the ends; FLU-029: its own defaults.
    let trade = crate::fluid_line::trade_between(doc, &[w.source, w.target]);
    let defaults = trade
        .and_then(|t| options.trade_defaults.iter().find(|(x, _)| *x == t))
        .map_or(&options.defaults, |(_, d)| d);
    let mut resolved = cd::resolve_layers(defaults, &layers, &points, options.line_by_potential);
    if let Some(o) = existing {
        crate::piping::add_size(doc, o, &points, &mut resolved);
    }
    // CAB-002: with no cable DT of its own, the connection takes the one its definition
    // point inherits along its row.
    let dt_keys = crate::identifier::DEVICE_BLOCKS.map(|b| b.key());
    if !dt_keys.iter().any(|k| resolved.contains_key(k))
        && let Some(source) = points.iter().find_map(|p| crate::cable::dt_source(doc, p))
    {
        for k in dt_keys {
            if let Some(v) = source.get(k).filter(|v| !cd::is_empty(v)) {
                resolved.insert(k, v.clone());
            }
        }
    }
    let mut out: BTreeMap<&'static str, Option<Value>> = cd::definition_point_keys()
        .chain([cd::COLOR_NAME_KEY, cd::LENGTH_FULL_KEY])
        .map(|k| (k, None))
        .collect();
    for (k, v) in cd::derived(
        &resolved,
        &options.colors,
        &options.source,
        options.length_unit,
    ) {
        out.insert(k, Some(v));
    }
    let exchanged = resolved
        .get(EXCHANGE_KEY)
        .and_then(Value::as_bool)
        .unwrap_or(false);
    // CAB-005: a connection in an external shield connected on both sides is external,
    // whatever its functions' representation types.
    let text = |k: &str| resolved.get(k).and_then(Value::as_text).unwrap_or("");
    let external = crate::cable::external_shield(
        doc,
        text(crate::identifier::Block::Device.key()),
        text(crate::cable::SHIELDED_BY_KEY),
    );
    let representation = if external {
        ConnectionRepresentation::External
    } else {
        resolved
            .get(REPRESENTATION_KEY)
            .and_then(Value::as_int)
            .map(ConnectionRepresentation::from_code)
            .filter(|r| *r != ConnectionRepresentation::NotDefined)
            .unwrap_or(w.representation)
    };
    let definition = resolved
        .get(DEFINITION_KEY)
        .and_then(Value::as_text)
        .filter(|d| !d.is_empty())
        .map(str::to_string)
        .or_else(|| w.definition.map(crate::jumper::definition))
        .or_else(|| {
            let (_, d) = defaults.values.iter().find(|(k, _)| *k == DEFINITION_KEY)?;
            d.as_text().map(str::to_string)
        })
        .unwrap_or_else(|| definition_for(w.kind));
    // FLU-040: what no definition point says of the line's ends, its hose line or part does.
    if trade.is_some() {
        for (key, dimension) in
            crate::fluid_parts::line_dimensions(doc, &points, &resolved, &definition)
        {
            resolved.entry(key).or_insert(Value::Text(dimension));
        }
    }
    // FLU-027: a point that says nothing of the port leaves it to the ports at the ends.
    if trade.is_some()
        && crate::fluid_line::port_in(resolved.get(crate::fluid_line::PORT_KEY)).is_none()
        && let Some(port) = crate::fluid_line::shared_port(doc, w.source, w.target)
    {
        resolved.insert(crate::fluid_line::PORT_KEY, Value::Int(port.code()));
    }
    for (k, v) in resolved {
        out.insert(k, Some(v));
    }
    // PRE-042: a connection keeps the direction its piping gave it until the pipings are
    // walked again.
    let along_piping = existing
        .filter(|o| options.piping_logic && crate::piping::has_flow(o))
        .map(ConnectionRef)
        .and_then(|c| {
            let (s, t) = (c.source()?, c.target()?);
            let ends = if c.exchanged() { (t, s) } else { (s, t) };
            (c.key() == Some(pair(w.source, w.target))).then_some(ends)
        });
    let (from, to) = along_piping.unwrap_or((w.source, w.target));
    let (s, t) = if exchanged { (to, from) } else { (from, to) };
    for (k, v) in [
        (SOURCE_FUNCTION_KEY, Value::Text(s.function.to_string())),
        (SOURCE_POINT_KEY, Value::Int(s.point as i64)),
        (TARGET_FUNCTION_KEY, Value::Text(t.function.to_string())),
        (TARGET_POINT_KEY, Value::Int(t.point as i64)),
        (KIND_KEY, Value::Int(w.kind.code())),
        (DEFINITION_KEY, Value::Text(definition)),
        (
            ADMINISTRATION_KEY,
            Value::Int(
                if w.net.is_some() {
                    Administration::NetBased
                } else {
                    Administration::Placed
                }
                .code(),
            ),
        ),
        (REPRESENTATION_KEY, Value::Int(representation.code())),
        (PAGES_KEY, Value::Text(pages_text(&w.pages))),
    ] {
        out.insert(k, Some(v));
    }
    out.insert(
        crate::net::MANAGED_BY_KEY,
        w.net.map(|id| Value::Text(id.to_string())),
    );
    out.insert(
        DEFINITION_POINTS_KEY,
        (!w.definition_points.is_empty()).then(|| Value::Text(pages_text(&w.definition_points))),
    );
    out.insert(
        FEEDTHROUGHS_KEY,
        (!w.feedthroughs.is_empty()).then(|| {
            let text = |f: &Feedthrough| format!("{}:{}:{}", f.function, f.points.0, f.points.1);
            Value::Text(
                w.feedthroughs
                    .iter()
                    .map(text)
                    .collect::<Vec<_>>()
                    .join(" "),
            )
        }),
    );
    out.insert(
        crate::cable::ASSOCIATION_KEY,
        crate::cable::association(&points).map(|a| Value::Int(a.code())),
    );
    // CON-028, TRM-027: the terminal targets: a terminal's or pin's point marked as a cable
    // connection point makes its connections cable connections.
    let cable = [w.source, w.target].iter().any(|e| {
        doc.get(e.function).is_some_and(|f| {
            matches!(
                Function(f).definition().map(|d| d.report),
                Some(
                    crate::function_definitions::ReportRole::Terminal
                        | crate::function_definitions::ReportRole::Pin
                )
            ) && e
                .point
                .checked_sub(1)
                .and_then(|k| Function(f).logic().get(k).map(|l| l.cable))
                .unwrap_or(false)
        })
    });
    out.insert(CABLE_CONNECTION_KEY, cable.then_some(Value::Bool(true)));
    out.insert(crate::trade::KEY, trade.map(|t| Value::Int(t.code())));
    out
}

/// The connection definition points placed connection `o` was last resolved from.
pub fn stored_definition_points(o: &Object) -> Vec<ObjectId> {
    o.text(DEFINITION_POINTS_KEY)
        .split_whitespace()
        .filter_map(ObjectId::parse)
        .collect()
}

/// The line format of the connections of `page` that have one of their own (CON-041):
/// per autoconnect line of their course, the format properties their definition points
/// give, graphically first first. Lines without an entry take their layer's format. The
/// project defaults carry no format, so the defaults are not needed here.
pub fn line_formats(
    doc: &Document,
    page: ObjectId,
) -> Vec<(Segment, BTreeMap<&'static str, Value>)> {
    use crate::connection_data as cd;
    let mut out = Vec::new();
    for (o, lines) in page_courses(doc, page) {
        // As the update last resolved it: its own format (definition points, potential), and
        // its potential type for the layer of lines without one (CON-041).
        let format: BTreeMap<&'static str, Value> = cd::FORMAT
            .into_iter()
            .chain([crate::potential::TYPE_KEY])
            .filter_map(|k| Some((k, o.get(k)?.clone())))
            .collect();
        if format.is_empty() {
            continue;
        }
        out.extend(lines.into_iter().map(|l| (l, format.clone())));
    }
    out
}

/// The lines of `page` with the stored connection each belongs to: the courses of
/// the connections complete on the page, and the halves to its interruption points of
/// connections spanning pages (ADR-0045), only this page's part.
pub fn page_courses(doc: &Document, page: ObjectId) -> Vec<(&Object, Vec<Segment>)> {
    let options = Options::default();
    let placed: Vec<ConnectionRef<'_>> = connections(doc).filter(ConnectionRef::on_pages).collect();
    let by_key: HashMap<(End, End), &Object> = placed
        .iter()
        .filter_map(|c| Some((c.key()?, c.0)))
        .collect();
    let mut out: Vec<(&Object, Vec<Segment>)> = Vec::new();
    let managed = crate::net::Managed::of(doc);
    for w in derive_page(doc, page, &options, &managed) {
        if let Some(o) = by_key.get(&pair(w.source, w.target)) {
            out.push((o, w.lines));
        }
    }
    // ADR-0107: the connections through the page's bundles, along both halves; one
    // continued on another page shows its half there, as through interruption points.
    for w in bundled(doc, &BTreeSet::from([page]), &options) {
        if w.pages != [page] {
            continue;
        }
        if let Some(o) = by_key.get(&pair(w.source, w.target)) {
            out.push((o, w.lines));
        }
    }
    // ADR-0267: the daisy chains' connections, this page's part. Those the lines make too
    // are there already.
    if !managed.pairs.is_empty() {
        let interruptions = crate::interruption::all_pairs(doc);
        let mut graphs = HashMap::new();
        for (a, b, _) in &managed.pairs {
            let Some(o) = by_key.get(&pair(*a, *b)) else {
                continue;
            };
            if ![*a, *b].iter().any(|e| page_of(doc, *e) == Some(page))
                || out.iter().any(|(x, _)| x.id == o.id)
            {
                continue;
            }
            out.extend(
                chain_course(doc, &mut graphs, &interruptions, *a, *b)
                    .into_iter()
                    .filter(|(p, lines)| *p == page && !lines.is_empty())
                    .map(|(_, lines)| (*o, lines)),
            );
        }
    }
    for h in page_halves(doc, page, &options) {
        let spanning = placed.iter().find(|c| {
            c.administration() == Administration::Placed
                && c.pages().contains(&page)
                && (c.source() == Some(h.end) || c.target() == Some(h.end))
                && c.pages().len() > 1
        });
        if let Some(c) = spanning {
            out.push((c.0, h.lines));
        }
    }
    out
}

/// How a placed connection runs now: its wanted state on the first page it was produced
/// from, with its course and definition points (T4.4: where a definition point goes when a
/// property is set on the connection, CON-026, CON-044).
pub fn course_of(doc: &Document, c: ConnectionRef<'_>, options: &Options) -> Option<Wanted> {
    let key = c.key()?;
    let pages: BTreeSet<ObjectId> = c.pages().into_iter().collect();
    derive(doc, &pages, options)
        .into_iter()
        .find(|w| pair(w.source, w.target) == key)
}

/// The project root: the parent of the pages.
fn root_of(doc: &Document) -> Option<ObjectId> {
    doc.of_class(crate::props::class::PROJECT)
        .next()
        .map(|o| o.id)
}

/// The connection update of `pages` (ADR-0037): the changes that make the connections
/// produced from these pages match their autoconnect lines. A connection whose pair of ends
/// is found again keeps its object and its own properties; the derived ones are rewritten
/// when they changed. Connections produced from these pages whose lines are gone are
/// removed, also when a page itself is gone or no longer autoconnects.
pub fn update_pages(doc: &Document, pages: &BTreeSet<ObjectId>, options: &Options) -> Vec<Change> {
    if pages.is_empty() {
        return Vec::new();
    }
    // ADR-0045: connections through interruption points hang several pages together.
    let pages = &expand(doc, pages);
    let mut existing: HashMap<(End, End), &Object> = HashMap::new();
    let mut stale: Vec<ObjectId> = Vec::new();
    for c in connections(doc) {
        if !c.on_pages() || !c.pages().iter().any(|p| pages.contains(p)) {
            continue;
        }
        match c.key() {
            Some(k) if !existing.contains_key(&k) => {
                existing.insert(k, c.0);
            }
            _ => stale.push(c.0.id),
        }
    }
    let mut changes = Vec::new();
    let mut kept: BTreeSet<ObjectId> = BTreeSet::new();
    let mut inserted: BTreeSet<(End, End)> = BTreeSet::new();
    let root = root_of(doc);
    {
        for w in derive(doc, pages, options) {
            let key = pair(w.source, w.target);
            if let Some(o) = existing.get(&key) {
                kept.insert(o.id);
                for (k, v) in derived_props(doc, &w, options, Some(o)) {
                    if o.get(k) != v.as_ref() {
                        changes.push(Change::SetProp {
                            id: o.id,
                            key: k.into(),
                            slot: 0,
                            value: v,
                        });
                    }
                }
            } else if inserted.insert(key) {
                let mut o = Object::new(CLASS);
                o.parent = root;
                for (k, v) in derived_props(doc, &w, options, None) {
                    if let Some(v) = v {
                        o.props.insert_raw(k, 0, v);
                    }
                }
                changes.push(Change::Insert(o));
            }
        }
    }
    for o in existing.values() {
        if !kept.contains(&o.id) {
            changes.push(Change::Remove(o.id));
        }
    }
    changes.extend(stale.into_iter().map(Change::Remove));
    // FLU-012: the multi-line connections single-line definition points define.
    changes.extend(crate::multi_line::sync(doc, options));
    changes.extend(crate::bundle::note_continuations(doc, pages));
    // What the pages' connections are now produced from (T4.2: up-to-date check).
    let managed = crate::net::Managed::of(doc);
    for page in pages {
        let Some(o) = doc.get(*page) else { continue };
        let now = fingerprint_with(doc, *page, &managed).map(|f| Value::Text(format!("{f:016x}")));
        if o.get(FINGERPRINT_KEY) != now.as_ref() {
            changes.push(Change::SetProp {
                id: *page,
                key: FINGERPRINT_KEY.into(),
                slot: 0,
                value: now,
            });
        }
    }
    changes
}

/// FNV-1a, 64 bits: stable across builds and platforms, so a stored fingerprint stays
/// comparable after an update of Seized Schematic or its toolchain.
struct Fnv(u64);

impl Fnv {
    fn new() -> Self {
        Fnv(0xcbf2_9ce4_8422_2325)
    }

    fn bytes(&mut self, b: &[u8]) {
        for x in b {
            self.0 = (self.0 ^ u64::from(*x)).wrapping_mul(0x0100_0000_01b3);
        }
    }

    /// A field: its length first, so that neighbouring fields cannot run into each other.
    fn field(&mut self, b: &[u8]) {
        self.bytes(&(b.len() as u64).to_le_bytes());
        self.bytes(b);
    }

    fn int(&mut self, v: i64) {
        self.bytes(&v.to_le_bytes());
    }
}

/// The fingerprint of what `page`'s connections are produced from (ADR-0037): the page id
/// (a copied page never passes for up to date), its type, and per component its id,
/// representation, DT blocks and, per placed connection point, its function point,
/// position, direction, designation and point logic; then, when there are any, the
/// connection symbols (T4.3): per symbol its id, symbol, target choice and placed points,
/// and the break points. A page without connection symbols keeps the fingerprint T4.2
/// gave it. Last the connection definition points (T4.4), when there are any. None for a
/// page with nothing to connect: one that does not autoconnect or has no connection points.
pub fn fingerprint(doc: &Document, page: ObjectId) -> Option<u64> {
    fingerprint_with(doc, page, &crate::net::Managed::of(doc))
}

/// [`fingerprint`] with what the net definition points manage, read once for many pages.
fn fingerprint_with(doc: &Document, page: ObjectId, managed: &crate::net::Managed) -> Option<u64> {
    connection_fingerprint(doc, page).map(|f| {
        let f = with_interruption_points(doc, page, with_definition_points(doc, page, f));
        with_managed_nets(doc, page, managed, with_potential_points(doc, page, f))
    })
}

/// The fingerprint of `page` with what net definition points manage of it (ADR-0267); they
/// may be on other pages. A page no point manages anything of keeps its fingerprint.
fn with_managed_nets(
    doc: &Document,
    page: ObjectId,
    managed: &crate::net::Managed,
    base: u64,
) -> u64 {
    let parts = managed.on_page(doc, page);
    if parts.is_empty() {
        return base;
    }
    let mut h = Fnv(base);
    h.field(b"managed nets");
    for p in parts {
        h.field(p.as_bytes());
    }
    h.0
}

/// The fingerprint of the lines and connection symbols of `page` (T4.2, T4.3): see
/// [`fingerprint`].
fn connection_fingerprint(doc: &Document, page: ObjectId) -> Option<u64> {
    if !autoconnects(doc, page) {
        return None;
    }
    let all = page_points(doc, page);
    if all.is_empty() {
        return None;
    }
    let (mut points, mut junctions): (Vec<PagePoint>, Vec<PagePoint>) =
        all.into_iter().partition(|p| p.target);
    points.sort_by_key(|p| (p.end(), quantized(p.at.x), quantized(p.at.y)));
    let mut h = Fnv::new();
    h.field(page.to_string().as_bytes());
    let page_obj = doc.get(page)?;
    h.field(PageRef(page_obj).page_type().key().as_bytes());
    let mut last: Option<ObjectId> = None;
    for p in &points {
        let Some(o) = doc.get(p.object) else {
            continue;
        };
        if last != Some(o.id) {
            last = Some(o.id);
            let f = Function(o);
            h.field(o.id.to_string().as_bytes());
            h.int(f.representation().code());
            for b in DEVICE_BLOCKS {
                h.field(f.block(b).as_bytes());
            }
            // T4.7: continuing pairs, only where a function has them (CON-013).
            let continuing = o.text(CONTINUOUS_KEY);
            if !continuing.is_empty() {
                h.field(b"continuous");
                h.field(continuing.as_bytes());
            }
            // PLC-007: what joins bus ports internally.
            if crate::plc::kind(o).is_some_and(crate::plc::Kind::is_bus_port) {
                h.field(b"bus");
                for k in [
                    crate::plc::BUS_SYSTEM_KEY,
                    crate::plc::INTERFACE_KEY,
                    crate::plc::PHYSICAL_NETWORK_KEY,
                ] {
                    h.field(format!("{:?}", o.get(k)).as_bytes());
                }
            }
        }
        let logic = Function(o)
            .logic()
            .get(p.point - 1)
            .cloned()
            .unwrap_or_default();
        h.int(p.point as i64);
        h.int(quantized(p.at.x));
        h.int(quantized(p.at.y));
        h.int(p.direction as i64);
        h.field(
            o.props
                .get(POINT_DESIGNATION, p.point as u16)
                .and_then(Value::as_text)
                .unwrap_or("")
                .as_bytes(),
        );
        h.int(logic.source_target.code());
        h.int(logic.kind.code());
        // CON-014: which points a mechanical feedthrough joins.
        if logic.kind == PointKind::MechanicalFeedthrough {
            h.field(logic.transfer_to.as_bytes());
            h.int(i64::from(logic.targets));
        }
    }
    let breaks = crate::connection_symbol::break_points(doc, page);
    if junctions.is_empty() && breaks.is_empty() {
        return Some(h.0);
    }
    h.field(b"connection symbols");
    junctions.sort_by_key(|p| (p.object, p.point));
    let mut last: Option<ObjectId> = None;
    for p in &junctions {
        let Some(o) = doc.get(p.object) else {
            continue;
        };
        if last != Some(o.id) {
            last = Some(o.id);
            let c = crate::connection_symbol::ConnectionSymbol(o);
            h.field(o.id.to_string().as_bytes());
            h.field(o.text(crate::component::LIBRARY_KEY).as_bytes());
            h.int(
                o.get(crate::component::NUMBER_KEY)
                    .and_then(Value::as_int)
                    .unwrap_or(0),
            );
            h.int(i64::from(c.target_variant()));
            h.int(i64::from(c.specifies_targets()));
        }
        h.int(p.point as i64);
        h.int(quantized(p.at.x));
        h.int(quantized(p.at.y));
        h.int(p.direction as i64);
    }
    let mut breaks: Vec<(i64, i64)> = breaks
        .iter()
        .map(|b| (quantized(b.x), quantized(b.y)))
        .collect();
    breaks.sort_unstable();
    for (x, y) in breaks {
        h.int(x);
        h.int(y);
    }
    Some(h.0)
}

/// Hashes a value by its content: type tag, then its data.
fn hash_value(h: &mut Fnv, v: Option<&Value>) {
    match v {
        None => h.int(0),
        Some(Value::Text(t)) => {
            h.int(1);
            h.field(t.as_bytes());
        }
        Some(Value::MlText(m)) => {
            h.int(2);
            for (l, t) in &m.0 {
                h.field(l.0.as_bytes());
                h.field(t.as_bytes());
            }
        }
        Some(Value::Int(i)) => {
            h.int(3);
            h.int(*i);
        }
        Some(Value::Dec(d) | Value::Coord(d)) => {
            h.int(4);
            h.bytes(&d.to_bits().to_le_bytes());
        }
        Some(Value::Bool(b)) => {
            h.int(5);
            h.int(i64::from(*b));
        }
        Some(other) => {
            h.int(6);
            h.field(format!("{other:?}").as_bytes());
        }
    }
}

/// The fingerprint of `page` with its potential definition and connection points (T4.7): per
/// point its id, place and what it defines. A page without them keeps its fingerprint.
fn with_potential_points(doc: &Document, page: ObjectId, base: u64) -> u64 {
    let mut points: Vec<&Object> = crate::potential::on_page(doc, page)
        .chain(crate::net::on_page(doc, page))
        .collect();
    if points.is_empty() {
        return base;
    }
    points.sort_by_key(|o| o.id);
    let mut h = Fnv(base);
    h.field(b"potential points");
    for o in points {
        h.field(o.id.to_string().as_bytes());
        let at = crate::component::insertion_point(o).unwrap_or_default();
        h.int(quantized(at.x));
        h.int(quantized(at.y));
        for key in crate::potential::DATA_KEYS
            .into_iter()
            .chain([crate::net::NAME_KEY, crate::net::CHAINS_KEY])
            .chain(crate::connection_data::definition_point_keys())
        {
            h.field(key.as_bytes());
            hash_value(&mut h, o.get(key));
        }
    }
    h.0
}

/// The fingerprint of `page` with its interruption points (T4.6): per point its id, name,
/// sort code and star flag (their place and direction are part of the points already). A
/// page without interruption points keeps its fingerprint.
fn with_interruption_points(doc: &Document, page: ObjectId, base: u64) -> u64 {
    let base = with_bundle_points(doc, page, base);
    let mut points: Vec<&Object> = doc
        .children(page)
        .filter(|o| crate::interruption::is(o))
        .collect();
    if points.is_empty() {
        return base;
    }
    points.sort_by_key(|o| o.id);
    let mut h = Fnv(base);
    h.field(b"interruption points");
    for o in points {
        h.field(o.id.to_string().as_bytes());
        for (_, v) in crate::interruption::name(o) {
            h.field(v.as_bytes());
        }
        h.int(crate::interruption::sort_code(o));
        h.int(i64::from(crate::interruption::is_star_source(o)));
    }
    h.0
}

/// The fingerprint of `page` with its bundle connection points (ADR-0107): per point its id
/// and designation; a page without them keeps its fingerprint.
fn with_bundle_points(doc: &Document, page: ObjectId, base: u64) -> u64 {
    let mut points: Vec<&Object> = crate::bundle::on_page(doc, page).collect();
    if points.is_empty() {
        return base;
    }
    points.sort_by_key(|o| o.id);
    let mut h = Fnv(base);
    h.field(b"bundle points");
    for o in points {
        h.field(o.id.to_string().as_bytes());
        h.field(o.text(crate::bundle::DESIGNATION_KEY).as_bytes());
    }
    h.0
}

/// The fingerprint of `page` with its definition points (T4.4): [`connection_fingerprint`]
/// of the lines, then per definition point its id, place, valid-data mode and the data it
/// gives. A page without definition points keeps the fingerprint T4.3 gave it.
fn with_definition_points(doc: &Document, page: ObjectId, base: u64) -> u64 {
    let base = with_cable_lines(doc, page, base);
    let mut points: Vec<&Object> = crate::definition_point::on_page(doc, page).collect();
    if points.is_empty() {
        return base;
    }
    points.sort_by_key(|o| o.id);
    let mut h = Fnv(base);
    h.field(b"definition points");
    for o in points {
        h.field(o.id.to_string().as_bytes());
        let at = crate::definition_point::insertion_point(o).unwrap_or_default();
        h.int(quantized(at.x));
        h.int(quantized(at.y));
        for key in crate::connection_data::definition_point_keys()
            .chain([crate::connection_data::VALID_DATA_KEY])
        {
            h.field(key.as_bytes());
            hash_value(&mut h, o.get(key));
        }
    }
    h.0
}

/// The fingerprint with the cable definition lines and shields of `page` (CAB-002): their
/// ends, DT blocks, shield names and the data they pass on, when there are any.
fn with_cable_lines(doc: &Document, page: ObjectId, base: u64) -> u64 {
    let mut lines: Vec<&Object> = doc
        .children(page)
        .filter(|o| crate::cable::line_of(o).is_some())
        .collect();
    if lines.is_empty() {
        return base;
    }
    lines.sort_by_key(|o| o.id);
    let mut h = Fnv(base);
    h.field(b"cable lines");
    for o in lines {
        h.field(o.id.to_string().as_bytes());
        if let Some((a, b)) = crate::cable::line_of(o) {
            for v in [a.x, a.y, b.x, b.y] {
                h.int(quantized(v));
            }
        }
        h.field(crate::cable::shield_name(o).as_bytes());
        for key in crate::identifier::DEVICE_BLOCKS
            .iter()
            .map(|b| b.key())
            .chain([crate::cable::LENGTH_KEY, crate::cable::CROSS_SECTION_KEY])
        {
            h.field(key.as_bytes());
            hash_value(&mut h, o.get(key));
        }
    }
    h.0
}

/// The fingerprint stored on `page` by its last update.
fn stored_fingerprint(o: &Object) -> Option<u64> {
    u64::from_str_radix(o.text(FINGERPRINT_KEY), 16).ok()
}

/// The pages whose connections are out of date (CON-036, UI-012): those whose content
/// changed since their last update, and pages that are gone or no longer autoconnect while
/// connections produced from them remain.
pub fn stale_pages(doc: &Document) -> BTreeSet<ObjectId> {
    let managed = crate::net::Managed::of(doc);
    let mut stale: BTreeSet<ObjectId> = doc
        .of_class(crate::props::class::PAGE)
        .filter(|p| fingerprint_with(doc, p.id, &managed) != stored_fingerprint(p))
        .map(|p| p.id)
        .collect();
    for c in connections(doc) {
        for p in c.pages() {
            if !autoconnects(doc, p) {
                stale.insert(p);
            }
        }
    }
    stale
}

/// Whether `page`'s connections are out of date: see [`stale_pages`].
pub fn is_stale(doc: &Document, page: ObjectId) -> bool {
    match doc.get(page) {
        Some(o) if fingerprint(doc, page) != stored_fingerprint(o) => true,
        _ => !autoconnects(doc, page) && connections(doc).any(|c| c.pages().contains(&page)),
    }
}

/// The incremental update (CON-036): the out-of-date pages only.
pub fn update_stale(doc: &Document, options: &Options) -> Vec<Change> {
    update_pages(doc, &stale_pages(doc), options)
}

/// The full regeneration (CON-036, Shift): every page, whether up to date or not, so that
/// changed project settings reach every connection.
pub fn regenerate(doc: &Document, options: &Options) -> Vec<Change> {
    let mut pages = stale_pages(doc);
    pages.extend(doc.of_class(crate::props::class::PAGE).map(|p| p.id));
    update_pages(doc, &pages, options)
}

/// The pages whose connections `applied` may have changed (ADR-0037): pages a component
/// was placed on, moved on, removed from or changed on, pages inserted, removed or retyped,
/// and the pages of connections that were edited. `inverse` is the applied changes'
/// inverse: it holds what removed objects were and where reparented ones came from.
pub fn touched_pages(doc: &Document, applied: &[Change], inverse: &[Change]) -> BTreeSet<ObjectId> {
    let mut removed: HashMap<ObjectId, &Object> = HashMap::new();
    for c in inverse {
        if let Change::Insert(o) = c {
            removed.insert(o.id, o);
        }
    }
    let object = |id: ObjectId| doc.get(id).or_else(|| removed.get(&id).copied());
    let mut pages = BTreeSet::new();
    // Each relevant object, and the parent it had or has.
    let note = |id: ObjectId, parent: Option<ObjectId>, pages: &mut BTreeSet<ObjectId>| {
        let Some(o) = object(id) else { return };
        match o.class.as_str() {
            crate::props::class::PAGE => {
                pages.insert(id);
            }
            function::CLASS
            | crate::connection_symbol::CLASS
            | crate::definition_point::CLASS
            | crate::interruption::CLASS
            | crate::bundle::CLASS
            | crate::potential::CLASS
            | crate::net::CLASS
            | crate::piping::CLASS => {
                if let Some(p) = parent.or(o.parent)
                    && object(p).is_some_and(|p| p.class == crate::props::class::PAGE)
                {
                    pages.insert(p);
                }
            }
            CLASS => pages.extend(ConnectionRef(o).pages()),
            _ => {}
        }
    };
    for c in applied.iter().chain(inverse) {
        match c {
            Change::Insert(o) => note(o.id, o.parent, &mut pages),
            Change::Remove(id) => note(*id, None, &mut pages),
            // The inverse names the other parent.
            Change::SetParent { id, parent } => note(*id, *parent, &mut pages),
            Change::SetProp { id, key, .. } => {
                // A page matters only through its type; its stamps change with every edit.
                let page_stamp = object(*id)
                    .is_some_and(|o| o.class == crate::props::class::PAGE && key != "page_type");
                if !page_stamp {
                    note(*id, None, &mut pages);
                }
            }
        }
    }
    pages
}

/// The connection changes an edit causes: [`update_pages`] of its [`touched_pages`]. They
/// are results of the edit and are not fed back.
pub fn after_edit(
    doc: &Document,
    applied: &[Change],
    inverse: &[Change],
    options: &Options,
) -> Vec<Change> {
    if !options.auto {
        return Vec::new();
    }
    update_pages(doc, &touched_pages(doc, applied, inverse), options)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Session;
    use crate::component;
    use crate::props::PropertyRegistry;
    use crate::symbol::{PlacedPoint, Symbol, SymbolLibrary, VariantName};
    use crate::symbol_starter;
    use seized_geom::{Shape, pt};

    const LIB: &str = "Test";

    /// A two-point symbol of the coil's definition with points at `points`.
    fn two_point(number: u32, points: [(f64, f64, Direction); 2]) -> Symbol {
        let mut s = symbol_starter::library().symbols[&1].clone();
        s.number = number;
        let v = s.variants.get_mut(&VariantName::A).unwrap();
        v.points = points
            .iter()
            .map(|(x, y, direction)| PlacedPoint {
                at: pt(*x, *y),
                direction: *direction,
            })
            .collect();
        s.variants.retain(|k, _| *k == VariantName::A);
        s
    }

    /// A session with one schematic page and the starter library, plus `Test` holding the
    /// coil's drawing with both points facing right (10) or left (11).
    fn session() -> (Session, ObjectId) {
        let root = Object::new(crate::props::class::PROJECT);
        let root_id = root.id;
        let mut page = Object::new(crate::props::class::PAGE);
        page.parent = Some(root_id);
        let page_id = page.id;
        let mut lib = SymbolLibrary::new(LIB, "");
        for (n, d) in [(10, Direction::Right), (11, Direction::Left)] {
            lib.insert(two_point(n, [(0.0, 0.0, d), (0.0, -5.0, d)]))
                .unwrap();
        }
        // `project_symbols::add` reads the libraries already there: none yet.
        let mut doc = Document::new();
        doc.insert(root.clone());
        let mut changes = vec![Change::Insert(root)];
        for l in [symbol_starter::library(), lib] {
            let (_, c) = crate::project_symbols::add(&doc, root_id, &l).unwrap();
            for ch in &c {
                if let Change::Insert(o) = ch {
                    doc.insert(o.clone());
                }
            }
            changes.extend(c);
        }
        changes.push(Change::Insert(page));
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        s.commit_system("setup", changes).unwrap();
        (s, page_id)
    }

    fn place(s: &mut Session, page: ObjectId, lib: &str, number: u32, at: Point) -> ObjectId {
        let sym = component::symbol(&s.doc, lib, number).unwrap();
        let (id, changes) = component::place(
            &s.doc,
            page,
            lib,
            &sym,
            VariantName::A,
            at,
            &Default::default(),
        )
        .unwrap();
        s.commit("place", changes).unwrap();
        id
    }

    fn coil(s: &mut Session, page: ObjectId, at: Point) -> ObjectId {
        place(s, page, symbol_starter::NAME, 1, at)
    }

    fn set(s: &mut Session, id: ObjectId, props: &[(&str, u16, Value)]) {
        let changes = props
            .iter()
            .map(|(k, slot, v)| Change::SetProp {
                id,
                key: (*k).into(),
                slot: *slot,
                value: Some(v.clone()),
            })
            .collect();
        s.commit("set", changes).unwrap();
    }

    fn ends(s: &Session) -> Vec<(End, End)> {
        connections(&s.doc)
            .map(|c| (c.source().unwrap(), c.target().unwrap()))
            .collect()
    }

    fn p(x: f64, y: f64, d: Direction, f: ObjectId) -> PagePoint {
        PagePoint {
            object: f,
            point: 1,
            at: pt(x, y),
            direction: d,
            target: true,
        }
    }

    #[test]
    fn the_view_toggles_mark_external_and_cable_points() {
        // GED-022 acceptance: the external targets toggle puts an arrow at a function's
        // external connection points (all of them unless marked internal); the cable toggle
        // marks cable connection points.
        let (mut s, page) = session();
        let k = coil(&mut s, page, pt(100.0, 100.0));
        let points = |s: &Session, cable, external| {
            marked_points(&s.doc, page, cable, external)
                .iter()
                .map(|p| p.point)
                .collect::<Vec<_>>()
        };
        assert_eq!(points(&s, false, true), [1, 2]);
        assert!(points(&s, true, false).is_empty());
        assert!(points(&s, false, false).is_empty());
        use crate::point_logic::Field;
        // Stored as "external": false makes the point internal.
        set(
            &mut s,
            k,
            &[(
                function::override_key(Field::Internal),
                2,
                Value::Bool(false),
            )],
        );
        assert_eq!(points(&s, false, true), [1]);
        set(
            &mut s,
            k,
            &[(function::override_key(Field::Cable), 2, Value::Bool(true))],
        );
        assert_eq!(points(&s, true, false), [2]);
    }

    #[test]
    fn facing_neighbours_connect_and_points_between_block() {
        let (a, b, c) = (ObjectId::new(), ObjectId::new(), ObjectId::new());
        use Direction::*;
        // Facing along a row; an up-facing point on the row does not block it.
        let pts = [
            p(0.0, 0.0, Right, a),
            p(10.0, 0.0, Left, b),
            p(5.0, 0.0, Up, c),
        ];
        assert_eq!(autoconnect_lines(&pts, &[]), vec![Line { a: 0, b: 1 }]);
        // A right-facing point between blocks; the nearer one connects.
        let pts = [
            p(0.0, 0.0, Right, a),
            p(5.0, 0.0, Right, c),
            p(10.0, 0.0, Left, b),
        ];
        assert_eq!(autoconnect_lines(&pts, &[]), vec![Line { a: 1, b: 2 }]);
        // Facing away, other rows, the same function: nothing.
        let pts = [p(0.0, 0.0, Left, a), p(10.0, 0.0, Right, b)];
        assert!(autoconnect_lines(&pts, &[]).is_empty());
        let pts = [p(0.0, 0.0, Right, a), p(10.0, 0.01, Left, b)];
        assert!(autoconnect_lines(&pts, &[]).is_empty());
        let pts = [p(0.0, 0.0, Right, a), p(10.0, 0.0, Left, a)];
        assert!(autoconnect_lines(&pts, &[]).is_empty());
        // Columns: down-facing above up-facing; point to point is a line of length zero.
        let pts = [p(0.0, 0.0, Up, a), p(0.0, 20.0, Down, b)];
        assert_eq!(autoconnect_lines(&pts, &[]), vec![Line { a: 1, b: 0 }]);
        let pts = [p(3.0, 3.0, Left, b), p(3.0, 3.0, Right, a)];
        assert_eq!(autoconnect_lines(&pts, &[]), vec![Line { a: 1, b: 0 }]);
    }

    #[test]
    fn facing_symbols_connect_and_moving_one_away_removes_it() {
        // CON-001 acceptance: a line and a connection appear; moving one symbol out of
        // alignment removes both. DEV-022: placing connects at once.
        let (mut s, page) = session();
        let k1 = coil(&mut s, page, pt(20.0, 100.0));
        assert_eq!(connections(&s.doc).count(), 0);
        let k2 = coil(&mut s, page, pt(20.0, 60.0));
        assert_eq!(
            page_lines(&s.doc, page),
            vec![(pt(20.0, 92.0), pt(20.0, 60.0))]
        );
        let c = connections(&s.doc).next().unwrap();
        assert_eq!(c.0.parent, root_of(&s.doc));
        assert_eq!(c.administration(), Administration::Placed);
        assert_eq!(c.representation(), ConnectionRepresentation::MultiLine);
        assert_eq!(c.pages(), vec![page]);
        let key = c.key().unwrap();
        assert_eq!(
            key,
            pair(
                End {
                    function: k1,
                    point: 2
                },
                End {
                    function: k2,
                    point: 1
                }
            )
        );
        // The definition of its connection point type exists in the library.
        assert!(
            crate::function_definitions::library()
                .get(c.0.text(DEFINITION_KEY))
                .is_some(),
            "{}",
            c.0.text(DEFINITION_KEY)
        );
        let id = c.0.id;
        // Moved along the column, it stays the same connection.
        s.commit(
            "move",
            vec![crate::graphics::set_shape(
                k2,
                Shape::Point { at: pt(20.0, 50.0) },
            )],
        )
        .unwrap();
        assert_eq!(
            connections(&s.doc).map(|c| c.0.id).collect::<Vec<_>>(),
            vec![id]
        );
        s.commit(
            "move",
            vec![crate::graphics::set_shape(
                k2,
                Shape::Point { at: pt(30.0, 50.0) },
            )],
        )
        .unwrap();
        assert!(page_lines(&s.doc, page).is_empty());
        assert_eq!(connections(&s.doc).count(), 0);
        // Undo brings the connection back with the edit: one step.
        s.undo().unwrap();
        assert_eq!(
            connections(&s.doc).map(|c| c.0.id).collect::<Vec<_>>(),
            vec![id]
        );
        s.redo().unwrap();
        assert_eq!(connections(&s.doc).count(), 0);
    }

    #[test]
    fn deleting_a_component_or_its_page_removes_its_connections() {
        let (mut s, page) = session();
        coil(&mut s, page, pt(20.0, 100.0));
        let k2 = coil(&mut s, page, pt(20.0, 60.0));
        s.commit("delete", vec![Change::Remove(k2)]).unwrap();
        assert_eq!(connections(&s.doc).count(), 0);
        s.undo().unwrap();
        assert_eq!(connections(&s.doc).count(), 1);
        let children: Vec<ObjectId> = s.doc.children(page).map(|o| o.id).collect();
        let mut changes: Vec<Change> = children.into_iter().map(Change::Remove).collect();
        changes.push(Change::Remove(page));
        s.commit("delete page", changes).unwrap();
        assert_eq!(connections(&s.doc).count(), 0);
    }

    #[test]
    fn pages_that_do_not_autoconnect_have_no_lines() {
        // CON-001: schematic pages only.
        let (mut s, page) = session();
        set(
            &mut s,
            page,
            &[("page_type", 0, Value::Text("graphics".into()))],
        );
        coil(&mut s, page, pt(20.0, 100.0));
        coil(&mut s, page, pt(20.0, 60.0));
        assert!(page_lines(&s.doc, page).is_empty());
        assert_eq!(connections(&s.doc).count(), 0);
        // Retyped to a schematic page, it connects.
        set(
            &mut s,
            page,
            &[("page_type", 0, Value::Text("schematic".into()))],
        );
        assert_eq!(connections(&s.doc).count(), 1);
    }

    #[test]
    fn device_tag_order_decides_source_and_target() {
        // CON-024 acceptance: EB3+ET1-X1:10 is source, EB3+ET3-X1:4 target.
        let (mut s, page) = session();
        let upper = coil(&mut s, page, pt(20.0, 100.0));
        let lower = coil(&mut s, page, pt(20.0, 60.0));
        let tag = |loc: &str, point: u16, designation: &str| {
            vec![
                (
                    Block::FunctionalAssignment.key(),
                    0,
                    Value::Text("EB3".into()),
                ),
                (Block::LocationDesignation.key(), 0, Value::Text(loc.into())),
                (Block::Device.key(), 0, Value::Text("X1".into())),
                (POINT_DESIGNATION, point, Value::Text(designation.into())),
            ]
        };
        set(&mut s, upper, &tag("ET3", 2, "4"));
        set(&mut s, lower, &tag("ET1", 1, "10"));
        let source = End {
            function: lower,
            point: 1,
        };
        let target = End {
            function: upper,
            point: 2,
        };
        assert_eq!(ends(&s), vec![(source, target)]);
        // The identifier management's order comes before the alphabet (PDAT-002).
        let root = root_of(&s.doc).unwrap();
        let reg = crate::identifier_db::register(
            &s.doc,
            root,
            &[
                (Block::LocationDesignation, "ET3"),
                (Block::LocationDesignation, "ET1"),
            ],
            crate::identifier_db::Placement::End,
        );
        s.commit("identifiers", reg).unwrap();
        // An incremental update leaves unchanged pages alone; an edit of the page decides
        // again (T4.2 adds the full regeneration).
        set(
            &mut s,
            upper,
            &[(POINT_DESIGNATION, 2, Value::Text("5".into()))],
        );
        assert_eq!(ends(&s), vec![(target, source)]);
        // CON-024 step 4: the exchange flag swaps the result; it reaches a placed connection
        // through a definition point (ADR-0043), and only through one.
        let c = connections(&s.doc).next().unwrap().0.id;
        assert!(
            s.commit(
                "flag",
                vec![Change::set(c, EXCHANGE_KEY, Value::Bool(true))]
            )
            .is_err()
        );
        let changes = crate::definition_point::exchange(&s.doc, &[c], &s.connections).unwrap();
        s.commit("exchange", changes).unwrap();
        assert_eq!(ends(&s), vec![(source, target)]);
    }

    #[test]
    fn point_logic_and_placement_come_before_device_tags() {
        let (mut s, page) = session();
        let upper = coil(&mut s, page, pt(20.0, 100.0));
        let lower = coil(&mut s, page, pt(20.0, 60.0));
        let (u, l) = (
            End {
                function: upper,
                point: 2,
            },
            End {
                function: lower,
                point: 1,
            },
        );
        // By DT: K1 (upper) before K2.
        assert_eq!(ends(&s), vec![(u, l)]);
        // CON-024 step 2: from placement, the higher end is the source; make the lower
        // one the smaller DT to see placement win.
        s.connections.from_placement = true;
        set(
            &mut s,
            lower,
            &[(Block::Device.key(), 0, Value::Text("A1".into()))],
        );
        assert_eq!(ends(&s), vec![(u, l)]);
        s.connections.from_placement = false;
        set(
            &mut s,
            lower,
            &[(Block::Device.key(), 0, Value::Text("A2".into()))],
        );
        assert_eq!(ends(&s), vec![(l, u)]);
        // CON-024 step 1: the upper point's logic says source.
        let logic = crate::point_logic::PointLogic {
            source_target: SourceTarget::Source,
            ..Function(s.doc.get(upper).unwrap()).logic()[1].clone()
        };
        let mut all = Function(s.doc.get(upper).unwrap()).logic();
        all[1] = logic;
        let changes = function::logic_changes(Function(s.doc.get(upper).unwrap()), &all);
        s.commit("logic", changes).unwrap();
        assert_eq!(ends(&s), vec![(u, l)]);
    }

    #[test]
    fn one_function_is_source_of_all_connections_between_two_functions() {
        // CON-024: two connections between the same functions, with one device tag: the
        // function owning the smallest designation is source of both, although the other
        // function's designation is smaller on one of them.
        let (mut s, page) = session();
        let right = place(&mut s, page, LIB, 10, pt(0.0, 100.0));
        let left = place(&mut s, page, LIB, 11, pt(10.0, 100.0));
        for (f, d) in [(right, ["5", "1"]), (left, ["2", "9"])] {
            set(
                &mut s,
                f,
                &[
                    (Block::Device.key(), 0, Value::Text("X1".into())),
                    (POINT_DESIGNATION, 1, Value::Text(d[0].into())),
                    (POINT_DESIGNATION, 2, Value::Text(d[1].into())),
                ],
            );
        }
        let mut got = ends(&s);
        got.sort();
        assert_eq!(got.len(), 2);
        assert!(got.iter().all(|(src, _)| src.function == right), "{got:?}");
    }

    #[test]
    fn graphical_and_external_ends_make_graphic_or_external_connections() {
        // DEV-037 acceptance: a wire between a graphical and an external target is
        // graphical; graphical functions still count as targets.
        let (mut s, page) = session();
        let a = coil(&mut s, page, pt(20.0, 100.0));
        let b = coil(&mut s, page, pt(20.0, 60.0));
        let rep = |r: Representation| Value::Int(r.code());
        set(
            &mut s,
            b,
            &[(
                function::REPRESENTATION_KEY,
                0,
                rep(Representation::External),
            )],
        );
        let first = |s: &Session| connections(&s.doc).next().unwrap().representation();
        assert_eq!(first(&s), ConnectionRepresentation::External);
        set(
            &mut s,
            a,
            &[(
                function::REPRESENTATION_KEY,
                0,
                rep(Representation::Graphical),
            )],
        );
        assert_eq!(first(&s), ConnectionRepresentation::Graphic);
        assert!(!first(&s).is_logical());
    }

    #[test]
    fn without_automatic_updates_pages_go_stale_until_updated() {
        // UI-012 acceptance: a stale connection marks its page and the project; the update
        // clears both. CON-036: the incremental update touches only stale pages.
        let (mut s, page) = session();
        assert!(stale_pages(&s.doc).is_empty(), "nothing to connect yet");
        s.connections.auto = false;
        coil(&mut s, page, pt(20.0, 100.0));
        coil(&mut s, page, pt(20.0, 60.0));
        assert_eq!(connections(&s.doc).count(), 0);
        assert_eq!(stale_pages(&s.doc), BTreeSet::from([page]));
        let changes = update_stale(&s.doc, &s.connections);
        s.commit_system("update", changes).unwrap();
        assert_eq!(connections(&s.doc).count(), 1);
        assert!(stale_pages(&s.doc).is_empty());
        // Up to date: another update changes nothing.
        assert!(update_stale(&s.doc, &s.connections).is_empty());
        // The page goes while its connection stays: the gone page is stale.
        let children: Vec<ObjectId> = s.doc.children(page).map(|o| o.id).collect();
        let mut changes: Vec<Change> = children.into_iter().map(Change::Remove).collect();
        changes.push(Change::Remove(page));
        s.commit("delete page", changes).unwrap();
        assert_eq!(stale_pages(&s.doc), BTreeSet::from([page]));
        let changes = update_stale(&s.doc, &s.connections);
        s.commit_system("update", changes).unwrap();
        assert_eq!(connections(&s.doc).count(), 0);
        assert!(stale_pages(&s.doc).is_empty());
    }

    #[test]
    fn automatic_updates_keep_pages_up_to_date() {
        let (mut s, page) = session();
        coil(&mut s, page, pt(20.0, 100.0));
        let k2 = coil(&mut s, page, pt(20.0, 60.0));
        assert!(stale_pages(&s.doc).is_empty());
        set(
            &mut s,
            k2,
            &[(Block::Device.key(), 0, Value::Text("K9".into()))],
        );
        assert!(stale_pages(&s.doc).is_empty());
        // Undo restores the stored fingerprint with the content.
        s.undo().unwrap();
        assert!(stale_pages(&s.doc).is_empty());
    }

    #[test]
    fn the_fingerprint_follows_connection_relevant_content_only() {
        let (mut s, page) = session();
        assert_eq!(fingerprint(&s.doc, page), None);
        let k1 = coil(&mut s, page, pt(20.0, 100.0));
        let f = fingerprint(&s.doc, page);
        assert!(f.is_some());
        // A description is not connection-relevant; a designation and a move are.
        set(
            &mut s,
            k1,
            &[(
                function::FUNCTION_TEXT_KEY,
                0,
                Value::MlText(Default::default()),
            )],
        );
        assert_eq!(fingerprint(&s.doc, page), f);
        set(
            &mut s,
            k1,
            &[(POINT_DESIGNATION, 1, Value::Text("X".into()))],
        );
        let g = fingerprint(&s.doc, page);
        assert_ne!(g, f);
        s.commit(
            "move",
            vec![crate::graphics::set_shape(
                k1,
                Shape::Point {
                    at: pt(24.0, 100.0),
                },
            )],
        )
        .unwrap();
        assert_ne!(fingerprint(&s.doc, page), g);
    }

    #[test]
    fn shift_regeneration_adopts_changed_project_settings() {
        // CON-036 acceptance: a full regeneration re-applies a changed project default to
        // all connections; the incremental update leaves up-to-date pages alone.
        let (mut s, page) = session();
        let upper = coil(&mut s, page, pt(20.0, 100.0));
        let lower = coil(&mut s, page, pt(20.0, 60.0));
        set(
            &mut s,
            upper,
            &[(Block::Device.key(), 0, Value::Text("K2".into()))],
        );
        set(
            &mut s,
            lower,
            &[(Block::Device.key(), 0, Value::Text("K1".into()))],
        );
        let source = |s: &Session| {
            connections(&s.doc)
                .next()
                .unwrap()
                .source()
                .unwrap()
                .function
        };
        assert_eq!(source(&s), lower, "K1 before K2");
        s.connections.from_placement = true;
        assert!(update_stale(&s.doc, &s.connections).is_empty());
        let changes = regenerate(&s.doc, &s.connections);
        s.commit_system("regenerate", changes).unwrap();
        assert_eq!(source(&s), upper, "the higher end, from placement");
    }

    #[test]
    fn quick_snap_pulls_connection_points_onto_a_wire() {
        // GED-019 acceptance: placing a symbol near a wire pulls its connection point onto
        // the wire.
        let (mut s, page) = session();
        coil(&mut s, page, pt(20.0, 100.0));
        coil(&mut s, page, pt(20.0, 60.0));
        let points = [
            (pt(0.0, 0.0), Direction::Up),
            (pt(0.0, -8.0), Direction::Down),
        ];
        assert_eq!(
            quick_snap(&s.doc, page, &points, pt(21.5, 80.0), 2.0),
            Some(pt(20.0, 80.0))
        );
        // Too far, or nothing facing it: no pull.
        assert_eq!(quick_snap(&s.doc, page, &points, pt(25.0, 80.0), 2.0), None);
        let sideways = [(pt(0.0, 0.0), Direction::Right)];
        assert_eq!(
            quick_snap(&s.doc, page, &sideways, pt(21.5, 80.0), 2.0),
            None
        );
    }

    #[test]
    fn preview_shows_the_lines_a_moved_or_new_symbol_would_get() {
        // DEV-022: the live preview while placing and moving.
        let (mut s, page) = session();
        coil(&mut s, page, pt(20.0, 100.0));
        let k2 = coil(&mut s, page, pt(40.0, 60.0));
        assert!(page_lines(&s.doc, page).is_empty());
        let left = seized_geom::Transform::translate(pt(-20.0, 0.0));
        assert_eq!(
            preview_lines(&s.doc, page, &[k2], &left, &[]),
            vec![(pt(20.0, 92.0), pt(20.0, 60.0))]
        );
        // A symbol not yet placed, below K1.
        let added = [
            (pt(20.0, 80.0), Direction::Up),
            (pt(20.0, 72.0), Direction::Down),
        ];
        assert_eq!(
            preview_lines(&s.doc, page, &[], &left, &added),
            vec![(pt(20.0, 92.0), pt(20.0, 80.0))]
        );
        // Lines not touching what moves are drawn already.
        assert!(preview_lines(&s.doc, page, &[], &left, &[]).is_empty());
    }

    #[test]
    fn multi_connect_places_a_symbol_under_every_stack_at_once() {
        // DEV-022 acceptance: across three stacks, three symbols, connected, each with its
        // own DT, as one step.
        let (mut s, page) = session();
        let stacks = [20.0, 40.0, 60.0].map(|x| coil(&mut s, page, pt(x, 100.0)));
        let sym = component::symbol(&s.doc, symbol_starter::NAME, 1).unwrap();
        let points: Vec<(Point, Direction)> = sym.variants[&VariantName::A]
            .points
            .iter()
            .map(|p| (p.at, p.direction))
            .collect();
        let xs = |a, b| -> Vec<f64> {
            multi_connect(&s.doc, page, &points, 60.0, a, b)
                .iter()
                .map(|p| p.x)
                .collect()
        };
        assert_eq!(xs(10.0, 70.0), [20.0, 40.0, 60.0]);
        assert_eq!(xs(70.0, 30.0), [40.0, 60.0], "either way, within the drag");
        let ats = multi_connect(&s.doc, page, &points, 60.0, 10.0, 70.0);
        let (ids, changes) = component::place_many(
            &s.doc,
            page,
            symbol_starter::NAME,
            &sym,
            VariantName::A,
            &ats,
            &Default::default(),
        )
        .unwrap();
        s.commit("multi-connect", changes).unwrap();
        assert_eq!(connections(&s.doc).count(), 3);
        for (stack, id) in stacks.iter().zip(&ids) {
            assert_eq!(between(&s.doc, *stack, *id).len(), 1);
        }
        let tags: BTreeSet<&str> = ids
            .iter()
            .map(|id| Function(s.doc.get(*id).unwrap()).block(Block::Device))
            .collect();
        assert_eq!(tags.len(), 3, "{tags:?}");
        s.undo().unwrap();
        assert!(ids.iter().all(|id| s.doc.get(*id).is_none()), "one step");
    }

    use crate::connection_symbol::{self as cs, Placement};

    fn junction(
        s: &mut Session,
        page: ObjectId,
        number: u32,
        target_variant: u16,
        specify_targets: bool,
        at: Point,
    ) -> ObjectId {
        let p = Placement {
            number,
            variant: VariantName::A,
            target_variant,
            specify_targets,
            draw_as_point: false,
        };
        let (id, changes) = cs::place(&s.doc, page, &p, at).unwrap();
        s.commit("junction", changes).unwrap();
        id
    }

    fn end(f: ObjectId, point: usize) -> End {
        End { function: f, point }
    }

    /// Unordered pairs of the connections' functions.
    fn joined(s: &Session) -> BTreeSet<(ObjectId, ObjectId)> {
        ends(s)
            .into_iter()
            .map(|(a, b)| pair_of(a.function, b.function))
            .collect()
    }

    /// A T-node right (stem right) at (50, 50) with a coil above, a coil below and a
    /// left-facing symbol on its right.
    fn t_node_page(target_variant: u16, specify: bool) -> (Session, ObjectId, [ObjectId; 4]) {
        let (mut s, page) = session();
        let above = coil(&mut s, page, pt(50.0, 70.0));
        let below = coil(&mut s, page, pt(50.0, 40.0));
        let right = place(&mut s, page, LIB, 11, pt(70.0, 50.0));
        let t = junction(
            &mut s,
            page,
            cs::T_NODE,
            target_variant,
            specify,
            pt(50.0, 50.0),
        );
        (s, page, [above, below, right, t])
    }

    #[test]
    fn a_t_node_tracks_its_targets_in_its_variant_s_order() {
        // CON-003, CON-004 acceptance: T-node right, variant 3. From the right the first
        // target is above, the second below; from above or below the target is on the
        // right. The T-node itself is never a target, and above and below do not connect.
        let (s, page, [above, below, right, t]) = t_node_page(3, true);
        assert_eq!(
            targets_from(&s.doc, page, end(right, 1)),
            [end(above, 2), end(below, 1)]
        );
        assert_eq!(targets_from(&s.doc, page, end(above, 2)), [end(right, 1)]);
        assert_eq!(targets_from(&s.doc, page, end(below, 1)), [end(right, 1)]);
        assert_eq!(
            joined(&s),
            BTreeSet::from([pair_of(right, above), pair_of(right, below)])
        );
        assert!(
            ends(&s)
                .iter()
                .all(|(a, b)| a.function != t && b.function != t)
        );
        assert_eq!(
            page_lines(&s.doc, page).len(),
            3,
            "the lines run to its centre"
        );
        // Variant 1 enters from above: straight on first, the stem second (CON-003).
        let (s, page, [above, below, right, _]) = t_node_page(1, true);
        assert_eq!(
            targets_from(&s.doc, page, end(above, 2)),
            [end(below, 1), end(right, 1)]
        );
        assert_eq!(
            joined(&s),
            BTreeSet::from([pair_of(above, below), pair_of(above, right)])
        );
    }

    #[test]
    fn without_target_specification_a_junction_s_net_is_chained_in_connection_order() {
        // ADR-0042: point wiring leaves the order to the update; three ends, two
        // connections, chained by device tag order (K1, K2, X1).
        let (mut s, _, [above, below, right, t]) = t_node_page(3, false);
        let tag = |s: &mut Session, id, dt: &str| {
            set(s, id, &[(Block::Device.key(), 0, Value::Text(dt.into()))])
        };
        tag(&mut s, above, "K1");
        tag(&mut s, below, "K2");
        tag(&mut s, right, "X1");
        assert_eq!(
            joined(&s),
            BTreeSet::from([pair_of(above, below), pair_of(below, right)])
        );
        // Specifying the targets again rewires it by the variant.
        set(
            &mut s,
            t,
            &[(cs::SPECIFY_TARGETS_KEY, 0, Value::Bool(true))],
        );
        assert_eq!(
            joined(&s),
            BTreeSet::from([pair_of(right, above), pair_of(right, below)])
        );
    }

    #[test]
    fn angles_turn_the_search_round_corners() {
        // CON-003: one line continuing, one target, round the corner.
        let (mut s, page) = session();
        let k1 = coil(&mut s, page, pt(50.0, 46.0));
        let x = place(&mut s, page, LIB, 11, pt(80.0, 30.0));
        // Angle A (└): up to K1's lower point (50, 38), right to X.
        let a = junction(&mut s, page, cs::ANGLE, 1, true, pt(50.0, 30.0));
        assert_eq!(joined(&s), BTreeSet::from([pair_of(k1, x)]));
        let c = connections(&s.doc).next().unwrap();
        assert_eq!(c.pages(), [page]);
        // Turned to B (┘) the corner faces away from X: no connection.
        set(
            &mut s,
            a,
            &[(component::VARIANT_KEY, 0, Value::Text("B".into()))],
        );
        assert!(joined(&s).is_empty());
    }

    #[test]
    fn a_break_point_cuts_a_line_and_its_connection() {
        // CON-008 acceptance: the line and the connection vanish.
        let (mut s, page) = session();
        coil(&mut s, page, pt(20.0, 100.0));
        coil(&mut s, page, pt(20.0, 60.0));
        assert_eq!(connections(&s.doc).count(), 1);
        assert!(
            cs::interrupt(&s.doc, page, pt(40.0, 80.0), 2.0)
                .unwrap()
                .is_none()
        );
        let (_, changes) = cs::interrupt(&s.doc, page, pt(21.0, 80.0), 2.0)
            .unwrap()
            .unwrap();
        s.commit("break", changes).unwrap();
        assert!(page_lines(&s.doc, page).is_empty());
        assert_eq!(connections(&s.doc).count(), 0);
        assert_eq!(cs::break_points(&s.doc, page), [pt(20.0, 80.0)]);
        s.undo().unwrap();
        assert_eq!(connections(&s.doc).count(), 1);
    }

    #[test]
    fn drawing_over_a_junction_exchanges_it_in_place() {
        // CON-007 acceptance: a double junction over a T-node replaces it at its place.
        let (mut s, page, [above, below, right, t]) = t_node_page(3, true);
        // Its lower point faces right on the T-node's row, which has no left point.
        let left = place(&mut s, page, LIB, 10, pt(30.0, 55.0));
        assert!(!joined(&s).iter().any(|(a, b)| *a == left || *b == left));
        let id = junction(&mut s, page, cs::DOUBLE_JUNCTION, 2, true, pt(50.0, 50.0));
        assert_eq!(id, t);
        assert_eq!(
            s.doc
                .children(page)
                .filter(|o| o.class == cs::CLASS)
                .count(),
            1
        );
        // Vertical 2: above–below straight, above–left, below–right (CON-005).
        assert_eq!(
            joined(&s),
            BTreeSet::from([
                pair_of(above, below),
                pair_of(above, left),
                pair_of(below, right)
            ])
        );
    }

    #[test]
    fn a_diagonal_connection_runs_over_the_diagonal() {
        // CON-011 acceptance: two clicks, the connection runs over the diagonal.
        let (mut s, page) = session();
        let k1 = coil(&mut s, page, pt(20.0, 100.0));
        let k2 = coil(&mut s, page, pt(40.0, 52.0));
        assert!(joined(&s).is_empty());
        let (_, changes) =
            cs::place_diagonal(&s.doc, page, VariantName::A, pt(20.0, 80.0), pt(40.0, 60.0))
                .unwrap();
        s.commit("diagonal", changes).unwrap();
        assert_eq!(joined(&s), BTreeSet::from([pair_of(k1, k2)]));
        assert_eq!(page_lines(&s.doc, page).len(), 2);
    }

    #[test]
    fn connection_symbols_reach_the_fingerprint() {
        // ADR-0037 amended: the target choice and the break points make a page stale.
        let (mut s, page, [.., t]) = t_node_page(3, true);
        let before = fingerprint(&s.doc, page);
        s.connections.auto = false;
        set(&mut s, t, &[(cs::TARGET_VARIANT_KEY, 0, Value::Int(4))]);
        assert_ne!(fingerprint(&s.doc, page), before);
        assert!(is_stale(&s.doc, page));
        // A page without connection symbols keeps T4.2's fingerprint: the junction part
        // only adds to it.
        let (mut s2, page2) = session();
        coil(&mut s2, page2, pt(20.0, 100.0));
        let plain = fingerprint(&s2.doc, page2);
        let lib = cs::ensure_library(&s2.doc).unwrap();
        s2.commit("lib", lib).unwrap();
        assert_eq!(fingerprint(&s2.doc, page2), plain);
    }
}
