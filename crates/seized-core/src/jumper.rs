//! Jumpers between terminals (T4.15, ADR-0052; spec TRM-011…015, CON-043).
//!
//! A jumper is a connection: what kind is decided by the connection update from the
//! terminals it joins (TRM-015), unless a connection definition point gives the connection
//! a function definition of its own (TRM-011). Manual saddle jumpers need no drawn
//! connection: they are stored on the terminal they start at (TRM-012).

use std::collections::HashMap;

use crate::command::Change;
use crate::connection::End;
use crate::device_tag::Completion;
use crate::function::Function;
use crate::object::{Document, Object, ObjectId};
use crate::point_logic::Potential;
use crate::terminal::{self, Strip};
use crate::value::Value;

/// A terminal's saddle jumper option (TRM-011).
pub const OPTION_KEY: &str = "saddle_jumper_option";
pub const MANUAL_INTERNAL_KEY: &str = "manual_saddle_jumpers_internal";
pub const MANUAL_EXTERNAL_KEY: &str = "manual_saddle_jumpers_external";
/// Open or closed, per side (TRM-014).
pub const SWITCHING_EXTERNAL_KEY: &str = "switching_jumper_external";
pub const SWITCHING_INTERNAL_KEY: &str = "switching_jumper_internal";
/// An isolating terminal locked against switching (TRM-014).
pub const SWITCHING_LOCK_KEY: &str = "switching_lock";
/// An isolating terminal opened: its internal and external sides are cut (TRM-014).
pub const OPENED_KEY: &str = "terminal_opened";
/// A saddle jumper's slot: automatic (0) or 1 to 5 (TRM-013).
pub const SLOT_KEY: &str = "saddle_jumper_slot";
/// CON-043: PE terminals with rail contact are joined in strip order.
pub const PE_RAIL_SETTING: &str = "project.connections.pe_rail_contact";
/// CON-043: pins' direct connection points always make direct connections.
pub const DIRECT_PINS_SETTING: &str = "project.connections.direct_at_pins";

/// The connection definitions of the jumper kinds (TRM-011).
pub fn definition(name: &str) -> String {
    format!("general/general_special_functions/connection/connection_definition/{name}")
}
pub const SADDLE: &str = "saddle_jumper";
pub const INTERNAL: &str = "internal_jumper";
pub const WIRE: &str = "wire_jumper";
pub const SWITCHING: &str = "switching_jumper";
pub const DIRECT: &str = "direct_connection";
/// The connection definition of the internal connections between bus ports (PLC-007).
pub const INTERNAL_CONNECTION: &str = "internal";

/// The saddle jumper option of a terminal (TRM-011): to which neighbours it may be jumpered.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum SaddleOption {
    /// Both neighbours (new terminals).
    #[default]
    Automatic,
    /// No jumper to the preceding terminal.
    Start,
    /// No jumper to the following terminal.
    End,
    /// None either side.
    None,
}

impl SaddleOption {
    pub const ALL: [SaddleOption; 4] = [
        SaddleOption::Automatic,
        SaddleOption::Start,
        SaddleOption::End,
        SaddleOption::None,
    ];

    pub fn code(self) -> i64 {
        self as i64
    }

    pub fn label(self) -> &'static str {
        match self {
            SaddleOption::Automatic => "Automatic",
            SaddleOption::Start => "Automatic start of jumper",
            SaddleOption::End => "Automatic end of jumper",
            SaddleOption::None => "No automatic jumper",
        }
    }

    pub fn of(o: &Object) -> SaddleOption {
        match o.get(OPTION_KEY).and_then(Value::as_int) {
            Some(1) => SaddleOption::Start,
            Some(2) => SaddleOption::End,
            Some(3) => SaddleOption::None,
            _ => SaddleOption::Automatic,
        }
    }

    fn to_following(self) -> bool {
        matches!(self, SaddleOption::Automatic | SaddleOption::Start)
    }

    fn to_preceding(self) -> bool {
        matches!(self, SaddleOption::Automatic | SaddleOption::End)
    }
}

/// Whether terminal `o` is a PE or PEN terminal.
pub fn is_pe(o: &Object) -> bool {
    Function(o)
        .logic()
        .iter()
        .any(|l| matches!(l.potential, Potential::PE | Potential::PEN))
}

/// Whether terminal `o` takes saddle jumpers: a point allowing some, and not PE or PEN.
pub fn is_capable(o: &Object) -> bool {
    !is_pe(o) && Function(o).logic().iter().any(|l| l.saddle_jumpers > 0)
}

/// Where each terminal of the project lies in its strip: its strip, its device (a multi-level
/// terminal is one device) and its level (TRM-012).
#[derive(Debug, Clone, Default)]
pub struct Index {
    pub strips: Vec<Strip>,
    /// Per strip its devices in order, each its terminals.
    pub devices: Vec<Vec<Vec<ObjectId>>>,
    at: HashMap<ObjectId, (usize, usize)>,
}

impl Index {
    pub fn of(doc: &Document, c: &Completion) -> Index {
        let strips = terminal::strips(doc, c);
        let mut devices = Vec::new();
        let mut at = HashMap::new();
        // TRM-017: associated distributed terminals are one terminal of the strip.
        let distributed = crate::distributed::groups(doc);
        for (k, s) in strips.iter().enumerate() {
            let multi = terminal::multi_level(doc, s);
            let mut v: Vec<Vec<ObjectId>> = Vec::new();
            for id in &s.terminals {
                if v.iter().any(|d| d.contains(id)) {
                    continue;
                }
                match multi.iter().find(|g| g.contains(id)) {
                    Some(g) if g.first() != Some(id) => {}
                    Some(g) => v.push(g.clone()),
                    None => match distributed.iter().find(|g| g.contains(id)) {
                        Some(g) => v.push(g.clone()),
                        None => v.push(vec![*id]),
                    },
                }
            }
            for (d, terms) in v.iter().enumerate() {
                for t in terms {
                    at.insert(*t, (k, d));
                }
            }
            devices.push(v);
        }
        Index {
            strips,
            devices,
            at,
        }
    }

    /// The strip and device of terminal `t`.
    pub fn place(&self, t: ObjectId) -> Option<(usize, usize)> {
        self.at.get(&t).copied()
    }

    /// The terminal of the device `step` devices after `t`'s at its level plus `level_step`
    /// (a simple terminal is level 0): the target of a manual jumper (TRM-012).
    fn step(&self, doc: &Document, t: ObjectId, step: i64, level_step: i64) -> Option<ObjectId> {
        let (s, d) = self.place(t)?;
        let level = doc.get(t).map(terminal::level)? + level_step;
        let target = usize::try_from(d as i64 + step).ok()?;
        self.devices[s]
            .get(target)?
            .iter()
            .copied()
            .find(|x| doc.get(*x).is_some_and(|o| terminal::level(o) == level))
    }
}

/// The function definition the connection between terminal points `a` and `b` takes from
/// the jumper rules (TRM-011, TRM-015); none where they do not apply (not two terminals):
/// two PE or PEN terminals: a direct connection; neighbouring terminals of one strip at the
/// same level, both taking saddle jumpers, of one function definition (or one of them
/// general), whose options allow it: a saddle jumper; other terminals of one strip: a wire
/// jumper.
pub fn kind_between(doc: &Document, index: &Index, a: End, b: End) -> Option<&'static str> {
    let (fa, fb) = (doc.get(a.function)?, doc.get(b.function)?);
    if !terminal::is_terminal(fa) || !terminal::is_terminal(fb) {
        return None;
    }
    if is_pe(fa) && is_pe(fb) {
        return Some(DIRECT);
    }
    // TRM-019: between associated distributed terminals, an internal jumper.
    if crate::distributed::is_distributed(fa)
        && crate::distributed::group_of(doc, fa).contains(&fb.id)
    {
        return Some(INTERNAL);
    }
    let (Some((sa, da)), Some((sb, db))) = (index.place(fa.id), index.place(fb.id)) else {
        return None;
    };
    if sa != sb {
        return None;
    }
    let (first, second) = if da <= db { (fa, fb) } else { (fb, fa) };
    let neighbours = da.abs_diff(db) == 1 && terminal::level(fa) == terminal::level(fb);
    let same_kind = {
        let (x, y) = (Function(fa).definition(), Function(fb).definition());
        match (x, y) {
            (Some(x), Some(y)) => x.key == y.key || x.general || y.general,
            _ => false,
        }
    };
    if neighbours
        && same_kind
        && is_capable(fa)
        && is_capable(fb)
        && SaddleOption::of(first).to_following()
        && SaddleOption::of(second).to_preceding()
    {
        Some(SADDLE)
    } else {
        Some(WIRE)
    }
}

/// A manual saddle jumper: from its start terminal to the next, or defective without one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Manual {
    pub from: ObjectId,
    pub to: Option<ObjectId>,
    pub internal: bool,
}

/// The manual saddle jumpers of `o` on one side, as stored (slot 1).
fn stored(o: &Object, key: &str) -> String {
    o.props
        .get(key, 1)
        .and_then(Value::as_text)
        .unwrap_or("")
        .to_string()
}

fn store(id: ObjectId, key: &str, text: String) -> Change {
    Change::SetProp {
        id,
        key: key.into(),
        slot: 1,
        value: (!text.is_empty()).then_some(Value::Text(text)),
    }
}

/// Parses `step/levelstep;…` (TRM-012).
pub fn parse_steps(text: &str) -> Vec<(i64, i64)> {
    text.split(';')
        .filter_map(|p| {
            let (s, l) = p.split_once('/').unwrap_or((p, "0"));
            Some((s.trim().parse().ok()?, l.trim().parse().ok()?))
        })
        .collect()
}

pub fn format_steps(steps: &[(i64, i64)]) -> String {
    steps
        .iter()
        .map(|(s, l)| format!("{s}/{l}"))
        .collect::<Vec<_>>()
        .join(";")
}

/// The manual saddle jumpers of the strips (TRM-012): each stored step from its start
/// terminal on, a step without a terminal there defective.
pub fn manual(doc: &Document, index: &Index) -> Vec<Manual> {
    let mut out = Vec::new();
    for s in &index.strips {
        for t in &s.terminals {
            let Some(o) = doc.get(*t) else { continue };
            for (key, internal) in [(MANUAL_INTERNAL_KEY, true), (MANUAL_EXTERNAL_KEY, false)] {
                let mut from = Some(*t);
                for (step, level) in parse_steps(&stored(o, key)) {
                    let Some(f) = from else { break };
                    let to = index.step(doc, f, step, level);
                    out.push(Manual {
                        from: f,
                        to,
                        internal,
                    });
                    from = to;
                }
            }
        }
    }
    out
}

/// The check messages of manual saddle jumpers (TRM-012): those without a terminal at their
/// end, defective.
pub fn messages(doc: &Document, index: &Index) -> Vec<String> {
    manual(doc, index)
        .iter()
        .filter(|m| m.to.is_none())
        .filter_map(|m| doc.get(m.from))
        .map(|o| {
            format!(
                "Manual saddle jumper from terminal {} has no end",
                terminal::designation(o)
            )
        })
        .collect()
}

/// The change creating a manual saddle jumper over `selected` terminals of one strip
/// (TRM-012): stored on the first, a step to each next one; jumpers already among them are
/// merged into it.
pub fn create_manual(
    doc: &Document,
    index: &Index,
    selected: &[ObjectId],
    internal: bool,
) -> Result<Vec<Change>, String> {
    let mut chosen: Vec<(usize, usize, ObjectId)> = selected
        .iter()
        .filter_map(|t| index.place(*t).map(|(s, d)| (s, d, *t)))
        .collect();
    chosen.sort();
    chosen.dedup();
    if chosen.len() < 2 || chosen.iter().any(|(s, _, _)| *s != chosen[0].0) {
        return Err("Select at least two terminals of one strip".into());
    }
    let key = if internal {
        MANUAL_INTERNAL_KEY
    } else {
        MANUAL_EXTERNAL_KEY
    };
    let level = |t: ObjectId| doc.get(t).map_or(0, terminal::level);
    let steps: Vec<(i64, i64)> = chosen
        .windows(2)
        .map(|w| (w[1].1 as i64 - w[0].1 as i64, level(w[1].2) - level(w[0].2)))
        .collect();
    let mut out = vec![store(chosen[0].2, key, format_steps(&steps))];
    // Merged: the others' jumpers of this side go.
    for (_, _, t) in &chosen[1..] {
        if doc.get(*t).is_some_and(|o| !stored(o, key).is_empty()) {
            out.push(store(*t, key, String::new()));
        }
    }
    Ok(out)
}

/// The changes deleting the manual saddle jumpers of one side starting at `selected`
/// terminals (TRM-012).
pub fn delete_manual(doc: &Document, selected: &[ObjectId], internal: bool) -> Vec<Change> {
    let key = if internal {
        MANUAL_INTERNAL_KEY
    } else {
        MANUAL_EXTERNAL_KEY
    };
    selected
        .iter()
        .filter(|t| doc.get(**t).is_some_and(|o| !stored(o, key).is_empty()))
        .map(|t| store(*t, key, String::new()))
        .collect()
}

/// Whether the switching jumper of `o` on one side is closed (TRM-014).
pub fn closed(o: &Object, internal: bool) -> bool {
    let key = if internal {
        SWITCHING_INTERNAL_KEY
    } else {
        SWITCHING_EXTERNAL_KEY
    };
    matches!(o.get(key).and_then(Value::as_int), Some(1))
        || matches!(o.get(key), Some(Value::Bool(true)))
}

/// The point of terminal `o` a generated jumper of one side uses (TRM-014): a saddle jumper
/// point of that side where it has one, else a terminal point of that side.
fn side_point(doc: &Document, o: &Object, internal: bool) -> Option<usize> {
    let logic = Function(o).logic();
    let sides = crate::terminal::internal_sides(doc, o);
    let side = |k: &usize| sides.get(*k).copied().unwrap_or(false) == internal;
    let saddle = (0..logic.len())
        .filter(side)
        .find(|k| logic[*k].kind == crate::point_logic::PointKind::SaddleJumper);
    saddle
        .or_else(|| (0..logic.len()).find(side))
        .or_else(|| (!internal).then_some(0))
        .or_else(|| logic.len().checked_sub(1))
        .map(|k| k + 1)
}

/// The jumpers generated without a drawn connection (TRM-014, CON-043): closed switching
/// jumpers from a terminal to the next of its strip, per side; and, with the project setting,
/// PE terminals with rail contact joined in strip order by direct connections. Each is
/// `(from, to, function definition)`.
pub fn generated(doc: &Document, index: &Index, pe_rail: bool) -> Vec<(End, End, &'static str)> {
    let mut out = Vec::new();
    for s in &index.strips {
        for w in s.terminals.windows(2) {
            let (Some(a), Some(b)) = (doc.get(w[0]), doc.get(w[1])) else {
                continue;
            };
            for internal in [false, true] {
                if closed(a, internal)
                    && let (Some(pa), Some(pb)) =
                        (side_point(doc, a, internal), side_point(doc, b, internal))
                {
                    out.push((
                        End {
                            function: a.id,
                            point: pa,
                        },
                        End {
                            function: b.id,
                            point: pb,
                        },
                        SWITCHING,
                    ));
                }
            }
        }
        if pe_rail {
            let rails: Vec<&Object> = s
                .terminals
                .iter()
                .filter_map(|id| doc.get(*id))
                .filter(|o| is_pe(o) && is_rail_contact(o))
                .collect();
            for w in rails.windows(2) {
                out.push((
                    End {
                        function: w[0].id,
                        point: 1,
                    },
                    End {
                        function: w[1].id,
                        point: 1,
                    },
                    DIRECT,
                ));
            }
        }
    }
    out
}

/// Whether `o`'s definition is a PE terminal with rail contact (CON-043).
fn is_rail_contact(o: &Object) -> bool {
    Function(o)
        .definition()
        .is_some_and(|d| d.name().to_lowercase().contains("rail contact"))
}

/// Whether the internal and external sides of terminal `o` are cut: an isolating terminal
/// opened (TRM-014).
pub fn is_opened(o: &Object) -> bool {
    matches!(o.get(OPENED_KEY), Some(Value::Bool(true)))
}

/// The saddle jumper slot of a connection: 0 automatic, else 1 to 5 (TRM-013).
pub fn slot(c: &Object) -> i64 {
    c.get(SLOT_KEY).and_then(Value::as_int).unwrap_or(0)
}

/// The project settings of CON-043, read for the connection update.
pub fn options(s: &crate::settings::Settings) -> (bool, bool) {
    (s.bool(PE_RAIL_SETTING), s.bool(DIRECT_PINS_SETTING))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Session;
    use crate::identifier::Block;
    use crate::props::PropertyRegistry;
    use crate::symbol::VariantName;
    use crate::symbol_starter;
    use seized_geom::pt;

    fn def(name: &str) -> String {
        crate::function_definitions::library()
            .definitions
            .iter()
            .find(|d| d.name() == name)
            .unwrap()
            .key
            .clone()
    }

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

    /// A column of terminals of strip X1 with `definition`, designations 1… from the top,
    /// 40 mm apart: each joined to the next by a drawn line.
    fn column(s: &mut Session, page: ObjectId, n: usize, definition: &str) -> Vec<ObjectId> {
        (0..n)
            .map(|k| {
                let sym = crate::component::symbol(&s.doc, symbol_starter::NAME, 23).unwrap();
                let (id, mut ch) = crate::component::place(
                    &s.doc,
                    page,
                    symbol_starter::NAME,
                    &sym,
                    VariantName::A,
                    pt(20.0, 200.0 - 40.0 * k as f64),
                    &Completion::default(),
                )
                .unwrap();
                ch.extend([
                    Change::set(id, function::DEFINITION_KEY, Value::Text(definition.into())),
                    Change::set(id, Block::Device.key(), Value::Text("X1".into())),
                    Change::set(
                        id,
                        terminal::DESIGNATION_KEY,
                        Value::Text((k + 1).to_string()),
                    ),
                ]);
                s.commit("place", ch).unwrap();
                id
            })
            .collect()
    }

    fn update(s: &mut Session) {
        let ch = crate::connection::regenerate(&s.doc, &s.connections);
        s.commit_system("update", ch).unwrap();
    }

    /// The connections' definitions' last parts, sorted.
    fn kinds(s: &Session) -> Vec<String> {
        let mut v: Vec<String> = crate::connection::connections(&s.doc)
            .map(|c| {
                c.0.text(crate::connection::DEFINITION_KEY)
                    .rsplit('/')
                    .next()
                    .unwrap_or("")
                    .to_string()
            })
            .collect();
        v.sort();
        v
    }

    use crate::function;

    #[test]
    fn neighbours_get_saddle_jumpers_unless_the_option_forbids() {
        // TRM-011 acceptance: three adjacent saddle-capable terminals drawn connected give
        // saddle jumpers; with "No automatic jumper" wire jumpers.
        let (mut s, page) = setup();
        let ids = column(
            &mut s,
            page,
            3,
            &def("Terminal with saddle jumper, 2 connection points"),
        );
        update(&mut s);
        assert_eq!(kinds(&s), [SADDLE, SADDLE]);
        s.commit(
            "option",
            vec![Change::set(
                ids[1],
                OPTION_KEY,
                Value::Int(SaddleOption::None.code()),
            )],
        )
        .unwrap();
        update(&mut s);
        assert_eq!(kinds(&s), [WIRE, WIRE]);
    }

    #[test]
    fn pe_terminals_make_direct_connections_and_rails_join() {
        // TRM-015 acceptance: two PE terminals drawn connected give a direct connection;
        // CON-043 acceptance: with the rail option, three adjacent PE terminals with rail
        // contact get chained direct connections.
        let (mut s, page) = setup();
        column(
            &mut s,
            page,
            2,
            &def("PE terminal with rail contact, 2 connection points"),
        );
        update(&mut s);
        assert_eq!(kinds(&s), [DIRECT]);
        let (mut s, page) = setup();
        let rail = def("PE terminal with rail contact, 2 connection points");
        // Side by side, not drawn connected.
        for k in 0..3 {
            let sym = crate::component::symbol(&s.doc, symbol_starter::NAME, 23).unwrap();
            let (id, mut ch) = crate::component::place(
                &s.doc,
                page,
                symbol_starter::NAME,
                &sym,
                VariantName::A,
                pt(20.0 + 20.0 * k as f64, 100.0),
                &Completion::default(),
            )
            .unwrap();
            ch.extend([
                Change::set(id, function::DEFINITION_KEY, Value::Text(rail.clone())),
                Change::set(id, Block::Device.key(), Value::Text("X9".into())),
                Change::set(
                    id,
                    terminal::DESIGNATION_KEY,
                    Value::Text((k + 1).to_string()),
                ),
            ]);
            s.commit("place", ch).unwrap();
        }
        update(&mut s);
        assert!(kinds(&s).is_empty());
        s.connections.pe_rail = true;
        update(&mut s);
        assert_eq!(kinds(&s), [DIRECT, DIRECT]);
    }

    #[test]
    fn closed_switching_jumpers_join_the_next_terminal_and_opened_ones_cut() {
        // TRM-014: closed on the external side, a switching jumper joins terminal 1 to 2;
        // an opened isolating terminal passes nothing from side to side.
        let (mut s, page) = setup();
        let general = def("Terminal, general, 2 connection points");
        let mut ids = Vec::new();
        for k in 0..2 {
            let sym = crate::component::symbol(&s.doc, symbol_starter::NAME, 23).unwrap();
            let (id, mut ch) = crate::component::place(
                &s.doc,
                page,
                symbol_starter::NAME,
                &sym,
                VariantName::A,
                pt(20.0 + 20.0 * k as f64, 100.0),
                &Completion::default(),
            )
            .unwrap();
            ch.extend([
                Change::set(id, function::DEFINITION_KEY, Value::Text(general.clone())),
                Change::set(id, Block::Device.key(), Value::Text("X3".into())),
                Change::set(
                    id,
                    terminal::DESIGNATION_KEY,
                    Value::Text((k + 1).to_string()),
                ),
            ]);
            s.commit("place", ch).unwrap();
            ids.push(id);
        }
        update(&mut s);
        assert!(kinds(&s).is_empty());
        s.commit(
            "closed",
            vec![Change::set(ids[0], SWITCHING_EXTERNAL_KEY, Value::Int(1))],
        )
        .unwrap();
        update(&mut s);
        assert_eq!(kinds(&s), [SWITCHING]);
        let o = s.doc.get(ids[0]).unwrap();
        assert!(!crate::potential::internal_links(o).is_empty());
        s.commit(
            "opened",
            vec![Change::set(ids[0], OPENED_KEY, Value::Bool(true))],
        )
        .unwrap();
        assert!(crate::potential::internal_links(s.doc.get(ids[0]).unwrap()).is_empty());
    }

    #[test]
    fn manual_saddle_jumpers_are_stored_on_their_start() {
        // TRM-012 acceptance: a manual jumper X1:1, X1:3, X1:5 is "2/0;2/0" on X1:1; a
        // terminal inserted between redirects it without changing the text.
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        s.commit_system(
            "root",
            vec![Change::Insert(Object::new(crate::props::class::PROJECT))],
        )
        .unwrap();
        let general = def("Terminal, general, with saddle jumper, 2 connection points");
        let add = |s: &mut Session, d: &str| {
            let mut o = Object::new(function::CLASS);
            o.props
                .insert_raw(function::DEFINITION_KEY, 0, Value::Text(general.clone()));
            o.props
                .insert_raw(Block::Device.key(), 0, Value::Text("X1".into()));
            o.props
                .insert_raw(terminal::DESIGNATION_KEY, 0, Value::Text(d.into()));
            let id = o.id;
            s.commit("t", vec![Change::Insert(o)]).unwrap();
            id
        };
        let ids: Vec<ObjectId> = (1..=5).map(|k| add(&mut s, &k.to_string())).collect();
        let c = Completion::default();
        let index = Index::of(&s.doc, &c);
        let ch = create_manual(&s.doc, &index, &[ids[0], ids[2], ids[4]], true).unwrap();
        s.commit("manual", ch).unwrap();
        assert_eq!(
            stored(s.doc.get(ids[0]).unwrap(), MANUAL_INTERNAL_KEY),
            "2/0;2/0"
        );
        let ends = |s: &Session| -> Vec<Option<String>> {
            manual(&s.doc, &Index::of(&s.doc, &c))
                .iter()
                .map(|m| {
                    m.to.map(|t| terminal::designation(s.doc.get(t).unwrap()).to_string())
                })
                .collect()
        };
        assert_eq!(ends(&s), [Some("3".into()), Some("5".into())]);
        add(&mut s, "2a");
        assert_eq!(
            ends(&s),
            [Some("2a".into()), Some("4".into())],
            "redirected"
        );
        assert_eq!(
            stored(s.doc.get(ids[0]).unwrap(), MANUAL_INTERNAL_KEY),
            "2/0;2/0"
        );
        // A step past the strip's end is defective.
        s.commit(
            "far",
            vec![store(ids[0], MANUAL_EXTERNAL_KEY, "9/0".into())],
        )
        .unwrap();
        assert!(
            manual(&s.doc, &Index::of(&s.doc, &c))
                .iter()
                .any(|m| m.to.is_none())
        );
        assert_eq!(
            messages(&s.doc, &Index::of(&s.doc, &c)).len(),
            1,
            "defective"
        );
        let ch = delete_manual(&s.doc, &[ids[0]], false);
        s.commit("delete", ch).unwrap();
        assert!(
            manual(&s.doc, &Index::of(&s.doc, &c))
                .iter()
                .all(|m| m.to.is_some())
        );
    }
}
