//! Deleting objects of harness 3D documents (T10.44; spec HWS-004): parts, paths and
//! auxiliary objects with what hangs on them (a path's control points and their loops, a
//! part's constraints, accessories and attached parts), a prefabricated cable as a whole
//! structure; paths that ended on a deleted part keep their end there, free, and paths routed
//! through a deleted organizer leave it.

use crate::command::Change;
use crate::harness_doc as hd;
use crate::harness_loops as lp;
use crate::harness_manipulate as hm;
use crate::harness_paths::{self as hpa, End, EndSide};
use crate::harness_routing as hr;
use crate::object::{Document, ObjectId};

/// The changes deleting `ids` from document `document` (HWS-004).
pub fn delete(doc: &Document, document: ObjectId, ids: &[ObjectId]) -> Vec<Change> {
    // What goes: the objects, whole prefabricated structures.
    let mut gone: Vec<ObjectId> = Vec::new();
    let mut out = Vec::new();
    let mut hanging: Vec<ObjectId> = Vec::new();
    // HWS-004: a prefabricated cable goes with a part its wires were connected to by hand.
    let mut wanted: Vec<ObjectId> = ids.to_vec();
    let (nodes, members) = crate::harness_pattern::whole(doc, document, ids);
    out.extend(nodes.iter().map(|n| Change::Remove(*n)));
    wanted.retain(|id| !nodes.contains(id));
    wanted.extend(members);
    wanted.extend(
        doc.children(document)
            .filter(|o| o.class == hd::PATH_CLASS && crate::harness_cable_place::conductor(doc, o))
            .filter(|o| {
                [EndSide::A, EndSide::B].iter().any(|s| {
                    matches!(hpa::end(o, *s), End::Pin { placement, .. } if ids.contains(&placement))
                })
            })
            .filter(|o| !crate::harness_cable_map::structure(doc, document, o.id).is_empty())
            .map(|o| o.id),
    );
    for id in &wanted {
        // HPRJ-060, HPRJ-061: a constraint goes with those below it, a pattern's node leaves
        // its members.
        match doc.get(*id).map(|o| o.class.as_str()) {
            Some(hm::CONSTRAINT_CLASS) => {
                let below = hm::delete_constraint(doc, document, *id);
                hanging.extend(below.into_iter().filter_map(|c| match c {
                    Change::Remove(id) => Some(id),
                    _ => None,
                }));
                continue;
            }
            Some(crate::harness_pattern::CLASS) => {
                out.extend(crate::harness_pattern::delete_node(doc, document, *id));
                continue;
            }
            _ => {}
        }
        let mut with = crate::harness_cable_map::structure(doc, document, *id);
        if with.is_empty() {
            with.push(*id);
        }
        for x in with {
            if doc.get(x).is_some_and(|o| o.parent == Some(document)) && !gone.contains(&x) {
                gone.push(x);
            }
        }
    }
    // What hangs on them: control points with their loops, constraints.
    for id in &gone {
        hanging.extend(
            crate::harness_panel_layout::items(doc, *id)
                .iter()
                .map(|o| o.id),
        );
        for c in hpa::control_points(doc, *id) {
            hanging.push(c.id);
            hanging.extend(
                doc.children(document)
                    .filter(|l| l.class == lp::CLASS && l.text(lp::AT_KEY) == c.id.0.to_string())
                    .map(|l| l.id),
            );
        }
        hanging.extend(
            hm::constraints(doc, document)
                .into_iter()
                .filter(|c| hm::ends(c).is_some_and(|(m, s)| m == *id || s == *id))
                .map(|c| c.id),
        );
        // Accessories and attached parts on it, with a graphical one's placed part.
        for a in doc.children(document).filter(|a| {
            [
                crate::harness_accessories::HOST_KEY,
                crate::harness_attached::PLACEMENT_KEY,
                crate::harness_attached::WIRE_KEY,
                crate::harness_protection::HOST_KEY,
                // A tie or label goes with its path, a graphical attached part with its place.
                crate::harness_ties::ON_PATH_KEY,
                crate::harness_attached::SHOWN_KEY,
            ]
            .iter()
            .any(|k| ObjectId::parse(a.text(k)) == Some(*id))
        }) {
            hanging.push(a.id);
            if let Some(s) = ObjectId::parse(a.text(crate::harness_attached::SHOWN_KEY)) {
                hanging.push(s);
            }
        }
    }
    // The paths that stay: ends on a deleted part freed where they were, routes out of a
    // deleted organizer.
    for o in doc
        .children(document)
        .filter(|o| o.class == hd::PATH_CLASS && !gone.contains(&o.id))
    {
        for side in [EndSide::A, EndSide::B] {
            let e = hpa::end(o, side);
            let on_gone = match e {
                End::Pin { placement, .. } => gone.contains(&placement),
                End::Aux(a) => gone.contains(&a),
                End::Free(_) => false,
            };
            if on_gone && let Some(at) = hpa::end_position(doc, e) {
                out.extend(hpa::end_changes(o.id, side, End::Free(at)));
            }
        }
        let route = hr::routed(o);
        let kept: Vec<_> = route
            .iter()
            .copied()
            .filter(|s| !gone.contains(&s.organizer))
            .collect();
        if kept.len() != route.len() {
            out.push(hr::set_routed(o.id, &kept));
        }
    }
    // HWS-031: a deleted box takes its main part; its members stay, out of any box.
    let (mains, freed) = crate::harness_boxes::release(doc, document, &gone);
    hanging.extend(mains);
    out.extend(freed);
    // HWS-035: a deleted strip leaves its members.
    out.extend(crate::harness_terminal_strips::release(
        doc, document, &gone,
    ));
    // HWS-034: deleted objects leave their complex entities; a deleted entity leaves its
    // objects.
    out.extend(crate::harness_complex::forget(doc, document, &gone));
    // HWS-033: deleted objects leave their cable units; a deleted unit leaves its objects.
    out.extend(crate::harness_cable_units::forget(doc, document, &gone));
    // HWS-026: a junction goes with any of its trays; deleting the junction leaves them.
    hanging.extend(
        doc.children(document)
            .filter(|j| j.class == crate::harness_trays::JUNCTION_CLASS)
            .filter(|j| {
                crate::harness_trays::junction_trays(j)
                    .iter()
                    .any(|t| gone.contains(t))
            })
            .map(|j| j.id),
    );
    // Protections leave deleted bundles; one covering nothing more goes.
    for p in doc
        .children(document)
        .filter(|o| o.class == crate::harness_protection::CLASS && !gone.contains(&o.id))
    {
        let before = crate::harness_protection::covers(p);
        let kept: Vec<_> = before
            .iter()
            .copied()
            .filter(|s| !gone.contains(&s.organizer))
            .collect();
        if kept.is_empty() {
            hanging.push(p.id);
        } else if kept.len() != before.len() {
            out.push(Change::set(
                p.id,
                crate::harness_protection::COVERS_KEY,
                crate::value::Value::Text(hr::segments_text(&kept)),
            ));
        }
    }
    // Each removed once, the deleted objects themselves last.
    hanging.sort();
    hanging.dedup();
    hanging.retain(|h| !gone.contains(h));
    out.extend(hanging.into_iter().map(Change::Remove));
    out.extend(gone.into_iter().map(Change::Remove));
    out
}
