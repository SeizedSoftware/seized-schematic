//! Loops (T10.42; spec HPRJ-082): extra length stored on a control point of a bundle,
//! cable or wire, counted in its host's length. A loop's length is its turns around its
//! diameter unless set otherwise; it belongs to its host's wire harness.

use crate::command::Change;
use crate::harness_doc as hd;
use crate::harness_paths as hpa;
use crate::object::{Document, Object, ObjectId};
use crate::value::Value;

pub const CLASS: &str = "harness_loop";
/// The control point the loop sits on.
pub const AT_KEY: &str = "harness_loop.control_point";
pub const DIAMETER_KEY: &str = "harness_loop.diameter";
pub const TURNS_KEY: &str = "harness_loop.turns";
/// The length the loop stores, mm.
pub const LENGTH_KEY: &str = "harness_loop.length";

/// The length of `turns` turns around `diameter`, mm.
pub fn turns_length(diameter: f64, turns: i64) -> f64 {
    std::f64::consts::PI * diameter * turns as f64
}

/// The loop's host path: the path its control point belongs to.
pub fn host(doc: &Document, o: &Object) -> Option<ObjectId> {
    ObjectId::parse(o.text(AT_KEY))
        .and_then(|cp| doc.get(cp))
        .and_then(|cp| cp.parent)
}

/// The loops of path `path`.
pub fn of_path<'a>(doc: &'a Document, path: &Object) -> Vec<&'a Object> {
    let Some(document) = path.parent else {
        return Vec::new();
    };
    doc.children(document)
        .filter(|o| o.class == CLASS && host(doc, o) == Some(path.id))
        .collect()
}

/// The length path `o`'s loops add to it, mm (HPRJ-082: embedded length).
pub fn embedded(doc: &Document, o: &Object) -> f64 {
    of_path(doc, o)
        .iter()
        .map(|l| l.get(LENGTH_KEY).and_then(Value::as_dec).unwrap_or(0.0))
        // From 0.0: an empty f64 sum is -0.0, which reports would print.
        .fold(0.0, |a, b| a + b)
}

/// Loop (HPRJ-082): a loop of `turns` turns of `diameter` on control point `cp` of a
/// bundle, cable or wire in `document`, of its host's wire harness.
pub fn add(
    doc: &Document,
    document: ObjectId,
    cp: ObjectId,
    diameter: f64,
    turns: i64,
) -> Result<(ObjectId, Change), String> {
    let c = doc
        .get(cp)
        .filter(|c| c.class == hpa::CONTROL_POINT_CLASS)
        .ok_or("Click a control point")?;
    let path = c.parent.and_then(|p| doc.get(p)).ok_or("No such path")?;
    if path.parent != Some(document) {
        return Err("The control point is not in this document".into());
    }
    if diameter <= 0.0 || turns < 1 {
        return Err("A loop needs a diameter and at least one turn".into());
    }
    let mut o = Object::new(CLASS);
    o.parent = Some(document);
    o.props.insert_raw(AT_KEY, 0, Value::Text(cp.0.to_string()));
    o.props.insert_raw(DIAMETER_KEY, 0, Value::Dec(diameter));
    o.props.insert_raw(TURNS_KEY, 0, Value::Int(turns));
    o.props
        .insert_raw(LENGTH_KEY, 0, Value::Dec(turns_length(diameter, turns)));
    let n = doc.children(document).filter(|x| x.class == CLASS).count() + 1;
    o.props
        .insert_raw(hd::NAME_KEY, 0, Value::Text(format!("L{n}")));
    if let Some(h) = path.get(crate::harness_groups::MEMBER_KEY) {
        o.props
            .insert_raw(crate::harness_groups::MEMBER_KEY, 0, h.clone());
    }
    Ok((o.id, Change::Insert(o)))
}

/// The change setting how much loop `o` stores by itself, whatever its turns come to.
pub fn set_length(o: &Object, length: f64) -> Result<Change, String> {
    if length <= 0.0 {
        return Err("A loop stores some length".into());
    }
    Ok(Change::set(o.id, LENGTH_KEY, Value::Dec(length)))
}

/// The changes setting loop `o`'s diameter and turns, its length following them.
pub fn set_turns(o: &Object, diameter: f64, turns: i64) -> Result<Vec<Change>, String> {
    if diameter <= 0.0 || turns < 1 {
        return Err("A loop needs a diameter and at least one turn".into());
    }
    Ok(vec![
        Change::set(o.id, DIAMETER_KEY, Value::Dec(diameter)),
        Change::set(o.id, TURNS_KEY, Value::Int(turns)),
        Change::set(o.id, LENGTH_KEY, Value::Dec(turns_length(diameter, turns))),
    ])
}
