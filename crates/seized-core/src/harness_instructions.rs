//! Work instructions (T10.82; spec HPRJ-068): scenarios of a harness 3D document, each a
//! list of steps. A step has a short description and details, and keeps the scene it was
//! made in: the camera, which objects were hidden and highlighted, and the cutting planes.
//! Each part is restored when the step is applied, if the step's toggle for it is on. Steps
//! and scenarios are marked done; Reset clears the marks.
//!
//! The scene state is kept in the same forms as saved views (HPRJ-066): the camera text, id
//! lists and the cutting planes' copy, through the functions saved views use.

use std::collections::BTreeMap;

use seized_geom::view3d::Camera;

use crate::command::Change;
use crate::harness_cutting as hc;
use crate::harness_doc as hd;
use crate::object::{Document, Object, ObjectId};
use crate::saved_views3d as sv;
use crate::value::Value;

pub const SCENARIO_CLASS: &str = "harness_scenario";
pub const STEP_CLASS: &str = "harness_step";
/// A scenario's or step's name or short description, its details, its place and its mark.
pub const NAME_KEY: &str = "harness_instruction.name";
pub const DETAILS_KEY: &str = "harness_instruction.details";
pub const ORDER_KEY: &str = "harness_instruction.order";
pub const DONE_KEY: &str = "harness_instruction.done";
/// A step's scene: camera, hidden and highlighted objects, cutting planes.
pub const CAMERA_KEY: &str = "harness_step.camera";
pub const HIDDEN_KEY: &str = "harness_step.hidden";
pub const HIGHLIGHTED_KEY: &str = "harness_step.highlighted";
pub const CUTTING_KEY: &str = "harness_step.cutting";
/// Which parts of the scene applying a step restores; all of them unless switched off.
pub const USE_KEYS: [&str; 4] = [
    "harness_step.use_camera",
    "harness_step.use_visibility",
    "harness_step.use_cutting",
    "harness_step.use_highlight",
];

fn order(o: &Object) -> i64 {
    o.get(ORDER_KEY).and_then(Value::as_int).unwrap_or(0)
}

fn sorted<'d>(doc: &'d Document, parent: ObjectId, class: &str) -> Vec<&'d Object> {
    let mut v: Vec<&Object> = doc.children(parent).filter(|o| o.class == class).collect();
    v.sort_by_key(|o| order(o));
    v
}

/// Document `document`'s scenarios, in order.
pub fn scenarios(doc: &Document, document: ObjectId) -> Vec<&Object> {
    sorted(doc, document, SCENARIO_CLASS)
}

/// Scenario `scenario`'s steps, in order.
pub fn steps(doc: &Document, scenario: ObjectId) -> Vec<&Object> {
    sorted(doc, scenario, STEP_CLASS)
}

pub fn is_done(o: &Object) -> bool {
    o.get(DONE_KEY).and_then(Value::as_bool) == Some(true)
}

/// Scenario `scenario`'s progress: its steps done and all its steps.
pub fn progress(doc: &Document, scenario: ObjectId) -> (usize, usize) {
    let s = steps(doc, scenario);
    (s.iter().filter(|o| is_done(o)).count(), s.len())
}

fn next_order(doc: &Document, parent: ObjectId, class: &str) -> i64 {
    sorted(doc, parent, class)
        .last()
        .map_or(0, |o| order(o) + 1)
}

/// `name`, or without one the first free `kind n` in `list`.
fn named(kind: &str, name: &str, list: &[&Object]) -> String {
    match name.trim() {
        "" => (1..)
            .map(|n| format!("{kind} {n}"))
            .find(|c| !list.iter().any(|s| s.text(NAME_KEY) == c))
            .expect("a free name"),
        n => n.to_string(),
    }
}

/// Add scenario: `name` (a free `Scenario n` when empty) at the end of `document`'s list.
pub fn add_scenario(doc: &Document, document: ObjectId, name: &str) -> (ObjectId, Change) {
    let name = named("Scenario", name, &scenarios(doc, document));
    let mut o = Object::new(SCENARIO_CLASS);
    o.parent = Some(document);
    o.props.insert_raw(NAME_KEY, 0, Value::Text(name));
    o.props.insert_raw(
        ORDER_KEY,
        0,
        Value::Int(next_order(doc, document, SCENARIO_CLASS)),
    );
    (o.id, Change::Insert(o))
}

/// The scene of `document` now, with `camera`, as a step's properties.
fn scene(doc: &Document, document: ObjectId, camera: &Camera) -> Vec<(&'static str, Value)> {
    vec![
        (CAMERA_KEY, Value::Text(sv::camera_text(camera))),
        (
            HIDDEN_KEY,
            Value::Text(sv::ids_text(&sv::hidden_items(doc, document))),
        ),
        (
            HIGHLIGHTED_KEY,
            Value::Text(sv::ids_text(&sv::highlighted_items(doc, document))),
        ),
        (
            CUTTING_KEY,
            doc.get(document)
                .map(hc::view_copy)
                .unwrap_or(Value::Text(String::new())),
        ),
    ]
}

/// Add step: `short` (a free `Step n` when empty) at the end of `scenario`, keeping the scene as it is now with `camera`.
pub fn add_step(
    doc: &Document,
    scenario: ObjectId,
    short: &str,
    camera: &Camera,
) -> Result<(ObjectId, Change), String> {
    let document = doc
        .get(scenario)
        .filter(|o| o.class == SCENARIO_CLASS)
        .and_then(|o| o.parent)
        .ok_or("No such scenario")?;
    let short = named("Step", short, &steps(doc, scenario));
    let mut o = Object::new(STEP_CLASS);
    o.parent = Some(scenario);
    o.props.insert_raw(NAME_KEY, 0, Value::Text(short));
    o.props.insert_raw(
        ORDER_KEY,
        0,
        Value::Int(next_order(doc, scenario, STEP_CLASS)),
    );
    for (k, v) in scene(doc, document, camera) {
        o.props.insert_raw(k, 0, v);
    }
    Ok((o.id, Change::Insert(o)))
}

fn document_of(doc: &Document, step: &Object) -> Option<ObjectId> {
    doc.get(step.parent?)?.parent
}

/// Replace view: step `step`'s scene becomes the scene now, with `camera`.
pub fn replace_view(doc: &Document, step: &Object, camera: &Camera) -> Vec<Change> {
    let Some(document) = document_of(doc, step) else {
        return Vec::new();
    };
    scene(doc, document, camera)
        .into_iter()
        .map(|(k, v)| Change::set(step.id, k, v))
        .collect()
}

/// Whether applying `step` restores part `k` of its scene ([`USE_KEYS`]).
pub fn uses(step: &Object, k: usize) -> bool {
    step.get(USE_KEYS[k]).and_then(Value::as_bool) != Some(false)
}

/// The step's camera, when applying it restores the camera.
pub fn camera(step: &Object) -> Option<Camera> {
    uses(step, 0)
        .then(|| sv::parse_camera(step.text(CAMERA_KEY)))
        .flatten()
}

/// Restore saved states: the changes applying step `step`'s visibility, cutting planes and
/// highlights to its document, each when its toggle is on; the camera comes from
/// [`camera`].
pub fn apply(doc: &Document, step: &Object) -> Vec<Change> {
    let Some(document) = document_of(doc, step) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    if uses(step, 1) {
        out.extend(sv::visibility_to(
            doc,
            document,
            &sv::parse_ids(step.text(HIDDEN_KEY)),
        ));
    }
    if uses(step, 2) {
        out.extend(hc::restore(document, step.text(CUTTING_KEY)));
    }
    if uses(step, 3) {
        out.extend(sv::highlights_to(
            doc,
            document,
            &sv::parse_ids(step.text(HIGHLIGHTED_KEY)),
        ));
    }
    out
}

/// The document as it is seen in the step `step` of its scenario: the steps up to it applied
/// one after the other, because a step leaves alone what its toggles switch off.
pub fn seen_in(doc: &Document, step: ObjectId) -> Document {
    let mut out = doc.clone();
    let Some(scenario) = doc.get(step).and_then(|s| s.parent) else {
        return out;
    };
    for s in steps(doc, scenario) {
        let cs = apply(&out, s);
        crate::command::apply_raw(&mut out, cs);
        if s.id == step {
            break;
        }
    }
    out
}

/// Mark as finished, or not.
pub fn set_done(id: ObjectId, done: bool) -> Change {
    Change::set(id, DONE_KEY, Value::Bool(done))
}

/// Reset: scenario `scenario` and its steps unmarked.
pub fn reset(doc: &Document, scenario: ObjectId) -> Vec<Change> {
    std::iter::once(scenario)
        .chain(steps(doc, scenario).iter().map(|s| s.id))
        .map(|id| set_done(id, false))
        .collect()
}

/// Puts `ids`, scenarios or steps of one list, in their order before the `place`th of the
/// list as it is now; at its end when there are not as many.
pub fn arrange(doc: &Document, ids: &[ObjectId], place: usize) -> Vec<Change> {
    let Some((parent, class)) = ids
        .first()
        .and_then(|id| doc.get(*id))
        .and_then(|o| Some((o.parent?, &o.class)))
    else {
        return Vec::new();
    };
    let list = sorted(doc, parent, class);
    let (before, after) = list.split_at(place.min(list.len()));
    let stays = |o: &&&Object| !ids.contains(&o.id);
    let moved = list.iter().filter(|o| ids.contains(&o.id));
    (before.iter().filter(stays))
        .chain(moved)
        .chain(after.iter().filter(stays))
        .enumerate()
        .filter(|(k, o)| order(o) != *k as i64)
        .map(|(k, o)| Change::set(o.id, ORDER_KEY, Value::Int(k as i64)))
        .collect()
}

/// Copied scenarios with their steps, or copied steps. It holds all it needs of the document
/// it was taken from, so that it can be pasted when that one is closed.
#[derive(Debug, Clone, PartialEq)]
pub struct Clip {
    from: ObjectId,
    of_steps: bool,
    /// The scenarios (none for steps alone) and the steps under each.
    items: Vec<(Option<Object>, Vec<Object>)>,
    /// The names of the objects the steps hide or highlight.
    names: BTreeMap<ObjectId, String>,
}

impl Clip {
    /// Whether steps were copied, which go into a scenario; else scenarios.
    pub fn is_steps(&self) -> bool {
        self.of_steps
    }
}

/// Copy: `ids`, all scenarios or all steps of `document`, in the order of their list.
pub fn copy(doc: &Document, document: ObjectId, ids: &[ObjectId]) -> Option<Clip> {
    let chosen = |v: Vec<&Object>| -> Vec<Object> {
        let of = v.into_iter().filter(|o| ids.contains(&o.id));
        of.cloned().collect()
    };
    let all = scenarios(doc, document);
    let whole = chosen(all.clone());
    let of_steps = whole.is_empty();
    let items: Vec<(Option<Object>, Vec<Object>)> = if of_steps {
        let steps = all.iter().flat_map(|s| chosen(steps(doc, s.id))).collect();
        vec![(None, steps)]
    } else {
        whole
            .into_iter()
            .map(|s| {
                let of = steps(doc, s.id).into_iter().cloned().collect();
                (Some(s), of)
            })
            .collect()
    };
    if of_steps && items[0].1.is_empty() {
        return None;
    }
    let names = items
        .iter()
        .flat_map(|(_, steps)| steps)
        .flat_map(|s| [HIDDEN_KEY, HIGHLIGHTED_KEY].map(|k| sv::parse_ids(s.text(k))))
        .flatten()
        .filter_map(|id| Some((id, doc.get(id)?.text(hd::NAME_KEY).to_string())))
        .collect();
    Some(Clip {
        from: document,
        of_steps,
        items,
        names,
    })
}

/// Paste: `clip` at the end of `document`'s scenarios, or of `scenario`'s steps. Objects the
/// steps hide or highlight are found by their names in another document; what it does not
/// have is left out. Copies are not done yet.
pub fn paste(
    doc: &Document,
    document: ObjectId,
    scenario: Option<ObjectId>,
    clip: &Clip,
) -> Result<(Vec<ObjectId>, Vec<Change>), String> {
    let here: BTreeMap<&str, ObjectId> = doc
        .children(document)
        .map(|o| (o.text(hd::NAME_KEY), o.id))
        .filter(|(name, _)| !name.is_empty())
        .collect();
    let found = |id: ObjectId| {
        let same = document == clip.from && doc.get(id).is_some();
        same.then_some(id)
            .or_else(|| here.get(clip.names.get(&id)?.as_str()).copied())
    };
    let step = |s: &Object, scenario: ObjectId, place: i64| {
        let mut o = s.clone();
        o.id = ObjectId::new();
        o.parent = Some(scenario);
        for k in [HIDDEN_KEY, HIGHLIGHTED_KEY] {
            let ids: Vec<ObjectId> = sv::parse_ids(s.text(k))
                .into_iter()
                .filter_map(found)
                .collect();
            o.props.insert_raw(k, 0, Value::Text(sv::ids_text(&ids)));
        }
        o.props.insert_raw(ORDER_KEY, 0, Value::Int(place));
        o.props.insert_raw(DONE_KEY, 0, Value::Bool(false));
        o
    };
    let (mut ids, mut changes) = (Vec::new(), Vec::new());
    let mut place = next_order(doc, document, SCENARIO_CLASS);
    for (sc, steps) in &clip.items {
        let (parent, first) = match sc {
            Some(sc) => {
                let mut o = sc.clone();
                o.id = ObjectId::new();
                o.parent = Some(document);
                o.props.insert_raw(ORDER_KEY, 0, Value::Int(place));
                o.props.insert_raw(DONE_KEY, 0, Value::Bool(false));
                place += 1;
                let id = o.id;
                ids.push(id);
                changes.push(Change::Insert(o));
                (id, 0)
            }
            None => {
                let id = scenario.ok_or("Open a scenario to paste steps into")?;
                (id, next_order(doc, id, STEP_CLASS))
            }
        };
        for (k, s) in steps.iter().enumerate() {
            let o = step(s, parent, first + k as i64);
            if sc.is_none() {
                ids.push(o.id);
            }
            changes.push(Change::Insert(o));
        }
    }
    Ok((ids, changes))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::apply_raw;
    use seized_geom::view3d::{Viewpoint, v3};

    #[test]
    fn a_two_step_scenario_keeps_each_step_s_scene_and_tracks_progress() {
        // HPRJ-068.
        let mut doc = Document::new();
        let mut d = Object::new(crate::harness_project::DOCUMENT_CLASS);
        d.props.insert_raw(
            crate::harness_project::KIND_KEY,
            0,
            Value::Text("workspace".into()),
        );
        let ws = d.id;
        doc.insert(d);
        let (x1, c) = crate::harness_doc::new_placement(
            ws,
            "C",
            "",
            crate::harness_library::ItemType::Connector,
            "X1",
            [0.0; 3],
        );
        apply_raw(&mut doc, vec![c]);
        let (sc, c) = add_scenario(&doc, ws, "");
        apply_raw(&mut doc, vec![c]);
        assert_eq!(doc.get(sc).unwrap().text(NAME_KEY), "Scenario 1");
        let top = Camera {
            target: v3(0.0, 0.0, 0.0),
            view: Viewpoint::Top.view(),
            scale: 1.0,
            ..Camera::default()
        };
        let (s1, c) = add_step(&doc, sc, "Front", &Camera::default()).unwrap();
        apply_raw(&mut doc, vec![c]);
        // Hide X1, then the second step keeps that.
        apply_raw(
            &mut doc,
            vec![Change::set(
                x1,
                crate::harness_doc::HIDDEN_KEY,
                Value::Bool(true),
            )],
        );
        let (s2, c) = add_step(&doc, sc, "Top", &top).unwrap();
        apply_raw(&mut doc, vec![c]);
        let names: Vec<&str> = steps(&doc, sc).iter().map(|s| s.text(NAME_KEY)).collect();
        assert_eq!(names, ["Front", "Top"]);
        assert_eq!(camera(doc.get(s2).unwrap()), Some(top));
        // Applying the first step shows X1 again.
        let cs = apply(&doc, doc.get(s1).unwrap());
        apply_raw(&mut doc, cs);
        assert!(!crate::harness_doc::hidden(doc.get(x1).unwrap()));
        apply_raw(&mut doc, vec![set_done(s1, true)]);
        assert_eq!(progress(&doc, sc), (1, 2));
        let cs = arrange(&doc, &[s2], 0);
        apply_raw(&mut doc, cs);
        assert_eq!(steps(&doc, sc)[0].id, s2);
        let cs = reset(&doc, sc);
        apply_raw(&mut doc, cs);
        assert_eq!(progress(&doc, sc), (0, 2));
    }

    /// A document named `name` with a hidden connector X1 and the step `Fit` that hides it.
    fn with_step(doc: &mut Document) -> [ObjectId; 4] {
        let d = Object::new(crate::harness_project::DOCUMENT_CLASS);
        let ws = d.id;
        doc.insert(d);
        let t = crate::harness_library::ItemType::Connector;
        let (x1, c) = hd::new_placement(ws, "C", "", t, "X1", [0.0; 3]);
        apply_raw(doc, vec![c]);
        let hide = Change::set(x1, hd::HIDDEN_KEY, Value::Bool(true));
        apply_raw(doc, vec![hide]);
        let (sc, c) = add_scenario(doc, ws, "Assembly");
        apply_raw(doc, vec![c]);
        let (step, c) = add_step(doc, sc, "Fit", &Camera::default()).unwrap();
        apply_raw(doc, vec![c, set_done(step, true)]);
        [ws, x1, sc, step]
    }

    #[test]
    fn copies_find_the_objects_of_the_other_document_by_name() {
        // HPRJ-068: copy and paste, also across documents and projects.
        let (mut one, mut other) = (Document::new(), Document::new());
        let [ws, x1, sc, step] = with_step(&mut one);
        let [ws2, y1, sc2, _] = with_step(&mut other);
        let clip = copy(&one, ws, &[sc]).unwrap();
        assert!(!clip.is_steps());
        let (ids, cs) = paste(&other, ws2, None, &clip).unwrap();
        apply_raw(&mut other, cs);
        assert_eq!(scenarios(&other, ws2)[1].id, ids[0]);
        assert_eq!(progress(&other, ids[0]), (0, 1));
        let hidden = |doc: &Document, sc| sv::parse_ids(steps(doc, sc)[0].text(HIDDEN_KEY));
        assert_eq!(hidden(&other, ids[0]), [y1]);
        // In its own document a step keeps its own objects.
        let clip = copy(&one, ws, &[step]).unwrap();
        assert!(clip.is_steps() && paste(&one, ws, None, &clip).is_err());
        let (ids, cs) = paste(&one, ws, Some(sc), &clip).unwrap();
        apply_raw(&mut one, cs);
        assert_eq!(steps(&one, sc)[1].id, ids[0]);
        assert_eq!(hidden(&one, sc), [x1]);
        // What the other document lacks is left out.
        let gone = Change::set(y1, hd::NAME_KEY, Value::Text("Y9".into()));
        apply_raw(&mut other, vec![gone]);
        let (_, cs) = paste(&other, ws2, Some(sc2), &clip).unwrap();
        apply_raw(&mut other, cs);
        assert_eq!(steps(&other, sc2)[1].text(HIDDEN_KEY), "");
    }

    #[test]
    fn several_steps_are_moved_together_in_their_order() {
        let mut doc = Document::new();
        let [_, _, sc, a] = with_step(&mut doc);
        let mut ids = vec![a];
        for n in ["b", "c", "d"] {
            let (id, c) = add_step(&doc, sc, n, &Camera::default()).unwrap();
            apply_raw(&mut doc, vec![c]);
            ids.push(id);
        }
        let list =
            |doc: &Document| -> Vec<ObjectId> { steps(doc, sc).iter().map(|s| s.id).collect() };
        let cs = arrange(&doc, &[ids[3], ids[1]], 0);
        apply_raw(&mut doc, cs);
        assert_eq!(list(&doc), [ids[1], ids[3], ids[0], ids[2]]);
        let cs = arrange(&doc, &[ids[1]], 9);
        apply_raw(&mut doc, cs);
        assert_eq!(list(&doc), [ids[3], ids[0], ids[2], ids[1]]);
        // Dropped where it is, nothing changes.
        assert!(arrange(&doc, &[ids[0]], 1).is_empty());
    }
}
