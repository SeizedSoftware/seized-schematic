//! Order data read out of a project (BLD-029, BLD-042): its rails and ducts, tagged devices and
//! connections with what the workshop needs to know about each, and its 3D mounting layout.

use std::collections::BTreeMap;

use crate::device_tag::Completion;
use crate::identifier::Block;
use crate::object::{Document, Object};
use crate::prod_order::{
    Box3d, BoxKind, Component, ConnectionKind, Hole3d, ModelAt, OrderData, OrderPage, Point3d,
    Rail, RailKind, Route3d, Wire, WorkState, WorkStep,
};
use crate::route3d::property_text;
use seized_geom::view3d::Vec3;

/// The properties of a part a work list shows (BLD-047), under the lists' names.
const PART_PROPERTIES: &[(&str, &str, u16)] = &[
    ("Manufacturer", "part.manufacturer_name", 0),
    ("Product type", "part.product_type", 0),
    ("Designation", "part.part_designation_n", 1),
    ("ERP number", crate::parts::ERP_KEY, 1),
    ("Order number", "part.order_number", 0),
    ("Weight", "part.weight", 0),
    ("External documents", "part.external_document_n", 1),
];

/// `rows`' properties of `o` that have a value.
fn extra_of(o: &Object, rows: &[(&str, &str, u16)]) -> BTreeMap<String, String> {
    rows.iter()
        .map(|(name, key, slot)| (name.to_string(), property_text(o, key, *slot)))
        .filter(|(_, v)| !v.is_empty())
        .collect()
}

fn xyz(p: Vec3) -> [f64; 3] {
    [p.x, p.y, p.z]
}

/// The name of layout space `id`.
fn space_name(doc: &Document, id: crate::object::ObjectId) -> String {
    doc.get(id)
        .map(|s| s.text(crate::layout_space::NAME_KEY).to_string())
        .unwrap_or_default()
}

/// The rail or component each 3D item of a layout stands for.
type StandsFor = BTreeMap<crate::object::ObjectId, Option<(WorkStep, usize)>>;

/// The 3D mounting layout of project `doc` as boxes (BLD-042): every enclosure, mounting
/// panel, rail, duct and device of its layout spaces, its box in world coordinates from its
/// placement and size (a device's from its part, 20 × 50 × 40 mm without one), linked to the
/// rails and components of `data`. With it, the rail or component each 3D item stands for.
fn layout_of(doc: &Document, c: &Completion, data: &OrderData) -> (Vec<Box3d>, StandsFor) {
    use crate::mechanics3d::{self as m3, LengthKind};
    use crate::placement3d as p3;
    use seized_geom::view3d::v3;
    let number = |o: &Object, k: &str| match o.get(k) {
        Some(crate::value::Value::Dec(x)) => *x,
        Some(crate::value::Value::Int(x)) => *x as f64,
        _ => 0.0,
    };
    let mut out = Vec::new();
    let mut items = BTreeMap::new();
    for o in doc.iter().filter(|o| p3::is_item(o)) {
        let Some(space) = p3::layout_space_of(doc, o)
            .and_then(|s| doc.get(s))
            .map(|s| s.text(crate::layout_space::NAME_KEY).to_string())
        else {
            continue;
        };
        let label = crate::devices3d::label(doc, o);
        let (kind, lo, hi) = if let Some(size) = o
            .text(m3::ENCLOSURE_SIZE_KEY)
            .split(',')
            .map(|x| x.trim().parse::<f64>())
            .collect::<Result<Vec<_>, _>>()
            .ok()
            .filter(|v| v.len() == 3)
        {
            (BoxKind::Enclosure, [0.0; 3], [size[0], size[1], size[2]])
        } else if let Some((w, h, d)) = m3::panel_size(o) {
            (BoxKind::Panel, [0.0; 3], [w, h, d])
        } else if let Some(k) = m3::length_kind(o) {
            let (len, w, h) = (
                number(o, m3::LENGTH_KEY),
                number(o, m3::PROFILE_WIDTH_KEY),
                number(o, m3::PROFILE_HEIGHT_KEY),
            );
            let kind = if k == LengthKind::WireDuct {
                BoxKind::Duct
            } else {
                BoxKind::Rail
            };
            (kind, [0.0; 3], [len, w, h])
        } else if !o.text(Block::Device.key()).is_empty() {
            let tag = o.text(Block::Device.key());
            let size = doc
                .of_class(crate::function::CLASS)
                .find(|f| f.text(Block::Device.key()) == tag)
                .and_then(|f| crate::devices3d::part_dimensions(doc, f.id))
                .unwrap_or((20.0, 50.0, 40.0));
            (BoxKind::Device, [0.0; 3], [size.0, size.1, size.2])
        } else {
            continue;
        };
        let world = p3::world(doc, o);
        let model = Some(o.text(p3::MODEL_KEY))
            .filter(|h| !h.is_empty())
            .map(|h| ModelAt {
                hash: h.to_string(),
                at: xyz(world.translation),
                turn: {
                    let q = world.rotation;
                    [q.w, q.x, q.y, q.z]
                },
            });
        let corners: Vec<seized_geom::view3d::Vec3> = (0..8)
            .map(|k| {
                v3(
                    if k & 1 == 0 { lo[0] } else { hi[0] },
                    if k & 2 == 0 { lo[1] } else { hi[1] },
                    if k & 4 == 0 { lo[2] } else { hi[2] },
                )
            })
            .map(|p| world.apply(p))
            .collect();
        let fold =
            |f: fn(f64, f64) -> f64, start: f64, axis: fn(&seized_geom::view3d::Vec3) -> f64| {
                corners.iter().map(axis).fold(start, f)
            };
        let min = [
            fold(f64::min, f64::INFINITY, |p| p.x),
            fold(f64::min, f64::INFINITY, |p| p.y),
            fold(f64::min, f64::INFINITY, |p| p.z),
        ];
        let max = [
            fold(f64::max, f64::NEG_INFINITY, |p| p.x),
            fold(f64::max, f64::NEG_INFINITY, |p| p.y),
            fold(f64::max, f64::NEG_INFINITY, |p| p.z),
        ];
        let item = match kind {
            BoxKind::Rail | BoxKind::Duct => data
                .rails
                .iter()
                .position(|r| r.designation == label)
                .map(|k| (WorkStep::RailsAndDucts, k)),
            BoxKind::Device => {
                let tag = full_tag(doc, o, c);
                data.components
                    .iter()
                    .position(|x| x.device_tag == tag || x.strip == tag)
                    .map(|k| (WorkStep::Components, k))
            }
            _ => None,
        };
        out.push(Box3d {
            kind,
            label,
            space,
            min,
            max,
            item,
            model,
        });
        items.insert(o.id, item);
    }
    (out, items)
}

/// The holes and cut-outs of the mounting surfaces in `doc`'s layout spaces (BLD-042), those
/// of a pattern with the item of `items` they hold.
fn holes_of(
    doc: &Document,
    items: &BTreeMap<crate::object::ObjectId, Option<(WorkStep, usize)>>,
) -> Vec<Hole3d> {
    use crate::drilling as dr;
    use crate::logic3d::{self as lg, Kind};
    use seized_geom::view3d::v3;
    // As the drilling view draws them: a bar through the surface.
    const HALF: f64 = 5.0;
    let mut out = Vec::new();
    for item in items.keys().filter_map(|id| doc.get(*id)) {
        let Some(space) = crate::placement3d::layout_space_of(doc, item) else {
            continue;
        };
        let space = space_name(doc, space);
        for surface in lg::of_item(doc, item.id)
            .into_iter()
            .filter(|o| lg::kind(o) == Some(Kind::MountingSurface))
        {
            let w = crate::placement3d::world(doc, surface);
            let mut add = |c: &dr::Cutout, item| {
                out.push(Hole3d {
                    space: space.clone(),
                    from: xyz(w.apply(v3(c.at.0, c.at.1, -HALF))),
                    to: xyz(w.apply(v3(c.at.0, c.at.1, HALF))),
                    diameter: c.dimensions[0].max(1.0),
                    item,
                });
            };
            for h in dr::surface_holes(doc, surface) {
                add(&h.cutout, items.get(&h.item).copied().flatten());
            }
            for (c, _) in doc
                .children(surface.id)
                .filter(|o| o.class == dr::CUTOUT_CLASS)
                .filter_map(dr::cutout_of)
            {
                add(&c, None);
            }
        }
    }
    out
}

/// What the workshop reads at one end of a connection (BLD-037): the point in the layout and
/// what its connection point pattern says.
struct EndData {
    at: Option<Point3d>,
    /// "Tightening torque", "Stripping length", … without " source" or " target".
    extra: BTreeMap<String, String>,
}

/// The data of end `e` in `doc`.
fn end_data(doc: &Document, e: crate::connection::End, c: &Completion) -> Option<EndData> {
    let (item, space) = crate::route3d::placement_of(doc, e.function, c)?;
    let designation = crate::routing::designation(doc.get(e.function)?, e.point);
    let at = crate::routing3d::points(doc, item, c)
        .into_iter()
        .find(|p| p.designation == designation)
        .map(|p| Point3d {
            space: space_name(doc, space),
            at: xyz(p.position),
        });
    let point = crate::routing3d::point_objects(doc, item, c)
        .into_iter()
        .find(|p| p.text(crate::part_data::POINT_DESIGNATION_KEY) == designation);
    let mut extra = BTreeMap::new();
    if let Some(p) = point {
        extra = extra_of(
            &p,
            &[
                (
                    "Stripping length",
                    crate::termination3d::POINT_STRIPPING_KEY,
                    0,
                ),
                (
                    "Wire termination",
                    crate::wiring3d::POINT_TERMINATION_KEY,
                    0,
                ),
            ],
        );
        let torque = |key| property_text(&p, key, 0);
        let (lo, hi) = (
            torque("cpp_point.min_tightening_torque"),
            torque("cpp_point.max_tightening_torque"),
        );
        let text = match (lo.is_empty(), hi.is_empty()) {
            (false, false) if lo != hi => format!("{lo} - {hi}"),
            (true, _) => hi,
            _ => lo,
        };
        if !text.is_empty() {
            extra.insert("Tightening torque".into(), text);
        }
    }
    Some(EndData { at, extra })
}

/// The identifier blocks of `o`: its own, an empty one taken from its surroundings (the page
/// or box it is in), so a workshop sees the whole tag wherever it stands.
fn blocks(doc: &Document, o: &Object, c: &Completion) -> Vec<(Block, String)> {
    let mut own = crate::device_tag::blocks_of(o);
    for (b, v) in crate::boxes::context(doc, o, c).blocks {
        match own.iter_mut().find(|(x, _)| *x == b) {
            Some((_, mine)) if mine.is_empty() => *mine = v,
            Some(_) => {}
            None => own.push((b, v)),
        }
    }
    own
}

/// The full device tag of `o`.
pub(crate) fn full_tag(doc: &Document, o: &Object, c: &Completion) -> String {
    crate::device_tag::full(&blocks(doc, o, c), &c.syntax)
}

/// The location designation of `o`: its own, else the one around it.
fn location(doc: &Document, o: &Object, c: &Completion) -> String {
    blocks(doc, o, c)
        .into_iter()
        .find(|(b, _)| *b == Block::LocationDesignation)
        .map(|(_, v)| v)
        .unwrap_or_default()
}

/// The order data of project `doc` named `project`, its device tags complete with the
/// structure around them as `c` writes them (BLD-029): the mounting rails and wire ducts of
/// its layout spaces, its tagged devices with their first part, and its connections, each
/// open.
pub fn from_project(doc: &Document, c: &Completion, project: &str) -> OrderData {
    use crate::mechanics3d::{self as m3, LengthKind};
    use crate::placement3d as p3;
    let space_of = |o: &Object| {
        p3::layout_space_of(doc, o)
            .map(|s| space_name(doc, s))
            .unwrap_or_default()
    };
    let mut rails: Vec<Rail> = doc
        .iter()
        .filter(|o| p3::is_item(o))
        .filter_map(|o| {
            let kind = match m3::length_kind(o)? {
                LengthKind::WireDuct => RailKind::Duct,
                _ => RailKind::Rail,
            };
            let length = match o.get(m3::LENGTH_KEY) {
                Some(crate::value::Value::Dec(l)) => *l,
                Some(crate::value::Value::Int(l)) => *l as f64,
                _ => 0.0,
            };
            Some(Rail {
                designation: crate::devices3d::label(doc, o),
                kind,
                length,
                enclosure: space_of(o),
                state: WorkState::Open,
                extra: p3::part_of(doc, o)
                    .map(|p| {
                        let mut e = extra_of(p, PART_PROPERTIES);
                        e.insert(
                            "Part number".into(),
                            crate::parts::Part(p).number().to_string(),
                        );
                        // What the lists call a rail's designation names it in the layout.
                        if let Some(d) = e.remove("Designation") {
                            e.insert("Description".into(), d);
                        }
                        e
                    })
                    .unwrap_or_default(),
            })
        })
        .collect();
    rails.sort_by(|a, b| (&a.enclosure, &a.designation).cmp(&(&b.enclosure, &b.designation)));
    // Where a device is placed in 3D: an item of the same device tag, in its layout space,
    // on the rail it hangs below, else on the door or mounting panel.
    let rail_of = |o: &Object| -> String {
        let mut at = o.parent;
        let mut depth = 0;
        let mut carrier = String::new();
        while let Some(p) = at.and_then(|id| doc.get(id)).filter(|_| depth < 64) {
            if p3::is_item(p) && m3::length_kind(p).is_some() {
                return crate::devices3d::label(doc, p);
            }
            let door = p.text(crate::function::DEFINITION_KEY) == m3::DOOR_DEFINITION;
            if carrier.is_empty() && (door || m3::panel_size(p).is_some()) {
                carrier = crate::devices3d::label(doc, p);
            }
            at = p.parent;
            depth += 1;
        }
        carrier
    };
    let placed: BTreeMap<String, (String, String)> = doc
        .iter()
        .filter(|o| p3::is_item(o))
        .filter(|o| m3::length_kind(o).is_none())
        .filter(|o| !o.text(Block::Device.key()).is_empty())
        .map(|o| {
            (
                o.text(Block::Device.key()).to_string(),
                (space_of(o), rail_of(o)),
            )
        })
        .collect();
    let part_of = |f: &Object| {
        crate::part_reference::references(doc, f.id)
            .first()
            .map(|r| r.text(crate::part_reference::NUMBER_KEY).to_string())
            .unwrap_or_default()
    };
    let page_of = |o: &Object| {
        crate::find::page_of(doc, o)
            .map(|id| id.to_string())
            .unwrap_or_default()
    };
    let mut components: Vec<Component> = Vec::new();
    for d in crate::function::devices(doc, c) {
        let Some(main) = d.main.and_then(|id| doc.get(id)) else {
            continue;
        };
        if main.text(Block::Device.key()).is_empty() {
            continue;
        }
        let device_tag = full_tag(doc, main, c);
        let (mounting_site, rail) = placed
            .get(main.text(Block::Device.key()))
            .cloned()
            .unwrap_or_default();
        // A main function without a place on a page is known by the device's others.
        let functions = d.functions.iter().filter_map(|id| doc.get(*id));
        let drawn = std::iter::once(main)
            .chain(functions)
            .map(page_of)
            .find(|p| !p.is_empty())
            .unwrap_or_default();
        let component = |tag: String, f: &Object, strip: String| {
            let part = part_of(f);
            let stored = crate::part_reference::stored_by_number(doc, &part);
            Component {
                device_tag: tag,
                description: stored
                    .map(|p| property_text(p, "part.part_designation_n", 1))
                    .unwrap_or_default(),
                enclosure: location(doc, main, c),
                mounting_site: mounting_site.clone(),
                rail: rail.clone(),
                strip,
                gtin: stored
                    .map(|p| property_text(p, "part.barcode_number", 0))
                    .unwrap_or_default(),
                page: Some(page_of(f))
                    .filter(|p| !p.is_empty())
                    .unwrap_or_else(|| drawn.clone()),
                state: WorkState::Open,
                extra: stored
                    .map(|p| extra_of(p, PART_PROPERTIES))
                    .unwrap_or_default(),
                part,
            }
        };
        // A terminal strip is worked terminal by terminal (BLD-036).
        let mut terminals: Vec<&Object> = d
            .functions
            .iter()
            .filter_map(|id| doc.get(*id))
            .filter(|f| crate::terminal::is_terminal(f))
            .filter(|f| !crate::terminal::designation(f).is_empty())
            .collect();
        if terminals.is_empty() {
            components.push(component(device_tag, main, String::new()));
        } else {
            terminals.sort_by(|a, b| {
                crate::config_formula::natural_cmp(
                    crate::terminal::designation(a),
                    crate::terminal::designation(b),
                )
            });
            terminals.dedup_by(|a, b| {
                crate::terminal::designation(a) == crate::terminal::designation(b)
            });
            for t in terminals {
                let tag = format!("{device_tag}:{}", crate::terminal::designation(t));
                components.push(component(tag, t, device_tag.clone()));
            }
        }
    }
    components.sort_by(|a, b| crate::config_formula::natural_cmp(&a.device_tag, &b.device_tag));
    let end = |e: Option<crate::connection::End>| {
        e.and_then(|e| {
            let f = doc.get(e.function)?;
            let dt = full_tag(doc, f, c);
            Some(crate::connection::end_name(&dt, f, e.point))
        })
        .unwrap_or_default()
    };
    let cable_of: BTreeMap<crate::object::ObjectId, String> = crate::cable::cables(doc, c)
        .into_iter()
        .flat_map(|k| {
            let dt = k.dt.clone();
            k.connections.into_iter().map(move |id| (id, dt.clone()))
        })
        .collect();
    let enclosure_of = |e: Option<crate::connection::End>| {
        e.and_then(|e| doc.get(e.function))
            .map(|f| location(doc, f, c))
            .unwrap_or_default()
    };
    let routes: BTreeMap<String, &Object> = doc
        .of_class(crate::routing::CLASS)
        .filter(|r| crate::route3d::is_routed(r))
        .map(|r| (r.text(crate::routing::ROUTED_KEY).to_string(), r))
        .collect();
    let cable_data: BTreeMap<String, BTreeMap<String, String>> = crate::cable::cables(doc, c)
        .into_iter()
        .map(|k| {
            let f = k.functions.first().and_then(|id| doc.get(*id));
            let e = f
                .map(|f| {
                    extra_of(
                        f,
                        &[
                            ("Cable type", crate::cable::TYPE_KEY, 0),
                            ("Cable length", crate::cable::LENGTH_KEY, 0),
                        ],
                    )
                })
                .unwrap_or_default();
            (k.dt, e)
        })
        .collect();
    let mut connections: Vec<Wire> = crate::connection::connections(doc)
        .filter(|w| !crate::cable::externally_shielded(doc, w.0))
        .map(|w| {
            let cable = cable_of.get(&w.0.id).cloned().unwrap_or_default();
            let definition = w.0.text(crate::connection::DEFINITION_KEY);
            let kind = if !cable.is_empty() {
                ConnectionKind::Cable
            } else if definition.contains("jumper") {
                ConnectionKind::WireJumper
            } else if definition.contains("fluid") || definition.contains("tube") {
                ConnectionKind::Tube
            } else {
                ConnectionKind::Wire
            };
            let route = routes.get(&w.0.id.to_string()).copied();
            let mut extra = extra_of(
                w.0,
                &[
                    ("Bundle", crate::wirefab::BUNDLE_KEY, 0),
                    (
                        "Type number",
                        crate::connection_data::TYPE_DESIGNATION_KEY,
                        0,
                    ),
                    ("Length", crate::connection_data::LENGTH_FULL_KEY, 0),
                    (
                        "Wire termination source",
                        crate::wiring3d::SOURCE_TERMINATION_KEY,
                        0,
                    ),
                    (
                        "Wire termination target",
                        crate::wiring3d::TARGET_TERMINATION_KEY,
                        0,
                    ),
                ],
            );
            if let Some(p) = crate::wiring3d::wire_part(doc, w.0) {
                extra.extend(extra_of(
                    p,
                    &[
                        ("Type number", "part.type_number", 0),
                        ("Material", "part.material", 0),
                    ],
                ));
            }
            if let Some(e) = cable_data.get(&cable) {
                extra.extend(e.clone());
            }
            let potential = crate::potential::potential_type(w.0);
            if potential != crate::point_logic::Potential::Undefined {
                extra.insert("Potential type".into(), format!("{potential:?}"));
            }
            if let Some(r) = route {
                if let Some(crate::value::Value::Dec(l)) = r.get(crate::routing::LENGTH_KEY) {
                    extra.insert("Length".into(), format!("{l:.0}"));
                }
                for (name, key) in [
                    ("Wiring direction source", crate::route3d::DIRECTION_KEY),
                    (
                        "Wiring direction target",
                        crate::route3d::DIRECTION_TARGET_KEY,
                    ),
                ] {
                    let d = r.text(key);
                    if !d.is_empty() {
                        extra.insert(name.into(), d.to_string());
                    }
                }
            }
            let ends = [("source", w.source()), ("target", w.target())].map(|(side, e)| {
                let d = end_data(doc, e?, c)?;
                for (k, v) in d.extra {
                    // What the connection itself says goes before its point's pattern.
                    extra.entry(format!("{k} {side}")).or_insert(v);
                }
                d.at
            });
            Wire {
                route: route.and_then(|r| {
                    let space = r.text(crate::route3d::SPACE_KEY).parse().ok()?;
                    Some(Route3d {
                        space: space_name(doc, crate::object::ObjectId(space)),
                        points: crate::route3d::route_points(r)
                            .into_iter()
                            .map(xyz)
                            .collect(),
                        diameter: crate::route3d::wire_diameter(doc, w.0).unwrap_or(0.0),
                    })
                }),
                ends,
                page: w
                    .source()
                    .and_then(|e| doc.get(e.function))
                    .map(page_of)
                    .unwrap_or_default(),
                designation: w
                    .0
                    .text(crate::connection_data::DESIGNATION_KEY)
                    .to_string(),
                from: end(w.source()),
                to: end(w.target()),
                color: w.0.text(crate::connection_data::COLOR_KEY).to_string(),
                cross_section: crate::connection_data::cross_section_text(w.0),
                kind,
                cable,
                potential: w.0.text(crate::potential::NAME_KEY).to_string(),
                from_enclosure: enclosure_of(w.source()),
                to_enclosure: enclosure_of(w.target()),
                source_done: false,
                target_done: false,
                holder: String::new(),
                state: WorkState::Open,
                extra,
            }
        })
        .collect();
    connections.sort_by(|a, b| (&a.from, &a.to).cmp(&(&b.from, &b.to)));
    let used: std::collections::BTreeSet<&str> = components
        .iter()
        .map(|x| x.page.as_str())
        .chain(connections.iter().map(|x| x.page.as_str()))
        .collect();
    let pages = doc
        .of_class(crate::props::class::PAGE)
        .filter(|p| used.contains(p.id.to_string().as_str()))
        .map(|p| OrderPage {
            id: p.id.to_string(),
            name: crate::page::PageRef(p).name().to_string(),
            picture: String::new(),
        })
        .collect();
    let mut data = OrderData {
        project: project.to_string(),
        pages,
        rails,
        components,
        connections,
        columns: Vec::new(),
        layout: Vec::new(),
        holes: Vec::new(),
    };
    let (layout, items) = layout_of(doc, c, &data);
    data.layout = layout;
    data.holes = holes_of(doc, &items);
    data
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Change;
    use crate::route3d::{Options, tests::P};
    use crate::value::Value;

    /// Two placed relays wired through a duct.
    fn cabinet() -> (P, crate::object::ObjectId) {
        let mut p = P::new();
        p.duct((0.0, 500.0), (1000.0, 500.0));
        let a = p.device("K1", (100.0, 300.0));
        let b = p.device("K2", (700.0, 300.0));
        let (_, point) = p.with_pattern(a);
        for f in [a, b] {
            p.s.commit_system(
                "main",
                vec![Change::set(f, crate::function::MAIN_KEY, Value::Bool(true))],
            )
            .unwrap();
        }
        let part = crate::part_reference::stored_by_number(&p.s.doc, "RELAY")
            .unwrap()
            .id;
        p.s.commit_system(
            "data",
            vec![
                Change::set(
                    part,
                    "part.barcode_number",
                    Value::Text("4012345678901".into()),
                ),
                Change::set(
                    part,
                    "part.manufacturer_name",
                    Value::Text("Example".into()),
                ),
                Change::set(point, "cpp_point.min_tightening_torque", Value::Dec(0.8)),
                Change::set(point, "cpp_point.max_tightening_torque", Value::Dec(1.2)),
            ],
        )
        .unwrap();
        let k = p.wire(a, b, "BK");
        (p, k)
    }

    #[test]
    fn an_order_carries_what_the_workshop_needs_to_find_and_wire() {
        // BLD-037, BLD-042: the route, the connection points and what the pattern says.
        let (mut p, k) = cabinet();
        let bare = from_project(&p.s.doc, &Completion::default(), "P");
        assert!(bare.connections[0].route.is_none(), "not routed yet");
        p.route(None, &Options::default());
        let d = from_project(&p.s.doc, &Completion::default(), "P");
        let w = &d.connections[0];
        let route = w.route.as_ref().unwrap();
        assert_eq!(route.space, d.layout[0].space);
        assert!(route.points.len() > 2, "through the duct");
        let ends = [w.ends[0].as_ref(), w.ends[1].as_ref()];
        let near = |a: [f64; 3], b: [f64; 3]| (0..3).all(|i| (a[i] - b[i]).abs() < 0.01);
        let first = ends[0].unwrap().at;
        assert!(near(route.points[0], first), "it starts at its point");
        assert_eq!(w.extra["Tightening torque source"], "0.8 - 1.2");
        assert_eq!(w.extra["Length"], format!("{:.0}", p.length(k)));
        let k1 = d
            .components
            .iter()
            .find(|c| c.device_tag.ends_with("K1"))
            .unwrap();
        assert_eq!(k1.gtin, "4012345678901", "BLD-036: found by its GTIN");
        assert_eq!(k1.extra["Manufacturer"], "Example");
        // Each device is drawn with its own model, sent once however often it is placed.
        assert!(d.layout.iter().all(|b| b.model.is_some()));
        assert!(!d.models().is_empty() && d.models().len() <= d.layout.len());
        assert_eq!(
            serde_json::from_str::<OrderData>(&serde_json::to_string(&d).unwrap()).unwrap(),
            d
        );
    }

    #[test]
    fn a_rails_drilling_pattern_goes_with_the_order() {
        // BLD-035: show drilling patterns.
        let (p, surface, item, _) = crate::drilling::tests::panel_with_device();
        let d = from_project(&p.doc, &Completion::default(), "P");
        assert_eq!(
            d.holes.len(),
            crate::drilling::surface_holes(&p.doc, p.doc.get(surface).unwrap()).len()
        );
        assert!(d.holes.iter().all(|h| h.diameter > 0.0));
        let _ = item;
    }
}
