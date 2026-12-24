//! NC machine exports (T8.25, ADR-0140; spec MFG-004, MFG-005, MFG-007…MFG-013): the shared
//! stages between the machining list and a machine's file (drill exceptions, tool resolution,
//! protection rules for small milled outlines, fins), and the schemes of the Perforex BC /
//! Secarex, Perforex LC and Steinhauer machine families.

use serde::{Deserialize, Serialize};

use crate::drilling::{Cutout, DrillType, Subtype};
use crate::format::Choice;
use crate::machining::{self as mc, Feature, Vertex};
use crate::milling::{self, Step};
use crate::outline::{Contour, Fin, Outline, Piece};
use seized_geom::pt;

// --- Drill exceptions (MFG-004) -----------------------------------------------------------

/// What a drill exception matches: a drill type with its subtype (rectangles), dimensions (0
/// matches any) and outline name (empty matches any).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Pattern {
    /// The drill type's code (ADR-0138).
    pub kind: i64,
    #[serde(default)]
    pub subtype: i64,
    #[serde(default)]
    pub dimensions: [f64; 3],
    #[serde(default)]
    pub outline: String,
}

impl Pattern {
    pub fn of(c: &Cutout) -> Pattern {
        Pattern {
            kind: c.kind.code(),
            subtype: c.subtype.code(),
            dimensions: c.dimensions,
            outline: c.outline.clone(),
        }
    }

    fn matches(&self, c: &Cutout) -> bool {
        self.kind == c.kind.code()
            && (c.kind != DrillType::Rectangle || self.subtype == c.subtype.code())
            && self
                .dimensions
                .iter()
                .zip(c.dimensions)
                .all(|(want, have)| *want == 0.0 || (want - have).abs() < 1e-6)
            && (self.outline.trim().is_empty()
                || self.outline.trim().eq_ignore_ascii_case(c.outline.trim()))
    }
}

/// What a matched cut-out becomes (MFG-004).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Replacement {
    Cutout(Pattern),
    /// A named sub-program of the machine, run at the cut-out's position.
    Program(String),
}

/// One drill exception (MFG-004).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Exception {
    pub from: Pattern,
    pub to: Replacement,
}

/// A feature after the drill exceptions: still a cut-out, or a sub-program call.
#[derive(Debug, Clone, PartialEq)]
pub enum Excepted {
    Cut(Feature),
    Program { at: (f64, f64), name: String },
}

/// The drill exceptions applied (MFG-004): each feature the first matching rule replaces, and
/// a summary line per replacement (an alternative export).
pub fn apply_exceptions(features: &[Feature], rules: &[Exception]) -> (Vec<Excepted>, Vec<String>) {
    let mut out = Vec::new();
    let mut alternatives = Vec::new();
    for f in features {
        let c = &f.cutout;
        let Some(rule) = rules.iter().find(|r| r.from.matches(c)) else {
            out.push(Excepted::Cut(f.clone()));
            continue;
        };
        match &rule.to {
            Replacement::Program(name) => {
                alternatives.push(format!(
                    "{} at {:.1}, {:.1} replaced by NC program {name}",
                    c.kind.name(),
                    c.at.0,
                    c.at.1
                ));
                out.push(Excepted::Program {
                    at: c.at,
                    name: name.clone(),
                });
            }
            Replacement::Cutout(p) => {
                let kind = DrillType::from_code(p.kind);
                alternatives.push(format!(
                    "{} at {:.1}, {:.1} replaced by {}",
                    c.kind.name(),
                    c.at.0,
                    c.at.1,
                    kind.name()
                ));
                let mut g = f.clone();
                g.cutout = Cutout {
                    kind,
                    subtype: Subtype::from_code(p.subtype),
                    dimensions: p.dimensions,
                    outline: p.outline.clone(),
                    angle: if kind.turns() { c.angle } else { 0.0 },
                    ..c.clone()
                };
                out.push(Excepted::Cut(g));
            }
        }
    }
    (out, alternatives)
}

/// The cut-outs a drawing export (NC-DXF, drilling template) writes after the exceptions:
/// program replacements cannot be drawn and are reported.
pub fn drawable(
    features: &[Feature],
    rules: &[Exception],
) -> (Vec<Feature>, Vec<String>, Vec<String>) {
    let (excepted, alternatives) = apply_exceptions(features, rules);
    let mut kept = Vec::new();
    let mut left_out = Vec::new();
    for e in excepted {
        match e {
            Excepted::Cut(f) => kept.push(f),
            Excepted::Program { at, name } => left_out.push(format!(
                "NC program {name} at {:.1}, {:.1} cannot be drawn",
                at.0, at.1
            )),
        }
    }
    (kept, alternatives, left_out)
}

// --- Tools (MFG-008, MFG-009) -------------------------------------------------------------

crate::format::choice_enum!(
    /// A tool's drill type (MFG-008).
    ToolKind {
        Drill = 0 => "Drill",
        ThreadCutter = 1 => "Thread cutter",
        MillingCutter = 2 => "Milling cutter",
    }
);

/// One tool of a machine (MFG-008).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Tool {
    /// Milling cutters only: whether it is used.
    pub active: bool,
    /// The tool slot on the machine.
    pub number: u32,
    pub kind: i64,
    /// A whole number of mm.
    pub diameter: f64,
    /// Lift above the workpiece for moves that do not cut (positive).
    pub z_high: f64,
    /// The two cutting depths (negative), alternated for even wear.
    pub z_low: [f64; 2],
    /// The pilot drill's tool number (milling cutters).
    pub pilot: u32,
    /// The material designation per material number (milling cutters, from 1.9x).
    #[serde(default)]
    pub materials: Vec<String>,
}

impl Tool {
    pub fn kind(&self) -> ToolKind {
        ToolKind::from_code(self.kind)
    }

    /// Whether it is for material number `material`: one it has a designation for, or any
    /// when it has none at all.
    pub fn takes(&self, material: Option<usize>) -> bool {
        let Some(material) = material else {
            return true;
        };
        let named = |m: &String| !m.trim().is_empty();
        self.materials.get(material).is_some_and(named) || !self.materials.iter().any(named)
    }

    /// The checks of the tool table (MFG-008 AC: "3.5" or a positive Z low is refused).
    pub fn check(&self) -> Result<(), String> {
        if self.number == 0 {
            return Err("A tool number is a positive whole number".into());
        }
        if self.diameter <= 0.0 || self.diameter.fract() != 0.0 {
            return Err(format!(
                "Tool {}: the diameter is a positive whole number",
                self.number
            ));
        }
        if self.z_high <= 0.0 {
            return Err(format!("Tool {}: Z high is positive", self.number));
        }
        if self.z_low.iter().any(|z| *z >= 0.0) {
            return Err(format!("Tool {}: Z low 1 and 2 are negative", self.number));
        }
        if self.kind() == ToolKind::MillingCutter && self.pilot == 0 {
            return Err(format!(
                "Tool {}: name the pilot drill's tool number",
                self.number
            ));
        }
        Ok(())
    }
}

/// Which neighbour to take when the exact tool is missing (MFG-009).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Fallback {
    Smaller,
    Larger,
}

/// What a missing thread cutter leads to (MFG-009).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ThreadRule {
    /// Only the core hole, the thread cut by hand later.
    CoreHoleOnly,
    Cutter(Fallback),
}

/// The tool selection tab (MFG-009).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Selection {
    /// Another drill when the diameter is missing; none: not exported.
    pub drill: Option<Fallback>,
    /// Holes above this diameter are milled round.
    pub mill_above: Option<f64>,
    pub thread: ThreadRule,
}

impl Default for Selection {
    fn default() -> Self {
        Selection {
            drill: Some(Fallback::Larger),
            mill_above: None,
            thread: ThreadRule::CoreHoleOnly,
        }
    }
}

fn nearest(tools: &[Tool], kind: ToolKind, d: f64, f: Fallback) -> Option<&Tool> {
    let of = tools.iter().filter(|t| t.kind() == kind);
    match f {
        Fallback::Larger => of
            .filter(|t| t.diameter > d)
            .min_by(|a, b| a.diameter.total_cmp(&b.diameter)),
        Fallback::Smaller => of
            .filter(|t| t.diameter < d)
            .max_by(|a, b| a.diameter.total_cmp(&b.diameter)),
    }
}

fn exact(tools: &[Tool], kind: ToolKind, d: f64) -> Option<&Tool> {
    tools
        .iter()
        .find(|t| t.kind() == kind && (t.diameter - d).abs() < 1e-6)
}

/// The cutter milled cut-outs use: the active milling cutter of the smallest diameter that
/// is for material number `material`, counted from 0 (MFG-007).
pub fn cutter(tools: &[Tool], material: Option<usize>) -> Option<&Tool> {
    tools
        .iter()
        .filter(|t| t.kind() == ToolKind::MillingCutter && t.active && t.takes(material))
        .min_by(|a, b| a.diameter.total_cmp(&b.diameter))
}

/// The larger of the cutter's and its pilot drill's diameters (MFG-005).
pub fn milling_width(tools: &[Tool], cutter: &Tool) -> f64 {
    let pilot = tools
        .iter()
        .find(|t| t.number == cutter.pilot)
        .map_or(0.0, |t| t.diameter);
    cutter.diameter.max(pilot)
}

// --- Fins (MFG-010) -----------------------------------------------------------------------

/// The fin settings (MFG-010).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Fins {
    pub width: f64,
    /// Laser fins (Perforex LC): their height.
    #[serde(default)]
    pub height: f64,
    /// One, two and three fins above these side lengths.
    pub thresholds: [f64; 3],
    /// Mill the fins off afterwards (Perforex BC).
    #[serde(default)]
    pub rework: Option<Rework>,
}

/// Rework fins (MFG-010): a second program mills the fins of rectangles off.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Rework {
    /// How much smaller than the cut-out the first program mills all round.
    pub thickness: f64,
    /// Appended to the names of the second program and its outlines.
    pub suffix: String,
    /// The machine finishes the fins itself, coming in at the middle of each edge.
    pub m50: bool,
    /// The machine reworks within the milling program: no second one.
    pub integrated: bool,
}

impl Default for Rework {
    fn default() -> Self {
        Rework {
            thickness: 0.0,
            suffix: "_NA".into(),
            m50: false,
            integrated: false,
        }
    }
}

impl Default for Fins {
    fn default() -> Self {
        Fins {
            width: 1.0,
            height: 0.0,
            thresholds: [100.0, 250.0, 500.0],
            rework: None,
        }
    }
}

impl Fins {
    pub fn laser() -> Fins {
        Fins {
            width: 0.1,
            height: 2.0,
            ..Fins::default()
        }
    }

    /// The fins on one side of `length` (MFG-010 AC: 300 mm gets two, 120 mm one).
    pub fn count(&self, length: f64) -> usize {
        self.thresholds.iter().filter(|t| length > **t).count()
    }
}

/// The fins of a milled rectangle (MFG-010): their centres in field coordinates, evenly
/// along each straight side; none when the shorter side is under 20 mm; one fewer on a side
/// whose straight length is shorter than the fin width plus twice `width` (the cutter). A
/// piece that would hang on one fin at each of two parallel sides gets two there.
pub fn rectangle_fins(c: &Cutout, fins: &Fins, width: f64) -> Vec<Fin> {
    if c.kind != DrillType::Rectangle || c.dimensions[0].min(c.dimensions[1]) < 20.0 {
        return Vec::new();
    }
    let Some(v) = mc::contour(c, false, None) else {
        return Vec::new();
    };
    // The straight sides: a square rectangle's four edges, a chamfered or rounded one's
    // every other edge (the others being the corners).
    let corner = c.subtype != Subtype::Square && c.dimensions[2] > 0.0;
    let sides: Vec<(Vertex, Vertex)> = (0..v.len())
        .filter(|k| !corner || k % 2 == 0)
        .map(|k| (v[k], v[(k + 1) % v.len()]))
        .collect();
    let mut counts: Vec<usize> = sides
        .iter()
        .map(|(a, b)| {
            let straight = (b.0 - a.0).hypot(b.1 - a.1);
            // The side's full length: its straight part plus the corners.
            let side = straight + if corner { 2.0 * c.dimensions[2] } else { 0.0 };
            let n = fins.count(side);
            if corner && straight < fins.width + 2.0 * width {
                n.saturating_sub(1)
            } else {
                n
            }
        })
        .collect();
    if let [a, b, a2, b2] = counts[..]
        && (a, a2).max((b, b2)) == (1, 1)
        && (a, a2).min((b, b2)) == (0, 0)
    {
        counts.iter_mut().for_each(|n| *n *= 2);
    }
    let mut out = Vec::new();
    for ((a, b), n) in sides.into_iter().zip(counts) {
        for i in 1..=n {
            let t = i as f64 / (n + 1) as f64;
            out.push(Fin {
                at: pt(a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t),
                width: fins.width,
            });
        }
    }
    out
}

// --- The plan of one field ----------------------------------------------------------------

/// One machining step of a field, after the stages (ADR-0140).
#[derive(Debug, Clone, PartialEq)]
pub enum Work {
    Drill {
        at: (f64, f64),
        diameter: f64,
        tool: u32,
    },
    Thread {
        at: (f64, f64),
        diameter: f64,
        tool: u32,
    },
    Mill(Milled),
    Program {
        at: (f64, f64),
        name: String,
    },
}

/// A contour milled, or cut by a laser.
#[derive(Debug, Clone, PartialEq)]
pub struct Milled {
    /// The edge the cut-out gets.
    pub contour: Vec<Vertex>,
    /// 0 for a laser.
    pub tool: u32,
    pub fins: Vec<Fin>,
    /// Where on the contour it begins.
    pub start: (f64, f64),
    /// The way of the tool's middle (ADR-0251).
    pub path: Vec<Step>,
    /// The pilot drill, and where it drills before the cutter goes down.
    pub pilots: Option<(u32, Vec<(f64, f64)>)>,
    /// A laser's pierce point (Perforex LC).
    pub pierce: Option<(f64, f64)>,
}

/// The rework of a milled rectangle (MFG-010): its exact contour, traced only where fins
/// stood, from the first point to the second of each place.
#[derive(Debug, Clone, PartialEq)]
pub struct Reworked {
    /// Which of the field's milled contours, counted from 0.
    pub of: usize,
    pub contour: Vec<Vertex>,
    pub tool: u32,
    pub places: Vec<((f64, f64), (f64, f64))>,
}

/// What the stages made of a field: the work, the alternative exports and what was not
/// exported, each with its reason.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Plan {
    pub work: Vec<Work>,
    pub rework: Vec<Reworked>,
    pub alternatives: Vec<String>,
    pub not_exported: Vec<String>,
}

/// The machine family's rules the plan follows.
#[derive(Debug, Clone, PartialEq)]
pub struct Rules<'s> {
    /// The machine whose records of user outlines are taken (MD-058).
    pub machine: &'s str,
    /// The material number milled, counted from 0; none when the tools are for any.
    pub material: Option<usize>,
    /// A record's start point lies at least this far from the next corner (MFG-005).
    pub start_distance: f64,
    pub exceptions: &'s [Exception],
    pub tools: &'s [Tool],
    pub selection: &'s Selection,
    pub fins: &'s Fins,
    /// Protection rules for small milled outlines (BC/Secarex, Steinhauer).
    pub protect: bool,
    /// A laser: no drills, every hole cut as a contour, pierce points this far inside.
    pub laser: Option<f64>,
}

fn at_text(c: &Cutout) -> String {
    format!("{} at {:.1}, {:.1}", c.kind.name(), c.at.0, c.at.1)
}

/// The pierce point of a laser cut (MFG-012): `distance` inside the contour from the middle
/// of its first straight edge.
pub fn pierce_point(contour: &[Vertex], distance: f64) -> Option<(f64, f64)> {
    let n = contour.len();
    let area: f64 = (0..n)
        .map(|k| {
            let (a, b) = (contour[k], contour[(k + 1) % n]);
            a.0 * b.1 - b.0 * a.1
        })
        .sum::<f64>()
        / 2.0;
    let k = (0..n).find(|k| {
        let (a, b) = (contour[*k], contour[(*k + 1) % n]);
        a.2.abs() < 1e-12 && (b.0 - a.0).hypot(b.1 - a.1) > 1e-9
    })?;
    let (a, b) = (contour[k], contour[(k + 1) % n]);
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let l = dx.hypot(dy);
    // Inside is left of the edge on a counter-clockwise contour.
    let s = if area >= 0.0 { 1.0 } else { -1.0 };
    let mid = ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
    Some((mid.0 - s * dy / l * distance, mid.1 + s * dx / l * distance))
}

/// The plan of `features` for a machine following `rules` (ADR-0140): exceptions, tools,
/// protection rules and fins, in that order. `outline` resolves user outlines.
pub fn plan(
    features: &[Feature],
    rules: &Rules<'_>,
    outline: &mut mc::OutlineResolver<'_>,
) -> Plan {
    let (excepted, alternatives) = apply_exceptions(features, rules.exceptions);
    let mut p = Plan {
        alternatives,
        ..Plan::default()
    };
    let mill = cutter(rules.tools, rules.material);
    for e in excepted {
        let f = match e {
            Excepted::Program { at, name } => {
                p.work.push(Work::Program { at, name });
                continue;
            }
            Excepted::Cut(f) => f,
        };
        let mut c = f.cutout.clone();
        let [d1, ..] = c.dimensions;
        // Holes and threads by tool (MFG-009); a laser cuts every hole as a contour.
        if rules.laser.is_none() {
            match c.kind {
                DrillType::Drill => {
                    if let Some(t) = exact(rules.tools, ToolKind::Drill, d1) {
                        p.work.push(Work::Drill {
                            at: c.at,
                            diameter: d1,
                            tool: t.number,
                        });
                        continue;
                    }
                    let milled = rules.selection.mill_above.is_some_and(|l| d1 > l);
                    if !milled {
                        match rules
                            .selection
                            .drill
                            .and_then(|fb| nearest(rules.tools, ToolKind::Drill, d1, fb))
                        {
                            Some(t) => {
                                p.alternatives.push(format!(
                                    "{} drilled with {} mm instead of {d1} mm",
                                    at_text(&c),
                                    t.diameter
                                ));
                                p.work.push(Work::Drill {
                                    at: c.at,
                                    diameter: t.diameter,
                                    tool: t.number,
                                });
                            }
                            None => p
                                .not_exported
                                .push(format!("{}: the machine has no {d1} mm drill", at_text(&c))),
                        }
                        continue;
                    }
                    p.alternatives.push(format!("{} milled round", at_text(&c)));
                }
                DrillType::Thread => {
                    if let Some(t) = exact(rules.tools, ToolKind::ThreadCutter, d1) {
                        p.work.push(Work::Thread {
                            at: c.at,
                            diameter: d1,
                            tool: t.number,
                        });
                        continue;
                    }
                    match rules.selection.thread {
                        ThreadRule::CoreHoleOnly => {
                            let core = mc::core_hole(d1);
                            let t = exact(rules.tools, ToolKind::Drill, core).or_else(|| {
                                rules
                                    .selection
                                    .drill
                                    .and_then(|fb| nearest(rules.tools, ToolKind::Drill, core, fb))
                            });
                            match t {
                                Some(t) => {
                                    p.alternatives.push(format!(
                                        "{}: only the core hole {} mm drilled",
                                        at_text(&c),
                                        t.diameter
                                    ));
                                    p.work.push(Work::Drill {
                                        at: c.at,
                                        diameter: t.diameter,
                                        tool: t.number,
                                    });
                                }
                                None => p.not_exported.push(format!(
                                    "{}: the machine has no drill for the {core} mm core hole",
                                    at_text(&c)
                                )),
                            }
                        }
                        ThreadRule::Cutter(fb) => {
                            match nearest(rules.tools, ToolKind::ThreadCutter, d1, fb) {
                                Some(t) => {
                                    p.alternatives.push(format!(
                                        "{} cut with M{} instead of M{d1}",
                                        at_text(&c),
                                        t.diameter
                                    ));
                                    p.work.push(Work::Thread {
                                        at: c.at,
                                        diameter: t.diameter,
                                        tool: t.number,
                                    });
                                }
                                None => p.not_exported.push(format!(
                                    "{}: the machine has no M{d1} thread cutter",
                                    at_text(&c)
                                )),
                            }
                        }
                    }
                    continue;
                }
                _ => {}
            }
        } else if c.kind == DrillType::Thread {
            // A laser cannot cut threads: a thread cutter, else the core hole cut.
            if let Some(t) = exact(rules.tools, ToolKind::ThreadCutter, d1) {
                p.work.push(Work::Thread {
                    at: c.at,
                    diameter: d1,
                    tool: t.number,
                });
                continue;
            }
            c.kind = DrillType::Drill;
            c.dimensions[0] = mc::core_hole(d1);
            p.alternatives
                .push(format!("{}: only the core hole cut", at_text(&f.cutout)));
        }
        // Milled (or cut) contours.
        let (tool, width) = match (rules.laser, mill) {
            (Some(_), _) => (0, 0.0),
            (None, Some(m)) => (m.number, milling_width(rules.tools, m)),
            (None, None) => {
                p.not_exported.push(format!(
                    "{}: the machine has no active milling cutter for the material",
                    at_text(&c)
                ));
                continue;
            }
        };
        if rules.protect && rules.laser.is_none() {
            let [a, b, k] = c.dimensions;
            let refused = match c.kind {
                DrillType::Slot => (b - width) < 0.2 - 1e-9,
                DrillType::Rectangle => (a.min(b) - width) < 2.0 - 1e-9,
                DrillType::Hexagon | DrillType::Octagon => (a - width) < 2.0 - 1e-9,
                _ => false,
            };
            if refused {
                p.not_exported.push(format!(
                    "{}: too small for the {width} mm milling cutter",
                    at_text(&c)
                ));
                continue;
            }
            if c.kind == DrillType::Rectangle && c.subtype != Subtype::Square && k < width / 2.0 {
                c.subtype = Subtype::Square;
                p.alternatives.push(format!(
                    "{}: corners milled square, the rounding is under the cutter radius",
                    at_text(&f.cutout)
                ));
            }
        }
        let resolved = if c.kind == DrillType::Outline {
            outline(&c.outline)
        } else {
            None
        };
        let Some(contour) = mc::contour(&c, f.mirrored, resolved.as_ref()) else {
            p.not_exported.push(format!(
                "{}: the outline file {} was not found",
                at_text(&c),
                c.outline
            ));
            continue;
        };
        let record = resolved.as_ref().and_then(|o| {
            let mut records = o.records.iter();
            records.find(|r| r.machine == rules.machine)
        });
        let milled = match (record, &resolved) {
            (Some(r), Some(o)) => recorded(&f, o, r, rules, &mut p),
            (None, Some(_)) => {
                p.alternatives.push(format!(
                    "{}: the outline {} has no record for this machine, milled like a standard \
                     cut-out",
                    at_text(&c),
                    c.outline
                ));
                Ok(standard(&c, contour, tool, width, rules, &mut p))
            }
            _ => Ok(standard(&c, contour, tool, width, rules, &mut p)),
        };
        match milled.and_then(|m| m.with_path(rules)) {
            Ok(m) => p.work.push(Work::Mill(m)),
            Err(e) => {
                let of = p.work.iter().filter(|w| matches!(w, Work::Mill(_))).count();
                p.rework.retain(|r| r.of != of);
                p.not_exported.push(format!("{}: {e}", at_text(&c)));
            }
        }
    }
    p
}

impl Milled {
    /// With the tool's way and its pilot holes, once the rest is known.
    fn with_path(mut self, rules: &Rules<'_>) -> Result<Milled, String> {
        let number = |n: u32| rules.tools.iter().find(move |t| t.number == n);
        let cutter = number(self.tool).filter(|_| rules.laser.is_none());
        let diameter = cutter.map_or(0.0, |t| t.diameter);
        let c = Contour::of_vertices(&self.contour);
        let start = pt(self.start.0, self.start.1);
        self.path = milling::path(&c, start, diameter / 2.0, &self.fins)?;
        let pilot = cutter.and_then(|t| number(t.pilot));
        if let Some(t) = pilot.filter(|t| t.kind() == ToolKind::Drill) {
            // A pilot drill wider than the cutter keeps off the edge as well.
            let wide = diameter.max(t.diameter) / 2.0;
            let holes = milling::plunges(&milling::path(&c, start, wide, &self.fins)?);
            self.pilots = Some((t.number, holes.iter().map(|p| (p.x, p.y)).collect()));
        }
        Ok(self)
    }
}

/// Where milling round `contour` begins without a record: on its first straight edge, clear
/// of `fins`, else in the middle of its first arc.
fn start_on(contour: &[Vertex], fins: &[Fin]) -> (f64, f64) {
    let c = Contour::of_vertices(contour);
    let straight = c.pieces.iter().find_map(|p| match *p {
        Piece::Straight(a, b) => Some((a, b)),
        Piece::Arc(..) => None,
    });
    let at = match (straight, c.pieces.first()) {
        (Some((a, b)), _) => {
            // They stand evenly: half way to the first one.
            let on = fins
                .iter()
                .filter(|f| crate::outline::on_segment(f.at, a, b));
            a.lerp(b, 0.5 / (on.count() + 1) as f64)
        }
        (None, Some(Piece::Arc(k, r, from, sweep))) => k.polar(*r, from + sweep / 2.0),
        _ => pt(0.0, 0.0),
    };
    (at.x, at.y)
}

/// A cut-out milled without a record: with fins if it is a rectangle, and their rework.
fn standard(
    c: &Cutout,
    contour: Vec<Vertex>,
    tool: u32,
    width: f64,
    rules: &Rules<'_>,
    p: &mut Plan,
) -> Milled {
    let mut contour = contour;
    let mut fins = rectangle_fins(c, rules.fins, width);
    if let Some(rework) = rules.fins.rework.as_ref().filter(|_| !fins.is_empty()) {
        let places = fins.iter().map(|f| {
            let on = |piece: &Piece| match *piece {
                Piece::Straight(a, b) if crate::outline::on_segment(f.at, a, b) => Some(b - a),
                _ => None,
            };
            let along = Contour::of_vertices(&contour).pieces.iter().find_map(on);
            let along = along.unwrap_or(pt(1.0, 0.0));
            let half = along * ((f.width + width) / 2.0 / along.length());
            let (a, b) = (f.at - half, f.at + half);
            ((a.x, a.y), (b.x, b.y))
        });
        let places = places.collect();
        let mills = p.work.iter().filter(|w| matches!(w, Work::Mill(_)));
        let of = mills.count();
        let mut smaller = c.clone();
        let t = rework.thickness;
        smaller.dimensions[0] -= 2.0 * t;
        smaller.dimensions[1] -= 2.0 * t;
        smaller.dimensions[2] = (smaller.dimensions[2] - t).max(0.0);
        let exact = contour.clone();
        if let Some(v) = mc::contour(&smaller, false, None) {
            contour = v;
            fins = rectangle_fins(&smaller, rules.fins, width);
        }
        p.rework.push(Reworked {
            of,
            contour: exact,
            tool,
            places,
        });
    }
    let pierce = rules.laser.and_then(|d| pierce_point(&contour, d));
    Milled {
        start: start_on(&contour, &fins),
        contour,
        tool,
        fins,
        path: Vec::new(),
        pilots: None,
        pierce,
    }
}

/// A user outline milled as record `r` of outline `o` says (MD-058, MFG-006): its cutter,
/// start point, fins and drill holes, placed as cut-out `f`.
fn recorded(
    f: &Feature,
    o: &Outline,
    r: &crate::outline::NcRecord,
    rules: &Rules<'_>,
    p: &mut Plan,
) -> Result<Milled, String> {
    let place = |at: seized_geom::Point| {
        let own = at - o.origin;
        mc::in_field(&f.cutout, f.mirrored, (own.x, own.y))
    };
    let tool = if rules.laser.is_some() {
        0
    } else {
        let mut cutters = rules
            .tools
            .iter()
            .filter(|t| t.kind() == ToolKind::MillingCutter && t.active && t.takes(rules.material));
        cutters
            .find(|t| (t.diameter - r.cutter).abs() < 1e-6)
            .ok_or_else(|| format!("the machine has no active {} mm milling cutter", r.cutter))?
            .number
    };
    let corner = rules
        .start_distance
        .max(crate::outline::start_distance(r.cutter));
    crate::outline::check_start(o, r.start, corner)?;
    let mut drills = Vec::new();
    for (at, d) in &r.drills {
        let t = exact(rules.tools, ToolKind::Drill, *d)
            .ok_or_else(|| format!("the machine has no {d} mm drill"))?;
        drills.push(Work::Drill {
            at: place(*at),
            diameter: *d,
            tool: t.number,
        });
    }
    // Milled as drawn; the contour is that of the record, the outline's closed one.
    let closed = o.closed().ok_or("the outline is not closed")?;
    let flipped = f.mirrored;
    let contour: Vec<Vertex> = closed
        .vertices()
        .into_iter()
        .map(|(x, y, b)| {
            let (x, y) = place(pt(x, y));
            (x, y, if flipped { -b } else { b })
        })
        .collect();
    let fins = r.fins.iter().map(|fin| {
        let (x, y) = place(fin.at);
        Fin {
            at: pt(x, y),
            width: fin.width,
        }
    });
    let pierce = rules.laser.and_then(|d| pierce_point(&contour, d));
    p.work.extend(drills);
    Ok(Milled {
        contour,
        tool,
        fins: fins.collect(),
        start: place(r.start),
        path: Vec::new(),
        pilots: None,
        pierce,
    })
}

// --- Machine schemes (MFG-007, MFG-011, MFG-012, MFG-013) ---------------------------------

crate::format::choice_enum!(
    /// The Perforex machine software's file format (MFG-007).
    BcFormat {
        Dos = 0 => "DOS",
        WindowsUpTo19 = 1 => "Windows up to 1.9x",
        WindowsFrom19 = 2 => "Windows from 1.9x",
    }
);

impl BcFormat {
    /// How many material numbers the format takes (MFG-007).
    pub fn materials(self) -> usize {
        if self == BcFormat::WindowsFrom19 {
            10
        } else {
            3
        }
    }
}

crate::format::choice_enum!(
    /// What a Perforex scheme exports (MFG-007).
    Extent {
        Perforex = 0 => "Perforex",
        Secarex = 1 => "Secarex",
        Both = 2 => "Perforex and Secarex",
    }
);

crate::format::choice_enum!(
    /// A machine-software data field (MFG-011).
    Field {
        OrderName = 0 => "Order name",
        OrderCustomer = 1 => "Order customer",
        OrderComment = 2 => "Order comment",
        MainProgramName = 3 => "Main program name",
        MainProgramCustomer = 4 => "Main program customer",
        MainProgramComment1 = 5 => "Main program comment 1",
        MainProgramComment2 = 6 => "Main program comment 2",
        RawPanelName = 7 => "Raw panel name",
        RawPanelManufacturer = 8 => "Raw panel manufacturer",
        RawPanelComment = 9 => "Raw panel comment",
        PartName = 10 => "Part name",
        PartManufacturer = 11 => "Part manufacturer",
        PartComment = 12 => "Part comment",
    }
);

impl Field {
    /// The longest value the format takes; none where it has no such field (MFG-011).
    pub fn max_len(self, f: BcFormat) -> Option<usize> {
        let (from19, upto19, dos): (usize, usize, Option<usize>) = match self {
            Field::OrderName => (255, 32, Some(25)),
            Field::OrderCustomer => (255, 32, None),
            Field::OrderComment => (64, 64, Some(50)),
            Field::MainProgramName => (255, 32, Some(25)),
            Field::MainProgramCustomer => (255, 32, Some(25)),
            Field::MainProgramComment1 | Field::MainProgramComment2 => (64, 64, Some(35)),
            Field::RawPanelName => (255, 32, Some(25)),
            Field::RawPanelManufacturer => (255, 32, None),
            Field::RawPanelComment => (64, 64, Some(35)),
            Field::PartName => (255, 32, Some(25)),
            Field::PartManufacturer => (255, 32, None),
            Field::PartComment => (64, 64, Some(30)),
        };
        match f {
            BcFormat::WindowsFrom19 => Some(from19),
            BcFormat::WindowsUpTo19 => Some(upto19),
            BcFormat::Dos => dos,
        }
    }
}

/// One row of the field description (MFG-011): automatic when `properties` is empty, else
/// the properties' values (of the item, else the project) joined with blanks.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FieldRow {
    pub field: i64,
    #[serde(default)]
    pub properties: Vec<String>,
}

/// A field's value cut to the format's length (MFG-011 AC: 40 characters become 25 in
/// DOS), with a message when it was cut; none where the format has no such field.
pub fn fit(field: Field, format: BcFormat, value: &str) -> Option<(String, Option<String>)> {
    let max = field.max_len(format)?;
    let n = value.chars().count();
    if n <= max {
        return Some((value.to_string(), None));
    }
    Some((
        value.chars().take(max).collect(),
        Some(format!(
            "{}: \"{value}\" cut to {max} characters for the {} format",
            field.name(),
            format.name()
        )),
    ))
}

fn default_materials() -> Vec<String> {
    vec!["Steel".into(), "Stainless steel".into(), "Aluminium".into()]
}

/// The Perforex BC / Secarex and Perforex LC scheme (MFG-007, MFG-012).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PerforexScheme {
    pub output: mc::Output,
    pub format: i64,
    pub prefix: String,
    pub extent: i64,
    /// Material number n+1 is entry n.
    pub materials: Vec<String>,
    pub tools: Vec<Tool>,
    pub selection: Selection,
    pub fins: Fins,
    pub exceptions: Vec<Exception>,
    pub fields: Vec<FieldRow>,
    /// The laser (Perforex LC): the start-hole distance (MFG-012); none for the BC.
    pub laser: Option<f64>,
    /// A record's start point lies at least this far from the next corner (MFG-005).
    #[serde(default = "start_distance")]
    pub start_distance: f64,
}

fn start_distance() -> f64 {
    crate::outline::START_DISTANCE
}

impl PerforexScheme {
    pub fn bc() -> PerforexScheme {
        PerforexScheme {
            output: mc::Output::default(),
            format: BcFormat::WindowsFrom19.code(),
            prefix: "BC_".into(),
            extent: Extent::Perforex.code(),
            materials: default_materials(),
            tools: vec![
                Tool {
                    active: false,
                    number: 1,
                    kind: ToolKind::Drill.code(),
                    diameter: 5.0,
                    z_high: 5.0,
                    z_low: [-4.0, -7.0],
                    pilot: 0,
                    materials: Vec::new(),
                },
                Tool {
                    active: true,
                    number: 2,
                    kind: ToolKind::MillingCutter.code(),
                    diameter: 6.0,
                    z_high: 6.0,
                    z_low: [-4.0, -7.0],
                    pilot: 2,
                    materials: default_materials(),
                },
            ],
            selection: Selection::default(),
            fins: Fins::default(),
            exceptions: Vec::new(),
            fields: Vec::new(),
            laser: None,
            start_distance: start_distance(),
        }
    }

    pub fn lc() -> PerforexScheme {
        PerforexScheme {
            prefix: "LC_".into(),
            tools: Vec::new(),
            selection: Selection {
                drill: None,
                mill_above: None,
                thread: ThreadRule::CoreHoleOnly,
            },
            fins: Fins::laser(),
            laser: Some(1.5),
            ..PerforexScheme::bc()
        }
    }

    pub fn format(&self) -> BcFormat {
        BcFormat::from_code(self.format)
    }

    pub fn extent(&self) -> Extent {
        Extent::from_code(self.extent)
    }

    /// The scheme's checks (MFG-007, MFG-008): the number of materials the format takes,
    /// the tool table, LC thread cutters only.
    pub fn check(&self) -> Result<(), String> {
        let max = self.format().materials();
        if self.materials.len() > max {
            return Err(format!(
                "The {} format takes {max} material numbers",
                self.format().name()
            ));
        }
        for t in &self.tools {
            if self.laser.is_some() && t.kind() != ToolKind::ThreadCutter {
                return Err("A laser's tool table holds thread cutters only".into());
            }
            t.check()?;
        }
        if self.laser.is_some_and(|d| d <= 0.0) {
            return Err("Enter a start-hole distance".into());
        }
        if let Some(r) = &self.fins.rework {
            if r.thickness < 0.0 {
                return Err("The reworking thickness is not negative".into());
            }
            let itself = r.m50 || r.integrated;
            if itself && (self.format() != BcFormat::WindowsFrom19 || r.thickness > 0.0) {
                return Err(format!(
                    "The machine reworks fins itself only in the {} format and without a \
                     reworking thickness",
                    BcFormat::WindowsFrom19.name()
                ));
            }
            let mut cutters = self
                .tools
                .iter()
                .filter(|t| t.kind() == ToolKind::MillingCutter && t.active);
            if r.m50
                && let Some(t) = cutters.find(|t| t.z_high < 6.0)
            {
                return Err(format!(
                    "Tool {}: the M50 function needs a Z high of at least 6 mm",
                    t.number
                ));
            }
        }
        Ok(())
    }

    /// The rules for material number `material`, counted from 0; formats before 1.9x know
    /// no materials of single tools (MFG-007).
    pub fn rules(&self, material: usize) -> Rules<'_> {
        Rules {
            machine: match self.laser {
                Some(_) => mc::ExportKind::PerforexLc.key(),
                None => mc::ExportKind::PerforexBc.key(),
            },
            material: Some(material).filter(|_| self.format() == BcFormat::WindowsFrom19),
            start_distance: self.start_distance,
            exceptions: &self.exceptions,
            tools: &self.tools,
            selection: &self.selection,
            fins: &self.fins,
            protect: self.laser.is_none(),
            laser: self.laser,
        }
    }
}

crate::format::choice_enum!(
    /// How a Steinhauer CNC file writes numbers (MFG-013).
    Decimal {
        Point = 0 => "Decimal point",
        Comma = 1 => "Decimal comma",
    }
);

impl Decimal {
    /// `x` with up to three decimals, in this format (MFG-013 AC: 12,5).
    pub fn number(self, x: f64) -> String {
        let t = format!("{x:.3}");
        let t = t.trim_end_matches('0').trim_end_matches('.');
        let t = if t == "-0" { "0" } else { t };
        match self {
            Decimal::Point => t.to_string(),
            Decimal::Comma => t.replace('.', ","),
        }
    }
}

/// The Steinhauer scheme (MFG-013).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SteinhauerScheme {
    pub output: mc::Output,
    pub decimal: i64,
    pub tools: Vec<Tool>,
    pub selection: Selection,
    pub fins: Fins,
    pub exceptions: Vec<Exception>,
}

impl Default for SteinhauerScheme {
    fn default() -> Self {
        let bc = PerforexScheme::bc();
        SteinhauerScheme {
            output: mc::Output::default(),
            decimal: Decimal::Point.code(),
            tools: bc.tools,
            selection: Selection::default(),
            fins: Fins::default(),
            exceptions: Vec::new(),
        }
    }
}

impl SteinhauerScheme {
    pub fn decimal(&self) -> Decimal {
        Decimal::from_code(self.decimal)
    }

    pub fn check(&self) -> Result<(), String> {
        self.tools.iter().try_for_each(Tool::check)
    }

    pub fn rules(&self) -> Rules<'_> {
        Rules {
            machine: mc::ExportKind::Steinhauer.key(),
            material: None,
            start_distance: start_distance(),
            exceptions: &self.exceptions,
            tools: &self.tools,
            selection: &self.selection,
            fins: &self.fins,
            protect: true,
            laser: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn feature(kind: DrillType, d: [f64; 3]) -> Feature {
        Feature {
            cutout: Cutout {
                kind,
                subtype: Subtype::Square,
                at: (100.0, 100.0),
                angle: 0.0,
                dimensions: d,
                outline: String::new(),
                always: false,
            },
            item: None,
            mirrored: false,
        }
    }

    fn tool(number: u32, kind: ToolKind, d: f64) -> Tool {
        Tool {
            active: true,
            number,
            kind: kind.code(),
            diameter: d,
            z_high: 6.0,
            z_low: [-4.0, -7.0],
            pilot: number,
            materials: Vec::new(),
        }
    }

    fn none(_: &str) -> Option<Outline> {
        None
    }

    fn rules_of<'a>(tools: &'a [Tool], selection: &'a Selection, fins: &'a Fins) -> Rules<'a> {
        Rules {
            machine: "perforex_bc",
            material: None,
            start_distance: 2.0,
            exceptions: &[],
            tools,
            selection,
            fins,
            protect: true,
            laser: None,
        }
    }

    fn milled(p: &Plan) -> &Milled {
        let mut mills = p.work.iter().filter_map(|w| match w {
            Work::Mill(m) => Some(m),
            _ => None,
        });
        mills.next().unwrap()
    }

    #[test]
    fn a_hexagon_replaced_by_a_rectangle_and_a_thread_by_a_program() {
        // MFG-004 AC: hexagon 10 mm edge to a rectangle; an alternative export.
        let rules = [
            Exception {
                from: Pattern {
                    kind: DrillType::Hexagon.code(),
                    subtype: 0,
                    dimensions: [10.0, 0.0, 0.0],
                    outline: String::new(),
                },
                to: Replacement::Cutout(Pattern {
                    kind: DrillType::Rectangle.code(),
                    subtype: Subtype::Square.code(),
                    dimensions: [17.0, 17.0, 0.0],
                    outline: String::new(),
                }),
            },
            Exception {
                from: Pattern {
                    kind: DrillType::Thread.code(),
                    subtype: 0,
                    dimensions: [20.0, 0.0, 0.0],
                    outline: String::new(),
                },
                to: Replacement::Program("CIRC_M20".into()),
            },
        ];
        let fs = [
            feature(DrillType::Hexagon, [10.0, 0.0, 0.0]),
            feature(DrillType::Thread, [20.0, 0.0, 0.0]),
            feature(DrillType::Hexagon, [12.0, 0.0, 0.0]),
        ];
        let (out, alt) = apply_exceptions(&fs, &rules);
        assert_eq!(alt.len(), 2);
        assert!(matches!(&out[0], Excepted::Cut(f) if f.cutout.kind == DrillType::Rectangle));
        assert!(matches!(&out[1], Excepted::Program { name, .. } if name == "CIRC_M20"));
        assert!(matches!(&out[2], Excepted::Cut(f) if f.cutout.kind == DrillType::Hexagon));
        let (kept, _, left_out) = drawable(&fs, &rules);
        assert_eq!((kept.len(), left_out.len()), (2, 1));
    }

    #[test]
    fn slots_too_small_for_the_cutter_are_refused() {
        // MFG-005 AC: a 6.1 mm slot with a 6 mm cutter is refused, 6.2 mm exported.
        let tools = [tool(2, ToolKind::MillingCutter, 6.0)];
        let selection = Selection::default();
        let fins = Fins::default();
        let rules = rules_of(&tools, &selection, &fins);
        let p = plan(
            &[feature(DrillType::Slot, [20.0, 6.1, 0.0])],
            &rules,
            &mut none,
        );
        assert!(p.work.is_empty() && p.not_exported.len() == 1, "{p:?}");
        let p = plan(
            &[feature(DrillType::Slot, [20.0, 6.2, 0.0])],
            &rules,
            &mut none,
        );
        assert_eq!(p.work.len(), 1, "{p:?}");
    }

    #[test]
    fn tools_are_checked_and_fall_back() {
        // MFG-008 AC: "3.5" or a positive Z low is refused.
        let mut t = tool(1, ToolKind::Drill, 3.5);
        assert!(t.check().is_err());
        t.diameter = 4.0;
        assert!(t.check().is_ok());
        t.z_low = [2.0, -7.0];
        assert!(t.check().is_err());
        // MFG-009 AC: a missing 7 mm drill with "next larger" exports 8 mm.
        let tools = [tool(1, ToolKind::Drill, 6.0), tool(2, ToolKind::Drill, 8.0)];
        let selection = Selection::default();
        let fins = Fins::default();
        let rules = rules_of(&tools, &selection, &fins);
        let p = plan(
            &[feature(DrillType::Drill, [7.0, 0.0, 0.0])],
            &rules,
            &mut none,
        );
        assert_eq!(
            p.work,
            [Work::Drill {
                at: (100.0, 100.0),
                diameter: 8.0,
                tool: 2
            }]
        );
        assert_eq!(p.alternatives.len(), 1);
        // A thread without its cutter: the core hole only.
        let tools = [tool(1, ToolKind::Drill, 5.0)];
        let rules = Rules {
            tools: &tools,
            ..rules
        };
        let p = plan(
            &[feature(DrillType::Thread, [6.0, 0.0, 0.0])],
            &rules,
            &mut none,
        );
        assert!(matches!(p.work[..], [Work::Drill { diameter, .. }] if diameter == 5.0));
    }

    #[test]
    fn fins_on_long_rectangle_sides() {
        // MFG-010 AC: a 300 mm side gets two fins, 120 mm one.
        let f = Fins::default();
        assert_eq!((f.count(300.0), f.count(120.0), f.count(80.0)), (2, 1, 0));
        let c = Cutout {
            kind: DrillType::Rectangle,
            subtype: Subtype::Square,
            at: (200.0, 100.0),
            angle: 0.0,
            dimensions: [300.0, 120.0, 0.0],
            outline: String::new(),
            always: false,
        };
        // Two long sides with two fins, two short sides with one.
        assert_eq!(rectangle_fins(&c, &f, 6.0).len(), 6);
        let small = Cutout {
            dimensions: [300.0, 15.0, 0.0],
            ..c
        };
        assert!(
            rectangle_fins(&small, &f, 6.0).is_empty(),
            "shorter side under 20"
        );
    }

    #[test]
    fn a_piece_on_two_fins_only_gets_four() {
        // MFG-010: one fin on each of two parallel sides and none on the others would let
        // the piece tip out.
        let of = |w: f64, h: f64| {
            let c = feature(DrillType::Rectangle, [w, h, 0.0]).cutout;
            rectangle_fins(&c, &Fins::default(), 6.0).len()
        };
        assert_eq!((of(200.0, 50.0), of(50.0, 200.0)), (4, 4));
        assert_eq!(
            (of(200.0, 200.0), of(300.0, 50.0), of(90.0, 90.0)),
            (4, 4, 0)
        );
    }

    #[test]
    fn fins_are_reworked_by_a_second_program() {
        // MFG-010: first a smaller cut-out with fins, then the exact one where they stood.
        let tools = [tool(1, ToolKind::Drill, 7.0), {
            let mut t = tool(2, ToolKind::MillingCutter, 6.0);
            t.pilot = 1;
            t
        }];
        let fins = Fins {
            rework: Some(Rework {
                thickness: 0.5,
                ..Rework::default()
            }),
            ..Fins::default()
        };
        let selection = Selection::default();
        let rules = rules_of(&tools, &selection, &fins);
        let small = feature(DrillType::Rectangle, [60.0, 60.0, 0.0]);
        let large = feature(DrillType::Rectangle, [200.0, 200.0, 0.0]);
        let p = plan(&[small, large], &rules, &mut none);
        assert_eq!(p.rework.len(), 1);
        let r = &p.rework[0];
        assert_eq!((r.of, r.places.len()), (1, 4));
        assert_eq!(r.contour[0], (0.0, 0.0, 0.0));
        let Work::Mill(m) = &p.work[1] else {
            panic!("{p:?}")
        };
        assert_eq!(m.contour[0], (0.5, 0.5, 0.0));
        // The 7 mm drill keeps 3.5 mm off the edge: four fins and the start.
        let (number, holes) = m.pilots.as_ref().unwrap();
        assert_eq!((*number, holes.len()), (1, 5));
        assert!((holes[0].1 - 4.0).abs() < 1e-9, "{holes:?}");
        // The machine's own rework needs the newest format, no thickness and Z high 6 mm.
        let mut s = PerforexScheme::bc();
        let mut check = |thickness: f64, z_high: f64, format: BcFormat| {
            s.tools[1].z_high = z_high;
            s.format = format.code();
            s.fins.rework = Some(Rework {
                thickness,
                m50: true,
                ..Rework::default()
            });
            s.check().is_ok()
        };
        assert!(check(0.0, 6.0, BcFormat::WindowsFrom19));
        assert!(!check(0.1, 6.0, BcFormat::WindowsFrom19));
        assert!(!check(0.0, 5.0, BcFormat::WindowsFrom19));
        assert!(!check(0.0, 6.0, BcFormat::Dos));
    }

    #[test]
    fn a_cutter_is_for_its_materials() {
        // MFG-007: from 1.9x each milling cutter names the materials it is for.
        let mut s = PerforexScheme::bc();
        s.format = BcFormat::WindowsFrom19.code();
        s.tools[1].materials = vec!["Steel".into(), String::new()];
        let hole = [feature(DrillType::Rectangle, [60.0, 60.0, 0.0])];
        assert_eq!(plan(&hole, &s.rules(0), &mut none).work.len(), 1);
        assert_eq!(plan(&hole, &s.rules(1), &mut none).not_exported.len(), 1);
        s.format = BcFormat::Dos.code();
        assert_eq!(plan(&hole, &s.rules(1), &mut none).work.len(), 1);
    }

    #[test]
    fn a_user_outline_is_milled_as_its_record_says() {
        // MD-058, MFG-006: the record's start point, cutter, fin and drill hole, turned and
        // moved with the cut-out; without a record it is milled like a standard one.
        use crate::outline::{Approach, Element, Kind, NcRecord};
        let mut o = Outline::new(Kind::Nc);
        o.elements.push(Element::Rectangle {
            corner: pt(0.0, 0.0),
            width: 100.0,
            height: 50.0,
        });
        o.origin = pt(50.0, 0.0);
        let record = NcRecord {
            machine: "perforex_bc".into(),
            description: String::new(),
            cutter: 6.0,
            approach: Approach::TangentialArc,
            start: pt(20.0, 0.0),
            drills: vec![(pt(50.0, 25.0), 5.0)],
            fins: vec![Fin {
                at: pt(60.0, 0.0),
                width: 4.0,
            }],
        };
        crate::outline::add_record(&mut o, record).unwrap();
        let tools = [
            tool(1, ToolKind::Drill, 5.0),
            tool(2, ToolKind::MillingCutter, 4.0),
            tool(3, ToolKind::MillingCutter, 6.0),
        ];
        let (selection, fins) = (Selection::default(), Fins::default());
        let mut rules = rules_of(&tools, &selection, &fins);
        let mut f = feature(DrillType::Outline, [0.0; 3]);
        f.cutout.angle = 90.0;
        f.cutout.outline = "Window".into();
        let run = |rules: &Rules<'_>, o: &Outline| {
            plan(std::slice::from_ref(&f), rules, &mut |_| Some(o.clone()))
        };
        let p = run(&rules, &o);
        let m = milled(&p);
        assert_eq!(m.tool, 3);
        // 30 mm left of the origin, turned a quarter: 30 mm below.
        assert!((m.start.0 - 100.0).abs() < 1e-9 && (m.start.1 - 70.0).abs() < 1e-9);
        assert!((m.fins[0].at.y - 110.0).abs() < 1e-9, "{:?}", m.fins);
        assert!(matches!(p.work[0], Work::Drill { at, .. } if (at.0 - 75.0).abs() < 1e-9));
        // The scheme's own distance to the next corner, and a cutter the machine lacks.
        rules.start_distance = 25.0;
        assert_eq!(run(&rules, &o).not_exported.len(), 1);
        rules.start_distance = 2.0;
        rules.tools = &tools[..2];
        assert!(run(&rules, &o).not_exported[0].contains("6 mm milling cutter"));
        rules.machine = "steinhauer";
        assert_eq!(milled(&run(&rules, &o)).tool, 2);
    }

    #[test]
    fn field_values_fit_their_format_and_materials_their_count() {
        // MFG-011 AC: a 40-character project name is 25 in the DOS format.
        let name = "A".repeat(40);
        let (v, msg) = fit(Field::MainProgramName, BcFormat::Dos, &name).unwrap();
        assert_eq!(v.len(), 25);
        assert!(msg.is_some());
        assert!(fit(Field::OrderCustomer, BcFormat::Dos, "x").is_none());
        // MFG-007 AC: a fourth material in "from 1.9x"; DOS only three.
        let mut s = PerforexScheme::bc();
        s.materials.push("Copper".into());
        assert!(s.check().is_ok());
        s.format = BcFormat::Dos.code();
        assert!(s.check().is_err());
    }

    #[test]
    fn laser_pierce_points_and_decimal_commas() {
        // MFG-012 AC: with 3 mm the pierce point lies 3 mm inside the contour.
        let square = [
            (0.0, 0.0, 0.0),
            (40.0, 0.0, 0.0),
            (40.0, 40.0, 0.0),
            (0.0, 40.0, 0.0),
        ];
        assert_eq!(pierce_point(&square, 3.0), Some((20.0, 3.0)));
        // MFG-013 AC: decimal comma writes 12,5.
        assert_eq!(Decimal::Comma.number(12.5), "12,5");
        assert_eq!(Decimal::Point.number(12.5), "12.5");
    }
}
