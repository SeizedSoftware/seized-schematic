//! The writer: the exchange model as an instance hierarchy of the recommendation's roles.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use seized_core::format::Choice;
use seized_core::plc::{BusSystem, Kind, Safety, Subdevice};
use seized_core::plc_exchange::{
    Area, Device, Identification, Model, Options, Point, Port, Version,
};

use super::{
    DESIGNATIONS, INTERFACE_LIB, OWN, PROFISAFE, PROFISAFE_ATTRIBUTES, ROLE_LIB, bus_name, io_type,
    logical_address, whole,
};

/// The role and interface classes the files use, embedded so every reference resolves.
const LIBRARY: &str = include_str!("library.xml");

fn esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\t' | '\n' | '\r' => {
                let _ = write!(out, "&#{};", c as u32);
            }
            // XML has no other control characters at all.
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out
}

/// An attribute: a value, the attributes below it, or both.
#[derive(Default)]
struct Attribute {
    name: String,
    data_type: &'static str,
    value: Option<String>,
    semantic: Option<String>,
    children: Vec<Attribute>,
}

impl Attribute {
    fn text(name: &str, value: &str) -> Attribute {
        Attribute {
            name: name.into(),
            data_type: "xs:string",
            value: Some(value.into()),
            ..Attribute::default()
        }
    }

    fn typed(name: &str, data_type: &'static str, value: impl ToString) -> Attribute {
        Attribute {
            data_type,
            ..Attribute::text(name, &value.to_string())
        }
    }

    fn group(name: &str, children: Vec<Attribute>) -> Attribute {
        Attribute {
            name: name.into(),
            children,
            ..Attribute::default()
        }
    }

    fn write(&self, out: &mut String, indent: usize) {
        let _ = write!(out, "{:indent$}<Attribute Name=\"{}\"", "", esc(&self.name));
        if !self.data_type.is_empty() {
            let _ = write!(out, " AttributeDataType=\"{}\"", self.data_type);
        }
        out.push_str(">\n");
        let inner = indent + 2;
        if let Some(v) = &self.value {
            let _ = writeln!(out, "{:inner$}<Value>{}</Value>", "", esc(v));
        }
        if let Some(s) = &self.semantic {
            let _ = writeln!(
                out,
                "{:inner$}<RefSemantic CorrespondingAttributePath=\"{}\"/>",
                "",
                esc(s)
            );
        }
        for c in &self.children {
            c.write(out, inner);
        }
        let _ = writeln!(out, "{:indent$}</Attribute>", "");
    }
}

/// Text attributes of the pairs that have a value.
fn filled<'a>(pairs: impl IntoIterator<Item = (&'a str, &'a str)>) -> Vec<Attribute> {
    pairs
        .into_iter()
        .filter(|(_, v)| !v.is_empty())
        .map(|(k, v)| Attribute::text(k, v))
        .collect()
}

/// A multilingual text (PLC-044): the chosen language as the value, the others as additional
/// attributes `aml-lang=<language>`.
fn texts(name: &str, t: &BTreeMap<String, String>, lang: &str) -> Option<Attribute> {
    let main = t.get(lang).or_else(|| t.get("")).or(t.values().next())?;
    Some(Attribute {
        children: t
            .iter()
            .filter(|(l, _)| !l.is_empty() && l.as_str() != lang)
            .map(|(l, v)| Attribute::text(&format!("aml-lang={}", l.replace('_', "-")), v))
            .collect(),
        ..Attribute::text(name, main)
    })
}

struct Interface {
    name: String,
    id: String,
    class: String,
    attributes: Vec<Attribute>,
}

impl Interface {
    fn new(name: &str, id: String, class: &str) -> Interface {
        Interface {
            name: name.into(),
            id,
            class: format!("{INTERFACE_LIB}/{class}"),
            attributes: Vec::new(),
        }
    }

    fn end_point(name: &str, id: String) -> Interface {
        Interface {
            class: "CommunicationInterfaceClassLib/LogicalEndPoint".into(),
            ..Interface::new(name, id, "")
        }
    }

    fn write(&self, out: &mut String, indent: usize) {
        let _ = writeln!(
            out,
            "{:indent$}<ExternalInterface Name=\"{}\" ID=\"{}\" RefBaseClassPath=\"{}\">",
            "",
            esc(&self.name),
            esc(&self.id),
            self.class
        );
        for a in &self.attributes {
            a.write(out, indent + 2);
        }
        let _ = writeln!(out, "{:indent$}</ExternalInterface>", "");
    }
}

/// An internal element. The schema fixes the order its parts are written in.
#[derive(Default)]
struct Element {
    name: String,
    id: String,
    roles: Vec<String>,
    attributes: Vec<Attribute>,
    interfaces: Vec<Interface>,
    elements: Vec<Element>,
}

impl Element {
    fn new(name: &str, id: String, role: &str) -> Element {
        Element {
            name: name.into(),
            id,
            roles: vec![format!("{ROLE_LIB}/{role}")],
            ..Element::default()
        }
    }

    fn write(&self, out: &mut String, indent: usize, links: &[Link]) {
        let _ = writeln!(
            out,
            "{:indent$}<InternalElement Name=\"{}\" ID=\"{}\">",
            "",
            esc(&self.name),
            esc(&self.id)
        );
        let inner = indent + 2;
        for a in &self.attributes {
            a.write(out, inner);
        }
        for i in &self.interfaces {
            i.write(out, inner);
        }
        for e in &self.elements {
            e.write(out, inner, &[]);
        }
        for r in &self.roles {
            let _ = writeln!(
                out,
                "{:inner$}<SupportedRoleClass RefRoleClassPath=\"{r}\"/>",
                ""
            );
        }
        for (k, l) in links.iter().enumerate() {
            let _ = writeln!(
                out,
                "{:inner$}<InternalLink Name=\"Link_{}\" RefPartnerSideA=\"{}\" RefPartnerSideB=\"{}\"/>",
                "",
                k + 1,
                esc(&l.0),
                esc(&l.1)
            );
        }
        let _ = writeln!(out, "{:indent$}</InternalElement>", "");
    }
}

/// Two interfaces, each as `element id:interface name`.
struct Link(String, String);

fn end(element: &str, interface: &str) -> String {
    format!("{element}:{interface}")
}

/// The id of what belongs to the object with GUID `of`: the same at every export, so the
/// receiving tool recognises it (PLC-044).
fn derived(of: &str, what: &str) -> String {
    let namespace = uuid::Uuid::parse_str(of)
        .unwrap_or_else(|_| uuid::Uuid::new_v5(&uuid::Uuid::NAMESPACE_OID, of.as_bytes()));
    uuid::Uuid::new_v5(&namespace, what.as_bytes()).to_string()
}

const PORT_INTERFACE: &str = "CommunicationPortInterface";
const NODE_END: &str = "LogicalEndPoint_Node";
const SUBNET_END: &str = "LogicalEndPoint_Subnet";
const INTERFACE_END: &str = "LogicalEndPoint_Interface";
const IO_SYSTEM_END: &str = "LogicalEndPoint_IoSystem";
const ASSIGNMENT: &str = "ModuleAssignment";

/// The network type of a bus system as the recommendation names it.
fn network_type(p: &Port) -> String {
    match p.bus {
        b if b.is_ethernet() => "Ethernet".into(),
        BusSystem::Profibus => "Profibus".into(),
        b => bus_name(b, &p.other_bus),
    }
}

/// The type identifier of a device description file or type designation (PLC-039).
fn type_identifier(id: &Identification) -> String {
    match id {
        Identification::DescriptionFile { file, index, .. } if index.is_empty() => {
            format!("GSD:{file}")
        }
        Identification::DescriptionFile { file, index, .. } => format!("GSD:{file}/{index}"),
        Identification::TypeDesignation { designation, .. } => format!("OrderNumber:{designation}"),
    }
}

/// The address areas of a module or submodule, in the ordered list the recommendation has.
fn addresses(inputs: &Area, outputs: &Area) -> Option<Attribute> {
    let areas: Vec<Attribute> = [("Input", inputs), ("Output", outputs)]
        .into_iter()
        .filter(|(_, a)| !a.start.trim().is_empty())
        .enumerate()
        .map(|(k, (io, a))| {
            let mut v = vec![Attribute::typed("StartAddress", "xs:int", a.start.trim())];
            if !a.length.trim().is_empty() {
                v.push(Attribute::typed("Length", "xs:int", a.length.trim()));
            }
            v.push(Attribute::text("IoType", io));
            Attribute::group(&(k + 1).to_string(), v)
        })
        .collect();
    (!areas.is_empty()).then(|| Attribute {
        semantic: Some("OrderedListType".into()),
        ..Attribute::group("Address", areas)
    })
}

struct Writer<'a> {
    model: &'a Model,
    names: &'a [String],
    version: Version,
    options: Options,
    lang: &'a str,
    /// The devices written, as indices into the model's.
    devices: Vec<usize>,
    /// Several CPUs of one station leave open which one processes a module.
    assign: bool,
    links: Vec<Link>,
}

impl<'a> Writer<'a> {
    fn since(&self, v: Version) -> bool {
        self.version.code() >= v.code()
    }

    fn name(&self, k: usize) -> &'a str {
        let d = &self.model.devices[k];
        match self.names.get(k) {
            Some(n) if !n.is_empty() => n,
            _ if !d.name.is_empty() => &d.name,
            _ => d.dt.trim_start_matches('-'),
        }
    }

    /// The written CPU with full name `cpu`.
    fn cpu(&self, cpu: &str) -> Option<usize> {
        self.devices.iter().copied().find(|k| {
            let d = &self.model.devices[*k];
            d.is_cpu && d.cpu.as_deref() == Some(cpu)
        })
    }

    fn project(&mut self) -> Element {
        let model = self.model;
        let mut project = Element::new(
            &model.project,
            derived("project", &model.project),
            "AutomationProject",
        );
        project
            .attributes
            .push(Attribute::group(OWN, filled([("Language", self.lang)])));
        // The devices of a station, of a rack without a station, else each its own.
        let mut groups: BTreeMap<(&str, &str, usize), Vec<usize>> = BTreeMap::new();
        for k in &self.devices {
            let d = &model.devices[*k];
            let rack = if d.on_rack.is_empty() {
                &d.rack
            } else {
                &d.on_rack
            };
            let key = match (d.station.as_str(), rack.as_str()) {
                ("", "") => ("", "", k + 1),
                ("", rack) => ("", rack, 0),
                (station, _) => (station, "", 0),
            };
            groups.entry(key).or_default().push(*k);
        }
        for group in groups.into_values() {
            let e = self.station(&group);
            project.elements.push(e);
        }
        self.subnets(&mut project);
        self.port_links();
        self.module_links();
        self.strips(&mut project);
        project
    }

    fn station(&mut self, group: &[usize]) -> Element {
        let model = self.model;
        let of = |k: usize| &model.devices[k];
        let head = group
            .iter()
            .copied()
            .find(|k| of(*k).is_cpu || of(*k).head_station)
            .unwrap_or(group[0]);
        let station = of(head).station.as_str();
        let mut e = Element::new(
            if station.is_empty() {
                self.name(head)
            } else {
                station
            },
            derived(&of(head).guid, "station"),
            "Device",
        );
        if self.options.configuration_values && !of(head).extras.station_template.is_empty() {
            e.attributes.push(Attribute::group(
                "TypeIdentifier",
                filled([(
                    "TemplateIdentifier",
                    of(head).extras.station_template.as_str(),
                )]),
            ));
        }
        e.attributes
            .push(Attribute::group(OWN, filled([("Station", station)])));
        let mut racks: BTreeMap<&str, (Option<usize>, Vec<usize>)> = BTreeMap::new();
        for k in group {
            let d = of(*k);
            if !d.on_rack.is_empty() {
                racks.entry(&d.on_rack).or_default().1.push(*k);
            } else if !d.rack.is_empty() && racks.entry(&d.rack).or_default().0.is_none() {
                racks.entry(&d.rack).or_default().0 = Some(*k);
            } else {
                let item = self.item(*k);
                e.elements.push(item);
            }
        }
        for (rack, (owner, mut modules)) in racks {
            modules.sort_by_key(|k| (whole(&of(*k).position), *k));
            let mut element = match owner {
                Some(k) if !of(k).is_cpu && !of(k).head_station => self.item(k),
                // A CPU or head station that carries the rack is a module on it here.
                _ => {
                    let first = owner.unwrap_or_else(|| modules[0]);
                    let mut r = Element::new(
                        rack,
                        derived(&of(first).guid, &format!("rack {rack}")),
                        "DeviceItem",
                    );
                    r.attributes = vec![
                        Attribute::typed("PositionNumber", "xs:int", 0),
                        Attribute::typed("BuiltIn", "xs:boolean", false),
                        Attribute::text("TypeIdentifier", "System:Rack"),
                    ];
                    if let Some(k) = owner {
                        let item = self.item(k);
                        r.elements.push(item);
                    }
                    r
                }
            };
            for k in modules {
                let item = self.item(k);
                element.elements.push(item);
            }
            e.elements.push(element);
        }
        e
    }

    /// The device item of device `k` with its submodules, tags, interfaces and accessories.
    fn item(&mut self, k: usize) -> Element {
        let d = &self.model.devices[k];
        let x = &d.extras;
        let mut e = Element::new(self.name(k), d.guid.clone(), "DeviceItem");
        let description = match &d.identification {
            Some(
                Identification::DescriptionFile {
                    object_description, ..
                }
                | Identification::TypeDesignation {
                    object_description, ..
                },
            ) => object_description.as_str(),
            None => "",
        };
        let kind = if d.is_cpu {
            "CPU"
        } else if d.head_station {
            "HeadModule"
        } else {
            ""
        };
        e.attributes = filled([("TypeName", description), ("DeviceItemType", kind)]);
        if let Some(n) = whole(&d.position) {
            e.attributes
                .push(Attribute::typed("PositionNumber", "xs:int", n));
        }
        e.attributes
            .push(Attribute::typed("BuiltIn", "xs:boolean", false));
        let template = if self.options.configuration_values {
            filled([("TemplateIdentifier", x.template.as_str())])
        } else {
            Vec::new()
        };
        if d.identification.is_some() || !template.is_empty() {
            e.attributes.push(Attribute {
                value: d.identification.as_ref().map(type_identifier),
                data_type: "xs:string",
                ..Attribute::group("TypeIdentifier", template)
            });
        }
        e.attributes.extend(texts("Comment", &d.texts, self.lang));
        if self.since(Version::V1_1) {
            e.attributes
                .extend(filled([("Manufacturer", d.manufacturer.as_str())]));
        }
        if self.options.configuration_values && !x.configuration_values.is_empty() {
            e.attributes.push(Attribute {
                semantic: Some("ListType".into()),
                ..Attribute::group(
                    "CustomAttributes",
                    x.configuration_values
                        .iter()
                        .map(|(n, v)| Attribute::text(n, v))
                        .collect(),
                )
            });
        }
        e.attributes.extend(addresses(&d.inputs, &d.outputs));
        for (name, block, aspect) in DESIGNATIONS {
            if let Some((_, v)) = d.blocks.iter().find(|(b, _)| *b == block) {
                e.attributes.push(Attribute {
                    semantic: Some(format!("IEC:81346-1#{aspect}")),
                    ..Attribute::text(name, v)
                });
            }
        }
        self.safety(&mut e, &d.safety);
        let mut own = filled([
            ("DeviceTag", d.dt.as_str()),
            ("Rack", &d.rack),
            ("OnRack", &d.on_rack),
            ("Position", &d.position),
            ("LengthInputs", &d.inputs.length),
            ("LengthOutputs", &d.outputs.length),
        ]);
        if let Some(cpu) = &d.cpu {
            let short = cpu.rsplit('.').next().unwrap_or(cpu);
            own.push(Attribute::text("Cpu", short));
        }
        // PLC-004, PLC-049: the recommendation has no drives, so they are ours.
        if self.options.drives {
            own.extend(
                x.drives
                    .iter()
                    .enumerate()
                    .map(|(n, drive)| Attribute::text(&format!("Drive{}", n + 1), drive)),
            );
            own.extend(filled([("DriveDeviceType", x.drive_type.as_str())]));
        }
        e.attributes.push(Attribute::group(OWN, own));
        for sd in &x.subdevices {
            let item = self.subdevice(d, sd);
            e.elements.push(item);
        }
        self.channels(&mut e, d, 0);
        self.tags(&mut e, k);
        self.interfaces(&mut e, d, 0);
        if self.options.accessories {
            for a in &d.accessories {
                let mut i = Element::new(&a.part, a.guid.clone(), "DeviceItem");
                i.attributes = vec![
                    Attribute::text("DeviceItemType", "Accessory"),
                    Attribute::typed("BuiltIn", "xs:boolean", false),
                    Attribute::text(
                        "TypeIdentifier",
                        &format!("OrderNumber:{}", a.type_designation),
                    ),
                ];
                e.elements.push(i);
            }
        }
        if self.assign && self.since(Version::V1_1) && self.assigned(k).is_some() {
            e.interfaces.push(Interface::new(
                ASSIGNMENT,
                derived(&d.guid, ASSIGNMENT),
                ASSIGNMENT,
            ));
        }
        e
    }

    /// The safety addresses (PLC-023), from version 1.1 on.
    fn safety(&self, e: &mut Element, s: &Safety) {
        if s.is_empty() || !self.since(Version::V1_1) {
            return;
        }
        e.attributes
            .extend(filled(PROFISAFE_ATTRIBUTES.into_iter().zip(s.values())));
        e.roles.push(PROFISAFE.into());
    }

    /// A submodule (PLC-023): built in unless it has an identification of its own.
    fn subdevice(&mut self, d: &'a Device, sd: &Subdevice) -> Element {
        let name = [&sd.name, &sd.position]
            .into_iter()
            .find(|t| !t.is_empty())
            .cloned()
            .unwrap_or_else(|| sd.index.to_string());
        let id = derived(&d.guid, &format!("subdevice {}", sd.index));
        let mut e = Element::new(&name, id, "DeviceItem");
        let identification = if !sd.index_in_file.is_empty() {
            let file = match &d.identification {
                Some(Identification::DescriptionFile { file, .. }) => file.clone(),
                _ => String::new(),
            };
            Some(Identification::DescriptionFile {
                file,
                object_description: String::new(),
                index: sd.index_in_file.clone(),
            })
        } else {
            (!sd.type_designation.is_empty()).then(|| Identification::TypeDesignation {
                designation: sd.type_designation.clone(),
                object_description: String::new(),
            })
        };
        e.attributes.push(Attribute::typed(
            "PositionNumber",
            "xs:int",
            whole(&sd.position).unwrap_or(sd.index.into()),
        ));
        e.attributes.push(Attribute::typed(
            "BuiltIn",
            "xs:boolean",
            identification.is_none(),
        ));
        if let Some(id) = &identification {
            e.attributes
                .push(Attribute::text("TypeIdentifier", &type_identifier(id)));
        }
        let area = |start: &str, length: &str| Area {
            start: start.into(),
            length: length.into(),
        };
        e.attributes.extend(addresses(
            &area(&sd.start_inputs, &sd.length_inputs),
            &area(&sd.start_outputs, &sd.length_outputs),
        ));
        self.safety(&mut e, &sd.safety);
        e.attributes.push(Attribute::group(
            OWN,
            filled([
                ("Subdevice", sd.index.to_string().as_str()),
                ("Name", &sd.name),
                ("Position", &sd.position),
                ("Type", &sd.type_designation),
                ("LengthInputs", &sd.length_inputs),
                ("LengthOutputs", &sd.length_outputs),
            ]),
        ));
        self.channels(&mut e, d, sd.index);
        self.interfaces(&mut e, d, sd.index);
        e
    }

    /// The channels of the card itself (`subdevice` 0) or of one of its submodules.
    fn channels(&self, e: &mut Element, d: &Device, subdevice: u16) {
        for p in d
            .points
            .iter()
            .filter(|p| slot(d, p.subdevice) == subdevice)
        {
            let digital = matches!(p.kind, Kind::DigitalInput | Kind::DigitalOutput);
            let mut i = Interface::new(&channel_name(p), p.guid.clone(), "Channel");
            i.attributes = vec![
                Attribute::text("Type", if digital { "Digital" } else { "Analog" }),
                Attribute::text("IoType", io_type(p.kind)),
                Attribute::typed("Number", "xs:int", p.number),
                Attribute::typed("Length", "xs:int", if digital { 1 } else { 16 }),
            ];
            let mut own = filled([
                ("Plug", p.plug.as_str()),
                ("Designation", &p.designation),
                ("Channel", &p.channel),
                ("Address", &p.address),
                ("DataType", &p.data_type),
                ("UdtName", &p.udt_name),
                ("UdtDataType", &p.udt_type),
            ]);
            if p.subdevice > 0 {
                own.push(Attribute::text("Subdevice", &p.subdevice.to_string()));
            }
            own.extend(texts("Comment", &p.texts, self.lang));
            i.attributes.push(Attribute::group(OWN, own));
            e.interfaces.push(i);
        }
    }

    /// The tag table of CPU `k`: a tag for each symbolic address of the points it processes,
    /// linked to their channels, and its free ones (PLC-044). A card whose CPU is not in the
    /// file has the tags of its own points.
    fn tags(&mut self, e: &mut Element, k: usize) {
        let model = self.model;
        let d = &model.devices[k];
        // The points whose tags lie here, with the element holding their channel.
        let mut points: Vec<(&Point, String)> = Vec::new();
        for n in &self.devices {
            let m = &model.devices[*n];
            let host = m.cpu.as_deref().and_then(|c| self.cpu(c)).unwrap_or(*n);
            if host == k {
                points.extend(m.points.iter().map(|p| {
                    let element = match slot(m, p.subdevice) {
                        0 => m.guid.clone(),
                        s => derived(&m.guid, &format!("subdevice {s}")),
                    };
                    (p, element)
                }));
            }
        }
        let mut table = Element::new("Tags", derived(&d.guid, "tag table"), "TagTable");
        table
            .attributes
            .push(Attribute::typed("AssignToDefault", "xs:boolean", true));
        let structured = self.since(Version::V1_3);
        // Channels with one symbolic address share its tag: by the name and data type of its
        // user-defined type and the address there.
        type Tag<'t> = (&'t str, &'t str, String);
        let mut tags: BTreeMap<Tag, Vec<(&Point, String)>> = BTreeMap::new();
        for (p, element) in points {
            if p.symbolic.is_empty() {
                continue;
            }
            let key = if structured && !p.udt_name.is_empty() {
                (p.udt_name.as_str(), p.udt_type.as_str(), p.symbolic.clone())
            } else {
                ("", "", p.full_symbolic())
            };
            tags.entry(key).or_default().push((p, element));
        }
        let mut complex: BTreeMap<(&str, &str), Element> = BTreeMap::new();
        for ((udt, udt_type, name), points) in tags {
            let (first, _) = &points[0];
            let mut tag = Interface::new(&name, derived(&first.guid, "tag"), "Tag");
            tag.attributes = filled([
                ("DataType", first.data_type.as_str()),
                ("IoType", io_type(first.kind)),
                ("LogicalAddress", logical_address(&first.address)),
            ]);
            tag.attributes
                .extend(texts("Comment", &first.texts, self.lang));
            let holder = if udt.is_empty() {
                &mut table
            } else {
                complex.entry((udt, udt_type)).or_insert_with(|| {
                    let id = derived(&d.guid, &format!("tag {udt}"));
                    let mut c = Element::new(udt, id, "ComplexTag");
                    c.attributes = filled([("DataType", udt_type)]);
                    c
                })
            };
            let at = end(&holder.id, &name);
            holder.interfaces.push(tag);
            for (p, element) in points {
                self.links
                    .push(Link(end(&element, &channel_name(p)), at.clone()));
            }
        }
        table.elements.extend(complex.into_values());
        if d.is_cpu {
            for f in model.free.iter().filter(|f| Some(&f.cpu) == d.cpu.as_ref()) {
                // A point has it already: one name is one tag.
                if table.interfaces.iter().any(|t| t.name == f.symbolic) {
                    continue;
                }
                let mut tag = Interface::new(&f.symbolic, f.guid.clone(), "Tag");
                let io = match f.address.trim_start_matches('%').chars().next() {
                    Some('I' | 'E') => "Input",
                    Some('Q' | 'A') => "Output",
                    _ => "",
                };
                tag.attributes = filled([
                    ("DataType", f.data_type.as_str()),
                    ("IoType", io),
                    ("LogicalAddress", logical_address(&f.address)),
                ]);
                tag.attributes.extend(texts("Comment", &f.texts, self.lang));
                tag.attributes.push(Attribute::group(
                    OWN,
                    filled([("Address", f.address.as_str())]),
                ));
                table.interfaces.push(tag);
            }
        }
        if !table.interfaces.is_empty() || !table.elements.is_empty() {
            e.elements.push(table);
        }
    }

    /// The communication interfaces of the card itself or of one of its submodules: the
    /// Ethernet ports of one interface together, any other port as an interface of its own.
    fn interfaces(&mut self, e: &mut Element, d: &'a Device, subdevice: u16) {
        for (n, ports) in interface_groups(d).into_iter().enumerate() {
            let first = ports[0];
            if slot(d, first.subdevice) != subdevice {
                continue;
            }
            let label = [first.interface.as_str(), &first.plug]
                .into_iter()
                .find(|t| !t.is_empty())
                .map_or_else(|| format!("Interface_{}", n + 1), str::to_string);
            let with_ports = self.has_port_elements(first);
            let id = interface_id(first, with_ports);
            let mut i = Element::new(&label, id.clone(), "CommunicationInterface");
            i.attributes = vec![
                Attribute::typed("BuiltIn", "xs:boolean", true),
                Attribute::text("Label", &label),
                Attribute::text("Type", &network_type(first)),
            ];
            if with_ports {
                for (m, p) in ports.iter().enumerate() {
                    let label = if p.plug.is_empty() {
                        format!("Port_{}", m + 1)
                    } else {
                        p.plug.clone()
                    };
                    let mut port = Element::new(&label, p.guid.clone(), "CommunicationPort");
                    port.attributes = vec![
                        Attribute::typed("BuiltIn", "xs:boolean", true),
                        Attribute::text("Label", &label),
                        port_data(p),
                    ];
                    port.interfaces.push(Interface::new(
                        PORT_INTERFACE,
                        derived(&p.guid, "port"),
                        PORT_INTERFACE,
                    ));
                    i.elements.push(port);
                }
            } else {
                i.attributes.push(port_data(first));
            }
            if first.bus.forms_network() {
                self.nodes(&mut i, &ports);
                self.io_systems(&mut i, &ports);
            }
            e.elements.push(i);
        }
    }

    /// Whether the recommendation has ports for the interface of `p`: Ethernet's, and from
    /// version 1.1 on those of the systems connected port to port.
    fn has_port_elements(&self, p: &Port) -> bool {
        p.bus.is_ethernet() || (!p.bus.forms_network() && self.since(Version::V1_1))
    }

    /// The nodes of an interface, one for each physical network its ports lie in.
    fn nodes(&mut self, i: &mut Element, ports: &[&Port]) {
        let mut networks: Vec<&str> = Vec::new();
        for p in ports {
            if !p.physical_network.is_empty() && !networks.contains(&p.physical_network.as_str()) {
                networks.push(&p.physical_network);
            }
        }
        if networks.is_empty() {
            networks.push("");
        }
        for (n, network) in networks.into_iter().enumerate() {
            let on: Vec<&&Port> = ports
                .iter()
                .filter(|p| network.is_empty() || p.physical_network == network)
                .collect();
            let address = on
                .iter()
                .map(|p| p.bus_id.as_str())
                .find(|t| !t.is_empty())
                .unwrap_or("");
            let id = derived(&on[0].guid, "node");
            let mut node = Element::new(&format!("Node_{}", n + 1), id.clone(), "Node");
            node.attributes = vec![
                Attribute::text("Type", &network_type(on[0])),
                Attribute::text("NetworkAddress", address),
            ];
            node.interfaces
                .push(Interface::end_point(NODE_END, derived(&id, NODE_END)));
            i.elements.push(node);
            if !network.is_empty() {
                let subnet = self.subnet_id(network);
                self.links
                    .push(Link(end(&subnet, SUBNET_END), end(&id, NODE_END)));
            }
        }
    }

    fn subnet_id(&self, network: &str) -> String {
        derived(
            &derived("project", &self.model.project),
            &format!("subnet {network}"),
        )
    }

    /// The logical network of a master is its I/O system, the slaves linked to it.
    fn io_systems(&mut self, i: &mut Element, ports: &[&Port]) {
        let mut linked = Vec::new();
        for p in ports {
            if p.logical_network.is_empty()
                || !(p.bus.is_ethernet() || p.bus == BusSystem::Profibus)
            {
                continue;
            }
            let Some((number, master)) = self.master(&p.logical_network) else {
                continue;
            };
            let system = derived(&master.guid, "io system");
            if master.function == p.function {
                let mut e = Element::new(&p.logical_network, system.clone(), "IoSystem");
                e.attributes = vec![Attribute::typed("Number", "xs:int", number)];
                e.interfaces.push(Interface::end_point(
                    IO_SYSTEM_END,
                    derived(&system, IO_SYSTEM_END),
                ));
                i.elements.push(e);
            } else if !p.master && !linked.contains(&system) {
                if linked.is_empty() {
                    i.interfaces.push(Interface::end_point(
                        INTERFACE_END,
                        derived(&i.id, INTERFACE_END),
                    ));
                }
                self.links
                    .push(Link(end(&system, IO_SYSTEM_END), end(&i.id, INTERFACE_END)));
                linked.push(system);
            }
        }
    }

    /// The first written master port of logical network `name` and its number among the
    /// masters.
    fn master(&self, name: &str) -> Option<(usize, &'a Port)> {
        self.ports()
            .filter(|(_, p)| p.master)
            .enumerate()
            .find(|(_, (_, p))| p.logical_network == name)
            .map(|(k, (_, p))| (k + 1, p))
    }

    fn ports(&self) -> impl Iterator<Item = (&'a Device, &'a Port)> + '_ {
        self.devices
            .iter()
            .map(|k| &self.model.devices[*k])
            .flat_map(|d| d.ports.iter().map(move |p| (d, p)))
    }

    fn subnets(&self, project: &mut Element) {
        for net in &self.model.networks {
            let Some((_, first)) = self
                .ports()
                .find(|(_, p)| net.ports.contains(&p.function) && p.bus.forms_network())
            else {
                continue;
            };
            let id = self.subnet_id(&net.name);
            let mut e = Element::new(&net.name, id.clone(), "Subnet");
            let logical = net
                .logical
                .iter()
                .enumerate()
                .map(|(k, l)| Attribute::text(&format!("LogicalNetwork{}", k + 1), l));
            e.attributes = vec![
                Attribute::text("Type", &network_type(first)),
                Attribute::group(OWN, logical.collect()),
            ];
            e.interfaces
                .push(Interface::end_point(SUBNET_END, derived(&id, SUBNET_END)));
            project.elements.push(e);
        }
    }

    /// Which port connects to which (PLC-046).
    fn port_links(&mut self) {
        if !self.options.port_interconnection {
            return;
        }
        let ports: BTreeMap<_, _> = self
            .ports()
            .filter(|(_, p)| self.has_port_elements(p))
            .map(|(_, p)| (p.function, p))
            .collect();
        for (a, b) in &self.model.links {
            if let (Some(a), Some(b)) = (ports.get(a), ports.get(b)) {
                self.links.push(Link(
                    end(&a.guid, PORT_INTERFACE),
                    end(&b.guid, PORT_INTERFACE),
                ));
            }
        }
    }

    /// The CPU a module is assigned to (1.1): the module itself when it is that CPU.
    fn assigned(&self, k: usize) -> Option<usize> {
        self.cpu(self.model.devices[k].cpu.as_deref()?)
    }

    fn module_links(&mut self) {
        if !self.assign || !self.since(Version::V1_1) {
            return;
        }
        for k in self.devices.clone() {
            if let Some(cpu) = self.assigned(k).filter(|cpu| *cpu != k) {
                self.links.push(Link(
                    end(&self.model.devices[cpu].guid, ASSIGNMENT),
                    end(&self.model.devices[k].guid, ASSIGNMENT),
                ));
            }
        }
    }

    /// TRM-001: the terminal strips wired to the exchanged points, which the recommendation
    /// has no role for.
    fn strips(&self, project: &mut Element) {
        if self.devices.len() < self.model.devices.len() {
            return;
        }
        let base = derived("project", &self.model.project);
        for s in &self.model.strips {
            let id = derived(&base, &format!("strip {}", s.dt));
            let mut e = Element::new(&s.dt, id.clone(), "");
            e.roles = vec!["AutomationMLBaseRoleClassLib/AutomationMLBaseRole/Resource".into()];
            e.attributes.push(Attribute::group(
                OWN,
                filled([("TerminalStrip", s.dt.as_str())]),
            ));
            e.interfaces = s
                .terminals
                .iter()
                .map(|t| Interface {
                    class: "AutomationMLInterfaceClassLib/AutomationMLBaseInterface".into(),
                    ..Interface::new(t, derived(&id, &format!("terminal {t}")), "")
                })
                .collect();
            project.elements.push(e);
        }
    }
}

/// The submodule a point or port naming `subdevice` lies in: the card for one it lacks.
fn slot(d: &Device, subdevice: u16) -> u16 {
    if d.extras.subdevices.iter().any(|s| s.index == subdevice) {
        subdevice
    } else {
        0
    }
}

fn channel_name(p: &Point) -> String {
    let kind = match p.kind {
        Kind::DigitalOutput => "DO",
        Kind::AnalogInput => "AI",
        Kind::AnalogOutput => "AO",
        _ => "DI",
    };
    format!("Channel_{kind}_{}", p.number)
}

/// The id of the interface of port `p`: the port's own where it stands for the port.
fn interface_id(p: &Port, with_ports: bool) -> String {
    if with_ports {
        derived(&p.guid, "interface")
    } else {
        p.guid.clone()
    }
}

fn interface_groups(d: &Device) -> Vec<Vec<&Port>> {
    let mut groups: Vec<Vec<&Port>> = Vec::new();
    for p in &d.ports {
        let same = groups.iter_mut().find(|g| {
            let q = g[0];
            p.bus.is_ethernet()
                && q.bus.is_ethernet()
                && !p.interface.is_empty()
                && q.interface == p.interface
                && slot(d, q.subdevice) == slot(d, p.subdevice)
        });
        match same {
            Some(g) => g.push(p),
            None => groups.push(vec![p]),
        }
    }
    groups
}

/// What the recommendation cannot say about port `p`: its exact bus system, and which of an
/// interface's ports has which network data.
fn port_data(p: &Port) -> Attribute {
    let bus = bus_name(p.bus, &p.other_bus);
    let mut own = filled([
        ("BusSystem", bus.as_str()),
        ("Interface", &p.interface),
        ("Plug", &p.plug),
        ("PhysicalNetwork", &p.physical_network),
        ("LogicalNetwork", &p.logical_network),
        ("Master", if p.master { "true" } else { "" }),
        ("BusId", &p.bus_id),
    ]);
    if p.subdevice > 0 {
        own.push(Attribute::text("Subdevice", &p.subdevice.to_string()));
    }
    Attribute::group(OWN, own)
}

/// The AutomationML file of `model` (PLC-041, PLC-044), written at `now` (seconds since the
/// Unix epoch): `names` are the module names in device order
/// ([`seized_core::plc_exchange::module_names`]); `stations` limits the file to those station
/// IDs (the per-station files of the classic tool), every station when empty.
pub fn write(
    model: &Model,
    names: &[String],
    version: Version,
    options: Options,
    lang: &str,
    stations: &[&str],
    now: i64,
) -> String {
    let devices: Vec<usize> = (0..model.devices.len())
        .filter(|k| stations.is_empty() || stations.contains(&model.devices[*k].station.as_str()))
        .collect();
    let mut w = Writer {
        assign: devices.iter().filter(|k| model.devices[**k].is_cpu).count() > 1,
        model,
        names,
        version,
        options: options.effective(version),
        lang,
        devices,
        links: Vec::new(),
    };
    let project = w.project();
    let (y, m, d, h, min, s) = seized_core::datetime::utc(now);
    let program = env!("CARGO_PKG_VERSION");
    let title = esc(&model.project);
    let mut out = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <CAEXFile xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" \
         xsi:noNamespaceSchemaLocation=\"CAEX_ClassModel_V2.15.xsd\" \
         FileName=\"{title}.aml\" SchemaVersion=\"2.15\">\n  \
         <AdditionalInformation>\n    <WriterHeader>\n      \
         <WriterName>Seized Schematic</WriterName>\n      \
         <WriterID>SeizedSchematic</WriterID>\n      \
         <WriterVendor>Seized Software</WriterVendor>\n      \
         <WriterVendorURL>https://seizedsoftware.com</WriterVendorURL>\n      \
         <WriterVersion>{program}</WriterVersion>\n      \
         <WriterRelease>{program}</WriterRelease>\n      \
         <LastWritingDateTime>{y:04}-{m:02}-{d:02}T{h:02}:{min:02}:{s:02}Z</LastWritingDateTime>\n      \
         <WriterProjectTitle>{title}</WriterProjectTitle>\n      \
         <WriterProjectID>{}</WriterProjectID>\n    \
         </WriterHeader>\n  </AdditionalInformation>\n  \
         <AdditionalInformation AutomationMLVersion=\"2.0\"/>\n  \
         <AdditionalInformation DocumentVersions=\"Recommendation\">\n    \
         <Document DocumentIdentifier=\"AR APC\" Version=\"{}.0\"/>\n  \
         </AdditionalInformation>\n  \
         <InstanceHierarchy Name=\"{title}\">\n",
        project.id,
        version.name()
    );
    project.write(&mut out, 4, &w.links);
    out.push_str("  </InstanceHierarchy>\n");
    out.push_str(LIBRARY);
    out.push_str("</CAEXFile>\n");
    out
}
