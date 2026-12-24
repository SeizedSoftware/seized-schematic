//! Terminal and plug reports (T5.22; spec RPT-016, FDEF-050, FDEF-051, TRM-002, TRM-019,
//! TRM-025, TRM-037, TRM-041; ADR-0079): the records of the terminal diagram, terminal
//! line-up diagram, terminal-connection diagram, terminal-strip overview, plug diagram,
//! pin-connection diagram and plug overview.
//!
//! A terminal's or pin's two sides come from its connection point logic (internal or
//! external, TRM-016). Each side gives three indexed elements: its connections (also as
//! "connection/cable", the connection carrying its cable's DT), the functions they lead to
//! and the cables they belong to. Associated distributed terminals are one terminal in
//! reports (TRM-017): the first of a group carries the connections of all of them.

use std::collections::{HashMap, HashSet};

use crate::device_tag::Completion;
use crate::form_fill::Record;
use crate::function::Function;
use crate::object::{Document, Object, ObjectId};
use crate::report::{Item, parts_of, sorting_of};
use crate::value::Value;

pub const TERMINAL_DIAGRAM: &str = "terminal_diagram";
pub const TERMINAL_LINE_UP_DIAGRAM: &str = "terminal_line_up_diagram";
pub const TERMINAL_CONNECTION_DIAGRAM: &str = "terminal_connection_diagram";
pub const TERMINAL_STRIP_OVERVIEW: &str = "terminal_strip_overview";
pub const PLUG_DIAGRAM: &str = "plug_diagram";
pub const PIN_CONNECTION_DIAGRAM: &str = "pin_connection_diagram";
pub const PLUG_OVERVIEW: &str = "plug_overview";

/// The terminal and plug report types, in the order they are generated.
pub const TYPES: [&str; 7] = [
    TERMINAL_DIAGRAM,
    TERMINAL_CONNECTION_DIAGRAM,
    TERMINAL_LINE_UP_DIAGRAM,
    TERMINAL_STRIP_OVERVIEW,
    PLUG_DIAGRAM,
    PIN_CONNECTION_DIAGRAM,
    PLUG_OVERVIEW,
];

/// The forms strip and plug definitions name for their diagrams (TRM-025, TRM-041, RPT-028).
pub const DIAGRAM_FORM_KEY: &str = "terminal_plug_diagram_form";
pub const CONNECTION_DIAGRAM_FORM_KEY: &str = "terminal_plug_connection_diagram_form";

/// The forms the project's strip and plug definitions name for report type `report_type`
/// (RPT-028): what generating it needs the project to hold.
pub fn own_forms(doc: &Document, report_type: &str) -> Vec<String> {
    let key = match report_type {
        TERMINAL_DIAGRAM | PLUG_DIAGRAM => DIAGRAM_FORM_KEY,
        TERMINAL_CONNECTION_DIAGRAM | PIN_CONNECTION_DIAGRAM => CONNECTION_DIAGRAM_FORM_KEY,
        _ => return Vec::new(),
    };
    let plug = matches!(report_type, PLUG_DIAGRAM | PIN_CONNECTION_DIAGRAM);
    let mut out: Vec<String> = doc
        .of_class(crate::function::CLASS)
        .filter(|o| {
            if plug {
                crate::plug::is_plug_definition(o)
            } else {
                crate::terminal::is_strip_definition(o)
            }
        })
        .filter_map(|o| own_form(Some(o), key))
        .collect();
    out.sort();
    out.dedup();
    out
}

/// The form definition `def` names under `key`, if any.
fn own_form(def: Option<&Object>, key: &str) -> Option<String> {
    def.map(|d| d.text(key).trim().to_string())
        .filter(|f| !f.is_empty())
}

/// The output suppression flags of strip and plug definitions (TRM-025, TRM-041).
pub const NO_LINE_UP_KEY: &str = "no_output_to_terminal_line_up_diagram";

/// The records of terminal or plug report `report_type`; none for other types.
/// With the form's "connection point-specific output" (TRM-016) the terminal diagram and the
/// terminal-connection diagram write a row per internal/external point pair.
pub fn records<'a>(
    doc: &'a Document,
    c: &Completion,
    report_type: &str,
    form: &crate::form::Form,
    settings: &crate::report::RecordSettings,
) -> Option<Vec<Item<'a>>> {
    // MD-032: the data-area placeholders each chart has, by chart name ("external",
    // "internal", "via_form_position/5"), and the form positions charted.
    let mut chart_slots: HashMap<String, usize> = HashMap::new();
    let mut position_charts: Vec<u8> = Vec::new();
    for p in &form.placeholders {
        let element = p.record_element();
        if let Some(name) = element.strip_prefix("cable_chart_data_area_") {
            let n = chart_slots.entry(name.to_string()).or_default();
            *n = (*n).max(usize::from(p.index.max(1)));
        }
        if p.by_form_position() && !position_charts.contains(&p.form_position_mask()) {
            position_charts.push(p.form_position_mask());
        }
    }
    let x = Context {
        doc,
        defaults: settings.connection_defaults.clone(),
        individual_replaced: settings.individual_replaced,
        chart_slots,
        position_charts,
        diagram: form.connection_diagram.clone(),
        cables: cable_index(doc, c),
        strips: crate::terminal::strips(doc, c)
            .into_iter()
            .filter(|s| s.terminals.len() >= settings.min_terminals)
            .collect(),
        jumpers: HashMap::new(),
        plugs: crate::plug::plugs(doc, c)
            .into_iter()
            .filter(|p| {
                p.pins
                    .iter()
                    .filter_map(|x| doc.get(*x))
                    .filter(|x| crate::plug::end(x) != crate::plug::PinEnd::Female)
                    .count()
                    >= settings.min_male_pins
            })
            .collect(),
    };
    let x = Context {
        jumpers: jumper_groups(doc, c, &x.strips, settings.pe_rail),
        ..x
    };
    let points = form.point_specific;
    Some(match report_type {
        TERMINAL_DIAGRAM => terminal_rows(&x, Kind::Diagram, points),
        TERMINAL_CONNECTION_DIAGRAM => terminal_rows(&x, Kind::Connection, points),
        TERMINAL_LINE_UP_DIAGRAM => terminal_rows(&x, Kind::LineUp, false),
        TERMINAL_STRIP_OVERVIEW => strip_overview(&x),
        PLUG_DIAGRAM => pin_rows(&x, false),
        PIN_CONNECTION_DIAGRAM => pin_rows(&x, true),
        PLUG_OVERVIEW => plug_overview(&x),
        _ => return None,
    })
}

/// The jumpers between the terminals of each strip, per side (MD-045): drawn connections
/// between two terminals of one strip on the same side, and the generated ones (TRM-014,
/// CON-043). Internal-to-external jumpers are none (TRM-016). Associated distributed
/// terminals count as their first. Each terminal of a jumper of two or more maps to the
/// jumper's key.
fn jumper_groups(
    doc: &Document,
    c: &Completion,
    strips: &[crate::terminal::Strip],
    pe_rail: bool,
) -> HashMap<(ObjectId, bool), String> {
    let mut strip_of: HashMap<ObjectId, usize> = HashMap::new();
    for (k, s) in strips.iter().enumerate() {
        for t in &s.terminals {
            strip_of.insert(*t, k);
        }
    }
    let reported = |id: ObjectId| {
        doc.get(id)
            .and_then(|o| crate::distributed::first(doc, &crate::distributed::group_of(doc, o)))
            .unwrap_or(id)
    };
    let side = |e: &crate::connection::End| {
        doc.get(e.function).map(|o| {
            crate::terminal::internal_sides(doc, o)
                .get(e.point.wrapping_sub(1))
                .copied()
                .unwrap_or(false)
        })
    };
    let mut pairs: Vec<(crate::connection::End, crate::connection::End)> =
        crate::connection::connections(doc)
            .filter_map(|k| Some((k.source()?, k.target()?)))
            .collect();
    let index = crate::jumper::Index::of(doc, c);
    pairs.extend(
        crate::jumper::generated(doc, &index, pe_rail)
            .into_iter()
            .map(|(a, b, _)| (a, b)),
    );
    // Union-find over (terminal, side).
    let mut parent: HashMap<(ObjectId, bool), (ObjectId, bool)> = HashMap::new();
    fn root(
        p: &mut HashMap<(ObjectId, bool), (ObjectId, bool)>,
        x: (ObjectId, bool),
    ) -> (ObjectId, bool) {
        let mut x = x;
        while let Some(&y) = p.get(&x) {
            if y == x {
                break;
            }
            x = y;
        }
        x
    }
    for (a, b) in pairs {
        let (Some(sa), Some(sb)) = (strip_of.get(&a.function), strip_of.get(&b.function)) else {
            continue;
        };
        if sa != sb {
            continue;
        }
        let (Some(ia), Some(ib)) = (side(&a), side(&b)) else {
            continue;
        };
        let (x, y) = ((reported(a.function), ia), (reported(b.function), ib));
        if ia != ib || x == y {
            continue;
        }
        parent.entry(x).or_insert(x);
        parent.entry(y).or_insert(y);
        let (rx, ry) = (root(&mut parent, x), root(&mut parent, y));
        if rx != ry {
            parent.insert(rx.max(ry), rx.min(ry));
        }
    }
    let keys: Vec<(ObjectId, bool)> = parent.keys().copied().collect();
    keys.into_iter()
        .map(|k| {
            let r = root(&mut parent, k);
            (k, format!("{}:{}", r.0, u8::from(r.1)))
        })
        .collect()
}

/// What the resolvers read: the strips and plugs reported (RPT-021: restricted by size)
/// and the cable of each cable connection.
struct Context<'a> {
    doc: &'a Document,
    /// What a cable chart compares individual connections with (MD-032).
    defaults: Vec<(&'static str, Value)>,
    individual_replaced: bool,
    /// The data-area placeholders of the form's cable charts, by chart name ("external",
    /// "internal", "via_form_position/5"): individual connections fill them from the far
    /// end (MD-032).
    chart_slots: HashMap<String, usize>,
    /// The form positions of the form's "via form position" charts, as masks (MD-032).
    position_charts: Vec<u8>,
    /// The form's connection diagram properties (MD-033).
    diagram: crate::form::ConnectionDiagram,
    cables: HashMap<ObjectId, ObjectId>,
    /// The jumper each reported terminal joins per side (external, internal), by key.
    jumpers: HashMap<(ObjectId, bool), String>,
    strips: Vec<crate::terminal::Strip>,
    plugs: Vec<crate::plug::Plug>,
}

/// The cable main function each cable connection belongs to (CAB-002).
pub(crate) fn cable_index(doc: &Document, c: &Completion) -> HashMap<ObjectId, ObjectId> {
    let mut out = HashMap::new();
    for k in crate::cable::cables(doc, c) {
        let main = k
            .functions
            .iter()
            .copied()
            .find(|f| doc.get(*f).is_some_and(|o| Function(o).is_main()))
            .or_else(|| k.functions.first().copied());
        if let Some(main) = main {
            for conn in &k.connections {
                out.insert(*conn, main);
            }
        }
    }
    out
}

/// One side of a terminal or pin: its connections, the functions at their other ends and
/// the cables they belong to, each once, in connection order.
#[derive(Default)]
pub(crate) struct Side<'a> {
    pub(crate) connections: Vec<&'a Object>,
    targets: Vec<&'a Object>,
    /// The connection point reached at each target, in the order of `targets`.
    target_points: Vec<usize>,
    cables: Vec<&'a Object>,
}

pub(crate) fn side<'a>(
    doc: &'a Document,
    members: &[&Object],
    internal: bool,
    cables: &HashMap<ObjectId, ObjectId>,
) -> Side<'a> {
    let own: HashSet<ObjectId> = members.iter().map(|m| m.id).collect();
    let mut s = Side::default();
    let push = |v: &mut Vec<&'a Object>, o: &'a Object| {
        if !v.iter().any(|x| x.id == o.id) {
            v.push(o);
        }
    };
    for m in members {
        for k in crate::strip_edit::connections_at(doc, m, Some(internal)) {
            push(&mut s.connections, k.0);
            for e in [k.source(), k.target()].into_iter().flatten() {
                if !own.contains(&e.function)
                    && let Some(t) = doc.get(e.function)
                    && !s.targets.iter().any(|x| x.id == t.id)
                {
                    s.targets.push(t);
                    s.target_points.push(e.point);
                }
            }
            if let Some(cable) = cables.get(&k.0.id).and_then(|id| doc.get(*id)) {
                push(&mut s.cables, cable);
            }
        }
    }
    s
}

/// The "via form position" elements of a terminal or plug diagram row (FDEF-050, FDEF-051,
/// TRM-027): the connections, their cables and targets at `points` (member, point from 1),
/// each at the index of its point's form position (A = 1 … D = 4).
fn add_form_positions<'a>(
    record: &mut Record<'a>,
    doc: &'a Document,
    points: &[(&Object, usize)],
    cables: &HashMap<ObjectId, ObjectId>,
) {
    for (m, point) in points {
        let Some(logic) = Function(m).logic().get(point.wrapping_sub(1)).cloned() else {
            continue;
        };
        let position = i64::from(logic.form_position());
        let s = side_at(doc, m, *point, cables);
        for (element, objects) in [
            ("connection_via_form_position", &s.connections),
            ("connection_cable_via_form_position", &s.connections),
            ("target_via_form_position", &s.targets),
        ] {
            for o in objects {
                record.objects.entry(element.into()).or_default().push(o);
                record
                    .positions
                    .entry(element.into())
                    .or_default()
                    .push(position);
            }
        }
    }
}

/// The connections at the points of `members` whose form position is in `mask` (A in bit
/// 0), each once (TRM-027, MD-032).
fn at_positions<'a>(
    doc: &'a Document,
    members: &[&Object],
    mask: u8,
    cables: &HashMap<ObjectId, ObjectId>,
) -> Vec<&'a Object> {
    let mut out: Vec<&'a Object> = Vec::new();
    for m in members {
        for (k, l) in Function(m).logic().iter().enumerate() {
            if mask & (1 << (l.form_position() - 1)) == 0 {
                continue;
            }
            for c in side_at(doc, m, k + 1, cables).connections {
                if !out.iter().any(|x| x.id == c.id) {
                    out.push(c);
                }
            }
        }
    }
    out
}

/// The cable charts of a strip or plug end (MD-032): one per side and one per form
/// positions charted, by chart name.
fn charts<'a>(x: &Context<'a>, terminals: &[&Object]) -> Vec<(String, Vec<Column<'a>>)> {
    let mut out: Vec<(String, Vec<Column<'a>>)> = [("external", false), ("internal", true)]
        .into_iter()
        .map(|(name, internal)| {
            let s = side(x.doc, terminals, internal, &x.cables);
            (name.to_string(), chart_columns(x, &s.connections, name))
        })
        .collect();
    for mask in &x.position_charts {
        let name = format!("via_form_position/{mask}");
        let connections = at_positions(x.doc, terminals, *mask, &x.cables);
        let columns = chart_columns(x, &connections, &name);
        out.push((name, columns));
    }
    out
}

/// A row's cells in every chart of `charts` (MD-032): its connections on each side and at
/// each form positions charted.
fn add_charts<'a>(
    record: &mut Record<'a>,
    x: &Context<'a>,
    charts: &[(String, Vec<Column<'a>>)],
    members: &[&Object],
) {
    for (name, columns) in charts {
        let row = match name.as_str() {
            "external" => side(x.doc, members, false, &x.cables).connections,
            "internal" => side(x.doc, members, true, &x.cables).connections,
            other => {
                let mask = other
                    .strip_prefix("via_form_position/")
                    .and_then(|m| m.parse().ok())
                    .unwrap_or(0);
                at_positions(x.doc, members, mask, &x.cables)
            }
        };
        add_chart(record, columns, &row, name);
    }
}

/// Every connection point of `members`, (member, point from 1).
fn all_points<'a>(members: &[&'a Object]) -> Vec<(&'a Object, usize)> {
    members
        .iter()
        .flat_map(|m| (1..=Function(m).point_count()).map(move |p| (*m, p)))
        .collect()
}

/// The connections at point `point` of `member` and what they lead to (TRM-016).
fn side_at<'a>(
    doc: &'a Document,
    member: &Object,
    point: usize,
    cables: &HashMap<ObjectId, ObjectId>,
) -> Side<'a> {
    let mut s = Side::default();
    for k in crate::connection::connections(doc) {
        let ends: Vec<crate::connection::End> =
            [k.source(), k.target()].into_iter().flatten().collect();
        if !ends
            .iter()
            .any(|e| e.function == member.id && e.point == point)
        {
            continue;
        }
        s.connections.push(k.0);
        for e in ends {
            if e.function != member.id
                && let Some(t) = doc.get(e.function)
                && !s.targets.iter().any(|x| x.id == t.id)
            {
                s.targets.push(t);
                s.target_points.push(e.point);
            }
        }
        if let Some(cable) = cables.get(&k.0.id).and_then(|id| doc.get(*id))
            && !s.cables.iter().any(|x| x.id == cable.id)
        {
            s.cables.push(cable);
        }
    }
    s
}

/// The rows of point-specific output (TRM-016): the points of each side in order, saddle
/// jumper points left out (their jumpers go with the other points), internal and external
/// paired row by row. A terminal with more points on one side takes more rows.
type PointPair<'a> = (Option<(&'a Object, usize)>, Option<(&'a Object, usize)>);

fn point_pairs<'a>(doc: &Document, members: &[&'a Object]) -> Vec<PointPair<'a>> {
    let mut internal = Vec::new();
    let mut external = Vec::new();
    for m in members {
        let logic = Function(m).logic();
        let sides = crate::terminal::internal_sides(doc, m);
        for (k, l) in logic.iter().enumerate() {
            if l.kind == crate::point_logic::PointKind::SaddleJumper {
                continue;
            }
            if sides.get(k).copied().unwrap_or(false) {
                internal.push((*m, k + 1));
            } else {
                external.push((*m, k + 1));
            }
        }
    }
    (0..internal.len().max(external.len()))
        .map(|n| (internal.get(n).copied(), external.get(n).copied()))
        .collect()
}

/// One column of a cable chart (MD-032): a cable's connections, or individual connections
/// with the same header values; its header object (the cable, or the column's first
/// connection) and its index in the chart.
struct Column<'a> {
    header: &'a Object,
    index: i64,
    members: HashSet<ObjectId>,
}

/// The columns of cable chart `name` of a strip or a plug end, from its `connections` (one
/// side's, or those of some form positions) (MD-032): the cables by DT, then the individual connections that differ from the
/// project's defaults, merged by their cross-section, unit and remark (and colour when a
/// replacement character stands for them), filling the chart from its far end.
fn chart_columns<'a>(x: &Context<'a>, connections: &[&'a Object], name: &str) -> Vec<Column<'a>> {
    let doc = x.doc;
    let mut cable_columns: Vec<(String, Column<'a>)> = Vec::new();
    let mut individual: Vec<(Vec<String>, Column<'a>)> = Vec::new();
    for k in connections {
        if let Some(cable) = x.cables.get(&k.id).and_then(|id| doc.get(*id)) {
            match cable_columns
                .iter_mut()
                .find(|(_, c)| c.header.id == cable.id)
            {
                Some((_, c)) => {
                    c.members.insert(k.id);
                }
                None => cable_columns.push((
                    cable
                        .text(crate::identifier::Block::Device.key())
                        .to_string(),
                    Column {
                        header: cable,
                        index: 0,
                        members: [k.id].into_iter().collect(),
                    },
                )),
            }
            continue;
        }
        let differs = crate::report::CHART_KEYS.iter().any(|key| {
            let default = x.defaults.iter().find(|(d, _)| d == key).map(|(_, v)| v);
            match (k.get(key), default) {
                (Some(v), Some(d)) => v != d,
                (Some(v), None) => !blank(v),
                (None, Some(_)) => true,
                (None, None) => false,
            }
        });
        if !differs {
            continue;
        }
        let mut keys = vec![
            crate::connection_data::CROSS_SECTION_KEY,
            crate::connection_data::CROSS_SECTION_UNIT_KEY,
            crate::connection_data::REMARK_KEY,
        ];
        if x.individual_replaced {
            keys.push(crate::connection_data::COLOR_KEY);
        }
        let values: Vec<String> = keys
            .iter()
            .map(|key| k.get(key).map(|v| format!("{v:?}")).unwrap_or_default())
            .collect();
        match individual.iter_mut().find(|(v, _)| *v == values) {
            Some((_, c)) => {
                c.members.insert(k.id);
            }
            None => individual.push((
                values,
                Column {
                    header: k,
                    index: 0,
                    members: [k.id].into_iter().collect(),
                },
            )),
        }
    }
    cable_columns.sort_by(|a, b| {
        crate::page::NaturalKey::new(&a.0).cmp(&crate::page::NaturalKey::new(&b.0))
    });
    let mut out: Vec<Column<'a>> = Vec::new();
    for (n, (_, mut c)) in cable_columns.into_iter().enumerate() {
        c.index = n as i64 + 1;
        out.push(c);
    }
    let last = x.chart_slots.get(name).copied().unwrap_or(0);
    let cables_used = out.len();
    for (n, (_, mut c)) in individual.into_iter().enumerate() {
        // From the far end when the form's chart is known, else after the cables.
        c.index = if last > 0 {
            last as i64 - n as i64
        } else {
            (cables_used + n) as i64 + 1
        };
        out.push(c);
    }
    out
}

/// Whether `v` holds nothing: an empty text, in any language.
fn blank(v: &Value) -> bool {
    match v {
        Value::Text(t) => t.trim().is_empty(),
        Value::MlText(m) => m
            .languages()
            .all(|l| m.get_exact(l).is_none_or(|t| t.trim().is_empty())),
        _ => false,
    }
}

/// A row's cable chart elements of one side (MD-032): the columns' headers and, per
/// column, the row's connection in it, at the column's index.
fn add_chart<'a>(record: &mut Record<'a>, columns: &[Column<'a>], row: &[&'a Object], name: &str) {
    let headers = format!("cable_chart_header_{name}");
    record
        .objects
        .insert(headers.clone(), columns.iter().map(|c| c.header).collect());
    record
        .positions
        .insert(headers, columns.iter().map(|c| c.index).collect());
    if name == "external" {
        record.objects.insert(
            "cable_chart_header".into(),
            columns.iter().map(|c| c.header).collect(),
        );
        record.positions.insert(
            "cable_chart_header".into(),
            columns.iter().map(|c| c.index).collect(),
        );
    }
    let mut cells: Vec<(&'a Object, i64)> = Vec::new();
    for c in columns {
        if let Some(k) = row.iter().find(|k| c.members.contains(&k.id)) {
            cells.push((k, c.index));
        }
    }
    let data = format!("cable_chart_data_area_{name}");
    record
        .objects
        .insert(data.clone(), cells.iter().map(|(k, _)| *k).collect());
    record
        .positions
        .insert(data, cells.iter().map(|(_, n)| *n).collect());
}

/// One step of a connection diagram (MD-033): the connection taken and the target and
/// connection point it reaches.
pub(crate) struct Step<'a> {
    pub(crate) connection: &'a Object,
    pub(crate) target: &'a Object,
    pub(crate) point: usize,
}

/// The steps from `own` (a terminal, pin or function, with its associated members) through
/// `first` (MD-033): each target reached; a terminal or pin is passed from the side it is
/// reached on to its other side, by its first other connection there; with `all_devices`,
/// any device whose point reached names others under "target tracking (PLC) to" is passed
/// from that point to them. Tracking stops at other devices, and when a target is met again.
pub(crate) fn steps<'a>(
    doc: &'a Document,
    own: &[ObjectId],
    first: &'a Object,
    all_devices: bool,
) -> Vec<Step<'a>> {
    let mut out = Vec::new();
    let mut seen: HashSet<ObjectId> = own.iter().copied().collect();
    let mut k = first;
    loop {
        let r = crate::connection::ConnectionRef(k);
        let Some(e) = [r.source(), r.target()]
            .into_iter()
            .flatten()
            .find(|e| !seen.contains(&e.function))
        else {
            break;
        };
        let Some(t) = doc.get(e.function) else { break };
        seen.insert(t.id);
        out.push(Step {
            connection: k,
            target: t,
            point: e.point,
        });
        let leaving: Vec<&'a Object> = if crate::terminal::is_terminal(t) || crate::plug::is_pin(t)
        {
            let reached_internal = crate::strip_edit::connections_at(doc, t, Some(true))
                .iter()
                .any(|x| x.0.id == k.id);
            crate::strip_edit::connections_at(doc, t, Some(!reached_internal))
                .into_iter()
                .map(|x| x.0)
                .collect()
        } else if all_devices {
            let f = Function(t);
            let named = f
                .logic()
                .get(e.point.wrapping_sub(1))
                .map(|l| l.tracking_to.trim().to_string())
                .unwrap_or_default();
            if named.is_empty() {
                break;
            }
            f.points_named(&named)
                .into_iter()
                .filter(|p| *p != e.point)
                .flat_map(|p| side_at(doc, t, p, &HashMap::new()).connections)
                .collect()
        } else {
            break;
        };
        let Some(next) = leaving.into_iter().find(|x| x.id != k.id) else {
            break;
        };
        k = next;
    }
    out
}

/// The connection diagram elements of side `name` with `connections` (MD-033): per step
/// (the index, up to the form's step count) its connection, cable, target and the target's
/// connection point (with "only connected connection points", the point reached as the
/// slot of that index); the counter-connection of a step is the connection the next step
/// leaves the target by; the last target is where the steps end. With "display all
/// targets" the first step holds the targets of all the side's connections.
#[allow(clippy::too_many_arguments)]
pub(crate) fn add_steps<'a>(
    record: &mut Record<'a>,
    doc: &'a Document,
    cables: &HashMap<ObjectId, ObjectId>,
    cd: &crate::form::ConnectionDiagram,
    own: &[ObjectId],
    connections: &[&'a Object],
    name: &str,
) {
    let Some(first) = connections.first() else {
        return;
    };
    let steps = steps(doc, own, first, cd.track_all_devices);
    let side = usize::from(name == "internal");
    let shown = match cd.steps[side] {
        0 => 3,
        n => usize::from(n),
    };
    let mut put = |element: String, index: usize, o: &'a Object| {
        record.objects.entry(element.clone()).or_default().push(o);
        record
            .positions
            .entry(element)
            .or_default()
            .push(index as i64);
    };
    let mut firsts: Vec<Step<'a>> = Vec::new();
    if cd.all_targets {
        for k in &connections[1..] {
            if let Some(st) = steps_once(doc, own, k) {
                firsts.push(st);
            }
        }
    }
    for (n, st) in steps.iter().take(shown).enumerate() {
        let index = n + 1;
        let at_step: Vec<&Step<'a>> = if index == 1 {
            std::iter::once(st).chain(&firsts).collect()
        } else {
            vec![st]
        };
        for st in at_step {
            put(format!("connection_{name}_level_1_3"), index, st.connection);
            put(format!("target_{name}_level_1_3"), index, st.target);
            if let Some(cable) = cables.get(&st.connection.id).and_then(|c| doc.get(*c)) {
                put(format!("cable_{name}_level_1_3"), index, cable);
            }
        }
        let point = format!("target_{name}_connection_point_level_1_3");
        put(point.clone(), index, st.target);
        if cd.connected_only() {
            record
                .index_slots
                .insert((point, index as u16), u16::try_from(st.point).unwrap_or(0));
        }
        if let Some(next) = steps.get(index) {
            put(
                format!("target_{name}_counter_connection_level_1_3"),
                index,
                next.connection,
            );
        }
    }
    if let Some(last) = steps.last() {
        record
            .objects
            .insert(format!("last_{name}_target"), vec![last.target]);
    }
    add_plc_points(record, steps.iter().chain(&firsts).map(|st| st.target));
}

/// The first step through `k` alone.
fn steps_once<'a>(doc: &'a Document, own: &[ObjectId], k: &'a Object) -> Option<Step<'a>> {
    let r = crate::connection::ConnectionRef(k);
    let e = [r.source(), r.target()]
        .into_iter()
        .flatten()
        .find(|e| !own.contains(&e.function))?;
    Some(Step {
        connection: k,
        target: doc.get(e.function)?,
        point: e.point,
    })
}

/// FDEF-050, FDEF-051: the PLC connection points a row leads to, either side.
fn add_plc_points<'a>(record: &mut Record<'a>, targets: impl Iterator<Item = &'a Object>) {
    let plc = record
        .objects
        .entry("connected_plc_connection_point".into())
        .or_default();
    for t in targets {
        if crate::plc::is_point(t) && !plc.iter().any(|x| x.id == t.id) {
            plc.push(t);
        }
    }
}

/// The terminal and plug diagram elements of side `name`: its connections, targets and
/// cables, and each connection as its cable (CAB-002).
fn add_side<'a>(record: &mut Record<'a>, s: &Side<'a>, name: &str) {
    record
        .objects
        .insert(format!("connection_{name}"), s.connections.clone());
    record
        .objects
        .insert(format!("target_{name}"), s.targets.clone());
    // A target's indexed properties are read at the connection point the side reaches, so
    // a form can name it (`-K1:2`) with the point's designation.
    for (k, point) in s.target_points.iter().enumerate() {
        if let (Ok(index), Ok(slot)) = (u16::try_from(k + 1), u16::try_from(*point)) {
            record
                .index_slots
                .insert((format!("target_{name}"), index), slot);
        }
    }
    record
        .objects
        .insert(format!("connection_cable_{name}"), s.connections.clone());
    record
        .objects
        .insert(format!("cable_{name}"), s.cables.clone());
    add_plc_points(record, s.targets.iter().copied());
}

fn suppressed(def: Option<&Object>, key: &str) -> bool {
    def.is_some_and(|d| matches!(d.get(key), Some(Value::Bool(true))))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Diagram,
    Connection,
    LineUp,
}

/// One record per terminal (associated distributed terminals as one), strip by strip in
/// strip order; strips their definition keeps out of the report are left out.
fn terminal_rows<'a>(x: &Context<'a>, kind: Kind, point_specific: bool) -> Vec<Item<'a>> {
    let (doc, cables) = (x.doc, &x.cables);
    let flag = match kind {
        Kind::Diagram => crate::plug::NO_DIAGRAM_KEY,
        Kind::Connection => crate::plug::NO_CONNECTION_DIAGRAM_KEY,
        Kind::LineUp => NO_LINE_UP_KEY,
    };
    let mut out = Vec::new();
    for strip in &x.strips {
        let def = strip.definition.and_then(|d| doc.get(d));
        if suppressed(def, flag) {
            continue;
        }
        let terminals: Vec<&Object> = strip.terminals.iter().filter_map(|t| doc.get(*t)).collect();
        let Some(header) = def.or_else(|| terminals.first().copied()) else {
            continue;
        };
        let (strip_refs, strip_parts) = def.map(|d| parts_of(doc, d)).unwrap_or_default();
        // MD-032: one cable chart per side for the strip.
        let charts = if kind == Kind::Diagram {
            charts(x, &terminals)
        } else {
            Vec::new()
        };
        for t in &terminals {
            // TRM-017: associated distributed terminals are reported once, by the first.
            let group = crate::distributed::group_of(doc, t);
            if crate::distributed::first(doc, &group).is_some_and(|f| f != t.id) {
                continue;
            }
            let members: Vec<&Object> = group.iter().filter_map(|g| doc.get(*g)).collect();
            let mut record = Record::with("record", t);
            record.objects.insert("terminal".into(), vec![t]);
            record.objects.insert("terminal_strip".into(), vec![header]);
            record
                .objects
                .insert("terminal_strip_part_reference".into(), strip_refs.clone());
            record.objects.insert(
                "terminal_strip_parts".into(),
                strip_parts.iter().map(|(_, p)| *p).collect(),
            );
            let (refs, parts) = parts_of(doc, t);
            record
                .objects
                .insert("terminal_part_reference".into(), refs);
            record.objects.insert(
                "terminal_parts".into(),
                parts.iter().map(|(_, p)| *p).collect(),
            );
            match kind {
                Kind::Diagram => {
                    let main = terminals
                        .iter()
                        .copied()
                        .find(|m| {
                            crate::terminal::is_main(m)
                                && crate::terminal::designation(m)
                                    == crate::terminal::designation(t)
                        })
                        .unwrap_or(t);
                    record.objects.insert("main_terminal".into(), vec![main]);
                    let (mrefs, mparts) = parts_of(doc, main);
                    record
                        .objects
                        .insert("main_terminal_part_reference".into(), mrefs);
                    record.objects.insert(
                        "main_terminal_part".into(),
                        mparts.iter().map(|(_, p)| *p).collect(),
                    );
                    // MD-032: the strip's charts, this row's cells.
                    add_charts(&mut record, x, &charts, &members);
                    for (name, internal) in [("external", false), ("internal", true)] {
                        let s = side(doc, &members, internal, cables);
                        add_side(&mut record, &s, name);
                    }
                }
                Kind::Connection => {
                    let own: Vec<ObjectId> = members.iter().map(|m| m.id).collect();
                    for (name, internal) in [("external", false), ("internal", true)] {
                        let s = side(doc, &members, internal, cables);
                        add_steps(
                            &mut record,
                            doc,
                            cables,
                            &x.diagram,
                            &own,
                            &s.connections,
                            name,
                        );
                    }
                }
                Kind::LineUp => {
                    // FDEF-050: the terminal's and the strip's parts by product subgroup.
                    let by_subgroup = |mut v: Vec<&'a Object>| {
                        v.sort_by(|a, b| {
                            crate::page::NaturalKey::new(a.text(crate::parts::SUBGROUP_KEY)).cmp(
                                &crate::page::NaturalKey::new(b.text(crate::parts::SUBGROUP_KEY)),
                            )
                        });
                        v
                    };
                    for (from, to) in [
                        ("terminal_parts", "terminal_parts_by_product_subgroups"),
                        (
                            "terminal_strip_parts",
                            "terminal_strip_parts_by_product_subgroups",
                        ),
                    ] {
                        let parts = record.objects.get(from).cloned().unwrap_or_default();
                        record.objects.insert(to.into(), by_subgroup(parts));
                    }
                }
            }
            if kind == Kind::Diagram {
                add_form_positions(&mut record, doc, &all_points(&members), cables);
            }
            record.group = strip.key.clone();
            record.device = strip.key.clone();
            record.header = Some(header);
            record.name = crate::terminal::designation(t).to_string();
            record.jumpers = [
                x.jumpers.get(&(t.id, false)).cloned().unwrap_or_default(),
                x.jumpers.get(&(t.id, true)).cloned().unwrap_or_default(),
            ];
            record.form = match kind {
                Kind::Diagram => own_form(def, DIAGRAM_FORM_KEY),
                Kind::Connection => own_form(def, CONNECTION_DIAGRAM_FORM_KEY),
                Kind::LineUp => None,
            };
            let (identifiers, placement, output_group) = sorting_of(doc, t);
            let rows = if point_specific && kind != Kind::LineUp {
                point_pairs(doc, &members)
                    .into_iter()
                    .map(|(internal, external)| {
                        let mut r = record.clone();
                        // Only this pair's points: the whole sides go.
                        let side_element = |k: &String| {
                            k.starts_with("connection_")
                                || k.starts_with("target_")
                                || k.starts_with("cable_")
                                || k.starts_with("last_")
                        };
                        r.objects.retain(|k, _| !side_element(k));
                        r.positions.retain(|k, _| !side_element(k));
                        r.index_slots.retain(|(k, _), _| !side_element(k));
                        if kind == Kind::Diagram {
                            let pair: Vec<(&Object, usize)> =
                                [internal, external].into_iter().flatten().collect();
                            add_form_positions(&mut r, doc, &pair, cables);
                        }
                        for (name, at) in [("internal", internal), ("external", external)] {
                            let Some((m, point)) = at else { continue };
                            let element = format!("terminal_connection_point_{name}");
                            r.objects.insert(element.clone(), vec![m]);
                            r.slots.insert(element, u16::try_from(point).unwrap_or(0));
                            let s = side_at(doc, m, point, cables);
                            if kind == Kind::Connection {
                                let own = [m.id];
                                add_steps(
                                    &mut r,
                                    doc,
                                    cables,
                                    &x.diagram,
                                    &own,
                                    &s.connections,
                                    name,
                                );
                                continue;
                            }
                            add_side(&mut r, &s, name);
                            // FDEF-050: "via connection point": both of the row's points.
                            if kind == Kind::Diagram {
                                for (element, objects) in [
                                    ("connection_via_connection_point", &s.connections),
                                    ("connection_cable_via_connection_point", &s.connections),
                                    ("target_via_connection_point", &s.targets),
                                    ("cable_chart_data_area_via_connection_point", &s.connections),
                                ] {
                                    let v = r.objects.entry(element.into()).or_default();
                                    for o in objects {
                                        if !v.iter().any(|x| x.id == o.id) {
                                            v.push(o);
                                        }
                                    }
                                }
                            }
                        }
                        r
                    })
                    .collect()
            } else {
                vec![record]
            };
            for record in rows {
                out.push(Item {
                    record,
                    identifiers: identifiers.clone(),
                    placement: placement.clone(),
                    output_group: output_group.clone(),
                    ends: Vec::new(),
                });
            }
        }
    }
    out
}

/// One record per terminal strip (TRM-002), with the targets of all its terminals.
fn strip_overview<'a>(x: &Context<'a>) -> Vec<Item<'a>> {
    let (doc, cables) = (x.doc, &x.cables);
    let mut out = Vec::new();
    for strip in &x.strips {
        let def = strip.definition.and_then(|d| doc.get(d));
        if suppressed(def, crate::plug::NO_OVERVIEW_KEY) {
            continue;
        }
        let terminals: Vec<&Object> = strip.terminals.iter().filter_map(|t| doc.get(*t)).collect();
        let Some(header) = def.or_else(|| terminals.first().copied()) else {
            continue;
        };
        let mut record = Record::with("record", header);
        record.objects.insert("terminal_strip".into(), vec![header]);
        if let Some(d) = def {
            let (refs, parts) = parts_of(doc, d);
            record
                .objects
                .insert("terminal_strip_part_reference".into(), refs);
            record.objects.insert(
                "terminal_strip_parts".into(),
                parts.iter().map(|(_, p)| *p).collect(),
            );
        }
        for (name, internal) in [("external", false), ("internal", true)] {
            let targets = side(doc, &terminals, internal, cables).targets;
            record.objects.insert(format!("target_{name}"), targets);
        }
        record.name = strip.key.clone();
        record.group = strip.key.clone();
        record.device = strip.key.clone();
        let (identifiers, placement, output_group) = sorting_of(doc, header);
        out.push(Item {
            record,
            identifiers,
            placement,
            output_group,
            ends: Vec::new(),
        });
    }
    out
}

/// The plug definition of a plug's end, and of the other end (its counterpiece).
fn plug_ends<'a>(
    doc: &'a Document,
    p: &crate::plug::Plug,
    end: crate::plug::PinEnd,
) -> (Option<&'a Object>, Option<&'a Object>) {
    let of = |e: crate::plug::PinEnd| crate::plug::definition(doc, p, e).and_then(|d| doc.get(d));
    let own = of(end).or_else(|| p.definitions.first().and_then(|d| doc.get(*d)));
    let other = end.opposite().and_then(of);
    (own, other)
}

/// One record per pin, plug by plug in plug order. Male and female pins are on separate
/// pages (FDEF-051): each end is a group and a page break of its own.
fn pin_rows<'a>(x: &Context<'a>, connection_diagram: bool) -> Vec<Item<'a>> {
    let (doc, cables) = (x.doc, &x.cables);
    let flag = if connection_diagram {
        crate::plug::NO_CONNECTION_DIAGRAM_KEY
    } else {
        crate::plug::NO_DIAGRAM_KEY
    };
    let mut out = Vec::new();
    for p in &x.plugs {
        let pins: Vec<&Object> = p.pins.iter().filter_map(|x| doc.get(*x)).collect();
        // Male pins first, then female ones, combined pins with the male ones.
        let mut ordered: Vec<&Object> = pins.clone();
        ordered.sort_by_key(|x| crate::plug::end(x) == crate::plug::PinEnd::Female);
        for pin in ordered {
            let end = crate::plug::end(pin);
            let (def, counterpiece) = plug_ends(doc, p, end);
            // MD-032: the chart of this end's pins.
            let female = end == crate::plug::PinEnd::Female;
            let end_pins: Vec<&Object> = pins
                .iter()
                .copied()
                .filter(|q| (crate::plug::end(q) == crate::plug::PinEnd::Female) == female)
                .collect();
            if suppressed(def, flag) {
                continue;
            }
            let mut record = Record::with("record", pin);
            record.objects.insert("pin".into(), vec![pin]);
            let header = def.unwrap_or(pin);
            record.objects.insert("plug".into(), vec![header]);
            if let Some(cp) = counterpiece {
                record.objects.insert("plug_counterpiece".into(), vec![cp]);
            }
            let end_element = if end == crate::plug::PinEnd::Female {
                "female_pin_end"
            } else {
                "male_pin_end"
            };
            record.objects.insert(end_element.into(), vec![header]);
            let (refs, parts) = parts_of(doc, pin);
            let (prefs, pparts) = def.map(|d| parts_of(doc, d)).unwrap_or_default();
            if connection_diagram {
                record.objects.insert("part_reference".into(), refs);
                record
                    .objects
                    .insert("part".into(), parts.iter().map(|(_, x)| *x).collect());
            } else {
                record.objects.insert("pin_part_reference".into(), refs);
                record
                    .objects
                    .insert("pin_part".into(), parts.iter().map(|(_, x)| *x).collect());
                record.objects.insert("plug_part_reference".into(), prefs);
                record
                    .objects
                    .insert("plug_part".into(), pparts.iter().map(|(_, x)| *x).collect());
            }
            for (name, internal) in [("external", false), ("internal", true)] {
                let s = side(doc, &[pin], internal, cables);
                if connection_diagram {
                    add_steps(
                        &mut record,
                        doc,
                        cables,
                        &x.diagram,
                        &[pin.id],
                        &s.connections,
                        name,
                    );
                } else {
                    add_side(&mut record, &s, name);
                }
            }
            if !connection_diagram {
                // MD-032: the end's charts, this pin's cells.
                add_charts(&mut record, x, &charts(x, &end_pins), &[pin]);
                add_form_positions(&mut record, doc, &all_points(&[pin]), cables);
            }
            let end_key = if end == crate::plug::PinEnd::Female {
                "female"
            } else {
                "male"
            };
            record.form = own_form(
                def,
                if connection_diagram {
                    CONNECTION_DIAGRAM_FORM_KEY
                } else {
                    DIAGRAM_FORM_KEY
                },
            );
            record.group = format!("{}\u{1}{end_key}", p.key);
            record.page_break = record.group.clone();
            record.device = p.key.clone();
            record.header = Some(header);
            record.name = crate::terminal::designation(pin).to_string();
            let (identifiers, placement, output_group) = sorting_of(doc, pin);
            out.push(Item {
                record,
                identifiers,
                placement,
                output_group,
                ends: Vec::new(),
            });
        }
    }
    out
}

/// One record per plug (TRM-037), with its counterpiece and the targets of all its pins.
fn plug_overview<'a>(x: &Context<'a>) -> Vec<Item<'a>> {
    let (doc, cables) = (x.doc, &x.cables);
    let mut out = Vec::new();
    for p in &x.plugs {
        let pins: Vec<&Object> = p.pins.iter().filter_map(|x| doc.get(*x)).collect();
        let (def, counterpiece) = plug_ends(doc, p, crate::plug::PinEnd::Male);
        if suppressed(def, crate::plug::NO_OVERVIEW_KEY) {
            continue;
        }
        let Some(header) = def.or_else(|| pins.first().copied()) else {
            continue;
        };
        let mut record = Record::with("record", header);
        record.objects.insert("plug".into(), vec![header]);
        if let Some(cp) = counterpiece {
            record.objects.insert("plug_counterpiece".into(), vec![cp]);
        }
        let (refs, parts) = parts_of(doc, header);
        record.objects.insert("part_reference".into(), refs);
        record
            .objects
            .insert("part".into(), parts.iter().map(|(_, x)| *x).collect());
        for (name, internal) in [("external", false), ("internal", true)] {
            let targets = side(doc, &pins, internal, cables).targets;
            record.objects.insert(format!("target_{name}"), targets);
        }
        record.name = p.key.clone();
        record.group = p.key.clone();
        record.device = p.key.clone();
        let (identifiers, placement, output_group) = sorting_of(doc, header);
        out.push(Item {
            record,
            identifiers,
            placement,
            output_group,
            ends: Vec::new(),
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::{Change, Session};
    use crate::identifier::Block;
    use crate::props::PropertyRegistry;
    use crate::symbol::VariantName;
    use crate::symbol_starter;
    use seized_geom::pt;

    /// Terminals X1:1 above X1:3 (connected) and X1:2 apart, on one page.
    fn strip() -> (Session, [ObjectId; 3]) {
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
        page.props
            .insert_raw("page_name", 0, Value::Text("1".into()));
        let page_id = page.id;
        changes.push(Change::Insert(page));
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        s.commit_system("setup", changes).unwrap();
        let c = Completion::default();
        let mut place = |d: &str, at: (f64, f64)| {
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
                Change::set(id, crate::terminal::DESIGNATION_KEY, Value::Text(d.into())),
            ]);
            s.commit("t", ch).unwrap();
            id
        };
        let one = place("1", (20.0, 140.0));
        let two = place("2", (60.0, 140.0));
        let three = place("3", (20.0, 100.0));
        (s, [one, two, three])
    }

    /// The records with the project's default record settings.
    fn records<'a>(
        doc: &'a Document,
        c: &Completion,
        report_type: &str,
        form: &crate::form::Form,
    ) -> Option<Vec<Item<'a>>> {
        super::records(
            doc,
            c,
            report_type,
            form,
            &crate::report::RecordSettings::default(),
        )
    }

    fn ids(objects: Option<&Vec<&Object>>) -> Vec<ObjectId> {
        objects.map_or_else(Vec::new, |v| v.iter().map(|o| o.id).collect())
    }

    #[test]
    fn terminal_reports_list_each_terminal_with_its_sides() {
        // RPT-016, FDEF-050: one record per terminal in strip order, its targets by side
        // (TRM-016: below the terminal is external); one record per strip in the overview.
        let (s, [one, two, three]) = strip();
        let c = Completion::default();
        let rows = records(
            &s.doc,
            &c,
            TERMINAL_DIAGRAM,
            &crate::form::Form::new("f", "terminal_diagram"),
        )
        .unwrap();
        let order: Vec<ObjectId> = rows
            .iter()
            .map(|i| i.record.objects["terminal"][0].id)
            .collect();
        assert_eq!(order, [one, two, three]);
        let of = |id: ObjectId| {
            &rows
                .iter()
                .find(|i| i.record.objects["terminal"][0].id == id)
                .unwrap()
                .record
        };
        assert_eq!(ids(of(one).objects.get("target_external")), [three]);
        assert!(ids(of(one).objects.get("target_internal")).is_empty());
        assert_eq!(ids(of(three).objects.get("target_internal")), [one]);
        assert_eq!(of(one).objects["connection_external"].len(), 1);
        assert_eq!(of(one).group, of(three).group, "one strip");
        assert!(ids(of(two).objects.get("target_external")).is_empty());
        // The connection diagram follows terminal 3 to where it leads: nowhere further.
        let rows = records(
            &s.doc,
            &c,
            TERMINAL_CONNECTION_DIAGRAM,
            &crate::form::Form::new("f", "terminal_diagram"),
        )
        .unwrap();
        let first = rows
            .iter()
            .find(|i| i.record.objects["terminal"][0].id == one)
            .unwrap();
        assert_eq!(
            ids(first.record.objects.get("last_external_target")),
            [three]
        );
        assert_eq!(
            ids(first.record.objects.get("target_external_level_1_3")),
            [three]
        );
        // The overview: one strip with the targets of all its terminals.
        let rows = records(
            &s.doc,
            &c,
            TERMINAL_STRIP_OVERVIEW,
            &crate::form::Form::new("f", "terminal_diagram"),
        )
        .unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].record.name, rows[0].record.group);
        // 1 and 3 join within the strip: no target of the strip.
        assert!(rows[0].record.objects["target_external"].is_empty());
        // Other types are none of this module's.
        assert!(
            records(
                &s.doc,
                &c,
                crate::report::PARTS_LIST,
                &crate::form::Form::new("f", "terminal_diagram")
            )
            .is_none()
        );
    }

    #[test]
    fn via_form_position_elements_index_connections_by_their_points_form_position() {
        // TRM-027, FDEF-050: terminal 1's external target (3, below it) is at form position A
        // by default; its points set to C put it at index 3.
        let (mut s, [one, _, three]) = strip();
        let c = Completion::default();
        let form = crate::form::Form::new("f", "terminal_diagram");
        let at = |s: &Session| {
            let rows = records(&s.doc, &c, TERMINAL_DIAGRAM, &form).unwrap();
            let r = &rows
                .iter()
                .find(|i| i.record.objects["terminal"][0].id == one)
                .unwrap()
                .record;
            (
                ids(r.objects.get("target_via_form_position")),
                r.positions
                    .get("target_via_form_position")
                    .cloned()
                    .unwrap_or_default(),
                r.object("target_via_form_position", 1).map(|o| o.id),
            )
        };
        assert_eq!(at(&s), (vec![three], vec![1], Some(three)));
        let points = Function(s.doc.get(one).unwrap()).point_count();
        let set: Vec<Change> = (1..=points)
            .map(|p| Change::SetProp {
                id: one,
                key: crate::function::FORM_POSITION_KEY.into(),
                slot: p as u16,
                value: Some(Value::Int(crate::point_logic::FormPosition::C.code())),
            })
            .collect();
        s.commit("C", set).unwrap();
        let (targets, positions, first) = at(&s);
        assert_eq!((targets, positions, first), (vec![three], vec![3], None));
    }

    #[test]
    fn plug_reports_put_male_and_female_pins_apart() {
        // FDEF-051: male and female pins on separate pages; TRM-041 acceptance: "No output
        // to plug overview" leaves the plug out of the overview.
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        s.commit_system(
            "root",
            vec![Change::Insert(Object::new(crate::props::class::PROJECT))],
        )
        .unwrap();
        let def = |name: &str| {
            crate::function_definitions::library()
                .definitions
                .iter()
                .find(|d| d.name() == name)
                .unwrap()
                .key
                .clone()
        };
        let mut function = |definition: &str, designation: &str| {
            let mut o = Object::new(crate::function::CLASS);
            o.props.insert_raw(
                crate::function::DEFINITION_KEY,
                0,
                Value::Text(def(definition)),
            );
            o.props
                .insert_raw(Block::Device.key(), 0, Value::Text("XS1".into()));
            if !designation.is_empty() {
                o.props.insert_raw(
                    crate::terminal::DESIGNATION_KEY,
                    0,
                    Value::Text(designation.into()),
                );
            }
            let id = o.id;
            s.commit("f", vec![Change::Insert(o)]).unwrap();
            id
        };
        let female = function("Female pin, 2 connection points", "1");
        let male1 = function("Male pin, 2 connection points", "1");
        let male2 = function("Male pin, 2 connection points", "2");
        let male_def = function("Plug definition for male pins", "");
        let female_def = function("Plug definition for female pins", "");
        let c = Completion::default();
        let rows = records(
            &s.doc,
            &c,
            PLUG_DIAGRAM,
            &crate::form::Form::new("f", "terminal_diagram"),
        )
        .unwrap();
        let pins: Vec<ObjectId> = rows.iter().map(|i| i.record.objects["pin"][0].id).collect();
        assert_eq!(pins, [male1, male2, female], "male pins first");
        assert_eq!(rows[0].record.page_break, rows[1].record.page_break);
        assert_ne!(
            rows[1].record.page_break, rows[2].record.page_break,
            "a page each"
        );
        assert_eq!(rows[0].record.objects["plug"][0].id, male_def);
        assert_eq!(
            rows[0].record.objects["plug_counterpiece"][0].id,
            female_def
        );
        assert_eq!(rows[2].record.objects["female_pin_end"][0].id, female_def);
        assert_eq!(
            records(
                &s.doc,
                &c,
                PLUG_OVERVIEW,
                &crate::form::Form::new("f", "terminal_diagram")
            )
            .unwrap()
            .len(),
            1
        );
        assert_eq!(
            records(
                &s.doc,
                &c,
                PIN_CONNECTION_DIAGRAM,
                &crate::form::Form::new("f", "terminal_diagram")
            )
            .unwrap()
            .len(),
            3
        );
        // RPT-021: a plug with fewer male pins than asked is left out; XS1 has two.
        let restricted = |min_male_pins: usize| {
            let settings = crate::report::RecordSettings {
                min_male_pins,
                ..Default::default()
            };
            let form = crate::form::Form::new("f", PLUG_OVERVIEW);
            super::records(&s.doc, &c, PLUG_OVERVIEW, &form, &settings)
                .unwrap()
                .len()
        };
        assert_eq!((restricted(2), restricted(3)), (1, 0));
        // Suppressed: the male end leaves the plug diagram, the plug the overview.
        for key in [crate::plug::NO_DIAGRAM_KEY, crate::plug::NO_OVERVIEW_KEY] {
            s.commit("no", vec![Change::set(male_def, key, Value::Bool(true))])
                .unwrap();
        }
        let pins: Vec<ObjectId> = records(
            &s.doc,
            &c,
            PLUG_DIAGRAM,
            &crate::form::Form::new("f", "terminal_diagram"),
        )
        .unwrap()
        .iter()
        .map(|i| i.record.objects["pin"][0].id)
        .collect();
        assert_eq!(pins, [female]);
        assert!(
            records(
                &s.doc,
                &c,
                PLUG_OVERVIEW,
                &crate::form::Form::new("f", "terminal_diagram")
            )
            .unwrap()
            .is_empty()
        );
    }

    #[test]
    fn point_specific_output_writes_a_row_per_point_pair() {
        // TRM-016: with "connection point-specific output" a terminal's internal and
        // external points are paired row by row, each row with its points' targets only; a
        // point placeholder shows the row's point.
        let (mut s, [one, _, three]) = strip();
        for (t, d) in [(one, ["a", "b"]), (three, ["c", "d"])] {
            let changes = d
                .iter()
                .enumerate()
                .map(|(k, v)| Change::SetProp {
                    id: t,
                    key: crate::symbol::POINT_DESIGNATION.into(),
                    slot: u16::try_from(k + 1).unwrap(),
                    value: Some(Value::Text((*v).into())),
                })
                .collect();
            s.commit("designations", changes).unwrap();
        }
        let c = Completion::default();
        let mut form = crate::form::Form::new("f", TERMINAL_DIAGRAM);
        form.point_specific = true;
        let rows = records(&s.doc, &c, TERMINAL_DIAGRAM, &form).unwrap();
        let of_one: Vec<&Record> = rows
            .iter()
            .map(|i| &i.record)
            .filter(|r| r.objects["terminal"][0].id == one)
            .collect();
        assert_eq!(
            of_one.len(),
            1,
            "one internal and one external point: one row"
        );
        let r = of_one[0];
        assert_eq!(r.slots["terminal_connection_point_internal"], 1);
        assert_eq!(r.slots["terminal_connection_point_external"], 2);
        assert_eq!(ids(r.objects.get("target_external")), [three]);
        assert!(ids(r.objects.get("target_internal")).is_empty());
        assert_eq!(ids(r.objects.get("target_via_connection_point")), [three]);
        // The external point's placeholder shows its designation.
        let settings =
            crate::settings::Settings::new(crate::settings::SettingsRegistry::standard());
        let fmt =
            crate::value::DisplayFormat::from_settings(&settings, crate::value::Lang::new("en"));
        let ctx = crate::derived::Context::new(&s.doc, &settings, fmt);
        let designation = crate::block_format::BlockFormat {
            elements: vec![crate::block_format::Element::Property(
                crate::block_format::PropertyElement {
                    path: Vec::new(),
                    key: crate::symbol::POINT_DESIGNATION.into(),
                    slot: 0,
                    options: Default::default(),
                },
            )],
            ..Default::default()
        };
        let point = r.objects["terminal_connection_point_external"][0];
        assert_eq!(designation.with_slot(2).evaluate(&ctx, point), "b");
        // Off: one row per terminal with whole sides.
        form.point_specific = false;
        let rows = records(&s.doc, &c, TERMINAL_DIAGRAM, &form).unwrap();
        assert_eq!(rows.len(), 3);
        assert!(rows.iter().all(|i| i.record.slots.is_empty()));
    }

    #[test]
    fn a_strip_with_a_form_of_its_own_gets_a_block_with_it() {
        // RPT-028, TRM-025: a strip definition's terminal diagram form overrides the report
        // settings'; updating its block remakes only its strip.
        use crate::report::{
            FORM_KEY, Output, RECORD_FORM_KEY, RecordSettings, ReportSettings, Request,
            USE_FORM_KEY, generate, pages_of, update,
        };
        let (mut s, [one, ..]) = strip();
        let terminal_def = s
            .doc
            .get(one)
            .unwrap()
            .text(crate::function::DEFINITION_KEY)
            .to_string();
        let def = |name: &str| {
            crate::function_definitions::library()
                .definitions
                .iter()
                .find(|d| d.name() == name)
                .unwrap()
                .key
                .clone()
        };
        let mut raw = |definition: String, dt: &str, extra: (&str, &str)| {
            let mut o = Object::new(crate::function::CLASS);
            o.props
                .insert_raw(crate::function::DEFINITION_KEY, 0, Value::Text(definition));
            o.props
                .insert_raw(Block::Device.key(), 0, Value::Text(dt.into()));
            o.props.insert_raw(extra.0, 0, Value::Text(extra.1.into()));
            s.commit("f", vec![Change::Insert(o)]).unwrap();
        };
        raw(
            def("Terminal strip definition"),
            "X1",
            (DIAGRAM_FORM_KEY, "Mine"),
        );
        raw(terminal_def, "X2", (crate::terminal::DESIGNATION_KEY, "1"));
        assert_eq!(own_forms(&s.doc, TERMINAL_DIAGRAM), ["Mine"]);
        let mut main = crate::form::Form::new("Main", TERMINAL_DIAGRAM);
        main.rows = 1;
        let mut mine = crate::form::Form::new("Mine", TERMINAL_DIAGRAM);
        mine.rows = 1;
        let settings =
            crate::settings::Settings::new(crate::settings::SettingsRegistry::standard());
        let lang = crate::value::Lang::new("en");
        let st = crate::page::PageStructure::default();
        let (changes, blocks) = {
            let fmt = crate::value::DisplayFormat::from_settings(&settings, lang.clone());
            let ctx = crate::derived::Context::new(&s.doc, &settings, fmt);
            let own = [mine.clone()];
            let req = Request {
                report_type: TERMINAL_DIAGRAM.into(),
                form: &main,
                partial_form: None,
                own_forms: &own,
                output: Output::default(),
                start_structure: Vec::new(),
                start_name: Some("10".into()),
                use_form: false,
                settings: ReportSettings::default(),
                identical: String::new(),
                group_offset: 0,
                part_graphics: &Default::default(),
                record_settings: RecordSettings::default(),
                replace_connections: Default::default(),
                variable_values: Default::default(),
                creator: "me".into(),
                now: 0,
                lang: lang.clone(),
            };
            generate(&s.doc, &st, &ctx, &req).unwrap()
        };
        s.commit("report", changes).unwrap();
        let shape: Vec<(String, String, bool, usize)> = blocks
            .iter()
            .map(|b| {
                let o = s.doc.get(*b).unwrap();
                (
                    o.text(FORM_KEY).to_string(),
                    o.text(RECORD_FORM_KEY).to_string(),
                    matches!(o.get(USE_FORM_KEY), Some(Value::Bool(true))),
                    pages_of(&s.doc, *b).len(),
                )
            })
            .collect();
        assert_eq!(
            shape,
            [
                ("Mine".to_string(), "Mine".to_string(), true, 3),
                ("Main".into(), String::new(), false, 1),
            ]
        );
        // Updating X1's block with its form remakes its three pages only.
        let (removal, pages) = {
            let fmt = crate::value::DisplayFormat::from_settings(&settings, lang.clone());
            let ctx = crate::derived::Context::new(&s.doc, &settings, fmt);
            update(
                &s.doc,
                &st,
                &ctx,
                blocks[0],
                &mine,
                &Output::default(),
                &crate::report::Stamp {
                    part_graphics: Default::default(),
                    creator: "me".into(),
                    now: 1,
                    lang,
                    identical: String::new(),
                    record_settings: RecordSettings::default(),
                    replace_connections: Default::default(),
                    variable_values: Default::default(),
                },
            )
            .unwrap()
        };
        let mut all = removal;
        all.extend(pages);
        s.commit("update", all).unwrap();
        assert_eq!(pages_of(&s.doc, blocks[0]).len(), 3);
        assert_eq!(pages_of(&s.doc, blocks[1]).len(), 1);
    }

    #[test]
    fn small_strips_and_plugs_can_be_left_out() {
        // RPT-021 acceptance: with strips restricted to 3 terminals and more, a smaller
        // strip yields no rows; X1 has 3.
        let (s, _) = strip();
        let c = Completion::default();
        let form = crate::form::Form::new("f", TERMINAL_DIAGRAM);
        let with = |min_terminals: usize| {
            let settings = crate::report::RecordSettings {
                min_terminals,
                ..Default::default()
            };
            super::records(&s.doc, &c, TERMINAL_DIAGRAM, &form, &settings)
                .unwrap()
                .len()
        };
        assert_eq!(with(3), 3);
        assert_eq!(with(4), 0);
    }

    #[test]
    fn manual_selection_and_device_filters_choose_strips() {
        // RPT-026 acceptance: two strips chosen manually are the only ones reported;
        // RPT-024: without a selection, the device filter tests each strip's object.
        let (mut s, [one, ..]) = strip();
        let terminal_def = s
            .doc
            .get(one)
            .unwrap()
            .text(crate::function::DEFINITION_KEY)
            .to_string();
        for dt in ["X2", "X3"] {
            let mut o = Object::new(crate::function::CLASS);
            o.props.insert_raw(
                crate::function::DEFINITION_KEY,
                0,
                Value::Text(terminal_def.clone()),
            );
            o.props
                .insert_raw(Block::Device.key(), 0, Value::Text(dt.into()));
            o.props
                .insert_raw(crate::terminal::DESIGNATION_KEY, 0, Value::Text("1".into()));
            s.commit("f", vec![Change::Insert(o)]).unwrap();
        }
        let c = Completion::default();
        let form = crate::form::Form::new("f", TERMINAL_DIAGRAM);
        let all = records(&s.doc, &c, TERMINAL_DIAGRAM, &form).unwrap();
        let keys: Vec<String> = all.iter().map(|i| i.record.device.clone()).collect();
        let (x1, x2, x3) = (keys[0].clone(), keys[3].clone(), keys[4].clone());
        assert_eq!(
            keys,
            [x1.clone(), x1.clone(), x1.clone(), x2.clone(), x3.clone()]
        );
        let settings =
            crate::settings::Settings::new(crate::settings::SettingsRegistry::standard());
        let fmt =
            crate::value::DisplayFormat::from_settings(&settings, crate::value::Lang::new("en"));
        let devices = |settings: &crate::report::ReportSettings| -> Vec<String> {
            let items = records(&s.doc, &c, TERMINAL_DIAGRAM, &form).unwrap();
            let mut v: Vec<String> = crate::report::apply_settings(items, settings, &fmt)
                .into_iter()
                .map(|i| i.record.device)
                .collect();
            v.dedup();
            v
        };
        let chosen = crate::report::ReportSettings {
            selection: vec![x1.clone(), x3.clone()],
            ..Default::default()
        };
        assert_eq!(devices(&chosen), [x1.clone(), x3.clone()]);
        let filtered = crate::report::ReportSettings {
            device_filter: Some(crate::filter::Filter {
                rows: vec![crate::filter::Row::Criterion(
                    crate::filter::Criterion::new(
                        Block::Device.key(),
                        crate::filter::Operator::Equal,
                        "X2",
                    ),
                )],
            }),
            ..Default::default()
        };
        assert_eq!(devices(&filtered), [x2]);
    }

    #[test]
    fn the_terminal_device_position_sorts_and_filters_terminals() {
        // NEWS-011: the position is a sorting property, a filter criterion and, as a
        // property of the row's terminal, placeholder text.
        let (mut s, ids) = strip();
        let changes = ids
            .iter()
            .zip(["10", "9", "2"])
            .map(|(id, p)| Change::set(*id, crate::terminal::POSITION_KEY, Value::Text(p.into())))
            .collect();
        s.commit("positions", changes).unwrap();
        let settings =
            crate::settings::Settings::new(crate::settings::SettingsRegistry::standard());
        let fmt =
            crate::value::DisplayFormat::from_settings(&settings, crate::value::Lang::new("en"));
        let ctx = crate::derived::Context::new(&s.doc, &settings, fmt.clone());
        let form = crate::form::Form::new("f", TERMINAL_DIAGRAM);
        let format = crate::block_format::BlockFormat::of_property(crate::terminal::POSITION_KEY);
        let shown = |settings: &crate::report::ReportSettings| -> Vec<String> {
            let c = Completion::default();
            let items = records(&s.doc, &c, TERMINAL_DIAGRAM, &form).unwrap();
            crate::report::apply_settings(items, settings, &fmt)
                .iter()
                .map(|i| format.evaluate(&ctx, i.record.objects["terminal"][0]))
                .collect()
        };
        let mut chosen = crate::report::ReportSettings {
            sorting: vec![crate::terminal::POSITION_KEY.into()],
            ..Default::default()
        };
        assert_eq!(shown(&chosen), ["2", "9", "10"]);
        chosen.filter = Some(crate::filter::Filter {
            rows: vec![crate::filter::Row::Criterion(
                crate::filter::Criterion::new(
                    crate::terminal::POSITION_KEY,
                    crate::filter::Operator::Equal,
                    "9",
                ),
            )],
        });
        assert_eq!(shown(&chosen), ["9"]);
    }

    #[test]
    fn devices_share_pages_only_when_combined() {
        // RPT-020: combined, strips X1 (3 terminals) and X2 (1) share a page of five rows;
        // not combined, each starts a page of its own.
        use crate::report::{Output, RecordSettings, ReportSettings, Request, generate};
        let (mut s, [one, ..]) = strip();
        let terminal_def = s
            .doc
            .get(one)
            .unwrap()
            .text(crate::function::DEFINITION_KEY)
            .to_string();
        let mut o = Object::new(crate::function::CLASS);
        o.props.insert_raw(
            crate::function::DEFINITION_KEY,
            0,
            Value::Text(terminal_def),
        );
        o.props
            .insert_raw(Block::Device.key(), 0, Value::Text("X2".into()));
        o.props
            .insert_raw(crate::terminal::DESIGNATION_KEY, 0, Value::Text("1".into()));
        s.commit("f", vec![Change::Insert(o)]).unwrap();
        let mut form = crate::form::Form::new("Main", TERMINAL_DIAGRAM);
        form.rows = 5;
        let settings =
            crate::settings::Settings::new(crate::settings::SettingsRegistry::standard());
        let lang = crate::value::Lang::new("en");
        let fmt = crate::value::DisplayFormat::from_settings(&settings, lang.clone());
        let ctx = crate::derived::Context::new(&s.doc, &settings, fmt);
        let pages = |combine: bool| {
            let req = Request {
                report_type: TERMINAL_DIAGRAM.into(),
                form: &form,
                partial_form: None,
                own_forms: &[],
                output: Output {
                    combine,
                    ..Output::default()
                },
                start_structure: Vec::new(),
                start_name: Some("10".into()),
                use_form: false,
                settings: ReportSettings::default(),
                identical: String::new(),
                group_offset: 0,
                part_graphics: &Default::default(),
                record_settings: RecordSettings::default(),
                replace_connections: Default::default(),
                variable_values: Default::default(),
                creator: "me".into(),
                now: 0,
                lang: lang.clone(),
            };
            let st = crate::page::PageStructure::default();
            let (changes, _) = generate(&s.doc, &st, &ctx, &req).unwrap();
            changes
                .iter()
                .filter(|c| matches!(c, Change::Insert(o) if o.class == crate::props::class::PAGE))
                .count()
        };
        assert_eq!(pages(true), 1);
        assert_eq!(pages(false), 2);
    }

    #[test]
    fn connections_can_show_a_replacement_character() {
        // RPT-021: a terminal diagram shows "*" for an individual connection instead of its
        // properties; other report types never replace.
        use crate::block_format::{BlockFormat, Element, PropertyElement};
        use crate::form::{Display, PlaceholderText, Summation};
        use crate::format::Choice as _;
        use crate::report::{Output, RecordSettings, ReportSettings, Request, generate};
        let (s, _) = strip();
        let mut form = crate::form::Form::new("Main", TERMINAL_DIAGRAM);
        form.rows = 5;
        form.placeholders.push(PlaceholderText {
            at: seized_geom::pt(20.0, 250.0),
            element: "connection_external".into(),
            index: 1,
            format: BlockFormat {
                elements: vec![Element::Property(PropertyElement {
                    path: Vec::new(),
                    key: crate::derived::DT_FULL_KEY.into(),
                    slot: 0,
                    options: Default::default(),
                })],
                ..Default::default()
            },
            size: 2.5,
            align: 0,
            angle: 0.0,
            summation: Summation::None.code(),
            add_up_in_row: false,
            replace_identical: false,
            all_connections: false,
            form_positions: 0,
            alignment_box: None,
            display: Display::Text.code(),
            graphic: None,
        });
        let settings =
            crate::settings::Settings::new(crate::settings::SettingsRegistry::standard());
        let lang = crate::value::Lang::new("en");
        let fmt = crate::value::DisplayFormat::from_settings(&settings, lang.clone());
        let ctx = crate::derived::Context::new(&s.doc, &settings, fmt);
        let texts = |report_type: &str, form: &crate::form::Form| -> Vec<String> {
            let req = Request {
                report_type: report_type.into(),
                form,
                partial_form: None,
                own_forms: &[],
                output: Output::default(),
                start_structure: Vec::new(),
                start_name: Some("10".into()),
                use_form: false,
                settings: ReportSettings::default(),
                identical: String::new(),
                group_offset: 0,
                part_graphics: &Default::default(),
                record_settings: RecordSettings::default(),
                replace_connections: ("*".into(), "#".into()),
                variable_values: Default::default(),
                creator: "me".into(),
                now: 0,
                lang: lang.clone(),
            };
            let st = crate::page::PageStructure::default();
            let (changes, _) = generate(&s.doc, &st, &ctx, &req).unwrap();
            changes
                .into_iter()
                .filter_map(|c| match c {
                    Change::Insert(o) if o.class == crate::props::class::TEXT => {
                        Some(crate::text::content_of(&o, &lang))
                    }
                    _ => None,
                })
                .collect()
        };
        // Terminal 1's external connection (to 3) is individual.
        assert_eq!(texts(TERMINAL_DIAGRAM, &form), ["*"]);
        let mut other = form.clone();
        other.form_type = TERMINAL_CONNECTION_DIAGRAM.into();
        for p in &mut other.placeholders {
            p.element = "connection_external_level_1_3".into();
        }
        assert!(!texts(TERMINAL_CONNECTION_DIAGRAM, &other).contains(&"*".to_string()));
    }

    #[test]
    fn jumpers_are_drawn_between_their_terminals_rows() {
        // MD-045: a closed switching jumper from X1:1 to X1:2 (external) gives both rows the
        // same jumper; the report draws one line between their legs, with a leg at each.
        use crate::form::{Display, PlaceholderText, Summation};
        use crate::format::Choice as _;
        use crate::report::{Output, RecordSettings, ReportSettings, Request, generate};
        let (mut s, [one, two, three]) = strip();
        s.commit(
            "closed",
            vec![Change::set(
                one,
                crate::jumper::SWITCHING_EXTERNAL_KEY,
                Value::Int(1),
            )],
        )
        .unwrap();
        let c = Completion::default();
        let form = crate::form::Form::new("f", TERMINAL_DIAGRAM);
        let rows = records(&s.doc, &c, TERMINAL_DIAGRAM, &form).unwrap();
        let jumper = |t: ObjectId| {
            rows.iter()
                .find(|i| i.record.objects["terminal"][0].id == t)
                .unwrap()
                .record
                .jumpers
                .clone()
        };
        assert!(!jumper(one)[0].is_empty());
        assert_eq!(jumper(one)[0], jumper(two)[0], "one jumper, external");
        assert!(jumper(one)[1].is_empty(), "none internal");
        assert!(jumper(three)[0].is_empty());
        // Drawn: a placeholder per row where the leg sits.
        let mut form = crate::form::Form::new("Main", TERMINAL_DIAGRAM);
        form.rows = 5;
        form.row_height = 5.0;
        form.placeholders.push(PlaceholderText {
            at: seized_geom::pt(50.0, 250.0),
            element: "terminal".into(),
            index: 0,
            format: Default::default(),
            size: 2.5,
            align: 0,
            angle: 0.0,
            summation: Summation::None.code(),
            add_up_in_row: false,
            replace_identical: false,
            all_connections: false,
            form_positions: 0,
            alignment_box: None,
            display: Display::JumperExternal.code(),
            graphic: None,
        });
        let settings =
            crate::settings::Settings::new(crate::settings::SettingsRegistry::standard());
        let lang = crate::value::Lang::new("en");
        let fmt = crate::value::DisplayFormat::from_settings(&settings, lang.clone());
        let ctx = crate::derived::Context::new(&s.doc, &settings, fmt);
        let req = Request {
            report_type: TERMINAL_DIAGRAM.into(),
            form: &form,
            partial_form: None,
            own_forms: &[],
            output: Output::default(),
            start_structure: Vec::new(),
            start_name: Some("10".into()),
            use_form: false,
            settings: ReportSettings::default(),
            identical: String::new(),
            group_offset: 0,
            part_graphics: &Default::default(),
            record_settings: RecordSettings::default(),
            replace_connections: Default::default(),
            variable_values: Default::default(),
            creator: "me".into(),
            now: 0,
            lang: lang.clone(),
        };
        let st = crate::page::PageStructure::default();
        let (changes, _) = generate(&s.doc, &st, &ctx, &req).unwrap();
        let lines: Vec<(seized_geom::Point, seized_geom::Point)> = changes
            .iter()
            .filter_map(|c| match c {
                Change::Insert(o) => match crate::graphics::shape_of(o) {
                    Some(seized_geom::Shape::Line { a, b }) => Some((*a, *b)),
                    _ => None,
                },
                _ => None,
            })
            .collect();
        let vertical: Vec<_> = lines
            .iter()
            .filter(|(a, b)| (a.x - b.x).abs() < 1e-9)
            .collect();
        assert_eq!(vertical.len(), 1, "one jumper line");
        assert!(
            ((vertical[0].0.y - vertical[0].1.y).abs() - 5.0).abs() < 1e-9,
            "spans two rows"
        );
        assert_eq!(lines.len() - vertical.len(), 2, "a leg at each row");
        assert!(
            changes
                .iter()
                .all(|c| !matches!(c, Change::Insert(o) if o.class == crate::props::class::TEXT)),
            "the placeholders print nothing"
        );
    }

    #[test]
    fn cable_charts_leave_out_connections_like_the_defaults() {
        // MD-032 acceptance: an individual connection identical to the project's defaults
        // does not appear in the chart; one that differs fills the chart from its far end.
        let (s, [one, ..]) = strip();
        let c = Completion::default();
        let chart = |form: &crate::form::Form, settings: &crate::report::RecordSettings| {
            let rows = super::records(&s.doc, &c, TERMINAL_DIAGRAM, form, settings).unwrap();
            let r = &rows
                .iter()
                .find(|i| i.record.objects["terminal"][0].id == one)
                .unwrap()
                .record;
            (
                r.objects
                    .get("cable_chart_data_area_external")
                    .map_or(0, Vec::len),
                r.positions
                    .get("cable_chart_data_area_external")
                    .cloned()
                    .unwrap_or_default(),
            )
        };
        let mut form = crate::form::Form::new("f", TERMINAL_DIAGRAM);
        let like = crate::report::RecordSettings::default();
        assert_eq!(
            chart(&form, &like).0,
            0,
            "like the defaults: not in the chart"
        );
        // The project's default remark is one the connection does not have.
        let other = crate::report::RecordSettings {
            connection_defaults: vec![(
                crate::connection_data::REMARK_KEY,
                Value::MlText(crate::value::MlText::single(
                    crate::value::Lang::new("en"),
                    "standard",
                )),
            )],
            ..Default::default()
        };
        assert_eq!(
            chart(&form, &other),
            (1, vec![1]),
            "after the cables (none)"
        );
        // A chart of four columns: individual connections from the far end.
        for n in 1..=4 {
            form.placeholders.push(crate::form::PlaceholderText {
                at: seized_geom::pt(10.0 * f64::from(n), 250.0),
                element: "cable_chart_data_area_external".into(),
                index: n,
                format: Default::default(),
                size: 2.5,
                align: 0,
                angle: 0.0,
                summation: 0,
                add_up_in_row: false,
                replace_identical: false,
                all_connections: true,
                form_positions: 0,
                alignment_box: None,
                display: 0,
                graphic: None,
            });
        }
        assert_eq!(chart(&form, &other), (1, vec![4]));
        // MD-032: a chart of form positions A and C holds the external connection (A by
        // default), one of B alone none; each fills from its own far end.
        let via = |mask: u8, index: u16| crate::form::PlaceholderText {
            element: "cable_chart_data_area_via_form_position".into(),
            index,
            form_positions: mask,
            ..form.placeholders[0].clone()
        };
        form.placeholders
            .extend([via(0b0101, 1), via(0b0101, 2), via(0b0010, 1)]);
        let rows = super::records(&s.doc, &c, TERMINAL_DIAGRAM, &form, &other).unwrap();
        let r = &rows
            .iter()
            .find(|i| i.record.objects["terminal"][0].id == one)
            .unwrap()
            .record;
        let at = |key: &str| {
            (
                r.objects.get(key).map_or(0, Vec::len),
                r.positions.get(key).cloned().unwrap_or_default(),
            )
        };
        assert_eq!(
            at("cable_chart_data_area_via_form_position/5"),
            (1, vec![2])
        );
        assert_eq!(at("cable_chart_data_area_via_form_position/2"), (0, vec![]));
        assert_eq!(
            form.placeholders.last().unwrap().record_element(),
            "cable_chart_data_area_via_form_position/2"
        );
    }
}
