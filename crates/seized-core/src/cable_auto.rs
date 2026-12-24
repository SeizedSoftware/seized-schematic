//! Automatic cables (T4.21, ADR-0058; spec CAB-017…023, CAB-028, CAB-009): generating cables
//! for cable connections, deleting what generation placed or making it manual, and numbering
//! cable DTs by schemes.
//!
//! Generation places nothing but what the user would draw: a short cable definition line
//! across a new cable's first connection, and definition points with the cable's DT on the
//! others, all marked as generated so that the next run, or deleting generated cables,
//! removes them first.

use std::collections::{BTreeMap, BTreeSet};

use seized_geom::Point;
use serde::{Deserialize, Serialize};

use crate::cable::{self, Cable};
use crate::command::Change;
use crate::connection::{self, ConnectionRef, End};
use crate::device_tag::Completion;
use crate::function::{self, Function};
use crate::identifier::Block;
use crate::object::{Document, Object, ObjectId};
use crate::value::Value;

/// Lines and definition points generation placed (CAB-017).
pub const AUTO_KEY: &str = "cable_automatically_generated";
/// A drawn line whose DT generation assigned (CAB-017: cleared and reassigned next run).
pub const NAME_AUTO_KEY: &str = "cable_name_automatically_assigned";
/// Project settings (CAB-019, CAB-020).
pub const GENERATION_SCHEMES_SETTING: &str = "project.cables.generation.schemes";
pub const GENERATION_SETTING: &str = "project.cables.generation.scheme";
pub const NUMBERING_SCHEMES_SETTING: &str = "project.cables.numbering.schemes";
pub const NUMBERING_SETTING: &str = "project.cables.numbering.scheme";
pub const IGNORE_NESTED_SETTING: &str = "project.cables.ignore_nested_targets";
pub const BY_NAVIGATOR_SETTING: &str = "project.cables.source_target_by_navigator";
pub const DEFAULT_SCHEME: &str = "Default";

/// A cable generation scheme (CAB-020).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Generation {
    /// Only complete existing cables; no new ones.
    pub only_complete: bool,
    /// Cables between identical targets drawn with several main functions become one.
    pub combine: bool,
    /// Place properties at the cable definition line: off, the line shows no property text
    /// (its arrangement "no display", CAB-006).
    pub text_at_line: bool,
    /// Place properties at the connection definition points: off, they are placed
    /// invisible and show no property text.
    pub text_at_point: bool,
}

impl Default for Generation {
    fn default() -> Self {
        Generation {
            only_complete: false,
            combine: true,
            text_at_line: true,
            text_at_point: false,
        }
    }
}

/// How a cable DT is formed (CAB-021).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Format {
    /// The identifier and a counter in the cable's structure.
    #[default]
    Structure,
    Source,
    Target,
    SourceTarget,
    TargetSource,
}

impl Format {
    pub const ALL: [Format; 5] = [
        Format::Structure,
        Format::Source,
        Format::Target,
        Format::SourceTarget,
        Format::TargetSource,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Format::Structure => "From project structure",
            Format::Source => "By source",
            Format::Target => "By target",
            Format::SourceTarget => "By source and target",
            Format::TargetSource => "By target and source",
        }
    }
}

/// A cable numbering scheme (CAB-021).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Numbering {
    pub format: Format,
    pub separator: String,
    /// Square brackets around source and target, else parentheses.
    pub square: bool,
    /// The graphically first connection point's designation after the source's / target's.
    pub source_point: bool,
    pub target_point: bool,
    pub point_separator: String,
    /// Sequence (structure format): cables without generated lines first.
    pub manual_first: bool,
    /// Sequence: cables at terminals and plugs first, by their source.
    pub terminal_oriented: bool,
    /// Sequence: cables between the same targets one after the other.
    pub same_targets: bool,
    /// The second end leaves out the structure identifiers identical to the first end's
    /// (CAB-021: long structures; the full DT keeps them).
    pub suppress_identical: bool,
    /// Sequence: cables at plugs first (CAB-021).
    pub plugs_first: PlugsFirst,
}

/// Which cables "Number cables at plugs first" puts first (CAB-021).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum PlugsFirst {
    #[default]
    No,
    All,
    /// Only the automatically generated ones; manual cables keep their place.
    OnlyAutomatic,
}

impl PlugsFirst {
    pub const ALL: [PlugsFirst; 3] = [PlugsFirst::No, PlugsFirst::All, PlugsFirst::OnlyAutomatic];

    pub fn label(self) -> &'static str {
        match self {
            PlugsFirst::No => "No",
            PlugsFirst::All => "All",
            PlugsFirst::OnlyAutomatic => "Only those automatically generated",
        }
    }
}

impl Default for Numbering {
    fn default() -> Self {
        Numbering {
            format: Format::Structure,
            separator: "/".into(),
            square: false,
            source_point: false,
            target_point: false,
            point_separator: ",".into(),
            manual_first: false,
            terminal_oriented: true,
            same_targets: false,
            suppress_identical: false,
            plugs_first: PlugsFirst::No,
        }
    }
}

/// The numbering command's own values (CAB-022).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NumberOptions {
    pub start: u64,
    pub increment: u64,
    /// Only new cables and those with "?" in the identifier.
    pub keep_existing: bool,
    /// Only the counter reassigned; the identifier kept (a leading "?" dropped).
    pub keep_identifier: bool,
}

impl Default for NumberOptions {
    fn default() -> Self {
        NumberOptions {
            start: 1,
            increment: 1,
            keep_existing: true,
            keep_identifier: true,
        }
    }
}

fn flag(o: &Object, key: &str) -> bool {
    matches!(o.get(key), Some(Value::Bool(true)))
}

fn blocks(o: &Object) -> Vec<(Block, String)> {
    crate::device_tag::blocks_of(o)
}

/// The definition points a connection got its data from.
fn points_of(k: &Object) -> Vec<ObjectId> {
    k.text(connection::DEFINITION_POINTS_KEY)
        .split_whitespace()
        .filter_map(ObjectId::parse)
        .collect()
}

/// The device an end belongs to, as a cable end (CAB-019: with `ignore_nested`, the
/// superior device of a nested DT, -U1 for -U1-X1).
fn device_of(doc: &Document, e: End, c: &Completion, ignore_nested: bool) -> Option<String> {
    let o = doc.get(e.function)?;
    let key = Function(o).device_key(c);
    if !ignore_nested {
        return Some(key);
    }
    let device = o.text(Block::Device.key());
    match device.rfind('-').filter(|k| *k > 0) {
        Some(k) => Some(key[..key.len() - (device.len() - k)].to_string()),
        None => Some(key),
    }
}

/// The two devices a connection joins, in a fixed order.
fn targets(
    doc: &Document,
    k: ConnectionRef<'_>,
    c: &Completion,
    ignore_nested: bool,
) -> Option<(String, String)> {
    let a = device_of(doc, k.source()?, c, ignore_nested)?;
    let b = device_of(doc, k.target()?, c, ignore_nested)?;
    Some(if a <= b { (a, b) } else { (b, a) })
}

/// Whether connection `k` may get a cable (CAB-017): a cable connection without a DT other
/// than generation gave it, neither end graphical or external.
fn eligible(doc: &Document, k: ConnectionRef<'_>) -> bool {
    if !flag(k.0, connection::CABLE_CONNECTION_KEY) {
        return false;
    }
    let manual_dt = points_of(k.0).iter().filter_map(|p| doc.get(*p)).any(|p| {
        !flag(p, AUTO_KEY)
            && p.text(cable::DEFINED_BY_KEY).is_empty()
            && !p.text(Block::Device.key()).is_empty()
            && cable::passes_dt(p)
    });
    let by_line = points_of(k.0).iter().filter_map(|p| doc.get(*p)).any(|p| {
        let line = p.text(cable::DEFINED_BY_KEY);
        !line.is_empty()
            && ObjectId::parse(line)
                .and_then(|u| doc.get(u))
                .is_some_and(|l| !flag(l, AUTO_KEY))
    });
    if manual_dt || by_line {
        return false;
    }
    [k.source(), k.target()].into_iter().all(|e| {
        e.and_then(|e| doc.get(e.function)).is_some_and(|f| {
            !matches!(
                Function(f).representation(),
                function::Representation::Graphical | function::Representation::External
            )
        })
    })
}

/// The changes deleting what generation placed (CAB-018): generated lines and definition
/// points on `pages` (all with `None`), and the DTs it gave drawn lines.
pub fn delete_automatic(doc: &Document, pages: Option<&BTreeSet<ObjectId>>) -> Vec<Change> {
    let on = |o: &Object| pages.is_none_or(|p| o.parent.is_some_and(|x| p.contains(&x)));
    let mut out = Vec::new();
    for o in doc.of_class(function::CLASS).filter(|o| on(o)) {
        if flag(o, AUTO_KEY) && cable::line_of(o).is_some() {
            out.push(Change::Remove(o.id));
        } else if flag(o, NAME_AUTO_KEY) {
            out.push(Change::set(
                o.id,
                Block::Device.key(),
                Value::Text(String::new()),
            ));
            out.push(Change::set(o.id, NAME_AUTO_KEY, Value::Bool(false)));
        }
    }
    for o in doc
        .of_class(crate::definition_point::CLASS)
        .filter(|o| on(o))
    {
        if flag(o, AUTO_KEY) {
            out.push(Change::Remove(o.id));
        }
    }
    out
}

/// The changes making generated cables manual (CAB-017): their lines and points lose the
/// mark, so later runs leave them.
pub fn to_manual(doc: &Document, cables: &[Cable]) -> Vec<Change> {
    let dts: BTreeSet<&str> = cables.iter().map(|c| c.dt.as_str()).collect();
    let mut out = Vec::new();
    let c = Completion::default();
    for o in doc
        .of_class(function::CLASS)
        .chain(doc.of_class(crate::definition_point::CLASS))
        .chain(
            crate::connection::connections(doc)
                .map(|k| k.0)
                .filter(|k| crate::unplaced::is_unplaced(k)),
        )
    {
        let dt = crate::device_tag::full(&blocks(o), &c.syntax);
        if dts.contains(dt.as_str()) {
            for key in [AUTO_KEY, NAME_AUTO_KEY] {
                if flag(o, key) {
                    out.push(Change::set(o.id, key, Value::Bool(false)));
                }
            }
        }
    }
    out
}

/// A short definition line across the middle of segment a–b.
fn across(a: Point, b: Point) -> (Point, Point) {
    let m = Point::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0);
    if (a.x - b.x).abs() < (a.y - b.y).abs() {
        (Point::new(m.x - 4.0, m.y), Point::new(m.x + 4.0, m.y))
    } else {
        (Point::new(m.x, m.y - 4.0), Point::new(m.x, m.y + 4.0))
    }
}

/// A generated definition point with `tag` on the first line of connection `k`'s course.
fn point_on(
    doc: &Document,
    k: ConnectionRef<'_>,
    tag: &[(Block, String)],
    options: &connection::Options,
    shown: bool,
) -> Option<Object> {
    use crate::format::Choice;
    let w = connection::course_of(doc, k, options)?;
    let (a, b) = w
        .lines
        .iter()
        .copied()
        .find(|(a, b)| a.distance(*b) > 1e-6)?;
    let page = *w.pages.first()?;
    let at = Point::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0);
    let mut o = crate::definition_point::new_object(
        page,
        at,
        crate::definition_point::variant_for(a, b),
        &[],
    );
    // CAB-019: the symbol chosen for cables on this page's representation.
    if let Some(p) = doc.get(page) {
        let (library, number) = options.cable_points.for_page(false, p);
        crate::definition_point::set_symbol(&mut o, library, number);
    }
    for (bl, v) in tag {
        o.props.insert_raw(bl.key(), 0, Value::Text(v.clone()));
    }
    o.props.insert_raw(AUTO_KEY, 0, Value::Bool(true));
    o.props.insert_raw(
        cable::ASSOCIATION_KEY,
        0,
        Value::Int(cable::ASSOCIATION_CABLE),
    );
    if !shown {
        o.props.insert_raw(
            crate::format::VISIBILITY_KEY,
            0,
            Value::Int(crate::format::Visibility::Invisible.code()),
        );
    }
    Some(o)
}

/// The changes generating cables for the cable connections among `scope` (CAB-017,
/// CAB-020). Generated objects on their pages are removed first; free cable connections
/// between the same two devices join an existing cable between them, else (unless only
/// completing) a new cable W… with a line across its first connection.
pub fn generate(
    doc: &Document,
    scope: &[ObjectId],
    g: &Generation,
    c: &Completion,
    options: &connection::Options,
    ignore_nested: bool,
) -> Result<Vec<Change>, String> {
    let ks: Vec<ConnectionRef<'_>> = scope
        .iter()
        .filter_map(|id| doc.get(*id))
        .filter(|o| o.class == connection::CLASS)
        .map(ConnectionRef)
        .collect();
    let pages: BTreeSet<ObjectId> = ks.iter().flat_map(|k| k.pages()).collect();
    let mut out = delete_automatic(doc, Some(&pages));
    // Existing cables by the devices they join (CAB-020: combining main functions).
    let cables = cable::cables(doc, c);
    let mut existing: BTreeMap<(String, String), Vec<&Cable>> = BTreeMap::new();
    for cb in &cables {
        let manual = cb
            .functions
            .iter()
            .filter_map(|f| doc.get(*f))
            .any(|f| !flag(f, AUTO_KEY));
        if !manual {
            continue;
        }
        let pairs: BTreeSet<(String, String)> = cb
            .connections
            .iter()
            .filter_map(|k| doc.get(*k))
            .filter_map(|k| targets(doc, ConnectionRef(k), c, ignore_nested))
            .collect();
        for p in pairs {
            existing.entry(p).or_default().push(cb);
        }
    }
    if g.combine {
        // Several cables between identical targets become the first one's.
        for list in existing.values() {
            let Some((first, rest)) = list.split_first() else {
                continue;
            };
            let Some(main) = first.main(doc).and_then(|m| doc.get(m)) else {
                continue;
            };
            let tag = blocks(main);
            for other in rest {
                for f in other.functions.iter().chain(&other.shields) {
                    for (b, v) in &tag {
                        out.push(Change::set(*f, b.key(), Value::Text(v.clone())));
                    }
                    out.push(Change::set(*f, function::MAIN_KEY, Value::Bool(false)));
                }
            }
        }
    }
    // Free cable connections by the devices they join, in scope order.
    let mut groups: Vec<((String, String), Vec<ConnectionRef<'_>>)> = Vec::new();
    for k in ks.iter().copied().filter(|k| eligible(doc, *k)) {
        let Some(t) = targets(doc, k, c, ignore_nested) else {
            continue;
        };
        match groups.iter_mut().find(|(x, _)| *x == t) {
            Some((_, v)) => v.push(k),
            None => groups.push((t, vec![k])),
        }
    }
    let key = cable::definition_key(false).ok_or("no cable definition")?;
    let mut next: Option<u64> = None;
    for (t, members) in groups {
        if let Some(cb) = existing.get(&t).and_then(|v| v.first()) {
            let Some(main) = cb.main(doc).and_then(|m| doc.get(m)) else {
                continue;
            };
            let tag = blocks(main);
            for k in members {
                out.extend(point_on(doc, k, &tag, options, g.text_at_point).map(Change::Insert));
            }
            continue;
        }
        if g.only_complete {
            continue;
        }
        let first = members[0];
        let Some(w) = connection::course_of(doc, first, options) else {
            continue;
        };
        let Some((a, b)) = w.lines.iter().copied().find(|(a, b)| a.distance(*b) > 1e-6) else {
            continue;
        };
        let Some(page) = w.pages.first().and_then(|p| doc.get(*p)) else {
            continue;
        };
        // A new DT: the next free W counter of the page's structure, one per new cable.
        let mut tag: Vec<(Block, String)> = crate::identifier::DEVICE_BLOCKS
            .iter()
            .filter(|b| **b != Block::Device)
            .map(|b| (*b, page.text(b.key()).to_string()))
            .collect();
        let n = match next {
            Some(n) => n,
            None => {
                let place = crate::numbering::Placement {
                    blocks: &tag,
                    page: Some(page),
                    at: Some(a),
                };
                let identifier = c.online.identifier(&key, "W").to_string();
                let id = crate::numbering::device_identifier(
                    doc,
                    &place,
                    &key,
                    &identifier,
                    &c.online,
                    true,
                )
                .unwrap_or_else(|| "W1".into());
                id.trim_start_matches(|ch: char| !ch.is_ascii_digit())
                    .parse()
                    .unwrap_or(1)
            }
        };
        next = Some(n + 1);
        tag.push((Block::Device, format!("W{n}")));
        let (from, to) = across(a, b);
        let (_, mut line) = cable::new_line(doc, page.id, from, to, false, c)?;
        if let Some(Change::Insert(o)) = line.first_mut() {
            for (bl, v) in &tag {
                o.props.insert_raw(bl.key(), 0, Value::Text(v.clone()));
            }
            o.props.insert_raw(AUTO_KEY, 0, Value::Bool(true));
            if !g.text_at_line {
                use crate::format::Choice;
                o.props.insert_raw(
                    cable::ARRANGEMENT_KEY,
                    0,
                    Value::Int(cable::Arrangement::NoDisplay.code()),
                );
            }
        }
        out.extend(line);
        for k in &members[1..] {
            out.extend(point_on(doc, *k, &tag, options, g.text_at_point).map(Change::Insert));
        }
    }
    Ok(out)
}

/// A proposal of cable numbering (CAB-022): a cable's DT now and the device block it gets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Proposal {
    pub old: String,
    pub device: String,
    pub new: String,
}

/// End `second` as [`shown_end`] writes it, but with the structure identifiers equal to
/// end `first`'s left out (CAB-021).
fn shown_after(
    doc: &Document,
    first: ObjectId,
    second: ObjectId,
    point: usize,
    add_point: bool,
    sep: &str,
    c: &Completion,
) -> String {
    let (Some(a), Some(b)) = (doc.get(first), doc.get(second)) else {
        return shown_end(doc, second, point, add_point, sep, c);
    };
    let ctx = crate::device_tag::Context {
        blocks: crate::device_tag::blocks_of(a)
            .into_iter()
            .filter(|(k, _)| *k != Block::Device)
            .collect(),
        ..Default::default()
    };
    let mut out =
        crate::device_tag::displayed(&crate::device_tag::blocks_of(b), &ctx, &c.syntax, &c.dt);
    if add_point {
        let d = b
            .props
            .get(crate::symbol::POINT_DESIGNATION, point as u16)
            .and_then(Value::as_text)
            .unwrap_or("");
        if !d.is_empty() {
            out.push_str(sep);
            out.push_str(d);
        }
    }
    out
}

fn shown_end(
    doc: &Document,
    f: ObjectId,
    point: usize,
    add_point: bool,
    sep: &str,
    c: &Completion,
) -> String {
    let Some(o) = doc.get(f) else {
        return String::new();
    };
    let mut s = crate::device_tag::shown(doc, o, c);
    if add_point {
        let d = o
            .props
            .get(crate::symbol::POINT_DESIGNATION, point as u16)
            .and_then(Value::as_text)
            .unwrap_or("");
        if !d.is_empty() {
            s.push_str(sep);
            s.push_str(d);
        }
    }
    s
}

/// The new device blocks numbering gives `cables` (CAB-021, CAB-022), in their order.
pub fn propose(
    doc: &Document,
    cables: &[Cable],
    n: &Numbering,
    o: &NumberOptions,
    c: &Completion,
    st: &crate::page::PageStructure,
    ends_by: cable::Ends,
) -> Vec<Proposal> {
    let main = |cb: &Cable| cb.main(doc).and_then(|m| doc.get(m));
    let automatic = |cb: &Cable| main(cb).is_some_and(|m| flag(m, AUTO_KEY));
    let ends = |cb: &Cable| cable::source_target(doc, cb, c, st, ends_by);
    let pages: Vec<ObjectId> = crate::page::pages(doc, st)
        .iter()
        .map(crate::page::PageRef::id)
        .collect();
    let graphic = |cb: &Cable| {
        main(cb)
            .map(|m| crate::terminal_numbering::graphic_key(doc, &pages, m, false))
            .unwrap_or((usize::MAX, 0, 0))
    };
    let source_dt = |cb: &Cable| {
        ends(cb)
            .and_then(|(s, _)| doc.get(s))
            .map(|s| Function(s).device_key(c))
            .unwrap_or_default()
    };
    let at_terminal = |cb: &Cable| {
        ends(cb)
            .and_then(|(s, _)| doc.get(s))
            .is_some_and(|s| crate::terminal::is_terminal(s) || crate::plug::is_pin(s))
    };
    // CAB-021: a cable at a plug: either end a pin.
    let at_plug = |cb: &Cable| {
        ends(cb).is_some_and(|(s, t)| {
            [s, t]
                .into_iter()
                .filter_map(|f| doc.get(f))
                .any(crate::plug::is_pin)
        })
    };
    let target_pair = |cb: &Cable| {
        ends(cb)
            .map(|(s, t)| {
                let k = |f| {
                    doc.get(f)
                        .map(|o| Function(o).device_key(c))
                        .unwrap_or_default()
                };
                (k(s), k(t))
            })
            .unwrap_or_default()
    };
    let mut order: Vec<&Cable> = cables.iter().collect();
    order.sort_by_key(|cb| {
        (
            n.manual_first && automatic(cb),
            // Manual first has priority; then the plugs, of all or of the automatic ones.
            match n.plugs_first {
                PlugsFirst::No => false,
                PlugsFirst::All => !at_plug(cb),
                PlugsFirst::OnlyAutomatic => automatic(cb) && !at_plug(cb),
            },
            n.terminal_oriented && !at_terminal(cb),
            if n.terminal_oriented && at_terminal(cb) {
                source_dt(cb)
            } else {
                String::new()
            },
            graphic(cb),
        )
    });
    if n.same_targets {
        let mut grouped: Vec<&Cable> = Vec::new();
        for cb in &order {
            if grouped.iter().any(|g| std::ptr::eq(*g, *cb)) {
                continue;
            }
            let t = target_pair(cb);
            grouped.extend(order.iter().filter(|x| target_pair(x) == t).copied());
        }
        order = grouped;
    }
    let renumbered = |cb: &Cable| {
        !o.keep_existing
            || main(cb).is_none_or(|m| {
                let d = m.text(Block::Device.key());
                d.is_empty() || d.contains('?')
            })
    };
    // The identifier ends at the counter, or at the bracket a name by source and target has.
    let letters = |d: &str| -> String {
        d.trim_start_matches('?')
            .chars()
            .take_while(|ch| !ch.is_ascii_digit() && !['(', '['].contains(ch))
            .collect()
    };
    let mut out = Vec::new();
    match n.format {
        Format::Structure => {
            // Counters per identifier, past the kept cables' numbers.
            let mut used: BTreeMap<String, BTreeSet<u64>> = BTreeMap::new();
            for cb in order.iter().filter(|cb| !renumbered(cb)) {
                if let Some(m) = main(cb) {
                    let d = m.text(Block::Device.key());
                    let l = letters(d);
                    if let Ok(v) = d[l.len()..].parse::<u64>() {
                        used.entry(l).or_default().insert(v);
                    }
                }
            }
            let mut next: BTreeMap<String, u64> = BTreeMap::new();
            for cb in order {
                let Some(m) = main(cb) else { continue };
                let d = m.text(Block::Device.key()).to_string();
                if !renumbered(cb) {
                    out.push(Proposal {
                        old: cb.dt.clone(),
                        device: d.clone(),
                        new: cb.dt.clone(),
                    });
                    continue;
                }
                let l = if o.keep_identifier && !letters(&d).is_empty() {
                    letters(&d)
                } else {
                    "W".to_string()
                };
                let taken = used.entry(l.clone()).or_default();
                let v = next.entry(l.clone()).or_insert(o.start);
                while taken.contains(v) {
                    *v += o.increment.max(1);
                }
                let device = format!("{l}{v}");
                taken.insert(*v);
                *v += o.increment.max(1);
                out.push(Proposal {
                    old: cb.dt.clone(),
                    new: cb.dt.replacen(&d, &device, 1),
                    device,
                });
            }
        }
        f => {
            let (open, close) = if n.square { ("[", "]") } else { ("(", ")") };
            let mut subs: BTreeMap<String, u64> = BTreeMap::new();
            for cb in order {
                let Some(m) = main(cb) else { continue };
                let d = m.text(Block::Device.key()).to_string();
                if !renumbered(cb) {
                    out.push(Proposal {
                        old: cb.dt.clone(),
                        device: d.clone(),
                        new: cb.dt.clone(),
                    });
                    continue;
                }
                let first = cb
                    .connections
                    .first()
                    .and_then(|k| doc.get(*k))
                    .map(ConnectionRef);
                let (s, t) = ends(cb).unwrap_or_default();
                let point = |f: ObjectId| {
                    first
                        .and_then(|k| {
                            [k.source(), k.target()]
                                .into_iter()
                                .flatten()
                                .find(|e| e.function == f)
                        })
                        .map_or(1, |e| e.point)
                };
                let src = shown_end(doc, s, point(s), n.source_point, &n.point_separator, c);
                let tgt = shown_end(doc, t, point(t), n.target_point, &n.point_separator, c);
                // CAB-021: the second end without the identifiers equal to the first's.
                let after = |first: ObjectId, second: ObjectId, add: bool| {
                    shown_after(
                        doc,
                        first,
                        second,
                        point(second),
                        add,
                        &n.point_separator,
                        c,
                    )
                };
                let inner = match f {
                    Format::Source => src,
                    Format::Target => tgt,
                    Format::SourceTarget if n.suppress_identical => {
                        format!("{src}{}{}", n.separator, after(s, t, n.target_point))
                    }
                    Format::SourceTarget => format!("{src}{}{tgt}", n.separator),
                    _ if n.suppress_identical => {
                        format!("{tgt}{}{}", n.separator, after(t, s, n.source_point))
                    }
                    _ => format!("{tgt}{}{src}", n.separator),
                };
                let l = if o.keep_identifier && !letters(&d).is_empty() {
                    letters(&d)
                } else {
                    "W".to_string()
                };
                let base = format!("{l}{open}{inner}{close}");
                let sub = subs.entry(base.clone()).or_insert(0);
                *sub += 1;
                let device = format!("{base}.{sub}");
                out.push(Proposal {
                    old: cb.dt.clone(),
                    new: cb.dt.replacen(&d, &device, 1),
                    device,
                });
            }
        }
    }
    out
}

/// The changes giving every function, cable definition point and unplaced connection of DT `old` the device
/// block `device` (CAB-022: all that share the DT are renamed alike; NEWS-014: the cable's
/// plugs too).
pub fn rename(doc: &Document, old: &str, device: &str, c: &Completion) -> Vec<Change> {
    let mut out = Vec::new();
    // NEWS-014: every function of the cable's DT follows, such as the plugs of a
    // prefabricated cable, as device numbering renames a whole device.
    for o in doc
        .of_class(function::CLASS)
        .chain(doc.of_class(crate::definition_point::CLASS))
    {
        if crate::device_tag::full(&blocks(o), &c.syntax) == old
            && o.text(Block::Device.key()) != device
        {
            out.push(Change::set(
                o.id,
                Block::Device.key(),
                Value::Text(device.into()),
            ));
        }
    }
    out
}

/// A row of the Edit cable dialog's connections (CAB-028, CAB-009): its connection, colour /
/// number, pair index, shield, association and source and target as the cable sees them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub connection: ObjectId,
    pub color: String,
    pub pair: String,
    pub shield: String,
    pub source: String,
    pub target: String,
    /// A candidate collected between the same devices, not yet in the cable.
    pub candidate: bool,
}

/// The connection rows of cable `cb` (CAB-028): named (by colour / number, numbers by
/// value) before unnamed (in the cable's order); with `collect`, connections between the same
/// devices in no other cable after them as candidates.
pub fn rows(
    doc: &Document,
    cb: &Cable,
    c: &Completion,
    st: &crate::page::PageStructure,
    ends_by: cable::Ends,
    collect: bool,
) -> Vec<Row> {
    let main = cb.main(doc).and_then(|m| doc.get(m));
    let ends = cable::source_target(doc, cb, c, st, ends_by);
    let label = |f: ObjectId| {
        doc.get(f)
            .map(|o| crate::device_tag::shown(doc, o, c))
            .unwrap_or_default()
    };
    let row = |k: &Object, candidate: bool| -> Row {
        let (s, t) = cable::connection_ends(doc, main, ends.map(|(cs, _)| cs), k, false);
        let end = |e: Option<End>| {
            e.map(|e| {
                let p = doc
                    .get(e.function)
                    .and_then(|o| {
                        o.props
                            .get(crate::symbol::POINT_DESIGNATION, e.point as u16)
                            .and_then(Value::as_text)
                            .map(str::to_string)
                    })
                    .unwrap_or_default();
                format!("{}:{p}", label(e.function))
            })
            .unwrap_or_default()
        };
        Row {
            connection: k.id,
            color: k.text(crate::connection_data::COLOR_KEY).to_string(),
            pair: k.text(crate::connection_data::PAIR_INDEX_KEY).to_string(),
            shield: k.text(cable::SHIELDED_BY_KEY).to_string(),
            source: end(s),
            target: end(t),
            candidate,
        }
    };
    let order = cable::sorted_connections(doc, cb, c, st, false);
    let mut v: Vec<Row> = order
        .iter()
        .filter_map(|k| doc.get(*k))
        .map(|k| row(k, false))
        .collect();
    v.sort_by(|a, b| {
        (a.color.is_empty(), crate::page::NaturalKey::new(&a.color))
            .cmp(&(b.color.is_empty(), crate::page::NaturalKey::new(&b.color)))
    });
    if collect {
        let pairs: BTreeSet<(String, String)> = cb
            .connections
            .iter()
            .filter_map(|k| doc.get(*k))
            .filter_map(|k| targets(doc, ConnectionRef(k), c, false))
            .collect();
        let taken: BTreeSet<ObjectId> = cable::cables(doc, c)
            .iter()
            .flat_map(|x| x.connections.clone())
            .collect();
        for k in connection::connections(doc) {
            if !taken.contains(&k.0.id)
                && targets(doc, k, c, false).is_some_and(|p| pairs.contains(&p))
            {
                v.push(row(k.0, true));
            }
        }
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn older_numbering_schemes_read_without_the_new_options() {
        // CAB-021: schemes stored before "plugs first" and "suppress identical" read back
        // with both off.
        let n: Numbering = toml::from_str("format = \"SourceTarget\"\nseparator = \"/\"").unwrap();
        assert_eq!(n.plugs_first, PlugsFirst::No);
        assert!(!n.suppress_identical);
        let back: Numbering = toml::from_str(
            &toml::to_string(&Numbering {
                plugs_first: PlugsFirst::OnlyAutomatic,
                ..n
            })
            .unwrap(),
        )
        .unwrap();
        assert_eq!(back.plugs_first, PlugsFirst::OnlyAutomatic);
    }

    #[test]
    fn schemes_have_defaults() {
        let g = Generation::default();
        assert!(g.combine && !g.only_complete);
        let n: Numbering = toml::from_str("format = \"SourceTarget\"").unwrap();
        assert_eq!(n.separator, "/");
        assert_eq!(n.format, Format::SourceTarget);
    }

    #[test]
    fn a_line_across_a_segment() {
        let (a, b) = across(Point::new(10.0, 0.0), Point::new(10.0, 20.0));
        assert_eq!((a.y, b.y), (10.0, 10.0));
        assert!(a.x < 10.0 && b.x > 10.0);
    }
}
