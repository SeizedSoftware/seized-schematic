use std::collections::{BTreeMap, BTreeSet};

use super::*;
use seized_core::object::ObjectId;
use seized_core::plc::{Safety, Subdevice};
use seized_core::plc_exchange::{
    Accessory, Area, Device, Extras, FreeAddress, Identification, Model, Network, Options, Point,
    Port, TerminalStrip, Version,
};

const NOW: i64 = 1_798_000_000;

fn guid(n: u32) -> String {
    format!("00000000-0000-4000-8000-{n:012}")
}

fn port(n: u32, bus: BusSystem, interface: &str, plug: &str, network: &str) -> Port {
    Port {
        function: ObjectId::new(),
        guid: guid(n),
        bus,
        interface: interface.into(),
        plug: plug.into(),
        physical_network: network.into(),
        ..Port::default()
    }
}

fn point(n: u32, kind: Kind, number: u32, address: &str, symbolic: &str) -> Point {
    Point {
        function: ObjectId::new(),
        guid: guid(n),
        kind,
        plug: "X1".into(),
        designation: number.to_string(),
        channel: number.to_string(),
        number,
        address: address.into(),
        symbolic: symbolic.into(),
        udt_name: String::new(),
        udt_type: String::new(),
        data_type: "BOOL".into(),
        texts: BTreeMap::from([
            ("de_DE".into(), "Pumpe <1>".into()),
            ("en_US".into(), "Pump \"1\" & 2".into()),
        ]),
        subdevice: 0,
    }
}

/// Two stations: a CPU carrying rack R1 with a card, a head station with a card of
/// subdevices; a second CPU; a motor with a bus port and no station; every kind of network.
fn model() -> Model {
    let order = |d: &str| {
        Some(Identification::TypeDesignation {
            designation: d.into(),
            object_description: "CPU 1512".into(),
        })
    };
    let cpu1 = Some("P.S1.C1".to_string());
    let mut cpu = Device {
        card: ObjectId::new(),
        guid: guid(1),
        dt: "=GA1+S1-K1".into(),
        blocks: vec![
            (Block::FunctionDesignation, "GA1".into()),
            (Block::LocationDesignation, "S1".into()),
            (Block::Device, "K1".into()),
        ],
        name: "PLC_1".into(),
        station: "S1".into(),
        cpu: cpu1.clone(),
        is_cpu: true,
        manufacturer: "ACME".into(),
        rack: "R1".into(),
        identification: order("6ES7 512/V2"),
        ports: vec![
            Port {
                logical_network: "IO1".into(),
                master: true,
                bus_id: "192.168.0.1".into(),
                ..port(10, BusSystem::Profinet, "X1", "P1", "PN")
            },
            port(11, BusSystem::Profinet, "X1", "P2", "PN"),
            Port {
                other_bus: "XYZ-Net".into(),
                ..port(12, BusSystem::Other, "", "X9", "XN")
            },
        ],
        ..Device::default()
    };
    cpu.extras.station_template = "STPL".into();
    let mut card = Device {
        card: ObjectId::new(),
        guid: guid(2),
        dt: "-A1".into(),
        blocks: vec![(Block::Device, "A1".into())],
        name: "DI 16".into(),
        station: "S1".into(),
        cpu: cpu1.clone(),
        on_rack: "R1".into(),
        position: "02".into(),
        inputs: Area {
            start: "0".into(),
            length: "16".into(),
        },
        outputs: Area {
            start: "4".into(),
            length: String::new(),
        },
        safety: Safety {
            source: "1".into(),
            target: "70".into(),
            lower: "1".into(),
            upper: "99".into(),
        },
        identification: order("6ES7 131"),
        texts: BTreeMap::from([
            ("de_DE".into(), "Pumpe".into()),
            ("en_US".into(), "Pump".into()),
        ]),
        accessories: vec![Accessory {
            reference: ObjectId::new(),
            guid: guid(3),
            part: "ACC".into(),
            type_designation: "6ES7-ACC".into(),
        }],
        points: vec![
            point(20, Kind::DigitalInput, 0, "I0.0", "Start"),
            // Two channels of one symbolic address.
            point(21, Kind::DigitalInput, 1, "I0.1", "Wide"),
            point(22, Kind::DigitalInput, 2, "I0.2", "Wide"),
            Point {
                udt_name: "Motor".into(),
                udt_type: "MotorType".into(),
                ..point(23, Kind::DigitalOutput, 0, "Q4.0", "On")
            },
            point(24, Kind::AnalogInput, 0, "IW64", ""),
        ],
        extras: Extras {
            drives: vec!["3".into(), "4".into()],
            drive_type: "Converter".into(),
            template: "TPL".into(),
            configuration_values: vec![("Pressure".into(), "4 bar".into())],
            ..Extras::default()
        },
        ..Device::default()
    };
    card.points[2].texts = BTreeMap::new();
    let mut head = Device {
        card: ObjectId::new(),
        guid: guid(4),
        dt: "-A2".into(),
        blocks: vec![(Block::Device, "A2".into())],
        name: "IM".into(),
        station: "S2".into(),
        cpu: cpu1.clone(),
        head_station: true,
        rack: "R2".into(),
        identification: Some(Identification::DescriptionFile {
            file: "GSDML-X.XML".into(),
            object_description: String::new(),
            index: "DAP/DAP 1".into(),
        }),
        ports: vec![Port {
            logical_network: "IO1".into(),
            subdevice: 1,
            ..port(13, BusSystem::Profinet, "X1", "P1", "PN")
        }],
        points: vec![Point {
            subdevice: 1,
            ..point(25, Kind::DigitalInput, 0, "I10.0", "Door")
        }],
        ..Device::default()
    };
    head.extras.subdevices = vec![
        Subdevice {
            index: 1,
            name: "SD1".into(),
            position: "1".into(),
            start_inputs: "10".into(),
            length_inputs: "8".into(),
            ..Subdevice::default()
        },
        Subdevice {
            index: 3,
            name: "SD3".into(),
            position: "3".into(),
            index_in_file: "M/1".into(),
            type_designation: "SUB".into(),
            safety: Safety {
                target: "5".into(),
                ..Safety::default()
            },
            ..Subdevice::default()
        },
    ];
    let cpu2 = Device {
        card: ObjectId::new(),
        guid: guid(5),
        dt: "-K2".into(),
        blocks: vec![(Block::Device, "K2".into())],
        name: "PLC_2".into(),
        station: "S3".into(),
        cpu: Some("P.S3.C2".into()),
        is_cpu: true,
        rack: "R3".into(),
        identification: order("6ES7 513"),
        ports: vec![port(14, BusSystem::Profibus, "", "X2", "DP")],
        ..Device::default()
    };
    let motor = Device {
        card: ObjectId::new(),
        guid: guid(6),
        dt: "-M1".into(),
        blocks: vec![(Block::Device, "M1".into())],
        name: "Motor".into(),
        ports: vec![
            port(15, BusSystem::DriveCliq, "", "X200", ""),
            port(16, BusSystem::DriveCliq, "", "X201", ""),
        ],
        ..Device::default()
    };
    let link = |a: &Port, b: &Port| {
        let (a, b) = (a.function, b.function);
        (a.min(b), a.max(b))
    };
    let mut links = vec![
        link(&cpu.ports[1], &head.ports[0]),
        link(&motor.ports[0], &motor.ports[1]),
    ];
    links.sort_unstable();
    let network = |name: &str, ports: &[&Port], logical: &[&str]| Network {
        name: name.into(),
        ports: ports.iter().map(|p| p.function).collect(),
        logical: logical.iter().map(|l| l.to_string()).collect(),
    };
    Model {
        project: "P".into(),
        networks: vec![
            network("DP", &[&cpu2.ports[0]], &[]),
            network(
                "PN",
                &[&cpu.ports[0], &cpu.ports[1], &head.ports[0]],
                &["IO1"],
            ),
            network("XN", &[&cpu.ports[2]], &[]),
        ],
        links,
        strips: vec![TerminalStrip {
            dt: "-X1".into(),
            terminals: vec!["1".into(), "2".into()],
        }],
        free: vec![FreeAddress {
            entry: ObjectId::new(),
            guid: guid(7),
            cpu: "P.S1.C1".into(),
            address: "M1.0".into(),
            symbolic: "Lamp".into(),
            data_type: "BOOL".into(),
            texts: BTreeMap::from([("en_US".into(), "Lamp test".into())]),
        }],
        devices: vec![cpu, card, head, cpu2, motor],
    }
}

fn all() -> Options {
    Options {
        port_interconnection: true,
        accessories: true,
        configuration_values: true,
        drives: true,
    }
}

fn written(v: Version, o: Options) -> String {
    write(&model(), &[], v, o, "en_US", &[], NOW)
}

/// Two models with the same content: object ids, order and what a file never holds aside.
fn same(a: &Model, b: &Model) {
    let nil = ObjectId::parse("00000000-0000-0000-0000-000000000000").unwrap();
    let ports = |m: &Model| -> BTreeMap<ObjectId, String> {
        m.devices
            .iter()
            .flat_map(|d| &d.ports)
            .map(|p| (p.function, p.guid.clone()))
            .collect()
    };
    let (pa, pb) = (ports(a), ports(b));
    let key = |d: &Device| d.guid.clone();
    let devices = |m: &Model| -> BTreeMap<String, Device> {
        m.devices
            .iter()
            .map(|d| {
                let mut d = d.clone();
                d.card = nil;
                d.blocks.clear();
                d.ports.iter_mut().for_each(|p| p.function = nil);
                d.ports.sort_by(|a, b| a.guid.cmp(&b.guid));
                d.points.iter_mut().for_each(|p| p.function = nil);
                d.points.sort_by(|a, b| a.guid.cmp(&b.guid));
                d.accessories.iter_mut().for_each(|x| x.reference = nil);
                (key(&d), d)
            })
            .collect()
    };
    let (da, db) = (devices(a), devices(b));
    assert_eq!(da.keys().collect::<Vec<_>>(), db.keys().collect::<Vec<_>>());
    for (k, d) in &da {
        assert_eq!(d, &db[k]);
    }
    let networks = |m: &Model, p: &BTreeMap<ObjectId, String>| -> Vec<_> {
        m.networks
            .iter()
            .map(|n| {
                let ports: BTreeSet<String> = n.ports.iter().map(|f| p[f].clone()).collect();
                (n.name.clone(), ports, n.logical.clone())
            })
            .collect()
    };
    assert_eq!(networks(a, &pa), networks(b, &pb));
    let links = |m: &Model, p: &BTreeMap<ObjectId, String>| -> BTreeSet<BTreeSet<String>> {
        m.links
            .iter()
            .map(|(x, y)| BTreeSet::from([p[x].clone(), p[y].clone()]))
            .collect()
    };
    assert_eq!(links(a, &pa), links(b, &pb));
    assert_eq!(a.strips, b.strips);
    let free = |m: &Model| -> Vec<FreeAddress> {
        m.free
            .iter()
            .map(|f| FreeAddress {
                entry: nil,
                ..f.clone()
            })
            .collect()
    };
    assert_eq!(free(a), free(b));
}

#[test]
fn a_file_reads_back_as_the_model_it_was_written_from() {
    let m = model();
    let text = written(Version::V1_4, all());
    assert_eq!(header(&text), Some(("1.4".into(), "en_US".into())));
    same(&m, &read(&text, "en_US").unwrap());
    assert!(read("not xml", "en_US").is_err());
    assert!(read("<a/>", "en_US").is_err());
    // PLC-044: two exports are the same file, GUIDs and all.
    assert_eq!(
        write(&m, &[], Version::V1_4, all(), "en_US", &[], NOW),
        write(&m, &[], Version::V1_4, all(), "en_US", &[], NOW)
    );
}

#[test]
fn versions_and_options_decide_what_the_file_holds() {
    let back = |v, o| read(&written(v, o), "en_US").unwrap();
    let card = |m: &Model| m.devices.iter().find(|d| d.dt == "-A1").unwrap().clone();
    // PLC-049 AC: with export drives off no drive entries appear; PLC-047 likewise.
    let off = written(Version::V1_4, Options::default());
    assert!(!off.contains("Drive1") && !off.contains("Pressure") && !off.contains("\"TPL"));
    // Version 1.0 has none of them even when chosen, nor manufacturer and safety addresses.
    let v10 = written(Version::V1_0, all());
    for absent in [
        "Drive1",
        "Pressure",
        "ACME",
        ">70<",
        "ModuleAssignment\" ID",
    ] {
        assert!(!v10.contains(absent), "{absent}");
    }
    assert!(written(Version::V1_1, all()).contains("ACME"));
    // Before 1.3 a structured symbolic address is one tag under its full name, and reads back.
    assert!(!v10.contains("ComplexTag\"/><") && v10.contains("Name=\"Motor.On\""));
    let on = card(&back(Version::V1_0, all())).points[3].clone();
    assert_eq!(
        (on.udt_name.as_str(), on.symbolic.as_str()),
        ("Motor", "On")
    );
    // PLC-046: without port-specific interconnection and accessories, neither is written.
    let none = Options {
        port_interconnection: false,
        accessories: false,
        ..Options::default()
    };
    let m = back(Version::V1_4, none);
    assert!(m.links.is_empty() && card(&m).accessories.is_empty());
    assert_eq!(m.networks.len(), 3, "the networks stay");
    // One station's file: its devices only, the tags with the card whose CPU it lacks.
    let one = write(&model(), &[], Version::V1_0, none, "en_US", &["S2"], NOW);
    let one = read(&one, "en_US").unwrap();
    assert_eq!(one.devices.len(), 1);
    assert_eq!(one.devices[0].points[0].symbolic, "Door");
}

#[test]
fn every_class_and_attribute_the_file_uses_is_declared_in_it() {
    let text = written(Version::V1_4, all());
    let doc = roxmltree::Document::parse(&text).unwrap();
    // Every class by path with its attributes, a class's own and its base's.
    let mut classes: BTreeMap<String, (Option<String>, BTreeSet<String>)> = BTreeMap::new();
    for c in doc
        .descendants()
        .filter(|n| n.has_tag_name("RoleClass") || n.has_tag_name("InterfaceClass"))
    {
        let mut path: Vec<&str> = c
            .ancestors()
            .take_while(|a| a.tag_name().name() != "CAEXFile")
            .filter_map(|a| a.attribute("Name"))
            .collect();
        path.reverse();
        let base = c.attribute("RefBaseClassPath").map(|b| {
            if b.contains('/') {
                b.to_string()
            } else {
                // A bare name is the class it lies in.
                assert_eq!(path[path.len() - 2], b);
                path[..path.len() - 1].join("/")
            }
        });
        let attributes = c
            .children()
            .filter(|a| a.has_tag_name("Attribute"))
            .filter_map(|a| a.attribute("Name"))
            .map(str::to_string)
            .collect();
        classes.insert(path.join("/"), (base, attributes));
    }
    let declared = |path: &str| {
        let mut out = BTreeSet::from([OWN.to_string()]);
        let mut at = Some(path.to_string());
        while let Some(p) = at {
            let (base, attributes) = classes.get(&p).unwrap_or_else(|| panic!("no class {p}"));
            out.extend(attributes.iter().cloned());
            at = base.clone();
        }
        out
    };
    for path in classes.keys() {
        declared(path);
    }
    let mut ids = BTreeSet::new();
    let mut ends = BTreeSet::new();
    let mut elements = 0;
    for e in doc
        .descendants()
        .filter(|n| n.has_tag_name("InternalElement") || n.has_tag_name("ExternalInterface"))
    {
        elements += 1;
        assert!(ids.insert(e.attribute("ID").unwrap()), "{e:?}: twice");
        let mut known = BTreeSet::new();
        for r in e
            .children()
            .filter(|c| c.has_tag_name("SupportedRoleClass"))
        {
            known.extend(declared(r.attribute("RefRoleClassPath").unwrap()));
        }
        if let Some(c) = e.attribute("RefBaseClassPath") {
            known.extend(declared(c));
            let parent = e.parent_element().unwrap().attribute("ID").unwrap();
            ends.insert(format!("{parent}:{}", e.attribute("Name").unwrap()));
        }
        for a in e.children().filter(|c| c.has_tag_name("Attribute")) {
            let name = a.attribute("Name").unwrap();
            assert!(known.contains(name), "{name} of {e:?}");
        }
    }
    assert!(elements > 40);
    let links: Vec<_> = doc
        .descendants()
        .filter(|n| n.has_tag_name("InternalLink"))
        .collect();
    assert!(links.len() > 10);
    for l in links {
        for side in ["RefPartnerSideA", "RefPartnerSideB"] {
            let end = l.attribute(side).unwrap();
            assert!(ends.contains(end), "{end}");
        }
    }
}

#[test]
fn a_file_of_another_tool_reads_without_our_attribute() {
    // SYS-013: the recommendation alone, in CAEX 3.0 with links by interface id: a rack that
    // is no product, a CPU with a built-in submodule, a card, their tags and a subnet.
    let role = |r: &str| format!("<SupportedRoleClass RefRoleClassPath=\"{ROLE_LIB}/{r}\"/>");
    let a = |n: &str, v: &str| format!("<Attribute Name=\"{n}\"><Value>{v}</Value></Attribute>");
    let i = |n: &str, id: &str, c: &str, a: &str| {
        format!(
            "<ExternalInterface Name=\"{n}\" ID=\"{id}\" RefBaseClassPath=\"{INTERFACE_LIB}/{c}\">{a}</ExternalInterface>"
        )
    };
    let channel = |id: &str, number: &str| {
        let a = [
            a("Type", "Digital"),
            a("IoType", "Input"),
            a("Number", number),
        ]
        .concat();
        i(&format!("Channel_{number}"), id, "Channel", &a)
    };
    let tag = |n: &str, id: &str, address: &str| {
        let a = [
            a("DataType", "Bool"),
            a("IoType", "Input"),
            a("LogicalAddress", address),
        ]
        .concat();
        i(n, id, "Tag", &a)
    };
    let e = |n: &str, id: &str, content: &str, r: &str| {
        format!(
            "<InternalElement Name=\"{n}\" ID=\"{id}\">{content}{}</InternalElement>",
            role(r)
        )
    };
    let table = e(
        "Default tag table",
        "t",
        &[
            tag("Start", "t1", "0.0"),
            tag("Inner", "t2", "136.0"),
            tag("Spare", "t3", "9.1"),
        ]
        .concat(),
        "TagTable",
    );
    let submodule = e(
        "DI 14",
        "sub",
        &[
            a("BuiltIn", "true"),
            a("PositionNumber", "1"),
            channel("c2", "0"),
        ]
        .concat(),
        "DeviceItem",
    );
    let node = e(
        "Node",
        "n",
        &[
            a("Type", "Ethernet"),
            a("NetworkAddress", "192.168.0.1"),
            i("End", "ne", "../LogicalEndPoint", ""),
        ]
        .concat(),
        "Node",
    );
    let port = e("P1", "p", &a("Label", "P1"), "CommunicationPort");
    let interface = e(
        "PROFINET interface",
        "if",
        &[a("Label", "X1"), a("Type", "Ethernet"), node, port].concat(),
        "CommunicationInterface",
    );
    let cpu = e(
        "PLC_1",
        "cpu",
        &[
            a("DeviceItemType", "CPU"),
            a("PositionNumber", "1"),
            a("TypeIdentifier", "OrderNumber:6ES7 512-1CK01-0AB0/V2.1"),
            submodule,
            table,
            interface,
        ]
        .concat(),
        "DeviceItem",
    );
    let card = e(
        "DI 16",
        "card",
        &[
            a("PositionNumber", "2"),
            a("TypeIdentifier", "OrderNumber:6ES7 521"),
            a("ProductDesignation IEC", "-A7"),
            channel("c1", "0"),
        ]
        .concat(),
        "DeviceItem",
    );
    let rack = e(
        "Rail_0",
        "rack",
        &[a("TypeIdentifier", "System:Rack.Generic"), cpu, card].concat(),
        "DeviceItem",
    );
    let subnet = e(
        "PN/IE_1",
        "s",
        &i("End", "se", "../LogicalEndPoint", ""),
        "Subnet",
    );
    let links = [("t1", "c1"), ("t2", "c2"), ("se", "ne")]
        .map(|(a, b)| {
            format!("<InternalLink Name=\"l\" RefPartnerSideA=\"{a}\" RefPartnerSideB=\"{b}\"/>")
        })
        .concat();
    let project = format!("{}{subnet}{links}", e("Station_1", "d", &rack, "Device"));
    let text = format!(
        "<CAEXFile xmlns=\"http://www.dke.de/CAEX\" SchemaVersion=\"3.0\"><InstanceHierarchy Name=\"H\">{}</InstanceHierarchy></CAEXFile>",
        e("Plant", "pr", &project, "AutomationProject")
    );
    let m = read(&text, "en_US").unwrap();
    assert_eq!(m.project, "Plant");
    let [cpu, card] = &m.devices[..] else {
        panic!("{:?}", m.devices)
    };
    // The name of a module is no device tag: the import keeps the project's or makes one.
    assert_eq!((cpu.dt.as_str(), cpu.name.as_str()), ("", "PLC_1"));
    assert_eq!((cpu.rack.as_str(), cpu.on_rack.as_str()), ("Rail_0", ""));
    assert_eq!((card.rack.as_str(), card.on_rack.as_str()), ("", "Rail_0"));
    assert_eq!((card.dt.as_str(), card.position.as_str()), ("-A7", "2"));
    assert_eq!(cpu.cpu.as_deref(), Some("Plant.Station_1.PLC_1"));
    assert_eq!(card.cpu, cpu.cpu);
    assert_eq!(
        cpu.identification,
        Some(Identification::TypeDesignation {
            designation: "6ES7 512-1CK01-0AB0".into(),
            object_description: String::new(),
        })
    );
    assert_eq!(cpu.extras.subdevices.len(), 1);
    assert_eq!(cpu.points[0].subdevice, 1);
    assert_eq!(cpu.points[0].address, "I136.0");
    assert_eq!(card.points[0].symbolic, "Start");
    assert_eq!(card.points[0].address, "I0.0");
    let port = &cpu.ports[0];
    assert_eq!(port.bus, BusSystem::Ethernet);
    assert_eq!((port.interface.as_str(), port.plug.as_str()), ("X1", "P1"));
    assert_eq!(port.physical_network, "PN/IE_1");
    assert_eq!(port.bus_id, "192.168.0.1");
    assert_eq!(m.free.len(), 1);
    assert_eq!(m.free[0].symbolic, "Spare");
    assert_eq!(m.free[0].address, "I9.1");
    // A rack without any type is no product either.
    let untyped = read(&text.replace("System:Rack.Generic", ""), "en_US").unwrap();
    assert_eq!(untyped.devices.len(), 2);
    assert_eq!(untyped.devices[0].rack, "Rail_0");
}

#[test]
#[ignore = "needs xmllint (libxml2-utils); CI runs it on Linux"]
fn files_are_valid_after_the_published_schema() {
    // SYS-013: every version, with every option and with none.
    let schema = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/caex/CAEX_ClassModel_V2.15.xsd"
    );
    let none = Options {
        port_interconnection: false,
        accessories: false,
        configuration_values: false,
        drives: false,
    };
    let dir = tempfile::tempdir().unwrap();
    let mut files = Vec::new();
    let mut add = |text: String| {
        let file = dir.path().join(format!("{}.aml", files.len()));
        std::fs::write(&file, text).unwrap();
        files.push(file);
    };
    for v in Version::ALL.iter().copied() {
        for o in [all(), none] {
            add(written(v, o));
        }
    }
    add(write(
        &Model::default(),
        &[],
        Version::V1_4,
        all(),
        "",
        &[],
        NOW,
    ));
    let out = std::process::Command::new("xmllint")
        .args(["--noout", "--nonet", "--schema", schema])
        .args(&files)
        .output()
        .expect("xmllint runs");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    // The check itself finds an error: an attribute after the elements.
    let broken = dir.path().join("broken.aml");
    let text = written(Version::V1_4, all()).replacen(
        "</InternalElement>",
        "<Attribute Name=\"Late\"/></InternalElement>",
        1,
    );
    std::fs::write(&broken, text).unwrap();
    let out = std::process::Command::new("xmllint")
        .args(["--noout", "--nonet", "--schema", schema])
        .arg(&broken)
        .output()
        .expect("xmllint runs");
    assert!(!out.status.success(), "a wrong order is found");
}
