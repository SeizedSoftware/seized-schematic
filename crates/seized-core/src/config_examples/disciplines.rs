//! The tutorial's generation chapters (ECT-022, ECT-025, ECT-029, ECT-030, ECC-015): the
//! feeder with a schematic, a control panel and a PLC program, all of them following its
//! inspection option.
//!
//! * `T_Schematic`: the page macro with its eight sockets, placed twice, and a fragment per
//!   sensor kind. Addresses, tags and texts are formulas over all sensors, so no gaps stay.
//! * `T_Panel`: the 3D chain from the layout space to the terminals, by plugs and sockets.
//! * `T_Program`: a program calling a function block per function unit, and the symbols.

use super::{ARCHITECTURE, Build, MECHATRONIC, class_name};
use crate::command::Change;
use crate::config_component as cc;
use crate::config_discipline as cd;
use crate::config_layout3d::{self as l3, Class3d};
use crate::config_model::{self as cm, AssemblyKind};
use crate::object::{Document, ObjectId};
use crate::value::Value;

pub const SCHEMATIC: &str = "T_Schematic";
pub const PANEL: &str = "T_Panel";
pub const PROGRAM: &str = "T_Program";
/// The PLC discipline's name.
pub const PROGRAM_DISCIPLINE: &str = "FeederProgram";

/// The basic project the schematic is made from, and the folder of its macros.
pub const TEMPLATE: &str = "ecad/template.sschb";
pub const MACROS: &str = "ecad";

/// The PLC discipline's resources: the program, the symbol list and a file per function
/// block.
pub const PROGRAM_TEXTS: [(&str, &str); 6] = [
    (
        "plc/program.scl",
        include_str!("../../content/tutorial/plc/program.scl"),
    ),
    (
        "plc/symbols.csv",
        include_str!("../../content/tutorial/plc/symbols.csv"),
    ),
    (
        "plc/axis.scl",
        include_str!("../../content/tutorial/plc/axis.scl"),
    ),
    (
        "plc/gripper.scl",
        include_str!("../../content/tutorial/plc/gripper.scl"),
    ),
    (
        "plc/separator.scl",
        include_str!("../../content/tutorial/plc/separator.scl"),
    ),
    (
        "plc/presence.scl",
        include_str!("../../content/tutorial/plc/presence.scl"),
    ),
];

/// The changes adding the three disciplines to the feeder of model `doc`.
pub fn disciplines(doc: &Document) -> Result<Vec<Change>, String> {
    let mut b = Build {
        doc: doc.clone(),
        changes: Vec::new(),
    };
    schematic(&mut b)?;
    panel(&mut b)?;
    program(&mut b)?;
    Ok(b.changes)
}

impl Build {
    fn library(&mut self, name: &str, system: &str) -> Result<ObjectId, String> {
        let (lib, cs) = cm::add_assembly(
            &self.doc,
            AssemblyKind::Library,
            name,
            &["Base".into(), system.into(), ARCHITECTURE.into()],
        )?;
        self.apply(cs);
        // The feeder's parts install its components.
        let mech = cm::assemblies(&self.doc, AssemblyKind::Library)
            .into_iter()
            .find(|l| cm::name(l) == MECHATRONIC)
            .ok_or_else(|| format!("The model has no library {MECHATRONIC}"))?;
        let mut imports = cm::imports(mech);
        imports.push(name.into());
        let c = cm::set_imports(&self.doc, mech.id, &imports)?;
        self.apply(vec![c]);
        Ok(lib)
    }

    /// The class `name` of the feeder's library.
    fn part(&self, name: &str) -> Result<ObjectId, String> {
        class_name(&self.doc, name)
            .and_then(|n| cc::class_named(&self.doc, &n).map(|c| c.id))
            .ok_or_else(|| format!("There is no class {name}"))
    }

    /// Installs `of` as `name` in the feeder's class `part`, with `values`.
    fn fit(
        &mut self,
        part: &str,
        name: &str,
        of: &str,
        disabler: &str,
        values: &[(&str, &str)],
    ) -> Result<(), String> {
        let part = self.part(part)?;
        let i = self.install(part, name, of, disabler)?;
        for (k, v) in values {
            self.value(i, k, v)?;
        }
        Ok(())
    }
}

const SENSORS: [(&str, &str); 3] = [
    ("PositionSensorInductive", "Sensor_Inductive"),
    ("PositionSensorOptical", "Sensor_Optical"),
    ("PressureSensor", "Sensor_Pressure"),
];

fn schematic(b: &mut Build) -> Result<(), String> {
    let lib = b.library(SCHEMATIC, "Schematic")?;
    let diagram = b.class(lib, "Schematic", cd::DIAGRAM)?;
    b.apply(vec![cd::set_resource(diagram, TEMPLATE)]);
    let sensors = format!("=mroot.rmos('{SCHEMATIC}.Sensor')");

    // ECT-025: what every sensor and every page computes, on abstract classes.
    let sensor = b.class(lib, "Sensor", cd::FRAGMENT)?;
    b.apply(vec![cc::set_abstract(sensor, true)]);
    for (n, ty, f) in [
        ("Sensors", "List", sensors.as_str()),
        ("Index", "Integer", "=$Sensors.indexOf(this)"),
        ("IP", "Plug", "='I' + $Index / 8 + '.' + $Index.mod(8)"),
        ("DT", "String", "='S' + ($Index + 1)"),
        (
            "Functiontext",
            "String",
            "=mc.absoluteName.substring(mroot.absoluteName.size + 1, mc.absoluteName.size - 1)\
             .replaceAll('[.]', ' ')",
        ),
    ] {
        b.typed_param(sensor, n, ty, f)?;
    }
    for (_, n) in SENSORS {
        let c = b.class(lib, n, &format!("{SCHEMATIC}.Sensor"))?;
        b.apply(vec![cd::set_resource(
            c,
            &format!("{MACROS}/PLC_Inputs/{n}.sschwm"),
        )]);
    }
    let page = b.class(lib, "SensorPage", cd::PAGE)?;
    b.apply(vec![cc::set_abstract(page, true)]);
    for (n, ty, f) in [
        ("Sensors", "List", sensors.clone()),
        (
            "PageNumber",
            "Integer",
            format!("=mroot.rmos('{SCHEMATIC}.SensorPage').indexOf(this) + 1"),
        ),
        ("PageDescription", "String", "=name".into()),
        ("Card", "String", "='A' + $PageNumber".into()),
    ] {
        b.typed_param(page, n, ty, &f)?;
    }
    let c = b.class(lib, "Page", &format!("{SCHEMATIC}.SensorPage"))?;
    b.apply(vec![cd::set_resource(
        c,
        &format!("{MACROS}/Page/Page.sschpm"),
    )]);
    for k in 0..8 {
        let input = format!("='I' + ($PageNumber - 1) + '.{k}'");
        b.typed_param(c, &format!("Input{}", k + 1), "Socket", &input)?;
        // The text of the sensor there; none on a free input.
        let text = format!(
            "=let at = ($PageNumber - 1) * 8 + {k} in \
             if at < $Sensors.size then $Sensors.at(at).$Functiontext else '' endif"
        );
        b.typed_param(c, &format!("Functiontext{}", k + 1), "String", &text)?;
    }

    // ECT-025: the schematic once, the page twice, a fragment in every sensor.
    b.fit(
        "Feeder",
        "Schematic",
        &format!("{SCHEMATIC}.Schematic"),
        "",
        &[],
    )?;
    let page = format!("{SCHEMATIC}.Page");
    b.fit("Feeder", "PLC_Sensors_1_8", &page, "", &[])?;
    let few = format!("=not (mroot.rmos('{SCHEMATIC}.Sensor').size > 8)");
    b.fit("Feeder", "PLC_Sensors_9_16", &page, &few, &[])?;
    for (part, n) in SENSORS {
        b.fit(part, "Symbol", &format!("{SCHEMATIC}.{n}"), "", &[])?;
    }
    Ok(())
}

/// A component of the panel: its class, what it is, the values of its parameters.
type Part = (
    &'static str,
    Class3d,
    &'static [(&'static str, &'static str, &'static str)],
);

/// The panel's classes in the order of their chain (ECT-029). Sizes are in mm; a rail is
/// named by its code and number, which is the socket its devices plug into.
const PARTS: [Part; 9] = [
    (
        "LayoutSpace",
        Class3d::LayoutSpace,
        &[("Socket", "Socket", "Enclosure")],
    ),
    (
        "Enclosure",
        Class3d::Enclosure,
        &[
            ("EPN", "PartNumber", "TUT.Enclosure"),
            ("Dimension", "Dimension", "=List{500, 550, 210}"),
            ("Plug", "Plug", "Enclosure"),
            ("Socket", "Socket", "EnclosureMounted"),
        ],
    ),
    (
        "MountingPanel",
        Class3d::MountingPanel,
        &[
            ("Id", "Id", ""),
            ("Plug", "Plug", "EnclosureMounted"),
            ("Socket", "Socket", "MP_Plane"),
        ],
    ),
    (
        "FrontPlane",
        Class3d::Plane,
        &[
            ("Id", "Id", "Front"),
            ("Plug", "Plug", "MP_Plane"),
            ("Socket", "Socket", "PlaneMounted"),
        ],
    ),
    (
        "WireDuct",
        Class3d::WireDuct,
        &[
            ("EPN", "PartNumber", ""),
            ("Coordinate", "Coordinate", ""),
            ("Dimension", "Dimension", ""),
            ("Width", "Real", "30.0"),
            ("Height", "Real", "40.0"),
            ("Plug", "Plug", "PlaneMounted"),
        ],
    ),
    (
        "MountingRail",
        Class3d::MountingRail,
        &[
            ("EPN", "PartNumber", "TUT.Rail"),
            ("Coordinate", "Coordinate", ""),
            ("Dimension", "Dimension", "=List{349}"),
            ("DT_Code", "String", "MR"),
            (
                "DT_Counter",
                "String",
                "='' + (mc.mos('T_Panel.MountingRail').indexOf(this) + 1)",
            ),
            ("Plug", "Plug", "PlaneMounted"),
            ("Socket", "Socket", "=$DT_Code + $DT_Counter"),
        ],
    ),
    // A device: numbered among those of its code.
    (
        "Device",
        Class3d::Device,
        &[
            ("EPN", "PartNumber", ""),
            ("Mate", "Mate", ""),
            ("DT_Code", "String", ""),
            (
                "DT_Counter",
                "String",
                "=let code = $DT_Code in '' + (mroot.rmos('T_Panel.Device')\
                 .select(d | d.$DT_Code = code).indexOf(this) + 1)",
            ),
            ("DeviceTag", "DeviceTag", "=$DT_Code + $DT_Counter"),
            ("Plug", "Plug", ""),
            (l3::POSITION, "String", ""),
            ("Width", "Real", ""),
            ("Height", "Real", "100.0"),
            ("Depth", "Real", "110.0"),
        ],
    ),
    (
        "Terminal",
        Class3d::Device,
        &[
            ("EPN", "PartNumber", "TUT.Terminal"),
            ("DeviceTag", "DeviceTag", "=name"),
            ("Plug", "Plug", "MR2"),
            (l3::POSITION, "String", "300"),
            ("Width", "Real", "5.2"),
            ("Height", "Real", "60.0"),
            ("Depth", "Real", "45.0"),
        ],
    ),
    (
        "EndBracket",
        Class3d::Device,
        &[
            ("EPN", "PartNumber", "TUT.EndBracket"),
            ("DeviceTag", "DeviceTag", "=name"),
            ("Mate", "Mate", ""),
            ("Plug", "Plug", "MR2"),
            (l3::POSITION, "String", "100"),
            ("Width", "Real", "6.0"),
            ("Height", "Real", "60.0"),
            ("Depth", "Real", "35.0"),
        ],
    ),
];

/// The devices with a tag of code and number: class, code, part number and width.
const DEVICES: [(&str, &str, &str, &str); 3] = [
    ("PowerSupply", "T", "TUT.PowerSupply", "40.0"),
    ("Plc", "Q", "TUT.PLC", "80.0"),
    ("InputCard", "T", "TUT.InputCard", "25.0"),
];

/// The parts the panel's classes name (ECT-030): number, width, height and depth in mm. What
/// is cut to length has its size across it and off its surface as height and depth.
const PANEL_PARTS: [(&str, f64, f64, f64); 9] = [
    ("TUT.Enclosure", 550.0, 500.0, 210.0),
    ("TUT.Duct30x40", 2000.0, 30.0, 40.0),
    ("TUT.Duct30x60", 2000.0, 30.0, 60.0),
    ("TUT.Rail", 2000.0, 35.0, 7.5),
    ("TUT.PowerSupply", 40.0, 100.0, 110.0),
    ("TUT.PLC", 80.0, 100.0, 110.0),
    ("TUT.InputCard", 25.0, 100.0, 110.0),
    ("TUT.Terminal", 5.2, 60.0, 45.0),
    ("TUT.EndBracket", 6.0, 60.0, 35.0),
];

/// The exchange package with the panel's parts, to import into a parts database.
pub fn parts_package() -> Result<crate::parts_exchange::Element, String> {
    let mut doc = Document::new();
    let root = crate::parts::new_database("Tutorial");
    let root_id = root.id;
    doc.insert(root);
    let mut ids = Vec::new();
    for (number, w, h, d) in PANEL_PARTS {
        let (id, new) = crate::parts::new_part(&doc, root_id, number, "")?;
        let size = [
            (crate::part_data::WIDTH_KEY, w),
            (crate::part_data::HEIGHT_KEY, h),
            (crate::devices3d::PART_DEPTH_KEY, d),
        ];
        let mut cs = vec![new];
        cs.extend(size.map(|(k, x)| Change::set(id, k, Value::Dec(x))));
        crate::command::apply_raw(&mut doc, cs);
        ids.push(id);
    }
    let unit = crate::parts_exchange::LengthUnit::default();
    Ok(crate::parts_exchange::export(&doc, &ids, false, unit))
}

fn panel(b: &mut Build) -> Result<(), String> {
    let lib = b.library(PANEL, l3::LIBRARY)?;
    for (n, kind, params) in PARTS {
        let c = b.class(lib, n, &kind.system_type())?;
        for (k, ty, f) in params {
            b.typed_param(c, k, ty, f)?;
        }
        // ECT-029: what may go into it by hand; the layout space starts the chain.
        let holds: &[&str] = match n {
            "LayoutSpace" => &["Enclosure"],
            "Enclosure" => &["MountingPanel"],
            "MountingPanel" => &["FrontPlane"],
            "FrontPlane" => &[
                "WireDuct",
                "MountingRail",
                "Device",
                "Terminal",
                "EndBracket",
            ],
            _ => &[],
        };
        let holds: Vec<String> = holds.iter().map(|x| (*x).to_string()).collect();
        b.apply(cc::set_levels(c, &holds, n == "LayoutSpace"));
        if n == "Device" {
            b.apply(vec![cc::set_abstract(c, true)]);
        }
    }
    for (n, code, part, width) in DEVICES {
        let c = b.class(lib, n, &format!("{PANEL}.Device"))?;
        for (k, ty, f) in [
            ("DT_Code", "String", code),
            ("EPN", "PartNumber", part),
            ("Width", "Real", width),
        ] {
            b.typed_param(c, k, ty, f)?;
        }
    }

    // The levels of the feeder that carry parts of the panel (ECT-011).
    for (level, parts) in [
        (
            "Station",
            &[
                "LayoutSpace",
                "Enclosure",
                "MountingPanel",
                "FrontPlane",
                "WireDuct",
                "MountingRail",
                "Device",
                "Terminal",
                "EndBracket",
            ][..],
        ),
        ("FunctionUnit", &["Device"][..]),
        ("Sensor", &["Terminal"][..]),
    ] {
        let name = format!("{ARCHITECTURE}.LevelComponents.{level}");
        let c = cc::class_named(&b.doc, &name).ok_or_else(|| format!("There is no {name}"))?;
        let mut holds: Vec<String> = c
            .text(cc::PERMITTED_KEY)
            .lines()
            .map(str::to_string)
            .collect();
        holds.extend(parts.iter().map(|x| (*x).to_string()));
        let changes = cc::set_levels(c.id, &holds, level == "Station");
        b.apply(changes);
    }

    // ECT-030: the cabinet in the feeder, with the coordinates of the mounting panel's
    // lower left corner.
    let of = |n: &str| format!("{PANEL}.{n}");
    for n in ["LayoutSpace", "Enclosure", "MountingPanel", "FrontPlane"] {
        b.fit("Feeder", n, &of(n), "", &[])?;
    }
    for (n, at, size, height) in [
        ("Duct_Left", "=List{60, 25}", "=List{410, 90}", "60.0"),
        ("Duct_Right", "=List{449, 25}", "=List{410, 90}", "60.0"),
        ("Duct_Top", "=List{60, 405}", "=List{359}", "40.0"),
        ("Duct_Middle", "=List{60, 195}", "=List{359}", "40.0"),
        ("Duct_Bottom", "=List{60, 25}", "=List{359}", "40.0"),
    ] {
        let part = format!("TUT.Duct30x{}", height.trim_end_matches(".0"));
        b.fit(
            "Feeder",
            n,
            &of("WireDuct"),
            "",
            &[
                ("EPN", &part),
                ("Coordinate", at),
                ("Dimension", size),
                ("Height", height),
            ],
        )?;
    }
    for (n, at) in [
        ("Rail_1_Top", "=List{65, 302.5}"),
        ("Rail_2_Bottom", "=List{65, 112.5}"),
    ] {
        b.fit("Feeder", n, &of("MountingRail"), "", &[("Coordinate", at)])?;
    }
    // The first device of a rail keeps 20 mm from its start, a card 2 mm from the one before.
    let first = "=List{'M4', 'Start', 20}";
    let device = |b: &mut Build, part: &str, n: &str, class: &str, off: &str, mate: &str, pos| {
        let mut v = vec![("Plug", "MR1"), (l3::POSITION, pos)];
        if !mate.is_empty() {
            v.push(("Mate", mate));
        }
        b.fit(part, n, &format!("{PANEL}.{class}"), off, &v)
    };
    device(b, "Feeder", "PowerSupply", "PowerSupply", "", first, "100")?;
    device(b, "Feeder", "Plc", "Plc", "", "", "200")?;
    let next = "=List{'M4', 'M2', 2}";
    let few = format!("=not (mc.rmos('{ARCHITECTURE}.LevelComponents.Sensor').size > 2)");
    for (part, n, off) in [
        ("Axis", "InputCard_1", ""),
        ("Axis", "InputCard_2", few.as_str()),
        ("Gripper", "InputCard", ""),
        ("OrientationInspector", "InputCard", ""),
        ("Separator", "InputCard", ""),
        ("Stack", "InputCard", ""),
    ] {
        device(b, part, n, "InputCard", off, next, "300")?;
    }
    // On the lower rail the supply terminals lie between two end brackets, the sensors'
    // between two more, a PLC's width further on.
    let gap = "=List{'M4', 'M2', mroot.mos('T_Panel.Device')\
               .select(d | d.$EPN = 'TUT.PLC').first().$Width}";
    for (n, pos, mate) in [
        ("EndBracket_1", "100", first),
        ("EndBracket_2", "200", ""),
        ("EndBracket_3", "250", gap),
        ("EndBracket_4", "400", ""),
    ] {
        let mut v = vec![(l3::POSITION, pos)];
        if !mate.is_empty() {
            v.push(("Mate", mate));
        }
        b.fit("Feeder", n, &of("EndBracket"), "", &v)?;
    }
    for n in ["L1", "N", "PE"] {
        let v = [(l3::POSITION, "150")];
        b.fit("Feeder", &format!("Terminal_{n}"), &of("Terminal"), "", &v)?;
    }
    // ECT-030: three wires for a position sensor, two for the pressure switch.
    let (plus, minus, input) = (("X1_L", "X1L+"), ("X1_M", "X1M1"), ("X1_Input", "Input"));
    for (part, terminals) in [
        ("PositionSensorInductive", &[plus, minus, input][..]),
        ("PositionSensorOptical", &[plus, minus, input][..]),
        ("PressureSensor", &[plus, input][..]),
    ] {
        for (n, tag) in terminals {
            b.fit(part, n, &of("Terminal"), "", &[("DeviceTag", tag)])?;
        }
    }
    Ok(())
}

/// The function blocks of the program: class, resource and what it does.
const BLOCKS: [(&str, &str, &str); 4] = [
    (
        "AxisControl",
        "plc/axis.scl",
        "Moves the axis to its positions",
    ),
    (
        "GripperControl",
        "plc/gripper.scl",
        "Picks up and releases the workpiece",
    ),
    (
        "SeparatorControl",
        "plc/separator.scl",
        "Pushes out the next workpiece",
    ),
    (
        "PresenceControl",
        "plc/presence.scl",
        "Waits for a workpiece",
    ),
];

fn program(b: &mut Build) -> Result<(), String> {
    use crate::config_text_discipline as td;
    let lib = b.library(PROGRAM, crate::config_plc::LIBRARY)?;
    let cs = td::create(&b.doc, lib, PROGRAM_DISCIPLINE, true)?;
    b.apply(cs);
    let parser = td::discipline(&b.doc, PROGRAM_DISCIPLINE)
        .ok_or("The PLC discipline is missing")?
        .parser;
    let top = format!("{PROGRAM}.{PROGRAM_DISCIPLINE}Component");
    let files = [
        ("Program", "plc/program.scl", ""),
        ("Symbols", "plc/symbols.csv", ""),
    ];
    for (n, file, comment) in files.into_iter().chain(BLOCKS) {
        let c = b.class(lib, n, &top)?;
        let block = !comment.is_empty();
        let holds: Vec<String> = match n {
            "Program" => BLOCKS.iter().map(|x| x.0.to_string()).collect(),
            _ => Vec::new(),
        };
        b.apply(cc::set_levels(c, &holds, !block));
        let output = if block {
            td::Output::Fragment
        } else {
            td::Output::Template
        };
        b.apply(vec![
            cc::set_abstract(c, false),
            td::set_output(c, output),
            cd::set_resource(c, file),
            Change::set(c, cm::COMMENT_KEY, Value::Text(comment.into())),
        ]);
        let text = PROGRAM_TEXTS
            .iter()
            .find(|(f, _)| *f == file)
            .map_or("", |(_, t)| t);
        let cs = crate::config_resource::parameters_from_text(
            &b.doc,
            c,
            text,
            &parser,
            true,
            &Default::default(),
        )?;
        b.apply(cs);
    }

    // ECC-015: a call for every function unit that is there, its inputs the symbols of the
    // sensors the schematic draws.
    let of = |n: &str| format!("{PROGRAM}.{n}");
    for n in ["Program", "Symbols"] {
        b.fit("Feeder", n, &of(n), "", &[])?;
    }
    let symbol =
        |unit: &str, sensor: &str| format!("=mc.mo('{unit}').mo('{sensor}').mo('Symbol').$DT");
    for (unit, n) in [("X_Axis", "X_Axis_Control"), ("Y_Axis", "Y_Axis_Control")] {
        let positions =
            format!("=mc.mo('{unit}').mos('{ARCHITECTURE}.LevelComponents.Sensor').size");
        b.fit(
            "Move",
            n,
            &of("AxisControl"),
            "",
            &[
                ("Home", &symbol(unit, "Position_1")),
                ("Positions", &positions),
            ],
        )?;
    }
    b.fit(
        "Move",
        "Gripper_Control",
        &of("GripperControl"),
        "",
        &[("Vacuum", &symbol("Gripper", "PressureSensor"))],
    )?;
    b.fit(
        "Insert",
        "Separator_Control",
        &of("SeparatorControl"),
        "",
        &[
            ("Retracted", &symbol("Separator", "Position_1")),
            ("Extended", &symbol("Separator", "Position_2")),
        ],
    )?;
    for (group, unit) in [("Insert", "Stack"), ("Inspect", "OrientationInspector")] {
        b.fit(
            group,
            &format!("{unit}_Control"),
            &of("PresenceControl"),
            "",
            &[("Present", &symbol(unit, "PositionSensor"))],
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::apply_raw;
    use crate::config_component::Datum;
    use crate::config_examples::{INSPECT_OPTION, feeder};
    use crate::config_text_discipline as td;

    struct Plant {
        doc: Document,
        root: ObjectId,
        feeder: ObjectId,
    }

    fn plant(inspect: bool) -> Plant {
        let mut doc = Document::new();
        doc.insert(cm::new_model());
        for step in [feeder, disciplines] {
            let cs = step(&doc).unwrap();
            apply_raw(&mut doc, cs);
        }
        let (p, cs) = cm::add_assembly(
            &doc,
            AssemblyKind::Project,
            "Plant",
            &[ARCHITECTURE.into(), MECHATRONIC.into()],
        )
        .unwrap();
        apply_raw(&mut doc, cs);
        let root = cm::mechatronic_root_of(&doc, p).unwrap();
        let of = class_name(&doc, "Feeder").unwrap();
        let (feeder, cs) = cc::instantiate(&doc, root, &of, "Feeder1", None).unwrap();
        apply_raw(&mut doc, cs);
        let c = cc::set_value(&doc, feeder, INSPECT_OPTION, &Datum::Bool(inspect)).unwrap();
        apply_raw(&mut doc, vec![c]);
        Plant { doc, root, feeder }
    }

    fn value<'a>(v: &'a [(String, String)], name: &str) -> &'a str {
        v.iter()
            .find(|(n, _)| n == name)
            .map_or_else(|| panic!("no {name} in {v:?}"), |(_, v)| v)
    }

    #[test]
    fn the_sensors_fill_the_pages_without_gaps() {
        // ECT-025 AC: with the inspection two pages of 8 and 2 sensors, without it one page
        // of 7 and no gap.
        for (inspect, wanted) in [(true, &[8, 2][..]), (false, &[7][..])] {
            let p = plant(inspect);
            let plan = cd::plan(
                &p.doc,
                p.root,
                &cd::Rules {
                    null: "null".into(),
                    ..cd::Rules::default()
                },
            );
            assert!(plan.messages.is_empty(), "{:?}", plan.messages);
            assert_eq!(plan.pages.len(), wanted.len());
            for (k, (page, n)) in plan.pages.iter().zip(wanted).enumerate() {
                let taken: Vec<usize> = page.sockets.iter().map(|s| s.fragments.len()).collect();
                let full: Vec<usize> = (0..8).map(|i| usize::from(i < *n)).collect();
                assert_eq!(taken, full, "page {k}");
                assert_eq!(value(&page.placed.values, "Card"), format!("A{}", k + 1));
                for (i, s) in page.sockets.iter().enumerate() {
                    assert_eq!(s.value, format!("I{k}.{i}"));
                    let text = value(&page.placed.values, &format!("Functiontext{}", i + 1));
                    match s.fragments.first() {
                        Some(f) => {
                            let v = &f.placed.values;
                            assert_eq!(value(v, "DT"), format!("S{}", 8 * k + i + 1));
                            assert_eq!(value(v, "Functiontext"), text);
                            assert!(!text.is_empty() && !text.contains('.'), "{text}");
                        }
                        None => assert_eq!(text, ""),
                    }
                }
            }
        }
    }

    #[test]
    fn the_panel_holds_the_counted_devices_in_both_states() {
        // ECT-030 AC. With the inspection its nine position sensors and one pressure switch
        // have 9 * 3 + 2 terminals.
        for (inspect, cards, terminals) in [(true, 7, 29), (false, 5, 20)] {
            let p = plant(inspect);
            let s = l3::structure(&p.doc, p.root);
            assert!(s.messages.is_empty(), "{:?}", s.messages);
            let named = |n: &str| {
                p.doc
                    .children(p.feeder)
                    .find(|o| cm::name(o) == n)
                    .unwrap()
                    .id
            };
            let on = |rail: &str| -> Vec<(String, String)> {
                s.children(named(rail))
                    .iter()
                    .map(|c| {
                        let class = p.doc.get(*c).unwrap().text(cc::OF_KEY);
                        let class = class.rsplit('.').next().unwrap().to_string();
                        match cc::value(&p.doc, *c, "DeviceTag").unwrap() {
                            Datum::Str(t) => (class, t),
                            d => panic!("{d:?}"),
                        }
                    })
                    .collect()
            };
            let top = on("Rail_1_Top");
            let classes: Vec<&str> = top[..2].iter().map(|(c, _)| c.as_str()).collect();
            assert_eq!(classes, ["PowerSupply", "Plc"]);
            assert!(top[0].1.starts_with('T') && top[1].1 == "Q1", "{top:?}");
            assert!(top[2..].iter().all(|(c, _)| c == "InputCard"));
            assert_eq!(top.len() - 2, cards);
            let tags: std::collections::BTreeSet<&String> = top.iter().map(|x| &x.1).collect();
            assert_eq!(tags.len(), top.len(), "every device its own tag: {top:?}");
            let bottom: Vec<String> = on("Rail_2_Bottom").into_iter().map(|x| x.0).collect();
            let run = |c: &str, n: usize| vec![c.to_string(); n];
            let wanted = [
                run("EndBracket", 1),
                run("Terminal", 3),
                run("EndBracket", 2),
                run("Terminal", terminals),
                run("EndBracket", 1),
            ]
            .concat();
            assert_eq!(bottom, wanted);
        }
    }

    #[test]
    fn the_program_calls_a_block_for_every_unit_there() {
        // ECC-015 AC, ECF-044: a call and instance data per enabled function block, and the
        // symbols with the schematic's addresses.
        for (inspect, units, sensors) in [(true, 6, 10), (false, 5, 7)] {
            let p = plant(inspect);
            let d = td::discipline(&p.doc, PROGRAM_DISCIPLINE).unwrap();
            let s = td::structure(&p.doc, p.root, &d);
            let mut ctx = crate::config_formula::Context::new(&p.doc).in_structure(&s);
            let g = td::generate(&mut ctx, &s, &d, "", &mut |_, path: &str| {
                PROGRAM_TEXTS
                    .iter()
                    .find(|(f, _)| *f == path)
                    .map(|(_, t)| t.as_bytes().to_vec())
                    .ok_or_else(|| format!("no {path}"))
            });
            assert!(g.messages.is_empty(), "{:?}", g.messages);
            let file = |n: &str| {
                let f = g.files.iter().find(|f| f.path.ends_with(n));
                f.unwrap_or_else(|| panic!("no {n}: {:?}", g.files))
                    .text()
                    .into_owned()
            };
            let (program, symbols) = (file("Program.scl"), file("Symbols.csv"));
            assert_eq!(program.matches("CALL ").count(), units, "{program}");
            assert_eq!(program.matches("_Control : \"").count(), units, "{program}");
            assert_eq!(
                program.contains("OrientationInspector_Control"),
                inspect,
                "{program}"
            );
            let lines: Vec<&str> = symbols.lines().skip(1).filter(|l| !l.is_empty()).collect();
            assert_eq!(lines.len(), sensors, "{symbols}");
            assert!(lines[0].starts_with("S1;I0.0;BOOL;"), "{symbols}");
        }
    }
}
