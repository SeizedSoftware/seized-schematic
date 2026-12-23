//! Wire harnesses in 3D documents (T10.11; spec HWS-032, HPRJ-092): named groups of
//! placed parts and paths, created by the name template; membership set on one object and
//! propagated to everything connected to it (by wires, routing and constraints), stopped by
//! wire harness separators; deleting a harness clears it everywhere; moving and rotating a
//! whole harness about its bounding box.

use std::collections::{BTreeSet, VecDeque};

use crate::command::Change;
use crate::harness_doc as hd;
use crate::harness_manipulate as hm;
use crate::harness_navigator as hn;
use crate::harness_paths::{self as hpa, End, EndSide};
use crate::harness_routing as hr;
use crate::object::{Document, Object, ObjectId};
use crate::value::Value;

/// A wire harness of a 3D document.
pub const HARNESS_CLASS: &str = "harness_wire_harness";
/// The harness an object belongs to, by id.
pub const MEMBER_KEY: &str = "harness.wire_harness";
/// A wire harness's own order data, as cable units have them (HDOC-052, HDOC-056: reports
/// group harnesses by part number).
pub const PART_KEY: &str = "harness_wire_harness.part";
pub const ERP_KEY: &str = "harness_wire_harness.erp";
pub const DESCRIPTION_KEY: &str = "harness_wire_harness.description";
/// The wire harness separator (HWS-032: an Advanced property that stops propagation).
pub const SEPARATOR_KEY: &str = "harness_placement.harness_separator";
/// The document's name template for new harnesses; `{n}` is the next number.
pub const TEMPLATE_KEY: &str = "harness_document.harness_name_template";
pub const DEFAULT_TEMPLATE: &str = "WH{n}";
/// Auto propagate wire harness affiliation (HWS-032: on unless switched off).
pub const AUTO_PROPAGATE_KEY: &str = "harness_document.auto_propagate_harness";

fn id_text(id: ObjectId) -> String {
    id.0.to_string()
}

/// The harnesses of `document`, by name.
pub fn harnesses(doc: &Document, document: ObjectId) -> Vec<&Object> {
    let mut v: Vec<&Object> = doc
        .children(document)
        .filter(|o| o.class == HARNESS_CLASS)
        .collect();
    v.sort_by(|a, b| a.text(hd::NAME_KEY).cmp(b.text(hd::NAME_KEY)));
    v
}

/// The harness object `o` belongs to, if any.
pub fn harness_of(doc: &Document, o: &Object) -> Option<ObjectId> {
    let t = o.text(MEMBER_KEY);
    doc.children(o.parent?)
        .find(|h| h.class == HARNESS_CLASS && id_text(h.id) == t)
        .map(|h| h.id)
}

/// The members of harness `h`.
pub fn members(doc: &Document, document: ObjectId, h: ObjectId) -> Vec<ObjectId> {
    let t = id_text(h);
    doc.children(document)
        .filter(|o| o.text(MEMBER_KEY) == t)
        .map(|o| o.id)
        .collect()
}

/// Create (HWS-032): a harness named by the document's template, or `name` when given.
pub fn create(
    doc: &Document,
    document: ObjectId,
    name: Option<&str>,
) -> Result<(ObjectId, Change), String> {
    let taken: Vec<&str> = harnesses(doc, document)
        .iter()
        .map(|h| h.text(hd::NAME_KEY))
        .collect();
    let name = match name.map(str::trim).filter(|n| !n.is_empty()) {
        Some(n) if taken.contains(&n) => return Err(format!("{n} exists already")),
        Some(n) => n.to_string(),
        None => {
            let template = doc
                .get(document)
                .map(|d| d.text(TEMPLATE_KEY))
                .filter(|t| !t.is_empty())
                .unwrap_or(DEFAULT_TEMPLATE)
                .to_string();
            (1..)
                .map(|n| template.replace("{n}", &n.to_string()))
                .find(|c| !taken.contains(&c.as_str()))
                .expect("a free name")
        }
    };
    let mut h = Object::new(HARNESS_CLASS);
    h.parent = Some(document);
    h.props.insert_raw(hd::NAME_KEY, 0, Value::Text(name));
    Ok((h.id, Change::Insert(h)))
}

/// The harness named `name` in `document`, made when missing (harnesses from the hub).
pub fn ensure(doc: &Document, document: ObjectId, name: &str) -> (ObjectId, Vec<Change>) {
    match harnesses(doc, document)
        .into_iter()
        .find(|h| h.text(hd::NAME_KEY) == name)
    {
        Some(h) => (h.id, Vec::new()),
        None => {
            let (id, c) = create(doc, document, Some(name)).expect("a free name");
            (id, vec![c])
        }
    }
}

pub fn separator(o: &Object) -> bool {
    o.get(SEPARATOR_KEY).and_then(Value::as_bool) == Some(true)
}

/// Whether `document` propagates harness affiliation automatically.
pub fn auto_propagate(doc: &Document, document: ObjectId) -> bool {
    doc.get(document)
        .and_then(|d| d.get(AUTO_PROPAGATE_KEY))
        .and_then(Value::as_bool)
        != Some(false)
}

/// The objects directly connected to `o` in `document`: a path's end owners and the
/// organizers it runs through; a placement's paths and the paths routed through it; the
/// placements a constraint ties it to.
fn neighbours(doc: &Document, document: ObjectId, o: &Object) -> Vec<ObjectId> {
    let mut out = Vec::new();
    let key = id_text(o.id);
    for x in doc.children(document) {
        if x.id == o.id {
            continue;
        }
        if x.class == hd::PATH_CLASS {
            let ends = [EndSide::A, EndSide::B].map(|s| hpa::end(x, s));
            let touches = ends.iter().any(|e| match e {
                End::Pin { placement, .. } => *placement == o.id,
                End::Aux(a) => *a == o.id,
                End::Free(_) => false,
            });
            let through = hr::routed(x).iter().any(|s| s.organizer == o.id);
            if touches || through {
                out.push(x.id);
            }
        }
        if x.class == hn::CONSTRAINT_CLASS {
            let (held, by) = (x.text(hn::HELD_KEY), x.text(hn::BY_KEY));
            let other = if held == key {
                by
            } else if by == key {
                held
            } else {
                continue;
            };
            if let Some(p) = doc.children(document).find(|p| id_text(p.id) == other) {
                out.push(p.id);
            }
        }
    }
    if o.class == hd::PATH_CLASS {
        for s in [EndSide::A, EndSide::B] {
            match hpa::end(o, s) {
                End::Pin { placement, .. } => out.push(placement),
                End::Aux(a) => out.push(a),
                End::Free(_) => {}
            }
        }
        out.extend(hr::routed(o).iter().map(|s| s.organizer));
    }
    out
}

/// Everything connected to `start` (HWS-032), `start` included; a separator other than
/// `start` is neither taken nor passed through.
pub fn connected(doc: &Document, document: ObjectId, start: ObjectId) -> Vec<ObjectId> {
    let mut seen = BTreeSet::from([start]);
    let mut out = vec![start];
    let mut queue = VecDeque::from([start]);
    while let Some(id) = queue.pop_front() {
        let Some(o) = doc.get(id) else { continue };
        if id != start && separator(o) {
            continue;
        }
        for n in neighbours(doc, document, o) {
            if !seen.insert(n) {
                continue;
            }
            if doc.get(n).is_some_and(separator) {
                continue;
            }
            out.push(n);
            queue.push_back(n);
        }
    }
    out
}

/// The changes assigning object `id` to harness `h` (none: removing it), and with
/// `propagate` everything connected to it (HWS-032).
pub fn assign(
    doc: &Document,
    document: ObjectId,
    id: ObjectId,
    h: Option<ObjectId>,
    propagate: bool,
) -> Vec<Change> {
    let targets = if propagate {
        connected(doc, document, id)
    } else {
        vec![id]
    };
    targets
        .into_iter()
        .map(|t| match h {
            Some(h) => Change::set(t, MEMBER_KEY, Value::Text(id_text(h))),
            None => Change::SetProp {
                id: t,
                key: MEMBER_KEY.into(),
                slot: 0,
                value: None,
            },
        })
        .collect()
}

/// Propagate (HWS-032): object `id`'s harness to everything connected to it.
pub fn propagate(doc: &Document, document: ObjectId, id: ObjectId) -> Result<Vec<Change>, String> {
    let o = doc.get(id).ok_or("No such object")?;
    let h = harness_of(doc, o).ok_or("The object belongs to no wire harness")?;
    Ok(assign(doc, document, id, Some(h), true))
}

/// Deleting harness `h` (HWS-032): it goes, and every object forgets it.
pub fn delete(doc: &Document, document: ObjectId, h: ObjectId) -> Vec<Change> {
    let mut out: Vec<Change> = members(doc, document, h)
        .into_iter()
        .map(|m| Change::SetProp {
            id: m,
            key: MEMBER_KEY.into(),
            slot: 0,
            value: None,
        })
        .collect();
    out.push(Change::Remove(h));
    out
}

/// Every point of harness `h` that moves with it: placements' positions and paths' control
/// points and free ends.
fn points_of(doc: &Document, document: ObjectId, h: ObjectId) -> Vec<[f64; 3]> {
    let mut out = Vec::new();
    for m in members(doc, document, h) {
        let Some(o) = doc.get(m) else { continue };
        if o.class == hd::PLACEMENT_CLASS {
            out.push(hd::position(o));
        } else if o.class == hd::PATH_CLASS {
            out.extend(hpa::points(doc, o).iter().map(|p| [p.at.x, p.at.y, p.at.z]));
        }
    }
    out
}

/// The centre of harness `h`'s bounding box (HWS-032: moves and turns are about it).
pub fn centre(doc: &Document, document: ObjectId, h: ObjectId) -> Option<[f64; 3]> {
    let pts = points_of(doc, document, h);
    let first = *pts.first()?;
    let (mut lo, mut hi) = (first, first);
    for p in &pts {
        for k in 0..3 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    Some([0, 1, 2].map(|k| (lo[k] + hi[k]) / 2.0))
}

/// Move (HWS-032): every member of harness `h` by `delta`.
pub fn move_by(doc: &Document, document: ObjectId, h: ObjectId, delta: [f64; 3]) -> Vec<Change> {
    hm::transform(
        doc,
        &members(doc, document, h),
        &|p| [p[0] + delta[0], p[1] + delta[1], p[2] + delta[2]],
        None,
    )
}

/// Rotate (HWS-032): every member of harness `h` by `degrees` about global axis `axis`
/// (0 = X, 1 = Y, 2 = Z) through the centre of its bounding box.
pub fn rotate(
    doc: &Document,
    document: ObjectId,
    h: ObjectId,
    axis: usize,
    degrees: f64,
) -> Vec<Change> {
    let Some(c) = centre(doc, document, h) else {
        return Vec::new();
    };
    let q = hm::axis_rotation(axis, degrees);
    hm::transform(
        doc,
        &members(doc, document, h),
        &|p| hm::rotate_about(q, c, p),
        Some(q),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::apply_raw;
    use crate::harness_library::ItemType;
    use crate::harness_paths::{Draft, PathKind};

    struct F {
        doc: Document,
        document: ObjectId,
    }

    impl F {
        fn new() -> F {
            let mut doc = Document::new();
            let d = Object::new(crate::harness_project::DOCUMENT_CLASS);
            let document = d.id;
            doc.insert(d);
            F { doc, document }
        }

        fn part(&mut self, name: &str, x: f64) -> ObjectId {
            let (id, c) = hd::new_placement(
                self.document,
                "C",
                "",
                ItemType::Connector,
                name,
                [x, 0.0, 0.0],
            );
            apply_raw(&mut self.doc, vec![c]);
            id
        }

        /// A wire between placements `a` and `b` (their auxiliary-pin-free ends: pins of a
        /// part that need not exist for connectivity).
        fn wire(&mut self, a: ObjectId, b: ObjectId) -> ObjectId {
            let mut d = Draft::new(PathKind::Wire, Default::default());
            let pin = ObjectId::new();
            d.start = Some(End::Pin { placement: a, pin });
            d.points = vec![[1.0, 5.0, 0.0]];
            let (id, cs) = hpa::finish(
                &self.doc,
                self.document,
                &d,
                End::Pin { placement: b, pin },
                None,
            )
            .unwrap();
            apply_raw(&mut self.doc, cs);
            id
        }
    }

    #[test]
    fn propagation_and_the_separator() {
        let mut f = F::new();
        let (x1, x2, plc, x3) = (
            f.part("X1", 0.0),
            f.part("X2", 100.0),
            f.part("A1", 200.0),
            f.part("X3", 300.0),
        );
        let w1 = f.wire(x1, x2);
        let w2 = f.wire(x2, plc);
        let w3 = f.wire(plc, x3);
        let (a, c) = create(&f.doc, f.document, None).unwrap();
        apply_raw(&mut f.doc, vec![c]);
        let (b, c) = create(&f.doc, f.document, None).unwrap();
        apply_raw(&mut f.doc, vec![c]);
        assert_eq!(f.doc.get(a).unwrap().text(hd::NAME_KEY), "WH1");
        assert_eq!(f.doc.get(b).unwrap().text(hd::NAME_KEY), "WH2");
        assert!(create(&f.doc, f.document, Some("WH1")).is_err());
        // T10.11 AC: with auto propagation on, assigning one connector includes all its
        // connected wires.
        assert!(auto_propagate(&f.doc, f.document));
        let cs = assign(&f.doc, f.document, x1, Some(a), true);
        apply_raw(&mut f.doc, cs);
        let m: BTreeSet<ObjectId> = members(&f.doc, f.document, a).into_iter().collect();
        assert!(m.contains(&w1) && m.contains(&w2) && m.contains(&x2));
        // Without a separator it runs through the PLC to X3.
        assert!(m.contains(&x3));
        // T10.11 AC: with the separator on the PLC, harness B's objects stay B's.
        let cs = delete(&f.doc, f.document, a);
        apply_raw(&mut f.doc, cs);
        f.doc
            .get_mut(plc)
            .unwrap()
            .props
            .insert_raw(SEPARATOR_KEY, 0, Value::Bool(true));
        let cs = assign(&f.doc, f.document, x3, Some(b), true);
        apply_raw(&mut f.doc, cs);
        let (a, c) = create(&f.doc, f.document, Some("A")).unwrap();
        apply_raw(&mut f.doc, vec![c]);
        let cs = assign(&f.doc, f.document, x1, Some(a), true);
        apply_raw(&mut f.doc, cs);
        let in_a: BTreeSet<ObjectId> = members(&f.doc, f.document, a).into_iter().collect();
        assert_eq!(in_a, BTreeSet::from([x1, w1, x2, w2]));
        let in_b: BTreeSet<ObjectId> = members(&f.doc, f.document, b).into_iter().collect();
        assert_eq!(in_b, BTreeSet::from([x3, w3]));
        // Propagate by hand from a single assignment.
        let cs = assign(&f.doc, f.document, x3, None, true);
        apply_raw(&mut f.doc, cs);
        let cs = assign(&f.doc, f.document, x3, Some(b), false);
        apply_raw(&mut f.doc, cs);
        assert_eq!(members(&f.doc, f.document, b), vec![x3]);
        let cs = propagate(&f.doc, f.document, x3).unwrap();
        apply_raw(&mut f.doc, cs);
        assert_eq!(members(&f.doc, f.document, b).len(), 2);
        // T10.11 AC: deleting a harness clears it on all objects.
        let cs = delete(&f.doc, f.document, a);
        apply_raw(&mut f.doc, cs);
        assert!(f.doc.get(a).is_none());
        for id in [x1, w1, x2, w2] {
            assert!(f.doc.get(id).unwrap().text(MEMBER_KEY).is_empty());
        }
    }

    #[test]
    fn moving_and_rotating_a_whole_harness() {
        let mut f = F::new();
        let (x1, x2) = (f.part("X1", 0.0), f.part("X2", 100.0));
        let w = f.wire(x1, x2);
        let (h, c) = create(&f.doc, f.document, None).unwrap();
        apply_raw(&mut f.doc, vec![c]);
        let cs = assign(&f.doc, f.document, x1, Some(h), true);
        apply_raw(&mut f.doc, cs);
        let cs = move_by(&f.doc, f.document, h, [0.0, 0.0, 10.0]);
        apply_raw(&mut f.doc, cs);
        assert_eq!(hd::position(f.doc.get(x2).unwrap()), [100.0, 0.0, 10.0]);
        let cp = hpa::control_points(&f.doc, w)[0];
        assert_eq!(
            hpa::CP_POSITION_KEYS.map(|k| cp.get(k).and_then(Value::as_dec).unwrap()),
            [1.0, 5.0, 10.0]
        );
        // A half turn about Z through the centre swaps the two connectors.
        let c0 = centre(&f.doc, f.document, h).unwrap();
        let cs = rotate(&f.doc, f.document, h, 2, 180.0);
        apply_raw(&mut f.doc, cs);
        let p1 = hd::position(f.doc.get(x1).unwrap());
        let want = [2.0 * c0[0], 2.0 * c0[1], 10.0];
        for k in 0..3 {
            assert!((p1[k] - want[k]).abs() < 1e-9, "{p1:?} {want:?}");
        }
        // The placement turned with it: qw = cos 90° = 0, qz = 1.
        let o = f.doc.get(x1).unwrap();
        let qz = o
            .get(hd::TRANSFORM_KEYS[6])
            .and_then(Value::as_dec)
            .unwrap();
        assert!((qz.abs() - 1.0).abs() < 1e-9);
    }
}
