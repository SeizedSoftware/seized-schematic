//! Fixed lengths (T10.42; spec HPRJ-074): a path's required length with its tolerance (its
//! own, or the document's relative and absolute default), whether its Length lies within
//! it, the annotation shown while editing, the snap that moves a part so a snapping path
//! takes exactly its required length, and the block on control point moves that would
//! stretch a routed fixed-length path beyond it.

use crate::command::Change;
use crate::harness_doc as hd;
use crate::harness_paths as hpa;
use crate::harness_protection as pr;
use crate::harness_routing as hr;
use crate::object::{Document, Object, ObjectId};
use crate::value::Value;

pub const FIXED_KEY: &str = "harness_path.fixed_length";
pub const REQUIRED_KEY: &str = "harness_path.required_length";
pub const SNAP_KEY: &str = "harness_path.fixed_length_snap";
/// The path's own tolerance, mm, when Customized tolerance is set.
pub const TOLERANCE_KEY: &str = "harness_path.fixed_length_tolerance";
/// The document's default tolerance: relative, % of the required length, and absolute, mm;
/// the larger one holds.
pub const RELATIVE_KEY: &str = "harness_document.length_tolerance_relative";
pub const ABSOLUTE_KEY: &str = "harness_document.length_tolerance_absolute";
pub const DEFAULT_RELATIVE: f64 = 1.0;
pub const DEFAULT_ABSOLUTE: f64 = 1.0;

/// A path's fixed length.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fixed {
    pub required: f64,
    pub tolerance: f64,
    pub snap: bool,
}

/// Snapping of a length fixed from now on, and whether its annotation is shown while something
/// is dragged (HPRJ-074's length calculation settings).
pub const SNAP_SETTING: &str = "project.harness.fixed_length.snap";
pub const ANNOTATION_SETTING: &str = "project.harness.fixed_length.annotation";

/// The objects of `document` that can have a fixed length: its paths and the protections over
/// its bundles.
fn measured(doc: &Document, document: ObjectId) -> impl Iterator<Item = &Object> {
    doc.children(document).filter(|o| can(o))
}

/// Whether `o` can have a fixed length.
pub fn can(o: &Object) -> bool {
    o.class == hd::PATH_CLASS || o.class == pr::CLASS
}

/// `o`'s Length, before it is rounded: only that changes smoothly with a motion.
fn exact(doc: &Document, o: &Object) -> f64 {
    match o.class == pr::CLASS {
        true => crate::harness_report_cells::protection_length(doc, o).unwrap_or(0.0),
        false => hr::exact_length(doc, o),
    }
}

/// `o`'s Length as reports give it.
pub fn length(doc: &Document, o: &Object) -> f64 {
    crate::harness_reports::rounded(doc, exact(doc, o))
}

fn dec(o: &Object, key: &str) -> Option<f64> {
    o.get(key).and_then(Value::as_dec)
}

/// Path `o`'s fixed length, when it has one.
pub fn fixed(doc: &Document, o: &Object) -> Option<Fixed> {
    if o.get(FIXED_KEY).and_then(Value::as_bool) != Some(true) {
        return None;
    }
    let required = dec(o, REQUIRED_KEY)?;
    let tolerance = dec(o, TOLERANCE_KEY).unwrap_or_else(|| {
        let d = o.parent.and_then(|d| doc.get(d));
        let rel = d
            .and_then(|d| dec(d, RELATIVE_KEY))
            .unwrap_or(DEFAULT_RELATIVE);
        let abs = d
            .and_then(|d| dec(d, ABSOLUTE_KEY))
            .unwrap_or(DEFAULT_ABSOLUTE);
        (required * rel / 100.0).max(abs)
    });
    Some(Fixed {
        required,
        tolerance,
        snap: o.get(SNAP_KEY).and_then(Value::as_bool) == Some(true),
    })
}

/// The changes giving path `o` a fixed length of `required` with snapping `snap` and its
/// own `tolerance` (none: the document's default), or none with `required` unset.
pub fn set(
    o: &Object,
    required: Option<f64>,
    snap: bool,
    tolerance: Option<f64>,
) -> Result<Vec<Change>, String> {
    let Some(required) = required else {
        return Ok(vec![Change::set(o.id, FIXED_KEY, Value::Bool(false))]);
    };
    if required <= 0.0 {
        return Err("The required length must be more than 0".into());
    }
    if tolerance.is_some_and(|t| t < 0.0) {
        return Err("The tolerance cannot be negative".into());
    }
    Ok(vec![
        Change::set(o.id, FIXED_KEY, Value::Bool(true)),
        Change::set(o.id, REQUIRED_KEY, Value::Dec(required)),
        Change::set(o.id, SNAP_KEY, Value::Bool(snap)),
        Change::SetProp {
            id: o.id,
            key: TOLERANCE_KEY.into(),
            slot: 0,
            value: tolerance.map(Value::Dec),
        },
    ])
}

/// Whether path `o`'s Length lies within the tolerance of its required length (HPRJ-074:
/// the tasks list's Fixed length check); none without a fixed length.
pub fn within(doc: &Document, o: &Object) -> Option<bool> {
    let f = fixed(doc, o)?;
    Some((length(doc, o) - f.required).abs() <= f.tolerance + 1e-9)
}

/// What `o` is called: a protection has no name of its own but its part's number.
fn label(o: &Object) -> &str {
    match o.class == pr::CLASS {
        true => o.text(pr::PART_KEY),
        false => o.text(hd::NAME_KEY),
    }
}

/// The annotation shown for path `o` while editing (HPRJ-074): its name, its Length and, of
/// a fixed one, the required length.
pub fn annotation(doc: &Document, o: &Object) -> String {
    let required = fixed(doc, o).map_or(String::new(), |f| format!(" / {:.1}", f.required));
    format!("{}: {:.1}{required} mm", label(o), length(doc, o))
}

/// `doc` with `changes` applied: how the document would be.
fn with(doc: &Document, changes: &[Change]) -> Document {
    let mut d = doc.clone();
    crate::command::apply_raw(&mut d, changes.to_vec());
    d
}

/// How much of a motion is made (HPRJ-074), `by` giving the changes of a share of it: a
/// snapping fixed-length path whose Length it brings within the tolerance gets exactly its
/// required length, the motion a little shorter or longer for it; else 1, all of it.
pub fn snap(
    doc: &Document,
    document: ObjectId,
    by: &dyn Fn(f64) -> Result<Vec<Change>, String>,
) -> f64 {
    for p in measured(doc, document) {
        let Some(f) = fixed(doc, p).filter(|f| f.snap) else {
            continue;
        };
        let at = |t: f64| {
            by(t)
                .ok()
                .map(|cs| with(doc, &cs))
                .and_then(|d| d.get(p.id).map(|o| exact(&d, o)))
        };
        let Some(at_one) = at(1.0) else { continue };
        if (at_one - f.required).abs() > f.tolerance {
            continue;
        }
        // The secant method from the motion as asked: the length changes smoothly with it.
        let (mut t0, mut l0) = (1.0, at_one);
        let Some(l1) = at(0.9) else { continue };
        let (mut t1, mut l1) = (0.9, l1);
        for _ in 0..12 {
            if (l1 - l0).abs() < 1e-12 {
                break;
            }
            let t = t1 + (f.required - l1) * (t1 - t0) / (l1 - l0);
            let Some(l) = at(t) else { break };
            (t0, l0, t1, l1) = (t1, l1, t, l);
            if (l - f.required).abs() < 1e-6 {
                return t;
            }
        }
    }
    1.0
}

/// The annotations of the fixed-length paths `changes` would make longer or shorter, with
/// whether each stays within its tolerance (HPRJ-074: shown while something is dragged).
pub fn live(doc: &Document, document: ObjectId, changes: &[Change]) -> Vec<(String, bool)> {
    let paths: Vec<&Object> = measured(doc, document)
        .filter(|o| fixed(doc, o).is_some())
        .collect();
    if paths.is_empty() {
        return Vec::new();
    }
    let after = with(doc, changes);
    paths
        .into_iter()
        .filter_map(|p| {
            let o = after.get(p.id)?;
            let changed = (length(&after, o) - length(doc, p)).abs() > 1e-9;
            changed.then(|| Some((annotation(&after, o), within(&after, o)?)))?
        })
        .collect()
}

/// The block on control point moves (HPRJ-074): moving control point `cp` to `to` is
/// refused when a fixed-length path routed through its organizer would be stretched beyond
/// its tolerance. The message names it; Alt overrides in the app.
pub fn blocked(doc: &Document, document: ObjectId, cp: ObjectId, to: [f64; 3]) -> Option<String> {
    let organizer = doc.get(cp)?.parent?;
    let moved: Vec<Change> = hpa::CP_POSITION_KEYS
        .iter()
        .zip(to)
        .map(|(k, v)| Change::set(cp, k, Value::Dec(v)))
        .collect();
    let after = with(doc, &moved);
    doc.children(document)
        .filter(|o| o.class == hd::PATH_CLASS && o.id != organizer)
        .filter(|o| hr::routed(o).iter().any(|s| s.organizer == organizer))
        .find_map(|o| {
            let f = fixed(doc, o)?;
            let before = length(doc, o);
            let now = length(&after, after.get(o.id)?);
            (now > before && now > f.required + f.tolerance).then(|| {
                format!(
                    "{} reaches its fixed length ({:.1} mm); hold Alt to move anyway",
                    o.text(hd::NAME_KEY),
                    f.required
                )
            })
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::apply_raw;
    use crate::harness_library::ItemType;
    use crate::harness_manipulate as hm;
    use crate::harness_paths::End;
    use crate::harness_paths::{Draft, PathKind};
    use crate::harness_pins as pn;
    use crate::harness_routing::Segment;
    use seized_geom::harness_path::Interpolation;

    /// X1 at 0 and X2 at 290, each with pin 1, and a straight wire W1 between them.
    fn fixture() -> (Document, ObjectId, ObjectId, ObjectId) {
        let mut doc = Document::new();
        let d = Object::new(crate::harness_project::DOCUMENT_CLASS);
        let document = d.id;
        doc.insert(d);
        let root = Object::new(crate::props::class::PROJECT);
        let mut store = Object::new(crate::parts::DATABASE_CLASS);
        store.parent = Some(root.id);
        let mut part = Object::new(crate::parts::CLASS);
        part.parent = Some(store.id);
        part.props
            .insert_raw(crate::parts::NUMBER_KEY, 0, Value::Text("C".into()));
        let mut pin = Object::new(pn::PIN_CLASS);
        pin.parent = Some(part.id);
        pin.props
            .insert_raw(pn::DESIGNATION_KEY, 0, Value::Text("1".into()));
        let pin_id = pin.id;
        for o in [root, store, part, pin] {
            doc.insert(o);
        }
        let (x1, c1) = hd::new_placement(document, "C", "", ItemType::Connector, "X1", [0.0; 3]);
        let (x2, c2) = hd::new_placement(
            document,
            "C",
            "",
            ItemType::Connector,
            "X2",
            [290.0, 0.0, 0.0],
        );
        apply_raw(&mut doc, vec![c1, c2]);
        let mut d = Draft::new(PathKind::Wire, Interpolation::Spline);
        d.start = Some(End::Pin {
            placement: x1,
            pin: pin_id,
        });
        let end = End::Pin {
            placement: x2,
            pin: pin_id,
        };
        let (w, cs) = hpa::finish(&doc, document, &d, end, None).unwrap();
        apply_raw(&mut doc, cs);
        (doc, document, x2, w)
    }

    /// Moving `ids` by `d` as the application does it: [`snap`]ped.
    fn snap_delta(doc: &Document, document: ObjectId, ids: &[ObjectId], d: [f64; 3]) -> [f64; 3] {
        let share = |t: f64| d.map(|v| v * t);
        let by = |t| hm::move_objects(doc, document, ids, share(t), false);
        share(snap(doc, document, &by))
    }

    #[test]
    fn a_connector_moved_near_the_required_length_snaps_onto_it() {
        let (mut doc, document, x2, w) = fixture();
        assert!((hr::length(&doc, doc.get(w).unwrap()) - 290.0).abs() < 1e-9);
        // HPRJ-074 AC: required 300 with tolerance 2.
        let cs = set(doc.get(w).unwrap(), Some(300.0), true, Some(2.0)).unwrap();
        apply_raw(&mut doc, cs);
        assert_eq!(within(&doc, doc.get(w).unwrap()), Some(false));
        // Moved 9 mm (299): within the tolerance, the move becomes 10.
        let d = snap_delta(&doc, document, &[x2], [9.0, 0.0, 0.0]);
        assert!((d[0] - 10.0).abs() < 1e-6, "{d:?}");
        let cs = hm::move_objects(&doc, document, &[x2], d, false).unwrap();
        apply_raw(&mut doc, cs);
        let o = doc.get(w).unwrap();
        assert!((hr::length(&doc, o) - 300.0).abs() < 1e-6);
        assert_eq!(within(&doc, o), Some(true));
        assert_eq!(annotation(&doc, o), "W1: 300.0 / 300.0 mm");
        // Moved 20 mm on (320): beyond the tolerance, no snap.
        assert_eq!(
            snap_delta(&doc, document, &[x2], [20.0, 0.0, 0.0]),
            [20.0, 0.0, 0.0]
        );
        // Without snapping, none either.
        let cs = set(doc.get(w).unwrap(), Some(301.0), false, Some(2.0)).unwrap();
        apply_raw(&mut doc, cs);
        assert_eq!(
            snap_delta(&doc, document, &[x2], [0.5, 0.0, 0.0]),
            [0.5, 0.0, 0.0]
        );
        // The document's default: the larger of 1 % and 1 mm.
        let cs = set(doc.get(w).unwrap(), Some(300.0), true, None).unwrap();
        apply_raw(&mut doc, cs);
        assert_eq!(fixed(&doc, doc.get(w).unwrap()).unwrap().tolerance, 3.0);
        assert!(set(doc.get(w).unwrap(), Some(0.0), true, None).is_err());
    }

    #[test]
    fn a_protection_has_a_fixed_length_and_lengths_are_rounded() {
        let (mut doc, document, _, w) = fixture();
        let mut d = Draft::new(PathKind::Bundle, Interpolation::Spline);
        d.start = Some(End::Free([0.0; 3]));
        let (b, cs) = hpa::finish(&doc, document, &d, End::Free([98.0, 0.0, 0.0]), None).unwrap();
        apply_raw(&mut doc, cs);
        let mut wrap = Object::new(pr::CLASS);
        wrap.parent = Some(document);
        wrap.props
            .insert_raw(pr::PART_KEY, 0, Value::Text("WRAP".into()));
        let id = wrap.id;
        doc.insert(wrap);
        let over = Segment {
            organizer: b,
            index: 0,
        };
        let cs = pr::lay(&doc, id, &[over]).unwrap();
        apply_raw(&mut doc, cs);
        let cs = set(doc.get(id).unwrap(), Some(100.0), true, Some(1.0)).unwrap();
        apply_raw(&mut doc, cs);
        let at = |doc: &Document| within(doc, doc.get(id).unwrap());
        assert_eq!(at(&doc), Some(false));
        let root = doc
            .of_class(crate::props::class::PROJECT)
            .next()
            .unwrap()
            .id;
        let step = Change::set(root, crate::harness_reports::ROUNDING_KEY, Value::Dec(25.0));
        apply_raw(&mut doc, vec![step]);
        assert_eq!(at(&doc), Some(true));
        let said = annotation(&doc, doc.get(id).unwrap());
        assert_eq!(said, "WRAP: 100.0 / 100.0 mm");
        assert_eq!(hr::length(&doc, doc.get(w).unwrap()), 300.0);
        assert_eq!(hr::exact_length(&doc, doc.get(w).unwrap()), 290.0);
    }

    #[test]
    fn a_control_point_move_stretching_a_routed_fixed_wire_is_blocked() {
        let (mut doc, document, _, w) = fixture();
        // A bundle under the wire, which runs through both its segments.
        let mut d = Draft::new(PathKind::Bundle, Interpolation::Spline);
        d.start = Some(End::Free([0.0; 3]));
        d.points = vec![[145.0, 0.0, 0.0]];
        let (b, cs) = hpa::finish(&doc, document, &d, End::Free([290.0, 0.0, 0.0]), None).unwrap();
        apply_raw(&mut doc, cs);
        let route = [0, 1].map(|index| Segment {
            organizer: b,
            index,
        });
        apply_raw(&mut doc, vec![hr::set_routed(w, &route)]);
        let cs = set(doc.get(w).unwrap(), Some(300.0), false, Some(2.0)).unwrap();
        apply_raw(&mut doc, cs);
        let cp = hpa::control_points(&doc, b)[0].id;
        // A little bend keeps it within 302; a large one is refused.
        assert_eq!(blocked(&doc, document, cp, [145.0, 20.0, 0.0]), None);
        let m = blocked(&doc, document, cp, [145.0, 150.0, 0.0]).unwrap();
        assert!(m.starts_with("W1 reaches its fixed length"), "{m}");
    }
}
