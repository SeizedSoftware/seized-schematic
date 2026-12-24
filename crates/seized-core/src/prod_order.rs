//! Production orders (T12.11, ADR-0213; spec BLD-028, BLD-029): what an order holds (rails
//! and ducts, components, connections, each with its work state), built from a project or from
//! the spreadsheet template, the order's derived status, and series of orders.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::prod_work::ItemRef;

/// The most orders one series creates (BLD-029).
pub const MAX_SERIES: usize = 30;

/// Seconds after the last edit an order in progress counts as idle (BLD-028: two days).
pub const IDLE_AFTER: i64 = 2 * 24 * 3600;

/// Where the work on one item stands.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkState {
    #[default]
    Open,
    /// Installed, placed or wired.
    Done,
    /// A connection checked and found right (BLD-037).
    Checked,
    /// A connection checked and found wrong.
    Faulty,
    /// Installed, waiting for a check (BLD-035).
    ToBeChecked,
    /// Taken out.
    Removed,
    /// To be taken out (an update removed it).
    MustUninstall,
    /// One end of a connection installed (BLD-037).
    Partial,
}

/// What a connection is (BLD-037).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConnectionKind {
    #[default]
    Wire,
    WireJumper,
    Cable,
    Tube,
}

/// What a length item is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RailKind {
    Rail,
    Duct,
}

/// A mounting rail or wire duct of an order.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Rail {
    pub designation: String,
    pub kind: RailKind,
    /// mm.
    pub length: f64,
    pub enclosure: String,
    #[serde(default)]
    pub state: WorkState,
    #[serde(default)]
    pub extra: BTreeMap<String, String>,
}

/// A component (device) of an order.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Component {
    pub device_tag: String,
    pub part: String,
    #[serde(default)]
    pub description: String,
    pub enclosure: String,
    /// The layout space it is placed in, if any.
    #[serde(default)]
    pub mounting_site: String,
    /// The rail (or duct) it is mounted on, if any: the multi view's parent (BLD-036).
    #[serde(default)]
    pub rail: String,
    /// The terminal strip it belongs to, for a terminal (BLD-036).
    #[serde(default)]
    pub strip: String,
    /// Its part's GTIN, for the search; never displayed (BLD-036).
    #[serde(default)]
    pub gtin: String,
    /// The id of the schematic page it is drawn on, one of [`OrderData::pages`].
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub page: String,
    #[serde(default)]
    pub state: WorkState,
    #[serde(default)]
    pub extra: BTreeMap<String, String>,
}

/// A connection (wire) of an order.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Wire {
    pub designation: String,
    pub from: String,
    pub to: String,
    #[serde(default)]
    pub color: String,
    #[serde(default)]
    pub cross_section: String,
    #[serde(default)]
    pub kind: ConnectionKind,
    /// The cable it is a conductor of.
    #[serde(default)]
    pub cable: String,
    #[serde(default)]
    pub potential: String,
    /// The enclosures its ends are in (BLD-037 filters).
    #[serde(default)]
    pub from_enclosure: String,
    #[serde(default)]
    pub to_enclosure: String,
    /// Which ends are installed (BLD-037).
    #[serde(default)]
    pub source_done: bool,
    #[serde(default)]
    pub target_done: bool,
    /// The wire-fabrication machine's holder it is in (BLD-048).
    #[serde(default)]
    pub holder: String,
    /// Where it runs in the 3D mounting layout, once routed (BLD-042).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub route: Option<Route3d>,
    /// The id of the schematic page its source is drawn on, one of [`OrderData::pages`].
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub page: String,
    /// Its connection points in the 3D mounting layout, source and target (BLD-037).
    #[serde(default)]
    pub ends: [Option<Point3d>; 2],
    #[serde(default)]
    pub state: WorkState,
    #[serde(default)]
    pub extra: BTreeMap<String, String>,
}

/// What an order holds (BLD-029).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct OrderData {
    /// The project it was built from; empty for a spreadsheet.
    #[serde(default)]
    pub project: String,
    #[serde(default)]
    pub rails: Vec<Rail>,
    #[serde(default)]
    pub components: Vec<Component>,
    #[serde(default)]
    pub connections: Vec<Wire>,
    /// A spreadsheet's extra columns, shown as table columns in the work areas.
    #[serde(default)]
    pub columns: Vec<String>,
    /// The 3D mounting layout as boxes (BLD-042); empty without 3D data.
    #[serde(default)]
    pub layout: Vec<Box3d>,
    /// What is drilled into its surfaces (BLD-035, BLD-042).
    #[serde(default)]
    pub holes: Vec<Hole3d>,
    /// The schematic pages its items are drawn on (BLD-036, BLD-037).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pages: Vec<OrderPage>,
}

/// A schematic page the workshop can look at.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct OrderPage {
    /// The page's id in the project.
    pub id: String,
    pub name: String,
    /// The hash of its picture (PNG), kept on the server beside the 3D models; empty when
    /// nobody drew it, as in an order read from a project backup.
    #[serde(default)]
    pub picture: String,
}

/// What a box of the production 3D view is (BLD-042).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BoxKind {
    Enclosure,
    Panel,
    Rail,
    Duct,
    /// An electrical item.
    Device,
}

/// An item of the 3D mounting layout as a box in its layout space (BLD-042), with the work
/// list item it is.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Box3d {
    pub kind: BoxKind,
    pub label: String,
    /// The layout space it is in.
    pub space: String,
    pub min: [f64; 3],
    pub max: [f64; 3],
    /// The work list item: the step and its index.
    #[serde(default)]
    pub item: Option<(WorkStep, usize)>,
    /// The part's own 3D model; without one the box itself is drawn.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<ModelAt>,
}

impl OrderData {
    /// The hashes of the 3D models its layout draws, each once.
    pub fn models(&self) -> std::collections::BTreeSet<&str> {
        self.layout
            .iter()
            .filter_map(|b| b.model.as_ref())
            .map(|m| m.hash.as_str())
            .collect()
    }
}

/// A stored 3D model placed in a layout space. The order names it by its content's hash; the
/// server keeps the models themselves, which many orders share.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModelAt {
    pub hash: String,
    /// The translation, mm.
    pub at: [f64; 3],
    /// The rotation before it, a unit quaternion (w, x, y, z).
    pub turn: [f64; 4],
}

/// A point of a layout space, mm.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Point3d {
    pub space: String,
    pub at: [f64; 3],
}

/// A routed connection's way through a layout space.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Route3d {
    pub space: String,
    pub points: Vec<[f64; 3]>,
    /// The wire's outside diameter, 0 when its part does not say.
    pub diameter: f64,
}

/// A hole of a drilling pattern or a cut-out, from one side of its surface to the other.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Hole3d {
    pub space: String,
    pub from: [f64; 3],
    pub to: [f64; 3],
    pub diameter: f64,
    /// The rail, duct or component it is for; none for a cut-out of the surface itself.
    #[serde(default)]
    pub item: Option<(WorkStep, usize)>,
}

/// The spreadsheet template's header (BLD-029): its columns in this order, further columns
/// after them.
pub const TEMPLATE_HEADER: [&str; 11] = [
    "Kind",
    "Designation",
    "Part number",
    "Description",
    "Enclosure",
    "Mounting site",
    "From",
    "To",
    "Length",
    "Colour",
    "Cross-section",
];

/// The spreadsheet template's rows: the header and an example row per kind.
pub fn template() -> Vec<Vec<String>> {
    let row = |cells: [&str; 11]| cells.iter().map(|c| c.to_string()).collect();
    vec![
        row(TEMPLATE_HEADER),
        row(["Rail", "R1", "", "", "+CAB", "", "", "", "500", "", ""]),
        row(["Duct", "D1", "", "", "+CAB", "", "", "", "500", "", ""]),
        row([
            "Component",
            "-K1",
            "CON-9A",
            "Contactor",
            "+CAB",
            "",
            "",
            "",
            "",
            "",
            "",
        ]),
        row([
            "Connection",
            "W1",
            "",
            "",
            "",
            "",
            "-K1:A1",
            "-X1:1",
            "",
            "BK",
            "1.5",
        ]),
    ]
}

/// The order data of spreadsheet rows `rows` (BLD-029): the template's header first, its
/// columns kept in order (otherwise the upload fails), further columns extra fields; a row
/// per item by its kind. Empty rows are skipped.
pub fn from_rows(rows: &[Vec<String>]) -> Result<OrderData, String> {
    let header = rows.first().ok_or("The spreadsheet is empty")?;
    let cell = |r: &[String], k: usize| r.get(k).map(|c| c.trim().to_string()).unwrap_or_default();
    for (k, want) in TEMPLATE_HEADER.iter().enumerate() {
        if !cell(header, k).eq_ignore_ascii_case(want) {
            return Err(format!(
                "The spreadsheet does not follow the template: column {} is {:?}, not {want}",
                k + 1,
                cell(header, k)
            ));
        }
    }
    let columns: Vec<String> = (TEMPLATE_HEADER.len()..header.len())
        .map(|k| cell(header, k))
        .filter(|c| !c.is_empty())
        .collect();
    let mut data = OrderData {
        columns: columns.clone(),
        ..OrderData::default()
    };
    for (n, r) in rows.iter().enumerate().skip(1) {
        if r.iter().all(|c| c.trim().is_empty()) {
            continue;
        }
        let extra: BTreeMap<String, String> = columns
            .iter()
            .enumerate()
            .map(|(k, c)| (c.clone(), cell(r, TEMPLATE_HEADER.len() + k)))
            .filter(|(_, v)| !v.is_empty())
            .collect();
        let number = |t: String| -> Result<f64, String> {
            if t.is_empty() {
                return Ok(0.0);
            }
            t.replace(',', ".")
                .parse()
                .map_err(|_| format!("Row {}: the length {t} is no number", n + 1))
        };
        match cell(r, 0).to_lowercase().as_str() {
            kind @ ("rail" | "duct") => data.rails.push(Rail {
                designation: cell(r, 1),
                kind: if kind == "rail" {
                    RailKind::Rail
                } else {
                    RailKind::Duct
                },
                length: number(cell(r, 8))?,
                enclosure: cell(r, 4),
                state: WorkState::Open,
                extra,
            }),
            "component" => {
                // Further columns a workshop's spreadsheet may carry for the work steps.
                let mut extra = extra;
                let mut take = |k: &str| extra.remove(k).unwrap_or_default();
                let (rail, strip, gtin) = (take("Rail"), take("Strip"), take("GTIN"));
                data.components.push(Component {
                    device_tag: cell(r, 1),
                    part: cell(r, 2),
                    description: cell(r, 3),
                    enclosure: cell(r, 4),
                    mounting_site: cell(r, 5),
                    rail,
                    strip,
                    page: String::new(),
                    gtin,
                    state: WorkState::Open,
                    extra,
                })
            }
            "connection" => {
                let mut extra = extra;
                let mut take = |k: &str| extra.remove(k).unwrap_or_default();
                let kind = match take("Type").to_lowercase().as_str() {
                    "jumper" | "wire jumper" => ConnectionKind::WireJumper,
                    "cable" => ConnectionKind::Cable,
                    "tube" => ConnectionKind::Tube,
                    _ => ConnectionKind::Wire,
                };
                let (cable, potential) = (take("Cable"), take("Potential"));
                let (from_enclosure, to_enclosure) = (take("From enclosure"), take("To enclosure"));
                data.connections.push(Wire {
                    route: None,
                    ends: [None, None],
                    page: String::new(),
                    designation: cell(r, 1),
                    from: cell(r, 6),
                    to: cell(r, 7),
                    color: cell(r, 9),
                    cross_section: cell(r, 10),
                    kind,
                    cable,
                    potential,
                    from_enclosure,
                    to_enclosure,
                    source_done: false,
                    target_done: false,
                    holder: String::new(),
                    state: WorkState::Open,
                    extra,
                })
            }
            other => {
                return Err(format!(
                    "Row {}: the kind {other:?} is none of Rail, Duct, Component, Connection",
                    n + 1
                ));
            }
        }
    }
    Ok(data)
}

/// An order's status in the overview (BLD-028).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OrderStatus {
    /// Nothing done yet.
    Created,
    InProgress,
    /// In progress, last edited two or more days ago.
    Idle,
    /// Everything mounted and wired, the wiring not checked.
    MountedUnchecked,
    CheckMode,
    CheckedOk,
    CheckedWithErrors,
}

impl OrderData {
    /// The status of an order holding this, in check mode or not, last edited at `edited`, at
    /// time `now` (seconds since 1970).
    pub fn status(&self, check_mode: bool, edited: i64, now: i64) -> OrderStatus {
        if check_mode {
            return OrderStatus::CheckMode;
        }
        let states: Vec<WorkState> = self
            .rails
            .iter()
            .map(|r| r.state)
            .chain(self.components.iter().map(|c| c.state))
            .collect();
        let wires: Vec<WorkState> = self.connections.iter().map(|w| w.state).collect();
        let checked = |s: &WorkState| matches!(s, WorkState::Checked | WorkState::Faulty);
        if !wires.is_empty() && wires.iter().all(checked) {
            return if wires.contains(&WorkState::Faulty) {
                OrderStatus::CheckedWithErrors
            } else {
                OrderStatus::CheckedOk
            };
        }
        let all = states.iter().chain(&wires);
        if all.clone().all(|s| *s == WorkState::Open) {
            return OrderStatus::Created;
        }
        if all.clone().all(|s| *s != WorkState::Open) {
            return OrderStatus::MountedUnchecked;
        }
        if now - edited >= IDLE_AFTER {
            OrderStatus::Idle
        } else {
            OrderStatus::InProgress
        }
    }
}

/// The names of a series of `count` orders (BLD-029): those given, the rest `base` with a
/// running number. Refused beyond [`MAX_SERIES`].
pub fn series_names(base: &str, count: usize, given: &[String]) -> Result<Vec<String>, String> {
    if count == 0 {
        return Err("A series has at least one order".into());
    }
    if count > MAX_SERIES {
        return Err(format!(
            "A series has at most {MAX_SERIES} orders, not {count}"
        ));
    }
    let base = base.trim();
    if base.is_empty() && given.len() < count {
        return Err("Name the orders".into());
    }
    Ok((0..count)
        .map(|k| {
            given
                .get(k)
                .map(|n| n.trim().to_string())
                .filter(|n| !n.is_empty())
                .unwrap_or_else(|| format!("{base} {:02}", k + 1))
        })
        .collect())
}

/// An order's work steps (BLD-030, BLD-031), with their link spellings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkStep {
    RailsAndDucts,
    Components,
    Connections,
    /// What an update left to undo (modification mode).
    Modifications,
}

impl WorkStep {
    pub const ALL: [WorkStep; 4] = [
        WorkStep::RailsAndDucts,
        WorkStep::Components,
        WorkStep::Connections,
        WorkStep::Modifications,
    ];

    /// Its spelling in links and the API.
    pub fn key(self) -> &'static str {
        match self {
            WorkStep::RailsAndDucts => "rails_and_ducts",
            WorkStep::Components => "components",
            WorkStep::Connections => "connections",
            WorkStep::Modifications => "modifications",
        }
    }

    pub fn from_key(k: &str) -> Option<WorkStep> {
        WorkStep::ALL.into_iter().find(|s| s.key() == k)
    }

    /// Whether someone in this step keeps someone else out of `other` (BLD-030: the
    /// Modifications step and the other three exclude each other).
    pub fn excludes(self, other: WorkStep) -> bool {
        (self == WorkStep::Modifications) != (other == WorkStep::Modifications)
    }
}

/// What must happen to an item a newer project changed (BLD-030).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModificationKind {
    /// Gone from the project: take it out.
    Uninstall,
    /// Gone here, its part used by a new item: take it out and use it again.
    DismantleAndReuse,
    /// Still there, somewhere else: "must be moved".
    Move,
}

/// One modification: the item, what must happen and where it goes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Modification {
    pub step: WorkStep,
    /// The rail's designation, the device tag, or the connection's ends.
    pub item: String,
    pub kind: ModificationKind,
    /// For a move: where it is to go.
    #[serde(default)]
    pub to: String,
    #[serde(default)]
    pub done: bool,
}

/// What an update changed (BLD-030: the summary dialog).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct UpdateSummary {
    pub added: usize,
    pub removed: usize,
    pub moved: usize,
    pub kept: usize,
    pub modifications: Vec<Modification>,
}

fn wire_key(w: &Wire) -> (String, String) {
    if w.from <= w.to {
        (w.from.clone(), w.to.clone())
    } else {
        (w.to.clone(), w.from.clone())
    }
}

/// For each item of `new` the index of the item of `old` with the same `key`: the first with
/// the first, the second with the second, where several share a key.
fn matching<T, K: Ord>(old: &[T], new: &[T], key: impl Fn(&T) -> K) -> Vec<Option<usize>> {
    let mut by: BTreeMap<K, std::collections::VecDeque<usize>> = BTreeMap::new();
    for (k, x) in old.iter().enumerate() {
        by.entry(key(x)).or_default().push_back(k);
    }
    new.iter()
        .map(|x| by.get_mut(&key(x)).and_then(|q| q.pop_front()))
        .collect()
}

/// Which item of `old` each item of `new` is, by step: rails and ducts by kind and
/// designation, components by device tag, connections by their two ends either way round.
fn matches(old: &OrderData, new: &OrderData) -> BTreeMap<WorkStep, Vec<Option<usize>>> {
    BTreeMap::from([
        (
            WorkStep::RailsAndDucts,
            matching(&old.rails, &new.rails, |r| {
                (r.kind == RailKind::Duct, r.designation.clone())
            }),
        ),
        (
            WorkStep::Components,
            matching(&old.components, &new.components, |c| c.device_tag.clone()),
        ),
        (
            WorkStep::Connections,
            matching(&old.connections, &new.connections, wire_key),
        ),
    ])
}

/// `new` with the work of `old` carried over (BLD-030): an item in both keeps its state; one
/// only in `new` is open. An item done that is gone or has moved becomes a modification:
/// uninstall, dismantle and reuse (its part used by an added component) or move; items not
/// started are just dropped or moved.
pub fn update(old: &OrderData, new: &OrderData) -> (OrderData, UpdateSummary) {
    let mut data = new.clone();
    let mut sum = UpdateSummary::default();
    // Rails and ducts by enclosure and designation; one that changed enclosure is a move.
    for r in &mut data.rails {
        match old
            .rails
            .iter()
            .find(|o| o.designation == r.designation && o.kind == r.kind)
        {
            Some(o) => {
                r.state = o.state;
                if o.enclosure != r.enclosure {
                    sum.moved += 1;
                    if o.state != WorkState::Open {
                        sum.modifications.push(Modification {
                            step: WorkStep::RailsAndDucts,
                            item: r.designation.clone(),
                            kind: ModificationKind::Move,
                            to: r.enclosure.clone(),
                            done: false,
                        });
                    }
                } else {
                    sum.kept += 1;
                }
            }
            None => sum.added += 1,
        }
    }
    for o in &old.rails {
        if !data
            .rails
            .iter()
            .any(|r| r.designation == o.designation && r.kind == o.kind)
        {
            sum.removed += 1;
            if o.state != WorkState::Open {
                sum.modifications.push(Modification {
                    step: WorkStep::RailsAndDucts,
                    item: o.designation.clone(),
                    kind: ModificationKind::Uninstall,
                    to: String::new(),
                    done: false,
                });
            }
        }
    }
    // Components by device tag; a new enclosure or mounting site is a move.
    let added_parts: Vec<String> = data
        .components
        .iter()
        .filter(|c| !old.components.iter().any(|o| o.device_tag == c.device_tag))
        .map(|c| c.part.clone())
        .filter(|p| !p.is_empty())
        .collect();
    for c in &mut data.components {
        match old.components.iter().find(|o| o.device_tag == c.device_tag) {
            Some(o) => {
                c.state = o.state;
                if (&o.enclosure, &o.mounting_site) != (&c.enclosure, &c.mounting_site) {
                    sum.moved += 1;
                    if o.state != WorkState::Open {
                        let to = if c.mounting_site.is_empty() {
                            c.enclosure.clone()
                        } else {
                            format!("{} {}", c.enclosure, c.mounting_site)
                        };
                        sum.modifications.push(Modification {
                            step: WorkStep::Components,
                            item: c.device_tag.clone(),
                            kind: ModificationKind::Move,
                            to,
                            done: false,
                        });
                    }
                } else {
                    sum.kept += 1;
                }
            }
            None => sum.added += 1,
        }
    }
    let mut reusable = added_parts;
    for o in &old.components {
        if data.components.iter().any(|c| c.device_tag == o.device_tag) {
            continue;
        }
        sum.removed += 1;
        if o.state == WorkState::Open {
            continue;
        }
        let reuse = reusable
            .iter()
            .position(|p| *p == o.part && !o.part.is_empty());
        let kind = match reuse {
            Some(k) => {
                reusable.remove(k);
                ModificationKind::DismantleAndReuse
            }
            None => ModificationKind::Uninstall,
        };
        sum.modifications.push(Modification {
            step: WorkStep::Components,
            item: o.device_tag.clone(),
            kind,
            to: String::new(),
            done: false,
        });
    }
    // Connections by their two ends, either way round.
    let same = matching(&old.connections, &data.connections, wire_key);
    for (w, o) in data.connections.iter_mut().zip(&same) {
        match o.map(|k| &old.connections[k]) {
            Some(o) => {
                w.state = o.state;
                (w.source_done, w.target_done) = if w.from == o.from {
                    (o.source_done, o.target_done)
                } else {
                    (o.target_done, o.source_done)
                };
                w.holder.clone_from(&o.holder);
                sum.kept += 1;
            }
            None => sum.added += 1,
        }
    }
    for (k, o) in old.connections.iter().enumerate() {
        if !same.contains(&Some(k)) {
            sum.removed += 1;
            if o.state != WorkState::Open {
                sum.modifications.push(Modification {
                    step: WorkStep::Connections,
                    item: format!("{} - {}", o.from, o.to),
                    kind: ModificationKind::Uninstall,
                    to: String::new(),
                    done: false,
                });
            }
        }
    }
    (data, sum)
}

/// A link opening an order at a place (BLD-031): the server address, then login, workplace,
/// order, enclosure and work step, in that order; all but the order optional.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct DeepLink {
    pub server: String,
    pub login: Option<String>,
    pub workplace: Option<String>,
    pub order: String,
    pub enclosure: Option<String>,
    pub step: Option<WorkStep>,
}

pub(crate) fn link_escape(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

fn link_unescape(s: &str) -> Result<String, String> {
    let bytes = s.as_bytes();
    let mut out = Vec::new();
    let mut k = 0;
    while k < bytes.len() {
        match bytes[k] {
            b'%' => {
                let hex = s
                    .get(k + 1..k + 3)
                    .ok_or_else(|| format!("{s} has a broken escape"))?;
                out.push(
                    u8::from_str_radix(hex, 16).map_err(|_| format!("{s}: bad escape %{hex}"))?,
                );
                k += 3;
            }
            b'+' => {
                out.push(b' ');
                k += 1;
            }
            b => {
                out.push(b);
                k += 1;
            }
        }
    }
    String::from_utf8(out).map_err(|e| e.to_string())
}

impl DeepLink {
    /// The link's text.
    pub fn to_url(&self) -> String {
        let mut q: Vec<String> = Vec::new();
        let mut add = |k: &str, v: Option<&str>| {
            if let Some(v) = v.filter(|v| !v.is_empty()) {
                q.push(format!("{k}={}", link_escape(v)));
            }
        };
        add("login", self.login.as_deref());
        add("workplace", self.workplace.as_deref());
        add("order", Some(&self.order));
        add("enclosure", self.enclosure.as_deref());
        add("processStep", self.step.map(|s| s.key()));
        format!("{}?{}", self.server.trim_end_matches('?'), q.join("&"))
    }

    /// Reads a link (BLD-031); its parameters may come in any order, the order is needed.
    pub fn parse(url: &str) -> Result<DeepLink, String> {
        let (server, query) = url
            .split_once('?')
            .ok_or_else(|| format!("{url} names no order"))?;
        let mut l = DeepLink {
            server: server.to_string(),
            ..DeepLink::default()
        };
        for pair in query.split('&').filter(|p| !p.is_empty()) {
            let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
            let v = link_unescape(v)?;
            match k {
                "login" => l.login = Some(v),
                "workplace" => l.workplace = Some(v),
                "order" => l.order = v,
                "enclosure" => l.enclosure = Some(v),
                "processStep" => {
                    l.step = Some(
                        WorkStep::from_key(&v)
                            .filter(|s| *s != WorkStep::Modifications)
                            .ok_or_else(|| format!("{v} is no work step"))?,
                    )
                }
                other => return Err(format!("{other} is no link parameter")),
            }
        }
        if l.order.is_empty() {
            return Err(format!("{url} names no order"));
        }
        Ok(l)
    }
}

/// Where a new order's data comes from (BLD-029).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "from", rename_all = "snake_case")]
pub enum OrderSource {
    /// Built by the desktop from the open project.
    Data { data: OrderData },
    /// A project backup in data management.
    Item { id: String },
    /// The rows of a spreadsheet following the template.
    Rows { rows: Vec<Vec<String>> },
}

/// A request for one order.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NewOrder {
    pub name: String,
    pub source: OrderSource,
    #[serde(default)]
    pub workplaces: Vec<String>,
}

/// A request for a series of orders from one source (BLD-029): names and workplaces by
/// position, the rest named after `base`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NewSeries {
    pub base: String,
    pub count: usize,
    pub source: OrderSource,
    #[serde(default)]
    pub names: Vec<String>,
    /// One workplace per order, by position; empty for none.
    #[serde(default)]
    pub workplaces: Vec<String>,
}

/// An order as the service keeps it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Order {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub workplaces: Vec<String>,
    pub created: i64,
    pub edited: i64,
    /// The account that has it open (BLD-028: the green dot).
    #[serde(default)]
    pub in_use_by: Option<String>,
    #[serde(default)]
    pub check_mode: bool,
    pub data: OrderData,
    /// Updates leave modifications to work off (BLD-030).
    #[serde(default)]
    pub modification_mode: bool,
    #[serde(default)]
    pub modifications: Vec<Modification>,
    /// Who works in which step: account → step (BLD-030 locks).
    #[serde(default)]
    pub steps: BTreeMap<String, WorkStep>,
    /// Items locked by an account: item key (`step:index`) → account (BLD-035).
    #[serde(default)]
    pub locks: BTreeMap<String, String>,
    /// The terminals worked together (BLD-036): item key → the number of its group.
    #[serde(default)]
    pub groups: BTreeMap<String, usize>,
    /// The property changes, oldest first (BLD-038).
    #[serde(default)]
    pub history: Vec<Change>,
    /// The administrator's instructions (BLD-032).
    #[serde(default)]
    pub instructions: Vec<crate::prod_notes::Instruction>,
    /// Comments on the order and its items (BLD-033).
    #[serde(default)]
    pub comments: Vec<crate::prod_notes::Comment>,
    /// Tags by item key (BLD-034).
    #[serde(default)]
    pub tags: BTreeMap<String, std::collections::BTreeSet<String>>,
    /// Who changed what when (BLD-049: the processing time).
    #[serde(default)]
    pub activity: Vec<crate::prod_check::Activity>,
    /// The names of the accounts that had it open.
    #[serde(default)]
    pub people: BTreeMap<String, String>,
}

/// A property change of an item (BLD-038: the change history).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Change {
    pub item: ItemRef,
    pub property: String,
    pub old: String,
    pub new: String,
    pub account: String,
    pub at: i64,
}

impl Order {
    /// The work steps it offers: Modifications only in modification mode with something
    /// left to do (BLD-030).
    pub fn work_steps(&self) -> Vec<WorkStep> {
        WorkStep::ALL
            .into_iter()
            .filter(|s| {
                *s != WorkStep::Modifications
                    || (self.modification_mode && self.modifications.iter().any(|m| !m.done))
            })
            .collect()
    }

    /// Lets `account` into `step`, refused while someone else is in a step it excludes, or
    /// when the order does not offer the step (BLD-030).
    pub fn enter_step(&mut self, account: &str, step: WorkStep) -> Result<(), String> {
        if !self.work_steps().contains(&step) {
            return Err(format!("The order has no {} step", step.key()));
        }
        if let Some((who, s)) = self
            .steps
            .iter()
            .find(|(who, s)| who.as_str() != account && s.excludes(step))
        {
            return Err(format!(
                "{who} works in {}, which locks {}",
                s.key(),
                step.key()
            ));
        }
        self.steps.insert(account.to_string(), step);
        Ok(())
    }

    /// Takes the order's data from a newer project `new` (BLD-030); refused in check mode.
    pub fn update(&mut self, new: &OrderData) -> Result<UpdateSummary, String> {
        if self.check_mode {
            return Err("An order in check mode cannot be updated".into());
        }
        let (data, sum) = update(&self.data, new);
        // Locks, tags, comments and edits name items by their place in the lists, which the
        // new data orders anew; what was on an item that is gone goes, its comments stay with
        // the order.
        let moved: BTreeMap<ItemRef, ItemRef> = matches(&self.data, &data)
            .into_iter()
            .flat_map(|(step, m)| {
                m.into_iter().enumerate().filter_map(move |(index, o)| {
                    o.map(|o| (ItemRef { step, index: o }, ItemRef { step, index }))
                })
            })
            .collect();
        let keys: BTreeMap<String, String> =
            moved.iter().map(|(a, b)| (a.key(), b.key())).collect();
        fn at<V>(m: &mut BTreeMap<String, V>, keys: &BTreeMap<String, String>) {
            *m = std::mem::take(m)
                .into_iter()
                .filter_map(|(k, v)| Some((keys.get(&k)?.clone(), v)))
                .collect();
        }
        at(&mut self.locks, &keys);
        at(&mut self.tags, &keys);
        at(&mut self.groups, &keys);
        for c in &mut self.comments {
            c.target = c.target.and_then(|r| moved.get(&r).copied());
        }
        self.history.retain_mut(|c| match moved.get(&c.item) {
            Some(r) => {
                c.item = *r;
                true
            }
            None => false,
        });
        self.data = data;
        if self.modification_mode {
            self.modifications.extend(sum.modifications.iter().cloned());
        }
        Ok(sum)
    }
}

/// An order's row in the overview (BLD-028).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OrderSummary {
    pub id: String,
    pub name: String,
    pub workplaces: Vec<String>,
    pub status: OrderStatus,
    pub in_use_by: Option<String>,
    /// That account's name.
    #[serde(default)]
    pub in_use_name: String,
    pub edited: i64,
    /// What its own instructions show the caller (BLD-032).
    #[serde(default)]
    pub instructions: crate::prod_notes::Indicator,
}

impl Order {
    /// Its overview row at time `now` for `account`.
    pub fn summary(&self, now: i64, account: &str) -> OrderSummary {
        use crate::prod_notes::{Level, indicator, instructions_at};
        OrderSummary {
            instructions: indicator(instructions_at(self, Level::Order, None, ""), account),
            id: self.id.clone(),
            name: self.name.clone(),
            workplaces: self.workplaces.clone(),
            status: self.data.status(self.check_mode, self.edited, now),
            in_use_by: self.in_use_by.clone(),
            in_use_name: self
                .in_use_by
                .as_ref()
                .and_then(|a| self.people.get(a))
                .cloned()
                .unwrap_or_default(),
            edited: self.edited,
        }
    }
}

/// An update of an order from newer data (BLD-030).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UpdateRequest {
    pub source: OrderSource,
    /// Only says what would change: the administrator reviews it before the update.
    #[serde(default)]
    pub preview: bool,
}

/// An order's switches; those not given stay.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct OrderSettings {
    #[serde(default)]
    pub check_mode: Option<bool>,
    #[serde(default)]
    pub modification_mode: Option<bool>,
}

/// Entering a work step (BLD-030).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StepRequest {
    pub step: WorkStep,
}

/// A bulk action on several orders (BLD-028), refused while any of them is in use.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum Bulk {
    /// New names, one per order, in order.
    Rename {
        names: Vec<String>,
    },
    AssignWorkplace {
        workplace: String,
    },
    Delete,
}

/// A bulk request: the orders and the action.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BulkRequest {
    pub ids: Vec<String>,
    #[serde(flatten)]
    pub action: Bulk,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(r: &[&[&str]]) -> Vec<Vec<String>> {
        r.iter()
            .map(|r| r.iter().map(|c| c.to_string()).collect())
            .collect()
    }

    #[test]
    fn the_template_reads_back_and_its_structure_is_kept() {
        // BLD-029: the template's rows make an order; extra columns become table columns.
        let mut t = template();
        t[0].push("Batch".into());
        t[4].push("B7".into());
        let d = from_rows(&t).unwrap();
        assert_eq!(d.rails.len(), 2);
        assert_eq!(d.rails[1].kind, RailKind::Duct);
        assert_eq!(d.rails[0].length, 500.0);
        assert_eq!(d.components[0].part, "CON-9A");
        assert_eq!(d.connections[0].from, "-K1:A1");
        assert_eq!(d.columns, ["Batch"]);
        assert_eq!(d.connections[0].extra["Batch"], "B7");
        // A column moved, a bad kind, a bad length: refused.
        let mut moved = template();
        moved[0].swap(1, 2);
        assert!(from_rows(&moved).unwrap_err().contains("template"));
        let mut kind = template();
        kind[1][0] = "Pump".into();
        assert!(from_rows(&kind).is_err());
        let mut len = template();
        len[1][8] = "long".into();
        assert!(from_rows(&len).is_err());
        assert!(from_rows(&rows(&[])).is_err());
    }

    #[test]
    fn statuses_follow_the_work() {
        // BLD-028: the status icons.
        let mut d = from_rows(&template()).unwrap();
        let now = 10 * IDLE_AFTER;
        assert_eq!(d.status(false, now, now), OrderStatus::Created);
        d.rails[0].state = WorkState::Done;
        assert_eq!(d.status(false, now, now), OrderStatus::InProgress);
        assert_eq!(d.status(false, now - IDLE_AFTER, now), OrderStatus::Idle);
        for r in &mut d.rails {
            r.state = WorkState::Done;
        }
        d.components[0].state = WorkState::Done;
        d.connections[0].state = WorkState::Done;
        assert_eq!(d.status(false, now, now), OrderStatus::MountedUnchecked);
        assert_eq!(d.status(true, now, now), OrderStatus::CheckMode);
        d.connections[0].state = WorkState::Checked;
        assert_eq!(d.status(false, now, now), OrderStatus::CheckedOk);
        d.connections[0].state = WorkState::Faulty;
        assert_eq!(d.status(false, now, now), OrderStatus::CheckedWithErrors);
    }

    #[test]
    fn a_series_has_at_most_thirty_orders() {
        // BLD-029 AC: 31 are refused.
        assert!(series_names("Cabinet", 31, &[]).unwrap_err().contains("30"));
        assert!(series_names("Cabinet", 0, &[]).is_err());
        let n = series_names("Cabinet", 3, &["First".into()]).unwrap();
        assert_eq!(n, ["First", "Cabinet 02", "Cabinet 03"]);
        assert_eq!(series_names("C", 30, &[]).unwrap().len(), 30);
        assert!(series_names(" ", 2, &["A".into()]).is_err());
    }

    fn component(tag: &str, part: &str, enclosure: &str, state: WorkState) -> Component {
        Component {
            device_tag: tag.into(),
            part: part.into(),
            description: String::new(),
            enclosure: enclosure.into(),
            mounting_site: String::new(),
            rail: String::new(),
            strip: String::new(),
            gtin: String::new(),
            page: String::new(),
            state,
            extra: BTreeMap::new(),
        }
    }

    fn wire(from: &str, to: &str, state: WorkState) -> Wire {
        Wire {
            route: None,
            ends: [None, None],
            page: String::new(),
            designation: String::new(),
            from: from.into(),
            to: to.into(),
            color: String::new(),
            cross_section: String::new(),
            kind: ConnectionKind::Wire,
            cable: String::new(),
            potential: String::new(),
            from_enclosure: String::new(),
            to_enclosure: String::new(),
            source_done: false,
            target_done: false,
            holder: String::new(),
            state,
            extra: BTreeMap::new(),
        }
    }

    fn order(data: OrderData) -> Order {
        Order {
            id: "o".into(),
            name: "O".into(),
            workplaces: Vec::new(),
            created: 0,
            edited: 0,
            in_use_by: None,
            check_mode: false,
            data,
            modification_mode: true,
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

    #[test]
    fn an_update_keeps_the_work_and_lists_what_must_change() {
        // BLD-030 AC: a moved device appears as "must be moved"; check mode refuses.
        use WorkState::*;
        let old = OrderData {
            components: vec![
                component("-K1", "CON", "+A1", Done),
                component("-K2", "CON", "+A1", Done),
                component("-K3", "REL", "+A1", Done),
                component("-K4", "REL", "+A1", Open),
            ],
            connections: vec![wire("-K1:1", "-X1:1", Done), wire("-K2:1", "-X1:2", Done)],
            ..OrderData::default()
        };
        let new = OrderData {
            components: vec![
                component("-K1", "CON", "+A2", Open),
                component("-K5", "REL", "+A1", Open),
                component("-K6", "SW", "+A1", Open),
            ],
            // The same wire with its ends the other way round.
            connections: vec![wire("-X1:1", "-K1:1", Open)],
            ..OrderData::default()
        };
        let mut o = order(old);
        let sum = o.update(&new).unwrap();
        let mods: Vec<(&str, ModificationKind, &str)> = sum
            .modifications
            .iter()
            .map(|m| (m.item.as_str(), m.kind, m.to.as_str()))
            .collect();
        assert_eq!(
            mods,
            [
                ("-K1", ModificationKind::Move, "+A2"),
                ("-K2", ModificationKind::Uninstall, ""),
                ("-K3", ModificationKind::DismantleAndReuse, ""),
                ("-K2:1 - -X1:2", ModificationKind::Uninstall, "")
            ]
        );
        assert_eq!((sum.added, sum.removed, sum.moved), (2, 4, 1));
        assert_eq!(o.data.components[0].state, Done, "the work done stays");
        assert_eq!(o.data.connections[0].state, Done);
        assert_eq!(o.modifications.len(), 4);
        assert!(o.work_steps().contains(&WorkStep::Modifications));
        o.check_mode = true;
        assert!(o.update(&new).unwrap_err().contains("check mode"));
        // Without modification mode nothing is kept to work off.
        let mut quiet = order(OrderData::default());
        quiet.modification_mode = false;
        quiet.update(&new).unwrap();
        assert!(quiet.modifications.is_empty());
        assert!(!quiet.work_steps().contains(&WorkStep::Modifications));
    }

    #[test]
    fn the_modifications_step_and_the_others_lock_each_other() {
        // BLD-030: while one is in Modifications, the other three are locked and vice versa.
        let mut o = order(OrderData::default());
        assert!(
            o.enter_step("ann", WorkStep::Modifications).is_err(),
            "nothing to modify"
        );
        o.modifications.push(Modification {
            step: WorkStep::Components,
            item: "-K1".into(),
            kind: ModificationKind::Move,
            to: "+A2".into(),
            done: false,
        });
        o.enter_step("ann", WorkStep::Modifications).unwrap();
        assert!(o.enter_step("bob", WorkStep::Components).is_err());
        o.steps.remove("ann");
        o.enter_step("bob", WorkStep::Components).unwrap();
        o.enter_step("cy", WorkStep::Connections).unwrap();
        assert!(o.enter_step("ann", WorkStep::Modifications).is_err());
        // One's own step can change.
        o.enter_step("bob", WorkStep::Connections).unwrap();
    }

    #[test]
    fn a_deep_link_names_the_order_and_where_it_opens() {
        // BLD-031 AC: the sample link opens the order in the connections step at the enclosure.
        let url = "https://orders.example.com/?login=ann&workplace=Bench%203&order=Cabinet%201&enclosure=%2BA1&processStep=connections";
        let l = DeepLink::parse(url).unwrap();
        assert_eq!(l.order, "Cabinet 1");
        assert_eq!(l.workplace.as_deref(), Some("Bench 3"));
        assert_eq!(l.enclosure.as_deref(), Some("+A1"));
        assert_eq!(l.step, Some(WorkStep::Connections));
        assert_eq!(l.to_url(), url);
        // Without workplaces, login, enclosure and step.
        let bare = DeepLink {
            server: "https://orders.example.com/".into(),
            order: "C".into(),
            ..DeepLink::default()
        };
        assert_eq!(bare.to_url(), "https://orders.example.com/?order=C");
        assert!(DeepLink::parse("https://x/?login=ann").is_err());
        assert!(DeepLink::parse("https://x/?order=C&processStep=painting").is_err());
        assert!(DeepLink::parse("https://x/?order=C&colour=red").is_err());
    }

    #[test]
    fn an_update_keeps_locks_tags_and_comments_with_their_items() {
        // BLD-030: the new data lists the items in another order; what was noted on one
        // stays with it.
        let mut rows = template();
        let base = rows[3].clone();
        rows.truncate(3);
        for tag in ["-K1", "-K2", "-K3"] {
            let mut r = base.clone();
            r[1] = tag.into();
            rows.push(r);
        }
        let wire = template()[4].clone();
        rows.push(wire.clone());
        rows.push(wire);
        let mut o = order(from_rows(&rows).unwrap());
        o.data.connections[0].source_done = true;
        o.data.connections[0].state = WorkState::Partial;
        o.data.connections[1].holder = "H2".into();
        let item = |index| ItemRef {
            step: WorkStep::Components,
            index,
        };
        o.locks.insert(item(2).key(), "ann".into());
        o.locks.insert(item(1).key(), "ann".into());
        o.tags.insert(item(2).key(), ["Hot".to_string()].into());
        for k in [1, 2] {
            o.comments.push(crate::prod_notes::Comment {
                target: Some(item(k)),
                author: "ann".into(),
                at: 1,
                text: format!("K{}", k + 1),
                files: vec![],
            });
        }
        // -K2 goes, -K3 comes first, the ends of the connections are swapped.
        let mut new = from_rows(&rows).unwrap();
        new.components = vec![new.components[2].clone(), new.components[0].clone()];
        for w in &mut new.connections {
            std::mem::swap(&mut w.from, &mut w.to);
        }
        o.update(&new).unwrap();
        assert_eq!(o.locks.keys().collect::<Vec<_>>(), [&item(0).key()]);
        assert!(o.tags.contains_key(&item(0).key()));
        assert_eq!(o.comments[1].target, Some(item(0)));
        assert_eq!(o.comments[0].target, None, "its item is gone");
        assert!(o.data.connections[0].target_done && !o.data.connections[0].source_done);
        assert_eq!(o.data.connections[1].state, WorkState::Open, "each its own");
        assert_eq!(o.data.connections[1].holder, "H2");
    }
}
