//! The PLC model (T4.22, ADR-0040; spec PLC-001…013, PLC-035…038): PLC boxes, I/O points
//! and bus ports are functions of the PLC definitions; everything else is derived from their
//! properties and their placement.
//!
//! * A **card** is the device of a PLC box: the box flagged main function holds its data
//!   (PLC-003), points join it by DT (PLC-010).
//! * A **CPU** is a box with the CPU flag; its full name is
//!   `configuration project.station ID.CPU name` (PLC-001). Other cards list the CPUs that
//!   process their signals; the first of them is the address space of their points.
//! * **Channels** (PLC-008, PLC-009): every active I/O point opens one; supply points and
//!   deactivated I/O points join one by channel designation, else by the graphical search.
//! * **Bus ports** (PLC-007): ports of one DT and one bus system are connected internally by
//!   the connection update, without a drawn wire.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use crate::connection::End;
use crate::device_tag::Completion;
use crate::format::Choice;
use crate::function::{self, Function, Representation};
use crate::function_definitions::ReportRole;
use crate::object::{Document, Object, ObjectId};
use crate::page::{PageRef, PageType};
use crate::point_logic::Signal;
use crate::value::Value;
use seized_geom::Point;

// PLC box and structure data (PLC-035, PLC-036).
pub const CONFIGURATION_PROJECT_KEY: &str = "configuration_project_at_plc_boxes_and_bus_ports";
pub const STATION_KEY: &str = "plc_station_id";
pub const CPU_KEY: &str = "cpu";
/// The CPU names, slots 1 to 128 (PLC-036).
pub const CPU_NAME_KEY: &str = "cpu_name";
pub const CPU_NAMES: u16 = 128;
pub const RACK_KEY: &str = "rack";
pub const ON_RACK_KEY: &str = "plc_card_is_placed_on_rack_id";
pub const POSITION_KEY: &str = "position_slot_module";
pub const HEAD_STATION_KEY: &str = "bus_coupler_head_station";
pub const ON_HEAD_STATION_KEY: &str = "plc_card_is_placed_on_head_station";
pub const POWER_SUPPLY_KEY: &str = "power_supply";
pub const BUS_DISTRIBUTION_KEY: &str = "bus_distribution_device";
pub const MANAGE_PORTS_KEY: &str = "manage_bus_ports_at_the_superior_device";
pub const SCHEME_KEY: &str = "plc_specific_settings";
pub const START_ADDRESS_KEY: &str = "start_address_of_plc_card";
/// The outputs' start of a mixed card (PLC-035); not in the generated catalog.
pub const START_ADDRESS_2_KEY: &str = "start_address_2_of_plc_card";
pub const LENGTH_INPUTS_KEY: &str = "plc_device_data_length_inputs";
pub const LENGTH_OUTPUTS_KEY: &str = "plc_device_data_length_outputs";
/// The place of a PLC card in its configuration: data of the card's main function.
pub const STRUCTURE_KEYS: [&str; 12] = [
    CONFIGURATION_PROJECT_KEY,
    STATION_KEY,
    CPU_KEY,
    CPU_NAME_KEY,
    RACK_KEY,
    ON_RACK_KEY,
    POSITION_KEY,
    HEAD_STATION_KEY,
    ON_HEAD_STATION_KEY,
    POWER_SUPPLY_KEY,
    BUS_DISTRIBUTION_KEY,
    SCHEME_KEY,
];
pub const OBJECT_DESCRIPTION_KEY: &str = "object_description";
/// The full name of a CPU box, derived (PLC-001).
pub const CPU_NAME_COMPUTED_KEY: &str = "cpu_name_computed";
/// The CPU names of a card, semicolon separated, derived (PLC-035).
pub const CPU_INDIRECT_KEY: &str = "cpu_indirect";
pub const CONFIGURATION_PROJECT_INDIRECT_KEY: &str = "configuration_project_indirect";
pub const STATION_INDIRECT_KEY: &str = "plc_station_id_indirect";

// PLC connection points (PLC-005, PLC-037).
pub const ADDRESS_KEY: &str = "plc_address";
pub const SYMBOLIC_ADDRESS_KEY: &str = "symbolic_address";
pub const CHANNEL_KEY: &str = "channel_designation";
/// The channel designation as it applies: own, else the channel's (PLC-008), derived.
pub const CHANNEL_AUTOMATIC_KEY: &str = "channel_designation_automatic";
pub const CHANNEL_SUPPRESS_KEY: &str = "channel_designation_automatic_suppress_search";
pub const PLUG_KEY: &str = "plug_designation";
/// The plug designation as it applies: own, else adopted (PLC-010), derived.
pub const PLUG_AUTOMATIC_KEY: &str = "plug_designation_automatic";
pub const PLUG_SUPPRESS_KEY: &str = "plug_designation_automatic_suppress_search";
pub const DATA_TYPE_KEY: &str = "data_type";
pub const SIGNAL_RANGE_KEY: &str = "signal_range";
pub const DEACTIVATED_KEY: &str = "deactivated_i_o_connection_point";

// Bus ports (PLC-038).
pub const BUS_SYSTEM_KEY: &str = "bus_system";
pub const OTHER_BUS_SYSTEM_KEY: &str = "other_bus_system_name";
pub const INTERFACE_KEY: &str = "bus_interface_name";
pub const MAIN_PORT_KEY: &str = "bus_interface_main_bus_port";
pub const PHYSICAL_NETWORK_KEY: &str = "physical_network_name";
pub const BUS_ID_KEY: &str = "physical_network_bus_id_item_number";
pub const SUBNET_KEY: &str = "subnet_mask";
pub const BUS_ID_2_KEY: &str = "physical_network_bus_id_item_number_2";
pub const IGNORE_BUS_ID_KEY: &str = "ignore_missing_bus_id";
pub const LOGICAL_NETWORK_KEY: &str = "logical_network_name";
pub const MASTER_KEY: &str = "logical_network_bus_port_is_master";
/// A bus port's configuration project as it applies: own, else its box's (PLC-038).
pub const CONFIGURATION_PROJECT_AUTOMATIC_KEY: &str =
    "configuration_project_automatic_at_bus_ports";

/// The PLC box definition, which PLC boxes are drawn with (PLC-011).
pub const BOX_DEFINITION: &str = "electrical_engineering/plc_bus/plc_box/plc_box/plc_box";

crate::format::choice_enum!(
    /// A bus port's bus system (PLC-038). The codes are stored; new systems go at the end.
    BusSystem {
        Undefined = 0 => "Undefined",
        Profibus = 1 => "PROFIBUS",
        Ethernet = 2 => "Ethernet",
        Profinet = 3 => "PROFINET",
        Asi = 4 => "AS-Interface",
        CanOpen = 5 => "CANopen",
        DeviceNet = 6 => "DeviceNet",
        EtherCat = 7 => "EtherCAT",
        EtherCatG = 8 => "EtherCAT G",
        EtherCatP = 9 => "EtherCAT P",
        EtherNetIp = 10 => "EtherNet/IP",
        ModbusTcp = 11 => "Modbus-TCP",
        ModbusRtu = 12 => "Modbus RTU",
        Powerlink = 13 => "POWERLINK",
        Sercos3 = 14 => "SERCOS III",
        Bacnet = 15 => "BACnet",
        CcLinkIeControl = 16 => "CC-Link IE Control",
        CcLinkIeField = 17 => "CC-Link IE Field",
        CcLinkIeFieldBasic = 18 => "CC-Link IE Field Basic",
        Sscnet3 = 19 => "SSCNET III",
        Varan = 20 => "VARAN",
        Interbus = 21 => "INTERBUS",
        IoLink = 22 => "IO-Link",
        DriveCliq = 23 => "DRIVE-CLiQ",
        LocalBus = 24 => "Local-bus extension",
        PortToPort = 25 => "PortToPort",
        EtConnection = 26 => "ET connection",
        Other = 27 => "Other bus systems",
        CanBus = 28 => "CANbus",
        FoundationFieldbus = 29 => "FOUNDATION Fieldbus",
        Lightbus = 30 => "Lightbus",
        Modbus = 31 => "Modbus",
        Mpi = 32 => "MPI",
        X2x = 33 => "X2X",
        CcLink = 34 => "CC-Link",
        CcLinkIe = 35 => "CC-Link IE",
        ControlNet = 36 => "ControlNet",
        Dali = 37 => "DALI",
        Eib = 38 => "EIB",
        Knx = 39 => "KNX",
        Fipio = 40 => "FIPIO",
        Lon = 41 => "LON",
        Rs232 = 42 => "RS232",
        Rs485 = 43 => "RS485",
        Sercos = 44 => "SERCOS interface",
        Usb = 45 => "USB",
        IpLink = 46 => "IPLink",
        Axioline = 47 => "Axioline",
        DioBus = 48 => "DIOBus",
        RioBus = 49 => "RIOBus",
        ErioBus = 50 => "ERIOBus",
        RioDioBus = 51 => "RIO/DIO bus",
        MdiIoBus = 52 => "MDI I/O bus",
        Ssi = 53 => "SSI",
        MelsecnetH = 54 => "MELSECNET/H",
        LocalBusRack = 55 => "Local bus (rack / PLC card)",
    }
);

impl BusSystem {
    pub fn of(o: &Object) -> BusSystem {
        let code = o.get(BUS_SYSTEM_KEY).and_then(Value::as_int).unwrap_or(0);
        Self::ALL
            .iter()
            .copied()
            .find(|b| b.code() == code)
            .unwrap_or_default()
    }

    /// The Ethernet family (PLC-007): mutually compatible, alternatively usable interfaces.
    pub fn is_ethernet(self) -> bool {
        use BusSystem as B;
        matches!(
            self,
            B::Bacnet
                | B::CcLinkIeControl
                | B::CcLinkIeField
                | B::CcLinkIeFieldBasic
                | B::EtherCat
                | B::EtherCatG
                | B::EtherCatP
                | B::Ethernet
                | B::EtherNetIp
                | B::ModbusTcp
                | B::Powerlink
                | B::Profinet
                | B::Sercos3
                | B::Sscnet3
                | B::Varan
        )
    }

    /// Systems that form no network: only their port-to-port connections count (PLC-038).
    pub fn forms_network(self) -> bool {
        use BusSystem as B;
        !matches!(
            self,
            B::LocalBus | B::DriveCliq | B::IoLink | B::PortToPort | B::EtConnection
        )
    }

    /// Whether a port of `self` may stand for one of `other` (PLC-007): the same system, two of
    /// the Ethernet family, or "Other bus systems" on either side.
    pub fn compatible(self, other: BusSystem) -> bool {
        self == other
            || (self.is_ethernet() && other.is_ethernet())
            || self == BusSystem::Other
            || other == BusSystem::Other
    }
}

/// What a PLC function is (PLC-005…008).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    /// A card, rack, CPU or head station: a PLC box (PLC-003).
    Box,
    DigitalInput,
    DigitalOutput,
    AnalogInput,
    AnalogOutput,
    /// A power supply or card power supply point, and any multifunction point whose type of
    /// signal is no input or output (PLC-006).
    Supply,
    /// A network / bus cable connection point (PLC-007).
    BusPort,
    /// A bus port of a passive device (terminal, pin, switch, repeater), connected to every
    /// other of its DT like a busbar point (PLC-007).
    SwitchPort,
}

impl Kind {
    /// An input or output: a point that can open a channel and take an address.
    pub fn is_io(self) -> bool {
        matches!(
            self,
            Kind::DigitalInput | Kind::DigitalOutput | Kind::AnalogInput | Kind::AnalogOutput
        )
    }

    pub fn is_input(self) -> bool {
        matches!(self, Kind::DigitalInput | Kind::AnalogInput)
    }

    pub fn is_bus_port(self) -> bool {
        matches!(self, Kind::BusPort | Kind::SwitchPort)
    }

    fn of_signal(s: Signal) -> Option<Kind> {
        Some(match s {
            Signal::DigitalInput => Kind::DigitalInput,
            Signal::DigitalOutput => Kind::DigitalOutput,
            Signal::AnalogInput => Kind::AnalogInput,
            Signal::AnalogOutput => Kind::AnalogOutput,
            _ => return None,
        })
    }
}

fn role(o: &Object) -> Option<ReportRole> {
    if o.class != function::CLASS {
        return None;
    }
    Function(o).definition().map(|d| d.report)
}

pub fn is_box(o: &Object) -> bool {
    role(o) == Some(ReportRole::PlcBox)
}

pub fn is_point(o: &Object) -> bool {
    role(o) == Some(ReportRole::PlcPoint)
}

/// Whether functions of definition `d` are bus ports: network / bus cable connection points
/// (PLC-007).
pub fn is_bus_port_definition(d: &crate::function_definitions::Definition) -> bool {
    d.report == ReportRole::PlcPoint && d.path[3].to_lowercase().contains("network / bus cable")
}

/// Which PLC connection points a definition is for: bus ports and normal points are object
/// types of their own (NEWS-015).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PointType {
    BusPort,
    Point,
}

/// The type of point functions of definition `d` are; none for other functions.
pub fn point_type(d: &crate::function_definitions::Definition) -> Option<PointType> {
    (d.report == ReportRole::PlcPoint).then(|| {
        if is_bus_port_definition(d) {
            PointType::BusPort
        } else {
            PointType::Point
        }
    })
}

/// What PLC function `o` is; none for other functions. A point's kind comes from the type
/// of signal of its points: the first input or output decides, so a relay output (DO and
/// a supply point) is an output and a multifunction point follows its signal (PLC-006).
pub fn kind(o: &Object) -> Option<Kind> {
    let d = Function(o).definition()?;
    match d.report {
        ReportRole::PlcBox => return Some(Kind::Box),
        ReportRole::PlcPoint => {}
        _ => return None,
    }
    if is_bus_port_definition(d) {
        return Some(if d.name().to_lowercase().contains("switch connection") {
            Kind::SwitchPort
        } else {
            Kind::BusPort
        });
    }
    Some(
        Function(o)
            .logic()
            .iter()
            .find_map(|l| Kind::of_signal(l.signal))
            .unwrap_or(Kind::Supply),
    )
}

/// Whether `o` is an I/O point flagged "Deactivated I/O connection point" (PLC-008): it
/// counts as a supply point of its channel.
pub fn is_deactivated(o: &Object) -> bool {
    matches!(o.get(DEACTIVATED_KEY), Some(Value::Bool(true)))
}

/// Whether `o` is an active I/O point: one that opens a channel and is exported (PLC-008).
pub fn is_active_io(o: &Object) -> bool {
    kind(o).is_some_and(Kind::is_io) && !is_deactivated(o)
}

/// Whether `o` belongs to a channel without opening one: a supply point or a deactivated
/// I/O point (PLC-008).
pub fn is_channel_member(o: &Object) -> bool {
    match kind(o) {
        Some(Kind::Supply) => true,
        Some(k) if k.is_io() => is_deactivated(o),
        _ => false,
    }
}

fn flag(o: &Object, key: &str) -> bool {
    matches!(o.get(key), Some(Value::Bool(true)))
}

/// The card of PLC function `o` (PLC-003, PLC-010): the PLC box of its device flagged main
/// function, else its first PLC box; for a box without a DT, the box itself.
pub fn card<'a>(doc: &'a Document, o: &'a Object, c: &Completion) -> Option<&'a Object> {
    let key = Function(o).device_key(c);
    if key.is_empty() {
        return is_box(o).then_some(o);
    }
    let boxes: Vec<&Object> = doc
        .of_class(function::CLASS)
        .filter(|b| is_box(b) && Function(b).is_logical() && Function(b).device_key(c) == key)
        .collect();
    card_of(&boxes)
}

/// The card among the PLC boxes of one device: the main function, else the first.
fn card_of<'a>(boxes: &[&'a Object]) -> Option<&'a Object> {
    boxes
        .iter()
        .copied()
        .find(|b| Function(b).is_main())
        .or_else(|| boxes.iter().copied().min_by_key(|b| b.id))
}

/// The project's cards by device key (PLC-003), as [`card`] finds them, in one pass.
pub fn cards<'a>(
    doc: &'a Document,
    c: &Completion,
) -> std::collections::BTreeMap<String, &'a Object> {
    let mut boxes: std::collections::BTreeMap<String, Vec<&Object>> = Default::default();
    for b in doc.of_class(function::CLASS) {
        if is_box(b) && Function(b).is_logical() {
            let key = Function(b).device_key(c);
            if !key.is_empty() {
                boxes.entry(key).or_default().push(b);
            }
        }
    }
    boxes
        .into_iter()
        .filter_map(|(k, v)| Some((k, card_of(&v)?)))
        .collect()
}

/// A point's or bus port's PLC subdevice (PLC-023), 1 to [`SUBDEVICES`]; 0 for the card itself.
pub const SUBDEVICE_INDEX_KEY: &str = "plc_subdevice_index";
pub const SUBDEVICES: u16 = 12;
/// A card's subdevices, slot = subdevice index (PLC-023).
pub const SUBDEVICE_NAME_KEY: &str = "plc_subdevice_name";
pub const SUBDEVICE_POSITION_KEY: &str = "plc_subdevice_position_slot_module";
pub const SUBDEVICE_START_INPUTS_KEY: &str = "plc_subdevice_start_address_inputs";
pub const SUBDEVICE_START_OUTPUTS_KEY: &str = "plc_subdevice_start_address_outputs";
pub const SUBDEVICE_LENGTH_INPUTS_KEY: &str = "plc_subdevice_data_length_inputs";
pub const SUBDEVICE_LENGTH_OUTPUTS_KEY: &str = "plc_subdevice_data_length_outputs";
pub const SUBDEVICE_TYPE_KEY: &str = "plc_subdevice_plc_type_designation";
pub const SUBDEVICE_INDEX_IN_FILE_KEY: &str = "plc_subdevice_device_description_index_in_file";

pub const SUBDEVICE_SAFETY_KEYS: [&str; 4] = [
    "plc_subdevice_safety_address_source",
    "plc_subdevice_safety_address_target",
    "plc_subdevice_safety_address_lower_value",
    "plc_subdevice_safety_address_upper_value",
];
/// A card's own safety addresses, in the order of [`Safety`].
pub const SAFETY_KEYS: [&str; 4] = [
    "safety_address_source",
    "safety_address_target",
    "safety_address_lower_value",
    "safety_address_upper_value",
];

/// The addresses of a card or subdevice in a safety network (PLC-023): source and target are
/// entered, the limits come from the PLC tool.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Safety {
    pub source: String,
    pub target: String,
    pub lower: String,
    pub upper: String,
}

impl Safety {
    /// The addresses `o` has under `keys` in `slot`.
    pub fn of(o: &Object, keys: [&str; 4], slot: u16) -> Safety {
        let [source, target, lower, upper] = keys.map(|k| {
            o.props
                .get(k, slot)
                .and_then(Value::as_text)
                .unwrap_or("")
                .to_string()
        });
        Safety {
            source,
            target,
            lower,
            upper,
        }
    }

    /// The four values in the order of the keys.
    pub fn values(&self) -> [&str; 4] {
        [&self.source, &self.target, &self.lower, &self.upper]
    }

    pub fn is_empty(&self) -> bool {
        self.values().iter().all(|v| v.is_empty())
    }
}

/// The subdevice index of point or port `o` (PLC-023): 0 when it belongs to the card itself.
pub fn subdevice_index(o: &Object) -> u16 {
    o.get(SUBDEVICE_INDEX_KEY)
        .and_then(Value::as_int)
        .and_then(|i| u16::try_from(i).ok())
        .filter(|i| (1..=SUBDEVICES).contains(i))
        .unwrap_or(0)
}

/// The start address point `o` counts from on card `card` when it belongs to a subdevice
/// with one (PLC-023): the subdevice's start address for inputs or outputs.
pub fn subdevice_start(card: &Object, o: &Object, output: bool) -> Option<String> {
    let k = subdevice_index(o);
    if k == 0 {
        return None;
    }
    let key = if output {
        SUBDEVICE_START_OUTPUTS_KEY
    } else {
        SUBDEVICE_START_INPUTS_KEY
    };
    card.props
        .get(key, k)
        .and_then(Value::as_text)
        .filter(|t| !t.trim().is_empty())
        .map(str::to_string)
}

/// A subdevice of a card (PLC-023).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Subdevice {
    pub index: u16,
    pub name: String,
    pub position: String,
    pub start_inputs: String,
    pub start_outputs: String,
    /// The data lengths in bits: for checks and the address space only.
    pub length_inputs: String,
    pub length_outputs: String,
    pub type_designation: String,
    pub index_in_file: String,
    pub safety: Safety,
}

/// A part's subdevice data and the card's property a selection copies it to (PLC-023), slot by
/// slot.
pub const SUBDEVICE_TRANSFER: [(&str, &str); 6] = [
    ("part.plc_subdevice_n_name", SUBDEVICE_NAME_KEY),
    (
        "part.plc_subdevice_n_position_slot_module",
        SUBDEVICE_POSITION_KEY,
    ),
    (
        "part.plc_subdevice_n_data_length_inputs",
        SUBDEVICE_LENGTH_INPUTS_KEY,
    ),
    (
        "part.plc_subdevice_n_data_length_outputs",
        SUBDEVICE_LENGTH_OUTPUTS_KEY,
    ),
    (
        "part.plc_subdevice_n_plc_type_designation",
        SUBDEVICE_TYPE_KEY,
    ),
    (
        "part.plc_subdevice_n_device_description_index_in_file",
        SUBDEVICE_INDEX_IN_FILE_KEY,
    ),
];

/// The subdevices part `part` defines (PLC-023).
pub fn part_subdevices(part: &Object) -> Vec<Subdevice> {
    let mut card = Object::new(function::CLASS);
    for (from, to) in SUBDEVICE_TRANSFER {
        for k in 1..=SUBDEVICES {
            if let Some(v) = part.props.get(from, k) {
                card.props.insert_raw(to, k, v.clone());
            }
        }
    }
    subdevices(&card)
}

/// The subdevices card `card` defines (PLC-023): those with a name or a position, by index.
pub fn subdevices(card: &Object) -> Vec<Subdevice> {
    let get = |key: &str, k: u16| {
        card.props
            .get(key, k)
            .and_then(Value::as_text)
            .unwrap_or("")
            .to_string()
    };
    (1..=SUBDEVICES)
        .map(|k| Subdevice {
            index: k,
            name: get(SUBDEVICE_NAME_KEY, k),
            position: get(SUBDEVICE_POSITION_KEY, k),
            start_inputs: get(SUBDEVICE_START_INPUTS_KEY, k),
            start_outputs: get(SUBDEVICE_START_OUTPUTS_KEY, k),
            length_inputs: get(SUBDEVICE_LENGTH_INPUTS_KEY, k),
            length_outputs: get(SUBDEVICE_LENGTH_OUTPUTS_KEY, k),
            type_designation: get(SUBDEVICE_TYPE_KEY, k),
            index_in_file: get(SUBDEVICE_INDEX_IN_FILE_KEY, k),
            safety: Safety::of(card, SUBDEVICE_SAFETY_KEYS, k),
        })
        .filter(|s| !s.name.is_empty() || !s.position.is_empty())
        .collect()
}

/// The bytes a card or one of its subdevices occupies in the address space of its CPU
/// (PLC-017, PLC-023), for one direction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AddressRange {
    pub input: bool,
    /// The subdevice, 0 for the card itself.
    pub subdevice: u16,
    /// The first byte, and the one after the last.
    pub start: u64,
    pub end: u64,
}

/// The start addresses of card `b` for its inputs and its outputs (PLC-017): outputs count from
/// the second one where there is one, else from the first like inputs.
pub fn start_addresses(b: &Object) -> (&str, &str) {
    let first = b.text(START_ADDRESS_KEY);
    let second = b.text(START_ADDRESS_2_KEY);
    (first, if second.is_empty() { first } else { second })
}

/// The address ranges of card `b` (PLC-017, PLC-023): its own and its subdevices', each where a
/// start address and a data length are entered.
pub fn address_ranges(b: &Object) -> Vec<AddressRange> {
    let bits = |t: &str| t.trim().parse::<u64>().unwrap_or(0);
    let mut out = Vec::new();
    let mut add = |input, subdevice, start: &str, length: &str| {
        let length = bits(length);
        if let (Ok(start), true) = (start.trim().parse::<u64>(), length > 0) {
            out.push(AddressRange {
                input,
                subdevice,
                start,
                end: start + length.div_ceil(8),
            });
        }
    };
    let (inputs, outputs) = start_addresses(b);
    add(true, 0, inputs, b.text(LENGTH_INPUTS_KEY));
    add(false, 0, outputs, b.text(LENGTH_OUTPUTS_KEY));
    for sd in subdevices(b) {
        add(true, sd.index, &sd.start_inputs, &sd.length_inputs);
        add(false, sd.index, &sd.start_outputs, &sd.length_outputs);
    }
    out
}

/// The configuration project of PLC function `o` (PLC-001, PLC-038): a bus port's own when
/// it has one, else its card's.
pub fn configuration_project<'a>(doc: &'a Document, o: &'a Object, c: &Completion) -> &'a str {
    if kind(o).is_some_and(Kind::is_bus_port) && !o.text(CONFIGURATION_PROJECT_KEY).is_empty() {
        return o.text(CONFIGURATION_PROJECT_KEY);
    }
    card(doc, o, c).map_or("", |b| b.text(CONFIGURATION_PROJECT_KEY))
}

/// The station ID of PLC function `o`: its card's (PLC-036).
pub fn station<'a>(doc: &'a Document, o: &'a Object, c: &Completion) -> &'a str {
    card(doc, o, c).map_or("", |b| b.text(STATION_KEY))
}

/// Whether box `o` represents a CPU (PLC-036).
pub fn is_cpu(o: &Object) -> bool {
    is_box(o) && flag(o, CPU_KEY)
}

/// The CPU names listed on card `o`, slots 1 to 128 without gaps (PLC-035, PLC-036).
pub fn cpu_names(o: &Object) -> Vec<&str> {
    (1..=CPU_NAMES)
        .filter_map(|k| o.props.get(CPU_NAME_KEY, k).and_then(Value::as_text))
        .filter(|t| !t.is_empty())
        .collect()
}

/// The full name of a CPU (PLC-001): `configuration project.station ID.CPU name`.
pub fn full_cpu_name(project: &str, station: &str, cpu: &str) -> String {
    format!("{project}.{station}.{cpu}")
}

/// The full name of CPU box `o`, if it is one and has a name (PLC-001).
pub fn cpu_of_box(o: &Object) -> Option<String> {
    if !is_cpu(o) {
        return None;
    }
    let name = cpu_names(o).first().copied()?;
    Some(full_cpu_name(
        o.text(CONFIGURATION_PROJECT_KEY),
        o.text(STATION_KEY),
        name,
    ))
}

/// The CPUs processing the signals of PLC function `o` (PLC-036): its card's own name if the
/// card is a CPU, else the names the card lists.
pub fn cpus(doc: &Document, o: &Object, c: &Completion) -> Vec<String> {
    let Some(b) = card(doc, o, c) else {
        return Vec::new();
    };
    match cpu_of_box(b) {
        Some(n) => vec![n],
        None if is_cpu(b) => Vec::new(),
        None => cpu_names(b).into_iter().map(str::to_string).collect(),
    }
}

/// The address space of PLC function `o` (PLC-001): its first CPU.
pub fn cpu(doc: &Document, o: &Object, c: &Completion) -> Option<String> {
    cpus(doc, o, c).into_iter().next()
}

/// Why the parts of a CPU name are refused (PLC-001): none may contain a dot. `None` when
/// they are fine.
pub fn cpu_name_error(project: &str, station: &str, cpu: &str) -> Option<String> {
    for (what, v) in [
        ("configuration project", project),
        ("station ID", station),
        ("CPU name", cpu),
    ] {
        if v.contains('.') {
            return Some(format!("The {what} \"{v}\" of a CPU may not contain a dot"));
        }
    }
    None
}

/// The plug designation of PLC point `o` as it applies (PLC-005, PLC-037): its own, else,
/// unless the search is suppressed (for fluid points it is where their DTs are not adopted,
/// FLU-026), the one of the PLC point it adopts its DT from.
pub fn plug_designation(doc: &Document, o: &Object) -> String {
    let mut seen = HashSet::new();
    let mut cur = o;
    loop {
        let own = cur.text(PLUG_KEY);
        if !own.is_empty() || flag(cur, PLUG_SUPPRESS_KEY) || !seen.insert(cur.id) {
            return own.to_string();
        }
        match crate::adoption::source(doc, cur, &Default::default()) {
            Some(s) if is_point(s) => cur = s,
            _ => return String::new(),
        }
    }
}

/// The identity of an I/O point within its card (PLC-005, PLC-010): plug designation and
/// connection point designation.
fn designation(o: &Object) -> &str {
    o.props
        .get(crate::symbol::POINT_DESIGNATION, 1)
        .and_then(Value::as_text)
        .unwrap_or("")
}

/// What identifies a PLC point across representations (EDT-009, PLC-010, PLC-013): its
/// card's DT, then for a bus port its bus interface name and plug designation, else its
/// function definition, plug designation and connection point designation. The address
/// does not count. None for other functions and points without a DT.
pub fn identity(doc: &Document, o: &Object, c: &Completion) -> Option<[String; 4]> {
    let k = kind(o)?;
    if k == Kind::Box {
        return None;
    }
    let dt = Function(o).device_key(c);
    if dt.is_empty() {
        return None;
    }
    let plug = plug_designation(doc, o);
    Some(if k.is_bus_port() {
        [dt, "bus".into(), o.text(INTERFACE_KEY).to_string(), plug]
    } else {
        [
            dt,
            Function(o).definition_key().to_string(),
            plug,
            designation(o).to_string(),
        ]
    })
}

/// The other representations of PLC point `o` (EDT-009, PLC-010, PLC-013): the placed PLC
/// points of another representation type with its identity.
pub fn counterparts<'a>(doc: &'a Document, o: &Object, c: &Completion) -> Vec<&'a Object> {
    let Some(id) = identity(doc, o, c) else {
        return Vec::new();
    };
    let r = Function(o).representation();
    doc.of_class(function::CLASS)
        .filter(|x| x.id != o.id && is_point(x))
        .filter(|x| {
            let f = Function(x);
            f.is_logical() && f.is_placed(doc) && f.representation() != r
        })
        .filter(|x| identity(doc, x, c).as_ref() == Some(&id))
        .collect()
}

/// The data a PLC point shares with its other representations (PLC-010): copied as edited.
const SHARED: [&str; 6] = [
    ADDRESS_KEY,
    DATA_TYPE_KEY,
    crate::plc_symbolic::UDT_NAME_KEY,
    crate::plc_symbolic::UDT_TYPE_KEY,
    SIGNAL_RANGE_KEY,
    DEACTIVATED_KEY,
];

/// The data a bus port shares with its other representations (PLC-013): the bus data.
pub(crate) const SHARED_BUS: [&str; 12] = [
    BUS_SYSTEM_KEY,
    OTHER_BUS_SYSTEM_KEY,
    MAIN_PORT_KEY,
    PHYSICAL_NETWORK_KEY,
    BUS_ID_KEY,
    BUS_ID_2_KEY,
    SUBNET_KEY,
    IGNORE_BUS_ID_KEY,
    LOGICAL_NETWORK_KEY,
    MASTER_KEY,
    CONFIGURATION_PROJECT_KEY,
    ADDRESS_KEY,
];

/// The changes passing an edit of PLC point `o` (in `doc` after the edit) on to its other
/// representations (PLC-010, PLC-013): `edited` are the properties the edit changed.
/// * Shared data is copied as it is; the connection point designation, plug and channel
///   designations are hardware data that identify the point and stay.
/// * Function text from a schematic point to an overview point: its own, else its path's
///   (`path` finds it); nothing when it has neither. From an overview point to a schematic
///   one: written where the schematic point has its own, else set on it.
/// * Symbolic address: from a schematic point when it has one; from an overview point
///   always.
pub fn sync(
    doc: &Document,
    o: &Object,
    edited: &[&str],
    c: &Completion,
    path: &dyn Fn(&Object) -> Option<Value>,
) -> Vec<crate::command::Change> {
    use crate::command::Change;
    let shared: &[&str] = if kind(o).is_some_and(Kind::is_bus_port) {
        &SHARED_BUS
    } else {
        &SHARED
    };
    let from_overview = Function(o).representation() == Representation::Overview;
    let mut out = Vec::new();
    let set = |out: &mut Vec<Change>, to: &Object, key: &str, v: Option<Value>| {
        if to.get(key) != v.as_ref() {
            out.push(Change::SetProp {
                id: to.id,
                key: key.into(),
                slot: 0,
                value: v,
            });
        }
    };
    for other in counterparts(doc, o, c) {
        for key in shared.iter().filter(|k| edited.contains(k)) {
            set(&mut out, other, key, o.get(key).cloned());
        }
        let to_overview = Function(other).representation() == Representation::Overview;
        if edited.contains(&function::FUNCTION_TEXT_KEY) {
            if from_overview {
                set(
                    &mut out,
                    other,
                    function::FUNCTION_TEXT_KEY,
                    o.get(function::FUNCTION_TEXT_KEY).cloned(),
                );
            } else if to_overview && let Some(v) = path(o) {
                set(&mut out, other, function::FUNCTION_TEXT_KEY, Some(v));
            }
        }
        if edited.contains(&SYMBOLIC_ADDRESS_KEY) {
            let v = o.get(SYMBOLIC_ADDRESS_KEY).cloned();
            if from_overview || v.as_ref().is_some_and(|v| v.as_text() != Some("")) {
                set(&mut out, other, SYMBOLIC_ADDRESS_KEY, v);
            }
        }
    }
    out
}

/// FUN-032: the plug and channel designations when function `source` is assigned to
/// component `target`, adjusting `changes` (the assignment's). The function that results is
/// `source` when it was unplaced (it takes the target's place), else `target` (it takes the
/// source's data). Per designation:
/// * the target's is kept when the source has none: an empty value never overwrites;
/// * the source's is passed when the target has one of its own, or when the target would
///   adopt another; when the target would adopt the same, nothing is stored.
pub fn transfer(
    doc: &Document,
    source: &Object,
    target: &Object,
    changes: &mut Vec<crate::command::Change>,
    c: &Completion,
) {
    use crate::command::Change;
    if !is_point(source) && !is_point(target) {
        return;
    }
    let unplaced = !Function(source).is_placed(doc);
    let result = if unplaced { source.id } else { target.id };
    for key in [PLUG_KEY, CHANNEL_KEY] {
        let (src, tgt) = (source.text(key), target.text(key));
        let ours = |c: &Change| matches!(c, Change::SetProp { id, key: k, .. } if *id == result && k == key);
        if src.is_empty() && !tgt.is_empty() {
            changes.retain(|c| !ours(c));
            if unplaced {
                changes.push(Change::set(result, key, Value::Text(tgt.into())));
            }
        } else if !src.is_empty() && tgt.is_empty() {
            let adopted = if key == PLUG_KEY {
                plug_designation(doc, target)
            } else {
                channel_designation(doc, target, c)
            };
            if adopted == src {
                changes.retain(|c| !ours(c));
                if unplaced {
                    changes.push(Change::SetProp {
                        id: result,
                        key: key.into(),
                        slot: 0,
                        value: None,
                    });
                }
            }
        }
    }
}

/// How many bus ports block properties reach (PLC-002).
pub const BLOCK_BUS_PORTS: u8 = 5;

/// The single-line bus ports of the device of function `o` (PLC-002): placed and unplaced,
/// by plug designation, then connection point designation, then object order.
pub fn single_line_bus_ports<'a>(doc: &'a Document, o: &Object, c: &Completion) -> Vec<&'a Object> {
    let mut v: Vec<&Object> = function::device_of(doc, o.id, c)
        .into_iter()
        .filter_map(|id| doc.get(id))
        .filter(|x| kind(x).is_some_and(Kind::is_bus_port))
        .filter(|x| Function(x).representation() == Representation::SingleLine)
        .collect();
    v.sort_by(|a, b| {
        natural(&plug_designation(doc, a), &plug_designation(doc, b))
            .then_with(|| natural(designation(a), designation(b)))
            .then(a.id.cmp(&b.id))
    });
    v
}

/// The multi-line twin of PLC point `o` on an overview page (GED-059): its multi-line
/// counterpart, else, for a channel symbol (whose definition differs from the points it
/// stands for), the multi-line PLC point of its card with its plug designation and its first
/// connection point designation.
pub fn multi_line_twin<'a>(doc: &'a Document, o: &Object, c: &Completion) -> Option<&'a Object> {
    let multi = |x: &&Object| Function(x).representation() == Representation::MultiLine;
    if let Some(t) = counterparts(doc, o, c).into_iter().find(multi) {
        return Some(t);
    }
    let dt = Function(o).device_key(c);
    let (plug, d) = (plug_designation(doc, o), designation(o));
    if dt.is_empty() || d.is_empty() {
        return None;
    }
    doc.of_class(function::CLASS)
        .filter(|x| x.id != o.id && is_point(x) && multi(x) && Function(x).is_placed(doc))
        .find(|x| {
            Function(x).device_key(c) == dt
                && designation(x) == d
                && plug_designation(doc, x) == plug
        })
}

/// How well an unplaced PLC function fits a placed one it is to replace (PLC-026, PLC-016):
/// the same category and group of function definition, the same category only (it may give
/// wrong results), or another category (not allowed).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fit {
    Usable,
    GroupDiffers,
    CategoryDiffers,
}

impl Fit {
    pub fn of(source: &Object, target: &Object) -> Fit {
        let path = |o: &Object| {
            Function(o)
                .definition()
                .map(|d| (d.path[2].clone(), d.path[3].clone()))
        };
        match (path(source), path(target)) {
            (Some((c1, g1)), Some((c2, g2))) if c1 == c2 && g1 == g2 => Fit::Usable,
            (Some((c1, _)), Some((c2, _))) if c1 == c2 => Fit::GroupDiffers,
            _ => Fit::CategoryDiffers,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Fit::Usable => "Usable",
            Fit::GroupDiffers => "Function group differs: may give wrong results",
            Fit::CategoryDiffers => "Function category differs: not allowed",
        }
    }
}

/// The changes re-using unplaced PLC functions for placed ones (PLC-026) or assigning
/// functions by frame (PLC-016): each pair's source is assigned to its target, which takes
/// the source's data (`component::assign`). Refused while a pair's categories differ.
pub fn reuse(
    doc: &Document,
    pairs: &[(ObjectId, ObjectId)],
    c: &Completion,
) -> Result<Vec<crate::command::Change>, String> {
    let mut out = Vec::new();
    for (s, t) in pairs {
        let (so, to) = (
            doc.get(*s).ok_or("a function no longer exists")?,
            doc.get(*t).ok_or("a component no longer exists")?,
        );
        if Fit::of(so, to) == Fit::CategoryDiffers {
            return Err(format!(
                "{} cannot be used for {}: {}",
                crate::device_tag::shown(doc, so, c),
                crate::device_tag::shown(doc, to, c),
                Fit::CategoryDiffers.label()
            ));
        }
        out.extend(crate::component::assign(doc, *s, *t, c)?);
    }
    Ok(out)
}

/// Pairs `sources` (in the order given: the navigator's) with `targets` in graphical order
/// (PLC-016): the first source with the graphically first target, and so on; surplus ones of
/// either stay unpaired.
pub fn pair_by_order(
    doc: &Document,
    sources: &[ObjectId],
    targets: &[ObjectId],
    st: &crate::page::PageStructure,
) -> Vec<(ObjectId, ObjectId)> {
    let mut t: Vec<&Object> = targets.iter().filter_map(|id| doc.get(*id)).collect();
    crate::xref::graphic_order(doc, st, &mut t);
    sources
        .iter()
        .copied()
        .zip(t.into_iter().map(|o| o.id))
        .collect()
}

/// The function data of a PLC point (PLC-028): what moves with it from one physical point to
/// another. Designations, plug, channel and address are the physical point's and stay.
pub const FUNCTION_DATA: [&str; 4] = [
    SYMBOLIC_ADDRESS_KEY,
    function::FUNCTION_TEXT_KEY,
    "symbolic_address_group",
    "without_sensor_actuator_search_for_symbolic_address",
];

/// Whether PLC point `o` carries function data (PLC-028): a free physical point does not.
pub fn has_function_data(o: &Object) -> bool {
    FUNCTION_DATA.iter().any(|k| match o.get(k) {
        Some(Value::Text(t)) => !t.is_empty(),
        Some(Value::MlText(m)) => !m.is_empty(),
        Some(_) => true,
        None => false,
    })
}

/// The points of `o`'s channel in order: its active I/O point, then the points belonging to
/// it, by plug and designation (PLC-028's channel-oriented editing).
pub fn channel_points(doc: &Document, o: &Object, c: &Completion) -> Vec<ObjectId> {
    let Some(head) = channel(doc, o, c) else {
        return vec![o.id];
    };
    let key = Function(head).device_key(c);
    let mut members: Vec<&Object> = doc
        .of_class(function::CLASS)
        .filter(|x| x.id != head.id && is_channel_member(x) && Function(x).device_key(c) == key)
        .filter(|x| channel(doc, x, c).is_some_and(|h| h.id == head.id))
        .collect();
    members.sort_by(|a, b| {
        natural(&plug_designation(doc, a), &plug_designation(doc, b))
            .then_with(|| natural(designation(a), designation(b)))
            .then(a.id.cmp(&b.id))
    });
    std::iter::once(head.id)
        .chain(members.into_iter().map(|x| x.id))
        .collect()
}

/// The changes moving the function data of `from` to `to`, pair by pair (PLC-028): the
/// lists must be as long as each other, each pair of one function definition, and each target
/// free (without function data) unless it is itself moved away. Placements stay: a placed
/// point keeps its texts' places and now shows the moved data.
pub fn move_data(
    doc: &Document,
    from: &[ObjectId],
    to: &[ObjectId],
) -> Result<Vec<crate::command::Change>, String> {
    use crate::command::Change;
    if from.len() != to.len() {
        return Err("Move as many points as there are free positions".into());
    }
    let mut out = Vec::new();
    for (f, t) in from.iter().zip(to) {
        let (fo, to_o) = (
            doc.get(*f).ok_or("a point no longer exists")?,
            doc.get(*t).ok_or("a point no longer exists")?,
        );
        if f == t {
            continue;
        }
        if Function(fo).definition_key() != Function(to_o).definition_key() {
            return Err(
                "Function data moves only between points of one function definition".into(),
            );
        }
        if has_function_data(to_o) && !from.contains(t) {
            return Err("Function data moves only to free positions".into());
        }
        for k in FUNCTION_DATA {
            out.push(Change::SetProp {
                id: *t,
                key: k.into(),
                slot: 0,
                value: fo.get(k).cloned(),
            });
            if !to.contains(f) {
                out.push(Change::SetProp {
                    id: *f,
                    key: k.into(),
                    slot: 0,
                    value: None,
                });
            }
        }
    }
    // Several writes to one key of one object: the last wins, so a point both emptied and
    // filled keeps what it is given.
    let mut seen = std::collections::HashSet::new();
    let mut kept: Vec<Change> = out
        .into_iter()
        .rev()
        .filter(|c| match c {
            Change::SetProp { id, key, slot, .. } => seen.insert((*id, key.clone(), *slot)),
            _ => true,
        })
        .collect();
    kept.reverse();
    Ok(kept
        .into_iter()
        .filter(|c| match c {
            Change::SetProp { id, key, value, .. } => {
                doc.get(*id).and_then(|o| o.get(key)) != value.as_ref()
            }
            _ => true,
        })
        .collect())
}

/// The insertion point of component `o`.
fn at(o: &Object) -> Option<Point> {
    crate::boxes::anchor(o)
}

/// The channel of point `o` (PLC-008, PLC-009): the active I/O point it belongs to. An
/// active I/O point is its own channel. A supply point or deactivated I/O point with a
/// channel designation joins the active I/O point of its card and plug with that
/// designation; one without (and without a suppressed search) joins by the graphical search.
pub fn channel<'a>(doc: &'a Document, o: &'a Object, c: &Completion) -> Option<&'a Object> {
    if is_active_io(o) {
        return Some(o);
    }
    if !is_channel_member(o) {
        return None;
    }
    let key = Function(o).device_key(c);
    let own = o.text(CHANNEL_KEY);
    if !own.is_empty() {
        let plug = plug_designation(doc, o);
        return doc
            .of_class(function::CLASS)
            .filter(|x| is_active_io(x) && x.text(CHANNEL_KEY) == own)
            .filter(|x| Function(x).device_key(c) == key)
            .find(|x| plug_designation(doc, x) == plug);
    }
    if flag(o, CHANNEL_SUPPRESS_KEY) {
        return None;
    }
    let mut seen = HashSet::new();
    let mut cur = o;
    loop {
        seen.insert(cur.id);
        let next = graphical_neighbour(doc, cur, &key, c, &seen)?;
        if is_active_io(next) {
            return Some(next);
        }
        cur = next;
    }
}

/// The search of PLC-009 from supply point `o`: the first point of its card on its page met
/// going round it, nearest first, of points at the same distance the one met first turning
/// counter-clockwise from straight up (on overview pages from straight down). Points in
/// `seen` are passed over.
fn graphical_neighbour<'a>(
    doc: &'a Document,
    o: &Object,
    key: &str,
    c: &Completion,
    seen: &HashSet<ObjectId>,
) -> Option<&'a Object> {
    let page = doc.get(o.parent?)?;
    let from = at(o)?;
    let overview = PageRef(page).page_type() == PageType::Overview;
    doc.children(page.id)
        .filter(|x| !seen.contains(&x.id) && (is_active_io(x) || is_channel_member(x)))
        .filter(|x| Function(x).device_key(c) == key)
        .filter_map(|x| {
            let p = at(x)?;
            let (dx, dy) = (p.x - from.x, p.y - from.y);
            let distance = (dx * dx + dy * dy).sqrt();
            if distance < 1e-6 {
                return None;
            }
            // Counter-clockwise from the start direction, in [0, 2π).
            let start = if overview {
                -std::f64::consts::FRAC_PI_2
            } else {
                std::f64::consts::FRAC_PI_2
            };
            let turn = (dy.atan2(dx) - start).rem_euclid(std::f64::consts::TAU);
            // Rings of 0.01 mm: points at the same distance are found by their angle.
            Some((x, (distance * 100.0).round() as i64, turn))
        })
        .min_by(|a, b| {
            a.1.cmp(&b.1)
                .then(a.2.total_cmp(&b.2))
                .then(a.0.id.cmp(&b.0.id))
        })
        .map(|(x, _, _)| x)
}

/// The channel designation of point `o` as it applies (PLC-008): its own, else its channel's.
pub fn channel_designation(doc: &Document, o: &Object, c: &Completion) -> String {
    let own = o.text(CHANNEL_KEY);
    if !own.is_empty() {
        return own.to_string();
    }
    channel(doc, o, c).map_or_else(String::new, |ch| ch.text(CHANNEL_KEY).to_string())
}

/// A station of a configuration project with its racks in order (PLC-003, PLC-036).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Station {
    pub project: String,
    pub station: String,
    pub racks: Vec<Rack>,
}

/// A rack: the box that is the rack (head station first) and the cards on it, those placed
/// on the head station before the adjoined ones, each by position (PLC-003, PLC-036).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rack {
    pub id: String,
    pub cards: Vec<ObjectId>,
}

/// Compares two rack IDs or positions: numbers by value, then as text.
fn natural(a: &str, b: &str) -> std::cmp::Ordering {
    crate::page::NaturalKey::new(a).cmp(&crate::page::NaturalKey::new(b))
}

/// The PLC structure (PLC-003, PLC-036): every card (the main box of each PLC device) by
/// configuration project, station and rack. A box with a rack ID is a rack; a card is on
/// the rack its "placed on rack ID" names, else on its own rack; cards without either are in
/// a rack without ID, last. On a rack the rack itself comes first (a head station before a
/// plain rack), then the cards placed on the head station and then the adjoined ones, each
/// by position.
pub fn structure(doc: &Document, c: &Completion) -> Vec<Station> {
    let mut seen = BTreeSet::new();
    let mut cards = Vec::new();
    for o in doc.of_class(function::CLASS) {
        if !is_box(o) || !Function(o).is_logical() {
            continue;
        }
        if let Some(card) = card(doc, o, c)
            && seen.insert(card.id)
        {
            cards.push(card);
        }
    }
    type Key = (String, String);
    let mut stations: BTreeMap<Key, BTreeMap<String, Vec<&Object>>> = BTreeMap::new();
    for card in cards {
        let rack = match (card.text(ON_RACK_KEY), card.text(RACK_KEY)) {
            (on, _) if !on.is_empty() => on,
            (_, own) => own,
        };
        stations
            .entry((
                card.text(CONFIGURATION_PROJECT_KEY).to_string(),
                card.text(STATION_KEY).to_string(),
            ))
            .or_default()
            .entry(rack.to_string())
            .or_default()
            .push(card);
    }
    let rank = |o: &Object, rack: &str| -> u8 {
        if !rack.is_empty() && o.text(RACK_KEY) == rack {
            if is_head_station(o) { 0 } else { 1 }
        } else if flag(o, ON_HEAD_STATION_KEY) {
            2
        } else {
            3
        }
    };
    stations
        .into_iter()
        .map(|((project, station), racks)| {
            let mut racks: Vec<Rack> = racks
                .into_iter()
                .map(|(id, mut cards)| {
                    cards.sort_by(|a, b| {
                        rank(a, &id)
                            .cmp(&rank(b, &id))
                            .then_with(|| natural(a.text(POSITION_KEY), b.text(POSITION_KEY)))
                            .then(a.id.cmp(&b.id))
                    });
                    Rack {
                        id,
                        cards: cards.iter().map(|o| o.id).collect(),
                    }
                })
                .collect();
            racks.sort_by(|a, b| {
                a.id.is_empty()
                    .cmp(&b.id.is_empty())
                    .then_with(|| natural(&a.id, &b.id))
            });
            Station {
                project,
                station,
                racks,
            }
        })
        .collect()
}

/// A head station (PLC-036): a rack flagged bus coupler / head station or CPU.
pub fn is_head_station(o: &Object) -> bool {
    is_box(o) && (flag(o, HEAD_STATION_KEY) || flag(o, CPU_KEY)) && !o.text(RACK_KEY).is_empty()
}

/// The internal connections of bus ports (PLC-007), each port joined to the next of its
/// group in object order:
/// * general bus ports of one DT and one bus system (Ethernet-family systems count as one,
///   and need the same non-empty bus interface name);
/// * switch connection points of one DT and one physical network name, like busbar points.
///
/// Ports without a DT are left out, and so are unplaced ones and those not shown in a
/// logical representation.
pub fn bus_links(doc: &Document, c: &Completion) -> Vec<(End, End)> {
    type Key = (String, bool, String, String);
    let mut groups: BTreeMap<Key, Vec<ObjectId>> = BTreeMap::new();
    for o in doc.of_class(function::CLASS) {
        let Some(k) = kind(o).filter(|k| k.is_bus_port()) else {
            continue;
        };
        let f = Function(o);
        if !f.is_placed(doc) || !f.is_logical() || f.point_count() == 0 {
            continue;
        }
        let dt = f.device_key(c);
        if dt.is_empty() {
            continue;
        }
        let key = if k == Kind::SwitchPort {
            let net = o.text(PHYSICAL_NETWORK_KEY);
            if net.is_empty() {
                continue;
            }
            (dt, true, String::new(), net.to_string())
        } else {
            let system = BusSystem::of(o);
            if system == BusSystem::Undefined {
                continue;
            }
            if system.is_ethernet() {
                let interface = o.text(INTERFACE_KEY);
                if interface.is_empty() {
                    continue;
                }
                (dt, false, "ethernet".into(), interface.to_string())
            } else {
                (dt, false, system.code().to_string(), String::new())
            }
        };
        groups.entry(key).or_default().push(o.id);
    }
    let mut out = Vec::new();
    for ids in groups.into_values() {
        for w in ids.windows(2) {
            out.push((
                End {
                    function: w[0],
                    point: 1,
                },
                End {
                    function: w[1],
                    point: 1,
                },
            ));
        }
    }
    out
}

/// The check messages of the PLC model (PLC-001, PLC-005, PLC-008, PLC-038): CPU names with
/// a dot, CPUs without a name or with the name of another, I/O points of one card, plug and
/// representation with the same designation, active I/O points of one card with the same
/// channel designation, addresses used twice in one CPU, and logical networks with more than
/// one master.
pub fn issues(doc: &Document, c: &Completion) -> Vec<crate::check::Issue> {
    use crate::check::{Issue, numbers as n};
    let mut out = Vec::new();
    // The count of a key and the object to report: its second one, else its first.
    // Who shares what: reported at the second, with the others named.
    fn count<K: Ord>(m: &mut BTreeMap<K, Vec<ObjectId>>, k: K, id: ObjectId) {
        m.entry(k).or_default().push(id);
    }
    let mut names: BTreeMap<String, Vec<ObjectId>> = BTreeMap::new();
    for o in doc.of_class(function::CLASS).filter(|o| is_cpu(o)) {
        if card(doc, o, c).is_some_and(|m| m.id != o.id) {
            continue;
        }
        let dt = crate::device_tag::shown(doc, o, c);
        let name = cpu_names(o).first().copied().unwrap_or("");
        if name.is_empty() {
            out.push(Issue::new(o.id, n::PLC_CPU_WITHOUT_NAME, [dt]));
            continue;
        }
        if cpu_name_error(o.text(CONFIGURATION_PROJECT_KEY), o.text(STATION_KEY), name).is_some() {
            out.push(Issue::new(o.id, n::PLC_CPU_NAME_DOT, [dt]));
        }
        count(
            &mut names,
            full_cpu_name(o.text(CONFIGURATION_PROJECT_KEY), o.text(STATION_KEY), name),
            o.id,
        );
    }
    for (name, ids) in names {
        if let [_, second, ..] = ids[..] {
            out.push(
                Issue::new(
                    second,
                    n::PLC_CPU_NAME_SHARED,
                    [name, ids.len().to_string()],
                )
                .with(ids),
            );
        }
    }
    type Id = (String, String, String, i64);
    let mut designations: BTreeMap<Id, Vec<ObjectId>> = BTreeMap::new();
    let mut channels: BTreeMap<(String, String, String), Vec<ObjectId>> = BTreeMap::new();
    let mut addresses: BTreeMap<(String, String), Vec<ObjectId>> = BTreeMap::new();
    for o in doc.of_class(function::CLASS) {
        let Some(k) = kind(o) else {
            continue;
        };
        if !k.is_io() || !Function(o).is_logical() {
            continue;
        }
        let dt = Function(o).device_key(c);
        let plug = plug_designation(doc, o);
        let d = designation(o);
        if !d.is_empty() {
            count(
                &mut designations,
                (
                    dt.clone(),
                    plug.clone(),
                    d.to_string(),
                    Function(o).representation().code(),
                ),
                o.id,
            );
        }
        if is_deactivated(o) {
            continue;
        }
        let ch = o.text(CHANNEL_KEY);
        if !ch.is_empty() {
            count(&mut channels, (dt.clone(), plug, ch.to_string()), o.id);
        }
        let a = o.text(ADDRESS_KEY);
        if !a.is_empty()
            && Function(o).representation() == Representation::MultiLine
            && let Some(cpu) = cpu(doc, o, c)
        {
            count(&mut addresses, (cpu, a.to_string()), o.id);
        }
    }
    for ((dt, plug, d, _), ids) in designations {
        if let [_, second, ..] = ids[..] {
            let point = if plug.is_empty() {
                d
            } else {
                format!("{plug}:{d}")
            };
            out.push(
                Issue::new(
                    second,
                    n::PLC_POINT_SHARED,
                    [dt, point, ids.len().to_string()],
                )
                .with(ids),
            );
        }
    }
    for ((dt, _, ch), ids) in channels {
        if let [_, second, ..] = ids[..] {
            out.push(
                Issue::new(
                    second,
                    n::PLC_CHANNEL_SHARED,
                    [dt, ch, ids.len().to_string()],
                )
                .with(ids),
            );
        }
    }
    for ((cpu, a), ids) in addresses {
        if let [_, second, ..] = ids[..] {
            out.push(
                Issue::new(
                    second,
                    n::PLC_ADDRESS_TWICE,
                    [cpu, a, ids.len().to_string()],
                )
                .with(ids),
            );
        }
    }
    let mut masters: BTreeMap<String, Vec<ObjectId>> = BTreeMap::new();
    for o in doc.of_class(function::CLASS) {
        if kind(o).is_some_and(Kind::is_bus_port)
            && flag(o, MASTER_KEY)
            && !o.text(LOGICAL_NETWORK_KEY).is_empty()
        {
            count(&mut masters, o.text(LOGICAL_NETWORK_KEY).to_string(), o.id);
        }
    }
    for (net, ids) in masters {
        if let [_, second, ..] = ids[..] {
            out.push(
                Issue::new(second, n::PLC_NETWORK_MASTERS, [net, ids.len().to_string()]).with(ids),
            );
        }
    }
    out
}

/// Whether `key` is one of the PLC properties computed by [`derived`].
pub fn is_derived(key: &str) -> bool {
    matches!(
        key,
        PLUG_AUTOMATIC_KEY
            | CHANNEL_AUTOMATIC_KEY
            | CPU_NAME_COMPUTED_KEY
            | CPU_INDIRECT_KEY
            | CONFIGURATION_PROJECT_INDIRECT_KEY
            | STATION_INDIRECT_KEY
            | CONFIGURATION_PROJECT_AUTOMATIC_KEY
    )
}

/// The derived PLC property `key` of function `o` as text (empty when it has none): the
/// plug and channel designations as they apply, the CPU's full name, the card's CPU names
/// semicolon separated, and the configuration project and station ID taken from the card.
pub fn derived(doc: &Document, o: &Object, key: &str, c: &Completion) -> String {
    if kind(o).is_none() {
        return String::new();
    }
    match key {
        PLUG_AUTOMATIC_KEY if is_point(o) => plug_designation(doc, o),
        CHANNEL_AUTOMATIC_KEY if is_point(o) => channel_designation(doc, o, c),
        CPU_NAME_COMPUTED_KEY => cpu_of_box(o).unwrap_or_default(),
        CPU_INDIRECT_KEY => cpus(doc, o, c).join(";"),
        CONFIGURATION_PROJECT_INDIRECT_KEY | CONFIGURATION_PROJECT_AUTOMATIC_KEY => {
            configuration_project(doc, o, c).to_string()
        }
        STATION_INDIRECT_KEY => station(doc, o, c).to_string(),
        _ => String::new(),
    }
}

/// The changes keeping what PLC points in `ids` adopt when they are moved with Shift
/// (DEV-033): their plug and channel designations become their own.
pub fn keep_designations(
    doc: &Document,
    ids: &[ObjectId],
    c: &Completion,
) -> Vec<crate::command::Change> {
    let mut out = Vec::new();
    for o in ids
        .iter()
        .filter_map(|id| doc.get(*id))
        .filter(|o| is_point(o))
    {
        if o.text(PLUG_KEY).is_empty() {
            let plug = plug_designation(doc, o);
            if !plug.is_empty() {
                out.push(crate::command::Change::set(
                    o.id,
                    PLUG_KEY,
                    Value::Text(plug),
                ));
            }
        }
        if o.text(CHANNEL_KEY).is_empty() && is_channel_member(o) {
            let ch = channel_designation(doc, o, c);
            if !ch.is_empty() {
                out.push(crate::command::Change::set(
                    o.id,
                    CHANNEL_KEY,
                    Value::Text(ch),
                ));
            }
        }
    }
    out
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::command::{Change, Session};
    use crate::identifier::Block;
    use crate::props::PropertyRegistry;
    use seized_geom::{Shape, pt};

    pub(crate) const DI: &str = "electrical_engineering/plc_bus/plc_connection_point/plc_connection_point_i_o_1_connection_point/plc_connection_point_di";
    const DO: &str = "electrical_engineering/plc_bus/plc_connection_point/plc_connection_point_i_o_1_connection_point/plc_connection_point_do";
    const MULTI: &str = "electrical_engineering/plc_bus/plc_connection_point/plc_connection_point_i_o_1_connection_point/plc_connection_point_multifunction";
    pub(crate) const SUPPLY: &str = "electrical_engineering/plc_bus/plc_connection_point/plc_connection_point_power_supply_1_connection_point/plc_connection_point_plc_ps_undefined";
    pub(crate) const PORT: &str = "electrical_engineering/plc_bus/plc_connection_point/plc_connection_point_network_bus_cable/network_bus_cable_connection_general";
    const SWITCH: &str = "electrical_engineering/plc_bus/plc_connection_point/plc_connection_point_network_bus_cable/network_bus_cable_connection_switch_connection";

    pub(crate) struct P {
        pub(crate) s: Session,
        pub(crate) page: ObjectId,
    }

    impl P {
        pub(crate) fn new(page_type: PageType) -> P {
            let mut s = Session::new(Document::new(), PropertyRegistry::standard());
            let project = Object::new(crate::props::class::PROJECT);
            let pid = project.id;
            let mut page = Object::new(crate::props::class::PAGE);
            page.parent = Some(pid);
            page.props
                .insert_raw("page_type", 0, Value::Text(page_type.key().into()));
            let page_id = page.id;
            s.commit_system("root", vec![Change::Insert(project), Change::Insert(page)])
                .unwrap();
            P { s, page: page_id }
        }

        /// A function of `definition` with DT `dt`, placed at `at` (unplaced without).
        pub(crate) fn add(
            &mut self,
            definition: &str,
            dt: &str,
            at: Option<Point>,
            props: &[(&str, Value)],
        ) -> ObjectId {
            assert!(
                crate::function_definitions::library()
                    .get(definition)
                    .is_some(),
                "{definition}"
            );
            let mut o = Object::new(function::CLASS);
            o.props
                .insert_raw(function::DEFINITION_KEY, 0, Value::Text(definition.into()));
            if !dt.is_empty() {
                o.props
                    .insert_raw(Block::Device.key(), 0, Value::Text(dt.into()));
            }
            if let Some(p) = at {
                o.parent = Some(self.page);
                o.props.insert_raw(
                    crate::graphics::GEOMETRY_KEY,
                    0,
                    Value::Shape(Shape::Point { at: p }),
                );
            }
            for (k, v) in props {
                o.props.insert_raw(k, 0, v.clone());
            }
            let id = o.id;
            self.s.commit("f", vec![Change::Insert(o)]).unwrap();
            id
        }

        pub(crate) fn point(
            &mut self,
            definition: &str,
            dt: &str,
            at: Point,
            d: &str,
            props: &[(&str, Value)],
        ) -> ObjectId {
            let id = self.add(definition, dt, Some(at), props);
            self.s
                .commit(
                    "d",
                    vec![Change::SetProp {
                        id,
                        key: crate::symbol::POINT_DESIGNATION.into(),
                        slot: 1,
                        value: Some(Value::Text(d.into())),
                    }],
                )
                .unwrap();
            id
        }

        pub(crate) fn o(&self, id: ObjectId) -> &Object {
            self.s.doc.get(id).unwrap()
        }
    }

    pub(crate) fn t(s: &str) -> Value {
        Value::Text(s.into())
    }

    pub(crate) fn c() -> Completion {
        Completion::default()
    }

    pub(crate) fn cpu_box(
        p: &mut P,
        dt: &str,
        project: &str,
        station: &str,
        name: &str,
    ) -> ObjectId {
        let id = p.add(
            BOX_DEFINITION,
            dt,
            None,
            &[
                (CONFIGURATION_PROJECT_KEY, t(project)),
                (STATION_KEY, t(station)),
                (CPU_KEY, Value::Bool(true)),
                (function::MAIN_KEY, Value::Bool(true)),
            ],
        );
        p.s.commit(
            "n",
            vec![Change::SetProp {
                id,
                key: CPU_NAME_KEY.into(),
                slot: 1,
                value: Some(t(name)),
            }],
        )
        .unwrap();
        id
    }

    #[test]
    fn kinds_follow_definitions_and_signals() {
        let mut p = P::new(PageType::SchematicMultiLine);
        let di = p.point(DI, "A1", pt(0.0, 0.0), "1", &[]);
        let ps = p.point(SUPPLY, "A1", pt(10.0, 0.0), "L+", &[]);
        let port = p.add(PORT, "A1", None, &[]);
        let sw = p.add(SWITCH, "A1", None, &[]);
        let b = p.add(BOX_DEFINITION, "A1", None, &[]);
        assert_eq!(kind(p.o(di)), Some(Kind::DigitalInput));
        assert_eq!(kind(p.o(ps)), Some(Kind::Supply));
        assert_eq!(kind(p.o(port)), Some(Kind::BusPort));
        assert_eq!(kind(p.o(sw)), Some(Kind::SwitchPort));
        assert_eq!(kind(p.o(b)), Some(Kind::Box));
    }

    #[test]
    fn a_multifunction_point_follows_its_type_of_signal() {
        // PLC-006 acceptance: digital input to digital output changes its kind.
        let mut p = P::new(PageType::SchematicMultiLine);
        let m = p.point(MULTI, "A1", pt(0.0, 0.0), "1", &[]);
        assert_eq!(kind(p.o(m)), Some(Kind::DigitalInput), "the default");
        let mut logic = Function(p.o(m)).logic();
        logic[0].signal = Signal::DigitalOutput;
        let changes = function::logic_changes(Function(p.o(m)), &logic);
        p.s.commit("signal", changes).unwrap();
        assert_eq!(kind(p.o(m)), Some(Kind::DigitalOutput));
        let mut logic = Function(p.o(m)).logic();
        logic[0].signal = Signal::PowerSupply;
        let changes = function::logic_changes(Function(p.o(m)), &logic);
        p.s.commit("signal", changes).unwrap();
        assert_eq!(
            kind(p.o(m)),
            Some(Kind::Supply),
            "any other signal: a supply point"
        );
        let _ = DO;
    }

    #[test]
    fn cpus_have_independent_names_without_dots() {
        // PLC-001 acceptance.
        let mut p = P::new(PageType::SchematicMultiLine);
        let a = cpu_box(&mut p, "A1", "Plant", "S300", "1");
        let b = cpu_box(&mut p, "A2", "Line", "S300", "1");
        assert_eq!(cpu_of_box(p.o(a)).unwrap(), "Plant.S300.1");
        assert_eq!(cpu_of_box(p.o(b)).unwrap(), "Line.S300.1");
        assert!(
            issues(&p.s.doc, &c()).is_empty(),
            "{:?}",
            issues(&p.s.doc, &c())
        );
        assert!(cpu_name_error("Siemens SIMATIC S7", "Station 300", "1").is_none());
        assert!(cpu_name_error("S7.1", "Station", "1").is_some());
        // Each CPU is its points' address space: the same address in both is fine.
        let x = p.point(DI, "A1", pt(0.0, 0.0), "1", &[(ADDRESS_KEY, t("I0.0"))]);
        let y = p.point(DI, "A2", pt(20.0, 0.0), "1", &[(ADDRESS_KEY, t("I0.0"))]);
        assert_eq!(cpu(&p.s.doc, p.o(x), &c()).unwrap(), "Plant.S300.1");
        assert_eq!(cpu(&p.s.doc, p.o(y), &c()).unwrap(), "Line.S300.1");
        assert!(issues(&p.s.doc, &c()).is_empty());
        // Twice in one CPU is reported, and so is a second CPU of the same full name.
        p.point(DI, "A1", pt(0.0, 20.0), "2", &[(ADDRESS_KEY, t("I0.0"))]);
        cpu_box(&mut p, "A3", "Plant", "S300", "1");
        let m = issues(&p.s.doc, &c());
        assert!(
            m.iter().any(
                |m| m.number == crate::check::numbers::PLC_ADDRESS_TWICE && m.args[1] == "I0.0"
            ),
            "{m:?}"
        );
        assert!(
            m.iter()
                .any(|m| m.number == crate::check::numbers::PLC_CPU_NAME_SHARED
                    && m.args == ["Plant.S300.1", "2"]),
            "{m:?}"
        );
        cpu_box(&mut p, "A4", "Plant.X", "S300", "2");
        assert!(
            issues(&p.s.doc, &c())
                .iter()
                .any(|m| m.number == crate::check::numbers::PLC_CPU_NAME_DOT)
        );
    }

    #[test]
    fn a_card_lists_the_cpus_of_its_signals() {
        let mut p = P::new(PageType::SchematicMultiLine);
        cpu_box(&mut p, "A1", "P", "S", "1");
        let the_card = p.add(
            BOX_DEFINITION,
            "A2",
            None,
            &[(function::MAIN_KEY, Value::Bool(true))],
        );
        p.s.commit(
            "n",
            vec![Change::SetProp {
                id: the_card,
                key: CPU_NAME_KEY.into(),
                slot: 1,
                value: Some(t("P.S.1")),
            }],
        )
        .unwrap();
        let x = p.point(DI, "A2", pt(0.0, 0.0), "1", &[]);
        assert_eq!(cpu(&p.s.doc, p.o(x), &c()).unwrap(), "P.S.1");
        assert_eq!(card(&p.s.doc, p.o(x), &c()).unwrap().id, the_card);
    }

    #[test]
    fn designations_are_unique_per_card_and_plug() {
        // PLC-005 acceptance.
        let mut p = P::new(PageType::SchematicMultiLine);
        p.point(DI, "A1", pt(0.0, 0.0), "1", &[(PLUG_KEY, t("X1"))]);
        p.point(DI, "A1", pt(20.0, 0.0), "1", &[(PLUG_KEY, t("X2"))]);
        assert!(issues(&p.s.doc, &c()).is_empty());
        p.point(DI, "A1", pt(40.0, 0.0), "1", &[(PLUG_KEY, t("X2"))]);
        let m = issues(&p.s.doc, &c());
        assert_eq!(m.len(), 1, "{m:?}");
        assert_eq!(m[0].args[1], "X2:1");
        // The same point on an overview page is a cross-reference, not a duplicate.
        p.point(
            DI,
            "A1",
            pt(60.0, 0.0),
            "1",
            &[
                (PLUG_KEY, t("X1")),
                (
                    function::REPRESENTATION_KEY,
                    Value::Int(Representation::Overview.code()),
                ),
            ],
        );
        assert_eq!(issues(&p.s.doc, &c()).len(), 1);
    }

    #[test]
    fn plug_designations_are_adopted_with_the_dt() {
        // PLC-010: a point without DT adopts it and its plug designation in its search
        // direction (to the left on a vertical frame).
        let mut p = P::new(PageType::SchematicMultiLine);
        let first = p.point(DI, "A1", pt(0.0, 0.0), "1", &[(PLUG_KEY, t("X1"))]);
        let next = p.point(DI, "A1", pt(20.0, 0.0), "2", &[]);
        let own = p.point(DI, "A1", pt(40.0, 0.0), "3", &[(PLUG_KEY, t("X2"))]);
        let after = p.point(DI, "A1", pt(60.0, 0.0), "4", &[]);
        assert_eq!(plug_designation(&p.s.doc, p.o(first)), "X1");
        assert_eq!(plug_designation(&p.s.doc, p.o(next)), "X1");
        assert_eq!(plug_designation(&p.s.doc, p.o(after)), "X2");
        let _ = own;
        p.s.commit(
            "s",
            vec![Change::set(next, PLUG_SUPPRESS_KEY, Value::Bool(true))],
        )
        .unwrap();
        assert_eq!(
            plug_designation(&p.s.doc, p.o(next)),
            "",
            "search suppressed"
        );
        // Shift moves keep it: it becomes the point's own.
        let keep = keep_designations(&p.s.doc, &[after], &c());
        assert_eq!(keep, vec![Change::set(after, PLUG_KEY, t("X2"))]);
    }

    #[test]
    fn assigning_keeps_or_passes_plug_designations() {
        // FUN-032 acceptance: a template without plug designation assigned to a component
        // with X2 keeps X2.
        let mut p = P::new(PageType::SchematicMultiLine);
        let target = p.point(DI, "A1", pt(20.0, 0.0), "1", &[(PLUG_KEY, t("X2"))]);
        let template = p.add(DI, "A1", None, &[]);
        let mut changes = Vec::new();
        transfer(&p.s.doc, p.o(template), p.o(target), &mut changes, &c());
        assert_eq!(changes, vec![Change::set(template, PLUG_KEY, t("X2"))]);
        // A placed source copies its data; its missing plug designation clears nothing.
        let placed = p.point(DI, "A1", pt(60.0, 40.0), "2", &[]);
        let mut changes = vec![Change::SetProp {
            id: target,
            key: PLUG_KEY.into(),
            slot: 0,
            value: None,
        }];
        transfer(&p.s.doc, p.o(placed), p.o(target), &mut changes, &c());
        assert!(changes.is_empty());
        // A source with the plug designation the target adopts anyway stores none.
        p.point(DI, "A1", pt(0.0, 80.0), "3", &[(PLUG_KEY, t("X1"))]);
        let follower = p.point(DI, "A1", pt(20.0, 80.0), "4", &[]);
        let with_x1 = p.add(DI, "A1", None, &[(PLUG_KEY, t("X1"))]);
        let mut changes = Vec::new();
        transfer(&p.s.doc, p.o(with_x1), p.o(follower), &mut changes, &c());
        assert_eq!(
            changes,
            vec![Change::SetProp {
                id: with_x1,
                key: PLUG_KEY.into(),
                slot: 0,
                value: None
            }]
        );
        // Unplacing keeps what a point adopted.
        let root = p.s.doc.get(p.page).unwrap().parent.unwrap();
        let c = crate::component::unplace(&p.s.doc, root, &[follower]);
        assert!(
            c.contains(&Change::set(follower, PLUG_KEY, t("X1"))),
            "{c:?}"
        );
    }

    #[test]
    fn moving_a_channel_keeps_its_data_and_changes_its_point() {
        // PLC-028 acceptance: a channel moved to free points of the same layout keeps its
        // symbolic address on another physical point.
        let mut p = P::new(PageType::SchematicMultiLine);
        let data = [(SYMBOLIC_ADDRESS_KEY, t("Pump_on"))];
        let a = p.point(DI, "A1", pt(0.0, 20.0), "1", &data);
        let a_v = p.point(SUPPLY, "A1", pt(0.0, 0.0), "V1", &[]);
        let b = p.point(DI, "A1", pt(40.0, 20.0), "2", &[]);
        let b_v = p.point(SUPPLY, "A1", pt(40.0, 0.0), "V2", &[]);
        let from = channel_points(&p.s.doc, p.o(a), &c());
        let to = channel_points(&p.s.doc, p.o(b), &c());
        assert_eq!(from, vec![a, a_v]);
        assert_eq!(to, vec![b, b_v]);
        let changes = move_data(&p.s.doc, &from, &to).unwrap();
        p.s.commit("move", changes).unwrap();
        assert_eq!(p.o(b).text(SYMBOLIC_ADDRESS_KEY), "Pump_on");
        assert!(!has_function_data(p.o(a)));
        assert_eq!(
            p.o(a).text(ADDRESS_KEY),
            "",
            "the address stays where it was"
        );
        // Only to free points of the same definition.
        assert!(move_data(&p.s.doc, &[a], &[b]).is_err(), "b is taken");
        assert!(
            move_data(&p.s.doc, &[b], &[a_v]).is_err(),
            "another definition"
        );
        // Exchanging two points is moving each onto the other.
        p.s.commit(
            "data",
            vec![Change::set(a, SYMBOLIC_ADDRESS_KEY, t("Valve"))],
        )
        .unwrap();
        let changes = move_data(&p.s.doc, &[a, b], &[b, a]).unwrap();
        p.s.commit("swap", changes).unwrap();
        assert_eq!(p.o(a).text(SYMBOLIC_ADDRESS_KEY), "Pump_on");
        assert_eq!(p.o(b).text(SYMBOLIC_ADDRESS_KEY), "Valve");
    }

    #[test]
    fn sources_pair_with_targets_in_graphical_order_and_must_fit() {
        // PLC-016, PLC-026.
        let mut p = P::new(PageType::SchematicMultiLine);
        let right = p.point(DI, "A1", pt(80.0, 0.0), "3", &[]);
        let left = p.point(DI, "A1", pt(0.0, 0.0), "1", &[]);
        let middle = p.point(DI, "A1", pt(40.0, 0.0), "2", &[]);
        let s: Vec<ObjectId> = (0..3).map(|_| p.add(DI, "A2", None, &[])).collect();
        let st = crate::page::PageStructure::default();
        let pairs = pair_by_order(&p.s.doc, &s, &[right, left, middle], &st);
        assert_eq!(pairs, vec![(s[0], left), (s[1], middle), (s[2], right)]);
        let supply = p.add(SUPPLY, "A2", None, &[]);
        let do_ = p.add(DO, "A2", None, &[]);
        assert_eq!(Fit::of(p.o(s[0]), p.o(left)), Fit::Usable);
        assert_eq!(Fit::of(p.o(supply), p.o(left)), Fit::GroupDiffers);
        let coil = p.add(
            "electrical_engineering/coils_contacts_and_protective_circuits/coil/coil_2_connection_points/coil_general",
            "K1",
            None,
            &[],
        );
        assert_eq!(Fit::of(p.o(coil), p.o(left)), Fit::CategoryDiffers);
        assert!(reuse(&p.s.doc, &[(coil, left)], &c()).is_err());
        let _ = do_;
    }

    #[test]
    fn a_supply_point_joins_the_channel_above_it() {
        // PLC-009 acceptance: on a schematic page the search starts upward.
        let mut p = P::new(PageType::SchematicMultiLine);
        let input = p.point(DI, "A1", pt(0.0, 20.0), "1", &[(CHANNEL_KEY, t("0"))]);
        let other = p.point(DI, "A1", pt(0.0, -20.0), "2", &[(CHANNEL_KEY, t("1"))]);
        let v = p.point(SUPPLY, "A1", pt(0.0, 0.0), "V", &[]);
        assert_eq!(channel(&p.s.doc, p.o(v), &c()).unwrap().id, input);
        assert_eq!(channel_designation(&p.s.doc, p.o(v), &c()), "0");
        // A second supply point beside V belongs where V belongs (at the same distance the
        // search turns counter-clockwise from straight up); one nearer the lower input goes
        // there.
        let v2 = p.point(SUPPLY, "A1", pt(10.0, 0.0), "V2", &[]);
        let v3 = p.point(SUPPLY, "A1", pt(10.0, -20.0), "V3", &[]);
        assert_eq!(channel(&p.s.doc, p.o(v2), &c()).unwrap().id, input);
        assert_eq!(channel(&p.s.doc, p.o(v3), &c()).unwrap().id, other);
        // A channel designation wins over the search.
        p.s.commit("ch", vec![Change::set(v2, CHANNEL_KEY, t("1"))])
            .unwrap();
        assert_eq!(channel(&p.s.doc, p.o(v2), &c()).unwrap().id, other);
    }

    #[test]
    fn on_overview_pages_the_search_goes_down() {
        let mut p = P::new(PageType::Overview);
        let below = p.point(DI, "A1", pt(0.0, -20.0), "1", &[]);
        p.point(DI, "A1", pt(0.0, 20.0), "2", &[]);
        let v = p.point(SUPPLY, "A1", pt(0.0, 0.0), "V", &[]);
        assert_eq!(channel(&p.s.doc, p.o(v), &c()).unwrap().id, below);
    }

    #[test]
    fn a_deactivated_point_belongs_to_its_channel() {
        // PLC-008 acceptance: of two points of a channel one is active.
        let mut p = P::new(PageType::SchematicMultiLine);
        let current = p.point(DI, "A1", pt(0.0, 0.0), "1", &[(CHANNEL_KEY, t("0"))]);
        let voltage = p.point(
            DI,
            "A1",
            pt(20.0, 0.0),
            "2",
            &[(CHANNEL_KEY, t("0")), (DEACTIVATED_KEY, Value::Bool(true))],
        );
        assert!(is_active_io(p.o(current)));
        assert!(!is_active_io(p.o(voltage)));
        assert_eq!(channel(&p.s.doc, p.o(voltage), &c()).unwrap().id, current);
        assert!(
            issues(&p.s.doc, &c()).is_empty(),
            "one active point per channel"
        );
    }

    #[test]
    fn the_rack_order_puts_integrated_cards_before_adjoined_ones() {
        // PLC-003, PLC-036 acceptance.
        let mut p = P::new(PageType::SchematicMultiLine);
        let main = |extra: &[(&'static str, Value)]| {
            let mut v = vec![
                (function::MAIN_KEY, Value::Bool(true)),
                (CONFIGURATION_PROJECT_KEY, t("P")),
                (STATION_KEY, t("S1")),
            ];
            v.extend(extra.iter().cloned());
            v
        };
        let adjoined = p.add(
            BOX_DEFINITION,
            "A4",
            None,
            &main(&[(ON_RACK_KEY, t("0")), (POSITION_KEY, t("1"))]),
        );
        let second = p.add(
            BOX_DEFINITION,
            "A3",
            None,
            &main(&[
                (ON_RACK_KEY, t("0")),
                (ON_HEAD_STATION_KEY, Value::Bool(true)),
                (POSITION_KEY, t("2")),
            ]),
        );
        let first = p.add(
            BOX_DEFINITION,
            "A2",
            None,
            &main(&[
                (ON_RACK_KEY, t("0")),
                (ON_HEAD_STATION_KEY, Value::Bool(true)),
                (POSITION_KEY, t("1")),
            ]),
        );
        let head = p.add(
            BOX_DEFINITION,
            "A1",
            None,
            &main(&[(RACK_KEY, t("0")), (HEAD_STATION_KEY, Value::Bool(true))]),
        );
        let s = structure(&p.s.doc, &c());
        assert_eq!(s.len(), 1);
        assert_eq!(s[0].racks.len(), 1);
        assert_eq!(s[0].racks[0].cards, vec![head, first, second, adjoined]);
        assert!(is_head_station(p.o(head)));
    }

    #[test]
    fn bus_ports_of_one_device_connect_internally() {
        // PLC-007 acceptance.
        let mut p = P::new(PageType::SchematicSingleLine);
        let eth = BusSystem::Ethernet.code();
        let a = p.point(
            PORT,
            "A1",
            pt(0.0, 0.0),
            "1",
            &[
                (BUS_SYSTEM_KEY, Value::Int(eth)),
                (INTERFACE_KEY, t("PN-IO")),
            ],
        );
        let b = p.point(
            PORT,
            "A1",
            pt(20.0, 0.0),
            "2",
            &[
                (BUS_SYSTEM_KEY, Value::Int(BusSystem::Profinet.code())),
                (INTERFACE_KEY, t("PN-IO")),
            ],
        );
        // Another interface, another device, no DT: not joined.
        p.point(
            PORT,
            "A1",
            pt(40.0, 0.0),
            "3",
            &[(BUS_SYSTEM_KEY, Value::Int(eth)), (INTERFACE_KEY, t("X2"))],
        );
        p.point(
            PORT,
            "A2",
            pt(60.0, 0.0),
            "1",
            &[
                (BUS_SYSTEM_KEY, Value::Int(eth)),
                (INTERFACE_KEY, t("PN-IO")),
            ],
        );
        p.point(
            PORT,
            "",
            pt(80.0, 0.0),
            "1",
            &[
                (BUS_SYSTEM_KEY, Value::Int(eth)),
                (INTERFACE_KEY, t("PN-IO")),
            ],
        );
        let links = bus_links(&p.s.doc, &c());
        assert_eq!(
            links,
            vec![(
                End {
                    function: a,
                    point: 1
                },
                End {
                    function: b,
                    point: 1
                }
            )]
        );
        assert!(BusSystem::Profinet.compatible(BusSystem::Ethernet));
        assert!(!BusSystem::Profibus.compatible(BusSystem::Ethernet));
        assert!(BusSystem::Other.compatible(BusSystem::Asi));
    }

    #[test]
    fn the_connection_update_joins_bus_ports_without_a_wire() {
        // PLC-007 acceptance: two ports of one DT, bus system and interface are connected.
        let mut p = P::new(PageType::SchematicSingleLine);
        let props = [
            (BUS_SYSTEM_KEY, Value::Int(BusSystem::Profinet.code())),
            (INTERFACE_KEY, t("PN-IO")),
        ];
        let a = p.point(PORT, "A1", pt(0.0, 0.0), "P1", &props);
        let b = p.point(PORT, "A1", pt(30.0, 50.0), "P2", &props);
        let options = crate::connection::Options::default();
        let pages = std::iter::once(p.page).collect();
        let changes = crate::connection::update_pages(&p.s.doc, &pages, &options);
        p.s.commit("update", changes).unwrap();
        let found: Vec<_> = crate::connection::between(&p.s.doc, a, b);
        assert_eq!(found.len(), 1);
        assert!(
            found[0]
                .0
                .text(crate::connection::DEFINITION_KEY)
                .ends_with(crate::jumper::INTERNAL_CONNECTION)
        );
        // Another interface name separates them on the next update.
        p.s.commit("if", vec![Change::set(b, INTERFACE_KEY, t("X2"))])
            .unwrap();
        let changes = crate::connection::update_pages(&p.s.doc, &pages, &options);
        p.s.commit("update", changes).unwrap();
        assert!(crate::connection::between(&p.s.doc, a, b).is_empty());
    }

    #[test]
    fn on_overview_pages_plc_points_adopt_from_above() {
        // PLC-010: whatever the plot frame, upward.
        let mut p = P::new(PageType::Overview);
        let top = p.point(DI, "A1", pt(0.0, 20.0), "1", &[(PLUG_KEY, t("X1"))]);
        let below = p.point(DI, "", pt(0.0, 0.0), "2", &[]);
        assert_eq!(
            crate::adoption::source(&p.s.doc, p.o(below), &Default::default()).map(|o| o.id),
            Some(top)
        );
        assert_eq!(plug_designation(&p.s.doc, p.o(below)), "X1");
    }

    #[test]
    fn switch_ports_connect_by_physical_network() {
        let mut p = P::new(PageType::SchematicSingleLine);
        let net = |n: &str| vec![(PHYSICAL_NETWORK_KEY, t(n))];
        let a = p.point(SWITCH, "X1", pt(0.0, 0.0), "1", &net("N1"));
        let b = p.point(SWITCH, "X1", pt(20.0, 0.0), "2", &net("N1"));
        let d = p.point(SWITCH, "X1", pt(40.0, 0.0), "3", &net("N1"));
        p.point(SWITCH, "X1", pt(60.0, 0.0), "4", &net("N2"));
        let links = bus_links(&p.s.doc, &c());
        assert_eq!(links.len(), 2);
        assert_eq!((links[0].0.function, links[0].1.function), (a, b));
        assert_eq!((links[1].0.function, links[1].1.function), (b, d));
    }

    #[test]
    fn logical_networks_have_one_master() {
        let mut p = P::new(PageType::SchematicSingleLine);
        let m = vec![
            (LOGICAL_NETWORK_KEY, t("PN-IO-System")),
            (MASTER_KEY, Value::Bool(true)),
        ];
        p.add(PORT, "A1", None, &m);
        assert!(issues(&p.s.doc, &c()).is_empty());
        p.add(PORT, "A2", None, &m);
        assert_eq!(issues(&p.s.doc, &c())[0].args[1], "2");
    }
}
