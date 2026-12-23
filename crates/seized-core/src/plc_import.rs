//! PLC configuration import (T9.3, ADR-0144; spec PLC-042, PLC-043, PLC-024~, TRM-001~): a
//! configuration file read into the exchange model is compared with the project's model of the
//! same configuration project. Devices, ports and points match by GUID first, then by DT and
//! designation; what is missing is created unplaced, what matched is updated (an empty value in
//! the file never overwrites a filled one), and what the file lacks is marked for deletion.
//! Parts are allocated from the candidates the caller passes (project store and central
//! database), by description file and index or by type designation and object description.

use std::collections::{BTreeMap, BTreeSet};

use crate::command::Change;
use crate::device_tag::Completion;
use crate::format::Choice;
use crate::function::{self, Function};
use crate::identifier::Block;
use crate::object::{Document, Object, ObjectId};
use crate::plc::{self, BusSystem, Kind};
use crate::plc_exchange::{self as ex, Device, Identification, Model, Point, Port};
use crate::value::{Lang, MlText, Value};

const POINT_PREFIX: &str = "electrical_engineering/plc_bus/plc_connection_point/plc_connection_point_i_o_1_connection_point/";
/// The general bus port definition ports are created with.
pub const PORT_DEFINITION: &str = "electrical_engineering/plc_bus/plc_connection_point/plc_connection_point_network_bus_cable/network_bus_cable_connection_general";
/// The terminal definition missing terminals are created with (TRM-001).
pub const TERMINAL_DEFINITION: &str = "electrical_engineering/terminals_and_plugs/terminal/terminals_2_connection_points/terminal_general_2_connection_points";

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

/// A part the import can allocate (PLC-042): its identity and the connection point
/// designations of its signal function templates, in template order.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Candidate {
    pub number: String,
    pub variant: String,
    pub type_designation: String,
    pub description_file: String,
    pub index: String,
    pub object_description: String,
    pub signal_designations: Vec<String>,
}

impl Candidate {
    /// Part `part` of `doc` (a parts database or the project's store) as a candidate.
    pub fn of(doc: &Document, part: &Object) -> Candidate {
        let p = crate::parts::Part(part);
        let signal_designations = crate::function_template::templates(doc, part.id)
            .into_iter()
            .filter(|t| {
                let def = t.text(crate::function_template::DEFINITION_KEY);
                [
                    Kind::DigitalInput,
                    Kind::DigitalOutput,
                    Kind::AnalogInput,
                    Kind::AnalogOutput,
                ]
                .iter()
                .any(|k| point_definition(*k) == def)
            })
            .flat_map(|t| {
                crate::function_template::designations(t)
                    .into_iter()
                    .map(|(_, d)| d.to_string())
                    .collect::<Vec<_>>()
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
            signal_designations,
        }
    }
}

/// Every part of `doc` as a candidate.
pub fn candidates(doc: &Document) -> Vec<Candidate> {
    doc.of_class(crate::parts::CLASS)
        .map(|p| Candidate::of(doc, p))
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

/// The part allocated for `id` (PLC-042):
/// * a description file matches the file name and the index in the file;
/// * a type designation matches exactly (case and blanks count), else with the import's `*`
///   and `?` wildcards, else ignoring blanks (AutomationML); among those, the first whose
///   object description equals the import's wins, and none means no part.
pub fn allocate<'a>(id: &Identification, parts: &'a [Candidate]) -> Option<&'a Candidate> {
    match id {
        Identification::DescriptionFile { file, index, .. } => parts.iter().find(|p| {
            p.description_file.eq_ignore_ascii_case(file) && p.index.trim() == index.trim()
        }),
        Identification::TypeDesignation {
            designation,
            object_description,
        } => {
            let pick = |m: &dyn Fn(&Candidate) -> bool| -> Option<&'a Candidate> {
                let found: Vec<&Candidate> = parts.iter().filter(|p| m(p)).collect();
                if found.is_empty() {
                    return None;
                }
                found
                    .into_iter()
                    .find(|p| p.object_description == *object_description)
            };
            let exact = |p: &Candidate| p.type_designation == *designation;
            let wild = |p: &Candidate| {
                (designation.contains('*') || designation.contains('?'))
                    && wildcard(designation, &p.type_designation)
            };
            let blanks = |p: &Candidate| {
                !p.type_designation.is_empty()
                    && no_blanks(&p.type_designation) == no_blanks(designation)
            };
            if parts.iter().any(exact) {
                return pick(&exact);
            }
            if parts.iter().any(wild) {
                return pick(&wild);
            }
            pick(&blanks)
        }
    }
}

/// How an identification reads in messages and the missing-parts list.
pub fn label(id: &Identification) -> String {
    match id {
        Identification::DescriptionFile { file, index, .. } => format!("{file} [{index}]"),
        Identification::TypeDesignation { designation, .. } => designation.clone(),
    }
}

/// The part check (PLC-043): every identification of the file without a part, once each, in
/// file order.
pub fn missing_parts(file: &Model, parts: &[Candidate]) -> Vec<String> {
    let mut seen = BTreeSet::new();
    file.devices
        .iter()
        .filter_map(|d| d.identification.as_ref())
        .filter(|id| allocate(id, parts).is_none())
        .map(label)
        .filter(|l| seen.insert(l.clone()))
        .collect()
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

/// The result of an import plan.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Import {
    pub changes: Vec<Change>,
    pub messages: Vec<String>,
    /// Parts referenced by created devices, to copy into the project's store.
    pub parts: Vec<(String, String)>,
    pub created: usize,
    pub updated: usize,
    pub marked: usize,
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

/// Sets `key` to `value` on `o` when the file has a value and it differs (an empty value never
/// overwrites a filled one, PLC-044).
fn update(out: &mut Vec<Change>, o: &Object, key: &str, value: &str) -> bool {
    if value.is_empty() || o.text(key) == value {
        return false;
    }
    out.push(Change::set(o.id, key, Value::Text(value.to_string())));
    true
}

fn set_guid(id: ObjectId, g: &str) -> Change {
    Change::SetProp {
        id,
        key: ex::GUID_KEY.into(),
        slot: ex::GUID_SLOT,
        value: Some(Value::Text(g.to_string())),
    }
}

fn new_function(root: ObjectId, definition: &str, dt: &str) -> Object {
    let mut o = Object::new(function::CLASS);
    o.parent = Some(root);
    o.props
        .insert_raw(function::DEFINITION_KEY, 0, Value::Text(definition.into()));
    o.props.insert_raw(
        Block::Device.key(),
        0,
        Value::Text(dt.trim_start_matches('-').into()),
    );
    o
}

fn insert_text(o: &mut Object, key: &str, value: &str) {
    if !value.is_empty() {
        o.props.insert_raw(key, 0, Value::Text(value.to_string()));
    }
}

fn port_props(o: &mut Object, p: &Port, project: &str) {
    o.props
        .insert_raw(plc::BUS_SYSTEM_KEY, 0, Value::Int(p.bus.code()));
    insert_text(o, plc::OTHER_BUS_SYSTEM_KEY, &p.other_bus);
    insert_text(o, plc::INTERFACE_KEY, &p.interface);
    insert_text(o, plc::PLUG_KEY, &p.plug);
    insert_text(o, plc::PHYSICAL_NETWORK_KEY, &p.physical_network);
    insert_text(o, plc::LOGICAL_NETWORK_KEY, &p.logical_network);
    insert_text(o, plc::BUS_ID_KEY, &p.bus_id);
    insert_text(o, plc::CONFIGURATION_PROJECT_KEY, project);
    if p.master {
        o.props.insert_raw(plc::MASTER_KEY, 0, Value::Bool(true));
    }
    if p.subdevice > 0 {
        o.props.insert_raw(
            plc::SUBDEVICE_INDEX_KEY,
            0,
            Value::Int(i64::from(p.subdevice)),
        );
    }
    if !p.guid.is_empty() {
        o.props
            .insert_raw(ex::GUID_KEY, ex::GUID_SLOT, Value::Text(p.guid.clone()));
    }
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
    matching: Match,
    c: &Completion,
) -> Import {
    let mine = Model::build(doc, project, c);
    let mut out = Import::default();
    let by_guid: BTreeMap<&str, &Device> = mine
        .devices
        .iter()
        .filter(|d| !d.guid.is_empty())
        .map(|d| (d.guid.as_str(), d))
        .collect();
    let norm = |dt: &str| dt.trim_start_matches('-').to_string();
    let by_dt: BTreeMap<String, &Device> = mine.devices.iter().map(|d| (norm(&d.dt), d)).collect();
    // Every function of the project's model, kept unless the file still has it.
    let mut unmatched: BTreeSet<ObjectId> = mine
        .devices
        .iter()
        .flat_map(|d| {
            std::iter::once(d.card)
                .chain(d.ports.iter().map(|p| p.function))
                .chain(d.points.iter().map(|p| p.function))
        })
        .collect();
    for fd in &file.devices {
        let existing = match matching {
            Match::Ids => by_guid
                .get(fd.guid.as_str())
                .copied()
                .or_else(|| by_dt.get(&norm(&fd.dt)).copied()),
            Match::Names => by_dt.get(&norm(&fd.dt)).copied(),
            Match::None => None,
        };
        match existing {
            Some(d) => {
                unmatched.remove(&d.card);
                update_device(doc, d, fd, &mut out, &mut unmatched);
            }
            // Created anew without matching, the file's GUIDs stay with the functions they
            // name, so the copies get none and the next export gives them their own.
            None if matching == Match::None => {
                let mut fresh = fd.clone();
                fresh.guid.clear();
                fresh.ports.iter_mut().for_each(|p| p.guid.clear());
                fresh.points.iter_mut().for_each(|p| p.guid.clear());
                create_device(root, project, &fresh, parts, &mut out)
            }
            None => create_device(root, project, fd, parts, &mut out),
        }
    }
    if matching == Match::None {
        unmatched.clear();
    }
    for id in unmatched {
        let Some(o) = doc.get(id) else { continue };
        if !matches!(o.get(ex::MARKED_FOR_DELETION_KEY), Some(Value::Bool(true))) {
            out.changes.push(Change::set(
                id,
                ex::MARKED_FOR_DELETION_KEY,
                Value::Bool(true),
            ));
            out.marked += 1;
        }
    }
    // TRM-001: missing terminals of the file's strips, created unplaced.
    let have: BTreeSet<(String, String)> = crate::terminal::strips(doc, c)
        .into_iter()
        .flat_map(|s| {
            let key = norm(&s.key);
            s.terminals
                .iter()
                .filter_map(|id| doc.get(*id))
                .map(|o| (key.clone(), crate::terminal::designation(o).to_string()))
                .collect::<Vec<_>>()
        })
        .collect();
    for s in &file.strips {
        for t in &s.terminals {
            if !have.contains(&(norm(&s.dt), t.clone())) {
                let mut o = new_function(root, TERMINAL_DEFINITION, &s.dt);
                o.props
                    .insert_raw(crate::terminal::DESIGNATION_KEY, 0, Value::Text(t.clone()));
                out.changes.push(Change::Insert(o));
                out.created += 1;
            }
        }
    }
    out
}

fn update_device(
    doc: &Document,
    d: &Device,
    fd: &Device,
    out: &mut Import,
    unmatched: &mut BTreeSet<ObjectId>,
) {
    let Some(card) = doc.get(d.card) else { return };
    let before = out.changes.len();
    if matches!(
        card.get(ex::MARKED_FOR_DELETION_KEY),
        Some(Value::Bool(true))
    ) {
        out.changes.push(Change::set(
            card.id,
            ex::MARKED_FOR_DELETION_KEY,
            Value::Bool(false),
        ));
    }
    if d.guid.is_empty() && !fd.guid.is_empty() {
        out.changes.push(set_guid(card.id, &fd.guid));
    }
    for (key, v) in [
        (plc::STATION_KEY, &fd.station),
        (plc::RACK_KEY, &fd.rack),
        (plc::ON_RACK_KEY, &fd.on_rack),
        (plc::POSITION_KEY, &fd.position),
        (ex::CARD_NAME_KEY, &fd.name),
    ] {
        update(&mut out.changes, card, key, v);
    }
    let point_key = |p: &Point| (p.plug.clone(), p.designation.clone());
    let mine: BTreeMap<&str, &Point> = d
        .points
        .iter()
        .filter(|p| !p.guid.is_empty())
        .map(|p| (p.guid.as_str(), p))
        .collect();
    let mine_by_name: BTreeMap<(String, String), &Point> =
        d.points.iter().map(|p| (point_key(p), p)).collect();
    for fp in &fd.points {
        let existing = mine
            .get(fp.guid.as_str())
            .copied()
            .or_else(|| mine_by_name.get(&point_key(fp)).copied());
        match existing.and_then(|p| doc.get(p.function)) {
            Some(o) => {
                unmatched.remove(&o.id);
                if existing.is_some_and(|p| p.guid.is_empty()) && !fp.guid.is_empty() {
                    out.changes.push(set_guid(o.id, &fp.guid));
                }
                update(&mut out.changes, o, plc::ADDRESS_KEY, &fp.address);
                update(&mut out.changes, o, plc::DATA_TYPE_KEY, &fp.data_type);
                symbolic(doc, o, &fp.symbolic, &mut out.changes);
            }
            None => {
                let mut o = new_function(
                    card.parent.unwrap_or(card.id),
                    &point_definition(fp.kind),
                    &d.dt,
                );
                point_props(
                    &mut o,
                    fp,
                    if fp.designation.is_empty() {
                        "?1"
                    } else {
                        &fp.designation
                    },
                );
                out.changes.push(Change::Insert(o));
                out.created += 1;
            }
        }
    }
    let ports: BTreeMap<&str, &Port> = d
        .ports
        .iter()
        .filter(|p| !p.guid.is_empty())
        .map(|p| (p.guid.as_str(), p))
        .collect();
    for fp in &fd.ports {
        let existing = ports.get(fp.guid.as_str()).copied().or_else(|| {
            d.ports
                .iter()
                .find(|p| p.plug == fp.plug && p.interface == fp.interface)
        });
        match existing.and_then(|p| doc.get(p.function)) {
            Some(o) => {
                unmatched.remove(&o.id);
                if BusSystem::of(o) != fp.bus && fp.bus != BusSystem::Undefined {
                    out.changes.push(Change::set(
                        o.id,
                        plc::BUS_SYSTEM_KEY,
                        Value::Int(fp.bus.code()),
                    ));
                }
                for (key, v) in [
                    (plc::OTHER_BUS_SYSTEM_KEY, &fp.other_bus),
                    (plc::PHYSICAL_NETWORK_KEY, &fp.physical_network),
                    (plc::LOGICAL_NETWORK_KEY, &fp.logical_network),
                    (plc::BUS_ID_KEY, &fp.bus_id),
                ] {
                    update(&mut out.changes, o, key, v);
                }
            }
            None => {
                let mut o = new_function(card.parent.unwrap_or(card.id), PORT_DEFINITION, &d.dt);
                port_props(&mut o, fp, card.text(plc::CONFIGURATION_PROJECT_KEY));
                out.changes.push(Change::Insert(o));
                out.created += 1;
            }
        }
    }
    if out.changes.len() > before {
        out.updated += 1;
    }
}

/// The imported symbolic address set across the representations of point `o` (PLC-042):
/// the manual value of each type the merge rule picks.
fn symbolic(doc: &Document, o: &Object, value: &str, out: &mut Vec<Change>) {
    if value.is_empty() {
        return;
    }
    let mut reps: Vec<&Object> = vec![o];
    reps.extend(plc::counterparts(doc, o, &Completion::default()));
    let opts = crate::plc_symbolic::Options::default();
    let autos: Vec<String> = reps
        .iter()
        .map(|r| crate::plc_symbolic::automatic(doc, r, &Completion::default(), &opts))
        .collect();
    let values: Vec<(&str, &str)> = reps
        .iter()
        .zip(&autos)
        .map(|(r, a)| (r.text(plc::SYMBOLIC_ADDRESS_KEY), a.as_str()))
        .collect();
    for (r, take) in reps.iter().zip(merge_targets(&values)) {
        if take && r.text(plc::SYMBOLIC_ADDRESS_KEY) != value {
            out.push(Change::set(
                r.id,
                plc::SYMBOLIC_ADDRESS_KEY,
                Value::Text(value.to_string()),
            ));
        }
    }
}

fn point_props(o: &mut Object, p: &Point, designation: &str) {
    o.props.insert_raw(
        crate::symbol::POINT_DESIGNATION,
        1,
        Value::Text(designation.to_string()),
    );
    insert_text(o, plc::PLUG_KEY, &p.plug);
    insert_text(o, plc::ADDRESS_KEY, &p.address);
    insert_text(o, plc::SYMBOLIC_ADDRESS_KEY, &p.symbolic);
    insert_text(o, plc::DATA_TYPE_KEY, &p.data_type);
    if p.subdevice > 0 {
        o.props.insert_raw(
            plc::SUBDEVICE_INDEX_KEY,
            0,
            Value::Int(i64::from(p.subdevice)),
        );
    }
    if let Some(t) = text_value(&p.texts) {
        o.props.insert_raw(function::FUNCTION_TEXT_KEY, 0, t);
    }
    if !p.guid.is_empty() {
        o.props
            .insert_raw(ex::GUID_KEY, ex::GUID_SLOT, Value::Text(p.guid.clone()));
    }
}

fn create_device(
    root: ObjectId,
    project: &str,
    fd: &Device,
    parts: &[Candidate],
    out: &mut Import,
) {
    let mut card = new_function(root, plc::BOX_DEFINITION, &fd.dt);
    card.props
        .insert_raw(function::MAIN_KEY, 0, Value::Bool(true));
    for (key, v) in [
        (plc::CONFIGURATION_PROJECT_KEY, project),
        (plc::STATION_KEY, fd.station.as_str()),
        (plc::RACK_KEY, fd.rack.as_str()),
        (plc::ON_RACK_KEY, fd.on_rack.as_str()),
        (plc::POSITION_KEY, fd.position.as_str()),
        (ex::CARD_NAME_KEY, fd.name.as_str()),
    ] {
        insert_text(&mut card, key, v);
    }
    match &fd.identification {
        Some(Identification::DescriptionFile {
            file,
            object_description,
            index,
        }) => {
            insert_text(&mut card, ex::DESCRIPTION_FILE_KEY, file);
            insert_text(&mut card, ex::INDEX_IN_FILE_KEY, index);
            insert_text(&mut card, plc::OBJECT_DESCRIPTION_KEY, object_description);
        }
        Some(Identification::TypeDesignation {
            designation,
            object_description,
        }) => {
            insert_text(&mut card, ex::TYPE_DESIGNATION_KEY, designation);
            insert_text(&mut card, plc::OBJECT_DESCRIPTION_KEY, object_description);
        }
        None => {}
    }
    if let Some(t) = text_value(&fd.texts) {
        card.props.insert_raw(function::FUNCTION_TEXT_KEY, 0, t);
    }
    if !fd.guid.is_empty() {
        card.props
            .insert_raw(ex::GUID_KEY, ex::GUID_SLOT, Value::Text(fd.guid.clone()));
    }
    // PLC-004, PLC-023, PLC-047: drives, subdevices and the device template.
    let x = &fd.extras;
    for (k, d) in (1..=ex::DRIVE_SLOTS).zip(&x.drives) {
        card.props
            .insert_raw(ex::DRIVE_KEY, k, Value::Text(d.clone()));
    }
    if !x.drive_type.is_empty() {
        card.props
            .insert_raw(ex::DRIVE_TYPE_KEY, 1, Value::Text(x.drive_type.clone()));
    }
    insert_text(&mut card, ex::DEVICE_TEMPLATE_KEY, &x.template);
    insert_text(&mut card, ex::STATION_TEMPLATE_KEY, &x.station_template);
    for sd in x
        .subdevices
        .iter()
        .filter(|sd| (1..=plc::SUBDEVICES).contains(&sd.index))
    {
        for (key, v) in [
            (plc::SUBDEVICE_NAME_KEY, &sd.name),
            (plc::SUBDEVICE_POSITION_KEY, &sd.position),
            (plc::SUBDEVICE_START_INPUTS_KEY, &sd.start_inputs),
            (plc::SUBDEVICE_START_OUTPUTS_KEY, &sd.start_outputs),
            (plc::SUBDEVICE_TYPE_KEY, &sd.type_designation),
            (plc::SUBDEVICE_INDEX_IN_FILE_KEY, &sd.index_in_file),
        ] {
            if !v.is_empty() {
                card.props.insert_raw(key, sd.index, Value::Text(v.clone()));
            }
        }
    }
    let part = fd
        .identification
        .as_ref()
        .and_then(|id| allocate(id, parts));
    let card_id = card.id;
    out.changes.push(Change::Insert(card));
    out.created += 1;
    match part {
        Some(p) => {
            if let Ok(refs) = crate::part_reference::new_references(
                card_id,
                &[crate::part_reference::Row::new(&p.number, &p.variant)],
            ) {
                out.changes.extend(refs);
            }
            out.parts.push((p.number.clone(), p.variant.clone()));
        }
        None => out.messages.push(format!(
            "{}: no part for {}; a plain PLC box was created",
            fd.dt,
            fd.identification.as_ref().map(label).unwrap_or_default()
        )),
    }
    // PLC-042: designations from the file, else from the part's signal templates in order,
    // else ?1…?n per card.
    let mut from_part = part
        .map(|p| p.signal_designations.iter())
        .into_iter()
        .flatten();
    for (k, fp) in fd.points.iter().enumerate() {
        let designation = if !fp.designation.is_empty() {
            fp.designation.clone()
        } else {
            from_part
                .next()
                .cloned()
                .unwrap_or_else(|| format!("?{}", k + 1))
        };
        let mut o = new_function(root, &point_definition(fp.kind), &fd.dt);
        point_props(&mut o, fp, &designation);
        out.changes.push(Change::Insert(o));
        out.created += 1;
    }
    for fp in &fd.ports {
        let mut o = new_function(root, PORT_DEFINITION, &fd.dt);
        port_props(&mut o, fp, project);
        out.changes.push(Change::Insert(o));
        out.created += 1;
    }
}

/// The devices and points marked for deletion by an import (PLC-044), for the check listing
/// them.
pub fn marked(doc: &Document) -> Vec<&Object> {
    doc.of_class(function::CLASS)
        .filter(|o| plc::kind(o).is_some())
        .filter(|o| matches!(o.get(ex::MARKED_FOR_DELETION_KEY), Some(Value::Bool(true))))
        .collect()
}

/// The check messages of functions marked for deletion (PLC-044).
pub fn issues(doc: &Document, c: &Completion) -> Vec<crate::check::Issue> {
    marked(doc)
        .into_iter()
        .map(|o| {
            crate::check::Issue::new(
                o.id,
                crate::check::numbers::PLC_MARKED_FOR_DELETION,
                [Function(o).device_key(c)],
            )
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
        assert_eq!(allocate(&ty("6ES7 131", ""), &parts).unwrap().number, "A");
        // The first part with the object description wins; none matching means no part.
        assert_eq!(
            allocate(&ty("6ES7 132", "DI 32"), &parts).unwrap().number,
            "C"
        );
        assert!(allocate(&ty("6ES7 132", "AI 8"), &parts).is_none());
        assert_eq!(allocate(&ty("6ES7 13?", ""), &parts).unwrap().number, "A");
        assert_eq!(allocate(&ty("6ES7131", ""), &parts).unwrap().number, "A");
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
            card: ObjectId::new(),
            guid: String::new(),
            dt: dt.into(),
            name: String::new(),
            station: "S".into(),
            cpu: None,
            rack: String::new(),
            on_rack: "R1".into(),
            position: "2".into(),
            identification: Some(id),
            texts: BTreeMap::new(),
            accessories: Vec::new(),
            ports: Vec::new(),
            extras: Default::default(),
            points: (0..3)
                .map(|k| Point {
                    function: ObjectId::new(),
                    guid: format!("g-{dt}-{k}"),
                    kind: Kind::DigitalInput,
                    plug: String::new(),
                    designation: String::new(),
                    address: format!("I0.{k}"),
                    symbolic: format!("S{k}"),
                    data_type: "BOOL".into(),
                    texts: BTreeMap::new(),
                    subdevice: 0,
                })
                .collect(),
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
        let i = plan(&s.doc, root_id, "CP", &file, &[], Match::Ids, &c);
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
        let again = plan(&s.doc, root_id, "CP", &file, &[], Match::Ids, &c);
        assert_eq!(again.created, 0, "{again:?}");
        assert_eq!(again.marked, 0);
        // IMPORTMATCH 2: no matching, everything new, nothing marked.
        let fresh = plan(&s.doc, root_id, "CP", &file, &[], Match::None, &c);
        assert_eq!((fresh.created, fresh.marked), (4, 0));
        // Without its last point, that point is marked for deletion.
        file.devices[0].points.pop();
        let less = plan(&s.doc, root_id, "CP", &file, &[], Match::Ids, &c);
        assert_eq!(less.marked, 1);
        s.commit_system("less", less.changes).unwrap();
        assert_eq!(issues(&s.doc, &c).len(), 1);
    }
}
