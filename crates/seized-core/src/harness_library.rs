//! The harness component library (T10.1, ADR-0153; spec HLIB-005, HLIB-026, HPRT-001): the
//! parts database seen through harness item types and a user-defined category tree. The item
//! types and their mapping to the product classification live here once; the library editor,
//! the parts editor and the checks all read this table.

use serde::{Deserialize, Serialize};

use crate::object::{Document, Object};
use crate::parts::{DATABASE_CLASS, GENERIC_GROUP_KEY, GROUP_KEY, SUBGROUP_KEY};

/// A part's harness item type, its key (ADR-0153: stored, not derived, when set).
pub const TYPE_KEY: &str = "part.harness_type";
/// A part's category, by its path (`Connectors/Sealed`).
pub const CATEGORY_KEY: &str = "part.harness_category";
/// The category tree on the database root, as JSON.
pub const CATEGORIES_KEY: &str = "parts_db.harness_categories";
/// The library password's salted hash on the database root (ADR-0153: an access gate, not
/// encryption).
pub const PASSWORD_KEY: &str = "parts_db.harness_password";

macro_rules! item_types {
    ($($v:ident = $key:literal, $label:literal;)*) => {
        /// The library item types (HPRT-001).
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
        #[serde(rename_all = "snake_case")]
        pub enum ItemType { $($v),* }

        impl ItemType {
            pub const ALL: &[ItemType] = &[$(ItemType::$v),*];

            /// The stored key.
            pub fn key(self) -> &'static str {
                match self { $(ItemType::$v => $key),* }
            }

            /// The English name, translated by the UI.
            pub fn label(self) -> &'static str {
                match self { $(ItemType::$v => $label),* }
            }

            pub fn of(key: &str) -> Option<ItemType> {
                match key { $($key => Some(ItemType::$v),)* _ => None }
            }
        }
    };
}

item_types! {
    Connector = "connector", "Connector";
    Terminal = "terminal", "Terminal";
    ConnectableObject = "connectable_object", "Connectable object";
    SensorSwitch = "sensor_switch", "Sensor, switch and pushbutton";
    RelayContactor = "relay_contactor", "Relay, contactor";
    SignalDevice = "signal_device", "Signal device";
    Splice = "splice", "Splice";
    Capacitor = "capacitor", "Capacitor";
    Resistor = "resistor", "Resistor";
    Fuse = "fuse", "Fuse";
    Light = "light", "Light";
    ProtectionDevice = "protection_device", "Protection device";
    Converter = "converter", "Converter";
    TransmissionPath = "transmission_path", "Transmission path";
    MeasuringInstrument = "measuring_instrument", "Measuring instrument, test device";
    VoltageSource = "voltage_source", "Voltage source and generator";
    Transformer = "transformer", "Transformer";
    Rectifier = "rectifier", "Rectifier";
    AmplifierController = "amplifier_controller", "Amplifier, controller";
    Brake = "brake", "Brake";
    Coupling = "coupling", "Coupling";
    Modulator = "modulator", "Modulator";
    FieldDistributionDevice = "field_distribution_device", "Field distribution device";
    Heater = "heater", "Heater";
    PowerSwitchgear = "power_switchgear", "Power switchgear";
    TerminatorFilter = "terminator_filter", "Terminator, filter";
    Valve = "valve", "Valve";
    Plc = "plc", "PLC";
    Motor = "motor", "Motor";
    LogicItem = "logic_item", "Logic item";
    Inductor = "inductor", "Inductor";
    Semiconductor = "semiconductor", "Semiconductor";
    Wire = "wire", "Wire";
    Cable = "cable", "Cable";
    PrefabricatedCable = "prefabricated_cable", "Prefabricated cable";
    RibbonCable = "ribbon_cable", "Ribbon cable";
    Part = "part", "Part";
    ConnectorHousing = "connector_housing", "Connector housing";
    HookUp = "hook_up", "Hook-up";
    LockSystem = "lock_system", "Lock system";
    Backshell = "backshell", "Backshell";
    CableDuct = "cable_duct", "Cable duct";
    LeadingPart = "leading_part", "Leading part";
    Clip = "clip", "Clip";
    Grommet = "grommet", "Grommet";
    Assembly = "assembly", "Assembly";
    Device = "device", "Device";
    WireTerminal = "wire_terminal", "Wire terminal";
    CavitySeal = "cavity_seal", "Cavity seal";
    MultipleSeal = "multiple_seal", "Multiple seal";
    CavityPlug = "cavity_plug", "Cavity plug";
    Label = "label", "Label";
    CableTie = "cable_tie", "Cable tie";
    UserDefinedAccessory = "user_defined_accessory", "User-defined accessory";
    Loom = "loom", "Loom";
    WrapTape = "wrap_tape", "Wrap tape";
    FlexibleTubing = "flexible_tubing", "Flexible tubing";
    BraidedSleeve = "braided_sleeve", "Braided sleeve";
    ShrinkTubing = "shrink_tubing", "Shrink tubing";
    SurfaceProtection = "surface_protection", "Surface protection";
    DrawingBorder = "drawing_border", "Drawing border";
    DrawingHeader = "drawing_header", "Drawing header";
    Nail = "nail", "Nail";
    Symbol2d = "symbol_2d", "2D symbol";
    WireSymbol = "wire_symbol", "Wire symbol";
    CrimpApplicator = "crimp_applicator", "Crimp applicator";
    Tool = "tool", "Tool";
}

const EE: &str = "electrical_engineering";
const MECH: &str = "mechanics";
const U: &str = crate::product_groups::UNDEFINED;

/// The electrical groups an item type of the same name maps to (HLIB-026).
const SAME_NAMED: &[(ItemType, &str)] = &[
    (ItemType::AmplifierController, "amplifiers_controllers"),
    (ItemType::Brake, "brake"),
    (ItemType::Converter, "converter"),
    (ItemType::Coupling, "couplings"),
    (
        ItemType::FieldDistributionDevice,
        "field_distribution_device",
    ),
    (ItemType::Heater, "heating"),
    (ItemType::Inductor, "inductors"),
    (ItemType::LogicItem, "logic_items"),
    (ItemType::TerminatorFilter, "terminators_filters"),
    (ItemType::Transformer, "transformers"),
    (ItemType::Valve, "valves"),
    (ItemType::Modulator, "modulators"),
    (ItemType::PowerSwitchgear, "power_switchgear"),
    (ItemType::Rectifier, "rectifier"),
    (ItemType::Semiconductor, "semiconductors"),
    (ItemType::Plc, "plc"),
    (ItemType::Motor, "motors"),
    (ItemType::SensorSwitch, "sensor_switch_and_pushbutton"),
    (ItemType::RelayContactor, "relays_contactors"),
    (ItemType::SignalDevice, "signal_devices"),
    (ItemType::ProtectionDevice, "protection_devices"),
    (ItemType::TransmissionPath, "transmission_paths"),
    (
        ItemType::MeasuringInstrument,
        "measuring_instruments_test_devices",
    ),
    (ItemType::VoltageSource, "voltage_source_and_generator"),
    (ItemType::Splice, "connection_splicer_line_connector"),
    (ItemType::Light, "light"),
    (ItemType::Capacitor, "capacitors"),
    (ItemType::Resistor, "resistors"),
];

impl ItemType {
    /// The classification (generic group, product group, subgroup) a new part of this type
    /// gets (HLIB-026). Types the table gives no classification of their own get mechanics /
    /// undefined or the undefined classification; their type is then told by the stored
    /// type alone (ADR-0153).
    pub fn default_classification(self) -> (&'static str, &'static str, &'static str) {
        use ItemType::*;
        if let Some((_, g)) = SAME_NAMED.iter().find(|(t, _)| *t == self) {
            return (EE, g, U);
        }
        match self {
            // The master side keeps assemblies and devices under plugs (HLIB-026).
            Connector | Assembly | Device => (EE, "plugs", U),
            ConnectorHousing => (EE, "plugs", "plug_housing"),
            WireTerminal => (EE, "plugs", "crimp_contact"),
            Backshell => (EE, "plugs", "cover"),
            Tool => (EE, "plugs", "tools"),
            Terminal => (EE, "terminals", U),
            ConnectableObject => (EE, "general", U),
            Fuse => (EE, "protection_devices", "safety_fuse"),
            Wire => (EE, "connections", U),
            Cable => (EE, "cables", "general"),
            PrefabricatedCable => (EE, "cables", "prefabricated"),
            RibbonCable => (EE, "cables", "ribbon_cable"),
            Part => (MECH, "general", U),
            HookUp => (MECH, "hook_up", U),
            LockSystem => (MECH, "lock_systems", U),
            CableDuct => (MECH, "cable_ducts", U),
            LeadingPart | Clip | Grommet => (MECH, "routing_accessories", "cable_tubing_clamp"),
            CableTie => (MECH, "routing_accessories", "cable_tubing_tie"),
            Loom | WrapTape | FlexibleTubing | BraidedSleeve | ShrinkTubing | SurfaceProtection => {
                (MECH, "routing_accessories", "cable_tubing_protection")
            }
            CavitySeal | MultipleSeal | CavityPlug | Label | UserDefinedAccessory
            | CrimpApplicator => (MECH, U, U),
            DrawingBorder | DrawingHeader | Nail | Symbol2d | WireSymbol => (U, U, U),
            _ => unreachable!("every same-named type is in SAME_NAMED"),
        }
    }

    /// Whether parts of this type have pins and are placed as connectable objects
    /// (HPRT-001, HLIB-026: "assemblies and devices comprise any object with pins").
    pub fn is_connectable(self) -> bool {
        use ItemType::*;
        self == Connector
            || self == Terminal
            || self == ConnectableObject
            || self == Assembly
            || self == Device
            || self.is_device_category()
            || self.is_special_component()
    }

    /// The device categories (HPRT-017): connectable objects whose pins are named by their
    /// connection point designations alone.
    pub fn is_device_category(self) -> bool {
        use ItemType::*;
        matches!(
            self,
            SensorSwitch
                | RelayContactor
                | SignalDevice
                | ProtectionDevice
                | Converter
                | TransmissionPath
                | MeasuringInstrument
                | VoltageSource
                | Transformer
                | Rectifier
                | AmplifierController
                | Brake
                | Coupling
                | Modulator
                | FieldDistributionDevice
                | Heater
                | PowerSwitchgear
                | TerminatorFilter
                | Valve
                | Plc
                | Motor
                | LogicItem
                | Inductor
                | Semiconductor
        )
    }

    /// The special electrical components (HPRT-018), drawn as a sphere at the origin.
    pub fn is_special_component(self) -> bool {
        use ItemType::*;
        matches!(self, Splice | Capacitor | Resistor | Fuse | Light)
    }

    /// The items defining bundle paths (HPRT-027), with their default 2D window and its
    /// end and clip points.
    pub fn is_leading(self) -> bool {
        use ItemType::*;
        matches!(self, LeadingPart | Clip | Grommet)
    }

    /// Items counted by length rather than by piece (HPRT-029: wires and surface
    /// protections).
    pub fn is_uncountable(self) -> bool {
        use ItemType::*;
        matches!(
            self,
            Wire | Loom
                | WrapTape
                | FlexibleTubing
                | BraidedSleeve
                | ShrinkTubing
                | SurfaceProtection
        )
    }
}

/// The item type a classification implies (HLIB-026), none for an unsupported one: a part
/// the harness library lists read-only and never exports. Several types share some
/// classifications; this gives the default type of each, and a stored type wins
/// ([`item_type`]).
pub fn implied(generic: &str, group: &str, subgroup: &str) -> Option<ItemType> {
    use ItemType::*;
    match generic {
        EE => {
            if group == "protection_devices" && subgroup == "safety_fuse" {
                return Some(Fuse);
            }
            if let Some((t, _)) = SAME_NAMED.iter().find(|(_, g)| *g == group) {
                return Some(*t);
            }
            match (group, subgroup) {
                ("plugs", "plug_housing") | ("terminals", "plug_housing") => Some(ConnectorHousing),
                ("plugs", "crimp_contact") => Some(WireTerminal),
                ("plugs", "cover") => Some(Backshell),
                ("plugs" | "terminals", "tools") => Some(Tool),
                ("plugs", "undefined" | "general" | "male_insert" | "female_insert") => {
                    Some(Connector)
                }
                ("terminals", "undefined" | "general" | "terminal") => Some(Terminal),
                (
                    "plugs" | "terminals",
                    "cover" | "end_clamp" | "rails" | "partition" | "switching_lock" | "terminator"
                    | "cross_connector",
                ) => Some(Part),
                ("connections", _) => Some(Wire),
                ("cables", "undefined" | "general") => Some(Cable),
                ("cables", "prefabricated") => Some(PrefabricatedCable),
                ("cables", "ribbon_cable") => Some(RibbonCable),
                ("general" | "miscellaneous" | "electrical_engineering_special_items", _) => {
                    Some(ConnectableObject)
                }
                // Cable source and target parts, plug accessories and labels, and the rest.
                _ => None,
            }
        }
        MECH => match (group, subgroup) {
            ("undefined", _) => Some(UserDefinedAccessory),
            ("hook_up", _) => Some(HookUp),
            ("lock_systems", _) => Some(LockSystem),
            ("cable_ducts", _) => Some(CableDuct),
            ("routing_accessories", "cable_tubing_clamp") => Some(LeadingPart),
            ("routing_accessories", "cable_tubing_tie") => Some(CableTie),
            ("routing_accessories", "cable_tubing_protection") => Some(SurfaceProtection),
            // Busbar systems, routing paths and points, user-defined rails and loose routing
            // accessories have no harness counterpart.
            ("busbars", "system")
            | ("routing_accessories" | "routing_path_topology" | "routing_point_topology", _)
            | ("user_defined_rail", _) => None,
            _ => Some(Part),
        },
        _ => None,
    }
}

/// Part `o`'s item type: the stored one, else the one its classification implies; none for
/// an unsupported part (ADR-0153).
pub fn item_type(o: &Object) -> Option<ItemType> {
    // An unset level is "undefined", as the classification treats it.
    let level = |key| match o.text(key) {
        "" => U,
        v => v,
    };
    ItemType::of(o.text(TYPE_KEY)).or_else(|| {
        implied(
            level(GENERIC_GROUP_KEY),
            level(GROUP_KEY),
            level(SUBGROUP_KEY),
        )
    })
}

/// A category of the tree (HLIB-005): its path and the one item type it holds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Category {
    /// Names from the top, joined by `/` when stored on a part.
    pub path: Vec<String>,
    pub item_type: ItemType,
}

impl Category {
    pub fn key(&self) -> String {
        self.path.join("/")
    }

    pub fn name(&self) -> &str {
        self.path.last().map_or("", String::as_str)
    }
}

fn root(doc: &Document) -> Option<&Object> {
    doc.of_class(DATABASE_CLASS).next()
}

/// The library's category tree, in stored order.
pub fn categories(doc: &Document) -> Vec<Category> {
    root(doc)
        .map(|r| r.text(CATEGORIES_KEY))
        .filter(|t| !t.is_empty())
        .and_then(|t| serde_json::from_str(t).ok())
        .unwrap_or_default()
}

/// The stored text of tree `cats`.
pub fn categories_text(cats: &[Category]) -> String {
    serde_json::to_string(cats).unwrap_or_default()
}

/// What is wrong with a category name, if anything.
fn name_problem(name: &str) -> Option<String> {
    let n = name.trim();
    if n.is_empty() {
        return Some("A category needs a name".into());
    }
    if n.contains('/') {
        return Some("A category name cannot contain /".into());
    }
    None
}

/// Tree `cats` with a new category `name` of `item_type` below `parent` (the top for an
/// empty path). A sub-category holds the same type as its parent (HLIB-005).
pub fn add_category(
    cats: &[Category],
    parent: &[String],
    name: &str,
    item_type: ItemType,
) -> Result<Vec<Category>, String> {
    if let Some(p) = name_problem(name) {
        return Err(p);
    }
    if !parent.is_empty() {
        let p = cats
            .iter()
            .find(|c| c.path == parent)
            .ok_or("There is no such parent category")?;
        if p.item_type != item_type {
            return Err(format!(
                "Category {} holds {} parts",
                p.key(),
                p.item_type.label()
            ));
        }
    }
    let mut path = parent.to_vec();
    path.push(name.trim().to_string());
    if cats.iter().any(|c| c.path == path) {
        return Err(format!("Category {} exists already", path.join("/")));
    }
    let mut out = cats.to_vec();
    out.push(Category { path, item_type });
    Ok(out)
}

/// What renaming a category gives: the new tree, and the old and new key of every moved
/// category, for the parts' category values.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Renamed {
    pub tree: Vec<Category>,
    pub moves: Vec<(String, String)>,
}

/// The tree and the part moves of renaming category `path` to `name`: a sibling of that name
/// takes the category's sub-categories and parts, merging the two (T10.1).
pub fn rename_category(cats: &[Category], path: &[String], name: &str) -> Result<Renamed, String> {
    if let Some(p) = name_problem(name) {
        return Err(p);
    }
    let me = cats
        .iter()
        .find(|c| c.path == path)
        .ok_or("There is no such category")?;
    let mut target = path[..path.len() - 1].to_vec();
    target.push(name.trim().to_string());
    if target == path {
        return Ok(Renamed {
            tree: cats.to_vec(),
            moves: Vec::new(),
        });
    }
    if let Some(other) = cats.iter().find(|c| c.path == target)
        && other.item_type != me.item_type
    {
        return Err(format!(
            "Category {} holds {} parts and cannot take {} parts",
            other.key(),
            other.item_type.label(),
            me.item_type.label()
        ));
    }
    let mut moves = Vec::new();
    let mut out: Vec<Category> = Vec::new();
    for c in cats {
        let moved = if c.path.starts_with(path) {
            let mut p = target.clone();
            p.extend_from_slice(&c.path[path.len()..]);
            moves.push((c.key(), p.join("/")));
            Category {
                path: p,
                item_type: c.item_type,
            }
        } else {
            c.clone()
        };
        // Merging: a category already in the tree is kept once.
        if !out.iter().any(|x| x.path == moved.path) {
            out.push(moved);
        }
    }
    Ok(Renamed { tree: out, moves })
}

/// What is wrong with part `o`'s harness data, if anything (HLIB-005: a category holds parts
/// of one type). Part of the parts database's checks (ADR-0064).
pub fn check_part(doc: &Document, o: &Object) -> Vec<String> {
    let mut out = Vec::new();
    let stored = o.text(TYPE_KEY);
    if !stored.is_empty() && ItemType::of(stored).is_none() {
        out.push(format!("{stored} is not a harness item type"));
    }
    let category = o.text(CATEGORY_KEY);
    if category.is_empty() {
        return out;
    }
    let cats = categories(doc);
    match cats.iter().find(|c| c.key() == category) {
        None => out.push(format!("There is no category {category}")),
        Some(c) => match item_type(o) {
            Some(t) if t == c.item_type => {}
            Some(t) => out.push(format!(
                "Category {category} holds {} parts, not {} parts",
                c.item_type.label(),
                t.label()
            )),
            None => out.push(format!(
                "Category {category} cannot hold a part the harness library does not support"
            )),
        },
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::value::Value;

    fn part(generic: &str, group: &str, sub: &str) -> Object {
        let mut o = Object::new(crate::parts::CLASS);
        for (k, v) in [
            (GENERIC_GROUP_KEY, generic),
            (GROUP_KEY, group),
            (SUBGROUP_KEY, sub),
        ] {
            o.props.insert_raw(k, 0, Value::Text(v.into()));
        }
        o
    }

    #[test]
    fn every_type_has_an_accepted_classification_that_round_trips_where_it_can() {
        let c = crate::product_groups::classification();
        for t in ItemType::ALL {
            assert_eq!(ItemType::of(t.key()), Some(*t));
            let (g, p, s) = t.default_classification();
            assert!(c.accepts(g, p, s), "{t:?}: {g}/{p}/{s}");
            let back = implied(g, p, s);
            // Shared classifications imply their default type; the stored type tells the
            // others apart (ADR-0153).
            if let Some(b) = back
                && b != *t
            {
                assert_eq!(b.default_classification(), (g, p, s), "{t:?} implied {b:?}");
            }
        }
    }

    #[test]
    fn the_mapping_follows_the_spec() {
        // HLIB-026 AC: a master-data motor is a connectable object; a busbar system is
        // unsupported.
        let motor = implied(EE, "motors", U).unwrap();
        assert_eq!(motor, ItemType::Motor);
        assert!(motor.is_connectable());
        assert_eq!(implied(MECH, "busbars", "system"), None);
        assert_eq!(implied(MECH, "busbars", "rail"), Some(ItemType::Part));
        assert_eq!(
            implied(EE, "plugs", "female_insert"),
            Some(ItemType::Connector)
        );
        assert_eq!(
            implied(EE, "plugs", "crimp_contact"),
            Some(ItemType::WireTerminal)
        );
        assert_eq!(
            implied(EE, "protection_devices", "safety_fuse"),
            Some(ItemType::Fuse)
        );
        assert_eq!(implied(EE, "cables", "part_source"), None);
        assert_eq!(implied("fluid_power", "valves_fluid", U), None);
        // A stored type wins over the classification.
        let mut seal = part(MECH, U, U);
        assert_eq!(item_type(&seal), Some(ItemType::UserDefinedAccessory));
        seal.props
            .insert_raw(TYPE_KEY, 0, Value::Text("cavity_seal".into()));
        assert_eq!(item_type(&seal), Some(ItemType::CavitySeal));
        // Unset levels are undefined.
        let mut plug = Object::new(crate::parts::CLASS);
        plug.props
            .insert_raw(GENERIC_GROUP_KEY, 0, Value::Text(EE.into()));
        plug.props
            .insert_raw(GROUP_KEY, 0, Value::Text("plugs".into()));
        assert_eq!(item_type(&plug), Some(ItemType::Connector));
    }

    #[test]
    fn a_category_holds_one_type_and_renaming_onto_a_sibling_merges() {
        let top = |n: &str| vec![n.to_string()];
        let cats = add_category(&[], &[], "Connectors", ItemType::Connector).unwrap();
        let cats = add_category(&cats, &top("Connectors"), "Sealed", ItemType::Connector).unwrap();
        // A sub-category holds its parent's type.
        assert!(add_category(&cats, &top("Connectors"), "Wires", ItemType::Wire).is_err());
        assert!(add_category(&cats, &[], "Connectors", ItemType::Connector).is_err());
        assert!(add_category(&cats, &[], "a/b", ItemType::Wire).is_err());
        let cats = add_category(&cats, &[], "Plugs", ItemType::Connector).unwrap();
        let cats = add_category(&cats, &[], "Wires", ItemType::Wire).unwrap();
        // Renaming Plugs to Connectors merges them.
        let Renamed {
            tree: merged,
            moves,
        } = rename_category(&cats, &top("Plugs"), "Connectors").unwrap();
        assert_eq!(
            merged.iter().filter(|c| c.name() == "Connectors").count(),
            1
        );
        assert_eq!(moves, vec![("Plugs".to_string(), "Connectors".to_string())]);
        // Not onto a sibling of another type.
        assert!(rename_category(&cats, &top("Plugs"), "Wires").is_err());
        // Sub-categories move along.
        let Renamed {
            tree: renamed,
            moves,
        } = rename_category(&cats, &top("Connectors"), "Housings").unwrap();
        assert!(renamed.iter().any(|c| c.key() == "Housings/Sealed"));
        assert_eq!(moves.len(), 2);
        assert_eq!(
            serde_json::from_str::<Vec<Category>>(&categories_text(&renamed)).unwrap(),
            renamed
        );
    }

    #[test]
    fn a_category_refuses_a_part_of_a_second_type() {
        // HLIB-005 AC.
        let mut doc = Document::new();
        let mut root = crate::parts::new_database("Lib");
        let cats = add_category(&[], &[], "Connectors", ItemType::Connector).unwrap();
        root.props
            .insert_raw(CATEGORIES_KEY, 0, Value::Text(categories_text(&cats)));
        doc.insert(root);
        let mut plug = part(EE, "plugs", U);
        plug.props
            .insert_raw(CATEGORY_KEY, 0, Value::Text("Connectors".into()));
        assert!(check_part(&doc, &plug).is_empty());
        let mut wire = part(EE, "connections", U);
        wire.props
            .insert_raw(CATEGORY_KEY, 0, Value::Text("Connectors".into()));
        assert_eq!(check_part(&doc, &wire).len(), 1);
        let mut lost = part(EE, "plugs", U);
        lost.props
            .insert_raw(CATEGORY_KEY, 0, Value::Text("Nowhere".into()));
        assert_eq!(check_part(&doc, &lost).len(), 1);
    }
}
