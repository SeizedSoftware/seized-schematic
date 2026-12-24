//! Wire harness data exchange (T7.22, ADR-0111; spec CAB-072…074): the exchange file of a
//! harness design tool, comparing it with the project row by row, applying the actions set
//! per row, and exporting harness data.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::command::Change;
use crate::connection::End;
use crate::connection_data as cd;
use crate::device_tag::Completion;
use crate::format::Choice;
use crate::function::{self, Function};
use crate::harness::Kind;
use crate::harness_exchange_parts::{self as xp, FileGroup, FilePart};
use crate::identifier::{Block, DEVICE_BLOCKS};
use crate::object::{Document, Object, ObjectId};
use crate::sync::{Action, Status};
use crate::terminal;
use crate::value::{DisplayFormat, Lang, Value};

/// In [`Row::changed`] of a connection: the DT of its cable.
pub const CABLE: &str = "cable";
/// In [`Row::changed`]: the parts of a function or connection.
pub const PARTS: &str = "parts";

/// The connection properties the exchange carries.
pub const CONNECTION_KEYS: [&str; 7] = [
    cd::DESIGNATION_KEY,
    cd::COLOR_KEY,
    cd::CROSS_SECTION_KEY,
    cd::CROSS_SECTION_UNIT_KEY,
    cd::LENGTH_KEY,
    // HWS-046: what a harness runs its wires in.
    cd::BUNDLE_KEY,
    cd::BUNDLE_GROUP_KEY,
];
/// The function properties the exchange carries.
pub const FUNCTION_KEYS: [&str; 2] = ["function_text", crate::cable::ENGRAVING_KEY];
/// What a cable carries besides (NEWS-011): where it runs, worked out from its connections.
/// The harness tool reads it; it never comes back, since the project works it out itself.
pub const CABLE_KEYS: [&str; 5] = [
    crate::cable::SOURCE_KEY,
    crate::cable::TARGET_KEY,
    "cables_source_with_plug_designation",
    "cables_target_with_plug_designation",
    crate::cable::EXCHANGE_KEY,
];

/// A function of the exchange file.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct FileFunction {
    pub dt: String,
    #[serde(default)]
    pub definition: String,
    #[serde(default)]
    pub wire_harness_name: String,
    #[serde(default)]
    pub cable_unit_name: String,
    #[serde(default)]
    pub delete: bool,
    #[serde(default)]
    pub properties: BTreeMap<String, String>,
    /// The main part's number and variant (ADR-0157: the hub places its library part).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub part: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub variant: String,
    /// The main part's classification: generic product group, product group, subgroup
    /// (ADR-0157: mapped to a harness item type, HWS-045).
    #[serde(default)]
    pub classification: [String; 3],
    /// The function's connection point designations (ADR-0157: a rapid prototype's pins).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub points: Vec<String>,
    /// The designation of a terminal or pin, which tells the functions of a strip or plug
    /// apart (MFG-034); empty for the function a DT names by itself.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub terminal: String,
    /// Its other parts (HWS-048): those of a pin are its seals, plugs and terminals.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub accessories: Vec<FilePart>,
    /// The function text the harness shows (HWS-046): its own, else that of the device. The
    /// synchronisation does not set it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub text: String,
    /// Drawn in a single-line diagram (HWS-047: the hub leaves such devices out unless asked).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub single_line: bool,
}

impl FileFunction {
    /// What names it: its DT, for a terminal or pin with its designation.
    pub fn name(&self) -> String {
        if self.terminal.is_empty() {
            self.dt.clone()
        } else {
            format!("{}:{}", self.dt, self.terminal)
        }
    }

    fn level(&self) -> Option<i64> {
        self.properties
            .get(terminal::LEVEL_KEY)
            .and_then(|l| l.trim().parse().ok())
    }
}

/// A connection end: a function's full DT and a connection point designation.
#[derive(Debug, Clone, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct FileEnd {
    pub dt: String,
    /// The connection point's designation, or that of the terminal it lies on.
    pub point: String,
    /// The side of a terminal: its internal or its external one (MFG-035).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub internal: Option<bool>,
}

impl FileEnd {
    pub fn new(dt: impl Into<String>, point: impl Into<String>) -> FileEnd {
        FileEnd {
            dt: dt.into(),
            point: point.into(),
            internal: None,
        }
    }
}

/// A connection of the exchange file.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct FileConnection {
    pub source: FileEnd,
    pub target: FileEnd,
    #[serde(default)]
    pub wire_harness_name: String,
    #[serde(default)]
    pub cable_unit_name: String,
    #[serde(default)]
    pub delete: bool,
    #[serde(default)]
    pub properties: BTreeMap<String, String>,
    /// The DT of the cable it is a conductor of (MFG-034).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub cable: String,
    /// Its function definition; empty: that of its source's connection point.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub definition: String,
    /// The part of the wire itself, and the wire terminals at its ends (HWS-048).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub part: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub variant: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub accessories: Vec<FilePart>,
}

/// The exchange file (CAB-072, CAB-074).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct File {
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub functions: Vec<FileFunction>,
    #[serde(default)]
    pub connections: Vec<FileConnection>,
    /// The data of the harnesses and cable units themselves (HWS-046).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub groups: Vec<FileGroup>,
}

impl File {
    pub fn read(text: &str) -> Result<File, String> {
        serde_json::from_str(text).map_err(|e| format!("Not a wire harness exchange file: {e}"))
    }

    pub fn write(&self) -> String {
        serde_json::to_string_pretty(self).expect("the exchange file serializes")
    }

    /// CAB-074 supplement: `other`'s items merged in by key, `other` winning.
    pub fn supplement(&mut self, other: File) {
        for f in other.functions {
            match self
                .functions
                .iter_mut()
                .find(|x| x.dt == f.dt && x.terminal == f.terminal)
            {
                Some(x) => *x = f,
                None => self.functions.push(f),
            }
        }
        for k in other.connections {
            match self.connections.iter_mut().find(|x| same_ends(x, &k)) {
                Some(x) => *x = k,
                None => self.connections.push(k),
            }
        }
        for g in other.groups {
            match self
                .groups
                .iter_mut()
                .find(|x| x.kind() == g.kind() && x.name == g.name)
            {
                Some(x) => *x = g,
                None => self.groups.push(g),
            }
        }
        if !other.source.is_empty() {
            self.source = other.source;
        }
    }

    /// The harnesses and cable units the file names.
    fn names(&self) -> Vec<(Kind, String)> {
        let mut v: Vec<(Kind, String)> = self
            .functions
            .iter()
            .flat_map(|f| {
                [
                    (Kind::Harness, &f.wire_harness_name),
                    (Kind::CableUnit, &f.cable_unit_name),
                ]
            })
            .chain(self.connections.iter().flat_map(|k| {
                [
                    (Kind::Harness, &k.wire_harness_name),
                    (Kind::CableUnit, &k.cable_unit_name),
                ]
            }))
            .filter(|(_, n)| !n.is_empty())
            .map(|(k, n)| (k, n.clone()))
            .collect();
        v.sort_by_key(|(k, n)| (k.code(), n.clone()));
        v.dedup();
        v
    }
}

fn same_ends(a: &FileConnection, b: &FileConnection) -> bool {
    (a.source == b.source && a.target == b.target) || (a.source == b.target && a.target == b.source)
}

/// An item of the file or the project.
#[derive(Debug, Clone, PartialEq)]
pub enum Item {
    Function(Option<FileFunction>),
    Connection(Option<FileConnection>),
}

/// A row of the synchronisation dialog (CAB-073).
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    /// The file's item; `None` inside for an item of the project only.
    pub item: Item,
    pub project: Option<ObjectId>,
    pub status: Status,
    pub action: Action,
    /// The properties that differ: key, file value, project value.
    pub changed: Vec<(String, String, String)>,
    /// The row's name: a function's full DT, a connection's "source -> target".
    pub name: String,
}

impl Row {
    pub fn is_function(&self) -> bool {
        matches!(self.item, Item::Function(_))
    }

    /// What the file gives property `key`; none for one it does not carry.
    pub fn source_value(&self, key: &str) -> Option<&str> {
        let (harness, unit, properties) = match &self.item {
            Item::Function(Some(f)) => (&f.wire_harness_name, &f.cable_unit_name, &f.properties),
            Item::Connection(Some(k)) => (&k.wire_harness_name, &k.cable_unit_name, &k.properties),
            _ => return None,
        };
        if key == Kind::Harness.name_key() {
            Some(harness)
        } else if key == Kind::CableUnit.name_key() {
            Some(unit)
        } else {
            properties.get(key).map(String::as_str)
        }
    }

    /// The item as an object a filter can test (CAB-073): the project's, else one with the
    /// file's values.
    pub fn as_object(&self, doc: &Document) -> Object {
        if let Some(o) = self.project.and_then(|id| doc.get(id)) {
            return o.clone();
        }
        let mut o = Object::new(if self.is_function() {
            function::CLASS
        } else {
            crate::connection::CLASS
        });
        let (names, properties) = match &self.item {
            Item::Function(Some(f)) => {
                o.props.insert_raw(
                    function::DEFINITION_KEY,
                    0,
                    Value::Text(f.definition.clone()),
                );
                ([&f.wire_harness_name, &f.cable_unit_name], &f.properties)
            }
            Item::Connection(Some(k)) => {
                ([&k.wire_harness_name, &k.cable_unit_name], &k.properties)
            }
            _ => return o,
        };
        for (kind, name) in [Kind::Harness, Kind::CableUnit].into_iter().zip(names) {
            o.props
                .insert_raw(kind.name_key(), 0, Value::Text(name.clone()));
        }
        for (k, v) in properties {
            o.props.insert_raw(k, 0, Value::Text(v.clone()));
        }
        o
    }

    pub fn marked_delete(&self) -> bool {
        match &self.item {
            Item::Function(Some(f)) => f.delete,
            Item::Connection(Some(k)) => k.delete,
            _ => false,
        }
    }
}

pub(crate) fn full_dt(o: &Object, c: &Completion) -> String {
    crate::device_tag::full(&crate::device_tag::blocks_of(o), &c.syntax)
}

fn text_of(o: &Object, key: &str, fmt: &DisplayFormat) -> String {
    o.get(key).map(|v| v.display(fmt)).unwrap_or_default()
}

/// The 1-based point of function `f` designated `designation`.
fn point_of(f: &Object, designation: &str) -> Option<usize> {
    let n = Function(f).point_count();
    (1..=n.max(1)).find(|k| {
        f.props
            .get(crate::symbol::POINT_DESIGNATION, *k as u16)
            .and_then(Value::as_text)
            .is_some_and(|d| d == designation)
    })
}

fn designation_of(f: &Object, point: usize) -> String {
    f.props
        .get(crate::symbol::POINT_DESIGNATION, point as u16)
        .and_then(Value::as_text)
        .unwrap_or("")
        .to_string()
}

fn end_of(doc: &Document, e: End, c: &Completion) -> Option<FileEnd> {
    let f = doc.get(e.function)?;
    Some(FileEnd::new(full_dt(f, c), designation_of(f, e.point)))
}

/// The DT of the cable each conductor belongs to.
fn cable_of_connection(doc: &Document, c: &Completion) -> BTreeMap<ObjectId, String> {
    crate::cable::cables(doc, c)
        .into_iter()
        .flat_map(|k| {
            let dt = k.dt;
            k.connections.into_iter().map(move |id| (id, dt.clone()))
        })
        .collect()
}

/// Marked for deletion, on a function (HWS-046).
pub const DELETE_KEY: &str = "marked_for_deletion";

/// End `e` as the exchange names it: on a terminal or pin by its designation, and by the side
/// of it when its sides are told apart.
pub(crate) fn exported_end(doc: &Document, e: End, c: &Completion) -> Option<FileEnd> {
    let f = doc.get(e.function)?;
    if !designated(f) || terminal::designation(f).is_empty() {
        return end_of(doc, e, c);
    }
    let sides = terminal::internal_sides(doc, f);
    let told_apart = sides.contains(&true) && sides.contains(&false);
    Some(FileEnd {
        dt: full_dt(f, c),
        point: terminal::designation(f).to_string(),
        internal: told_apart
            .then(|| sides.get(e.point.checked_sub(1)?).copied())
            .flatten(),
    })
}

/// The function text the harness shows of `o` (HWS-046): its automatic one, else the text the
/// functions of its device have in common.
fn shown_text(ctx: &crate::derived::Context<'_>, o: &Object) -> String {
    ["function_text_automatic", "function_text_common"]
        .iter()
        .filter_map(|k| crate::derived::value(ctx, o, k, 0))
        .map(|v| v.display(&ctx.display))
        .find(|t| !t.trim().is_empty())
        .unwrap_or_default()
}

/// Function `f`'s main part and connection points as the exchange carries them (ADR-0157).
fn part_data(doc: &Document, f: &Object) -> FileFunction {
    let (main, accessories) = xp::function_parts(doc, f);
    let main = main.unwrap_or_default();
    let n = Function(f).point_count();
    let points = (1..=n)
        .map(|k| designation_of(f, k))
        .filter(|d| !d.is_empty())
        .collect();
    FileFunction {
        part: main.part,
        variant: main.variant,
        classification: main.classification,
        accessories,
        points,
        ..FileFunction::default()
    }
}

/// The functions with a DT of the project, by full DT.
struct Functions<'a>(BTreeMap<String, Vec<&'a Object>>);

/// Whether `o` is one of several functions of its DT told apart by a designation.
fn designated(o: &Object) -> bool {
    terminal::is_terminal(o) || crate::plug::is_pin(o)
}

impl<'a> Functions<'a> {
    fn of(doc: &'a Document, c: &Completion) -> Functions<'a> {
        let mut out: BTreeMap<String, Vec<&'a Object>> = BTreeMap::new();
        for o in doc
            .of_class(function::CLASS)
            .filter(|o| !o.text(Block::Device.key()).is_empty())
            .filter(|o| crate::harness::definition_kind(o).is_none())
        {
            out.entry(full_dt(o, c)).or_default().push(o);
        }
        Functions(out)
    }

    fn named(&self, dt: &str) -> &[&'a Object] {
        self.0.get(dt).map_or(&[], Vec::as_slice)
    }

    /// The function `f` describes: the terminal or pin of its designation and level, else
    /// the main function of its DT.
    fn find(&self, f: &FileFunction) -> Option<&'a Object> {
        let all = self.named(&f.dt);
        if f.terminal.is_empty() {
            let main = all.iter().find(|o| Function(o).is_main() && !designated(o));
            return main.or(all.last()).copied();
        }
        let same: Vec<&'a Object> = all
            .iter()
            .copied()
            .filter(|o| designated(o) && terminal::designation(o) == f.terminal)
            .collect();
        match f.level() {
            Some(l) => same
                .iter()
                .find(|o| terminal::level(o) == l)
                // One that has no level yet gets it.
                .or(same.iter().find(|o| terminal::level(o) == 0)),
            None => same.first(),
        }
        .copied()
    }

    /// Where `e` leads: a function, and the point when it names one rather than a terminal.
    fn end(&self, e: &FileEnd) -> Option<(&'a Object, Option<usize>)> {
        let all = self.named(&e.dt);
        let on_terminal = |designation: &str| {
            all.iter()
                .copied()
                .find(|o| designated(o) && terminal::designation(o) == designation)
        };
        if !e.point.is_empty()
            && let Some(o) = on_terminal(&e.point)
        {
            return Some((o, None));
        }
        if let Some(found) = all
            .iter()
            .find_map(|o| Some((*o, Some(point_of(o, &e.point)?))))
        {
            return Some(found);
        }
        // A point of a terminal: 3:a.
        let (designation, point) = e.point.rsplit_once(':')?;
        let o = on_terminal(designation)?;
        Some((o, Some(point_of(o, point)?)))
    }
}

/// The point where a connection leaves terminal `o` on its `internal` side, and what marks
/// that side when nothing does yet: the first point is then internal, the last external.
/// Without a side it is the first point `used` leaves free.
fn terminal_point(
    doc: &Document,
    o: &Object,
    internal: Option<bool>,
    used: &BTreeSet<End>,
) -> (usize, Vec<Change>) {
    let sides = terminal::internal_sides(doc, o);
    let free = |points: &mut dyn Iterator<Item = usize>| {
        let points: Vec<usize> = points.collect();
        let unused = points.iter().find(|p| {
            !used.contains(&End {
                function: o.id,
                point: **p,
            })
        });
        unused.or(points.first()).copied()
    };
    let Some(internal) = internal else {
        return (free(&mut (1..=sides.len().max(1))).unwrap_or(1), Vec::new());
    };
    if sides.contains(&true) && sides.contains(&false) {
        let mut on_side = (1..=sides.len()).filter(|p| sides[p - 1] == internal);
        return (free(&mut on_side).unwrap_or(1), Vec::new());
    }
    let mut logic = Function(o).logic();
    if logic.len() < 2 {
        return (1, Vec::new());
    }
    for (k, l) in logic.iter_mut().enumerate() {
        l.internal = k == 0;
    }
    let point = if internal { 1 } else { logic.len() };
    (point, function::logic_changes(Function(o), &logic))
}

/// The definition of property `key` of `o` when a file may set it: a key the object's class
/// does not define cannot be set, and computed values are not written back (NEWS-011).
fn writable<'a>(
    reg: &'a crate::props::PropertyRegistry,
    o: &Object,
    key: &str,
) -> Option<&'a crate::props::PropertyDef> {
    reg.get(&o.class, key)
        .filter(|d| !d.read_only && !CABLE_KEYS.contains(&key))
}

/// The file's values that differ from object `o`'s, of the properties it may set.
fn changes_of(
    o: &Object,
    file: &BTreeMap<String, String>,
    names: [(&str, &str); 2],
    fmt: &DisplayFormat,
) -> Vec<(String, String, String)> {
    let mut out: Vec<(String, String, String)> = names
        .iter()
        .filter(|(k, v)| o.text(k) != *v)
        .map(|(k, v)| (k.to_string(), v.to_string(), o.text(k).to_string()))
        .collect();
    let reg = crate::props::PropertyRegistry::shared();
    for (k, v) in file {
        if writable(reg, o, k).is_none() {
            continue;
        }
        let mine = text_of(o, k, fmt);
        if mine.trim() != v.trim() {
            out.push((k.clone(), v.clone(), mine));
        }
    }
    out
}

/// Which project items a file's synchronisation reports as gone from the source.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    /// Functions and connections of the file's harnesses and cable units (CAB-073).
    Harnesses,
    /// Every function with a DT of the project (MFG-035, device import).
    Devices,
    /// Every connection of the project (MFG-035, connection import).
    Connections,
}

/// A connection of the project with its two ends.
type Joined<'a> = (End, End, &'a Object);

/// The synchronisation of `file` with the project (CAB-072, CAB-073, MFG-035): a row per file
/// item, and per project item of `scope` the file lacks.
pub fn compare(
    doc: &Document,
    file: &File,
    c: &Completion,
    fmt: &DisplayFormat,
    scope: Scope,
) -> Vec<Row> {
    let functions = Functions::of(doc, c);
    let cables = cable_of_connection(doc, c);
    let new_dts: BTreeSet<&str> = file
        .functions
        .iter()
        .filter(|f| functions.find(f).is_none())
        .map(|f| f.dt.as_str())
        .collect();
    let mut rows = Vec::new();
    let mut seen: BTreeSet<ObjectId> = Default::default();
    for f in &file.functions {
        let (status, project, changed) = match functions.find(f) {
            // Without a definition there is nothing to make it as.
            None if f.definition.is_empty() => (Status::Invalid, None, Vec::new()),
            None => (Status::New, None, Vec::new()),
            Some(o) => {
                seen.insert(o.id);
                // The contacts of a contactor go with it.
                if scope == Scope::Devices && f.terminal.is_empty() {
                    let rest = functions.named(&f.dt).iter().filter(|o| !designated(o));
                    seen.extend(rest.map(|o| o.id));
                }
                let mut ch = changes_of(
                    o,
                    &f.properties,
                    [
                        (Kind::Harness.name_key(), &f.wire_harness_name),
                        (Kind::CableUnit.name_key(), &f.cable_unit_name),
                    ],
                    fmt,
                );
                if let Some((theirs, mine)) =
                    xp::difference(doc, o.id, (&f.part, &f.variant), &f.accessories)
                {
                    ch.push((PARTS.into(), theirs, mine));
                }
                let st = if ch.is_empty() && !f.delete {
                    Status::Identical
                } else {
                    Status::Changed
                };
                (st, Some(o.id), ch)
            }
        };
        rows.push(Row {
            action: status.actions(f.delete)[0],
            item: Item::Function(Some(f.clone())),
            project,
            status,
            changed,
            name: f.name(),
        });
    }
    // Project connections by their ends.
    let ordered = |a: FileEnd, b: FileEnd| if a <= b { (a, b) } else { (b, a) };
    let mut by_ends: BTreeMap<(FileEnd, FileEnd), Vec<&Object>> = BTreeMap::new();
    let mut by_functions: BTreeMap<(ObjectId, ObjectId), Vec<Joined<'_>>> = BTreeMap::new();
    for k in crate::connection::connections(doc) {
        let (Some(s), Some(t)) = (k.source(), k.target()) else {
            continue;
        };
        if let (Some(a), Some(b)) = (end_of(doc, s, c), end_of(doc, t, c)) {
            by_ends.entry(ordered(a, b)).or_default().push(k.0);
        }
        let entry = by_functions.entry((s.function, t.function)).or_default();
        entry.push((s, t, k.0));
    }
    // The first connection between the ends that no row has yet; terminals are matched by
    // their designation, on whichever point the connection leaves them.
    let project_connection = |k: &FileConnection, seen: &BTreeSet<ObjectId>| {
        let bare = |e: &FileEnd| FileEnd {
            internal: None,
            ..e.clone()
        };
        let exact = by_ends.get(&ordered(bare(&k.source), bare(&k.target)));
        if let Some(o) = exact.into_iter().flatten().find(|o| !seen.contains(&o.id)) {
            return Some(*o);
        }
        let (a, b) = (functions.end(&k.source)?, functions.end(&k.target)?);
        let at = |e: &End, p: Option<usize>| p.is_none_or(|p| p == e.point);
        [(a, b), (b, a)].into_iter().find_map(|(a, b)| {
            by_functions
                .get(&(a.0.id, b.0.id))?
                .iter()
                .find(|(s, t, o)| at(s, a.1) && at(t, b.1) && !seen.contains(&o.id))
                .map(|(_, _, o)| *o)
        })
    };
    for k in &file.connections {
        let name = format!(
            "{}:{} -> {}:{}",
            k.source.dt, k.source.point, k.target.dt, k.target.point
        );
        let known = |e: &FileEnd| functions.end(e).is_some() || new_dts.contains(e.dt.as_str());
        let (status, project, changed) = match project_connection(k, &seen) {
            Some(o) => {
                seen.insert(o.id);
                let mut ch = changes_of(
                    o,
                    &k.properties,
                    [
                        (Kind::Harness.name_key(), &k.wire_harness_name),
                        (Kind::CableUnit.name_key(), &k.cable_unit_name),
                    ],
                    fmt,
                );
                let cable = cables.get(&o.id).cloned().unwrap_or_else(|| full_dt(o, c));
                if !k.cable.is_empty() && k.cable != cable {
                    ch.push((CABLE.into(), k.cable.clone(), cable));
                }
                if let Some((theirs, mine)) =
                    xp::difference(doc, o.id, (&k.part, &k.variant), &k.accessories)
                {
                    ch.push((PARTS.into(), theirs, mine));
                }
                let st = if ch.is_empty() && !k.delete {
                    Status::Identical
                } else {
                    Status::Changed
                };
                (st, Some(o.id), ch)
            }
            None if known(&k.source) && known(&k.target) => (Status::New, None, Vec::new()),
            None => (Status::Invalid, None, Vec::new()),
        };
        rows.push(Row {
            action: status.actions(k.delete)[0],
            item: Item::Connection(Some(k.clone())),
            project,
            status,
            changed,
            name,
        });
    }
    // Deleted in the source: project items of the file's harnesses it lacks.
    let names = file.names();
    let member = |o: &Object| {
        crate::harness::membership(o).is_some_and(|m| names.contains(&m))
            && crate::harness::definition_kind(o).is_none()
    };
    let gone_function = |o: &Object| match scope {
        Scope::Harnesses => member(o),
        Scope::Devices => {
            !o.text(Block::Device.key()).is_empty() && crate::harness::definition_kind(o).is_none()
        }
        Scope::Connections => false,
    };
    let gone_connection = |o: &Object| match scope {
        Scope::Harnesses => member(o),
        Scope::Devices => false,
        Scope::Connections => true,
    };
    for o in doc
        .of_class(function::CLASS)
        .filter(|o| gone_function(o) && !seen.contains(&o.id))
    {
        rows.push(Row {
            item: Item::Function(None),
            project: Some(o.id),
            status: Status::Deleted,
            action: Action::None,
            changed: Vec::new(),
            name: full_dt(o, c),
        });
    }
    for k in crate::connection::connections(doc)
        .filter(|k| gone_connection(k.0) && !seen.contains(&k.0.id))
    {
        let end = |e: Option<End>| {
            e.and_then(|e| end_of(doc, e, c))
                .map(|e| format!("{}:{}", e.dt, e.point))
                .unwrap_or_default()
        };
        rows.push(Row {
            item: Item::Connection(None),
            project: Some(k.0.id),
            status: Status::Deleted,
            action: Action::None,
            changed: Vec::new(),
            name: format!("{} -> {}", end(k.source()), end(k.target())),
        });
    }
    rows
}

fn set_text(o: &Object, key: &str, text: &str, lang: &Lang) -> Result<Option<Change>, String> {
    let reg = crate::props::PropertyRegistry::shared();
    let Some(def) = writable(reg, o, key) else {
        return Ok(None);
    };
    let value = crate::props::parse_value(def, text, o.get(key), lang)?;
    Ok(Some(Change::SetProp {
        id: o.id,
        key: key.into(),
        slot: 0,
        value,
    }))
}

/// The changes applying `rows`' actions (CAB-072): imported functions and connections
/// unplaced, changes set, deletions removed; every row, whatever a dialog's filter shows.
pub fn apply(
    doc: &Document,
    rows: &[Row],
    c: &Completion,
    options: &crate::connection::Options,
    lang: &Lang,
) -> Result<Vec<Change>, String> {
    Ok(apply_rows(doc, rows, c, options, lang)?.0)
}

/// [`apply`], with the project's object of each row: the one it had, or the one created.
pub fn apply_rows(
    doc: &Document,
    rows: &[Row],
    c: &Completion,
    options: &crate::connection::Options,
    lang: &Lang,
) -> Result<(Vec<Change>, Vec<Option<ObjectId>>), String> {
    let mut objects: Vec<Option<ObjectId>> = rows.iter().map(|r| r.project).collect();
    let root = doc
        .of_class(crate::props::class::PROJECT)
        .next()
        .map(|o| o.id)
        .ok_or("no project")?;
    let mut scratch = doc.clone();
    let mut out = Vec::new();
    let push = |scratch: &mut Document, out: &mut Vec<Change>, ch: Vec<Change>| {
        for change in &ch {
            crate::compress::apply_to(scratch, change);
        }
        out.extend(ch);
    };
    let blocks_of = |dt: &str| -> Result<Vec<(Block, String)>, String> {
        let tag = c.syntax.parse_tag(dt, &DEVICE_BLOCKS);
        Ok(tag.map_err(|e| format!("{dt}: {e:?}"))?.blocks)
    };
    let mut cables: BTreeSet<String> = crate::cable::cables(doc, c)
        .into_iter()
        .map(|k| k.dt)
        .collect();
    // The conductors of cable `dt` belong to it by its DT; a cable the project lacks is
    // created unplaced.
    let mut into_cable = |scratch: &Document, id: ObjectId, dt: &str| -> Result<_, String> {
        let blocks = blocks_of(dt)?;
        let mut ch = Vec::new();
        if cables.insert(dt.to_string()) {
            let key = crate::cable::definition_key(false).ok_or("No cable definition")?;
            ch.extend(function::create(scratch, root, &key, &blocks, c)?.1);
        }
        for b in DEVICE_BLOCKS {
            let v = blocks.iter().find(|(x, _)| *x == b);
            let v = v.map(|(_, v)| Value::Text(v.clone()));
            if scratch.get(id).and_then(|o| o.get(b.key())) != v.as_ref() {
                ch.push(Change::SetProp {
                    id,
                    key: b.key().into(),
                    slot: 0,
                    value: v,
                });
            }
        }
        Ok(ch)
    };
    let mut used: BTreeSet<End> = crate::connection::connections(doc)
        .flat_map(|k| [k.source(), k.target()])
        .flatten()
        .collect();
    // Functions first, so new connections find their new ends.
    for pass_functions in [true, false] {
        let before = scratch.clone();
        let functions = Functions::of(&before, c);
        for (n, r) in rows.iter().enumerate() {
            if r.is_function() != pass_functions {
                continue;
            }
            match (r.action, &r.item) {
                (Action::Import, Item::Function(Some(f))) => {
                    let blocks = blocks_of(&f.dt)?;
                    if f.definition.is_empty() {
                        return Err(format!("{}: the file names no function definition", f.dt));
                    }
                    let (id, mut ch) = function::create(&scratch, root, &f.definition, &blocks, c)?;
                    if let Some(Change::Insert(o)) = ch.first_mut() {
                        for (k, v) in [
                            (Kind::Harness.name_key(), &f.wire_harness_name),
                            (Kind::CableUnit.name_key(), &f.cable_unit_name),
                        ] {
                            if !v.is_empty() {
                                o.props.insert_raw(k, 0, Value::Text(v.clone()));
                            }
                        }
                    }
                    push(&mut scratch, &mut out, ch);
                    objects[n] = Some(id);
                    let o = scratch.get(id).cloned().ok_or("created")?;
                    let mut sets = Vec::new();
                    if !f.terminal.is_empty() {
                        let v = Value::Text(f.terminal.clone());
                        sets.push(Change::set(id, terminal::DESIGNATION_KEY, v));
                    }
                    for (k, v) in &f.properties {
                        sets.extend(set_text(&o, k, v, lang)?);
                    }
                    sets.extend(xp::set_parts(
                        &scratch,
                        id,
                        (&f.part, &f.variant),
                        &f.accessories,
                    )?);
                    push(&mut scratch, &mut out, sets);
                }
                (Action::Import, Item::Connection(Some(k))) => {
                    let mut marks = Vec::new();
                    let mut end = |e: &FileEnd| -> Result<End, String> {
                        let Some((f, point)) = functions.end(e) else {
                            return Err(match functions.named(&e.dt) {
                                [] => format!("{} is missing", e.dt),
                                _ => format!("{} has no connection point {}", e.dt, e.point),
                            });
                        };
                        let f = scratch.get(f.id).unwrap_or(f);
                        let point = match point {
                            Some(p) => p,
                            None => {
                                let (p, ch) = terminal_point(&scratch, f, e.internal, &used);
                                marks.extend(ch);
                                p
                            }
                        };
                        Ok(End {
                            function: f.id,
                            point,
                        })
                    };
                    let (s, t) = (end(&k.source)?, end(&k.target)?);
                    used.extend([s, t]);
                    push(&mut scratch, &mut out, marks);
                    let definition = Some(k.definition.as_str()).filter(|d| !d.is_empty());
                    let mut o = crate::unplaced::new_object(
                        &scratch,
                        Some(s),
                        Some(t),
                        definition,
                        options,
                    )?;
                    for (key, v) in [
                        (Kind::Harness.name_key(), &k.wire_harness_name),
                        (Kind::CableUnit.name_key(), &k.cable_unit_name),
                    ] {
                        if !v.is_empty() {
                            o.props.insert_raw(key, 0, Value::Text(v.clone()));
                        }
                    }
                    let id = o.id;
                    push(&mut scratch, &mut out, vec![Change::Insert(o)]);
                    objects[n] = Some(id);
                    let o = scratch.get(id).cloned().ok_or("created")?;
                    let mut sets = Vec::new();
                    if !k.cable.is_empty() {
                        sets.extend(into_cable(&scratch, id, &k.cable)?);
                    }
                    for (key, v) in &k.properties {
                        sets.extend(set_text(&o, key, v, lang)?);
                    }
                    sets.extend(xp::set_parts(
                        &scratch,
                        id,
                        (&k.part, &k.variant),
                        &k.accessories,
                    )?);
                    push(&mut scratch, &mut out, sets);
                }
                (Action::Change, _) => {
                    let Some(o) = r.project.and_then(|id| scratch.get(id)).cloned() else {
                        continue;
                    };
                    let mut sets = Vec::new();
                    for (k, v, _) in &r.changed {
                        if k == CABLE && !r.is_function() {
                            sets.extend(into_cable(&scratch, o.id, v)?);
                            continue;
                        }
                        if k == PARTS {
                            let (main, others) = match &r.item {
                                Item::Function(Some(f)) => {
                                    ((f.part.as_str(), f.variant.as_str()), &f.accessories)
                                }
                                Item::Connection(Some(k)) => {
                                    ((k.part.as_str(), k.variant.as_str()), &k.accessories)
                                }
                                _ => continue,
                            };
                            sets.extend(xp::set_parts(&scratch, o.id, main, others)?);
                            continue;
                        }
                        sets.extend(set_text(&o, k, v, lang)?);
                    }
                    push(&mut scratch, &mut out, sets);
                }
                (Action::Delete, _) => {
                    if let Some(id) = r.project {
                        push(&mut scratch, &mut out, vec![Change::Remove(id)]);
                    }
                }
                _ => {}
            }
        }
    }
    Ok((out, objects))
}

/// The exchange file of the harnesses and cable units of definitions `definitions`, or of
/// the whole project with `entire` (CAB-074): their functions and connections.
pub fn export(
    ctx: &crate::derived::Context<'_>,
    definitions: &[ObjectId],
    entire: bool,
    source: &str,
) -> File {
    let (doc, c, fmt) = (ctx.doc, &ctx.completion, &ctx.display);
    let names: Vec<(Kind, String)> = definitions
        .iter()
        .filter_map(|id| doc.get(*id))
        .filter_map(|o| {
            let k = crate::harness::definition_kind(o)?;
            Some((k, o.text(k.name_key()).to_string()))
        })
        .collect();
    let wanted =
        |o: &Object| entire || crate::harness::membership(o).is_some_and(|m| names.contains(&m));
    let props = |o: &Object, keys: &[&str]| -> BTreeMap<String, String> {
        keys.iter()
            .map(|k| (k.to_string(), text_of(o, k, fmt)))
            .filter(|(_, v)| !v.is_empty())
            .collect()
    };
    let cable_props = |o: &Object| {
        let shown = |k: &&str| {
            let v = crate::derived::value(ctx, o, k, 0)?.display(fmt);
            (!v.is_empty()).then(|| (k.to_string(), v))
        };
        let keys = crate::cable::is_cable(o).then_some(&CABLE_KEYS);
        keys.into_iter()
            .flatten()
            .filter_map(shown)
            .collect::<Vec<_>>()
    };
    let cables = cable_of_connection(doc, c);
    let functions = doc
        .of_class(function::CLASS)
        .filter(|o| !o.text(Block::Device.key()).is_empty())
        .filter(|o| crate::harness::definition_kind(o).is_none() && wanted(o))
        .map(|o| FileFunction {
            dt: full_dt(o, c),
            definition: Function(o).definition_key().to_string(),
            wire_harness_name: o.text(Kind::Harness.name_key()).to_string(),
            cable_unit_name: o.text(Kind::CableUnit.name_key()).to_string(),
            delete: o.get(DELETE_KEY).and_then(Value::as_bool) == Some(true),
            terminal: if designated(o) {
                terminal::designation(o).to_string()
            } else {
                String::new()
            },
            text: shown_text(ctx, o),
            single_line: Function(o).representation() == function::Representation::SingleLine,
            properties: props(o, &FUNCTION_KEYS)
                .into_iter()
                .chain(cable_props(o))
                .collect(),
            ..part_data(doc, o)
        })
        .collect();
    let connections = crate::connection::connections(doc)
        .filter(|k| wanted(k.0))
        .filter_map(|k| {
            let (main, accessories) = xp::parts_of(doc, k.0.id);
            let (part, variant) = main.map(|m| (m.part, m.variant)).unwrap_or_default();
            Some(FileConnection {
                source: exported_end(doc, k.source()?, c)?,
                target: exported_end(doc, k.target()?, c)?,
                wire_harness_name: k.0.text(Kind::Harness.name_key()).to_string(),
                cable_unit_name: k.0.text(Kind::CableUnit.name_key()).to_string(),
                delete: false,
                properties: props(k.0, &CONNECTION_KEYS),
                cable: cables.get(&k.0.id).cloned().unwrap_or_default(),
                part,
                variant,
                accessories,
                definition: String::new(),
            })
        })
        .collect();
    // The harnesses and cable units themselves (HWS-046).
    let groups = xp::groups(doc, |k, n| entire || names.contains(&(k, n.to_string())));
    File {
        source: if entire {
            String::new()
        } else {
            source.to_string()
        },
        functions,
        connections,
        groups,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Session;
    use crate::props::{PropertyRegistry, class};

    const COIL: &str = "electrical_engineering/coils_contacts_and_protective_circuits/coil/coil_2_connection_points/coil_general";

    fn fmt() -> DisplayFormat {
        let s = crate::settings::Settings::new(crate::settings::SettingsRegistry::standard());
        DisplayFormat::from_settings(&s, Lang::new("en"))
    }

    /// A project with coils K1 and K2 (points A1, A2).
    fn project() -> (Session, Completion) {
        let root = Object::new(class::PROJECT);
        let root_id = root.id;
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        s.commit_system("p", vec![Change::Insert(root)]).unwrap();
        let c = Completion::default();
        for dt in ["K1", "K2"] {
            let (_, mut ch) =
                function::create(&s.doc, root_id, COIL, &[(Block::Device, dt.into())], &c).unwrap();
            if let Some(Change::Insert(o)) = ch.first_mut() {
                for (n, d) in ["A1", "A2"].iter().enumerate() {
                    o.props.insert_raw(
                        crate::symbol::POINT_DESIGNATION,
                        n as u16 + 1,
                        Value::Text((*d).into()),
                    );
                }
            }
            s.commit("f", ch).unwrap();
        }
        (s, c)
    }

    fn wire(source: (&str, &str), target: (&str, &str), color: &str) -> FileConnection {
        FileConnection {
            source: FileEnd::new(source.0, source.1),
            target: FileEnd::new(target.0, target.1),
            wire_harness_name: "H1".into(),
            properties: BTreeMap::from([(cd::COLOR_KEY.to_string(), color.to_string())]),
            ..Default::default()
        }
    }

    #[test]
    fn new_connections_import_unplaced_and_a_missing_target_is_invalid() {
        // CAB-072 acceptance: new connections are created unplaced; CAB-073 acceptance: a
        // connection whose target is missing is Invalid with only "none".
        let (mut s, c) = project();
        let file = File {
            source: "Harness tool".into(),
            functions: Vec::new(),
            connections: vec![
                wire(("-K1", "A1"), ("-K2", "A1"), "BK"),
                wire(("-K1", "A2"), ("-K9", "A1"), "BN"),
            ],
            ..File::default()
        };
        let rows = compare(&s.doc, &file, &c, &fmt(), Scope::Harnesses);
        assert_eq!(rows.len(), 2);
        assert_eq!(
            (rows[0].status, rows[0].action),
            (Status::New, Action::Import)
        );
        assert_eq!(rows[1].status, Status::Invalid);
        assert_eq!(Status::Invalid.actions(false), [Action::None]);
        let options = crate::connection::Options::default();
        let ch = apply(&s.doc, &rows, &c, &options, &Lang::new("en")).unwrap();
        s.commit("import", ch).unwrap();
        let ks: Vec<&Object> = crate::connection::connections(&s.doc)
            .map(|k| k.0)
            .collect();
        assert_eq!(ks.len(), 1);
        assert!(crate::unplaced::is_unplaced(ks[0]));
        assert_eq!(ks[0].text(Kind::Harness.name_key()), "H1");
        assert_eq!(ks[0].text(cd::COLOR_KEY), "BK");
        // Compared again: identical; a changed colour is Changed with the field listed.
        let again = compare(&s.doc, &file, &c, &fmt(), Scope::Harnesses);
        assert_eq!(again[0].status, Status::Identical);
        let mut edited = file.clone();
        edited.connections[0]
            .properties
            .insert(cd::COLOR_KEY.into(), "RD".into());
        edited.connections.truncate(1);
        let rows = compare(&s.doc, &edited, &c, &fmt(), Scope::Harnesses);
        assert_eq!(rows[0].status, Status::Changed);
        assert_eq!(rows[0].changed[0].0, cd::COLOR_KEY);
        // Without the connection, the project's one is Deleted in the source.
        let empty = File {
            functions: vec![FileFunction {
                dt: "-K1".into(),
                wire_harness_name: "H1".into(),
                definition: COIL.into(),
                ..Default::default()
            }],
            ..Default::default()
        };
        let rows = compare(&s.doc, &empty, &c, &fmt(), Scope::Harnesses);
        assert!(
            rows.iter()
                .any(|r| r.status == Status::Deleted && !r.is_function())
        );
    }

    #[test]
    fn a_harness_wire_length_comes_back_into_the_schematic() {
        // T10.59 AC (HWS-050): the round trip. The harness side's export carries each wire's
        // length as the connection length; the schematic's synchronisation sets it.
        let (mut s, c) = project();
        let mut file = File {
            source: "Harness".into(),
            functions: Vec::new(),
            connections: vec![wire(("-K1", "A1"), ("-K2", "A1"), "BK")],
            ..File::default()
        };
        let rows = compare(&s.doc, &file, &c, &fmt(), Scope::Harnesses);
        let options = crate::connection::Options::default();
        let ch = apply(&s.doc, &rows, &c, &options, &Lang::new("en")).unwrap();
        s.commit("import", ch).unwrap();
        // As harness_schematic_export writes it: the number in mm and the mm unit code.
        file.connections[0].properties.extend([
            (cd::LENGTH_KEY.to_string(), "600".to_string()),
            (
                cd::LENGTH_UNIT_KEY.to_string(),
                (cd::LengthUnit::Mm as i64).to_string(),
            ),
        ]);
        let rows = compare(&s.doc, &file, &c, &fmt(), Scope::Harnesses);
        assert_eq!(rows[0].status, Status::Changed);
        let changed: Vec<&str> = rows[0].changed.iter().map(|c| c.0.as_str()).collect();
        assert_eq!(changed, [cd::LENGTH_KEY, cd::LENGTH_UNIT_KEY]);
        let ch = apply(&s.doc, &rows, &c, &options, &Lang::new("en")).unwrap();
        s.commit("sync", ch).unwrap();
        let k = crate::connection::connections(&s.doc).next().unwrap().0;
        assert_eq!(k.get(cd::LENGTH_KEY).and_then(Value::as_dec), Some(600.0));
        assert_eq!(
            k.get(cd::LENGTH_UNIT_KEY).and_then(Value::as_int),
            Some(cd::LengthUnit::Mm as i64)
        );
        assert_eq!(
            compare(&s.doc, &file, &c, &fmt(), Scope::Harnesses)[0].status,
            Status::Identical
        );
    }

    #[test]
    fn a_cables_ends_are_exported_and_never_written_back() {
        // NEWS-011: the export says where a cable runs, with the plug, and whether its ends
        // are exchanged; a file that says otherwise changes nothing.
        let (mut s, c) = project();
        let functions = Functions::of(&s.doc, &c);
        let (k1, k2) = (functions.named("-K1")[0].id, functions.named("-K2")[0].id);
        let cable = crate::function_definitions::library()
            .definitions
            .iter()
            .find(|d| d.report == crate::function_definitions::ReportRole::Cable)
            .unwrap();
        let mut w1 = Object::new(function::CLASS);
        let mut wire = crate::unplaced::new_object(
            &s.doc,
            Some(End {
                function: k1,
                point: 1,
            }),
            Some(End {
                function: k2,
                point: 1,
            }),
            None,
            &crate::connection::Options::default(),
        )
        .unwrap();
        for o in [&mut w1, &mut wire] {
            o.props
                .insert_raw(Block::Device.key(), 0, Value::Text("W1".into()));
        }
        w1.props
            .insert_raw(function::DEFINITION_KEY, 0, Value::Text(cable.key.clone()));
        w1.props
            .insert_raw(crate::cable::EXCHANGE_KEY, 0, Value::Bool(true));
        let plug = Change::set(k1, crate::plc::PLUG_KEY, Value::Text("X1".into()));
        s.commit(
            "cable",
            vec![Change::Insert(w1), Change::Insert(wire), plug],
        )
        .unwrap();
        let settings =
            crate::settings::Settings::new(crate::settings::SettingsRegistry::standard());
        let ctx = crate::derived::Context::new(&s.doc, &settings, fmt());
        let mut file = export(&ctx, &[], true, "Project");
        let of = |f: &FileFunction| f.properties.clone();
        let w1 = file.functions.iter().position(|f| f.dt == "-W1").unwrap();
        let p = of(&file.functions[w1]);
        let shown: Vec<&str> = CABLE_KEYS.iter().map(|k| p[*k].as_str()).collect();
        assert_eq!(shown, ["-K2", "-K1", "-K2", "-K1:X1", "Yes"]);
        assert!(
            file.functions
                .iter()
                .filter(|f| f.dt != "-W1")
                .all(|f| !of(f).contains_key(crate::cable::SOURCE_KEY))
        );
        for k in CABLE_KEYS {
            file.functions[w1].properties.insert(k.into(), "No".into());
        }
        assert!(
            compare(&s.doc, &file, &c, &fmt(), Scope::Devices)
                .iter()
                .all(|r| r.status == Status::Identical)
        );
    }

    #[test]
    fn exported_harness_data_compare_identical_and_supplement_merges() {
        // CAB-074: export of a harness's data; supplement merges by key, the new winning.
        let (mut s, c) = project();
        let file = File {
            source: "Tool".into(),
            functions: Vec::new(),
            connections: vec![wire(("-K1", "A1"), ("-K2", "A1"), "BK")],
            ..File::default()
        };
        let rows = compare(&s.doc, &file, &c, &fmt(), Scope::Harnesses);
        let ch = apply(
            &s.doc,
            &rows,
            &c,
            &crate::connection::Options::default(),
            &Lang::new("en"),
        )
        .unwrap();
        s.commit("import", ch).unwrap();
        let (def, ch) =
            crate::harness::new_definition(&s.doc, Kind::Harness, "H1", "WH1", &c).unwrap();
        s.commit("def", ch).unwrap();
        // RPT-016~: the connection list's record carries the harness definition.
        let settings =
            crate::settings::Settings::new(crate::settings::SettingsRegistry::standard());
        let ctx = crate::derived::Context::new(&s.doc, &settings, fmt());
        let t = crate::report_connections::CONNECTION_LIST;
        let records = crate::report::records(
            &ctx,
            t,
            &crate::report::RecordSettings::default(),
            &crate::form::Form::new("f", t),
        );
        assert_eq!(records[0].record.objects["wire_harness"][0].id, def);
        let out = export(&ctx, &[def], false, "Project");
        assert_eq!(out.connections.len(), 1);
        assert_eq!(out.source, "Project");
        let back = File::read(&out.write()).unwrap();
        assert!(
            compare(&s.doc, &back, &c, &fmt(), Scope::Harnesses)
                .iter()
                .all(|r| r.status == Status::Identical)
        );
        let all = export(&ctx, &[], true, "Project");
        assert_eq!((all.functions.len(), all.source.as_str()), (2, ""));
        let mut merged = back.clone();
        merged.supplement(File {
            connections: vec![wire(("-K2", "A1"), ("-K1", "A1"), "RD")],
            ..Default::default()
        });
        assert_eq!(merged.connections.len(), 1, "same ends, either way round");
        assert_eq!(merged.connections[0].properties[cd::COLOR_KEY], "RD");
    }
}
