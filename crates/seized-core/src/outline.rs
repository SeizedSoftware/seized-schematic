//! Outlines (T8.22, ADR-0125; spec MD-054…059, MFG-006): 2D outlines of two kinds fixed at
//! creation, extrusion and NC; their elements chained into contours, checked and cleaned;
//! the extrusion outlines' origin and definition points; rotating, flipping and copying;
//! the wiring comb cut-out a comb outline defines; and the NC records of NC outlines with
//! the start point rules and the tool path.

use serde::{Deserialize, Serialize};

use seized_geom::{Point, pt};

/// How close two element ends must be to chain, mm.
pub const CHAIN_TOLERANCE: f64 = 0.01;
/// The least distance of an NC start point from a corner or rounding, mm (MD-058).
pub const START_DISTANCE: f64 = 2.0;
/// Arc samples per full turn for areas and containment.
const ARC_SAMPLES: f64 = 72.0;

/// The outline type, fixed at creation (MD-054).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind {
    /// A profile later extruded into a 3D item (`.sscho2`).
    Extrusion,
    /// A contour machine records are generated from (`.sscho1`).
    Nc,
    /// The path a bent copper rail follows (`.sscho3`, MFG-022, ADR-0127).
    Form,
}

impl Kind {
    pub fn extension(self) -> &'static str {
        match self {
            Kind::Extrusion => "sscho2",
            Kind::Nc => "sscho1",
            Kind::Form => "sscho3",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Kind::Extrusion => "Outline (extrusion)",
            Kind::Nc => "Outline (NC record generation)",
            Kind::Form => "Form (copper)",
        }
    }

    pub fn from_extension(ext: &str) -> Option<Kind> {
        [Kind::Extrusion, Kind::Nc, Kind::Form]
            .into_iter()
            .find(|k| k.extension().eq_ignore_ascii_case(ext))
    }
}

/// A drawing element (MD-054). Splines, ellipses and blocks are read but are not allowed:
/// Clean up removes the first two and dissolves blocks (MD-059).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Element {
    Line {
        a: Point,
        b: Point,
    },
    Polyline {
        points: Vec<Point>,
        #[serde(default)]
        closed: bool,
    },
    Rectangle {
        corner: Point,
        width: f64,
        height: f64,
    },
    Circle {
        center: Point,
        radius: f64,
    },
    /// Counter-clockwise from `start` to `end`, degrees.
    Arc {
        center: Point,
        radius: f64,
        start: f64,
        end: f64,
    },
    Spline {
        points: Vec<Point>,
    },
    Ellipse {
        center: Point,
        rx: f64,
        ry: f64,
    },
    Block {
        elements: Vec<Element>,
    },
}

impl Element {
    fn legal(&self) -> bool {
        !matches!(
            self,
            Element::Spline { .. } | Element::Ellipse { .. } | Element::Block { .. }
        )
    }

    /// The element with every point mapped by `f` and angles turned by `turn` (degrees),
    /// arcs mirrored when `mirror`.
    fn map(&self, f: &dyn Fn(Point) -> Point, turn: f64, mirror: Option<f64>) -> Element {
        match self {
            Element::Line { a, b } => Element::Line { a: f(*a), b: f(*b) },
            Element::Polyline { points, closed } => Element::Polyline {
                points: points.iter().map(|p| f(*p)).collect(),
                closed: *closed,
            },
            // A rectangle stays axis-parallel only for quarter turns: as a closed polyline.
            Element::Rectangle {
                corner,
                width,
                height,
            } => Element::Polyline {
                points: rect_points(*corner, *width, *height)
                    .into_iter()
                    .map(f)
                    .collect(),
                closed: true,
            },
            Element::Circle { center, radius } => Element::Circle {
                center: f(*center),
                radius: *radius,
            },
            Element::Arc {
                center,
                radius,
                start,
                end,
            } => match mirror {
                // Mirrored about an axis at angle m: angles a → 2m − a, direction reversed.
                Some(m) => Element::Arc {
                    center: f(*center),
                    radius: *radius,
                    start: 2.0 * m - end,
                    end: 2.0 * m - start,
                },
                None => Element::Arc {
                    center: f(*center),
                    radius: *radius,
                    start: start + turn,
                    end: end + turn,
                },
            },
            Element::Spline { points } => Element::Spline {
                points: points.iter().map(|p| f(*p)).collect(),
            },
            Element::Ellipse { center, rx, ry } => Element::Ellipse {
                center: f(*center),
                rx: *rx,
                ry: *ry,
            },
            Element::Block { elements } => Element::Block {
                elements: elements.iter().map(|e| e.map(f, turn, mirror)).collect(),
            },
        }
    }
}

fn rect_points(corner: Point, width: f64, height: f64) -> Vec<Point> {
    vec![
        corner,
        pt(corner.x + width, corner.y),
        pt(corner.x + width, corner.y + height),
        pt(corner.x, corner.y + height),
    ]
}

/// A definition point's kind (MD-055, MD-057).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum PointKind {
    GuideRail,
    GuideRailAligned,
    MountingSurface,
    MountingSurfaceNc,
    FieldSize,
    WiringCombFront,
    WiringCombRear,
}

impl PointKind {
    pub const ALL: [PointKind; 7] = [
        PointKind::GuideRail,
        PointKind::GuideRailAligned,
        PointKind::MountingSurface,
        PointKind::MountingSurfaceNc,
        PointKind::FieldSize,
        PointKind::WiringCombFront,
        PointKind::WiringCombRear,
    ];

    pub fn label(self) -> &'static str {
        match self {
            PointKind::GuideRail => "guide rail",
            PointKind::GuideRailAligned => "guide rail with alignment",
            PointKind::MountingSurface => "mounting surface",
            PointKind::MountingSurfaceNc => "mounting surface NC",
            PointKind::FieldSize => "field size",
            PointKind::WiringCombFront => "wiring comb front",
            PointKind::WiringCombRear => "wiring comb rear",
        }
    }

    /// Whether points of this kind come in pairs 1 and 2 on one straight segment.
    pub fn paired(self) -> bool {
        matches!(
            self,
            PointKind::MountingSurface
                | PointKind::MountingSurfaceNc
                | PointKind::FieldSize
                | PointKind::WiringCombFront
        )
    }
}

/// An outline definition point (MD-055).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DefinitionPoint {
    pub kind: PointKind,
    pub counter: u32,
    /// 1 or 2 for paired kinds; 0 otherwise.
    pub sub: u8,
    pub at: Point,
    /// A guide rail with alignment's direction, degrees.
    #[serde(default)]
    pub direction: Option<f64>,
}

impl DefinitionPoint {
    /// Its text, e.g. "mounting surface 1.2".
    pub fn name(&self) -> String {
        if self.kind.paired() {
            format!("{} {}.{}", self.kind.label(), self.counter, self.sub)
        } else {
            format!("{} {}", self.kind.label(), self.counter)
        }
    }
}

/// The approach of a milling record (MD-058).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Approach {
    TangentialArc,
    /// Vertical straight approach from this distance.
    Straight(f64),
}

/// A fin: a bridge of `width` left in the cut on a straight segment (MFG-006).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Fin {
    pub at: Point,
    pub width: f64,
}

/// An NC record: the milling program of one machine for the outline (MD-058, MFG-006).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NcRecord {
    pub machine: String,
    #[serde(default)]
    pub description: String,
    /// Milling cutter diameter, mm; 0 when the machine takes none.
    #[serde(default)]
    pub cutter: f64,
    pub approach: Approach,
    pub start: Point,
    #[serde(default)]
    pub drills: Vec<(Point, f64)>,
    #[serde(default)]
    pub fins: Vec<Fin>,
}

/// An outline (ADR-0125).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Outline {
    kind: Kind,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub origin: Point,
    #[serde(default)]
    pub elements: Vec<Element>,
    #[serde(default)]
    pub points: Vec<DefinitionPoint>,
    #[serde(default)]
    pub records: Vec<NcRecord>,
}

impl Outline {
    /// A new, empty outline of `kind` (MD-056: the type is chosen at creation).
    pub fn new(kind: Kind) -> Outline {
        Outline {
            kind,
            description: String::new(),
            origin: Point::ORIGIN,
            elements: Vec::new(),
            points: Vec::new(),
            records: Vec::new(),
        }
    }

    /// Its type, which cannot be changed (MD-054).
    pub fn kind(&self) -> Kind {
        self.kind
    }

    /// The outline as file text (TOML).
    pub fn to_text(&self) -> Result<String, String> {
        toml::to_string(self).map_err(|e| e.to_string())
    }

    /// An outline from file text with extension `ext`: refused when the extension and the
    /// stored type disagree (MD-054: the type is fixed).
    pub fn from_text(text: &str, ext: &str) -> Result<Outline, String> {
        let o: Outline = toml::from_str(text).map_err(|e| e.to_string())?;
        match Kind::from_extension(ext) {
            Some(k) if k == o.kind => Ok(o),
            Some(_) => Err("The file's type does not match its contents".into()),
            None => Err(format!("{ext}: not an outline file")),
        }
    }

    /// The contours its legal elements form (MD-059).
    pub fn contours(&self) -> Vec<Contour> {
        contours(&self.elements)
    }
}

// --- Contours ---------------------------------------------------------------------------------

/// A piece of a contour, in traversal order.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Piece {
    Straight(Point, Point),
    /// Centre, radius, start angle and signed sweep, degrees.
    Arc(Point, f64, f64, f64),
}

impl Piece {
    pub fn start(&self) -> Point {
        match *self {
            Piece::Straight(a, _) => a,
            Piece::Arc(c, r, a, _) => c.polar(r, a),
        }
    }

    pub fn end(&self) -> Point {
        match *self {
            Piece::Straight(_, b) => b,
            Piece::Arc(c, r, a, s) => c.polar(r, a + s),
        }
    }

    fn reversed(&self) -> Piece {
        match *self {
            Piece::Straight(a, b) => Piece::Straight(b, a),
            Piece::Arc(c, r, a, s) => Piece::Arc(c, r, a + s, -s),
        }
    }

    /// Its polyline, end points included.
    fn samples(&self) -> Vec<Point> {
        match *self {
            Piece::Straight(a, b) => vec![a, b],
            Piece::Arc(c, r, a, s) => {
                let n = ((s.abs() / 360.0) * ARC_SAMPLES).ceil().max(2.0) as usize;
                (0..=n)
                    .map(|k| c.polar(r, a + s * k as f64 / n as f64))
                    .collect()
            }
        }
    }

    fn length(&self) -> f64 {
        match *self {
            Piece::Straight(a, b) => a.distance(b),
            Piece::Arc(_, r, _, s) => r * s.abs().to_radians(),
        }
    }
}

/// A chain of pieces; closed when its end meets its start.
#[derive(Debug, Clone, PartialEq)]
pub struct Contour {
    pub pieces: Vec<Piece>,
    pub closed: bool,
}

impl Contour {
    /// Its polyline.
    pub fn polyline(&self) -> Vec<Point> {
        let mut out: Vec<Point> = Vec::new();
        for p in &self.pieces {
            for s in p.samples() {
                if out.last().is_none_or(|l| l.distance(s) > 1e-9) {
                    out.push(s);
                }
            }
        }
        out
    }

    /// The signed area: positive counter-clockwise.
    pub fn area(&self) -> f64 {
        let p = self.polyline();
        let n = p.len();
        (0..n).map(|i| p[i].cross(p[(i + 1) % n])).sum::<f64>() / 2.0
    }

    pub fn clockwise(&self) -> bool {
        self.area() < 0.0
    }

    /// Whether `q` lies inside it (closed contours; ray casting over its polyline).
    pub fn contains(&self, q: Point) -> bool {
        let p = self.polyline();
        let n = p.len();
        let mut inside = false;
        for i in 0..n {
            let (a, b) = (p[i], p[(i + 1) % n]);
            if (a.y > q.y) != (b.y > q.y) && q.x < a.x + (q.y - a.y) * (b.x - a.x) / (b.y - a.y) {
                inside = !inside;
            }
        }
        inside
    }

    /// The straight piece `q` lies on, by index.
    pub fn straight_at(&self, q: Point) -> Option<usize> {
        self.pieces.iter().position(|p| match *p {
            Piece::Straight(a, b) => on_segment(q, a, b),
            Piece::Arc(..) => false,
        })
    }

    pub fn length(&self) -> f64 {
        self.pieces.iter().map(Piece::length).sum()
    }
}

fn on_segment(q: Point, a: Point, b: Point) -> bool {
    let d = b - a;
    let len = d.length();
    if len < 1e-12 {
        return q.distance(a) < CHAIN_TOLERANCE;
    }
    let t = (q - a).dot(d) / (len * len);
    (-1e-9..=1.0 + 1e-9).contains(&t) && (q - a).cross(d).abs() / len < CHAIN_TOLERANCE
}

fn ccw_sweep(start: f64, end: f64) -> f64 {
    let s = (end - start).rem_euclid(360.0);
    if s < 1e-9 { 360.0 } else { s }
}

/// The contours of `elements`' legal elements (ADR-0125): closed elements alone, the rest
/// chained end to end.
pub fn contours(elements: &[Element]) -> Vec<Contour> {
    let mut out = Vec::new();
    let mut open: Vec<Piece> = Vec::new();
    for e in elements {
        match e {
            Element::Line { a, b } => open.push(Piece::Straight(*a, *b)),
            Element::Polyline { points, closed } => {
                let closing = match points.last() {
                    Some(last) if *closed && points.len() > 1 => {
                        Some(Piece::Straight(*last, points[0]))
                    }
                    _ => None,
                };
                let pieces: Vec<Piece> = points
                    .windows(2)
                    .map(|w| Piece::Straight(w[0], w[1]))
                    .chain(closing)
                    .collect();
                if *closed {
                    out.push(Contour {
                        pieces,
                        closed: true,
                    });
                } else {
                    open.extend(pieces);
                }
            }
            Element::Rectangle {
                corner,
                width,
                height,
            } => {
                let p = rect_points(*corner, *width, *height);
                out.push(Contour {
                    pieces: (0..4)
                        .map(|i| Piece::Straight(p[i], p[(i + 1) % 4]))
                        .collect(),
                    closed: true,
                });
            }
            Element::Circle { center, radius } => out.push(Contour {
                pieces: vec![Piece::Arc(*center, *radius, 0.0, 360.0)],
                closed: true,
            }),
            Element::Arc {
                center,
                radius,
                start,
                end,
            } => open.push(Piece::Arc(
                *center,
                *radius,
                *start,
                ccw_sweep(*start, *end),
            )),
            Element::Spline { .. } | Element::Ellipse { .. } | Element::Block { .. } => {}
        }
    }
    // Chain the open pieces: each chain grows at its end, then at its start.
    while let Some(first) = open.pop() {
        let mut chain = vec![first];
        loop {
            let end = chain[chain.len() - 1].end();
            let start = chain[0].start();
            if chain.len() > 1 && end.distance(start) < CHAIN_TOLERANCE {
                break;
            }
            if let Some(i) = open
                .iter()
                .position(|p| p.start().distance(end) < CHAIN_TOLERANCE)
            {
                chain.push(open.remove(i));
            } else if let Some(i) = open
                .iter()
                .position(|p| p.end().distance(end) < CHAIN_TOLERANCE)
            {
                chain.push(open.remove(i).reversed());
            } else if let Some(i) = open
                .iter()
                .position(|p| p.end().distance(start) < CHAIN_TOLERANCE)
            {
                chain.insert(0, open.remove(i));
            } else if let Some(i) = open
                .iter()
                .position(|p| p.start().distance(start) < CHAIN_TOLERANCE)
            {
                chain.insert(0, open.remove(i).reversed());
            } else {
                break;
            }
        }
        let closed = chain.len() > 1
            && chain[chain.len() - 1].end().distance(chain[0].start()) < CHAIN_TOLERANCE;
        out.push(Contour {
            pieces: chain,
            closed,
        });
    }
    for c in &mut out {
        merge_collinear(c);
    }
    out
}

/// Joins consecutive straight pieces running on in the same direction, the closing pair of
/// a closed contour too: a straight edge drawn in two lines is one segment, with no corner
/// where they meet (MD-058's start point rule).
fn merge_collinear(c: &mut Contour) {
    let joins = |p: &Piece, q: &Piece| match (*p, *q) {
        (Piece::Straight(a, b), Piece::Straight(_, d)) => {
            let (u, v) = (b - a, d - b);
            u.cross(v).abs() < 1e-9 * u.length().max(1.0) * v.length().max(1.0) && u.dot(v) > 0.0
        }
        _ => false,
    };
    let mut out: Vec<Piece> = Vec::new();
    for p in c.pieces.drain(..) {
        match out.last_mut() {
            Some(last) if joins(last, &p) => *last = Piece::Straight(last.start(), p.end()),
            _ => out.push(p),
        }
    }
    if c.closed && out.len() > 1 && joins(&out[out.len() - 1], &out[0]) {
        let last = out.pop().expect("more than one piece");
        out[0] = Piece::Straight(last.start(), out[0].end());
    }
    c.pieces = out;
}

// --- Check and clean up (MD-059) --------------------------------------------------------------

/// The check's messages (MD-059); empty when the outline is fine. Definition point pairs
/// that run the wrong way are reported too (MD-055: warned).
pub fn check(o: &Outline) -> Vec<String> {
    if o.kind == Kind::Form {
        return form_path(o).err().into_iter().collect();
    }
    let mut out = Vec::new();
    let illegal = o.elements.iter().filter(|e| !e.legal()).count();
    if illegal > 0 {
        out.push(format!(
            "{illegal} illegal elements (splines, ellipses, blocks): use Clean up"
        ));
    }
    for (i, a) in o.elements.iter().enumerate() {
        if o.elements[..i].contains(a) {
            out.push(format!("Element {} is a duplicate", i + 1));
        }
    }
    let contours = o.contours();
    let closed: Vec<&Contour> = contours.iter().filter(|c| c.closed).collect();
    if contours.iter().any(|c| !c.closed) {
        out.push("An outline is not closed".into());
    }
    match o.kind {
        Kind::Extrusion if closed.is_empty() => {
            out.push("An extrusion outline needs at least one closed outline".into())
        }
        Kind::Nc if closed.len() != 1 => {
            out.push("An NC outline needs exactly one closed outline".into())
        }
        _ => {}
    }
    // No outline inside an inner outline.
    for c in &closed {
        let p = c.polyline()[0];
        let depth = closed
            .iter()
            .filter(|o| !std::ptr::eq(**o, *c) && o.contains(p))
            .count();
        if depth >= 2 {
            out.push("An outline lies inside an inner outline".into());
            break;
        }
    }
    out.extend(pair_issues(o));
    out
}

/// The path of form `o` (MFG-022, ADR-0127): its lines and polylines as one open chain
/// without forks, in order from the end nearest the origin. The check's message when they
/// are not one.
pub fn form_path(o: &Outline) -> Result<Vec<Point>, String> {
    const TOL: f64 = 1e-6;
    let mut segments: Vec<(Point, Point)> = Vec::new();
    for e in &o.elements {
        match e {
            Element::Line { a, b } => segments.push((*a, *b)),
            Element::Polyline { points, closed } => {
                if *closed {
                    return Err("A form is an open path: it has a closed polyline".into());
                }
                segments.extend(points.windows(2).map(|w| (w[0], w[1])));
            }
            _ => {
                return Err("A form holds lines and polylines only".into());
            }
        }
    }
    segments.retain(|(a, b)| a.distance(*b) > TOL);
    if segments.is_empty() {
        return Err("The form has no path".into());
    }
    // The vertices with the segments meeting there.
    let mut vertices: Vec<(Point, Vec<usize>)> = Vec::new();
    let vertex = |p: Point, k: usize, vertices: &mut Vec<(Point, Vec<usize>)>| match vertices
        .iter_mut()
        .find(|(q, _)| q.distance(p) <= TOL)
    {
        Some((_, v)) => v.push(k),
        None => vertices.push((p, vec![k])),
    };
    for (k, (a, b)) in segments.iter().enumerate() {
        vertex(*a, k, &mut vertices);
        vertex(*b, k, &mut vertices);
    }
    if let Some((p, _)) = vertices.iter().find(|(_, v)| v.len() > 2) {
        return Err(format!(
            "The form forks at {:.1}, {:.1}: a form is one path without branches",
            p.x, p.y
        ));
    }
    let ends: Vec<Point> = vertices
        .iter()
        .filter(|(_, v)| v.len() == 1)
        .map(|(p, _)| *p)
        .collect();
    if ends.len() != 2 {
        return Err("A form is an open path: its ends must not meet".into());
    }
    // Walk from the end nearest the origin.
    let start = if ends[0].distance(o.origin) <= ends[1].distance(o.origin) {
        ends[0]
    } else {
        ends[1]
    };
    let mut path = vec![start];
    let mut used = vec![false; segments.len()];
    let mut at = start;
    while let Some(k) = (0..segments.len()).find(|k| {
        !used[*k] && (segments[*k].0.distance(at) <= TOL || segments[*k].1.distance(at) <= TOL)
    }) {
        used[k] = true;
        let (a, b) = segments[k];
        at = if a.distance(at) <= TOL { b } else { a };
        path.push(at);
    }
    if used.iter().any(|u| !u) {
        return Err("The form has more than one path".into());
    }
    Ok(path)
}

/// Clean up (MD-059): illegal elements removed and blocks dissolved. The number removed.
pub fn clean_up(o: &mut Outline) -> usize {
    fn flatten(elements: Vec<Element>, out: &mut Vec<Element>, removed: &mut usize) {
        for e in elements {
            match e {
                Element::Block { elements } => flatten(elements, out, removed),
                Element::Spline { .. } | Element::Ellipse { .. } => *removed += 1,
                other => out.push(other),
            }
        }
    }
    let mut out = Vec::new();
    let mut removed = 0;
    flatten(std::mem::take(&mut o.elements), &mut out, &mut removed);
    o.elements = out;
    removed
}

// --- Definition points (MD-055) ---------------------------------------------------------------

/// Places a definition point of `kind` at `at` (MD-055): the next counter of its kind, a
/// paired kind's second point at the same counter. Refused on NC outlines.
pub fn add_point(
    o: &mut Outline,
    kind: PointKind,
    at: Point,
    direction: Option<f64>,
) -> Result<String, String> {
    if o.kind != Kind::Extrusion {
        return Err("Outline definition points are for extrusion outlines".into());
    }
    let same: Vec<&DefinitionPoint> = o.points.iter().filter(|p| p.kind == kind).collect();
    let (counter, sub) = if kind.paired() {
        match same.iter().map(|p| p.counter).max() {
            Some(c) if same.iter().filter(|p| p.counter == c).count() == 1 => (c, 2),
            Some(c) => (c + 1, 1),
            None => (1, 1),
        }
    } else {
        (same.iter().map(|p| p.counter).max().unwrap_or(0) + 1, 0)
    };
    let p = DefinitionPoint {
        kind,
        counter,
        sub,
        at,
        direction: (kind == PointKind::GuideRailAligned).then(|| direction.unwrap_or(0.0)),
    };
    let name = p.name();
    o.points.push(p);
    Ok(name)
}

/// The pairs that do not lie on one straight segment, or run the wrong way: clockwise
/// around an outer outline, counter-clockwise around an inner one (MD-055).
pub fn pair_issues(o: &Outline) -> Vec<String> {
    let contours: Vec<Contour> = o.contours().into_iter().filter(|c| c.closed).collect();
    let mut out = Vec::new();
    for p1 in o.points.iter().filter(|p| p.kind.paired() && p.sub == 1) {
        let Some(p2) = o
            .points
            .iter()
            .find(|q| q.kind == p1.kind && q.counter == p1.counter && q.sub == 2)
        else {
            continue;
        };
        let name = format!("{} {}", p1.kind.label(), p1.counter);
        let found = contours.iter().enumerate().find_map(|(i, c)| {
            let k = c.straight_at(p1.at)?;
            (c.straight_at(p2.at) == Some(k)).then_some((i, k))
        });
        let Some((i, k)) = found else {
            out.push(format!(
                "{name}: both points must lie on one straight segment"
            ));
            continue;
        };
        let c = &contours[i];
        let Piece::Straight(a, b) = c.pieces[k] else {
            continue;
        };
        let along = (p2.at - p1.at).dot(b - a) > 0.0;
        let clockwise = along == c.clockwise();
        let probe = c.polyline()[0];
        let inner = contours
            .iter()
            .enumerate()
            .any(|(j, other)| j != i && other.contains(probe));
        if inner == clockwise {
            out.push(format!(
                "{name} runs {} around an {} outline; enter it {}",
                if clockwise {
                    "clockwise"
                } else {
                    "counter-clockwise"
                },
                if inner { "inner" } else { "outer" },
                if inner {
                    "counter-clockwise"
                } else {
                    "clockwise"
                },
            ));
        }
    }
    out
}

// --- Transforms (MD-056) ----------------------------------------------------------------------

/// What a rotate or flip works on: elements and definition points by index.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Selection {
    pub elements: Vec<usize>,
    pub points: Vec<usize>,
}

impl Selection {
    /// Everything in `o`.
    pub fn all(o: &Outline) -> Selection {
        Selection {
            elements: (0..o.elements.len()).collect(),
            points: (0..o.points.len()).collect(),
        }
    }
}

fn apply(
    o: &mut Outline,
    sel: &Selection,
    f: &dyn Fn(Point) -> Point,
    turn: f64,
    mirror: Option<f64>,
    copy: bool,
) {
    let elements: Vec<Element> = sel
        .elements
        .iter()
        .filter_map(|i| o.elements.get(*i))
        .map(|e| e.map(f, turn, mirror))
        .collect();
    let points: Vec<DefinitionPoint> = sel
        .points
        .iter()
        .filter_map(|i| o.points.get(*i))
        .map(|p| DefinitionPoint {
            at: f(p.at),
            direction: p.direction.map(|d| match mirror {
                Some(m) => 2.0 * m - d,
                None => d + turn,
            }),
            ..p.clone()
        })
        .collect();
    if copy {
        o.elements.extend(elements);
        o.points.extend(points);
    } else {
        for (i, e) in sel.elements.iter().zip(elements) {
            o.elements[*i] = e;
        }
        for (i, p) in sel.points.iter().zip(points) {
            o.points[*i] = p;
        }
    }
}

/// Rotate (MD-056): the selection about `center` by `angle` degrees, kept as well when
/// `copy`.
pub fn rotate(o: &mut Outline, sel: &Selection, center: Point, angle: f64, copy: bool) {
    let (s, c) = angle.to_radians().sin_cos();
    let f = move |p: Point| {
        let d = p - center;
        pt(center.x + d.x * c - d.y * s, center.y + d.x * s + d.y * c)
    };
    apply(o, sel, &f, angle, None, copy);
}

/// Flip (MD-056): the selection mirrored about the axis through `a` and `b`, kept as well
/// when `copy`.
pub fn flip(
    o: &mut Outline,
    sel: &Selection,
    a: Point,
    b: Point,
    copy: bool,
) -> Result<(), String> {
    let d = b - a;
    let len = d.length();
    if len < 1e-9 {
        return Err("The flip axis needs two different points".into());
    }
    let u = d * (1.0 / len);
    let f = move |p: Point| {
        let v = p - a;
        let along = u * v.dot(u);
        a + along * 2.0 - v
    };
    apply(o, sel, &f, 0.0, Some(d.angle()), copy);
    Ok(())
}

// --- Wiring combs (MD-057) --------------------------------------------------------------------

/// The cut-out a comb outline defines (MD-057): the width between the front points 1.1 and
/// 1.2 and the depth from that line to the rear point. None without them.
pub fn comb_cutout(o: &Outline) -> Option<(f64, f64)> {
    let front = |sub: u8| {
        o.points
            .iter()
            .find(|p| p.kind == PointKind::WiringCombFront && p.counter == 1 && p.sub == sub)
            .map(|p| p.at)
    };
    let (f1, f2) = (front(1)?, front(2)?);
    let rear = o
        .points
        .iter()
        .find(|p| p.kind == PointKind::WiringCombRear)?
        .at;
    let d = f2 - f1;
    let width = d.length();
    if width < 1e-9 {
        return None;
    }
    let depth = (rear - f1).cross(d).abs() / width;
    Some((width, depth))
}

/// A wiring comb as its outline describes it (MD-057), mm.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Comb {
    /// The outline's width and height.
    pub profile: (f64, f64),
    /// The cut-out: how far from the outline's side it starts, its width and its depth.
    pub cutout: (f64, f64, f64),
}

/// The comb `o` describes; none without its wiring comb points or a contour.
pub fn comb(o: &Outline) -> Option<Comb> {
    let (width, depth) = comb_cutout(o)?;
    let ring = contours(&o.elements).into_iter().next()?.polyline();
    let of = |pick: fn(f64, f64) -> f64, along: fn(&Point) -> f64| {
        ring.iter().map(along).reduce(pick).unwrap_or_default()
    };
    let (left, right) = (of(f64::min, |p| p.x), of(f64::max, |p| p.x));
    let (low, high) = (of(f64::min, |p| p.y), of(f64::max, |p| p.y));
    let front = o.points.iter();
    let start = front
        .filter(|p| p.kind == PointKind::WiringCombFront && p.counter == 1)
        .map(|p| p.at.x)
        .reduce(f64::min)?;
    Some(Comb {
        profile: (right - left, high - low),
        cutout: (start - left, width, depth),
    })
}

// --- NC records (MD-058, MFG-006) -------------------------------------------------------------

/// The least distance of a start point from corners and roundings for `cutter`.
pub fn start_distance(cutter: f64) -> f64 {
    START_DISTANCE.max(cutter / 2.0)
}

/// Whether `start` may begin `o`'s milling (MFG-006): on a straight segment, far enough
/// from its ends (corners, arcs, roundings). The status bar's message when not.
pub fn check_start(o: &Outline, start: Point, cutter: f64) -> Result<(), String> {
    let contour = o
        .contours()
        .into_iter()
        .find(|c| c.closed)
        .ok_or("The NC outline has no closed outline")?;
    let k = contour.straight_at(start).ok_or(
        "The start point must lie on a straight segment of the outline; pick another point",
    )?;
    let Piece::Straight(a, b) = contour.pieces[k] else {
        unreachable!("straight_at finds straight pieces");
    };
    let min = start_distance(cutter);
    if start.distance(a) < min || start.distance(b) < min {
        return Err(format!(
            "The start point lies within {min} mm of a corner or rounding; pick another point"
        ));
    }
    Ok(())
}

/// Adds NC record `r` (MD-058): refused on extrusion outlines, for a second record of the
/// same machine, or with a start point the rules refuse.
pub fn add_record(o: &mut Outline, r: NcRecord) -> Result<(), String> {
    if o.kind != Kind::Nc {
        return Err("NC records are for NC outlines".into());
    }
    if o.records.iter().any(|x| x.machine == r.machine) {
        return Err(format!(
            "The outline already has an NC record for {}",
            r.machine
        ));
    }
    if !check(o)
        .iter()
        .all(|m| !m.contains("closed") && !m.contains("illegal"))
    {
        return Err(
            "Generate NC records only for one closed outline without illegal elements".into(),
        );
    }
    check_start(o, r.start, r.cutter)?;
    o.records.push(r);
    Ok(())
}

/// Generate drill hole (MD-058): a hole of a diameter the machine has, in record `machine`.
pub fn add_drill(
    o: &mut Outline,
    machine: &str,
    at: Point,
    diameter: f64,
    diameters: &[f64],
) -> Result<(), String> {
    if !diameters.iter().any(|d| (d - diameter).abs() < 1e-9) {
        return Err(format!("The machine has no {diameter} mm drill"));
    }
    let r = o
        .records
        .iter_mut()
        .find(|r| r.machine == machine)
        .ok_or("No NC record for this machine")?;
    r.drills.push((at, diameter));
    Ok(())
}

/// Generate fin (MFG-006): a fin of `width` on a straight segment of record `machine`.
pub fn add_fin(o: &mut Outline, machine: &str, at: Point, width: f64) -> Result<(), String> {
    let contour = o
        .contours()
        .into_iter()
        .find(|c| c.closed)
        .ok_or("The NC outline has no closed outline")?;
    if width <= 0.0 {
        return Err("A fin needs a width".into());
    }
    contour
        .straight_at(at)
        .ok_or("A fin lies on a straight segment")?;
    let r = o
        .records
        .iter_mut()
        .find(|r| r.machine == machine)
        .ok_or("No NC record for this machine")?;
    r.fins.push(Fin { at, width });
    Ok(())
}

/// A step of a milling path: where the cutter goes, along a line or an arc about `center`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Step {
    /// Plunge at the start.
    Plunge(Point),
    Line(Point),
    /// To the point, counter-clockwise when `ccw`.
    Arc {
        to: Point,
        center: Point,
        ccw: bool,
    },
    /// Lift over a fin to the point.
    Lift(Point),
    Retract(Point),
}

/// The tool path of record `r` (ADR-0125): the contour from the start point round to it,
/// offset outwards by the cutter radius, corners rounded about their vertex, the fins
/// lifted over.
pub fn tool_path(o: &Outline, r: &NcRecord) -> Result<Vec<Step>, String> {
    let c = o
        .contours()
        .into_iter()
        .find(|c| c.closed)
        .ok_or("The NC outline has no closed outline")?;
    let k = c
        .straight_at(r.start)
        .ok_or("The start point is not on the outline")?;
    // The pieces from the start point round to it.
    let Piece::Straight(a, b) = c.pieces[k] else {
        unreachable!("straight_at finds straight pieces");
    };
    let mut pieces = vec![Piece::Straight(r.start, b)];
    pieces.extend(c.pieces[k + 1..].iter().copied());
    pieces.extend(c.pieces[..k].iter().copied());
    pieces.push(Piece::Straight(a, r.start));
    let ccw = !c.clockwise();
    let off = r.cutter / 2.0;
    // Outward normal of a straight piece: right of the direction on a ccw contour.
    let normal = |p: Point, q: Point| {
        let d = q - p;
        let l = d.length().max(1e-12);
        if ccw {
            pt(d.y / l, -d.x / l)
        } else {
            pt(-d.y / l, d.x / l)
        }
    };
    let offset = |p: &Piece| -> Piece {
        match *p {
            Piece::Straight(s, e) => {
                let n = normal(s, e) * off;
                Piece::Straight(s + n, e + n)
            }
            Piece::Arc(center, radius, start, sweep) => {
                let convex = (sweep > 0.0) == ccw;
                let rr = if convex {
                    radius + off
                } else {
                    (radius - off).max(0.0)
                };
                Piece::Arc(center, rr, start, sweep)
            }
        }
    };
    let mut steps = Vec::new();
    let first = offset(&pieces[0]);
    steps.push(Step::Plunge(first.start()));
    let mut at = first.start();
    for p in &pieces {
        let q = offset(p);
        // Round the corner about the original vertex.
        if q.start().distance(at) > 1e-6 {
            steps.push(Step::Arc {
                to: q.start(),
                center: p.start(),
                ccw,
            });
        }
        // Fins on this straight piece: lift over them.
        if let Piece::Straight(s, e) = *p {
            let mut fins: Vec<&Fin> = r.fins.iter().filter(|f| on_segment(f.at, s, e)).collect();
            fins.sort_by(|x, y| s.distance(x.at).total_cmp(&s.distance(y.at)));
            let n = normal(s, e) * off;
            let d = (e - s) * (1.0 / (e - s).length().max(1e-12));
            for f in fins {
                steps.push(Step::Line(f.at - d * (f.width / 2.0) + n));
                steps.push(Step::Lift(f.at + d * (f.width / 2.0) + n));
            }
        }
        match q {
            Piece::Straight(_, e) => steps.push(Step::Line(e)),
            Piece::Arc(center, _, _, sweep) => steps.push(Step::Arc {
                to: q.end(),
                center,
                ccw: sweep > 0.0,
            }),
        }
        at = q.end();
    }
    steps.push(Step::Retract(at));
    Ok(steps)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 100 × 50 rectangle drawn as four lines, clockwise or counter-clockwise.
    fn rect_lines(cw: bool) -> Vec<Element> {
        let p = rect_points(pt(0.0, 0.0), 100.0, 50.0);
        let order: Vec<usize> = if cw {
            vec![0, 3, 2, 1]
        } else {
            vec![0, 1, 2, 3]
        };
        (0..4)
            .map(|i| Element::Line {
                a: p[order[i]],
                b: p[order[(i + 1) % 4]],
            })
            .collect()
    }

    #[test]
    fn an_outline_s_type_is_fixed() {
        // MD-054 AC: the type cannot change; a file whose extension disagrees is refused.
        let o = Outline::new(Kind::Nc);
        let text = o.to_text().unwrap();
        assert_eq!(
            Outline::from_text(&text, "sscho1").unwrap().kind(),
            Kind::Nc
        );
        assert!(Outline::from_text(&text, "sscho2").is_err());
        assert!(Outline::from_text(&text, "txt").is_err());
    }

    #[test]
    fn lines_chain_into_a_closed_contour_and_the_check_counts_them() {
        // MD-059: closed outlines, duplicates, the count rule.
        let mut o = Outline::new(Kind::Nc);
        o.elements = rect_lines(false);
        let c = o.contours();
        assert_eq!(c.len(), 1);
        assert!(c[0].closed);
        assert!((c[0].area() - 5000.0).abs() < 1e-6);
        assert!(check(&o).is_empty(), "{:?}", check(&o));
        o.elements.push(Element::Circle {
            center: pt(50.0, 25.0),
            radius: 5.0,
        });
        assert!(check(&o).iter().any(|m| m.contains("exactly one")));
        o.elements.pop();
        o.elements.push(o.elements[0].clone());
        assert!(check(&o).iter().any(|m| m.contains("duplicate")));
        o.elements.pop();
        o.elements.pop();
        assert!(check(&o).iter().any(|m| m.contains("not closed")));
        // An arc closing a slot: two lines and two half circles.
        let slot = vec![
            Element::Line {
                a: pt(0.0, 0.0),
                b: pt(20.0, 0.0),
            },
            Element::Arc {
                center: pt(20.0, 5.0),
                radius: 5.0,
                start: -90.0,
                end: 90.0,
            },
            Element::Line {
                a: pt(20.0, 10.0),
                b: pt(0.0, 10.0),
            },
            Element::Arc {
                center: pt(0.0, 5.0),
                radius: 5.0,
                start: 90.0,
                end: 270.0,
            },
        ];
        let c = contours(&slot);
        assert_eq!(c.len(), 1);
        assert!(c[0].closed);
        let expected = 200.0 + std::f64::consts::PI * 25.0;
        assert!(
            (c[0].area().abs() - expected).abs() < 1.0,
            "{}",
            c[0].area()
        );
    }

    #[test]
    fn clean_up_removes_a_spline() {
        // MD-059 AC.
        let mut o = Outline::new(Kind::Extrusion);
        o.elements = rect_lines(true);
        o.elements.push(Element::Spline {
            points: vec![pt(0.0, 0.0), pt(5.0, 5.0), pt(10.0, 0.0)],
        });
        o.elements.push(Element::Block {
            elements: vec![Element::Circle {
                center: pt(50.0, 25.0),
                radius: 3.0,
            }],
        });
        assert!(check(&o).iter().any(|m| m.contains("illegal")));
        assert_eq!(clean_up(&mut o), 1);
        assert_eq!(o.elements.len(), 5);
        assert!(o.elements.iter().all(Element::legal));
        assert!(check(&o).is_empty(), "{:?}", check(&o));
    }

    #[test]
    fn a_counter_clockwise_mounting_surface_on_an_outer_outline_is_warned() {
        // MD-055 AC; numbering by kind and pair.
        let mut o = Outline::new(Kind::Extrusion);
        o.elements = rect_lines(false);
        // Along the top edge, (100,50)→(0,50) runs counter-clockwise; (0,50)→(100,50) clockwise.
        assert_eq!(
            add_point(&mut o, PointKind::MountingSurface, pt(10.0, 50.0), None).unwrap(),
            "mounting surface 1.1"
        );
        assert_eq!(
            add_point(&mut o, PointKind::MountingSurface, pt(90.0, 50.0), None).unwrap(),
            "mounting surface 1.2"
        );
        assert!(pair_issues(&o).is_empty(), "{:?}", pair_issues(&o));
        add_point(&mut o, PointKind::MountingSurface, pt(90.0, 0.0), None).unwrap();
        add_point(&mut o, PointKind::MountingSurface, pt(10.0, 0.0), None).unwrap();
        assert!(
            pair_issues(&o).is_empty(),
            "the bottom edge right to left is clockwise"
        );
        add_point(&mut o, PointKind::FieldSize, pt(100.0, 10.0), None).unwrap();
        add_point(&mut o, PointKind::FieldSize, pt(100.0, 40.0), None).unwrap();
        let issues = pair_issues(&o);
        assert_eq!(issues.len(), 1, "{issues:?}");
        assert!(
            issues[0].contains("field size 1")
                && issues[0].contains("counter-clockwise around an outer")
        );
        assert!(check(&o).iter().any(|m| m.contains("field size 1")));
        // Off one segment.
        add_point(&mut o, PointKind::MountingSurfaceNc, pt(0.0, 10.0), None).unwrap();
        add_point(&mut o, PointKind::MountingSurfaceNc, pt(10.0, 0.0), None).unwrap();
        assert!(
            pair_issues(&o)
                .iter()
                .any(|m| m.contains("one straight segment"))
        );
        assert_eq!(
            add_point(
                &mut o,
                PointKind::GuideRailAligned,
                pt(5.0, 5.0),
                Some(90.0)
            )
            .unwrap(),
            "guide rail with alignment 1"
        );
        assert!(
            add_point(
                &mut Outline::new(Kind::Nc),
                PointKind::GuideRail,
                pt(0.0, 0.0),
                None
            )
            .is_err()
        );
    }

    #[test]
    fn flip_with_copy_keeps_original_and_mirror_image() {
        // MD-056 AC; rotate by 90 degrees.
        let mut o = Outline::new(Kind::Extrusion);
        o.elements = vec![
            Element::Line {
                a: pt(10.0, 0.0),
                b: pt(20.0, 10.0),
            },
            Element::Arc {
                center: pt(30.0, 0.0),
                radius: 5.0,
                start: 0.0,
                end: 90.0,
            },
        ];
        add_point(&mut o, PointKind::GuideRail, pt(15.0, 5.0), None).unwrap();
        let sel = Selection::all(&o);
        flip(&mut o, &sel, pt(0.0, -10.0), pt(0.0, 10.0), true).unwrap();
        assert_eq!(o.elements.len(), 4);
        assert_eq!(o.points.len(), 2);
        assert_eq!(
            o.elements[0],
            Element::Line {
                a: pt(10.0, 0.0),
                b: pt(20.0, 10.0)
            }
        );
        assert_eq!(
            o.elements[2],
            Element::Line {
                a: pt(-10.0, 0.0),
                b: pt(-20.0, 10.0)
            }
        );
        let Element::Arc {
            center, start, end, ..
        } = o.elements[3]
        else {
            panic!()
        };
        assert!(center.distance(pt(-30.0, 0.0)) < 1e-9);
        // 0°…90° mirrored about the vertical axis: 90°…180°.
        assert!(
            (start - 90.0).abs() < 1e-9 && (end - 180.0).abs() < 1e-9,
            "{start} {end}"
        );
        assert!(o.points[1].at.distance(pt(-15.0, 5.0)) < 1e-9);
        // Without copy, replaced; rotated a quarter turn about the origin.
        let mut r = Outline::new(Kind::Extrusion);
        r.elements = vec![Element::Line {
            a: pt(10.0, 0.0),
            b: pt(20.0, 0.0),
        }];
        let sel = Selection::all(&r);
        rotate(&mut r, &sel, Point::ORIGIN, 90.0, false);
        let Element::Line { a, b } = r.elements[0] else {
            panic!()
        };
        assert!(a.distance(pt(0.0, 10.0)) < 1e-9 && b.distance(pt(0.0, 20.0)) < 1e-9);
        assert!(flip(&mut r, &sel, pt(1.0, 1.0), pt(1.0, 1.0), true).is_err());
    }

    #[test]
    fn a_comb_outline_gives_its_cut_out() {
        // MD-057: width between the front points, depth to the rear point.
        let mut o = Outline::new(Kind::Extrusion);
        o.elements = rect_lines(true);
        add_point(&mut o, PointKind::WiringCombFront, pt(0.0, 50.0), None).unwrap();
        add_point(&mut o, PointKind::WiringCombFront, pt(40.0, 50.0), None).unwrap();
        add_point(&mut o, PointKind::WiringCombRear, pt(20.0, 20.0), None).unwrap();
        let (w, d) = comb_cutout(&o).unwrap();
        assert!((w - 40.0).abs() < 1e-9 && (d - 30.0).abs() < 1e-9);
        assert!(comb_cutout(&Outline::new(Kind::Extrusion)).is_none());
    }

    #[test]
    fn a_start_point_near_a_corner_and_a_second_record_are_refused() {
        // MD-058 AC, MFG-006 AC.
        let mut o = Outline::new(Kind::Nc);
        o.elements = rect_lines(false);
        let record = |start: Point| NcRecord {
            machine: "perforex_bc".into(),
            description: String::new(),
            cutter: 3.0,
            approach: Approach::TangentialArc,
            start,
            drills: Vec::new(),
            fins: Vec::new(),
        };
        let near = add_record(&mut o, record(pt(0.5, 0.0))).unwrap_err();
        assert!(near.contains("within 2 mm of a corner"), "{near}");
        assert!(
            add_record(&mut o, record(pt(50.0, 10.0)))
                .unwrap_err()
                .contains("straight segment")
        );
        add_record(&mut o, record(pt(50.0, 0.0))).unwrap();
        let second = add_record(&mut o, record(pt(60.0, 0.0))).unwrap_err();
        assert!(second.contains("already has an NC record"), "{second}");
        let mut other = record(pt(60.0, 0.0));
        other.machine = "secarex".into();
        add_record(&mut o, other).unwrap();
        assert!(add_record(&mut Outline::new(Kind::Extrusion), record(pt(50.0, 0.0))).is_err());
        // A circle has no straight segment to start on.
        let mut round = Outline::new(Kind::Nc);
        round.elements = vec![Element::Circle {
            center: pt(0.0, 0.0),
            radius: 10.0,
        }];
        assert!(add_record(&mut round, record(pt(10.0, 0.0))).is_err());
        // Drill holes only of the machine's diameters; fins on straight segments.
        assert!(add_drill(&mut o, "perforex_bc", pt(5.0, 5.0), 7.0, &[3.0, 5.0]).is_err());
        add_drill(&mut o, "perforex_bc", pt(5.0, 5.0), 5.0, &[3.0, 5.0]).unwrap();
        add_fin(&mut o, "perforex_bc", pt(100.0, 25.0), 4.0).unwrap();
        assert!(add_fin(&mut o, "perforex_bc", pt(50.0, 25.0), 4.0).is_err());
    }

    #[test]
    fn the_tool_path_runs_outside_the_contour_from_the_start_point() {
        // ADR-0125: offset by the cutter radius, corners rounded, fins lifted over.
        let mut o = Outline::new(Kind::Nc);
        o.elements = rect_lines(false);
        add_record(
            &mut o,
            NcRecord {
                machine: "m".into(),
                description: String::new(),
                cutter: 4.0,
                approach: Approach::Straight(5.0),
                start: pt(50.0, 0.0),
                drills: Vec::new(),
                fins: vec![Fin {
                    at: pt(100.0, 25.0),
                    width: 4.0,
                }],
            },
        )
        .unwrap();
        let steps = tool_path(&o, &o.records[0]).unwrap();
        assert_eq!(steps[0], Step::Plunge(pt(50.0, -2.0)));
        assert!(
            matches!(steps.last(), Some(Step::Retract(p)) if p.distance(pt(50.0, -2.0)) < 1e-9)
        );
        let corners = steps
            .iter()
            .filter(|s| matches!(s, Step::Arc { .. }))
            .count();
        assert_eq!(corners, 4, "{steps:?}");
        assert!(steps.contains(&Step::Lift(pt(102.0, 27.0))), "{steps:?}");
    }

    #[test]
    fn a_forked_form_fails_the_check() {
        // MFG-022 AC: a forked polyline fails the check; one chain gives its path from the
        // origin.
        let mut o = Outline::new(Kind::Form);
        o.elements.push(Element::Polyline {
            points: vec![pt(200.0, 0.0), pt(200.0, 100.0)],
            closed: false,
        });
        o.elements.push(Element::Line {
            a: pt(0.0, 0.0),
            b: pt(200.0, 0.0),
        });
        assert!(check(&o).is_empty(), "{:?}", check(&o));
        assert_eq!(
            form_path(&o).unwrap(),
            [pt(0.0, 0.0), pt(200.0, 0.0), pt(200.0, 100.0)]
        );
        o.elements.push(Element::Line {
            a: pt(200.0, 0.0),
            b: pt(300.0, 0.0),
        });
        assert!(check(&o)[0].contains("forks"), "{:?}", check(&o));
        let mut arc = Outline::new(Kind::Form);
        arc.elements.push(Element::Circle {
            center: pt(0.0, 0.0),
            radius: 5.0,
        });
        assert!(!check(&arc).is_empty());
    }
}
