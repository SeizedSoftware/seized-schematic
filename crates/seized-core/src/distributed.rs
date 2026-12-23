//! Distributed terminals (T4.16, ADR-0053; spec TRM-017…020, TRM-024): one terminal function
//! shown by several placed terminals, each with some of its connection points.
//!
//! Distributed terminals of one strip with one function definition, terminal designation,
//! level and distributed terminal index are associated: together they are one terminal.

use std::collections::BTreeMap;

use crate::command::Change;
use crate::device_tag::{Completion, blocks_of};
use crate::function::{self, Function};
use crate::object::{Document, Object, ObjectId};
use crate::page::NaturalKey;
use crate::terminal::{self, Strip};
use crate::value::Value;

/// The terminal is one of several showing one terminal function (TRM-017).
pub const FLAG_KEY: &str = "distributed_terminal";
/// Tells apart terminals of one designation (TRM-017).
pub const INDEX_KEY: &str = "distributed_terminal_index";
/// The project settings (TRM-019): the definition of new distributed terminals, from how
/// many designated points a terminal is placed distributed, whether associated ones are
/// connected automatically, and jumper optimization.
pub const DEFINITION_SETTING: &str = "project.terminals.distributed.definition";
pub const PLACING_FROM_SETTING: &str = "project.terminals.distributed.placing_from";
pub const CONNECT_SETTING: &str = "project.terminals.distributed.connect";
pub const OPTIMIZE_SETTING: &str = "project.terminals.distributed.jumper_optimization";
pub const PLACING_FROM: &[&str] = &["1", "2", "3", "4", "6", "8", "never"];

pub fn is_distributed(o: &Object) -> bool {
    terminal::is_terminal(o) && matches!(o.get(FLAG_KEY), Some(Value::Bool(true)))
}

/// The number of designated points from which a terminal is placed distributed (TRM-019),
/// from the setting's text; `None` for "never".
pub fn placing_from(text: &str) -> Option<usize> {
    text.trim().parse().ok()
}

/// The designated connection points of `o`: slot and designation.
fn designated(o: &Object) -> Vec<(u16, Value)> {
    o.props
        .iter()
        .filter(|(k, slot, v)| {
            *k == crate::symbol::POINT_DESIGNATION
                && *slot > 0
                && v.as_text().is_some_and(|t| !t.is_empty())
        })
        .map(|(_, slot, v)| (slot, v.clone()))
        .collect()
}

/// Terminal `o` as the distributed terminals it is placed as (TRM-024): one per designated
/// connection point, each holding that designation alone, the first a main terminal; `None`
/// when it is no terminal or has fewer designated points than `from`.
pub fn split(o: &Object, from: usize) -> Option<Vec<Object>> {
    let points = designated(o);
    if !terminal::is_terminal(o) || points.is_empty() || points.len() < from {
        return None;
    }
    Some(
        points
            .into_iter()
            .enumerate()
            .map(|(k, (_, d))| {
                let mut piece = Object::new(&o.class);
                piece.parent = o.parent;
                for (key, slot, v) in o.props.iter() {
                    if key != crate::symbol::POINT_DESIGNATION {
                        piece.props.insert_raw(key, slot, v.clone());
                    }
                }
                piece
                    .props
                    .insert_raw(crate::symbol::POINT_DESIGNATION, 1, d);
                piece.props.insert_raw(FLAG_KEY, 0, Value::Bool(true));
                piece
                    .props
                    .insert_raw(function::MAIN_TERMINAL_KEY, 0, Value::Bool(k == 0));
                if k > 0 {
                    piece
                        .props
                        .insert_raw(function::MAIN_KEY, 0, Value::Bool(false));
                }
                piece
            })
            .collect(),
    )
}

/// Generated device functions (`functions`, inserted by `changes`) with their terminals
/// split into distributed terminals where they reach `from` designated points (TRM-024:
/// inserting a terminal as a device). The order of `functions` is kept, each split
/// terminal's pieces in its place.
pub fn split_for_placing(
    functions: Vec<ObjectId>,
    changes: Vec<Change>,
    from: Option<usize>,
) -> (Vec<ObjectId>, Vec<Change>) {
    let Some(from) = from else {
        return (functions, changes);
    };
    let mut replaced: Vec<(ObjectId, Vec<ObjectId>)> = Vec::new();
    let mut out = Vec::new();
    for ch in changes {
        match ch {
            Change::Insert(o) if functions.contains(&o.id) => match split(&o, from) {
                Some(pieces) => {
                    replaced.push((o.id, pieces.iter().map(|p| p.id).collect()));
                    out.extend(pieces.into_iter().map(Change::Insert));
                }
                None => out.push(Change::Insert(o)),
            },
            other => out.push(other),
        }
    }
    let functions = functions
        .into_iter()
        .flat_map(|f| {
            replaced
                .iter()
                .find(|(id, _)| *id == f)
                .map_or_else(|| vec![f], |(_, p)| p.clone())
        })
        .collect();
    (functions, out)
}

/// What associates distributed terminals (TRM-017).
type Key = (
    String,
    Vec<(crate::identifier::Block, String)>,
    String,
    i64,
    String,
);

fn key(o: &Object) -> Key {
    (
        Function(o).definition_key().to_string(),
        blocks_of(o),
        terminal::designation(o).to_string(),
        terminal::level(o),
        o.text(INDEX_KEY).to_string(),
    )
}

/// The smallest connection point designation a distributed terminal holds, empty for none.
pub fn first_designation(o: &Object) -> String {
    let n = Function(o).point_count().max(1);
    (1..=n)
        .filter_map(|k| {
            o.props
                .get(crate::symbol::POINT_DESIGNATION, k as u16)
                .and_then(Value::as_text)
                .filter(|t| !t.is_empty())
                .map(str::to_string)
        })
        .min_by(|a, b| NaturalKey::new(a).cmp(&NaturalKey::new(b)))
        .unwrap_or_default()
}

fn by_designation(doc: &Document, ids: &mut [ObjectId]) {
    ids.sort_by(|a, b| {
        let (x, y) = (
            doc.get(*a).map(first_designation).unwrap_or_default(),
            doc.get(*b).map(first_designation).unwrap_or_default(),
        );
        // Terminals without a designation after those with one.
        (x.is_empty(), NaturalKey::new(&x))
            .cmp(&(y.is_empty(), NaturalKey::new(&y)))
            .then(a.cmp(b))
    });
}

/// The associated distributed terminals of the project, each group ordered by its smallest
/// connection point designation (TRM-017). Terminals without a designation are never
/// associated.
pub fn groups(doc: &Document) -> Vec<Vec<ObjectId>> {
    let mut by: BTreeMap<Key, Vec<ObjectId>> = BTreeMap::new();
    for o in doc.of_class(function::CLASS).filter(|o| is_distributed(o)) {
        if terminal::designation(o).is_empty() {
            continue;
        }
        by.entry(key(o)).or_default().push(o.id);
    }
    let mut out: Vec<Vec<ObjectId>> = by.into_values().collect();
    for g in &mut out {
        by_designation(doc, g);
    }
    out
}

/// The distributed terminals associated with `f`, itself included, in order.
pub fn group_of(doc: &Document, f: &Object) -> Vec<ObjectId> {
    if !is_distributed(f) || terminal::designation(f).is_empty() {
        return vec![f.id];
    }
    let k = key(f);
    let mut v: Vec<ObjectId> = doc
        .of_class(function::CLASS)
        .filter(|o| is_distributed(o) && key(o) == k)
        .map(|o| o.id)
        .collect();
    by_designation(doc, &mut v);
    v
}

/// The first of associated distributed terminals (TRM-017): the main terminal, else the one
/// with the smallest connection point designation.
pub fn first(doc: &Document, group: &[ObjectId]) -> Option<ObjectId> {
    group
        .iter()
        .copied()
        .find(|id| {
            doc.get(*id).is_some_and(|o| {
                matches!(o.get(function::MAIN_TERMINAL_KEY), Some(Value::Bool(true)))
            })
        })
        .or_else(|| group.first().copied())
}

/// The cross-references of distributed terminal `f` (TRM-017): the first refers to the
/// others, the others to the first.
pub fn references(doc: &Document, f: &Object) -> Vec<ObjectId> {
    let g = group_of(doc, f);
    if g.len() < 2 {
        return Vec::new();
    }
    match first(doc, &g) {
        Some(first) if first == f.id => g.into_iter().filter(|x| *x != f.id).collect(),
        Some(first) => vec![first],
        None => Vec::new(),
    }
}

/// The settings of the distributed terminals that the connection update reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Settings {
    pub connect: bool,
    pub optimize: bool,
}

impl Settings {
    pub fn from_settings(s: &crate::settings::Settings) -> Settings {
        Settings {
            connect: s.bool(CONNECT_SETTING),
            optimize: s.bool(OPTIMIZE_SETTING),
        }
    }
}

/// The check messages (TRM-019): with automatic connection off, associated distributed
/// terminals are not connected.
pub fn issues(doc: &Document, s: Settings) -> Vec<crate::check::Issue> {
    if s.connect {
        return Vec::new();
    }
    groups(doc)
        .iter()
        .filter(|g| g.len() > 1)
        .filter_map(|g| doc.get(g[0]))
        .map(|o| {
            crate::check::Issue::new(
                o.id,
                crate::check::numbers::DISTRIBUTED_UNCONNECTED,
                [terminal::designation(o).to_string()],
            )
        })
        .collect()
}

/// How "Optimize distributed terminals" runs (TRM-020).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Optimize {
    pub keep_designations: bool,
    pub keep_point_designations: bool,
    pub keep_index: bool,
    /// Mutually connected terminals moved next to each other first, by jumpers.
    pub combine: bool,
    /// PE and PEN terminals combined too.
    pub combine_pe: bool,
}

impl Default for Optimize {
    fn default() -> Self {
        Optimize {
            keep_designations: true,
            keep_point_designations: true,
            keep_index: true,
            combine: false,
            combine_pe: false,
        }
    }
}

/// The point designations of a function of `definition` with `n` points: its first
/// designation set, else 1 to n.
fn point_names(definition: &str, n: usize) -> Vec<String> {
    crate::function_definitions::library()
        .get(definition)
        .and_then(|d| d.designations.first().cloned())
        .filter(|set| set.len() >= n)
        .unwrap_or_else(|| (1..=n).map(|k| k.to_string()).collect())
}

/// "Optimize distributed terminals" over `strips` (TRM-020): their distributed terminals in
/// strip order collected into terminal functions of their definition's point count (by DT,
/// renumbered 1, 2, … from the strip's free designations, or, keeping designations, by DT and
/// designation, told apart by the distributed terminal index); each collected one's first a
/// main terminal, the others not; point designations given in collection order unless kept;
/// with `combine`, connected terminals first moved next to each other.
pub fn optimize(doc: &Document, strips: &[Strip], o: Optimize, c: &Completion) -> Vec<Change> {
    optimize_with(doc, strips, o, c, &|_| None, &mut |_, _| {})
}

/// The kind of terminal a part is chosen for on optimization (TRM-020): by the potential
/// of its connection points.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Ordinary,
    /// PE and PEN.
    Pe,
    N,
    Sh,
}

impl Kind {
    pub fn of(t: &Object) -> Kind {
        use crate::point_logic::Potential;
        let logic = Function(t).logic();
        let has = |p: &[Potential]| logic.iter().any(|f| p.contains(&f.potential));
        if has(&[Potential::PE, Potential::PEN]) {
            Kind::Pe
        } else if has(&[Potential::N]) {
            Kind::N
        } else if has(&[Potential::SH]) {
            Kind::Sh
        } else {
            Kind::Ordinary
        }
    }
}

/// The parts optimization gives the terminal functions it collects (TRM-020), per kind of
/// terminal: number and variant.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Parts {
    pub ordinary: Option<(String, String)>,
    pub pe: Option<(String, String)>,
    pub n: Option<(String, String)>,
    pub sh: Option<(String, String)>,
}

impl Parts {
    fn of(&self, k: Kind) -> Option<&(String, String)> {
        match k {
            Kind::Ordinary => self.ordinary.as_ref(),
            Kind::Pe => self.pe.as_ref(),
            Kind::N => self.n.as_ref(),
            Kind::Sh => self.sh.as_ref(),
        }
    }
}

/// [`optimize`] giving each collected terminal function the part of its kind (TRM-020):
/// the part's first function template sets the point count it is collected to and
/// overwrites every distributed terminal's data, the part goes to the function's main
/// terminal and is stored in the project. Parts whose template names a terminal designation
/// are skipped with a message (their designation would merge everything). Returns the
/// changes and the messages.
pub fn optimize_with_parts(
    project: &Document,
    central: &Document,
    strips: &[Strip],
    o: Optimize,
    parts: &Parts,
    c: &Completion,
) -> Result<(Vec<Change>, Vec<String>), String> {
    use crate::function_template as ft;
    let mut messages = Vec::new();
    let mut templates: Vec<(Kind, (String, String), &Object)> = Vec::new();
    for kind in [Kind::Ordinary, Kind::Pe, Kind::N, Kind::Sh] {
        let Some((number, variant)) = parts.of(kind) else {
            continue;
        };
        let part = crate::parts::find(central, number, variant)
            .ok_or_else(|| format!("No part {number} in the parts database"))?;
        let Some(t) = ft::templates(central, part.id).into_iter().next() else {
            messages.push(format!("{number}: the part has no function template"));
            continue;
        };
        if !t
            .text(crate::terminal_devices::TEMPLATE_DESIGNATION_KEY)
            .is_empty()
        {
            messages.push(format!(
                "{number}: its function template names a terminal designation; skipped"
            ));
            continue;
        }
        templates.push((kind, (number.clone(), variant.clone()), t));
    }
    let template_of = |t: &Object| {
        let k = Kind::of(t);
        templates.iter().find(|(x, _, _)| *x == k)
    };
    let points = |t: &Object| {
        template_of(t).and_then(|(_, _, tpl)| {
            crate::function_definitions::library()
                .get(tpl.text(ft::DEFINITION_KEY))
                .and_then(|d| d.point_count())
        })
    };
    let mut used: Vec<(String, String)> = Vec::new();
    let mut extra = Vec::new();
    let mut give = |group: &[&Object], out: &mut Vec<Change>| {
        let Some((_, part, tpl)) = template_of(group[0]) else {
            return;
        };
        for t in group {
            out.push(Change::set(
                t.id,
                function::DEFINITION_KEY,
                Value::Text(tpl.text(ft::DEFINITION_KEY).into()),
            ));
            out.extend(crate::device_selection::overlay_one(t, tpl, true));
        }
        extra.push((group[0].id, part.clone()));
        if !used.contains(part) {
            used.push(part.clone());
        }
    };
    let mut out = optimize_with(project, strips, o, c, &points, &mut give);
    if !used.is_empty() {
        out.extend(crate::part_reference::store_parts(project, central, &used)?);
    }
    for (main, (number, variant)) in extra {
        out.extend(crate::part_reference::new_references(
            main,
            &[crate::part_reference::Row::new(&number, &variant)],
        )?);
        // The terminal's earlier parts go: the part replaces them.
        out.extend(
            crate::part_reference::references(project, main)
                .iter()
                .map(|r| Change::Remove(r.id)),
        );
    }
    Ok((out, messages))
}

/// [`optimize`] with the point count of a collected function where `points` gives one, and
/// `each` called with every collected function's terminals.
fn optimize_with(
    doc: &Document,
    strips: &[Strip],
    o: Optimize,
    c: &Completion,
    points_of: &dyn Fn(&Object) -> Option<usize>,
    each: &mut dyn FnMut(&[&Object], &mut Vec<Change>),
) -> Vec<Change> {
    let mut out = Vec::new();
    for s in strips {
        // Combining: connected terminals next to each other, the strip's order written.
        let order: Vec<ObjectId> = if o.combine {
            let devices = crate::strip_edit::joined(doc, s, c, o.combine_pe);
            out.extend(crate::strip_edit::write_order(doc, &devices));
            devices.into_iter().flatten().collect()
        } else {
            s.terminals.clone()
        };
        let parts: Vec<&Object> = order
            .iter()
            .filter_map(|id| doc.get(*id))
            .filter(|t| is_distributed(t))
            .collect();
        if parts.is_empty() {
            continue;
        }
        let points = |t: &Object| {
            points_of(t)
                .or_else(|| Function(t).definition().and_then(|d| d.point_count()))
                .unwrap_or(1)
                .max(1)
        };
        // Collect into functions.
        let mut functions: Vec<Vec<&Object>> = Vec::new();
        if o.keep_designations {
            let mut open: BTreeMap<String, usize> = BTreeMap::new();
            for t in &parts {
                let d = terminal::designation(t).to_string();
                match open.get(&d).copied() {
                    Some(k) if functions[k].len() < points(t) => functions[k].push(t),
                    _ => {
                        open.insert(d, functions.len());
                        functions.push(vec![t]);
                    }
                }
            }
        } else {
            for t in &parts {
                match functions.last_mut() {
                    Some(f) if f.len() < points(f[0]) => f.push(t),
                    _ => functions.push(vec![t]),
                }
            }
        }
        // Designations for renumbered functions: from 1, past the strip's other terminals'.
        let taken: Vec<String> = s
            .terminals
            .iter()
            .filter_map(|id| doc.get(*id))
            .filter(|t| !is_distributed(t))
            .map(|t| terminal::designation(t).to_string())
            .collect();
        let mut next = 1u64;
        let mut counts: BTreeMap<String, u64> = BTreeMap::new();
        for f in &functions {
            let designation = if o.keep_designations {
                terminal::designation(f[0]).to_string()
            } else {
                while taken.contains(&next.to_string()) {
                    next += 1;
                }
                next += 1;
                (next - 1).to_string()
            };
            let index = if o.keep_designations {
                let n = counts.entry(designation.clone()).or_insert(0);
                *n += 1;
                Some(n.to_string())
            } else {
                None
            };
            each(f, &mut out);
            let names = point_names(Function(f[0]).definition_key(), points(f[0]));
            for (k, t) in f.iter().enumerate() {
                let set = |key: &str, v: Value| Change::set(t.id, key, v);
                if !o.keep_designations && terminal::designation(t) != designation {
                    out.push(set(
                        terminal::DESIGNATION_KEY,
                        Value::Text(designation.clone()),
                    ));
                }
                if let Some(index) = &index
                    && !(o.keep_index && !t.text(INDEX_KEY).is_empty())
                    && t.text(INDEX_KEY) != index
                {
                    out.push(set(INDEX_KEY, Value::Text(index.clone())));
                }
                if !o.keep_designations && !t.text(INDEX_KEY).is_empty() {
                    out.push(set(INDEX_KEY, Value::Text(String::new())));
                }
                out.push(set(function::MAIN_TERMINAL_KEY, Value::Bool(k == 0)));
                if !o.keep_point_designations
                    && let Some(name) = names.get(k)
                {
                    out.push(Change::SetProp {
                        id: t.id,
                        key: crate::symbol::POINT_DESIGNATION.into(),
                        slot: 1,
                        value: Some(Value::Text(name.clone())),
                    });
                }
            }
        }
    }
    out
}

/// The strips "Optimize distributed terminals" covers (TRM-020): those of `selected`
/// terminals, or all.
pub fn strips_of(doc: &Document, selected: &[ObjectId], c: &Completion) -> Vec<Strip> {
    let all = terminal::strips(doc, c);
    if selected.is_empty() {
        return all;
    }
    all.into_iter()
        .filter(|s| s.terminals.iter().any(|t| selected.contains(t)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Session;
    use crate::function_definitions::ReportRole;
    use crate::identifier::Block;
    use crate::props::PropertyRegistry;
    use crate::symbol::VariantName;
    use crate::symbol_starter;
    use seized_geom::pt;

    fn setup() -> (Session, ObjectId) {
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
        (s, page_id)
    }

    /// A placed distributed terminal of X1 with `designation` and point designation `point`.
    fn part(
        s: &mut Session,
        page: ObjectId,
        at: (f64, f64),
        designation: &str,
        point: &str,
    ) -> ObjectId {
        let sym = crate::component::symbol(&s.doc, symbol_starter::NAME, 23).unwrap();
        let (id, mut ch) = crate::component::place(
            &s.doc,
            page,
            symbol_starter::NAME,
            &sym,
            VariantName::A,
            pt(at.0, at.1),
            &Completion::default(),
        )
        .unwrap();
        ch.extend([
            Change::set(id, Block::Device.key(), Value::Text("X1".into())),
            Change::set(
                id,
                terminal::DESIGNATION_KEY,
                Value::Text(designation.into()),
            ),
            Change::set(id, FLAG_KEY, Value::Bool(true)),
            Change::SetProp {
                id,
                key: crate::symbol::POINT_DESIGNATION.into(),
                slot: 1,
                value: Some(Value::Text(point.into())),
            },
            // A distributed terminal holds only the designations it shows.
            Change::SetProp {
                id,
                key: crate::symbol::POINT_DESIGNATION.into(),
                slot: 2,
                value: None,
            },
        ]);
        s.commit("part", ch).unwrap();
        id
    }

    fn update(s: &mut Session) {
        let ch = crate::connection::regenerate(&s.doc, &s.connections);
        s.commit_system("update", ch).unwrap();
    }

    fn count(s: &Session, name: &str) -> usize {
        crate::connection::connections(&s.doc)
            .filter(|c| c.0.text(crate::connection::DEFINITION_KEY).ends_with(name))
            .count()
    }

    #[test]
    fn associated_terminals_refer_to_each_other() {
        // TRM-017 acceptance: X1:1:a and X1:1:b are one terminal; a refers to b, b to a;
        // TRM-019: they are joined by an internal jumper on the update.
        let (mut s, page) = setup();
        let b = part(&mut s, page, (60.0, 100.0), "1", "b");
        let a = part(&mut s, page, (20.0, 100.0), "1", "a");
        let other = part(&mut s, page, (100.0, 100.0), "2", "a");
        assert_eq!(groups(&s.doc).iter().filter(|g| g.len() == 2).count(), 1);
        assert_eq!(
            group_of(&s.doc, s.doc.get(b).unwrap()),
            [a, b],
            "by designation"
        );
        assert_eq!(references(&s.doc, s.doc.get(a).unwrap()), [b]);
        assert_eq!(references(&s.doc, s.doc.get(b).unwrap()), [a]);
        assert!(references(&s.doc, s.doc.get(other).unwrap()).is_empty());
        let targets = crate::xref::targets(
            &s.doc,
            s.doc.get(a).unwrap(),
            &Completion::default(),
            &crate::xref::Settings::default(),
            &crate::page::PageStructure::default(),
        );
        assert_eq!(targets.iter().map(|o| o.id).collect::<Vec<_>>(), [b]);
        update(&mut s);
        assert_eq!(count(&s, crate::jumper::INTERNAL), 1);
        s.connections.distributed.connect = false;
        update(&mut s);
        assert_eq!(count(&s, crate::jumper::INTERNAL), 0);
        assert_eq!(
            issues(&s.doc, s.connections.distributed).len(),
            1,
            "not connected"
        );
    }

    #[test]
    fn jumper_optimization_makes_saddle_and_internal_jumpers() {
        // TRM-019 acceptance: terminals 1 (a, b), 2 (a, b, c) and 3 (a, b, c) joined by drawn
        // connections give two saddle jumpers and five internal jumpers.
        let (mut s, page) = setup();
        for (k, x) in ["a", "b"].iter().zip([20.0, 60.0]) {
            part(&mut s, page, (x, 140.0), "1", k);
        }
        for (row, y) in [("2", 100.0), ("3", 60.0)] {
            for (k, x) in ["a", "b", "c"].iter().zip([20.0, 60.0, 100.0]) {
                part(&mut s, page, (x, y), row, k);
            }
        }
        update(&mut s);
        assert_eq!(count(&s, crate::jumper::INTERNAL), 5);
        assert_eq!(
            count(&s, crate::jumper::WIRE),
            5,
            "drawn ones are wire jumpers"
        );
        // CON-028: a generated saddle jumper takes the data of a drawn connection it stands
        // for (the jumper generation layer).
        for x in [20.0, 60.0] {
            let (_, ch) = crate::definition_point::place(
                &s.doc,
                page,
                pt(x, 120.0),
                5.0,
                None,
                &[(crate::connection_data::COLOR_KEY, Value::Text("RD".into()))],
            )
            .unwrap()
            .unwrap();
            s.commit("cdp", ch).unwrap();
        }
        s.connections.distributed.optimize = true;
        update(&mut s);
        assert_eq!(count(&s, crate::jumper::SADDLE), 2);
        let first_saddle = crate::connection::connections(&s.doc)
            .filter(|c| {
                c.0.text(crate::connection::DEFINITION_KEY)
                    .ends_with(crate::jumper::SADDLE)
            })
            .map(|c| c.0.text(crate::connection_data::COLOR_KEY).to_string())
            .collect::<Vec<_>>();
        assert!(first_saddle.contains(&"RD".to_string()), "{first_saddle:?}");
        assert_eq!(count(&s, crate::jumper::INTERNAL), 5);
        assert_eq!(count(&s, crate::jumper::WIRE), 0);
    }

    #[test]
    fn optimizing_collects_terminal_functions() {
        // TRM-020 acceptance: eight distributed terminals of -X1 with a 3-point definition,
        // not keeping designations, are terminal functions 1, 2 and 3.
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        s.commit_system(
            "root",
            vec![Change::Insert(Object::new(crate::props::class::PROJECT))],
        )
        .unwrap();
        let three = crate::function_definitions::library()
            .definitions
            .iter()
            .find(|d| {
                d.report == ReportRole::Terminal && !d.deprecated && d.point_count() == Some(3)
            })
            .unwrap()
            .key
            .clone();
        let ids: Vec<ObjectId> = (0..8)
            .map(|k| {
                let mut o = Object::new(function::CLASS);
                o.props
                    .insert_raw(function::DEFINITION_KEY, 0, Value::Text(three.clone()));
                o.props
                    .insert_raw(Block::Device.key(), 0, Value::Text("X1".into()));
                o.props.insert_raw(FLAG_KEY, 0, Value::Bool(true));
                o.props
                    .insert_raw(terminal::POSITION_KEY, 0, Value::Text((k + 1).to_string()));
                let id = o.id;
                s.commit("part", vec![Change::Insert(o)]).unwrap();
                id
            })
            .collect();
        let c = Completion::default();
        let strips = strips_of(&s.doc, &ids[..1], &c);
        let ch = optimize(
            &s.doc,
            &strips,
            Optimize {
                keep_designations: false,
                keep_point_designations: false,
                keep_index: false,
                ..Default::default()
            },
            &c,
        );
        s.commit("optimize", ch).unwrap();
        let names: Vec<String> = ids
            .iter()
            .map(|id| terminal::designation(s.doc.get(*id).unwrap()).to_string())
            .collect();
        assert_eq!(names, ["1", "1", "1", "2", "2", "2", "3", "3"]);
        let mains: Vec<bool> = ids
            .iter()
            .map(|id| terminal::is_main(s.doc.get(*id).unwrap()))
            .collect();
        assert_eq!(mains, [true, false, false, true, false, false, true, false]);
        assert_eq!(groups(&s.doc).len(), 3);
    }

    #[test]
    fn optimizing_gives_the_parts_of_their_kind() {
        // TRM-020 (parts): with a 2-point part for ordinary terminals, eight distributed
        // terminals are collected in twos; each function takes the part's definition, and
        // its main terminal the part, stored in the project. A part whose template names a
        // terminal designation is skipped with a message.
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        s.commit_system(
            "root",
            vec![Change::Insert(Object::new(crate::props::class::PROJECT))],
        )
        .unwrap();
        let def = |n: usize| {
            crate::function_definitions::library()
                .definitions
                .iter()
                .find(|d| {
                    d.report == ReportRole::Terminal
                        && !d.deprecated
                        && !d.general
                        && d.point_count() == Some(n)
                })
                .unwrap()
                .key
                .clone()
        };
        let ids: Vec<ObjectId> = (0..8)
            .map(|k| {
                let mut o = Object::new(function::CLASS);
                o.props
                    .insert_raw(function::DEFINITION_KEY, 0, Value::Text(def(3)));
                o.props
                    .insert_raw(Block::Device.key(), 0, Value::Text("X1".into()));
                o.props.insert_raw(FLAG_KEY, 0, Value::Bool(true));
                o.props
                    .insert_raw(terminal::POSITION_KEY, 0, Value::Text((k + 1).to_string()));
                let id = o.id;
                s.commit("part", vec![Change::Insert(o)]).unwrap();
                id
            })
            .collect();
        let mut db = Session::new(Document::new(), PropertyRegistry::standard())
            .with_rules(Box::new(crate::parts::Rules));
        let root = crate::parts::new_database("C");
        let droot = root.id;
        db.commit_system("db", vec![Change::Insert(root)]).unwrap();
        for (n, named) in [("T2", false), ("NAMED", true)] {
            let (p, ch) = crate::parts::new_part(&db.doc, droot, n, "").unwrap();
            db.commit("p", vec![ch]).unwrap();
            let (t, ch) = crate::function_template::add(&db.doc, p, &def(2)).unwrap();
            db.commit("t", vec![ch]).unwrap();
            if named {
                db.commit(
                    "n",
                    vec![Change::set(
                        t,
                        crate::terminal_devices::TEMPLATE_DESIGNATION_KEY,
                        Value::Text("1".into()),
                    )],
                )
                .unwrap();
            }
        }
        let c = Completion::default();
        let strips = strips_of(&s.doc, &ids[..1], &c);
        let o = Optimize {
            keep_designations: false,
            keep_point_designations: false,
            keep_index: false,
            ..Default::default()
        };
        let parts = Parts {
            ordinary: Some(("T2".into(), String::new())),
            ..Default::default()
        };
        let (ch, messages) = optimize_with_parts(&s.doc, &db.doc, &strips, o, &parts, &c).unwrap();
        assert!(messages.is_empty());
        s.commit("optimize", ch).unwrap();
        let names: Vec<String> = ids
            .iter()
            .map(|id| terminal::designation(s.doc.get(*id).unwrap()).to_string())
            .collect();
        assert_eq!(names, ["1", "1", "2", "2", "3", "3", "4", "4"]);
        assert!(
            ids.iter()
                .all(|id| s.doc.get(*id).unwrap().text(function::DEFINITION_KEY) == def(2))
        );
        let with_part: Vec<usize> = (0..8)
            .filter(|k| !crate::part_reference::rows(&s.doc, ids[*k]).is_empty())
            .collect();
        assert_eq!(with_part, [0, 2, 4, 6]);
        assert!(crate::part_reference::stored(&s.doc, "T2", "").is_some());
        let named = Parts {
            ordinary: Some(("NAMED".into(), String::new())),
            ..Default::default()
        };
        let strips = strips_of(&s.doc, &ids[..1], &c);
        let (_, messages) = optimize_with_parts(&s.doc, &db.doc, &strips, o, &named, &c).unwrap();
        assert_eq!(messages.len(), 1, "skipped");
        assert_eq!(Kind::of(s.doc.get(ids[0]).unwrap()), Kind::Ordinary);
    }

    #[test]
    fn a_terminal_of_four_points_is_placed_as_four_distributed_terminals() {
        // TRM-024 acceptance: a terminal with four designated points and the threshold 3 is
        // placed as four distributed terminals, the first a main terminal.
        let four = crate::function_definitions::library()
            .definitions
            .iter()
            .find(|d| {
                d.report == ReportRole::Terminal && !d.deprecated && d.point_count() == Some(4)
            })
            .map(|d| d.key.clone());
        let Some(four) = four else {
            panic!("a 4-point terminal definition")
        };
        let mut o = Object::new(function::CLASS);
        o.props
            .insert_raw(function::DEFINITION_KEY, 0, Value::Text(four));
        for (k, d) in ["a", "b", "c", "d"].iter().enumerate() {
            o.props.insert_raw(
                crate::symbol::POINT_DESIGNATION,
                k as u16 + 1,
                Value::Text((*d).into()),
            );
        }
        let id = o.id;
        let (functions, changes) =
            split_for_placing(vec![id], vec![Change::Insert(o.clone())], placing_from("3"));
        assert_eq!(functions.len(), 4);
        let pieces: Vec<&Object> = changes
            .iter()
            .filter_map(|c| match c {
                Change::Insert(o) => Some(o),
                _ => None,
            })
            .collect();
        assert!(pieces.iter().all(|p| is_distributed(p)));
        assert_eq!(first_designation(pieces[2]), "c");
        assert!(terminal::is_main(pieces[0]) && !terminal::is_main(pieces[1]));
        // Below the threshold, or "never", the terminal stays whole.
        assert_eq!(
            split_for_placing(vec![id], vec![Change::Insert(o.clone())], placing_from("6")).0,
            [id]
        );
        assert_eq!(placing_from("never"), None);
    }
}
