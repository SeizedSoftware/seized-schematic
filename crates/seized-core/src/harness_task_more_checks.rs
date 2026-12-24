//! The connection, length, grouping and library task types (T10.55, ADR-0162; spec
//! HWS-039, HWS-040): unconnected and latent wires, wires too thick for their cavity,
//! paths off their fixed length, cables of a fixed length a family member fits better
//! (resolved by replacing the cable), ambiguous names, objects of no wire harness, unused
//! wire harnesses and cable units (resolved by deleting them), invalid cable units,
//! terminal strips, obsolete parts and rapid prototypes in use.

use crate::command::Change;
use crate::harness_doc as hd;
use crate::harness_paths::{self as hpa, End, EndField, EndSide};
use crate::harness_pins as pn;
use crate::harness_tasks::{Context, Found, Said, all_said};
use crate::object::{Document, Object, ObjectId};

fn found(o: &Object, args: &[String]) -> Found {
    let mut a = vec![o.text(hd::NAME_KEY).to_string()];
    a.extend(args.iter().cloned());
    Found {
        object: o.id,
        other: None,
        args: a,
    }
}

fn fmt(x: f64) -> String {
    format!("{}", (x * 10.0).round() / 10.0)
}

fn dec(o: &Object, k: &str) -> Option<f64> {
    o.get(k)
        .and_then(|v| v.as_quantity().map(|q| q.base).or_else(|| v.as_dec()))
}

fn objects<'a>(ctx: &'a Context, class: &'a str) -> impl Iterator<Item = &'a Object> + 'a {
    ctx.doc
        .children(ctx.document)
        .filter(move |o| o.class == class)
}

fn is_wire(o: &Object) -> bool {
    o.text(hd::PATH_KIND_KEY) == "wire"
}

pub(crate) fn side_name(s: EndSide) -> String {
    let text = match s {
        EndSide::A => "start",
        EndSide::B => "end",
    };
    Said::new(text, []).stored()
}

/// Unconnected wires (HWS-039): a wire end on no pin, or on a grouped pin without being
/// mapped to one of its pins. Ends on auxiliary pins are connected.
pub(crate) fn unconnected_wires(ctx: &Context) -> Vec<Found> {
    let mut out = Vec::new();
    for w in objects(ctx, hd::PATH_CLASS)
        .filter(|w| is_wire(w) && !crate::harness_cable_place::latent(w))
    {
        for side in [EndSide::A, EndSide::B] {
            let open = match hpa::end(w, side) {
                End::Free(_) => true,
                End::Aux(_) => false,
                End::Pin { pin, .. } => {
                    ctx.doc.get(pin).is_some_and(|p| pn::kind(p).is_container())
                }
            };
            if open {
                out.push(found(w, &[side_name(side)]));
            }
        }
    }
    out
}

/// Unconnected pins (HWS-039): the pins of a grouped pin that carry no wire, in one task per
/// placed part.
pub(crate) fn unconnected_pins(ctx: &Context) -> Vec<Found> {
    objects(ctx, hd::PLACEMENT_CLASS)
        .filter_map(|p| {
            let c = crate::harness_connections::connections(ctx.doc, ctx.document, p.id).ok()?;
            let open: Vec<&str> = c
                .group
                .and(Some(c.pins.iter()))?
                .filter(|r| r.wires.is_empty())
                .map(|r| r.name.as_str())
                .collect();
            (!open.is_empty()).then(|| found(p, &[open.join(", ")]))
        })
        .collect()
}

/// Latent wires (HWS-039): a cable's wires not active yet.
pub(crate) fn latent_wires(ctx: &Context) -> Vec<Found> {
    objects(ctx, hd::PATH_CLASS)
        .filter(|w| crate::harness_cable_place::latent(w))
        .map(|w| found(w, &[]))
        .collect()
}

/// Wire does not fit to cavity (HWS-039): a wire end thicker than its pin's cavity size,
/// unless a wire terminal sits on that end; no task without a cavity size.
pub(crate) fn wire_cavities(ctx: &Context) -> Vec<Found> {
    let mut out = Vec::new();
    for w in objects(ctx, hd::PATH_CLASS).filter(|w| is_wire(w)) {
        for side in [EndSide::A, EndSide::B] {
            let End::Pin { placement, pin } = hpa::end(w, side) else {
                continue;
            };
            let (Some(pl), Some(p)) = (ctx.doc.get(placement), ctx.doc.get(pin)) else {
                continue;
            };
            let Some(part) = crate::part_reference::stored(
                ctx.doc,
                pl.text(hd::PART_KEY),
                pl.text(hd::VARIANT_KEY),
            ) else {
                continue;
            };
            let Some(cavity) = pn::setting(part, p, pn::CAVITY_SIZE_KEY)
                .and_then(|v| v.as_quantity().map(|q| q.base).or_else(|| v.as_dec()))
                .filter(|c| *c > 0.0)
            else {
                continue;
            };
            let side_key = if side == EndSide::A { "a" } else { "b" };
            let terminal = crate::harness_attached::all(ctx.doc, ctx.document)
                .iter()
                .any(|a| {
                    ObjectId::parse(a.text(crate::harness_attached::WIRE_KEY)) == Some(w.id)
                        && a.text(crate::harness_attached::SIDE_KEY) == side_key
                });
            let d = hpa::end_value(ctx.doc, w, side, EndField::OutsideDiameter).unwrap_or(0.0);
            if !terminal && d > cavity + 1e-9 {
                out.push(found(
                    w,
                    &[fmt(d), fmt(cavity), pl.text(hd::NAME_KEY).to_string()],
                ));
            }
        }
    }
    out
}

/// Fixed length (HWS-039): a path with a fixed length applied off it beyond its tolerance.
pub(crate) fn fixed_lengths(ctx: &Context) -> Vec<Found> {
    [hd::PATH_CLASS, crate::harness_protection::CLASS]
        .into_iter()
        .flat_map(|class| objects(ctx, class))
        .filter(|o| crate::harness_fixed_length::within(ctx.doc, o) == Some(false))
        .filter_map(|o| {
            let f = crate::harness_fixed_length::fixed(ctx.doc, o)?;
            Some(found(
                o,
                &[
                    fmt(crate::harness_fixed_length::length(ctx.doc, o)),
                    fmt(f.required),
                ],
            ))
        })
        .collect()
}

/// A cable part's fixed length (its delivered length), mm.
fn part_length(part: &Object) -> Option<f64> {
    dec(part, crate::harness_cable::FIXED_LENGTH_KEY).filter(|l| *l > 0.0)
}

fn family(part: &Object) -> &str {
    part.text("part.family").trim()
}

/// The family member of `part` (in `doc`'s parts copy) of the shortest fixed length that
/// still reaches `length`.
fn best_member<'a>(doc: &'a Document, part: &Object, length: f64) -> Option<&'a Object> {
    let fam = family(part);
    if fam.is_empty() {
        return None;
    }
    crate::parts_sync::stored(doc)
        .into_iter()
        .filter(|p| family(p) == fam)
        .filter_map(|p| part_length(p).map(|l| (p, l)))
        .filter(|(_, l)| *l >= length - 1e-9)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(p, _)| p)
}

/// Cable length (HWS-039): a cable of a fixed length that does not reach, or that a
/// shorter member of its family reaches too.
pub(crate) fn cable_lengths(ctx: &Context) -> Vec<Found> {
    let mut out = Vec::new();
    for c in objects(ctx, hd::PATH_CLASS) {
        if crate::harness_cable_place::cable_of(c) != Some(c.id) {
            continue;
        }
        let Some(part) =
            crate::part_reference::stored(ctx.doc, c.text(hpa::PART_KEY), c.text(hpa::VARIANT_KEY))
        else {
            continue;
        };
        let Some(fixed) = part_length(part) else {
            continue;
        };
        let length = crate::harness_routing::length(ctx.doc, c);
        let better = best_member(ctx.doc, part, length).filter(|b| b.id != part.id);
        if length > fixed + 1e-9 || better.is_some() {
            let suggested = better.and_then(part_length).map_or_else(
                || Said::new("nothing", []).stored(),
                |l| format!("{} mm", fmt(l)),
            );
            out.push(found(c, &[fmt(fixed), fmt(length), suggested]));
        }
    }
    out
}

/// Resolve a cable length task: the cable replaced by the family member that fits best.
pub(crate) fn swap_family_member(
    doc: &Document,
    document: ObjectId,
    cable: ObjectId,
) -> Result<Vec<Change>, String> {
    let c = doc.get(cable).ok_or("No such cable")?;
    let part = crate::part_reference::stored(doc, c.text(hpa::PART_KEY), c.text(hpa::VARIANT_KEY))
        .ok_or("The cable's part is not in the project")?;
    let length = crate::harness_routing::length(doc, c);
    let best = best_member(doc, part, length).ok_or_else(|| {
        format!(
            "No member of the family of {} reaches {} mm",
            c.text(hd::NAME_KEY),
            fmt(length)
        )
    })?;
    crate::harness_replace::replace_cable(doc, document, cable, best).map_err(|m| m.join(", "))
}

/// Ambiguous names (HWS-040): names held twice within one node of the tree.
pub(crate) fn ambiguous_names(ctx: &Context) -> Vec<Found> {
    let mut out = Vec::new();
    for g in hd::tree(ctx.doc, ctx.document) {
        let objs: Vec<&Object> = g.rows.iter().filter_map(|r| ctx.doc.get(*r)).collect();
        for o in &objs {
            let n = o.text(hd::NAME_KEY);
            if !n.is_empty() && objs.iter().filter(|x| x.text(hd::NAME_KEY) == n).count() > 1 {
                out.push(found(o, &[]));
            }
        }
    }
    out
}

/// Wire harness ID (HWS-040): with wire harnesses in the document, a placed part or path
/// of none (a cable's content goes with its cable).
pub(crate) fn harness_ids(ctx: &Context) -> Vec<Found> {
    if crate::harness_groups::harnesses(ctx.doc, ctx.document).is_empty() {
        return Vec::new();
    }
    ctx.doc
        .children(ctx.document)
        .filter(|o| o.class == hd::PLACEMENT_CLASS || o.class == hd::PATH_CLASS)
        .filter(|o| o.text(crate::harness_cable_place::CABLE_KEY).is_empty())
        .filter(|o| crate::harness_groups::harness_of(ctx.doc, o).is_none())
        .map(|o| found(o, &[]))
        .collect()
}

pub(crate) fn unused_harnesses(ctx: &Context) -> Vec<Found> {
    crate::harness_groups::harnesses(ctx.doc, ctx.document)
        .into_iter()
        .filter(|h| crate::harness_groups::members(ctx.doc, ctx.document, h.id).is_empty())
        .map(|h| found(h, &[]))
        .collect()
}

pub(crate) fn delete_harness(
    doc: &Document,
    document: ObjectId,
    h: ObjectId,
) -> Result<Vec<Change>, String> {
    Ok(crate::harness_groups::delete(doc, document, h))
}

pub(crate) fn unused_units(ctx: &Context) -> Vec<Found> {
    crate::harness_cable_units::units(ctx.doc, ctx.document)
        .into_iter()
        .filter(|u| crate::harness_cable_units::content(u).is_empty())
        .map(|u| found(u, &[]))
        .collect()
}

pub(crate) fn delete_unit(_: &Document, _: ObjectId, u: ObjectId) -> Result<Vec<Change>, String> {
    Ok(vec![Change::Remove(u)])
}

/// Cable unit is not valid (HWS-040).
pub(crate) fn invalid_units(ctx: &Context) -> Vec<Found> {
    units_not_valid(ctx.doc, ctx.document)
}

pub(crate) fn units_not_valid(doc: &Document, document: ObjectId) -> Vec<Found> {
    crate::harness_cable_units::units(doc, document)
        .into_iter()
        .filter(|u| !crate::harness_cable_units::content(u).is_empty())
        .filter_map(|u| {
            let p = crate::harness_cable_units::problems(doc, document, u);
            (!p.is_empty()).then(|| found(u, &[all_said(&p)]))
        })
        .collect()
}

/// Terminal strips (HWS-040): device positions and terminal designations missing or held
/// twice.
pub(crate) fn terminal_strips(ctx: &Context) -> Vec<Found> {
    use crate::harness_terminal_strips as ts;
    let mut out = Vec::new();
    for s in ts::strips(ctx.doc, ctx.document) {
        for (n, ids) in ts::duplicate_positions(ctx.doc, ctx.document, s.id) {
            let names: Vec<String> = ids
                .iter()
                .filter_map(|i| ctx.doc.get(*i))
                .map(|o| o.text(hd::NAME_KEY).to_string())
                .collect();
            let held = [n.to_string(), names.join(", ")];
            let said = Said::new("device position {1} is held by {2}", held);
            out.push(found(s, &[said.stored()]));
        }
        let terminals: Vec<&Object> = ts::terminals(ctx.doc, ctx.document, s.id)
            .into_iter()
            .filter_map(|t| ctx.doc.get(t))
            .collect();
        for (k, t) in terminals.iter().enumerate() {
            let name = t.text(hd::NAME_KEY);
            let mut say = |said: Said| out.push(found(s, &[said.stored()]));
            if t.get(ts::POSITION_KEY).is_none() {
                say(Said::new("{1} has no device position", [name.to_string()]));
            }
            let same = |o: &&Object| o.text(hd::NAME_KEY) == name;
            if name.is_empty() {
                let at = ts::device_position(t).to_string();
                say(Said::new(
                    "the terminal at device position {1} has no designation",
                    [at],
                ));
            } else if !terminals[..k].iter().any(|o| same(o))
                && terminals[k + 1..].iter().any(|o| same(o))
            {
                say(Said::new(
                    "terminal designation {1} is given twice",
                    [name.to_string()],
                ));
            }
        }
    }
    out
}

pub(crate) fn part_of<'a>(doc: &'a Document, o: &Object) -> Option<&'a Object> {
    let (n, v) = if o.class == hd::PLACEMENT_CLASS {
        (o.text(hd::PART_KEY), o.text(hd::VARIANT_KEY))
    } else {
        (o.text(hpa::PART_KEY), o.text(hpa::VARIANT_KEY))
    };
    crate::part_reference::stored(doc, n, v)
}

/// Obsolete parts (HWS-040): placed objects of a part whose status is obsolete.
pub(crate) fn obsolete_parts(ctx: &Context) -> Vec<Found> {
    ctx.doc
        .children(ctx.document)
        .filter(|o| o.class == hd::PLACEMENT_CLASS || o.class == hd::PATH_CLASS)
        .filter(|o| part_of(ctx.doc, o).is_some_and(crate::harness_part::obsolete))
        .map(|o| found(o, &[]))
        .collect()
}

/// Missing objects (HWS-039): connectable objects an import named (HPRJ-044) and the
/// document lacks; the task is on the document.
pub(crate) fn missing_objects(ctx: &Context) -> Vec<Found> {
    imported_and_missing(ctx, false)
}

/// The wires and cables an import named and the document lacks (HWS-039, HPRJ-046).
pub(crate) fn missing_paths(ctx: &Context) -> Vec<Found> {
    imported_and_missing(ctx, true)
}

fn imported_and_missing(ctx: &Context, paths: bool) -> Vec<Found> {
    crate::harness_doc_import::unplaced_names(ctx.doc, ctx.document)
        .into_iter()
        .filter(|n| n.path == paths)
        .map(|n| Found {
            object: ctx.document,
            other: None,
            args: vec![
                n.name,
                if n.part.is_empty() {
                    "-".into()
                } else {
                    n.part
                },
            ],
        })
        .collect()
}

/// Rapid prototype part in use (HWS-040).
pub(crate) fn prototypes_in_use(ctx: &Context) -> Vec<Found> {
    ctx.doc
        .children(ctx.document)
        .filter(|o| o.class == hd::PLACEMENT_CLASS || o.class == hd::PATH_CLASS)
        .filter(|o| part_of(ctx.doc, o).is_some_and(crate::harness_prototypes::is_prototype))
        .map(|o| found(o, &[]))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::apply_raw;
    use crate::harness_cable::{self as hc, Node};
    use crate::harness_library::{self as hl, ItemType};
    use crate::harness_paths::{Draft, PathKind};
    use crate::harness_tasks as tk;
    use crate::value::Value;

    /// A project with cables CAB-5, CAB-7 and CAB-10 of one family, fixed at 5, 7 and 10 m,
    /// each one wire `a`.
    fn fixture() -> (Document, ObjectId) {
        let mut doc = Document::new();
        let root = Object::new(crate::props::class::PROJECT);
        let mut store = Object::new(crate::parts::DATABASE_CLASS);
        store.parent = Some(root.id);
        let sid = store.id;
        doc.insert(root);
        doc.insert(store);
        for m in [5, 7, 10] {
            let mut p = Object::new(crate::parts::CLASS);
            p.parent = Some(sid);
            p.props
                .insert_raw(crate::parts::NUMBER_KEY, 0, Value::Text(format!("CAB-{m}")));
            p.props
                .insert_raw(hl::TYPE_KEY, 0, Value::Text(ItemType::Cable.key().into()));
            p.props
                .insert_raw("part.family", 0, Value::Text("F".into()));
            p.props
                .insert_raw(hc::FIXED_LENGTH_KEY, 0, Value::Dec(f64::from(m) * 1000.0));
            let pid = p.id;
            doc.insert(p);
            let mut n = Object::new(hc::NODE_CLASS);
            n.parent = Some(pid);
            n.props
                .insert_raw(hc::NODE_KIND_KEY, 0, Value::Text(Node::Wire.key().into()));
            n.props
                .insert_raw(hc::NODE_NAME_KEY, 0, Value::Text("a".into()));
            doc.insert(n);
        }
        let d = Object::new(crate::harness_project::DOCUMENT_CLASS);
        let document = d.id;
        doc.insert(d);
        (doc, document)
    }

    fn no_models(_: &str) -> Option<std::sync::Arc<seized_geom::model3d::Model>> {
        None
    }

    fn run(doc: &mut Document, document: ObjectId) -> Vec<(String, ObjectId)> {
        let cs = tk::process(&tk::Context {
            doc,
            document,
            load: &no_models,
            library: None,
            file_hash: &|_| None,
        });
        apply_raw(doc, cs);
        tk::tasks(doc, document)
            .iter()
            .map(|t| (t.text(tk::TYPE_KEY).to_string(), tk::object(t).unwrap()))
            .collect()
    }

    #[test]
    fn a_10_m_cable_reaching_6_m_is_swapped_for_the_7_m_family_member() {
        let (mut doc, document) = fixture();
        let (cable, cs) = crate::harness_cable_place::place(
            &doc,
            document,
            "CAB-10",
            "",
            End::Free([0.0; 3]),
            &[],
            End::Free([6000.0, 0.0, 0.0]),
            false,
        )
        .unwrap();
        apply_raw(&mut doc, cs);
        let found = run(&mut doc, document);
        assert!(found.contains(&("cable_length".into(), cable)), "{found:?}");
        let t = tk::tasks(&doc, document)
            .into_iter()
            .find(|t| t.text(tk::TYPE_KEY) == "cable_length")
            .unwrap();
        assert!(
            tk::text(t).ends_with("its family offers 7000 mm"),
            "{}",
            tk::text(t)
        );
        let (cs, errors) = tk::resolve(&doc, document, &[t.id]);
        assert!(errors.is_empty(), "{errors:?}");
        apply_raw(&mut doc, cs);
        assert_eq!(doc.get(cable).unwrap().text(hpa::PART_KEY), "CAB-7");
        // Now it fits: no task.
        assert!(
            !run(&mut doc, document)
                .iter()
                .any(|(k, _)| k == "cable_length")
        );
    }

    #[test]
    fn a_unit_with_a_cable_run_into_its_bundle_from_outside_is_not_valid() {
        let (mut doc, document) = fixture();
        let path = |doc: &mut Document, kind: PathKind, y: f64| {
            let mut d = Draft::new(kind, Default::default());
            d.start = Some(End::Free([0.0, y, 0.0]));
            let (id, cs) =
                hpa::finish(doc, document, &d, End::Free([100.0, y, 0.0]), None).unwrap();
            apply_raw(doc, cs);
            id
        };
        let b = path(&mut doc, PathKind::Bundle, 0.0);
        let inside = path(&mut doc, PathKind::Cable, 0.0);
        let outside = path(&mut doc, PathKind::Cable, 0.0);
        for c in [inside, outside] {
            apply_raw(
                &mut doc,
                vec![crate::harness_routing::set_routed(
                    c,
                    &[crate::harness_routing::Segment {
                        organizer: b,
                        index: 0,
                    }],
                )],
            );
        }
        let (u, c) = crate::harness_cable_units::create(&doc, document, None).unwrap();
        apply_raw(&mut doc, vec![c]);
        let c = crate::harness_cable_units::add(&doc, document, u, &[b, inside]).unwrap();
        apply_raw(&mut doc, vec![c]);
        let found = run(&mut doc, document);
        assert!(found.contains(&("invalid_unit".into(), u)));
        let c = crate::harness_cable_units::add(&doc, document, u, &[outside]).unwrap();
        apply_raw(&mut doc, vec![c]);
        assert!(
            !run(&mut doc, document)
                .iter()
                .any(|(k, _)| k == "invalid_unit")
        );
        // An empty unit is unused, resolved by deleting it.
        let (empty, c) = crate::harness_cable_units::create(&doc, document, None).unwrap();
        apply_raw(&mut doc, vec![c]);
        run(&mut doc, document);
        let t = tk::tasks(&doc, document)
            .into_iter()
            .find(|t| t.text(tk::TYPE_KEY) == "unused_unit")
            .unwrap()
            .id;
        let (cs, _) = tk::resolve(&doc, document, &[t]);
        apply_raw(&mut doc, cs);
        assert!(doc.get(empty).is_none());
    }

    #[test]
    fn a_wire_on_auxiliary_pins_is_connected_and_ambiguous_names_are_reported() {
        let (mut doc, document) = fixture();
        let (p1, c1) = hpa::add_aux_pin(&doc, document, [0.0; 3]);
        apply_raw(&mut doc, vec![c1]);
        let (p2, c2) = hpa::add_aux_pin(&doc, document, [100.0, 0.0, 0.0]);
        apply_raw(&mut doc, vec![c2]);
        let mut d = Draft::new(PathKind::Wire, Default::default());
        d.start = Some(End::Aux(p1));
        let (w, cs) = hpa::finish(&doc, document, &d, End::Aux(p2), None).unwrap();
        apply_raw(&mut doc, cs);
        let found = run(&mut doc, document);
        assert!(
            !found.iter().any(|(k, _)| k == "unconnected_wire"),
            "{found:?}"
        );
        // Freed at one end, it is unconnected there.
        apply_raw(
            &mut doc,
            hpa::end_changes(w, EndSide::B, End::Free([100.0, 0.0, 0.0])),
        );
        assert!(run(&mut doc, document).contains(&("unconnected_wire".into(), w)));
        // Two wires of one name.
        let mut d = Draft::new(PathKind::Wire, Default::default());
        d.start = Some(End::Aux(p1));
        let (w2, cs) = hpa::finish(&doc, document, &d, End::Aux(p2), None).unwrap();
        apply_raw(&mut doc, cs);
        let name = doc.get(w).unwrap().text(hd::NAME_KEY).to_string();
        apply_raw(
            &mut doc,
            vec![Change::set(w2, hd::NAME_KEY, Value::Text(name))],
        );
        let found = run(&mut doc, document);
        assert!(
            found.contains(&("ambiguous_name".into(), w))
                && found.contains(&("ambiguous_name".into(), w2))
        );
    }

    #[test]
    fn a_unit_of_a_ring_has_no_main_segment_and_is_checked_with_every_change() {
        let (mut doc, document) = fixture();
        let corners = [[0.0; 3], [100.0, 0.0, 0.0], [50.0, 80.0, 0.0]];
        let mut ids = Vec::new();
        for k in 0..3 {
            let mut d = Draft::new(PathKind::Bundle, Default::default());
            d.start = Some(End::Free(corners[k]));
            let end = End::Free(corners[(k + 1) % 3]);
            let (id, cs) = hpa::finish(&doc, document, &d, end, None).unwrap();
            apply_raw(&mut doc, cs);
            ids.push(id);
        }
        let mut d = Draft::new(PathKind::Cable, Default::default());
        d.start = Some(End::Free(corners[0]));
        let (c, cs) = hpa::finish(&doc, document, &d, End::Free(corners[1]), None).unwrap();
        apply_raw(&mut doc, cs);
        let through = crate::harness_routing::Segment {
            organizer: ids[0],
            index: 0,
        };
        let route = crate::harness_routing::set_routed(c, &[through]);
        apply_raw(&mut doc, vec![route]);
        ids.push(c);
        let settle = |doc: &mut Document, cs| {
            let cs = crate::harness_follow::settled(doc, cs);
            apply_raw(doc, cs);
            tk::tasks(doc, document)
                .iter()
                .map(|t| tk::text(t))
                .collect::<Vec<_>>()
        };
        let (u, made) = crate::harness_cable_units::create(&doc, document, None).unwrap();
        settle(&mut doc, vec![made]);
        let add = crate::harness_cable_units::add(&doc, document, u, &ids).unwrap();
        let told = settle(&mut doc, vec![add]);
        assert_eq!(told.len(), 1, "{told:?}");
        assert!(told[0].ends_with("its main segment is in a loop"));
        // The ring opened, the unit is valid.
        let open = hpa::end_changes(ids[2], EndSide::B, End::Free([-60.0, 0.0, 0.0]));
        assert!(settle(&mut doc, open).is_empty());
    }
}
