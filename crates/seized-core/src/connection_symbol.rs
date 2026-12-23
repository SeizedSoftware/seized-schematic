//! Connection symbols (T4.3, ADR-0042; spec CON-002…011, GED-048).
//!
//! Angles, T-nodes, double junctions and jumpers shape the course of autoconnect lines; a
//! break point suppresses a line; a diagonal connection joins two points that do not face
//! each other. They carry no device, function or parts data: a placed connection symbol is
//! an object of its own class on its page, never a function, so the device navigator, DT
//! adoption, numbering and reports leave it out without being told to.
//!
//! The symbols live in the delivered special library [`LIBRARY`]. Every connection point of
//! a junction or angle lies at the insertion point with its own direction, so the lines run
//! to the junction's centre. What a symbol links is its *target tracking* (CON-002): per
//! target variant, per connection point the points a search arriving there continues from,
//! in target order (CON-003).

use crate::command::Change;
use crate::graphics::GEOMETRY_KEY;
use crate::object::{Document, Object, ObjectId};
use crate::symbol::{Direction, PlacedPoint, Symbol, SymbolLibrary, Variant, VariantName};
use crate::value::Value;
use seized_geom::{Point, Shape};
use serde::{Deserialize, Serialize};
use std::rc::Rc;

pub const CLASS: &str = "connection_symbol";
/// The chosen target variant, 1-based (CON-004…006).
pub const TARGET_VARIANT_KEY: &str = "target_variant";
/// Off: a junction leaves the order of its targets to the update (CON-004 "Specify targets").
pub const SPECIFY_TARGETS_KEY: &str = "specify_targets";
/// The junction is drawn as a dot (CON-004 "Draw as point").
pub const DRAW_AS_POINT_KEY: &str = "draw_as_point";

/// The delivered special library holding the connection symbols (CON-002).
pub const LIBRARY: &str = "Special";
pub const ANGLE: u32 = 1;
pub const T_NODE: u32 = 2;
pub const DOUBLE_JUNCTION: u32 = 3;
pub const JUMPER: u32 = 4;
pub const BREAK_POINT: u32 = 5;
pub const DIAGONAL: u32 = 6;
/// The connection definition point (CON-011, CON-026; ADR-0043): placed as an object of
/// class [`crate::definition_point::CLASS`], not of this module's class.
pub const DEFINITION_POINT: u32 = 7;
/// The interruption point (CON-016; ADR-0045): placed as an object of class
/// [`crate::interruption::CLASS`].
pub const INTERRUPTION_POINT: u32 = 8;
/// The potential definition point (CON-011, CON-049; ADR-0046): on a line.
pub const POTENTIAL_DEFINITION_POINT: u32 = 9;
/// The potential connection point (CON-049): one point, the end of a line.
pub const POTENTIAL_CONNECTION_POINT: u32 = 10;
/// The net definition point (CON-047; ADR-0112): on a line, placed as an object of class
/// [`crate::net::CLASS`].
pub const NET_DEFINITION_POINT: u32 = 16;
/// The piping definition point (PRE-046; ADR-0114): on a line, placed as an object of class
/// [`crate::piping::CLASS`].
pub const PIPING_DEFINITION_POINT: u32 = 17;
/// An interruption point drawn as a flag with a connection point at either end (CON-038).
pub const INTERRUPTION_POINT_THROUGH: u32 = 18;
/// Partial routing paths upwards and downwards (CAB-047; ADR-0265): functions, not
/// connection symbols, placed on routing points of topology pages. The topology libraries
/// have the same symbols, under the same numbers, for each page scale.
pub const PARTIAL_PATH_UP: u32 = 19;
pub const PARTIAL_PATH_DOWN: u32 = 20;

/// The number of the partial routing path symbol running up or down.
pub fn partial_path(up: bool) -> u32 {
    if up {
        PARTIAL_PATH_UP
    } else {
        PARTIAL_PATH_DOWN
    }
}

/// The direction arrows of pipings (PRE-042, PRE-047): filled, open, and one without a
/// graphic, which only keeps the automatic arrow off its line.
pub const DIRECTION_ARROW: u32 = 21;
pub const DIRECTION_ARROW_OPEN: u32 = 22;
pub const DIRECTION_ARROW_EMPTY: u32 = 23;
/// The gap of two crossing pipings (PRE-051): variant A interrupts the vertical line, B the
/// horizontal one, C both.
pub const GAP: u32 = 24;
/// The interruption of a piping between two points (PRE-051).
pub const PIPING_INTERRUPTION: u32 = 25;
/// The junctions of pipings (PRE-050): the piping runs straight through, or round a corner.
pub const PIPING_JUNCTION: u32 = 26;
pub const PIPING_JUNCTION_ANGULAR: u32 = 27;
/// The markers of what is relevant to safety, GMP and quality (PRE-007), in the order of
/// [`crate::pct::MARKERS`]: graphics for the assignments of forms (MD-041), not for placing.
pub const RELEVANCE_MARKERS: [u32; 3] = [28, 29, 30];
/// The connection point of a piping junction its branch starts at (PRE-050).
pub const PIPING_BRANCH_POINT: usize = 3;

/// User setting (CON-009): how junctions are drawn by default.
pub const DRAW_JUNCTIONS_SETTING: &str = "user.connection_symbols.draw_junctions";
/// User setting (CON-009): the prompt dialog at every insertion.
pub const PROMPT_SETTING: &str = "user.connection_symbols.prompt";
/// Project setting (CON-010, GED-048): how junctions are displayed.
pub const DISPLAY_SETTING: &str = "project.graphical_editing.junction_display";

/// The values of [`DRAW_JUNCTIONS_SETTING`].
pub const DRAW_TARGETS: &str = "With target specification";
pub const DRAW_POINTS: &str = "Point wiring";
pub const DRAW_EITHER: &str = "With target specification or as point";
/// The values of [`DISPLAY_SETTING`].
pub const DISPLAY_TARGETS: &str = "With target specification";
pub const DISPLAY_POINTS: &str = "Point wiring";
pub const DISPLAY_AS_DRAWN: &str = "As drawn";

/// What a connection symbol is (CON-002, CON-008, CON-011).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Angle,
    TNode,
    DoubleJunction,
    Jumper,
    BreakPoint,
    Diagonal,
    /// A connection definition point: no points, it lies on a line (ADR-0043).
    DefinitionPoint,
    /// An interruption point: one point, an open end continued on another page (ADR-0045).
    InterruptionPoint,
    /// A potential definition point (on a line) or connection point (ADR-0046).
    PotentialPoint,
    /// A bundle connection point: open ends, thin or thick (ADR-0107).
    BundlePoint,
    /// An arrow showing which way a piping flows: no points, it lies on a line (PRE-042).
    DirectionArrow,
    /// A gap where two pipings cross without a junction (PRE-051).
    Gap,
    /// A piping hidden between two points (PRE-051).
    Interruption,
    /// A junction of pipings: points 1 and 2 pass, at point 3 a connection of its own starts
    /// (PRE-050).
    PipingJunction,
}

impl Kind {
    /// T-nodes, double junctions and jumpers: the user picks their target variant, and they
    /// may leave their targets unspecified or be drawn as a point (CON-004…006).
    pub fn is_junction(self) -> bool {
        matches!(self, Kind::TNode | Kind::DoubleJunction | Kind::Jumper)
    }
}

/// A symbol's connection-symbol data: its kind and its target tracking (CON-002).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Spec {
    pub kind: Kind,
    /// Per target variant (1-based in the UI), per connection point (index = point − 1),
    /// the points a search arriving at that point continues from, first target first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub targets: Vec<Vec<Vec<u16>>>,
}

impl Spec {
    /// Check the tracking against `points` connection points: every variant names each
    /// point once, only existing other points, and links both ways (a search finds the
    /// same pairs from either end).
    pub fn validate(&self, points: usize) -> Result<(), String> {
        let needs_tracking = points > 0;
        if needs_tracking == self.targets.is_empty() {
            return Err("a connection symbol tracks targets exactly when it has points".into());
        }
        for (k, links) in self.targets.iter().enumerate() {
            if links.len() != points {
                return Err(format!(
                    "target variant {} has {} entries, the symbol {points} connection points",
                    k + 1,
                    links.len()
                ));
            }
            for (p, to) in links.iter().enumerate() {
                let from = p as u16 + 1;
                for q in to {
                    if *q == from || usize::from(*q) > points || *q == 0 {
                        return Err(format!("target variant {}: bad target {q}", k + 1));
                    }
                    if !links[usize::from(*q) - 1].contains(&from) {
                        return Err(format!(
                            "target variant {}: {from} leads to {q} but not back",
                            k + 1
                        ));
                    }
                }
            }
        }
        Ok(())
    }
}

/// How junctions are displayed in the project (CON-010, GED-048).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Display {
    Targets,
    Points,
    #[default]
    AsDrawn,
}

impl Display {
    pub fn of(s: &crate::settings::Settings) -> Self {
        match s.text(DISPLAY_SETTING).as_str() {
            DISPLAY_TARGETS => Display::Targets,
            DISPLAY_POINTS => Display::Points,
            _ => Display::AsDrawn,
        }
    }
}

/// What a new junction gets, and whether to ask (CON-009).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Insertion {
    pub target_variant: u16,
    pub specify_targets: bool,
    pub draw_as_point: bool,
    /// The prompt dialog appears at every insertion; forced on in the mixed mode.
    pub prompt: bool,
}

impl Insertion {
    /// The defaults of the user settings. The mixed mode always prompts, and its dialog
    /// starts from the last choice, which the caller keeps.
    pub fn from_settings(s: &crate::settings::Settings) -> Self {
        let mode = s.text(DRAW_JUNCTIONS_SETTING);
        let points = mode == DRAW_POINTS;
        Insertion {
            target_variant: 1,
            specify_targets: !points,
            draw_as_point: points,
            prompt: s
                .forced(PROMPT_SETTING)
                .and_then(|v| v.as_bool())
                .unwrap_or_else(|| s.bool(PROMPT_SETTING)),
        }
    }
}

/// A placed connection symbol.
#[derive(Debug, Clone, Copy)]
pub struct ConnectionSymbol<'a>(pub &'a Object);

impl<'a> ConnectionSymbol<'a> {
    pub fn of(o: &'a Object) -> Option<Self> {
        (o.class == CLASS).then_some(Self(o))
    }

    /// Its symbol from the project's copy of the special library.
    pub fn symbol(&self, doc: &Document) -> Option<Rc<Symbol>> {
        let r = crate::component::SymbolRef::of(self.0)?;
        crate::component::symbol(doc, &r.library, r.number)
    }

    pub fn target_variant(&self) -> u16 {
        match self.0.get(TARGET_VARIANT_KEY) {
            Some(Value::Int(n)) => u16::try_from(*n).unwrap_or(1).max(1),
            _ => 1,
        }
    }

    /// Unset is on: a symbol placed without the property tracks its targets.
    pub fn specifies_targets(&self) -> bool {
        !matches!(self.0.get(SPECIFY_TARGETS_KEY), Some(Value::Bool(false)))
    }

    pub fn drawn_as_point(&self) -> bool {
        matches!(self.0.get(DRAW_AS_POINT_KEY), Some(Value::Bool(true)))
    }

    /// Whether it is shown as a dot under the project's display setting (CON-010).
    pub fn shown_as_point(&self, display: Display) -> bool {
        match display {
            Display::Targets => false,
            Display::Points => true,
            Display::AsDrawn => self.drawn_as_point(),
        }
    }

    /// The insertion point: a diagonal's start.
    pub fn insertion_point(&self) -> Option<Point> {
        match self.0.get(GEOMETRY_KEY)?.as_shape()? {
            Shape::Point { at } => Some(*at),
            Shape::Line { a, .. } => Some(*a),
            _ => None,
        }
    }
}

/// What a placed connection symbol is and does on its page.
#[derive(Debug, Clone, PartialEq)]
pub struct Placed {
    pub kind: Kind,
    /// Its connection points in place, in symbol order.
    pub points: Vec<PlacedPoint>,
    /// Per connection point the points it leads to, first target first; empty for a
    /// junction that leaves its targets to the update.
    pub links: Vec<Vec<u16>>,
    pub specify_targets: bool,
}

/// What `o` is and links where it is placed; none for anything but a placed connection
/// symbol whose symbol the project holds.
pub fn placed(doc: &Document, o: &Object) -> Option<Placed> {
    let c = ConnectionSymbol::of(o)?;
    let symbol = c.symbol(doc)?;
    let spec = symbol.connection.as_ref()?;
    let points = match (spec.kind, o.get(GEOMETRY_KEY)?.as_shape()?) {
        // A diagonal's points are its ends, facing as its variant says (CON-011).
        (Kind::Diagonal, Shape::Line { a, b }) => {
            let r = crate::component::SymbolRef::of(o)?;
            let v = symbol
                .variants
                .get(&r.variant)
                .or(symbol.variants.get(&VariantName::A))?;
            vec![
                PlacedPoint {
                    at: *a,
                    direction: v.points.first()?.direction,
                },
                PlacedPoint {
                    at: *b,
                    direction: v.points.get(1)?.direction,
                },
            ]
        }
        (Kind::Diagonal, _) => return None,
        (Kind::Interruption, _) => Vec::new(),
        _ => crate::component::placed_variant(doc, o)?.1.points,
    };
    let specify_targets = !spec.kind.is_junction() || c.specifies_targets();
    let links = if specify_targets {
        let k = usize::from(c.target_variant()) - 1;
        spec.targets.get(k).or(spec.targets.first())?.clone()
    } else {
        Vec::new()
    };
    Some(Placed {
        kind: spec.kind,
        points,
        links,
        specify_targets,
    })
}

/// The changes making T-nodes, double junctions and jumpers specify their targets again
/// where no net definition point says how their net is wired (PRJ-045).
pub fn specify_targets_outside_nets(
    doc: &Document,
    options: &crate::connection::Options,
) -> Vec<Change> {
    let unspecified: Vec<(&Object, Point)> = doc
        .of_class(CLASS)
        .filter(|o| !ConnectionSymbol(o).specifies_targets())
        .filter(|o| placed(doc, o).is_some_and(|p| p.kind.is_junction()))
        .filter_map(|o| Some((o, ConnectionSymbol(o).insertion_point()?)))
        .collect();
    if unspecified.is_empty() {
        return Vec::new();
    }
    let pages = doc
        .of_class(crate::props::class::PAGE)
        .map(|p| p.id)
        .collect();
    let mut all = crate::net::ProjectNets::of(doc);
    let nets: Vec<Vec<crate::connection::End>> = all
        .seeds
        .clone()
        .into_iter()
        .map(|(_, seed)| all.points(doc, seed, options))
        .collect();
    let defined: Vec<_> = crate::connection::derive(doc, &pages, options)
        .into_iter()
        .filter(|w| nets.iter().any(|n| n.contains(&w.source)))
        .collect();
    unspecified
        .into_iter()
        .filter(|(o, at)| {
            !defined.iter().any(|w| {
                o.parent.is_some_and(|p| w.pages.contains(&p))
                    && w.lines
                        .iter()
                        .any(|(a, b)| nearest_on_segment(*a, *b, *at).distance(*at) < 1e-6)
            })
        })
        .map(|(o, _)| Change::set(o.id, SPECIFY_TARGETS_KEY, Value::Bool(true)))
        .collect()
}

/// What kind of connection symbol `o` is.
pub fn kind_of(doc: &Document, o: &Object) -> Option<Kind> {
    ConnectionSymbol::of(o)?
        .symbol(doc)?
        .connection
        .as_ref()
        .map(|c| c.kind)
}

/// The direction a direction arrow drawn as `variant` points in (PRE-042).
pub fn pointing(variant: VariantName) -> Direction {
    match variant {
        VariantName::B => Direction::Up,
        VariantName::C => Direction::Left,
        VariantName::D => Direction::Down,
        _ => Direction::Right,
    }
}

/// Whether `o` is a placed junction of pipings (PRE-050).
pub fn is_piping_junction(o: &Object) -> bool {
    o.class == CLASS
        && crate::component::SymbolRef::of(o).is_some_and(|r| {
            r.library == LIBRARY && matches!(r.number, PIPING_JUNCTION | PIPING_JUNCTION_ANGULAR)
        })
}

/// The break points placed on `page`.
pub fn break_point_objects(doc: &Document, page: ObjectId) -> impl Iterator<Item = &Object> {
    doc.children(page).filter(|o| is_break_point(o))
}

fn is_break_point(o: &Object) -> bool {
    o.class == CLASS
        && crate::component::SymbolRef::of(o)
            .is_some_and(|r| r.library == LIBRARY && r.number == BREAK_POINT)
}

/// Where `o` cuts autoconnect lines, when it is a break point (CON-008).
pub fn break_point(o: &Object) -> Option<Point> {
    ConnectionSymbol(o)
        .insertion_point()
        .filter(|_| is_break_point(o))
}

/// The break points of `page`: where autoconnect lines are cut (CON-008).
pub fn break_points(doc: &Document, page: ObjectId) -> Vec<Point> {
    break_point_objects(doc, page)
        .filter_map(|o| ConnectionSymbol(o).insertion_point())
        .collect()
}

/// What the scene draws for a connection symbol besides the autoconnect lines.
#[derive(Debug, Clone, PartialEq)]
pub enum Mark {
    Line(Shape),
    /// A filled shape: a direction arrow.
    Filled(Shape),
    /// Shown with the invisible elements only: which way a piping junction branches, where a
    /// piping is interrupted.
    Hidden(Shape),
    /// A filled dot: a junction drawn as a point.
    Dot {
        at: Point,
        radius: f64,
    },
}

/// Radius of a junction's dot (mm).
pub const DOT_RADIUS: f64 = 0.5;
/// Length unit of the target marks (mm).
const MARK: f64 = 1.0;

/// The marks of a placed connection symbol under `display` (CON-004…006, CON-010): a dot
/// for a junction shown as a point; otherwise, from each point that leads to several
/// targets, a diagonal from its leg to the leg of every target after the first that lies
/// at a right angle, the n-th target's from n units out, so the order stays readable. A
/// junction without target specification shows a dot too: it has no order to show. A
/// diagonal connection draws its line; angles and break points draw nothing.
pub fn marks(doc: &Document, o: &Object, display: Display) -> Vec<Mark> {
    let Some(p) = placed(doc, o) else {
        return Vec::new();
    };
    match p.kind {
        Kind::Diagonal => {
            return vec![Mark::Line(Shape::Line {
                a: p.points[0].at,
                b: p.points[1].at,
            })];
        }
        // Closed shapes are filled, others lines.
        Kind::DirectionArrow | Kind::PipingJunction => {
            let shapes = crate::component::placed_variant(doc, o)
                .map(|(_, v)| v.shapes)
                .unwrap_or_default();
            return shapes
                .into_iter()
                .map(|s| match (p.kind, &s) {
                    (Kind::PipingJunction, _) => Mark::Hidden(s),
                    (_, Shape::Polyline { closed: true, .. }) => Mark::Filled(s),
                    _ => Mark::Line(s),
                })
                .collect();
        }
        Kind::Interruption => {
            let shape = o.get(GEOMETRY_KEY).and_then(Value::as_shape).cloned();
            return shape.map(Mark::Hidden).into_iter().collect();
        }
        Kind::Gap
        | Kind::Angle
        | Kind::BreakPoint
        | Kind::DefinitionPoint
        | Kind::InterruptionPoint
        | Kind::PotentialPoint
        | Kind::BundlePoint => {
            return Vec::new();
        }
        _ => {}
    }
    let Some(center) = ConnectionSymbol(o).insertion_point() else {
        return Vec::new();
    };
    if ConnectionSymbol(o).shown_as_point(display) || !p.specify_targets {
        return vec![Mark::Dot {
            at: center,
            radius: DOT_RADIUS,
        }];
    }
    let along = |d: Direction, n: f64| {
        let v = d.vector();
        Point::new(center.x + v.x * n * MARK, center.y + v.y * n * MARK)
    };
    let mut out = Vec::new();
    for (k, to) in p.links.iter().enumerate() {
        let from = p.points[k].direction;
        for (n, q) in to.iter().enumerate().skip(1) {
            let d = p.points[usize::from(*q) - 1].direction;
            if d.vector().x * from.vector().x + d.vector().y * from.vector().y == 0.0 {
                out.push(Mark::Line(Shape::Line {
                    a: along(from, n as f64 + 1.0),
                    b: along(d, 1.0),
                }));
            }
        }
    }
    out
}

/// One row of a target variant's description: arriving from `from`, the targets lie in
/// `to`, first first (CON-004…006: the dialogs describe variants this way).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Route {
    pub from: Direction,
    pub to: Vec<Direction>,
}

/// The routes of target variant `k` (1-based) of `symbol` drawn as `variant`: a search
/// arriving from a side comes in through the point facing that side.
pub fn routes(symbol: &Symbol, variant: VariantName, k: u16) -> Vec<Route> {
    let (Some(spec), Some(v)) = (
        symbol.connection.as_ref(),
        symbol
            .variants
            .get(&variant)
            .or(symbol.variants.get(&VariantName::A)),
    ) else {
        return Vec::new();
    };
    let Some(links) = spec.targets.get(usize::from(k.max(1)) - 1) else {
        return Vec::new();
    };
    links
        .iter()
        .enumerate()
        .map(|(p, to)| Route {
            from: v.points[p].direction,
            to: to
                .iter()
                .map(|q| v.points[usize::from(*q) - 1].direction)
                .collect(),
        })
        .collect()
}

/// The project's root, the parent of its libraries.
pub(crate) fn root_of(doc: &Document) -> Option<ObjectId> {
    doc.of_class(crate::props::class::PROJECT)
        .next()
        .map(|o| o.id)
}

/// The changes loading the special library into the project when it is not there yet:
/// projects from before T4.3 get it on their first connection symbol.
pub fn ensure_library(doc: &Document) -> Result<Vec<Change>, String> {
    if crate::project_symbols::libraries(doc)
        .iter()
        .any(|l| l.name == LIBRARY)
    {
        return Ok(Vec::new());
    }
    let root = root_of(doc).ok_or("the project has no root")?;
    Ok(crate::project_symbols::add(doc, root, &library())?.1)
}

/// The changes making sure the project holds symbol `number` of the special library: the
/// library when it is missing, else the symbol when the project's copy predates it (the
/// definition point came with T4.4).
pub fn ensure_symbol(doc: &Document, number: u32) -> Result<Vec<Change>, String> {
    let changes = ensure_library(doc)?;
    if !changes.is_empty() || crate::component::symbol(doc, LIBRARY, number).is_some() {
        return Ok(changes);
    }
    let lib = library();
    let s = lib.symbols.get(&number).ok_or("no such special symbol")?;
    Ok(vec![crate::project_symbols::add_symbol(doc, LIBRARY, s)?])
}

/// The symbol `number` of the special library: the project's copy, else the delivered one.
pub fn symbol(doc: &Document, number: u32) -> Option<Rc<Symbol>> {
    crate::component::symbol(doc, LIBRARY, number)
        .or_else(|| library().symbols.get(&number).cloned().map(Rc::new))
}

/// How a new connection symbol is placed.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placement {
    pub number: u32,
    pub variant: VariantName,
    pub target_variant: u16,
    pub specify_targets: bool,
    pub draw_as_point: bool,
}

fn new_object(page: ObjectId, p: &Placement, shape: Shape, symbol: &Symbol) -> Object {
    let mut o = Object::new(CLASS);
    o.parent = Some(page);
    o.props.insert_raw(
        crate::component::LIBRARY_KEY,
        0,
        Value::Text(LIBRARY.into()),
    );
    o.props.insert_raw(
        crate::component::NUMBER_KEY,
        0,
        Value::Int(i64::from(p.number)),
    );
    o.props.insert_raw(
        crate::component::VARIANT_KEY,
        0,
        Value::Text(p.variant.label().into()),
    );
    o.props.insert_raw(GEOMETRY_KEY, 0, Value::Shape(shape));
    o.props.insert_raw(
        crate::layers::LAYER_KEY,
        0,
        Value::Int(crate::layers::CONNECTIONS),
    );
    if symbol
        .connection
        .as_ref()
        .is_some_and(|s| s.kind.is_junction())
    {
        for (k, v) in junction_props(p) {
            o.props.insert_raw(k, 0, v);
        }
    }
    o
}

fn junction_props(p: &Placement) -> [(&'static str, Value); 3] {
    [
        (TARGET_VARIANT_KEY, Value::Int(i64::from(p.target_variant))),
        (SPECIFY_TARGETS_KEY, Value::Bool(p.specify_targets)),
        (DRAW_AS_POINT_KEY, Value::Bool(p.draw_as_point)),
    ]
}

/// The connection symbol on `page` whose insertion point is `at`: the one drawing over
/// replaces (CON-007).
pub fn at_point(doc: &Document, page: ObjectId, at: Point) -> Option<&Object> {
    doc.children(page)
        .filter_map(ConnectionSymbol::of)
        .find(|c| c.insertion_point().is_some_and(|p| p.distance(at) < 1e-6))
        .map(|c| c.0)
}

/// Place connection symbol `p` on `page` at `at` (CON-007). Drawing over the insertion
/// point of another connection symbol exchanges it: it keeps its object and format and
/// takes the new symbol, variant and target choice. The special library is loaded first
/// when the project lacks it. Returns the placed (or exchanged) object's id.
pub fn place(
    doc: &Document,
    page: ObjectId,
    p: &Placement,
    at: Point,
) -> Result<(ObjectId, Vec<Change>), String> {
    let symbol = symbol(doc, p.number).ok_or("no such connection symbol")?;
    let spec = symbol
        .connection
        .as_ref()
        .ok_or("not a connection symbol")?;
    if spec.kind == Kind::Diagonal {
        return Err("A diagonal connection is placed by its two ends".into());
    }
    if !symbol.variants.contains_key(&p.variant) {
        return Err(format!(
            "{} has no variant {}",
            symbol.description,
            p.variant.label()
        ));
    }
    // CON-007: an interruption point is not replaced by a connection symbol.
    if doc.children(page).any(|o| {
        crate::interruption::is(o)
            && crate::component::insertion_point(o).is_some_and(|q| q.distance(at) < 1e-6)
    }) {
        return Err("An interruption point is not replaced by a connection symbol".into());
    }
    let mut changes = ensure_symbol(doc, p.number)?;
    if let Some(old) = at_point(doc, page, at) {
        changes.extend(exchange(old, p, &symbol));
        return Ok((old.id, changes));
    }
    let o = new_object(page, p, Shape::Point { at }, &symbol);
    let id = o.id;
    changes.push(Change::Insert(o));
    Ok((id, changes))
}

/// The changes making `old` the connection symbol `p` in place.
fn exchange(old: &Object, p: &Placement, symbol: &Symbol) -> Vec<Change> {
    let mut changes = vec![
        Change::set(
            old.id,
            crate::component::NUMBER_KEY,
            Value::Int(i64::from(p.number)),
        ),
        Change::set(
            old.id,
            crate::component::VARIANT_KEY,
            Value::Text(p.variant.label().into()),
        ),
    ];
    if symbol
        .connection
        .as_ref()
        .is_some_and(|s| s.kind.is_junction())
    {
        changes.extend(junction_props(p).map(|(k, v)| Change::set(old.id, k, v)));
    } else {
        changes.extend(
            [TARGET_VARIANT_KEY, SPECIFY_TARGETS_KEY, DRAW_AS_POINT_KEY]
                .into_iter()
                .filter(|k| old.get(k).is_some())
                .map(|k| Change::SetProp {
                    id: old.id,
                    key: k.into(),
                    slot: 0,
                    value: None,
                }),
        );
    }
    changes
        .into_iter()
        .filter(|c| match c {
            Change::SetProp { key, value, .. } => old.get(key) != value.as_ref(),
            _ => true,
        })
        .collect()
}

/// The changes giving placed connection symbol `o` another variant and target choice: the
/// variant list on double-click (CON-007).
pub fn change(doc: &Document, o: &Object, p: &Placement) -> Result<Vec<Change>, String> {
    let symbol = symbol(doc, p.number).ok_or("no such connection symbol")?;
    if !symbol.variants.contains_key(&p.variant) {
        return Err(format!(
            "{} has no variant {}",
            symbol.description,
            p.variant.label()
        ));
    }
    Ok(exchange(o, p, &symbol))
}

/// Place a diagonal connection from `a` to `b` with its points facing as `variant` of the
/// diagonal symbol says (CON-011).
pub fn place_diagonal(
    doc: &Document,
    page: ObjectId,
    variant: VariantName,
    a: Point,
    b: Point,
) -> Result<(ObjectId, Vec<Change>), String> {
    if a.distance(b) < 1e-6 {
        return Err("A diagonal connection needs two different points".into());
    }
    let symbol = symbol(doc, DIAGONAL).ok_or("no diagonal connection symbol")?;
    let p = Placement {
        number: DIAGONAL,
        variant,
        target_variant: 1,
        specify_targets: true,
        draw_as_point: false,
    };
    let mut changes = ensure_library(doc)?;
    let o = new_object(page, &p, Shape::Line { a, b }, &symbol);
    let id = o.id;
    changes.push(Change::Insert(o));
    Ok((id, changes))
}

/// The interruption of a piping from `a` to `b` (PRE-051).
pub fn place_interruption(
    doc: &Document,
    page: ObjectId,
    a: Point,
    b: Point,
) -> Result<(ObjectId, Vec<Change>), String> {
    if a.distance(b) < 1e-6 {
        return Err("Click two points of one line".into());
    }
    let symbol = symbol(doc, PIPING_INTERRUPTION).ok_or("no such connection symbol")?;
    let p = Placement {
        number: PIPING_INTERRUPTION,
        variant: VariantName::A,
        target_variant: 1,
        specify_targets: true,
        draw_as_point: false,
    };
    let mut changes = ensure_symbol(doc, PIPING_INTERRUPTION)?;
    let o = new_object(page, &p, Shape::Line { a, b }, &symbol);
    let id = o.id;
    changes.push(Change::Insert(o));
    Ok((id, changes))
}

/// The point of segment `a`–`b` nearest `p`.
pub fn nearest_on_segment(a: Point, b: Point, p: Point) -> Point {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let len2 = dx * dx + dy * dy;
    if len2 == 0.0 {
        return a;
    }
    let t = (((p.x - a.x) * dx + (p.y - a.y) * dy) / len2).clamp(0.0, 1.0);
    Point::new(a.x + t * dx, a.y + t * dy)
}

/// Interrupt the autoconnect line of `page` nearest `at` within `capture` mm (CON-008): a
/// break point on it, at the point of the line nearest the click. None when no line is
/// that close.
pub fn interrupt(
    doc: &Document,
    page: ObjectId,
    at: Point,
    capture: f64,
) -> Result<Option<(ObjectId, Vec<Change>)>, String> {
    let nearest = crate::connection::page_lines(doc, page)
        .into_iter()
        .map(|(a, b)| nearest_on_segment(a, b, at))
        .min_by(|p, q| p.distance(at).total_cmp(&q.distance(at)))
        .filter(|p| p.distance(at) <= capture);
    let Some(on) = nearest else {
        return Ok(None);
    };
    let p = Placement {
        number: BREAK_POINT,
        variant: VariantName::A,
        target_variant: 1,
        specify_targets: true,
        draw_as_point: false,
    };
    place(doc, page, &p, on).map(Some)
}

// --- The delivered library -------------------------------------------------------------

fn at_origin(directions: &[Direction]) -> Vec<PlacedPoint> {
    directions
        .iter()
        .map(|d| PlacedPoint {
            at: Point::new(0.0, 0.0),
            direction: *d,
        })
        .collect()
}

fn connection_symbol(
    number: u32,
    name: &str,
    description: &str,
    spec: Spec,
    points: &[Direction],
    turns: bool,
) -> Symbol {
    let mut s = Symbol {
        number,
        name: name.into(),
        description: description.into(),
        function: None,
        point_descriptions: vec![String::new(); points.len()],
        default_variant: None,
        prevent_placement: false,
        logic: Vec::new(),
        arrangements: Vec::new(),
        default_arrangements: Default::default(),
        block_formats: Vec::new(),
        connection: Some(spec),
        pct_type: None,
        topology: None,
        variants: [(
            VariantName::A,
            Variant {
                points: at_origin(points),
                ..Variant::default()
            },
        )]
        .into_iter()
        .collect(),
    };
    if turns {
        turn(&mut s);
    }
    s
}

/// B–D turn A by 90°, 180°, 270°; E–H do the same mirrored, so that turning and flipping
/// placed symbols keeps their course (GED-014).
fn turn(s: &mut Symbol) {
    use VariantName::*;
    for (target, angle, flip) in [
        (B, 90.0, false),
        (C, 180.0, false),
        (D, 270.0, false),
        (E, 0.0, true),
        (F, 90.0, true),
        (G, 180.0, true),
        (H, 270.0, true),
    ] {
        s.derive_variant(A, target, angle, flip, (false, false))
            .expect("a new variant of a valid symbol");
    }
}

/// The delivered special library (CON-002): read-only, loaded into every new project.
///
/// * Angle (1): points right and up (variant A └), one link.
/// * T-node (2): points up, down, right (variant A ├, the stem right). Target variants 1
///   and 2 enter along the through line, from above or below, and find the straight
///   continuation first and the stem second (CON-003); 3 and 4 enter from the stem and
///   find the upper or the lower branch first (CON-004's example is variant 3).
/// * Double junction (3): points up, down, left, right. Vertical 1 and 2 join up and down
///   straight; the diagonals lead to the right (up) and left (down), or the other way;
///   Horizontal 1 and 2 likewise with left and right (CON-005's example is Vertical 2).
/// * Jumper (4): points up, down, left, right; the target variants Below, Right, Above and
///   Left name the common point; from it the first target lies opposite, the second and
///   third at right angles, turning alike (CON-006's example is Above).
/// * Break point (5): no points (CON-008).
/// * Diagonal connection (6): two points at the ends of its line; variants A–D face its
///   start up, left, down, right and its end the other way (CON-011).
/// * Partial routing paths (18 up, 19 down): functions drawn as an arrow (CAB-047).
/// * Connection definition point (7): no points, a small diamond on the line; variant A
///   for vertical lines shows its designation, colour and cross-section to the right,
///   variant B for horizontal ones above (CON-026, CON-044).
pub fn library() -> SymbolLibrary {
    use Direction::*;
    let mut lib = SymbolLibrary::new(
        LIBRARY,
        "Special symbols: connection symbols (read-only, delivered)",
    );
    lib.info.read_only = true;
    let spec = |kind, targets| Spec { kind, targets };
    let mut add = |s: Symbol| lib.insert(s).expect("special symbols are valid");
    add(connection_symbol(
        ANGLE,
        "Angle",
        "Angle",
        spec(Kind::Angle, vec![vec![vec![2], vec![1]]]),
        &[Right, Up],
        true,
    ));
    add(connection_symbol(
        T_NODE,
        "T-node",
        "T-node",
        spec(
            Kind::TNode,
            vec![
                vec![vec![2, 3], vec![1], vec![1]],
                vec![vec![2], vec![1, 3], vec![2]],
                vec![vec![3], vec![3], vec![1, 2]],
                vec![vec![3], vec![3], vec![2, 1]],
            ],
        ),
        &[Up, Down, Right],
        true,
    ));
    add(connection_symbol(
        DOUBLE_JUNCTION,
        "Double junction",
        "Double junction",
        spec(
            Kind::DoubleJunction,
            vec![
                // Vertical 1, Vertical 2, Horizontal 1, Horizontal 2.
                vec![vec![2, 4], vec![1, 3], vec![2], vec![1]],
                vec![vec![2, 3], vec![1, 4], vec![1], vec![2]],
                vec![vec![3], vec![4], vec![4, 1], vec![3, 2]],
                vec![vec![4], vec![3], vec![4, 2], vec![3, 1]],
            ],
        ),
        &[Up, Down, Left, Right],
        false,
    ));
    add(connection_symbol(
        JUMPER,
        "Jumper",
        "Jumper",
        spec(
            Kind::Jumper,
            vec![
                // Below, Right, Above, Left.
                vec![vec![2], vec![1, 4, 3], vec![2], vec![2]],
                vec![vec![4], vec![4], vec![4], vec![3, 1, 2]],
                vec![vec![2, 3, 4], vec![1], vec![1], vec![1]],
                vec![vec![3], vec![3], vec![4, 2, 1], vec![3]],
            ],
        ),
        &[Up, Down, Left, Right],
        false,
    ));
    add(connection_symbol(
        BREAK_POINT,
        "Break point",
        "Break point",
        spec(Kind::BreakPoint, Vec::new()),
        &[],
        false,
    ));
    let mut diagonal = connection_symbol(
        DIAGONAL,
        "Diagonal connection",
        "Diagonal connection",
        spec(Kind::Diagonal, vec![vec![vec![2], vec![1]]]),
        &[Up, Down],
        false,
    );
    for (v, a, b) in [
        (VariantName::B, Left, Right),
        (VariantName::C, Down, Up),
        (VariantName::D, Right, Left),
    ] {
        diagonal.variants.insert(
            v,
            Variant {
                points: at_origin(&[a, b]),
                ..Variant::default()
            },
        );
    }
    add(diagonal);
    add(definition_point_symbol());
    add(interruption_point_symbol());
    add(potential_point_symbol(POTENTIAL_DEFINITION_POINT));
    add(potential_point_symbol(POTENTIAL_CONNECTION_POINT));
    for number in crate::bundle::SYMBOLS {
        add(bundle_point_symbol(number));
    }
    add(net_definition_point_symbol());
    add(piping_definition_point_symbol());
    add(interruption_point_through_symbol());
    for (number, name, shapes) in [
        (
            DIRECTION_ARROW,
            "Direction arrow",
            vec![outline(&[(-1.5, 0.9), (1.5, 0.0), (-1.5, -0.9)], true)],
        ),
        (
            DIRECTION_ARROW_OPEN,
            "Direction arrow, open",
            vec![outline(&[(-1.2, 1.2), (0.8, 0.0), (-1.2, -1.2)], false)],
        ),
        (
            DIRECTION_ARROW_EMPTY,
            "Direction arrow without graphic",
            Vec::new(),
        ),
    ] {
        add(marked(number, name, Kind::DirectionArrow, shapes, true));
    }
    let mut gap = marked(GAP, "Gap", Kind::Gap, Vec::new(), false);
    for v in [VariantName::B, VariantName::C] {
        gap.variants.insert(v, Variant::default());
    }
    add(gap);
    add(marked(
        PIPING_INTERRUPTION,
        "Piping interruption",
        Kind::Interruption,
        Vec::new(),
        false,
    ));
    for (number, name, points) in [
        (PIPING_JUNCTION, "Piping junction", [Up, Down, Right]),
        (
            PIPING_JUNCTION_ANGULAR,
            "Piping junction (angular)",
            [Up, Right, Down],
        ),
    ] {
        let mut s = connection_symbol(
            number,
            name,
            name,
            spec(
                Kind::PipingJunction,
                vec![vec![vec![2], vec![1], Vec::new()]],
            ),
            &points,
            false,
        );
        // An arrow into the branch, seen with the invisible elements.
        let d = points[PIPING_BRANCH_POINT - 1].vector();
        let at = |along: f64, across: f64| (d.x * along - d.y * across, d.y * along + d.x * across);
        if let Some(v) = s.variants.get_mut(&VariantName::A) {
            v.shapes = vec![
                outline(&[at(0.0, 0.0), at(3.0, 0.0)], false),
                outline(&[at(1.8, 0.8), at(3.0, 0.0), at(1.8, -0.8)], false),
            ];
        }
        turn(&mut s);
        add(s);
    }
    add(crate::symbol_starter::topology::partial_path(true, 1));
    add(crate::symbol_starter::topology::partial_path(false, 1));
    let names = [
        ("Safety", "Relevant to safety"),
        ("GMP", "Relevant to GMP"),
        ("Quality", "Relevant to quality"),
    ];
    for (kind, (number, names)) in RELEVANCE_MARKERS.into_iter().zip(names).enumerate() {
        let (name, description) = names;
        const SIDE: f64 = 4.0;
        let corner = Point::new(-SIDE / 2.0, SIDE / 2.0);
        let shape = crate::pct::marker_shape(kind, corner, SIDE);
        let mut s = marked(number, name, Kind::DirectionArrow, vec![shape], false);
        s.description = description.into();
        s.connection = None;
        s.prevent_placement = true;
        add(s);
    }
    lib
}

/// A polyline through `points`, closed or open.
fn outline(points: &[(f64, f64)], closed: bool) -> Shape {
    Shape::Polyline {
        points: points.iter().map(|(x, y)| Point::new(*x, *y)).collect(),
        closed,
        bulges: Vec::new(),
    }
}

/// A symbol without connection points that lies on a line, `turns` in four directions.
fn marked(number: u32, name: &str, kind: Kind, shapes: Vec<Shape>, turns: bool) -> Symbol {
    let spec = Spec {
        kind,
        targets: Vec::new(),
    };
    let mut s = connection_symbol(number, name, name, spec, &[], false);
    if let Some(v) = s.variants.get_mut(&VariantName::A) {
        v.shapes = shapes;
    }
    if turns {
        turn(&mut s);
    }
    s
}

/// The piping definition point's symbol (PRE-046, ADR-0114): a small diamond on the line, its
/// piping name beside it; variant A for vertical lines, B for horizontal ones.
fn piping_definition_point_symbol() -> Symbol {
    let mut s = net_definition_point_symbol();
    s.number = PIPING_DEFINITION_POINT;
    s.name = "Piping definition point".into();
    s.description = "Piping definition point".into();
    let d = 0.8;
    let diamond = Shape::Polyline {
        points: vec![
            Point::new(0.0, d),
            Point::new(d, 0.0),
            Point::new(0.0, -d),
            Point::new(-d, 0.0),
        ],
        closed: true,
        bulges: Vec::new(),
    };
    for v in s.variants.values_mut() {
        v.shapes = vec![diamond.clone()];
        for t in &mut v.texts {
            t.property = crate::piping::NAME_KEY.into();
        }
    }
    s
}

/// The net definition point's symbol (CON-047, ADR-0112): a small square on the line, its
/// net name beside it; variant A for vertical lines, B for horizontal ones.
fn net_definition_point_symbol() -> Symbol {
    use crate::format::Choice;
    use crate::symbol::Placeholder;
    use crate::text::Alignment;
    let mut s = connection_symbol(
        NET_DEFINITION_POINT,
        "Net definition point",
        "Net definition point",
        Spec {
            kind: Kind::PotentialPoint,
            targets: Vec::new(),
        },
        &[],
        false,
    );
    let d = 0.6;
    let square = Shape::Rectangle {
        corner: Point::new(-d, -d),
        width: 2.0 * d,
        height: 2.0 * d,
        angle: 0.0,
    };
    let text = |at: Point, align: Alignment| Placeholder {
        rotated: None,
        property: crate::net::NAME_KEY.into(),
        slot: 0,
        at,
        align: align.code(),
        angle: 0.0,
    };
    let a = Variant {
        shapes: vec![square.clone()],
        texts: vec![text(Point::new(1.5, 0.0), Alignment::MiddleLeft)],
        ..Variant::default()
    };
    let b = Variant {
        shapes: vec![square],
        texts: vec![text(Point::new(0.0, 1.5), Alignment::LowerCentre)],
        ..Variant::default()
    };
    s.variants = [(VariantName::A, a), (VariantName::B, b)]
        .into_iter()
        .collect();
    s
}

/// A bundle connection point's symbol (FLU-007, ADR-0107): its points at the insertion
/// point, a short thin stroke towards each thin point and a thick one towards each thick
/// point, its designation beside it. Variants B–D turn A, E–H mirror those: with thin and
/// thick sides, an entry corner and an exit corner are mirror images.
fn bundle_point_symbol(number: u32) -> Symbol {
    use crate::bundle;
    use crate::format::Choice;
    use crate::symbol::Placeholder;
    use crate::text::Alignment;
    use Direction::*;
    let (name, points): (&str, &[Direction]) = match number {
        bundle::STRAIGHT => ("Bundle connection point, straight", &[Left, Right]),
        bundle::ANGLE => ("Bundle connection point, angle", &[Up, Right]),
        bundle::T_NODE => ("Bundle connection point, T-node", &[Right, Up, Down]),
        bundle::DOUBLE_JUNCTION => (
            "Bundle connection point, double junction",
            &[Up, Down, Left, Right],
        ),
        _ => (
            "Bundle connection point, distributor T-node",
            &[Up, Down, Right],
        ),
    };
    let mut s = connection_symbol(
        number,
        name,
        name,
        Spec {
            kind: Kind::BundlePoint,
            targets: vec![vec![Vec::new(); points.len()]],
        },
        points,
        false,
    );
    let a = s.variants.get_mut(&VariantName::A).expect("variant A");
    // A stroke 1.5 mm towards each point, the thick ones doubled, so the change of
    // thickness shows at the symbol.
    for (k, d) in points.iter().enumerate() {
        let v = d.vector();
        let end = Point::new(v.x * 1.5, v.y * 1.5);
        a.shapes.push(Shape::Line {
            a: Point::new(0.0, 0.0),
            b: end,
        });
        if !bundle::is_thin(number, k + 1) {
            let n = Point::new(-v.y * 0.3, v.x * 0.3);
            a.shapes.push(Shape::Line {
                a: n,
                b: Point::new(end.x + n.x, end.y + n.y),
            });
        }
    }
    a.texts = vec![Placeholder {
        rotated: None,
        property: bundle::DESIGNATION_KEY.into(),
        slot: 0,
        at: Point::new(1.0, 1.0),
        align: Alignment::LowerLeft.code(),
        angle: 0.0,
    }];
    use VariantName::*;
    for (target, angle, flip) in [
        (B, 90.0, false),
        (C, 180.0, false),
        (D, 270.0, false),
        (E, 0.0, true),
        (F, 90.0, true),
        (G, 180.0, true),
        (H, 270.0, true),
    ] {
        s.derive_variant(A, target, angle, flip, (false, false))
            .expect("a new variant of a valid symbol");
    }
    s
}

/// The potential definition point (9: on a line, a small circle; A beside vertical lines,
/// B above horizontal ones) and the potential connection point (10: one point facing the
/// line that ends there, a filled bar; A–D turn it). Both show the potential's name, the
/// definition point its signal too (CON-048).
fn potential_point_symbol(number: u32) -> Symbol {
    use crate::format::Choice;
    use crate::symbol::Placeholder;
    use crate::text::Alignment;
    let connection_point = number == POTENTIAL_CONNECTION_POINT;
    let (name, points): (&str, &[Direction]) = if connection_point {
        ("Potential connection point", &[Direction::Up])
    } else {
        ("Potential definition point", &[])
    };
    let mut s = connection_symbol(
        number,
        name,
        name,
        Spec {
            kind: Kind::PotentialPoint,
            targets: if connection_point {
                vec![vec![Vec::new()]]
            } else {
                Vec::new()
            },
        },
        points,
        false,
    );
    let text = |key: &str, at: Point, align: Alignment| Placeholder {
        rotated: None,
        property: key.into(),
        slot: 0,
        at,
        align: align.code(),
        angle: 0.0,
    };
    let name_key = crate::potential::NAME_KEY;
    let signal_key = crate::potential::SIGNAL_KEY;
    if connection_point {
        let a = s.variants.get_mut(&VariantName::A).expect("variant A");
        a.shapes = vec![Shape::Line {
            a: Point::new(-1.5, 0.0),
            b: Point::new(1.5, 0.0),
        }];
        a.texts = vec![text(
            name_key,
            Point::new(0.0, -1.0),
            Alignment::UpperCentre,
        )];
        use VariantName::*;
        for (target, angle) in [(B, 90.0), (C, 180.0), (D, 270.0)] {
            s.derive_variant(A, target, angle, false, (false, false))
                .expect("a new variant of a valid symbol");
        }
    } else {
        let circle = Shape::Circle {
            center: Point::new(0.0, 0.0),
            radius: 0.6,
        };
        let a = Variant {
            shapes: vec![circle.clone()],
            texts: vec![
                text(name_key, Point::new(1.5, 2.0), Alignment::MiddleLeft),
                text(signal_key, Point::new(1.5, -2.0), Alignment::MiddleLeft),
            ],
            ..Variant::default()
        };
        let b = Variant {
            shapes: vec![circle],
            texts: vec![
                text(name_key, Point::new(0.0, 5.0), Alignment::LowerCentre),
                text(signal_key, Point::new(0.0, 1.5), Alignment::LowerCentre),
            ],
            ..Variant::default()
        };
        s.variants = [(VariantName::A, a), (VariantName::B, b)]
            .into_iter()
            .collect();
    }
    s
}

/// The interruption point's symbol (CON-016): one connection point at the insertion point
/// facing the line that ends there, and an arrowhead pointing on; its DT beside it, the
/// cross-reference below. Variants A–D turn it (A: the line comes from above).
fn interruption_point_symbol() -> Symbol {
    use crate::format::Choice;
    use crate::symbol::Placeholder;
    use crate::text::Alignment;
    let mut s = connection_symbol(
        INTERRUPTION_POINT,
        "Interruption point",
        "Interruption point",
        Spec {
            kind: Kind::InterruptionPoint,
            targets: vec![vec![Vec::new()]],
        },
        &[Direction::Up],
        false,
    );
    let a = s.variants.get_mut(&VariantName::A).expect("variant A");
    a.shapes = vec![Shape::Polyline {
        points: vec![
            Point::new(-1.2, 0.0),
            Point::new(0.0, -2.0),
            Point::new(1.2, 0.0),
        ],
        closed: false,
        bulges: Vec::new(),
    }];
    a.texts = vec![
        Placeholder {
            rotated: None,
            property: crate::symbol_starter::DT_KEY.into(),
            slot: 0,
            at: Point::new(2.0, -1.0),
            align: Alignment::MiddleLeft.code(),
            angle: 0.0,
        },
        Placeholder {
            rotated: None,
            property: crate::xref::KEY.into(),
            slot: 0,
            // A row of references grows over the DT beside the arrowhead: far enough down to
            // stay clear of it, also above an arrow pointing up, where the row stands on
            // its baseline.
            at: Point::new(0.0, -4.0),
            align: Alignment::UpperCentre.code(),
            angle: 0.0,
        },
    ];
    use VariantName::*;
    for (target, angle) in [(B, 90.0), (C, 180.0), (D, 270.0)] {
        s.derive_variant(A, target, angle, false, (false, false))
            .expect("a new variant of a valid symbol");
    }
    s
}

/// The interruption point drawn as a flag in the line (CON-038): a connection point at either
/// end, the first where the line comes from; its DT and cross-reference beside it.
fn interruption_point_through_symbol() -> Symbol {
    use crate::format::Choice;
    use crate::symbol::Placeholder;
    use crate::text::Alignment;
    const LENGTH: f64 = 8.0;
    let mut s = connection_symbol(
        INTERRUPTION_POINT_THROUGH,
        "Interruption point, two connection points",
        "Interruption point, two connection points",
        Spec {
            kind: Kind::InterruptionPoint,
            targets: vec![vec![Vec::new(), Vec::new()]],
        },
        &[Direction::Up, Direction::Down],
        false,
    );
    let a = s.variants.get_mut(&VariantName::A).expect("variant A");
    a.points[1].at = Point::new(0.0, -LENGTH);
    a.shapes = vec![Shape::Polyline {
        points: vec![
            Point::new(-1.5, 0.0),
            Point::new(1.5, 0.0),
            Point::new(1.5, 2.0 - LENGTH),
            Point::new(0.0, -LENGTH),
            Point::new(-1.5, 2.0 - LENGTH),
        ],
        closed: true,
        bulges: Vec::new(),
    }];
    let text = |property: &str, y: f64| Placeholder {
        rotated: None,
        property: property.into(),
        slot: 0,
        at: Point::new(2.5, y),
        align: Alignment::MiddleLeft.code(),
        angle: 0.0,
    };
    a.texts = vec![
        text(crate::symbol_starter::DT_KEY, -2.0),
        text(crate::xref::KEY, -5.5),
    ];
    use VariantName::*;
    for (target, angle) in [(B, 90.0), (C, 180.0), (D, 270.0)] {
        s.derive_variant(A, target, angle, false, (false, false))
            .expect("a new variant of a valid symbol");
    }
    // Along a horizontal flag two upright texts side by side would run into each other: the
    // DT goes above its middle, the cross-reference below.
    for (name, x) in [(B, LENGTH / 2.0), (D, -LENGTH / 2.0)] {
        let texts = &mut s.variants.get_mut(&name).expect("a derived variant").texts;
        for (t, y, align) in [
            (0, 2.5, Alignment::BasisCentre),
            (1, -2.5, Alignment::UpperCentre),
        ] {
            texts[t].at = Point::new(x, y);
            texts[t].align = align.code();
        }
    }
    s
}

/// The connection definition point's symbol (CON-011, CON-026).
fn definition_point_symbol() -> Symbol {
    use crate::connection_data as cd;
    use crate::symbol::Placeholder;
    use crate::text::Alignment;
    let mut s = connection_symbol(
        DEFINITION_POINT,
        "Connection definition point",
        "Connection definition point",
        Spec {
            kind: Kind::DefinitionPoint,
            targets: Vec::new(),
        },
        &[],
        false,
    );
    let d = 0.6;
    let diamond = Shape::Polyline {
        points: vec![
            Point::new(0.0, d),
            Point::new(d, 0.0),
            Point::new(0.0, -d),
            Point::new(-d, 0.0),
        ],
        closed: true,
        bulges: Vec::new(),
    };
    let keys = [
        cd::DESIGNATION_KEY,
        cd::COLOR_KEY,
        cd::CROSS_SECTION_WITH_UNIT_KEY,
    ];
    let text = |k: usize, at: Point, align: Alignment| Placeholder {
        rotated: None,
        property: keys[k].into(),
        slot: 0,
        at,
        align: align.code(),
        angle: 0.0,
    };
    use crate::format::Choice;
    // A: on a vertical line, the texts to its right, one below the other.
    let a = Variant {
        shapes: vec![diamond.clone()],
        texts: (0..3)
            .map(|k| {
                text(
                    k,
                    Point::new(1.5, 3.5 - 3.5 * k as f64),
                    Alignment::MiddleLeft,
                )
            })
            .collect(),
        ..Variant::default()
    };
    // B: on a horizontal line, the texts above it, the designation on top.
    let b = Variant {
        shapes: vec![diamond],
        texts: (0..3)
            .map(|k| {
                text(
                    k,
                    Point::new(0.0, 8.0 - 3.5 * k as f64),
                    Alignment::LowerCentre,
                )
            })
            .collect(),
        ..Variant::default()
    };
    s.variants = [(VariantName::A, a), (VariantName::B, b)]
        .into_iter()
        .collect();
    s
}

/// The names of the target variants of `kind` in its dialog (CON-004…006).
pub fn target_variant_names(kind: Kind) -> &'static [&'static str] {
    match kind {
        Kind::TNode => &["Variant 1", "Variant 2", "Variant 3", "Variant 4"],
        Kind::DoubleJunction => &["Vertical 1", "Vertical 2", "Horizontal 1", "Horizontal 2"],
        Kind::Jumper => &["Below", "Right", "Above", "Left"],
        _ => &[],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_placed_texts_of_a_special_symbol_keep_clear_of_each_other() {
        // CON-016, CON-038: names and references grow with their content; in no direction may
        // one run into the other. Judged by the capitals, which a line of text surrounds
        // with its spacing.
        use crate::format::Choice;
        use crate::text::{Alignment, LINE_PITCH, TextLook};
        let mut close = Vec::new();
        for (number, s) in &library().symbols {
            for (variant, v) in &s.variants {
                let inks: Vec<_> = v
                    .texts
                    .iter()
                    .map(|t| {
                        let size = 2.5;
                        let ink = TextLook {
                            lines: vec!["-2-D/2 -3-D/2".into()],
                            at: t.at,
                            size,
                            font: 1,
                            bold: false,
                            italic: false,
                            underline: false,
                            alignment: Alignment::from_code(t.align),
                            angle: t.angle,
                            row_spacing: 1.0,
                            text_box: crate::layers::TextBox::from_code(0),
                            align_box: None,
                        }
                        .bounds();
                        let spacing = size * (LINE_PITCH - 1.0) / 2.0;
                        (
                            ink.min.y + spacing,
                            ink.max.y - spacing,
                            ink.min.x,
                            ink.max.x,
                        )
                    })
                    .collect();
                for (i, a) in inks.iter().enumerate() {
                    for b in &inks[i + 1..] {
                        let beside = a.3 <= b.2 || b.3 <= a.2;
                        let apart = (a.0 - b.1).max(b.0 - a.1);
                        if !beside && apart < 0.9 {
                            close.push(format!("{number} {variant:?}: {apart:.2} mm"));
                        }
                    }
                }
            }
        }
        assert_eq!(close, Vec::<String>::new());
    }

    #[test]
    fn the_special_library_holds_every_kind_with_valid_tracking() {
        // CON-002: graphical symbols, no function definitions; tracking as a property.
        let lib = library();
        assert!(lib.info.read_only);
        let kinds: Vec<Kind> = lib
            .symbols
            .values()
            // CAB-047: beside them the two symbols of partial routing paths, functions.
            // PRE-007: and the markers, graphics for forms only.
            .filter(|s| s.topology.is_none() && !s.prevent_placement)
            .map(|s| s.connection.as_ref().unwrap().kind)
            .collect();
        assert_eq!(
            kinds,
            [
                Kind::Angle,
                Kind::TNode,
                Kind::DoubleJunction,
                Kind::Jumper,
                Kind::BreakPoint,
                Kind::Diagonal,
                Kind::DefinitionPoint,
                Kind::InterruptionPoint,
                Kind::PotentialPoint,
                Kind::PotentialPoint,
                Kind::BundlePoint,
                Kind::BundlePoint,
                Kind::BundlePoint,
                Kind::BundlePoint,
                Kind::BundlePoint,
                // ADR-0112, ADR-0114: net and piping definition points.
                Kind::PotentialPoint,
                Kind::PotentialPoint,
                // ADR-0253.
                Kind::InterruptionPoint,
                // PRE-042, PRE-050, PRE-051.
                Kind::DirectionArrow,
                Kind::DirectionArrow,
                Kind::DirectionArrow,
                Kind::Gap,
                Kind::Interruption,
                Kind::PipingJunction,
                Kind::PipingJunction
            ]
        );
        for s in lib.symbols.values() {
            assert_eq!(s.function.is_none(), s.topology.is_none(), "{}", s.name);
            s.validate().unwrap();
            let back = Symbol::from_toml(&s.to_toml()).unwrap();
            assert_eq!(&back, s, "{} round trips", s.name);
        }
    }

    #[test]
    fn tracking_must_link_both_ways() {
        let bad = Spec {
            kind: Kind::TNode,
            targets: vec![vec![vec![2, 3], vec![1], vec![]]],
        };
        assert!(bad.validate(3).is_err());
        let short = Spec {
            kind: Kind::TNode,
            targets: vec![vec![vec![2], vec![1]]],
        };
        assert!(short.validate(3).is_err());
    }

    fn route(from: Direction, to: &[Direction]) -> Route {
        Route {
            from,
            to: to.to_vec(),
        }
    }

    #[test]
    fn t_node_right_variant_3_routes_as_the_spec_says() {
        // CON-004 example: from above or below the target is on the right; from the right
        // the first target is above, the second below.
        use Direction::*;
        let lib = library();
        let t = &lib.symbols[&T_NODE];
        assert_eq!(
            routes(t, VariantName::A, 3),
            [
                route(Up, &[Right]),
                route(Down, &[Right]),
                route(Right, &[Up, Down])
            ]
        );
        // Variant 1, entering from above: straight on first, then the stem (CON-003).
        assert_eq!(routes(t, VariantName::A, 1)[0], route(Up, &[Down, Right]));
        // Turned a quarter (B, the stem up), the routes turn along.
        assert_eq!(routes(t, VariantName::B, 3)[2], route(Up, &[Left, Right]));
    }

    #[test]
    fn double_junction_vertical_2_and_jumper_above_route_as_the_spec_says() {
        // CON-005 example, CON-006 example.
        use Direction::*;
        let lib = library();
        let dj = routes(&lib.symbols[&DOUBLE_JUNCTION], VariantName::A, 2);
        assert_eq!(dj[0], route(Up, &[Down, Left]));
        assert_eq!(dj[3], route(Right, &[Down]));
        assert_eq!(dj[1], route(Down, &[Up, Right]));
        assert_eq!(dj[2], route(Left, &[Up]));
        let j = routes(&lib.symbols[&JUMPER], VariantName::A, 3);
        assert_eq!(j[0], route(Up, &[Down, Left, Right]));
        for r in &j[1..] {
            assert_eq!(r.to, [Up]);
        }
    }

    #[test]
    fn user_settings_decide_the_defaults_and_the_prompt() {
        // CON-009 acceptance: mode (c) always prompts.
        let mut s = crate::settings::Settings::new(crate::settings::SettingsRegistry::standard());
        let ins = Insertion::from_settings(&s);
        assert!(ins.specify_targets && !ins.draw_as_point && !ins.prompt);
        s.set(DRAW_JUNCTIONS_SETTING, Value::Text(DRAW_POINTS.into()))
            .unwrap();
        let ins = Insertion::from_settings(&s);
        assert!(!ins.specify_targets && ins.draw_as_point && !ins.prompt);
        s.set(DRAW_JUNCTIONS_SETTING, Value::Text(DRAW_EITHER.into()))
            .unwrap();
        assert!(Insertion::from_settings(&s).prompt);
        // The settings show the prompt locked on (the dialog's check box).
        assert_eq!(s.forced(PROMPT_SETTING), Some(Value::Bool(true)));
        s.set(DRAW_JUNCTIONS_SETTING, Value::Text(DRAW_TARGETS.into()))
            .unwrap();
        assert_eq!(s.forced(PROMPT_SETTING), None);
    }
}
