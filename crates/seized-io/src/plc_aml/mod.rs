//! PLC configuration data as AutomationML (ADR-0268; spec PLC-041, PLC-044, PLC-046, SYS-013,
//! NEWS-016): the exchange model as a CAEX 2.15 file after the application recommendation
//! automation project configuration (AR APC) of AutomationML e.V. A project holds a device per
//! station, that its racks and modules as device items; modules hold their channels, the CPU
//! its tags, interfaces their nodes and ports, joined to subnets, I/O systems and each other by
//! internal links. The files are checked against the published schema in the tests; whether a
//! vendor's tool takes them is not.
//!
//! What the recommendation has no place for (the device tag's own spelling, connection point
//! designations, the exact bus system, drives, terminal strips) lies in one attribute named
//! [`OWN`], which other tools skip. Where both say something, the recommendation's value counts.

mod read;
mod write;

pub use read::{header, read};
pub use write::write;

use seized_core::format::Choice;
use seized_core::identifier::Block;
use seized_core::plc::{BusSystem, Kind};

const ROLE_LIB: &str = "AutomationProjectConfigurationRoleClassLib";
const INTERFACE_LIB: &str = "AutomationProjectConfigurationInterfaceClassLib";
/// The attribute holding what only this application reads.
const OWN: &str = "SeizedSchematic";
/// The role a module with safety addresses has besides, and its attributes in the order of
/// [`seized_core::plc::Safety`].
const PROFISAFE: &str = "AutomationProjectConfigurationEthernetRoleClassLib/DeviceItemProfiSafe";
const PROFISAFE_ATTRIBUTES: [&str; 4] = [
    "Failsafe_FSourceAddress",
    "Failsafe_FDestinationAddress",
    "Failsafe_LowerBoundForFDestinationAddresses",
    "Failsafe_UpperBoundForFDestinationAddresses",
];
/// The attributes of a designation after IEC 81346, the block each is written from and the
/// sign of its aspect.
const DESIGNATIONS: [(&str, Block, &str); 3] = [
    ("PlantDesignation IEC", Block::FunctionDesignation, "="),
    ("LocationIdentifier IEC", Block::LocationDesignation, "+"),
    ("ProductDesignation IEC", Block::Device, "-"),
];

/// The bus system as the file names it: an *other* bus system under its free name (NEWS-016).
pub fn bus_name(bus: BusSystem, other: &str) -> String {
    if bus == BusSystem::Other && !other.trim().is_empty() {
        other.trim().to_string()
    } else {
        bus.name().to_string()
    }
}

fn io_type(k: Kind) -> &'static str {
    if k.is_input() { "Input" } else { "Output" }
}

/// `address` split into the letters naming its direction and the rest: tags give the
/// direction separately. A flag or data block address (`M1.0`) has no direction to split off.
fn split_direction(address: &str) -> (&str, &str) {
    let letters = address.strip_prefix('%').unwrap_or(address);
    let rest = letters.trim_start_matches(['I', 'E', 'Q', 'A']);
    if rest.len() == letters.len() {
        return ("", address);
    }
    address.split_at(address.len() - rest.len())
}

fn logical_address(address: &str) -> &str {
    split_direction(address).1
}

/// The whole number `text` is, as positions are written.
fn whole(text: &str) -> Option<i64> {
    text.trim().parse().ok()
}

/// The bus system a file names: a listed one by its name, else *other* under that name
/// (NEWS-016).
pub fn bus_of(name: &str) -> (BusSystem, String) {
    match BusSystem::ALL
        .iter()
        .find(|b| b.name().eq_ignore_ascii_case(name.trim()))
    {
        Some(b) => (*b, String::new()),
        None if name.trim().is_empty() => (BusSystem::Undefined, String::new()),
        None => (BusSystem::Other, name.trim().to_string()),
    }
}

#[cfg(test)]
mod tests;
