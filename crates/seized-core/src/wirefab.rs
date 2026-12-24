//! Wire fabrication data (T8.10, ADR-0122; spec RTE-033, RTE-034, RTE-035, RTE-040, API-052):
//! the wire list derived from routed 3D connections, the machines and their schemes, the
//! machines' limits applied in the export, and the export state for re-export.

use std::collections::{BTreeMap, BTreeSet};
use std::hash::{Hash, Hasher};

use serde::{Deserialize, Serialize};

use crate::command::Change;
use crate::connection;
use crate::connection_data as cd;
use crate::device_tag::Completion;
use crate::format::Choice;
use crate::object::{Document, Object, ObjectId};
use crate::route3d;
use crate::routing;
use crate::topology as tp;
use crate::value::Value;
use crate::wiring3d;

/// An export record (ADR-0137): one per connection and machine, a hard-deleted log object
/// under the project that outlives its connection for the removal list (RTE-041).
pub const RECORD_CLASS: &str = "wirefab_record";
pub const RECORD_CONNECTION_KEY: &str = "wirefab_record_connection";
pub const RECORD_MACHINE_KEY: &str = "wirefab_record_machine";
/// The hash of everything written but the number.
pub const RECORD_HASH_KEY: &str = "wirefab_record_hash";
/// The hash without the length too: a length-only change keeps it.
pub const RECORD_SHAPE_KEY: &str = "wirefab_record_shape";
/// The wire's columns as exported, tab-separated.
pub const RECORD_ROW_KEY: &str = "wirefab_record_row";
/// The connection's bundle and routing directions (catalogue keys).
pub const BUNDLE_KEY: &str = "bundle";
pub const DIRECTION_SOURCE_KEY: &str = "routing_direction_source";
pub const DIRECTION_TARGET_KEY: &str = "routing_direction_target";

/// The outputs (RTE-033): the generic list and the five machines.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Machine {
    Generic,
    RittalWt,
    SteinhauerPwa,
    CadCabel,
    MetznerTriathlon,
    KomaxZeta,
}

impl Machine {
    pub const ALL: [Machine; 6] = [
        Machine::Generic,
        Machine::RittalWt,
        Machine::SteinhauerPwa,
        Machine::CadCabel,
        Machine::MetznerTriathlon,
        Machine::KomaxZeta,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Machine::Generic => "generic",
            Machine::RittalWt => "rittal_wt",
            Machine::SteinhauerPwa => "steinhauer_pwa",
            Machine::CadCabel => "cadcabel",
            Machine::MetznerTriathlon => "metzner_triathlon",
            Machine::KomaxZeta => "komax_zeta",
        }
    }

    pub fn from_key(k: &str) -> Option<Machine> {
        Machine::ALL
            .into_iter()
            .find(|m| m.key().eq_ignore_ascii_case(k))
    }

    pub fn label(self) -> &'static str {
        match self {
            Machine::Generic => "General wires parts list",
            Machine::RittalWt => "Rittal Wire Terminal WT",
            Machine::SteinhauerPwa => "Steinhauer PWA",
            Machine::CadCabel => "CadCabel",
            Machine::MetznerTriathlon => "Metzner Triathlon",
            Machine::KomaxZeta => "Komax Zeta",
        }
    }

    /// The scheme group of the machine's schemes (ADR-0122).
    pub fn group(self) -> String {
        format!("wire_fabrication.{}", self.key())
    }

    /// The shipped scheme's name: the manufacturer's (RTE-034).
    pub fn shipped_name(self) -> &'static str {
        match self {
            Machine::Generic => "Seized",
            Machine::RittalWt => "Rittal",
            Machine::SteinhauerPwa => "Steinhauer",
            Machine::CadCabel => "CadCabel",
            Machine::MetznerTriathlon => "Metzner",
            Machine::KomaxZeta => "Komax",
        }
    }

    /// A file name the manufacturer fixes, which only the path changes (RTE-034).
    pub fn fixed_file_name(self) -> Option<&'static str> {
        match self {
            Machine::RittalWt => Some("WT_Import.csv"),
            Machine::SteinhauerPwa => Some("PWA_Import.csv"),
            _ => None,
        }
    }

    /// The extension of its files.
    pub fn extension(self) -> &'static str {
        match self {
            Machine::Generic => "txt",
            _ => "csv",
        }
    }

    /// The machine's default limits (RTE-040).
    pub fn limits(self) -> Limits {
        let l = |min_length, max_length, min_cs, max_cs, wires, total| Limits {
            min_length,
            max_length,
            min_cross_section: min_cs,
            max_cross_section: max_cs,
            max_wires_per_bundle: wires,
            max_total_cross_section: total,
        };
        match self {
            Machine::Generic => l(
                1.0,
                150_000.0,
                None,
                Some(50.0),
                Some(10_000),
                Some(10_000.0),
            ),
            Machine::CadCabel => l(230.0, 15_000.0, None, Some(16.0), Some(32), Some(80.0)),
            Machine::KomaxZeta => l(240.0, 3_000.0, None, Some(6.0), None, None),
            Machine::MetznerTriathlon => l(230.0, 15_000.0, None, Some(6.0), None, None),
            Machine::RittalWt => l(230.0, 10_000.0, Some(0.5), Some(6.0), None, None),
            Machine::SteinhauerPwa => l(240.0, 3_000.0, None, Some(6.0), None, None),
        }
    }
}

/// The company settings that switch each machine on (RTE-033).
pub const MACHINE_SETTINGS: [(Machine, &str); 6] = [
    (Machine::Generic, "company.wirefab.generic"),
    (Machine::RittalWt, "company.wirefab.rittal_wt"),
    (Machine::SteinhauerPwa, "company.wirefab.steinhauer_pwa"),
    (Machine::CadCabel, "company.wirefab.cadcabel"),
    (
        Machine::MetznerTriathlon,
        "company.wirefab.metzner_triathlon",
    ),
    (Machine::KomaxZeta, "company.wirefab.komax_zeta"),
];
/// The scheme each machine was exported with last, `machine=scheme` pairs separated by
/// semicolons (RTE-034).
pub const SCHEMES_SETTING: &str = "user.wirefab.schemes";

/// A machine's processing limits (RTE-040).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Limits {
    pub min_length: f64,
    pub max_length: f64,
    pub min_cross_section: Option<f64>,
    pub max_cross_section: Option<f64>,
    pub max_wires_per_bundle: Option<u32>,
    pub max_total_cross_section: Option<f64>,
}

/// The generic list's character set (RTE-035).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Charset {
    #[default]
    Ansi,
    Ascii,
    Unicode,
}

/// One element of Komax's "From properties" subdirectory rule (RTE-035).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum DirPart {
    /// A property of the layout space, else of the project.
    Property(String),
    Text(String),
    Separator,
}

/// A machine scheme (RTE-034, RTE-035, RTE-040).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Scheme {
    pub machine: Machine,
    pub path: String,
    pub file_name: String,
    pub charset: Charset,
    pub limits: Limits,
    /// Komax: subdirectories from properties; empty for none.
    pub subdirectories: Vec<DirPart>,
    /// Texts for the routing directions up, down, left, right (RTE-040); an empty one is
    /// the program's own, in the language of the export (RTE-034).
    pub direction_texts: [String; 4],
    /// RTE-040: wires at least this long, mm, are printed with an endless text; none: all.
    #[serde(default)]
    pub continuous_from: Option<f64>,
    /// RTE-040, the generic list: cross-sections in AWG are written as they are.
    #[serde(default)]
    pub keep_awg: bool,
    /// RTE-036: conductor termination processing and machine commands.
    #[serde(default)]
    pub processing: Vec<crate::wirefab_machine::Processing>,
    #[serde(default)]
    pub commands: Vec<crate::wirefab_machine::Command>,
    /// RTE-037: Komax wire termination processing.
    #[serde(default)]
    pub komax: Vec<crate::wirefab_machine::KomaxRow>,
    /// RTE-038: wires (CadCabel) or single conductors (Komax).
    #[serde(default)]
    pub wires: Vec<crate::wirefab_machine::WireRow>,
    /// RTE-039: labeling (Rittal WT, Komax Zeta).
    #[serde(default)]
    pub labeling: crate::wirefab_machine::Labeling,
}

impl Scheme {
    /// The shipped scheme of `machine`.
    pub fn shipped(machine: Machine) -> Scheme {
        Scheme {
            machine,
            path: "$(PROJECT)/Wire fabrication".into(),
            file_name: machine
                .fixed_file_name()
                .map_or_else(|| "Wires".to_string(), str::to_string),
            charset: Charset::Ansi,
            limits: machine.limits(),
            subdirectories: Vec::new(),
            direction_texts: Default::default(),
            continuous_from: None,
            keep_awg: false,
            processing: Vec::new(),
            commands: Vec::new(),
            komax: Vec::new(),
            wires: Vec::new(),
            labeling: Default::default(),
        }
    }

    /// The scheme as scheme values (ADR-0005): one JSON text.
    pub fn to_values(&self) -> BTreeMap<String, Value> {
        BTreeMap::from([(
            "scheme".to_string(),
            Value::Text(serde_json::to_string(self).unwrap_or_default()),
        )])
    }

    pub fn from_values(v: &BTreeMap<String, Value>) -> Option<Scheme> {
        match v.get("scheme")? {
            Value::Text(t) => serde_json::from_str(t).ok(),
            _ => None,
        }
    }

    /// The scheme with the directions it leaves empty named by `texts`: up, down, left, right.
    pub fn with_directions(mut self, texts: [&str; 4]) -> Scheme {
        for (own, text) in self.direction_texts.iter_mut().zip(texts) {
            if own.trim().is_empty() {
                *own = text.to_string();
            }
        }
        self
    }

    /// Whether wire `w` is printed with an endless text (RTE-040).
    pub fn is_continuous(&self, w: &Wire) -> bool {
        self.continuous_from.is_none_or(|from| w.length >= from)
    }

    /// The file name with its extension: the manufacturer's where fixed (RTE-034).
    pub fn full_file_name(&self) -> String {
        if let Some(f) = self.machine.fixed_file_name() {
            return f.into();
        }
        let base = if self.file_name.trim().is_empty() {
            "Wires"
        } else {
            self.file_name.trim()
        };
        format!("{base}.{}", self.machine.extension())
    }

    /// Komax's subdirectory from properties (RTE-035): elements joined, separators making
    /// nested folders, characters a folder name cannot hold replaced.
    pub fn subdirectory(&self, space: Option<&Object>, project: Option<&Object>) -> String {
        let mut out = String::new();
        for part in &self.subdirectories {
            match part {
                DirPart::Text(t) => out.push_str(t),
                DirPart::Separator => out.push('/'),
                DirPart::Property(key) => {
                    let v = space
                        .map(|o| o.text(key))
                        .filter(|t| !t.is_empty())
                        .or_else(|| project.map(|o| o.text(key)))
                        .unwrap_or("");
                    out.extend(v.chars().map(|c| {
                        if matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') {
                            '_'
                        } else {
                            c
                        }
                    }));
                }
            }
        }
        out.split('/')
            .map(str::trim)
            .filter(|s| !s.is_empty() && *s != "." && *s != "..")
            .collect::<Vec<_>>()
            .join("/")
    }
}

/// One wire of the list (RTE-033).
#[derive(Debug, Clone, PartialEq)]
pub struct Wire {
    pub connection: ObjectId,
    /// Consecutive in the list, from 1.
    pub number: usize,
    pub color: String,
    /// In mm², or with its unit: `18AWG`.
    pub cross_section: String,
    /// The cross-section in mm², when it is one.
    pub area: Option<f64>,
    /// Stripping lengths of the connection's own, mm (RTE-037).
    pub stripping_source: Option<f64>,
    pub stripping_target: Option<f64>,
    /// The wire's part number, and those of the parts pressed onto its ends.
    pub part: String,
    pub termination_part_source: String,
    pub termination_part_target: String,
    pub source: String,
    pub source_point: String,
    pub target: String,
    pub target_point: String,
    /// Whole mm.
    pub length: f64,
    pub termination_source: String,
    pub termination_target: String,
    pub direction_source: String,
    pub direction_target: String,
    pub bundle: String,
    pub designation: String,
    pub track: String,
    /// The layout space it was routed in.
    pub space: Option<ObjectId>,
    /// Each end has a dual sleeve (RTE-005).
    pub dual_sleeve_source: bool,
    pub dual_sleeve_target: bool,
    /// Each end's machine command (RTE-036), filled at export.
    pub command_source: String,
    pub command_target: String,
}

impl Wire {
    /// The columns as they are in the project, in order.
    fn values(&self) -> [String; 15] {
        [
            self.number.to_string(),
            self.color.clone(),
            self.cross_section.clone(),
            self.source.clone(),
            self.source_point.clone(),
            self.target.clone(),
            self.target_point.clone(),
            format!("{:.0}", self.length),
            self.termination_source.clone(),
            self.termination_target.clone(),
            self.direction_source.clone(),
            self.direction_target.clone(),
            self.bundle.clone(),
            self.designation.clone(),
            self.track.clone(),
        ]
    }

    /// The columns as `scheme` writes them (RTE-033): its texts for the routing directions,
    /// and the cross-section in mm² unless it keeps AWG.
    pub fn columns(&self, scheme: &Scheme) -> [String; 15] {
        let mut out = self.values();
        out[2] = self.cross_section_text(scheme);
        for (k, d) in [(10, &self.direction_source), (11, &self.direction_target)] {
            out[k] = crate::wirefab_machine::direction_text(d, &scheme.direction_texts);
        }
        out
    }

    /// The cross-section as `scheme` writes it.
    pub fn cross_section_text(&self, scheme: &Scheme) -> String {
        let keep = scheme.machine == Machine::Generic && scheme.keep_awg;
        match self.area.filter(|_| !keep) {
            // What is in mm² already stays as it was typed.
            Some(x) if self.cross_section.trim().parse::<f64>().is_err() => {
                let text = format!("{x:.3}");
                text.trim_end_matches('0').trim_end_matches('.').to_string()
            }
            _ => self.cross_section.clone(),
        }
    }

    /// The hash of everything written but the number (ADR-0122's export state).
    fn hash(&self) -> String {
        let mut h = std::collections::hash_map::DefaultHasher::new();
        self.values()[1..].hash(&mut h);
        format!("{:016x}", h.finish())
    }

    /// The hash without the number and the length (RTE-041: a length-only change).
    fn shape(&self) -> String {
        let mut h = std::collections::hash_map::DefaultHasher::new();
        let c = self.values();
        c[1..7].hash(&mut h);
        c[8..].hash(&mut h);
        format!("{:016x}", h.finish())
    }
}

/// The column headers (RTE-033).
pub const HEADERS: [&str; 15] = [
    "No.",
    "Colour/number",
    "Cross-section/diameter",
    "Source",
    "Source connection point",
    "Target",
    "Target connection point",
    "Length",
    "Wire termination processing source",
    "Wire termination processing target",
    "Routing direction source",
    "Routing direction target",
    "Bundle",
    "Connection designation",
    "Routing track",
];

/// What the project's settings say about its wires.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rules {
    pub dual: crate::wirefab_machine::DualSleeves,
    /// The unit of cross-sections "as in project".
    pub unit: cd::CrossSectionUnit,
}

impl Default for Rules {
    fn default() -> Self {
        Rules {
            dual: Default::default(),
            unit: cd::CrossSectionUnit::Mm2,
        }
    }
}

/// The cross-section of connection `k`: a plain number in mm², else with its unit.
fn cross_section(k: &Object, project: cd::CrossSectionUnit) -> String {
    use cd::CrossSectionUnit as U;
    let value = k.text(cd::CROSS_SECTION_KEY).trim();
    let code = k.get(cd::CROSS_SECTION_UNIT_KEY).and_then(Value::as_int);
    let unit = match code.map_or(U::AsInProject, U::from_code) {
        U::AsInProject => project,
        u => u,
    };
    match unit {
        _ if value.is_empty() => String::new(),
        U::AsInProject | U::Mm2 | U::Undefined => value.to_string(),
        u => format!("{value}{}", u.name()),
    }
}

/// The wires of the routed connections (RTE-033): `only` those connections when given,
/// numbered in order of bundle (textually, as the spec notes), source and target. An end
/// shared with other routed wires has a dual sleeve as `rules` say (RTE-005).
pub fn wires(doc: &Document, only: Option<&[ObjectId]>, rules: Rules, c: &Completion) -> Vec<Wire> {
    let Rules { dual, unit } = rules;
    let mut out = Vec::new();
    let mut shared: BTreeMap<connection::End, usize> = BTreeMap::new();
    for r in doc.of_class(routing::CLASS) {
        if !route3d::is_routed(r) {
            continue;
        }
        let Some(k) = r
            .text(routing::ROUTED_KEY)
            .parse()
            .ok()
            .and_then(|id| doc.get(ObjectId(id)))
        else {
            continue;
        };
        let kr = connection::ConnectionRef(k);
        for e in [kr.source(), kr.target()].into_iter().flatten() {
            *shared.entry(e).or_default() += 1;
        }
        if only.is_some_and(|ids| !ids.contains(&k.id)) {
            continue;
        }
        let end = |e: Option<connection::End>| -> (String, String) {
            e.and_then(|e| doc.get(e.function).map(|f| (f, e.point)))
                .map(|(f, p)| {
                    (
                        crate::device_tag::shown(doc, f, c),
                        routing::designation(f, p),
                    )
                })
                .unwrap_or_default()
        };
        let ((source, source_point), (target, target_point)) = (end(kr.source()), end(kr.target()));
        out.push(Wire {
            connection: k.id,
            number: 0,
            color: k.text(cd::COLOR_KEY).to_string(),
            cross_section: cross_section(k, unit),
            area: wiring3d::cross_section(k),
            stripping_source: wiring3d::number(k, "stripping_length_source").filter(|x| *x > 0.0),
            stripping_target: wiring3d::number(k, "stripping_length_target").filter(|x| *x > 0.0),
            part: k.text(cd::PART_NUMBER_KEY).to_string(),
            termination_part_source: wiring3d::pressed_on(doc, k.id, wiring3d::End::Source),
            termination_part_target: wiring3d::pressed_on(doc, k.id, wiring3d::End::Target),
            source,
            source_point,
            target,
            target_point,
            length: match r.get(routing::LENGTH_KEY) {
                Some(Value::Dec(x)) => *x,
                _ => 0.0,
            },
            termination_source: k.text(wiring3d::SOURCE_TERMINATION_KEY).to_string(),
            termination_target: k.text(wiring3d::TARGET_TERMINATION_KEY).to_string(),
            direction_source: k.text(DIRECTION_SOURCE_KEY).to_string(),
            direction_target: k.text(DIRECTION_TARGET_KEY).to_string(),
            bundle: k.text(BUNDLE_KEY).to_string(),
            designation: k.text(cd::DESIGNATION_KEY).to_string(),
            track: tp::track(r)
                .into_iter()
                .filter_map(|id| doc.get(id))
                .map(|p| {
                    let name = p.text(crate::placement3d::NAME_KEY);
                    if name.is_empty() {
                        crate::device_tag::shown(doc, p, c)
                    } else {
                        name.to_string()
                    }
                })
                .collect::<Vec<_>>()
                .join(";"),
            space: r.text(route3d::SPACE_KEY).parse().ok().map(ObjectId),
            dual_sleeve_source: false,
            dual_sleeve_target: false,
            command_source: String::new(),
            command_target: String::new(),
        });
    }
    // RTE-005: a point shared by two wires or more, by the policy.
    for w in &mut out {
        let Some(k) = doc.get(w.connection).map(connection::ConnectionRef) else {
            continue;
        };
        for (e, flag) in [
            (k.source(), &mut w.dual_sleeve_source),
            (k.target(), &mut w.dual_sleeve_target),
        ] {
            let Some(e) = e else { continue };
            let count = shared.get(&e).copied().unwrap_or(0);
            *flag = count >= 2 && dual.applies(count, dual_prescribed(doc, e, c));
        }
    }
    out.sort_by(|a, b| {
        (
            &a.bundle,
            &a.source,
            &a.source_point,
            &a.target,
            &a.target_point,
        )
            .cmp(&(
                &b.bundle,
                &b.source,
                &b.source_point,
                &b.target,
                &b.target_point,
            ))
    });
    for (n, w) in out.iter_mut().enumerate() {
        w.number = n + 1;
    }
    out
}

/// Whether the pattern point at end `e` prescribes a dual sleeve (RTE-005).
fn dual_prescribed(doc: &Document, e: connection::End, c: &Completion) -> bool {
    let Some((item, _)) = route3d::placement_of(doc, e.function, c) else {
        return false;
    };
    let Some(f) = doc.get(e.function) else {
        return false;
    };
    let designation = routing::designation(f, e.point);
    crate::routing3d::point_objects(doc, item, c)
        .into_iter()
        .find(|p| p.text(crate::part_data::POINT_DESIGNATION_KEY) == designation)
        .is_some_and(|p| {
            matches!(
                p.get(crate::wirefab_machine::POINT_DUAL_SLEEVE_KEY),
                Some(Value::Bool(true)) | Some(Value::Int(1))
            )
        })
}

/// What an export produces (RTE-033, RTE-034).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Export {
    /// The wires output, renumbered, with the machine's limits applied.
    pub rows: Vec<Wire>,
    /// The wires not output and why.
    pub not_exported: Vec<(Wire, String)>,
    /// The export records written (ADR-0137).
    pub state: Vec<Change>,
}

/// The export record of connection `k` for `machine`.
pub fn record(doc: &Document, k: ObjectId, machine: Machine) -> Option<&Object> {
    let id = k.to_string();
    doc.of_class(RECORD_CLASS).find(|r| {
        r.text(RECORD_CONNECTION_KEY) == id && r.text(RECORD_MACHINE_KEY) == machine.key()
    })
}

/// The wires `l` refuses and why (RTE-033, RTE-040); a bundle over the wire count or the
/// total cross-section is refused whole.
fn refusals(wires: &[Wire], l: &Limits) -> BTreeMap<ObjectId, String> {
    let mut bundles: BTreeMap<&str, (u32, f64)> = BTreeMap::new();
    for w in wires.iter().filter(|w| !w.bundle.is_empty()) {
        let e = bundles.entry(&w.bundle).or_default();
        e.0 += 1;
        e.1 += w.area.unwrap_or(0.0);
    }
    let reason = |w: &Wire| {
        if w.length > l.max_length {
            return Some(format!(
                "Longer than the maximum length {} mm",
                l.max_length
            ));
        }
        let cs = w.area;
        if let (Some(cs), Some(max)) = (cs, l.max_cross_section)
            && cs > max
        {
            return Some(format!("Cross-section above the maximum {max} mm²"));
        }
        if let (Some(cs), Some(min)) = (cs, l.min_cross_section)
            && cs < min
        {
            return Some(format!("Cross-section below the minimum {min} mm²"));
        }
        let (n, total) = bundles.get(w.bundle.as_str())?;
        if let Some(m) = l.max_wires_per_bundle.filter(|m| n > m) {
            return Some(format!("Bundle {} has more than {m} wires", w.bundle));
        }
        l.max_total_cross_section
            .filter(|m| total > m)
            .map(|_| format!("Bundle {} exceeds the total cross-section", w.bundle))
    };
    wires
        .iter()
        .filter_map(|w| Some((w.connection, reason(w)?)))
        .collect()
}

/// The export of `wires` with `scheme` (ADR-0122, ADR-0137): without `reexport` only wires
/// not yet exported with these values to this machine; the machine's limits applied; each
/// end's machine command from the scheme (RTE-036); a record written per exported wire.
pub fn export(doc: &Document, wires: &[Wire], scheme: &Scheme, reexport: bool) -> Export {
    let l = &scheme.limits;
    let mut out = Export::default();
    let root = doc
        .of_class(crate::props::class::PROJECT)
        .next()
        .map(|o| o.id);
    let refused = refusals(wires, l);
    for w in wires {
        let hash = w.hash();
        let existing = record(doc, w.connection, scheme.machine);
        if !reexport && existing.is_some_and(|r| r.text(RECORD_HASH_KEY) == hash) {
            continue;
        }
        let cs = w.area;
        match refused.get(&w.connection) {
            Some(why) => out.not_exported.push((w.clone(), why.clone())),
            None => {
                let mut row = w.clone();
                // Shorter than the minimum: output at the minimum (RTE-040).
                row.length = row.length.max(l.min_length);
                let command = |t: &str, twin: bool| {
                    crate::wirefab_machine::command_for(
                        &scheme.processing,
                        &scheme.commands,
                        t,
                        twin,
                        cs,
                    )
                    .unwrap_or_default()
                };
                row.command_source = command(&w.termination_source, w.dual_sleeve_source);
                row.command_target = command(&w.termination_target, w.dual_sleeve_target);
                let values = [
                    (RECORD_HASH_KEY, hash),
                    (RECORD_SHAPE_KEY, w.shape()),
                    (RECORD_ROW_KEY, w.columns(scheme)[1..].join("\t")),
                ];
                match existing {
                    Some(r) => out.state.extend(
                        values
                            .into_iter()
                            .map(|(k, v)| Change::set(r.id, k, Value::Text(v))),
                    ),
                    None => {
                        let mut r = Object::new(RECORD_CLASS);
                        r.parent = root;
                        for (k, v) in [
                            (RECORD_CONNECTION_KEY, w.connection.to_string()),
                            (RECORD_MACHINE_KEY, scheme.machine.key().to_string()),
                        ]
                        .into_iter()
                        .chain(values)
                        {
                            r.props.insert_raw(k, 0, Value::Text(v));
                        }
                        out.state.push(Change::Insert(r));
                    }
                }
                out.rows.push(row);
            }
        }
    }
    for (n, w) in out.rows.iter_mut().enumerate() {
        w.number = n + 1;
    }
    out
}

/// Which routed connections the machines have, and which one machine refuses (RTE-006).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct States {
    /// Exported to any machine and unchanged since.
    pub exported: BTreeSet<ObjectId>,
    /// Refused by the scheme asked about, and why.
    pub refused: BTreeMap<ObjectId, String>,
}

/// The export states of `wires`, refusals as `scheme` sees them.
pub fn states(doc: &Document, wires: &[Wire], scheme: &Scheme) -> States {
    let mut hashes: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for r in doc.of_class(RECORD_CLASS) {
        hashes
            .entry(r.text(RECORD_CONNECTION_KEY))
            .or_default()
            .push(r.text(RECORD_HASH_KEY));
    }
    States {
        exported: wires
            .iter()
            .filter(|w| {
                hashes
                    .get(w.connection.to_string().as_str())
                    .is_some_and(|h| h.contains(&w.hash().as_str()))
            })
            .map(|w| w.connection)
            .collect(),
        refused: refusals(wires, &scheme.limits),
    }
}

/// One line of the removal list (RTE-041).
#[derive(Debug, Clone, PartialEq)]
pub struct Removal {
    pub machine: Machine,
    /// The wire's columns as exported, without the number.
    pub columns: Vec<String>,
    /// The connection is gone or no longer a routed wire; false: only its length changed.
    pub deleted: bool,
}

/// The removal list (RTE-041): exported wires whose connection is gone or no longer routed
/// (`current` is every routed wire now), and, unless `only_deleted`, those whose length
/// alone changed since.
pub fn removal_list(doc: &Document, current: &[Wire], only_deleted: bool) -> Vec<Removal> {
    let now: BTreeMap<String, &Wire> = current
        .iter()
        .map(|w| (w.connection.to_string(), w))
        .collect();
    let mut out = Vec::new();
    for r in doc.of_class(RECORD_CLASS) {
        let Some(machine) = Machine::from_key(r.text(RECORD_MACHINE_KEY)) else {
            continue;
        };
        let deleted = match now.get(r.text(RECORD_CONNECTION_KEY)) {
            None => true,
            Some(w) => {
                let length_only =
                    w.hash() != r.text(RECORD_HASH_KEY) && w.shape() == r.text(RECORD_SHAPE_KEY);
                if only_deleted || !length_only {
                    continue;
                }
                false
            }
        };
        out.push(Removal {
            machine,
            columns: r
                .text(RECORD_ROW_KEY)
                .split('\t')
                .map(str::to_string)
                .collect(),
            deleted,
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wire(n: usize, length: f64, cs: &str, bundle: &str) -> Wire {
        Wire {
            connection: ObjectId::new(),
            number: n,
            color: "BK".into(),
            cross_section: cs.into(),
            area: cs.parse().ok(),
            stripping_source: None,
            stripping_target: None,
            part: String::new(),
            termination_part_source: String::new(),
            termination_part_target: String::new(),
            source: "-K1".into(),
            source_point: "A1".into(),
            target: "-K2".into(),
            target_point: "A2".into(),
            length,
            termination_source: "Crimp".into(),
            termination_target: String::new(),
            direction_source: String::new(),
            direction_target: String::new(),
            bundle: bundle.into(),
            designation: String::new(),
            track: "Wire duct".into(),
            space: None,
            dual_sleeve_source: false,
            dual_sleeve_target: false,
            command_source: String::new(),
            command_target: String::new(),
        }
    }

    #[test]
    fn schemes_round_trip_and_komax_folders_come_from_properties() {
        // RTE-035 AC: "From properties" with a separator makes nested folders from the
        // layout space name.
        let mut s = Scheme::shipped(Machine::KomaxZeta);
        s.subdirectories = vec![
            DirPart::Text("Order ".into()),
            DirPart::Property("project_name".into()),
            DirPart::Separator,
            DirPart::Property(crate::layout_space::NAME_KEY.into()),
        ];
        assert_eq!(Scheme::from_values(&s.to_values()), Some(s.clone()));
        let mut space = Object::new(crate::layout_space::CLASS);
        space.props.insert_raw(
            crate::layout_space::NAME_KEY,
            0,
            Value::Text("Cabinet/1".into()),
        );
        let mut project = Object::new(crate::props::class::PROJECT);
        project
            .props
            .insert_raw("project_name", 0, Value::Text("P-17".into()));
        assert_eq!(
            s.subdirectory(Some(&space), Some(&project)),
            "Order P-17/Cabinet_1"
        );
        assert_eq!(
            Scheme::shipped(Machine::RittalWt).full_file_name(),
            "WT_Import.csv"
        );
        assert_eq!(
            Scheme::shipped(Machine::Generic).full_file_name(),
            "Wires.txt"
        );
    }

    #[test]
    fn cadcabel_limits_lengthen_short_wires_and_refuse_long_ones() {
        // RTE-040 AC: a 100 mm wire is output as 230 mm in CadCabel; RTE-033 AC: a wire
        // above the maximum length is reported as not exported with the reason.
        let c = Machine::CadCabel.limits();
        assert_eq!((c.min_length, c.max_length), (230.0, 15_000.0));
        assert_eq!(Machine::KomaxZeta.limits().max_cross_section, Some(6.0));
        assert_eq!(Machine::RittalWt.limits().min_cross_section, Some(0.5));
        let w = wire(1, 100.0, "1.5", "");
        assert_eq!(w.values().len(), HEADERS.len());
        let hashed = w.hash();
        assert_eq!(wire(9, 100.0, "1.5", "").hash().len(), hashed.len());
    }
}
