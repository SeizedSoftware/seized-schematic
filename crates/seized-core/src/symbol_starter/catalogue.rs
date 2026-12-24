//! The symbol catalogue delivered beside the starter libraries (ADR-0232): a symbol for
//! every function definition one can be drawn for, in libraries per field and standard.
//! They are files of the symbol libraries folder, added to a project where it needs them:
//! a project copies whole libraries, so new projects begin with the small starter ones.

use std::collections::BTreeMap;
use std::sync::OnceLock;

use seized_geom::Shape;
use serde::Deserialize;

use super::glyphs::{Drive, Rest, arrow, block, contacts, round};
use super::{Drawing, Standard, built, circle, electrical, fluid, l, poly, process, topology};
use crate::function_definitions::{Definition, ReportRole, library as definitions};
use crate::symbol::{Label, Symbol, SymbolLibrary, Variant, VariantName};

/// Symbol numbers by function definition (`content/symbol_numbers.toml`).
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Numbers {
    electrical: BTreeMap<String, u32>,
    fluid: BTreeMap<String, u32>,
    process: BTreeMap<String, u32>,
    /// By category: discipline, area and category of a definition's key.
    topology: BTreeMap<String, u32>,
}

fn numbers() -> &'static Numbers {
    static NUMBERS: OnceLock<Numbers> = OnceLock::new();
    NUMBERS.get_or_init(|| {
        toml::from_str(include_str!("../../content/symbol_numbers.toml"))
            .expect("the delivered symbol numbers are valid")
    })
}

/// A field of the electrical catalogue: a library of its own in each standard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    /// Terminals, pins, receptacles and splicers.
    Terminals,
    /// Coils, contacts, protection devices, switches and sensors.
    Switching,
    /// Sources, transformers, consumers, signals, electronics and the rest.
    Devices,
    /// PLC connection points.
    Plc,
}

impl Field {
    pub const ALL: [Field; 4] = [
        Field::Terminals,
        Field::Switching,
        Field::Devices,
        Field::Plc,
    ];

    fn of(def: &Definition) -> Field {
        match def.path[1].as_str() {
            "Terminals and plugs" | "Connection splicer / line connector" => Field::Terminals,
            "Coils, contacts, and protective circuits"
            | "Protection device"
            | "Sensor, switch, and pushbutton" => Field::Switching,
            "PLC / bus" => Field::Plc,
            _ => Field::Devices,
        }
    }

    fn suffix(self) -> &'static str {
        match self {
            Field::Terminals => "terminals",
            Field::Switching => "switching",
            Field::Devices => "devices",
            Field::Plc => "PLC",
        }
    }

    fn title(self) -> &'static str {
        match self {
            Field::Terminals => "terminals, pins, receptacles and splicers",
            Field::Switching => "coils, contacts, protection devices, switches and sensors",
            Field::Devices => "sources, transformers, consumers, signals and electronics",
            Field::Plc => "PLC connection points",
        }
    }
}

/// A symbol beside the one its definition has: number, letters, description, definition.
struct Additional {
    number: u32,
    letters: &'static str,
    description: &'static str,
    /// The end of its definition's key, unique in the library.
    definition: &'static str,
    drawing: fn(Standard) -> Drawing,
}

/// Symbols of common devices whose definition others share: safety devices and drives.
const ADDITIONAL: &[Additional] = &[
    Additional {
        number: 2001,
        letters: "S",
        description: "Emergency stop, NC contact",
        definition: "/pushbutton_with_latching_position_nc",
        drawing: |std| contacts(std, &[Rest::Closed], Drive::Emergency),
    },
    Additional {
        number: 2002,
        letters: "S",
        description: "Emergency stop, two channels",
        definition: "/switch_double_nc_contact",
        drawing: |std| contacts(std, &[Rest::Closed; 2], Drive::Emergency),
    },
    Additional {
        number: 2003,
        letters: "B",
        description: "Safety position switch, positive opening",
        definition: "/limit_switch_nc_contact",
        drawing: |std| contacts(std, &[Rest::Closed], Drive::PositiveLimit),
    },
    Additional {
        number: 2004,
        letters: "B",
        description: "Safety position switch, positive opening, two channels",
        definition: "/limit_switch_double_nc_contact",
        drawing: |std| contacts(std, &[Rest::Closed; 2], Drive::PositiveLimit),
    },
    Additional {
        number: 2005,
        letters: "S",
        description: "Key-operated switch, NO contact",
        definition: "/switch_no_contact",
        drawing: |std| contacts(std, &[Rest::Open], Drive::Key),
    },
    Additional {
        number: 2006,
        letters: "S",
        description: "Two-hand control button, NO and NC contact",
        definition: "/switch_no_nc_combination",
        drawing: |std| contacts(std, &[Rest::Open, Rest::Closed], Drive::Pushbutton),
    },
    Additional {
        number: 2007,
        letters: "B",
        description: "Magnetic safety switch, two channels",
        definition: "/proximity_switch_double_no_contact",
        drawing: |std| contacts(std, &[Rest::Open; 2], Drive::Letters("MAG")),
    },
    Additional {
        number: 2008,
        letters: "B",
        description: "Safety light curtain, receiver with two safe outputs",
        definition: "/light_barrier_variable",
        drawing: |_| {
            let mut b = block(2, 2).text("OSSD");
            b.shapes.extend(arrow((-5.0, -5.0), (-2.4, -5.0)));
            b.shapes.extend(arrow((-5.0, -7.0), (-2.4, -7.0)));
            b.done().texts_at(-6.0, 7.0)
        },
    },
    Additional {
        number: 2009,
        letters: "K",
        description: "Safety relay, two channels, monitored start",
        definition: "/coil_variable",
        // A1 A2 supply, S11 S12 and S21 S22 the channels, Y1 Y2 the start circuit.
        drawing: |_| block(4, 4).text("SAFE").done(),
    },
    Additional {
        number: 2020,
        letters: "M",
        description: "Three-phase motor, six terminals and PE",
        definition: "/motor_with_pe_variable",
        drawing: |_| {
            let mut d = round(3, 3).labels(electrical::motor_letters(4.0, "3~"));
            d.shapes
                .push(poly(&[(12.0, 0.0), (12.0, -8.0), (8.0, -8.0)], false));
            d.points.push(super::up(12.0, 0.0));
            d.texts_at(-2.0, 14.0)
        },
    },
    Additional {
        number: 2021,
        letters: "T",
        description: "Frequency converter, three phases",
        definition: "/converter_variable",
        drawing: |_| block(4, 4).converts("3~", "3~").done(),
    },
    Additional {
        number: 2022,
        letters: "Q",
        description: "Soft starter, three phases",
        definition: "/controller_variable",
        drawing: |_| {
            block(3, 3)
                .with([poly(
                    &[(0.0, -8.4), (3.0, -8.4), (6.0, -4.0), (8.0, -4.0)],
                    false,
                )])
                .done()
        },
    },
    Additional {
        number: 2023,
        letters: "T",
        description: "Power supply unit, AC to DC",
        definition: "/rectifier_variable",
        drawing: |_| block(3, 2).converts("~", "=").earthed(2).done(),
    },
    Additional {
        number: 2024,
        letters: "S",
        description: "Selector switch, three positions",
        definition: "/switch_variable",
        // The common point below, the positions above.
        drawing: |_| {
            let mut d = Drawing::new(
                vec![
                    l(4.0, -8.0, 4.0, -6.0),
                    l(4.0, -6.0, 4.0, -2.8),
                    circle(0.0, -2.4, 0.4),
                    circle(4.0, -2.4, 0.4),
                    circle(8.0, -2.4, 0.4),
                    l(0.0, 0.0, 0.0, -2.0),
                    l(4.0, 0.0, 4.0, -2.0),
                    l(8.0, 0.0, 8.0, -2.0),
                ],
                vec![
                    super::down(4.0, -8.0),
                    super::up(0.0, 0.0),
                    super::up(4.0, 0.0),
                    super::up(8.0, 0.0),
                ],
            );
            d.shapes.push(l(4.0, -4.2, -2.0, -4.2));
            d.shapes.push(l(-2.0, -3.0, -2.0, -5.4));
            d.texts_at(-3.0, 10.0)
        },
    },
];

/// What a symbol of `def` is called: the definition's name, a general one's without the
/// word that only tells it from its exact fellows.
fn description(def: &Definition) -> String {
    match def.name() {
        // The group says how many points a general definition is for.
        "Sensor, general" | "Pressure sensor" | "Flow rate sensor" | "Level sensor"
        | "Temperature sensor" => format!("{} ({})", def.name(), def.path[3]),
        name => name.to_string(),
    }
}

fn electrical_name(std: Standard, field: Field) -> String {
    format!("{}_{}", std.prefix(), field.suffix())
}

/// The electrical symbols of `field` in the hand of `std`.
fn electrical_library(std: Standard, field: Field) -> SymbolLibrary {
    let mut lib = SymbolLibrary::new(
        &electrical_name(std, field),
        &format!("{}: {}, variants A–H", std.basis(), field.title()),
    );
    for (key, number) in &numbers().electrical {
        let def = definitions().get(key).expect("a delivered definition");
        if Field::of(def) != field {
            continue;
        }
        let (letters, drawing) = electrical::draw(def, std).expect("a numbered symbol is drawn");
        lib.insert(built(
            *number,
            letters,
            &description(def),
            key,
            drawing,
            std,
        ))
        .expect("the catalogue's symbols are valid");
        for a in ADDITIONAL.iter().filter(|a| key.ends_with(a.definition)) {
            lib.insert(built(
                a.number,
                a.letters,
                a.description,
                key,
                (a.drawing)(std),
                std,
            ))
            .expect("the catalogue's additional symbols are valid");
        }
    }
    if std == Standard::Nfpa {
        super::laid_down(&mut lib);
    }
    lib
}

/// The fluid power library's name.
pub const FLUID_NAME: &str = "Fluid_Symbol";

/// The fluid power symbols (ISO 1219-1), one per fluid function definition.
pub fn fluid_library() -> SymbolLibrary {
    let mut lib = SymbolLibrary::new(
        FLUID_NAME,
        "Fluid power library: own drawings after ISO 1219-1, variants A–H",
    );
    for (key, number) in &numbers().fluid {
        let def = definitions().get(key).expect("a delivered definition");
        let (letters, drawing) = fluid::draw(def).expect("a numbered symbol is drawn");
        lib.insert(built(
            *number,
            letters,
            &description(def),
            key,
            drawing,
            Standard::Iec,
        ))
        .expect("the catalogue's symbols are valid");
    }
    lib
}

/// The process symbols: number, definition and drawing.
pub(super) fn process_symbols() -> impl Iterator<Item = (u32, &'static Definition, process::Drawn)>
{
    numbers().process.iter().map(|(key, number)| {
        let def = definitions().get(key).expect("a delivered definition");
        let drawn = process::draw(def).expect("a numbered symbol is drawn");
        (*number, def, drawn)
    })
}

/// The categories the topology libraries have a symbol for, with its number.
pub(super) fn topology_numbers() -> impl Iterator<Item = (&'static String, &'static u32)> {
    numbers().topology.iter()
}

/// What the symbol of `def` shows, without its connection points and texts: its letters,
/// shapes and labels. None where no library has one.
pub(crate) fn shapes(def: &Definition) -> Option<(&'static str, Vec<Shape>, Vec<Label>)> {
    let n = numbers();
    if n.electrical.contains_key(&def.key) {
        let (letters, d) = electrical::draw(def, Standard::Iec)?;
        Some((letters, d.shapes, d.labels))
    } else if n.fluid.contains_key(&def.key) {
        let (letters, d) = fluid::draw(def)?;
        Some((letters, d.shapes, d.labels))
    } else if n.process.contains_key(&def.key) {
        let d = process::draw(def)?;
        Some((d.letters, d.shapes, d.labels))
    } else {
        None
    }
}

/// Variant A of starter symbol `s` in the hand of `std`, when the catalogue draws its
/// definition with the same points: then either can stand for the other on a page.
pub(super) fn redrawn(s: &Symbol, std: Standard) -> Option<Variant> {
    let key = s.function.as_deref()?;
    if !numbers().electrical.contains_key(key) {
        return None;
    }
    let (_, d) = electrical::draw(definitions().get(key)?, std)?;
    (d.points == s.variants[&VariantName::A].points).then(|| super::finished(key, d, std))
}

/// Why no delivered library has a symbol for `def`; none when one should.
pub fn without_symbol(def: &Definition) -> Option<&'static str> {
    use ReportRole::*;
    if def.deprecated {
        return Some("kept for old projects, not offered for new functions");
    }
    if def.path[0] == "Mechanics" {
        return Some("a part of the enclosure, placed in the panel layout or in 3D from its part");
    }
    match def.report {
        Graphic => Some("graphics only: any drawing without connection points serves"),
        Placement => Some("a placement made by the panel layout, functional or 3D commands"),
        DeviceBox | PlcBox => Some("drawn as a box over the page by its insert command"),
        Cable | Shield => Some("drawn as a definition line across connections"),
        Busbar => Some("a busbar is drawn or generated by its own command"),
        Topology => Some("drawn by the topology commands"),
        Connection => Some("a property of connections, shown by their definition points"),
        Functional => Some("PLC configuration logic, never drawn"),
        _ => None,
    }
}

/// One delivered library: its name and how it is drawn.
type Delivered = (String, Box<dyn Fn() -> SymbolLibrary>);

fn delivered() -> impl Iterator<Item = Delivered> {
    let starters = Standard::ALL.into_iter().map(|std| {
        let draw: Box<dyn Fn() -> SymbolLibrary> = Box::new(move || super::starter(std));
        (super::starter_name(std), draw)
    });
    let single = Standard::ALL.into_iter().map(|std| {
        let draw: Box<dyn Fn() -> SymbolLibrary> = Box::new(move || super::single_line(std));
        (super::single_line_name(std), draw)
    });
    let fields = Standard::ALL.into_iter().flat_map(|std| {
        Field::ALL.into_iter().map(move |field| {
            let draw: Box<dyn Fn() -> SymbolLibrary> =
                Box::new(move || electrical_library(std, field));
            (electrical_name(std, field), draw)
        })
    });
    let others: [Delivered; 6] = [
        (FLUID_NAME.into(), Box::new(fluid_library)),
        (super::PID_NAME.into(), Box::new(super::pid_library)),
        (
            super::PID_HALF_NAME.into(),
            Box::new(super::pid_half_library),
        ),
        (super::PCT_NAME.into(), Box::new(super::pct_library)),
        (
            super::PCT_HALF_NAME.into(),
            Box::new(super::pct_half_library),
        ),
        (
            crate::sequence::LIBRARY.into(),
            Box::new(crate::sequence::library),
        ),
    ];
    let scales = topology::SCALES.into_iter().map(|scale| {
        let draw: Box<dyn Fn() -> SymbolLibrary> = Box::new(move || topology::library(scale));
        (topology::name(scale), draw)
    });
    starters
        .chain(single)
        .chain(fields)
        .chain(others)
        .chain(scales)
}

/// The names of the delivered libraries (ADR-0232), the starters first.
pub fn names() -> Vec<String> {
    delivered().map(|(name, _)| name).collect()
}

/// Delivered library `name`. Drawn anew at each call: a few milliseconds.
pub fn named(name: &str) -> Option<SymbolLibrary> {
    delivered().find(|(n, _)| n == name).map(|(_, draw)| draw())
}

/// The standard delivered library `name` is drawn for and the library holding the same
/// symbols in the hand of standard `to` (TRN-033); none for one of no standard, or of `to`
/// already. A function definition has the same number in every standard.
pub fn twin(name: &str, to: Standard) -> Option<(Standard, String)> {
    Standard::ALL
        .into_iter()
        .filter(|from| *from != to)
        .find_map(|from| {
            if super::starter_name(from) == name {
                return Some((from, super::starter_name(to)));
            }
            Field::ALL
                .into_iter()
                .find(|f| electrical_name(from, *f) == name)
                .map(|f| (from, electrical_name(to, f)))
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{BTreeSet, HashSet};

    #[test]
    fn every_function_definition_has_a_symbol_or_a_recorded_reason() {
        // T14.7 acceptance, for each electrical standard.
        let common: Vec<SymbolLibrary> = vec![fluid_library(), super::super::pid_library()];
        for std in Standard::ALL {
            let mut drawn: BTreeSet<String> = BTreeSet::new();
            let electrical = Field::ALL.map(|f| electrical_library(std, f));
            let starter = super::super::starter(std);
            for lib in electrical.iter().chain(&common).chain([&starter]) {
                drawn.extend(lib.symbols.values().filter_map(|s| s.function.clone()));
            }
            let mut wrong = Vec::new();
            for d in &definitions().definitions {
                match (drawn.contains(&d.key), without_symbol(d)) {
                    (false, None) => wrong.push(format!("{}: neither", d.key)),
                    (true, Some(why)) => wrong.push(format!("{}: drawn, but {why}", d.key)),
                    _ => {}
                }
            }
            assert!(wrong.is_empty(), "{std:?}: {wrong:#?}");
        }
    }

    #[test]
    fn catalogue_symbols_fit_their_definitions() {
        let mut seen = HashSet::new();
        for name in names() {
            let lib = named(&name).unwrap();
            assert_eq!(lib.name, name);
            assert!(seen.insert(lib.name.clone()), "{} twice", lib.name);
            // Special symbols say where texts go; they are no functions and draw nothing.
            if name == crate::sequence::LIBRARY {
                continue;
            }
            for s in lib.symbols.values() {
                let at = format!("{} {} {}", lib.name, s.number, s.description);
                s.validate().unwrap_or_else(|e| panic!("{at}: {e}"));
                assert!(s.number < 3000, "{at}: a legacy number");
                // PRE-044: a PCT loop's symbol is a graphic of the matrix, no function.
                if let Some(n) = s.pct_type {
                    assert_eq!(n, s.number, "{at}");
                    continue;
                }
                let a = &s.variants[&VariantName::A];
                assert!(!a.shapes.is_empty(), "{at}: nothing drawn");
                if s.topology.is_some() {
                    continue;
                }
                let def = definitions().get(s.function.as_deref().unwrap()).unwrap();
                match def.point_count() {
                    // FLU-001: one line for all poles.
                    _ if lib.info.single_line => assert!(s.point_count() <= 2, "{at}"),
                    Some(n) => assert_eq!(n, s.point_count(), "{at}"),
                    None => assert!(s.point_count() > 0, "{at}"),
                }
                assert_eq!(s.variants.len(), 8, "{at}");
                let mut places = HashSet::new();
                for p in &a.points {
                    for c in [p.at.x, p.at.y] {
                        let steps = c / lib.info.grid_mm;
                        assert!((steps - steps.round()).abs() < 1e-9, "{at}: off grid");
                    }
                    // No two points may meet the same connection.
                    let key = (
                        (p.at.x * 10.0).round() as i64,
                        (p.at.y * 10.0).round() as i64,
                        p.direction,
                    );
                    assert!(
                        places.insert(format!("{key:?}")),
                        "{at}: two points at one place"
                    );
                }
                // The insertion point lies on the symbol: on its first point, or at one of
                // them.
                if !a.points.is_empty() {
                    assert!(
                        a.points
                            .iter()
                            .any(|p| p.at.x.abs() < 1e-9 || p.at.y.abs() < 1e-9),
                        "{at}: far from its insertion point"
                    );
                }
            }
        }
    }

    #[test]
    fn numbers_are_the_same_in_every_standard() {
        // TRN-035: the change of standard goes by number and definition.
        for field in Field::ALL {
            let of = |std| {
                electrical_library(std, field)
                    .symbols
                    .values()
                    .map(|s| (s.number, s.function.clone(), s.point_count()))
                    .collect::<Vec<_>>()
            };
            let iec = of(Standard::Iec);
            for std in [Standard::Nfpa, Standard::Gost, Standard::Gb] {
                assert_eq!(iec, of(std), "{std:?} {field:?}");
            }
        }
    }

    #[test]
    fn every_additional_symbol_is_in_the_catalogue() {
        let have: BTreeSet<u32> = Field::ALL
            .iter()
            .flat_map(|f| electrical_library(Standard::Iec, *f).symbols.into_keys())
            .collect();
        for a in ADDITIONAL {
            assert!(have.contains(&a.number), "{} {}", a.number, a.definition);
        }
    }
}
