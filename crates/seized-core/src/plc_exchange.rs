//! PLC configuration exchange (T9.1, ADR-0144; spec PLC-039, PLC-040, PLC-045): one
//! configuration project as the neutral exchange model (devices with their single
//! identification, bus ports, active I/O points, networks), the export preconditions as
//! check-run messages of the PLC / bus class, and the two corrections run on request.

use std::collections::{BTreeMap, BTreeSet};

use crate::check::{Issue, numbers as n};
use crate::command::Change;
use crate::device_tag::Completion;
use crate::format::Choice;
use crate::function::{self, Function, Representation};
use crate::identifier::Block;
use crate::object::{Document, Object, ObjectId};
use crate::plc::{self, BusSystem, Kind};
use crate::value::Value;

pub const TYPE_DESIGNATION_KEY: &str = "plc_type_designation";
pub const DESCRIPTION_FILE_KEY: &str = "device_description_file_name";
pub const INDEX_IN_FILE_KEY: &str = "device_description_index_in_file";
pub const CARD_NAME_KEY: &str = "plc_card_name";
/// The exchange GUID of a device, port or point (PLC-044), in [`GUID_SLOT`].
pub const GUID_KEY: &str = "engineering_exchange_guid";
/// The property is indexed per exchange; the PLC exchange uses the first.
pub const GUID_SLOT: u16 = 1;

/// How the values nobody entered are found: the determined symbolic addresses (PLC-025) and
/// the path function texts (GED-059).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Determination {
    pub symbolic: crate::plc_symbolic::Options,
    pub path_text: crate::path_text::Settings,
}

impl Determination {
    pub fn from_settings(s: &crate::settings::Settings) -> Determination {
        Determination {
            symbolic: crate::plc_symbolic::Options::from_settings(s),
            path_text: crate::path_text::Settings::from_settings(s),
        }
    }
}

/// The change storing exchange GUID `g` at function `id`.
pub(crate) fn set_guid(id: ObjectId, g: String) -> Change {
    Change::SetProp {
        id,
        key: GUID_KEY.into(),
        slot: GUID_SLOT,
        value: Some(Value::Text(g)),
    }
}
pub const MARKED_FOR_DELETION_KEY: &str = "marked_for_deletion";
pub const PART_TYPE_DESIGNATION_KEY: &str = "part.plc_type_designation";
/// An accessory part's exchange GUID, on its part reference (PLC-044).
pub const ACCESSORY_GUID_KEY: &str = "part_ref.automation_ml_guid_accessories";

/// How a device is identified (PLC-039): exactly one way per card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Identification {
    /// A device description file (without path) with the object description, and for
    /// AutomationML the index in the file.
    DescriptionFile {
        file: String,
        object_description: String,
        index: String,
    },
    /// The PLC type designation (often the order number; case and blanks count) with the
    /// object description.
    TypeDesignation {
        designation: String,
        object_description: String,
    },
}

impl Identification {
    /// The identification of card `o`: its description file when it has one, else its type
    /// designation (PLC-039 AC: a card with both exports only the file).
    pub fn of(o: &Object) -> Option<Identification> {
        let file = o.text(DESCRIPTION_FILE_KEY).trim();
        let object_description = o.text(plc::OBJECT_DESCRIPTION_KEY).to_string();
        if !file.is_empty() {
            // Without path: the receiving tool resolves it in its own catalogue.
            let file = file.rsplit(['/', '\\']).next().unwrap_or(file).to_string();
            return Some(Identification::DescriptionFile {
                file,
                object_description,
                index: o.text(INDEX_IN_FILE_KEY).to_string(),
            });
        }
        let designation = o.text(TYPE_DESIGNATION_KEY);
        (!designation.is_empty()).then(|| Identification::TypeDesignation {
            designation: designation.to_string(),
            object_description,
        })
    }
}

/// An exchanged I/O point (PLC-039): active inputs and outputs only.
#[derive(Debug, Clone, PartialEq)]
pub struct Point {
    pub function: ObjectId,
    pub guid: String,
    pub kind: Kind,
    pub plug: String,
    pub designation: String,
    pub channel: String,
    /// The channel's number among the card's or subdevice's channels of its kind, from 0
    /// (PLC-044): what identifies it for a tool that knows no designations.
    pub number: u32,
    pub address: String,
    /// The automatic symbolic address (PLC-024): the manual one, else the determined one.
    pub symbolic: String,
    /// The user-defined type the symbolic address lies in: the variable's name and data type.
    pub udt_name: String,
    pub udt_type: String,
    pub data_type: String,
    /// The function text by language (PLC-044: exchanged in every language).
    pub texts: BTreeMap<String, String>,
    /// The card's subdevice it belongs to (PLC-023), 0 for the card itself.
    pub subdevice: u16,
}

impl Point {
    /// The full symbolic address (PLC-024), unique in its CPU.
    pub fn full_symbolic(&self) -> String {
        crate::plc_symbolic::full(&self.udt_name, &self.symbolic)
    }
}

/// A symbolic address without an I/O point (PLC-044): a free entry of the assignment list.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FreeAddress {
    pub entry: ObjectId,
    pub guid: String,
    /// The CPU's full name.
    pub cpu: String,
    pub address: String,
    pub symbolic: String,
    pub data_type: String,
    pub texts: BTreeMap<String, String>,
}

/// An exchanged bus port.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Port {
    pub function: ObjectId,
    pub guid: String,
    pub bus: BusSystem,
    /// The free name of an *other* bus system (NEWS-016).
    pub other_bus: String,
    pub interface: String,
    pub plug: String,
    pub physical_network: String,
    pub logical_network: String,
    pub master: bool,
    pub bus_id: String,
    /// The card's subdevice it belongs to (PLC-023), 0 for the card itself.
    pub subdevice: u16,
}

/// An exchanged device: a card, or a device with a bus port.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Device {
    pub card: ObjectId,
    pub guid: String,
    pub dt: String,
    /// The structure identifiers and the device identifier of the DT.
    pub blocks: Vec<(Block, String)>,
    pub name: String,
    pub station: String,
    /// The full name of the CPU processing its signals, its own for a CPU.
    pub cpu: Option<String>,
    pub is_cpu: bool,
    pub head_station: bool,
    pub manufacturer: String,
    /// The start addresses and data lengths (bits) of its inputs and outputs, each empty when
    /// it has none (PLC-017).
    pub inputs: Area,
    pub outputs: Area,
    pub safety: plc::Safety,
    pub rack: String,
    pub on_rack: String,
    pub position: String,
    pub identification: Option<Identification>,
    pub texts: BTreeMap<String, String>,
    pub accessories: Vec<Accessory>,
    pub ports: Vec<Port>,
    pub points: Vec<Point>,
    pub extras: Extras,
}

/// The address area of a card for one direction, as entered.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Area {
    pub start: String,
    pub length: String,
}

/// What a device carries for the later format versions (PLC-004, PLC-023, PLC-047).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Extras {
    /// The subdevices exported (PLC-023): those with a start address, a port, a point or an
    /// identification of their own.
    pub subdevices: Vec<plc::Subdevice>,
    /// The drives the device belongs to (PLC-004), and its drive device type.
    pub drives: Vec<String>,
    pub drive_type: String,
    /// The device and station template identifiers (PLC-047).
    pub template: String,
    pub station_template: String,
    /// User-defined "PLC data" part reference properties (PLC-047): the identifying name
    /// without its first prefix, and the value.
    pub configuration_values: Vec<(String, String)>,
}

/// The drives of function `o` (PLC-004): slots 1 to 64 of its Drive property, filled.
pub fn drives(o: &Object) -> Vec<String> {
    (1..=DRIVE_SLOTS)
        .filter_map(|k| o.props.get(DRIVE_KEY, k).and_then(Value::as_text))
        .filter(|t| !t.trim().is_empty())
        .map(str::to_string)
        .collect()
}

pub const DRIVE_KEY: &str = "drive";
pub const DRIVE_SLOTS: u16 = 64;
pub const DEVICE_TEMPLATE_KEY: &str = "plc_device_templateidentifier";
pub const STATION_TEMPLATE_KEY: &str = "plc_station_templateidentifier";

/// The name a configuration value is written under (PLC-047): the identifying name without its
/// first prefix (up to the first dot).
pub fn configuration_name(identifying: &str) -> &str {
    identifying
        .split_once('.')
        .map_or(identifying, |(_, rest)| rest)
}

/// The user-defined properties of `doc` holding configuration values (PLC-047): category "PLC
/// data", valid for part references.
pub fn configuration_properties(doc: &Document) -> Vec<crate::user_properties::UserProperty> {
    use crate::user_properties as up;
    up::all(doc)
        .into_iter()
        .filter(|p| p.part_references && up::CATEGORIES.get(p.category) == Some(&up::PLC_DATA))
        .collect()
}

/// The configuration values of card `card` (PLC-047): its part references' values of
/// `properties`.
fn configuration_values(
    doc: &Document,
    card: &Object,
    properties: &[crate::user_properties::UserProperty],
) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for r in crate::part_reference::references(doc, card.id) {
        for p in properties {
            let v = r
                .get(&p.name)
                .and_then(|v| crate::parts_exchange::encode(v, CONFIGURATION_LENGTHS))
                .unwrap_or_default();
            if !v.is_empty() {
                out.push((configuration_name(&p.name).to_string(), v));
            }
        }
    }
    out
}

/// The unit lengths among the configuration values are written in.
pub const CONFIGURATION_LENGTHS: crate::parts_exchange::LengthUnit =
    crate::parts_exchange::LengthUnit::Mm;

/// The channel numbers of a card's points (PLC-044), counted per subdevice and kind: from the
/// distance to the start address where every address gives one, else in the order of addresses
/// and designations.
fn number_channels(points: &mut [Point], card: &Object) {
    let subdevices = plc::subdevices(card);
    let (inputs, outputs) = plc::start_addresses(card);
    let mut groups: BTreeMap<(u16, i64), Vec<usize>> = BTreeMap::new();
    for (k, p) in points.iter().enumerate() {
        groups
            .entry((p.subdevice, p.kind as i64))
            .or_default()
            .push(k);
    }
    for ((subdevice, _), mut group) in groups {
        let kind = points[group[0]].kind;
        let start = match subdevices.iter().find(|s| s.index == subdevice) {
            Some(s) if kind.is_input() => s.start_inputs.as_str(),
            Some(s) => s.start_outputs.as_str(),
            None if kind.is_input() => inputs,
            None => outputs,
        };
        let digital = matches!(kind, Kind::DigitalInput | Kind::DigitalOutput);
        // The channel an address lies at, counted from byte 0 of the address space.
        let absolute = |p: &Point| -> Option<u64> {
            let n = numbers_in(&p.address);
            if digital {
                let [.., byte, bit] = n[..] else { return None };
                (bit < 8).then_some(byte * 8 + bit)
            } else {
                let byte = *n.last()?;
                (byte % 2 == 0).then_some(byte / 2)
            }
        };
        let per_byte = |b: u64| if digital { b * 8 } else { b / 2 };
        let at: Option<Vec<u64>> = group.iter().map(|k| absolute(&points[*k])).collect();
        if let Some(at) = at
            && at.iter().collect::<BTreeSet<_>>().len() == at.len()
            && let Some(lowest) = at.iter().min().copied()
        {
            let base = match start.trim().parse::<u64>() {
                Ok(b) if per_byte(b) <= lowest => per_byte(b),
                _ if digital => lowest / 8 * 8,
                _ => lowest,
            };
            // Farther apart than any module reaches, they are no channels of one module.
            if at.iter().all(|a| a - base < CHANNELS) {
                for (k, a) in group.iter().zip(at) {
                    points[*k].number = u32::try_from(a - base).unwrap_or(0);
                }
                continue;
            }
        }
        group.sort_by_key(|k| {
            let p = &points[*k];
            (
                numbers_in(&p.address),
                p.plug.clone(),
                numbers_in(&p.designation),
                p.designation.clone(),
            )
        });
        for (n, k) in (0..).zip(group) {
            points[k].number = n;
        }
    }
}

/// More channels of one kind than any module has.
const CHANNELS: u64 = 4096;

/// The numbers in `text`, in order.
fn numbers_in(text: &str) -> Vec<u64> {
    text.split(|c: char| !c.is_ascii_digit())
        .filter(|t| !t.is_empty())
        .filter_map(|t| t.parse().ok())
        .collect()
}

/// An accessory part of a device (PLC-044): a part reference at positions 2 to 50 whose part
/// has a PLC type designation, with its own GUID on the reference.
#[derive(Debug, Clone, PartialEq)]
pub struct Accessory {
    pub reference: ObjectId,
    pub guid: String,
    pub part: String,
    pub type_designation: String,
}

/// A physical network and the logical networks on it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Network {
    pub name: String,
    pub ports: Vec<ObjectId>,
    pub logical: BTreeSet<String>,
}

/// One configuration project as the exchange sees it (ADR-0144).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Model {
    pub project: String,
    pub devices: Vec<Device>,
    pub networks: Vec<Network>,
    /// Port-to-port connections drawn between exchanged ports (PLC-046), each pair once.
    pub links: Vec<(ObjectId, ObjectId)>,
    /// The terminal strips wired to exchanged I/O points (TRM-001: the terminal strip
    /// interchange format), with their terminal designations in strip order.
    pub strips: Vec<TerminalStrip>,
    /// The symbolic addresses without a point (PLC-044).
    pub free: Vec<FreeAddress>,
}

/// A terminal strip in the exchange (TRM-001).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TerminalStrip {
    pub dt: String,
    pub terminals: Vec<String>,
}

/// The configuration projects of the project's cards and bus ports, sorted.
pub fn configuration_projects(doc: &Document, c: &Completion) -> Vec<String> {
    let mut out: BTreeSet<String> = BTreeSet::new();
    for o in doc.of_class(function::CLASS) {
        if plc::kind(o).is_some() && Function(o).is_logical() {
            let p = plc::configuration_project(doc, o, c);
            if !p.is_empty() {
                out.insert(p.to_string());
            }
        }
    }
    out.into_iter().collect()
}

/// Whether point `o`'s category is never exchanged (PLC-040): supply points of every kind and
/// deactivated I/O points.
fn exchanged_point(o: &Object) -> bool {
    plc::is_active_io(o)
}

fn guid(o: &Object) -> String {
    o.props
        .get(GUID_KEY, GUID_SLOT)
        .and_then(Value::as_text)
        .unwrap_or("")
        .to_string()
}

fn texts(v: Option<&Value>) -> BTreeMap<String, String> {
    match v {
        Some(Value::MlText(ml)) => {
            ml.0.iter()
                .filter(|(_, t)| !t.is_empty())
                .map(|(l, t)| (l.0.clone(), t.clone()))
                .collect()
        }
        Some(Value::Text(t)) if !t.is_empty() => BTreeMap::from([(String::new(), t.clone())]),
        _ => BTreeMap::new(),
    }
}

/// The accessory parts of `card` (PLC-044): references after the first whose stored part has
/// a PLC type designation.
fn accessories(doc: &Document, card: &Object) -> Vec<Accessory> {
    crate::part_reference::references(doc, card.id)
        .into_iter()
        .skip(1)
        .filter_map(|r| {
            let number = r.text(crate::part_reference::NUMBER_KEY);
            let part = crate::part_reference::stored(
                doc,
                number,
                r.text(crate::part_reference::VARIANT_KEY),
            )?;
            let t = part.text(PART_TYPE_DESIGNATION_KEY);
            (!t.is_empty()).then(|| Accessory {
                reference: r.id,
                guid: r.text(ACCESSORY_GUID_KEY).to_string(),
                part: number.to_string(),
                type_designation: t.to_string(),
            })
        })
        .collect()
}

/// The manufacturer of `card`'s first part, from the project's parts (PLC-044, format 1.1).
fn manufacturer(doc: &Document, card: &Object) -> String {
    crate::part_reference::references(doc, card.id)
        .first()
        .and_then(|r| {
            crate::part_reference::stored(
                doc,
                r.text(crate::part_reference::NUMBER_KEY),
                r.text(crate::part_reference::VARIANT_KEY),
            )
        })
        .map(|p| p.text("part.manufacturer").to_string())
        .unwrap_or_default()
}

fn designation(o: &Object) -> String {
    o.props
        .get(crate::symbol::POINT_DESIGNATION, 1)
        .and_then(Value::as_text)
        .unwrap_or("")
        .to_string()
}

/// The one representation of a PLC function the exchange takes when several show it
/// (PLC-041: several placements are combined): bus ports from the single-line
/// representation, I/O points from the multi-line one, else the first by object order.
fn preferred(kind: Kind, a: &Object, b: &Object) -> bool {
    let want = if kind.is_bus_port() {
        Representation::SingleLine
    } else {
        Representation::MultiLine
    };
    let (ra, rb) = (Function(a).representation(), Function(b).representation());
    if (ra == want) != (rb == want) {
        return ra == want;
    }
    a.id < b.id
}

impl Model {
    /// The exchange model of configuration project `project` (PLC-039, PLC-041), its
    /// determined symbolic addresses and path function texts found as `found` says.
    pub fn build(doc: &Document, project: &str, c: &Completion, found: &Determination) -> Model {
        let cards = plc::cards(doc, c);
        let tracking = crate::plc_symbolic::Tracking::new(doc, c, &found.symbolic);
        // Every PLC function of the project, one representation per identity.
        let mut chosen: BTreeMap<[String; 4], &Object> = BTreeMap::new();
        let mut by_device: BTreeMap<String, Vec<[String; 4]>> = BTreeMap::new();
        for o in doc.of_class(function::CLASS) {
            let Some(k) = plc::kind(o) else { continue };
            if k == Kind::Box || !Function(o).is_logical() {
                continue;
            }
            if plc::configuration_project(doc, o, c) != project {
                continue;
            }
            if !(k.is_bus_port() || exchanged_point(o)) {
                continue;
            }
            let Some(id) = plc::identity(doc, o, c) else {
                continue;
            };
            match chosen.get(&id) {
                Some(prev) if !preferred(k, o, prev) => {}
                _ => {
                    if !chosen.contains_key(&id) {
                        by_device.entry(id[0].clone()).or_default().push(id.clone());
                    }
                    chosen.insert(id, o);
                }
            }
        }
        let configuration = configuration_properties(doc);
        let mut devices = Vec::new();
        let mut keys: BTreeSet<&String> = by_device.keys().collect();
        keys.extend(
            cards
                .iter()
                .filter(|(_, b)| b.text(plc::CONFIGURATION_PROJECT_KEY) == project)
                .map(|(k, _)| k),
        );
        for key in keys {
            let Some(card) = cards.get(key) else { continue };
            let mut ports = Vec::new();
            let mut points = Vec::new();
            for id in by_device.get(key).into_iter().flatten() {
                let o = chosen[id];
                let k = plc::kind(o).unwrap_or(Kind::Supply);
                if k.is_bus_port() {
                    ports.push(Port {
                        function: o.id,
                        guid: guid(o),
                        bus: BusSystem::of(o),
                        other_bus: o.text(plc::OTHER_BUS_SYSTEM_KEY).to_string(),
                        interface: o.text(plc::INTERFACE_KEY).to_string(),
                        plug: plc::plug_designation(doc, o),
                        physical_network: o.text(plc::PHYSICAL_NETWORK_KEY).to_string(),
                        logical_network: o.text(plc::LOGICAL_NETWORK_KEY).to_string(),
                        master: matches!(o.get(plc::MASTER_KEY), Some(Value::Bool(true))),
                        bus_id: o.text(plc::BUS_ID_KEY).to_string(),
                        subdevice: plc::subdevice_index(o),
                    });
                } else {
                    points.push(Point {
                        function: o.id,
                        guid: guid(o),
                        kind: k,
                        plug: plc::plug_designation(doc, o),
                        designation: designation(o),
                        channel: plc::channel_designation(doc, o, c),
                        number: 0,
                        address: o.text(plc::ADDRESS_KEY).to_string(),
                        symbolic: tracking.automatic(o),
                        udt_name: o.text(crate::plc_symbolic::UDT_NAME_KEY).to_string(),
                        udt_type: o.text(crate::plc_symbolic::UDT_TYPE_KEY).to_string(),
                        data_type: o.text(plc::DATA_TYPE_KEY).to_string(),
                        texts: texts(
                            crate::path_text::automatic(doc, o, &found.path_text)
                                .map(crate::path_text::single_line)
                                .as_ref(),
                        ),
                        subdevice: plc::subdevice_index(o),
                    });
                }
            }
            number_channels(&mut points, card);
            let (start_inputs, start_outputs) = plc::start_addresses(card);
            let area = |input: bool, start: &str, length: &str| {
                let length = card.text(length).trim();
                let used = points
                    .iter()
                    .any(|p: &Point| p.subdevice == 0 && p.kind.is_input() == input);
                if used || !(length.is_empty() || length == "0") {
                    Area {
                        start: start.to_string(),
                        length: length.to_string(),
                    }
                } else {
                    Area::default()
                }
            };
            devices.push(Device {
                is_cpu: plc::is_cpu(card),
                head_station: plc::is_head_station(card),
                manufacturer: manufacturer(doc, card),
                inputs: area(true, start_inputs, plc::LENGTH_INPUTS_KEY),
                outputs: area(false, start_outputs, plc::LENGTH_OUTPUTS_KEY),
                safety: plc::Safety::of(card, plc::SAFETY_KEYS, 0),
                card: card.id,
                guid: guid(card),
                dt: key.clone(),
                blocks: crate::device_tag::blocks_of(card)
                    .into_iter()
                    .filter(|(_, v)| !v.is_empty())
                    .collect(),
                name: card.text(CARD_NAME_KEY).to_string(),
                station: card.text(plc::STATION_KEY).to_string(),
                // A CPU box gives its full name, another card the short name it lists,
                // which lies in its own configuration project and station.
                cpu: plc::cpu(doc, card, c).map(|n| {
                    if plc::is_cpu(card) {
                        n
                    } else {
                        plc::full_cpu_name(project, card.text(plc::STATION_KEY), &n)
                    }
                }),
                rack: card.text(plc::RACK_KEY).to_string(),
                on_rack: card.text(plc::ON_RACK_KEY).to_string(),
                position: card.text(plc::POSITION_KEY).to_string(),
                identification: Identification::of(card),
                texts: texts(card.get(function::FUNCTION_TEXT_KEY)),
                accessories: accessories(doc, card),
                extras: Extras {
                    subdevices: plc::subdevices(card)
                        .into_iter()
                        .filter(|sd| {
                            !sd.start_inputs.is_empty()
                                || !sd.start_outputs.is_empty()
                                || !sd.type_designation.is_empty()
                                || !sd.index_in_file.is_empty()
                                || !sd.safety.is_empty()
                                || ports.iter().any(|p| p.subdevice == sd.index)
                                || points.iter().any(|p| p.subdevice == sd.index)
                        })
                        .collect(),
                    drives: drives(card),
                    drive_type: crate::part_reference::drive_type(doc, card),
                    template: card.text(DEVICE_TEMPLATE_KEY).to_string(),
                    station_template: card.text(STATION_TEMPLATE_KEY).to_string(),
                    configuration_values: configuration_values(doc, card, &configuration),
                },
                ports,
                points,
            });
        }
        // PLC-048: the bus ports of a plugged-in device flagged to manage them at its superior
        // device (the box whose Rack it sits on) belong to the superior device.
        let managed: Vec<(usize, usize)> = devices
            .iter()
            .enumerate()
            .filter(|(_, d)| {
                !d.on_rack.is_empty()
                    && doc.get(d.card).is_some_and(|o| {
                        matches!(o.get(plc::MANAGE_PORTS_KEY), Some(Value::Bool(true)))
                    })
            })
            .filter_map(|(k, d)| {
                let sup = devices
                    .iter()
                    .position(|s| s.card != d.card && !s.rack.is_empty() && s.rack == d.on_rack)?;
                Some((k, sup))
            })
            .collect();
        for (k, sup) in managed {
            let moved = std::mem::take(&mut devices[k].ports);
            devices[sup].ports.extend(moved);
        }
        let mut nets: BTreeMap<String, Network> = BTreeMap::new();
        for p in devices.iter().flat_map(|d| &d.ports) {
            if p.physical_network.is_empty() {
                continue;
            }
            let n = nets.entry(p.physical_network.clone()).or_default();
            n.name = p.physical_network.clone();
            n.ports.push(p.function);
            if !p.logical_network.is_empty() {
                n.logical.insert(p.logical_network.clone());
            }
        }
        // Drawn port-to-port connections, each end taken as its exchanged representation.
        let exchanged: BTreeMap<[String; 4], ObjectId> =
            chosen.iter().map(|(k, o)| (k.clone(), o.id)).collect();
        let as_exchanged = |id: ObjectId| {
            let o = doc.get(id)?;
            exchanged.get(&plc::identity(doc, o, c)?).copied()
        };
        let mut links: BTreeSet<(ObjectId, ObjectId)> = BTreeSet::new();
        for k in crate::connection::connections(doc) {
            if let (Some(a), Some(b)) = (k.source(), k.target())
                && let (Some(a), Some(b)) = (as_exchanged(a.function), as_exchanged(b.function))
                && a != b
            {
                links.insert((a.min(b), a.max(b)));
            }
        }
        // TRM-001: the strips of terminals connected to an exchanged I/O point.
        let points: BTreeSet<ObjectId> = devices
            .iter()
            .flat_map(|d| d.points.iter().map(|p| p.function))
            .collect();
        let point_dts: BTreeSet<String> = points
            .iter()
            .filter_map(|id| doc.get(*id))
            .map(|o| Function(o).device_key(c))
            .collect();
        let mut wired: BTreeSet<String> = BTreeSet::new();
        for k in crate::connection::connections(doc) {
            let (Some(a), Some(b)) = (k.source(), k.target()) else {
                continue;
            };
            for (t, other) in [(a.function, b.function), (b.function, a.function)] {
                let (Some(t), Some(o)) = (doc.get(t), doc.get(other)) else {
                    continue;
                };
                if crate::terminal::is_terminal(t)
                    && plc::is_point(o)
                    && point_dts.contains(&Function(o).device_key(c))
                {
                    wired.insert(Function(t).device_key(c));
                }
            }
        }
        let strips = crate::terminal::strips(doc, c)
            .into_iter()
            .filter(|s| wired.contains(&s.key))
            .map(|s| TerminalStrip {
                terminals: s
                    .terminals
                    .iter()
                    .filter_map(|id| doc.get(*id))
                    .map(|o| crate::terminal::designation(o).to_string())
                    .collect(),
                dt: s.key,
            })
            .collect();
        let cpus: BTreeSet<&str> = devices.iter().filter_map(|d| d.cpu.as_deref()).collect();
        let free = doc
            .of_class(crate::plc_list::FREE_CLASS)
            .filter(|o| cpus.contains(o.text(crate::plc_list::CPU_KEY)))
            .filter(|o| !o.text(plc::SYMBOLIC_ADDRESS_KEY).is_empty())
            .map(|o| FreeAddress {
                entry: o.id,
                guid: guid(o),
                cpu: o.text(crate::plc_list::CPU_KEY).to_string(),
                address: o.text(plc::ADDRESS_KEY).to_string(),
                symbolic: o.text(plc::SYMBOLIC_ADDRESS_KEY).to_string(),
                data_type: o.text(plc::DATA_TYPE_KEY).to_string(),
                texts: texts(o.get(function::FUNCTION_TEXT_KEY)),
            })
            .collect();
        Model {
            free,
            project: project.to_string(),
            devices,
            networks: nets.into_values().collect(),
            links: links.into_iter().collect(),
            strips,
        }
    }
}

crate::format::choice_enum!(
    /// The AutomationML AR APC format version (PLC-044, PLC-046).
    Version {
        V1_0 = 0 => "1.0",
        V1_1 = 1 => "1.1",
        V1_2 = 2 => "1.2",
        V1_3 = 3 => "1.3",
        V1_4 = 4 => "1.4",
    }
);

/// The export options (PLC-046).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Options {
    /// Which port connects to which; off writes only which devices are connected.
    pub port_interconnection: bool,
    pub accessories: bool,
    pub configuration_values: bool,
    pub drives: bool,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            port_interconnection: true,
            accessories: true,
            configuration_values: false,
            drives: false,
        }
    }
}

impl Options {
    /// Whether the configuration values option can be chosen in `v`: from 1.1 on.
    pub fn configuration_values_enabled(v: Version) -> bool {
        v.code() >= Version::V1_1.code()
    }

    /// Whether the drives option can be chosen in `v`: from 1.2 on.
    pub fn drives_enabled(v: Version) -> bool {
        v.code() >= Version::V1_2.code()
    }

    /// The options as `v` applies them: options its version lacks are ignored.
    pub fn effective(self, v: Version) -> Options {
        Options {
            configuration_values: self.configuration_values
                && Options::configuration_values_enabled(v),
            drives: self.drives && Options::drives_enabled(v),
            ..self
        }
    }
}

/// A PLC configuration program the export offers (PLC-041): its name, the format versions it
/// reads, and whether it takes one file per station in a directory.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Program {
    /// The converter id an action names it by (AUTO-034 `CONVERTERID`).
    pub id: &'static str,
    pub name: &'static str,
    pub versions: &'static [Version],
    pub per_station: bool,
}

const ALL_VERSIONS: &[Version] = &[
    Version::V1_0,
    Version::V1_1,
    Version::V1_2,
    Version::V1_3,
    Version::V1_4,
];

const fn aml(id: &'static str, name: &'static str) -> Program {
    Program {
        id,
        name,
        versions: ALL_VERSIONS,
        per_station: false,
    }
}

/// The configuration programs (PLC-041, AUTO-034): the PLC tools that read the AutomationML
/// recommendation (SYS-013); the classic tool takes one file per station.
pub const PROGRAMS: [Program; 10] = [
    aml("aml", "AutomationML (AR APC)"),
    aml("twincat3", "Beckhoff TwinCAT 3"),
    aml("nexeed", "Bosch Nexeed Automation"),
    aml("logicad3", "logi.cals logi.CAD 3"),
    aml("iqworks", "Mitsubishi iQ Works"),
    aml("plcnext", "Phoenix Contact PLCnext Engineer"),
    aml("studio5000", "Rockwell Studio 5000"),
    aml("tia", "Siemens TIA Portal"),
    aml("tiaselection", "Siemens TIA Selection Tool"),
    Program {
        id: "step7classic",
        name: "Siemens STEP 7 V5.6",
        versions: &[Version::V1_0],
        per_station: true,
    },
];

/// The program converter id `id` names (AUTO-034): by id or name, ignoring case; the generic
/// AutomationML entry when empty.
pub fn program(id: &str) -> Option<&'static Program> {
    let id = id.trim();
    if id.is_empty() {
        return PROGRAMS.first();
    }
    PROGRAMS
        .iter()
        .find(|p| p.id.eq_ignore_ascii_case(id) || p.name.eq_ignore_ascii_case(id))
}

/// The format version a text names (AUTO-034 `FORMAT`): `1.2`, `AutomationML 1.2`.
pub fn version(text: &str) -> Option<Version> {
    let t = text.trim();
    let t = t.strip_prefix("AutomationML").unwrap_or(t).trim();
    Version::ALL.iter().copied().find(|v| v.name() == t)
}

/// The export preparation (PLC-044) as changes, committed before writing:
/// * a GUID for every device, port, point, accessory and free address without one;
/// * a unique module name within each rack for cards without a PLC card name: the object
///   description, with `_1`, `_2`… when several share it, else a generated name. Only the
///   generated names are stored (in the PLC card name), as PLC-044 says.
///
/// `new_guid` makes the GUIDs, so tests can make them predictable.
pub fn prepare(model: &Model, doc: &Document, mut new_guid: impl FnMut() -> String) -> Vec<Change> {
    let mut out = Vec::new();
    for d in &model.devices {
        if d.guid.is_empty() {
            out.push(set_guid(d.card, new_guid()));
        }
        for p in &d.ports {
            if p.guid.is_empty() {
                out.push(set_guid(p.function, new_guid()));
            }
        }
        for p in &d.points {
            if p.guid.is_empty() {
                out.push(set_guid(p.function, new_guid()));
            }
        }
        for a in &d.accessories {
            if a.guid.is_empty() {
                out.push(Change::set(
                    a.reference,
                    ACCESSORY_GUID_KEY,
                    Value::Text(new_guid()),
                ));
            }
        }
    }
    for f in model.free.iter().filter(|f| f.guid.is_empty()) {
        out.push(set_guid(f.entry, new_guid()));
    }
    // Generated module names, where neither a card name nor an object description exists.
    let mut generated = 0;
    for d in &model.devices {
        let described = doc
            .get(d.card)
            .is_some_and(|o| !o.text(crate::plc::OBJECT_DESCRIPTION_KEY).is_empty());
        if d.name.is_empty() && !described {
            generated += 1;
            out.push(Change::set(
                d.card,
                CARD_NAME_KEY,
                Value::Text(format!(
                    "{}_{generated}",
                    d.dt.trim_start_matches(['-', '=', '+'])
                )),
            ));
        }
    }
    out
}

/// The module names written for `model`'s devices (PLC-044), in device order: the PLC card
/// name, else the object description, numbered `_1`, `_2`… within its rack when several devices
/// of one rack share it.
pub fn module_names(model: &Model, doc: &Document) -> Vec<String> {
    let base: Vec<String> = model
        .devices
        .iter()
        .map(|d| {
            if d.name.is_empty() {
                doc.get(d.card)
                    .map(|o| o.text(crate::plc::OBJECT_DESCRIPTION_KEY).to_string())
                    .unwrap_or_default()
            } else {
                d.name.clone()
            }
        })
        .collect();
    let rack = |d: &Device| {
        if d.on_rack.is_empty() {
            d.rack.clone()
        } else {
            d.on_rack.clone()
        }
    };
    let mut counts: BTreeMap<(String, String), usize> = BTreeMap::new();
    for (d, b) in model.devices.iter().zip(&base) {
        *counts.entry((rack(d), b.clone())).or_default() += 1;
    }
    let mut seen: BTreeMap<(String, String), usize> = BTreeMap::new();
    model
        .devices
        .iter()
        .zip(base)
        .map(|(d, b)| {
            let key = (rack(d), b.clone());
            if d.name.is_empty() && counts[&key] > 1 {
                let n = seen.entry(key).or_default();
                *n += 1;
                format!("{b}_{n}")
            } else {
                b
            }
        })
        .collect()
}

/// What a bus port must carry for the exchange, by its bus system (PLC-045): every system its
/// bus system; Ethernet-family systems the bus interface name and the plug designation; an
/// *other* system its free name (NEWS-016). The optional fields import but need rework.
pub fn missing_port_fields(p: &Port) -> Vec<&'static str> {
    let mut out = Vec::new();
    if p.bus == BusSystem::Undefined {
        out.push("bus system");
    }
    if p.bus == BusSystem::Other && p.other_bus.trim().is_empty() {
        out.push("other bus system name");
    }
    if p.bus.is_ethernet() {
        if p.interface.trim().is_empty() {
            out.push("bus interface name");
        }
        if p.plug.trim().is_empty() {
            out.push("plug designation");
        }
    }
    out
}

/// The components of the bus port graph: drawn connections between bus ports and the
/// internal links of one device's ports (PLC-007), as a port-to-component map.
fn port_components(doc: &Document, c: &Completion) -> BTreeMap<ObjectId, usize> {
    let mut parent: BTreeMap<ObjectId, ObjectId> = BTreeMap::new();
    fn find(p: &mut BTreeMap<ObjectId, ObjectId>, x: ObjectId) -> ObjectId {
        let mut r = x;
        while let Some(&up) = p.get(&r) {
            if up == r {
                break;
            }
            r = up;
        }
        p.insert(x, r);
        r
    }
    let is_port = |id: ObjectId| {
        doc.get(id)
            .and_then(plc::kind)
            .is_some_and(Kind::is_bus_port)
    };
    fn join(p: &mut BTreeMap<ObjectId, ObjectId>, a: ObjectId, b: ObjectId) {
        let (ra, rb) = (find(p, a), find(p, b));
        if ra != rb {
            p.insert(ra, rb);
        }
    }
    for k in crate::connection::connections(doc) {
        if let (Some(s), Some(t)) = (k.source(), k.target())
            && is_port(s.function)
            && is_port(t.function)
        {
            join(&mut parent, s.function, t.function);
        }
    }
    for (a, b) in plc::bus_links(doc, c) {
        join(&mut parent, a.function, b.function);
    }
    // Each representation of a port is the same port.
    let mut ids: BTreeMap<[String; 4], ObjectId> = BTreeMap::new();
    for o in doc.of_class(function::CLASS) {
        if plc::kind(o).is_some_and(Kind::is_bus_port)
            && let Some(id) = plc::identity(doc, o, c)
        {
            match ids.get(&id) {
                Some(first) => join(&mut parent, o.id, *first),
                None => {
                    ids.insert(id, o.id);
                }
            }
        }
    }
    let keys: Vec<ObjectId> = parent.keys().copied().collect();
    let mut roots: BTreeMap<ObjectId, usize> = BTreeMap::new();
    let mut out = BTreeMap::new();
    for k in keys {
        let r = find(&mut parent, k);
        let n = roots.len();
        let comp = *roots.entry(r).or_insert(n);
        out.insert(k, comp);
    }
    out
}

/// Whether channels may share their symbolic address (PLC-024): they all have one PLC address
/// and data type, or their PLC addresses follow each other.
fn one_address(
    doc: &Document,
    c: &Completion,
    symbolic: &crate::plc_symbolic::Options,
    points: &[&Point],
) -> bool {
    let first = points[0];
    if points
        .iter()
        .all(|p| p.address == first.address && p.data_type == first.data_type)
    {
        return true;
    }
    let (Some(o), Some(io)) = (
        doc.get(first.function),
        crate::plc_address::Io::of(first.kind),
    ) else {
        return false;
    };
    let scheme = symbolic.scheme(doc, o, c);
    let format = scheme.format(io);
    let Some(row) = scheme.row(io, &first.data_type) else {
        return false;
    };
    let Some(mut at) = points
        .iter()
        .map(|p| {
            (p.kind == first.kind)
                .then(|| format.read(&row.code, &p.address))
                .flatten()
        })
        .collect::<Option<Vec<_>>>()
    else {
        return false;
    };
    at.sort();
    at.windows(2)
        .all(|w| format.step(&w[0], &row.increment) == w[1])
}

/// The bus ports whose representations hold different bus data (PLC-040): the export takes the
/// single-line one, and nothing says whether it is the right one.
fn bus_data_issues(doc: &Document, c: &Completion) -> Vec<Issue> {
    let mut ports: BTreeMap<[String; 4], Vec<&Object>> = BTreeMap::new();
    for o in doc.of_class(function::CLASS) {
        if plc::kind(o).is_some_and(Kind::is_bus_port)
            && Function(o).is_logical()
            && let Some(id) = plc::identity(doc, o, c)
        {
            ports.entry(id).or_default().push(o);
        }
    }
    let registry = std::cell::LazyCell::new(crate::props::PropertyRegistry::standard);
    let mut out = Vec::new();
    for (id, mut reps) in ports {
        reps.sort_by_key(|o| {
            (
                Function(o).representation() != Representation::SingleLine,
                o.id,
            )
        });
        let differing: Vec<String> = plc::SHARED_BUS
            .iter()
            .filter(|k| {
                let mut values = reps.iter().filter_map(|o| o.get(k)).filter(|v| {
                    !matches!(v, Value::Bool(false) | Value::Int(0)) && v.as_text() != Some("")
                });
                let first = values.next();
                values.any(|v| Some(v) != first)
            })
            .map(|k| {
                registry
                    .get(function::CLASS, k)
                    .map_or_else(|| k.to_string(), |d| d.name.clone())
            })
            .collect();
        if !differing.is_empty() {
            let [dt, _, interface, plug] = id;
            let port: Vec<String> = [interface, plug]
                .into_iter()
                .filter(|t| !t.is_empty())
                .collect();
            out.push(Issue::new(
                reps[0].id,
                n::PLC_BUS_DATA_CONFLICT,
                [dt, port.join(":"), differing.join(", ")],
            ));
        }
    }
    out
}

/// The compression dropping bus data from every bus port that a single-line representation
/// shows, too (PLC-040): only that one keeps it.
pub fn drop_bus_data(doc: &Document, c: &Completion) -> Vec<Change> {
    let ports: Vec<(&Object, [String; 4])> = doc
        .of_class(function::CLASS)
        .filter(|o| plc::kind(o).is_some_and(Kind::is_bus_port) && Function(o).is_logical())
        .filter_map(|o| Some((o, plc::identity(doc, o, c)?)))
        .collect();
    let single_line = |o: &Object| Function(o).representation() == Representation::SingleLine;
    let shown: BTreeSet<&[String; 4]> = ports
        .iter()
        .filter(|(o, _)| single_line(o))
        .map(|(_, id)| id)
        .collect();
    ports
        .iter()
        .filter(|(o, id)| !single_line(o) && shown.contains(id))
        .flat_map(|(o, _)| {
            plc::SHARED_BUS
                .iter()
                .filter(|k| **k != plc::ADDRESS_KEY && o.get(k).is_some())
                .map(|k| Change::SetProp {
                    id: o.id,
                    key: (*k).into(),
                    slot: 0,
                    value: None,
                })
        })
        .collect()
}

/// The compression removing exchange GUIDs nothing uses (PLC-044): those of PLC functions in
/// no configuration project, which no export writes.
pub fn drop_unused_guids(doc: &Document, c: &Completion) -> Vec<Change> {
    doc.of_class(function::CLASS)
        .filter(|o| plc::kind(o).is_some() && !guid(o).is_empty())
        .filter(|o| plc::configuration_project(doc, o, c).is_empty())
        .map(|o| Change::SetProp {
            id: o.id,
            key: GUID_KEY.into(),
            slot: GUID_SLOT,
            value: None,
        })
        .collect()
}

/// The export preconditions of every configuration project (PLC-040, PLC-045) as check-run
/// messages: unidentified cards, boxes of an exported device without its configuration
/// project, cards on no rack or without a position, bus ports missing a required field,
/// logical networks over several physical ones, physical networks in pieces, I/O points
/// without symbolic address or data type, symbolic addresses used twice in a CPU and CPUs
/// a card names that the configuration project lacks.
pub fn issues(doc: &Document, c: &Completion, found: &Determination) -> Vec<Issue> {
    let mut out = bus_data_issues(doc, c);
    // The PLC boxes by device.
    let mut boxes: BTreeMap<String, Vec<&Object>> = BTreeMap::new();
    for b in doc.of_class(function::CLASS) {
        if plc::is_box(b) && Function(b).is_logical() {
            boxes.entry(Function(b).device_key(c)).or_default().push(b);
        }
    }
    let components = port_components(doc, c);
    for project in configuration_projects(doc, c) {
        let m = Model::build(doc, &project, c, found);
        let cpus: BTreeSet<String> = doc
            .of_class(function::CLASS)
            .filter_map(plc::cpu_of_box)
            .collect();
        let mut shared: BTreeMap<(String, String), Vec<&Point>> = BTreeMap::new();
        for d in &m.devices {
            let card = doc.get(d.card);
            // Every box of the device carries the configuration project.
            for b in boxes.get(&d.dt).into_iter().flatten() {
                if b.id == d.card {
                    continue;
                }
                if b.text(plc::CONFIGURATION_PROJECT_KEY).is_empty() {
                    out.push(Issue::new(
                        b.id,
                        n::PLC_EXPORT_NO_PROJECT,
                        [d.dt.clone(), project.clone()],
                    ));
                }
            }
            if d.identification.is_none() {
                out.push(Issue::new(
                    d.card,
                    n::PLC_EXPORT_UNIDENTIFIED,
                    [d.dt.clone()],
                ));
            }
            let head = card.is_some_and(|b| !b.text(plc::RACK_KEY).is_empty());
            if !head && d.on_rack.is_empty() && !d.points.is_empty() {
                out.push(Issue::new(d.card, n::PLC_EXPORT_NO_RACK, [d.dt.clone()]));
            }
            if !d.on_rack.is_empty() && d.position.is_empty() {
                out.push(Issue::new(
                    d.card,
                    n::PLC_EXPORT_NO_POSITION,
                    [d.dt.clone()],
                ));
            }
            for p in &d.ports {
                let missing = missing_port_fields(p);
                if !missing.is_empty() {
                    out.push(Issue::new(
                        p.function,
                        n::PLC_EXPORT_PORT_FIELDS,
                        [d.dt.clone(), p.plug.clone(), missing.join(", ")],
                    ));
                }
            }
            for cpu in card.map(plc::cpu_names).unwrap_or_default() {
                let full = plc::full_cpu_name(&project, &d.station, cpu);
                if card.is_some_and(|b| !plc::is_cpu(b)) && !cpus.contains(&full) {
                    out.push(Issue::new(
                        d.card,
                        n::PLC_EXPORT_CPU_MISSING,
                        [d.dt.clone(), full],
                    ));
                }
            }
            for p in &d.points {
                let point = if p.plug.is_empty() {
                    p.designation.clone()
                } else {
                    format!("{}:{}", p.plug, p.designation)
                };
                if p.symbolic.trim().is_empty() {
                    out.push(Issue::new(
                        p.function,
                        n::PLC_EXPORT_NO_SYMBOLIC,
                        [d.dt.clone(), point.clone()],
                    ));
                } else if let Some(cpu) = &d.cpu {
                    shared
                        .entry((cpu.clone(), p.full_symbolic()))
                        .or_default()
                        .push(p);
                }
                // PLC-024: the point separates the parts of a structured symbolic address.
                if [&p.udt_name, &p.udt_type].iter().any(|t| t.contains('.')) {
                    out.push(Issue::new(
                        p.function,
                        n::PLC_EXPORT_UDT_POINT,
                        [d.dt.clone(), point.clone()],
                    ));
                }
                if p.data_type.trim().is_empty() {
                    out.push(Issue::new(
                        p.function,
                        n::PLC_EXPORT_NO_DATA_TYPE,
                        [d.dt.clone(), point],
                    ));
                }
            }
        }
        for ((cpu, s), points) in shared {
            if points.len() > 1 && !one_address(doc, c, &found.symbolic, &points) {
                out.push(Issue::new(
                    points[1].function,
                    n::PLC_EXPORT_SYMBOLIC_TWICE,
                    [s, cpu, points.len().to_string()],
                ));
            }
        }
        // A logical network lies inside one physical network; a physical one is connected.
        let mut physical_of: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
        let ports: Vec<&Port> = m.devices.iter().flat_map(|d| &d.ports).collect();
        for p in &ports {
            if !p.logical_network.is_empty() {
                physical_of
                    .entry(&p.logical_network)
                    .or_default()
                    .insert(&p.physical_network);
            }
        }
        for (logical, physical) in physical_of {
            if physical.len() > 1 {
                let at = ports
                    .iter()
                    .find(|p| p.logical_network == logical)
                    .map(|p| p.function);
                if let Some(at) = at {
                    out.push(Issue::new(
                        at,
                        n::PLC_EXPORT_LOGICAL_SPLIT,
                        [
                            logical.to_string(),
                            physical.into_iter().collect::<Vec<_>>().join(", "),
                        ],
                    ));
                }
            }
        }
        for net in &m.networks {
            let comps: BTreeSet<Option<&usize>> =
                net.ports.iter().map(|p| components.get(p)).collect();
            // A port in no component has no connection at all: a piece of its own.
            let pieces = comps.iter().filter(|c| c.is_some()).count()
                + net
                    .ports
                    .iter()
                    .filter(|p| !components.contains_key(p))
                    .count();
            if net.ports.len() > 1 && pieces > 1 {
                out.push(Issue::new(
                    net.ports[0],
                    n::PLC_EXPORT_NETWORK_SPLIT,
                    [net.name.clone(), pieces.to_string()],
                ));
            }
        }
    }
    out
}

/// The cleanup copying each logical network master's physical network name to the network's
/// slaves (PLC-040), on request.
pub fn copy_network_names(doc: &Document) -> Vec<Change> {
    let ports: Vec<&Object> = doc
        .of_class(function::CLASS)
        .filter(|o| plc::kind(o).is_some_and(Kind::is_bus_port))
        .collect();
    let masters: BTreeMap<&str, &str> = ports
        .iter()
        .filter(|o| matches!(o.get(plc::MASTER_KEY), Some(Value::Bool(true))))
        .filter(|o| !o.text(plc::LOGICAL_NETWORK_KEY).is_empty())
        .map(|o| {
            (
                o.text(plc::LOGICAL_NETWORK_KEY),
                o.text(plc::PHYSICAL_NETWORK_KEY),
            )
        })
        .filter(|(_, p)| !p.is_empty())
        .collect();
    ports
        .iter()
        .filter_map(|o| {
            let name = masters.get(o.text(plc::LOGICAL_NETWORK_KEY))?;
            (o.text(plc::PHYSICAL_NETWORK_KEY) != *name).then(|| {
                Change::set(
                    o.id,
                    plc::PHYSICAL_NETWORK_KEY,
                    Value::Text(name.to_string()),
                )
            })
        })
        .collect()
}

/// The data type an I/O point of kind `k` takes when it has none (PLC-040): a bit for
/// digital points, a word for analog ones.
pub fn default_data_type(k: Kind) -> Option<&'static str> {
    match k {
        Kind::DigitalInput | Kind::DigitalOutput => Some("BOOL"),
        Kind::AnalogInput | Kind::AnalogOutput => Some("WORD"),
        _ => None,
    }
}

/// The data type the identifier of `address` stands for in `scheme` (PLC-040): that of the
/// addressing type of the point's kind with the longest matching identifier.
fn data_type_of_address(
    scheme: &crate::plc_address::PlcScheme,
    kind: Kind,
    address: &str,
) -> Option<String> {
    let io = crate::plc_address::Io::of(kind)?;
    scheme
        .types
        .iter()
        .filter(|t| t.io.is_input() == io.is_input())
        .filter(|t| !t.code.is_empty() && !t.data_type.is_empty())
        .filter(|t| scheme.format(t.io).read(&t.code, address).is_some())
        .max_by_key(|t| (t.code.len(), t.io == io))
        .map(|t| t.data_type.clone())
}

/// The correction filling empty data types of active I/O points (PLC-040), never overwriting a
/// value: from the identifier of the point's address, else from its kind.
pub fn fill_data_types(doc: &Document, c: &Completion, found: &Determination) -> Vec<Change> {
    doc.of_class(function::CLASS)
        .filter(|o| plc::is_active_io(o) && o.text(plc::DATA_TYPE_KEY).trim().is_empty())
        .filter_map(|o| {
            let kind = plc::kind(o)?;
            let address = o.text(plc::ADDRESS_KEY);
            let t = (!address.is_empty())
                .then(|| data_type_of_address(&found.symbolic.scheme(doc, o, c), kind, address))
                .flatten()
                .or_else(|| default_data_type(kind).map(str::to_string))?;
            Some(Change::set(o.id, plc::DATA_TYPE_KEY, Value::Text(t)))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::page::PageType;
    use crate::plc::tests::{DI, P, PORT, c, cpu_box, t};
    use seized_geom::pt;

    /// A CPU box K1 in project P, station S, CPU C, on rack R1; a card A1 at position 1 on
    /// that rack listing CPU C, with one digital input.
    fn project() -> (P, ObjectId, ObjectId) {
        let mut p = P::new(PageType::SchematicMultiLine);
        let k1 = cpu_box(&mut p, "K1", "P", "S", "C");
        p.s.commit_system(
            "rack",
            vec![
                Change::set(k1, plc::RACK_KEY, t("R1")),
                Change::set(k1, TYPE_DESIGNATION_KEY, t("6ES7 1")),
            ],
        )
        .unwrap();
        let a1 = p.add(
            plc::BOX_DEFINITION,
            "A1",
            None,
            &[
                (plc::CONFIGURATION_PROJECT_KEY, t("P")),
                (plc::STATION_KEY, t("S")),
                (function::MAIN_KEY, Value::Bool(true)),
                (plc::ON_RACK_KEY, t("R1")),
                (plc::POSITION_KEY, t("1")),
                (TYPE_DESIGNATION_KEY, t("6ES7 2")),
                (DESCRIPTION_FILE_KEY, t("C:\\gsd\\GSDML-A1.xml")),
            ],
        );
        p.s.commit_system(
            "cpu",
            vec![Change::SetProp {
                id: a1,
                key: plc::CPU_NAME_KEY.into(),
                slot: 1,
                value: Some(t("C")),
            }],
        )
        .unwrap();
        let di = p.point(
            DI,
            "A1",
            pt(0.0, 0.0),
            "1",
            &[
                (plc::SYMBOLIC_ADDRESS_KEY, t("Start")),
                (plc::DATA_TYPE_KEY, t("BOOL")),
            ],
        );
        (p, a1, di)
    }

    fn opts() -> Determination {
        Determination::default()
    }

    fn numbers(p: &P) -> Vec<u32> {
        issues(&p.s.doc, &c(), &opts())
            .iter()
            .map(|i| i.number)
            .collect()
    }

    #[test]
    fn a_card_with_file_and_type_designation_is_identified_by_the_file() {
        // PLC-039 AC.
        let (p, a1, di) = project();
        let m = Model::build(&p.s.doc, "P", &c(), &opts());
        let d = m.devices.iter().find(|d| d.card == a1).unwrap();
        assert_eq!(
            d.identification,
            Some(Identification::DescriptionFile {
                file: "GSDML-A1.xml".into(),
                object_description: String::new(),
                index: String::new(),
            })
        );
        assert_eq!(d.points.len(), 1);
        assert_eq!(d.points[0].function, di);
        assert_eq!(d.cpu.as_deref(), Some("P.S.C"));
        assert!(
            numbers(&p).is_empty(),
            "{:?}",
            issues(&p.s.doc, &c(), &opts())
        );
    }

    #[test]
    fn the_checks_report_a_point_without_symbolic_address_before_export() {
        // PLC-040 AC; PLC-045 AC: an Ethernet port without bus interface name.
        let (mut p, a1, di) = project();
        p.s.commit_system(
            "clear",
            vec![
                Change::set(di, plc::SYMBOLIC_ADDRESS_KEY, t("")),
                Change::set(di, plc::DATA_TYPE_KEY, t("")),
            ],
        )
        .unwrap();
        let port = p.add(
            PORT,
            "A1",
            None,
            &[(plc::BUS_SYSTEM_KEY, Value::Int(BusSystem::Profinet.code()))],
        );
        let found = issues(&p.s.doc, &c(), &opts());
        assert!(
            found
                .iter()
                .any(|i| i.object == di && i.number == n::PLC_EXPORT_NO_SYMBOLIC)
        );
        assert!(
            found
                .iter()
                .any(|i| i.object == di && i.number == n::PLC_EXPORT_NO_DATA_TYPE)
        );
        let fields = found
            .iter()
            .find(|i| i.object == port && i.number == n::PLC_EXPORT_PORT_FIELDS)
            .unwrap();
        assert!(fields.args[2].contains("bus interface name"));
        // The data-type correction fills the point and nothing else.
        let fill = fill_data_types(&p.s.doc, &c(), &opts());
        assert_eq!(fill.len(), 1);
        p.s.commit_system("fill", fill).unwrap();
        assert_eq!(p.o(di).text(plc::DATA_TYPE_KEY), "BOOL");
        // Without identification and position, the card is reported too.
        p.s.commit_system(
            "id",
            vec![
                Change::set(a1, TYPE_DESIGNATION_KEY, t("")),
                Change::set(a1, DESCRIPTION_FILE_KEY, t("")),
                Change::set(a1, plc::POSITION_KEY, t("")),
            ],
        )
        .unwrap();
        let ns = numbers(&p);
        assert!(ns.contains(&n::PLC_EXPORT_UNIDENTIFIED));
        assert!(ns.contains(&n::PLC_EXPORT_NO_POSITION));
    }

    #[test]
    fn configuration_values_drop_the_first_prefix() {
        // PLC-047 AC: a part with two user properties yields two configuration values named
        // without the first prefix.
        let (p, a1, _) = project();
        let mut doc = p.s.doc.clone();
        let root = doc
            .of_class(crate::props::class::PROJECT)
            .next()
            .unwrap()
            .id;
        for name in ["Vendor.Pressure", "Vendor.Safe.Start"] {
            let mut d = Object::new(crate::user_properties::CLASS);
            d.parent = Some(root);
            for (k, v) in [
                (crate::user_properties::NAME_KEY, Value::Text(name.into())),
                (crate::user_properties::CATEGORY_KEY, Value::Int(5)),
                (
                    crate::user_properties::PART_REFERENCES_KEY,
                    Value::Bool(true),
                ),
            ] {
                d.props.insert_raw(k, 0, v);
            }
            doc.insert(d);
        }
        let mut r = Object::new(crate::part_reference::CLASS);
        r.parent = Some(a1);
        r.props
            .insert_raw("Vendor.Pressure", 0, Value::Text("4 bar".into()));
        r.props
            .insert_raw("Vendor.Safe.Start", 0, Value::Text("off".into()));
        doc.insert(r);
        let card = doc.get(a1).unwrap();
        assert_eq!(
            configuration_values(&doc, card, &configuration_properties(&doc)),
            [
                ("Pressure".to_string(), "4 bar".to_string()),
                ("Safe.Start".to_string(), "off".to_string())
            ]
        );
    }

    #[test]
    fn plugged_ports_are_managed_at_the_superior_device() {
        // PLC-048 AC: a plugged adapter's ports appear under the superior device.
        let (mut p, _, _) = project();
        let adapter = p.add(
            plc::BOX_DEFINITION,
            "A9",
            None,
            &[
                (plc::CONFIGURATION_PROJECT_KEY, t("P")),
                (function::MAIN_KEY, Value::Bool(true)),
                (plc::ON_RACK_KEY, t("R1")),
                (plc::POSITION_KEY, t("9")),
                (plc::MANAGE_PORTS_KEY, Value::Bool(true)),
            ],
        );
        let port = p.add(
            PORT,
            "A9",
            None,
            &[(plc::BUS_SYSTEM_KEY, Value::Int(BusSystem::Profinet.code()))],
        );
        let m = Model::build(&p.s.doc, "P", &c(), &opts());
        let sup = m.devices.iter().find(|d| d.dt.ends_with("K1")).unwrap();
        assert!(sup.ports.iter().any(|x| x.function == port));
        let plugged = m.devices.iter().find(|d| d.card == adapter).unwrap();
        assert!(plugged.ports.is_empty());
    }

    #[test]
    fn networks_logical_inside_physical_and_the_master_name_copied() {
        let (mut p, _, _) = project();
        let port = |p: &mut P, dt: &str, phys: &str, master: bool| {
            p.add(
                PORT,
                dt,
                None,
                &[
                    (plc::BUS_SYSTEM_KEY, Value::Int(BusSystem::Profibus.code())),
                    (plc::CONFIGURATION_PROJECT_KEY, t("P")),
                    (plc::PHYSICAL_NETWORK_KEY, t(phys)),
                    (plc::LOGICAL_NETWORK_KEY, t("DP1")),
                    (plc::MASTER_KEY, Value::Bool(master)),
                ],
            )
        };
        let m = port(&mut p, "K1", "PN1", true);
        let s = port(&mut p, "A1", "PN2", false);
        let ns = numbers(&p);
        assert!(ns.contains(&n::PLC_EXPORT_LOGICAL_SPLIT), "{ns:?}");
        let fix = copy_network_names(&p.s.doc);
        assert_eq!(fix.len(), 1);
        p.s.commit_system("fix", fix).unwrap();
        assert_eq!(p.o(s).text(plc::PHYSICAL_NETWORK_KEY), "PN1");
        assert!(!numbers(&p).contains(&n::PLC_EXPORT_LOGICAL_SPLIT));
        // The two ports of PN1 are not connected: the network is in two pieces.
        assert!(numbers(&p).contains(&n::PLC_EXPORT_NETWORK_SPLIT));
        let _ = m;
    }
}
