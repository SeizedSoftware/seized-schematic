//! Working off an order's rails and ducts and its components (T12.14, ADR-0213; spec BLD-035,
//! BLD-036): setting item states (a click installs and opens the next open item), item locks,
//! the multi view by rail (a rail node's state for all it carries), the terminal strip view,
//! filters by enclosure and mounting site, and the search by barcode (part number) or GTIN.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::prod_order::{Change, ConnectionKind, Order, WorkState, WorkStep};
use crate::prod_schemes::Workflow;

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
    /// Terminals grouped, to be worked as one, or their group dissolved (BLD-036).
    Group {
        items: Vec<ItemRef>,
        on: bool,
    },
    /// One end of a connection installed (BLD-037), the list filtered as shown.
    End {
        index: usize,
        end: End,
        #[serde(default)]
        filter: ConnectionFilter,
    },
    /// A whole connection installed at once.
    Whole {
        index: usize,
        #[serde(default)]
        filter: ConnectionFilter,
    },
    /// A property of items edited (BLD-038).
    Edit {
        items: Vec<ItemRef>,
        property: String,
        value: String,
    },
    /// A new element of a work step (BLD-046), its properties by name.
    Add {
        step: WorkStep,
        values: BTreeMap<String, String>,
    },
    /// Modification `index` worked off, or not after all (BLD-030).
    Modification {
        index: usize,
        done: bool,
    },
    /// An instruction read (BLD-032), confirmed where it needs it.
    ReadInstruction {
        index: usize,
        confirm: bool,
    },
    /// A comment on the order (no target) or an item (BLD-033).
    Comment {
        target: Option<ItemRef>,
        text: String,
        #[serde(default)]
        files: Vec<crate::mail::MailFile>,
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
            WorkAction::Edit { items, .. } => Some((items.first().map(|r| r.step), items.len())),
            WorkAction::Add { step, .. } => Some((Some(*step), 1)),
            WorkAction::Modification { .. } => Some((Some(WorkStep::Modifications), 1)),
            WorkAction::Lock { .. }
            | WorkAction::Group { .. }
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

/// Who works, when, and under which of the administrator's switches (BLD-046).
#[derive(Debug, Clone, Copy)]
pub struct Worker<'a> {
    pub account: &'a str,
    /// As others read who it was.
    pub name: &'a str,
    pub at: i64,
    pub workflow: &'a Workflow,
}

/// Does `action` on order `o` for `by`; the item to open next.
pub fn apply(
    o: &mut Order,
    by: Worker<'_>,
    action: &WorkAction,
) -> Result<Option<ItemRef>, String> {
    let account = by.account;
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
        WorkAction::Set { items, state } => set_states(o, items, *state).map(|_| None),
        WorkAction::Click { item, filter } => click(o, *item, filter),
        WorkAction::RailNode { rail, state } => set_rail_node(o, *rail, *state).map(|_| None),
        WorkAction::Lock { item, lock } => set_lock(o, account, *item, *lock).map(|_| None),
        WorkAction::Group { items, on } => group(o, items, *on).map(|_| None),
        WorkAction::End { index, end, filter } => install(o, *index, Some(*end), filter),
        WorkAction::Whole { index, filter } => install(o, *index, None, filter),
        WorkAction::Edit {
            items,
            property,
            value,
        } => edit(o, by, items, property, value).map(|_| None),
        WorkAction::Add { step, values } => add(o, by, *step, values).map(Some),
        WorkAction::Modification { index, done } => {
            o.modifications
                .get_mut(*index)
                .ok_or_else(|| format!("The order has no modification {index}"))?
                .done = *done;
            Ok(None)
        }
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
        } => crate::prod_notes::add_comment(
            o,
            crate::prod_notes::Comment {
                target: *target,
                author: by.name.to_string(),
                at: by.at,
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
/// it partially installed, both installed. Once it is installed, the next open connection of
/// the filtered list is the one to open.
pub fn install(
    o: &mut Order,
    index: usize,
    end: Option<End>,
    filter: &ConnectionFilter,
) -> Result<Option<ItemRef>, String> {
    let r = wire_ref(index);
    unlocked(o, r)?;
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
    let list = connection_rows(o, filter);
    let after = list.partition_point(|k| *k <= index);
    Ok(list[after..]
        .iter()
        .chain(&list[..after])
        .copied()
        .map(wire_ref)
        .find(|r| to_do(o, *r)))
}

/// The connection points two or more connections share, each with its number (BLD-040: each
/// has a colour of its own).
pub fn shared_points(o: &Order) -> BTreeMap<&str, usize> {
    let mut uses: BTreeMap<&str, usize> = BTreeMap::new();
    for w in &o.data.connections {
        for p in [w.from.as_str(), w.to.as_str()] {
            if !p.is_empty() {
                *uses.entry(p).or_default() += 1;
            }
        }
    }
    uses.into_iter()
        .filter(|(_, n)| *n >= 2)
        .enumerate()
        .map(|(number, (p, _))| (p, number))
        .collect()
}

/// The daisy chain each connection is in (BLD-040): the number of the shared point at its
/// source, else at its target; a connection on no shared point is in none.
pub fn chain_colors(o: &Order) -> Vec<Option<usize>> {
    let shared = shared_points(o);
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
    /// The daisy chain, by its number (BLD-040).
    #[serde(default)]
    pub chain: Option<usize>,
}

impl ConnectionFilter {
    /// Whether the daisy chains' colours show under it (BLD-040): any other filter than the
    /// chain's own hides them.
    pub fn keeps_chain_colours(&self) -> bool {
        *self
            == ConnectionFilter {
                chain: self.chain,
                scope: self.scope,
                direction: self.direction,
                ..ConnectionFilter::default()
            }
    }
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
            let chain_ok = f.chain.is_none_or(|c| chains[*k] == Some(c));
            kind_ok && potential_ok && text_ok && place_ok && chain_ok
        })
        .collect()
}

/// Whether property `property` of the order's `step` can be edited (BLD-038): the
/// administrator turned editing on, the order comes from a spreadsheet, and the property is
/// neither locked nor one the program sets.
pub fn editable(o: &Order, workflow: &Workflow, step: WorkStep, property: &str) -> bool {
    workflow.edit_properties
        && o.data.project.is_empty()
        && settable(o, step, property)
        && !workflow
            .rules(step)
            .is_some_and(|r| r.locked.iter().any(|p| p == property))
}

/// Whether `property` of an item of `step` is a value a person gives, not one that names the
/// item in the order or that the program derives.
fn settable(o: &Order, step: WorkStep, property: &str) -> bool {
    use crate::prod_schemes::{properties, settable_properties};
    if properties(step).contains(&property) {
        return settable_properties(step).any(|p| p == property);
    }
    step != WorkStep::Modifications && o.data.columns.iter().any(|c| c == property)
}

/// The properties the edit dialog lists for `step`: the step's own that a person gives, and
/// the spreadsheet's further columns.
pub fn edit_properties(o: &Order, step: WorkStep) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for p in crate::prod_schemes::settable_properties(step)
        .map(|p| p.to_string())
        .chain(o.data.columns.iter().cloned())
    {
        if settable(o, step, &p) && !out.contains(&p) {
            out.push(p);
        }
    }
    out
}

/// Whether an edit changed item `r` (BLD-038: the marker).
pub fn edited(o: &Order, r: ItemRef) -> bool {
    o.history.iter().any(|c| c.item == r)
}

/// Writes `value` into `property` of item `r`; the old value.
fn write(o: &mut Order, r: ItemRef, property: &str, value: &str) -> Result<String, String> {
    let old = crate::prod_schemes::value(o, r.step, r.index, property);
    let missing = || format!("The order has no item {}", r.key());
    let slot = match r.step {
        WorkStep::RailsAndDucts => {
            let x = o.data.rails.get_mut(r.index).ok_or_else(missing)?;
            match property {
                "Length" => {
                    x.length = value
                        .trim()
                        .replace(',', ".")
                        .parse()
                        .ok()
                        .filter(|l: &f64| l.is_finite() && *l >= 0.0)
                        .ok_or_else(|| format!("{value} is no length"))?;
                    return Ok(old);
                }
                "Location" => &mut x.enclosure,
                other => x.extra.entry(other.to_string()).or_default(),
            }
        }
        WorkStep::Components => {
            let x = o.data.components.get_mut(r.index).ok_or_else(missing)?;
            match property {
                "Mounted on" => &mut x.rail,
                "Location" => &mut x.enclosure,
                "Part number" => &mut x.part,
                "Description" => &mut x.description,
                other => x.extra.entry(other.to_string()).or_default(),
            }
        }
        WorkStep::Connections => {
            let x = o.data.connections.get_mut(r.index).ok_or_else(missing)?;
            match property {
                "Designation" => &mut x.designation,
                "Colour" => &mut x.color,
                "Cross-section" => &mut x.cross_section,
                "Potential" => &mut x.potential,
                "Cable" => &mut x.cable,
                other => x.extra.entry(other.to_string()).or_default(),
            }
        }
        WorkStep::Modifications => return Err(missing()),
    };
    *slot = value.to_string();
    Ok(old)
}

/// Sets `property` of `items` to `value` (BLD-038): refused where it is not editable, outside
/// the property's value range or on an item locked by someone else, and then nothing changes;
/// each change goes to the history, which marks the item.
pub fn edit(
    o: &mut Order,
    by: Worker<'_>,
    items: &[ItemRef],
    property: &str,
    value: &str,
) -> Result<(), String> {
    for r in items {
        if !editable(o, by.workflow, r.step, property) {
            return Err(format!("{property} cannot be edited in this order"));
        }
        if let Some(range) = by
            .workflow
            .rules(r.step)
            .and_then(|x| x.ranges.get(property))
            && !range.is_empty()
            && !range.iter().any(|v| v == value)
        {
            return Err(format!("{value} is not offered for {property}"));
        }
        if state(o, *r).is_none() {
            return Err(format!("The order has no item {}", r.key()));
        }
        locked_by_other(o, by.account, *r)?;
    }
    for r in items {
        if crate::prod_schemes::value(o, r.step, r.index, property) == value {
            continue;
        }
        let old = write(o, *r, property, value)?;
        o.history.push(Change {
            item: *r,
            property: property.to_string(),
            old,
            new: value.to_string(),
            account: by.account.to_string(),
            at: by.at,
        });
    }
    Ok(())
}

/// Adds an element to `step` with properties `values` (BLD-038, BLD-046: "add new elements"),
/// open; it. For spreadsheet orders with the advanced setting on; the locks on properties do
/// not apply to it. A cable's conductors come from the cable, so none is added.
pub fn add(
    o: &mut Order,
    by: Worker<'_>,
    step: WorkStep,
    values: &BTreeMap<String, String>,
) -> Result<ItemRef, String> {
    if !by.workflow.add_elements {
        return Err("Adding elements is switched off".into());
    }
    if !o.data.project.is_empty() {
        return Err("Elements are added only to orders from a spreadsheet".into());
    }
    let v = |k: &str| {
        values
            .get(k)
            .map(|x| x.trim().to_string())
            .unwrap_or_default()
    };
    let need = |k: &str| {
        Some(v(k))
            .filter(|x| !x.is_empty())
            .ok_or_else(|| format!("Give the {}", k.to_lowercase()))
    };
    let taken = |tag: &str| Err(format!("The order has {tag} already"));
    let index = match step {
        WorkStep::RailsAndDucts => {
            let designation = need("Designation")?;
            if o.data.rails.iter().any(|r| r.designation == designation) {
                return taken(&designation);
            }
            o.data.rails.push(crate::prod_order::Rail {
                designation,
                kind: if v("Type").eq_ignore_ascii_case("duct") {
                    crate::prod_order::RailKind::Duct
                } else {
                    crate::prod_order::RailKind::Rail
                },
                length: 0.0,
                enclosure: String::new(),
                state: WorkState::Open,
                extra: BTreeMap::new(),
            });
            o.data.rails.len() - 1
        }
        WorkStep::Components => {
            let device_tag = need("Device tag")?;
            if o.data.components.iter().any(|c| c.device_tag == device_tag) {
                return taken(&device_tag);
            }
            o.data.components.push(crate::prod_order::Component {
                device_tag,
                ..Default::default()
            });
            o.data.components.len() - 1
        }
        WorkStep::Connections => {
            let (from, to) = (need("Source")?, need("Target")?);
            if !v("Cable").is_empty() {
                return Err("A cable gets no further connections".into());
            }
            o.data.connections.push(crate::prod_order::Wire {
                from,
                to,
                ..Default::default()
            });
            o.data.connections.len() - 1
        }
        WorkStep::Modifications => return Err("Modifications come from an update".into()),
    };
    let r = ItemRef { step, index };
    for (k, x) in values {
        if settable(o, step, k)
            && !x.trim().is_empty()
            && let Err(e) = write(o, r, k, x.trim())
        {
            match step {
                WorkStep::RailsAndDucts => drop(o.data.rails.pop()),
                WorkStep::Components => drop(o.data.components.pop()),
                _ => drop(o.data.connections.pop()),
            }
            return Err(e);
        }
    }
    Ok(r)
}

fn locked_message(o: &Order, r: ItemRef, who: &str) -> String {
    let name = o.people.get(who).map(String::as_str).unwrap_or(who);
    format!(
        "{} is locked by {name}",
        crate::prod_notes::item_label(o, r)
    )
}

/// Refuses a locked item, whoever locked it (BLD-037: neither installed nor not installed
/// until it is unlocked).
fn unlocked(o: &Order, r: ItemRef) -> Result<(), String> {
    match o.locks.get(&r.key()) {
        Some(who) => Err(locked_message(o, r, who)),
        None => Ok(()),
    }
}

/// Refuses an item someone else locked.
pub(crate) fn locked_by_other(o: &Order, account: &str, r: ItemRef) -> Result<(), String> {
    match o.locks.get(&r.key()).filter(|w| w.as_str() != account) {
        Some(who) => Err(locked_message(o, r, who)),
        None => Ok(()),
    }
}

/// Whether item `r` waits to be installed: open and not locked.
fn to_do(o: &Order, r: ItemRef) -> bool {
    state(o, r) == Some(WorkState::Open) && !o.locks.contains_key(&r.key())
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

/// Item `r` and those grouped with it (BLD-036).
pub fn grouped(o: &Order, r: ItemRef) -> Vec<ItemRef> {
    let Some(n) = o.groups.get(&r.key()) else {
        return vec![r];
    };
    (0..o.data.components.len())
        .map(|index| ItemRef {
            step: WorkStep::Components,
            index,
        })
        .filter(|x| o.groups.get(&x.key()) == Some(n))
        .collect()
}

/// Groups terminals `items`, or dissolves the groups they are in (BLD-036): only terminals of
/// one strip that stand side by side and are the same part.
pub fn group(o: &mut Order, items: &[ItemRef], on: bool) -> Result<(), String> {
    let mut all: Vec<ItemRef> = items.iter().flat_map(|r| grouped(o, *r)).collect();
    all.sort_by_key(|r| r.index);
    all.dedup();
    if !on {
        for r in all {
            o.groups.remove(&r.key());
        }
        return Ok(());
    }
    if all.len() < 2 {
        return Err("Mark the terminals to group".into());
    }
    let terminal = |r: &ItemRef| {
        o.data
            .components
            .get(r.index)
            .filter(|c| r.step == WorkStep::Components && !c.strip.is_empty())
            .ok_or("Only terminals of a strip are grouped")
    };
    let first = terminal(&all[0])?;
    for r in &all {
        let c = terminal(r)?;
        if c.strip != first.strip || c.part != first.part {
            return Err("Only terminals of one strip with the same part are grouped".into());
        }
    }
    let strip = &strips(o)[&first.strip];
    let place = strip.iter().position(|k| *k == all[0].index).unwrap_or(0);
    if !all
        .iter()
        .map(|r| r.index)
        .eq(strip[place..].iter().copied().take(all.len()))
    {
        return Err("Only terminals side by side are grouped".into());
    }
    let n = o.groups.values().max().map_or(0, |n| n + 1);
    o.groups.extend(all.iter().map(|r| (r.key(), n)));
    Ok(())
}

/// Sets items `items`, and what is grouped with them, to `state` (BLD-035: bulk status
/// change), refused when any is locked; nothing changes then.
pub fn set_states(o: &mut Order, items: &[ItemRef], state: WorkState) -> Result<(), String> {
    let items: Vec<ItemRef> = items.iter().flat_map(|r| grouped(o, *r)).collect();
    for r in &items {
        unlocked(o, *r)?;
        // Checked up front so a missing item changes nothing either.
        if self::state(o, *r).is_none() {
            return Err(format!("The order has no item {}", r.key()));
        }
    }
    for r in &items {
        *state_mut(o, *r)? = state;
        // A connection's ends follow what is set for the whole.
        if r.step == WorkStep::Connections
            && let Some(w) = o.data.connections.get_mut(r.index)
        {
            let on = !matches!(state, WorkState::Open | WorkState::Removed);
            (w.source_done, w.target_done) = (on, on);
        }
    }
    Ok(())
}

/// Locks or unlocks item `r` for `account` (BLD-035); someone else's lock stays.
pub fn set_lock(o: &mut Order, account: &str, r: ItemRef, lock: bool) -> Result<(), String> {
    if self::state(o, r).is_none() {
        return Err(format!("The order has no item {}", r.key()));
    }
    locked_by_other(o, account, r)?;
    let key = r.key();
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
pub fn click(o: &mut Order, r: ItemRef, filter: &Filter) -> Result<Option<ItemRef>, String> {
    let now = state(o, r).ok_or_else(|| format!("The order has no item {}", r.key()))?;
    let next_state = if now == WorkState::Open {
        WorkState::Done
    } else {
        WorkState::Open
    };
    set_states(o, &[r], next_state)?;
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
        .find(|x| to_do(o, *x)))
}

/// A node of the multi view (BLD-036): a rail, or a door or panel, and the components on it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RailNode {
    /// The rail's index; none for a door or panel.
    pub rail: Option<usize>,
    /// What the components are mounted on; empty for those mounted on nothing known.
    pub on: String,
    pub components: Vec<usize>,
}

/// The multi view: each rail with the components on it, then the doors and panels, then
/// what is on none.
pub fn by_rail(o: &Order) -> Vec<RailNode> {
    let d = &o.data;
    let mut nodes: Vec<RailNode> = (0..d.rails.len())
        .map(|k| RailNode {
            rail: Some(k),
            on: d.rails[k].designation.clone(),
            components: (0..d.components.len())
                .filter(|c| d.components[*c].rail == d.rails[k].designation)
                .collect(),
        })
        .collect();
    let mut others: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    for (k, c) in d.components.iter().enumerate() {
        if !d.rails.iter().any(|r| r.designation == c.rail) {
            others.entry(&c.rail).or_default().push(k);
        }
    }
    // The empty name sorts first and is shown last.
    let loose = others.remove("");
    nodes.extend(
        others
            .into_iter()
            .chain(loose.map(|l| ("", l)))
            .map(|(on, components)| RailNode {
                rail: None,
                on: on.to_string(),
                components,
            }),
    );
    nodes
}

/// Sets a rail node to `state` (BLD-036 AC): the rail and every component it carries.
pub fn set_rail_node(o: &mut Order, rail: usize, state: WorkState) -> Result<(), String> {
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
    set_states(o, &items, state)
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
            page: String::new(),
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
            groups: Default::default(),
            history: Vec::new(),
            instructions: Vec::new(),
            comments: Vec::new(),
            tags: BTreeMap::new(),
            activity: Vec::new(),
            people: BTreeMap::new(),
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
        assert_eq!(click(&mut o, r(0), &all).unwrap(), Some(r(1)));
        assert_eq!(o.data.rails[0].state, WorkState::Done);
        // In one enclosure the list skips the others; after the last it wraps.
        let a1 = Filter {
            enclosure: Some("+A1".into()),
            mounting_site: None,
        };
        assert_eq!(click(&mut o, r(1), &a1).unwrap(), None);
        // Clicked again it is open again; the next open one after it is rail 3.
        assert_eq!(click(&mut o, r(1), &all).unwrap(), Some(r(2)));
        assert_eq!(o.data.rails[1].state, WorkState::Open);
        assert_eq!(rows(&o, WorkStep::RailsAndDucts, &a1), [0, 1]);
        // A lock keeps others out.
        set_lock(&mut o, "bob", r(2), true).unwrap();
        assert!(click(&mut o, r(2), &all).unwrap_err().contains("bob"));
        assert_eq!(
            click(&mut o, r(0), &all).unwrap(),
            Some(r(1)),
            "a locked item is not the next"
        );
        click(&mut o, r(0), &all).unwrap();
        assert!(set_lock(&mut o, "ann", r(2), false).is_err());
        set_lock(&mut o, "bob", r(2), false).unwrap();
        click(&mut o, r(2), &all).unwrap();
        assert!(set_states(&mut o, &[r(9)], WorkState::Done).is_err());
    }

    #[test]
    fn terminals_side_by_side_are_grouped_and_worked_as_one() {
        // BLD-036: only adjacent components with the same part number.
        let mut o = order();
        let mut t = o.data.components[0].clone();
        t.strip = "-X9".into();
        t.part = "UT 4".into();
        t.state = WorkState::Open;
        let from = o.data.components.len();
        for (n, part) in [(1, "UT 4"), (2, "UT 4"), (3, "UT 4"), (4, "UT 6")] {
            t.device_tag = format!("-X9:{n}");
            t.part = part.into();
            o.data.components.push(t.clone());
        }
        let at = |k: usize| ItemRef {
            step: WorkStep::Components,
            index: from + k,
        };
        assert!(group(&mut o, &[at(0)], true).is_err(), "one alone");
        assert!(
            group(&mut o, &[at(0), at(2)], true).is_err(),
            "not adjacent"
        );
        assert!(group(&mut o, &[at(2), at(3)], true).is_err(), "other part");
        group(&mut o, &[at(1), at(0)], true).unwrap();
        click(&mut o, at(0), &Filter::default()).unwrap();
        assert_eq!(state(&o, at(1)), Some(WorkState::Done));
        assert_eq!(state(&o, at(2)), Some(WorkState::Open));
        group(&mut o, &[at(1)], false).unwrap();
        assert!(o.groups.is_empty());
    }

    #[test]
    fn a_door_is_a_node_of_the_multi_view() {
        // BLD-036: hierarchical by rail or door.
        let mut o = order();
        o.data.components[0].rail = "Door 1".into();
        let nodes = by_rail(&o);
        let door = nodes.iter().find(|n| n.on == "Door 1").unwrap();
        assert_eq!((door.rail, door.components.as_slice()), (None, &[0][..]));
    }

    #[test]
    fn a_rail_node_marks_every_child() {
        // BLD-036 AC: in the multi view, installed on a rail node marks its components.
        let mut o = order();
        let nodes = by_rail(&o);
        assert_eq!(nodes[1].components, [1, 2]);
        assert_eq!(nodes.last().unwrap().rail, None, "the motor is on no rail");
        set_rail_node(&mut o, 1, WorkState::Done).unwrap();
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
        assert!(set_rail_node(&mut o, 0, WorkState::Done).is_err());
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
            route: None,
            ends: [None, None],
            page: String::new(),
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
        let next = install(&mut o, 0, Some(End::Source), &ConnectionFilter::default()).unwrap();
        assert_eq!(next, None);
        assert_eq!(o.data.connections[0].state, WorkState::Partial);
        let next = install(&mut o, 0, Some(End::Target), &ConnectionFilter::default()).unwrap();
        assert_eq!(o.data.connections[0].state, WorkState::Done);
        assert_eq!(next, Some(wire_ref(1)));
        // The whole connection at once.
        install(&mut o, 3, None, &ConnectionFilter::default()).unwrap();
        assert!(o.data.connections[3].source_done && o.data.connections[3].target_done);
        set_lock(&mut o, "bob", wire_ref(1), true).unwrap();
        assert!(install(&mut o, 1, None, &ConnectionFilter::default()).is_err());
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
    fn the_next_connection_is_the_next_of_the_filtered_list() {
        // BLD-037: with the wires filtered, the cable between them does not open.
        let mut o = wired();
        o.data.connections[1].kind = ConnectionKind::Cable;
        let wires = ConnectionFilter {
            kind: Some(ConnectionKind::Wire),
            ..ConnectionFilter::default()
        };
        assert_eq!(install(&mut o, 0, None, &wires).unwrap(), Some(wire_ref(3)));
        assert_eq!(install(&mut o, 3, None, &wires).unwrap(), None);
    }

    fn by(workflow: &Workflow) -> Worker<'_> {
        Worker {
            account: "ann",
            name: "Ann",
            at: 7,
            workflow,
        }
    }

    #[test]
    fn a_locked_property_cannot_be_edited() {
        // BLD-038 AC: the edit dialog shows a locked property read-only.
        const C: WorkStep = WorkStep::Connections;
        let mut o = wired();
        let mut w = Workflow::default();
        assert!(!editable(&o, &w, C, "Colour"), "editing is off");
        w.edit_properties = true;
        w.edit_rules.insert(
            C,
            crate::prod_schemes::EditRules {
                ranges: BTreeMap::from([("Colour".into(), vec!["BK".into(), "BU".into()])]),
                locked: vec!["Cross-section".into()],
            },
        );
        assert!(editable(&o, &w, C, "Colour"));
        assert!(!editable(&o, &w, C, "Cross-section"));
        assert!(!editable(&o, &w, C, "Source"), "it names the connection");
        assert!(edit(&mut o, by(&w), &[wire_ref(0)], "Cross-section", "2.5").is_err());
        assert!(
            edit(&mut o, by(&w), &[wire_ref(0)], "Colour", "RD").is_err(),
            "out of range"
        );
        edit(&mut o, by(&w), &[wire_ref(0), wire_ref(3)], "Colour", "BU").unwrap();
        assert!(edited(&o, wire_ref(0)) && !edited(&o, wire_ref(1)));
        assert_eq!(o.history.len(), 2);
        assert_eq!(
            (
                o.history[0].old.as_str(),
                o.history[0].new.as_str(),
                o.history[0].at
            ),
            ("BK", "BU", 7)
        );
        // The rules are the step's own; a rail's length is a number.
        edit(&mut o, by(&w), &[r(0)], "Length", "400,5").unwrap();
        assert_eq!(o.data.rails[0].length, 400.5);
        assert!(edit(&mut o, by(&w), &[r(0)], "Length", "long").is_err());
        // An order from a project is not edited.
        o.data.project = "Plant".into();
        assert!(!editable(&o, &w, C, "Colour"));
    }

    #[test]
    fn new_elements_need_the_advanced_setting_and_what_names_them() {
        // BLD-046: "add new elements"; BLD-037: none for a cable.
        let mut o = wired();
        let mut w = Workflow::default();
        let values = |p: &[(&str, &str)]| -> BTreeMap<String, String> {
            p.iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect()
        };
        let wire = values(&[("Source", "-K1:14"), ("Target", "-X1:2"), ("Colour", "BU")]);
        assert!(add(&mut o, by(&w), WorkStep::Connections, &wire).is_err());
        w.add_elements = true;
        w.edit_rules
            .entry(WorkStep::Connections)
            .or_default()
            .locked = vec!["Colour".into()];
        let new = add(&mut o, by(&w), WorkStep::Connections, &wire).unwrap();
        assert_eq!(new, wire_ref(4));
        assert_eq!(
            o.data.connections[4].color, "BU",
            "locks spare new elements"
        );
        let half = values(&[("Source", "-K1:14")]);
        assert!(add(&mut o, by(&w), WorkStep::Connections, &half).is_err());
        let conductor = values(&[("Source", "-K1:14"), ("Target", "-X1:2"), ("Cable", "-W1")]);
        assert!(add(&mut o, by(&w), WorkStep::Connections, &conductor).is_err());
        let twice = values(&[("Device tag", "-K1")]);
        assert!(add(&mut o, by(&w), WorkStep::Components, &twice).is_err());
        let bad = values(&[("Designation", "R9"), ("Length", "long")]);
        assert!(add(&mut o, by(&w), WorkStep::RailsAndDucts, &bad).is_err());
        assert_eq!(o.data.rails.len(), 3, "nothing half added");
    }

    #[test]
    fn a_modification_is_worked_off() {
        // BLD-030: the Modifications step empties as its rows are done.
        use crate::prod_order::{Modification, ModificationKind};
        let mut o = order();
        o.modification_mode = true;
        o.modifications = vec![Modification {
            step: WorkStep::Components,
            item: "-K9".into(),
            kind: ModificationKind::Uninstall,
            to: String::new(),
            done: false,
        }];
        assert!(o.work_steps().contains(&WorkStep::Modifications));
        let w = Workflow::default();
        let done = |index| WorkAction::Modification { index, done: true };
        assert!(apply(&mut o, by(&w), &done(1)).is_err());
        apply(&mut o, by(&w), &done(0)).unwrap();
        assert!(!o.work_steps().contains(&WorkStep::Modifications));
    }
}
