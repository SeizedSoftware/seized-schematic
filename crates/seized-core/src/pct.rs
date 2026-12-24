//! PCT loops (T7.25, ADR-0113; spec PRE-007, PRE-008, PRE-039, PRE-040, NEWS-020): the
//! composed loop designation, the measurand and processing function identifier lists,
//! numbering by identifying components, and the uniqueness check.

use serde::{Deserialize, Serialize};

use crate::command::Change;
use crate::format::Choice;
use crate::object::{Document, Object, ObjectId};
use crate::segments::{self as sg, Basic, Definition};
use crate::settings::Settings;
use crate::value::Value;

/// The designation components of loops and loop functions (catalog properties).
pub const FACILITY_KEY: &str = "technical_facility";
pub const MEASURAND_KEY: &str = "measurand";
/// Processing function letters, several separated by commas.
pub const PROCESSING_KEY: &str = "processing_function";
pub const NUMBER_KEY: &str = "number";

/// The identifier lists (PRE-039): JSON rows of identifier and description.
pub const MEASURANDS_SETTING: &str = "project.pre_planning.pct.measurands";
pub const PROCESSING_SETTING: &str = "project.pre_planning.pct.processing_functions";
/// The numbering settings (PRE-040, NEWS-020).
pub const IDENTIFYING_SETTINGS: [&str; 3] = [
    "project.pre_planning.pct.identifying_facility",
    "project.pre_planning.pct.identifying_measurand",
    "project.pre_planning.pct.identifying_processing",
];
pub const FUNCTION_IDENTIFYING_SETTINGS: [&str; 3] = [
    "project.pre_planning.pct.function_identifying_facility",
    "project.pre_planning.pct.function_identifying_measurand",
    "project.pre_planning.pct.function_identifying_processing",
];
pub const TRANSFER_SETTING: &str = "project.pre_planning.pct.transfer_number";
pub const UNIQUE_LEVEL_SETTING: &str = "project.pre_planning.pct.unique_level";
pub const FUNCTIONS_IDENTICAL_SETTING: &str = "project.pre_planning.pct.functions_identical";
pub const LEADING_ZEROS_SETTING: &str = "project.pre_planning.pct.leading_zeros";

/// The PCT type of a loop (PRE-044): its implementation and activation site.
pub const IMPLEMENTATION_KEY: &str = "implementation";
pub const SITE_KEY: &str = "activation_site";

crate::format::choice_enum!(
    /// The rows of the PCT type matrix (PRE-044).
    Implementation {
        General = 0 => "General",
        ControlSystem = 1 => "Control system",
        ProcessComputer = 2 => "Process computer",
        Plc = 3 => "PLC",
    }
);

crate::format::choice_enum!(
    /// The columns of the PCT type matrix (PRE-044).
    Site {
        OnSite = 0 => "On-site",
        MeasuringStation = 1 => "Measuring station",
        ControlRoom = 2 => "Control room",
        MeasuringStationHidden = 3 => "Measuring station, not visible",
        ControlRoomHidden = 4 => "Control room, not visible",
    }
);

/// The PCT type of loop `o`, its matrix cell.
pub fn pct_type(o: &Object) -> (Implementation, Site) {
    let code = |k: &str| o.get(k).and_then(Value::as_int).unwrap_or(0);
    (
        Implementation::from_code(code(IMPLEMENTATION_KEY)),
        Site::from_code(code(SITE_KEY)),
    )
}

/// The cell's symbol number in the matrix (PRE-044): rows of five, from 1.
pub fn symbol_number(t: (Implementation, Site)) -> u32 {
    1 + t.0.code() as u32 * 5 + t.1.code() as u32
}

/// The PCT type of matrix cell `number`.
pub fn type_of_number(number: u32) -> Option<(Implementation, Site)> {
    let k = i64::from(number.checked_sub(1)?);
    (k < 20).then(|| (Implementation::from_code(k / 5), Site::from_code(k % 5)))
}

/// The name of PCT type `t`, as the matrix heads its row and column.
pub fn type_name(t: (Implementation, Site)) -> String {
    format!("{}, {}", t.0.name(), t.1.name())
}

/// The symbol library a placement of a loop is drawn from; none: the delivered one.
pub const LIBRARY_KEY: &str = "pct_symbol_library";

/// The layer the texts of placement `o` of a loop, or of a loop `function`, stand on when it
/// is drawn from the half-size library (NEWS-026); none: the placement's own.
pub fn text_layer(o: &Object, function: bool) -> Option<i64> {
    let half = library_of(o) == crate::symbol_starter::PCT_HALF_NAME;
    half.then_some(if function {
        crate::layers::PCT_FUNCTION_HALF_TEXTS
    } else {
        crate::layers::PCT_LOOP_HALF_TEXTS
    })
}

/// The library placement `o` takes its symbols from.
pub fn library_of(o: &Object) -> &str {
    match o.text(LIBRARY_KEY) {
        "" => crate::symbol_starter::PCT_NAME,
        name => name,
    }
}

/// The symbol library `library` of the project has for PCT type `t`.
pub fn symbol(
    doc: &Document,
    library: &str,
    t: (Implementation, Site),
) -> Option<std::rc::Rc<crate::symbol::Symbol>> {
    use crate::project_symbols as ps;
    let lib = ps::libraries(doc).into_iter().find(|l| l.name == library)?;
    doc.children(lib.id)
        .filter(|o| o.class == ps::SYMBOL_CLASS)
        .filter_map(ps::parsed)
        .find(|s| s.pct_type == Some(symbol_number(t)))
}

/// What a loop of PCT type `t` shows in the box `r` (PRE-044): the symbol of `library`
/// fitted into it, or the delivered graphic where the project lacks that symbol.
pub fn drawn_symbol(
    doc: &Document,
    library: &str,
    t: (Implementation, Site),
    r: &seized_geom::Rect,
) -> Vec<seized_geom::Shape> {
    let variant = symbol(doc, library, t).and_then(|s| {
        let v = s.default_variant(None);
        s.variants.get(&v).cloned()
    });
    let Some(v) = variant.filter(|v| !v.shapes.is_empty()) else {
        return instrument_shapes(t, r);
    };
    let bounds = v
        .shapes
        .iter()
        .map(|s| s.bounds())
        .reduce(|a, b| a.union(b))
        .expect("a symbol with shapes");
    let size = bounds.width().max(bounds.height()).max(0.1);
    let factor = r.width().min(r.height()).max(0.2) / size;
    let to = seized_geom::Transform::translate(r.center() - bounds.center())
        .then(seized_geom::Transform::scale(factor, r.center()));
    v.shapes.iter().map(|s| s.transform(&to)).collect()
}

/// The instrument symbol of PCT type `t` drawn into `r` (PRE-044, after ISA 5.1 and
/// EN 62424): a circle for a general instrument, inside a square for a control system, a
/// hexagon for a process computer, a diamond inside a square for a PLC; no line on site, a
/// line across for the control room, two for a measuring station, dashed where not visible.
pub fn instrument_shapes(
    t: (Implementation, Site),
    r: &seized_geom::Rect,
) -> Vec<seized_geom::Shape> {
    use seized_geom::{Point, Shape};
    let c = Point::new((r.min.x + r.max.x) / 2.0, (r.min.y + r.max.y) / 2.0);
    let h = ((r.max.x - r.min.x).min(r.max.y - r.min.y) / 2.0).max(0.1);
    let square = || Shape::Rectangle {
        corner: Point::new(c.x - h, c.y - h),
        width: 2.0 * h,
        height: 2.0 * h,
        angle: 0.0,
    };
    let polygon = |pts: Vec<Point>| Shape::Polyline {
        points: pts,
        closed: true,
        bulges: Vec::new(),
    };
    let mut out = match t.0 {
        Implementation::General => vec![Shape::Circle {
            center: c,
            radius: h,
        }],
        Implementation::ControlSystem => vec![
            square(),
            Shape::Circle {
                center: c,
                radius: h,
            },
        ],
        Implementation::ProcessComputer => vec![polygon(
            (0..6)
                .map(|k| {
                    let a = std::f64::consts::PI / 3.0 * k as f64;
                    Point::new(c.x + h * a.cos(), c.y + h * a.sin())
                })
                .collect(),
        )],
        Implementation::Plc => vec![
            square(),
            polygon(vec![
                Point::new(c.x, c.y + h),
                Point::new(c.x + h, c.y),
                Point::new(c.x, c.y - h),
                Point::new(c.x - h, c.y),
            ]),
        ],
    };
    let (rows, dashed): (&[f64], bool) = match t.1 {
        Site::OnSite => (&[], false),
        Site::ControlRoom => (&[0.0], false),
        Site::MeasuringStation => (&[0.08, -0.08], false),
        Site::ControlRoomHidden => (&[0.0], true),
        Site::MeasuringStationHidden => (&[0.08, -0.08], true),
    };
    for dy in rows {
        let y = c.y + dy * h;
        if dashed {
            // Five dashes with four gaps across the width.
            let step = 2.0 * h / 9.0;
            for k in (0..9).step_by(2) {
                let x = c.x - h + step * k as f64;
                out.push(Shape::Line {
                    a: Point::new(x, y),
                    b: Point::new(x + step, y),
                });
            }
        } else {
            out.push(Shape::Line {
                a: Point::new(c.x - h, y),
                b: Point::new(c.x + h, y),
            });
        }
    }
    out
}

/// The flags of a loop or consumer shown by a marker at its placements (PRE-007).
pub const MARKERS: [&str; 3] = ["relevant_to_safety", "gmp_relevant", "quality_relevant"];

/// The marker of flag `kind` of [`MARKERS`], `side` mm wide, its upper left corner at `at`.
pub fn marker_shape(kind: usize, at: seized_geom::Point, side: f64) -> seized_geom::Shape {
    use seized_geom::{Point, Shape};
    let (x, top) = (at.x, at.y);
    match kind {
        0 => Shape::Polyline {
            points: vec![
                Point::new(x, top),
                Point::new(x + side, top),
                Point::new(x + side / 2.0, top - side),
            ],
            closed: true,
            bulges: Vec::new(),
        },
        1 => Shape::Rectangle {
            corner: Point::new(x, top - side),
            width: side,
            height: side,
            angle: 0.0,
        },
        _ => Shape::Circle {
            center: Point::new(x + side / 2.0, top - side / 2.0),
            radius: side / 2.0,
        },
    }
}

/// The markers of segment `o` drawn beside its placement `r` (PRE-007, after EN 62424), one
/// below the other: a triangle on its tip for safety, a square for GMP, a circle for quality.
pub fn marker_shapes(o: &Object, r: &seized_geom::Rect) -> Vec<seized_geom::Shape> {
    use seized_geom::Point;
    let set = MARKERS
        .iter()
        .enumerate()
        .filter(|(_, k)| matches!(o.get(k), Some(Value::Bool(true))));
    let side = ((r.max.y - r.min.y) / 4.0).clamp(1.5, 4.0);
    set.enumerate()
        .map(|(row, (kind, _))| {
            let x = r.max.x + side / 2.0;
            let top = r.max.y - row as f64 * side * 1.4;
            marker_shape(kind, Point::new(x, top), side)
        })
        .collect()
}

/// A row of an identifier list (PRE-039).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Identifier {
    pub identifier: String,
    #[serde(default)]
    pub description: String,
}

/// Why `rows` cannot be a list of processing functions (`letters`) or measurands
/// (PRE-039): processing functions are letters, and none is listed twice.
pub fn identifiers_problem(rows: &[Identifier], letters: bool) -> Option<&'static str> {
    let given: Vec<&str> = rows
        .iter()
        .map(|r| r.identifier.trim())
        .filter(|t| !t.is_empty())
        .collect();
    let letter = |t: &str| t.chars().count() == 1 && t.chars().all(char::is_alphabetic);
    if letters && !given.iter().all(|t| letter(t)) {
        return Some("A processing function is one letter");
    }
    (1..given.len())
        .any(|k| given[..k].contains(&given[k]))
        .then_some("The identifier is in the list already")
}

/// The rows of an identifier list setting's text.
pub fn identifiers(text: &str) -> Vec<Identifier> {
    serde_json::from_str(text).unwrap_or_default()
}

/// The setting's text for `rows`.
pub fn identifiers_text(rows: &[Identifier]) -> String {
    serde_json::to_string(rows).expect("identifiers serialize")
}

/// A designation component that can identify in numbering (PRE-040).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Component {
    Facility,
    Measurand,
    Processing,
}

impl Component {
    pub const ALL: [Component; 3] = [
        Component::Facility,
        Component::Measurand,
        Component::Processing,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Component::Facility => FACILITY_KEY,
            Component::Measurand => MEASURAND_KEY,
            Component::Processing => PROCESSING_KEY,
        }
    }
}

/// The numbering settings (PRE-040, NEWS-020).
#[derive(Debug, Clone, PartialEq)]
pub struct Numbering {
    pub identifying: Vec<Component>,
    pub function_identifying: Vec<Component>,
    pub transfer: bool,
    /// Duplicates allowed in different branches at this tree level; 0: unique project-wide.
    pub unique_level: i64,
    pub functions_identical: bool,
    pub leading_zeros: bool,
}

impl Default for Numbering {
    fn default() -> Self {
        Numbering {
            identifying: Vec::new(),
            function_identifying: Vec::new(),
            transfer: true,
            unique_level: 0,
            functions_identical: false,
            leading_zeros: true,
        }
    }
}

impl Numbering {
    pub fn from_settings(s: &Settings) -> Numbering {
        let on = |settings: &[&str; 3]| {
            Component::ALL
                .into_iter()
                .zip(settings)
                .filter(|(_, k)| s.bool(k))
                .map(|(c, _)| c)
                .collect()
        };
        Numbering {
            identifying: on(&IDENTIFYING_SETTINGS),
            function_identifying: on(&FUNCTION_IDENTIFYING_SETTINGS),
            transfer: s.bool(TRANSFER_SETTING),
            unique_level: s.int(UNIQUE_LEVEL_SETTING),
            functions_identical: s.bool(FUNCTIONS_IDENTICAL_SETTING),
            leading_zeros: s.bool(LEADING_ZEROS_SETTING),
        }
    }
}

/// Whether `o` is a PCT loop, a loop function, or neither.
pub fn is_loop(doc: &Document, o: &Object) -> bool {
    sg::basic_of(doc, o) == Some(Basic::PctLoop)
}

pub fn is_loop_function(doc: &Document, o: &Object) -> bool {
    sg::basic_of(doc, o) == Some(Basic::PctLoopFunction)
}

/// The processing function letters of `o`, joined (`I, C` gives `IC`).
pub fn processing(o: &Object) -> String {
    o.text(PROCESSING_KEY)
        .split(',')
        .map(str::trim)
        .collect::<Vec<_>>()
        .concat()
}

/// The components of a designation in their usual order (PRE-007).
pub const ORDER: [&str; 4] = [FACILITY_KEY, MEASURAND_KEY, NUMBER_KEY, PROCESSING_KEY];

/// The designation the components of `o` compose (PRE-007): technical facility, measurand,
/// number and processing functions, or in the order of its definition, the non-empty ones
/// joined by blanks: `T 1 IC`; by the definition without the one before the number: `T1 IC`.
pub fn compose(doc: &Document, o: &Object) -> String {
    let d = sg::definition_of(doc, o).map(Definition::of);
    let (order, no_blank) = d.map_or_else(Default::default, |d| {
        (d.config.pct_order, d.no_blank_before_number)
    });
    let mut keys: Vec<&str> = ORDER.to_vec();
    // Stable: what the definition does not name keeps its usual place behind the others.
    keys.sort_by_key(|k| order.iter().position(|x| x == k).unwrap_or(usize::MAX));
    let mut out = String::new();
    for k in keys {
        let v = if k == PROCESSING_KEY {
            processing(o)
        } else {
            o.text(k).trim().to_string()
        };
        if v.is_empty() {
            continue;
        }
        if !out.is_empty() && !(no_blank && k == NUMBER_KEY) {
            out.push(' ');
        }
        out.push_str(&v);
    }
    out
}

/// The change writing `o`'s composed designation, if it differs.
pub fn designation_change(doc: &Document, o: &Object) -> Option<Change> {
    let d = compose(doc, o);
    (o.text(sg::DESIGNATION_KEY) != d)
        .then(|| Change::set(o.id, sg::DESIGNATION_KEY, Value::Text(d)))
}

/// The value of `o`'s identifying components (the numbering group).
fn group_key(o: &Object, identifying: &[Component]) -> Vec<String> {
    identifying
        .iter()
        .map(|c| match c {
            Component::Processing => processing(o),
            c => o.text(c.key()).trim().to_string(),
        })
        .collect()
}

/// The loop above loop function `f`, across planning objects between them (NEWS-020).
pub fn loop_of<'a>(doc: &'a Document, f: &Object) -> Option<&'a Object> {
    let mut at = f.parent.and_then(|p| doc.get(p));
    while let Some(x) = at.filter(|x| x.class == sg::CLASS) {
        if is_loop(doc, x) {
            return Some(x);
        }
        at = x.parent.and_then(|p| doc.get(p));
    }
    None
}

/// Number PCT loops (PRE-040): the changes giving loops and loop functions `ids` the next
/// free numbers of their groups, and loop functions their loop's number when transferred;
/// designations follow.
pub fn number(doc: &Document, ids: &[ObjectId], n: &Numbering) -> Vec<Change> {
    let mut scratch = doc.clone();
    let mut out = Vec::new();
    for id in ids {
        let Some(o) = scratch.get(*id).cloned() else {
            continue;
        };
        let function = is_loop_function(&scratch, &o);
        if !function && !is_loop(&scratch, &o) {
            continue;
        }
        let value = if function && n.transfer {
            loop_of(&scratch, &o).map(|l| l.text(NUMBER_KEY).to_string())
        } else {
            let identifying = if function {
                &n.function_identifying
            } else {
                &n.identifying
            };
            let key = group_key(&o, identifying);
            let taken: Vec<f64> = scratch
                .of_class(sg::CLASS)
                .filter(|x| x.id != o.id && is_loop_function(&scratch, x) == function)
                .filter(|x| function || is_loop(&scratch, x))
                .filter(|x| group_key(x, identifying) == key)
                // Below one segment of the unique level only (PRE-040).
                .filter(|x| {
                    function
                        || scope(&scratch, x, n.unique_level) == scope(&scratch, &o, n.unique_level)
                })
                .filter_map(|x| x.text(NUMBER_KEY).trim().parse().ok())
                .collect();
            // PRE-040: start value and increment are the definition's.
            let c = sg::definition_of(&scratch, &o)
                .map(Definition::of)
                .map(|d| d.config.counting)
                .unwrap_or_default();
            let step = if c.increment == 0.0 { 1.0 } else { c.increment };
            let mut k = c.start;
            while taken.iter().any(|t| (t - k).abs() < 1e-6) {
                k += step;
            }
            Some(c.write(k, o.text(NUMBER_KEY).trim(), n.leading_zeros))
        };
        let Some(value) = value else { continue };
        let mut steps = Vec::new();
        if o.text(NUMBER_KEY) != value {
            steps.push(Change::set(o.id, NUMBER_KEY, Value::Text(value)));
        }
        crate::compress::apply_all(&mut scratch, &steps);
        if let Some(c) = scratch
            .get(o.id)
            .and_then(|o| designation_change(&scratch, o))
        {
            crate::compress::apply_to(&mut scratch, &c);
            steps.push(c);
        }
        out.extend(steps);
    }
    out
}

/// Number PCT loops on segments `ids` and their branches (PRE-040): loops first, so their
/// functions can take the new numbers.
pub fn number_branch(doc: &Document, ids: &[ObjectId], n: &Numbering) -> Vec<Change> {
    let all = crate::planning_update::with_descendants(doc, ids);
    let (loops, functions): (Vec<ObjectId>, Vec<ObjectId>) = all
        .into_iter()
        .filter(|id| {
            doc.get(*id)
                .is_some_and(|o| is_loop(doc, o) || is_loop_function(doc, o))
        })
        .partition(|id| doc.get(*id).is_some_and(|o| is_loop(doc, o)));
    // In the order they were made (ids are time-ordered): numbers follow creation.
    let (mut loops, mut functions) = (loops, functions);
    loops.sort();
    functions.sort();
    let mut scratch = doc.clone();
    let mut out = number(&scratch, &loops, n);
    crate::compress::apply_all(&mut scratch, &out);
    out.extend(number(&scratch, &functions, n));
    out
}

/// The tree level of segment `o` (1: a top segment).
fn level(doc: &Document, o: &Object) -> i64 {
    sg::chain(doc, o).len() as i64
}

/// Where a duplicate of `o` counts (PRE-040): the ancestor at the unique level, or the
/// whole project.
fn scope(doc: &Document, o: &Object, unique_level: i64) -> Option<ObjectId> {
    if unique_level <= 0 {
        return None;
    }
    sg::chain(doc, o)
        .into_iter()
        .find(|s| level(doc, s) == unique_level)
        .map(|s| s.id)
}

/// Whether another loop of the scope, or loop function, has the designation of `id`
/// (PRE-040).
pub fn is_taken(doc: &Document, id: ObjectId, n: &Numbering) -> bool {
    let Some(o) = doc.get(id) else { return false };
    let function = is_loop_function(doc, o);
    if function && n.functions_identical {
        return false;
    }
    let level = if function { 0 } else { n.unique_level };
    doc.of_class(sg::CLASS).any(|x| {
        x.id != id
            && x.text(sg::DESIGNATION_KEY) == o.text(sg::DESIGNATION_KEY)
            && (is_loop(doc, x) && !function || is_loop_function(doc, x) && function)
            && scope(doc, x, level) == scope(doc, o, level)
    })
}

/// Loops (`functions` false) or loop functions with the same designation in the same scope
/// (PRE-040): each duplicate after the first, with the first.
pub fn duplicates<'a>(
    doc: &'a Document,
    n: &Numbering,
    functions: bool,
) -> Vec<(&'a Object, ObjectId)> {
    if functions && n.functions_identical {
        return Vec::new();
    }
    let level = if functions { 0 } else { n.unique_level };
    let mut items: Vec<&Object> = doc
        .of_class(sg::CLASS)
        .filter(|o| {
            if functions {
                is_loop_function(doc, o)
            } else {
                is_loop(doc, o)
            }
        })
        .collect();
    items.sort_by_key(|o| o.id);
    let mut seen: Vec<((Option<ObjectId>, String), ObjectId)> = Vec::new();
    let mut out = Vec::new();
    for o in items {
        let d = o.text(sg::DESIGNATION_KEY).trim().to_string();
        if d.is_empty() {
            continue;
        }
        let key = (scope(doc, o, level), d);
        if let Some((_, first)) = seen.iter().find(|(k, _)| *k == key) {
            out.push((o, *first));
        } else {
            seen.push((key, o.id));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Session;
    use crate::props::{PropertyRegistry, class};

    fn project() -> (Session, ObjectId) {
        let root = Object::new(class::PROJECT);
        let root_id = root.id;
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        s.commit_system("p", vec![Change::Insert(root)]).unwrap();
        let ch = sg::ensure_builtin(&s.doc, root_id);
        s.commit_system("defs", ch).unwrap();
        (s, root_id)
    }

    fn segment(s: &mut Session, parent: ObjectId, kind: Basic, d: &str) -> ObjectId {
        let (id, ch) = sg::new_segment(&s.doc, parent, &kind.builtin_name(), d).unwrap();
        s.commit("seg", vec![ch]).unwrap();
        id
    }

    fn set(s: &mut Session, id: ObjectId, values: &[(&str, &str)]) {
        let ch: Vec<Change> = values
            .iter()
            .map(|(k, v)| Change::set(id, k, Value::Text(v.to_string())))
            .collect();
        s.commit("v", ch).unwrap();
        if let Some(c) = designation_change(&s.doc, s.doc.get(id).unwrap()) {
            s.commit("d", vec![c]).unwrap();
        }
    }

    #[test]
    fn plc_control_room_gives_its_matrix_symbol() {
        // PRE-044 acceptance: type "PLC / control room" draws the matrix cell's symbol.
        let (mut s, root) = project();
        let area = segment(&mut s, root, Basic::StructureSegment, "A1");
        let l = segment(&mut s, area, Basic::PctLoop, "T1");
        s.commit(
            "type",
            vec![
                Change::set(
                    l,
                    IMPLEMENTATION_KEY,
                    Value::Int(Implementation::Plc.code()),
                ),
                Change::set(l, SITE_KEY, Value::Int(Site::ControlRoom.code())),
            ],
        )
        .unwrap();
        let t = pct_type(s.doc.get(l).unwrap());
        assert_eq!(t, (Implementation::Plc, Site::ControlRoom));
        assert_eq!(symbol_number(t), 18);
        let r = seized_geom::Rect {
            min: seized_geom::Point::new(0.0, 0.0),
            max: seized_geom::Point::new(10.0, 10.0),
        };
        let shapes = instrument_shapes(t, &r);
        use seized_geom::Shape;
        assert!(matches!(shapes[0], Shape::Rectangle { .. }), "the square");
        assert!(
            matches!(&shapes[1], Shape::Polyline { points, .. } if points.len() == 4),
            "the diamond"
        );
        assert_eq!(
            shapes
                .iter()
                .filter(|x| matches!(x, Shape::Line { .. }))
                .count(),
            1,
            "one solid line: control room"
        );
        // Every cell differs from every other.
        let mut all = Vec::new();
        for i in Implementation::ALL {
            for site in Site::ALL {
                let shapes = format!("{:?}", instrument_shapes((*i, *site), &r));
                assert!(!all.contains(&shapes));
                all.push(shapes);
            }
        }
        assert_eq!(all.len(), 20);
    }

    #[test]
    fn a_loop_has_its_full_designation() {
        // PRE-007 acceptance.
        let (mut s, root) = project();
        let area = segment(&mut s, root, Basic::StructureSegment, "A1");
        let l = segment(&mut s, area, Basic::PctLoop, "");
        set(
            &mut s,
            l,
            &[
                (MEASURAND_KEY, "T"),
                (NUMBER_KEY, "1"),
                (PROCESSING_KEY, "I, C"),
            ],
        );
        let o = s.doc.get(l).unwrap();
        assert_eq!(o.text(sg::DESIGNATION_KEY), "T 1 IC");
        assert_eq!(sg::full_designation(&s.doc, o), "A1 T 1 IC");
        // The definition orders the components and leaves the blank out.
        let def = sg::definition_of(&s.doc, o).unwrap();
        let mut d = Definition::of(def);
        d.no_blank_before_number = true;
        d.config.pct_order = vec![MEASURAND_KEY.into(), PROCESSING_KEY.into()];
        let ch = sg::set_definition(&s.doc, def.id, &d);
        s.commit("def", ch).unwrap();
        assert_eq!(compose(&s.doc, s.doc.get(l).unwrap()), "T IC1");
    }

    #[test]
    fn no_loop_function_below_a_structure_segment() {
        // PRE-008 acceptance.
        let (mut s, root) = project();
        let area = segment(&mut s, root, Basic::StructureSegment, "A1");
        let function = Basic::PctLoopFunction.builtin_name();
        assert!(sg::insert_problem(&s.doc, area, &function).is_some());
        let l = segment(&mut s, area, Basic::PctLoop, "T1");
        assert!(sg::insert_problem(&s.doc, l, &function).is_none());
        // Containers only below structure segments and containers.
        let container = Basic::Container.builtin_name();
        assert!(sg::insert_problem(&s.doc, l, &container).is_some());
        assert!(sg::insert_problem(&s.doc, area, &container).is_none());
    }

    #[test]
    fn level_two_uniqueness_allows_duplicates_in_other_branches_only() {
        // PRE-040 acceptance.
        let (mut s, root) = project();
        let a = segment(&mut s, root, Basic::StructureSegment, "A");
        let b1 = segment(&mut s, a, Basic::StructureSegment, "B1");
        let b2 = segment(&mut s, a, Basic::StructureSegment, "B2");
        for parent in [b1, b2] {
            let l = segment(&mut s, parent, Basic::PctLoop, "");
            set(&mut s, l, &[(MEASURAND_KEY, "T"), (NUMBER_KEY, "3")]);
        }
        let n = Numbering {
            unique_level: 2,
            ..Default::default()
        };
        assert!(
            duplicates(&s.doc, &n, false).is_empty(),
            "different level-2 branches"
        );
        let project_wide = Numbering::default();
        assert_eq!(duplicates(&s.doc, &project_wide, false).len(), 1);
        // A second T 3 below B1 is a duplicate even at level 2.
        let l = segment(&mut s, b1, Basic::PctLoop, "");
        set(&mut s, l, &[(MEASURAND_KEY, "T"), (NUMBER_KEY, "3")]);
        let d = duplicates(&s.doc, &n, false);
        assert_eq!(d.len(), 1);
        assert_eq!(d[0].0.id, l);
    }

    #[test]
    fn functions_number_by_measurand_apart_from_their_loop() {
        // NEWS-020 acceptance: number + measurand identify; "T" functions count 1, 2, 3
        // apart from "P".
        let (mut s, root) = project();
        let area = segment(&mut s, root, Basic::StructureSegment, "A1");
        let l = segment(&mut s, area, Basic::PctLoop, "");
        set(&mut s, l, &[(MEASURAND_KEY, "F"), (NUMBER_KEY, "7")]);
        let mut ids = Vec::new();
        for m in ["T", "P", "T", "T", "P"] {
            let f = segment(&mut s, l, Basic::PctLoopFunction, "");
            set(&mut s, f, &[(MEASURAND_KEY, m)]);
            ids.push(f);
        }
        let n = Numbering {
            transfer: false,
            function_identifying: vec![Component::Measurand],
            ..Default::default()
        };
        let ch = number(&s.doc, &ids, &n);
        s.commit("number", ch).unwrap();
        let numbers: Vec<String> = ids
            .iter()
            .map(|id| {
                s.doc
                    .get(*id)
                    .unwrap()
                    .text(sg::DESIGNATION_KEY)
                    .to_string()
            })
            .collect();
        assert_eq!(numbers, ["T 1", "P 1", "T 2", "T 3", "P 2"]);
        // Transferred, every function takes the loop's number.
        let ch = number(&s.doc, &ids, &Numbering::default());
        s.commit("transfer", ch).unwrap();
        assert!(
            ids.iter()
                .all(|id| s.doc.get(*id).unwrap().text(NUMBER_KEY) == "7")
        );
    }

    #[test]
    fn markers_are_drawn_for_what_is_relevant() {
        // PRE-007: one marker each, beside the placement, none on top of another.
        let mut o = Object::new(sg::CLASS);
        let r = seized_geom::Shape::Rectangle {
            corner: seized_geom::pt(0.0, 0.0),
            width: 10.0,
            height: 10.0,
            angle: 0.0,
        }
        .bounds();
        assert!(marker_shapes(&o, &r).is_empty());
        for k in MARKERS {
            o.props.insert_raw(k, 0, Value::Bool(true));
        }
        let shapes = marker_shapes(&o, &r);
        assert_eq!(shapes.len(), 3);
        for (a, b) in shapes.iter().zip(&shapes[1..]) {
            assert!(a.bounds().min.x >= 10.0);
            assert!(b.bounds().max.y < a.bounds().min.y, "one below the other");
        }
    }
}
