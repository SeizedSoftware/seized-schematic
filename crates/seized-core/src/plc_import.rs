//! PLC configuration import (T9.3, ADR-0144; spec PLC-042, PLC-043, PLC-024~, TRM-001~): a
//! configuration file read into the exchange model is compared with the project's model of the
//! same configuration project. Devices, ports and points match by GUID first, then by DT and
//! designation; what is missing is created unplaced, what matched is updated (an empty value in
//! the file never overwrites a filled one, ADR-0269), and what the file lacks is marked for
//! deletion.
//! Parts are allocated from the candidates the caller passes (project store and central
//! database), by description file and index or by type designation and object description.

use std::collections::{BTreeMap, BTreeSet};

use crate::command::Change;
use crate::device_tag::{Completion, Context};
use crate::format::Choice;
use crate::function::{self, Function};
use crate::identifier::Block;
use crate::object::{Document, Object, ObjectId};
use crate::parts_exchange as px;
use crate::plc::{self, BusSystem, Kind};
use crate::plc_exchange::{
    self as ex, Accessory, Determination, Device, FreeAddress, Identification, Model, Point, Port,
};
use crate::point_logic::Signal;
use crate::value::{Lang, MlText, Value, ValueType};

const POINT_PREFIX: &str = "electrical_engineering/plc_bus/plc_connection_point/plc_connection_point_i_o_1_connection_point/";
/// The general bus port definition ports are created with.
pub const PORT_DEFINITION: &str = "electrical_engineering/plc_bus/plc_connection_point/plc_connection_point_network_bus_cable/network_bus_cable_connection_general";
/// The terminal definition missing terminals are created with (TRM-001).
pub const TERMINAL_DEFINITION: &str = "electrical_engineering/terminals_and_plugs/terminal/terminals_2_connection_points/terminal_general_2_connection_points";

/// The connection point definitions of bus ports, up to their leaf.
const PORT_PREFIX: &str =
    "electrical_engineering/plc_bus/plc_connection_point/plc_connection_point_network_bus_cable/";
/// Project setting (PLC-025): new devices without a DT in the file get an identifier.
pub const ASSIGN_IDENTIFIER_SETTING: &str = "project.plc.assign_identifier_during_import";

/// The definition of a multifunction point (PLC-006), whose type of signal makes its kind.
const MULTIFUNCTION: &str = "plc_connection_point_multifunction";

/// The I/O point definition of kind `k`.
pub fn point_definition(k: Kind) -> String {
    let leaf = match k {
        Kind::DigitalOutput => "plc_connection_point_do",
        Kind::AnalogInput => "plc_connection_point_ai",
        Kind::AnalogOutput => "plc_connection_point_ao",
        _ => "plc_connection_point_di",
    };
    format!("{POINT_PREFIX}{leaf}")
}

fn is_multifunction(definition: &str) -> bool {
    definition.strip_prefix(POINT_PREFIX) == Some(MULTIFUNCTION)
}

/// A signal point of a part's device definition: its designation and its kind, none for a
/// multifunction point, which takes any (PLC-006).
#[derive(Debug, Clone, PartialEq)]
pub struct SignalPoint {
    pub designation: String,
    pub kind: Option<Kind>,
}

/// A part the import can allocate (PLC-042): its identity and what its device definition says
/// about signals, bus ports and subdevices.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Candidate {
    pub number: String,
    pub variant: String,
    pub type_designation: String,
    pub description_file: String,
    pub index: String,
    pub object_description: String,
    /// The signal points of its function templates, in template order.
    pub signals: Vec<SignalPoint>,
    /// How many bus ports its device definition has.
    pub bus_ports: usize,
    pub subdevices: Vec<plc::Subdevice>,
    /// The configuration value properties the part holds (PLC-047), with their type.
    pub configuration: Vec<(String, ValueType)>,
}

impl Candidate {
    /// Part `part` of `doc` (a parts database or the project's store) as a candidate.
    pub fn of(doc: &Document, part: &Object) -> Candidate {
        Candidate::with(doc, part, &ex::configuration_properties(doc))
    }

    fn with(
        doc: &Document,
        part: &Object,
        properties: &[crate::user_properties::UserProperty],
    ) -> Candidate {
        let p = crate::parts::Part(part);
        let templates = crate::function_template::templates(doc, part.id);
        let definition = |t: &Object| t.text(crate::function_template::DEFINITION_KEY).to_string();
        let kind = |definition: &str| {
            [
                Kind::DigitalInput,
                Kind::DigitalOutput,
                Kind::AnalogInput,
                Kind::AnalogOutput,
            ]
            .into_iter()
            .find(|k| point_definition(*k) == definition)
        };
        let signals = templates
            .iter()
            .filter_map(|t| {
                let d = definition(t);
                let k = kind(&d);
                (k.is_some() || is_multifunction(&d)).then_some((t, k))
            })
            .flat_map(|(t, k)| {
                crate::function_template::designations(t)
                    .into_iter()
                    .map(move |(_, d)| SignalPoint {
                        designation: d.to_string(),
                        kind: k,
                    })
            })
            .collect();
        Candidate {
            number: p.number().to_string(),
            variant: p.variant().to_string(),
            type_designation: part.text(ex::PART_TYPE_DESIGNATION_KEY).to_string(),
            description_file: part.text("part.device_description_file_name").to_string(),
            index: part
                .text("part.device_description_index_in_file")
                .to_string(),
            object_description: part.text("part.object_description").to_string(),
            signals,
            bus_ports: templates
                .iter()
                .filter(|t| definition(t).starts_with(PORT_PREFIX))
                .count(),
            subdevices: plc::part_subdevices(part),
            configuration: properties
                .iter()
                .filter(|p| part.get(&p.name).is_some())
                .map(|p| (p.name.clone(), p.field.value_type()))
                .collect(),
        }
    }
}

/// Every part of `doc` as a candidate.
pub fn candidates(doc: &Document) -> Vec<Candidate> {
    let properties = ex::configuration_properties(doc);
    doc.of_class(crate::parts::CLASS)
        .map(|p| Candidate::with(doc, p, &properties))
        .collect()
}

/// Whether `text` matches `pattern` with `*` (any run) and `?` (one character) (PLC-042).
pub fn wildcard(pattern: &str, text: &str) -> bool {
    let (p, t): (Vec<char>, Vec<char>) = (pattern.chars().collect(), text.chars().collect());
    let (mut pi, mut ti, mut star, mut mark) = (0, 0, None, 0);
    while ti < t.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == t[ti]) {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star = Some(pi);
            mark = ti;
            pi += 1;
        } else if let Some(s) = star {
            pi = s + 1;
            mark += 1;
            ti = mark;
        } else {
            return false;
        }
    }
    p[pi..].iter().all(|c| *c == '*')
}

fn no_blanks(s: &str) -> String {
    s.chars().filter(|c| !c.is_whitespace()).collect()
}

/// The part allocated for a device identified by `id` with `ports` bus ports (PLC-042):
/// * a description file matches the file name and the index in the file;
/// * a type designation matches exactly (case and blanks count), else with the import's `*`
///   and `?` wildcards, else ignoring blanks (AutomationML); of those, the ones whose object
///   description equals the import's count. An empty type designation goes by the object
///   description alone.
///
/// The first match wins, before it the first one with as many bus ports as the device: the
/// variants of an Ethernet device can differ in nothing else.
pub fn allocate<'a>(
    id: &Identification,
    ports: usize,
    parts: &'a [Candidate],
) -> Option<&'a Candidate> {
    let found: Vec<&Candidate> = match id {
        Identification::DescriptionFile { file, index, .. } => parts
            .iter()
            .filter(|p| {
                p.description_file.eq_ignore_ascii_case(file) && p.index.trim() == index.trim()
            })
            .collect(),
        Identification::TypeDesignation {
            designation,
            object_description,
        } => {
            if designation.is_empty() && object_description.is_empty() {
                return None;
            }
            let mut named: Vec<&Candidate> = parts
                .iter()
                .filter(|p| p.type_designation == *designation)
                .collect();
            if named.is_empty() && (designation.contains('*') || designation.contains('?')) {
                named = parts
                    .iter()
                    .filter(|p| wildcard(designation, &p.type_designation))
                    .collect();
            }
            if named.is_empty() {
                named = parts
                    .iter()
                    .filter(|p| {
                        !p.type_designation.is_empty()
                            && no_blanks(&p.type_designation) == no_blanks(designation)
                    })
                    .collect();
            }
            named.retain(|p| p.object_description == *object_description);
            named
        }
    };
    found
        .iter()
        .find(|p| ports > 0 && p.bus_ports == ports)
        .or_else(|| found.first())
        .copied()
}

fn part_of<'a>(d: &Device, parts: &'a [Candidate]) -> Option<&'a Candidate> {
    allocate(d.identification.as_ref()?, d.ports.len(), parts)
}

/// How an identification reads in messages and the missing-parts list.
pub fn label(id: &Identification) -> String {
    match id {
        Identification::DescriptionFile { file, index, .. } => format!("{file} [{index}]"),
        Identification::TypeDesignation { designation, .. } => designation.clone(),
    }
}

/// The part check (PLC-043): every identification of the file without a part, once each, in
/// file order, and every subdevice its part lacks at that position with that identification.
pub fn missing_parts(file: &Model, parts: &[Candidate]) -> Vec<String> {
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for d in &file.devices {
        let Some(id) = &d.identification else {
            continue;
        };
        let missing = match part_of(d, parts) {
            None => vec![label(id)],
            Some(p) => d
                .extras
                .subdevices
                .iter()
                .filter(|s| !s.type_designation.is_empty() || !s.index_in_file.is_empty())
                .filter(|s| {
                    !p.subdevices.iter().any(|q| {
                        q.position == s.position
                            && q.type_designation == s.type_designation
                            && q.index_in_file == s.index_in_file
                    })
                })
                .map(|s| {
                    let identification = [&s.type_designation, &s.index_in_file]
                        .into_iter()
                        .find(|t| !t.is_empty());
                    format!(
                        "{} / {}: {}",
                        label(id),
                        s.position,
                        identification.map_or("", String::as_str)
                    )
                })
                .collect(),
        };
        out.extend(missing.into_iter().filter(|m| seen.insert(m.clone())));
    }
    out
}

/// Which representation types take the imported value of a manual property (PLC-042): given
/// each type's manual and automatic value, in order. Every type does when the manual value is
/// set in all of them, when the manual or the automatic value is empty in all of them, or when
/// the automatic values differ; when the automatic values agree, the types holding a manual
/// value do.
pub fn merge_targets(values: &[(&str, &str)]) -> Vec<bool> {
    let all_manual = values.iter().all(|(m, _)| !m.is_empty());
    let no_manual = values.iter().all(|(m, _)| m.is_empty());
    let no_auto = values.iter().all(|(_, a)| a.is_empty());
    let autos: BTreeSet<&str> = values.iter().map(|(_, a)| *a).collect();
    if all_manual || no_manual || no_auto || autos.len() > 1 {
        return vec![true; values.len()];
    }
    values.iter().map(|(m, _)| !m.is_empty()).collect()
}

/// How imported devices find their counterparts (AUTO-034 `IMPORTMATCH`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Match {
    /// By exchange GUID, then by DT for devices without one (the dialog's import).
    #[default]
    Ids,
    /// By identifying name (DT) only.
    Names,
    /// None: every imported device is created anew, nothing is marked for deletion.
    None,
}

/// What an import does (PLC-025, PLC-042).
#[derive(Debug, Clone, Default)]
pub struct Options {
    pub matching: Match,
    /// Whether a new device without a DT gets an identifier of the online numbering's set.
    pub assign_identifier: bool,
    pub found: Determination,
}

/// A message about an import: its text with `{1}`… for the arguments.
#[derive(Debug, Clone, PartialEq)]
pub struct Message {
    pub text: &'static str,
    pub args: Vec<String>,
}

impl Message {
    /// The message with its text translated by `tr`.
    pub fn render<'a>(&'a self, tr: impl FnOnce(&'a str) -> &'a str) -> String {
        crate::check::render(tr(self.text), &self.args)
    }
}

pub const NO_PART: &str = "{1}: no part for {2}; a plain PLC box was created";
pub const NOT_IDENTIFIED: &str =
    "{1}: the file does not say which device this is; a plain PLC box was created";
pub const NO_ACCESSORY_PART: &str = "{1}: no part for accessory {2}; it was left out";
pub const OTHER_KIND: &str =
    "{1}: I/O point {2} has another type of signal in the file; the project's was kept";
pub const NO_CONFIGURATION_PROPERTY: &str =
    "{1}: the part has no property for configuration value {2}; it was left out";

/// The result of an import plan.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Import {
    pub changes: Vec<Change>,
    pub messages: Vec<Message>,
    /// Parts referenced by created devices, to copy into the project's store.
    pub parts: Vec<(String, String)>,
    pub created: usize,
    pub updated: usize,
    pub marked: usize,
    /// The devices' main functions the file names, created and matched.
    pub devices: Vec<ObjectId>,
}

fn text_value(texts: &BTreeMap<String, String>) -> Option<Value> {
    if texts.is_empty() {
        return None;
    }
    if texts.len() == 1 && texts.contains_key("") {
        return texts.get("").map(|t| Value::Text(t.clone()));
    }
    let mut ml = MlText::new();
    for (l, t) in texts {
        ml.set(Lang(l.clone()), t.clone());
    }
    Some(Value::MlText(ml))
}

/// `old` with the file's texts put in, language by language; none when nothing changes. The
/// file holds texts in one line, so a line break alone is no difference.
fn merged(old: Option<&Value>, texts: &BTreeMap<String, String>) -> Option<Value> {
    let same = |old: &str, new: &str| {
        crate::path_text::single_line(Value::Text(old.to_string())).as_text() == Some(new)
    };
    let new = match old {
        // A text without languages stays one while the file has a single one.
        Some(Value::Text(old)) if !old.is_empty() && texts.len() == 1 => {
            let new = texts.values().next().filter(|t| !same(old, t))?;
            Value::Text(new.clone())
        }
        Some(Value::MlText(old)) => {
            let mut ml = old.clone();
            for (l, t) in texts.iter().filter(|(_, t)| !t.is_empty()) {
                let lang = Lang(l.clone());
                if !ml.get_exact(&lang).is_some_and(|old| same(old, t)) {
                    ml.set(lang, t.clone());
                }
            }
            Value::MlText(ml)
        }
        _ => text_value(texts)?,
    };
    (old != Some(&new)).then_some(new)
}

type Values = Vec<(&'static str, u16, Value)>;

fn text(out: &mut Values, key: &'static str, slot: u16, value: &str) {
    if !value.is_empty() {
        out.push((key, slot, Value::Text(value.to_string())));
    }
}

/// The values the file gives bus port `p`; an empty one is none (PLC-044).
fn port_values(p: &Port) -> Values {
    let mut out = Values::new();
    if p.bus != BusSystem::Undefined {
        out.push((plc::BUS_SYSTEM_KEY, 0, Value::Int(p.bus.code())));
    }
    for (key, v) in [
        (plc::OTHER_BUS_SYSTEM_KEY, &p.other_bus),
        (plc::INTERFACE_KEY, &p.interface),
        (plc::PLUG_KEY, &p.plug),
        (plc::PHYSICAL_NETWORK_KEY, &p.physical_network),
        (plc::LOGICAL_NETWORK_KEY, &p.logical_network),
        (plc::BUS_ID_KEY, &p.bus_id),
    ] {
        text(&mut out, key, 0, v);
    }
    if p.master {
        out.push((plc::MASTER_KEY, 0, Value::Bool(true)));
    }
    if p.subdevice > 0 {
        out.push((plc::SUBDEVICE_INDEX_KEY, 0, Value::Int(p.subdevice.into())));
    }
    out
}

/// The values of point `p` every representation shares.
fn point_values(p: &Point) -> Values {
    let mut out = Values::new();
    for (key, slot, v) in [
        (crate::symbol::POINT_DESIGNATION, 1, &p.designation),
        (plc::ADDRESS_KEY, 0, &p.address),
        (plc::DATA_TYPE_KEY, 0, &p.data_type),
        (crate::plc_symbolic::UDT_NAME_KEY, 0, &p.udt_name),
        (crate::plc_symbolic::UDT_TYPE_KEY, 0, &p.udt_type),
    ] {
        text(&mut out, key, slot, v);
    }
    if p.subdevice > 0 {
        out.push((plc::SUBDEVICE_INDEX_KEY, 0, Value::Int(p.subdevice.into())));
    }
    out
}

/// The values the file gives a card (PLC-004, PLC-017, PLC-023, PLC-036, PLC-039, PLC-047),
/// `second` when it already counts its outputs from a start address of their own.
fn card_values(d: &Device, second: bool) -> Values {
    let mut out = Values::new();
    let (inputs, outputs) = (d.inputs.start.as_str(), d.outputs.start.as_str());
    let first = if inputs.is_empty() { outputs } else { inputs };
    let own = second || first != outputs;
    for (key, v) in [
        (plc::STATION_KEY, d.station.as_str()),
        (plc::RACK_KEY, &d.rack),
        (plc::ON_RACK_KEY, &d.on_rack),
        (plc::POSITION_KEY, &d.position),
        (ex::CARD_NAME_KEY, &d.name),
        (plc::START_ADDRESS_KEY, first),
        (plc::START_ADDRESS_2_KEY, if own { outputs } else { "" }),
        (plc::LENGTH_INPUTS_KEY, &d.inputs.length),
        (plc::LENGTH_OUTPUTS_KEY, &d.outputs.length),
        (ex::DEVICE_TEMPLATE_KEY, &d.extras.template),
        (ex::STATION_TEMPLATE_KEY, &d.extras.station_template),
    ] {
        text(&mut out, key, 0, v);
    }
    for (key, v) in plc::SAFETY_KEYS.into_iter().zip(d.safety.values()) {
        text(&mut out, key, 0, v);
    }
    match &d.identification {
        Some(Identification::DescriptionFile {
            file,
            object_description,
            index,
        }) => {
            text(&mut out, ex::DESCRIPTION_FILE_KEY, 0, file);
            text(&mut out, ex::INDEX_IN_FILE_KEY, 0, index);
            text(&mut out, plc::OBJECT_DESCRIPTION_KEY, 0, object_description);
        }
        Some(Identification::TypeDesignation {
            designation,
            object_description,
        }) => {
            text(&mut out, ex::TYPE_DESIGNATION_KEY, 0, designation);
            text(&mut out, plc::OBJECT_DESCRIPTION_KEY, 0, object_description);
        }
        None => {}
    }
    for (flag, key) in [
        (d.is_cpu, plc::CPU_KEY),
        (d.head_station && !d.is_cpu, plc::HEAD_STATION_KEY),
    ] {
        if flag {
            out.push((key, 0, Value::Bool(true)));
        }
    }
    for (k, drive) in (1..=ex::DRIVE_SLOTS).zip(&d.extras.drives) {
        text(&mut out, ex::DRIVE_KEY, k, drive);
    }
    text(
        &mut out,
        crate::part_reference::DRIVE_TYPE_FUNCTION_KEY,
        0,
        &d.extras.drive_type,
    );
    for sd in &d.extras.subdevices {
        if !(1..=plc::SUBDEVICES).contains(&sd.index) {
            continue;
        }
        for (key, v) in [
            (plc::SUBDEVICE_NAME_KEY, sd.name.as_str()),
            (plc::SUBDEVICE_POSITION_KEY, &sd.position),
            (plc::SUBDEVICE_START_INPUTS_KEY, &sd.start_inputs),
            (plc::SUBDEVICE_START_OUTPUTS_KEY, &sd.start_outputs),
            (plc::SUBDEVICE_LENGTH_INPUTS_KEY, &sd.length_inputs),
            (plc::SUBDEVICE_LENGTH_OUTPUTS_KEY, &sd.length_outputs),
            (plc::SUBDEVICE_TYPE_KEY, &sd.type_designation),
            (plc::SUBDEVICE_INDEX_IN_FILE_KEY, &sd.index_in_file),
        ]
        .into_iter()
        .chain(
            plc::SUBDEVICE_SAFETY_KEYS
                .into_iter()
                .zip(sd.safety.values()),
        ) {
            text(&mut out, key, sd.index, v);
        }
    }
    out
}

fn insert(o: &mut Object, values: Values) {
    for (key, slot, v) in values {
        o.props.insert_raw(key, slot, v);
    }
}

fn insert_guid(o: &mut Object, guid: &str) {
    if !guid.is_empty() {
        o.props
            .insert_raw(ex::GUID_KEY, ex::GUID_SLOT, Value::Text(guid.to_string()));
    }
}

/// The type of signal that makes a multifunction point `kind` (PLC-006).
fn signal(kind: Kind) -> Signal {
    match kind {
        Kind::DigitalOutput => Signal::DigitalOutput,
        Kind::AnalogInput => Signal::AnalogInput,
        Kind::AnalogOutput => Signal::AnalogOutput,
        _ => Signal::DigitalInput,
    }
}

fn signal_changes(o: &Object, kind: Kind) -> Vec<Change> {
    let mut logic = Function(o).logic();
    if let Some(p) = logic.first_mut() {
        p.signal = signal(kind);
    }
    function::logic_changes(Function(o), &logic)
}

/// An import being planned.
struct Planner<'a> {
    doc: &'a Document,
    root: ObjectId,
    project: &'a str,
    /// The configuration project's name in the file.
    file_project: &'a str,
    parts: &'a [Candidate],
    c: &'a Completion,
    options: &'a Options,
    tracking: crate::plc_symbolic::Tracking<'a>,
    /// The placed logical representations of each PLC point.
    shown: BTreeMap<[String; 4], Vec<&'a Object>>,
    /// The path function texts written so far: several points can adopt one.
    texts: BTreeMap<ObjectId, Value>,
    /// The project's configuration value properties.
    configuration: Vec<(String, ValueType)>,
    /// Every device identifier taken, the new ones too.
    identifiers: BTreeSet<String>,
    out: Import,
}

/// The plan importing `file` into configuration project `project` of `doc` (PLC-042): changes
/// to commit as one step, the messages raised and the parts used. `root` is the project object
/// new functions go below.
pub fn plan(
    doc: &Document,
    root: ObjectId,
    project: &str,
    file: &Model,
    parts: &[Candidate],
    options: &Options,
    c: &Completion,
) -> Import {
    let mut shown: BTreeMap<[String; 4], Vec<&Object>> = BTreeMap::new();
    let mut identifiers = BTreeSet::new();
    for o in doc.of_class(function::CLASS) {
        identifiers.insert(o.text(Block::Device.key()).to_string());
        let f = Function(o);
        if plc::is_point(o)
            && f.is_logical()
            && f.is_placed(doc)
            && let Some(id) = plc::identity(doc, o, c)
        {
            shown.entry(id).or_default().push(o);
        }
    }
    let mut p = Planner {
        doc,
        root,
        project,
        file_project: &file.project,
        parts,
        c,
        options,
        tracking: crate::plc_symbolic::Tracking::new(doc, c, &options.found.symbolic),
        shown,
        texts: BTreeMap::new(),
        configuration: ex::configuration_properties(doc)
            .into_iter()
            .map(|p| (p.name.clone(), p.field.value_type()))
            .collect(),
        identifiers,
        out: Import::default(),
    };
    p.run(file);
    p.out
}

impl<'a> Planner<'a> {
    fn run(&mut self, file: &Model) {
        let doc = self.doc;
        let matching = self.options.matching;
        let mine = Model::build(doc, self.project, self.c, &self.options.found);
        let by_guid: BTreeMap<&str, &Device> = mine
            .devices
            .iter()
            .filter(|d| !d.guid.is_empty() && matching == Match::Ids)
            .map(|d| (d.guid.as_str(), d))
            .collect();
        let by_dt: BTreeMap<&str, &Device> = mine
            .devices
            .iter()
            .filter(|_| matching != Match::None)
            .map(|d| (d.dt.as_str(), d))
            .collect();
        // Every function of the project's model, kept unless the file still has it.
        let mut unmatched: BTreeSet<ObjectId> = mine
            .devices
            .iter()
            .flat_map(|d| {
                std::iter::once(d.card)
                    .chain(d.ports.iter().map(|p| p.function))
                    .chain(d.points.iter().map(|p| p.function))
            })
            .chain(mine.free.iter().map(|f| f.entry))
            .collect();
        // One device of the project answers to one of the file.
        let mut taken: BTreeSet<ObjectId> = BTreeSet::new();
        let known: BTreeSet<ObjectId> = file
            .devices
            .iter()
            .filter_map(|d| by_guid.get(d.guid.as_str()).map(|d| d.card))
            .collect();
        for fd in &file.devices {
            let named = by_dt
                .get(self.key(&fd.dt).as_str())
                .copied()
                .filter(|d| !fd.dt.is_empty() && !known.contains(&d.card));
            let existing = by_guid
                .get(fd.guid.as_str())
                .copied()
                .or(named)
                .filter(|d| taken.insert(d.card));
            match existing.and_then(|d| Some((d, doc.get(d.card)?))) {
                Some((d, card)) => {
                    self.update_device(card, d, fd, &mut unmatched);
                }
                None => self.create_device(fd),
            }
        }
        for f in &file.free {
            self.free_address(f, &mine.free, &mut unmatched);
        }
        if matching != Match::None {
            for o in unmatched.into_iter().filter_map(|id| doc.get(id)) {
                self.mark(o, true);
            }
        }
        self.terminals(file);
    }

    /// The blocks of a DT in the file, those it leaves empty left out; a name that is no DT
    /// is the device identifier.
    fn blocks(&self, dt: &str) -> Vec<(Block, String)> {
        crate::device_tag::from_displayed(dt, &Context::default(), &self.c.syntax, &self.c.dt)
            .unwrap_or_else(|_| vec![(Block::Device, dt.trim().to_string())])
            .into_iter()
            .filter(|(_, v)| !v.is_empty())
            .collect()
    }

    /// The device key a DT in the file stands for.
    fn key(&self, dt: &str) -> String {
        let o = new_function(self.root, plc::BOX_DEFINITION, &self.blocks(dt));
        Function(&o).device_key(self.c)
    }

    /// The DT of a new device the file gives none (PLC-025): the next free identifier, with a
    /// question mark because nobody chose it.
    fn new_identifier(&mut self) -> Vec<(Block, String)> {
        let letters = if self.options.assign_identifier {
            self.c.online.identifier(plc::BOX_DEFINITION, "A")
        } else {
            ""
        };
        let mut n = 1;
        let identifier = loop {
            let id = format!("?{letters}{n}");
            if self.identifiers.insert(id.clone()) {
                break id;
            }
            n += 1;
        };
        vec![(Block::Device, identifier)]
    }

    fn message(&mut self, text: &'static str, args: impl IntoIterator<Item = String>) {
        self.out.messages.push(Message {
            text,
            args: args.into_iter().collect(),
        });
    }

    /// Sets the values of `values` `o` does not have yet.
    fn set(&mut self, o: &Object, values: &Values) {
        for (key, slot, v) in values {
            if o.props.get(key, *slot) != Some(v) {
                self.out.changes.push(Change::SetProp {
                    id: o.id,
                    key: (*key).into(),
                    slot: *slot,
                    value: Some(v.clone()),
                });
            }
        }
    }

    fn set_guid(&mut self, o: &Object, mine: &str, file: &str) {
        if mine.is_empty() && !file.is_empty() && self.options.matching == Match::Ids {
            self.out.changes.push(ex::set_guid(o.id, file.to_string()));
        }
    }

    /// Marks `o` for deletion, or takes the mark away (PLC-044).
    fn mark(&mut self, o: &Object, marked: bool) {
        if matches!(o.get(ex::MARKED_FOR_DELETION_KEY), Some(Value::Bool(true))) != marked {
            self.out.changes.push(Change::set(
                o.id,
                ex::MARKED_FOR_DELETION_KEY,
                Value::Bool(marked),
            ));
            self.out.marked += usize::from(marked);
        }
    }

    /// The full name of a CPU of the file in the configuration project imported into.
    fn cpu(&self, full: &str) -> String {
        match full
            .strip_prefix(self.file_project)
            .and_then(|r| r.strip_prefix('.'))
        {
            Some(rest) => format!("{}.{rest}", self.project),
            None => full.to_string(),
        }
    }

    fn update_device(
        &mut self,
        card: &'a Object,
        d: &Device,
        fd: &Device,
        unmatched: &mut BTreeSet<ObjectId>,
    ) {
        let doc = self.doc;
        let before = self.out.changes.len();
        self.out.devices.push(card.id);
        unmatched.remove(&card.id);
        self.mark(card, false);
        self.set_guid(card, &d.guid, &fd.guid);
        // PLC-025: a DT in the file overwrites the project's, an empty one never does.
        let mut blocks = crate::device_tag::blocks_of(card);
        if !fd.dt.is_empty() && self.key(&fd.dt) != d.dt {
            let new = self.blocks(&fd.dt);
            let functions: Vec<ObjectId> = doc
                .of_class(function::CLASS)
                .filter(|o| Function(o).device_key(self.c) == d.dt)
                .map(|o| o.id)
                .collect();
            self.out
                .changes
                .extend(function::rename_device(doc, &functions, &new));
            for (b, v) in new {
                blocks.retain(|(have, _)| *have != b);
                blocks.push((b, v));
            }
        }
        blocks.retain(|(_, v)| !v.is_empty());
        let second = !card.text(plc::START_ADDRESS_2_KEY).is_empty();
        let mut values = card_values(fd, second);
        // Another card than a CPU can have its CPU from the rack it sits on.
        let names = plc::cpu_names(card);
        if let Some(cpu) = fd.cpu.as_ref().map(|n| self.cpu(n))
            && d.cpu.as_ref() != Some(&cpu)
            && names.len() < 2
        {
            text(&mut values, plc::CPU_NAME_KEY, 1, short_cpu(&cpu));
        }
        self.set(card, &values);
        for k in fd.extras.drives.len() as u16 + 1..=ex::DRIVE_SLOTS {
            if !fd.extras.drives.is_empty() && card.props.get(ex::DRIVE_KEY, k).is_some() {
                self.out.changes.push(Change::SetProp {
                    id: card.id,
                    key: ex::DRIVE_KEY.into(),
                    slot: k,
                    value: None,
                });
            }
        }
        if let Some(t) = merged(card.get(function::FUNCTION_TEXT_KEY), &fd.texts) {
            self.out
                .changes
                .push(Change::set(card.id, function::FUNCTION_TEXT_KEY, t));
        }
        let part = self.parts_of(card).into_iter().next();
        self.accessories(card, d, fd);
        if let Some(reference) = crate::part_reference::references(doc, card.id).first() {
            for (key, v) in self.configuration(fd, part) {
                if reference.get(&key) != Some(&v) {
                    self.out.changes.push(Change::set(reference.id, &key, v));
                }
            }
        }
        self.points(d, fd, part, &blocks, unmatched);
        self.ports(d, fd, &blocks, unmatched);
        if self.out.changes.len() > before {
            self.out.updated += 1;
        }
    }

    /// The parts of `card`, the main one first, as far as they are candidates.
    fn parts_of(&self, card: &Object) -> Vec<&'a Candidate> {
        crate::part_reference::rows(self.doc, card.id)
            .iter()
            .filter_map(|r| {
                self.parts
                    .iter()
                    .find(|p| p.number == r.number && p.variant == r.variant)
            })
            .collect()
    }

    fn points(
        &mut self,
        d: &Device,
        fd: &Device,
        part: Option<&'a Candidate>,
        blocks: &[(Block, String)],
        unmatched: &mut BTreeSet<ObjectId>,
    ) {
        let doc = self.doc;
        let ids = self.options.matching == Match::Ids;
        let mut left: Vec<&Point> = d.points.iter().collect();
        let mut take = |fits: &dyn Fn(&Point) -> bool| {
            let k = left.iter().position(|p| fits(p))?;
            Some(left.remove(k))
        };
        // The surest match first, over all points: by GUID, by designation, by channel.
        let mut found: Vec<Option<&Point>> = vec![None; fd.points.len()];
        for (fp, f) in fd.points.iter().zip(&mut found) {
            if ids && !fp.guid.is_empty() {
                *f = take(&|p| p.guid == fp.guid);
            }
        }
        for (fp, f) in fd.points.iter().zip(&mut found) {
            if f.is_none() && !fp.designation.is_empty() {
                *f = take(&|p| p.plug == fp.plug && p.designation == fp.designation);
            }
        }
        for (fp, f) in fd.points.iter().zip(&mut found) {
            if f.is_none() && fp.designation.is_empty() {
                *f = take(&|p| {
                    p.subdevice == fp.subdevice && p.kind == fp.kind && p.number == fp.number
                });
            }
        }
        let mut fresh = Vec::new();
        for (fp, f) in fd.points.iter().zip(found) {
            match f.and_then(|p| Some((p, doc.get(p.function)?))) {
                Some((p, o)) => {
                    unmatched.remove(&o.id);
                    self.update_point(o, p, fp, d);
                }
                None => fresh.push(fp),
            }
        }
        let have: BTreeSet<&str> = d.points.iter().map(|p| p.designation.as_str()).collect();
        self.create_points(&fresh, part, blocks, &have);
    }

    fn update_point(&mut self, o: &'a Object, p: &Point, fp: &Point, d: &Device) {
        self.set_guid(o, &p.guid, &fp.guid);
        let shown = plc::identity(self.doc, o, self.c)
            .and_then(|id| self.shown.get(&id))
            .cloned()
            .unwrap_or_default();
        let r = Function(o).representation();
        let mut reps: Vec<&'a Object> = vec![o];
        reps.extend(
            shown
                .into_iter()
                .filter(|x| x.id != o.id && Function(x).representation() != r),
        );
        if fp.kind != p.kind {
            if reps
                .iter()
                .all(|o| is_multifunction(Function(o).definition_key()))
            {
                for o in &reps {
                    self.out.changes.extend(signal_changes(o, fp.kind));
                }
            } else {
                self.message(OTHER_KIND, [d.dt.clone(), p.designation.clone()]);
            }
        }
        let values = point_values(fp);
        for o in &reps {
            self.set(o, &values);
        }
        // PLC-044: a point without a symbolic address any more goes; its own stays until then.
        self.mark(o, fp.symbolic.is_empty() && !p.symbolic.is_empty());
        let (doc, c) = (self.doc, self.c);
        let symbolic: Vec<String> = reps.iter().map(|o| self.tracking.automatic(o)).collect();
        self.merge(&reps, plc::SYMBOLIC_ADDRESS_KEY, &symbolic, &fp.symbolic);
        let plugs: Vec<String> = reps.iter().map(|o| plc::plug_designation(doc, o)).collect();
        self.merge(&reps, plc::PLUG_KEY, &plugs, &fp.plug);
        let channels: Vec<String> = reps
            .iter()
            .map(|o| plc::channel_designation(doc, o, c))
            .collect();
        self.merge(&reps, plc::CHANNEL_KEY, &channels, &fp.channel);
        if !fp.texts.is_empty() {
            for o in reps {
                self.function_text(o, &fp.texts);
            }
        }
    }

    /// Writes imported `value` of property `key` into the representations `reps` PLC-042's
    /// rule picks, `automatic` their automatic values. Nothing when they all show it already.
    fn merge(&mut self, reps: &[&Object], key: &'static str, automatic: &[String], value: &str) {
        if value.is_empty() || automatic.iter().all(|a| a == value) {
            return;
        }
        let values: Vec<(&str, &str)> = reps
            .iter()
            .zip(automatic)
            .map(|(o, a)| (o.text(key), a.as_str()))
            .collect();
        for (o, take) in reps.iter().zip(merge_targets(&values)) {
            if take && o.text(key) != value {
                self.out
                    .changes
                    .push(Change::set(o.id, key, Value::Text(value.to_string())));
            }
        }
    }

    /// The imported function text at point `o` (PLC-042): over its own; else over the path
    /// function text it adopts; else as its own.
    fn function_text(&mut self, o: &'a Object, texts: &BTreeMap<String, String>) {
        let own = o.get(function::FUNCTION_TEXT_KEY);
        let has_own = match own {
            Some(Value::MlText(m)) => !m.is_empty(),
            Some(Value::Text(t)) => !t.is_empty(),
            _ => false,
        };
        if !has_own
            && let Some(path) = crate::path_text::source(self.doc, o, &self.options.found.path_text)
        {
            if crate::path_text::is(path) {
                let old = path.get(crate::text::CONTENT_KEY);
                let new = merged(old, texts);
                let shown = new.as_ref().or(old);
                match self.texts.get(&path.id) {
                    // Another point of the path gave it this text already.
                    Some(written) if Some(written) == shown => return,
                    Some(_) => {}
                    None => {
                        if let Some(shown) = shown {
                            self.texts.insert(path.id, shown.clone());
                        }
                        if let Some(new) = new {
                            self.out.changes.push(Change::set(
                                path.id,
                                crate::text::CONTENT_KEY,
                                new,
                            ));
                        }
                        return;
                    }
                }
            } else if merged(path.get(function::FUNCTION_TEXT_KEY), texts).is_none() {
                // It shows the text of the device it is connected to, which the file repeats.
                return;
            }
        }
        if let Some(t) = merged(own, texts) {
            self.out
                .changes
                .push(Change::set(o.id, function::FUNCTION_TEXT_KEY, t));
        }
    }

    /// New unplaced points (PLC-042): their designations from the file, else from the part's
    /// signal points of their kind in order, else ?1…?n beside those `have` holds.
    fn create_points(
        &mut self,
        points: &[&Point],
        part: Option<&Candidate>,
        blocks: &[(Block, String)],
        have: &BTreeSet<&str>,
    ) {
        let signals = part.map_or(&[][..], |p| &p.signals);
        let mut used: Vec<bool> = signals
            .iter()
            .map(|s| {
                have.contains(s.designation.as_str())
                    || points.iter().any(|p| p.designation == s.designation)
            })
            .collect();
        let mut n = 0;
        for fp in points {
            let template = if fp.designation.is_empty() {
                let k = (0..signals.len())
                    .find(|k| !used[*k] && signals[*k].kind.is_none_or(|kind| kind == fp.kind));
                k.map(|k| {
                    used[k] = true;
                    &signals[k]
                })
            } else {
                signals.iter().find(|s| {
                    s.designation == fp.designation && s.kind.is_none_or(|kind| kind == fp.kind)
                })
            };
            let multifunction = template.is_some_and(|t| t.kind.is_none());
            let definition = if multifunction {
                format!("{POINT_PREFIX}{MULTIFUNCTION}")
            } else {
                point_definition(fp.kind)
            };
            let mut o = new_function(self.root, &definition, blocks);
            if multifunction {
                for change in signal_changes(&o, fp.kind) {
                    if let Change::SetProp {
                        key,
                        slot,
                        value: Some(v),
                        ..
                    } = change
                    {
                        o.props.insert_raw(&key, slot, v);
                    }
                }
            }
            insert(&mut o, point_values(fp));
            if fp.designation.is_empty() {
                let designation = template.map_or_else(
                    || loop {
                        n += 1;
                        let d = format!("?{n}");
                        if !have.contains(d.as_str()) {
                            break d;
                        }
                    },
                    |t| t.designation.clone(),
                );
                o.props.insert_raw(
                    crate::symbol::POINT_DESIGNATION,
                    1,
                    Value::Text(designation),
                );
            }
            let mut values = Values::new();
            text(&mut values, plc::PLUG_KEY, 0, &fp.plug);
            text(&mut values, plc::CHANNEL_KEY, 0, &fp.channel);
            text(&mut values, plc::SYMBOLIC_ADDRESS_KEY, 0, &fp.symbolic);
            insert(&mut o, values);
            if let Some(t) = text_value(&fp.texts) {
                o.props.insert_raw(function::FUNCTION_TEXT_KEY, 0, t);
            }
            self.insert(o, &fp.guid);
        }
    }

    /// Adds new object `o` with its GUID. Created anew without matching, the file's GUIDs
    /// stay with the functions they name: the copies get none, and the next export gives them
    /// their own.
    fn insert(&mut self, mut o: Object, guid: &str) {
        if self.options.matching != Match::None {
            insert_guid(&mut o, guid);
        }
        self.out.changes.push(Change::Insert(o));
        self.out.created += 1;
    }

    fn ports(
        &mut self,
        d: &Device,
        fd: &Device,
        blocks: &[(Block, String)],
        unmatched: &mut BTreeSet<ObjectId>,
    ) {
        let doc = self.doc;
        let ids = self.options.matching == Match::Ids;
        let mut left: Vec<&Port> = d.ports.iter().collect();
        for fp in &fd.ports {
            let k = left
                .iter()
                .position(|p| ids && !fp.guid.is_empty() && p.guid == fp.guid)
                .or_else(|| {
                    left.iter()
                        .position(|p| p.plug == fp.plug && p.interface == fp.interface)
                });
            match k
                .map(|k| left.remove(k))
                .and_then(|p| Some((p, doc.get(p.function)?)))
            {
                Some((p, o)) => {
                    unmatched.remove(&o.id);
                    self.mark(o, false);
                    self.set_guid(o, &p.guid, &fp.guid);
                    self.set(o, &port_values(fp));
                }
                None => self.create_port(fp, blocks),
            }
        }
    }

    fn create_port(&mut self, p: &Port, blocks: &[(Block, String)]) {
        let mut o = new_function(self.root, PORT_DEFINITION, blocks);
        insert(&mut o, port_values(p));
        o.props.insert_raw(
            plc::CONFIGURATION_PROJECT_KEY,
            0,
            Value::Text(self.project.to_string()),
        );
        self.insert(o, &p.guid);
    }

    /// The values of the file's configuration values as part reference properties (PLC-047):
    /// each for the first property of the part, else of the project, it is written for.
    fn configuration(&mut self, fd: &Device, part: Option<&Candidate>) -> Vec<(String, Value)> {
        let mut out = Vec::new();
        for (name, value) in &fd.extras.configuration_values {
            let property = part
                .into_iter()
                .flat_map(|p| &p.configuration)
                .chain(&self.configuration)
                .find(|(key, _)| ex::configuration_name(key) == name)
                .and_then(|(key, t)| {
                    let v = px::decode(value, *t, ex::CONFIGURATION_LENGTHS).ok()?;
                    Some((key.clone(), v))
                });
            match property {
                Some(p) => out.push(p),
                None => {
                    self.message(NO_CONFIGURATION_PROPERTY, [fd.dt.clone(), name.clone()]);
                }
            }
        }
        out
    }

    /// The part references of accessories `new` with their GUIDs (PLC-044).
    fn accessory_rows<'b>(
        &mut self,
        fd: &Device,
        new: impl IntoIterator<Item = &'b Accessory>,
    ) -> Vec<crate::part_reference::Row> {
        let mut out = Vec::new();
        for a in new {
            let wanted = no_blanks(&a.type_designation);
            let part = self
                .parts
                .iter()
                .find(|p| p.type_designation == a.type_designation)
                .or_else(|| {
                    self.parts
                        .iter()
                        .find(|p| !wanted.is_empty() && no_blanks(&p.type_designation) == wanted)
                });
            let Some(p) = part else {
                self.message(
                    NO_ACCESSORY_PART,
                    [fd.dt.clone(), a.type_designation.clone()],
                );
                continue;
            };
            let mut row = crate::part_reference::Row::new(&p.number, &p.variant);
            if !a.guid.is_empty() && self.options.matching != Match::None {
                row.data.insert(
                    ex::ACCESSORY_GUID_KEY.to_string(),
                    Value::Text(a.guid.clone()),
                );
            }
            self.out.parts.push((p.number.clone(), p.variant.clone()));
            out.push(row);
        }
        out
    }

    /// The accessories of the file `card` does not have yet, after its parts.
    fn accessories(&mut self, card: &Object, d: &Device, fd: &Device) {
        let mut left: Vec<&Accessory> = d.accessories.iter().collect();
        let mut new = Vec::new();
        for a in &fd.accessories {
            let k = left
                .iter()
                .position(|m| !a.guid.is_empty() && m.guid == a.guid)
                .or_else(|| {
                    left.iter()
                        .position(|m| m.type_designation == a.type_designation)
                });
            match k {
                Some(k) => {
                    left.remove(k);
                }
                None => new.push(a),
            }
        }
        let rows = self.accessory_rows(fd, new);
        let after = crate::part_reference::references(self.doc, card.id).len() as i64;
        let Ok(references) = crate::part_reference::new_references(card.id, &rows) else {
            return;
        };
        for (k, change) in (1..).zip(references) {
            if let Change::Insert(mut o) = change {
                o.props.insert_raw(
                    crate::part_reference::POSITION_KEY,
                    0,
                    Value::Int(after + k),
                );
                self.out.changes.push(Change::Insert(o));
            }
        }
    }

    fn create_device(&mut self, fd: &Device) {
        let blocks = if fd.dt.is_empty() {
            self.new_identifier()
        } else {
            self.blocks(&fd.dt)
        };
        let mut card = new_function(self.root, plc::BOX_DEFINITION, &blocks);
        card.props
            .insert_raw(function::MAIN_KEY, 0, Value::Bool(true));
        let mut values = card_values(fd, false);
        text(&mut values, plc::CONFIGURATION_PROJECT_KEY, 0, self.project);
        if let Some(cpu) = &fd.cpu {
            text(&mut values, plc::CPU_NAME_KEY, 1, short_cpu(cpu));
        }
        insert(&mut card, values);
        if let Some(t) = text_value(&fd.texts) {
            card.props.insert_raw(function::FUNCTION_TEXT_KEY, 0, t);
        }
        let dt = Function(&card).device_key(self.c);
        let part = part_of(fd, self.parts);
        let id = card.id;
        self.out.devices.push(id);
        self.insert(card, &fd.guid);
        match part {
            Some(p) => {
                let mut main = crate::part_reference::Row::new(&p.number, &p.variant);
                main.data.extend(self.configuration(fd, part));
                self.out.parts.push((p.number.clone(), p.variant.clone()));
                let mut rows = vec![main];
                rows.extend(self.accessory_rows(fd, &fd.accessories));
                if let Ok(refs) = crate::part_reference::new_references(id, &rows) {
                    self.out.changes.extend(refs);
                }
            }
            None => match fd.identification.as_ref().map(label) {
                Some(i) if !i.is_empty() => self.message(NO_PART, [dt, i]),
                _ => self.message(NOT_IDENTIFIED, [dt]),
            },
        }
        let points: Vec<&Point> = fd.points.iter().collect();
        self.create_points(&points, part, &blocks, &BTreeSet::new());
        for p in &fd.ports {
            self.create_port(p, &blocks);
        }
    }

    /// A symbolic address without a point (PLC-044): updated in the assignment list, or added.
    fn free_address(
        &mut self,
        f: &FreeAddress,
        mine: &[FreeAddress],
        unmatched: &mut BTreeSet<ObjectId>,
    ) {
        let cpu = self.cpu(&f.cpu);
        let mut open = mine
            .iter()
            .filter(|m| self.options.matching != Match::None && unmatched.contains(&m.entry));
        let by_guid = open.clone().find(|m| {
            self.options.matching == Match::Ids && !f.guid.is_empty() && m.guid == f.guid
        });
        let existing = by_guid.or_else(|| {
            open.find(|m| {
                m.cpu == cpu
                    && (m.symbolic == f.symbolic
                        || (!f.address.is_empty() && m.address == f.address))
            })
        });
        let mut values = Values::new();
        text(&mut values, plc::ADDRESS_KEY, 0, &f.address);
        text(&mut values, plc::DATA_TYPE_KEY, 0, &f.data_type);
        text(&mut values, plc::SYMBOLIC_ADDRESS_KEY, 0, &f.symbolic);
        match existing.and_then(|m| Some((m, self.doc.get(m.entry)?))) {
            Some((m, o)) => {
                unmatched.remove(&o.id);
                self.mark(o, false);
                self.set_guid(o, &m.guid, &f.guid);
                self.set(o, &values);
                if let Some(t) = merged(o.get(function::FUNCTION_TEXT_KEY), &f.texts) {
                    self.out
                        .changes
                        .push(Change::set(o.id, function::FUNCTION_TEXT_KEY, t));
                }
            }
            None => {
                let mut o = Object::new(crate::plc_list::FREE_CLASS);
                o.parent = Some(self.root);
                text(&mut values, crate::plc_list::CPU_KEY, 0, &cpu);
                insert(&mut o, values);
                if let Some(t) = text_value(&f.texts) {
                    o.props.insert_raw(function::FUNCTION_TEXT_KEY, 0, t);
                }
                self.insert(o, &f.guid);
            }
        }
    }

    /// TRM-001: the terminals of the file's strips the project lacks, created unplaced.
    fn terminals(&mut self, file: &Model) {
        let doc = self.doc;
        let have: BTreeSet<(String, String)> = crate::terminal::strips(doc, self.c)
            .into_iter()
            .flat_map(|s| {
                s.terminals
                    .iter()
                    .filter_map(|id| doc.get(*id))
                    .map(|o| (s.key.clone(), crate::terminal::designation(o).to_string()))
                    .collect::<Vec<_>>()
            })
            .collect();
        for s in &file.strips {
            let key = self.key(&s.dt);
            for t in &s.terminals {
                if !have.contains(&(key.clone(), t.clone())) {
                    let mut o = new_function(self.root, TERMINAL_DEFINITION, &self.blocks(&s.dt));
                    o.props
                        .insert_raw(crate::terminal::DESIGNATION_KEY, 0, Value::Text(t.clone()));
                    self.insert(o, "");
                }
            }
        }
    }
}

/// The name of a CPU without its configuration project and station (PLC-001: it has no dot).
fn short_cpu(full: &str) -> &str {
    full.rsplit('.').next().unwrap_or(full)
}

fn new_function(root: ObjectId, definition: &str, blocks: &[(Block, String)]) -> Object {
    let mut o = Object::new(function::CLASS);
    o.parent = Some(root);
    o.props
        .insert_raw(function::DEFINITION_KEY, 0, Value::Text(definition.into()));
    for (b, v) in blocks {
        o.props.insert_raw(b.key(), 0, Value::Text(v.clone()));
    }
    o
}

/// The devices, points and free symbolic addresses marked for deletion by an import (PLC-044),
/// for the check listing them.
pub fn marked(doc: &Document) -> Vec<&Object> {
    doc.of_class(function::CLASS)
        .filter(|o| plc::kind(o).is_some())
        .chain(doc.of_class(crate::plc_list::FREE_CLASS))
        .filter(|o| matches!(o.get(ex::MARKED_FOR_DELETION_KEY), Some(Value::Bool(true))))
        .collect()
}

/// The check messages of what is marked for deletion (PLC-044).
pub fn issues(doc: &Document, c: &Completion) -> Vec<crate::check::Issue> {
    marked(doc)
        .into_iter()
        .map(|o| {
            let name = if o.class == function::CLASS {
                Function(o).device_key(c)
            } else {
                o.text(plc::SYMBOLIC_ADDRESS_KEY).to_string()
            };
            crate::check::Issue::new(o.id, crate::check::numbers::PLC_MARKED_FOR_DELETION, [name])
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Session;
    use crate::props::PropertyRegistry;

    fn ty(d: &str, od: &str) -> Identification {
        Identification::TypeDesignation {
            designation: d.into(),
            object_description: od.into(),
        }
    }

    fn part(n: &str, t: &str, od: &str) -> Candidate {
        Candidate {
            number: n.into(),
            type_designation: t.into(),
            object_description: od.into(),
            ..Candidate::default()
        }
    }

    #[test]
    fn parts_are_allocated_by_designation_wildcards_and_blanks() {
        let parts = [
            part("A", "6ES7 131", ""),
            part("B", "6ES7 132", "DI 16"),
            part("C", "6ES7 132", "DI 32"),
        ];
        assert_eq!(
            allocate(&ty("6ES7 131", ""), 0, &parts).unwrap().number,
            "A"
        );
        // The first part with the object description wins; none matching means no part.
        assert_eq!(
            allocate(&ty("6ES7 132", "DI 32"), 0, &parts)
                .unwrap()
                .number,
            "C"
        );
        assert!(allocate(&ty("6ES7 132", "AI 8"), 0, &parts).is_none());
        assert_eq!(
            allocate(&ty("6ES7 13?", ""), 0, &parts).unwrap().number,
            "A"
        );
        assert_eq!(allocate(&ty("6ES7131", ""), 0, &parts).unwrap().number, "A");
        assert!(wildcard("6E*2", "6ES7 132") && !wildcard("6E?2", "6ES7 132"));
        // PLC-043 AC: an unknown order number is listed once.
        let file = Model {
            devices: vec![device("A1", ty("9999", "")), device("A2", ty("9999", ""))],
            ..Model::default()
        };
        assert_eq!(missing_parts(&file, &parts), ["9999"]);
    }

    #[test]
    fn the_merge_rule_across_representation_types() {
        assert_eq!(merge_targets(&[("a", ""), ("b", "")]), [true, true]);
        assert_eq!(merge_targets(&[("", "x"), ("", "x")]), [true, true]);
        assert_eq!(merge_targets(&[("a", "x"), ("", "y")]), [true, true]);
        assert_eq!(merge_targets(&[("a", "x"), ("", "x")]), [true, false]);
    }

    fn device(dt: &str, id: Identification) -> Device {
        Device {
            dt: dt.into(),
            station: "S".into(),
            on_rack: "R1".into(),
            position: "2".into(),
            identification: Some(id),
            points: (0..3)
                .map(|k| Point {
                    guid: format!("g-{dt}-{k}"),
                    number: k,
                    address: format!("I0.{k}"),
                    symbolic: format!("S{k}"),
                    data_type: "BOOL".into(),
                    ..point(Kind::DigitalInput)
                })
                .collect(),
            ..Device::default()
        }
    }

    fn point(kind: Kind) -> Point {
        Point {
            function: ObjectId::new(),
            guid: String::new(),
            kind,
            plug: String::new(),
            designation: String::new(),
            channel: String::new(),
            number: 0,
            address: String::new(),
            symbolic: String::new(),
            udt_name: String::new(),
            udt_type: String::new(),
            data_type: String::new(),
            texts: BTreeMap::new(),
            subdevice: 0,
        }
    }

    fn matching(matching: Match) -> Options {
        Options {
            matching,
            ..Options::default()
        }
    }

    #[test]
    fn points_without_designations_on_a_card_without_part_are_numbered() {
        // PLC-042 AC: ?1..?n; re-importing creates nothing new and marks what the file lacks.
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        let root = Object::new(crate::props::class::PROJECT);
        let root_id = root.id;
        s.commit_system("p", vec![Change::Insert(root)]).unwrap();
        let c = Completion::default();
        let mut file = Model {
            project: "CP".into(),
            devices: vec![device("A1", ty("UNKNOWN", ""))],
            ..Model::default()
        };
        file.devices[0].guid = "g-A1".into();
        file.devices[0].extras.drives = vec!["3".into()];
        file.devices[0].extras.subdevices = vec![plc::Subdevice {
            index: 2,
            name: "SD2".into(),
            start_inputs: "20".into(),
            ..Default::default()
        }];
        file.devices[0].points[0].subdevice = 2;
        let i = plan(&s.doc, root_id, "CP", &file, &[], &matching(Match::Ids), &c);
        assert_eq!(i.messages.len(), 1, "{:?}", i.messages);
        assert_eq!(i.created, 4);
        s.commit_system("import", i.changes).unwrap();
        let mut designations: Vec<String> = s
            .doc
            .of_class(function::CLASS)
            .filter(|o| plc::is_point(o))
            .map(|o| {
                o.props
                    .get(crate::symbol::POINT_DESIGNATION, 1)
                    .and_then(Value::as_text)
                    .unwrap_or("")
                    .to_string()
            })
            .collect();
        designations.sort();
        assert_eq!(designations, ["?1", "?2", "?3"]);
        let card = s
            .doc
            .of_class(function::CLASS)
            .find(|o| plc::is_box(o))
            .unwrap();
        assert_eq!(ex::drives(card), ["3"]);
        assert_eq!(plc::subdevices(card)[0].start_inputs, "20");
        assert!(
            s.doc
                .of_class(function::CLASS)
                .any(|o| plc::subdevice_index(o) == 2)
        );
        // The same file again: matched by GUID, nothing created.
        let again = plan(&s.doc, root_id, "CP", &file, &[], &matching(Match::Ids), &c);
        assert_eq!(again.created, 0, "{again:?}");
        assert_eq!(again.marked, 0);
        // IMPORTMATCH 2: no matching, everything new, nothing marked.
        let fresh = plan(
            &s.doc,
            root_id,
            "CP",
            &file,
            &[],
            &matching(Match::None),
            &c,
        );
        assert_eq!((fresh.created, fresh.marked), (4, 0));
        // Without its last point, that point is marked for deletion.
        file.devices[0].points.pop();
        let less = plan(&s.doc, root_id, "CP", &file, &[], &matching(Match::Ids), &c);
        assert_eq!(less.marked, 1);
        s.commit_system("less", less.changes).unwrap();
        assert_eq!(issues(&s.doc, &c).len(), 1);
    }

    use crate::page::PageType;
    use crate::plc::tests::{DI, P, SUPPLY, c, t};
    use crate::plc_symbolic::{UDT_NAME_KEY, UDT_TYPE_KEY};
    use seized_geom::pt;

    const OVERVIEW: Value = Value::Int(2);

    fn root(doc: &Document) -> ObjectId {
        doc.of_class(crate::props::class::PROJECT)
            .next()
            .unwrap()
            .id
    }

    fn file(devices: Vec<Device>) -> Model {
        Model {
            project: "CP".into(),
            devices,
            ..Model::default()
        }
    }

    /// Imports `file` into configuration project CP and returns the plan.
    fn import(s: &mut Session, file: &Model, parts: &[Candidate], o: &Options) -> Import {
        let r = root(&s.doc);
        let i = plan(&s.doc, r, "CP", file, parts, o, &c());
        s.commit("import", i.changes.clone()).unwrap();
        i
    }

    fn the(s: &Session, what: impl Fn(&Object) -> bool) -> &Object {
        s.doc
            .of_class(function::CLASS)
            .find(|o| what(o))
            .expect("a function")
    }

    /// Card A1 of configuration project CP with input 1.
    fn card() -> (P, ObjectId, ObjectId) {
        let mut p = P::new(PageType::SchematicMultiLine);
        let a1 = p.add(
            plc::BOX_DEFINITION,
            "A1",
            None,
            &[
                (plc::CONFIGURATION_PROJECT_KEY, t("CP")),
                (function::MAIN_KEY, Value::Bool(true)),
            ],
        );
        let di = p.point(DI, "A1", pt(0.0, 0.0), "1", &[]);
        (p, a1, di)
    }

    /// The file's device for that card with its point `p`.
    fn same_card(p: Point) -> Device {
        Device {
            dt: "A1".into(),
            points: vec![Point {
                designation: "1".into(),
                ..p
            }],
            ..Device::default()
        }
    }

    #[test]
    fn a_guid_finds_a_renamed_device_and_the_files_dt_wins() {
        // PLC-025: a DT in the file overwrites the project's, an empty one keeps it.
        let (mut p, a1, di) = card();
        p.s.commit("guid", vec![ex::set_guid(a1, "g".into())])
            .unwrap();
        let mut d = same_card(point(Kind::DigitalInput));
        d.guid = "g".into();
        d.dt = "A7".into();
        let i = import(&mut p.s, &file(vec![d.clone()]), &[], &Options::default());
        assert_eq!((i.created, i.marked), (0, 0), "{i:?}");
        for id in [a1, di] {
            assert_eq!(p.o(id).text(Block::Device.key()), "A7");
        }
        d.dt.clear();
        import(&mut p.s, &file(vec![d]), &[], &Options::default());
        assert_eq!(p.o(a1).text(Block::Device.key()), "A7");
    }

    #[test]
    fn new_devices_without_a_dt_get_an_identifier_with_a_question_mark() {
        // PLC-025: of the identifier set when the setting is on, else a plain number.
        let d = || Device {
            points: vec![point(Kind::DigitalInput)],
            ..Device::default()
        };
        for (assign_identifier, expected) in [(true, ["?A1", "?A2"]), (false, ["?1", "?2"])] {
            let mut p = P::new(PageType::SchematicMultiLine);
            let o = Options {
                assign_identifier,
                ..Options::default()
            };
            import(&mut p.s, &file(vec![d(), d()]), &[], &o);
            let mut dts: Vec<&str> =
                p.s.doc
                    .of_class(function::CLASS)
                    .filter(|o| plc::is_box(o))
                    .map(|o| o.text(Block::Device.key()))
                    .collect();
            dts.sort_unstable();
            assert_eq!(dts, expected);
        }
    }

    #[test]
    fn parts_give_designations_multifunction_points_and_their_variant() {
        // PLC-042, PLC-044: the templates' designations in order, a multifunction point where
        // the part has one, the variant with as many bus ports as the device.
        let signal = |d: &str, kind| SignalPoint {
            designation: d.into(),
            kind,
        };
        let one = Candidate {
            bus_ports: 1,
            ..part("ET", "6ES7", "")
        };
        let two = Candidate {
            variant: "2".into(),
            bus_ports: 2,
            signals: vec![
                signal("DO1", Some(Kind::DigitalOutput)),
                signal("DI1", Some(Kind::DigitalInput)),
                signal("M1", None),
            ],
            configuration: vec![("Vendor.Level".into(), ValueType::Text)],
            ..part("ET", "6ES7", "")
        };
        let accessory = part("ACC", "6ES7 9", "");
        let mut d = device("A1", ty("6ES7", ""));
        d.points = vec![
            point(Kind::DigitalInput),
            Point {
                symbolic: "Out".into(),
                ..point(Kind::DigitalOutput)
            },
            Point {
                number: 1,
                ..point(Kind::DigitalOutput)
            },
            Point {
                number: 1,
                ..point(Kind::DigitalInput)
            },
        ];
        d.ports = ["P1", "P2"]
            .map(|plug| Port {
                plug: plug.into(),
                bus: BusSystem::Profinet,
                ..Port::default()
            })
            .into();
        d.accessories = vec![Accessory {
            reference: ObjectId::new(),
            guid: "acc".into(),
            part: String::new(),
            type_designation: "6ES7 9".into(),
        }];
        d.extras.configuration_values = vec![
            ("Level".into(), "4 bar".into()),
            ("Unknown".into(), "x".into()),
        ];
        let p = P::new(PageType::SchematicMultiLine);
        let r = root(&p.s.doc);
        let i = plan(
            &p.s.doc,
            r,
            "CP",
            &file(vec![d]),
            &[one, two, accessory],
            &Options::default(),
            &c(),
        );
        assert_eq!(
            i.parts,
            [("ET".into(), "2".into()), ("ACC".into(), String::new())]
        );
        assert_eq!(i.messages.len(), 1, "{:?}", i.messages);
        assert_eq!(i.messages[0].text, NO_CONFIGURATION_PROPERTY);
        let new: Vec<&Object> = i
            .changes
            .iter()
            .filter_map(|c| match c {
                Change::Insert(o) => Some(o),
                _ => None,
            })
            .collect();
        let points: Vec<(String, Option<Kind>)> = new
            .iter()
            .filter(|o| plc::is_active_io(o))
            .map(|o| {
                let d = o.props.get(crate::symbol::POINT_DESIGNATION, 1);
                (
                    d.and_then(Value::as_text).unwrap_or("").to_string(),
                    plc::kind(o),
                )
            })
            .collect();
        assert_eq!(
            points,
            [
                ("DI1".to_string(), Some(Kind::DigitalInput)),
                ("DO1".to_string(), Some(Kind::DigitalOutput)),
                ("M1".to_string(), Some(Kind::DigitalOutput)),
                ("?1".to_string(), Some(Kind::DigitalInput)),
            ]
        );
        let references: Vec<&&Object> = new
            .iter()
            .filter(|o| o.class == crate::part_reference::CLASS)
            .collect();
        assert_eq!(references[0].text("Vendor.Level"), "4 bar");
        assert_eq!(references[1].text(ex::ACCESSORY_GUID_KEY), "acc");
    }

    #[test]
    fn imported_values_follow_the_merge_rule_in_every_representation() {
        // PLC-042: symbolic address, plug and channel designation over the representations.
        let (mut p, _, di) = card();
        let overview = p.point(
            DI,
            "A1",
            pt(50.0, 0.0),
            "1",
            &[(function::REPRESENTATION_KEY, OVERVIEW)],
        );
        assert_ne!(
            Function(p.o(di)).representation(),
            Function(p.o(overview)).representation()
        );
        let mut fp = Point {
            symbolic: "Start".into(),
            channel: "0".into(),
            udt_name: "Motor".into(),
            udt_type: "MotorType".into(),
            data_type: "BOOL".into(),
            ..point(Kind::DigitalInput)
        };
        let f = file(vec![same_card(fp.clone())]);
        import(&mut p.s, &f, &[], &Options::default());
        for id in [di, overview] {
            let o = p.o(id);
            assert_eq!(o.text(plc::SYMBOLIC_ADDRESS_KEY), "Start");
            assert_eq!(o.text(plc::CHANNEL_KEY), "0");
            assert_eq!(o.text(plc::DATA_TYPE_KEY), "BOOL");
            assert_eq!(o.text(UDT_NAME_KEY), "Motor");
            assert_eq!(o.text(UDT_TYPE_KEY), "MotorType");
        }
        let again = import(&mut p.s, &f, &[], &Options::default());
        assert!(again.changes.is_empty(), "{:?}", again.changes);
        // PLC-044: without a symbolic address in the file the point goes, its own stays.
        fp.symbolic.clear();
        let f = file(vec![same_card(fp)]);
        let gone = import(&mut p.s, &f, &[], &Options::default());
        assert_eq!(gone.marked, 1);
        assert_eq!(p.o(di).text(plc::SYMBOLIC_ADDRESS_KEY), "Start");
        let still = import(&mut p.s, &f, &[], &Options::default());
        assert!(still.changes.is_empty(), "{:?}", still.changes);
    }

    #[test]
    fn a_function_text_goes_where_the_point_takes_its_own_from() {
        // PLC-042: its own is overwritten, without one the path function text it adopts.
        let (mut p, _, di) = card();
        let with = |text: &str| {
            let texts = BTreeMap::from([("en".to_string(), text.to_string())]);
            file(vec![same_card(Point {
                texts,
                ..point(Kind::DigitalInput)
            })])
        };
        let en = |s: &str| Value::MlText(MlText::single(Lang::new("en"), s));
        let (path, change) = crate::text::new_text(
            p.page,
            pt(0.0, 40.0),
            [
                (crate::text::CONTENT_KEY, en("Pump\non")),
                (crate::path_text::KEY, Value::Bool(true)),
            ],
        );
        p.s.commit("path", vec![change]).unwrap();
        assert!(
            crate::path_text::source(&p.s.doc, p.o(di), &Default::default()).is_some(),
            "the point adopts the text"
        );
        let same = import(&mut p.s, &with("Pump on"), &[], &Options::default());
        assert!(same.changes.is_empty(), "{:?}", same.changes);
        import(&mut p.s, &with("Fan on"), &[], &Options::default());
        assert_eq!(p.o(path).get(crate::text::CONTENT_KEY), Some(&en("Fan on")));
        assert_eq!(p.o(di).get(function::FUNCTION_TEXT_KEY), None);
        p.s.commit("rm", vec![Change::Remove(path)]).unwrap();
        for text in ["Valve", "Door"] {
            import(&mut p.s, &with(text), &[], &Options::default());
            assert_eq!(p.o(di).get(function::FUNCTION_TEXT_KEY), Some(&en(text)));
        }
    }

    #[test]
    fn free_addresses_and_card_data_are_imported_and_matched_again() {
        // PLC-044, PLC-017, PLC-023: free symbolic addresses, address areas, safety
        // addresses; the CPU's name moves to the configuration project imported into.
        let mut p = P::new(PageType::SchematicMultiLine);
        p.add(SUPPLY, "A9", None, &[]);
        let mut cpu = device("K1", ty("CPU", ""));
        cpu.points.clear();
        cpu.is_cpu = true;
        cpu.cpu = Some("Old.S.C".into());
        cpu.rack = "R1".into();
        cpu.inputs = ex::Area {
            start: "4".into(),
            length: "16".into(),
        };
        cpu.outputs = ex::Area {
            start: "8".into(),
            length: "8".into(),
        };
        cpu.safety.source = "1".into();
        cpu.safety.target = "77".into();
        cpu.extras = ex::Extras {
            subdevices: vec![plc::Subdevice {
                index: plc::SUBDEVICES,
                name: "Sub".into(),
                position: "2".into(),
                start_inputs: "20".into(),
                start_outputs: "30".into(),
                type_designation: "T".into(),
                safety: cpu.safety.clone(),
                ..plc::Subdevice::default()
            }],
            drives: vec!["1".into(), "3".into()],
            drive_type: "Converter".into(),
            template: "D".into(),
            station_template: "S".into(),
            configuration_values: Vec::new(),
        };
        let extras = cpu.extras.clone();
        let free = FreeAddress {
            guid: "f".into(),
            cpu: "Old.S.C".into(),
            address: "M1.0".into(),
            symbolic: "Lamp".into(),
            data_type: "BOOL".into(),
            ..FreeAddress::default()
        };
        let mut f = file(vec![cpu]);
        f.project = "Old".into();
        f.free = vec![free];
        import(&mut p.s, &f, &[], &Options::default());
        let k1 = the(&p.s, plc::is_cpu);
        assert_eq!(plc::cpu_of_box(k1).as_deref(), Some("CP.S.C"));
        assert_eq!(plc::start_addresses(k1), ("4", "8"));
        assert_eq!(k1.text(plc::SAFETY_KEYS[1]), "77");
        let mine = Model::build(&p.s.doc, "CP", &c(), &Determination::default());
        assert_eq!(mine.free.len(), 1);
        assert_eq!(mine.free[0].cpu, "CP.S.C");
        assert_eq!(mine.devices[0].extras, extras);
        let again = import(&mut p.s, &f, &[], &Options::default());
        assert!(again.changes.is_empty(), "{:?}", again.changes);
        f.free.clear();
        let gone = import(&mut p.s, &f, &[], &Options::default());
        assert_eq!(gone.marked, 1);
        assert_eq!(issues(&p.s.doc, &c()).len(), 1);
    }

    #[test]
    fn the_part_check_compares_subdevices_too() {
        // PLC-043: a subdevice by its position and identification.
        let sub = |ty: &str| plc::Subdevice {
            index: 1,
            position: "1".into(),
            type_designation: ty.into(),
            ..plc::Subdevice::default()
        };
        let parts = [Candidate {
            subdevices: vec![sub("X1")],
            ..part("A", "6ES7", "")
        }];
        let mut d = device("A1", ty("6ES7", ""));
        d.extras.subdevices = vec![sub("X1")];
        assert!(missing_parts(&file(vec![d.clone()]), &parts).is_empty());
        d.extras.subdevices = vec![sub("X2")];
        assert_eq!(missing_parts(&file(vec![d]), &parts), ["6ES7 / 1: X2"]);
    }
}
