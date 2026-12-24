//! Exchange rules and the export to the schematic (T10.59, ADR-0157; spec HWS-046, HWS-048,
//! HWS-049, HWS-050): the Export to schematic flag (on for what came from the hub, off for what
//! was placed from the library unless set); library parts named with a source full device tag
//! adopted as placed; the export of the selected objects to the exchange file with what is on
//! them, the lengths of wires, cables and surface protections, the harnesses and cable units,
//! and the marks for deletion, so that the schematic's synchronisation takes them in (the round
//! trip); and the save option writing each object's selection into its flag.

use std::collections::{BTreeMap, BTreeSet};

use crate::command::Change;
use crate::connection_data as cd;
use crate::function_definitions::ReportRole;
use crate::harness_accessories as ac;
use crate::harness_attached as at;
use crate::harness_cable_place as hcp;
use crate::harness_cable_units as cu;
use crate::harness_doc as hd;
use crate::harness_exchange::{File, FileConnection, FileEnd, FileFunction};
use crate::harness_exchange_parts::{self as xp, FileGroup, FilePart, Role};
use crate::harness_groups as hg;
use crate::harness_hub::{self as hh, Item, Kind, On, PLACEMENT_SOURCE_KEY, Source};
use crate::harness_hub_placed::Placed;
use crate::harness_library::ItemType;
use crate::harness_paths::{self as hpa, End, EndSide};
use crate::harness_pins as pn;
use crate::harness_protection as pt;
use crate::object::{Document, Object, ObjectId};
use crate::value::Value;

/// Export to schematic (HWS-046), on the objects of a 3D document and its wire harnesses.
pub const EXPORT_KEY: &str = "harness.export_to_schematic";

/// Object `o`'s export flag: as set, else on for what came from the hub and for the members of
/// a wire harness whose flag is on (HWS-046).
pub fn exported(doc: &Document, o: &Object) -> bool {
    let set = |o: &Object| o.get(EXPORT_KEY).and_then(Value::as_bool);
    set(o).unwrap_or_else(|| {
        !hh::source_key(o).is_empty()
            || hg::harness_of(doc, o)
                .and_then(|h| doc.get(h))
                .is_some_and(|h| set(h) == Some(true))
    })
}

/// The source key a placed part answers to: its hub key, else its name.
pub fn device_tag(o: &Object) -> &str {
    match hh::source_key(o) {
        "" => o.text(hd::NAME_KEY),
        k => k,
    }
}

/// Adoption (HWS-046): placed parts without a hub key named with a full device tag of
/// `source` take it as their key (the hub shows them placed) and export.
pub fn adopt(doc: &Document, document: ObjectId, source: &Source) -> Vec<Change> {
    let mut out = Vec::new();
    for o in doc
        .children(document)
        .filter(|o| o.class == hd::PLACEMENT_CLASS && o.text(PLACEMENT_SOURCE_KEY).is_empty())
    {
        if source.function(o.text(hd::NAME_KEY)).is_some() {
            out.push(Change::set(
                o.id,
                PLACEMENT_SOURCE_KEY,
                Value::Text(o.text(hd::NAME_KEY).into()),
            ));
            out.push(Change::set(o.id, EXPORT_KEY, Value::Bool(true)));
        }
    }
    out
}

fn prototype(doc: &Document, o: &Object) -> bool {
    let (n, v) = hh::part_of(o);
    crate::part_reference::stored(doc, n, v).is_some_and(crate::harness_prototypes::is_prototype)
}

/// Whether placed part `o` is one of a harness and not a device: a tie, a duct, a housing.
fn of_harness(o: &Object) -> bool {
    let on = On::Group { cable_unit: false };
    hd::item_type(o).is_some_and(|t| !t.is_connectable() && hh::graphical(&on, false, Some(t)))
}

/// What the export offers (HWS-049): the devices, cables and wires of `document`, prototypes
/// only when asked, and its wire harnesses and cable units. What is on them goes with them.
pub fn candidates(doc: &Document, document: ObjectId, prototypes: bool) -> Vec<ObjectId> {
    doc.children(document)
        .filter(|o| match o.class.as_str() {
            hd::PLACEMENT_CLASS => o.text(ac::HOST_KEY).is_empty() && !of_harness(o),
            hd::PATH_CLASS => {
                hcp::cable_of(o) == Some(o.id)
                    || o.text(hd::PATH_KIND_KEY) == "wire" && !hcp::latent(o)
            }
            hg::HARNESS_CLASS | cu::CLASS => true,
            _ => false,
        })
        .filter(|o| prototypes || !prototype(doc, o))
        .map(|o| o.id)
        .collect()
}

/// The wires of `selected` the export leaves out: not both of their ends are on a selected
/// device.
pub fn without_ends(doc: &Document, selected: &[ObjectId]) -> Vec<ObjectId> {
    let devices: BTreeSet<ObjectId> = selected.iter().copied().collect();
    selected
        .iter()
        .filter_map(|i| doc.get(*i))
        .filter(|o| o.class == hd::PATH_CLASS && hcp::cable_of(o) != Some(o.id))
        .filter(|o| {
            [EndSide::A, EndSide::B]
                .iter()
                .any(|s| end(doc, hpa::end(o, *s), &devices).is_none())
        })
        .map(|o| o.id)
        .collect()
}

/// What a schematic function of role `role` is made as where the part has no template.
fn definition_of(role: ReportRole) -> &'static str {
    crate::function_definitions::library()
        .definitions
        .iter()
        .find(|d| d.report == role)
        .map_or("", |d| d.key.as_str())
}

/// The function definition the schematic makes device `o` with when it has none: its part's
/// template, else what its item type is there.
fn definition(doc: &Document, o: &Object) -> String {
    let (n, v) = hh::part_of(o);
    let template = crate::part_reference::stored(doc, n, v)
        .and_then(|p| crate::part_reference::main_template(doc, p))
        .map(|t| t.text(crate::function_template::DEFINITION_KEY).to_string());
    template.unwrap_or_else(|| {
        let role = match hh::type_of(doc, o) {
            Some(ItemType::Terminal) => ReportRole::Terminal,
            Some(ItemType::Connector) => ReportRole::Plug,
            Some(ItemType::Cable | ItemType::PrefabricatedCable | ItemType::RibbonCable) => {
                ReportRole::Cable
            }
            _ => return String::new(),
        };
        definition_of(role).to_string()
    })
}

/// A placed device's DT and, for a terminal, its designation in its strip.
fn names(doc: &Document, o: &Object) -> (String, String) {
    let tag = device_tag(o);
    if hd::item_type(o) == Some(ItemType::Terminal) {
        let strip = ObjectId::parse(o.text(crate::harness_terminal_strips::STRIP_KEY))
            .and_then(|s| doc.get(s))
            .map_or("", |s| s.text(hd::NAME_KEY));
        if let Some(d) = tag.strip_prefix(strip).filter(|_| !strip.is_empty()) {
            return (strip.into(), d.trim_start_matches(':').into());
        }
        // The source gave its key: the strip and the designation after the last colon.
        if let Some((dt, d)) = tag.rsplit_once(':') {
            return (dt.into(), d.into());
        }
    }
    (tag.into(), String::new())
}

fn end(doc: &Document, e: End, selected: &BTreeSet<ObjectId>) -> Option<FileEnd> {
    let End::Pin { placement, pin } = e else {
        return None;
    };
    if !selected.contains(&placement) {
        return None;
    }
    let o = doc.get(placement)?;
    let (dt, terminal) = names(doc, o);
    if terminal.is_empty() {
        let point = doc.get(pin)?.text(pn::DESIGNATION_KEY);
        return Some(FileEnd::new(dt, point));
    }
    let pins = crate::harness_navigator::electrical_pins(doc, o);
    let internal = match pins.as_slice() {
        [first, .., _] => Some(first.id == pin),
        _ => None,
    };
    Some(FileEnd {
        internal,
        ..FileEnd::new(dt, terminal)
    })
}

/// The number and variant the schematic gets for `o`: none for a rapid prototype.
fn part(doc: &Document, o: &Object) -> (String, String) {
    if prototype(doc, o) {
        return Default::default();
    }
    let (n, v) = hh::part_of(o);
    (n.into(), v.into())
}

/// Accessory `o` as a part of what it is on; `role` for a wire terminal on a connection.
fn accessory(doc: &Document, o: &Object, role: Role) -> Option<FilePart> {
    if o.get(EXPORT_KEY).and_then(Value::as_bool) == Some(false) {
        return None;
    }
    let (n, v) = part(doc, o);
    if n.is_empty() {
        return None;
    }
    let amount = o.text(ac::AMOUNT_KEY).trim();
    let length = if o.class == pt::CLASS {
        Some(protection_length(doc, o))
    } else {
        amount
            .strip_suffix("mm")
            .and_then(|t| t.trim().parse().ok())
    };
    Some(FilePart {
        count: amount.parse().ok().filter(|c| *c > 0).unwrap_or(1),
        length,
        classification: xp::classification(doc, &n, &v),
        ..FilePart::new(n, v, role)
    })
}

/// How long protection `o` is, to a tenth of a millimetre.
fn protection_length(doc: &Document, o: &Object) -> f64 {
    let all = pt::covers(o);
    let mm: f64 = all
        .iter()
        .filter_map(|s| {
            Some(crate::harness_routing::span(
                doc,
                doc.get(s.organizer)?,
                s.index,
            ))
        })
        .sum();
    tenth(mm)
}

fn tenth(mm: f64) -> f64 {
    (mm * 10.0).round() / 10.0
}

/// `parts` with those of one number and role together: their counts, or their lengths, added.
fn together(parts: impl Iterator<Item = FilePart>) -> Vec<FilePart> {
    let mut out: Vec<FilePart> = Vec::new();
    for p in parts {
        let same = out.iter_mut().find(|x| {
            (&x.part, &x.variant, x.role, x.length.is_some(), x.delete)
                == (&p.part, &p.variant, p.role, p.length.is_some(), p.delete)
        });
        match same {
            Some(x) => match (x.length, p.length) {
                (Some(a), Some(b)) => x.length = Some(tenth(a + b)),
                _ => x.count += p.count,
            },
            None => out.push(p),
        }
    }
    out
}

/// The length properties of a connection (CON-031): a number and its unit as a choice, as the
/// schematic's synchronisation parses each property by its type.
fn length(mm: f64) -> [(String, String); 2] {
    [
        (cd::LENGTH_KEY.to_string(), tenth(mm).to_string()),
        (
            cd::LENGTH_UNIT_KEY.to_string(),
            (cd::LengthUnit::Mm as i64).to_string(),
        ),
    ]
}

struct Export<'a> {
    placed: Placed<'a>,
    doc: &'a Document,
    document: ObjectId,
    selected: BTreeSet<ObjectId>,
    file: File,
}

impl Export<'_> {
    fn on(&self, key: &str, id: ObjectId) -> impl Iterator<Item = &Object> {
        let key = key.to_string();
        self.doc
            .children(self.document)
            .filter(move |o| ObjectId::parse(o.text(&key)) == Some(id))
    }

    fn device(&mut self, o: &Object) {
        let doc = self.doc;
        let (harness, unit) = self.placed.groups(o);
        let (dt, terminal) = names(doc, o);
        let (number, variant) = part(doc, o);
        let pins = crate::harness_navigator::electrical_pins(doc, o);
        // What is on the part itself, and on each pin or the wire's end there.
        let mut own = Vec::new();
        let mut at_pin: BTreeMap<ObjectId, Vec<FilePart>> = BTreeMap::new();
        for a in self
            .on(ac::HOST_KEY, o.id)
            .chain(self.on(at::PLACEMENT_KEY, o.id))
        {
            let Some(p) = accessory(doc, a, Role::Accessory) else {
                continue;
            };
            let pin = [ac::PIN_KEY, at::PIN_KEY]
                .iter()
                .find_map(|k| ObjectId::parse(a.text(k)));
            match pin {
                Some(pin) => at_pin.entry(pin).or_default().push(p),
                None => own.push(p),
            }
        }
        let f = FileFunction {
            dt: dt.clone(),
            definition: definition(doc, o),
            wire_harness_name: harness.to_string(),
            cable_unit_name: unit.to_string(),
            classification: xp::classification(doc, &number, &variant),
            part: number,
            variant,
            points: pins
                .iter()
                .map(|p| p.text(pn::DESIGNATION_KEY).to_string())
                .collect(),
            terminal: terminal.clone(),
            accessories: together(own.into_iter()),
            ..FileFunction::default()
        };
        self.file.functions.push(f);
        for pin in pins {
            let Some(on) = at_pin.remove(&pin.id) else {
                continue;
            };
            let on = together(on.into_iter());
            if terminal.is_empty() {
                self.file.functions.push(FileFunction {
                    dt: dt.clone(),
                    definition: definition_of(ReportRole::Pin).into(),
                    terminal: pin.text(pn::DESIGNATION_KEY).into(),
                    wire_harness_name: harness.to_string(),
                    cable_unit_name: unit.to_string(),
                    accessories: on,
                    ..FileFunction::default()
                });
            } else if let Some(f) = self.file.functions.last_mut() {
                f.accessories.extend(on);
            }
        }
    }

    fn cable(&mut self, o: &Object) {
        let doc = self.doc;
        let (harness, unit) = self.placed.groups(o);
        let (number, variant) = part(doc, o);
        let mm = tenth(crate::harness_routing::length(doc, o));
        self.file.functions.push(FileFunction {
            dt: device_tag(o).to_string(),
            definition: definition(doc, o),
            wire_harness_name: harness.to_string(),
            cable_unit_name: unit.to_string(),
            classification: xp::classification(doc, &number, &variant),
            part: number,
            variant,
            properties: BTreeMap::from([(
                crate::cable::LENGTH_KEY.to_string(),
                format!("{mm} mm"),
            )]),
            accessories: self.on_path(o, EndSide::A),
            ..FileFunction::default()
        });
    }

    /// The parts on path `o`: its accessories, its labels, and the terminals of its ends, the
    /// one at end `a` that of the source.
    fn on_path(&self, o: &Object, a: EndSide) -> Vec<FilePart> {
        let doc = self.doc;
        let terminals = self
            .on(at::WIRE_KEY, o.id)
            .filter(|t| t.text(at::SHARED_KEY).is_empty())
            .filter_map(|t| {
                let source = t.text(at::SIDE_KEY) == at::side_text(a);
                accessory(doc, t, if source { Role::Source } else { Role::Target })
            });
        let others = self
            .on(ac::HOST_KEY, o.id)
            .chain(self.on(crate::harness_ties::ON_PATH_KEY, o.id))
            .filter_map(|x| accessory(doc, x, Role::Accessory));
        together(others.chain(terminals))
    }

    fn wire(&mut self, o: &Object) {
        let doc = self.doc;
        let (Some(source), Some(target)) = (
            end(doc, hpa::end(o, EndSide::A), &self.selected),
            end(doc, hpa::end(o, EndSide::B), &self.selected),
        ) else {
            return;
        };
        let (harness, unit) = self.placed.groups(o);
        let mut properties = BTreeMap::from(length(crate::harness_routing::length(doc, o)));
        // HWS-046: the bundle it runs in, and its harness as that bundle's group.
        let bundle = crate::harness_routing::routed(o)
            .iter()
            .filter_map(|s| doc.get(s.organizer))
            .find(|b| b.text(hd::PATH_KIND_KEY) == "bundle")
            .map_or("", |b| b.text(hd::NAME_KEY));
        for (key, v) in [(cd::BUNDLE_KEY, bundle), (cd::BUNDLE_GROUP_KEY, harness)] {
            if !v.is_empty() && !bundle.is_empty() {
                properties.insert(key.into(), v.into());
            }
        }
        let cable = ObjectId::parse(o.text(hcp::CABLE_KEY))
            .filter(|c| self.selected.contains(c))
            .and_then(|c| doc.get(c))
            .map_or("", device_tag);
        // A conductor is part of its cable and has no part of its own.
        let (number, variant) = part(doc, o);
        self.file.connections.push(FileConnection {
            source,
            target,
            wire_harness_name: harness.to_string(),
            cable_unit_name: unit.to_string(),
            properties,
            cable: cable.into(),
            part: number,
            variant,
            accessories: self.on_path(o, EndSide::A),
            ..FileConnection::default()
        });
    }

    fn group(&mut self, o: &Object) {
        let doc = self.doc;
        let unit = o.class == cu::CLASS;
        let keys = if unit {
            [cu::PART_KEY, cu::DESCRIPTION_KEY]
        } else {
            [hg::PART_KEY, hg::DESCRIPTION_KEY]
        };
        let hosted = self.on(ac::HOST_KEY, o.id);
        // HWS-048: the protections, ties and housings of a harness are its accessories.
        let members = self.on(hg::MEMBER_KEY, o.id).filter(|m| {
            m.class == pt::CLASS
                || m.class == hd::PLACEMENT_CLASS
                    && m.text(ac::HOST_KEY).is_empty()
                    && of_harness(m)
                    && !on_own_path(doc, m)
        });
        let parts = hosted
            .chain(members)
            .filter_map(|x| accessory(doc, x, Role::Accessory));
        let g = FileGroup {
            cable_unit: unit,
            name: o.text(hd::NAME_KEY).into(),
            part: o.text(keys[0]).into(),
            description: o.text(keys[1]).into(),
            accessories: together(parts),
            ..FileGroup::default()
        };
        self.file.groups.push(g);
    }

    /// Items marked for deletion in the hub go back marked (HWS-046): a device or connection
    /// as such, an accessory as a part of what it is on.
    fn marked(&mut self, source: &Source, it: &Item) {
        match &it.kind {
            Kind::Function(f) | Kind::Cable(f) => {
                let (dt, terminal) = match &f.strip {
                    Some(s) => (s.clone(), f.file.terminal.clone()),
                    None => (f.file.dt.clone(), String::new()),
                };
                self.file.functions.push(FileFunction {
                    dt,
                    terminal,
                    delete: true,
                    ..f.file.clone()
                });
            }
            Kind::Connection(k) => self.file.connections.push(FileConnection {
                delete: true,
                ..k.clone()
            }),
            Kind::Accessory(a) => {
                let p = FilePart {
                    delete: true,
                    ..a.part.clone()
                };
                match &a.on {
                    On::Group { cable_unit } => {
                        let name = if *cable_unit { &it.unit } else { &it.harness };
                        let at = self
                            .file
                            .groups
                            .iter_mut()
                            .find(|g| g.cable_unit == *cable_unit && g.name == *name);
                        match at {
                            Some(g) => g.accessories.push(p),
                            None => self.file.groups.push(FileGroup {
                                cable_unit: *cable_unit,
                                name: name.clone(),
                                accessories: vec![p],
                                ..FileGroup::default()
                            }),
                        }
                    }
                    _ if source.function(&a.owner).is_some() => {
                        let f = source.function(&a.owner).expect("checked");
                        let pin = match &a.on {
                            On::Pin(d) => d.clone(),
                            _ => f.file.terminal.clone(),
                        };
                        let dt = f.strip.clone().unwrap_or_else(|| f.file.dt.clone());
                        let there = self
                            .file
                            .functions
                            .iter_mut()
                            .find(|x| x.dt == dt && x.terminal == pin);
                        match there {
                            Some(x) => x.accessories.push(p),
                            None => self.file.functions.push(FileFunction {
                                dt,
                                terminal: pin,
                                wire_harness_name: it.harness.clone(),
                                cable_unit_name: it.unit.clone(),
                                accessories: vec![p],
                                ..FileFunction::default()
                            }),
                        }
                    }
                    _ => {
                        let is = |k: &FileConnection| {
                            hh::connection_key(&k.source, &k.target) == a.owner
                        };
                        let there = self.file.connections.iter().position(is);
                        let k = source.connections.iter().find(|k| is(k)).cloned();
                        match (there, k) {
                            (Some(n), _) => self.file.connections[n].accessories.push(p),
                            (None, Some(k)) => self.file.connections.push(FileConnection {
                                accessories: vec![p],
                                ..k
                            }),
                            (None, None) => {}
                        }
                    }
                }
            }
            // The terminals of a marked strip are marked themselves.
            Kind::Strip(_) | Kind::Object(_) => {}
        }
    }
}

/// Whether tie or label `o` belongs to the wire or cable it is on, not to the harness.
fn on_own_path(doc: &Document, o: &Object) -> bool {
    ObjectId::parse(o.text(crate::harness_ties::ON_PATH_KEY))
        .and_then(|p| doc.get(p))
        .is_some_and(|p| matches!(p.text(hd::PATH_KIND_KEY), "wire" | "cable"))
}

/// Export to schematic (HWS-049): the `selected` devices, cables and wires with what is on them,
/// a wire only between two selected devices; the selected wire harnesses and cable units; and
/// `marked`, the hub's items marked for deletion. With `save`, every candidate's export flag
/// becomes its selection.
pub fn export(
    doc: &Document,
    document: ObjectId,
    name: &str,
    selected: &[ObjectId],
    marked: (&Source, &[Item]),
    prototypes: bool,
    save: bool,
) -> (File, Vec<Change>) {
    let mut x = Export {
        placed: Placed::of(doc, document),
        doc,
        document,
        selected: selected.iter().copied().collect(),
        file: File {
            source: name.to_string(),
            ..File::default()
        },
    };
    for o in selected.iter().filter_map(|i| doc.get(*i)) {
        match o.class.as_str() {
            hd::PLACEMENT_CLASS => x.device(o),
            hd::PATH_CLASS if hcp::cable_of(o) == Some(o.id) => x.cable(o),
            hd::PATH_CLASS => x.wire(o),
            hg::HARNESS_CLASS | cu::CLASS => x.group(o),
            _ => {}
        }
    }
    for it in marked.1 {
        x.marked(marked.0, it);
    }
    let mut out = Vec::new();
    if save {
        for c in candidates(doc, document, prototypes) {
            out.push(Change::set(
                c,
                EXPORT_KEY,
                Value::Bool(x.selected.contains(&c)),
            ));
        }
    }
    (x.file, out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::apply_raw;
    use crate::harness_library as hl;
    use crate::harness_paths::{Draft, PathKind};

    fn project() -> (Document, ObjectId) {
        let mut doc = Document::new();
        let root = Object::new(crate::props::class::PROJECT);
        let mut store = Object::new(crate::parts::DATABASE_CLASS);
        store.parent = Some(root.id);
        let sid = store.id;
        doc.insert(root);
        doc.insert(store);
        for (n, t) in [("C", ItemType::Connector), ("TAG", ItemType::Label)] {
            let mut p = Object::new(crate::parts::CLASS);
            p.parent = Some(sid);
            p.props
                .insert_raw(crate::parts::NUMBER_KEY, 0, Value::Text(n.into()));
            p.props
                .insert_raw(hl::TYPE_KEY, 0, Value::Text(t.key().into()));
            let pid = p.id;
            doc.insert(p);
            if t == ItemType::Connector {
                let mut pin = Object::new(crate::harness_pins::PIN_CLASS);
                pin.parent = Some(pid);
                pin.props.insert_raw(
                    crate::harness_pins::DESIGNATION_KEY,
                    0,
                    Value::Text("1".into()),
                );
                doc.insert(pin);
            }
        }
        let d = Object::new(crate::harness_project::DOCUMENT_CLASS);
        let document = d.id;
        doc.insert(d);
        (doc, document)
    }

    fn placed(doc: &mut Document, document: ObjectId, name: &str, x: f64) -> ObjectId {
        let (id, c) =
            hd::new_placement(document, "C", "", ItemType::Connector, name, [x, 0.0, 0.0]);
        apply_raw(doc, vec![c]);
        id
    }

    #[test]
    fn a_library_part_named_with_a_source_device_tag_is_placed_and_adopted() {
        let (mut doc, document) = project();
        let x = placed(&mut doc, document, "=A-X1", 0.0);
        assert!(!exported(&doc, doc.get(x).unwrap()));
        let file = File {
            functions: vec![FileFunction {
                dt: "=A-X1".into(),
                ..FileFunction::default()
            }],
            ..File::default()
        };
        let f = crate::harness_hub::Filter {
            all: true,
            unassigned: true,
            ..Default::default()
        };
        let source = Source::new(file, Vec::new());
        let items = crate::harness_hub::items(&source, &f, &doc, document);
        assert_eq!(items[0].state, crate::harness_hub::State::Placed);
        assert_eq!(items[0].object, Some(x));
        let cs = adopt(&doc, document, &source);
        apply_raw(&mut doc, cs);
        assert_eq!(doc.get(x).unwrap().text(PLACEMENT_SOURCE_KEY), "=A-X1");
        assert!(exported(&doc, doc.get(x).unwrap()));
    }

    #[test]
    fn a_moved_graphical_accessory_leaves_its_parent_and_deleting_the_parent_takes_both_kinds() {
        let (mut doc, document) = project();
        let x = placed(&mut doc, document, "X1", 0.0);
        let tag = crate::part_reference::stored(&doc, "TAG", "")
            .unwrap()
            .clone();
        let (g, cs) =
            crate::harness_accessories::attach_graphical(&doc, document, x, &tag).unwrap();
        apply_raw(&mut doc, cs);
        let (n, c) =
            crate::harness_accessories::attach(&doc, document, (x, None), "TAG", "", "1").unwrap();
        apply_raw(&mut doc, vec![c]);
        // The parent moves it along.
        let cs =
            crate::harness_manipulate::move_objects(&doc, document, &[x], [10.0, 0.0, 0.0], false)
                .unwrap();
        apply_raw(&mut doc, cs);
        assert_eq!(hd::position(doc.get(g).unwrap()), [10.0, 0.0, 0.0]);
        // It moves alone.
        let cs =
            crate::harness_manipulate::move_objects(&doc, document, &[g], [0.0, 5.0, 0.0], false)
                .unwrap();
        apply_raw(&mut doc, cs);
        assert_eq!(hd::position(doc.get(x).unwrap()), [10.0, 0.0, 0.0]);
        let cs = crate::harness_delete::delete(&doc, document, &[x]);
        apply_raw(&mut doc, cs);
        assert!(doc.get(g).is_none() && doc.get(n).is_none());
    }

    #[test]
    fn export_writes_the_selection_with_wire_lengths_and_saves_the_flags() {
        let (mut doc, document) = project();
        let a = placed(&mut doc, document, "=A-X1", 0.0);
        let b = placed(&mut doc, document, "=A-X2", 300.0);
        let c = placed(&mut doc, document, "=A-X3", 600.0);
        let pin = crate::harness_pins::pins(
            &doc,
            crate::part_reference::stored(&doc, "C", "").unwrap().id,
        )[0]
        .id;
        let mut d = Draft::new(PathKind::Wire, Default::default());
        d.start = Some(End::Pin { placement: a, pin });
        let (w, cs) =
            hpa::finish(&doc, document, &d, End::Pin { placement: c, pin }, None).unwrap();
        apply_raw(&mut doc, cs);
        let (file, cs) = export(
            &doc,
            document,
            "Car",
            &[a, c, w],
            (&Source::default(), &[]),
            false,
            true,
        );
        apply_raw(&mut doc, cs);
        let dts: Vec<&str> = file.functions.iter().map(|f| f.dt.as_str()).collect();
        assert_eq!(dts, ["=A-X1", "=A-X3"]);
        assert_eq!(file.connections.len(), 1);
        let k = &file.connections[0];
        assert_eq!(
            (k.source.dt.as_str(), k.source.point.as_str()),
            ("=A-X1", "1")
        );
        assert_eq!(
            (
                k.properties[cd::LENGTH_KEY].as_str(),
                k.properties[cd::LENGTH_UNIT_KEY].as_str()
            ),
            ("600", "1")
        );
        // Saved: A on, B off.
        assert!(exported(&doc, doc.get(a).unwrap()));
        assert!(!exported(&doc, doc.get(b).unwrap()));
        // The file reads back as the hub reads it.
        assert_eq!(File::read(&file.write()).unwrap(), file);
    }
}
