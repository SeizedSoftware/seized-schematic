//! Terminals and terminal strips (T4.14, ADR-0039; spec TRM-001…009, TRM-022…027).
//!
//! A terminal is a function whose definition reports as a terminal; a terminal strip is a
//! device: the terminals of one DT, with or without a strip definition (a function whose
//! definition reports as the strip's definition). Nothing about a strip is stored apart from
//! its functions: its order, its independent areas and its multi-level terminals are read
//! from the terminals' device positions, sort codes, designations, levels and main flags.

use std::cmp::Ordering;

use crate::command::Change;
use crate::device_tag::Completion;
use crate::function::{self, Function};
use crate::function_definitions::ReportRole;
use crate::object::{Document, Object, ObjectId};
use crate::value::Value;

/// The terminal designation: the terminal within its strip (`X1:5` is designation 5).
pub const DESIGNATION_KEY: &str = "terminal_pin_designation";
/// 0 for a simple terminal; the level of a multi-level terminal, 1 the lowest (TRM-007).
pub const LEVEL_KEY: &str = "level";
/// The device position: the terminal device's place in the strip (TRM-004).
pub const POSITION_KEY: &str = "terminal_device_position";
/// The sort code: the terminal's place within its device (TRM-004).
pub const SORT_KEY: &str = "sort_code_terminal_pin";
/// Feed-through, isolating, switching, diode … (TRM-003).
pub const CATEGORY_KEY: &str = "terminal_category";
/// Duplicate designations are no error at this terminal (TRM-003).
pub const ALLOW_SAME_KEY: &str = "allow_same_designations";
/// On the strip definition: the strip is one area, main terminals act as auxiliary (TRM-005).
pub const NO_MAIN_KEY: &str = "do_not_use_main_terminals";
/// On the strip definition: the levels of a multi-level terminal may share a designation
/// (TRM-008).
pub const MULTI_SAME_KEY: &str = "terminal_strips_allow_same_designations_within_multi_level";
/// Targets one terminal manages at most, wiring and jumpers together (TRM-001).
pub const MAX_TARGETS: usize = 32;

/// The terminal categories (TRM-003), by code.
pub const CATEGORIES: [&str; 10] = [
    "Undefined",
    "Feed-through terminal",
    "Isolating terminal",
    "Switching terminal",
    "Diode terminal",
    "Fuse terminal",
    "Test terminal",
    "Potential terminal",
    "Resistance terminal",
    "Thermocouple terminal",
];

fn role(o: &Object) -> Option<ReportRole> {
    (o.class == function::CLASS)
        .then(|| Function(o).definition().map(|d| d.report))
        .flatten()
}

/// Whether `o` is a terminal.
pub fn is_terminal(o: &Object) -> bool {
    role(o) == Some(ReportRole::Terminal)
}

/// Whether `o` is a terminal strip definition.
pub fn is_strip_definition(o: &Object) -> bool {
    role(o) == Some(ReportRole::TerminalStrip)
}

fn int(o: &Object, key: &str) -> i64 {
    match o.get(key) {
        Some(Value::Int(v)) => *v,
        Some(Value::Text(t)) => t.trim().parse().unwrap_or(0),
        _ => 0,
    }
}

/// Device positions and sort codes are text properties holding numbers.
fn number(n: i64) -> Value {
    Value::Text(n.to_string())
}

fn flag(o: &Object, key: &str) -> bool {
    matches!(o.get(key), Some(Value::Bool(true)))
}

pub fn designation(o: &Object) -> &str {
    o.text(DESIGNATION_KEY)
}

pub fn level(o: &Object) -> i64 {
    int(o, LEVEL_KEY)
}

pub fn position(o: &Object) -> i64 {
    int(o, POSITION_KEY)
}

pub fn sort_code(o: &Object) -> i64 {
    int(o, SORT_KEY)
}

/// Whether terminal `o` is a main terminal: new terminals are, until unticked (TRM-005).
pub fn is_main(o: &Object) -> bool {
    !matches!(o.get(function::MAIN_TERMINAL_KEY), Some(Value::Bool(false)))
}

/// Which points of function `o` are internal, point by point (TRM-016): as its connection
/// point logic says when it marks any point internal; otherwise, for a placed terminal, the
/// points above its middle are internal and the others external (targets below the
/// terminal are external, above internal). Other functions without internal points have
/// none.
pub fn internal_sides(doc: &Document, o: &Object) -> Vec<bool> {
    let logic = Function(o).logic();
    if logic.iter().any(|l| l.internal) || !is_terminal(o) {
        return logic.iter().map(|l| l.internal).collect();
    }
    let points = crate::connection::object_points(doc, o);
    let (lo, hi) = points.iter().fold((f64::MAX, f64::MIN), |(lo, hi), p| {
        (lo.min(p.at.y), hi.max(p.at.y))
    });
    let middle = (lo + hi) / 2.0;
    (1..=logic.len())
        .map(|n| {
            points
                .iter()
                .find(|p| p.point == n)
                .is_some_and(|p| hi - lo > 1e-9 && p.at.y > middle)
        })
        .collect()
}

/// Whether single-line terminal `o` stands for its whole strip (FLU-005): it has the strip's
/// designation only, and is no terminal of it.
pub fn stands_for_strip(o: &Object) -> bool {
    is_terminal(o)
        && Function(o).representation() == function::Representation::SingleLine
        && designation(o).is_empty()
}

/// A terminal strip: the functions of one DT (TRM-001, TRM-002).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Strip {
    /// The full DT every function of the strip shares.
    pub key: String,
    pub definition: Option<ObjectId>,
    /// Its terminals in strip order (TRM-004).
    pub terminals: Vec<ObjectId>,
}

/// The order of terminals in a strip (TRM-004): device position, then sort code, then
/// designation (numbers by value); unset positions and sort codes (0) after set ones.
pub fn compare(a: &Object, b: &Object) -> Ordering {
    let key = |v: i64| if v == 0 { i64::MAX } else { v };
    key(position(a))
        .cmp(&key(position(b)))
        .then(key(sort_code(a)).cmp(&key(sort_code(b))))
        .then_with(|| {
            crate::page::NaturalKey::new(designation(a))
                .cmp(&crate::page::NaturalKey::new(designation(b)))
        })
        .then(a.id.cmp(&b.id))
}

/// Every terminal strip of the project, by DT (placed and unplaced functions), in DT order.
pub fn strips(doc: &Document, c: &Completion) -> Vec<Strip> {
    let mut by_key: std::collections::BTreeMap<String, Strip> = Default::default();
    for o in doc.of_class(function::CLASS) {
        let terminal = is_terminal(o);
        if !terminal && !is_strip_definition(o) {
            continue;
        }
        if !Function(o).is_logical() || stands_for_strip(o) {
            continue;
        }
        let key = Function(o).device_key(c);
        let s = by_key.entry(key.clone()).or_insert_with(|| Strip {
            key,
            definition: None,
            terminals: Vec::new(),
        });
        if terminal {
            s.terminals.push(o.id);
        } else if s.definition.is_none() {
            s.definition = Some(o.id);
        }
    }
    let mut v: Vec<Strip> = by_key.into_values().collect();
    for s in &mut v {
        sort(doc, &mut s.terminals);
    }
    v
}

/// The strip `f` (a terminal or strip definition) belongs to.
pub fn strip_of(doc: &Document, f: ObjectId, c: &Completion) -> Option<Strip> {
    let o = doc.get(f)?;
    let key = Function(o).device_key(c);
    strips(doc, c).into_iter().find(|s| s.key == key)
}

/// Sorts `terminals` in strip order.
pub fn sort(doc: &Document, terminals: &mut [ObjectId]) {
    terminals.sort_by(|a, b| match (doc.get(*a), doc.get(*b)) {
        (Some(x), Some(y)) => compare(x, y),
        _ => a.cmp(b),
    });
}

/// Whether the strip uses its main terminals to split it into areas (TRM-005).
fn uses_main_terminals(doc: &Document, s: &Strip) -> bool {
    !s.definition
        .and_then(|d| doc.get(d))
        .is_some_and(|d| flag(d, NO_MAIN_KEY))
}

/// The independent areas of strip `s` (TRM-005): from each main terminal up to the next;
/// terminals before the first main terminal form the first area, the strip definition's.
/// With "do not use main terminals" the whole strip is one area.
pub fn areas(doc: &Document, s: &Strip) -> Vec<Vec<ObjectId>> {
    if !uses_main_terminals(doc, s) {
        return vec![s.terminals.clone()];
    }
    let mut out: Vec<Vec<ObjectId>> = Vec::new();
    for id in &s.terminals {
        let main = doc.get(*id).is_some_and(is_main);
        match out.last_mut() {
            Some(area) if !main => area.push(*id),
            _ => out.push(vec![*id]),
        }
    }
    out
}

/// The multi-level terminals of strip `s` (TRM-007): runs of consecutive terminals with
/// levels above 0 that share their device position, strictly rising or falling in level,
/// within one area. Single terminals are left out.
pub fn multi_level(doc: &Document, s: &Strip) -> Vec<Vec<ObjectId>> {
    let mut out = Vec::new();
    for area in areas(doc, s) {
        let mut run: Vec<&Object> = Vec::new();
        let flush = |run: &mut Vec<&Object>, out: &mut Vec<Vec<ObjectId>>| {
            if run.len() > 1 {
                out.push(run.iter().map(|o| o.id).collect());
            }
            run.clear();
        };
        for o in area.iter().filter_map(|id| doc.get(*id)) {
            let continues = run.last().is_some_and(|last| {
                let (l0, l1) = (level(last), level(o));
                // The second member decides the direction; later ones keep it.
                let direction_kept = match run.as_slice() {
                    [a, b, ..] if level(b) > level(a) => l1 > l0,
                    [_, _, ..] => l1 < l0,
                    _ => l1 != l0,
                };
                l1 > 0 && position(last) == position(o) && direction_kept
            });
            if !continues {
                flush(&mut run, &mut out);
            }
            if level(o) > 0 {
                run.push(o);
            }
        }
        flush(&mut run, &mut out);
    }
    out
}

/// The changes giving `new` terminals of strip `s` a device position and sort code where
/// the strip needs them (TRM-004): only when a terminal of the strip has one already, so the
/// new ones go to the end and the existing order stays. Each new terminal starts a device
/// of its own (the next position), except members of one multi-level terminal, `together`,
/// which share theirs.
pub fn assign_positions(
    doc: &Document,
    s: &Strip,
    new: &[ObjectId],
    together: &[Vec<ObjectId>],
) -> Vec<Change> {
    let old: Vec<&Object> = s
        .terminals
        .iter()
        .filter(|id| !new.contains(id))
        .filter_map(|id| doc.get(*id))
        .collect();
    let needed = old.iter().any(|o| position(o) != 0 || sort_code(o) != 0);
    if !needed {
        return Vec::new();
    }
    let mut next_position = old.iter().map(|o| position(o)).max().unwrap_or(0);
    let mut next_sort = old.iter().map(|o| sort_code(o)).max().unwrap_or(0);
    let mut out = Vec::new();
    let mut done: Vec<ObjectId> = Vec::new();
    for id in new {
        if done.contains(id) {
            continue;
        }
        let group: Vec<ObjectId> = together
            .iter()
            .find(|g| g.contains(id))
            .cloned()
            .unwrap_or_else(|| vec![*id]);
        next_position += 1;
        for member in group {
            next_sort += 1;
            out.push(Change::set(member, POSITION_KEY, number(next_position)));
            out.push(Change::set(member, SORT_KEY, number(next_sort)));
            done.push(member);
        }
    }
    out
}

/// The positions new terminals `new` of the strip with DT `blocks` take (TRM-004): at the
/// end of a strip already sorted, none otherwise (or for a strip not there yet).
pub fn positions_for_new(
    doc: &Document,
    blocks: &[(crate::identifier::Block, String)],
    new: &[ObjectId],
    c: &Completion,
) -> Vec<Change> {
    let Some(strip) = strips(doc, c).into_iter().find(|s| {
        s.terminals
            .iter()
            .chain(&s.definition)
            .filter_map(|id| doc.get(*id))
            .any(|o| crate::device_tag::blocks_of(o) == blocks)
    }) else {
        return Vec::new();
    };
    assign_positions(doc, &strip, new, &[])
}

/// The positions pasted terminals take (TRM-004): each copy, with the DT `pending` changes
/// give it, goes to the end of the sorted strip of that DT among the other terminals.
pub fn positions_for_pasted(
    doc: &Document,
    copies: &[ObjectId],
    pending: &[Change],
    c: &Completion,
) -> Vec<Change> {
    let blocks = |o: &Object| -> Vec<(crate::identifier::Block, String)> {
        crate::device_tag::blocks_of(o)
            .into_iter()
            .map(|(b, v)| {
                let pending_value = pending.iter().rev().find_map(|ch| match ch {
                    Change::SetProp {
                        id,
                        key,
                        slot: 0,
                        value,
                    } if *id == o.id && key == b.key() => Some(
                        value
                            .as_ref()
                            .and_then(Value::as_text)
                            .unwrap_or("")
                            .to_string(),
                    ),
                    _ => None,
                });
                (b, pending_value.unwrap_or(v))
            })
            .collect()
    };
    let pasted: Vec<&Object> = copies
        .iter()
        .filter_map(|id| doc.get(*id))
        .filter(|o| is_terminal(o))
        .collect();
    let mut out = Vec::new();
    let mut done: Vec<ObjectId> = Vec::new();
    for o in &pasted {
        if done.contains(&o.id) {
            continue;
        }
        let want = blocks(o);
        let group: Vec<ObjectId> = pasted
            .iter()
            .filter(|x| blocks(x) == want)
            .map(|x| x.id)
            .collect();
        done.extend(&group);
        let strip = strips(doc, c).into_iter().find(|s| {
            s.terminals
                .iter()
                .filter(|t| !copies.contains(t))
                .filter_map(|t| doc.get(*t))
                .any(|t| crate::device_tag::blocks_of(t) == want)
        });
        if let Some(mut strip) = strip {
            strip.terminals.retain(|t| !copies.contains(t));
            out.extend(assign_positions(doc, &strip, &group, &[]));
        }
    }
    out
}

/// "Generate multi-level terminal(s)" (TRM-007): the selected terminals of strip `s`, in
/// strip order, grouped `levels` at a time (all of them with none); each group shares the
/// device position of its first, gets levels from its size down to 1 where unset, the
/// highest level as its main terminal and the others auxiliary. Terminals left over stay as
/// they are.
pub fn generate_multi_level(
    doc: &Document,
    s: &Strip,
    selected: &[ObjectId],
    levels: Option<usize>,
) -> Result<Vec<Change>, String> {
    if !uses_main_terminals(doc, s) {
        return Err("The strip does not use main terminals".into());
    }
    let chosen: Vec<&Object> = s
        .terminals
        .iter()
        .filter(|id| selected.contains(id))
        .filter_map(|id| doc.get(*id))
        .collect();
    let n = levels.unwrap_or(chosen.len());
    if n < 2 {
        return Err("A multi-level terminal has at least two levels".into());
    }
    let mut out = Vec::new();
    let mut next_position = s
        .terminals
        .iter()
        .filter_map(|id| doc.get(*id))
        .map(position)
        .max()
        .unwrap_or(0);
    for group in chosen.chunks(n).filter(|g| g.len() == n) {
        let position_of = match position(group[0]) {
            0 => {
                next_position += 1;
                next_position
            }
            p => p,
        };
        let filled = group.iter().all(|o| level(o) > 0);
        for (k, o) in group.iter().enumerate() {
            // Descending levels where not already filled: the first is the highest.
            let lvl = if filled { level(o) } else { (n - k) as i64 };
            let highest = if filled {
                group.iter().map(|x| level(x)).max().unwrap_or(0)
            } else {
                n as i64
            };
            out.push(Change::set(o.id, POSITION_KEY, number(position_of)));
            out.push(Change::set(o.id, LEVEL_KEY, Value::Int(lvl)));
            out.push(Change::set(
                o.id,
                function::MAIN_TERMINAL_KEY,
                Value::Bool(lvl == highest),
            ));
        }
    }
    Ok(out)
}

/// "Disconnect multi-level terminals" (TRM-007): the selected terminals become simple ones
/// with a device position of their own each, main terminals again.
pub fn disconnect_multi_level(doc: &Document, s: &Strip, selected: &[ObjectId]) -> Vec<Change> {
    let mut next = s
        .terminals
        .iter()
        .filter_map(|id| doc.get(*id))
        .map(position)
        .max()
        .unwrap_or(0);
    let mut out = Vec::new();
    for id in s.terminals.iter().filter(|id| selected.contains(id)) {
        let Some(o) = doc.get(*id) else { continue };
        out.push(Change::set(*id, LEVEL_KEY, Value::Int(0)));
        out.push(Change::set(
            *id,
            function::MAIN_TERMINAL_KEY,
            Value::Bool(true),
        ));
        if position(o) != 0 {
            next += 1;
            out.push(Change::set(*id, POSITION_KEY, number(next)));
        }
    }
    out
}

/// The designations of a multi-level terminal numbered with counter value `n` (TRM-008):
/// with "allow same designations within multi-level terminals" every level gets `n`, with
/// its own letters kept when `keep_letters` (3, 4+, 5- become 1, 1+, 1-); otherwise each
/// level the next number from `n` on.
pub fn multi_level_designations(
    old: &[&str],
    n: u64,
    same: bool,
    keep_letters: bool,
) -> Vec<String> {
    old.iter()
        .enumerate()
        .map(|(k, d)| {
            let number = if same { n } else { n + k as u64 };
            let letters: String = if keep_letters {
                d.chars().filter(|c| !c.is_ascii_digit()).collect()
            } else {
                String::new()
            };
            format!("{number}{letters}")
        })
        .collect()
}

/// The terminal a new terminal of `definition` placed at `at` on `page` would adopt its DT
/// from (TRM-022): the nearest terminal with a DT in the DT adoption search direction.
pub fn strip_along<'a>(
    doc: &'a Document,
    page: ObjectId,
    at: seized_geom::Point,
    definition: &str,
) -> Option<&'a Object> {
    let mut probe = Object::new(function::CLASS);
    probe.parent = Some(page);
    probe
        .props
        .insert_raw(function::DEFINITION_KEY, 0, Value::Text(definition.into()));
    probe.props.insert_raw(
        crate::graphics::GEOMETRY_KEY,
        0,
        Value::Shape(seized_geom::Shape::Point { at }),
    );
    // TRM-039: a pin joins the plug of the pin along it the same way.
    let same: fn(&Object) -> bool = if is_terminal(&probe) {
        is_terminal
    } else if crate::plug::is_pin(&probe) {
        crate::plug::is_pin
    } else {
        return None;
    };
    crate::adoption::source(doc, &probe, &Default::default()).filter(|o| same(o))
}

/// `X1:5` typed as a displayed DT (TRM-026): the DT before the colon, the designation after.
pub fn split_designation(displayed: &str) -> (&str, Option<&str>) {
    match displayed.split_once(':') {
        Some((dt, d)) => (dt.trim(), Some(d.trim())),
        None => (displayed, None),
    }
}

/// The connections ending at point `point` (1-based) of function `f`: its targets.
pub fn targets(doc: &Document, f: ObjectId, point: usize) -> usize {
    let end = crate::connection::End { function: f, point };
    crate::connection::connections(doc)
        .filter(|c| c.source() == Some(end) || c.target() == Some(end))
        .count()
}

/// The check messages of the terminals (TRM-001, TRM-003, TRM-007, TRM-009): more targets
/// than a point or the terminal allows; designations used twice in a strip, unless the
/// terminals allow it (or the levels of one multi-level terminal may share theirs); a
/// multi-level terminal without exactly one main terminal; a terminal of several points
/// (a potential terminal) without point designations. A terminal placed twice in one
/// representation type shows as its designation used twice.
pub fn issues(doc: &Document, c: &Completion) -> Vec<crate::check::Issue> {
    use crate::check::{Issue, numbers as n};
    let mut out = Vec::new();
    for s in strips(doc, c) {
        let def = s.definition.and_then(|d| doc.get(d));
        let multi = multi_level(doc, &s);
        let multi_same = def.is_some_and(|d| flag(d, MULTI_SAME_KEY));
        let mut seen: Vec<(String, ObjectId)> = Vec::new();
        for o in s.terminals.iter().filter_map(|id| doc.get(*id)) {
            let f = Function(o);
            let d = designation(o);
            let name = format!("{}:{d}", s.key);
            // TRM-001: targets per point and per terminal.
            let logic = f.logic();
            let mut total = 0;
            for (k, l) in logic.iter().enumerate() {
                let n = targets(doc, o.id, k + 1);
                total += n;
                if l.targets > 0 && n > usize::from(l.targets) {
                    out.push(Issue::new(
                        o.id,
                        n::TERMINAL_POINT_TARGETS,
                        [
                            name.clone(),
                            (k + 1).to_string(),
                            n.to_string(),
                            l.targets.to_string(),
                        ],
                    ));
                }
            }
            if total > MAX_TARGETS {
                out.push(Issue::new(
                    o.id,
                    n::TERMINAL_TARGETS,
                    [name.clone(), total.to_string(), MAX_TARGETS.to_string()],
                ));
            }
            // TRM-009: a potential terminal needs its points designated.
            if logic.len() > 2 {
                let missing = (1..=logic.len()).any(|k| {
                    o.props
                        .get(crate::symbol::POINT_DESIGNATION, k as u16)
                        .and_then(Value::as_text)
                        .is_none_or(str::is_empty)
                });
                if missing {
                    out.push(Issue::new(
                        o.id,
                        n::TERMINAL_POINT_DESIGNATIONS,
                        [name.clone()],
                    ));
                }
            }
            // TRM-003: duplicate designations.
            if d.is_empty() || flag(o, ALLOW_SAME_KEY) {
                continue;
            }
            let group_of = |id: ObjectId| multi.iter().position(|g| g.contains(&id));
            if let Some((_, other)) = seen.iter().find(|(x, _)| x == d) {
                let same_device =
                    multi_same && group_of(*other).is_some() && group_of(*other) == group_of(o.id);
                let allowed = doc.get(*other).is_some_and(|x| flag(x, ALLOW_SAME_KEY));
                if !same_device && !allowed {
                    out.push(
                        Issue::new(o.id, n::TERMINAL_DUPLICATE, [name.clone()]).with([*other]),
                    );
                }
            } else {
                seen.push((d.to_string(), o.id));
            }
        }
        // TRM-007: exactly one main terminal per multi-level terminal.
        if uses_main_terminals(doc, &s) {
            for g in &multi {
                let mains = g
                    .iter()
                    .filter_map(|id| doc.get(*id))
                    .filter(|o| is_main(o))
                    .count();
                let Some(first) = g.first().and_then(|id| doc.get(*id)) else {
                    continue;
                };
                let name = designation(first).to_string();
                if mains != 1 {
                    out.push(
                        Issue::new(
                            first.id,
                            n::TERMINAL_MAIN_COUNT,
                            [name, s.key.clone(), mains.to_string()],
                        )
                        .with(g.iter().copied()),
                    );
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Session;
    use crate::identifier::Block;
    use crate::props::PropertyRegistry;

    fn def(role: ReportRole, points: usize) -> String {
        crate::function_definitions::library()
            .definitions
            .iter()
            .find(|d| d.report == role && !d.deprecated && d.point_count() == Some(points))
            .unwrap()
            .key
            .clone()
    }

    fn session() -> Session {
        let root = Object::new(crate::props::class::PROJECT);
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        s.commit_system("root", vec![Change::Insert(root)]).unwrap();
        s
    }

    /// An unplaced terminal of strip X1 with `designation` and extra properties.
    fn terminal(s: &mut Session, designation: &str, props: &[(&str, Value)]) -> ObjectId {
        let mut o = Object::new(function::CLASS);
        o.props.insert_raw(
            function::DEFINITION_KEY,
            0,
            Value::Text(def(ReportRole::Terminal, 2)),
        );
        o.props
            .insert_raw(Block::Device.key(), 0, Value::Text("X1".into()));
        o.props
            .insert_raw(DESIGNATION_KEY, 0, Value::Text(designation.into()));
        for (k, v) in props {
            o.props.insert_raw(k, 0, v.clone());
        }
        let id = o.id;
        s.commit("terminal", vec![Change::Insert(o)]).unwrap();
        id
    }

    fn names(doc: &Document, ids: &[ObjectId]) -> Vec<String> {
        ids.iter()
            .map(|id| designation(doc.get(*id).unwrap()).to_string())
            .collect()
    }

    fn the_strip(s: &Session) -> Strip {
        let all = strips(&s.doc, &Completion::default());
        assert_eq!(all.len(), 1);
        all.into_iter().next().unwrap()
    }

    #[test]
    fn order_and_independent_areas() {
        // TRM-004: device position, sort code, then designation; TRM-005 acceptance: main
        // terminals 3 and 6 split 1–7 into {1, 2}, {3, 4, 5}, {6, 7}.
        let mut s = session();
        for k in [7, 10, 1, 2, 3, 4, 5, 6] {
            let main = matches!(k, 3 | 6);
            if k == 10 {
                continue;
            }
            terminal(
                &mut s,
                &k.to_string(),
                &[(function::MAIN_TERMINAL_KEY, Value::Bool(main))],
            );
        }
        let strip = the_strip(&s);
        assert_eq!(
            names(&s.doc, &strip.terminals),
            ["1", "2", "3", "4", "5", "6", "7"]
        );
        let areas: Vec<Vec<String>> = areas(&s.doc, &strip)
            .iter()
            .map(|a| names(&s.doc, a))
            .collect();
        assert_eq!(areas, [vec!["1", "2"], vec!["3", "4", "5"], vec!["6", "7"]]);
        // Device positions beat designations.
        let mut s = session();
        terminal(&mut s, "1", &[(POSITION_KEY, number(2))]);
        terminal(&mut s, "2", &[(POSITION_KEY, number(1))]);
        assert_eq!(names(&s.doc, &the_strip(&s).terminals), ["2", "1"]);
    }

    #[test]
    fn positions_are_assigned_only_when_needed() {
        // TRM-004 acceptance: in a sorted strip a pasted terminal goes to the end, the order
        // unchanged; in a strip without positions none are given.
        let mut s = session();
        terminal(&mut s, "5", &[]);
        let plain = terminal(&mut s, "1", &[]);
        let strip = the_strip(&s);
        assert!(assign_positions(&s.doc, &strip, &[plain], &[]).is_empty());
        let mut s = session();
        terminal(
            &mut s,
            "5",
            &[(POSITION_KEY, number(1)), (SORT_KEY, number(1))],
        );
        terminal(
            &mut s,
            "6",
            &[(POSITION_KEY, number(2)), (SORT_KEY, number(2))],
        );
        let pasted = terminal(&mut s, "1", &[]);
        let strip = the_strip(&s);
        let ch = assign_positions(&s.doc, &strip, &[pasted], &[]);
        s.commit("positions", ch).unwrap();
        assert_eq!(names(&s.doc, &the_strip(&s).terminals), ["5", "6", "1"]);
    }

    #[test]
    fn pasted_terminals_go_to_the_end_of_their_strip() {
        // TRM-004 acceptance: in a sorted strip a pasted terminal lands at the end; a copy
        // the paste renames into another strip is left to that strip.
        let mut s = session();
        terminal(
            &mut s,
            "5",
            &[(POSITION_KEY, number(1)), (SORT_KEY, number(1))],
        );
        terminal(
            &mut s,
            "6",
            &[(POSITION_KEY, number(2)), (SORT_KEY, number(2))],
        );
        let copy = terminal(&mut s, "1", &[]);
        let ch = positions_for_pasted(&s.doc, &[copy], &[], &Completion::default());
        s.commit("paste", ch).unwrap();
        assert_eq!(names(&s.doc, &the_strip(&s).terminals), ["5", "6", "1"]);
        let other = terminal(&mut s, "2", &[]);
        let renamed = vec![Change::set(
            other,
            Block::Device.key(),
            Value::Text("X9".into()),
        )];
        assert!(
            positions_for_pasted(&s.doc, &[other], &renamed, &Completion::default()).is_empty()
        );
    }

    #[test]
    fn multi_level_terminals_are_generated_and_found() {
        // TRM-007 acceptance: eight terminals, three levels: two three-level terminals and
        // two loose ones; the highest level is the main terminal.
        let mut s = session();
        let ids: Vec<ObjectId> = (1..=8)
            .map(|k| terminal(&mut s, &k.to_string(), &[]))
            .collect();
        let strip = the_strip(&s);
        let ch = generate_multi_level(&s.doc, &strip, &ids, Some(3)).unwrap();
        s.commit("multi", ch).unwrap();
        let strip = the_strip(&s);
        let groups = multi_level(&s.doc, &strip);
        assert_eq!(groups.len(), 2);
        assert!(groups.iter().all(|g| g.len() == 3));
        let first = s.doc.get(groups[0][0]).unwrap();
        assert_eq!(level(first), 3);
        assert!(is_main(first));
        assert!(!is_main(s.doc.get(groups[0][1]).unwrap()));
        assert!(issues(&s.doc, &Completion::default()).is_empty());
        let ch = disconnect_multi_level(&s.doc, &strip, &groups[1]);
        s.commit("split", ch).unwrap();
        assert_eq!(multi_level(&s.doc, &the_strip(&s)).len(), 1);
        // TRM-008 acceptance: 3, 4+, 5- with same designations and kept letters.
        assert_eq!(
            multi_level_designations(&["3", "4+", "5-"], 1, true, true),
            ["1", "1+", "1-"]
        );
        assert_eq!(
            multi_level_designations(&["3", "4", "5"], 1, false, false),
            ["1", "2", "3"]
        );
    }

    #[test]
    fn duplicate_designations_and_the_colon_rule() {
        // TRM-003 acceptance: two terminals 5 give a message unless "allow same
        // designations" is set; TRM-026 acceptance: X1:5 is DT X1 and designation 5.
        let mut s = session();
        terminal(&mut s, "5", &[]);
        let second = terminal(&mut s, "5", &[]);
        let m = issues(&s.doc, &Completion::default());
        assert_eq!(m.len(), 1, "{m:?}");
        s.commit(
            "allow",
            vec![Change::set(second, ALLOW_SAME_KEY, Value::Bool(true))],
        )
        .unwrap();
        assert!(issues(&s.doc, &Completion::default()).is_empty());
        assert_eq!(split_designation("X1:5"), ("X1", Some("5")));
        assert_eq!(split_designation("X1"), ("X1", None));
    }

    #[test]
    fn strip_definitions_belong_to_their_strip() {
        // TRM-001: strips with and without definitions, terminals with and without strips.
        let mut s = session();
        terminal(&mut s, "1", &[]);
        let mut d = Object::new(function::CLASS);
        d.props.insert_raw(
            function::DEFINITION_KEY,
            0,
            Value::Text(
                crate::function_definitions::library()
                    .definitions
                    .iter()
                    .find(|x| x.report == ReportRole::TerminalStrip)
                    .unwrap()
                    .key
                    .clone(),
            ),
        );
        d.props
            .insert_raw(Block::Device.key(), 0, Value::Text("X1".into()));
        let did = d.id;
        s.commit("definition", vec![Change::Insert(d)]).unwrap();
        let strip = the_strip(&s);
        assert_eq!(strip.definition, Some(did));
        assert_eq!(strip.terminals.len(), 1);
        // "Do not use main terminals": one area.
        terminal(
            &mut s,
            "2",
            &[(function::MAIN_TERMINAL_KEY, Value::Bool(true))],
        );
        s.commit(
            "no main",
            vec![Change::set(did, NO_MAIN_KEY, Value::Bool(true))],
        )
        .unwrap();
        assert_eq!(areas(&s.doc, &the_strip(&s)).len(), 1);
    }

    #[test]
    fn terminal_targets_mark_cable_connections() {
        // CON-028, TRM-027: a terminal point marked as a cable connection point makes its
        // connection a cable connection.
        use crate::point_logic::Field;
        use crate::symbol::VariantName;
        use crate::symbol_starter;
        use seized_geom::pt;
        let root = Object::new(crate::props::class::PROJECT);
        let root_id = root.id;
        let mut doc = Document::new();
        doc.insert(root.clone());
        let mut changes = vec![Change::Insert(root)];
        let (_, c) =
            crate::project_symbols::add(&doc, root_id, &symbol_starter::library()).unwrap();
        changes.extend(c);
        let mut page = Object::new(crate::props::class::PAGE);
        page.parent = Some(root_id);
        let page_id = page.id;
        changes.push(Change::Insert(page));
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        s.commit_system("setup", changes).unwrap();
        let place = |s: &mut Session, number: u32, y: f64| {
            let sym = crate::component::symbol(&s.doc, symbol_starter::NAME, number).unwrap();
            let (id, c) = crate::component::place(
                &s.doc,
                page_id,
                symbol_starter::NAME,
                &sym,
                VariantName::A,
                pt(20.0, y),
                &Default::default(),
            )
            .unwrap();
            s.commit("place", c).unwrap();
            id
        };
        place(&mut s, 1, 100.0);
        let x1 = place(&mut s, 23, 60.0);
        assert!(is_terminal(s.doc.get(x1).unwrap()));
        let cable = |s: &Session| {
            crate::connection::connections(&s.doc).next().map(|c| {
                matches!(
                    c.0.get(crate::connection::CABLE_CONNECTION_KEY),
                    Some(Value::Bool(true))
                )
            })
        };
        assert_eq!(cable(&s), Some(false));
        let ch: Vec<Change> = [1u16, 2]
            .into_iter()
            .map(|slot| Change::SetProp {
                id: x1,
                key: function::override_key(Field::Cable).into(),
                slot,
                value: Some(Value::Bool(true)),
            })
            .collect();
        s.commit("cable", ch).unwrap();
        let ch = crate::connection::regenerate(&s.doc, &s.connections);
        s.commit_system("update", ch).unwrap();
        assert_eq!(cable(&s), Some(true));
    }

    #[test]
    fn a_terminal_placed_along_a_strip_joins_it() {
        // TRM-022 acceptance: a terminal placed next to -X1 in the search direction takes
        // its DT; one placed elsewhere starts a strip of its own.
        use crate::symbol::VariantName;
        use crate::symbol_starter;
        use seized_geom::pt;
        let root = Object::new(crate::props::class::PROJECT);
        let root_id = root.id;
        let mut doc = Document::new();
        doc.insert(root.clone());
        let mut changes = vec![Change::Insert(root)];
        let (_, c) =
            crate::project_symbols::add(&doc, root_id, &symbol_starter::library()).unwrap();
        changes.extend(c);
        let mut page = Object::new(crate::props::class::PAGE);
        page.parent = Some(root_id);
        let page_id = page.id;
        changes.push(Change::Insert(page));
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        s.commit_system("setup", changes).unwrap();
        let c = Completion::default();
        let place = |s: &mut Session, x: f64, y: f64| {
            let sym = crate::component::symbol(&s.doc, symbol_starter::NAME, 23).unwrap();
            let (id, ch) = crate::component::place(
                &s.doc,
                page_id,
                symbol_starter::NAME,
                &sym,
                VariantName::A,
                pt(x, y),
                &c,
            )
            .unwrap();
            s.commit("place", ch).unwrap();
            id
        };
        let first = place(&mut s, 20.0, 100.0);
        let beside = place(&mut s, 60.0, 100.0);
        let elsewhere = place(&mut s, 20.0, 40.0);
        let key = |id| Function(s.doc.get(id).unwrap()).device_key(&c);
        assert!(!key(first).is_empty());
        assert_eq!(key(beside), key(first), "joined the strip");
        assert_ne!(key(elsewhere), key(first), "a strip of its own");
        assert!(crate::adoption::adopts(
            &s.doc,
            s.doc.get(beside).unwrap(),
            &Default::default()
        ));
    }

    #[test]
    fn new_terminals_are_numbered_in_their_strip() {
        // NUM-023: new terminals take the next designation of their strip; a PE terminal
        // keeps none; with sort codes in the strip a new terminal takes the next one.
        use crate::symbol::VariantName;
        use crate::symbol_starter;
        use seized_geom::pt;
        let root = Object::new(crate::props::class::PROJECT);
        let root_id = root.id;
        let mut doc = Document::new();
        doc.insert(root.clone());
        let mut changes = vec![Change::Insert(root)];
        let (_, c) =
            crate::project_symbols::add(&doc, root_id, &symbol_starter::library()).unwrap();
        changes.extend(c);
        let mut page = Object::new(crate::props::class::PAGE);
        page.parent = Some(root_id);
        let page_id = page.id;
        changes.push(Change::Insert(page));
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        s.commit_system("setup", changes).unwrap();
        let c = Completion::default();
        let place = |s: &mut Session, number: u32, x: f64| {
            let sym = crate::component::symbol(&s.doc, symbol_starter::NAME, number).unwrap();
            let (id, ch) = crate::component::place(
                &s.doc,
                page_id,
                symbol_starter::NAME,
                &sym,
                VariantName::A,
                pt(x, 100.0),
                &c,
            )
            .unwrap();
            s.commit("place", ch).unwrap();
            id
        };
        let a = place(&mut s, 23, 20.0);
        let b = place(&mut s, 23, 40.0);
        let name = |s: &Session, id| designation(s.doc.get(id).unwrap()).to_string();
        assert_eq!((name(&s, a), name(&s, b)), ("1".into(), "2".into()));
        s.commit("sort", vec![Change::set(b, SORT_KEY, number(5))])
            .unwrap();
        let next = place(&mut s, 23, 60.0);
        assert_eq!(name(&s, next), "3");
        assert_eq!(sort_code(s.doc.get(next).unwrap()), 6);
        let pe = place(&mut s, 24, 80.0);
        assert_eq!(name(&s, pe), "", "PE terminals keep theirs");
    }
}
