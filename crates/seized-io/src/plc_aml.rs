//! PLC configuration data as AutomationML (T9.2, ADR-0144; spec PLC-041, PLC-044, PLC-046,
//! NEWS-016): the exchange model written as a CAEX 3.0 instance hierarchy following the AR APC
//! recommendation. Stations hold devices, devices their accessories, bus ports and I/O points;
//! ports and points are external interfaces with their GUIDs as IDs; physical networks are
//! subnets joined to their ports by internal links. A layout of our own after the public
//! recommendation, not verified against a PLC engineering tool.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use seized_core::format::Choice;
use seized_core::plc::{BusSystem, Kind};
use seized_core::plc_exchange::{Device, Identification, Model, Options, Version};

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn attr(out: &mut String, indent: usize, name: &str, value: &str) {
    if value.is_empty() {
        return;
    }
    let _ = writeln!(
        out,
        "{:indent$}<Attribute Name=\"{}\"><Value>{}</Value></Attribute>",
        "",
        esc(name),
        esc(value)
    );
}

/// A multilingual text (PLC-044): the chosen language as the value, the others as additional
/// attributes `aml-lang=<language>`. A language-neutral text is the value as it is.
fn texts(out: &mut String, indent: usize, name: &str, t: &BTreeMap<String, String>, lang: &str) {
    let Some(main) = t.get(lang).or_else(|| t.values().next()) else {
        return;
    };
    let _ = writeln!(
        out,
        "{:indent$}<Attribute Name=\"{}\"><Value>{}</Value>",
        "",
        esc(name),
        esc(main)
    );
    for (l, v) in t
        .iter()
        .filter(|(l, _)| !l.is_empty() && l.as_str() != lang)
    {
        let _ = writeln!(
            out,
            "{:w$}<Attribute Name=\"aml-lang={}\"><Value>{}</Value></Attribute>",
            "",
            esc(l),
            esc(v),
            w = indent + 2
        );
    }
    let _ = writeln!(out, "{:indent$}</Attribute>", "");
}

/// The bus system as the file names it: an *other* bus system under its free name (NEWS-016).
pub fn bus_name(bus: BusSystem, other: &str) -> String {
    if bus == BusSystem::Other && !other.trim().is_empty() {
        other.trim().to_string()
    } else {
        bus.name().to_string()
    }
}

fn kind_name(k: Kind) -> &'static str {
    match k {
        Kind::DigitalInput => "DigitalInput",
        Kind::DigitalOutput => "DigitalOutput",
        Kind::AnalogInput => "AnalogInput",
        Kind::AnalogOutput => "AnalogOutput",
        _ => "Other",
    }
}

fn device(out: &mut String, d: &Device, name: &str, options: Options, lang: &str) {
    let _ = writeln!(
        out,
        "      <InternalElement Name=\"{}\" ID=\"{}\" RefBaseSystemUnitPath=\"AutomationProjectConfigurationRoleClassLib/Device\">",
        esc(name),
        esc(&d.guid)
    );
    attr(out, 8, "DeviceTag", &d.dt);
    match &d.identification {
        Some(Identification::DescriptionFile {
            file,
            object_description,
            index,
        }) => {
            attr(out, 8, "DeviceDescriptionFile", file);
            attr(out, 8, "DeviceDescriptionIndex", index);
            attr(out, 8, "ObjectDescription", object_description);
        }
        Some(Identification::TypeDesignation {
            designation,
            object_description,
        }) => {
            attr(out, 8, "TypeIdentifier", designation);
            attr(out, 8, "ObjectDescription", object_description);
        }
        None => {}
    }
    attr(out, 8, "Rack", &d.rack);
    attr(out, 8, "PlacedOnRack", &d.on_rack);
    attr(out, 8, "PositionNumber", &d.position);
    texts(out, 8, "Comment", &d.texts, lang);
    let x = &d.extras;
    // PLC-004, PLC-049: drives only when chosen and the version has them.
    if options.drives {
        for (k, drive) in x.drives.iter().enumerate() {
            attr(out, 8, &format!("Drive{}", k + 1), drive);
        }
        attr(out, 8, "DriveDeviceType", &x.drive_type);
    }
    // PLC-047: the template identifiers and the configuration values.
    if options.configuration_values {
        attr(out, 8, "DeviceTemplateIdentifier", &x.template);
        attr(out, 8, "StationTemplateIdentifier", &x.station_template);
        if !x.configuration_values.is_empty() {
            let _ = writeln!(out, "        <Attribute Name=\"ConfigurationValues\">");
            for (name, value) in &x.configuration_values {
                attr(out, 10, name, value);
            }
            let _ = writeln!(out, "        </Attribute>");
        }
    }
    // PLC-023: the subdevices.
    for sd in &x.subdevices {
        let _ = writeln!(
            out,
            "        <InternalElement Name=\"{}\" RefBaseSystemUnitPath=\"AutomationProjectConfigurationRoleClassLib/Subdevice\">",
            esc(if sd.name.is_empty() {
                &sd.position
            } else {
                &sd.name
            })
        );
        attr(out, 10, "SubdeviceIndex", &sd.index.to_string());
        attr(out, 10, "PositionNumber", &sd.position);
        attr(out, 10, "StartAddressInputs", &sd.start_inputs);
        attr(out, 10, "StartAddressOutputs", &sd.start_outputs);
        attr(out, 10, "TypeIdentifier", &sd.type_designation);
        attr(out, 10, "DeviceDescriptionIndex", &sd.index_in_file);
        let _ = writeln!(out, "        </InternalElement>");
    }
    if options.accessories {
        for a in &d.accessories {
            let _ = writeln!(
                out,
                "        <InternalElement Name=\"{}\" ID=\"{}\" RefBaseSystemUnitPath=\"AutomationProjectConfigurationRoleClassLib/Accessory\">",
                esc(&a.part),
                esc(&a.guid)
            );
            attr(out, 10, "TypeIdentifier", &a.type_designation);
            let _ = writeln!(out, "        </InternalElement>");
        }
    }
    for p in &d.ports {
        let _ = writeln!(
            out,
            "        <ExternalInterface Name=\"{}\" ID=\"{}\" RefBaseClassPath=\"AutomationProjectConfigurationInterfaceClassLib/Port\">",
            esc(if p.plug.is_empty() {
                &p.interface
            } else {
                &p.plug
            }),
            esc(&p.guid)
        );
        attr(out, 10, "BusSystem", &bus_name(p.bus, &p.other_bus));
        attr(out, 10, "InterfaceName", &p.interface);
        attr(out, 10, "PlugDesignation", &p.plug);
        attr(out, 10, "PhysicalNetwork", &p.physical_network);
        attr(out, 10, "LogicalNetwork", &p.logical_network);
        if p.master {
            attr(out, 10, "Master", "true");
        }
        attr(out, 10, "BusId", &p.bus_id);
        if p.subdevice > 0 {
            attr(out, 10, "SubdeviceIndex", &p.subdevice.to_string());
        }
        let _ = writeln!(out, "        </ExternalInterface>");
    }
    for p in &d.points {
        let _ = writeln!(
            out,
            "        <ExternalInterface Name=\"{}\" ID=\"{}\" RefBaseClassPath=\"AutomationProjectConfigurationInterfaceClassLib/Channel\">",
            esc(&if p.plug.is_empty() {
                p.designation.clone()
            } else {
                format!("{}:{}", p.plug, p.designation)
            }),
            esc(&p.guid)
        );
        attr(out, 10, "IoType", kind_name(p.kind));
        attr(out, 10, "Address", &p.address);
        attr(out, 10, "SymbolicAddress", &p.symbolic);
        attr(out, 10, "DataType", &p.data_type);
        if p.subdevice > 0 {
            attr(out, 10, "SubdeviceIndex", &p.subdevice.to_string());
        }
        texts(out, 10, "Comment", &p.texts, lang);
        let _ = writeln!(out, "        </ExternalInterface>");
    }
    let _ = writeln!(out, "      </InternalElement>");
}

/// The AutomationML file of `model` (PLC-041, PLC-044): `names` are the module names in
/// device order ([`seized_core::plc_exchange::module_names`]); `stations` limits the file to
/// those station IDs (the per-station files of the classic tool), every station when empty.
pub fn write(
    model: &Model,
    names: &[String],
    version: Version,
    options: Options,
    lang: &str,
    stations: &[&str],
) -> String {
    let options = options.effective(version);
    let mut out = String::new();
    let _ = writeln!(
        out,
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <!-- Seized Schematic PLC configuration (AR APC layout of ADR-0144) -->\n\
         <CAEXFile FileName=\"{}.aml\" SchemaVersion=\"3.0\" xmlns=\"http://www.dke.de/CAEX\">\n  \
         <AdditionalInformation AutomationMLVersion=\"2.0\"/>\n  \
         <AdditionalInformation ARAPCVersion=\"{}\" Language=\"{}\"/>\n  \
         <InstanceHierarchy Name=\"{}\">",
        esc(&model.project),
        version.name(),
        esc(lang),
        esc(&model.project)
    );
    let mut by_station: BTreeMap<&str, Vec<(&Device, &str)>> = BTreeMap::new();
    for (d, n) in model.devices.iter().zip(names) {
        if stations.is_empty() || stations.contains(&d.station.as_str()) {
            by_station.entry(&d.station).or_default().push((d, n));
        }
    }
    for (station, devices) in &by_station {
        let _ = writeln!(
            out,
            "    <InternalElement Name=\"{}\" RefBaseSystemUnitPath=\"AutomationProjectConfigurationRoleClassLib/Station\">",
            esc(if station.is_empty() {
                "Devices"
            } else {
                station
            })
        );
        for (d, n) in devices {
            device(&mut out, d, n, options, lang);
        }
        let _ = writeln!(out, "    </InternalElement>");
    }
    // Ports of the written devices, by function.
    let written: BTreeMap<_, _> = by_station
        .values()
        .flatten()
        .flat_map(|(d, _)| d.ports.iter().map(move |p| (p.function, (*d, p))))
        .collect();
    for net in &model.networks {
        let ports: Vec<_> = net.ports.iter().filter_map(|f| written.get(f)).collect();
        if ports.is_empty() {
            continue;
        }
        let bus = ports
            .first()
            .map(|(_, p)| bus_name(p.bus, &p.other_bus))
            .unwrap_or_default();
        let id = format!("subnet:{}", net.name);
        let _ = writeln!(
            out,
            "    <InternalElement Name=\"{}\" ID=\"{}\" RefBaseSystemUnitPath=\"AutomationProjectConfigurationRoleClassLib/Subnet\">",
            esc(&net.name),
            esc(&id)
        );
        attr(&mut out, 6, "BusSystem", &bus);
        for (k, l) in net.logical.iter().enumerate() {
            attr(&mut out, 6, &format!("LogicalNetwork{}", k + 1), l);
        }
        let _ = writeln!(
            out,
            "      <ExternalInterface Name=\"Node\" ID=\"{}:node\" RefBaseClassPath=\"AutomationProjectConfigurationInterfaceClassLib/Node\"/>",
            esc(&id)
        );
        for (d, p) in &ports {
            let _ = writeln!(
                out,
                "      <InternalLink Name=\"{}\" RefPartnerSideA=\"{}\" RefPartnerSideB=\"{}:node\"/>",
                esc(&d.dt),
                esc(&p.guid),
                esc(&id)
            );
        }
        let _ = writeln!(out, "    </InternalElement>");
    }
    // TRM-001: terminal strips wired to the exchanged points, with their terminals.
    if stations.is_empty() {
        for strip in &model.strips {
            let _ = writeln!(
                out,
                "    <InternalElement Name=\"{}\" RefBaseSystemUnitPath=\"AutomationProjectConfigurationRoleClassLib/TerminalStrip\">",
                esc(&strip.dt)
            );
            for t in &strip.terminals {
                let _ = writeln!(
                    out,
                    "      <ExternalInterface Name=\"{}\" RefBaseClassPath=\"AutomationProjectConfigurationInterfaceClassLib/Terminal\"/>",
                    esc(t)
                );
            }
            let _ = writeln!(out, "    </InternalElement>");
        }
    }
    if options.port_interconnection {
        for (a, b) in &model.links {
            if let (Some((_, pa)), Some((_, pb))) = (written.get(a), written.get(b)) {
                let _ = writeln!(
                    out,
                    "    <InternalLink Name=\"PortToPort\" RefPartnerSideA=\"{}\" RefPartnerSideB=\"{}\"/>",
                    esc(&pa.guid),
                    esc(&pb.guid)
                );
            }
        }
    }
    out.push_str("  </InstanceHierarchy>\n</CAEXFile>\n");
    out
}

fn role(e: &roxmltree::Node<'_, '_>) -> &'static str {
    let path = e
        .attribute("RefBaseSystemUnitPath")
        .or_else(|| e.attribute("RefBaseClassPath"))
        .unwrap_or("");
    match path.rsplit('/').next().unwrap_or("") {
        "Station" => "Station",
        "Device" => "Device",
        "Accessory" => "Accessory",
        "Subdevice" => "Subdevice",
        "Subnet" => "Subnet",
        "TerminalStrip" => "TerminalStrip",
        "Port" => "Port",
        "Channel" => "Channel",
        "Terminal" => "Terminal",
        _ => "",
    }
}

/// The attributes of element `e` by name, with the additional `aml-lang=` texts of each.
fn attributes(e: &roxmltree::Node<'_, '_>) -> BTreeMap<String, (String, BTreeMap<String, String>)> {
    let value = |a: &roxmltree::Node<'_, '_>| {
        a.children()
            .find(|c| c.has_tag_name("Value"))
            .and_then(|v| v.text())
            .unwrap_or("")
            .to_string()
    };
    e.children()
        .filter(|c| c.has_tag_name("Attribute"))
        .map(|a| {
            let langs = a
                .children()
                .filter(|c| c.has_tag_name("Attribute"))
                .filter_map(|l| {
                    let lang = l.attribute("Name")?.strip_prefix("aml-lang=")?;
                    Some((lang.to_string(), value(&l)))
                })
                .collect();
            (
                a.attribute("Name").unwrap_or("").to_string(),
                (value(&a), langs),
            )
        })
        .collect()
}

fn get(a: &BTreeMap<String, (String, BTreeMap<String, String>)>, k: &str) -> String {
    a.get(k).map(|v| v.0.clone()).unwrap_or_default()
}

/// A multilingual text attribute: the main language's value plus the others.
fn texts_of(
    a: &BTreeMap<String, (String, BTreeMap<String, String>)>,
    k: &str,
    lang: &str,
) -> BTreeMap<String, String> {
    let Some((main, others)) = a.get(k) else {
        return BTreeMap::new();
    };
    let mut t = others.clone();
    if !main.is_empty() {
        t.insert(lang.to_string(), main.clone());
    }
    t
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

/// The format version and language a file says it was written in (PLC-043: the dialog's
/// preset), if it says so.
pub fn header(text: &str) -> Option<(String, String)> {
    let doc = roxmltree::Document::parse(text).ok()?;
    doc.descendants()
        .find(|n| n.has_tag_name("AdditionalInformation") && n.attribute("ARAPCVersion").is_some())
        .map(|n| {
            (
                n.attribute("ARAPCVersion").unwrap_or("").to_string(),
                n.attribute("Language").unwrap_or("").to_string(),
            )
        })
}

/// Reads an AutomationML PLC configuration file into the exchange model (PLC-043): its
/// stations, devices, ports, channels, subnets and terminal strips. `lang` is the language the
/// file's main texts are in. Content of newer formats it does not know is skipped. Functions
/// have no ids yet: they are fresh, the import matches them to the project.
pub fn read(text: &str, lang: &str) -> Result<Model, String> {
    use seized_core::object::ObjectId;
    use seized_core::plc_exchange::{Network, Point, Port, TerminalStrip};
    let doc = roxmltree::Document::parse(text).map_err(|e| format!("Not an XML file: {e}"))?;
    let hierarchy = doc
        .descendants()
        .find(|n| n.has_tag_name("InstanceHierarchy"))
        .ok_or("The file has no AutomationML instance hierarchy")?;
    let mut model = Model {
        project: hierarchy.attribute("Name").unwrap_or("").to_string(),
        ..Model::default()
    };
    // Port functions by GUID, to resolve the subnets' links.
    let mut port_ids: BTreeMap<String, ObjectId> = BTreeMap::new();
    for e in hierarchy
        .descendants()
        .filter(|n| n.has_tag_name("InternalElement"))
    {
        match role(&e) {
            "Device" => {
                let station = e
                    .ancestors()
                    .skip(1)
                    .find(|a| a.has_tag_name("InternalElement") && role(a) == "Station")
                    .and_then(|s| s.attribute("Name"))
                    .filter(|n| *n != "Devices")
                    .unwrap_or("")
                    .to_string();
                let a = attributes(&e);
                let od = get(&a, "ObjectDescription");
                let identification = if !get(&a, "DeviceDescriptionFile").is_empty() {
                    Some(Identification::DescriptionFile {
                        file: get(&a, "DeviceDescriptionFile"),
                        object_description: od,
                        index: get(&a, "DeviceDescriptionIndex"),
                    })
                } else if !get(&a, "TypeIdentifier").is_empty() {
                    Some(Identification::TypeDesignation {
                        designation: get(&a, "TypeIdentifier"),
                        object_description: od,
                    })
                } else {
                    None
                };
                let mut d = Device {
                    card: ObjectId::new(),
                    guid: e.attribute("ID").unwrap_or("").to_string(),
                    dt: get(&a, "DeviceTag"),
                    name: e.attribute("Name").unwrap_or("").to_string(),
                    station,
                    cpu: None,
                    rack: get(&a, "Rack"),
                    on_rack: get(&a, "PlacedOnRack"),
                    position: get(&a, "PositionNumber"),
                    identification,
                    texts: texts_of(&a, "Comment", lang),
                    accessories: Vec::new(),
                    ports: Vec::new(),
                    points: Vec::new(),
                    extras: Default::default(),
                };
                if d.dt.is_empty() {
                    d.dt = d.name.clone();
                }
                d.extras.drives = (1..)
                    .map(|k| get(&a, &format!("Drive{k}")))
                    .take_while(|v| !v.is_empty())
                    .collect();
                d.extras.drive_type = get(&a, "DriveDeviceType");
                d.extras.template = get(&a, "DeviceTemplateIdentifier");
                d.extras.station_template = get(&a, "StationTemplateIdentifier");
                if let Some(cv) = e.children().find(|c| {
                    c.has_tag_name("Attribute")
                        && c.attribute("Name") == Some("ConfigurationValues")
                }) {
                    d.extras.configuration_values = attributes(&cv)
                        .into_iter()
                        .map(|(k, (v, _))| (k, v))
                        .collect();
                }
                d.extras.subdevices = e
                    .children()
                    .filter(|c| c.has_tag_name("InternalElement") && role(c) == "Subdevice")
                    .map(|sd| {
                        let a = attributes(&sd);
                        seized_core::plc::Subdevice {
                            index: get(&a, "SubdeviceIndex").parse().unwrap_or(0),
                            name: sd.attribute("Name").unwrap_or("").to_string(),
                            position: get(&a, "PositionNumber"),
                            start_inputs: get(&a, "StartAddressInputs"),
                            start_outputs: get(&a, "StartAddressOutputs"),
                            type_designation: get(&a, "TypeIdentifier"),
                            index_in_file: get(&a, "DeviceDescriptionIndex"),
                        }
                    })
                    .collect();
                for i in e.children().filter(|c| c.has_tag_name("ExternalInterface")) {
                    let a = attributes(&i);
                    let guid = i.attribute("ID").unwrap_or("").to_string();
                    match role(&i) {
                        "Port" => {
                            let (bus, other_bus) = bus_of(&get(&a, "BusSystem"));
                            let p = Port {
                                function: ObjectId::new(),
                                guid: guid.clone(),
                                bus,
                                other_bus,
                                interface: get(&a, "InterfaceName"),
                                plug: get(&a, "PlugDesignation"),
                                physical_network: get(&a, "PhysicalNetwork"),
                                logical_network: get(&a, "LogicalNetwork"),
                                master: get(&a, "Master") == "true",
                                bus_id: get(&a, "BusId"),
                                subdevice: get(&a, "SubdeviceIndex").parse().unwrap_or(0),
                            };
                            port_ids.insert(guid, p.function);
                            d.ports.push(p);
                        }
                        "Channel" => {
                            let name = i.attribute("Name").unwrap_or("");
                            let (plug, designation) = match name.split_once(':') {
                                Some((p, d)) => (p.to_string(), d.to_string()),
                                None => (String::new(), name.to_string()),
                            };
                            let kind = match get(&a, "IoType").as_str() {
                                "DigitalOutput" => Kind::DigitalOutput,
                                "AnalogInput" => Kind::AnalogInput,
                                "AnalogOutput" => Kind::AnalogOutput,
                                _ => Kind::DigitalInput,
                            };
                            d.points.push(Point {
                                function: ObjectId::new(),
                                guid,
                                kind,
                                plug,
                                designation,
                                address: get(&a, "Address"),
                                symbolic: get(&a, "SymbolicAddress"),
                                data_type: get(&a, "DataType"),
                                texts: texts_of(&a, "Comment", lang),
                                subdevice: get(&a, "SubdeviceIndex").parse().unwrap_or(0),
                            });
                        }
                        _ => {}
                    }
                }
                model.devices.push(d);
            }
            "Subnet" => {
                let a = attributes(&e);
                let logical = (1..)
                    .map(|k| get(&a, &format!("LogicalNetwork{k}")))
                    .take_while(|l| !l.is_empty())
                    .collect();
                model.networks.push(Network {
                    name: e.attribute("Name").unwrap_or("").to_string(),
                    // Resolved below, once every port is known.
                    ports: Vec::new(),
                    logical,
                });
            }
            "TerminalStrip" => model.strips.push(TerminalStrip {
                dt: e.attribute("Name").unwrap_or("").to_string(),
                terminals: e
                    .children()
                    .filter(|c| c.has_tag_name("ExternalInterface"))
                    .filter_map(|t| t.attribute("Name"))
                    .map(str::to_string)
                    .collect(),
            }),
            _ => {}
        }
    }
    // Subnet membership and port-to-port links by the ports' GUIDs.
    let mut k = 0;
    for e in hierarchy
        .children()
        .filter(|n| n.has_tag_name("InternalElement"))
    {
        if role(&e) != "Subnet" {
            continue;
        }
        let ports = e
            .children()
            .filter(|c| c.has_tag_name("InternalLink"))
            .filter_map(|l| port_ids.get(l.attribute("RefPartnerSideA")?).copied())
            .collect();
        if let Some(n) = model.networks.get_mut(k) {
            n.ports = ports;
        }
        k += 1;
    }
    for l in hierarchy
        .children()
        .filter(|n| n.has_tag_name("InternalLink") && n.attribute("Name") == Some("PortToPort"))
    {
        if let (Some(a), Some(b)) = (
            l.attribute("RefPartnerSideA").and_then(|g| port_ids.get(g)),
            l.attribute("RefPartnerSideB").and_then(|g| port_ids.get(g)),
        ) {
            model.links.push((*a, *b));
        }
    }
    Ok(model)
}

#[cfg(test)]
mod tests {
    use super::*;
    use seized_core::object::ObjectId;
    use seized_core::plc_exchange::{Accessory, Network, Point, Port};

    fn model() -> Model {
        let port = |g: &str, bus: BusSystem, other: &str| Port {
            function: ObjectId::new(),
            guid: g.into(),
            bus,
            other_bus: other.into(),
            interface: "X1".into(),
            plug: "P1".into(),
            physical_network: "PN".into(),
            logical_network: String::new(),
            master: false,
            bus_id: String::new(),
            subdevice: 0,
        };
        let p1 = port("g-p1", BusSystem::Profinet, "");
        let p2 = port("g-p2", BusSystem::Other, "XYZ-Net");
        let link = (p1.function, p2.function);
        let device = |dt: &str, station: &str, ports: Vec<Port>| Device {
            card: ObjectId::new(),
            guid: format!("g-{dt}"),
            dt: dt.into(),
            name: String::new(),
            station: station.into(),
            cpu: None,
            rack: String::new(),
            on_rack: "R1".into(),
            position: "1".into(),
            identification: Some(Identification::TypeDesignation {
                designation: "6ES7".into(),
                object_description: String::new(),
            }),
            texts: BTreeMap::from([
                ("de_DE".into(), "Pumpe".into()),
                ("en_US".into(), "Pump".into()),
            ]),
            accessories: vec![Accessory {
                reference: ObjectId::new(),
                guid: "g-acc".into(),
                part: "ACC".into(),
                type_designation: "6ES7-ACC".into(),
            }],
            ports,
            points: vec![Point {
                function: ObjectId::new(),
                guid: format!("g-{dt}-1"),
                kind: Kind::DigitalInput,
                plug: String::new(),
                designation: "1".into(),
                address: "I0.0".into(),
                symbolic: "Start".into(),
                data_type: "BOOL".into(),
                texts: BTreeMap::new(),
                subdevice: 1,
            }],
            extras: seized_core::plc_exchange::Extras {
                subdevices: vec![seized_core::plc::Subdevice {
                    index: 1,
                    name: "SD1".into(),
                    position: "1".into(),
                    start_inputs: "10".into(),
                    ..Default::default()
                }],
                drives: vec!["3".into()],
                drive_type: "Converter".into(),
                template: "TPL".into(),
                station_template: String::new(),
                configuration_values: vec![("Pressure".into(), "4 bar".into())],
            },
        };
        Model {
            project: "P".into(),
            networks: vec![Network {
                name: "PN".into(),
                ports: vec![p1.function, p2.function],
                logical: Default::default(),
            }],
            devices: vec![device("A1", "S1", vec![p1]), device("A2", "S2", vec![p2])],
            links: vec![link],
            strips: vec![seized_core::plc_exchange::TerminalStrip {
                dt: "X1".into(),
                terminals: vec!["1".into(), "2".into()],
            }],
        }
    }

    #[test]
    fn writes_stations_texts_networks_and_the_other_bus_name() {
        let m = model();
        let names = vec!["A1".to_string(), "A2".to_string()];
        let text = write(&m, &names, Version::V1_0, Options::default(), "en_US", &[]);
        let doc = roxmltree_free_check(&text);
        assert!(doc.contains("Name=\"S1\"") && doc.contains("Name=\"S2\""));
        // NEWS-016 AC: the other bus system's free name.
        assert!(text.contains("<Value>XYZ-Net</Value>"));
        // PLC-044: the chosen language is the value, the others additional attributes.
        assert!(text.contains("<Value>Pump</Value>"));
        assert!(text.contains("aml-lang=de_DE"));
        assert!(text.contains("RefPartnerSideA=\"g-p1\" RefPartnerSideB=\"g-p2\""));
        assert!(text.contains("6ES7-ACC"));
        // Without port-specific interconnection and accessories, neither is written.
        let off = Options {
            port_interconnection: false,
            accessories: false,
            ..Options::default()
        };
        let text = write(&m, &names, Version::V1_0, off, "en_US", &["S1"]);
        assert!(!text.contains("PortToPort"));
        assert!(!text.contains("6ES7-ACC"));
        assert!(!text.contains("Name=\"S2\""), "one station");
    }

    #[test]
    fn a_written_file_reads_back() {
        let m = model();
        let names = vec!["A1".to_string(), "A2".to_string()];
        let text = write(&m, &names, Version::V1_4, Options::default(), "en_US", &[]);
        assert_eq!(
            header(&text),
            Some(("1.4".to_string(), "en_US".to_string()))
        );
        let back = read(&text, "en_US").unwrap();
        assert_eq!(back.devices.len(), 2);
        let a2 = back.devices.iter().find(|d| d.dt == "A2").unwrap();
        assert_eq!(a2.station, "S2");
        assert_eq!(a2.guid, "g-A2");
        assert_eq!(a2.ports[0].bus, BusSystem::Other);
        assert_eq!(a2.ports[0].other_bus, "XYZ-Net");
        assert_eq!(a2.points[0].symbolic, "Start");
        assert_eq!(a2.texts.get("de_DE").map(String::as_str), Some("Pumpe"));
        assert_eq!(a2.texts.get("en_US").map(String::as_str), Some("Pump"));
        assert_eq!(back.networks[0].ports.len(), 2);
        assert_eq!(back.links.len(), 1);
        assert_eq!(back.strips, m.strips);
        // With 1.4 and every option on, subdevices, drives and configuration values travel.
        let all = Options {
            drives: true,
            configuration_values: true,
            ..Options::default()
        };
        let text = write(&m, &names, Version::V1_4, all, "en_US", &[]);
        let back = read(&text, "en_US").unwrap();
        assert_eq!(back.devices[0].extras, m.devices[0].extras);
        assert_eq!(back.devices[0].points[0].subdevice, 1);
        // PLC-049 AC: with export drives off no drive entries appear.
        let off = write(&m, &names, Version::V1_4, Options::default(), "en_US", &[]);
        assert!(!off.contains("Drive1") && !off.contains("ConfigurationValues"));
        // Version 1.0 ignores both options even when chosen.
        let v10 = write(&m, &names, Version::V1_0, all, "en_US", &[]);
        assert!(!v10.contains("Drive1") && !v10.contains("Pressure"));
        assert!(read("not xml", "en_US").is_err());
    }

    /// The text is well-formed XML with balanced elements (a light check: the full reader
    /// comes with the import).
    fn roxmltree_free_check(text: &str) -> String {
        let opens = text.matches("<InternalElement").count();
        let closes = text.matches("</InternalElement>").count();
        assert_eq!(opens, closes, "balanced InternalElements");
        text.to_string()
    }
}
