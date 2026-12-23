//! The selection lists of the parts exchange (NEWS-025): the names behind the codes that
//! parts, patterns and terminals store, and the lists a company adds entries to (connection
//! categories, PART-029, and wire termination processing).

use serde::{Deserialize, Serialize};

use crate::format::Choice;
use crate::props::{Editor, PropertyRegistry};
use crate::value::{Lang, MlText, Value};

crate::format::choice_enum!(
    /// Where in an enclosure a part may be mounted.
    MountingSite {
        NotDefined = 0 => "Not defined",
        MountingPanel = 1 => "Mounting panel",
        PivotingFrame = 2 => "Pivoting frame",
        Door = 3 => "Door",
        SideSection = 4 => "Side section",
        TopCover = 5 => "Top cover",
    }
);

crate::format::choice_enum!(
    /// The side a door is hinged on.
    DoorHinge {
        Left = 0 => "Left",
        Right = 1 => "Right",
    }
);

/// The company setting holding the added termination processing types, as JSON.
pub const PROCESSING_SETTING: &str = "company.parts.processing_types";

/// A termination processing type a company adds to the built-in ones
/// ([`Termination`](crate::wiring3d::Termination)).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProcessingType {
    /// The code parts and exchange files hold.
    pub number: i64,
    /// Its name in the company's data, the same in every language.
    pub key: String,
    /// What dialogs and connections show.
    pub text: MlText,
}

/// The types of [`PROCESSING_SETTING`]'s text, by number; unreadable text gives none.
pub fn processing_types(setting: &str) -> Vec<ProcessingType> {
    serde_json::from_str(setting).unwrap_or_default()
}

/// The first number the built-in types leave free.
fn first_free() -> i64 {
    crate::wiring3d::Termination::ALL
        .iter()
        .map(|t| t.code())
        .max()
        .unwrap_or(0)
        + 1
}

/// The number a new type takes after `types`.
pub fn next_processing_number(types: &[ProcessingType]) -> i64 {
    types
        .iter()
        .map(|t| t.number + 1)
        .fold(first_free(), i64::max)
}

/// The setting's text for `types`, checked: numbers and keys are unique, and numbers follow
/// the built-in ones.
pub fn processing_text(types: &[ProcessingType]) -> Result<String, String> {
    let first_free = first_free();
    let mut types = types.to_vec();
    types.sort_by_key(|t| t.number);
    for (k, t) in types.iter().enumerate() {
        if t.number < first_free {
            return Err(format!("Numbers below {first_free} are built in"));
        }
        if t.key.trim().is_empty() {
            return Err(format!("Processing type {} needs a key", t.number));
        }
        if types[..k].iter().any(|o| o.number == t.number) {
            return Err(format!("The number {} is there twice", t.number));
        }
        if types[..k].iter().any(|o| o.key == t.key) {
            return Err(format!("The key {} is there twice", t.key));
        }
    }
    serde_json::to_string(&types).map_err(|e| e.to_string())
}

/// What a processing type is called in `lang`: its text, or its key without one.
fn label(t: &ProcessingType, lang: &Lang) -> String {
    t.text.get(lang, lang).unwrap_or(&t.key).to_string()
}

/// The types in setting text `setting`: their numbers and texts in `lang`.
pub fn own_types(setting: &str, lang: &Lang) -> Vec<(i64, String)> {
    processing_types(setting)
        .iter()
        .map(|t| (t.number, label(t, lang)))
        .collect()
}

/// The property holding the termination processing of a pattern's connection point, and the
/// one for wires routed in 3D.
const PROCESSING_KEYS: [&str; 2] = [
    crate::wiring3d::POINT_TERMINATION_KEY,
    "cpp_point.wire_termination_processing_3d_panel_layout",
];

fn choose(r: &mut PropertyRegistry, class: &str, key: &str, list: Vec<(i64, String)>) {
    let Some(def) = r.get(class, key).cloned() else {
        debug_assert!(false, "{class} has no {key}");
        return;
    };
    let list = list.into_iter().map(|(c, n)| (Value::Int(c), n)).collect();
    r.define(class, def.editor(Editor::Choice(list)));
}

fn categories(own: &str) -> Vec<(i64, String)> {
    std::iter::once((0, "Undefined".to_string()))
        .chain(crate::part_data::categories(own).into_iter().map(|c| {
            let name = if c.legacy {
                format!("{} (do not use any more)", c.name)
            } else {
                c.name
            };
            (c.number as i64, name)
        }))
        .collect()
}

/// Gives the catalogue's coded properties their lists.
pub(crate) fn define(r: &mut PropertyRegistry) {
    use crate::part_data::POINT_CLASS;
    use crate::part_structure as ps;
    use crate::{connection_data, drilling, plc, routing3d};
    choose(
        r,
        crate::parts::CLASS,
        "part.mounting_surface",
        MountingSite::choices(),
    );
    choose(
        r,
        crate::parts::CLASS,
        "part.door_hinge",
        DoorHinge::choices(),
    );
    for key in [
        "part.unit_for_connection_cross_section_diameter",
        "part.connection_unit_for_connection_cross_section_diameter",
    ] {
        let units = connection_data::CrossSectionUnit::choices();
        choose(r, crate::parts::CLASS, key, units);
    }
    choose(
        r,
        ps::ACCESSORY_CLASS,
        ps::ACC_TYPE_KEY,
        ps::AccessoryTarget::choices(),
    );
    choose(
        r,
        ps::PANEL_CLASS,
        "panel_item.mounting_location",
        ps::MountingLocation::choices(),
    );
    choose(
        r,
        POINT_CLASS,
        routing3d::ROUTING_DIRECTION_KEY,
        routing3d::RoutingDirection::ALL
            .iter()
            .map(|d| (d.code(), format!("{d:?}")))
            .collect(),
    );
    choose(
        r,
        drilling::ITEM_CLASS,
        "cutout.drill_type",
        drilling::DrillType::choices(),
    );
    choose(
        r,
        drilling::ITEM_CLASS,
        "cutout.subtype",
        drilling::Subtype::choices(),
    );
    choose(
        r,
        "plc_communication_unit",
        plc::BUS_SYSTEM_KEY,
        plc::BusSystem::choices(),
    );
    choose(
        r,
        crate::function::CLASS,
        crate::terminal::CATEGORY_KEY,
        crate::terminal::CATEGORIES
            .iter()
            .zip(0..)
            .map(|(name, code)| (code, name.to_string()))
            .collect(),
    );
    let potentials = r
        .get(crate::connection::CLASS, crate::potential::TYPE_KEY)
        .map(|d| d.editor.clone());
    if let (Some(editor), Some(def)) = (
        potentials,
        r.get(
            crate::function_template::CLASS,
            crate::cable_parts::POTENTIAL_KEY,
        )
        .cloned(),
    ) {
        r.define(crate::function_template::CLASS, def.editor(editor));
    }
    define_own(r, "", &[], &Lang::new("en"));
}

/// Gives the lists a company adds to their entries, `own` connection categories and
/// `processing` types named in `lang`.
pub fn define_own(r: &mut PropertyRegistry, own: &str, processing: &[ProcessingType], lang: &Lang) {
    use crate::part_data::POINT_CLASS;
    choose(
        r,
        POINT_CLASS,
        crate::wirefab_machine::POINT_CATEGORY_KEY,
        categories(own),
    );
    let types: Vec<(i64, String)> = crate::wiring3d::Termination::choices()
        .into_iter()
        .chain(processing.iter().map(|t| (t.number, label(t, lang))))
        .collect();
    for key in PROCESSING_KEYS {
        choose(r, POINT_CLASS, key, types.clone());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::part_data::POINT_CLASS;

    fn names(r: &PropertyRegistry, class: &str, key: &str) -> Vec<(i64, String)> {
        match &r.get(class, key).unwrap().editor {
            Editor::Choice(list) => list
                .iter()
                .map(|(v, n)| (v.as_int().unwrap(), n.clone()))
                .collect(),
            e => panic!("{class} {key} has no list: {e:?}"),
        }
    }

    #[test]
    fn coded_properties_of_the_exchange_show_the_names_of_the_specification() {
        // NEWS-025.
        let r = PropertyRegistry::standard();
        let has = |class: &str, key: &str, wanted: &[&str]| {
            let list = names(&r, class, key);
            for w in wanted {
                assert!(
                    list.iter()
                        .any(|(_, n)| n.to_lowercase().contains(&w.to_lowercase())),
                    "{class} {key} misses {w}: {list:?}"
                );
            }
            let mut codes: Vec<i64> = list.iter().map(|(c, _)| *c).collect();
            codes.sort_unstable();
            codes.dedup();
            assert_eq!(codes.len(), list.len(), "{class} {key} has a code twice");
        };
        let potentials = ["Undefined", "L", "N", "PE", "+", "M", "-", "SH", "PEN"];
        has("connection", "potential_type", &potentials[1..4]);
        assert_eq!(
            names(&r, "function_template", "func_tpl.potential_type").len(),
            potentials.len()
        );
        has(
            "function",
            "terminal_category",
            &[
                "Feed-through",
                "Isolating",
                "Switching",
                "Diode",
                "Fuse",
                "Resistance",
                "Thermocouple",
            ],
        );
        for class in ["function", "plc_communication_unit"] {
            has(
                class,
                "bus_system",
                &[
                    "Other",
                    "CANbus",
                    "DeviceNet",
                    "EtherCAT",
                    "EtherCAT P",
                    "EtherCAT G",
                    "Ethernet",
                    "FOUNDATION Fieldbus",
                    "Interbus",
                    "Lightbus",
                    "Local-bus",
                    "Modbus",
                    "Modbus-TCP",
                    "MPI",
                    "PROFIBUS",
                    "PROFINET",
                    "AS-Interface",
                    "X2X",
                    "Powerlink",
                    "CC-Link",
                    "CC-Link IE",
                    "CC-Link IE Control",
                    "CC-Link IE Field",
                    "CC-Link IE Field Basic",
                    "ControlNet",
                    "DALI",
                    "EIB",
                    "KNX",
                    "EtherNet/IP",
                    "FIPIO",
                    "LON",
                    "RS232",
                    "RS485",
                    "SERCOS interface",
                    "SERCOS III",
                    "USB",
                    "IPLink",
                    "Axioline",
                    "DIOBus",
                    "RIOBus",
                    "ERIOBus",
                    "RIO/DIO bus",
                    "MDI I/O bus",
                    "VARAN",
                    "DRIVE-CLiQ",
                    "SSCNET III",
                    "IO-Link",
                    "SSI",
                    "ET connection",
                    "PortToPort",
                    "MELSECNET/H",
                    "BACnet",
                ],
            );
        }
        has(
            "part",
            "part.mounting_surface",
            &[
                "Mounting panel",
                "Pivoting frame",
                "Door",
                "Side section",
                "Top cover",
            ],
        );
        has("part", "part.door_hinge", &["Left", "Right"]);
        has(
            "part",
            "part.record_type",
            &["Component", "Assembly", "Module", "Supplemental"],
        );
        has(
            "part",
            "part.unit_for_connection_cross_section_diameter",
            &[
                "As in project",
                "mm²",
                "AWG",
                "mm",
                "kcmil",
                "MCM",
                "inch",
                "µm",
                "µm²",
            ],
        );
        has(
            POINT_CLASS,
            "cpp_point.routing_direction",
            &["Automatic", "Up", "Down", "Left", "Right"],
        );
        has(
            POINT_CLASS,
            "cpp_point.connection_category",
            &[
                "Undefined",
                "Screw",
                "Spring cage",
                "Push-in",
                "Insulation-displacement",
                "Plug-in",
                "Push-wire",
                "Bolt",
                "Flat plug-in",
                "Crimp",
                "Band",
                "Rail",
                "Soldering lug",
                "Wrap post",
                "Cage clamp (do not use any more)",
                "Nipple",
                "Internal thread",
                "External thread",
                "Compression nut",
            ],
        );
        has(
            crate::drilling::ITEM_CLASS,
            "cutout.drill_type",
            &[
                "Drill",
                "Thread",
                "Rect",
                "Slotted",
                "Hexagon",
                "Octagon",
                "User-defined outline",
            ],
        );
        has(
            crate::drilling::ITEM_CLASS,
            "cutout.subtype",
            &["Square", "Chamfered", "Rounded"],
        );
        has(
            "parts_address",
            "address.kind",
            &["Customer", "Manufacturer / supplier"],
        );
    }

    #[test]
    fn a_processing_type_of_the_lookup_table_shows_its_text() {
        // NEWS-025 acceptance: code 7 is in the lookup table, so its display text shows.
        let mut text = MlText::single(Lang::new("en"), "Ultrasonic weld");
        text.set(Lang::new("de"), "Ultraschallschweißung");
        let own = ProcessingType {
            number: 7,
            key: "USW".into(),
            text,
        };
        let stored = processing_text(std::slice::from_ref(&own)).unwrap();
        let types = processing_types(&stored);
        let mut r = PropertyRegistry::standard();
        let shown = |r: &PropertyRegistry| {
            names(r, POINT_CLASS, crate::wiring3d::POINT_TERMINATION_KEY)
                .into_iter()
                .find(|(c, _)| *c == 7)
                .map(|(_, n)| n)
        };
        assert_eq!(shown(&r), None);
        define_own(&mut r, "", &types, &Lang::new("de"));
        assert_eq!(shown(&r).as_deref(), Some("Ultraschallschweißung"));
        define_own(&mut r, "", &types, &Lang::new("en"));
        assert_eq!(shown(&r).as_deref(), Some("Ultrasonic weld"));
        // Without a text its key stands for it.
        let bare = ProcessingType {
            text: MlText::new(),
            ..own.clone()
        };
        define_own(&mut r, "", &[bare], &Lang::new("en"));
        assert_eq!(shown(&r).as_deref(), Some("USW"));
        // The table keeps numbers and keys apart, and the built-in ones as they are.
        assert!(processing_text(&[own.clone(), own.clone()]).is_err());
        assert!(
            processing_text(&[ProcessingType {
                number: 1,
                ..own.clone()
            }])
            .is_err()
        );
        assert!(
            processing_text(&[ProcessingType {
                key: " ".into(),
                ..own
            }])
            .is_err()
        );
    }
}
