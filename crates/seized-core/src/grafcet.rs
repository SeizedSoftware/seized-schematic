//! GRAFCET elements (T7.40, ADR-0116; spec GED-088, GED-089): steps, transitions and
//! actions as groups of graphics marked with their kind, steps and transitions linked to
//! the elements they follow so the commands keep the alternation. Sequences diverge and
//! converge; the lines between elements that do not touch are drawn from those links and
//! follow every edit.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use seized_geom::{Point, Rect, Shape, Transform, pt};

use crate::command::Change;
use crate::format::Choice;
use crate::object::{Document, Object, ObjectId};
use crate::props::class;
use crate::value::Value;

/// The element's kind, on its group.
pub const KIND_KEY: &str = "grafcet_kind";
/// Its variant (initial step, macro step, …).
pub const VARIANT_KEY: &str = "grafcet_variant";
/// The step or transition a transition or step follows in the sequence; one slot for each
/// where branches converge on it.
pub const FOLLOWS_KEY: &str = "grafcet_follows";
/// The step an action belongs to.
pub const STEP_KEY: &str = "grafcet_step";
/// On a line the program draws between elements: what it links, `from>to`, or one end of it
/// for the line across several branches.
pub const LINK_KEY: &str = "grafcet_link";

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

/// How an element is drawn (GED-089); Tab steps through [`Variant::STEPS`] while placing.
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
    /// An action with the line connecting it to its step.
    Connected,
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
            Variant::Connected => "connected",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Variant::Normal => "Step",
            Variant::Initial => "Initial step",
            Variant::Macro => "Macro step",
            Variant::Enclosing => "Enclosing step",
            Variant::Connected => "Action with connection",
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

/// The step action `o` belongs to.
pub fn step_of(o: &Object) -> Option<ObjectId> {
    link(o, STEP_KEY)
}

/// Every element `o` follows in its sequence: one, or several where branches converge.
pub fn predecessors(o: &Object) -> Vec<ObjectId> {
    o.props
        .iter()
        .filter(|(k, _, _)| *k == FOLLOWS_KEY)
        .filter_map(|(_, _, v)| ObjectId::parse(v.as_text()?))
        .collect()
}

/// The elements of `page` following `id`: several where the sequence diverges.
pub fn successors(doc: &Document, page: ObjectId, id: ObjectId) -> Vec<ObjectId> {
    doc.children(page)
        .filter(|o| element_of(o).is_some() && predecessors(o).contains(&id))
        .map(|o| o.id)
        .collect()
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
        (_, Some(p)) if p == expected => Ok(()),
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
/// action, the right edge of its step or of the action before it), and where its
/// placeholder text goes.
fn drawing(kind: Element, variant: Variant, at: Point) -> (Vec<Shape>, Point) {
    match kind {
        Element::Step => {
            let corner = pt(at.x - STEP / 2.0, at.y - STEP);
            let mut v = vec![rect(corner, STEP, STEP)];
            match variant {
                Variant::Normal | Variant::Connected => {}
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
            // GED-089: with its connection line, or against the box to its left.
            let connected = variant == Variant::Connected;
            let x = at.x + if connected { ACTION_LINK } else { 0.0 };
            let mut v = vec![rect(pt(x, at.y - ACTION.1 / 2.0), ACTION.0, ACTION.1)];
            if connected {
                v.push(line(at, pt(x, at.y)));
            }
            (v, pt(x + ACTION.0 / 2.0, at.y))
        }
    }
}

/// The shapes of `kind` in `variant` about its insertion point, for the preview while it is
/// placed.
pub fn outline(kind: Element, variant: Variant) -> Vec<Shape> {
    drawing(kind, variant, pt(0.0, 0.0)).0
}

/// Places a GRAFCET element of `kind` on `page` at `at` after `after` (GED-089): refused
/// when it would break the alternation, or when `after` is followed already (a further
/// branch is [`diverge`]). Returns the element's group.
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
    if kind != Element::Action
        && let Some(a) = after
        && !successors(doc, page, a).is_empty()
    {
        let label = doc.get(a).and_then(element_of).map_or("", Element::label);
        return Err(format!(
            "That {} is already followed: add a branch with GRAFCET divergence",
            label.to_lowercase()
        ));
    }
    Ok(insert(page, kind, variant, at, &Vec::from_iter(after)))
}

/// The changes inserting an element after `after`, unchecked.
fn insert(
    page: ObjectId,
    kind: Element,
    variant: Variant,
    at: Point,
    after: &[ObjectId],
) -> (ObjectId, Vec<Change>) {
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
                Value::Int(
                    if kind == Element::Transition {
                        crate::text::Alignment::MiddleLeft
                    } else {
                        crate::text::Alignment::MiddleCentre
                    }
                    .code(),
                ),
            ),
        ],
    );
    members.push(tid);
    changes.push(c);
    let (group, mut g) = crate::groups::group(page, &members, None);
    if let Some(Change::Insert(o)) = g.first_mut() {
        o.props
            .insert_raw(KIND_KEY, 0, Value::Text(kind.code().into()));
        if kind != Element::Transition {
            o.props
                .insert_raw(VARIANT_KEY, 0, Value::Text(variant.code().into()));
        }
        let key = if kind == Element::Action {
            STEP_KEY
        } else {
            FOLLOWS_KEY
        };
        for (slot, a) in (1u16..).zip(after) {
            let slot = if key == STEP_KEY { 0 } else { slot };
            o.props.insert_raw(key, slot, Value::Text(a.to_string()));
        }
    }
    changes.extend(g);
    (group, changes)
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

/// The space element `group` takes: the bounds of its graphics.
fn bounds(doc: &Document, page: ObjectId, group: ObjectId) -> Option<Rect> {
    doc.children(page)
        .filter(|m| {
            m.class == class::GRAPHICAL_ELEMENT && crate::groups::group_of(m) == Some(group)
        })
        .filter_map(|m| crate::graphics::shape_of(m).map(Shape::bounds))
        .reduce(|a, b| a.union(b))
}

/// The point below element `o` where the next element hangs.
pub fn next_point(doc: &Document, o: &Object) -> Option<Point> {
    element_of(o)?;
    let b = bounds(doc, o.parent?, o.id)?;
    // Steps and transitions are centred on their link line.
    Some(pt(b.center().x, b.min.y))
}

/// The middle of the right edge of step or action `o`, where an action goes.
pub fn action_point(doc: &Document, o: &Object) -> Option<Point> {
    if element_of(o)? == Element::Transition {
        return None;
    }
    let b = bounds(doc, o.parent?, o.id)?;
    Some(pt(b.max.x, b.center().y))
}

/// The room between an element and the ones its branches lead to: the branch line and a
/// piece of link on both sides of it.
const GAP: f64 = 6.0;
/// The distance of neighbouring branches: a step with an action beside it.
const BRANCH: f64 = 45.0;
/// How many branches a divergence starts with; Tab steps through them.
pub const BRANCHES: std::ops::RangeInclusive<usize> = 2..=5;

/// What may follow `kind` in a sequence, for a step or transition.
fn complement(kind: Element) -> Result<Element, String> {
    match kind {
        Element::Step => Ok(Element::Transition),
        Element::Transition => Ok(Element::Step),
        Element::Action => Err("Sequences branch at steps and transitions, not at actions".into()),
    }
}

fn step_or_transition(doc: &Document, id: ObjectId) -> Result<&Object, String> {
    doc.get(id)
        .filter(|o| matches!(element_of(o), Some(Element::Step | Element::Transition)))
        .ok_or_else(|| "Click a GRAFCET step or transition".to_string())
}

/// Diverges the sequence after `after` (GED-088): a step into transitions of which one is
/// taken (an OR divergence), a transition into steps that all become active (an AND
/// divergence). Without anything following it yet, `branches` new elements side by side
/// below it; else one more branch right of those there, which move down when they leave no
/// room for the branch line. Returns the new elements.
pub fn diverge(
    doc: &Document,
    page: ObjectId,
    after: ObjectId,
    branches: usize,
) -> Result<(Vec<ObjectId>, Vec<Change>), String> {
    let o = step_or_transition(doc, after)?;
    let next = complement(element_of(o).unwrap_or(Element::Action))?;
    let below = next_point(doc, o).ok_or("The element has no graphics")?;
    let y = below.y - GAP;
    let there = successors(doc, page, after);
    let mut changes = make_room(doc, page, &there, below.y);
    let right = there
        .iter()
        .filter_map(|id| Some(bounds(doc, page, *id)?.center().x))
        .reduce(f64::max);
    let places: Vec<f64> = match right {
        Some(x) => vec![x + BRANCH],
        None => {
            let first = below.x - BRANCH * (branches.max(1) - 1) as f64 / 2.0;
            (0..branches.max(1))
                .map(|k| first + BRANCH * k as f64)
                .collect()
        }
    };
    let mut ids = Vec::new();
    for x in places {
        let (id, c) = insert(page, next, Variant::Normal, pt(x, y), &[after]);
        ids.push(id);
        changes.extend(c);
    }
    Ok((ids, changes))
}

/// Converges the branches ending in `from` (GED-088): transitions into the step any of them
/// leads to (an OR convergence), steps into the transition that waits for all of them (an
/// AND convergence). `target` is the element they lead to; without one a new element goes
/// at `at`, or as near below the branches as their link lines allow. A single branch led to
/// an element further up closes a loop. Returns the element they lead to.
pub fn converge(
    doc: &Document,
    page: ObjectId,
    from: &[ObjectId],
    target: Option<ObjectId>,
    at: Point,
) -> Result<(ObjectId, Vec<Change>), String> {
    let mut kind = None;
    let mut lowest = f64::INFINITY;
    for id in from {
        let o = step_or_transition(doc, *id)?;
        let k = element_of(o).unwrap_or(Element::Action);
        if *kind.get_or_insert(k) != k {
            return Err("Converge steps or transitions, not both together".into());
        }
        lowest = lowest.min(next_point(doc, o).map_or(lowest, |p| p.y));
    }
    let next = complement(kind.ok_or("Click the branches that converge first")?)?;
    let Some(target) = target else {
        if from.len() < 2 {
            return Err("Click at least two branches, or the element one leads back to".into());
        }
        let y = at.y.min(lowest - GAP);
        return Ok(insert(page, next, Variant::Normal, pt(at.x, y), from));
    };
    let t = step_or_transition(doc, target)?;
    check_follows(doc, element_of(t).unwrap_or(next), from.first().copied())?;
    let there = predecessors(t);
    let slot = t
        .props
        .iter()
        .filter(|(k, _, _)| *k == FOLLOWS_KEY)
        .map(|(_, slot, _)| slot + 1)
        .max()
        .unwrap_or(1);
    let new: Vec<ObjectId> = from
        .iter()
        .copied()
        .filter(|id| !there.contains(id))
        .collect();
    if new.is_empty() {
        return Err("They lead there already".into());
    }
    // The branch line needs room above the target.
    let above = there
        .iter()
        .chain(&new)
        .filter_map(|id| next_point(doc, doc.get(*id)?))
        .map(|p| p.y)
        .filter(|y| bounds(doc, page, target).is_some_and(|b| *y > b.max.y - 1e-6))
        .reduce(f64::min);
    let mut changes = above.map_or(Vec::new(), |y| make_room(doc, page, &[target], y));
    changes.extend((slot..).zip(new).map(|(slot, id)| Change::SetProp {
        id: target,
        key: FOLLOWS_KEY.into(),
        slot,
        value: Some(Value::Text(id.to_string())),
    }));
    Ok((target, changes))
}

/// The changes moving `elements`, and with them all that follows, down until [`GAP`] lies
/// between them and `y`, the bottom of what leads to them.
fn make_room(doc: &Document, page: ObjectId, elements: &[ObjectId], y: f64) -> Vec<Change> {
    let top = elements
        .iter()
        .filter_map(|id| bounds(doc, page, *id))
        .map(|b| b.max.y)
        .filter(|t| *t <= y + 1e-6)
        .reduce(f64::max);
    let Some(down) = top.map(|t| t - (y - GAP)).filter(|d| *d > 1e-6) else {
        return Vec::new();
    };
    let mut moved: Vec<ObjectId> = elements
        .iter()
        .copied()
        .filter(|id| bounds(doc, page, *id).is_some_and(|b| b.max.y <= y + 1e-6))
        .collect();
    let mut k = 0;
    while k < moved.len() {
        let next = successors(doc, page, moved[k]);
        let actions = doc
            .children(page)
            .filter(|o| step_of(o) == Some(moved[k]))
            .map(|o| o.id);
        // What a loop leads back to further up stays.
        let next: Vec<ObjectId> = next
            .into_iter()
            .filter(|id| bounds(doc, page, *id).is_some_and(|b| b.max.y <= y + 1e-6))
            .chain(actions)
            .filter(|id| !moved.contains(id))
            .collect();
        moved.extend(next);
        k += 1;
    }
    let t = Transform::translate(pt(0.0, -down));
    doc.children(page)
        .filter(|m| crate::groups::group_of(m).is_some_and(|g| moved.contains(&g)))
        .filter_map(|m| {
            let s = crate::graphics::shape_of(m)?.transform(&t);
            Some(crate::graphics::set_shape(m.id, s))
        })
        .collect()
}

/// The links between the elements of `page` that do not touch, each line with its mark: a
/// single line for sequences and OR branches, a double one across AND branches; a loop runs
/// up on the left with an arrow.
fn wanted_links(doc: &Document, page: ObjectId) -> Vec<(String, Shape)> {
    let all: BTreeMap<ObjectId, (Element, Rect)> = doc
        .children(page)
        .filter_map(|o| Some((o.id, (element_of(o)?, bounds(doc, page, o.id)?))))
        .filter(|(_, (kind, _))| *kind != Element::Action)
        .collect();
    let edges: Vec<(ObjectId, ObjectId)> = all
        .keys()
        .filter_map(|to| doc.get(*to))
        .flat_map(|o| predecessors(o).into_iter().map(move |from| (from, o.id)))
        .filter(|(from, _)| all.contains_key(from))
        .collect();
    let bottom = |id: &ObjectId| pt(all[id].1.center().x, all[id].1.min.y);
    let top = |id: &ObjectId| pt(all[id].1.center().x, all[id].1.max.y);
    let forward = |e: &(ObjectId, ObjectId)| top(&e.1).y <= bottom(&e.0).y + 1e-6;
    let count = |f: &dyn Fn(&(ObjectId, ObjectId)) -> bool| {
        edges.iter().filter(|e| forward(e) && f(e)).count()
    };
    let forks = |id: ObjectId| count(&|e| e.0 == id) > 1;
    let joins = |id: ObjectId| count(&|e| e.1 == id) > 1;
    // A branch line lies in the middle of the gap; an AND one is double.
    let double = |id: ObjectId| all[&id].0 == Element::Transition;
    let half = |id: ObjectId| if double(id) { 0.5 } else { 0.0 };
    let mut out = Vec::new();
    let mut vertical = |mark: &str, x: f64, y0: f64, y1: f64| {
        if y0 - y1 > 1e-6 {
            out.push((mark.to_string(), line(pt(x, y0), pt(x, y1))));
        }
    };
    let mut across: BTreeMap<(ObjectId, bool), Vec<f64>> = BTreeMap::new();
    let mut bent = Vec::new();
    for e in edges.iter().filter(|e| forward(e)) {
        let (from, to) = *e;
        let mark = format!("{from}>{to}");
        let (a, b) = (bottom(&from), top(&to));
        let x = if forks(from) { b.x } else { a.x };
        let y0 = if forks(from) {
            across.entry((from, true)).or_default().push(x);
            a.y - GAP / 2.0 - half(from)
        } else {
            a.y
        };
        let y1 = if joins(to) {
            across.entry((to, false)).or_default().push(x);
            b.y + GAP / 2.0 + half(to)
        } else {
            b.y
        };
        if forks(from) || joins(to) || (a.x - b.x).abs() < 1e-6 {
            vertical(&mark, x, y0, y1);
        } else {
            let mid = (y0 + y1) / 2.0;
            bent.push((
                mark,
                Shape::polyline(vec![a, pt(a.x, mid), pt(b.x, mid), b], false),
            ));
        }
    }
    let mut bars = Vec::new();
    for ((id, fork), xs) in &across {
        let (p, mark) = if *fork {
            (bottom(id), format!("{id}>"))
        } else {
            (top(id), format!(">{id}"))
        };
        let y = p.y + if *fork { -GAP / 2.0 } else { GAP / 2.0 };
        // The piece between the element and its branch line.
        let near = y + if *fork { half(*id) } else { -half(*id) };
        vertical(&mark, p.x, p.y.max(near), p.y.min(near));
        // An AND line stands out beyond its branches.
        let over = if double(*id) { 3.0 } else { 0.0 };
        let min = xs.iter().copied().fold(p.x, f64::min) - over;
        let max = xs.iter().copied().fold(p.x, f64::max) + over;
        for y in if double(*id) {
            vec![y + 0.5, y - 0.5]
        } else {
            vec![y]
        } {
            bars.push((mark.clone(), line(pt(min, y), pt(max, y))));
        }
    }
    out.extend(bent);
    out.extend(bars);
    let left = all
        .values()
        .map(|(_, b)| b.min.x)
        .fold(f64::INFINITY, f64::min);
    for (k, (from, to)) in edges.iter().filter(|e| !forward(e)).enumerate() {
        let mark = format!("{from}>{to}");
        let (a, b) = (bottom(from), top(to));
        let x = left - GAP * (k + 1) as f64;
        let (low, high) = (a.y - GAP / 2.0, b.y + GAP / 2.0);
        out.push((
            mark.clone(),
            Shape::polyline(
                vec![a, pt(a.x, low), pt(x, low), pt(x, high), pt(b.x, high), b],
                false,
            ),
        ));
        let mid = (low + high) / 2.0;
        out.push((
            mark,
            Shape::polyline(
                vec![pt(x - 1.0, mid - 2.0), pt(x, mid), pt(x + 1.0, mid - 2.0)],
                false,
            ),
        ));
    }
    out
}

/// The link lines of the pages an edit touched, kept as the elements lie (GED-088): lines
/// that no longer fit go and missing ones come, in the same step. Removing the line that
/// leads to one element takes that element out of the sequence there.
pub fn after_edit(doc: &Document, applied: &[Change], inverse: &[Change]) -> Vec<Change> {
    let removed: BTreeMap<ObjectId, &Object> = inverse
        .iter()
        .filter_map(|c| match c {
            Change::Insert(o) => Some((o.id, o)),
            _ => None,
        })
        .collect();
    let mut pages = BTreeSet::new();
    let mut out = Vec::new();
    let mut unlinked = BTreeSet::new();
    for c in applied {
        let id = c.target();
        let Some(o) = doc.get(id).or_else(|| removed.get(&id).copied()) else {
            continue;
        };
        if !matches!(
            o.class.as_str(),
            class::GRAPHICAL_ELEMENT | class::GROUP | class::TEXT
        ) {
            continue;
        }
        pages.extend(o.parent.filter(|p| doc.contains(*p)));
        let ends = o.text(LINK_KEY).split_once('>');
        if matches!(c, Change::Remove(_))
            && let Some((from, to)) = ends
            && let (Some(from), Some(to)) = (ObjectId::parse(from), ObjectId::parse(to))
            && doc.contains(from)
            && doc.contains(to)
        {
            unlinked.insert((from, to));
        }
    }
    let mut cut;
    let mut doc = doc;
    if !unlinked.is_empty() {
        for (from, to) in unlinked {
            let from = from.to_string();
            out.extend(doc.get(to).into_iter().flat_map(|o| {
                o.props
                    .iter()
                    .filter(|(k, _, v)| *k == FOLLOWS_KEY && v.as_text() == Some(&from))
                    .map(|(k, slot, _)| Change::SetProp {
                        id: to,
                        key: k.into(),
                        slot,
                        value: None,
                    })
                    .collect::<Vec<_>>()
            }));
        }
        cut = doc.clone();
        for c in &out {
            crate::compress::apply_to(&mut cut, c);
        }
        doc = &cut;
    }
    for page in pages {
        let mut there: Vec<&Object> = doc
            .children(page)
            .filter(|o| !o.text(LINK_KEY).is_empty())
            .collect();
        let sequence = doc
            .children(page)
            .any(|o| o.class == class::GROUP && !predecessors(o).is_empty());
        if !sequence && there.is_empty() {
            continue;
        }
        for (mark, shape) in wanted_links(doc, page) {
            let same = there.iter().position(|o| {
                o.text(LINK_KEY) == mark
                    && crate::groups::group_of(o).is_none()
                    && crate::graphics::shape_of(o) == Some(&shape)
            });
            match same {
                Some(k) => {
                    there.swap_remove(k);
                }
                None => {
                    let (_, mut c) = crate::graphics::new_element(page, shape);
                    if let Change::Insert(o) = &mut c {
                        o.props.insert_raw(LINK_KEY, 0, Value::Text(mark));
                    }
                    out.push(c);
                }
            }
        }
        out.extend(there.into_iter().map(|o| Change::Remove(o.id)));
    }
    out
}

/// Points copy `o` of an element at the copies of what it follows (`copies`, by the
/// original's id); what was not copied along it no longer follows.
pub fn follow_copies(o: &mut Object, copies: &HashMap<ObjectId, ObjectId>) {
    let links: Vec<(String, u16, Option<ObjectId>)> = o
        .props
        .iter()
        .filter(|(k, _, _)| [FOLLOWS_KEY, STEP_KEY].contains(k))
        .map(|(k, slot, v)| {
            let copy = v
                .as_text()
                .and_then(ObjectId::parse)
                .and_then(|id| copies.get(&id).copied());
            (k.to_string(), slot, copy)
        })
        .collect();
    for (k, slot, copy) in links {
        match copy {
            Some(id) => o.props.insert_raw(&k, slot, Value::Text(id.to_string())),
            None => o.props.remove(&k, slot),
        };
    }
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
        assert_eq!(predecessors(s.doc.get(s2).unwrap()), [t1]);
        assert_eq!(predecessors(s.doc.get(t1).unwrap()), [s1]);
        // A second follower is a divergence, not a plain step.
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
        assert_eq!(predecessors(s.doc.get(transition).unwrap()), [step]);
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

    fn links(s: &Session) -> Vec<&Object> {
        s.doc
            .iter()
            .filter(|o| !o.text(LINK_KEY).is_empty())
            .collect()
    }

    /// The horizontal lines among the links: the branch lines.
    fn bars(s: &Session) -> usize {
        links(s)
            .iter()
            .filter(|o| {
                matches!(crate::graphics::shape_of(o), Some(Shape::Line { a, b }) if (a.y - b.y).abs() < 1e-9)
            })
            .count()
    }

    #[test]
    fn a_sequence_diverges_and_converges() {
        // GED-088: an OR divergence of a step into transitions, converging on a step; an AND
        // divergence of a transition into steps, converging on a transition.
        let (mut s, page) = setup();
        let s1 = put(&mut s, page, Element::Step, pt(100.0, 250.0), None).unwrap();
        let (or, c) = diverge(&s.doc, page, s1, 2).unwrap();
        s.commit("diverge", c).unwrap();
        assert_eq!(successors(&s.doc, page, s1), or);
        assert_eq!(bars(&s), 1, "one line across an OR divergence");
        let (s2, c) = converge(&s.doc, page, &or, None, pt(100.0, 200.0)).unwrap();
        s.commit("converge", c).unwrap();
        assert_eq!(predecessors(s.doc.get(s2).unwrap()), or);
        assert_eq!(element_of(s.doc.get(s2).unwrap()), Some(Element::Step));
        assert_eq!(bars(&s), 2);
        let at = next_point(&s.doc, s.doc.get(s2).unwrap()).unwrap();
        let t = put(&mut s, page, Element::Transition, at, Some(s2)).unwrap();
        let (and, c) = diverge(&s.doc, page, t, 3).unwrap();
        s.commit("diverge", c).unwrap();
        assert_eq!(bars(&s), 4, "a double line across an AND divergence");
        let (end, c) = converge(&s.doc, page, &and, None, pt(100.0, 100.0)).unwrap();
        s.commit("converge", c).unwrap();
        assert_eq!(
            element_of(s.doc.get(end).unwrap()),
            Some(Element::Transition)
        );
        assert_eq!(bars(&s), 6);
        // Steps and transitions do not converge together, nor on their own kind.
        assert!(converge(&s.doc, page, &[s1, or[0]], None, pt(0.0, 0.0)).is_err());
        assert!(converge(&s.doc, page, &[s1], Some(s2), pt(0.0, 0.0)).is_err());
        // A loop: the last transition leads back to the first step, drawn with an arrow.
        let before = links(&s).len();
        let (_, c) = converge(&s.doc, page, &[end], Some(s1), pt(0.0, 0.0)).unwrap();
        s.commit("loop", c).unwrap();
        assert_eq!(predecessors(s.doc.get(s1).unwrap()), [end]);
        assert_eq!(links(&s).len(), before + 2);
        // One undo takes the loop and its lines back.
        s.undo().unwrap();
        assert_eq!(links(&s).len(), before);
    }

    #[test]
    fn a_further_branch_makes_room_for_its_line() {
        // GED-088: a step under a transition touches it; a second branch moves it, and all
        // that follows with its actions, down.
        let (mut s, page) = setup();
        let ((_, t), c) =
            place_step_with_transition(&s.doc, page, Variant::Initial, pt(50.0, 250.0), None)
                .unwrap();
        s.commit("place", c).unwrap();
        let at = next_point(&s.doc, s.doc.get(t).unwrap()).unwrap();
        let below = put(&mut s, page, Element::Step, at, Some(t)).unwrap();
        let right = action_point(&s.doc, s.doc.get(below).unwrap()).unwrap();
        let action = put(&mut s, page, Element::Action, right, Some(below)).unwrap();
        assert!(links(&s).is_empty(), "touching elements need no line");
        let old = bounds(&s.doc, page, action).unwrap();
        let (new, c) = diverge(&s.doc, page, t, 2).unwrap();
        s.commit("diverge", c).unwrap();
        assert_eq!(new.len(), 1, "one more branch");
        assert_eq!(successors(&s.doc, page, t).len(), 2);
        let tops: Vec<f64> = [below, new[0]]
            .iter()
            .map(|id| bounds(&s.doc, page, *id).unwrap().max.y)
            .collect();
        assert_eq!(tops, [at.y - GAP, at.y - GAP]);
        let moved = bounds(&s.doc, page, action).unwrap();
        assert!((old.min.y - moved.min.y - GAP).abs() < 1e-9);
    }

    #[test]
    fn links_follow_their_elements_and_removing_one_unlinks() {
        let (mut s, page) = setup();
        let s1 = put(&mut s, page, Element::Step, pt(100.0, 250.0), None).unwrap();
        let (t, c) = diverge(&s.doc, page, s1, 2).unwrap();
        s.commit("diverge", c).unwrap();
        // Moving a branch redraws its line in the same step.
        let moved: Vec<Change> = s
            .doc
            .iter()
            .filter(|o| crate::groups::group_of(o) == Some(t[1]))
            .filter_map(|o| {
                let shape =
                    crate::graphics::shape_of(o)?.transform(&Transform::translate(pt(20.0, -5.0)));
                Some(crate::graphics::set_shape(o.id, shape))
            })
            .collect();
        s.commit("move", moved).unwrap();
        let mark = format!("{s1}>{}", t[1]);
        let line = links(&s)
            .into_iter()
            .find(|o| o.text(LINK_KEY) == mark)
            .unwrap();
        let b = crate::graphics::shape_of(line).unwrap().bounds();
        assert_eq!(
            b.min,
            bounds(&s.doc, page, t[1])
                .map(|r| pt(r.center().x, r.max.y))
                .unwrap()
        );
        // Without its line the branch no longer follows; the other hangs on alone.
        let id = line.id;
        s.commit("delete", vec![Change::Remove(id)]).unwrap();
        assert!(predecessors(s.doc.get(t[1]).unwrap()).is_empty());
        assert_eq!(bars(&s), 0);
        assert_eq!(successors(&s.doc, page, s1), [t[0]]);
    }

    #[test]
    fn a_copied_sequence_follows_its_own_elements() {
        let (mut s, page) = setup();
        let s1 = put(&mut s, page, Element::Step, pt(100.0, 250.0), None).unwrap();
        let (t, c) = diverge(&s.doc, page, s1, 2).unwrap();
        s.commit("diverge", c).unwrap();
        let copies = s.doc.copy_subtree(page, None);
        let id = |o: &&Object| element_of(o) == Some(Element::Step);
        let step = copies.iter().find(id).unwrap();
        assert_ne!(step.id, s1);
        for o in copies
            .iter()
            .filter(|o| element_of(o) == Some(Element::Transition))
        {
            assert_eq!(predecessors(o), [step.id]);
        }
        // A transition copied without its step starts anew.
        let mut alone = s.doc.get(t[0]).unwrap().clone();
        follow_copies(&mut alone, &HashMap::new());
        assert!(predecessors(&alone).is_empty());
    }
}
