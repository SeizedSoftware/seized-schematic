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
use crate::harness_task_parts as tp;
use crate::harness_tasks::{Context, Found, Resolution, Said, TaskType, name};
use crate::object::{Document, Object, ObjectId};
use crate::value::Value;
use seized_geom::harness_path as hpath;
use seized_geom::primitives::segment_triangle_distance;
use seized_geom::view3d::{Mesh, Vec3, v3};

/// The registry's entries, in the order the panel lists them.
pub(crate) const TYPES: &[TaskType] = &[
    TaskType {
        key: "bending_radius",
        name: "Bending radii",
        label: "{1}: bent to {3} mm where it allows {2} mm",
        resolution: Resolution::Interactive,
        check: bending_radii,
        resolve: None,
    },
    TaskType {
        key: "diameter",
        name: "Diameters",
        label: "{1}: {2}",
        resolution: Resolution::Interactive,
        check: diameters,
        resolve: None,
    },
    TaskType {
        key: "bundle_limit",
        name: "Bundle limits",
        label: "{1} is {2} mm across where {3} takes {4} mm",
        resolution: Resolution::Interactive,
        check: bundle_limits,
        resolve: None,
    },
    TaskType {
        key: "disconnected_protection",
        name: "Disconnected surface protections",
        label: "{1} covers bundles that are not connected",
        resolution: Resolution::Interactive,
        check: disconnected_protections,
        resolve: None,
    },
    TaskType {
        key: "empty_bundle",
        name: "Empty bundles",
        label: "{1} holds nothing",
        resolution: Resolution::Automatic,
        check: empty_bundles,
        resolve: Some(delete),
    },
    TaskType {
        key: "non_routed_wire",
        name: "Non-routed wires",
        label: "{1} runs through no bundle",
        resolution: Resolution::None,
        check: non_routed_wires,
        resolve: None,
    },
    TaskType {
        key: "collision",
        name: "Collisions",
        label: "{1} collides with {2}",
        resolution: Resolution::Interactive,
        check: collisions,
        resolve: None,
    },
    TaskType {
        key: "incorrect_twist",
        name: "Incorrect twists",
        label: "{1} twists fewer than two wires",
        resolution: Resolution::Automatic,
        check: incorrect_twists,
        resolve: Some(delete),
    },
    TaskType {
        key: "empty_tray",
        name: "Empty cable trays",
        label: "Cable tray {1} holds nothing",
        resolution: Resolution::Interactive,
        check: empty_trays,
        resolve: None,
    },
    TaskType {
        key: "empty_duct",
        name: "Empty cable ducts",
        label: "Cable duct {1} holds nothing",
        resolution: Resolution::Interactive,
        check: empty_ducts,
        resolve: None,
    },
    TaskType {
        key: "electrical_class",
        name: "Electrical classes",
        label: "{1} runs through {2}, whose electrical classes do not admit it",
        resolution: Resolution::Interactive,
        check: electrical_classes,
        resolve: None,
    },
    TaskType {
        key: "separation_code",
        name: "Separation codes",
        label: "{1} holds paths of separation codes {2}",
        resolution: Resolution::Interactive,
        check: separation_codes,
        resolve: None,
    },
    // T10.55 (HWS-039, HWS-040).
    TaskType {
        key: "unconnected_wire",
        name: "Unconnected wires",
        label: "{1}: its {2} is on no pin",
        resolution: Resolution::Interactive,
        check: m::unconnected_wires,
        resolve: None,
    },
    TaskType {
        key: "unconnected_pins",
        name: "Unconnected pins",
        label: "{1}: no wire is on pin {2}",
        resolution: Resolution::Interactive,
        check: m::unconnected_pins,
        resolve: None,
    },
    TaskType {
        key: "latent_wire",
        name: "Latent wires",
        label: "{1} is not active",
        resolution: Resolution::Interactive,
        check: m::latent_wires,
        resolve: None,
    },
    TaskType {
        key: "wire_cavity",
        name: "Wires that do not fit the cavity",
        label: "{1} ({2} mm) does not fit the {3} mm cavity of {4}",
        resolution: Resolution::None,
        check: m::wire_cavities,
        resolve: None,
    },
    TaskType {
        key: "missing_attached",
        name: "Missing attached parts",
        label: "{1}: {2} missing on pin {3}",
        resolution: Resolution::Interactive,
        check: tp::missing,
        resolve: None,
    },
    TaskType {
        key: "missing_multiple_seal",
        name: "Missing multiple seals",
        label: "{1}: its multiple seal is missing",
        resolution: Resolution::Interactive,
        check: tp::missing_multiple_seals,
        resolve: None,
    },
    TaskType {
        key: "redundant_attached",
        name: "Redundant attached parts",
        label: "{1}: {2} is redundant: {3}",
        resolution: Resolution::Automatic,
        check: tp::redundant,
        resolve: Some(delete),
    },
    TaskType {
        key: "attached_size",
        name: "Size of attached parts",
        label: "{1}: {2} does not fit: {3}",
        resolution: Resolution::Interactive,
        check: tp::sizes,
        resolve: None,
    },
    TaskType {
        key: "stripping_length",
        name: "Stripping lengths",
        label: "{1}: {2}: {3}",
        resolution: Resolution::Automatic,
        check: tp::stripping,
        resolve: Some(tp::set_stripping),
    },
    TaskType {
        key: "fixed_length",
        name: "Fixed lengths",
        label: "{1} is {2} mm long instead of {3} mm",
        resolution: Resolution::Interactive,
        check: m::fixed_lengths,
        resolve: None,
    },
    TaskType {
        key: "cable_length",
        name: "Cable lengths",
        label: "{1}: a {2} mm cable over {3} mm; its family offers {4}",
        resolution: Resolution::Automatic,
        check: m::cable_lengths,
        resolve: Some(m::swap_family_member),
    },
    TaskType {
        key: "ambiguous_name",
        name: "Ambiguous names",
        label: "The name {1} is given twice",
        resolution: Resolution::Interactive,
        check: m::ambiguous_names,
        resolve: None,
    },
    TaskType {
        key: "harness_id",
        name: "Objects without wire harness",
        label: "{1} belongs to no wire harness",
        resolution: Resolution::Interactive,
        check: m::harness_ids,
        resolve: None,
    },
    TaskType {
        key: "unused_harness",
        name: "Unused wire harnesses",
        label: "Wire harness {1} is not used",
        resolution: Resolution::Automatic,
        check: m::unused_harnesses,
        resolve: Some(m::delete_harness),
    },
    TaskType {
        key: "unused_unit",
        name: "Unused cable units",
        label: "Cable unit {1} is not used",
        resolution: Resolution::Automatic,
        check: m::unused_units,
        resolve: Some(m::delete_unit),
    },
    TaskType {
        key: "invalid_unit",
        name: "Cable units that are not valid",
        label: "Cable unit {1} is not valid: {2}",
        resolution: Resolution::Interactive,
        check: m::invalid_units,
        resolve: None,
    },
    TaskType {
        key: "terminal_strip",
        name: "Terminal strips",
        label: "Terminal strip {1}: {2}",
        resolution: Resolution::Interactive,
        check: m::terminal_strips,
        resolve: None,
    },
    TaskType {
        key: "function_definition",
        name: "Function definitions",
        label: "{1}: {2}",
        resolution: Resolution::Interactive,
        check: tp::function_definitions,
        resolve: None,
    },
    TaskType {
        key: "newer_part",
        name: "Newer parts in the library",
        label: "{1}: the library holds a newer version of {2}",
        resolution: Resolution::Interactive,
        check: tp::newer_parts,
        resolve: None,
    },
    TaskType {
        key: "part_versions",
        name: "Different versions of a part",
        label: "{1} is of version {3} of part {2}, others are of version {4}",
        resolution: Resolution::Interactive,
        check: tp::part_versions,
        resolve: None,
    },
    TaskType {
        key: "newer_model",
        name: "Changed 3D model files",
        label: "{1}: the file its 3D model came from has changed: {2}",
        resolution: Resolution::Interactive,
        check: tp::newer_models,
        resolve: None,
    },
    TaskType {
        key: "obsolete_part",
        name: "Obsolete parts",
        label: "{1} is of an obsolete part",
        resolution: Resolution::Interactive,
        check: m::obsolete_parts,
        resolve: None,
    },
    TaskType {
        key: "missing_object",
        name: "Missing objects",
        label: "{1} (part {2}) is not placed",
        resolution: Resolution::Interactive,
        check: m::missing_objects,
        resolve: None,
    },
    TaskType {
        key: "missing_path",
        name: "Missing wires and cables",
        label: "The imported wire or cable {1} (part {2}) is missing",
        resolution: Resolution::Interactive,
        check: m::missing_paths,
        resolve: None,
    },
    TaskType {
        key: "prototype_in_use",
        name: "Rapid prototypes in use",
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
        other: None,
        args: a,
    }
}

pub(crate) fn fmt(x: f64) -> String {
    format!("{}", (x * 10.0).round() / 10.0)
}

pub(crate) fn dec(o: &Object, k: &str) -> Option<f64> {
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
        // The curves it follows, each from one of their points to another.
        let mut stretches: Vec<(&Object, usize, usize)> = Vec::new();
        if route.is_empty() {
            let n = hpa::points(ctx.doc, p).len();
            stretches.push((p, 0, n.saturating_sub(1)));
        }
        let mut before: Option<hr::Segment> = None;
        for s in &route {
            let joins = before
                .is_some_and(|b| b.organizer == s.organizer && b.index.abs_diff(s.index) == 1);
            before = Some(*s);
            match stretches.last_mut().filter(|_| joins) {
                Some((_, from, to)) => {
                    *from = (*from).min(s.index);
                    *to = (*to).max(s.index + 1);
                }
                None => {
                    let organizer = ctx.doc.get(s.organizer);
                    if let Some(o) = organizer.filter(|o| o.class == hd::PATH_CLASS) {
                        stretches.push((o, s.index, s.index + 1));
                    } else {
                        // Nothing joins what is no path.
                        before = None;
                    }
                }
            }
        }
        let tightest = stretches
            .into_iter()
            .filter_map(|(o, from, to)| {
                let default = dec(o, hpa::RADIUS_KEY).unwrap_or(0.0);
                let points = hpa::points(ctx.doc, o);
                hpath::tightest(&points, hpa::interpolation(o), default, from, to)
            })
            .fold(f64::INFINITY, f64::min);
        if tightest < min - 1e-9 {
            out.push(found(p, &[fmt(min), fmt(tightest)]));
        }
    }
    out
}

fn filled(percent: f64) -> String {
    Said::new("filled to {1} %", [fmt(percent)]).stored()
}

/// Diameters (HWS-038): trays and ducts overfilled, cables whose active wires are thicker
/// than the cable is, flexible tubing beyond its fill, and protections of a diameter range
/// their bundles fall outside of.
fn diameters(ctx: &Context) -> Vec<Found> {
    let mut out = Vec::new();
    for p in paths(ctx) {
        if crate::harness_trays::is_tray(p) {
            let f = crate::harness_trays::filled(ctx.doc, ctx.document, p);
            if f > 100.0 {
                out.push(found(p, &[filled(f)]));
            }
        } else if crate::harness_ducts::is_duct(p)
            && let Some((_, hi)) = crate::harness_ducts::fill(ctx.doc, ctx.document, p)
            && hi > 100.0
        {
            out.push(found(p, &[filled(hi)]));
        } else if crate::harness_cable_place::cable_of(p) == Some(p.id)
            && !crate::harness_ribbon::is_ribbon(ctx.doc, p)
        {
            let room = hr::outside(ctx.doc, p);
            let wires: Vec<f64> = crate::harness_cable_place::content(ctx.doc, ctx.document, p.id)
                .into_iter()
                .filter(|w| kind(w) == "wire" && !crate::harness_cable_place::latent(w))
                .map(|w| hr::outside(ctx.doc, w))
                .filter(|d| *d > 0.0)
                .collect();
            if let Some(d) = hr::bundle_diameter(&wires).filter(|d| room > 0.0 && *d > room + 1e-9)
            {
                let what = Said::new(
                    "its wires are {1} mm across where it is {2} mm",
                    [fmt(d), fmt(room)],
                );
                out.push(found(p, &[what.stored()]));
            }
        }
    }
    use crate::harness_protection as pr;
    for p in ctx
        .doc
        .children(ctx.document)
        .filter(|o| o.class == pr::CLASS)
    {
        if let Some(f) = pr::filled(ctx.doc, p).filter(|f| *f > 100.0) {
            out.push(found(p, &[filled(f)]));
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
                let bundle = b.text(hd::NAME_KEY).to_string();
                let what = Said::new("{1} is {2} mm across", [bundle, fmt(d)]);
                out.push(found(p, &[what.stored()]));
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

/// How deep a path may go into a part it only lies against, mm.
const TOUCH: f64 = 0.01;

/// The placed parts path `p` is on or runs through: those at its ends, on its points and
/// among its organizers, which are no collision.
fn carriers(ctx: &Context, p: &Object) -> Vec<ObjectId> {
    let ends = hpa::ENDS.iter().filter_map(|s| match hpa::end(p, *s) {
        hpa::End::Pin { placement, .. } => Some(placement),
        _ => None,
    });
    let mut out: Vec<ObjectId> = ends.collect();
    out.extend(hr::routed(p).iter().map(|s| s.organizer));
    let points = hpa::control_points(ctx.doc, p.id);
    let id = p.id.0.to_string();
    let on = ctx.doc.children(ctx.document).filter(|o| {
        o.class == hd::PLACEMENT_CLASS
            && (o.text(crate::harness_ties::ON_PATH_KEY) == id
                || crate::harness_path_parts::on_point(o)
                    .is_some_and(|c| points.iter().any(|p| p.id == c)))
    });
    out.extend(on.map(|o| o.id));
    out
}

/// Whether `mesh` comes nearer to `line` than `reach`.
fn touches(line: &[Vec3], mesh: &Mesh, reach: f64) -> bool {
    let Some((lo, hi)) = mesh.bounds() else {
        return false;
    };
    let apart = |a: Vec3, b: Vec3, lo: Vec3, hi: Vec3| {
        let out = |a: f64, b: f64, lo: f64, hi: f64| a.max(b) < lo - reach || a.min(b) > hi + reach;
        out(a.x, b.x, lo.x, hi.x) || out(a.y, b.y, lo.y, hi.y) || out(a.z, b.z, lo.z, hi.z)
    };
    line.windows(2)
        .filter(|w| !apart(w[0], w[1], lo, hi))
        .any(|w| {
            mesh.triangles.iter().any(|t| {
                let [a, b, c] = t.map(|k| mesh.positions[k as usize]);
                let least = |f: fn(Vec3) -> f64| f(a).min(f(b)).min(f(c));
                let most = |f: fn(Vec3) -> f64| f(a).max(f(b)).max(f(c));
                let lo = v3(least(|p| p.x), least(|p| p.y), least(|p| p.z));
                let hi = v3(most(|p| p.x), most(|p| p.y), most(|p| p.z));
                !apart(w[0], w[1], lo, hi)
                    && segment_triangle_distance(w[0], w[1], [a, b, c]) <= reach
            })
        })
}

/// Collisions (HWS-038): a wire, cable or bundle, as thick as it is, running into the
/// surface of a placed part other than those it is on; hidden objects aside. The parts the
/// content of a bundle ends on count only where the bundle's middle enters them, because it
/// ends right before them.
fn collisions(ctx: &Context) -> Vec<Found> {
    let parts: Vec<(&Object, Vec<Mesh>)> = ctx
        .doc
        .children(ctx.document)
        .filter(|o| o.class == hd::PLACEMENT_CLASS && !hd::hidden(o))
        .map(|o| {
            let bodies =
                crate::harness_doc_exchange::placement_bodies(ctx.doc, o, [1.0; 4], ctx.load);
            (o, bodies.into_iter().map(|b| b.mesh).collect())
        })
        .collect();
    let mut out = Vec::new();
    let seen = |p: &Object| !hd::hidden(p) && !crate::harness_cable_place::latent(p);
    for p in paths(ctx).filter(|p| matches!(kind(p), "wire" | "cable" | "bundle") && seen(p)) {
        let mine = carriers(ctx, p);
        let mut near: Vec<ObjectId> = Vec::new();
        if kind(p) == "bundle" {
            let content = hr::content(ctx.doc, ctx.document, p.id);
            near.extend(
                content
                    .iter()
                    .filter_map(|c| ctx.doc.get(*c))
                    .flat_map(|c| carriers(ctx, c)),
            );
        }
        let radius = hr::outside(ctx.doc, p) / 2.0;
        let line = hpa::evaluate(ctx.doc, p).polyline;
        for (o, meshes) in parts.iter().filter(|(o, _)| !mine.contains(&o.id)) {
            let reach = if near.contains(&o.id) { 0.0 } else { radius };
            let reach = (reach - TOUCH).max(1e-9);
            if meshes.iter().any(|m| touches(&line, m, reach)) {
                let mut f = found(p, &[o.text(hd::NAME_KEY).to_string()]);
                f.other = Some(o.id);
                out.push(f);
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
