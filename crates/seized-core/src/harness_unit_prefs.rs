//! The units values are shown and typed in (spec HDOC-068 for a project, HLIB-071 for the
//! harness library): one setting per quantity, and how many decimals. What is stored never
//! changes with them.

use crate::settings::{Layer, SettingDef, SettingType, Settings};
use crate::units::{DisplayUnits, UnitGroup};
use crate::value::Value;

/// One quantity: the unit the project shows it in, the library's, and the units to choose
/// from, the base unit first. Lengths and masses of the library go by the user's own units
/// ("Display/Units"), which the rest of the program uses too.
struct Row {
    group: UnitGroup,
    project: &'static str,
    library: &'static str,
    units: &'static [&'static str],
}

const LENGTH_SETTING: &str = "user.display.length_unit";
const MASS_SETTING: &str = "user.display.weight_unit";

macro_rules! row {
    ($group:ident, $key:literal, [$($unit:literal),+]) => {
        row!($group, $key, concat!("user.harness.units.", $key), [$($unit),+])
    };
    ($group:ident, $key:literal, $library:expr, [$($unit:literal),+]) => {
        Row {
            group: UnitGroup::$group,
            project: concat!("project.units.", $key),
            library: $library,
            units: &[$($unit),+],
        }
    };
}

const ROWS: [Row; 13] = [
    row!(
        Length,
        "length",
        LENGTH_SETTING,
        ["mm", "cm", "m", "km", "in", "ft"]
    ),
    row!(Area, "area", ["mm²", "cm²", "m²", "in²", "cmil", "kcmil"]),
    row!(Angle, "angle", ["°", "rad"]),
    row!(Mass, "mass", MASS_SETTING, ["kg", "g", "t", "lb", "oz"]),
    row!(
        MassPerLength,
        "mass_per_length",
        ["kg/m", "g/m", "kg/km", "lb/ft"]
    ),
    row!(Voltage, "voltage", ["V", "mV", "kV"]),
    row!(Current, "current", ["A", "mA", "kA"]),
    row!(Resistance, "resistance", ["Ω", "mΩ", "kΩ", "MΩ"]),
    row!(Temperature, "temperature", ["°C", "K", "°F"]),
    row!(Time, "time", ["s", "ms", "min", "h"]),
    row!(Capacitance, "capacitance", ["F", "mF", "µF", "nF", "pF"]),
    row!(Power, "power", ["W", "mW", "kW", "hp"]),
    row!(
        Resistivity,
        "resistivity",
        ["Ω·mm²/m", "Ω·m", "µΩ·cm", "Ω·cmil/ft"]
    ),
];

/// Digits after the decimal separator, trailing zeros left out.
pub const PROJECT_FIGURES_SETTING: &str = "project.units.figures";
pub const LIBRARY_FIGURES_SETTING: &str = "user.harness.units.figures";

fn units(s: &Settings, path: fn(&Row) -> &'static str, figures: &str) -> DisplayUnits {
    DisplayUnits::new(
        ROWS.iter()
            .filter_map(|r| Some((r.group, r.group.unit(&s.text(path(r)))?))),
        usize::try_from(s.int(figures)).unwrap_or(3),
    )
}

/// The open project's units.
pub fn project(s: &Settings) -> DisplayUnits {
    units(s, |r| r.project, PROJECT_FIGURES_SETTING)
}

/// The harness library's units.
pub fn library(s: &Settings) -> DisplayUnits {
    units(s, |r| r.library, LIBRARY_FIGURES_SETTING)
}

pub fn defs() -> Vec<SettingDef> {
    let layer = |path: &str| match path.starts_with("project.") {
        true => (Layer::Project, "Units"),
        false => (Layer::User, "Harness library/Units"),
    };
    let def = |path, kind, default, label, description| SettingDef {
        path,
        layer: layer(path).0,
        kind,
        default,
        label,
        description,
        page: layer(path).1,
        indexed: false,
    };
    let mut out = Vec::new();
    for r in &ROWS {
        for path in [r.project, r.library] {
            if [LENGTH_SETTING, MASS_SETTING].contains(&path) {
                continue;
            }
            out.push(def(
                path,
                SettingType::Choice(r.units),
                Value::Text(r.units[0].into()),
                r.group.display_name(),
                "The unit values of this quantity are shown in and typed numbers without a unit are taken in; stored values stay as they are (HDOC-068, HLIB-071)",
            ));
        }
    }
    for path in [PROJECT_FIGURES_SETTING, LIBRARY_FIGURES_SETTING] {
        out.push(def(
            path,
            SettingType::Int { min: 0, max: 8 },
            Value::Int(3),
            "Significant figures",
            "How many digits after the decimal separator values with a unit show at most (HDOC-068, HLIB-071)",
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::SettingsRegistry;
    use crate::units::Quantity;
    use crate::value::{DisplayFormat, Lang};

    #[test]
    fn values_show_in_the_chosen_units_and_figures() {
        let mut s = Settings::new(SettingsRegistry::standard());
        for r in &ROWS {
            // Every choice is a unit, and what is chosen at first is what is stored.
            assert!(
                r.units.iter().all(|u| r.group.unit(u).is_some()),
                "{:?}",
                r.group
            );
            assert_eq!(r.group.base().symbol, r.units[0]);
        }
        let show = |s: &Settings, g, v| {
            let f = DisplayFormat::from_settings(s, Lang::new("en"));
            Value::Quantity(Quantity::in_base(g, v)).display(&f)
        };
        // HDOC-068, HLIB-071 AC: 1252.9875 with 3 figures.
        assert_eq!(show(&s, UnitGroup::Length, 1252.9875), "1252.988 mm");
        assert_eq!(show(&s, UnitGroup::Length, 1252.0), "1252 mm");
        s.set("project.units.length", Value::Text("m".into()))
            .unwrap();
        s.set(PROJECT_FIGURES_SETTING, Value::Int(1)).unwrap();
        assert_eq!(show(&s, UnitGroup::Length, 1252.0), "1.3 m");
        assert_eq!(show(&s, UnitGroup::Current, 0.5), "0.5 A");
        // The library has its own.
        assert_eq!(library(&s).of(UnitGroup::Length).symbol, "mm");
        s.set("user.harness.units.current", Value::Text("mA".into()))
            .unwrap();
        assert_eq!(library(&s).of(UnitGroup::Current).symbol, "mA");
    }

    #[test]
    fn a_typed_number_is_in_the_unit_shown() {
        let mut s = Settings::new(SettingsRegistry::standard());
        s.set("project.units.length", Value::Text("cm".into()))
            .unwrap();
        let f = DisplayFormat::from_settings(&s, Lang::new("en"));
        let def = crate::props::PropertyRegistry::shared()
            .get(crate::parts::CLASS, crate::harness_special::SIZE_KEY)
            .unwrap();
        let typed = |t: &str| {
            let v = crate::props::parse_typed(def, t, None, &f)
                .unwrap()
                .unwrap();
            v.as_quantity().unwrap().base
        };
        assert_eq!(typed("250"), 2500.0);
        assert_eq!(typed("2 mm"), 2.0);
        // An import knows nothing of the user's units.
        let v = crate::props::parse_value(def, "250", None, &f.lang)
            .unwrap()
            .unwrap();
        assert_eq!(v.as_quantity().unwrap().base, 250.0);
    }
}
