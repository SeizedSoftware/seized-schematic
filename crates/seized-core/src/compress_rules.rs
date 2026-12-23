//! The compression rules on devices, connections, pre-planning, PLC, net and 3D data (spec
//! PRJ-041…043). [`crate::compress`] runs them; each returns its changes and how many
//! objects it touched.

use std::collections::{BTreeMap, BTreeSet};

use crate::command::Change;
use crate::compress::{Context, clear, ids, removed, unplaced};
use crate::connection::{ConnectionRef, End};
use crate::device_structure::DeviceCategory;
use crate::function::{Function, Representation};
use crate::function_definitions::ReportRole;
use crate::object::{Document, Object, ObjectId};
use crate::plug::PinEnd;
use crate::value::Value;

type Outcome = (Vec<Change>, usize);

pub(crate) fn run(key: &str, doc: &Document, ctx: &Context<'_>) -> Outcome {
    use ReportRole as R;
    let in_scope = |o: &&Object| (ctx.scope)(doc, o);
    let of_role =
        |role: &dyn Fn(R) -> bool| removed(doc, ctx, ids(unplaced(doc, |r| r.is_some_and(role))));
    let placed_as = |placed: bool| {
        move |id: &ObjectId| doc.get(*id).is_some_and(|o| is_placed(doc, o) == placed)
    };
    match key {
        "general.forms" => removed(doc, ctx, unused_copies(doc, ctx, crate::form::CLASS)),
        "general.plot_frames" => {
            removed(doc, ctx, unused_copies(doc, ctx, crate::plot_frame::CLASS))
        }
        "general.wire_fabrication" => removed(
            doc,
            ctx,
            doc.of_class(crate::wirefab::RECORD_CLASS)
                .map(|o| o.id)
                .collect(),
        ),
        "general.automatic_pages" => cleared(
            doc.of_class(crate::props::class::PAGE).filter(in_scope),
            &[crate::segment_import::AUTO_KEY],
        ),
        "general.unrouted" => removed(
            doc,
            ctx,
            doc.of_class(crate::routing::CLASS)
                .filter(|r| {
                    r.text(crate::topology::TRACK_IDS_KEY).trim().is_empty()
                        && !crate::route3d::is_routed(r)
                })
                .map(|r| r.id)
                .collect(),
        ),
        "general.selection_lists" => {
            use crate::user_properties as up;
            up::all(doc)
                .iter()
                .map(|p| up::drop_unused_entries(doc, p))
                .fold(Default::default(), |(mut all, n), (c, k)| {
                    all.extend(c);
                    (all, n + k)
                })
        }
        "general.segment_definitions" => {
            use crate::segments as sg;
            let gone = sg::definitions(doc)
                .into_iter()
                .filter(|d| matches!(d.get(sg::DO_NOT_USE_KEY), Some(Value::Bool(true))))
                .filter(|d| sg::delete_definition(doc, d.id).is_ok())
                .map(|d| d.id)
                .collect();
            removed(doc, ctx, gone)
        }
        "general.segment_values" => segment_values(doc, ctx),
        "general.segment_links" => {
            use crate::segments as sg;
            let gone = doc
                .of_class(sg::LINK_CLASS)
                .filter(|l| {
                    sg::link_target(l)
                        .and_then(|t| doc.get(t))
                        .is_none_or(|t| t.class != sg::CLASS)
                })
                .map(|l| l.id)
                .collect();
            removed(doc, ctx, gone)
        }
        "general.plc_structure" => {
            use crate::plc;
            cleared(
                doc.of_class(crate::function::CLASS)
                    .filter(in_scope)
                    .filter(|o| plc::is_box(o) && !Function(o).is_main()),
                &plc::STRUCTURE_KEYS,
            )
        }
        "general.plc_guids" => {
            use crate::plc_exchange as px;
            cleared(
                doc.iter().filter(in_scope),
                &[px::GUID_KEY, px::ACCESSORY_GUID_KEY],
            )
        }
        "general.bus_data" => {
            use crate::plc;
            cleared(
                doc.of_class(crate::function::CLASS)
                    .filter(in_scope)
                    .filter(|o| plc::kind(o).is_some_and(plc::Kind::is_bus_port))
                    .filter(|o| Function(o).representation() != Representation::SingleLine),
                &plc::SHARED_BUS,
            )
        }
        "general.arrangements" => {
            let gone = crate::project_arrangements::remove_unused(doc)
                .iter()
                .map(Change::target)
                .collect();
            removed(doc, ctx, gone)
        }

        "devices.spare" => removed(doc, ctx, spare_devices(doc, ctx, |_| true)),
        "devices.duplicates" => removed(doc, ctx, duplicates(doc, ctx)),
        "devices.surplus" => removed(doc, ctx, surplus(doc, ctx)),
        "unplaced_devices.general" => {
            removed(doc, ctx, spare_devices(doc, ctx, |k| k == Kind::General))
        }
        "unplaced_devices.strips" => {
            removed(doc, ctx, spare_devices(doc, ctx, |k| k == Kind::Strip))
        }
        "unplaced_devices.plugs" => removed(doc, ctx, spare_devices(doc, ctx, |k| k == Kind::Plug)),
        "unplaced_devices.plc" => removed(doc, ctx, spare_devices(doc, ctx, |k| k == Kind::Plc)),
        "unplaced_devices.cables" => {
            removed(doc, ctx, spare_devices(doc, ctx, |k| k == Kind::Cable))
        }
        "no_main.general" => removed(doc, ctx, without_main(doc, ctx, Kind::General)),
        "no_main.strips" => removed(doc, ctx, without_main(doc, ctx, Kind::Strip)),
        "no_main.plugs" => removed(doc, ctx, without_main(doc, ctx, Kind::Plug)),
        "no_main.plc" => removed(doc, ctx, without_main(doc, ctx, Kind::Plc)),
        "no_main.cables" => removed(doc, ctx, without_main(doc, ctx, Kind::Cable)),

        "unplaced.device_points" => of_role(&|r| r == R::DeviceConnectionPoint),
        "unplaced.plc_boxes" => of_role(&|r| r == R::PlcBox),
        "unplaced.plc_points" => of_role(&|r| r == R::PlcPoint),
        "unplaced.single_line" => of_representation(doc, ctx, Representation::SingleLine),
        "unplaced.external" => of_representation(doc, ctx, Representation::External),
        "3d.unplaced" => of_representation(doc, ctx, Representation::MountingLayout3d),
        "unplaced.other" => {
            let gone = unplaced(doc, |r| {
                !matches!(
                    r,
                    Some(
                        R::Terminal
                            | R::TerminalStrip
                            | R::Pin
                            | R::Plug
                            | R::PlcBox
                            | R::PlcPoint
                            | R::Cable
                            | R::Shield
                            | R::DeviceBox
                            | R::DeviceConnectionPoint
                    )
                )
            })
            .into_iter()
            .filter(|o| {
                !matches!(
                    Function(o).representation(),
                    Representation::SingleLine
                        | Representation::External
                        | Representation::MountingLayout3d
                )
            })
            .collect();
            removed(doc, ctx, ids(gone))
        }
        "unplaced.strips_empty" | "placed.strips_empty" | "unplaced.strips_filled" => {
            let gone = crate::terminal::strips(doc, ctx.completion)
                .into_iter()
                .filter(|s| s.terminals.is_empty() == key.ends_with("_empty"))
                .filter_map(|s| s.definition)
                .filter(placed_as(key.starts_with("placed.")))
                .collect();
            removed(doc, ctx, gone)
        }
        "unplaced.plugs_empty" | "placed.plugs_empty" | "unplaced.plugs_filled" => {
            let gone = plug_definitions(doc, ctx, key.ends_with("_filled"))
                .into_iter()
                .filter(placed_as(key.starts_with("placed.")))
                .collect();
            removed(doc, ctx, gone)
        }

        "connections.incorrect" | "connections.duplicate" | "connections.other" => {
            let placed: BTreeSet<(End, End)> = crate::connection::connections(doc)
                .filter(|k| !crate::unplaced::is_unplaced(k.0))
                .filter_map(|k| ends(doc, &k))
                .collect();
            let gone = crate::connection::connections(doc)
                .filter(|k| crate::unplaced::is_unplaced(k.0))
                .filter(|k| {
                    let kind = match ends(doc, k) {
                        None => "connections.incorrect",
                        Some(e) if placed.contains(&e) => "connections.duplicate",
                        Some(_) => "connections.other",
                    };
                    kind == key
                })
                .map(|k| k.0.id)
                .collect();
            removed(doc, ctx, gone)
        }

        "nets.invalid_connections" => invalid_net_connections(doc, ctx),
        "nets.merge" => merge_nets(doc, ctx),
        "nets.superfluous" => superfluous_nets(doc, ctx),
        "nets.all" => remove_nets(doc, ctx),

        "3d.no_main" => {
            let with: BTreeSet<ObjectId> = crate::function::devices(doc, ctx.completion)
                .into_iter()
                .filter(|d| {
                    d.functions
                        .iter()
                        .filter_map(|f| doc.get(*f))
                        .any(|f| Function(f).is_main() && !is_3d(f))
                })
                .flat_map(|d| d.functions)
                .collect();
            // Enclosures, rails and ducts are placed without a schematic function.
            let gone = doc
                .of_class(crate::function::CLASS)
                .filter(|o| is_3d(o) && !crate::devices3d::is_mechanical(o))
                .filter(|o| !Function(o).device_key(ctx.completion).is_empty())
                .filter(|o| !with.contains(&o.id) && !Function(o).is_main())
                .map(|o| o.id)
                .collect();
            removed(doc, ctx, gone)
        }
        "3d.points" => {
            use crate::part_data as pd;
            let mut gone = Vec::new();
            for item in doc
                .of_class(crate::function::CLASS)
                .filter(|o| crate::routing3d::is_local(o))
            {
                let pattern: BTreeSet<&str> =
                    crate::routing3d::part_points(doc, item.id, ctx.completion)
                        .iter()
                        .map(|p| p.text(pd::POINT_DESIGNATION_KEY))
                        .collect();
                // A placement whose part has no pattern keeps the points defined on it.
                if !pattern.is_empty() {
                    gone.extend(
                        doc.children(item.id)
                            .filter(|p| p.class == pd::POINT_CLASS)
                            .filter(|p| !pattern.contains(p.text(pd::POINT_DESIGNATION_KEY)))
                            .map(|p| p.id),
                    );
                }
            }
            removed(doc, ctx, gone)
        }
        "3d.routes" => {
            let gone = doc
                .of_class(crate::routing::CLASS)
                .filter(|r| {
                    object_at(doc, r, crate::routing::ROUTED_KEY)
                        .is_none_or(crate::net_chain::superseded)
                })
                .map(|r| r.id)
                .collect();
            removed(doc, ctx, gone)
        }
        "3d.surfaces" => {
            use crate::logic3d as l3;
            let gone = doc
                .of_class(l3::CLASS)
                .filter(|o| l3::kind(o) == Some(l3::Kind::MountingSurface))
                .filter(|o| area(&l3::outline(o)) < 1e-6)
                .map(|o| o.id)
                .collect();
            removed(doc, ctx, gone)
        }

        "protection.device" => {
            let changes: Vec<Change> = doc
                .iter()
                .filter(in_scope)
                .filter(|o| crate::protection::device(o))
                .map(|o| crate::protection::set_device(o.id, false))
                .collect();
            let n = changes.len();
            (changes, n)
        }
        "protection.manual" => unprotected(doc, ctx, crate::protection::Source::Manual),
        "protection.subproject" => unprotected(doc, ctx, crate::protection::Source::Subproject),
        "protection.pre_planning" => unprotected(doc, ctx, crate::protection::Source::PrePlanning),
        "protection.import_3d" => unprotected(doc, ctx, crate::protection::Source::Import3d),
        "protection.working_section" => {
            unprotected(doc, ctx, crate::protection::Source::WorkingSection)
        }
        _ => (Vec::new(), 0),
    }
}

/// The object whose id property `key` of `o` holds.
fn object_at<'a>(doc: &'a Document, o: &Object, key: &str) -> Option<&'a Object> {
    o.text(key)
        .parse()
        .ok()
        .and_then(|id| doc.get(ObjectId(id)))
}

fn is_placed(doc: &Document, o: &Object) -> bool {
    Function(o).is_placed(doc)
}

fn is_3d(o: &Object) -> bool {
    Function(o).representation() == Representation::MountingLayout3d
}

/// Every slot of the properties `keys` cleared on `objects`.
fn cleared<'a>(objects: impl Iterator<Item = &'a Object>, keys: &[&str]) -> Outcome {
    let mut out = Vec::new();
    let mut n = 0;
    for o in objects {
        let before = out.len();
        out.extend(
            o.props
                .iter()
                .filter(|(k, _, _)| keys.contains(k))
                .map(|(k, slot, _)| Change::SetProp {
                    id: o.id,
                    key: k.into(),
                    slot,
                    value: None,
                }),
        );
        n += usize::from(out.len() > before);
    }
    (out, n)
}

/// The project's copies of forms or plot frames (`class`) that no property, setting or other
/// copy names. A copy only another unused copy names (a form's next form) goes too.
fn unused_copies(doc: &Document, ctx: &Context<'_>, class: &str) -> Vec<ObjectId> {
    let named: BTreeSet<&str> = doc
        .iter()
        .filter(|o| o.class != crate::form::CLASS && o.class != crate::plot_frame::CLASS)
        .flat_map(|o| o.props.iter())
        .filter_map(|(_, _, v)| v.as_text())
        .collect();
    let copies: Vec<(&Object, &str)> = doc
        .of_class(class)
        .map(|o| (o, o.text(crate::form::NAME_KEY)))
        .collect();
    let mut used: BTreeSet<&str> = copies
        .iter()
        .map(|(_, name)| *name)
        .filter(|n| named.contains(n) || ctx.settings.iter().any(|s| s.contains(n)))
        .collect();
    loop {
        let more: Vec<&str> = copies
            .iter()
            .filter(|(_, n)| !used.contains(n))
            .filter(|(_, n)| {
                copies.iter().any(|(o, by)| {
                    used.contains(by)
                        && [
                            crate::form::DEFINITION_KEY,
                            crate::plot_frame::DEFINITION_KEY,
                        ]
                        .iter()
                        .any(|k| o.text(k).contains(n))
                })
            })
            .map(|(_, n)| *n)
            .collect();
        if more.is_empty() {
            break;
        }
        used.extend(more);
    }
    copies
        .iter()
        .filter(|(_, n)| !used.contains(n))
        .map(|(o, _)| o.id)
        .collect()
}

/// The values of segments their definition no longer configures. A definition that lists no
/// properties configures nothing in particular: its segments keep all theirs.
fn segment_values(doc: &Document, ctx: &Context<'_>) -> Outcome {
    use crate::segments as sg;
    let lang = crate::value::Lang::new("en");
    let user: BTreeSet<String> = crate::user_properties::all(doc)
        .into_iter()
        .map(|p| p.name)
        .collect();
    let mut out = Vec::new();
    let mut n = 0;
    for s in doc.of_class(sg::CLASS).filter(|s| (ctx.scope)(doc, s)) {
        let Some(def) = sg::definition_of(doc, s) else {
            continue;
        };
        let configured = sg::Definition::of(def, &lang).properties;
        if configured.is_empty() {
            continue;
        }
        let gone: Vec<&str> = s
            .props
            .iter()
            .map(|(k, _, _)| k)
            .filter(|k| user.contains(*k))
            .filter(|k| !configured.iter().any(|c| c == k))
            .collect();
        let (c, _) = cleared(std::iter::once(s), &gone);
        n += usize::from(!c.is_empty());
        out.extend(c);
    }
    (out, n)
}

/// What a device is to the rules that go by kind (PRJ-042).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    General,
    Strip,
    Plug,
    Plc,
    Cable,
}

impl Kind {
    fn of(o: &Object) -> Kind {
        match DeviceCategory::of_function(o) {
            DeviceCategory::TerminalStrips => Kind::Strip,
            DeviceCategory::Plugs => Kind::Plug,
            DeviceCategory::Plc => Kind::Plc,
            DeviceCategory::Cables => Kind::Cable,
            _ => Kind::General,
        }
    }
}

/// The functions of the devices of a kind none of whose functions is placed.
fn spare_devices(doc: &Document, ctx: &Context<'_>, kind: impl Fn(Kind) -> bool) -> Vec<ObjectId> {
    crate::function::devices(doc, ctx.completion)
        .into_iter()
        .filter(|d| !d.tag.is_empty())
        .filter(|d| {
            d.functions
                .iter()
                .filter_map(|f| doc.get(*f))
                .all(|o| !is_placed(doc, o))
        })
        .filter(|d| {
            d.main
                .or(d.functions.first().copied())
                .and_then(|f| doc.get(f))
                .is_some_and(|o| kind(Kind::of(o)))
        })
        .flat_map(|d| d.functions)
        .collect()
}

/// The unplaced functions of a kind whose device has no main function.
fn without_main(doc: &Document, ctx: &Context<'_>, kind: Kind) -> Vec<ObjectId> {
    crate::function::devices(doc, ctx.completion)
        .into_iter()
        .filter(|d| d.main.is_none())
        .flat_map(|d| d.functions)
        .filter(|f| {
            doc.get(*f)
                .is_some_and(|o| !is_placed(doc, o) && Kind::of(o) == kind)
        })
        .collect()
}

/// The unplaced functions another function of their device repeats: the same definition,
/// representation and connection point designations. A placed one is kept before an unplaced
/// one, a main function before an auxiliary one. Functions without designations are not
/// told apart, so they are no duplicates.
fn duplicates(doc: &Document, ctx: &Context<'_>) -> Vec<ObjectId> {
    let mut gone = Vec::new();
    for d in crate::function::devices(doc, ctx.completion) {
        if d.tag.is_empty() {
            continue;
        }
        let mut functions: Vec<&Object> = d.functions.iter().filter_map(|f| doc.get(*f)).collect();
        functions.sort_by_key(|o| (!is_placed(doc, o), !Function(o).is_main()));
        let mut seen = BTreeSet::new();
        for o in functions {
            let points: Vec<(u16, &str)> = o
                .props
                .iter()
                .filter(|(k, _, _)| *k == crate::symbol::POINT_DESIGNATION)
                .filter_map(|(_, slot, v)| Some((slot, v.as_text().filter(|t| !t.is_empty())?)))
                .collect();
            if points.is_empty() {
                continue;
            }
            let identity = (
                Function(o).definition_key(),
                Function(o).representation().code(),
                crate::plc::plug_designation(doc, o),
                o.get(crate::terminal::LEVEL_KEY).and_then(Value::as_int),
                points,
            );
            if !seen.insert(identity) && !is_placed(doc, o) {
                gone.push(o.id);
            }
        }
    }
    gone
}

/// The unplaced functions the templates of their device's parts do not cover (PRJ-042): the
/// placed functions take their templates first. Devices without templates are left alone.
fn surplus(doc: &Document, ctx: &Context<'_>) -> Vec<ObjectId> {
    let mut gone = Vec::new();
    for d in crate::function::devices(doc, ctx.completion) {
        let mut free: Vec<&Object> = Vec::new();
        for f in &d.functions {
            for r in crate::part_reference::rows(doc, *f) {
                let Some(part) = crate::part_reference::stored(doc, &r.number, &r.variant) else {
                    continue;
                };
                for _ in 0..r.count.max(1) {
                    free.extend(crate::function_template::templates(doc, part.id));
                }
            }
        }
        if free.is_empty() {
            continue;
        }
        let mut functions: Vec<&Object> = d
            .functions
            .iter()
            .filter_map(|f| doc.get(*f))
            .filter(|o| !is_3d(o) && !crate::panel_layout::is_placement(o))
            .collect();
        functions.sort_by_key(|o| (!is_placed(doc, o), !Function(o).is_main()));
        let options = crate::device_selection::Options {
            keep_swapped: true,
            ..Default::default()
        };
        for o in functions {
            match free
                .iter()
                .position(|t| crate::device_selection::template_fits(o, t, options))
            {
                Some(k) => {
                    free.remove(k);
                }
                None if !is_placed(doc, o) => gone.push(o.id),
                None => {}
            }
        }
    }
    gone
}

fn of_representation(doc: &Document, ctx: &Context<'_>, r: Representation) -> Outcome {
    let gone = unplaced(doc, |_| true)
        .into_iter()
        .filter(|o| Function(o).representation() == r)
        .collect();
    removed(doc, ctx, ids(gone))
}

/// The plug definitions with (`filled`) or without pins of the ends they define (PRJ-042): a
/// male definition of a plug with female pins only is without pins.
fn plug_definitions(doc: &Document, ctx: &Context<'_>, filled: bool) -> Vec<ObjectId> {
    let mut out = Vec::new();
    for p in crate::plug::plugs(doc, ctx.completion) {
        let genders: BTreeSet<PinEnd> = p
            .pins
            .iter()
            .filter_map(|x| doc.get(*x))
            .map(crate::plug::gender)
            .collect();
        for d in p.definitions.iter().filter_map(|d| doc.get(*d)) {
            let has = match crate::plug::gender(d) {
                PinEnd::Combined => !genders.is_empty(),
                e => genders.contains(&e) || genders.contains(&PinEnd::Combined),
            };
            if has == filled {
                out.push(d.id);
            }
        }
    }
    out
}

/// The ends of `k`, the smaller first; none when one is missing or its function is gone.
fn ends(doc: &Document, k: &ConnectionRef<'_>) -> Option<(End, End)> {
    let (s, t) = (k.source()?, k.target()?);
    (doc.contains(s.function) && doc.contains(t.function))
        .then(|| if s <= t { (s, t) } else { (t, s) })
}

/// Twice the area of a polygon, its sign dropped.
fn area(points: &[(f64, f64)]) -> f64 {
    points
        .iter()
        .zip(points.iter().cycle().skip(1))
        .map(|(a, b)| a.0 * b.1 - b.0 * a.1)
        .sum::<f64>()
        .abs()
}

/// Change protection of source `s` taken off every object.
fn unprotected(doc: &Document, ctx: &Context<'_>, s: crate::protection::Source) -> Outcome {
    use crate::protection as p;
    let mut out = Vec::new();
    let mut n = 0;
    for o in doc
        .iter()
        .filter(|o| p::sources(o).contains(&s) && (ctx.scope)(doc, o))
    {
        out.push(p::set_source(o, s, false));
        n += 1;
        // Nothing automatic left to lift.
        if !p::sources(o).iter().any(|x| *x != s && x.automatic()) {
            out.extend(clear(o, p::SUSPENDED_KEY));
        }
    }
    (out, n)
}

/// The properties a net definition point has of itself rather than for its net.
fn own_property(key: &str) -> bool {
    use crate::component::{LIBRARY_KEY, NUMBER_KEY, VARIANT_KEY};
    [
        LIBRARY_KEY,
        NUMBER_KEY,
        VARIANT_KEY,
        crate::graphics::GEOMETRY_KEY,
        crate::layers::LAYER_KEY,
        crate::net::CHAINS_KEY,
        crate::arrangement::KEY,
        crate::project_arrangements::REF_KEY,
    ]
    .contains(&key)
        || key.starts_with("change_protection")
}

/// PRJ-043: the chains' pairs that name no point of the net, and the net-based connections
/// of points that are gone or whose chains do not ask for them.
fn invalid_net_connections(doc: &Document, ctx: &Context<'_>) -> Outcome {
    use crate::net;
    let mut out = Vec::new();
    let mut n = 0;
    let mut valid: BTreeMap<ObjectId, Vec<(End, End)>> = BTreeMap::new();
    for (ndp, seed) in net::seeds(doc, ctx.connections) {
        let Some(o) = doc.get(ndp) else { continue };
        let points = net::net_points(doc, seed);
        let status = net::status(doc, o, &points);
        if !status.invalid.is_empty() && (ctx.scope)(doc, o) {
            // An unknown ID breaks its chain in two.
            let chains: Vec<Vec<u32>> = net::chains(o)
                .iter()
                .flat_map(|c| c.split(|id| status.invalid.contains(id)))
                .filter(|c| c.len() > 1)
                .map(<[u32]>::to_vec)
                .collect();
            out.push(net::set_chains(ndp, &chains));
            n += status.invalid.len();
        }
        valid.insert(ndp, status.connections);
    }
    let gone = crate::connection::connections(doc)
        .filter(|k| !k.0.text(net::MANAGED_BY_KEY).is_empty())
        .filter(|k| {
            let ndp = object_at(doc, k.0, net::MANAGED_BY_KEY).map(|o| o.id);
            let wanted = ndp.and_then(|id| valid.get(&id));
            !wanted.is_some_and(|v| {
                v.iter().any(|(a, b)| {
                    (k.source() == Some(*a) && k.target() == Some(*b))
                        || (k.source() == Some(*b) && k.target() == Some(*a))
                })
            })
        })
        .map(|k| k.0.id)
        .collect();
    let (changes, count) = removed(doc, ctx, gone);
    out.extend(changes);
    (out, n + count)
}

/// PRJ-043: the net definition points of a net become one, the graphically first: it takes
/// the others' chains, and of their properties those it lacks.
fn merge_nets(doc: &Document, ctx: &Context<'_>) -> Outcome {
    use crate::net;
    let mut nets: Vec<(Vec<End>, Vec<&Object>)> = Vec::new();
    for (ndp, seed) in net::seeds(doc, ctx.connections) {
        let Some(o) = doc.get(ndp).filter(|o| (ctx.scope)(doc, o)) else {
            continue;
        };
        match nets.iter_mut().find(|(points, _)| points.contains(&seed)) {
            Some((_, v)) => v.push(o),
            None => nets.push((net::net_points(doc, seed), vec![o])),
        }
    }
    let mut out = Vec::new();
    let mut n = 0;
    for (_, mut points) in nets {
        crate::xref::graphic_order(doc, ctx.pages, &mut points);
        let [first, others @ ..] = points.as_slice() else {
            continue;
        };
        if others.is_empty() {
            continue;
        }
        let mut chains = net::chains(first);
        let mut have: BTreeSet<(String, u16)> = first
            .props
            .iter()
            .map(|(k, slot, _)| (k.to_string(), slot))
            .collect();
        for o in others {
            for c in net::chains(o) {
                if !chains.contains(&c) {
                    chains.push(c);
                }
            }
            for (k, slot, v) in o.props.iter().filter(|(k, _, _)| !own_property(k)) {
                if have.insert((k.to_string(), slot)) {
                    out.push(Change::SetProp {
                        id: first.id,
                        key: k.into(),
                        slot,
                        value: Some(v.clone()),
                    });
                }
            }
            out.extend(renamed(doc, o.id, first.id));
            out.push(Change::Remove(o.id));
            n += 1;
        }
        if chains != net::chains(first) {
            out.push(net::set_chains(first.id, &chains));
        }
    }
    (out, n)
}

/// The connections of net definition point `from` handed to `to`.
fn renamed(doc: &Document, from: ObjectId, to: ObjectId) -> Vec<Change> {
    let mark = from.to_string();
    crate::connection::connections(doc)
        .flat_map(|k| {
            [crate::net::MANAGED_BY_KEY, crate::net::NDP_KEY]
                .into_iter()
                .filter(|key| k.0.text(key) == mark)
                .map(|key| Change::set(k.0.id, key, Value::Text(to.to_string())))
                .collect::<Vec<_>>()
        })
        .collect()
}

/// Net definition point `o` taken away; one with data of its own leaves a connection
/// definition point with that data in its place.
fn replaced(doc: &Document, o: &Object) -> Result<Vec<Change>, String> {
    use crate::connection_symbol as cs;
    let data: Vec<(&str, Value)> = o
        .props
        .iter()
        .filter(|(k, slot, _)| *slot == 0 && !own_property(k) && *k != crate::net::NAME_KEY)
        .map(|(k, _, v)| (k, v.clone()))
        .collect();
    let mut out = vec![Change::Remove(o.id)];
    if let (false, Some(page), Some(at)) = (
        data.is_empty(),
        o.parent,
        crate::component::insertion_point(o),
    ) {
        out.extend(cs::ensure_symbol(doc, cs::DEFINITION_POINT)?);
        let variant = crate::symbol::VariantName::parse(o.text(crate::component::VARIANT_KEY))
            .unwrap_or(crate::symbol::VariantName::A);
        out.push(Change::Insert(crate::definition_point::new_object(
            page, at, variant, &data,
        )));
    }
    Ok(out)
}

/// PRJ-043: the net definition points that define no connection of their net.
fn superfluous_nets(doc: &Document, ctx: &Context<'_>) -> Outcome {
    let points: Vec<&Object> = doc
        .of_class(crate::net::CLASS)
        .filter(|o| (ctx.scope)(doc, o) && crate::net::chains(o).is_empty())
        .collect();
    let mut out = Vec::new();
    let mut n = 0;
    for o in points {
        if let Ok(c) = replaced(doc, o) {
            out.extend(c);
            n += 1;
        }
    }
    (out, n)
}

/// PRJ-043: every net definition point with its net-based connections, and the connection
/// symbols showing their targets again.
fn remove_nets(doc: &Document, ctx: &Context<'_>) -> Outcome {
    let points: Vec<ObjectId> = doc
        .of_class(crate::net::CLASS)
        .filter(|o| (ctx.scope)(doc, o))
        .map(|o| o.id)
        .collect();
    let n = points.len();
    let mut gone = points.clone();
    for p in &points {
        gone.extend(crate::net::managed(doc, *p).map(|k| k.0.id));
    }
    let mut scratch = doc.clone();
    let mut out: Vec<Change> = gone.into_iter().map(Change::Remove).collect();
    for c in &out {
        crate::compress::apply_to(&mut scratch, c);
    }
    let symbols = crate::connection_symbol::specify_targets_outside_nets(&scratch, ctx.connections);
    let symbols: Vec<Change> = symbols
        .into_iter()
        .filter(|c| doc.get(c.target()).is_some_and(|o| (ctx.scope)(doc, o)))
        .collect();
    let corrected = symbols.len();
    out.extend(symbols);
    (out, n + corrected)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Session;
    use crate::net::tests as nt;
    use crate::page::PageType;
    use crate::plc::tests::P;
    use crate::symbol::POINT_DESIGNATION;
    use seized_geom::pt;

    const COIL: &str = "electrical_engineering/coils_contacts_and_protective_circuits/coil/coil_2_connection_points/coil_general";
    const NO: &str = "electrical_engineering/coils_contacts_and_protective_circuits/no_contact/no_contact_2_connection_points/no_auxiliary_contact";

    fn t(s: &str) -> Value {
        Value::Text(s.into())
    }

    /// Runs `rule` on the session's document, commits it and returns its count.
    fn compress(s: &mut Session, rule: &str, settings: &[String]) -> usize {
        scoped(s, rule, settings, &|_, _| true)
    }

    fn scoped(
        s: &mut Session,
        rule: &str,
        settings: &[String],
        scope: &dyn Fn(&Document, &Object) -> bool,
    ) -> usize {
        let ctx = Context {
            completion: &Default::default(),
            connections: &s.connections.clone(),
            translation_languages: &[],
            pages: &Default::default(),
            settings,
            determination: &Default::default(),
            scope,
        };
        let ticked = BTreeSet::from([rule.to_string()]);
        let (changes, done) = crate::compress::compress(&s.doc, &ticked, &ctx);
        s.commit_system("compress", changes).unwrap();
        done[0].count
    }

    fn contact(p: &mut P, at: Option<f64>, points: [&str; 2]) -> ObjectId {
        let id = p.add(NO, "K1", at.map(|x| pt(x, 100.0)), &[]);
        let set = |slot: u16, v: &str| Change::SetProp {
            id,
            key: POINT_DESIGNATION.into(),
            slot,
            value: Some(t(v)),
        };
        p.s.commit("points", vec![set(1, points[0]), set(2, points[1])])
            .unwrap();
        id
    }

    #[test]
    fn only_forms_and_plot_frames_nothing_names_go() {
        // PRJ-041 AC: a used plot frame stays, an unused one goes. A frame a setting names
        // is used, and so is a form a used form continues on.
        let mut p = P::new(PageType::SchematicMultiLine);
        let mut frame = crate::plot_frame::built_in()[0].clone();
        for name in ["On a page", "In a setting", "Unused"] {
            frame.name = name.into();
            let c = crate::plot_frame::store_copy(&p.s.doc, &frame).unwrap();
            p.s.commit_system("frame", c).unwrap();
        }
        let page = p.page;
        p.s.commit(
            "use",
            vec![Change::set(
                page,
                crate::plot_frame::FRAME_KEY,
                t("On a page"),
            )],
        )
        .unwrap();
        let settings = ["In a setting".to_string()];
        assert_eq!(compress(&mut p.s, "general.plot_frames", &settings), 1);
        let left: Vec<String> = crate::plot_frame::frames(&p.s.doc);
        assert!(left.contains(&"On a page".into()) && left.contains(&"In a setting".into()));
        assert!(!left.contains(&"Unused".into()));

        for name in ["First", "Next", "Lonely"] {
            let mut f = crate::form::Form::new(name, "parts_list");
            if name == "First" {
                f.description = "continues on Next".into();
            }
            let c = crate::form::store_copy(&p.s.doc, &f).unwrap();
            p.s.commit_system("form", c).unwrap();
        }
        assert_eq!(compress(&mut p.s, "general.forms", &["First".into()]), 1);
        assert!(crate::form::project_copy(&p.s.doc, "Next").is_some());
        assert!(crate::form::project_copy(&p.s.doc, "Lonely").is_none());
    }

    #[test]
    fn spare_devices_and_duplicates_go_and_placed_functions_stay() {
        // PRJ-042: an unplaced copy of a placed contact is a duplicate, one with other
        // designations is not; K2, wholly unplaced, is a spare device.
        let mut p = P::new(PageType::SchematicMultiLine);
        p.add(COIL, "K1", Some(pt(50.0, 100.0)), &[]);
        let placed = contact(&mut p, Some(60.0), ["13", "14"]);
        let duplicate = contact(&mut p, None, ["13", "14"]);
        let other = contact(&mut p, None, ["23", "24"]);
        let spare = p.add(COIL, "K2", None, &[]);
        assert_eq!(compress(&mut p.s, "devices.duplicates", &[]), 1);
        assert!(p.s.doc.get(duplicate).is_none());
        assert!(p.s.doc.contains(placed) && p.s.doc.contains(other));
        assert_eq!(compress(&mut p.s, "unplaced_devices.plugs", &[]), 0);
        assert_eq!(compress(&mut p.s, "devices.spare", &[]), 1);
        assert!(p.s.doc.get(spare).is_none() && p.s.doc.contains(other));
    }

    #[test]
    fn unplaced_functions_without_a_main_function_go_by_kind() {
        let mut p = P::new(PageType::SchematicMultiLine);
        let lost = contact(&mut p, None, ["13", "14"]);
        let placed = contact(&mut p, Some(60.0), ["23", "24"]);
        assert_eq!(compress(&mut p.s, "no_main.strips", &[]), 0);
        assert_eq!(compress(&mut p.s, "no_main.general", &[]), 1);
        assert!(p.s.doc.get(lost).is_none() && p.s.doc.contains(placed));
    }

    #[test]
    fn incorrect_and_duplicate_unplaced_connections_are_told_apart() {
        // PRJ-042 AC: ticking "incorrect" and not "duplicate" deletes the erroneous one only.
        let (mut s, page) = nt::setup();
        let [k1, k2, k3] = nt::column(&mut s, page, false);
        nt::run(&mut s);
        let root = s.doc.get(page).unwrap().parent;
        let unplaced = |a: (ObjectId, i64), b: Option<(ObjectId, i64)>| {
            use crate::connection as cn;
            use crate::format::Choice;
            let mut o = Object::new(cn::CLASS);
            o.parent = root;
            let mut set = |k: &str, v: Value| o.props.insert_raw(k, 0, v);
            set(cn::SOURCE_FUNCTION_KEY, t(&a.0.to_string()));
            set(cn::SOURCE_POINT_KEY, Value::Int(a.1));
            if let Some(b) = b {
                set(cn::TARGET_FUNCTION_KEY, t(&b.0.to_string()));
                set(cn::TARGET_POINT_KEY, Value::Int(b.1));
            }
            set(
                cn::ADMINISTRATION_KEY,
                Value::Int(cn::Administration::Unplaced.code()),
            );
            o
        };
        let placed = crate::connection::connections(&s.doc)
            .find(|k| k.source().unwrap().function == k1 || k.target().unwrap().function == k1)
            .map(|k| (k.source().unwrap(), k.target().unwrap()))
            .unwrap();
        let at = |e: End| (e.function, e.point as i64);
        let (dup, half, good) = (
            unplaced(at(placed.1), Some(at(placed.0))),
            unplaced((k2, 1), None),
            unplaced((k1, 1), Some((k3, 1))),
        );
        let ids = [dup.id, half.id, good.id];
        s.commit_system("u", [dup, half, good].map(Change::Insert).to_vec())
            .unwrap();
        assert_eq!(compress(&mut s, "connections.incorrect", &[]), 1);
        assert_eq!(ids.map(|i| s.doc.contains(i)), [true, false, true]);
        assert_eq!(compress(&mut s, "connections.duplicate", &[]), 1);
        assert_eq!(ids.map(|i| s.doc.contains(i)), [false, false, true]);
        assert_eq!(compress(&mut s, "connections.other", &[]), 1);
        assert_eq!(crate::connection::connections(&s.doc).count(), 2, "placed");
    }

    #[test]
    fn net_definition_points_merge_into_the_first_and_go() {
        use crate::net;
        // PRJ-043: two points in one net become one with both chains; the first's data wins.
        let (mut s, page) = nt::setup();
        nt::column(&mut s, page, true);
        let place = |s: &mut Session, y: f64, data: &[(&str, Value)]| {
            let (id, c) = net::place_on_line(&s.doc, page, pt(40.0, y), 5.0, data)
                .unwrap()
                .unwrap();
            s.commit("ndp", c).unwrap();
            id
        };
        let lower = place(
            &mut s,
            130.0,
            &[
                (net::NAME_KEY, t("Second")),
                (crate::connection_data::CROSS_SECTION_KEY, t("2.5")),
            ],
        );
        let upper = place(&mut s, 170.0, &[(net::NAME_KEY, t("First"))]);
        nt::run(&mut s);
        s.commit(
            "chains",
            vec![
                net::set_chains(lower, &[vec![1, 2], vec![98, 99]]),
                net::set_chains(upper, &[vec![2, 3]]),
            ],
        )
        .unwrap();
        nt::run(&mut s);
        assert_eq!(compress(&mut s, "nets.invalid_connections", &[]), 2);
        assert_eq!(compress(&mut s, "nets.merge", &[]), 1);
        assert!(s.doc.get(lower).is_none());
        let o = s.doc.get(upper).unwrap();
        assert_eq!(o.text(net::NAME_KEY), "First");
        assert_eq!(o.text(crate::connection_data::CROSS_SECTION_KEY), "2.5");
        assert_eq!(net::chains(o), [vec![2, 3], vec![1, 2]]);
        assert_eq!(net::managed(&s.doc, upper).count(), 2);
        // A point with chains is needed; all of them go with their connections.
        assert_eq!(compress(&mut s, "nets.superfluous", &[]), 0);
        assert_eq!(compress(&mut s, "nets.all", &[]), 1);
        assert_eq!(s.doc.of_class(net::CLASS).count(), 0);
        assert_eq!(crate::connection::connections(&s.doc).count(), 2, "drawn");
    }

    #[test]
    fn a_superfluous_net_definition_point_leaves_its_data_behind() {
        let (mut s, page) = nt::setup();
        nt::column(&mut s, page, true);
        let at = nt::top_line_middle(&s, page);
        let key = crate::connection_data::CROSS_SECTION_KEY;
        let (_, c) = crate::net::place_on_line(&s.doc, page, at, 1.0, &[(key, t("2.5"))])
            .unwrap()
            .unwrap();
        s.commit("ndp", c).unwrap();
        assert_eq!(compress(&mut s, "nets.superfluous", &[]), 1);
        assert_eq!(s.doc.of_class(crate::net::CLASS).count(), 0);
        let point = s
            .doc
            .of_class(crate::definition_point::CLASS)
            .next()
            .unwrap();
        assert_eq!(point.text(key), "2.5");
        assert_eq!(crate::definition_point::insertion_point(point), Some(at));
    }

    #[test]
    fn protection_goes_by_its_source() {
        // PRJ-043 AC: without the filed-off subprojects' protection the objects are editable.
        use crate::protection::{self, Source};
        let mut p = P::new(PageType::SchematicMultiLine);
        let k1 = p.add(COIL, "K1", Some(pt(50.0, 100.0)), &[]);
        let k2 = p.add(COIL, "K2", Some(pt(90.0, 100.0)), &[]);
        let set = |p: &mut P, id: ObjectId, s: Source| {
            let c = protection::set_source(p.s.doc.get(id).unwrap(), s, true);
            p.s.commit_system("protect", vec![c]).unwrap();
        };
        set(&mut p, k1, Source::Subproject);
        set(&mut p, k2, Source::Manual);
        assert_eq!(compress(&mut p.s, "protection.subproject", &[]), 1);
        assert!(!protection::own(p.s.doc.get(k1).unwrap()));
        assert!(protection::own(p.s.doc.get(k2).unwrap()));
        let edit = |id| {
            vec![Change::set(
                id,
                "function_text",
                Value::MlText(Default::default()),
            )]
        };
        p.s.commit("edit", edit(k1)).unwrap();
        assert!(p.s.commit("edit", edit(k2)).is_err());
    }

    #[test]
    fn a_rule_leaves_objects_out_of_scope_alone() {
        // PRJ-040: a filter limits the run.
        let mut p = P::new(PageType::SchematicMultiLine);
        let a = p.add(COIL, "K1", None, &[]);
        let b = p.add(COIL, "K2", None, &[]);
        let scope = |_: &Document, o: &Object| o.id != b;
        assert_eq!(scoped(&mut p.s, "unplaced.other", &[], &scope), 1);
        assert!(p.s.doc.get(a).is_none() && p.s.doc.contains(b));
    }

    #[test]
    fn links_to_deleted_segments_and_routes_of_deleted_connections_go() {
        let mut p = P::new(PageType::SchematicMultiLine);
        let root = p.s.doc.get(p.page).unwrap().parent;
        let object = |class: &str, key: &str| {
            let mut o = Object::new(class);
            o.parent = root;
            o.props.insert_raw(key, 0, t(&ObjectId::new().to_string()));
            Change::Insert(o)
        };
        p.s.commit_system(
            "lost",
            vec![
                object(
                    crate::segments::LINK_CLASS,
                    crate::segments::LINK_TARGET_KEY,
                ),
                object(crate::routing::CLASS, crate::routing::ROUTED_KEY),
            ],
        )
        .unwrap();
        assert_eq!(compress(&mut p.s, "general.segment_links", &[]), 1);
        assert_eq!(compress(&mut p.s, "3d.routes", &[]), 1);
        assert_eq!(p.s.doc.len(), 2, "the project and its page");
    }
}
