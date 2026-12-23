//! PLC-data numbering (T4.28; spec NUM-038…042, `[ext]`): devices, terminals and pins
//! numbered from the PLC connection point they are connected to, so that a DT or a terminal
//! designation shows the PLC point (input `E10.4` → terminal `X1:104`, sensor `-S104`).
//!
//! A scheme holds at most one format group per kind (terminals, pins, devices). Each group
//! has an extent, how far from the PLC point it reaches, and its elements: data of the PLC
//! point, parts of its address, separators and, for devices, the identifier and the page,
//! column and row. A run proposes the new designations and DTs for the selected PLC points;
//! the proposals are previewed and applied.

use std::collections::{BTreeSet, VecDeque};

use serde::{Deserialize, Serialize};

use crate::command::Change;
use crate::connection::End;
use crate::device_tag::Completion;
use crate::function::{self, Function};
use crate::function_definitions::ReportRole;
use crate::identifier::Block;
use crate::numbering::{Scheme as Named, Schemes};
use crate::object::{Document, Object, ObjectId};
use crate::point_logic::Signal;
use crate::value::Value;

/// NUM-039: set by a run (with "mark") or by hand; ordinary numbering can skip these.
pub const NUMBERED_KEY: &str = "numbered_using_plc_data";
/// NUM-039: the range goes on past this function.
pub const CONTINUE_KEY: &str = "continue_numbering_with_plc_data_beyond_this_function";
/// NUM-039: on a PLC point, nothing connected to it is numbered from it.
pub const PREVENT_KEY: &str = "prevent_numbering_with_plc_data";

pub const SCHEMES_SETTING: &str = "project.numbering.plc_data.schemes";
pub const CURRENT_SETTING: &str = "project.numbering.plc_data.scheme";
pub const DEFAULT_SCHEME: &str = "Default";

/// What a format group numbers (NUM-040).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Group {
    Terminals,
    Pins,
    /// The DTs of general functions' devices: not boxes, device connection points, PLC
    /// points, busbars, cables, plugs or terminal strips.
    Devices,
}

impl Group {
    pub const ALL: [Group; 3] = [Group::Terminals, Group::Pins, Group::Devices];

    pub fn label(self) -> &'static str {
        match self {
            Group::Terminals => "Terminals",
            Group::Pins => "Pins",
            Group::Devices => "Devices",
        }
    }
}

/// How far a format group reaches from the PLC point (NUM-040).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Extent {
    /// Only the first target, e.g. the first terminal.
    #[default]
    FirstTarget,
    /// Every end of the connections at the PLC point.
    Net,
    /// Every function on the path up to the first sensor (from an input) or actuator (from
    /// an output), that one included.
    UpToFirstSensor,
    /// Through the whole net, up to each sensor or actuator.
    UpToEachSensor,
}

impl Extent {
    pub const ALL: [Extent; 4] = [
        Extent::FirstTarget,
        Extent::Net,
        Extent::UpToFirstSensor,
        Extent::UpToEachSensor,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Extent::FirstTarget => "Directly connected first target",
            Extent::Net => "Net",
            Extent::UpToFirstSensor => "Up to the first sensor/actuator",
            Extent::UpToEachSensor => "Up to each sensor/actuator (net)",
        }
    }
}

/// A part of the PLC point's address (NUM-038): its counters from the last.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Part {
    /// The last counter.
    Bit,
    /// The next-to-last counter.
    Byte,
    /// The third from the end: card, slot or module.
    Card,
    /// The fourth: device or network participant.
    Device,
    /// The fifth: network bundle.
    Bundle,
    /// The whole address.
    Entire,
    /// The identifier of the data type (`E`, `%IX`).
    Identifier,
}

impl Part {
    pub const ALL: [Part; 7] = [
        Part::Bit,
        Part::Byte,
        Part::Card,
        Part::Device,
        Part::Bundle,
        Part::Entire,
        Part::Identifier,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Part::Bit => "Bit (first component)",
            Part::Byte => "Byte (second component)",
            Part::Card => "Card / slot (third component)",
            Part::Device => "Device / participant (fourth component)",
            Part::Bundle => "Network bundle (fifth component)",
            Part::Entire => "Entire address",
            Part::Identifier => "Identifier of the data type",
        }
    }
}

/// Where a page, column or row element is read (NUM-041).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Origin {
    #[default]
    PlcPoint,
    Target,
}

/// How a value element is written (NUM-041): minimum digits with a filler, and whether an
/// empty or zero value is left out, with the separator before or after it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Look {
    pub digits: u8,
    pub filler: String,
    pub suppress_empty: bool,
    pub suppress_zero: bool,
    /// With a suppressed value, the separator before it goes too.
    pub drop_before: bool,
    /// With a suppressed value, the separator after it goes too.
    pub drop_after: bool,
}

/// An element of a format (NUM-040, NUM-041).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Element {
    /// A property of the PLC point (its address, symbolic address, channel …).
    Point {
        key: String,
        look: Look,
    },
    /// A part of its address.
    Address {
        part: Part,
        look: Look,
    },
    /// Devices: the device's identifier letters.
    Identifier {
        look: Look,
    },
    /// Devices: the page name, column or row of the PLC point or the target.
    Page {
        origin: Origin,
        look: Look,
    },
    Column {
        origin: Origin,
        look: Look,
    },
    Row {
        origin: Origin,
        look: Look,
    },
    /// Characters between the others; no line break.
    Separator(String),
}

impl Element {
    /// Whether the element may stand in a group of `g` (devices alone take the identifier
    /// and the page, column and row).
    pub fn fits(&self, g: Group) -> bool {
        g == Group::Devices
            || matches!(
                self,
                Element::Point { .. } | Element::Address { .. } | Element::Separator(_)
            )
    }
}

/// One format group of a scheme (NUM-040).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FormatGroup {
    pub group: Group,
    pub extent: Extent,
    pub elements: Vec<Element>,
}

/// A PLC-data numbering scheme: its format groups, at most one per kind (their order does
/// not matter).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Scheme {
    pub groups: Vec<FormatGroup>,
    /// The net extension (NUM-040): the kinds of functions the net extent passes through
    /// (terminals, pins, device connection points), as [`NetPass`] values.
    pub net_extension: Vec<NetPass>,
}

/// A kind of function the net extent passes through (NUM-040: net extension).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum NetPass {
    Terminals,
    Pins,
    DeviceConnectionPoints,
}

impl NetPass {
    pub const ALL: [NetPass; 3] = [
        NetPass::Terminals,
        NetPass::Pins,
        NetPass::DeviceConnectionPoints,
    ];

    pub fn label(self) -> &'static str {
        match self {
            NetPass::Terminals => "Terminals",
            NetPass::Pins => "Pins",
            NetPass::DeviceConnectionPoints => "Device connection points",
        }
    }

    fn of(o: &Object) -> Option<NetPass> {
        match Function(o).definition()?.report {
            ReportRole::Terminal => Some(NetPass::Terminals),
            ReportRole::Pin => Some(NetPass::Pins),
            ReportRole::DeviceConnectionPoint => Some(NetPass::DeviceConnectionPoints),
            _ => None,
        }
    }
}

impl Scheme {
    pub fn group(&self, g: Group) -> Option<&FormatGroup> {
        self.groups.iter().find(|x| x.group == g)
    }

    /// Why the scheme is refused: two groups of one kind, an element in a group that does
    /// not take it, a line break in a separator.
    pub fn error(&self) -> Option<String> {
        for g in Group::ALL {
            if self.groups.iter().filter(|x| x.group == g).count() > 1 {
                return Some(format!("{} has two format groups", g.label()));
            }
        }
        for fg in &self.groups {
            if let Some(e) = fg.elements.iter().find(|e| !e.fits(fg.group)) {
                return Some(format!("{e:?} cannot number {}", fg.group.label()));
            }
            if fg
                .elements
                .iter()
                .any(|e| matches!(e, Element::Separator(s) if s.contains(['\n', '\r'])))
            {
                return Some("A separator cannot contain a line break".into());
            }
        }
        None
    }
}

/// The default scheme: terminals take the address's byte and bit (`X1:104` from `E10.4`),
/// directly connected.
pub fn default_scheme() -> Scheme {
    let look = Look::default();
    Scheme {
        groups: vec![FormatGroup {
            group: Group::Terminals,
            extent: Extent::FirstTarget,
            elements: vec![
                Element::Address {
                    part: Part::Byte,
                    look: look.clone(),
                },
                Element::Address {
                    part: Part::Bit,
                    look,
                },
            ],
        }],
        net_extension: Vec::new(),
    }
}

/// The project's schemes, with the default unless it redefines it.
pub fn schemes(s: &crate::settings::Settings) -> Schemes<Scheme> {
    let mut v: Schemes<Scheme> = crate::numbering::read_schemes(&s.text(SCHEMES_SETTING));
    v.entry(DEFAULT_SCHEME.to_string()).or_insert(Named {
        description: "Terminals take byte and bit of the address".into(),
        value: default_scheme(),
    });
    v
}

/// The scheme named `name`, else the project's current one, else the default.
pub fn scheme(s: &crate::settings::Settings, name: Option<&str>) -> (String, Scheme) {
    let all = schemes(s);
    let current = s.text(CURRENT_SETTING);
    let name = name
        .filter(|n| all.contains_key(*n))
        .map(str::to_string)
        .or_else(|| {
            all.contains_key(current.as_str())
                .then(|| current.to_string())
        })
        .unwrap_or_else(|| DEFAULT_SCHEME.to_string());
    let value = all[&name].value.clone();
    (name, value)
}

/// An address split into its identifier and its counters (NUM-038): `E10.4` → `E`,
/// [`10`, `4`]; `%IX1.2.3` → `%IX`, [`1`, `2`, `3`]. The counters keep their digits as
/// written.
pub fn address_parts(address: &str) -> (String, Vec<String>) {
    let a = address.trim();
    let start = a.find(|c: char| c.is_ascii_digit()).unwrap_or(a.len());
    let (identifier, rest) = a.split_at(start);
    let counters = rest
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|p| !p.is_empty())
        .map(str::to_string)
        .collect();
    (identifier.to_string(), counters)
}

/// The text of address part `p` of `address`; empty when the address has no such part.
pub fn address_part(address: &str, p: Part) -> String {
    let (identifier, counters) = address_parts(address);
    let from_end = |k: usize| {
        counters
            .len()
            .checked_sub(k + 1)
            .and_then(|i| counters.get(i))
            .cloned()
            .unwrap_or_default()
    };
    match p {
        Part::Bit => from_end(0),
        Part::Byte => from_end(1),
        Part::Card => from_end(2),
        Part::Device => from_end(3),
        Part::Bundle => from_end(4),
        Part::Entire => address.trim().to_string(),
        Part::Identifier => identifier,
    }
}

/// Whether a function takes part as a target: a logical (not graphical or external)
/// function, not a PLC point, box or cable object.
fn numbered_role(o: &Object) -> Option<Group> {
    let f = Function(o);
    if !f.is_logical() {
        return None;
    }
    match f.definition()?.report {
        ReportRole::Terminal => Some(Group::Terminals),
        ReportRole::Pin => Some(Group::Pins),
        ReportRole::Device | ReportRole::Coil | ReportRole::Contact => Some(Group::Devices),
        _ => None,
    }
}

/// The functions extent `x` reaches from PLC point `p`, in the order reached (NUM-040). The
/// search follows connections and, through a function, its other points; it never passes
/// another PLC point. The net extent passes only through the kinds of `extension` and the
/// functions continuing the range. Sensors (from an input) or actuators (from an output) end the path
/// unless they continue the range (NUM-039).
pub fn reach(doc: &Document, p: &Object, x: Extent, extension: &[NetPass]) -> Vec<ObjectId> {
    let adj = crate::plc_symbolic::adjacency(doc);
    let input = crate::plc::kind(p).is_some_and(crate::plc::Kind::is_input);
    let wanted = if input {
        Signal::Sensor
    } else {
        Signal::Actuator
    };
    let starts: Vec<End> = (1..=Function(p).logic().len())
        .map(|k| End {
            function: p.id,
            point: k,
        })
        .collect();
    let mut seen: BTreeSet<End> = starts.iter().copied().collect();
    let mut queue: VecDeque<End> = starts.into();
    let mut out: Vec<ObjectId> = Vec::new();
    while let Some(e) = queue.pop_front() {
        let mut next = adj.get(&e).cloned().unwrap_or_default();
        next.sort();
        for r in next {
            if !seen.insert(r) {
                continue;
            }
            let Some(f) = doc.get(r.function) else {
                continue;
            };
            if f.id == p.id || crate::plc::kind(f).is_some() {
                continue;
            }
            if !out.contains(&f.id) {
                out.push(f.id);
            }
            if x == Extent::FirstTarget {
                return out;
            }
            let passed = NetPass::of(f).is_some_and(|k| extension.contains(&k));
            if x == Extent::Net && !continues(f) && !passed {
                continue;
            }
            let logic = Function(f).logic();
            let stop = logic
                .get(r.point.wrapping_sub(1))
                .is_some_and(|l| l.signal == wanted || ends_any(x, l.signal))
                && !continues(f);
            if stop {
                if x == Extent::UpToFirstSensor {
                    return out;
                }
                continue;
            }
            for k in (1..=logic.len()).filter(|k| *k != r.point) {
                let n = End {
                    function: f.id,
                    point: k,
                };
                if seen.insert(n) {
                    queue.push_back(n);
                }
            }
        }
    }
    out
}

/// "Up to each sensor/actuator" stops at either kind.
fn ends_any(x: Extent, s: Signal) -> bool {
    x == Extent::UpToEachSensor && matches!(s, Signal::Sensor | Signal::Actuator)
}

fn continues(o: &Object) -> bool {
    matches!(o.get(CONTINUE_KEY), Some(Value::Bool(true)))
}

/// `v` as `look` writes it, or none when it is suppressed.
fn padded(v: String, look: &Look) -> Option<String> {
    if v.is_empty() && look.suppress_empty {
        return None;
    }
    if look.suppress_zero && !v.is_empty() && v.chars().all(|c| c == '0') {
        return None;
    }
    let n = v.chars().count();
    let digits = usize::from(look.digits);
    if n >= digits || v.is_empty() {
        return Some(v);
    }
    let fill = look.filler.chars().next().unwrap_or('0');
    Some(
        std::iter::repeat_n(fill, digits - n)
            .chain(v.chars())
            .collect(),
    )
}

/// What the elements are written from.
pub struct Sources<'a> {
    pub doc: &'a Document,
    pub point: &'a Object,
    pub target: &'a Object,
    pub completion: &'a Completion,
}

/// The text `elements` give for `target` numbered from `point` (NUM-040, NUM-041).
pub fn render(elements: &[Element], s: &Sources<'_>) -> String {
    let address = s.point.text(crate::plc::ADDRESS_KEY);
    let place = |origin: Origin| -> (Option<&Object>, Option<seized_geom::Point>) {
        let o = match origin {
            Origin::PlcPoint => s.point,
            Origin::Target => s.target,
        };
        let page = o.parent.and_then(|p| s.doc.get(p));
        (page, crate::component::insertion_point(o))
    };
    // Each element's text (None: suppressed), separators marked.
    let mut parts: Vec<(Option<String>, bool, &Look)> = Vec::new();
    let none = Look::default();
    for e in elements {
        let (text, look) = match e {
            Element::Separator(t) => {
                parts.push((Some(t.clone()), true, &none));
                continue;
            }
            Element::Point { key, look } => (s.point.text(key).to_string(), look),
            Element::Address { part, look } => (address_part(address, *part), look),
            Element::Identifier { look } => (
                crate::device_tag::DeviceIdentifier::parse(
                    s.target.text(Block::Device.key()).trim_start_matches('?'),
                )
                .letters,
                look,
            ),
            Element::Page { origin, look } => (
                place(*origin)
                    .0
                    .map(|p| crate::page::PageRef(p).name().to_string())
                    .unwrap_or_default(),
                look,
            ),
            Element::Column { origin, look } => {
                let (page, at) = place(*origin);
                (
                    page.zip(at)
                        .map(|(p, a)| crate::plot_frame::column_at(s.doc, p, a.x))
                        .unwrap_or_default(),
                    look,
                )
            }
            Element::Row { origin, look } => {
                let (page, at) = place(*origin);
                (
                    page.zip(at)
                        .map(|(p, a)| crate::plot_frame::row_at(s.doc, p, a.y))
                        .unwrap_or_default(),
                    look,
                )
            }
        };
        parts.push((padded(text, look), false, look));
    }
    // A suppressed value takes the separators before or after it along, as it says.
    let mut keep = vec![true; parts.len()];
    for k in 0..parts.len() {
        let (text, separator, look) = &parts[k];
        if *separator || text.is_some() {
            continue;
        }
        keep[k] = false;
        if look.drop_before && k > 0 && parts[k - 1].1 {
            keep[k - 1] = false;
        }
        if look.drop_after && parts.get(k + 1).is_some_and(|p| p.1) {
            keep[k + 1] = false;
        }
    }
    parts
        .into_iter()
        .zip(keep)
        .filter(|(_, k)| *k)
        .filter_map(|((t, _, _), _)| t)
        .collect()
}

/// Which existing designations and DTs a run overwrites (NUM-042).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Overwrite {
    #[default]
    All,
    /// Only functions flagged "numbered using PLC data".
    OnlyFlagged,
    /// Only those marked with "?".
    OnlyQuestionMarked,
}

impl Overwrite {
    pub const ALL: [Overwrite; 3] = [
        Overwrite::All,
        Overwrite::OnlyFlagged,
        Overwrite::OnlyQuestionMarked,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Overwrite::All => "All",
            Overwrite::OnlyFlagged => "Only those numbered using PLC data",
            Overwrite::OnlyQuestionMarked => "Only those marked with \"?\"",
        }
    }
}

/// A proposed designation (terminals, pins) or device identifier (devices) (NUM-042).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Proposal {
    pub group: Group,
    /// The terminal or pin; for devices the function reached (its device follows).
    pub id: ObjectId,
    /// The PLC point it is numbered from.
    pub point: ObjectId,
    pub old: String,
    pub new: String,
    pub error: Option<String>,
}

/// The proposals for PLC points `points` (NUM-038, NUM-042): for each digital or analog
/// input or output not preventing it, each format group's targets in its extent. Functions
/// reached from several points take the first. Nested components (in a device box) are not
/// numbered.
pub fn propose(
    doc: &Document,
    points: &[ObjectId],
    scheme: &Scheme,
    overwrite: Overwrite,
    c: &Completion,
) -> Vec<Proposal> {
    let mut out: Vec<Proposal> = Vec::new();
    let mut done: BTreeSet<ObjectId> = BTreeSet::new();
    for p in points.iter().filter_map(|id| doc.get(*id)) {
        if !crate::plc::kind(p).is_some_and(crate::plc::Kind::is_io)
            || matches!(p.get(PREVENT_KEY), Some(Value::Bool(true)))
        {
            continue;
        }
        for fg in &scheme.groups {
            for id in reach(doc, p, fg.extent, &scheme.net_extension) {
                let Some(t) = doc.get(id) else { continue };
                if numbered_role(t) != Some(fg.group) || crate::boxes::device_box(doc, t).is_some()
                {
                    continue;
                }
                // A device numbers once, through whichever of its functions comes first.
                let key = if fg.group == Group::Devices {
                    function::device_of(doc, id, c)
                        .into_iter()
                        .min()
                        .unwrap_or(id)
                } else {
                    id
                };
                if !done.insert(key) {
                    continue;
                }
                let old = match fg.group {
                    Group::Devices => t.text(Block::Device.key()).to_string(),
                    _ => crate::terminal::designation(t).to_string(),
                };
                let take = match overwrite {
                    Overwrite::All => true,
                    Overwrite::OnlyFlagged => {
                        matches!(t.get(NUMBERED_KEY), Some(Value::Bool(true)))
                    }
                    Overwrite::OnlyQuestionMarked => old.contains('?'),
                };
                if !take {
                    continue;
                }
                let new = render(
                    &fg.elements,
                    &Sources {
                        doc,
                        point: p,
                        target: t,
                        completion: c,
                    },
                );
                let error = new
                    .is_empty()
                    .then(|| "The format gives nothing for this function".to_string());
                out.push(Proposal {
                    group: fg.group,
                    id,
                    point: p.id,
                    old,
                    new,
                    error,
                });
            }
        }
    }
    // Two terminals of one strip (or pins of one plug), or two devices, may not end up
    // with one designation.
    let clashes: Vec<usize> = (0..out.len())
        .filter(|&k| {
            out.iter().enumerate().any(|(j, q)| {
                j != k
                    && q.group == out[k].group
                    && q.new == out[k].new
                    && same_owner(doc, c, q, &out[k])
            })
        })
        .collect();
    for k in clashes {
        out[k]
            .error
            .get_or_insert_with(|| "Another function gets the same designation".into());
    }
    out
}

/// Whether two proposals name things in one namespace: terminals of one strip, pins of one
/// plug (one DT), or devices (one project).
fn same_owner(doc: &Document, c: &Completion, a: &Proposal, b: &Proposal) -> bool {
    if a.group == Group::Devices {
        return true;
    }
    let dt = |id| {
        doc.get(id)
            .map(|o| Function(o).device_key(c))
            .unwrap_or_default()
    };
    dt(a.id) == dt(b.id)
}

/// The changes carrying out `proposals` without an error (NUM-042): a terminal's or pin's
/// designation, a device's identifier on all its functions; with `mark`, each changed
/// function flagged "numbered using PLC data".
pub fn apply(doc: &Document, proposals: &[Proposal], mark: bool, c: &Completion) -> Vec<Change> {
    let mut out = Vec::new();
    for p in proposals.iter().filter(|p| p.error.is_none()) {
        let ids = match p.group {
            Group::Devices => function::device_of(doc, p.id, c),
            _ => vec![p.id],
        };
        let key = match p.group {
            Group::Devices => Block::Device.key(),
            _ => crate::terminal::DESIGNATION_KEY,
        };
        for id in ids {
            let Some(o) = doc.get(id) else { continue };
            if o.text(key) != p.new {
                out.push(Change::set(id, key, Value::Text(p.new.clone())));
            }
            if mark && !matches!(o.get(NUMBERED_KEY), Some(Value::Bool(true))) {
                out.push(Change::set(id, NUMBERED_KEY, Value::Bool(true)));
            }
        }
    }
    out
}

/// Whether ordinary numbering leaves `o` alone when told to skip what PLC-data numbering
/// numbered (NUM-039, NUM-035, TRM-034).
pub fn numbered(o: &Object) -> bool {
    matches!(o.get(NUMBERED_KEY), Some(Value::Bool(true)))
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::page::PageType;
    use crate::plc::tests::{DI, P, c, t};
    use crate::plc_symbolic::tests::{COIL, TERMINAL, signal, wire};
    use seized_geom::pt;

    /// Input E10.4 wired to terminal X1, on to sensor B1: the run's targets.
    fn input_to_sensor() -> (P, ObjectId, ObjectId, ObjectId) {
        let mut p = P::new(PageType::SchematicMultiLine);
        let di = p.point(
            DI,
            "A1",
            pt(0.0, 0.0),
            "1",
            &[(crate::plc::ADDRESS_KEY, t("E10.4"))],
        );
        let x = p.add(TERMINAL, "X1", Some(pt(0.0, 20.0)), &[]);
        let b = p.add(COIL, "B1", Some(pt(0.0, 40.0)), &[]);
        signal(&mut p, b, Signal::Sensor);
        wire(&mut p, (di, 1), (x, 1));
        wire(&mut p, (x, 2), (b, 1));
        (p, di, x, b)
    }

    fn devices_scheme(extent: Extent) -> Scheme {
        let look = Look::default();
        let mut s = default_scheme();
        s.groups.push(FormatGroup {
            group: Group::Devices,
            extent,
            elements: vec![
                Element::Identifier { look: look.clone() },
                Element::Address {
                    part: Part::Byte,
                    look: look.clone(),
                },
                Element::Address {
                    part: Part::Bit,
                    look,
                },
            ],
        });
        s
    }

    #[test]
    fn terminals_and_sensors_are_numbered_from_their_input() {
        // NUM-038: the terminal at input E10.4 becomes 104, the sensor on its path B104.
        let (mut p, di, x, b) = input_to_sensor();
        assert_eq!(reach(&p.s.doc, p.o(di), Extent::FirstTarget, &[]), [x]);
        assert_eq!(
            reach(&p.s.doc, p.o(di), Extent::UpToFirstSensor, &[]),
            [x, b]
        );
        let scheme = devices_scheme(Extent::UpToFirstSensor);
        let props = propose(&p.s.doc, &[di], &scheme, Overwrite::All, &c());
        let new: Vec<(Group, &str)> = props.iter().map(|q| (q.group, q.new.as_str())).collect();
        assert_eq!(new, [(Group::Terminals, "104"), (Group::Devices, "B104")]);
        let changes = apply(&p.s.doc, &props, true, &c());
        p.s.commit("plc numbering", changes).unwrap();
        assert_eq!(crate::terminal::designation(p.o(x)), "104");
        assert_eq!(p.o(b).text(Block::Device.key()), "B104");
        assert!(numbered(p.o(x)) && numbered(p.o(b)), "marked");
    }

    #[test]
    fn prevented_points_and_unflagged_functions_keep_their_designations() {
        // NUM-039 acceptance: prevent on the point: its devices keep their DT. NUM-042
        // acceptance: overwrite only the flagged: the unflagged are untouched.
        let (mut p, di, _, b) = input_to_sensor();
        let scheme = devices_scheme(Extent::UpToFirstSensor);
        let flagged = propose(&p.s.doc, &[di], &scheme, Overwrite::OnlyFlagged, &c());
        assert!(flagged.is_empty());
        p.s.commit(
            "flag",
            vec![Change::set(b, NUMBERED_KEY, Value::Bool(true))],
        )
        .unwrap();
        let flagged = propose(&p.s.doc, &[di], &scheme, Overwrite::OnlyFlagged, &c());
        assert_eq!(flagged.iter().map(|q| q.id).collect::<Vec<_>>(), [b]);
        p.s.commit(
            "prevent",
            vec![Change::set(di, PREVENT_KEY, Value::Bool(true))],
        )
        .unwrap();
        assert!(propose(&p.s.doc, &[di], &scheme, Overwrite::All, &c()).is_empty());
    }

    #[test]
    fn the_net_extension_passes_terminals() {
        // NUM-040: the net extent stops at the terminal unless the net extension names
        // terminals.
        let (p, di, x, b) = input_to_sensor();
        assert_eq!(reach(&p.s.doc, p.o(di), Extent::Net, &[]), [x]);
        assert_eq!(
            reach(&p.s.doc, p.o(di), Extent::Net, &[NetPass::Terminals]),
            [x, b]
        );
    }

    #[test]
    fn a_continued_sensor_lets_the_range_go_on() {
        // NUM-039: "continue beyond this function" takes the range past the sensor.
        let (mut p, di, x, b) = input_to_sensor();
        let k = p.add(COIL, "K1", Some(pt(0.0, 60.0)), &[]);
        wire(&mut p, (b, 2), (k, 1));
        assert_eq!(
            reach(&p.s.doc, p.o(di), Extent::UpToFirstSensor, &[]),
            [x, b]
        );
        p.s.commit(
            "go on",
            vec![Change::set(b, CONTINUE_KEY, Value::Bool(true))],
        )
        .unwrap();
        assert_eq!(
            reach(&p.s.doc, p.o(di), Extent::UpToFirstSensor, &[]),
            [x, b, k]
        );
    }

    #[test]
    fn address_parts_count_from_the_last_counter() {
        // NUM-038: first = last counter (bit), second = byte, then card, device, bundle.
        assert_eq!(address_part("E10.4", Part::Bit), "4");
        assert_eq!(address_part("E10.4", Part::Byte), "10");
        assert_eq!(address_part("E10.4", Part::Card), "");
        assert_eq!(address_part("E10.4", Part::Identifier), "E");
        assert_eq!(address_part("%IX1.2.3", Part::Card), "1");
        assert_eq!(address_part("%IX1.2.3", Part::Identifier), "%IX");
        assert_eq!(address_part("%IX1.2.3", Part::Entire), "%IX1.2.3");
    }

    #[test]
    fn looks_pad_and_suppress() {
        let look = Look {
            digits: 3,
            filler: "0".into(),
            ..Default::default()
        };
        assert_eq!(padded("4".into(), &look).as_deref(), Some("004"));
        let zero = Look {
            suppress_zero: true,
            ..Default::default()
        };
        assert_eq!(padded("00".into(), &zero), None);
        assert_eq!(padded(String::new(), &Look::default()).as_deref(), Some(""));
        let empty = Look {
            suppress_empty: true,
            ..Default::default()
        };
        assert_eq!(padded(String::new(), &empty), None);
    }

    #[test]
    fn schemes_refuse_two_groups_of_a_kind_and_misplaced_elements() {
        let mut s = default_scheme();
        assert_eq!(s.error(), None);
        s.groups.push(s.groups[0].clone());
        assert!(s.error().is_some());
        let s = Scheme {
            groups: vec![FormatGroup {
                group: Group::Pins,
                extent: Extent::Net,
                elements: vec![Element::Identifier {
                    look: Look::default(),
                }],
            }],
            net_extension: Vec::new(),
        };
        assert!(s.error().is_some(), "the identifier is for devices");
        let back: Scheme = toml::from_str(&toml::to_string(&default_scheme()).unwrap()).unwrap();
        assert_eq!(back, default_scheme());
    }
}
