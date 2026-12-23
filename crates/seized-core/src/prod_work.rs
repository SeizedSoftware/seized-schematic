//! Working off an order's rails and ducts and its components (T12.14, ADR-0213; spec BLD-035,
//! BLD-036): setting item states (a click installs and opens the next open item), item locks,
//! the multi view by rail (a rail node's state for all it carries), the terminal strip view,
//! filters by enclosure and mounting site, and the search by barcode (part number) or GTIN.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::prod_order::{Change, ConnectionKind, Order, WorkState, WorkStep};

/// An item of an order: its step and its index in that step's list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ItemRef {
    pub step: WorkStep,
    pub index: usize,
}

impl ItemRef {
    /// Its key in the order's locks.
    pub fn key(self) -> String {
        format!("{}:{}", self.step.key(), self.index)
    }
}

/// What a work list shows of the rails or components (BLD-035, BLD-036): one enclosure, one
/// mounting site, or all.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Filter {
    #[serde(default)]
    pub enclosure: Option<String>,
    #[serde(default)]
    pub mounting_site: Option<String>,
}

/// Work on an open order (BLD-035, BLD-036), as the client sends it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum WorkAction {
    /// Several items to one state.
    Set {
        items: Vec<ItemRef>,
        state: WorkState,
    },
    /// A click on an item's status, the list filtered as shown.
    Click {
        item: ItemRef,
        #[serde(default)]
        filter: Filter,
    },
    /// A rail node of the multi view.
    RailNode {
        rail: usize,
        state: WorkState,
    },
    Lock {
        item: ItemRef,
        lock: bool,
    },
    /// One end of a connection installed (BLD-037).
    End {
        index: usize,
        end: End,
    },
    /// A whole connection installed at once.
    Whole {
        index: usize,
    },
    /// Connection properties edited (BLD-038), at time `at`.
    Edit {
        indexes: Vec<usize>,
        property: String,
        value: String,
        at: i64,
    },
    /// An instruction read (BLD-032), confirmed where it needs it.
    ReadInstruction {
        index: usize,
        confirm: bool,
    },
    /// A comment on the order (no target) or an item (BLD-033), at time `at`.
    Comment {
        target: Option<ItemRef>,
        text: String,
        #[serde(default)]
        files: Vec<crate::mail::MailFile>,
        at: i64,
    },
    /// A click in the check of connection `index` (BLD-041).
    Check {
        index: usize,
    },
}

/// A connection's end (BLD-037).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum End {
    Source,
    Target,
}

impl WorkAction {
    /// The step and the number of items it changes the state of, for the activity
    /// (BLD-049); none for what changes no state.
    pub fn changes(&self) -> Option<(Option<WorkStep>, usize)> {
        match self {
            WorkAction::Set { items, .. } => Some((items.first().map(|r| r.step), items.len())),
            WorkAction::Click { item, .. } => Some((Some(item.step), 1)),
            WorkAction::RailNode { .. } => Some((Some(WorkStep::RailsAndDucts), 1)),
            WorkAction::End { .. } | WorkAction::Whole { .. } | WorkAction::Check { .. } => {
                Some((Some(WorkStep::Connections), 1))
            }
            WorkAction::Edit { indexes, .. } => Some((Some(WorkStep::Connections), indexes.len())),
            WorkAction::Lock { .. }
            | WorkAction::ReadInstruction { .. }
            | WorkAction::Comment { .. } => None,
        }
    }
}

/// The order after the work, and the item to open next.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorkAnswer {
    pub order: Order,
    pub next: Option<ItemRef>,
}

/// Does `action` on order `o` for `account`; the item to open next.
pub fn apply(o: &mut Order, account: &str, action: &WorkAction) -> Result<Option<ItemRef>, String> {
    // BLD-041: while checking, only the check, locks, instructions and comments.
    if o.check_mode
        && !matches!(
            action,
            WorkAction::Check { .. }
                | WorkAction::Lock { .. }
                | WorkAction::ReadInstruction { .. }
                | WorkAction::Comment { .. }
        )
    {
        return Err("The order is being checked; nothing else changes meanwhile".into());
    }
    match action {
        WorkAction::Set { items, state } => set_states(o, account, items, *state).map(|_| None),
        WorkAction::Click { item, filter } => click(o, account, *item, filter),
        WorkAction::RailNode { rail, state } => {
            set_rail_node(o, account, *rail, *state).map(|_| None)
        }
        WorkAction::Lock { item, lock } => set_lock(o, account, *item, *lock).map(|_| None),
        WorkAction::End { index, end } => install(o, account, *index, Some(*end)),
        WorkAction::Whole { index } => install(o, account, *index, None),
        WorkAction::Edit {
            indexes,
            property,
            value,
            at,
        } => edit(o, account, indexes, property, value, *at).map(|_| None),
        WorkAction::Check { index } => {
            crate::prod_check::check_click(o, account, *index).map(|_| None)
        }
        WorkAction::ReadInstruction { index, confirm } => {
            crate::prod_notes::mark_read(o, account, *index, *confirm).map(|_| None)
        }
        WorkAction::Comment {
            target,
            text,
            files,
            at,
        } => crate::prod_notes::add_comment(
            o,
            crate::prod_notes::Comment {
                target: *target,
                author: account.to_string(),
                at: *at,
                text: text.clone(),
                files: files.clone(),
            },
        )
        .map(|_| None),
    }
}

fn wire_ref(index: usize) -> ItemRef {
    ItemRef {
        step: WorkStep::Connections,
        index,
    }
}

/// Installs end `end` of connection `index`, or the whole connection (BLD-037): one end makes
/// it partially installed, both installed. Once it is installed, the next open connection is
/// the one to open.
pub fn install(
    o: &mut Order,
    account: &str,
    index: usize,
    end: Option<End>,
) -> Result<Option<ItemRef>, String> {
    let r = wire_ref(index);
    if let Some(who) = o.locks.get(&r.key()).filter(|w| w.as_str() != account) {
        return Err(format!("{} is locked by {who}", r.key()));
    }
    let w = o
        .data
        .connections
        .get_mut(index)
        .ok_or_else(|| format!("The order has no connection {index}"))?;
    match end {
        Some(End::Source) => w.source_done = true,
        Some(End::Target) => w.target_done = true,
        None => {
            w.source_done = true;
            w.target_done = true;
        }
    }
    w.state = match (w.source_done, w.target_done) {
        (true, true) => WorkState::Done,
        (false, false) => WorkState::Open,
        _ => WorkState::Partial,
    };
    if w.state != WorkState::Done {
        return Ok(None);
    }
    let n = o.data.connections.len();
    Ok((1..n)
        .map(|k| (index + k) % n)
        .find(|k| o.data.connections[*k].state == WorkState::Open)
        .map(wire_ref))
}

/// The colour each connection gets in a daisy chain (BLD-040): every connection point two or
/// more connections share gets a colour of its own, its connections that colour; a
/// connection on no shared point gets none.
pub fn chain_colors(o: &Order) -> Vec<Option<usize>> {
    let mut uses: BTreeMap<&str, usize> = BTreeMap::new();
    for w in &o.data.connections {
        for p in [w.from.as_str(), w.to.as_str()] {
            if !p.is_empty() {
                *uses.entry(p).or_default() += 1;
            }
        }
    }
    let shared: BTreeMap<&str, usize> = uses
        .into_iter()
        .filter(|(_, n)| *n >= 2)
        .enumerate()
        .map(|(colour, (p, _))| (p, colour))
        .collect();
    o.data
        .connections
        .iter()
        .map(|w| {
            shared
                .get(w.from.as_str())
                .or_else(|| shared.get(w.to.as_str()))
                .copied()
        })
        .collect()
}

/// Where a connection filter looks for its text (BLD-037).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Scope {
    Source,
    Target,
    #[default]
    Both,
}

/// How a connection relates to the enclosure filtered for (BLD-037).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Direction {
    StartsHere,
    EndsHere,
    #[default]
    StartsOrEnds,
    StartsAndEnds,
}

/// The connections work list's filter (BLD-037).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConnectionFilter {
    /// Wires include the jumpers of daisy chains.
    #[serde(default)]
    pub kind: Option<ConnectionKind>,
    #[serde(default)]
    pub potential: Option<String>,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub scope: Scope,
    /// The direction applies once an enclosure is chosen.
    #[serde(default)]
    pub enclosure: Option<String>,
    #[serde(default)]
    pub direction: Direction,
}

/// The connections `f` keeps, in order (BLD-037).
pub fn connection_rows(o: &Order, f: &ConnectionFilter) -> Vec<usize> {
    let chains = chain_colors(o);
    let text = f.text.trim();
    (0..o.data.connections.len())
        .filter(|k| {
            let w = &o.data.connections[*k];
            let kind_ok = match f.kind {
                None => true,
                Some(ConnectionKind::Wire) => {
                    w.kind == ConnectionKind::Wire
                        || (w.kind == ConnectionKind::WireJumper && chains[*k].is_some())
                }
                Some(kind) => w.kind == kind,
            };
            let potential_ok = f.potential.as_ref().is_none_or(|p| &w.potential == p);
            let text_ok = text.is_empty()
                || match f.scope {
                    Scope::Source => w.from.contains(text),
                    Scope::Target => w.to.contains(text),
                    Scope::Both => w.from.contains(text) || w.to.contains(text),
                };
            let place_ok = f.enclosure.as_ref().is_none_or(|e| {
                let (s, t) = (&w.from_enclosure == e, &w.to_enclosure == e);
                match f.direction {
                    Direction::StartsHere => s,
                    Direction::EndsHere => t,
                    Direction::StartsOrEnds => s || t,
                    Direction::StartsAndEnds => s && t,
                }
            });
            kind_ok && potential_ok && text_ok && place_ok
        })
        .collect()
}

/// The connection properties an order's edit dialog offers (BLD-038); others are a
/// spreadsheet's extra columns.
pub const EDITABLE: [&str; 4] = ["designation", "color", "cross_section", "potential"];

/// Whether property `property` of the order's connections can be edited (BLD-038): editing is
/// on, the order comes from a spreadsheet and the property is not locked.
pub fn editable(o: &Order, property: &str) -> bool {
    o.edit_rules.enabled
        && o.data.project.is_empty()
        && !o.edit_rules.locked.iter().any(|p| p == property)
}

/// Sets `property` of connections `indexes` to `value` (BLD-038): refused where it is not
/// editable, outside the property's value range or on a connection locked by someone else;
/// each change goes to the history and marks the connection.
pub fn edit(
    o: &mut Order,
    account: &str,
    indexes: &[usize],
    property: &str,
    value: &str,
    at: i64,
) -> Result<(), String> {
    if !editable(o, property) {
        return Err(format!("{property} cannot be edited in this order"));
    }
    if let Some(range) = o.edit_rules.ranges.get(property)
        && !range.is_empty()
        && !range.iter().any(|v| v == value)
    {
        return Err(format!("{value} is not offered for {property}"));
    }
    for k in indexes {
        if *k >= o.data.connections.len() {
            return Err(format!("The order has no connection {k}"));
        }
        if let Some(who) = o
            .locks
            .get(&wire_ref(*k).key())
            .filter(|w| w.as_str() != account)
        {
            return Err(format!("Connection {k} is locked by {who}"));
        }
    }
    for k in indexes {
        let w = &mut o.data.connections[*k];
        let slot = match property {
            "designation" => &mut w.designation,
            "color" => &mut w.color,
            "cross_section" => &mut w.cross_section,
            "potential" => &mut w.potential,
            other => w.extra.entry(other.to_string()).or_default(),
        };
        if slot == value {
            continue;
        }
        let old = std::mem::replace(slot, value.to_string());
        w.edited = true;
        o.history.push(Change {
            connection: *k,
            property: property.to_string(),
            old,
            new: value.to_string(),
            account: account.to_string(),
            at,
        });
    }
    Ok(())
}

fn state_mut(o: &mut Order, r: ItemRef) -> Result<&mut WorkState, String> {
    let missing = || format!("The order has no item {}", r.key());
    match r.step {
        WorkStep::RailsAndDucts => o.data.rails.get_mut(r.index).map(|x| &mut x.state),
        WorkStep::Components => o.data.components.get_mut(r.index).map(|x| &mut x.state),
        WorkStep::Connections => o.data.connections.get_mut(r.index).map(|x| &mut x.state),
        WorkStep::Modifications => None,
    }
    .ok_or_else(missing)
}

/// The state of item `r`.
pub fn state(o: &Order, r: ItemRef) -> Option<WorkState> {
    match r.step {
        WorkStep::RailsAndDucts => o.data.rails.get(r.index).map(|x| x.state),
        WorkStep::Components => o.data.components.get(r.index).map(|x| x.state),
        WorkStep::Connections => o.data.connections.get(r.index).map(|x| x.state),
        WorkStep::Modifications => None,
    }
}

/// Sets items `items` to `state` for `account` (BLD-035: bulk status change), refused when
/// any is locked by someone else; nothing changes then.
pub fn set_states(
    o: &mut Order,
    account: &str,
    items: &[ItemRef],
    state: WorkState,
) -> Result<(), String> {
    for r in items {
        if let Some(who) = o.locks.get(&r.key()).filter(|w| w.as_str() != account) {
            return Err(format!("{} is locked by {who}", r.key()));
        }
        // Checked up front so a missing item changes nothing either.
        if self::state(o, *r).is_none() {
            return Err(format!("The order has no item {}", r.key()));
        }
    }
    for r in items {
        *state_mut(o, *r)? = state;
    }
    Ok(())
}

/// Locks or unlocks item `r` for `account` (BLD-035); someone else's lock stays.
pub fn set_lock(o: &mut Order, account: &str, r: ItemRef, lock: bool) -> Result<(), String> {
    if self::state(o, r).is_none() {
        return Err(format!("The order has no item {}", r.key()));
    }
    let key = r.key();
    if let Some(who) = o.locks.get(&key).filter(|w| w.as_str() != account) {
        return Err(format!("{key} is locked by {who}"));
    }
    if lock {
        o.locks.insert(key, account.to_string());
    } else {
        o.locks.remove(&key);
    }
    Ok(())
}

/// The indexes `filter` keeps in a step's list, in order.
pub fn rows(o: &Order, step: WorkStep, filter: &Filter) -> Vec<usize> {
    let keep = |enclosure: &str, site: &str| {
        filter.enclosure.as_deref().is_none_or(|e| e == enclosure)
            && filter.mounting_site.as_deref().is_none_or(|m| m == site)
    };
    match step {
        WorkStep::RailsAndDucts => (0..o.data.rails.len())
            .filter(|k| keep(&o.data.rails[*k].enclosure, ""))
            .filter(|_| filter.mounting_site.is_none())
            .collect(),
        WorkStep::Components => (0..o.data.components.len())
            .filter(|k| {
                let c = &o.data.components[*k];
                keep(&c.enclosure, &c.mounting_site)
            })
            .collect(),
        WorkStep::Connections => (0..o.data.connections.len()).collect(),
        WorkStep::Modifications => (0..o.modifications.len()).collect(),
    }
}

/// A click on item `r`'s status (BLD-035): an open item is installed, an installed one open
/// again. The next open item of the filtered list after it, which the client opens.
pub fn click(
    o: &mut Order,
    account: &str,
    r: ItemRef,
    filter: &Filter,
) -> Result<Option<ItemRef>, String> {
    let now = state(o, r).ok_or_else(|| format!("The order has no item {}", r.key()))?;
    let next_state = if now == WorkState::Open {
        WorkState::Done
    } else {
        WorkState::Open
    };
    set_states(o, account, &[r], next_state)?;
    let list = rows(o, r.step, filter);
    let after = list.iter().position(|k| *k == r.index).map_or(0, |p| p + 1);
    Ok(list
        .iter()
        .skip(after)
        .chain(list.iter().take(after))
        .copied()
        .map(|index| ItemRef {
            step: r.step,
            index,
        })
        .find(|x| state(o, *x) == Some(WorkState::Open)))
}

/// A rail node of the multi view (BLD-036): the rail and the components it carries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RailNode {
    /// The rail's index; none for the components on no rail.
    pub rail: Option<usize>,
    pub components: Vec<usize>,
}

/// The multi view: each rail with the components on it, then those on none.
pub fn by_rail(o: &Order) -> Vec<RailNode> {
    let d = &o.data;
    let mut nodes: Vec<RailNode> = (0..d.rails.len())
        .map(|k| RailNode {
            rail: Some(k),
            components: (0..d.components.len())
                .filter(|c| d.components[*c].rail == d.rails[k].designation)
                .collect(),
        })
        .collect();
    let loose: Vec<usize> = (0..d.components.len())
        .filter(|c| {
            let r = &d.components[*c].rail;
            r.is_empty() || !d.rails.iter().any(|x| &x.designation == r)
        })
        .collect();
    if !loose.is_empty() {
        nodes.push(RailNode {
            rail: None,
            components: loose,
        });
    }
    nodes
}

/// Sets a rail node to `state` (BLD-036 AC): the rail and every component it carries.
pub fn set_rail_node(
    o: &mut Order,
    account: &str,
    rail: usize,
    state: WorkState,
) -> Result<(), String> {
    let node = by_rail(o)
        .into_iter()
        .find(|n| n.rail == Some(rail))
        .ok_or_else(|| format!("The order has no rail {rail}"))?;
    let mut items = vec![ItemRef {
        step: WorkStep::RailsAndDucts,
        index: rail,
    }];
    items.extend(node.components.into_iter().map(|index| ItemRef {
        step: WorkStep::Components,
        index,
    }));
    set_states(o, account, &items, state)
}

/// The terminal strip view (BLD-036): each strip with its terminals' indexes, in order.
pub fn strips(o: &Order) -> BTreeMap<String, Vec<usize>> {
    let mut out: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for (k, c) in o.data.components.iter().enumerate() {
        if !c.strip.is_empty() {
            out.entry(c.strip.clone()).or_default().push(k);
        }
    }
    out
}

/// The components a scanned code finds (BLD-036): by part number (the barcode) or GTIN,
/// exactly; else by device tag containing the text.
pub fn search(o: &Order, code: &str) -> Vec<usize> {
    let code = code.trim();
    if code.is_empty() {
        return Vec::new();
    }
    let d = &o.data.components;
    let exact: Vec<usize> = (0..d.len())
        .filter(|k| d[*k].part == code || (!d[*k].gtin.is_empty() && d[*k].gtin == code))
        .collect();
    if !exact.is_empty() {
        return exact;
    }
    (0..d.len())
        .filter(|k| d[*k].device_tag.contains(code))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prod_order::{Component, OrderData, Rail, RailKind};

    fn rail(name: &str, enclosure: &str) -> Rail {
        Rail {
            designation: name.into(),
            kind: RailKind::Rail,
            length: 500.0,
            enclosure: enclosure.into(),
            state: WorkState::Open,
            extra: BTreeMap::new(),
        }
    }

    fn comp(tag: &str, rail: &str, strip: &str, part: &str) -> Component {
        Component {
            device_tag: tag.into(),
            part: part.into(),
            description: String::new(),
            enclosure: "+A1".into(),
            mounting_site: "Panel".into(),
            rail: rail.into(),
            strip: strip.into(),
            gtin: if part == "TB-2.5" {
                "4012345678901".into()
            } else {
                String::new()
            },
            state: WorkState::Open,
            extra: BTreeMap::new(),
        }
    }

    fn order() -> Order {
        Order {
            id: "o".into(),
            name: "O".into(),
            workplaces: Vec::new(),
            created: 0,
            edited: 0,
            in_use_by: None,
            check_mode: false,
            data: OrderData {
                rails: vec![rail("R1", "+A1"), rail("R2", "+A1"), rail("R3", "+A2")],
                components: vec![
                    comp("-K1", "R1", "", "CON-9A"),
                    comp("-X1:1", "R2", "-X1", "TB-2.5"),
                    comp("-X1:2", "R2", "-X1", "TB-2.5"),
                    comp("-M1", "", "", "MOT"),
                ],
                ..OrderData::default()
            },
            modification_mode: false,
            modifications: Vec::new(),
            steps: BTreeMap::new(),
            locks: BTreeMap::new(),
            edit_rules: Default::default(),
            history: Vec::new(),
            instructions: Vec::new(),
            comments: Vec::new(),
            tags: BTreeMap::new(),
            activity: Vec::new(),
        }
    }

    fn r(index: usize) -> ItemRef {
        ItemRef {
            step: WorkStep::RailsAndDucts,
            index,
        }
    }

    #[test]
    fn clicking_a_rail_installs_it_and_opens_the_next() {
        // BLD-035 AC: rail 1 installed, rail 2 opened.
        let mut o = order();
        let all = Filter::default();
        assert_eq!(click(&mut o, "ann", r(0), &all).unwrap(), Some(r(1)));
        assert_eq!(o.data.rails[0].state, WorkState::Done);
        // In one enclosure the list skips the others; after the last it wraps.
        let a1 = Filter {
            enclosure: Some("+A1".into()),
            mounting_site: None,
        };
        assert_eq!(click(&mut o, "ann", r(1), &a1).unwrap(), None);
        // Clicked again it is open again; the next open one after it is rail 3.
        assert_eq!(click(&mut o, "ann", r(1), &all).unwrap(), Some(r(2)));
        assert_eq!(o.data.rails[1].state, WorkState::Open);
        assert_eq!(rows(&o, WorkStep::RailsAndDucts, &a1), [0, 1]);
        // A lock keeps others out.
        set_lock(&mut o, "bob", r(2), true).unwrap();
        assert!(
            click(&mut o, "ann", r(2), &all)
                .unwrap_err()
                .contains("bob")
        );
        assert!(set_lock(&mut o, "ann", r(2), false).is_err());
        set_lock(&mut o, "bob", r(2), false).unwrap();
        click(&mut o, "ann", r(2), &all).unwrap();
        assert!(set_states(&mut o, "ann", &[r(9)], WorkState::Done).is_err());
    }

    #[test]
    fn a_rail_node_marks_every_child() {
        // BLD-036 AC: in the multi view, installed on a rail node marks its components.
        let mut o = order();
        let nodes = by_rail(&o);
        assert_eq!(nodes[1].components, [1, 2]);
        assert_eq!(nodes.last().unwrap().rail, None, "the motor is on no rail");
        set_rail_node(&mut o, "ann", 1, WorkState::Done).unwrap();
        assert_eq!(o.data.rails[1].state, WorkState::Done);
        assert_eq!(o.data.components[1].state, WorkState::Done);
        assert_eq!(o.data.components[2].state, WorkState::Done);
        assert_eq!(o.data.components[0].state, WorkState::Open);
        // A child locked by someone else refuses the whole node.
        set_lock(
            &mut o,
            "bob",
            ItemRef {
                step: WorkStep::Components,
                index: 0,
            },
            true,
        )
        .unwrap();
        assert!(set_rail_node(&mut o, "ann", 0, WorkState::Done).is_err());
        assert_eq!(o.data.rails[0].state, WorkState::Open);
    }

    #[test]
    fn strips_search_and_filters() {
        // BLD-036: the terminal strip view; the search by barcode or GTIN.
        let o = order();
        assert_eq!(strips(&o)["-X1"], [1, 2]);
        assert_eq!(search(&o, "TB-2.5"), [1, 2]);
        assert_eq!(search(&o, "4012345678901"), [1, 2]);
        assert_eq!(search(&o, "K1"), [0]);
        assert!(search(&o, " ").is_empty());
        let panel = Filter {
            enclosure: None,
            mounting_site: Some("Door".into()),
        };
        assert!(rows(&o, WorkStep::Components, &panel).is_empty());
    }

    fn wire(from: &str, to: &str, kind: ConnectionKind) -> crate::prod_order::Wire {
        crate::prod_order::Wire {
            designation: String::new(),
            from: from.into(),
            to: to.into(),
            color: "BK".into(),
            cross_section: "1.5".into(),
            kind,
            cable: String::new(),
            potential: "L1".into(),
            from_enclosure: "+A1".into(),
            to_enclosure: "+A2".into(),
            source_done: false,
            target_done: false,
            edited: false,
            holder: String::new(),
            state: WorkState::Open,
            extra: BTreeMap::new(),
        }
    }

    fn wired() -> Order {
        let mut o = order();
        o.data.connections = vec![
            wire("-K1:13", "-X1:1", ConnectionKind::Wire),
            wire("-X1:1", "-X1:2", ConnectionKind::WireJumper),
            wire("-X1:2", "-M1:U1", ConnectionKind::Cable),
            wire("-S1:1", "-S2:1", ConnectionKind::Wire),
        ];
        o
    }

    #[test]
    fn source_then_target_installs_a_connection() {
        // BLD-037 AC: partially, then fully installed; the next open one opens.
        let mut o = wired();
        let next = install(&mut o, "ann", 0, Some(End::Source)).unwrap();
        assert_eq!(next, None);
        assert_eq!(o.data.connections[0].state, WorkState::Partial);
        let next = install(&mut o, "ann", 0, Some(End::Target)).unwrap();
        assert_eq!(o.data.connections[0].state, WorkState::Done);
        assert_eq!(next, Some(wire_ref(1)));
        // The whole connection at once.
        install(&mut o, "ann", 3, None).unwrap();
        assert!(o.data.connections[3].source_done && o.data.connections[3].target_done);
        set_lock(&mut o, "bob", wire_ref(1), true).unwrap();
        assert!(install(&mut o, "ann", 1, None).is_err());
    }

    #[test]
    fn connections_sharing_a_terminal_share_a_colour() {
        // BLD-040 AC.
        let o = wired();
        let c = chain_colors(&o);
        assert_eq!(c[0], c[1], "-X1:1");
        assert!(c[0].is_some());
        // The jumper takes -X1:1's colour, the cable conductor -X1:2's: two points, two colours.
        assert!(c[2].is_some());
        assert_ne!(c[1], c[2]);
        assert_eq!(c[3], None, "on no shared point");
        // The wire filter keeps the jumper of the chain; the scopes and enclosures.
        let wires = ConnectionFilter {
            kind: Some(ConnectionKind::Wire),
            ..ConnectionFilter::default()
        };
        assert_eq!(connection_rows(&o, &wires), [0, 1, 3]);
        let cables = ConnectionFilter {
            kind: Some(ConnectionKind::Cable),
            ..ConnectionFilter::default()
        };
        assert_eq!(connection_rows(&o, &cables), [2]);
        let target_x1 = ConnectionFilter {
            text: "-X1".into(),
            scope: Scope::Target,
            ..ConnectionFilter::default()
        };
        assert_eq!(connection_rows(&o, &target_x1), [0, 1]);
        let ends_in_a1 = ConnectionFilter {
            enclosure: Some("+A1".into()),
            direction: Direction::EndsHere,
            ..ConnectionFilter::default()
        };
        assert!(connection_rows(&o, &ends_in_a1).is_empty());
        let starts_in_a1 = ConnectionFilter {
            enclosure: Some("+A1".into()),
            direction: Direction::StartsHere,
            ..ConnectionFilter::default()
        };
        assert_eq!(connection_rows(&o, &starts_in_a1).len(), 4);
    }

    #[test]
    fn a_locked_property_cannot_be_edited() {
        // BLD-038 AC: the edit dialog shows a locked property read-only.
        let mut o = wired();
        assert!(!editable(&o, "color"), "editing is off");
        o.edit_rules.enabled = true;
        o.edit_rules.locked = vec!["cross_section".into()];
        o.edit_rules
            .ranges
            .insert("color".into(), vec!["BK".into(), "BU".into()]);
        assert!(editable(&o, "color"));
        assert!(!editable(&o, "cross_section"));
        assert!(edit(&mut o, "ann", &[0], "cross_section", "2.5", 1).is_err());
        assert!(
            edit(&mut o, "ann", &[0], "color", "RD", 1).is_err(),
            "out of range"
        );
        edit(&mut o, "ann", &[0, 3], "color", "BU", 7).unwrap();
        assert!(o.data.connections[0].edited);
        assert_eq!(o.history.len(), 2);
        assert_eq!(
            (
                o.history[0].old.as_str(),
                o.history[0].new.as_str(),
                o.history[0].at
            ),
            ("BK", "BU", 7)
        );
        // An order from a project is not edited.
        o.data.project = "Plant".into();
        assert!(!editable(&o, "color"));
    }
}
