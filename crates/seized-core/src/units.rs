//! Physical quantities: unit groups, units, conversion, parsing and formatting (T1.1).
//!
//! Every quantity is stored in the base unit of its group (e.g. millimetres for length)
//! and converted for display according to the user's display units (spec UI-050).

use serde::{Deserialize, Serialize};
use std::fmt;

/// A unit within a group: `value_in_base = value * factor + offset`, or for a reciprocal
/// unit (siemens in the resistance group) `value_in_base = factor / value`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Unit {
    pub symbol: &'static str,
    pub factor: f64,
    pub offset: f64,
    /// The unit measures the reciprocal of the group's quantity (`S` = 1/Ω).
    pub reciprocal: bool,
}

const fn u(symbol: &'static str, factor: f64) -> Unit {
    Unit {
        symbol,
        factor,
        offset: 0.0,
        reciprocal: false,
    }
}

const fn ua(symbol: &'static str, factor: f64, offset: f64) -> Unit {
    Unit {
        symbol,
        factor,
        offset,
        reciprocal: false,
    }
}

/// A reciprocal unit: `value_in_base = factor / value`.
const fn ur(symbol: &'static str, factor: f64) -> Unit {
    Unit {
        symbol,
        factor,
        offset: 0.0,
        reciprocal: true,
    }
}

// Exact definitions (SI; international yard and pound of 1959; NIST SP 811).
const INCH_MM: f64 = 25.4;
const FOOT_MM: f64 = 304.8;
const YARD_MM: f64 = 914.4;
const MILE_MM: f64 = 1_609_344.0;
const MIL_MM: f64 = 0.0254;
const LB_KG: f64 = 0.453_592_37;
const OZ_KG: f64 = 0.028_349_523_125;
/// US short ton (2000 lb).
const TN_SH_KG: f64 = 907.184_74;
/// International Table BTU.
const BTU_J: f64 = 1_055.055_852_62;
/// The spec's `Cal` (capital C) is the "large" (food) calorie, one kilocalorie; we take the
/// thermochemical kilocalorie, 4184 J (the International Table one would be 4186.8 J).
const KCAL_J: f64 = 4184.0;
/// Mechanical horsepower (550 ft·lbf/s).
const HP_W: f64 = 745.699_871_582_270_2;
/// Metric horsepower (75 kgf·m/s).
const PS_W: f64 = 735.498_75;
const TORR_PA: f64 = 101_325.0 / 760.0;
const PSI_PA: f64 = 6_894.757_293_168;
/// Circular mil: the area of a circle one mil in diameter, π/4 · (0.0254 mm)².
const CMIL_MM2: f64 = 5.067_074_790_975e-4;
// Volumes in litres (US customary for the fluid units).
const IN3_L: f64 = 0.016_387_064;
const FT3_L: f64 = 28.316_846_592;
const YD3_L: f64 = 764.554_857_984;
const FL_OZ_L: f64 = 0.029_573_529_562_5;
const PT_L: f64 = 0.473_176_473;
const GAL_L: f64 = 3.785_411_784;

macro_rules! unit_groups {
    ($($variant:ident => $key:literal, $name:literal, [$($unit:expr),+ $(,)?]
        $({ $($alias:literal => $canon:literal),* $(,)? })?;)+) => {
        /// Unit group of a quantity property. The first unit of each group is its base unit.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
        #[serde(rename_all = "snake_case")]
        pub enum UnitGroup { $($variant,)+ }

        impl UnitGroup {
            pub const ALL: &'static [UnitGroup] = &[$(UnitGroup::$variant,)+];

            /// Stable key used in files and the property registry.
            pub fn key(self) -> &'static str {
                match self { $(UnitGroup::$variant => $key,)+ }
            }

            pub fn display_name(self) -> &'static str {
                match self { $(UnitGroup::$variant => $name,)+ }
            }

            /// All units of the group; the first is the base unit.
            pub fn units(self) -> &'static [Unit] {
                match self { $(UnitGroup::$variant => { const U: &[Unit] = &[$($unit),+]; U },)+ }
            }

            /// Input-only spellings `(alias, canonical symbol)` accepted when parsing
            /// (localised and alternative spellings, FDEF-099). Display always uses the
            /// canonical symbol.
            pub fn aliases(self) -> &'static [(&'static str, &'static str)] {
                match self { $(UnitGroup::$variant => &[$($(($alias, $canon),)*)?],)+ }
            }

            pub fn from_key(key: &str) -> Option<UnitGroup> {
                match key { $($key => Some(UnitGroup::$variant),)+ _ => None }
            }
        }
    };
}

// Base units are what project files store: never change the first unit of a group.
// Pseudo-units of FDEF-099 (user display unit, project units per connection kind) need no
// entries here: they resolve through settings to one of the listed units (UI-050).
unit_groups! {
    Length => "length", "Length", [
        u("mm", 1.0), u("cm", 10.0), u("m", 1000.0), u("km", 1.0e6), u("in", INCH_MM), u("ft", FOOT_MM),
        u("µm", 0.001), u("dm", 100.0), u("yd", YARD_MM), u("mile", MILE_MM), u("mil", MIL_MM),
    ] {
        "Meter" => "m", "In" => "in", "Inch" => "in", "inch" => "in", "Zoll" => "in", "\"" => "in",
        "feet" => "ft", "foot" => "ft", "yard" => "yd",
    };
    Area => "area", "Area", [
        u("mm²", 1.0), u("cm²", 100.0), u("m²", 1.0e6), u("in²", INCH_MM * INCH_MM),
        u("µm²", 1.0e-6), u("dm²", 1.0e4), u("a", 1.0e8), u("ha", 1.0e10), u("km²", 1.0e12),
        u("ft²", FOOT_MM * FOOT_MM), u("yd²", YARD_MM * YARD_MM), u("mile²", MILE_MM * MILE_MM),
        u("cmil", CMIL_MM2), u("kcmil", CMIL_MM2 * 1000.0),
    ] {
        "qmm" => "mm²", "qm" => "m²", "In²" => "in²", "MCM" => "kcmil",
    };
    Volume => "volume", "Volume", [
        u("l", 1.0), u("ml", 0.001), u("m³", 1000.0), u("gal", GAL_L),
        u("mm³", 1.0e-6), u("cm³", 0.001), u("cl", 0.01), u("dl", 0.1), u("dm³", 1.0), u("hl", 100.0),
        u("in³", IN3_L), u("ft³", FT3_L), u("yd³", YD3_L), u("fl.oz", FL_OZ_L), u("pt", PT_L),
    ];
    Mass => "mass", "Mass", [
        u("kg", 1.0), u("g", 0.001), u("t", 1000.0), u("lb", LB_KG),
        u("µg", 1.0e-9), u("mg", 1.0e-6), u("oz", OZ_KG), u("tn.sh", TN_SH_KG),
        // German customary: Pfund = 500 g, Zentner = 50 kg, Doppelzentner = 100 kg.
        u("Pfund", 0.5), u("Ztr", 50.0), u("dz", 100.0),
        // Metric carat (200 mg).
        u("Karat", 2.0e-4),
    ] {
        "lbs" => "lb",
    };
    Power => "power", "Power", [
        u("W", 1.0), u("mW", 0.001), u("kW", 1000.0), u("MW", 1.0e6), u("hp", HP_W),
        u("µW", 1.0e-6), u("GW", 1.0e9), u("PS", PS_W), u("VA", 1.0),
        u("kJ/h", 1000.0 / 3600.0), u("kJ/min", 1000.0 / 60.0), u("kJ/s", 1000.0),
        u("BTU/h", BTU_J / 3600.0), u("BTU/min", BTU_J / 60.0), u("BTU/s", BTU_J),
    ] {
        "V*A" => "VA", "V·A" => "VA",
    };
    Work => "work", "Work / energy", [
        u("J", 1.0), u("kJ", 1000.0), u("Wh", 3600.0), u("kWh", 3.6e6),
        u("µJ", 1.0e-6), u("mJ", 1.0e-3), u("MJ", 1.0e6), u("GJ", 1.0e9), u("Cal", KCAL_J),
        u("Nm", 1.0), u("Ws", 1.0), u("kWs", 1000.0), u("kWmin", 60_000.0),
    ];
    Voltage => "voltage", "Voltage", [
        u("V", 1.0), u("mV", 0.001), u("kV", 1000.0), u("µV", 1.0e-6), u("MV", 1.0e6),
    ];
    Current => "current", "Current", [
        u("A", 1.0), u("mA", 0.001), u("µA", 1.0e-6), u("kA", 1000.0), u("MA", 1.0e6),
    ];
    Resistance => "resistance", "Electrical resistance", [
        u("Ω", 1.0), u("mΩ", 0.001), u("kΩ", 1000.0), u("MΩ", 1.0e6),
        u("µΩ", 1.0e-6), u("GΩ", 1.0e9),
        // Conductance, which the spec lists in this group: R = 1 / G.
        ur("S", 1.0),
    ];
    Capacitance => "capacitance", "Electrical capacity", [u("F", 1.0), u("mF", 1.0e-3), u("µF", 1.0e-6), u("nF", 1.0e-9), u("pF", 1.0e-12)];
    Inductance => "inductance", "Inductance", [u("H", 1.0), u("mH", 1.0e-3), u("µH", 1.0e-6), u("nH", 1.0e-9)];
    InductancePerLength => "inductance_per_length", "Inductance per length", [u("H/m", 1.0), u("mH/km", 1.0e-6), u("µH/m", 1.0e-6)];
    Frequency => "frequency", "Frequency", [u("Hz", 1.0), u("kHz", 1000.0), u("MHz", 1.0e6), u("GHz", 1.0e9)];
    Time => "time", "Time", [u("s", 1.0), u("ms", 0.001), u("min", 60.0), u("h", 3600.0), u("µs", 1.0e-6), u("d", 86_400.0)];
    Temperature => "temperature", "Temperature", [
        u("°C", 1.0), ua("K", 1.0, -273.15), ua("°F", 5.0 / 9.0, -160.0 / 9.0),
        // Rankine: absolute zero with Fahrenheit-sized degrees. Réaumur: 0 °Re = 0 °C, 80 °Re = 100 °C.
        ua("°Ra", 5.0 / 9.0, -273.15), u("°Re", 1.25),
    ];
    Pressure => "pressure", "Pressure", [
        u("bar", 1.0), u("mbar", 0.001), u("Pa", 1.0e-5), u("kPa", 0.01), u("MPa", 10.0), u("psi", PSI_PA * 1.0e-5),
        u("µPa", 1.0e-11), u("mPa", 1.0e-8), u("hPa", 1.0e-3), u("Torr", TORR_PA * 1.0e-5),
    ] {
        "Millibar" => "mbar",
    };
    // Base l/min: a unit of V litres per T seconds has the factor V · 60 / T.
    FlowRate => "flow_rate", "Flow rate", [
        u("l/min", 1.0), u("l/s", 60.0), u("m³/h", 1000.0 / 60.0), u("gal/min", GAL_L),
        u("l/h", 1.0 / 60.0),
        u("mm³/h", 1.0e-6 / 60.0), u("mm³/min", 1.0e-6), u("mm³/s", 1.0e-6 * 60.0),
        u("ml/h", 1.0e-3 / 60.0), u("ml/min", 1.0e-3), u("ml/s", 1.0e-3 * 60.0),
        u("cm³/h", 1.0e-3 / 60.0), u("cm³/min", 1.0e-3), u("cm³/s", 1.0e-3 * 60.0),
        u("cl/h", 0.01 / 60.0), u("cl/min", 0.01), u("cl/s", 0.01 * 60.0),
        u("dl/h", 0.1 / 60.0), u("dl/min", 0.1), u("dl/s", 0.1 * 60.0),
        u("dm³/h", 1.0 / 60.0), u("dm³/min", 1.0), u("dm³/s", 60.0),
        u("hl/h", 100.0 / 60.0), u("hl/min", 100.0), u("hl/s", 100.0 * 60.0),
        u("m³/min", 1000.0), u("m³/s", 1000.0 * 60.0),
        u("in³/h", IN3_L / 60.0), u("in³/min", IN3_L), u("in³/s", IN3_L * 60.0),
        u("ft³/h", FT3_L / 60.0), u("ft³/min", FT3_L), u("ft³/s", FT3_L * 60.0),
        u("yd³/h", YD3_L / 60.0), u("yd³/min", YD3_L), u("yd³/s", YD3_L * 60.0),
        u("fl.oz/h", FL_OZ_L / 60.0), u("fl.oz/min", FL_OZ_L), u("fl.oz/s", FL_OZ_L * 60.0),
        u("pt/h", PT_L / 60.0), u("pt/min", PT_L), u("pt/s", PT_L * 60.0),
        u("gal/h", GAL_L / 60.0), u("gal/s", GAL_L * 60.0),
    ];
    StandardFlowRate => "standard_flow_rate", "Standard flow rate", [
        u("Nl/min", 1.0), u("Nm³/h", 1000.0 / 60.0), u("Nl/s", 60.0), u("Nml/min", 0.001),
    ] {
        "ln/min" => "Nl/min", "ln/s" => "Nl/s", "mln/min" => "Nml/min",
    };
    MassFlow => "mass_flow", "Mass flow", [
        u("kg/s", 1.0), u("kg/h", 1.0 / 3600.0), u("g/s", 0.001),
        u("kg/min", 1.0 / 60.0), u("g/min", 0.001 / 60.0),
        u("t/h", 1000.0 / 3600.0), u("t/min", 1000.0 / 60.0), u("t/s", 1000.0),
        u("tn.sh/h", TN_SH_KG / 3600.0), u("tn.sh/min", TN_SH_KG / 60.0), u("tn.sh/s", TN_SH_KG),
        u("lb/h", LB_KG / 3600.0), u("lb/min", LB_KG / 60.0), u("lb/s", LB_KG),
        u("oz/h", OZ_KG / 3600.0), u("oz/min", OZ_KG / 60.0), u("oz/s", OZ_KG),
    ];
    RatedSpeed => "rated_speed", "Rated speed", [u("1/min", 1.0), u("1/s", 60.0), u("1/h", 1.0 / 60.0)] {
        "U/min" => "1/min", "rpm" => "1/min", "/min" => "1/min",
        "U/sek" => "1/s", "U/s" => "1/s", "rps" => "1/s", "/s" => "1/s",
        "/h" => "1/h",
    };
    Speed => "speed", "Speed", [
        u("m/s", 1.0), u("km/h", 1.0 / 3.6), u("m/min", 1.0 / 60.0),
        u("mph", MILE_MM / 1000.0 / 3600.0), u("kn", 1852.0 / 3600.0), u("ft/s", FOOT_MM / 1000.0),
    ];
    DynamicViscosity => "dynamic_viscosity", "Dynamic viscosity", [u("Pa·s", 1.0), u("mPa·s", 0.001)] {
        "Pa*s" => "Pa·s", "kg/m*s" => "Pa·s", "kg/(m·s)" => "Pa·s", "mPa*s" => "mPa·s",
    };
    MassPerVolume => "mass_per_volume", "Mass per volume", [
        u("kg/m³", 1.0), u("g/cm³", 1000.0), u("g/m³", 0.001), u("mg/m³", 1.0e-6),
    ];
    MassPerLength => "mass_per_length", "Mass per length", [
        u("kg/m", 1.0), u("kg/km", 0.001), u("g/m", 0.001),
        u("g/km", 1.0e-6), u("g/mm", 1.0),
        u("lb/in", LB_KG * 1000.0 / INCH_MM), u("lb/ft", LB_KG * 1000.0 / FOOT_MM), u("lb/yd", LB_KG * 1000.0 / YARD_MM),
        u("oz/in", OZ_KG * 1000.0 / INCH_MM), u("oz/ft", OZ_KG * 1000.0 / FOOT_MM), u("oz/yd", OZ_KG * 1000.0 / YARD_MM),
    ];
    ThermalConductivity => "thermal_conductivity", "Thermal conductivity", [u("W/(m·K)", 1.0)];
    InertiaMoment => "inertia_moment", "Moment of inertia", [u("kg·m²", 1.0), u("kg·cm²", 1.0e-4)] {
        "kg*m²" => "kg·m²", "kg*cm²" => "kg·cm²",
    };
    SoundPressure => "sound_pressure", "Sound pressure level", [u("dB", 1.0), u("dB(A)", 1.0)];
    Emission => "emission", "Emission", [u("kg CO2e", 1.0), u("g CO2e", 0.001), u("t CO2e", 1000.0)];
    Percentage => "percentage", "Percentage", [u("%", 1.0)];
    RelativeHumidity => "relative_humidity", "Relative humidity", [u("%rH", 1.0)] {
        "%RH" => "%rH",
    };
    Angle => "angle", "Angle", [u("°", 1.0), u("rad", 57.295_779_513_082_32)];
    Count => "count", "Quantity", [u("pcs", 1.0)] {
        "Stück" => "pcs", "stk." => "pcs", "Stk." => "pcs", "pc." => "pcs", "pc" => "pcs",
    };
    // Groups added for FDEF-099.
    BasicUnit => "basic_unit", "Basic unit", [u("", 1.0)];
    SubstanceQuantity => "substance_quantity", "Substance quantity", [
        u("mol", 1.0), u("µmol", 1.0e-6), u("mmol", 1.0e-3), u("kmol", 1.0e3), u("Mmol", 1.0e6),
    ];
    LuminousIntensity => "luminous_intensity", "Luminous intensity", [
        u("cd", 1.0), u("µcd", 1.0e-6), u("mcd", 1.0e-3), u("kcd", 1.0e3), u("Mcd", 1.0e6),
    ];
    // KB, MB, ... in the binary (JEDEC) sense, 1 KB = 1024 Byte, as memory and storage sizes
    // of devices are usually quoted; the decimal kilobyte would be written kB.
    FileSize => "file_size", "File size", [
        u("Byte", 1.0), u("KB", 1024.0), u("MB", 1_048_576.0), u("GB", 1_073_741_824.0), u("TB", 1_099_511_627_776.0),
    ];
    // Transfer rates are decimal (1 Kbps = 1000 bit/s), as in telecommunications.
    DataTransferRate => "data_transfer_rate", "Data transfer rate", [
        u("bps", 1.0), u("Kbps", 1.0e3), u("Mbps", 1.0e6), u("Gbps", 1.0e9), u("Tbps", 1.0e12),
    ];
    ElectricalConductivity => "electrical_conductivity", "Electrical conductivity", [
        u("S/m", 1.0), u("MS/m", 1.0e6), u("S/cm", 100.0), u("S/in", 1000.0 / INCH_MM),
    ];
    // Of a conductor's length and cross-section; the circular mil is the American measure of
    // the latter.
    Resistivity => "resistivity", "Electrical resistivity", [
        u("Ω·mm²/m", 1.0), u("Ω·m", 1.0e6), u("µΩ·cm", 0.01),
        u("Ω·cmil/ft", CMIL_MM2 * 1000.0 / FOOT_MM),
    ] {
        "Ω*mm²/m" => "Ω·mm²/m", "Ohm*mm²/m" => "Ω·mm²/m", "Ohm·mm²/m" => "Ω·mm²/m",
        "Ω*m" => "Ω·m", "Ohm*m" => "Ω·m", "Ohm·m" => "Ω·m",
    };
    TemperatureCoefficient => "temperature_coefficient", "Temperature coefficient", [u("1/K", 1.0)];
    // The spec's `emission` group is an emission factor (mass per energy), unlike our
    // `emission` group (an absolute CO2-equivalent mass). 1 kg/TJ = 1000 g / (1e12 / 3.6e6 kWh).
    EmissionFactor => "emission_factor", "Emission factor", [
        u("g/kWh", 1.0), u("kg/kWh", 1000.0), u("mg/kWh", 0.001), u("kg/TJ", 0.0036),
    ];
    // The spec's `thermal_conductivity` group is measured in W/K, i.e. a thermal conductance,
    // unlike our `thermal_conductivity` group in W/(m·K).
    ThermalConductance => "thermal_conductance", "Thermal conductance", [u("W/K", 1.0)];
}

/// Unit group keys of the parts exchange format (FDEF-099) with our group of the same
/// physical quantity.
const SPEC_KEYS: &[(&str, UnitGroup)] = &[
    ("basic_unit", UnitGroup::BasicUnit),
    ("length", UnitGroup::Length),
    ("mass", UnitGroup::Mass),
    ("time", UnitGroup::Time),
    ("frequency", UnitGroup::Frequency),
    ("amperage", UnitGroup::Current),
    ("voltage", UnitGroup::Voltage),
    ("electrical_resistance", UnitGroup::Resistance),
    ("power", UnitGroup::Power),
    ("temperature", UnitGroup::Temperature),
    ("pressure", UnitGroup::Pressure),
    ("work", UnitGroup::Work),
    ("substance_quantity", UnitGroup::SubstanceQuantity),
    ("luminous_intensity", UnitGroup::LuminousIntensity),
    ("area", UnitGroup::Area),
    ("volume", UnitGroup::Volume),
    ("angle", UnitGroup::Angle),
    ("mass_per_length", UnitGroup::MassPerLength),
    ("flow_rate", UnitGroup::FlowRate),
    ("mass_flow", UnitGroup::MassFlow),
    ("file_size", UnitGroup::FileSize),
    ("data_transfer_rate", UnitGroup::DataTransferRate),
    ("quantity", UnitGroup::Count),
    ("electrical_conductivity", UnitGroup::ElectricalConductivity),
    ("temperature_coefficient", UnitGroup::TemperatureCoefficient),
    ("rated_speed", UnitGroup::RatedSpeed),
    ("mass_per_volume", UnitGroup::MassPerVolume),
    ("speed", UnitGroup::Speed),
    ("dynamic_viscosity", UnitGroup::DynamicViscosity),
    ("electrical_capacity", UnitGroup::Capacitance),
    ("sound_pressure", UnitGroup::SoundPressure),
    ("emission", UnitGroup::EmissionFactor),
    ("inertia_moment", UnitGroup::InertiaMoment),
    ("thermal_conductivity", UnitGroup::ThermalConductance),
    ("percentage", UnitGroup::Percentage),
    ("standard_flow_rate", UnitGroup::StandardFlowRate),
    ("relative_humidity", UnitGroup::RelativeHumidity),
    ("inductance", UnitGroup::Inductance),
    ("inductance_per_length", UnitGroup::InductancePerLength),
];

impl UnitGroup {
    pub fn base(self) -> &'static Unit {
        &self.units()[0]
    }

    /// The unit with the canonical `symbol` (as displayed and kept in settings).
    pub fn unit(self, symbol: &str) -> Option<&'static Unit> {
        self.units().iter().find(|u| u.symbol == symbol)
    }

    /// The unit for typed or imported text: a canonical symbol or one of its aliases.
    pub fn parse_unit(self, symbol: &str) -> Option<&'static Unit> {
        self.unit(symbol).or_else(|| {
            self.aliases()
                .iter()
                .find(|(alias, _)| *alias == symbol)
                .and_then(|(_, canon)| self.unit(canon))
        })
    }

    /// Our group for a unit group key of the parts exchange format (FDEF-099).
    pub fn from_spec_key(key: &str) -> Option<UnitGroup> {
        SPEC_KEYS.iter().find(|(k, _)| *k == key).map(|(_, g)| *g)
    }

    /// The exchange-format key of this group, if the format has the quantity.
    pub fn spec_key(self) -> Option<&'static str> {
        SPEC_KEYS.iter().find(|(_, g)| *g == self).map(|(k, _)| *k)
    }
}

/// The unit a UN/ECE common code stands for (`MMT` is mm), as electronic catalogs write
/// units; none for a text that is no such code.
pub fn from_common_code(code: &str) -> Option<&'static str> {
    const CODES: [(&str, &str); 45] = [
        ("MMT", "mm"),
        ("CMT", "cm"),
        ("DMT", "dm"),
        ("MTR", "m"),
        ("INH", "in"),
        ("FOT", "ft"),
        ("4H", "µm"),
        ("MMK", "mm²"),
        ("CMK", "cm²"),
        ("MTK", "m²"),
        ("LTR", "l"),
        ("MLT", "ml"),
        ("MTQ", "m³"),
        ("KGM", "kg"),
        ("GRM", "g"),
        ("MGM", "mg"),
        ("LBR", "lb"),
        ("WTT", "W"),
        ("KWT", "kW"),
        ("C31", "mW"),
        ("D46", "VA"),
        ("VLT", "V"),
        ("2Z", "mV"),
        ("KVT", "kV"),
        ("AMP", "A"),
        ("4K", "mA"),
        ("B22", "kA"),
        ("OHM", "Ω"),
        ("B49", "kΩ"),
        ("FAR", "F"),
        ("4O", "µF"),
        ("HTZ", "Hz"),
        ("KHZ", "kHz"),
        ("MHZ", "MHz"),
        ("SEC", "s"),
        ("C26", "ms"),
        ("MIN", "min"),
        ("HUR", "h"),
        ("CEL", "°C"),
        ("KEL", "K"),
        ("BAR", "bar"),
        ("PAL", "Pa"),
        ("NU", "Nm"),
        ("P1", "%"),
        ("C62", ""),
    ];
    CODES.iter().find(|(c, _)| *c == code).map(|(_, u)| *u)
}

impl Unit {
    /// The unit lengths are stored in.
    pub fn millimetre() -> Option<&'static Unit> {
        UnitGroup::Length.unit("mm")
    }

    pub fn to_base(&self, v: f64) -> f64 {
        if self.reciprocal {
            self.factor / v
        } else {
            v * self.factor + self.offset
        }
    }

    pub fn from_base(&self, v: f64) -> f64 {
        if self.reciprocal {
            self.factor / v
        } else {
            (v - self.offset) / self.factor
        }
    }
}

/// A number with a unit group, stored in the group's base unit.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Quantity {
    pub group: UnitGroup,
    /// Value in the base unit of `group`.
    pub base: f64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QuantityParseError {
    Empty,
    BadNumber(String),
    UnknownUnit { group: UnitGroup, unit: String },
}

impl fmt::Display for QuantityParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            QuantityParseError::Empty => write!(f, "no value"),
            QuantityParseError::BadNumber(s) => write!(f, "'{s}' is not a number"),
            QuantityParseError::UnknownUnit { group, unit } => {
                write!(f, "'{unit}' is not a unit of {}", group.display_name())
            }
        }
    }
}

impl std::error::Error for QuantityParseError {}

impl Quantity {
    pub fn new(group: UnitGroup, value: f64, unit: &Unit) -> Self {
        Self {
            group,
            base: unit.to_base(value),
        }
    }

    pub fn in_base(group: UnitGroup, base: f64) -> Self {
        Self { group, base }
    }

    /// Value expressed in `unit` (which must belong to the same group).
    pub fn value_in(&self, unit: &Unit) -> f64 {
        unit.from_base(self.base)
    }

    /// Parses text such as `2.5 mm`, `10kW`, `1,5 m` (decimal comma accepted) or a bare number
    /// (interpreted in `default_unit`, or the base unit if none is given).
    pub fn parse(
        group: UnitGroup,
        text: &str,
        default_unit: Option<&Unit>,
    ) -> Result<Self, QuantityParseError> {
        let t = text.trim();
        if t.is_empty() {
            return Err(QuantityParseError::Empty);
        }
        let split = t
            .char_indices()
            .find(|&(i, c)| {
                !(c.is_ascii_digit()
                    || c == '.'
                    || c == ','
                    || ((c == '-' || c == '+') && i == 0)
                    || ((c == 'e' || c == 'E') && i > 0))
            })
            .map(|(i, _)| i)
            .unwrap_or(t.len());
        let (num, unit) = t.split_at(split);
        let num = num.replace(',', ".");
        let value: f64 = num
            .parse()
            .map_err(|_| QuantityParseError::BadNumber(num.clone()))?;
        let unit = unit.trim();
        let unit = if unit.is_empty() {
            default_unit.unwrap_or(group.base())
        } else {
            group
                .parse_unit(unit)
                .ok_or_else(|| QuantityParseError::UnknownUnit {
                    group,
                    unit: unit.to_string(),
                })?
        };
        Ok(Self::new(group, value, unit))
    }

    /// Formats in `unit` with at most `decimals` decimals, trimming trailing zeros.
    pub fn format(&self, unit: &Unit, decimals: usize) -> String {
        let n = self.format_number(unit, decimals);
        if unit.symbol.is_empty() {
            n
        } else {
            format!("{n} {}", unit.symbol)
        }
    }

    /// The number of [`Quantity::format`] without the unit.
    pub fn format_number(&self, unit: &Unit, decimals: usize) -> String {
        // A half is stored a hair below itself as often as above: 1252.9875 is 1252.988 to
        // whoever typed it (HLIB-071).
        let v = self.value_in(unit) * (1.0 + 4.0 * f64::EPSILON);
        let mut s = format!("{v:.decimals$}");
        if s.contains('.') {
            while s.ends_with('0') {
                s.pop();
            }
            if s.ends_with('.') {
                s.pop();
            }
        }
        if s == "-0" {
            s = "0".into();
        }
        s
    }
}

/// The units quantities are shown in, and how many decimals (HDOC-068). A quantity without a
/// choice shows its base unit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DisplayUnits {
    // Symbols, as a unit's factors make it no key.
    chosen: Vec<(UnitGroup, &'static str)>,
    pub decimals: usize,
}

impl Default for DisplayUnits {
    fn default() -> Self {
        DisplayUnits::new([], 3)
    }
}

impl DisplayUnits {
    pub fn new(
        chosen: impl IntoIterator<Item = (UnitGroup, &'static Unit)>,
        decimals: usize,
    ) -> Self {
        DisplayUnits {
            chosen: chosen.into_iter().map(|(g, u)| (g, u.symbol)).collect(),
            decimals,
        }
    }

    /// The same units with `decimals`.
    pub fn with_decimals(self, decimals: usize) -> Self {
        DisplayUnits { decimals, ..self }
    }

    pub fn of(&self, g: UnitGroup) -> &'static Unit {
        self.chosen
            .iter()
            .find(|(c, _)| *c == g)
            .and_then(|(_, u)| g.unit(u))
            .unwrap_or(g.base())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_group_has_unique_keys_and_symbols() {
        let mut keys = std::collections::HashSet::new();
        for g in UnitGroup::ALL {
            assert!(keys.insert(g.key()), "duplicate key {}", g.key());
            assert_eq!(UnitGroup::from_key(g.key()), Some(*g));
            let mut syms = std::collections::HashSet::new();
            for u in g.units() {
                assert!(syms.insert(u.symbol), "{}: duplicate {}", g.key(), u.symbol);
            }
            assert_eq!(g.base().factor, 1.0);
        }
    }

    #[test]
    fn parse_with_and_without_units() {
        let q = Quantity::parse(UnitGroup::Length, "2.5 m", None).unwrap();
        assert_eq!(q.base, 2500.0);
        let q = Quantity::parse(UnitGroup::Length, "1,5cm", None).unwrap();
        assert!((q.base - 15.0).abs() < 1e-9);
        let q = Quantity::parse(UnitGroup::Power, "7.5", UnitGroup::Power.unit("kW")).unwrap();
        assert_eq!(q.base, 7500.0);
        let q = Quantity::parse(UnitGroup::Voltage, "-24V", None).unwrap();
        assert_eq!(q.base, -24.0);
    }

    #[test]
    fn parse_errors() {
        assert_eq!(
            Quantity::parse(UnitGroup::Length, " ", None),
            Err(QuantityParseError::Empty)
        );
        assert!(matches!(
            Quantity::parse(UnitGroup::Length, "3 kg", None),
            Err(QuantityParseError::UnknownUnit { .. })
        ));
        assert!(matches!(
            Quantity::parse(UnitGroup::Length, "abc", None),
            Err(QuantityParseError::BadNumber(_))
        ));
    }

    #[test]
    fn temperature_is_affine() {
        let f = UnitGroup::Temperature.unit("°F").unwrap();
        let q = Quantity::new(UnitGroup::Temperature, 212.0, f);
        assert!((q.base - 100.0).abs() < 1e-9);
        let k = UnitGroup::Temperature.unit("K").unwrap();
        assert!((q.value_in(k) - 373.15).abs() < 1e-9);
    }

    #[test]
    fn format_trims_zeros() {
        let q = Quantity::in_base(UnitGroup::Length, 2500.0);
        assert_eq!(q.format(UnitGroup::Length.unit("m").unwrap(), 3), "2.5 m");
        assert_eq!(q.format(UnitGroup::Length.base(), 2), "2500 mm");
        let inch = UnitGroup::Length.unit("in").unwrap();
        assert_eq!(
            Quantity::in_base(UnitGroup::Length, 25.4).format(inch, 2),
            "1 in"
        );
    }

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() <= 1e-12 * a.abs().max(b.abs()).max(1e-300)
    }

    fn base_of(g: UnitGroup, text: &str) -> f64 {
        Quantity::parse(g, text, None)
            .unwrap_or_else(|e| panic!("{text}: {e}"))
            .base
    }

    #[test]
    fn symbols_and_aliases_are_unambiguous() {
        let mut all = std::collections::HashMap::new();
        for g in UnitGroup::ALL {
            assert_eq!(g.base().offset, 0.0, "{}", g.key());
            assert!(!g.base().reciprocal, "{}", g.key());
            for u in g.units() {
                assert!(u.factor.is_finite() && u.factor > 0.0, "{}", u.symbol);
                if let Some(other) = all.insert(u.symbol, *g) {
                    panic!("{} in {} and {}", u.symbol, other.key(), g.key());
                }
            }
        }
        for g in UnitGroup::ALL {
            for (alias, canon) in g.aliases() {
                assert!(g.unit(alias).is_none(), "alias {alias} shadows a symbol");
                assert!(
                    !all.contains_key(alias),
                    "alias {alias} is a symbol elsewhere"
                );
                assert_eq!(g.parse_unit(alias).map(|u| u.symbol), Some(*canon));
            }
        }
    }

    #[test]
    fn every_unit_round_trips_value_and_symbol() {
        for g in UnitGroup::ALL {
            for u in g.units() {
                for v in [1.0, -2.5, 123.456, 0.001, 98_765.432_1] {
                    let q = Quantity::new(*g, v, u);
                    assert!(
                        close(q.value_in(u), v) || (q.value_in(u) - v).abs() < 1e-10,
                        "{} {}: {v} -> {} -> {}",
                        g.key(),
                        u.symbol,
                        q.base,
                        q.value_in(u)
                    );
                    let text = q.format(u, 12);
                    let number = q.format_number(u, 12);
                    assert_eq!(text.strip_prefix(&number).unwrap().trim(), u.symbol);
                    let back = Quantity::parse(*g, &text, None).unwrap();
                    assert!(
                        (back.base - q.base).abs() <= 1e-9 * q.base.abs().max(1e-9),
                        "{text}: {} vs {}",
                        back.base,
                        q.base
                    );
                    assert!(close(back.value_in(u), v) || (back.value_in(u) - v).abs() < 1e-9);
                }
            }
        }
    }

    #[test]
    fn known_conversions() {
        use UnitGroup::*;
        assert_eq!(base_of(Length, "1 in"), 25.4);
        assert!(close(base_of(Length, "1 mile"), 1_609_344.0));
        assert!(close(base_of(Length, "1 mil"), 0.0254));
        assert!(close(base_of(Length, "1 yd"), 914.4));
        assert!(close(base_of(Pressure, "1 psi"), 0.068_947_572_931_68));
        assert!(close(base_of(Pressure, "760 Torr"), 1.013_25));
        assert!(close(base_of(Temperature, "0 °F"), -160.0 / 9.0));
        assert!(base_of(Temperature, "491.67 °Ra").abs() < 1e-12);
        assert!(close(base_of(Temperature, "80 °Re"), 100.0));
        assert!(close(base_of(Temperature, "0 °Ra"), -273.15));
        assert!(close(base_of(Mass, "1 tn.sh"), 907.184_74));
        assert!(close(base_of(Mass, "16 oz"), 0.453_592_37));
        assert!(close(base_of(Mass, "1 Ztr"), 50.0));
        assert!(close(base_of(Mass, "5 Karat"), 0.001));
        assert!(close(base_of(Area, "1 kcmil"), 0.506_707_479_097_5));
        assert!(close(base_of(Area, "1 MCM"), base_of(Area, "1 kcmil")));
        assert!(close(base_of(Area, "1 ha"), 1.0e10));
        assert!(close(base_of(Volume, "1 gal"), 3.785_411_784));
        assert!(close(base_of(Volume, "16 fl.oz"), base_of(Volume, "1 pt")));
        assert!(close(base_of(Power, "1 hp"), 745.699_871_582_270_2));
        assert!(close(base_of(Power, "1 BTU/h"), 1_055.055_852_62 / 3600.0));
        assert!(close(base_of(Work, "1 kWh"), base_of(Work, "60 kWmin")));
        assert!(close(base_of(Work, "1 Cal"), 4184.0));
        assert!(close(
            base_of(FlowRate, "1 m³/h"),
            base_of(FlowRate, "1000 l/h")
        ));
        assert!(close(base_of(FlowRate, "1 gal/s"), 60.0 * 3.785_411_784));
        assert!(close(base_of(MassFlow, "3.6 t/h"), 1.0));
        assert!(close(base_of(Speed, "1 mph"), 0.447_04));
        assert!(close(base_of(Speed, "1 kn"), 1852.0 / 3600.0));
        assert!(close(base_of(Resistance, "0.5 S"), 2.0));
        assert!(close(base_of(RatedSpeed, "1 rps"), 60.0));
        assert!(close(base_of(EmissionFactor, "1 kg/TJ"), 0.0036));
        assert!(close(base_of(FileSize, "1 KB"), 1024.0));
        assert!(close(
            base_of(MassPerLength, "1 lb/ft"),
            0.453_592_37 / 0.3048
        ));
        assert!(close(base_of(ElectricalConductivity, "1 S/cm"), 100.0));
        assert_eq!(base_of(BasicUnit, "3.5"), 3.5);
        assert_eq!(
            Quantity::in_base(BasicUnit, 3.5).format(BasicUnit.base(), 2),
            "3.5"
        );
    }

    #[test]
    fn aliases_parse_to_canonical_symbols() {
        use UnitGroup::*;
        let cases: &[(UnitGroup, &str, &str)] = &[
            (Length, "Meter", "m"),
            (Length, "Zoll", "in"),
            (Length, "\"", "in"),
            (Length, "Inch", "in"),
            (Length, "inch", "in"),
            (Length, "In", "in"),
            (Length, "feet", "ft"),
            (Length, "foot", "ft"),
            (Length, "yard", "yd"),
            (Mass, "lbs", "lb"),
            (Pressure, "Millibar", "mbar"),
            (Area, "qm", "m²"),
            (Area, "qmm", "mm²"),
            (Area, "In²", "in²"),
            (Area, "MCM", "kcmil"),
            (Count, "Stück", "pcs"),
            (Count, "stk.", "pcs"),
            (Count, "pc.", "pcs"),
            (RatedSpeed, "U/min", "1/min"),
            (RatedSpeed, "rpm", "1/min"),
            (RatedSpeed, "U/sek", "1/s"),
            (RatedSpeed, "/h", "1/h"),
            (Power, "V*A", "VA"),
            (DynamicViscosity, "kg/m*s", "Pa·s"),
            (InertiaMoment, "kg*m²", "kg·m²"),
            (RelativeHumidity, "%RH", "%rH"),
            (StandardFlowRate, "mln/min", "Nml/min"),
        ];
        for (g, alias, canon) in cases {
            assert_eq!(g.parse_unit(alias).map(|u| u.symbol), Some(*canon));
            let q = Quantity::parse(*g, &format!("2 {alias}"), None).unwrap();
            let shown = q.format(g.parse_unit(alias).unwrap(), 3);
            assert_eq!(shown, format!("2 {canon}"));
        }
        assert!(close(base_of(Length, "2\""), 50.8));
        assert!(close(base_of(Length, "1 Zoll"), 25.4));
    }

    /// The FDEF-099 table: every spec group key with every unit symbol it lists.
    const FDEF_099: &[(&str, &[&str])] = &[
        ("basic_unit", &[]),
        (
            "length",
            &[
                "µm", "mm", "cm", "dm", "m", "Meter", "km", "mile", "mil", "In", "in", "Inch",
                "inch", "Zoll", "\"", "ft", "feet", "foot", "yd", "yard",
            ],
        ),
        (
            "mass",
            &[
                "µg", "mg", "g", "Pfund", "kg", "Ztr", "dz", "t", "oz", "lb", "lbs", "Karat",
                "tn.sh",
            ],
        ),
        ("time", &["µs", "ms", "s", "min", "h", "d"]),
        ("frequency", &["Hz", "kHz", "MHz", "GHz"]),
        ("amperage", &["µA", "mA", "A", "kA", "MA"]),
        ("voltage", &["µV", "mV", "V", "kV", "MV"]),
        (
            "electrical_resistance",
            &["µΩ", "mΩ", "Ω", "kΩ", "MΩ", "GΩ", "S"],
        ),
        (
            "power",
            &[
                "µW", "mW", "W", "kW", "MW", "GW", "hp", "PS", "kJ/h", "kJ/min", "kJ/s", "BTU/h",
                "BTU/min", "BTU/s", "V*A",
            ],
        ),
        ("temperature", &["K", "°C", "°Ra", "°Re", "°F"]),
        (
            "pressure",
            &[
                "µPa", "mPa", "Pa", "hPa", "kPa", "MPa", "mbar", "Millibar", "bar", "Torr", "psi",
            ],
        ),
        (
            "work",
            &[
                "µJ", "mJ", "J", "kJ", "MJ", "GJ", "Cal", "Nm", "Ws", "kWs", "Wh", "kWmin", "kWh",
            ],
        ),
        (
            "substance_quantity",
            &["µmol", "mmol", "mol", "kmol", "Mmol"],
        ),
        ("luminous_intensity", &["µcd", "mcd", "cd", "kcd", "Mcd"]),
        (
            "area",
            &[
                "µm²", "qmm", "mm²", "cm²", "dm²", "m²", "a", "ha", "km²", "In²", "in²", "ft²",
                "yd²", "cmil", "kcmil", "MCM", "mile²", "qm",
            ],
        ),
        (
            "volume",
            &[
                "ml", "l", "hl", "m³", "mm³", "cm³", "cl", "dl", "dm³", "in³", "ft³", "yd³",
                "fl.oz", "pt", "gal",
            ],
        ),
        ("angle", &["°", "rad"]),
        (
            "mass_per_length",
            &[
                "g/km", "g/m", "g/mm", "kg/m", "kg/km", "lb/in", "lb/ft", "lb/yd", "oz/in",
                "oz/ft", "oz/yd",
            ],
        ),
        (
            "flow_rate",
            &[
                "l/h",
                "l/min",
                "l/s",
                "mm³/h",
                "mm³/min",
                "mm³/s",
                "ml/h",
                "ml/min",
                "ml/s",
                "cm³/h",
                "cm³/min",
                "cm³/s",
                "cl/h",
                "cl/min",
                "cl/s",
                "dl/h",
                "dl/min",
                "dl/s",
                "dm³/h",
                "dm³/min",
                "dm³/s",
                "hl/h",
                "hl/min",
                "hl/s",
                "m³/h",
                "m³/min",
                "m³/s",
                "in³/h",
                "in³/min",
                "in³/s",
                "ft³/h",
                "ft³/min",
                "ft³/s",
                "yd³/h",
                "yd³/min",
                "yd³/s",
                "fl.oz/h",
                "fl.oz/min",
                "fl.oz/s",
                "pt/h",
                "pt/min",
                "pt/s",
                "gal/h",
                "gal/min",
                "gal/s",
            ],
        ),
        (
            "mass_flow",
            &[
                "kg/h",
                "kg/min",
                "kg/s",
                "t/h",
                "t/min",
                "t/s",
                "tn.sh/h",
                "tn.sh/min",
                "tn.sh/s",
                "lb/h",
                "lb/min",
                "lb/s",
                "oz/h",
                "oz/min",
                "oz/s",
                "g/min",
            ],
        ),
        ("file_size", &["Byte", "KB", "MB", "GB", "TB"]),
        (
            "data_transfer_rate",
            &["bps", "Kbps", "Mbps", "Gbps", "Tbps"],
        ),
        ("quantity", &["Stück", "stk.", "pc."]),
        ("electrical_conductivity", &["MS/m", "S/m", "S/cm", "S/in"]),
        ("temperature_coefficient", &["1/K"]),
        (
            "rated_speed",
            &["U/min", "U/sek", "rpm", "rps", "/min", "/s", "/h"],
        ),
        ("mass_per_volume", &["kg/m³", "g/m³", "mg/m³"]),
        ("speed", &["m/s", "km/h", "mph", "kn", "ft/s"]),
        ("dynamic_viscosity", &["Pa*s", "kg/m*s"]),
        ("electrical_capacity", &["F", "mF", "µF", "nF"]),
        ("sound_pressure", &["dB", "dB(A)"]),
        ("emission", &["g/kWh", "kg/kWh", "mg/kWh", "kg/TJ"]),
        ("inertia_moment", &["kg*m²"]),
        ("thermal_conductivity", &["W/K"]),
        ("percentage", &["%"]),
        ("standard_flow_rate", &["ln/s", "ln/min", "mln/min"]),
        ("relative_humidity", &["%RH"]),
        ("inductance", &["H", "mH", "µH", "nH"]),
        ("inductance_per_length", &["H/m"]),
    ];

    #[test]
    fn every_fdef_099_group_and_unit_is_supported() {
        assert_eq!(FDEF_099.len(), 39);
        for (key, symbols) in FDEF_099 {
            let g = UnitGroup::from_spec_key(key)
                .unwrap_or_else(|| panic!("spec group {key} has no unit group"));
            assert_eq!(g.spec_key(), Some(*key));
            for s in *symbols {
                let u = g
                    .parse_unit(s)
                    .unwrap_or_else(|| panic!("{key}: unit {s} not accepted"));
                let q = Quantity::parse(g, &format!("1.25 {s}"), None).unwrap();
                assert!(close(q.value_in(u), 1.25), "{key}: {s}");
            }
        }
        assert_eq!(
            UnitGroup::from_spec_key("amperage"),
            Some(UnitGroup::Current)
        );
        assert_eq!(UnitGroup::from_spec_key("quantity"), Some(UnitGroup::Count));
        assert_eq!(UnitGroup::from_spec_key("nonsense"), None);
        assert_eq!(UnitGroup::Emission.spec_key(), None);
    }
}
