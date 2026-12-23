//! The reader: files after the recommendation, this application's and other tools', in CAEX
//! 2.15 and 3.0.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use roxmltree::{Node, NodeId};
use seized_core::object::ObjectId;
use seized_core::plc::{BusSystem, Kind, SUBDEVICES, Safety, Subdevice};
use seized_core::plc_exchange::{
    Accessory, Area, Device, FreeAddress, Identification, Model, Network, Point, Port,
    TerminalStrip,
};

use super::{DESIGNATIONS, OWN, PROFISAFE_ATTRIBUTES, bus_of, split_direction, whole};

type N<'a> = Node<'a, 'a>;

fn name<'a>(e: N<'a>) -> &'a str {
    e.attribute("Name").unwrap_or("")
}

fn id(e: N<'_>) -> String {
    e.attribute("ID")
        .unwrap_or("")
        .trim_matches(['{', '}'])
        .to_string()
}

fn elements<'a>(e: N<'a>) -> impl Iterator<Item = N<'a>> {
    e.children().filter(|c| c.named("InternalElement"))
}

fn interfaces<'a>(e: N<'a>) -> impl Iterator<Item = N<'a>> {
    e.children().filter(|c| c.named("ExternalInterface"))
}

/// Element names whatever their namespace: CAEX 2.15 has none, 3.0 its own.
trait Named {
    fn named(&self, name: &str) -> bool;
}

impl Named for N<'_> {
    fn named(&self, name: &str) -> bool {
        self.is_element() && self.tag_name().name() == name
    }
}

/// Whether element or interface `e` has role or class `role` of the recommendation.
fn is(e: N<'_>, role: &str) -> bool {
    let leaf = |path: Option<&str>| path.is_some_and(|p| p.rsplit('/').next() == Some(role));
    leaf(e.attribute("RefBaseClassPath"))
        || e.children().any(|c| {
            (c.named("SupportedRoleClass") && leaf(c.attribute("RefRoleClassPath")))
                || (c.named("RoleRequirements") && leaf(c.attribute("RefBaseRoleClassPath")))
        })
}

fn attribute<'a>(e: N<'a>, wanted: &str) -> Option<N<'a>> {
    e.children()
        .find(|c| c.named("Attribute") && name(*c) == wanted)
}

fn value(a: N<'_>) -> String {
    a.children()
        .find(|c| c.named("Value"))
        .and_then(|v| v.text())
        .unwrap_or("")
        .to_string()
}

fn get(e: N<'_>, wanted: &str) -> String {
    attribute(e, wanted).map(value).unwrap_or_default()
}

/// A multilingual text attribute: the main language's value plus the others.
fn texts(e: N<'_>, wanted: &str, lang: &str) -> BTreeMap<String, String> {
    let Some(a) = attribute(e, wanted) else {
        return BTreeMap::new();
    };
    let mut out: BTreeMap<String, String> = a
        .children()
        .filter(|c| c.named("Attribute"))
        .filter_map(|l| {
            let lang = name(l).strip_prefix("aml-lang=")?;
            Some((lang.replace('-', "_"), value(l)))
        })
        .filter(|(_, t)| !t.is_empty())
        .collect();
    let main = value(a);
    if !main.is_empty() {
        out.insert(lang.to_string(), main);
    }
    out
}

/// The values only this application writes ([`OWN`]); none in another tool's file.
#[derive(Clone, Copy)]
struct Own<'a>(Option<N<'a>>);

impl<'a> Own<'a> {
    fn of(e: N<'a>) -> Own<'a> {
        Own(attribute(e, OWN))
    }

    fn get(self, key: &str) -> String {
        self.0.map(|o| get(o, key)).unwrap_or_default()
    }

    /// The value for `key` where the recommendation says `standard`: that, unless this
    /// application wrote the element and left the value out because it is empty.
    fn or(self, key: &str, standard: String) -> String {
        let own = self.get(key);
        if self.0.is_some() && (own.is_empty() || standard.is_empty()) {
            own
        } else {
            standard
        }
    }

    fn subdevice(self) -> u16 {
        self.get("Subdevice").parse().unwrap_or(0)
    }
}

/// The identification a type identifier stands for (PLC-039): a description file with the
/// index in it, or an order number; none for a system type such as a rack.
fn identification(type_identifier: &str, description: &str, own: bool) -> Option<Identification> {
    let (kind, rest) = type_identifier
        .split_once(':')
        .unwrap_or(("OrderNumber", type_identifier));
    let object_description = description.to_string();
    match kind {
        "GSD" => {
            let (file, index) = rest.split_once('/').unwrap_or((rest, ""));
            Some(Identification::DescriptionFile {
                file: file.to_string(),
                object_description,
                index: index.to_string(),
            })
        }
        "System" => None,
        _ if rest.is_empty() && description.is_empty() => None,
        _ => {
            // Other tools append the firmware version: `6ES7 512-1CK01-0AB0/V2.1`.
            let designation = match rest.rsplit_once("/V") {
                Some((d, v)) if !own && v.starts_with(|c: char| c.is_ascii_digit()) => d,
                _ => rest,
            };
            Some(Identification::TypeDesignation {
                designation: designation.to_string(),
                object_description,
            })
        }
    }
}

/// The input and output areas of an item.
fn areas(e: N<'_>, own: Own<'_>) -> [Area; 2] {
    let mut out = [Area::default(), Area::default()];
    if let Some(list) = attribute(e, "Address") {
        for a in list.children().filter(|c| c.named("Attribute")) {
            let k = usize::from(get(a, "IoType") == "Output");
            out[k] = Area {
                start: get(a, "StartAddress"),
                length: get(a, "Length"),
            };
        }
    }
    for (area, key) in out.iter_mut().zip(["LengthInputs", "LengthOutputs"]) {
        area.length = own.or(key, std::mem::take(&mut area.length));
    }
    out
}

fn safety(e: N<'_>) -> Safety {
    let [source, target, lower, upper] = PROFISAFE_ATTRIBUTES.map(|k| get(e, k));
    Safety {
        source,
        target,
        lower,
        upper,
    }
}

struct Reader<'a> {
    lang: &'a str,
    /// The interfaces each interface is linked to.
    links: HashMap<NodeId, Vec<N<'a>>>,
    model: Model,
    /// The device each device item is, as an index into the model's.
    items: HashMap<NodeId, usize>,
    /// The port of each communication port interface.
    ends: HashMap<NodeId, ObjectId>,
    networks: BTreeMap<String, Network>,
}

/// The links of the file: `element id:interface name` in CAEX 2.15, the interface's id in 3.0.
fn links<'a>(hierarchy: N<'a>) -> HashMap<NodeId, Vec<N<'a>>> {
    let by_id: HashMap<String, N<'a>> = hierarchy
        .descendants()
        .filter(|n| n.named("InternalElement") || n.named("ExternalInterface"))
        .filter(|n| n.has_attribute("ID"))
        .map(|n| (id(n), n))
        .collect();
    let find = |side: &str| -> Option<N<'a>> {
        let bare = side.trim_matches(['{', '}']);
        if let Some(n) = by_id.get(bare) {
            return Some(*n);
        }
        let (element, interface) = side.split_once(':')?;
        interfaces(*by_id.get(element.trim_matches(['{', '}']))?).find(|i| name(*i) == interface)
    };
    let mut out: HashMap<NodeId, Vec<N<'a>>> = HashMap::new();
    for l in hierarchy.descendants().filter(|n| n.named("InternalLink")) {
        let side = |k: &str| l.attribute(k).and_then(find);
        if let (Some(a), Some(b)) = (side("RefPartnerSideA"), side("RefPartnerSideB")) {
            out.entry(a.id()).or_default().push(b);
            out.entry(b.id()).or_default().push(a);
        }
    }
    out
}

impl<'a> Reader<'a> {
    fn linked(&self, i: N<'a>) -> impl Iterator<Item = N<'a>> + use<'a> {
        self.links
            .get(&i.id())
            .cloned()
            .unwrap_or_default()
            .into_iter()
    }

    /// The device items below `e`: `rack` is the rack they sit on.
    fn station_items(&mut self, e: N<'a>, station: &str, template: &str, rack: &str) {
        let items: Vec<N<'a>> = elements(e)
            .filter(|i| is(*i, "DeviceItem") && !self.is_accessory(*i))
            .collect();
        for i in items {
            let modules = || elements(i).filter(|m| self.is_module(*m));
            if self.is_bare_rack(i) {
                self.station_items(i, station, template, name(i));
                continue;
            }
            let head = matches!(get(i, "DeviceItemType").as_str(), "CPU" | "HeadModule");
            // Another tool's rack is an item with modules that is no CPU or head station; a
            // head on a rack that is no product of its own carries the rack here.
            let own_rack = if (!head && modules().next().is_some()) || (head && rack.is_empty()) {
                name(i).to_string()
            } else if head && self.is_bare_rack(e) {
                rack.to_string()
            } else {
                String::new()
            };
            let on_rack = if own_rack.is_empty() { rack } else { "" };
            self.device(i, station, template, &own_rack, on_rack);
            let below = if own_rack.is_empty() {
                on_rack.to_string()
            } else {
                own_rack
            };
            self.modules(i, station, template, &below);
        }
    }

    /// The modules plugged into item `e`, which is a device itself.
    fn modules(&mut self, e: N<'a>, station: &str, template: &str, rack: &str) {
        let items: Vec<N<'a>> = elements(e).filter(|m| self.is_module(*m)).collect();
        for m in items {
            self.device(m, station, template, "", rack);
            self.modules(m, station, template, rack);
        }
    }

    /// Whether item `e` is a rack that is no product: another tool gives it a `System:` type
    /// or none, and modules.
    fn is_bare_rack(&self, e: N<'a>) -> bool {
        let t = get(e, "TypeIdentifier");
        is(e, "DeviceItem")
            && (t.starts_with("System:") || (t.is_empty() && Own::of(e).0.is_none()))
            && !matches!(get(e, "DeviceItemType").as_str(), "CPU" | "HeadModule")
            && elements(e).any(|m| self.is_module(m))
    }

    fn is_accessory(&self, e: N<'a>) -> bool {
        get(e, "DeviceItemType") == "Accessory"
    }

    /// Whether item `e` is a module of its own, not a part of the one it lies in.
    fn is_module(&self, e: N<'a>) -> bool {
        is(e, "DeviceItem")
            && !self.is_accessory(e)
            && Own::of(e).subdevice() == 0
            && !matches!(get(e, "BuiltIn").as_str(), "true" | "1")
    }

    fn device(&mut self, e: N<'a>, station: &str, template: &str, rack: &str, on_rack: &str) {
        let own = Own::of(e);
        let written = own.0.is_some();
        let dt = {
            let t = own.get("DeviceTag");
            if written {
                t
            } else {
                DESIGNATIONS
                    .iter()
                    .map(|(k, _, sign)| (sign, get(e, k)))
                    .filter(|(_, v)| !v.is_empty())
                    .map(|(sign, v)| format!("{sign}{}", v.trim_start_matches(sign)))
                    .collect()
            }
        };
        let kind = get(e, "DeviceItemType");
        let [inputs, outputs] = areas(e, own);
        let position = get(e, "PositionNumber");
        let mut d = Device {
            card: ObjectId::new(),
            guid: id(e),
            dt,
            name: name(e).to_string(),
            station: station.to_string(),
            // Its short name; the full one once every device is known.
            cpu: Some(own.get("Cpu")).filter(|c| !c.is_empty()),
            is_cpu: kind == "CPU",
            head_station: kind == "HeadModule",
            manufacturer: get(e, "Manufacturer"),
            inputs,
            outputs,
            safety: safety(e),
            rack: if written {
                own.get("Rack")
            } else {
                rack.to_string()
            },
            on_rack: if written {
                own.get("OnRack")
            } else {
                on_rack.to_string()
            },
            position: if written && whole(&own.get("Position")) == whole(&position) {
                own.get("Position")
            } else if rack.is_empty() {
                position
            } else {
                String::new()
            },
            identification: identification(&get(e, "TypeIdentifier"), &get(e, "TypeName"), written),
            texts: texts(e, "Comment", self.lang),
            ..Device::default()
        };
        d.accessories = elements(e)
            .filter(|a| is(*a, "DeviceItem") && self.is_accessory(*a))
            .filter_map(|a| {
                match identification(&get(a, "TypeIdentifier"), "", Own::of(e).0.is_some())? {
                    Identification::TypeDesignation { designation, .. } => Some(Accessory {
                        reference: ObjectId::new(),
                        guid: id(a),
                        part: name(a).to_string(),
                        type_designation: designation,
                    }),
                    Identification::DescriptionFile { .. } => None,
                }
            })
            .collect();
        let x = &mut d.extras;
        x.drives = (1..)
            .map(|k| own.get(&format!("Drive{k}")))
            .take_while(|v| !v.is_empty())
            .collect();
        x.drive_type = own.get("DriveDeviceType");
        x.template = attribute(e, "TypeIdentifier")
            .map(|t| get(t, "TemplateIdentifier"))
            .unwrap_or_default();
        if d.is_cpu || d.head_station {
            x.station_template = template.to_string();
        }
        if let Some(list) = attribute(e, "CustomAttributes") {
            x.configuration_values = list
                .children()
                .filter(|c| c.named("Attribute"))
                .map(|a| (name(a).to_string(), value(a)))
                .collect();
        }
        self.contents(&mut d, e, 0);
        self.items.insert(e.id(), self.model.devices.len());
        self.model.devices.push(d);
    }

    /// The channels, interfaces and submodules of item `e`, part `subdevice` of device `d`.
    fn contents(&mut self, d: &mut Device, e: N<'a>, subdevice: u16) {
        for i in interfaces(e).filter(|i| is(*i, "Channel")) {
            let p = self.channel(i, subdevice);
            d.points.push(p);
        }
        for i in elements(e) {
            if is(i, "CommunicationInterface") {
                self.interface(d, i, subdevice);
            } else if is(i, "DeviceItem") && !self.is_accessory(i) && !self.is_module(i) {
                let slot = self.submodule(d, i).unwrap_or(subdevice);
                self.items.insert(i.id(), self.model.devices.len());
                self.contents(d, i, slot);
            }
        }
    }

    /// The slot of submodule `e` in device `d`: none for one with neither data nor channels,
    /// nor when all slots are taken.
    fn submodule(&self, d: &mut Device, e: N<'a>) -> Option<u16> {
        let own = Own::of(e);
        let [inputs, outputs] = areas(e, own);
        let type_identifier = get(e, "TypeIdentifier");
        let used = own.0.is_some()
            || !inputs.start.is_empty()
            || !outputs.start.is_empty()
            || interfaces(e).any(|i| is(i, "Channel"));
        let index = match own.subdevice() {
            0 => (1..=SUBDEVICES)
                .find(|k| d.extras.subdevices.iter().all(|s| s.index != *k))
                .filter(|_| used)?,
            k => k,
        };
        let (type_designation, index_in_file) =
            match identification(&type_identifier, "", own.0.is_some()) {
                Some(Identification::TypeDesignation { designation, .. }) => {
                    (designation, String::new())
                }
                // Both can be entered; the file's index is the one the exchange writes.
                Some(Identification::DescriptionFile { index, .. }) => (own.get("Type"), index),
                None => Default::default(),
            };
        d.extras.subdevices.push(Subdevice {
            index,
            name: own.or("Name", name(e).to_string()),
            position: if own.0.is_some() {
                own.get("Position")
            } else {
                get(e, "PositionNumber")
            },
            start_inputs: inputs.start,
            start_outputs: outputs.start,
            length_inputs: inputs.length,
            length_outputs: outputs.length,
            type_designation,
            index_in_file,
            safety: safety(e),
        });
        Some(index)
    }

    fn channel(&self, i: N<'a>, subdevice: u16) -> Point {
        let own = Own::of(i);
        let kind = match (get(i, "Type").as_str(), get(i, "IoType").as_str()) {
            ("Analog", "Output") => Kind::AnalogOutput,
            ("Analog", _) => Kind::AnalogInput,
            (_, "Output") => Kind::DigitalOutput,
            _ => Kind::DigitalInput,
        };
        let mut p = Point {
            function: ObjectId::new(),
            guid: id(i),
            kind,
            plug: own.get("Plug"),
            designation: own.get("Designation"),
            channel: own.get("Channel"),
            number: get(i, "Number").parse().unwrap_or(0),
            address: own.get("Address"),
            symbolic: String::new(),
            udt_name: own.get("UdtName"),
            udt_type: own.get("UdtDataType"),
            data_type: own.get("DataType"),
            texts: own
                .0
                .map(|o| texts(o, "Comment", self.lang))
                .unwrap_or_default(),
            subdevice: own.subdevice().max(subdevice),
        };
        let Some(tag) = self.linked(i).find(|t| is(*t, "Tag")) else {
            return p;
        };
        let holder = tag.parent_element().filter(|h| is(*h, "ComplexTag"));
        let tag_name = name(tag);
        match holder {
            Some(h) => {
                p.udt_name = name(h).to_string();
                p.udt_type = get(h, "DataType");
                p.symbolic = tag_name.to_string();
            }
            // Before 1.3 the tag has the full name.
            None => {
                let prefix = format!("{}.", p.udt_name);
                p.symbolic = match tag_name.strip_prefix(&prefix) {
                    Some(rest) if !p.udt_name.is_empty() => rest.to_string(),
                    _ => tag_name.to_string(),
                };
            }
        }
        let shared = self.linked(tag).filter(|c| is(*c, "Channel")).count() > 1;
        // Channels sharing a tag have their own addresses and texts, which it cannot give.
        if !shared || own.0.is_none() {
            p.address = tag_address(tag, &p.address);
            p.data_type = own.or("DataType", get(tag, "DataType"));
            p.texts = texts(tag, "Comment", self.lang);
        }
        p
    }

    /// The ports of communication interface `i`.
    fn interface(&mut self, d: &mut Device, i: N<'a>, subdevice: u16) {
        let ends: Vec<N<'a>> = interfaces(i).collect();
        // The I/O system it is in, or the one it is master of.
        let master = elements(i).find(|s| is(*s, "IoSystem"));
        let slave = ends
            .iter()
            .flat_map(|e| self.linked(*e))
            .filter_map(|e| e.parent_element())
            .find(|s| is(*s, "IoSystem"));
        // Its nodes: the subnet's name and the address there.
        let nodes: Vec<(String, String)> = elements(i)
            .filter(|n| is(*n, "Node"))
            .map(|n| {
                let subnet = interfaces(n)
                    .flat_map(|e| self.linked(e))
                    .filter_map(|e| e.parent_element())
                    .find(|s| is(*s, "Subnet"))
                    .map(|s| name(s).to_string())
                    .unwrap_or_default();
                (subnet, get(n, "NetworkAddress"))
            })
            .collect();
        let bus = bus_of_type(&get(i, "Type"), master.or(slave).is_some());
        let elements: Vec<N<'a>> = elements(i)
            .filter(|p| is(*p, "CommunicationPort"))
            .collect();
        let sources = if elements.is_empty() {
            vec![(i, String::new())]
        } else {
            elements.into_iter().map(|p| (p, get(p, "Label"))).collect()
        };
        for (e, label) in sources {
            let own = Own::of(e);
            let (bus, other_bus) = match own.get("BusSystem").as_str() {
                "" => bus.clone(),
                b => bus_of(b),
            };
            let node = match nodes.as_slice() {
                [one] => one.clone(),
                several => {
                    let mine = own.get("PhysicalNetwork");
                    several
                        .iter()
                        .find(|(s, _)| *s == mine)
                        .cloned()
                        .unwrap_or_default()
                }
            };
            let system = master.or(slave).map(|s| name(s).to_string());
            let p = Port {
                function: ObjectId::new(),
                guid: id(e),
                bus,
                other_bus,
                interface: own.or("Interface", get(i, "Label")),
                plug: own.or("Plug", label),
                physical_network: own.or("PhysicalNetwork", node.0),
                logical_network: own.or("LogicalNetwork", system.unwrap_or_default()),
                master: if own.0.is_some() {
                    own.get("Master") == "true"
                } else {
                    master.is_some()
                },
                bus_id: own.or("BusId", node.1),
                subdevice: own.subdevice().max(subdevice),
            };
            if !p.physical_network.is_empty() {
                let net = self.networks.entry(p.physical_network.clone()).or_default();
                net.name.clone_from(&p.physical_network);
                net.ports.push(p.function);
                if !p.logical_network.is_empty() {
                    net.logical.insert(p.logical_network.clone());
                }
            }
            for end in interfaces(e) {
                self.ends.insert(end.id(), p.function);
            }
            d.ports.push(p);
        }
    }

    /// The device an element lies in.
    fn device_around(&self, e: N<'a>) -> Option<usize> {
        e.ancestors().find_map(|a| self.items.get(&a.id()).copied())
    }

    /// The CPU of every device, by full name (PLC-001): assigned by a link, by the tags of its
    /// channels, or the only one of its station.
    fn cpus(&mut self, hierarchy: N<'a>) {
        let full = |d: &Device, short: &str| {
            seized_core::plc::full_cpu_name(&self.model.project, &d.station, short)
        };
        let names: Vec<Option<String>> = self
            .model
            .devices
            .iter()
            .map(|d| {
                d.is_cpu.then(|| {
                    let short = d.cpu.clone().unwrap_or_else(|| d.name.replace('.', "_"));
                    full(d, &short)
                })
            })
            .collect();
        let mut found: BTreeMap<usize, String> = BTreeMap::new();
        for i in hierarchy
            .descendants()
            .filter(|n| n.named("ExternalInterface"))
        {
            let assignment = is(i, "ModuleAssignment");
            if !assignment && !is(i, "Channel") {
                continue;
            }
            let Some(k) = self.device_around(i) else {
                continue;
            };
            for other in self.linked(i) {
                if let Some(cpu) = self
                    .device_around(other)
                    .filter(|o| *o != k)
                    .and_then(|o| names[o].clone())
                {
                    // The assignment itself wins over what the tags tell.
                    if assignment || !found.contains_key(&k) {
                        found.insert(k, cpu);
                    }
                }
            }
        }
        let of_station = |d: &Device| {
            let mut cpus = self
                .model
                .devices
                .iter()
                .zip(&names)
                .filter(|(o, n)| n.is_some() && o.station == d.station);
            match (cpus.next(), cpus.next()) {
                (Some((_, n)), None) => n.clone(),
                _ => None,
            }
        };
        let cpus: Vec<Option<String>> = self
            .model
            .devices
            .iter()
            .enumerate()
            .map(|(k, d)| {
                names[k]
                    .clone()
                    .or_else(|| found.get(&k).cloned())
                    .or_else(|| d.cpu.as_ref().map(|short| full(d, short)))
                    .or_else(|| of_station(d))
            })
            .collect();
        for (d, cpu) in self.model.devices.iter_mut().zip(cpus) {
            d.cpu = cpu;
        }
    }

    /// The tags no channel is linked to: free symbolic addresses (PLC-044).
    fn free(&mut self, hierarchy: N<'a>) {
        for tag in hierarchy
            .descendants()
            .filter(|n| n.named("ExternalInterface") && is(*n, "Tag"))
        {
            if self.linked(tag).any(|c| is(c, "Channel")) {
                continue;
            }
            let Some(cpu) = self
                .device_around(tag)
                .and_then(|k| self.model.devices[k].cpu.clone())
            else {
                continue;
            };
            let holder = tag.parent_element().filter(|h| is(*h, "ComplexTag"));
            self.model.free.push(FreeAddress {
                entry: ObjectId::new(),
                guid: id(tag),
                cpu,
                address: tag_address(tag, &Own::of(tag).get("Address")),
                symbolic: seized_core::plc_symbolic::full(holder.map_or("", name), name(tag)),
                data_type: get(tag, "DataType"),
                texts: texts(tag, "Comment", self.lang),
            });
        }
    }
}

/// The address of `tag`: `own` while the tag still has its logical address, else with the
/// letters of `own` or of the tag's direction before it.
fn tag_address(tag: N<'_>, own: &str) -> String {
    let logical = get(tag, "LogicalAddress");
    let (letters, rest) = split_direction(&logical);
    if rest.is_empty() || split_direction(own).1 == rest {
        return own.to_string();
    }
    let direction = match (split_direction(own).0, get(tag, "IoType").as_str()) {
        ("", _) if !letters.is_empty() => letters.trim_start_matches('%'),
        ("", "Input") => "I",
        ("", "Output") => "Q",
        (own, _) => own,
    };
    format!("{direction}{rest}")
}

/// The bus system of a network type the recommendation names; an Ethernet interface in an I/O
/// system is a PROFINET one.
fn bus_of_type(name: &str, io_system: bool) -> (BusSystem, String) {
    match bus_of(name) {
        (BusSystem::Ethernet, _) if io_system => (BusSystem::Profinet, String::new()),
        b => b,
    }
}

/// The format version and language a file says it was written in (PLC-043: the dialog's
/// preset), if it says so.
pub fn header(text: &str) -> Option<(String, String)> {
    let doc = roxmltree::Document::parse(text).ok()?;
    let version = doc
        .descendants()
        .find(|n| n.attribute("DocumentIdentifier") == Some("AR APC"))?
        .attribute("Version")?;
    let version: Vec<&str> = version.split('.').take(2).collect();
    let language = doc
        .descendants()
        .find(|n| n.named("InternalElement") && is(*n, "AutomationProject"))
        .map(|p| Own::of(p).get("Language"))
        .unwrap_or_default();
    Some((version.join("."), language))
}

/// Reads an AutomationML PLC configuration file into the exchange model (PLC-043). `lang` is
/// the language the file's main texts are in. Content the recommendation does not name is
/// skipped. Functions have no ids yet: they are fresh, the import matches them to the project.
pub fn read(text: &str, lang: &str) -> Result<Model, String> {
    let doc = roxmltree::Document::parse(text).map_err(|e| format!("Not an XML file: {e}"))?;
    let hierarchy = doc
        .descendants()
        .find(|n| n.named("InstanceHierarchy"))
        .ok_or("The file has no AutomationML instance hierarchy")?;
    let of_role = |role: &'static str| {
        hierarchy
            .descendants()
            .filter(move |n| n.named("InternalElement") && is(*n, role))
    };
    let project = of_role("AutomationProject")
        .next()
        .ok_or("The file has no automation project after the AutomationML recommendation AR APC")?;
    let mut r = Reader {
        lang,
        links: links(hierarchy),
        model: Model {
            project: name(project).to_string(),
            ..Model::default()
        },
        items: HashMap::new(),
        ends: HashMap::new(),
        networks: BTreeMap::new(),
    };
    for device in of_role("Device") {
        let own = Own::of(device);
        let station = own.or("Station", name(device).to_string());
        let template = attribute(device, "TypeIdentifier")
            .map(|t| get(t, "TemplateIdentifier"))
            .unwrap_or_default();
        let first = r.model.devices.len();
        r.station_items(device, &station, &template, "");
        // A station without a CPU or head station: its first device has the template.
        if let [d, rest @ ..] = &mut r.model.devices[first..]
            && !d.is_cpu
            && !d.head_station
            && rest.iter().all(|d| d.extras.station_template.is_empty())
        {
            d.extras.station_template = template;
        }
    }
    r.cpus(hierarchy);
    r.free(hierarchy);
    let mut links = BTreeSet::new();
    for (from, to) in &r.links {
        for other in to {
            if let (Some(a), Some(b)) = (r.ends.get(from), r.ends.get(&other.id())) {
                links.insert((*a.min(b), *a.max(b)));
            }
        }
    }
    r.model.links = links.into_iter().collect();
    r.model.networks = std::mem::take(&mut r.networks).into_values().collect();
    r.model.strips = hierarchy
        .descendants()
        .filter(|n| n.named("InternalElement"))
        .filter_map(|e| {
            let dt = Own::of(e).get("TerminalStrip");
            (!dt.is_empty()).then(|| TerminalStrip {
                dt,
                terminals: interfaces(e).map(|t| name(t).to_string()).collect(),
            })
        })
        .collect();
    Ok(r.model)
}
