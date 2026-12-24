//! Bundling routed wires (T8.19, ADR-0135; spec RTE-031, RTE-032): bundling schemes, each a
//! filter, sorting criteria and new-bundle criteria, run top to bottom over routed
//! connections, numbering their bundles with the general settings' limits.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::command::Change;
use crate::connection::{self, ConnectionRef, End};
use crate::device_tag::Completion;
use crate::filter::Filter;
use crate::function::Function;
use crate::object::{Document, Object, ObjectId};
use crate::potential::Nets;
use crate::value::{DisplayFormat, Value};

/// The connection's bundle and bundle group (PRPB-009).
pub const BUNDLE_KEY: &str = crate::wirefab::BUNDLE_KEY;
pub const GROUP_KEY: &str = "bundle_group";

/// Which object a criterion reads (RTE-032: the source, target and connection sections).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Side {
    Connection,
    Source,
    Target,
}

/// A sorting or new-bundle criterion (RTE-032): a property of the side's object, or one of
/// the special keys: `dt` (the end's DT), `point` (its connection point designation), `net`
/// (the connection's net), `x`, `y`, `z` (where the end's point lies on its device, as its
/// connection point pattern says: the same for the same layer of points), `description` (its
/// connection point description), `surface` (what it stands on), `part` (the first main part)
/// and [`GROUPING_KEY`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Criterion {
    pub side: Side,
    pub key: String,
}

/// The grouping sign for item designation (RTE-032): the enclosures and mounting panels of
/// the ends, by layout space, enclosures first; the wires of one in graphical order.
pub const GROUPING_KEY: &str = "grouping_sign";

impl Criterion {
    pub fn new(side: Side, key: &str) -> Self {
        Criterion {
            side,
            key: key.into(),
        }
    }
}

/// A bundling scheme (RTE-032).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Scheme {
    pub name: String,
    pub filter: Filter,
    pub sorting: Vec<Criterion>,
    pub new_bundle: Vec<Criterion>,
}

const CRITERIA_VALUE: &str = "criteria";

/// Criteria as the values of a sorting or new-bundle scheme (ADR-0005): one JSON text.
pub fn criteria_values(criteria: &[Criterion]) -> BTreeMap<String, Value> {
    let text = serde_json::to_string(criteria).unwrap_or_default();
    BTreeMap::from([(CRITERIA_VALUE.to_string(), Value::Text(text))])
}

/// The criteria of such a scheme; none where it holds none.
pub fn criteria_of(values: &BTreeMap<String, Value>) -> Vec<Criterion> {
    match values.get(CRITERIA_VALUE) {
        Some(Value::Text(t)) => serde_json::from_str(t).unwrap_or_default(),
        _ => Vec::new(),
    }
}

/// The general settings (RTE-031), not part of a scheme.
#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    pub start: u32,
    pub increment: u32,
    /// Most wires per bundle; none: unlimited.
    pub max_wires: Option<usize>,
    /// Most total conductor cross-section per bundle, mm²; none: unlimited.
    pub max_cross_section: Option<f64>,
    /// Bundle daisy chains with priority …
    pub chains_first: bool,
    /// … beginning at this number of wires (0: no limit).
    pub chains_from: usize,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            start: 1,
            increment: 1,
            max_wires: None,
            max_cross_section: None,
            chains_first: false,
            chains_from: 0,
        }
    }
}

/// One preview row (RTE-031).
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub connection: ObjectId,
    pub source: String,
    pub target: String,
    /// The bundle it has.
    pub existing: String,
    /// The bundle it gets; editable before OK.
    pub new: String,
    /// The scheme that numbered it.
    pub group: String,
}

/// The routed connections: those with a 3D routing connection.
pub fn routed(doc: &Document) -> Vec<ObjectId> {
    let ids: BTreeSet<ObjectId> = doc
        .of_class(crate::routing::CLASS)
        .filter(|r| crate::route3d::is_routed(r))
        .filter_map(|r| {
            r.text(crate::routing::ROUTED_KEY)
                .parse()
                .ok()
                .map(ObjectId)
        })
        .collect();
    connection::connections(doc)
        .map(|k| k.0.id)
        .filter(|id| ids.contains(id))
        .collect()
}

fn text(v: Option<&Value>, fmt: &DisplayFormat) -> String {
    v.map(|v| v.display(fmt)).unwrap_or_default()
}

/// The value of criterion `cr` for connection `k`.
fn value(
    doc: &Document,
    k: &ConnectionRef<'_>,
    cr: &Criterion,
    net: &mut Nets,
    fmt: &DisplayFormat,
    c: &Completion,
) -> String {
    let end = match cr.side {
        Side::Connection => {
            return match cr.key.as_str() {
                "net" => k
                    .source()
                    .map(|s| {
                        let r = net.find(s);
                        format!("{}:{}", r.function, r.point)
                    })
                    .unwrap_or_default(),
                GROUPING_KEY => [k.target(), k.source()]
                    .into_iter()
                    .flatten()
                    .filter_map(|e| container(doc, e, c))
                    .collect::<Vec<_>>()
                    .join("\u{2}"),
                "part" => part(doc, k.0.id),
                key => text(k.0.get(key), fmt),
            };
        }
        Side::Source => k.source(),
        Side::Target => k.target(),
    };
    let Some(e) = end else {
        return String::new();
    };
    let Some(f) = doc.get(e.function) else {
        return String::new();
    };
    match cr.key.as_str() {
        "dt" => crate::device_tag::shown(doc, f, c),
        "point" => crate::routing::designation(f, e.point),
        "description" => text(
            f.props
                .get(crate::function::POINT_DESCRIPTION, e.point as u16),
            fmt,
        ),
        "part" => {
            let main = crate::panel_layout::main_function_of(doc, c, f.id);
            part(doc, main.unwrap_or(f.id))
        }
        "surface" => crate::route3d::placement_of(doc, e.function, c)
            .and_then(|(item, _)| crate::arrange3d::carrier(doc, item))
            .map_or(String::new(), |s| s.id.to_string()),
        axis @ ("x" | "y" | "z") => crate::route3d::placement_of(doc, e.function, c)
            .map(|(item, _)| {
                let designation = crate::routing::designation(f, e.point);
                let p = crate::route3d::end_point(doc, item, &designation, c).position;
                let p = crate::placement3d::world(doc, item).inverse().apply(p);
                sortable(match axis {
                    "x" => p.x,
                    "y" => p.y,
                    _ => p.z,
                })
            })
            .unwrap_or_default(),
        key => text(f.get(key), fmt),
    }
}

/// The number of the first main part of object `id`.
fn part(doc: &Document, id: ObjectId) -> String {
    let rows = crate::part_reference::rows(doc, id);
    rows.first().map_or(String::new(), |r| r.number.clone())
}

/// Millimetres `v` as a text that sorts as the number does, whatever its sign.
fn sortable(v: f64) -> String {
    // Rounding: the same layer of points is not split by the arithmetic.
    format!("{:012.3}", (v * 100.0).round() / 100.0 + 1e6)
}

/// The enclosure, or the mounting panel standing for itself, that end `e` is in: a text
/// that sorts by layout space, enclosures first.
fn container(doc: &Document, e: End, c: &Completion) -> Option<String> {
    let (item, space) = crate::route3d::placement_of(doc, e.function, c)?;
    let mut top = item;
    while let Some(up) = top
        .parent
        .and_then(|p| doc.get(p))
        .filter(|p| p.id != space)
    {
        top = up;
    }
    let definition = Function(top).definition_key();
    let rank = u8::from(!definition.contains("enclosure"));
    let space = doc.get(space).map(crate::layout_space::label)?;
    let name = crate::device_tag::shown(doc, top, c);
    Some(["", &space, &rank.to_string(), &name, &top.id.to_string()].join("\u{1}"))
}

/// Where the ends of `k` come in the order they are read on their mounting surfaces, from
/// the top and from the left: the first one, then the last one.
fn graphical(doc: &Document, k: &ConnectionRef<'_>, c: &Completion) -> String {
    let place = |e: End| {
        let f = doc.get(e.function)?;
        let (item, _) = crate::route3d::placement_of(doc, e.function, c)?;
        let designation = crate::routing::designation(f, e.point);
        let p = crate::route3d::end_point(doc, item, &designation, c).position;
        let surface = crate::arrange3d::carrier(doc, item)?;
        let on = crate::logic3d::world(doc, surface).inverse().apply(p);
        Some(format!(
            "{}{}{}",
            surface.id,
            sortable(-on.y),
            sortable(on.x)
        ))
    };
    let ends = [k.source(), k.target()].into_iter().flatten();
    let mut places: Vec<String> = ends.filter_map(place).collect();
    places.sort();
    places.join("\u{1}")
}

fn end_text(doc: &Document, e: Option<End>, c: &Completion) -> String {
    e.and_then(|e| {
        let f = doc.get(e.function)?;
        Some(format!(
            "{}:{}",
            crate::device_tag::shown(doc, f, c),
            crate::routing::designation(f, e.point)
        ))
    })
    .unwrap_or_default()
}

fn cross_section(o: &Object) -> f64 {
    o.text(crate::connection_data::CROSS_SECTION_KEY)
        .replace(',', ".")
        .trim()
        .parse()
        .unwrap_or(0.0)
}

/// A connection a scheme takes, with what orders and splits it.
struct Candidate<'a> {
    /// Its net, when daisy chains are bundled with priority and it qualifies.
    chain: Option<End>,
    sorting: Vec<String>,
    new_bundle: Vec<String>,
    /// Where it comes among those of the same sorting values, if they are in graphical order.
    order: String,
    source: String,
    target: String,
    o: &'a Object,
}

/// Bundle (RTE-031): connections `ids` numbered by `schemes` in order with `settings`.
/// Numbers carried by connections outside `ids` are skipped.
pub fn bundle(
    doc: &Document,
    ids: &[ObjectId],
    schemes: &[Scheme],
    settings: &Settings,
    fmt: &DisplayFormat,
    c: &Completion,
) -> Vec<Row> {
    let mut used: BTreeSet<u64> = connection::connections(doc)
        .filter(|k| !ids.contains(&k.0.id))
        .filter_map(|k| k.0.text(BUNDLE_KEY).trim().parse().ok())
        .collect();
    let step = u64::from(settings.increment.max(1));
    let mut next = u64::from(settings.start);
    let mut take = |used: &mut BTreeSet<u64>| {
        while used.contains(&next) {
            next += step;
        }
        used.insert(next);
        next
    };
    // The nets of the connections, for the `net` key and the daisy chain priority.
    let mut net = Nets::new();
    for k in connection::connections(doc) {
        if let (Some(s), Some(t)) = (k.source(), k.target()) {
            net.union(s, t);
        }
    }
    let mut per_net: BTreeMap<End, usize> = BTreeMap::new();
    for id in ids {
        if let Some(s) = doc.get(*id).and_then(|o| ConnectionRef(o).source()) {
            *per_net.entry(net.find(s)).or_default() += 1;
        }
    }
    let mut done: BTreeSet<ObjectId> = BTreeSet::new();
    let mut out = Vec::new();
    for scheme in schemes {
        // (priority net, sorting values, new-bundle values, source, target, connection)
        let mut rows: Vec<Candidate<'_>> = Vec::new();
        for id in ids {
            let Some(o) = doc.get(*id) else { continue };
            if done.contains(id) || !scheme.filter.matches(o, fmt) {
                continue;
            }
            let k = ConnectionRef(o);
            let root = k.source().map(|s| net.find(s));
            let chain = root.filter(|r| {
                let n = per_net.get(r).copied().unwrap_or(0);
                settings.chains_first && n > 1 && n >= settings.chains_from
            });
            let sorting = scheme
                .sorting
                .iter()
                .map(|cr| value(doc, &k, cr, &mut net, fmt, c))
                .collect();
            let new_bundle = scheme
                .new_bundle
                .iter()
                .map(|cr| value(doc, &k, cr, &mut net, fmt, c))
                .collect();
            let graphic = scheme.sorting.iter().any(|cr| cr.key == GROUPING_KEY);
            rows.push(Candidate {
                order: if graphic {
                    graphical(doc, &k, c)
                } else {
                    String::new()
                },
                chain,
                sorting,
                new_bundle,
                source: end_text(doc, k.source(), c),
                target: end_text(doc, k.target(), c),
                o,
            });
        }
        // Prioritised nets first, then by the sorting values.
        rows.sort_by(|a, b| {
            (
                a.chain.is_none(),
                &a.chain,
                &a.sorting,
                &a.order,
                &a.source,
                &a.target,
            )
                .cmp(&(
                    b.chain.is_none(),
                    &b.chain,
                    &b.sorting,
                    &b.order,
                    &b.source,
                    &b.target,
                ))
        });
        let mut current: Option<u64> = None;
        let mut count = 0usize;
        let mut section = 0.0;
        for (n, row) in rows.iter().enumerate() {
            let o = row.o;
            let x = cross_section(o);
            let changed = n == 0 || {
                let p = &rows[n - 1];
                p.chain != row.chain || p.sorting != row.sorting || p.new_bundle != row.new_bundle
            };
            let full = settings.max_wires.is_some_and(|m| count >= m)
                || settings
                    .max_cross_section
                    .is_some_and(|m| count > 0 && section + x > m + 1e-9);
            if changed || full || current.is_none() {
                current = Some(take(&mut used));
                count = 0;
                section = 0.0;
            }
            count += 1;
            section += x;
            done.insert(o.id);
            out.push(Row {
                connection: o.id,
                source: row.source.clone(),
                target: row.target.clone(),
                existing: o.text(BUNDLE_KEY).to_string(),
                new: current.map(|b| b.to_string()).unwrap_or_default(),
                group: scheme.name.clone(),
            });
        }
    }
    out
}

/// The changes writing the preview rows (RTE-031 OK): the bundle number and the scheme as
/// bundle group, on the connections themselves: the connection update derives neither, so
/// placed connections keep them too.
pub fn apply(doc: &Document, rows: &[Row]) -> Vec<Change> {
    let mut out = Vec::new();
    for r in rows {
        let Some(o) = doc.get(r.connection) else {
            continue;
        };
        for (k, v) in [(BUNDLE_KEY, &r.new), (GROUP_KEY, &r.group)] {
            if o.text(k) != v {
                out.push(Change::set(r.connection, k, Value::Text(v.clone())));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::filter::{Criterion as FilterCriterion, Operator, Row as FilterRow};
    use crate::phase_busbar::tests::unplaced;
    use crate::route3d::tests::P;
    use crate::value::Lang;

    fn fmt() -> DisplayFormat {
        DisplayFormat::new(Lang::new("en"), Lang::new("en"))
    }

    /// Routed unplaced wires from the devices `from` to a common target, coloured `colors`.
    fn routed_wires(p: &mut P, from: &[(&str, f64)], colors: &[&str]) -> Vec<ObjectId> {
        p.duct((0.0, 500.0), (900.0, 500.0));
        let target = p.device("-X1", (800.0, 600.0));
        let sources: Vec<ObjectId> = from
            .iter()
            .map(|(dt, x)| p.device(dt, (*x, 600.0)))
            .collect();
        let mut out = Vec::new();
        for (n, color) in colors.iter().enumerate() {
            let k = p.wire(sources[n % sources.len()], target, color);
            unplaced(p, k);
            out.push(k);
        }
        p.route(None, &crate::route3d::Options::default());
        out
    }

    fn sizes(rows: &[Row]) -> Vec<(String, usize)> {
        let mut by: BTreeMap<String, usize> = BTreeMap::new();
        for r in rows {
            *by.entry(r.new.clone()).or_default() += 1;
        }
        by.into_iter().collect()
    }

    #[test]
    fn seven_equal_wires_with_three_per_bundle_give_three_three_and_one() {
        // RTE-031 AC.
        let mut p = P::new();
        let wires = routed_wires(&mut p, &[("-K1", 100.0)], &["BK"; 7]);
        assert_eq!(routed(&p.s.doc).len(), 7);
        let settings = Settings {
            max_wires: Some(3),
            ..Settings::default()
        };
        let c = Completion::default();
        let scheme = Scheme {
            name: "All".into(),
            ..Scheme::default()
        };
        let rows = bundle(&p.s.doc, &wires, &[scheme], &settings, &fmt(), &c);
        assert_eq!(
            sizes(&rows),
            [("1".into(), 3), ("2".into(), 3), ("3".into(), 1)]
        );
        p.s.commit_system("bundle", apply(&p.s.doc, &rows)).unwrap();
        let o = p.s.doc.get(wires[0]).unwrap();
        assert_eq!(o.text(GROUP_KEY), "All");
        assert!(!o.text(BUNDLE_KEY).is_empty());
        assert!(apply(&p.s.doc, &rows).is_empty(), "nothing left to write");
        // Numbers used outside the run are skipped: wires 0 to 2 keep bundle 1, so the
        // rest take the first free number, 2.
        let rows = bundle(
            &p.s.doc,
            &wires[3..],
            &[Scheme::default()],
            &Settings::default(),
            &fmt(),
            &c,
        );
        assert!(rows.iter().all(|r| r.new == "2"), "{rows:?}");
        // Cross-section limit: 2.5 mm² each, at most 5 mm².
        let ch: Vec<Change> = wires
            .iter()
            .map(|k| {
                Change::set(
                    *k,
                    crate::connection_data::CROSS_SECTION_KEY,
                    Value::Text("2.5".into()),
                )
            })
            .collect();
        p.s.commit_system("x", ch).unwrap();
        let limited = Settings {
            max_cross_section: Some(5.0),
            ..Settings::default()
        };
        let rows = bundle(&p.s.doc, &wires, &[Scheme::default()], &limited, &fmt(), &c);
        assert_eq!(
            sizes(&rows).iter().map(|(_, n)| *n).collect::<Vec<_>>(),
            [2, 2, 2, 1]
        );
    }

    #[test]
    fn sorting_by_dt_source_separates_k1_and_k2() {
        // RTE-032 AC.
        let mut p = P::new();
        let wires = routed_wires(
            &mut p,
            &[("-K1", 100.0), ("-K2", 300.0)],
            &["BK", "BK", "BK", "BK"],
        );
        let scheme = Scheme {
            name: "By source".into(),
            sorting: vec![Criterion::new(Side::Source, "dt")],
            ..Scheme::default()
        };
        let c = Completion::default();
        let rows = bundle(
            &p.s.doc,
            &wires,
            &[scheme],
            &Settings::default(),
            &fmt(),
            &c,
        );
        let bundle_of = |k: ObjectId| rows.iter().find(|r| r.connection == k).unwrap().new.clone();
        assert_eq!(bundle_of(wires[0]), bundle_of(wires[2]), "both from K1");
        assert_ne!(bundle_of(wires[0]), bundle_of(wires[1]), "K1 and K2");
        assert_eq!(sizes(&rows).len(), 2);
    }

    #[test]
    fn schemes_run_in_order_and_do_not_renumber() {
        // RTE-031: red first, then the rest; a new bundle when the colour changes.
        let mut p = P::new();
        let wires = routed_wires(&mut p, &[("-K1", 100.0)], &["RD", "BK", "RD", "BU"]);
        let red = Scheme {
            name: "Red".into(),
            filter: Filter {
                rows: vec![FilterRow::Criterion(FilterCriterion::new(
                    crate::connection_data::COLOR_KEY,
                    Operator::Equal,
                    "RD",
                ))],
            },
            ..Scheme::default()
        };
        let rest = Scheme {
            name: "Rest".into(),
            new_bundle: vec![Criterion::new(
                Side::Connection,
                crate::connection_data::COLOR_KEY,
            )],
            ..Scheme::default()
        };
        let settings = Settings {
            start: 10,
            increment: 5,
            ..Settings::default()
        };
        let c = Completion::default();
        let rows = bundle(&p.s.doc, &wires, &[red, rest], &settings, &fmt(), &c);
        let row = |k: ObjectId| rows.iter().find(|r| r.connection == k).unwrap();
        assert_eq!(row(wires[0]).new, "10");
        assert_eq!(row(wires[2]).new, "10");
        assert_eq!(row(wires[0]).group, "Red");
        assert_eq!(row(wires[1]).group, "Rest");
        let rest_numbers: BTreeSet<&str> = [wires[1], wires[3]]
            .iter()
            .map(|k| row(*k).new.as_str())
            .collect();
        assert_eq!(rest_numbers, BTreeSet::from(["15", "20"]));
        // Criteria survive being stored in a scheme.
        let sorting = vec![Criterion::new(Side::Target, "z")];
        assert_eq!(criteria_of(&criteria_values(&sorting)), sorting);
    }

    #[test]
    fn daisy_chains_are_bundled_first() {
        // RTE-031: with priority, a net of two connections before the single wires.
        let mut p = P::new();
        p.duct((0.0, 500.0), (900.0, 500.0));
        let a = p.device("-K1", (100.0, 600.0));
        let b = p.device("-K2", (300.0, 600.0));
        let x = p.device("-X1", (500.0, 600.0));
        let y = p.device("-Y1", (700.0, 600.0));
        let z = p.device("-Z1", (800.0, 600.0));
        let single = p.wire(y, z, "BK");
        let chain = [p.wire(a, b, "BK"), p.wire(b, x, "BK")];
        for k in [single, chain[0], chain[1]] {
            unplaced(&mut p, k);
        }
        p.route(None, &crate::route3d::Options::default());
        let settings = Settings {
            chains_first: true,
            ..Settings::default()
        };
        let c = Completion::default();
        let ids = [single, chain[0], chain[1]];
        let rows = bundle(&p.s.doc, &ids, &[Scheme::default()], &settings, &fmt(), &c);
        let row = |k: ObjectId| rows.iter().find(|r| r.connection == k).unwrap();
        assert_eq!(row(chain[0]).new, "1");
        assert_eq!(row(chain[1]).new, "1");
        assert_eq!(row(single).new, "2");
        // From 3 wires on, the chain of 2 is not prioritised: one bundle for all.
        let from3 = Settings {
            chains_from: 3,
            ..settings
        };
        let rows = bundle(&p.s.doc, &ids, &[Scheme::default()], &from3, &fmt(), &c);
        assert!(rows.iter().all(|r| r.new == "1"));
    }
}
