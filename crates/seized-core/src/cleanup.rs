//! Cleaning up a project (spec PRJ-044…046): correction runs on terminals, plugs,
//! connections and PLC data (PRJ-046),
//! by the rules a clean-up scheme ticks. As compression does, each rule works on the project
//! as the rules before it left it, and the changes make one step.

use std::collections::{BTreeMap, BTreeSet};

use crate::command::Change;
use crate::compress::{Context, Done, Rule};
use crate::function::{Function, Representation};
use crate::function_definitions::ReportRole;
use crate::object::{Document, Object, ObjectId};
use crate::plc;
use crate::plug::PinEnd;
use crate::symbol::POINT_DESIGNATION;
use crate::value::Value;

/// The group clean-up schemes are stored under (PRJ-044).
pub const SCHEME_GROUP: &str = "cleanup.schemes";
/// The project setting remembering the scheme last used.
pub const LAST_SCHEME_SETTING: &str = "project.cleanup.scheme";

/// The corrections the core carries out (PRJ-045), in the order they run.
pub const RULES: &[Rule] = &[
    Rule {
        key: "terminals.swap_targets",
        group: "Terminals",
        label: "Swap number of targets at defective terminals",
    },
    Rule {
        key: "terminals.missing_strip_definitions",
        group: "Terminals",
        label: "Add missing terminal strip definitions",
    },
    Rule {
        key: "terminals.allow_same_designations",
        group: "Terminals",
        label: "Allow identical designations",
    },
    Rule {
        key: "plugs.missing_definitions",
        group: "Plugs",
        label: "Add missing plug definitions",
    },
    Rule {
        key: "connections.symbols",
        group: "Connections",
        label: "Correct connection symbols outside a defined network",
    },
    Rule {
        key: "plc.designations",
        group: "PLC",
        label: "Write back connection point designations",
    },
    Rule {
        key: "plc.pin_designations",
        group: "PLC",
        label: "Write back connection point designations and transfer to connected pins / terminals",
    },
    Rule {
        key: "plc.data_types",
        group: "PLC",
        label: "Set data types",
    },
    Rule {
        key: "plc.interface_names",
        group: "PLC",
        label: "Synchronize bus interface names",
    },
    Rule {
        key: "plc.network_names",
        group: "PLC",
        label: "Synchronize names of physical networks",
    },
    Rule {
        key: "plc.configuration_projects",
        group: "PLC",
        label: "Delete superfluous configuration project at bus ports",
    },
];

/// The shipped clean-up schemes: the default one ticks nothing.
pub fn default_schemes() -> crate::scheme::SchemeSet {
    crate::scheme::SchemeSet::new(SCHEME_GROUP, Default::default())
}

/// The changes cleaning up `doc` (under project root `root`) by the rules `ticked`, and what
/// each did.
pub fn clean_up(
    doc: &Document,
    root: ObjectId,
    ticked: &BTreeSet<String>,
    ctx: &Context<'_>,
) -> Result<(Vec<Change>, Vec<Done>), String> {
    let mut scratch = doc.clone();
    let mut all = Vec::new();
    let mut done = Vec::new();
    for r in RULES.iter().filter(|r| ticked.contains(r.key)) {
        let (changes, count) = run(r.key, &scratch, root, ctx)?;
        for c in &changes {
            crate::compress::apply_to(&mut scratch, c);
        }
        all.extend(changes);
        done.push(Done { rule: *r, count });
    }
    Ok((all, done))
}

/// A new unplaced function of definition `key` with the device tag of function `like`.
fn like(
    doc: &Document,
    root: ObjectId,
    key: &str,
    like: ObjectId,
    completion: &crate::device_tag::Completion,
) -> Result<Vec<Change>, String> {
    let o = doc.get(like).ok_or("a function is gone")?;
    let tag = crate::device_tag::blocks_of(o);
    crate::function::create(doc, root, key, &tag, completion).map(|(_, c)| c)
}

fn run(
    key: &str,
    doc: &Document,
    root: ObjectId,
    ctx: &Context<'_>,
) -> Result<(Vec<Change>, usize), String> {
    let completion = ctx.completion;
    let in_scope = |id: &ObjectId| doc.get(*id).is_some_and(|o| (ctx.scope)(doc, o));
    let mut out = Vec::new();
    let mut n = 0;
    match key {
        // PRJ-045: an unplaced definition for each strip with terminals but none.
        "terminals.missing_strip_definitions" => {
            let def = crate::function_definitions::library()
                .definitions
                .iter()
                .find(|d| d.report == ReportRole::TerminalStrip && !d.deprecated)
                .map(|d| d.key.clone())
                .ok_or("no terminal strip definition is known")?;
            for s in crate::terminal::strips(doc, completion) {
                if s.definition.is_none()
                    && let Some(first) = s.terminals.iter().find(|t| in_scope(t))
                {
                    out.extend(like(doc, root, &def, *first, completion)?);
                    n += 1;
                }
            }
        }
        // PRJ-045: terminals sharing a designation within their strip get the flag.
        "terminals.allow_same_designations" => {
            for s in crate::terminal::strips(doc, completion) {
                let mut by: BTreeMap<&str, Vec<ObjectId>> = BTreeMap::new();
                for t in s
                    .terminals
                    .iter()
                    .filter(|t| in_scope(t))
                    .filter_map(|t| doc.get(*t))
                {
                    let d = crate::terminal::designation(t);
                    if !d.is_empty() {
                        by.entry(d).or_default().push(t.id);
                    }
                }
                for id in by.into_values().filter(|v| v.len() > 1).flatten() {
                    let set = doc
                        .get(id)
                        .and_then(|o| o.get(crate::terminal::ALLOW_SAME_KEY))
                        == Some(&Value::Bool(true));
                    if !set {
                        out.push(Change::set(
                            id,
                            crate::terminal::ALLOW_SAME_KEY,
                            Value::Bool(true),
                        ));
                        n += 1;
                    }
                }
            }
        }
        // PRJ-045: plug definitions by the pins' genders, at most two a plug.
        "plugs.missing_definitions" => {
            for p in crate::plug::plugs(doc, completion) {
                let Some(first) = p.pins.iter().find(|t| in_scope(t)) else {
                    continue;
                };
                let genders: BTreeSet<PinEnd> = p
                    .pins
                    .iter()
                    .filter_map(|x| doc.get(*x))
                    .map(crate::plug::gender)
                    .collect();
                let ends: Vec<PinEnd> = if genders.contains(&PinEnd::Combined) {
                    vec![PinEnd::Combined]
                } else {
                    genders.into_iter().collect()
                };
                let mut have = p.definitions.len();
                for e in ends {
                    if have >= 2 || !crate::plug::can_generate(doc, &p, e) {
                        continue;
                    }
                    let Some(def) = crate::plug::plug_definition_of(e) else {
                        continue;
                    };
                    out.extend(like(doc, root, &def, *first, completion)?);
                    have += 1;
                    n += 1;
                }
            }
        }
        "terminals.swap_targets" => {
            for o in doc
                .of_class(crate::function::CLASS)
                .filter(|o| crate::terminal::is_terminal(o) && (ctx.scope)(doc, o))
            {
                let f = Function(o);
                if f.representation() != Representation::MultiLine {
                    continue;
                }
                let mut logic = f.logic();
                let [a, b, ..] = logic.as_mut_slice() else {
                    continue;
                };
                let actual = [1, 2].map(|k| crate::terminal::targets(doc, o.id, k));
                if a.targets != b.targets
                    && actual == [usize::from(b.targets), usize::from(a.targets)]
                {
                    std::mem::swap(&mut a.targets, &mut b.targets);
                    out.extend(crate::function::logic_changes(f, &logic));
                    n += 1;
                }
            }
        }
        "connections.symbols" => {
            out = crate::connection_symbol::specify_targets_outside_nets(doc, ctx.connections);
            out.retain(|c| in_scope(&c.target()));
            n = out.len();
        }
        "plc.designations" => (out, n) = write_back(doc, ctx, false)?,
        "plc.pin_designations" => (out, n) = write_back(doc, ctx, true)?,
        "plc.data_types" => {
            out = crate::plc_exchange::fill_data_types(doc, completion, ctx.determination);
            out.retain(|c| in_scope(&c.target()));
            n = out.len();
        }
        "plc.interface_names" => {
            out = interface_names(doc, completion);
            out.retain(|c| in_scope(&c.target()));
            n = out.len();
        }
        "plc.network_names" => {
            out = crate::plc_exchange::copy_network_names(doc, completion);
            out.retain(|c| in_scope(&c.target()));
            n = out.len();
        }
        "plc.configuration_projects" => {
            for o in doc
                .of_class(crate::function::CLASS)
                .filter(|o| (ctx.scope)(doc, o))
                .filter(|o| plc::kind(o).is_some_and(plc::Kind::is_bus_port))
            {
                let own = o.text(plc::CONFIGURATION_PROJECT_KEY);
                let card = plc::card(doc, o, completion)
                    .map_or("", |c| c.text(plc::CONFIGURATION_PROJECT_KEY));
                if !own.is_empty() && own == card {
                    out.push(Change::SetProp {
                        id: o.id,
                        key: plc::CONFIGURATION_PROJECT_KEY.into(),
                        slot: 0,
                        value: None,
                    });
                    n += 1;
                }
            }
        }
        _ => {}
    }
    Ok((out, n))
}

/// PRJ-046: the connection point designations of PLC connection points on overview pages
/// written to the schematic points with their address in the same CPU, where those are
/// connected to a terminal or pin; with `pins` on to these as well, when they lie in the PLC
/// box and share its device tag: the plug designation into their displayed device tag, the
/// connection point designation into their own designation.
fn write_back(
    doc: &Document,
    ctx: &Context<'_>,
    pins: bool,
) -> Result<(Vec<Change>, usize), String> {
    let c = ctx.completion;
    let placed_as = |r: Representation| {
        doc.of_class(crate::function::CLASS).filter(move |o| {
            plc::is_point(o)
                && Function(o).representation() == r
                && Function(o).is_placed(doc)
                && !o.text(plc::ADDRESS_KEY).trim().is_empty()
        })
    };
    let address = |o: &Object| {
        (
            plc::cpu(doc, o, c),
            o.text(plc::ADDRESS_KEY).trim().to_string(),
        )
    };
    let points = |o: &Object| -> BTreeMap<u16, String> {
        o.props
            .iter()
            .filter(|(k, _, _)| *k == POINT_DESIGNATION)
            .filter_map(|(_, slot, v)| Some((slot, v.as_text()?.to_string())))
            .filter(|(_, t)| !t.is_empty())
            .collect()
    };
    // An address given twice on overviews names no single point.
    let mut overview: BTreeMap<_, Option<&Object>> = BTreeMap::new();
    for o in placed_as(Representation::Overview).filter(|o| !points(o).is_empty()) {
        overview
            .entry(address(o))
            .and_modify(|e| *e = None)
            .or_insert(Some(o));
    }
    let mut out = Vec::new();
    let mut n = 0;
    for o in placed_as(Representation::MultiLine).filter(|o| (ctx.scope)(doc, o)) {
        let Some(Some(from)) = overview.get(&address(o)) else {
            continue;
        };
        let connected: Vec<(usize, &Object)> = crate::connection::connections(doc)
            .filter_map(|k| Some((k.source()?, k.target()?)))
            .filter_map(|(s, t)| match o.id {
                id if id == s.function => Some((s.point, doc.get(t.function)?)),
                id if id == t.function => Some((t.point, doc.get(s.function)?)),
                _ => None,
            })
            .filter(|(_, x)| crate::terminal::is_terminal(x) || crate::plug::is_pin(x))
            .collect();
        if connected.is_empty() {
            continue;
        }
        let before = out.len();
        let wanted = points(from);
        let own = points(o);
        for (slot, text) in wanted.iter().filter(|(s, t)| own.get(s) != Some(t)) {
            out.push(Change::SetProp {
                id: o.id,
                key: POINT_DESIGNATION.into(),
                slot: *slot,
                value: Some(Value::Text(text.clone())),
            });
        }
        if pins {
            let device = Function(o).device_key(c);
            let plug = plc::plug_designation(doc, from);
            for (point, pin) in &connected {
                let shares = !device.is_empty() && Function(pin).device_key(c) == device;
                if !shares || crate::boxes::device_box(doc, pin).is_none_or(|b| !plc::is_box(b)) {
                    continue;
                }
                let slot = u16::try_from(*point).unwrap_or(1);
                if let Some(text) = wanted.get(&slot)
                    && crate::terminal::designation(pin) != text
                {
                    out.push(Change::set(
                        pin.id,
                        crate::terminal::DESIGNATION_KEY,
                        Value::Text(text.clone()),
                    ));
                }
                if !plug.is_empty() {
                    let sign = c.syntax.sign(crate::identifier::Block::Device);
                    let blocks = crate::device_tag::from_displayed(
                        &format!("{sign}{plug}"),
                        &crate::boxes::context(doc, pin, c),
                        &c.syntax,
                        &c.dt,
                    )
                    .map_err(|e| e.to_string())?;
                    out.extend(
                        blocks
                            .into_iter()
                            .filter(|(b, v)| pin.text(b.key()) != v)
                            .map(|(b, v)| Change::set(pin.id, b.key(), Value::Text(v))),
                    );
                }
            }
        }
        n += usize::from(out.len() > before);
    }
    Ok((out, n))
}

/// PRJ-046: a bus port's interface name copied to its other representations without one.
/// Representations that already differ are left as they are.
fn interface_names(doc: &Document, c: &crate::device_tag::Completion) -> Vec<Change> {
    let mut ports: BTreeMap<(String, String, String), Vec<&Object>> = BTreeMap::new();
    for o in doc
        .of_class(crate::function::CLASS)
        .filter(|o| plc::kind(o).is_some_and(plc::Kind::is_bus_port))
    {
        let device = Function(o).device_key(c);
        let designation = o
            .props
            .get(POINT_DESIGNATION, 1)
            .and_then(Value::as_text)
            .unwrap_or("");
        let plug = plc::plug_designation(doc, o);
        // Without either designation nothing says which port of the device it is.
        if !device.is_empty() && !(plug.is_empty() && designation.is_empty()) {
            ports
                .entry((device, plug, designation.to_string()))
                .or_default()
                .push(o);
        }
    }
    let mut out = Vec::new();
    for v in ports.into_values() {
        let names: BTreeSet<&str> = v
            .iter()
            .map(|o| o.text(plc::INTERFACE_KEY))
            .filter(|t| !t.is_empty())
            .collect();
        let [name] = Vec::from_iter(names)[..] else {
            continue;
        };
        out.extend(
            v.iter()
                .filter(|o| o.text(plc::INTERFACE_KEY).is_empty())
                .map(|o| Change::set(o.id, plc::INTERFACE_KEY, Value::Text(name.into()))),
        );
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::net::tests as nt;
    use crate::page::PageType;
    use crate::plc::tests::{DI, P, PORT, c, cpu_box, t};
    use crate::symbol::VariantName;
    use seized_geom::pt;

    /// Runs `rule` on the session's document, commits it and returns its count.
    fn clean(s: &mut crate::command::Session, rule: &str) -> usize {
        let ctx = Context {
            completion: &c(),
            connections: &s.connections.clone(),
            translation_languages: &[],
            pages: &Default::default(),
            settings: &[],
            determination: &Default::default(),
            scope: &|_, _| true,
        };
        let root = s
            .doc
            .of_class(crate::props::class::PROJECT)
            .next()
            .unwrap()
            .id;
        let ticked = BTreeSet::from([rule.to_string()]);
        let (changes, done) = clean_up(&s.doc, root, &ticked, &ctx).unwrap();
        s.commit_system("clean up", changes).unwrap();
        done[0].count
    }

    fn definition(role: ReportRole, points: usize) -> String {
        crate::function_definitions::library()
            .definitions
            .iter()
            .find(|d| d.report == role && !d.deprecated && d.point_count() == Some(points))
            .unwrap()
            .key
            .clone()
    }

    fn connect(p: &mut P, a: (ObjectId, i64), b: (ObjectId, i64)) {
        use crate::connection as cn;
        let mut o = Object::new(cn::CLASS);
        o.parent = p.o(p.page).parent;
        for (k, v) in [
            (cn::SOURCE_FUNCTION_KEY, t(&a.0.to_string())),
            (cn::SOURCE_POINT_KEY, Value::Int(a.1)),
            (cn::TARGET_FUNCTION_KEY, t(&b.0.to_string())),
            (cn::TARGET_POINT_KEY, Value::Int(b.1)),
        ] {
            o.props.insert_raw(k, 0, v);
        }
        p.s.commit_system("connect", vec![Change::Insert(o)])
            .unwrap();
    }

    #[test]
    fn swapped_numbers_of_targets_are_swapped_back() {
        // PRJ-045: a terminal allowing 1 and 2 targets that has 2 and 1.
        let mut p = P::new(PageType::SchematicMultiLine);
        let key = definition(ReportRole::Terminal, 2);
        let x = p.add(&key, "X1", Some(pt(50.0, 50.0)), &[]);
        let others: Vec<ObjectId> = (0..3)
            .map(|k| p.add(&key, "X2", Some(pt(80.0 + f64::from(k) * 10.0, 50.0)), &[]))
            .collect();
        let f = Function(p.o(x));
        let mut logic = f.logic();
        (logic[0].targets, logic[1].targets) = (1, 2);
        let changes = crate::function::logic_changes(f, &logic);
        p.s.commit("logic", changes).unwrap();
        connect(&mut p, (x, 1), (others[0], 1));
        connect(&mut p, (x, 1), (others[1], 1));
        assert_eq!(clean(&mut p.s, "terminals.swap_targets"), 0, "2 and 0");
        connect(&mut p, (x, 2), (others[2], 1));
        assert_eq!(clean(&mut p.s, "terminals.swap_targets"), 1);
        let logic = Function(p.o(x)).logic();
        assert_eq!((logic[0].targets, logic[1].targets), (2, 1));
        assert_eq!(clean(&mut p.s, "terminals.swap_targets"), 0);
    }

    #[test]
    fn blank_data_types_are_filled_and_values_stay() {
        // PRJ-046 AC.
        let mut p = P::new(PageType::SchematicMultiLine);
        let address = |a: &str| (plc::ADDRESS_KEY, t(a));
        let blank = p.point(DI, "A1", pt(10.0, 10.0), "1", &[address("I0.0")]);
        let own = p.point(
            DI,
            "A1",
            pt(20.0, 10.0),
            "2",
            &[address("I0.1"), (plc::DATA_TYPE_KEY, t("BYTE"))],
        );
        assert_eq!(clean(&mut p.s, "plc.data_types"), 1);
        assert_eq!(p.o(blank).text(plc::DATA_TYPE_KEY), "BOOL");
        assert_eq!(p.o(own).text(plc::DATA_TYPE_KEY), "BYTE");
    }

    #[test]
    fn network_names_keep_to_their_configuration_project() {
        // PRJ-046: masters and slaves match by logical network and configuration project.
        let mut p = P::new(PageType::SchematicMultiLine);
        let mut port = |dt: &str, x: f64, project: &str, physical: &str, master: bool| {
            p.point(
                PORT,
                dt,
                pt(x, 10.0),
                "1",
                &[
                    (plc::LOGICAL_NETWORK_KEY, t("DP1")),
                    (plc::CONFIGURATION_PROJECT_KEY, t(project)),
                    (plc::PHYSICAL_NETWORK_KEY, t(physical)),
                    (plc::MASTER_KEY, Value::Bool(master)),
                ],
            )
        };
        port("A1", 10.0, "P", "PN1", true);
        let slave = port("A2", 20.0, "P", "old", false);
        let elsewhere = port("A3", 30.0, "Q", "own", false);
        assert_eq!(clean(&mut p.s, "plc.network_names"), 1);
        assert_eq!(p.o(slave).text(plc::PHYSICAL_NETWORK_KEY), "PN1");
        assert_eq!(p.o(elsewhere).text(plc::PHYSICAL_NETWORK_KEY), "own");
    }

    #[test]
    fn interface_names_spread_unless_they_differ() {
        let mut p = P::new(PageType::SchematicMultiLine);
        let mut port = |plug: &str, x: f64, name: &str, r: Representation| {
            p.point(
                PORT,
                "A1",
                pt(x, 10.0),
                "1",
                &[
                    (plc::PLUG_KEY, t(plug)),
                    (plc::INTERFACE_KEY, t(name)),
                    (crate::function::REPRESENTATION_KEY, Value::Int(r.code())),
                ],
            )
        };
        use Representation::{MultiLine, Overview, SingleLine};
        port("X1", 10.0, "Port 1", MultiLine);
        let blank = port("X1", 20.0, "", Overview);
        port("X2", 30.0, "Port 2", MultiLine);
        port("X2", 40.0, "Port B", Overview);
        let unclear = port("X2", 50.0, "", SingleLine);
        assert_eq!(clean(&mut p.s, "plc.interface_names"), 1);
        assert_eq!(p.o(blank).text(plc::INTERFACE_KEY), "Port 1");
        assert_eq!(p.o(unclear).text(plc::INTERFACE_KEY), "");
    }

    #[test]
    fn a_ports_configuration_project_goes_when_its_box_says_the_same() {
        let mut p = P::new(PageType::SchematicMultiLine);
        cpu_box(&mut p, "K1", "P", "S", "C");
        let mut port = |x: f64, project: &str| {
            p.point(
                PORT,
                "K1",
                pt(x, 10.0),
                "1",
                &[(plc::CONFIGURATION_PROJECT_KEY, t(project))],
            )
        };
        let (same, other) = (port(10.0, "P"), port(20.0, "Q"));
        assert_eq!(clean(&mut p.s, "plc.configuration_projects"), 1);
        assert!(p.o(same).get(plc::CONFIGURATION_PROJECT_KEY).is_none());
        assert_eq!(p.o(other).text(plc::CONFIGURATION_PROJECT_KEY), "Q");
    }

    #[test]
    fn overview_designations_are_written_back_to_connected_points() {
        // PRJ-046: matched by address; only points connected to a terminal or pin.
        let mut p = P::new(PageType::SchematicMultiLine);
        let address = |a: &str| (plc::ADDRESS_KEY, t(a));
        let overview = (
            crate::function::REPRESENTATION_KEY,
            Value::Int(Representation::Overview.code()),
        );
        p.point(
            DI,
            "A1",
            pt(200.0, 10.0),
            "7",
            &[address("I0.0"), overview.clone()],
        );
        p.point(DI, "A1", pt(210.0, 10.0), "8", &[address("I0.1"), overview]);
        let connected = p.point(DI, "A1", pt(10.0, 10.0), "", &[address("I0.0")]);
        let alone = p.point(DI, "A1", pt(20.0, 10.0), "", &[address("I0.1")]);
        let terminal = p.add(
            &definition(ReportRole::Terminal, 2),
            "X1",
            Some(pt(10.0, 30.0)),
            &[],
        );
        connect(&mut p, (connected, 1), (terminal, 1));
        assert_eq!(clean(&mut p.s, "plc.designations"), 1);
        let designation = |id: ObjectId| p.o(id).props.get(POINT_DESIGNATION, 1).cloned();
        assert_eq!(designation(connected), Some(t("7")));
        assert_eq!(designation(alone), Some(t("")));
    }

    #[test]
    fn a_junction_outside_a_defined_net_specifies_its_targets_again() {
        // PRJ-045: after the net definition point went, the T-node shows its targets.
        use crate::connection_symbol as cs;
        let (mut s, page) = nt::setup();
        nt::column(&mut s, page, true);
        let placement = cs::Placement {
            number: cs::T_NODE,
            variant: VariantName::A,
            target_variant: 1,
            specify_targets: false,
            draw_as_point: true,
        };
        let (_, changes) = cs::place(&s.doc, page, &placement, pt(40.0, 170.0)).unwrap();
        s.commit("t-node", changes).unwrap();
        let (ndp, changes) = crate::net::place_on_line(&s.doc, page, pt(40.0, 130.0), 5.0, &[])
            .unwrap()
            .unwrap();
        s.commit("ndp", changes).unwrap();
        nt::run(&mut s);
        assert_eq!(clean(&mut s, "connections.symbols"), 0, "in a defined net");
        s.commit("remove", vec![Change::Remove(ndp)]).unwrap();
        assert_eq!(clean(&mut s, "connections.symbols"), 1);
    }
}
