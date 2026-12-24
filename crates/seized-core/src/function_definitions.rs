//! The function definition library (T3.1; spec FDEF-001…017, FUN-004, ADR-0018): the
//! delivered, read-only tree discipline > area > category > group > definition, which users
//! extend with definitions of their own ([`crate::own_definitions`]). A function
//! stores only its definition's key; the definition gives it its connection point count and
//! logic, its designation recommendations, how it is reported and whether it may head a
//! device.

use crate::point_logic::{PointKind, PointLogic, Port, Potential, Signal};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// How the definitions' functions appear in reports (FDEF-001 `report_role`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReportRole {
    /// A device in device reports (parts list, device list).
    Device,
    /// A coil heading a contact image.
    Coil,
    /// A contact in a contact image.
    Contact,
    /// A terminal in terminal diagrams.
    Terminal,
    /// The definition of a terminal strip.
    TerminalStrip,
    /// A pin in plug diagrams.
    Pin,
    /// The definition of a plug.
    Plug,
    /// A PLC connection point in PLC diagrams.
    PlcPoint,
    PlcBox,
    /// A cable in cable diagrams.
    Cable,
    Shield,
    DeviceBox,
    DeviceConnectionPoint,
    BusbarConnectionPoint,
    Busbar,
    /// A connection definition point.
    Connection,
    /// Terminal accessories (end angles, partitions).
    Accessory,
    /// Placements of parts and functions (no report of their own).
    Placement,
    PartDefinition,
    Topology,
    /// Software functions (PLC configuration logic), never in reports.
    Functional,
    /// Graphic only: no logic, no report.
    Graphic,
    /// A wire harness or cable unit definition (CAB-070, ADR-0111): its data and parts.
    Harness,
}

impl ReportRole {
    pub const ALL: [ReportRole; 23] = [
        ReportRole::Device,
        ReportRole::Coil,
        ReportRole::Contact,
        ReportRole::Terminal,
        ReportRole::TerminalStrip,
        ReportRole::Pin,
        ReportRole::Plug,
        ReportRole::PlcPoint,
        ReportRole::PlcBox,
        ReportRole::Cable,
        ReportRole::Shield,
        ReportRole::DeviceBox,
        ReportRole::DeviceConnectionPoint,
        ReportRole::BusbarConnectionPoint,
        ReportRole::Busbar,
        ReportRole::Connection,
        ReportRole::Accessory,
        ReportRole::Placement,
        ReportRole::PartDefinition,
        ReportRole::Topology,
        ReportRole::Functional,
        ReportRole::Graphic,
        ReportRole::Harness,
    ];

    /// Shown on the definition's Attributes tab.
    pub fn title(self) -> &'static str {
        match self {
            ReportRole::Device => "Device",
            ReportRole::Coil => "Coil (contact image)",
            ReportRole::Contact => "Contact (contact image)",
            ReportRole::Terminal => "Terminal (terminal diagram)",
            ReportRole::TerminalStrip => "Terminal strip definition",
            ReportRole::Pin => "Pin (plug diagram)",
            ReportRole::Plug => "Plug definition",
            ReportRole::PlcPoint => "PLC connection point (PLC diagram)",
            ReportRole::PlcBox => "PLC box",
            ReportRole::Cable => "Cable (cable diagram)",
            ReportRole::Shield => "Shield",
            ReportRole::DeviceBox => "Device box",
            ReportRole::DeviceConnectionPoint => "Device connection point",
            ReportRole::BusbarConnectionPoint => "Busbar connection point",
            ReportRole::Busbar => "Busbar definition",
            ReportRole::Connection => "Connection definition",
            ReportRole::Accessory => "Accessory",
            ReportRole::Placement => "Placement",
            ReportRole::PartDefinition => "Part definition point",
            ReportRole::Topology => "Topology",
            ReportRole::Functional => "Software function",
            ReportRole::Graphic => "Graphic",
            ReportRole::Harness => "Wire harness / cable unit definition",
        }
    }

    /// The keys of the function properties only functions of this kind have (FUN-012
    /// Attributes tab; the category decides which extra properties exist, FUN-002).
    pub fn extra_properties(self) -> &'static [&'static str] {
        match self {
            ReportRole::Terminal => &["main_terminal", "terminal_category"],
            ReportRole::Pin => &["plug_designation"],
            ReportRole::PlcPoint => &["plc_address", "symbolic_address", "channel_designation"],
            _ => &[],
        }
    }

    /// Whether `key` is an extra property of some kind of function.
    pub fn category_property(key: &str) -> bool {
        [ReportRole::Terminal, ReportRole::Pin, ReportRole::PlcPoint]
            .iter()
            .any(|r| r.extra_properties().contains(&key))
    }
}

/// A definition's connection points (FUN-004): a fixed list (empty for special items such
/// as device boxes), or a variable count whose logic is given for the common point ("n")
/// and the last one ("z").
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Points {
    Fixed(Vec<PointLogic>),
    Variable {
        common: PointLogic,
        last: PointLogic,
    },
}

/// One function definition.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Definition {
    /// `discipline/area/category/group/definition`, what a function stores.
    pub key: String,
    /// Names of discipline, area, category, group and the definition itself.
    pub path: [String; 5],
    /// A general definition stands for every exact definition of its group (FUN-004).
    pub general: bool,
    /// Kept for old projects, not offered for new functions.
    pub deprecated: bool,
    pub points: Points,
    pub report: ReportRole,
    /// May be a device's main function.
    pub main: bool,
    /// Takes or triggers a safety signal.
    pub safety: bool,
    /// Bounds connection numbering.
    pub signal_isolation: bool,
    /// Its points pass the potential through instead of interrupting it.
    pub net_connecting: bool,
    /// A main function shows a contact image by default, as coils do (EDT-007: motor
    /// protection switches).
    pub contact_image: bool,
    /// Up to ten sets of connection point designations; the first is a new function's.
    pub designations: Vec<Vec<String>>,
    /// Up to ten sets of connection point descriptions.
    pub descriptions: Vec<Vec<String>>,
}

impl Definition {
    pub fn name(&self) -> &str {
        &self.path[4]
    }

    /// The key of its group; definitions of one group can be exchanged for each other.
    pub fn group_key(&self) -> &str {
        self.key.rsplit_once('/').map_or("", |(g, _)| g)
    }

    /// Fixed connection point count; none for a variable count.
    pub fn point_count(&self) -> Option<usize> {
        match &self.points {
            Points::Fixed(p) => Some(p.len()),
            Points::Variable { .. } => None,
        }
    }

    /// The default logic of a function with `n` points (n is ignored for a fixed count).
    pub fn logic(&self, n: usize) -> Vec<PointLogic> {
        match &self.points {
            Points::Fixed(p) => p.clone(),
            Points::Variable { common, last } => (0..n)
                .map(|i| if i + 1 == n { last } else { common }.clone())
                .collect(),
        }
    }

    /// Whether a function of this definition fits a function template of definition
    /// `template` in device selection: the same definition, or a general definition of the
    /// template's group (FUN-004).
    pub fn fits(&self, template: &Definition) -> bool {
        crate::own_definitions::same(&self.key, &template.key)
            || (self.general && self.group_key() == template.group_key())
    }
}

/// A node of the tree with the indices of its children (into the next level, or into the
/// library's definitions for a group).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Node {
    pub name: String,
    pub key: String,
    pub children: Vec<Node>,
    /// Indices into [`Library::definitions`] (groups only).
    pub definitions: Vec<usize>,
}

/// The delivered library.
#[derive(Debug, Clone)]
pub struct Library {
    /// The disciplines with their areas, categories and groups (FDEF-002).
    pub disciplines: Vec<Node>,
    pub definitions: Vec<Definition>,
    by_key: HashMap<String, usize>,
}

/// The library delivered with Seized Schematic, read once.
pub fn library() -> &'static Library {
    static CACHE: std::sync::OnceLock<Library> = std::sync::OnceLock::new();
    CACHE.get_or_init(|| {
        Library::from_toml(include_str!("../defs/function_definitions.toml"))
            .expect("the delivered function definitions are valid")
    })
}

impl Library {
    /// The definition with key `key`, a delivered one or a user's own.
    pub fn get(&self, key: &str) -> Option<&Definition> {
        match self.by_key.get(key) {
            Some(i) => Some(&self.definitions[*i]),
            None => crate::own_definitions::get(key),
        }
    }

    /// Adds `d` at its place in the tree; its category and group are made when missing.
    /// Nothing for an area the library does not have, or a key it has.
    pub(crate) fn insert(&mut self, d: Definition) {
        if self.by_key.contains_key(&d.key) {
            return;
        }
        let keys: Vec<String> = d.key.split('/').map(String::from).collect();
        let [discipline, area, category, group, _] = &keys[..] else {
            return;
        };
        let Some(area) = self
            .disciplines
            .iter_mut()
            .find(|n| n.key == *discipline)
            .and_then(|n| n.children.iter_mut().find(|a| a.key == *area))
        else {
            return;
        };
        let index = self.definitions.len();
        area.child(category, &d.path[2])
            .child(group, &d.path[3])
            .definitions
            .push(index);
        self.by_key.insert(d.key.clone(), index);
        self.definitions.push(d);
    }

    /// Read a library file (see `defs/function_definitions.toml`).
    pub fn from_toml(text: &str) -> Result<Library, String> {
        let raw: RawFile = toml::from_str(text).map_err(|e| e.to_string())?;
        let mut disciplines: Vec<Node> = raw
            .disciplines
            .iter()
            .map(|name| Node::new(name, &[]))
            .collect::<Vec<_>>();
        dedupe_keys(&mut disciplines)?;
        let mut definitions = Vec::new();
        for area in raw.area {
            let d = disciplines
                .iter_mut()
                .find(|d| d.name == area.discipline)
                .ok_or_else(|| format!("Unknown discipline {}", area.discipline))?;
            if d.children.iter().any(|a| a.name == area.name) {
                return Err(format!("Area {} twice", area.name));
            }
            let mut area_node = Node::new(&area.name, &d.children);
            for g in area.group {
                let pos = match area_node.children.iter().position(|c| c.name == g.category) {
                    Some(p) => p,
                    None => {
                        let c = Node::new(&g.category, &area_node.children);
                        area_node.children.push(c);
                        area_node.children.len() - 1
                    }
                };
                let category = &mut area_node.children[pos];
                let mut group = Node::new(&g.name, &category.children);
                let prefix = [&d.key, &area_node.key, &category.key, &group.key];
                let names = [&d.name, &area_node.name, &category.name, &group.name];
                let mut leaf_keys: Vec<Node> = Vec::new();
                for def in &g.definitions {
                    let leaf = Node::new(&def.name, &leaf_keys);
                    let key = format!(
                        "{}/{}/{}/{}/{}",
                        prefix[0], prefix[1], prefix[2], prefix[3], leaf.key
                    );
                    definitions.push(g.definition(def, key, &names)?);
                    group.definitions.push(definitions.len() - 1);
                    leaf_keys.push(leaf);
                }
                category.children.push(group);
            }
            d.children.push(area_node);
        }
        let by_key = definitions
            .iter()
            .enumerate()
            .map(|(i, d)| (d.key.clone(), i))
            .collect();
        Ok(Library {
            disciplines,
            definitions,
            by_key,
        })
    }
}

impl Node {
    /// The child with key `key`, made with name `name` when there is none.
    fn child(&mut self, key: &str, name: &str) -> &mut Node {
        let k = match self.children.iter().position(|c| c.key == key) {
            Some(k) => k,
            None => {
                self.children.push(Node {
                    name: name.to_string(),
                    key: key.to_string(),
                    children: Vec::new(),
                    definitions: Vec::new(),
                });
                self.children.len() - 1
            }
        };
        &mut self.children[k]
    }

    /// A node named `name` whose key does not collide with its `siblings'`: the
    /// lower_snake_case name, `_2`, `_3` … on a collision (FDEF conventions).
    fn new(name: &str, siblings: &[Node]) -> Node {
        let base = snake(name);
        let mut key = base.clone();
        let mut n = 1;
        while siblings.iter().any(|s| s.key == key) {
            n += 1;
            key = format!("{base}_{n}");
        }
        Node {
            name: name.to_string(),
            key,
            children: Vec::new(),
            definitions: Vec::new(),
        }
    }
}

fn dedupe_keys(nodes: &mut [Node]) -> Result<(), String> {
    for i in 0..nodes.len() {
        if nodes[..i].iter().any(|n| n.key == nodes[i].key) {
            return Err(format!("Discipline {} twice", nodes[i].name));
        }
    }
    Ok(())
}

/// lower_snake_case of a display name: "PLC / bus" is `plc_bus`, "N-terminal, 2
/// connection points" is `n_terminal_2_connection_points`.
pub fn snake(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars() {
        if c.is_alphanumeric() {
            out.extend(c.to_lowercase());
        } else if !out.is_empty() && !out.ends_with('_') {
            out.push('_');
        }
    }
    out.trim_end_matches('_').to_string()
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawFile {
    disciplines: Vec<String>,
    area: Vec<RawArea>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawArea {
    discipline: String,
    name: String,
    group: Vec<RawGroup>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum RawPoints {
    Count(u16),
    Variable(String),
}

fn yes() -> bool {
    true
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawGroup {
    category: String,
    name: String,
    points: RawPoints,
    report: ReportRole,
    #[serde(default = "yes")]
    main: bool,
    #[serde(default)]
    safety: bool,
    #[serde(default)]
    net_connecting: bool,
    #[serde(default)]
    signal_isolation: bool,
    #[serde(default)]
    contact_image: bool,
    #[serde(default)]
    logic: LogicPatch,
    #[serde(default)]
    last: LogicPatch,
    #[serde(default)]
    designations: Vec<Vec<String>>,
    #[serde(default)]
    descriptions: Vec<Vec<String>>,
    definitions: Vec<RawDefinition>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawDefinition {
    name: String,
    #[serde(default)]
    general: bool,
    #[serde(default)]
    deprecated: bool,
    #[serde(default)]
    logic: LogicPatch,
    #[serde(default)]
    last: LogicPatch,
    designations: Option<Vec<Vec<String>>>,
    descriptions: Option<Vec<Vec<String>>>,
}

/// The logic fields a definition file may set; unset fields keep what is below them.
#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct LogicPatch {
    kind: Option<PointKind>,
    cable: Option<bool>,
    potential: Option<Potential>,
    signal: Option<Signal>,
    port: Option<Port>,
    targets: Option<u16>,
    saddle_jumpers: Option<u16>,
    internal: Option<bool>,
    intrinsic_safety: Option<bool>,
    same_designations: Option<bool>,
    transfer_to: Option<String>,
}

impl LogicPatch {
    fn apply(&self, p: &mut PointLogic) {
        macro_rules! set {
            ($($f:ident),*) => { $( if let Some(v) = &self.$f { p.$f = v.clone(); } )* };
        }
        set!(
            kind,
            cable,
            potential,
            signal,
            port,
            targets,
            saddle_jumpers,
            internal,
            intrinsic_safety,
            same_designations,
            transfer_to
        );
    }
}

/// How many designation or description sets a definition holds at most (FUN-004).
pub const RECOMMENDATIONS: usize = 10;

impl RawGroup {
    fn definition(
        &self,
        d: &RawDefinition,
        key: String,
        names: &[&String; 4],
    ) -> Result<Definition, String> {
        let mut common = PointLogic::default();
        self.logic.apply(&mut common);
        d.logic.apply(&mut common);
        let mut last = common.clone();
        self.last.apply(&mut last);
        d.last.apply(&mut last);
        let points = match &self.points {
            RawPoints::Count(n) => {
                let mut v = vec![common; *n as usize];
                if let Some(l) = v.last_mut() {
                    *l = last;
                }
                Points::Fixed(v)
            }
            RawPoints::Variable(s) if s == "n" => Points::Variable { common, last },
            RawPoints::Variable(s) => return Err(format!("{key}: points = {s:?}")),
        };
        let designations = d
            .designations
            .as_ref()
            .unwrap_or(&self.designations)
            .clone();
        let descriptions = d
            .descriptions
            .as_ref()
            .unwrap_or(&self.descriptions)
            .clone();
        let count = match &points {
            Points::Fixed(p) => Some(p.len()),
            Points::Variable { .. } => None,
        };
        for set in designations.iter().chain(&descriptions) {
            if count.is_some_and(|n| n != set.len()) {
                return Err(format!(
                    "{key}: a recommendation set of {} points",
                    set.len()
                ));
            }
        }
        if designations.len() > RECOMMENDATIONS || descriptions.len() > RECOMMENDATIONS {
            return Err(format!("{key}: more than ten recommendation sets"));
        }
        Ok(Definition {
            key,
            path: [
                names[0].clone(),
                names[1].clone(),
                names[2].clone(),
                names[3].clone(),
                d.name.clone(),
            ],
            general: d.general,
            deprecated: d.deprecated,
            points,
            report: self.report,
            main: self.main,
            safety: self.safety,
            signal_isolation: self.signal_isolation,
            net_connecting: self.net_connecting,
            contact_image: self.contact_image || self.report == ReportRole::Coil,
            designations,
            descriptions,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// (area, category, group, definition, deprecated) of every row of the spec tables
    /// FDEF-003…046, in order.
    fn spec_rows() -> Vec<(String, String, String, String, bool)> {
        let text = include_str!("../../../docs/spec/83-function-definitions-exchange.md");
        let mut out = Vec::new();
        for sec in text.split("\n### ") {
            let Some(head) = sec.lines().next() else {
                continue;
            };
            let Some(rest) = head.strip_prefix("FDEF-0") else {
                continue;
            };
            let n: u32 = rest[..2].parse().unwrap_or(0);
            if !(3..=46).contains(&n) {
                continue;
            }
            // "FDEF-006 Function definitions: Electrical engineering / PLC / bus `[core]`"
            let area = head
                .split_once(" / ")
                .and_then(|(_, a)| a.split(" `").next())
                .unwrap()
                .to_string();
            for line in sec.lines() {
                let c: Vec<&str> = line.split('|').map(str::trim).collect();
                if c.len() < 6 || c[2].parse::<usize>().is_err() {
                    continue;
                }
                let defs: Vec<&str> = split_compact(c[4]);
                assert_eq!(defs.len(), c[2].parse::<usize>().unwrap(), "{}", c[3]);
                for d in defs {
                    let (name, dep) = match d.strip_suffix("[deprecated]") {
                        Some(n) => (n.trim(), true),
                        None => (d, false),
                    };
                    out.push((
                        area.clone(),
                        c[1].to_string(),
                        c[3].to_string(),
                        name.to_string(),
                        dep,
                    ));
                }
            }
        }
        out
    }

    /// "(1) A; (2) B (4) targets; (3) C" into its entries.
    fn split_compact(s: &str) -> Vec<&str> {
        let mut starts = Vec::new();
        let mut k = 1;
        let mut from = 0;
        loop {
            let tag = format!("({k}) ");
            let at = if k == 1 {
                s.find(&tag).filter(|i| *i == 0)
            } else {
                s[from..].find(&format!("; {tag}")).map(|i| from + i + 2)
            };
            let Some(at) = at else { break };
            starts.push(at);
            from = at + tag.len();
            k += 1;
        }
        starts
            .iter()
            .enumerate()
            .map(|(i, &a)| {
                let end = starts.get(i + 1).map_or(s.len(), |n| n - 2);
                s[a..end].split_once(") ").unwrap().1
            })
            .collect()
    }

    #[test]
    fn the_library_is_the_spec_tables() {
        let lib = library();
        // CAB-043 names the topology cable, which the tables leave out.
        assert!(lib.get(crate::cable::TOPOLOGY_CABLE).is_some());
        let ours: Vec<_> = lib
            .definitions
            .iter()
            .filter(|d| d.key != crate::cable::TOPOLOGY_CABLE)
            .map(|d| {
                (
                    d.path[1].clone(),
                    d.path[2].clone(),
                    d.path[3].clone(),
                    d.path[4].clone(),
                    d.deprecated,
                )
            })
            .collect();
        let spec = spec_rows();
        for (o, s) in ours.iter().zip(&spec) {
            assert_eq!(o, s);
        }
        assert_eq!(ours.len(), spec.len());
    }

    #[test]
    fn discipline_counts_follow_fdef_002() {
        let lib = library();
        let names: Vec<&str> = lib.disciplines.iter().map(|d| d.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "General",
                "Electrical engineering",
                "Fluid power",
                "Process engineering",
                "Mechanics"
            ]
        );
        let count = |d: &Node| {
            let cats: usize = d.children.iter().map(|a| a.children.len()).sum();
            let groups: usize = d
                .children
                .iter()
                .flat_map(|a| &a.children)
                .map(|c| c.children.len())
                .sum();
            let defs: usize = d
                .children
                .iter()
                .flat_map(|a| &a.children)
                .flat_map(|c| &c.children)
                .map(|g| g.definitions.len())
                .sum();
            (d.children.len(), cats, groups, defs)
        };
        assert_eq!(count(&lib.disciplines[0]), (1, 12, 16, 67));
        // The topology cable (CAB-043) over FDEF-002's 688.
        assert_eq!(count(&lib.disciplines[1]), (14, 66, 287, 689));
        assert_eq!(count(&lib.disciplines[2]), (11, 33, 135, 311));
        assert_eq!(count(&lib.disciplines[3]), (14, 49, 171, 223));
        assert_eq!(count(&lib.disciplines[4]), (4, 15, 37, 69));
    }

    #[test]
    fn keys_are_unique_snake_case_paths() {
        let lib = library();
        let k = &lib.get("electrical_engineering/coils_contacts_and_protective_circuits/coil/coil_2_connection_points/coil_general");
        let coil = k.expect("coil, general");
        assert_eq!(coil.name(), "Coil, general");
        assert!(coil.general && coil.main);
        assert_eq!(coil.report, ReportRole::Coil);
        assert_eq!(coil.point_count(), Some(2));
        assert_eq!(coil.designations[0], ["A1", "A2"]);
        assert_eq!(lib.by_key.len(), lib.definitions.len());
        // Collapsing names get _2, _3 (FDEF key naming).
        let actuator: Vec<&str> = lib
            .definitions
            .iter()
            .filter(|d| {
                d.name()
                    .contains("for actuator terminal, 2 targets, saddle")
            })
            .map(|d| d.key.rsplit('/').next().unwrap())
            .collect();
        assert_eq!(
            actuator,
            [
                "n_for_actuator_terminal_2_targets_saddle_jumper_type",
                "for_actuator_terminal_2_targets_saddle_jumper_type",
                "for_actuator_terminal_2_targets_saddle_jumper_type_2",
                "for_actuator_terminal_2_targets_saddle_jumper_type_3",
                "sh_for_actuator_terminal_2_targets_saddle_jumper_type",
            ]
        );
    }

    #[test]
    fn connection_point_logic_comes_from_the_definition() {
        let lib = library();
        let find = |name: &str| {
            lib.definitions
                .iter()
                .find(|d| d.name() == name)
                .unwrap_or_else(|| panic!("{name}"))
        };
        let pe = find("PE terminal, 2 connection points");
        assert!(pe.net_connecting);
        assert!(pe.logic(0).iter().all(|p| p.potential == Potential::PE));
        let motor = find("Three-phase motor");
        let logic = motor.logic(0);
        assert_eq!(logic.len(), 4);
        assert_eq!(logic[3].potential, Potential::PE);
        assert_eq!(logic[0].potential, Potential::Undefined);
        assert_eq!(motor.designations[0], ["U1", "V1", "W1", "PE"]);
        let di = find("PLC connection point, DI");
        assert_eq!(di.logic(0)[0].signal, Signal::DigitalInput);
        // Variable count: common points and the last one.
        let var = find("Motor with PE, variable");
        assert_eq!(var.point_count(), None);
        let five = var.logic(5);
        assert_eq!(five.len(), 5);
        assert_eq!(five[3].potential, Potential::Undefined);
        assert_eq!(five[4].potential, Potential::PE);
        // Special items have no points.
        assert_eq!(find("Device box").point_count(), Some(0));
        let no = find("NO auxiliary contact");
        assert!(!no.main);
        assert_eq!(no.designations.len(), RECOMMENDATIONS);
        assert_eq!(find("Power NO contact").designations[0], ["1", "2"]);
    }

    #[test]
    fn a_general_definition_fits_every_definition_of_its_group() {
        let lib = library();
        let in_group = |g: &str| -> Vec<&Definition> {
            lib.definitions.iter().filter(|d| d.path[3] == g).collect()
        };
        let terminals = in_group("Terminals, 2 connection points");
        let general = terminals[0];
        assert!(general.general);
        assert!(terminals.iter().all(|t| general.fits(t)));
        assert!(!terminals[3].fits(terminals[1]));
        assert!(terminals[3].fits(terminals[3]));
        let coil = &in_group("Coil, 2 connection points")[1];
        assert!(!general.fits(coil));
    }

    #[test]
    fn exactly_the_general_definitions_are_flagged() {
        let lib = library();
        let general: Vec<&str> = lib
            .definitions
            .iter()
            .filter(|d| d.general)
            .map(|d| d.name())
            .collect();
        assert!(general.contains(&"Connection, general"));
        assert!(general.contains(&"Switch / pushbutton, general, NO contact"));
        assert!(!general.contains(&"Part placement, general device"));
        assert!(!general.contains(&"Functional placement, general fluid device"));
    }

    #[test]
    fn invalid_files_are_rejected() {
        let ok = r#"
disciplines = ["General"]
[[area]]
discipline = "General"
name = "A"
[[area.group]]
category = "C"
name = "G"
points = 2
report = "device"
designations = [["1", "2"]]
definitions = [{ name = "D" }]
"#;
        assert!(Library::from_toml(ok).is_ok());
        for (from, to) in [
            ("points = 2", "points = \"x\""),
            ("[\"1\", \"2\"]", "[\"1\"]"),
            ("discipline = \"General\"", "discipline = \"Other\""),
            ("report = \"device\"", "report = \"device\"\ncolour = 1"),
        ] {
            assert!(Library::from_toml(&ok.replace(from, to)).is_err(), "{to}");
        }
    }

    #[test]
    fn snake_case_keys() {
        assert_eq!(snake("PLC / bus"), "plc_bus");
        assert_eq!(
            snake("Coils, contacts, and protective circuits"),
            "coils_contacts_and_protective_circuits"
        );
        assert_eq!(snake("~ for actuator"), "for_actuator");
        assert_eq!(
            snake("Two-wire initiator, 2 (4) targets"),
            "two_wire_initiator_2_4_targets"
        );
    }
}
