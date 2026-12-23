//! Function lists for building automation (PRE-036): the columns of the VDI 3814 / EN ISO
//! 16484 list and of the BACnet list. The first section counts the PLC addresses of a
//! planning object ([`crate::planning::Io`]); the other columns are user-defined properties
//! of segments, which the sample basic project brings along and [`missing`] adds to any
//! project.

use crate::command::Change;
use crate::object::{Document, ObjectId};
use crate::planning::Io;
use crate::user_properties::{self as up, DisplayType, FieldType, UserProperty};
use crate::value::{Lang, MlText};

/// The report forms with the columns.
pub const FUNCTION_LIST: &str = "Function list VDI 3814";
pub const FUNCTION_LIST_SUMS: &str = "Function list VDI 3814 with totals below";
pub const BACNET_LIST: &str = "BACnet object list";

/// A section of the function list: its title and its columns' titles.
pub struct Section {
    pub title: &'static str,
    pub columns: &'static [&'static str],
}

/// The sections of the function list, in the standard's order; a column's number is its
/// place in its section.
pub const SECTIONS: [Section; 8] = [
    Section {
        title: "Physical I/O",
        columns: &[
            "Binary output, switching",
            "Analog output, positioning",
            "Binary input, signaling",
            "Counter input",
            "Analog input, measuring",
        ],
    },
    Section {
        title: "Shared I/O",
        columns: &[
            "Binary value, output",
            "Analog value, output",
            "Binary value, input",
            "Counted value, input",
            "Analog value, input",
        ],
    },
    Section {
        title: "Monitoring",
        columns: &[
            "Fixed limit",
            "Sliding limit",
            "Operating hours",
            "Event counting",
            "Command execution check",
            "State processing",
        ],
    },
    Section {
        title: "Open-loop control",
        columns: &[
            "Plant control",
            "Motor control",
            "Changeover",
            "Sequence control",
            "Safety and frost protection",
        ],
    },
    Section {
        title: "Closed-loop control",
        columns: &[
            "P control",
            "PI or PID control",
            "Set point by curve",
            "Proportional output",
            "Two-point output",
            "Pulse width modulation",
            "Set point or output limit",
            "Parameter switching",
        ],
    },
    Section {
        title: "Optimization",
        columns: &[
            "Enthalpy control",
            "Arithmetic calculation",
            "Event switching",
            "Time switching",
            "Optimum start and stop",
            "Duty cycling",
            "Night cooling",
            "Room temperature limit",
            "Energy recovery",
            "Backup power operation",
            "Restart after power failure",
            "Peak load limitation",
        ],
    },
    Section {
        title: "Management",
        columns: &[
            "Complex object type",
            "Event long-term storage",
            "Database archiving",
        ],
    },
    Section {
        title: "Operation",
        columns: &[
            "Graphic, plant picture",
            "Dynamic display",
            "Event instruction text",
            "Remote message",
        ],
    },
];

/// The property column `column` of section `section` shows (both from 0).
pub fn key(section: usize, column: usize) -> String {
    if section == 0 {
        Io::ALL[column].keys().0.to_string()
    } else {
        format!("FunctionList.{}.{}", section + 1, column + 1)
    }
}

/// The BACnet data of a software function.
pub const OBJECT_TYPE: &str = "BACnet.object_type";
pub const OBJECT_INSTANCE: &str = "BACnet.object_instance";
pub const OBJECT_NAME: &str = "BACnet.object_name";
pub const COMMANDABLE: &str = "BACnet.commandable";
pub const COV_REPORTING: &str = "BACnet.change_of_value_reporting";
pub const EVENT_REPORTING: &str = "BACnet.event_reporting";
pub const TREND_LOG: &str = "BACnet.trend_log";

/// The object types of BACnet that stand for points and functions.
const OBJECT_TYPES: [&str; 15] = [
    "AI", "AO", "AV", "BI", "BO", "BV", "MI", "MO", "MV", "ACC", "PIV", "LOOP", "SCH", "CAL", "TL",
];

/// Every user-defined property the lists read.
pub fn properties() -> Vec<UserProperty> {
    let new = |name: String, label: &str, field: FieldType, display: DisplayType| UserProperty {
        displayed: MlText::single(Lang::new("en"), label),
        assignments: vec![crate::segments::CLASS.into()],
        field,
        display,
        ..UserProperty::new(&name)
    };
    let mut out = Vec::new();
    for (s, section) in SECTIONS.iter().enumerate().skip(1) {
        for (c, column) in section.columns.iter().enumerate() {
            out.push(new(
                key(s, c),
                &format!("{}.{} {column}", s + 1, c + 1),
                FieldType::Integer,
                DisplayType::FreeInput,
            ));
        }
    }
    out.push(UserProperty {
        list: OBJECT_TYPES.map(String::from).to_vec(),
        ..new(
            OBJECT_TYPE.into(),
            "BACnet object type",
            FieldType::Text,
            DisplayType::List,
        )
    });
    for (name, label, field, display) in [
        (
            OBJECT_INSTANCE,
            "BACnet object instance",
            FieldType::Integer,
            DisplayType::FreeInput,
        ),
        (
            OBJECT_NAME,
            "BACnet object name",
            FieldType::Text,
            DisplayType::FreeInput,
        ),
        (
            COMMANDABLE,
            "BACnet commandable",
            FieldType::Bool,
            DisplayType::TrueFalse,
        ),
        (
            COV_REPORTING,
            "BACnet change of value reporting",
            FieldType::Bool,
            DisplayType::TrueFalse,
        ),
        (
            EVENT_REPORTING,
            "BACnet event reporting",
            FieldType::Bool,
            DisplayType::TrueFalse,
        ),
        (
            TREND_LOG,
            "BACnet trend log",
            FieldType::Bool,
            DisplayType::TrueFalse,
        ),
    ] {
        out.push(new(name.into(), label, field, display));
    }
    out
}

/// The changes creating the properties of the lists the project does not have yet.
pub fn missing(doc: &Document, root: ObjectId) -> Result<Vec<Change>, String> {
    properties()
        .iter()
        .filter(|p| up::find(doc, &p.name).is_none())
        .map(|p| up::create(doc, root, p).map(|(_, c)| c))
        .collect()
}

/// A planning object of the sample: its designation, description, PLC addresses as
/// (direction, data type, counter), and functions of the list as (section, column, count),
/// numbered as the list does.
type Example = (
    &'static str,
    &'static str,
    &'static [(i64, &'static str, bool)],
    &'static [(usize, usize, i64)],
);

const OUT: i64 = crate::planning::DIRECTION_OUTPUT;
const IN: i64 = crate::planning::DIRECTION_INPUT;

const EXAMPLES: [Example; 5] = [
    (
        "Supply fan",
        "Fan with frequency converter",
        &[
            (OUT, "BOOL", false),
            (OUT, "INT", false),
            (IN, "BOOL", false),
            (IN, "BOOL", false),
        ],
        &[
            (3, 3, 1),
            (3, 5, 1),
            (4, 2, 1),
            (6, 4, 1),
            (7, 2, 2),
            (8, 2, 4),
        ],
    ),
    (
        "Exhaust fan",
        "Fan with frequency converter",
        &[
            (OUT, "BOOL", false),
            (OUT, "INT", false),
            (IN, "BOOL", false),
            (IN, "BOOL", false),
        ],
        &[
            (3, 3, 1),
            (3, 5, 1),
            (4, 2, 1),
            (6, 4, 1),
            (7, 2, 2),
            (8, 2, 4),
        ],
    ),
    (
        "Heating coil",
        "Valve, pump and frost protection",
        &[
            (OUT, "BOOL", false),
            (OUT, "INT", false),
            (IN, "BOOL", false),
        ],
        &[(4, 5, 1), (5, 2, 1), (5, 4, 1), (8, 2, 3)],
    ),
    (
        "Supply temperature",
        "Temperature in the supply air duct",
        &[(IN, "INT", false)],
        &[(3, 1, 2), (7, 3, 1), (8, 2, 1)],
    ),
    (
        "Heat meter",
        "Pulses of the heat meter",
        &[(IN, "BOOL", true)],
        &[(3, 4, 1), (7, 3, 1), (8, 2, 1)],
    ),
];

/// The segments of the sample project and their automation scheme on P&I page `page`: a box
/// per planning object, and path-wise below it how many PLC addresses of each kind it has.
pub fn sample(doc: &Document, root: ObjectId, page: ObjectId) -> Result<Vec<Change>, String> {
    use crate::arrangement::{Arrangement, PlacedProperty};
    use crate::format::Choice;
    use crate::planning as pl;
    use crate::segments::{self as sg, Basic};
    use crate::text::Alignment;
    use crate::value::Value;
    use seized_geom::{Shape, pt};
    const FIRST: f64 = 100.0;
    const STEP: f64 = 58.0;
    const ROW: f64 = 6.0;
    let mut d = crate::draft::Draft::new(doc);
    d.apply(sg::ensure_builtin(d.doc(), root));
    let english = |t: &str| Value::MlText(MlText::single(Lang::new("en"), t));
    let (unit, c) = sg::new_segment(
        d.doc(),
        root,
        &Basic::StructureSegment.builtin_name(),
        "AHU1",
    )?;
    d.apply([
        c,
        Change::set(unit, sg::DESCRIPTION_KEY, english("Air handling unit")),
        Change::set(
            page,
            crate::segment_graphics::PAGE_SEGMENT_KEY,
            crate::segment_graphics::end_value(unit),
        ),
    ]);
    // What the rows of numbers count, at the height the boxes' texts take.
    let below = doc
        .get(page)
        .and_then(|p| crate::plot_frame::auto_coordinates(doc, p).1)
        .unwrap_or(48.0);
    let height = |k: usize| (Io::ALL.len() - 1 - k) as f64 * ROW;
    for (k, title) in SECTIONS[0].columns.iter().enumerate() {
        let (_, c) = crate::text::new_text(
            page,
            pt(25.0, below + height(k)),
            [
                (crate::text::CONTENT_KEY, english(title)),
                (crate::text::SIZE_KEY, Value::Coord(2.5)),
                (
                    crate::text::ALIGNMENT_KEY,
                    Value::Int(Alignment::MiddleLeft.code()),
                ),
            ],
        );
        d.apply([c]);
    }
    for (n, (name, description, addresses, functions)) in EXAMPLES.iter().enumerate() {
        let definition = Basic::PlanningObject.builtin_name();
        let (id, c) = sg::new_segment(d.doc(), unit, &definition, name)?;
        d.apply([
            c,
            Change::set(id, sg::DESCRIPTION_KEY, english(description)),
        ]);
        for (direction, data_type, counter) in *addresses {
            let (row, c) = pl::new_plc_row(d.doc(), id, None)?;
            d.apply([
                c,
                Change::set(row, pl::DIRECTION_KEY, Value::Int(*direction)),
                Change::set(row, pl::DATA_TYPE_KEY, Value::Text((*data_type).into())),
                Change::set(row, pl::COUNTER_KEY, Value::Bool(*counter)),
            ]);
        }
        d.apply(
            functions
                .iter()
                .map(|(s, c, count)| Change::set(id, &key(s - 1, c - 1), Value::Int(*count))),
        );
        let shape = Shape::Rectangle {
            corner: pt(FIRST + n as f64 * STEP, 150.0),
            width: STEP - 10.0,
            height: 60.0,
            angle: 0.0,
        };
        d.apply(crate::segment_graphics::place(d.doc(), id, page, shape)?);
        let placement = crate::segment_graphics::placements_of(d.doc(), id)
            .first()
            .map(|o| o.id)
            .ok_or("The box is missing")?;
        let shown = |property: &str, at| {
            PlacedProperty::of(&crate::symbol::Placeholder {
                property: property.into(),
                slot: 0,
                at,
                align: Alignment::MiddleLeft.code(),
                angle: 0.0,
                rotated: None,
            })
        };
        let mut properties = vec![shown(sg::DESIGNATION_KEY, pt(2.0, -5.0))];
        properties.extend(Io::ALL.iter().enumerate().map(|(k, io)| PlacedProperty {
            auto_y: true,
            zero_blank: true,
            ..shown(io.keys().1, pt(2.0, height(k)))
        }));
        let arrangement = Arrangement {
            variant: crate::symbol::VariantName::A,
            properties,
        };
        d.apply([Change::set(
            placement,
            crate::arrangement::KEY,
            Value::Text(arrangement.to_text()),
        )]);
    }
    Ok(d.into_changes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_property_can_be_created_once() {
        let mut s = crate::command::Session::new(
            Document::new(),
            crate::props::PropertyRegistry::standard(),
        );
        let root = crate::object::Object::new(crate::props::class::PROJECT);
        let id = root.id;
        s.commit_system("p", vec![Change::Insert(root)]).unwrap();
        let changes = missing(&s.doc, id).unwrap();
        assert_eq!(changes.len(), 43 + 7);
        s.commit("properties", changes).unwrap();
        assert!(missing(&s.doc, id).unwrap().is_empty());
    }
}
