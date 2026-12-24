//! The geometry and routing task types (T10.54, ADR-0162; spec HWS-038): bending radii,
//! diameters, disconnected protections, empty bundles, non-routed wires, collisions,
//! incorrect twists, empty trays and ducts, electrical classes and separation codes. Each
//! check asks the module owning its data and reports what it finds; the automatic ones
//! (empty bundles, incorrect twists) are resolved by deleting the object.

use crate::command::Change;
use crate::harness_doc as hd;
use crate::harness_paths as hpa;
use crate::harness_routing as hr;
use crate::harness_task_more_checks as m;
use crate::harness_tasks::{Context, Found, Resolution, TaskType, name};
use crate::object::{Document, Object, ObjectId};
use crate::value::Value;

/// The registry's entries, in the order the panel lists them.
pub(crate) const TYPES: &[TaskType] = &[
    TaskType {
        key: "bending_radius",
        label: "{1}: bent to {3} mm where it allows {2} mm",
        resolution: Resolution::Interactive,
        check: bending_radii,
        resolve: None,
    },
    TaskType {
        key: "diameter",
        label: "{1}: {2}",
        resolution: Resolution::Interactive,
        check: diameters,
        resolve: None,
    },
    TaskType {
        key: "bundle_limit",
        label: "{1} is {2} mm across where {3} takes {4} mm",
        resolution: Resolution::Interactive,
        check: bundle_limits,
        resolve: None,
    },
    TaskType {
        key: "disconnected_protection",
        label: "{1} covers bundles that are not connected",
        resolution: Resolution::Interactive,
        check: disconnected_protections,
        resolve: None,
    },
    TaskType {
        key: "empty_bundle",
        label: "{1} holds nothing",
        resolution: Resolution::Automatic,
        check: empty_bundles,
        resolve: Some(delete),
    },
    TaskType {
        key: "non_routed_wire",
        label: "{1} runs through no bundle",
        resolution: Resolution::None,
        check: non_routed_wires,
        resolve: None,
    },
    TaskType {
        key: "collision",
        label: "{1} collides with {2}",
        resolution: Resolution::Interactive,
        check: collisions,
        resolve: None,
    },
    TaskType {
        key: "incorrect_twist",
        label: "{1} twists fewer than two wires",
        resolution: Resolution::Automatic,
        check: incorrect_twists,
        resolve: Some(delete),
    },
    TaskType {
        key: "empty_tray",
        label: "Cable tray {1} holds nothing",
        resolution: Resolution::Interactive,
        check: empty_trays,
        resolve: None,
    },
    TaskType {
        key: "empty_duct",
        label: "Cable duct {1} holds nothing",
        resolution: Resolution::Interactive,
        check: empty_ducts,
        resolve: None,
    },
    TaskType {
        key: "electrical_class",
        label: "{1} runs through {2}, whose electrical classes do not admit it",
        resolution: Resolution::Interactive,
        check: electrical_classes,
        resolve: None,
    },
    TaskType {
        key: "separation_code",
        label: "{1} holds paths of separation codes {2}",
        resolution: Resolution::Interactive,
        check: separation_codes,
        resolve: None,
    },
    // T10.55 (HWS-039, HWS-040).
    TaskType {
        key: "unconnected_wire",
        label: "{1}: its {2} is on no pin",
        resolution: Resolution::Interactive,
        check: m::unconnected_wires,
        resolve: None,
    },
    TaskType {
        key: "latent_wire",
        label: "{1} is not active",
        resolution: Resolution::Interactive,
        check: m::latent_wires,
        resolve: None,
    },
    TaskType {
        key: "wire_cavity",
        label: "{1} ({2} mm) does not fit the {3} mm cavity of {4}",
        resolution: Resolution::None,
        check: m::wire_cavities,
        resolve: None,
    },
    TaskType {
        key: "fixed_length",
        label: "{1} is {2} mm long instead of {3} mm",
        resolution: Resolution::Interactive,
        check: m::fixed_lengths,
        resolve: None,
    },
    TaskType {
        key: "cable_length",
        label: "{1}: a {2} mm cable over {3} mm; its family offers {4} mm",
        resolution: Resolution::Automatic,
        check: m::cable_lengths,
        resolve: Some(m::swap_family_member),
    },
    TaskType {
        key: "ambiguous_name",
        label: "The name {1} is given twice",
        resolution: Resolution::Interactive,
        check: m::ambiguous_names,
        resolve: None,
    },
    TaskType {
        key: "harness_id",
        label: "{1} belongs to no wire harness",
        resolution: Resolution::Interactive,
        check: m::harness_ids,
        resolve: None,
    },
    TaskType {
        key: "unused_harness",
        label: "Wire harness {1} is not used",
        resolution: Resolution::Automatic,
        check: m::unused_harnesses,
        resolve: Some(m::delete_harness),
    },
    TaskType {
        key: "unused_unit",
        label: "Cable unit {1} is not used",
        resolution: Resolution::Automatic,
        check: m::unused_units,
        resolve: Some(m::delete_unit),
    },
    TaskType {
        key: "invalid_unit",
        label: "Cable unit {1} is not valid: {2}",
        resolution: Resolution::Interactive,
        check: m::invalid_units,
        resolve: None,
    },
    TaskType {
        key: "terminal_strip",
        label: "Terminal strip {1}: {2}",
        resolution: Resolution::Interactive,
        check: m::terminal_strips,
        resolve: None,
    },
    TaskType {
        key: "obsolete_part",
        label: "{1} is of an obsolete part",
        resolution: Resolution::Interactive,
        check: m::obsolete_parts,
        resolve: None,
    },
    TaskType {
        key: "missing_object",
        label: "{1} (part {2}) is not placed",
        resolution: Resolution::Interactive,
        check: m::unplaced_names,
        resolve: None,
    },
    TaskType {
        key: "prototype_in_use",
        label: "{1} is a rapid prototype",
        resolution: Resolution::Interactive,
        check: m::prototypes_in_use,
        resolve: None,
    },
];

fn paths<'a>(ctx: &'a Context) -> impl Iterator<Item = &'a Object> {
    ctx.doc
        .children(ctx.document)
        .filter(|o| o.class == hd::PATH_CLASS)
}

fn kind(o: &Object) -> &str {
    o.text(hd::PATH_KIND_KEY)
}

fn found(o: &Object, args: &[String]) -> Found {
    let mut a = vec![o.text(hd::NAME_KEY).to_string()];
    a.extend(args.iter().cloned());
    Found {
        object: o.id,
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

/// The smallest radius path `o` may be bent to, mm: its part's minimum bending radius, else
/// the part's factor times the path's outside diameter.
pub fn min_bending_radius(doc: &Document, o: &Object) -> Option<f64> {
    let part = crate::part_reference::stored(doc, o.text(hpa::PART_KEY), o.text(hpa::VARIANT_KEY))?;
    if let Some(r) = dec(part, crate::free_route3d::MIN_RADIUS_KEY).filter(|r| *r > 0.0) {
        return Some(r);
    }
    let factor = dec(part, crate::harness_cable::BENDING_FACTOR_KEY)?;
    let d = o
        .get(hpa::DIAMETER_KEY)
        .and_then(Value::as_dec)
        .or_else(|| hpa::end_value(doc, o, hpa::EndSide::A, hpa::EndField::OutsideDiameter))?;
    Some(factor * d)
}

/// Bending radii (HWS-038): a wire or cable bent tighter than it allows, by its own curve
/// or, routed, by the bends of the organizers it runs through.
fn bending_radii(ctx: &Context) -> Vec<Found> {
    let mut out = Vec::new();
    for p in paths(ctx).filter(|p| matches!(kind(p), "wire" | "cable")) {
        let Some(min) = min_bending_radius(ctx.doc, p) else {
            continue;
        };
        let route = hr::routed(p);
        // The curves it follows and, for each, the points where it bends with them.
        let mut bends: Vec<(&Object, Vec<usize>)> = Vec::new();
        if route.is_empty() {
            let n = hpa::points(ctx.doc, p).len();
            bends.push((p, (1..n.saturating_sub(1)).collect()));
        } else {
            for w in route.windows(2) {
                if w[0].organizer == w[1].organizer
                    && w[0].index.abs_diff(w[1].index) == 1
                    && let Some(o) = ctx.doc.get(w[0].organizer)
                    && o.class == hd::PATH_CLASS
                {
                    let k = w[0].index.max(w[1].index);
                    match bends.iter_mut().find(|(x, _)| x.id == o.id) {
                        Some((_, ks)) => ks.push(k),
                        None => bends.push((o, vec![k])),
                    }
                }
            }
        }
        let tightest = bends
            .iter()
            .flat_map(|(o, ks)| {
                let e = hpa::evaluate(ctx.doc, o);
                ks.iter()
                    .filter_map(|k| e.actual_radius.get(*k).copied())
                    .filter(|r| *r > 0.0)
                    .collect::<Vec<f64>>()
            })
            .fold(f64::INFINITY, f64::min);
        if tightest < min - 1e-9 {
            out.push(found(p, &[fmt(min), fmt(tightest)]));
        }
    }
    out
}

/// Diameters (HWS-038): trays and ducts overfilled, flexible tubing beyond its fill, and
/// protections of a diameter range their bundles fall outside of.
fn diameters(ctx: &Context) -> Vec<Found> {
    let mut out = Vec::new();
    for p in paths(ctx) {
        if crate::harness_trays::is_tray(p) {
            let f = crate::harness_trays::filled(ctx.doc, ctx.document, p);
            if f > 100.0 {
                out.push(found(p, &[format!("filled to {} %", fmt(f))]));
            }
        } else if crate::harness_ducts::is_duct(p)
            && let Some((_, hi)) = crate::harness_ducts::fill(ctx.doc, ctx.document, p)
            && hi > 100.0
        {
            out.push(found(p, &[format!("filled to {} %", fmt(hi))]));
        }
    }
    use crate::harness_protection as pr;
    for p in ctx
        .doc
        .children(ctx.document)
        .filter(|o| o.class == pr::CLASS)
    {
        if let Some(f) = pr::filled(ctx.doc, p).filter(|f| *f > 100.0) {
            out.push(found(p, &[format!("filled to {} %", fmt(f))]));
            continue;
        }
        let Some(part) =
            crate::part_reference::stored(ctx.doc, p.text(pr::PART_KEY), p.text(pr::VARIANT_KEY))
        else {
            continue;
        };
        let lo = dec(part, crate::harness_special::DIAMETER_MIN_KEY);
        let hi = dec(part, crate::harness_special::DIAMETER_MAX_KEY);
        for b in pr::bundles(p).iter().filter_map(|b| ctx.doc.get(*b)) {
            let d = b
                .get(hpa::DIAMETER_KEY)
                .and_then(Value::as_dec)
                .unwrap_or(0.0);
            if lo.is_some_and(|lo| d < lo - 1e-9) || hi.is_some_and(|hi| d > hi + 1e-9) {
                out.push(found(
                    p,
                    &[format!("{} is {} mm across", b.text(hd::NAME_KEY), fmt(d))],
                ));
                break;
            }
        }
    }
    out
}

/// A leading placement with the bundle limits its clip points and paths set, and where its
/// control points and clip points lie.
type Limited<'a> = (&'a Object, Vec<(f64, f64)>, Vec<[f64; 3]>);

/// Bundle limits (HLIB-052, HWS-038): bundles through a clip or another leading part whose
/// clip points and leading paths take thinner or thicker bundles only. A bundle passes a
/// leading part it is routed through, that sits on one of its control points or whose clip
/// point one of them is on.
fn bundle_limits(ctx: &Context) -> Vec<Found> {
    use crate::harness_part_logic as lg;
    let mut out = Vec::new();
    let leading: Vec<Limited> = ctx
        .doc
        .children(ctx.document)
        .filter(|o| o.class == hd::PLACEMENT_CLASS)
        .map(|o| {
            let points = lg::placed_clip_points(ctx.doc, o);
            (
                o,
                lg::bundle_limits(ctx.doc, o),
                points.into_iter().map(|p| p.1).collect(),
            )
        })
        .filter(|(_, limits, _): &(_, Vec<_>, _)| !limits.is_empty())
        .collect();
    if leading.is_empty() {
        return out;
    }
    for b in paths(ctx).filter(|p| kind(p) == "bundle") {
        let Some(d) = dec(b, hpa::DIAMETER_KEY).filter(|d| *d > 0.0) else {
            continue;
        };
        let cps = hpa::control_points(ctx.doc, b.id);
        for (part, limits, points) in &leading {
            let on = crate::harness_path_parts::on_point(part);
            let through = hr::routed(b).iter().any(|s| s.organizer == part.id)
                || cps.iter().any(|c| {
                    on == Some(c.id)
                        || points.iter().any(|p| {
                            hpa::CP_POSITION_KEYS
                                .iter()
                                .zip(p)
                                .all(|(k, v)| (dec(c, k).unwrap_or(0.0) - v).abs() < 1e-3)
                        })
                });
            if !through {
                continue;
            }
            let bad = limits.iter().find_map(|(lo, hi)| {
                if *hi > 0.0 && d > *hi + 1e-9 {
                    Some(format!("≤ {}", fmt(*hi)))
                } else if *lo > 0.0 && d < *lo - 1e-9 {
                    Some(format!("≥ {}", fmt(*lo)))
                } else {
                    None
                }
            });
            if let Some(limit) = bad {
                let name = part.text(hd::NAME_KEY).to_string();
                out.push(found(b, &[fmt(d), name, limit]));
            }
        }
    }
    out
}

fn disconnected_protections(ctx: &Context) -> Vec<Found> {
    use crate::harness_protection as pr;
    ctx.doc
        .children(ctx.document)
        .filter(|o| o.class == pr::CLASS && !pr::connected(ctx.doc, o))
        .map(|o| found(o, &[]))
        .collect()
}

/// Empty bundles (HWS-038): no path runs through it and no protection covers it.
fn empty_bundles(ctx: &Context) -> Vec<Found> {
    use crate::harness_protection as pr;
    let covered: Vec<ObjectId> = ctx
        .doc
        .children(ctx.document)
        .filter(|o| o.class == pr::CLASS)
        .flat_map(pr::bundles)
        .collect();
    paths(ctx)
        .filter(|p| kind(p) == "bundle")
        .filter(|p| hr::content(ctx.doc, ctx.document, p.id).is_empty() && !covered.contains(&p.id))
        .map(|p| found(p, &[]))
        .collect()
}

/// Non-routed wires (HWS-038): a wire of its own (not a cable's) routed through nothing.
fn non_routed_wires(ctx: &Context) -> Vec<Found> {
    paths(ctx)
        .filter(|p| kind(p) == "wire" && p.text(crate::harness_cable_place::CABLE_KEY).is_empty())
        .filter(|p| !crate::harness_cable_place::latent(p) && hr::routed(p).is_empty())
        .map(|p| found(p, &[]))
        .collect()
}

/// Collisions (HWS-038): a wire's, cable's or bundle's curve passing through a placed part
/// other than those its ends are on; hidden objects aside.
fn collisions(ctx: &Context) -> Vec<Found> {
    let parts: Vec<(
        &Object,
        (seized_geom::view3d::Vec3, seized_geom::view3d::Vec3),
    )> = ctx
        .doc
        .children(ctx.document)
        .filter(|o| o.class == hd::PLACEMENT_CLASS && !hd::hidden(o))
        .map(|o| (o, crate::harness_doc_exchange::bounds(ctx.doc, o, ctx.load)))
        .filter(|(_, (lo, hi))| (*hi - *lo).length() > 1e-9)
        .collect();
    let mut out = Vec::new();
    for p in paths(ctx).filter(|p| matches!(kind(p), "wire" | "cable" | "bundle") && !hd::hidden(p))
    {
        let mine: Vec<ObjectId> = [hpa::EndSide::A, hpa::EndSide::B]
            .iter()
            .filter_map(|s| match hpa::end(p, *s) {
                hpa::End::Pin { placement, .. } => Some(placement),
                _ => None,
            })
            .collect();
        let line = hpa::evaluate(ctx.doc, p).polyline;
        for (o, (lo, hi)) in &parts {
            if mine.contains(&o.id) {
                continue;
            }
            let hit = line.windows(2).any(|w| {
                seized_geom::view3d::ray_box(w[0], w[1] - w[0], *lo, *hi).is_some_and(|t| t <= 1.0)
            });
            if hit {
                out.push(found(p, &[o.text(hd::NAME_KEY).to_string()]));
            }
        }
    }
    out
}

/// Incorrect twists (HWS-038): a twist holding fewer than two wires.
fn incorrect_twists(ctx: &Context) -> Vec<Found> {
    paths(ctx)
        .filter(|p| kind(p) == "twist")
        .filter(|p| {
            hr::content(ctx.doc, ctx.document, p.id)
                .iter()
                .filter(|c| ctx.doc.get(**c).is_some_and(|c| kind(c) == "wire"))
                .count()
                < 2
        })
        .map(|p| found(p, &[]))
        .collect()
}

fn empty_trays(ctx: &Context) -> Vec<Found> {
    paths(ctx)
        .filter(|p| {
            crate::harness_trays::is_tray(p) && hr::content(ctx.doc, ctx.document, p.id).is_empty()
        })
        .map(|p| found(p, &[]))
        .collect()
}

fn empty_ducts(ctx: &Context) -> Vec<Found> {
    paths(ctx)
        .filter(|p| {
            crate::harness_ducts::is_duct(p) && hr::content(ctx.doc, ctx.document, p.id).is_empty()
        })
        .map(|p| found(p, &[]))
        .collect()
}

/// Electrical classes (HWS-038): a path routed through an organizer whose class filter
/// does not admit it (manual routing overrides the filter; the task tells).
fn electrical_classes(ctx: &Context) -> Vec<Found> {
    let mut out = Vec::new();
    for p in paths(ctx) {
        let mut seen: Vec<ObjectId> = Vec::new();
        for s in hr::routed(p) {
            if seen.contains(&s.organizer) {
                continue;
            }
            seen.push(s.organizer);
            if let Some(o) = ctx.doc.get(s.organizer)
                && !crate::harness_route_class::admits(ctx.doc, o, p)
            {
                out.push(found(p, &[name(ctx.doc, o.id)]));
            }
        }
    }
    out
}

/// Separation codes (HWS-038): the paths routed through a bundle carrying different
/// non-empty codes; the bundle's own code is not compared.
fn separation_codes(ctx: &Context) -> Vec<Found> {
    let key = crate::harness_route_class::SEPARATION_KEY;
    let mut out = Vec::new();
    for b in paths(ctx).filter(|p| kind(p) == "bundle") {
        let mut codes: Vec<String> = Vec::new();
        for c in hr::content(ctx.doc, ctx.document, b.id) {
            let Some(o) = ctx.doc.get(c) else { continue };
            let code = o.text(key).trim();
            if !code.is_empty() && !codes.iter().any(|x| x == code) {
                codes.push(code.to_string());
            }
        }
        if codes.len() > 1 {
            codes.sort();
            out.push(found(b, &[codes.join(", ")]));
        }
    }
    out
}

/// The resolver deleting the object (empty bundles, incorrect twists): its content freed.
fn delete(doc: &Document, document: ObjectId, id: ObjectId) -> Result<Vec<Change>, String> {
    Ok(crate::harness_delete::delete(doc, document, &[id]))
}
