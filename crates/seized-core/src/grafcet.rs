//! GRAFCET elements (T7.40, ADR-0116; spec GED-088, GED-089): steps, transitions and
//! actions as groups of graphics marked with their kind, steps and transitions linked to
//! the element they follow so the commands keep the alternation.

use seized_geom::{Point, Shape, pt};

use crate::command::Change;
use crate::object::{Document, Object, ObjectId};
use crate::props::class;
use crate::value::Value;

/// The element's kind, on its group.
pub const KIND_KEY: &str = "grafcet_kind";
/// Its variant (initial step, macro step, …).
pub const VARIANT_KEY: &str = "grafcet_variant";
/// The step or transition a transition or step follows in the sequence.
pub const FOLLOWS_KEY: &str = "grafcet_follows";
/// The step an action belongs to.
pub const STEP_KEY: &str = "grafcet_step";

/// The placeholder for a name, condition or action identifier (GED-089): Shift+click edits
/// it in place.
pub const PLACEHOLDER: &str = "*";

/// Step size (mm): a square, as DIN EN 60848 recommends.
pub const STEP: f64 = 10.0;
/// Transition height and bar width (mm).
pub const TRANSITION: f64 = 5.0;
const BAR: f64 = 6.0;
/// Action box (mm), and the connection from its step.
const ACTION: (f64, f64) = (20.0, 10.0);
const ACTION_LINK: f64 = 5.0;

/// A GRAFCET element (GED-088).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Element {
    Step,
    Transition,
    Action,
}

impl Element {
    fn code(self) -> &'static str {
        match self {
            Element::Step => "step",
            Element::Transition => "transition",
            Element::Action => "action",
        }
    }

    fn of_code(s: &str) -> Option<Element> {
        match s {
            "step" => Some(Element::Step),
            "transition" => Some(Element::Transition),
            "action" => Some(Element::Action),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Element::Step => "Step",
            Element::Transition => "Transition",
            Element::Action => "Action",
        }
    }
}

/// The variants Tab cycles through while placing (GED-089).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Variant {
    #[default]
    Normal,
    /// An initial step: a double frame.
    Initial,
    /// A macro step: double lines at top and bottom.
    Macro,
    /// An enclosing step: a frame with corner marks.
    Enclosing,
}

impl Variant {
    pub const STEPS: [Variant; 4] = [
        Variant::Normal,
        Variant::Initial,
        Variant::Macro,
        Variant::Enclosing,
    ];

    fn code(self) -> &'static str {
        match self {
            Variant::Normal => "normal",
            Variant::Initial => "initial",
            Variant::Macro => "macro",
            Variant::Enclosing => "enclosing",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Variant::Normal => "Step",
            Variant::Initial => "Initial step",
            Variant::Macro => "Macro step",
            Variant::Enclosing => "Enclosing step",
        }
    }

    /// The next variant (Tab).
    pub fn next(self) -> Variant {
        let k = Variant::STEPS.iter().position(|v| *v == self).unwrap_or(0);
        Variant::STEPS[(k + 1) % Variant::STEPS.len()]
    }
}

/// The kind of GRAFCET element `o` is, if it is one.
pub fn element_of(o: &Object) -> Option<Element> {
    Element::of_code(o.get(KIND_KEY)?.as_text()?)
}

fn link(o: &Object, key: &str) -> Option<ObjectId> {
    let id = o.get(key)?.as_text()?;
    ObjectId::parse(id)
}

/// The element `o` follows in its sequence.
pub fn follows(o: &Object) -> Option<ObjectId> {
    link(o, FOLLOWS_KEY)
}

/// The step action `o` belongs to.
pub fn step_of(o: &Object) -> Option<ObjectId> {
    link(o, STEP_KEY)
}

/// Whether element `kind` may follow `after` (GED-088): steps and transitions alternate; a
/// sequence starts with a step; an action belongs to a step.
pub fn check_follows(doc: &Document, kind: Element, after: Option<ObjectId>) -> Result<(), String> {
    let prev = match after {
        Some(id) => Some(
            doc.get(id)
                .and_then(element_of)
                .ok_or("The element to follow is no GRAFCET element")?,
        ),
        None => None,
    };
    let expected = match kind {
        Element::Step => Element::Transition,
        Element::Transition | Element::Action => Element::Step,
    };
    match (kind, prev) {
        (Element::Step, None) => Ok(()),
        (_, Some(p)) if p == expected => {
            // A step or transition is followed once: branches are a KNOWN-GAPS row.
            if kind != Element::Action
                && doc.iter().any(|o| {
                    follows(o) == after && element_of(o).is_some_and(|k| k != Element::Action)
                })
            {
                return Err(format!(
                    "That {} is already followed",
                    p.label().to_lowercase()
                ));
            }
            Ok(())
        }
        (_, None) => Err(format!(
            "A {} follows a {}",
            kind.label().to_lowercase(),
            expected.label().to_lowercase()
        )),
        (_, Some(p)) => Err(format!(
            "A {} follows a {}, not a {}",
            kind.label().to_lowercase(),
            expected.label().to_lowercase(),
            p.label().to_lowercase()
        )),
    }
}

fn rect(corner: Point, width: f64, height: f64) -> Shape {
    Shape::Rectangle {
        corner,
        width,
        height,
        angle: 0.0,
    }
}

fn line(a: Point, b: Point) -> Shape {
    Shape::Line { a, b }
}

/// The shapes of `kind` in `variant` hanging from `at` (the top of its link line; for an
/// action, the step's right edge), and where its placeholder text goes.
fn drawing(kind: Element, variant: Variant, at: Point) -> (Vec<Shape>, Point) {
    match kind {
        Element::Step => {
            let corner = pt(at.x - STEP / 2.0, at.y - STEP);
            let mut v = vec![rect(corner, STEP, STEP)];
            match variant {
                Variant::Normal => {}
                Variant::Initial => v.push(rect(
                    pt(corner.x + 1.0, corner.y + 1.0),
                    STEP - 2.0,
                    STEP - 2.0,
                )),
                Variant::Macro => {
                    for y in [at.y - 1.0, at.y - STEP + 1.0] {
                        v.push(line(pt(corner.x, y), pt(corner.x + STEP, y)));
                    }
                }
                Variant::Enclosing => {
                    for (x, y, dx, dy) in [
                        (corner.x, at.y, 2.0, -2.0),
                        (corner.x + STEP, corner.y, -2.0, 2.0),
                    ] {
                        v.push(line(pt(x, y), pt(x + dx, y)));
                        v.push(line(pt(x, y), pt(x, y + dy)));
                    }
                }
            }
            (v, pt(at.x, at.y - STEP / 2.0))
        }
        Element::Transition => {
            let mid = at.y - TRANSITION / 2.0;
            (
                vec![
                    line(at, pt(at.x, at.y - TRANSITION)),
                    line(pt(at.x - BAR / 2.0, mid), pt(at.x + BAR / 2.0, mid)),
                ],
                // The condition to the right of the bar.
                pt(at.x + BAR / 2.0 + 1.0, mid),
            )
        }
        Element::Action => {
            let x = at.x + ACTION_LINK;
            (
                vec![
                    line(at, pt(x, at.y)),
                    rect(pt(x, at.y - ACTION.1 / 2.0), ACTION.0, ACTION.1),
                ],
                pt(x + ACTION.0 / 2.0, at.y),
            )
        }
    }
}

/// Places a GRAFCET element of `kind` on `page` at `at` after `after` (GED-089): refused
/// when it would break the alternation. Returns the element's group.
pub fn place(
    doc: &Document,
    page: ObjectId,
    kind: Element,
    variant: Variant,
    at: Point,
    after: Option<ObjectId>,
) -> Result<(ObjectId, Vec<Change>), String> {
    if doc.get(page).is_none_or(|o| o.class != class::PAGE) {
        return Err("no such page".into());
    }
    check_follows(doc, kind, after)?;
    let (shapes, text_at) = drawing(kind, variant, at);
    let mut changes = Vec::new();
    let mut members = Vec::new();
    for s in shapes {
        let (id, c) = crate::graphics::new_element(page, s);
        members.push(id);
        changes.push(c);
    }
    let (tid, c) = crate::text::new_text(
        page,
        text_at,
        [
            (crate::text::CONTENT_KEY, Value::Text(PLACEHOLDER.into())),
            // A step's and an action's name centred; a condition left aligned.
            (
                crate::text::ALIGNMENT_KEY,
                Value::Int(if kind == Element::Transition { 4 } else { 5 }),
            ),
        ],
    );
    members.push(tid);
    changes.push(c);
    let (group, mut g) = crate::groups::group(page, &members, None);
    if let Some(Change::Insert(o)) = g.first_mut() {
        o.props
            .insert_raw(KIND_KEY, 0, Value::Text(kind.code().into()));
        if kind == Element::Step {
            o.props
                .insert_raw(VARIANT_KEY, 0, Value::Text(variant.code().into()));
        }
        if let Some(a) = after {
            let key = if kind == Element::Action {
                STEP_KEY
            } else {
                FOLLOWS_KEY
            };
            o.props.insert_raw(key, 0, Value::Text(a.to_string()));
        }
    }
    changes.extend(g);
    Ok((group, changes))
}

/// Step with transition (GED-089): a step after `after` and its transition below it.
/// Returns both groups.
pub fn place_step_with_transition(
    doc: &Document,
    page: ObjectId,
    variant: Variant,
    at: Point,
    after: Option<ObjectId>,
) -> Result<((ObjectId, ObjectId), Vec<Change>), String> {
    let (step, mut changes) = place(doc, page, Element::Step, variant, at, after)?;
    // The transition is checked against the step just made: apply it to a scratch copy.
    let mut scratch = doc.clone();
    for c in &changes {
        crate::compress::apply_to(&mut scratch, c);
    }
    let (transition, c) = place(
        &scratch,
        page,
        Element::Transition,
        Variant::Normal,
        pt(at.x, at.y - STEP),
        Some(step),
    )?;
    changes.extend(c);
    Ok(((step, transition), changes))
}

/// The point below element `o` where the next element hangs.
pub fn next_point(doc: &Document, o: &Object) -> Option<Point> {
    let members: Vec<&Object> = doc
        .iter()
        .filter(|m| crate::groups::group_of(m) == Some(o.id))
        .collect();
    let bounds = members
        .iter()
        .filter(|m| m.class == class::GRAPHICAL_ELEMENT)
        .filter_map(|m| {
            m.get(crate::graphics::GEOMETRY_KEY)?
                .as_shape()
                .map(Shape::bounds)
        })
        .reduce(|a, b| a.union(b))?;
    element_of(o)?;
    // Steps and transitions are centred on their link line.
    let x = (bounds.min.x + bounds.max.x) / 2.0;
    Some(pt(x, bounds.min.y))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Session;
    use crate::props::PropertyRegistry;

    fn setup() -> (Session, ObjectId) {
        let root = Object::new(class::PROJECT);
        let mut page = Object::new(class::PAGE);
        page.parent = Some(root.id);
        let page_id = page.id;
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        s.commit_system("setup", vec![Change::Insert(root), Change::Insert(page)])
            .unwrap();
        (s, page_id)
    }

    fn put(
        s: &mut Session,
        page: ObjectId,
        kind: Element,
        at: Point,
        after: Option<ObjectId>,
    ) -> Result<ObjectId, String> {
        let (id, c) = place(&s.doc, page, kind, Variant::Normal, at, after)?;
        s.commit("place", c).unwrap();
        Ok(id)
    }

    #[test]
    fn step_transition_step_keeps_the_alternation() {
        // GED-088 AC.
        let (mut s, page) = setup();
        let s1 = put(&mut s, page, Element::Step, pt(50.0, 200.0), None).unwrap();
        assert!(put(&mut s, page, Element::Step, pt(50.0, 190.0), Some(s1)).is_err());
        let t1 = put(&mut s, page, Element::Transition, pt(50.0, 190.0), Some(s1)).unwrap();
        assert!(put(&mut s, page, Element::Transition, pt(50.0, 185.0), Some(t1)).is_err());
        assert!(put(&mut s, page, Element::Transition, pt(50.0, 185.0), None).is_err());
        let s2 = put(&mut s, page, Element::Step, pt(50.0, 185.0), Some(t1)).unwrap();
        assert_eq!(follows(s.doc.get(s2).unwrap()), Some(t1));
        assert_eq!(follows(s.doc.get(t1).unwrap()), Some(s1));
        // A transition is followed once.
        assert!(put(&mut s, page, Element::Step, pt(80.0, 185.0), Some(t1)).is_err());
        // Actions belong to steps, outside the alternation.
        let a = put(&mut s, page, Element::Action, pt(55.0, 195.0), Some(s1)).unwrap();
        assert_eq!(step_of(s.doc.get(a).unwrap()), Some(s1));
        assert!(put(&mut s, page, Element::Action, pt(55.0, 187.0), Some(t1)).is_err());
        // The element is a group of its graphics and the placeholder text.
        let members: Vec<&Object> = s
            .doc
            .iter()
            .filter(|o| crate::groups::group_of(o) == Some(s1))
            .collect();
        assert!(
            members
                .iter()
                .any(|o| o.text(crate::text::CONTENT_KEY) == PLACEHOLDER)
        );
        assert_eq!(element_of(s.doc.get(s1).unwrap()), Some(Element::Step));
    }

    #[test]
    fn step_with_transition_places_both_in_order() {
        // GED-089: the step, then its transition below it.
        let (mut s, page) = setup();
        let ((step, transition), c) =
            place_step_with_transition(&s.doc, page, Variant::Initial, pt(50.0, 200.0), None)
                .unwrap();
        s.commit("place", c).unwrap();
        assert_eq!(follows(s.doc.get(transition).unwrap()), Some(step));
        let next = next_point(&s.doc, s.doc.get(transition).unwrap()).unwrap();
        assert!(
            (next.x - 50.0).abs() < 1e-9 && (next.y - (200.0 - STEP - TRANSITION)).abs() < 1e-9
        );
        // The initial step's double frame.
        let frames = s
            .doc
            .iter()
            .filter(|o| {
                crate::groups::group_of(o) == Some(step) && o.class == class::GRAPHICAL_ELEMENT
            })
            .count();
        assert_eq!(frames, 2);
        assert_eq!(Variant::Normal.next(), Variant::Initial);
        assert_eq!(Variant::Enclosing.next(), Variant::Normal);
    }
}
