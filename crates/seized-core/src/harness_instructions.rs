//! Work instructions (T10.82; spec HPRJ-068): scenarios of a harness 3D document, each a
//! list of steps. A step has a short description and details, and keeps the scene it was
//! made in: the camera, which objects were hidden and highlighted, and the cutting planes.
//! Each part is restored when the step is applied, if the step's toggle for it is on. Steps
//! and scenarios are marked done; Reset clears the marks.
//!
//! The scene state is kept in the same forms as saved views (HPRJ-066): the camera text, id
//! lists and the cutting planes' copy, through the functions saved views use.

use seized_geom::view3d::Camera;

use crate::command::Change;
use crate::harness_cutting as hc;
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

/// Add scenario: `name` (a free `Scenario n` when empty) at the end of `document`'s list.
pub fn add_scenario(doc: &Document, document: ObjectId, name: &str) -> (ObjectId, Change) {
    let name = match name.trim() {
        "" => (1..)
            .map(|n| format!("Scenario {n}"))
            .find(|c| {
                !scenarios(doc, document)
                    .iter()
                    .any(|s| s.text(NAME_KEY) == c)
            })
            .expect("a free name"),
        n => n.to_string(),
    };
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

/// Add step: `short` at the end of `scenario`, keeping the scene as it is now with `camera`.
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
    let mut o = Object::new(STEP_CLASS);
    o.parent = Some(scenario);
    o.props
        .insert_raw(NAME_KEY, 0, Value::Text(short.trim().to_string()));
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

fn uses(step: &Object, k: usize) -> bool {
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

/// Moves `id` (a scenario or a step) one place up or down among its siblings.
pub fn shift(doc: &Document, id: ObjectId, up: bool) -> Vec<Change> {
    let Some(o) = doc.get(id) else {
        return Vec::new();
    };
    let Some(parent) = o.parent else {
        return Vec::new();
    };
    let list = sorted(doc, parent, &o.class);
    let Some(k) = list.iter().position(|x| x.id == id) else {
        return Vec::new();
    };
    let other = if up { k.checked_sub(1) } else { Some(k + 1) };
    let Some(other) = other.and_then(|j| list.get(j)) else {
        return Vec::new();
    };
    vec![
        Change::set(id, ORDER_KEY, Value::Int(order(other))),
        Change::set(other.id, ORDER_KEY, Value::Int(order(o))),
    ]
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
        let cs = shift(&doc, s2, true);
        apply_raw(&mut doc, cs);
        assert_eq!(steps(&doc, sc)[0].id, s2);
        let cs = reset(&doc, sc);
        apply_raw(&mut doc, cs);
        assert_eq!(progress(&doc, sc), (0, 2));
    }
}
