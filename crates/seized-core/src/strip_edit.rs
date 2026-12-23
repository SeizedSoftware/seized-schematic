//! Editing a terminal strip's order (T4.17, ADR-0054; spec TRM-030, TRM-032): sorting,
//! moving rows and shifting designations, and swapping a terminal's internal and external
//! sides. Every order is written as device positions and sort codes (TRM-004).

use crate::command::Change;
use crate::function::{self, Function};
use crate::jumper::Index;
use crate::object::{Document, Object, ObjectId};
use crate::page::NaturalKey;
use crate::point_logic::Field;
use crate::terminal::{self, Strip};
use crate::value::Value;

/// The Edit terminal strip dialog's column schemes and the one shown (TRM-036), per user.
pub const COLUMN_SCHEMES_SETTING: &str = "user.terminals.strip_editor.schemes";
pub const COLUMN_SCHEME_SETTING: &str = "user.terminals.strip_editor.scheme";

/// How a strip is sorted (TRM-030).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sort {
    /// Device positions and sort codes cleared: by designation, devices dissolved.
    Delete,
    /// Only designations starting with a digit, by value, each in a slot such a designation
    /// held; the others stay where they are.
    Numeric,
    /// By numeric value, then alphabetically.
    Alphanumeric,
    /// In graphic order: by page, then by columns or rows as the plot frame reports;
    /// unplaced first.
    PageBased,
    /// Terminals joined by connections next to each other.
    ByJumpers,
    /// Terminals whose external connections share a cable next to each other.
    ByCables,
}

impl Sort {
    pub const ALL: [Sort; 6] = [
        Sort::Delete,
        Sort::Numeric,
        Sort::Alphanumeric,
        Sort::PageBased,
        Sort::ByCables,
        Sort::ByJumpers,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Sort::Delete => "Delete sorting",
            Sort::Numeric => "Numeric",
            Sort::Alphanumeric => "Alphanumeric",
            Sort::PageBased => "Page-based",
            Sort::ByJumpers => "By jumpers",
            Sort::ByCables => "By external cables",
        }
    }
}

fn number(n: i64) -> Value {
    Value::Text(n.to_string())
}

/// The changes giving `devices`, in order, positions 1, 2, … and their terminals sort codes
/// 1, 2, … (TRM-004, TRM-032).
pub fn write_order(doc: &Document, devices: &[Vec<ObjectId>]) -> Vec<Change> {
    let mut out = Vec::new();
    let mut code = 0;
    for (k, d) in devices.iter().enumerate() {
        for t in d {
            code += 1;
            let Some(o) = doc.get(*t) else { continue };
            // Device positions are the terminals'; pins order by sort code alone.
            if terminal::is_terminal(o) && terminal::position(o) != k as i64 + 1 {
                out.push(Change::set(
                    *t,
                    terminal::POSITION_KEY,
                    number(k as i64 + 1),
                ));
            }
            if terminal::sort_code(o) != code {
                out.push(Change::set(*t, terminal::SORT_KEY, number(code)));
            }
        }
    }
    out
}

/// The devices of strip `s` in its order: multi-level and distributed terminals as one.
pub fn devices(doc: &Document, s: &Strip, c: &crate::device_tag::Completion) -> Vec<Vec<ObjectId>> {
    let index = Index::of(doc, c);
    index
        .strips
        .iter()
        .position(|x| x.key == s.key && x.terminals == s.terminals)
        .map(|k| index.devices[k].clone())
        .unwrap_or_else(|| s.terminals.iter().map(|t| vec![*t]).collect())
}

fn first<'a>(doc: &'a Document, d: &[ObjectId]) -> Option<&'a Object> {
    d.first().and_then(|t| doc.get(*t))
}

/// Whether a designation starts with a digit (TRM-030: numeric sorting).
fn digit_leading(d: &str) -> bool {
    d.chars().next().is_some_and(|c| c.is_ascii_digit())
}

/// The changes sorting strip `s` as `how` says (TRM-030). All but "delete sorting" keep the
/// strip's devices together, sorted by their first terminal.
pub fn sort(
    doc: &Document,
    s: &Strip,
    how: Sort,
    c: &crate::device_tag::Completion,
    st: &crate::page::PageStructure,
) -> Vec<Change> {
    if how == Sort::Delete {
        return s
            .terminals
            .iter()
            .filter_map(|t| doc.get(*t))
            .flat_map(|o| {
                [terminal::POSITION_KEY, terminal::SORT_KEY]
                    .into_iter()
                    .filter(|k| !o.text(k).is_empty())
                    .map(|k| Change::SetProp {
                        id: o.id,
                        key: k.into(),
                        slot: 0,
                        value: None,
                    })
                    .collect::<Vec<_>>()
            })
            .collect();
    }
    let mut devices = devices(doc, s, c);
    let name = |d: &Vec<ObjectId>| first(doc, d).map_or("", terminal::designation).to_string();
    match how {
        Sort::Delete => unreachable!("handled above"),
        Sort::Numeric => {
            // The slots of digit-leading designations take them in value order.
            let slots: Vec<usize> = (0..devices.len())
                .filter(|k| digit_leading(&name(&devices[*k])))
                .collect();
            let mut numeric: Vec<Vec<ObjectId>> =
                slots.iter().map(|k| devices[*k].clone()).collect();
            // By the leading number's value alone; equal values keep their order.
            let value = |d: &Vec<ObjectId>| {
                name(d)
                    .chars()
                    .take_while(|c| c.is_ascii_digit())
                    .collect::<String>()
                    .parse::<u64>()
                    .unwrap_or(0)
            };
            numeric.sort_by_key(value);
            for (slot, d) in slots.into_iter().zip(numeric) {
                devices[slot] = d;
            }
        }
        Sort::Alphanumeric => devices.sort_by(|a, b| {
            let (x, y) = (name(a), name(b));
            NaturalKey::new(&x).cmp(&NaturalKey::new(&y))
        }),
        Sort::PageBased => {
            let order: Vec<ObjectId> = crate::page::pages(doc, st)
                .iter()
                .map(crate::page::PageRef::id)
                .collect();
            let key = |d: &Vec<ObjectId>| {
                first(doc, d).map_or((0, 0, 0), |o| {
                    crate::terminal_numbering::graphic_key(doc, &order, o, false)
                })
            };
            devices.sort_by_key(key);
        }
        Sort::ByJumpers => devices = joined(doc, s, c, true),
        Sort::ByCables => {
            // Grouped by the cable of their external connections, each group where its
            // first member is; devices without a cable keep their places among them.
            let key = |d: &Vec<ObjectId>| {
                d.iter()
                    .filter_map(|t| doc.get(*t))
                    .find_map(|o| cable_at(doc, o, Some(false), c))
            };
            let keys: Vec<Option<String>> = devices.iter().map(key).collect();
            let mut order: Vec<usize> = Vec::new();
            for k in 0..devices.len() {
                if order.contains(&k) {
                    continue;
                }
                order.push(k);
                if let Some(cable) = &keys[k] {
                    order.extend(
                        (k + 1..devices.len()).filter(|j| keys[*j].as_ref() == Some(cable)),
                    );
                }
            }
            devices = order.into_iter().map(|k| devices[k].clone()).collect();
        }
    }
    write_order(doc, &devices)
}

/// The devices of strip `s` with those joined by connections next to each other, in their
/// first member's order (TRM-030: by jumpers; TRM-020: combining connected terminals). A PE or
/// PEN terminal joins others only with `pe`.
pub fn joined(
    doc: &Document,
    s: &Strip,
    c: &crate::device_tag::Completion,
    pe: bool,
) -> Vec<Vec<ObjectId>> {
    let devices = devices(doc, s, c);
    let at = |t: ObjectId| {
        doc.get(t)
            .filter(|o| pe || !crate::jumper::is_pe(o))
            .and_then(|_| devices.iter().position(|d| d.contains(&t)))
    };
    let mut parent: Vec<usize> = (0..devices.len()).collect();
    fn root(p: &mut [usize], x: usize) -> usize {
        let mut x = x;
        while p[x] != x {
            p[x] = p[p[x]];
            x = p[x];
        }
        x
    }
    for conn in crate::connection::connections(doc) {
        let (Some(a), Some(b)) = (conn.source(), conn.target()) else {
            continue;
        };
        if let (Some(x), Some(y)) = (at(a.function), at(b.function)) {
            let (rx, ry) = (root(&mut parent, x), root(&mut parent, y));
            if rx != ry {
                parent[rx.max(ry)] = rx.min(ry);
            }
        }
    }
    let mut keyed: Vec<(usize, usize, Vec<ObjectId>)> = devices
        .iter()
        .enumerate()
        .map(|(k, d)| (root(&mut parent, k), k, d.clone()))
        .collect();
    keyed.sort_by_key(|(r, k, _)| (*r, *k));
    keyed.into_iter().map(|(_, _, d)| d).collect()
}

/// The connections at the points of function `o`: its external side's (`Some(false)`), its
/// internal side's (`Some(true)`) or all (`None`), in connection order.
pub fn connections_at<'a>(
    doc: &'a Document,
    o: &Object,
    internal: Option<bool>,
) -> Vec<crate::connection::ConnectionRef<'a>> {
    let sides = crate::terminal::internal_sides(doc, o);
    let side = |point: usize| {
        internal.is_none_or(|i| sides.get(point.wrapping_sub(1)).is_some_and(|x| *x == i))
    };
    crate::connection::connections(doc)
        .filter(|k| {
            [k.source(), k.target()]
                .into_iter()
                .flatten()
                .any(|e| e.function == o.id && side(e.point))
        })
        .collect()
}

/// The cable DT (as written on its connections) at function `o`'s points of a side (CAB-002).
pub fn cable_at(
    doc: &Document,
    o: &Object,
    internal: Option<bool>,
    c: &crate::device_tag::Completion,
) -> Option<String> {
    connections_at(doc, o, internal).into_iter().find_map(|k| {
        (!k.0.text(crate::identifier::Block::Device.key()).is_empty())
            .then(|| crate::device_tag::full(&crate::device_tag::blocks_of(k.0), &c.syntax))
    })
}

/// The changes moving the devices of `selected` terminals `by` places in strip `s` (TRM-030,
/// TRM-032): blocks stay together, the others keep their order.
pub fn move_rows(
    doc: &Document,
    s: &Strip,
    selected: &[ObjectId],
    by: i64,
    c: &crate::device_tag::Completion,
) -> Vec<Change> {
    let mut devices = devices(doc, s, c);
    let moving: Vec<usize> = (0..devices.len())
        .filter(|k| devices[*k].iter().any(|t| selected.contains(t)))
        .collect();
    if moving.is_empty() || by == 0 {
        return Vec::new();
    }
    let mut order: Vec<usize> = (0..devices.len()).collect();
    let steps = by.unsigned_abs();
    for _ in 0..steps {
        if by < 0 {
            for k in 1..order.len() {
                if moving.contains(&order[k]) && !moving.contains(&order[k - 1]) {
                    order.swap(k, k - 1);
                }
            }
        } else {
            for k in (0..order.len() - 1).rev() {
                if moving.contains(&order[k]) && !moving.contains(&order[k + 1]) {
                    order.swap(k, k + 1);
                }
            }
        }
    }
    devices = order.into_iter().map(|k| devices[k].clone()).collect();
    write_order(doc, &devices)
}

/// "Move" (TRM-032): the selected terminals and every one after them in strip order shift
/// their designation numbers (and sort codes) `by`; a multi-level terminal moves as one.
pub fn shift(doc: &Document, s: &Strip, selected: &[ObjectId], by: i64) -> Vec<Change> {
    let Some(start) = s.terminals.iter().position(|t| selected.contains(t)) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for t in &s.terminals[start..] {
        let Some(o) = doc.get(*t) else { continue };
        let d = terminal::designation(o);
        let digits: String = d.chars().take_while(|c| c.is_ascii_digit()).collect();
        if let Ok(n) = digits.parse::<i64>() {
            let shifted = (n + by).max(0);
            let new = format!("{shifted}{}", &d[digits.len()..]);
            if new != d {
                out.push(Change::set(*t, terminal::DESIGNATION_KEY, Value::Text(new)));
            }
        }
        let code = terminal::sort_code(o);
        if code != 0 {
            out.push(Change::set(
                *t,
                terminal::SORT_KEY,
                number((code + by).max(1)),
            ));
        }
    }
    out
}

/// "Terminal: Swap internal/external" (TRM-030): the internal and external sides of each of
/// `terminals` change places in its connection point logic.
pub fn swap_sides(doc: &Document, terminals: &[ObjectId]) -> Vec<Change> {
    let key = function::override_key(Field::Internal);
    let mut out = Vec::new();
    for t in terminals {
        let Some(o) = doc.get(*t).filter(|o| terminal::is_terminal(o)) else {
            continue;
        };
        let logic = Function(o).logic();
        for (k, l) in logic.iter().enumerate() {
            // The override stores "external".
            out.push(Change::SetProp {
                id: *t,
                key: key.into(),
                slot: k as u16 + 1,
                value: Some(Value::Bool(l.internal)),
            });
        }
        // TRM-027: the form positions of the first and second points change places too.
        if let [first, second, ..] = &logic[..]
            && first.form_position != second.form_position
        {
            for (slot, l) in [(1, second), (2, first)] {
                out.push(Change::SetProp {
                    id: *t,
                    key: function::FORM_POSITION_KEY.into(),
                    slot,
                    value: Some(function::override_value(l, Field::FormPosition)),
                });
            }
        }
    }
    out
}

/// "Connection point: Swap internal/external" (TRM-030): each of `points`, (terminal,
/// connection point from 1), changes sides alone.
pub fn swap_points(doc: &Document, points: &[(ObjectId, usize)]) -> Vec<Change> {
    let key = function::override_key(Field::Internal);
    let mut out = Vec::new();
    for (t, k) in points {
        let Some(o) = doc.get(*t).filter(|o| terminal::is_terminal(o)) else {
            continue;
        };
        let Some(internal) = Function(o)
            .logic()
            .get(k.wrapping_sub(1))
            .map(|l| l.internal)
        else {
            continue;
        };
        out.push(Change::SetProp {
            id: *t,
            key: key.into(),
            slot: *k as u16,
            value: Some(Value::Bool(internal)),
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Session;
    use crate::device_tag::Completion;
    use crate::function_definitions::ReportRole;
    use crate::identifier::Block;
    use crate::props::PropertyRegistry;
    use crate::symbol::VariantName;
    use crate::symbol_starter;
    use seized_geom::pt;

    fn general() -> String {
        crate::function_definitions::library()
            .definitions
            .iter()
            .find(|d| {
                d.report == ReportRole::Terminal && !d.deprecated && d.point_count() == Some(2)
            })
            .unwrap()
            .key
            .clone()
    }

    /// Unplaced terminals of X1 with these designations, in this order (by device position).
    fn strip(names: &[&str]) -> (Session, Vec<ObjectId>) {
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        s.commit_system(
            "root",
            vec![Change::Insert(Object::new(crate::props::class::PROJECT))],
        )
        .unwrap();
        let ids = names
            .iter()
            .enumerate()
            .map(|(k, d)| {
                let mut o = Object::new(function::CLASS);
                o.props
                    .insert_raw(function::DEFINITION_KEY, 0, Value::Text(general()));
                o.props
                    .insert_raw(Block::Device.key(), 0, Value::Text("X1".into()));
                o.props
                    .insert_raw(terminal::DESIGNATION_KEY, 0, Value::Text((*d).into()));
                o.props
                    .insert_raw(terminal::POSITION_KEY, 0, number(k as i64 + 1));
                let id = o.id;
                s.commit("t", vec![Change::Insert(o)]).unwrap();
                id
            })
            .collect();
        (s, ids)
    }

    fn the_strip(s: &Session) -> Strip {
        terminal::strips(&s.doc, &Completion::default()).remove(0)
    }

    fn names(s: &Session) -> Vec<String> {
        the_strip(s)
            .terminals
            .iter()
            .map(|t| terminal::designation(s.doc.get(*t).unwrap()).to_string())
            .collect()
    }

    const EXAMPLE: [&str; 10] = ["2", "3", "4", "A10", "PE", "1", "10A", "10", "5", "PE"];

    #[test]
    fn numeric_and_alphanumeric_sorting() {
        // TRM-030 examples.
        let c = Completion::default();
        let st = crate::page::PageStructure::default();
        let (mut s, _) = strip(&EXAMPLE);
        let ch = sort(&s.doc, &the_strip(&s), Sort::Numeric, &c, &st);
        s.commit("numeric", ch).unwrap();
        assert_eq!(
            names(&s),
            ["1", "2", "3", "A10", "PE", "4", "5", "10A", "10", "PE"]
        );
        let (mut s, _) = strip(&EXAMPLE);
        let ch = sort(&s.doc, &the_strip(&s), Sort::Alphanumeric, &c, &st);
        s.commit("alpha", ch).unwrap();
        assert_eq!(
            names(&s),
            ["1", "2", "3", "4", "5", "10", "10A", "A10", "PE", "PE"]
        );
        let ch = sort(&s.doc, &the_strip(&s), Sort::Delete, &c, &st);
        s.commit("delete", ch).unwrap();
        assert!(
            the_strip(&s)
                .terminals
                .iter()
                .all(|t| terminal::position(s.doc.get(*t).unwrap()) == 0)
        );
    }

    #[test]
    fn moving_rows_and_shifting_designations() {
        // TRM-032 acceptance: terminals 3 and 4 moved by 2 on a strip of six: 3–6 become
        // 5–8. Moving rows keeps the others' order.
        let c = Completion::default();
        let (mut s, ids) = strip(&["1", "2", "3", "4", "5", "6"]);
        let ch = shift(&s.doc, &the_strip(&s), &[ids[2], ids[3]], 2);
        s.commit("shift", ch).unwrap();
        assert_eq!(names(&s), ["1", "2", "5", "6", "7", "8"]);
        let ch = move_rows(&s.doc, &the_strip(&s), &[ids[4]], -2, &c);
        s.commit("up", ch).unwrap();
        assert_eq!(names(&s), ["1", "2", "7", "5", "6", "8"]);
        let ch = move_rows(&s.doc, &the_strip(&s), &[ids[0]], 1, &c);
        s.commit("down", ch).unwrap();
        assert_eq!(names(&s), ["2", "1", "7", "5", "6", "8"]);
    }

    #[test]
    fn swapping_sides_and_sorting_by_jumpers() {
        // TRM-030: swapping internal and external turns a terminal's logic round; sorting
        // by jumpers puts connected terminals together.
        let root = Object::new(crate::props::class::PROJECT);
        let root_id = root.id;
        let mut doc = Document::new();
        doc.insert(root.clone());
        let mut changes = vec![Change::Insert(root)];
        let (_, ch) =
            crate::project_symbols::add(&doc, root_id, &symbol_starter::library()).unwrap();
        changes.extend(ch);
        let mut page = Object::new(crate::props::class::PAGE);
        page.parent = Some(root_id);
        let page_id = page.id;
        changes.push(Change::Insert(page));
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        s.commit_system("setup", changes).unwrap();
        let c = Completion::default();
        let place = |s: &mut Session, d: &str, at: (f64, f64)| {
            let sym = crate::component::symbol(&s.doc, symbol_starter::NAME, 23).unwrap();
            let (id, mut ch) = crate::component::place(
                &s.doc,
                page_id,
                symbol_starter::NAME,
                &sym,
                VariantName::A,
                pt(at.0, at.1),
                &c,
            )
            .unwrap();
            ch.extend([
                Change::set(id, Block::Device.key(), Value::Text("X1".into())),
                Change::set(id, terminal::DESIGNATION_KEY, Value::Text(d.into())),
            ]);
            s.commit("t", ch).unwrap();
            id
        };
        let one = place(&mut s, "1", (20.0, 140.0));
        place(&mut s, "2", (60.0, 140.0));
        place(&mut s, "3", (20.0, 100.0));
        assert_eq!(names(&s), ["1", "2", "3"]);
        let st = crate::page::PageStructure::default();
        let ch = sort(&s.doc, &the_strip(&s), Sort::ByJumpers, &c, &st);
        s.commit("jumpers", ch).unwrap();
        assert_eq!(names(&s), ["1", "3", "2"]);
        // TRM-020: combining leaves PE terminals where they are unless asked.
        let ch = sort(&s.doc, &the_strip(&s), Sort::Delete, &c, &st);
        s.commit("delete", ch).unwrap();
        assert_eq!(names(&s), ["1", "2", "3"]);
        let pe = crate::point_logic::Potential::PE.code();
        s.commit(
            "pe",
            (1..=2)
                .map(|slot| Change::SetProp {
                    id: one,
                    key: function::override_key(Field::Potential).into(),
                    slot,
                    value: Some(Value::Int(pe)),
                })
                .collect(),
        )
        .unwrap();
        let order = |pe: bool| -> Vec<String> {
            joined(&s.doc, &the_strip(&s), &c, pe)
                .iter()
                .map(|d| terminal::designation(s.doc.get(d[0]).unwrap()).to_string())
                .collect()
        };
        assert_eq!(order(false), ["1", "2", "3"]);
        assert_eq!(order(true), ["1", "3", "2"]);
        let before: Vec<bool> = Function(s.doc.get(one).unwrap())
            .logic()
            .iter()
            .map(|l| l.internal)
            .collect();
        let ch = swap_sides(&s.doc, &[one]);
        s.commit("swap", ch).unwrap();
        let after: Vec<bool> = Function(s.doc.get(one).unwrap())
            .logic()
            .iter()
            .map(|l| l.internal)
            .collect();
        assert_eq!(after, before.iter().map(|b| !b).collect::<Vec<_>>());
        // TRM-030: Connection point: Swap internal/external, one point alone.
        let ch = swap_points(&s.doc, &[(one, 1)]);
        s.commit("swap point", ch).unwrap();
        let one_point: Vec<bool> = Function(s.doc.get(one).unwrap())
            .logic()
            .iter()
            .map(|l| l.internal)
            .collect();
        assert_eq!(one_point[0], before[0]);
        assert_eq!(one_point[1..], after[1..]);
        // TRM-027: swapping sides swaps the first two points' form positions.
        s.commit(
            "C",
            vec![Change::SetProp {
                id: one,
                key: function::FORM_POSITION_KEY.into(),
                slot: 1,
                value: Some(Value::Int(crate::point_logic::FormPosition::C.code())),
            }],
        )
        .unwrap();
        let ch = swap_sides(&s.doc, &[one]);
        s.commit("swap", ch).unwrap();
        let positions: Vec<crate::point_logic::FormPosition> = Function(s.doc.get(one).unwrap())
            .logic()
            .iter()
            .map(|l| l.form_position)
            .collect();
        assert_eq!(
            positions[..2],
            [
                crate::point_logic::FormPosition::Undefined,
                crate::point_logic::FormPosition::C
            ]
        );
    }
}
