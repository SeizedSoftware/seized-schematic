//! The PLC navigator's views (T4.23; spec PLC-014): the project's PLC boxes and points as
//! a tree, by DT, by address, by channel, by rack or by drive. Every PLC function appears in
//! every view; what a view cannot place goes into a group of its own.

use std::collections::BTreeMap;

use crate::device_tag::Completion;
use crate::function::{self, Function};
use crate::object::{Document, Object, ObjectId};
use crate::page::NaturalKey;
use crate::plc::{self, Kind};
use crate::value::Value;

/// The views of the PLC navigator (PLC-014).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum View {
    #[default]
    Dt,
    Address,
    Channel,
    Rack,
    Drive,
}

impl View {
    pub const ALL: [View; 5] = [
        View::Dt,
        View::Address,
        View::Channel,
        View::Rack,
        View::Drive,
    ];

    pub fn label(self) -> &'static str {
        match self {
            View::Dt => "DT-oriented",
            View::Address => "Address-oriented",
            View::Channel => "Channel-oriented",
            View::Rack => "Rack-oriented",
            View::Drive => "Drive-oriented",
        }
    }
}

/// What a level of the tree stands for, for its icon and its commands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Level {
    ConfigurationProject,
    Station,
    Cpu,
    Drive,
    Rack,
    Address,
    Channel,
    /// A card: the PLC box of a device, or a device whose points have no box.
    Card,
    /// A group for what the view cannot place ("without address" and the like).
    Other,
    /// A PLC function.
    Function(ObjectId),
}

/// One node of a view.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Node {
    pub level: Level,
    pub label: String,
    /// The card a card node stands for (its main box), when it has one.
    pub card: Option<ObjectId>,
    pub children: Vec<Node>,
}

impl Node {
    fn group(level: Level, label: impl Into<String>, children: Vec<Node>) -> Node {
        Node {
            level,
            label: label.into(),
            card: None,
            children,
        }
    }

    /// The functions below this node, in tree order.
    pub fn functions(&self) -> Vec<ObjectId> {
        let mut out = Vec::new();
        if let Level::Function(id) = self.level {
            out.push(id);
        }
        for c in &self.children {
            out.extend(c.functions());
        }
        out
    }
}

/// Every PLC function of the project that takes part in logic: placed and unplaced, boxes and
/// points.
fn functions(doc: &Document) -> Vec<&Object> {
    doc.of_class(function::CLASS)
        .filter(|o| plc::kind(o).is_some() && Function(o).is_logical())
        .collect()
}

fn natural(a: &str, b: &str) -> std::cmp::Ordering {
    NaturalKey::new(a).cmp(&NaturalKey::new(b))
}

fn designation(o: &Object) -> &str {
    o.props
        .get(crate::symbol::POINT_DESIGNATION, 1)
        .and_then(Value::as_text)
        .unwrap_or("")
}

/// The order of a device's functions: boxes (the main one first), then points by plug and
/// designation, then object order.
fn order(doc: &Document, v: &mut [&Object]) {
    v.sort_by(|a, b| {
        let rank = |o: &Object| match plc::kind(o) {
            Some(Kind::Box) if Function(o).is_main() => 0,
            Some(Kind::Box) => 1,
            _ => 2,
        };
        rank(a)
            .cmp(&rank(b))
            .then_with(|| {
                natural(
                    &plc::plug_designation(doc, a),
                    &plc::plug_designation(doc, b),
                )
            })
            .then_with(|| natural(designation(a), designation(b)))
            .then(a.id.cmp(&b.id))
    });
}

/// The label of function `o` in a view: its kind and plug and connection point designation,
/// its address when it has one, "(unplaced)" when it is.
pub fn label(doc: &Document, o: &Object) -> String {
    let kind = match plc::kind(o) {
        Some(Kind::Box) if plc::is_cpu(o) => "CPU",
        Some(Kind::Box) => "PLC box",
        Some(Kind::DigitalInput) => "DI",
        Some(Kind::DigitalOutput) => "DO",
        Some(Kind::AnalogInput) => "AI",
        Some(Kind::AnalogOutput) => "AO",
        Some(Kind::Supply) => "Supply",
        Some(Kind::BusPort) | Some(Kind::SwitchPort) => "Bus port",
        None => "",
    };
    let mut s = kind.to_string();
    let plug = plc::plug_designation(doc, o);
    let d = designation(o);
    match (plug.is_empty(), d.is_empty()) {
        (true, false) => s.push_str(&format!(" {d}")),
        (false, false) => s.push_str(&format!(" {plug}:{d}")),
        (false, true) => s.push_str(&format!(" {plug}")),
        (true, true) => {}
    }
    let address = o.text(plc::ADDRESS_KEY);
    if !address.is_empty() {
        s.push_str(&format!(" [{address}]"));
    }
    if plc::is_deactivated(o) {
        s.push_str(" (deactivated)");
    }
    if !Function(o).is_placed(doc) {
        s.push_str(" (unplaced)");
    }
    s
}

fn leaf(doc: &Document, o: &Object) -> Node {
    Node {
        level: Level::Function(o.id),
        label: label(doc, o),
        card: None,
        children: Vec::new(),
    }
}

/// The PLC functions by device (card), each device's functions in [`order`]; devices by DT,
/// those without a DT last, each on its own.
fn by_device<'a>(doc: &'a Document, c: &Completion) -> Vec<(String, Vec<&'a Object>)> {
    let mut map: BTreeMap<String, Vec<&Object>> = BTreeMap::new();
    let mut lone = Vec::new();
    for o in functions(doc) {
        let key = Function(o).device_key(c);
        if key.is_empty() {
            lone.push((String::new(), vec![o]));
        } else {
            map.entry(key).or_default().push(o);
        }
    }
    let mut v: Vec<(String, Vec<&Object>)> = map.into_iter().collect();
    v.sort_by(|a, b| natural(&a.0, &b.0));
    v.extend(lone);
    for (_, fs) in &mut v {
        order(doc, fs);
    }
    v
}

fn card_node(doc: &Document, c: &Completion, dt: &str, fs: &[&Object]) -> Node {
    let card = fs.first().and_then(|o| plc::card(doc, o, c)).map(|b| b.id);
    Node {
        level: Level::Card,
        label: if dt.is_empty() {
            "(without DT)".into()
        } else {
            dt.to_string()
        },
        card,
        children: fs.iter().map(|o| leaf(doc, o)).collect(),
    }
}

/// The DT-oriented view (PLC-014): every card by DT with its functions.
fn by_dt(doc: &Document, c: &Completion) -> Vec<Node> {
    by_device(doc, c)
        .into_iter()
        .map(|(dt, fs)| card_node(doc, c, &dt, &fs))
        .collect()
}

/// The address-oriented view (PLC-014): per CPU (those without one last), the addresses in
/// order with the points using them; points without an address in a group of their own,
/// boxes (cards) in another.
fn by_address(doc: &Document, c: &Completion) -> Vec<Node> {
    type ByAddress<'a> = BTreeMap<String, Vec<&'a Object>>;
    let mut cpus: BTreeMap<String, (ByAddress<'_>, Vec<&Object>)> = BTreeMap::new();
    let mut boxes = Vec::new();
    for o in functions(doc) {
        if plc::kind(o) == Some(Kind::Box) {
            boxes.push(o);
            continue;
        }
        let cpu = plc::cpu(doc, o, c).unwrap_or_default();
        let entry = cpus.entry(cpu).or_default();
        let a = o.text(plc::ADDRESS_KEY);
        if a.is_empty() {
            entry.1.push(o);
        } else {
            entry.0.entry(a.to_string()).or_default().push(o);
        }
    }
    let mut out = Vec::new();
    let mut cpu_names: Vec<String> = cpus.keys().cloned().collect();
    cpu_names.sort_by(|a, b| a.is_empty().cmp(&b.is_empty()).then_with(|| natural(a, b)));
    for name in cpu_names {
        let (addresses, without) = cpus.remove(&name).unwrap_or_default();
        let mut keys: Vec<&String> = addresses.keys().collect();
        keys.sort_by(|a, b| natural(a, b));
        let mut children: Vec<Node> = keys
            .into_iter()
            .map(|a| {
                let mut fs = addresses[a].clone();
                order(doc, &mut fs);
                Node::group(
                    Level::Address,
                    a.clone(),
                    fs.iter().map(|o| leaf(doc, o)).collect(),
                )
            })
            .collect();
        if !without.is_empty() {
            let mut fs = without;
            order(doc, &mut fs);
            children.push(Node::group(
                Level::Other,
                "(without address)",
                fs.iter().map(|o| leaf(doc, o)).collect(),
            ));
        }
        if name.is_empty() {
            out.push(Node::group(Level::Other, "(without CPU)", children));
        } else {
            out.push(Node::group(Level::Cpu, name, children));
        }
    }
    if !boxes.is_empty() {
        order(doc, &mut boxes);
        out.push(Node::group(
            Level::Other,
            "PLC boxes",
            boxes.iter().map(|o| leaf(doc, o)).collect(),
        ));
    }
    out
}

/// The channel-oriented view (PLC-014): per card, its channels by the channel designation of
/// their active I/O point, each with that point and the points belonging to it; points
/// belonging to no channel after them by DT.
fn by_channel(doc: &Document, c: &Completion) -> Vec<Node> {
    by_device(doc, c)
        .into_iter()
        .map(|(dt, fs)| {
            let mut channels: Vec<(String, ObjectId, Vec<&Object>)> = fs
                .iter()
                .filter(|o| plc::is_active_io(o))
                .map(|o| (plc::channel_designation(doc, o, c), o.id, vec![*o]))
                .collect();
            let mut rest = Vec::new();
            for o in fs.iter().filter(|o| !plc::is_active_io(o)) {
                let ch = plc::channel(doc, o, c).map(|x| x.id);
                match channels.iter_mut().find(|(_, id, _)| Some(*id) == ch) {
                    Some((_, _, members)) => members.push(o),
                    None => rest.push(*o),
                }
            }
            channels.sort_by(|a, b| {
                a.0.is_empty()
                    .cmp(&b.0.is_empty())
                    .then_with(|| natural(&a.0, &b.0))
            });
            let mut children: Vec<Node> = channels
                .into_iter()
                .map(|(ch, _, members)| {
                    let label = if ch.is_empty() {
                        "(without channel designation)".to_string()
                    } else {
                        ch
                    };
                    Node::group(
                        Level::Channel,
                        label,
                        members.iter().map(|o| leaf(doc, o)).collect(),
                    )
                })
                .collect();
            children.extend(rest.iter().map(|o| leaf(doc, o)));
            let mut card = card_node(doc, c, &dt, &fs);
            card.children = children;
            card
        })
        .collect()
}

/// The rack-oriented view (PLC-014, PLC-003): configuration projects, stations, racks and
/// the cards on them in [`plc::structure`]'s order, each card with its functions; a card
/// shows its position (with subslot as "slot.subslot"). Devices without a box last.
fn by_rack(doc: &Document, c: &Completion) -> Vec<Node> {
    let devices = by_device(doc, c);
    fn functions_of<'a>(
        devices: &[(String, Vec<&'a Object>)],
        card: &'a Object,
        c: &Completion,
    ) -> Vec<&'a Object> {
        let key = Function(card).device_key(c);
        devices
            .iter()
            .find(|(dt, fs)| {
                if key.is_empty() {
                    fs.first().is_some_and(|f| f.id == card.id)
                } else {
                    *dt == key
                }
            })
            .map(|(_, fs)| fs.clone())
            .unwrap_or_else(|| vec![card])
    }
    let mut placed_cards = Vec::new();
    let mut projects: BTreeMap<String, Vec<Node>> = BTreeMap::new();
    for st in plc::structure(doc, c) {
        let racks: Vec<Node> = st
            .racks
            .iter()
            .map(|r| {
                let cards: Vec<Node> = r
                    .cards
                    .iter()
                    .filter_map(|id| doc.get(*id))
                    .map(|card| {
                        placed_cards.push(card.id);
                        let fs = functions_of(&devices, card, c);
                        let dt = Function(card).device_key(c);
                        let mut n = card_node(doc, c, &dt, &fs);
                        let pos = card.text(plc::POSITION_KEY);
                        let sub = card.text(SUBSLOT_KEY);
                        let at = match (pos.is_empty(), sub.is_empty()) {
                            (false, false) => format!("{pos}.{sub}"),
                            (false, true) => pos.to_string(),
                            _ => String::new(),
                        };
                        if !at.is_empty() {
                            n.label = format!("{at}: {}", n.label);
                        }
                        n.card = Some(card.id);
                        n
                    })
                    .collect();
                let label = if r.id.is_empty() {
                    "(without rack)".to_string()
                } else {
                    r.id.clone()
                };
                Node::group(Level::Rack, label, cards)
            })
            .collect();
        let station = if st.station.is_empty() {
            "(without station)".to_string()
        } else {
            st.station.clone()
        };
        projects
            .entry(st.project.clone())
            .or_default()
            .push(Node::group(Level::Station, station, racks));
    }
    let mut out: Vec<Node> = projects
        .into_iter()
        .map(|(p, stations)| {
            let label = if p.is_empty() {
                "(without configuration project)".to_string()
            } else {
                p
            };
            Node::group(Level::ConfigurationProject, label, stations)
        })
        .collect();
    out.sort_by(|a, b| {
        a.label
            .starts_with('(')
            .cmp(&b.label.starts_with('('))
            .then_with(|| natural(&a.label, &b.label))
    });
    let boxless: Vec<Node> = devices
        .iter()
        .filter(|(_, fs)| fs.iter().all(|o| plc::kind(o) != Some(Kind::Box)))
        .map(|(dt, fs)| card_node(doc, c, dt, fs))
        .collect();
    if !boxless.is_empty() {
        out.push(Node::group(Level::Other, "(without PLC box)", boxless));
    }
    out
}

/// A card's subslot, shown after its position (PLC-014).
pub const SUBSLOT_KEY: &str = "subslot";

/// The drive-oriented view (PLC-014, PLC-004): configuration project, drive and station, each
/// device with its functions. A function belongs to every drive its Drive property names
/// (slots 1 to 64), PLC function or not, so a motor and its converter list under their drive;
/// PLC cards without a drive are listed under "(without drive)".
fn by_drive<'a>(doc: &'a Document, c: &Completion) -> Vec<Node> {
    type Tree<'a> =
        BTreeMap<String, BTreeMap<String, BTreeMap<String, BTreeMap<String, Vec<&'a Object>>>>>;
    let mut tree: Tree<'a> = BTreeMap::new();
    let mut put = |project: &str, drive: &str, station: &str, dt: &str, o: &'a Object| {
        tree.entry(project.to_string())
            .or_default()
            .entry(drive.to_string())
            .or_default()
            .entry(station.to_string())
            .or_default()
            .entry(dt.to_string())
            .or_default()
            .push(o);
    };
    // Functions with a drive, whatever they are.
    let mut placed: std::collections::BTreeSet<ObjectId> = Default::default();
    for o in doc
        .of_class(function::CLASS)
        .filter(|o| Function(o).is_logical())
    {
        let ds = crate::plc_exchange::drives(o);
        if ds.is_empty() {
            continue;
        }
        let card = plc::card(doc, o, c);
        let project = card.map_or("", |b| b.text(plc::CONFIGURATION_PROJECT_KEY));
        let station = card.map_or("", |b| b.text(plc::STATION_KEY));
        let dt = Function(o).device_key(c);
        for d in &ds {
            put(project, d, station, &dt, o);
        }
        placed.insert(o.id);
    }
    // PLC devices without one, by their card's drive (else none).
    for (dt, fs) in by_device(doc, c) {
        let Some(first) = fs.first() else {
            continue;
        };
        let card = plc::card(doc, first, c).unwrap_or(first);
        let drive = crate::plc_exchange::drives(card)
            .into_iter()
            .next()
            .unwrap_or_default();
        for o in fs.iter().filter(|o| !placed.contains(&o.id)) {
            put(
                card.text(plc::CONFIGURATION_PROJECT_KEY),
                &drive,
                card.text(plc::STATION_KEY),
                &dt,
                o,
            );
        }
    }
    let or = |s: &str, empty: &str| {
        if s.is_empty() {
            empty.to_string()
        } else {
            s.to_string()
        }
    };
    tree.into_iter()
        .map(|(project, drives)| {
            Node::group(
                Level::ConfigurationProject,
                or(&project, "(without configuration project)"),
                drives
                    .into_iter()
                    .map(|(drive, stations)| {
                        Node::group(
                            Level::Drive,
                            or(&drive, "(without drive)"),
                            stations
                                .into_iter()
                                .map(|(station, devices)| {
                                    Node::group(
                                        Level::Station,
                                        or(&station, "(without station)"),
                                        devices
                                            .iter()
                                            .map(|(dt, fs)| card_node(doc, c, dt, fs))
                                            .collect(),
                                    )
                                })
                                .collect(),
                        )
                    })
                    .collect(),
            )
        })
        .collect()
}

/// View `v` of the project's PLC functions (PLC-014).
pub fn tree(doc: &Document, c: &Completion, v: View) -> Vec<Node> {
    match v {
        View::Dt => by_dt(doc, c),
        View::Address => by_address(doc, c),
        View::Channel => by_channel(doc, c),
        View::Rack => by_rack(doc, c),
        View::Drive => by_drive(doc, c),
    }
}

/// The list view (PLC-015): every PLC function in DT-oriented order.
pub fn list(doc: &Document, c: &Completion) -> Vec<ObjectId> {
    by_device(doc, c)
        .into_iter()
        .flat_map(|(_, fs)| fs.into_iter().map(|o| o.id))
        .collect()
}

/// The cards of a rack in the Edit rack dialog's order (PLC-034): by position.
pub fn rack_cards(
    doc: &Document,
    c: &Completion,
    project: &str,
    station: &str,
    rack: &str,
) -> Vec<ObjectId> {
    plc::structure(doc, c)
        .into_iter()
        .filter(|s| s.project == project && s.station == station)
        .flat_map(|s| s.racks)
        .filter(|r| r.id == rack)
        .flat_map(|r| {
            let mut v: Vec<ObjectId> = r.cards;
            v.sort_by(|a, b| {
                let p = |id: &ObjectId| doc.get(*id).map_or("", |o| o.text(plc::POSITION_KEY));
                natural(p(a), p(b))
            });
            v
        })
        .collect()
}

/// The changes numbering the positions of `cards` (PLC-034, "Number Position"): `start`,
/// then each next by `increment`, in the order given.
pub fn number_positions(
    cards: &[ObjectId],
    start: i64,
    increment: i64,
) -> Vec<crate::command::Change> {
    cards
        .iter()
        .enumerate()
        .map(|(k, id)| {
            crate::command::Change::set(
                *id,
                plc::POSITION_KEY,
                Value::Text((start + increment * k as i64).to_string()),
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Change;
    use crate::page::PageType;
    use crate::plc::tests::{DI, P, SUPPLY, c, cpu_box, t};
    use seized_geom::pt;

    fn labels(nodes: &[Node]) -> Vec<String> {
        nodes.iter().map(|n| n.label.clone()).collect()
    }

    #[test]
    fn a_motor_and_its_converter_list_under_their_drive() {
        // PLC-004 AC: a motor and a converter assigned to drive "3" list under drive 3.
        let mut p = P::new(PageType::SchematicMultiLine);
        let motor = p.add(
            "electrical_engineering/power_consumers_motor_heater_light/motor/motor_variable/motor_with_pe_variable",
            "M1",
            None,
            &[],
        );
        let converter = p.add(
            crate::plc::BOX_DEFINITION,
            "U1",
            None,
            &[(function::MAIN_KEY, Value::Bool(true))],
        );
        let drive = |id| Change::SetProp {
            id,
            key: crate::plc_exchange::DRIVE_KEY.into(),
            slot: 1,
            value: Some(t("3")),
        };
        p.s.commit("drive", vec![drive(motor), drive(converter)])
            .unwrap();
        let view = tree(&p.s.doc, &c(), View::Drive);
        let d3 = view
            .iter()
            .flat_map(|n| &n.children)
            .find(|n| n.label == "3")
            .unwrap();
        let mut ids = d3.functions();
        ids.sort();
        let mut want = vec![motor, converter];
        want.sort();
        assert_eq!(ids, want);
    }

    #[test]
    fn the_rack_view_lists_cards_by_position_head_station_first() {
        // PLC-014 acceptance (and PLC-012: rack data entered in a table, here as changes,
        // shows in the rack view).
        let mut p = P::new(PageType::SchematicMultiLine);
        let card = |p: &mut P, dt: &str| {
            p.add(
                crate::plc::BOX_DEFINITION,
                dt,
                None,
                &[(function::MAIN_KEY, Value::Bool(true))],
            )
        };
        let a3 = card(&mut p, "A3");
        let a2 = card(&mut p, "A2");
        let a1 = card(&mut p, "A1");
        p.point(DI, "A2", pt(0.0, 0.0), "1", &[]);
        let set = |id, k: &str, v: Value| Change::set(id, k, v);
        p.s.commit(
            "table",
            vec![
                set(a1, plc::RACK_KEY, t("0")),
                set(a1, plc::HEAD_STATION_KEY, Value::Bool(true)),
                set(a2, plc::ON_RACK_KEY, t("0")),
                set(a2, plc::POSITION_KEY, t("2")),
                set(a2, SUBSLOT_KEY, t("1")),
                set(a3, plc::ON_RACK_KEY, t("0")),
                set(a3, plc::POSITION_KEY, t("1")),
            ],
        )
        .unwrap();
        let v = tree(&p.s.doc, &c(), View::Rack);
        assert_eq!(labels(&v), ["(without configuration project)"]);
        let rack = &v[0].children[0].children[0];
        assert_eq!(rack.label, "0");
        assert_eq!(labels(&rack.children), ["-A1", "1: -A3", "2.1: -A2"]);
        assert_eq!(rack.children[2].children.len(), 2, "the box and its point");
        // Edit rack: by position, then numbered 1, 2, 3 in a new order.
        let cards = rack_cards(&p.s.doc, &c(), "", "", "0");
        assert_eq!(cards, vec![a1, a3, a2]);
        let changes = number_positions(&[a2, a3, a1], 1, 1);
        p.s.commit("number", changes).unwrap();
        assert_eq!(p.o(a2).text(plc::POSITION_KEY), "1");
        assert_eq!(p.o(a1).text(plc::POSITION_KEY), "3");
    }

    #[test]
    fn the_address_view_groups_by_cpu_and_address() {
        let mut p = P::new(PageType::SchematicMultiLine);
        cpu_box(&mut p, "A1", "P", "S", "1");
        p.point(
            DI,
            "A1",
            pt(0.0, 0.0),
            "2",
            &[(plc::ADDRESS_KEY, t("I0.1"))],
        );
        p.point(
            DI,
            "A1",
            pt(20.0, 0.0),
            "1",
            &[(plc::ADDRESS_KEY, t("I0.0"))],
        );
        p.point(SUPPLY, "A1", pt(40.0, 0.0), "L+", &[]);
        p.point(DI, "A9", pt(60.0, 0.0), "1", &[]);
        let v = tree(&p.s.doc, &c(), View::Address);
        assert_eq!(labels(&v), ["P.S.1", "(without CPU)", "PLC boxes"]);
        assert_eq!(
            labels(&v[0].children),
            ["I0.0", "I0.1", "(without address)"]
        );
        assert!(
            v[0].children[0].children[0]
                .label
                .starts_with("DI 1 [I0.0]")
        );
    }

    #[test]
    fn the_channel_view_puts_supply_points_under_their_channel() {
        let mut p = P::new(PageType::SchematicMultiLine);
        let di = p.point(DI, "A1", pt(0.0, 20.0), "1", &[(plc::CHANNEL_KEY, t("0"))]);
        let v1 = p.point(SUPPLY, "A1", pt(0.0, 0.0), "V", &[]);
        let unplaced = p.add(DI, "A1", None, &[]);
        let v = tree(&p.s.doc, &c(), View::Channel);
        assert_eq!(v.len(), 1);
        let card = &v[0];
        assert_eq!(card.children[0].label, "0");
        assert_eq!(card.children[0].functions(), vec![di, v1]);
        // An unplaced point without channel designation is a channel without designation.
        assert_eq!(card.children[1].functions(), vec![unplaced]);
        assert!(card.children[1].children[0].label.ends_with("(unplaced)"));
        // Every view shows every PLC function.
        for view in View::ALL {
            let all: Vec<ObjectId> = tree(&p.s.doc, &c(), view)
                .iter()
                .flat_map(Node::functions)
                .collect();
            assert_eq!(all.len(), 3, "{view:?}");
        }
        assert_eq!(list(&p.s.doc, &c()).len(), 3);
    }
}
