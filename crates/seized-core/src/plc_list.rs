//! The assignment list (T4.25, ADR-0061; spec PLC-020, PLC-027, PLC-029, PLC-033): every PLC
//! address of the project by CPU, used ones from the PLC points that have them and free ones
//! stored as entries of their own.
//!
//! * A *used* row stands for an active I/O point and its counterparts (ADR-0040): one
//!   address, its data and the points carrying it.
//! * A *free* row is an object of class [`FREE_CLASS`] under the project: an address with the
//!   data that waits for a point (a returned address, a row added in the list, a card state),
//!   or a *planned* one: a PLC row of a segment (PRE-013) no point has taken yet.

use std::collections::BTreeMap;

use crate::command::Change;
use crate::device_tag::Completion;
use crate::function::{self, Function};
use crate::object::{Document, Object, ObjectId};
use crate::plc;
use crate::plc_address::{Io, PlcScheme};
use crate::value::{Lang, MlText, Value};

/// A free address of the assignment list.
pub const FREE_CLASS: &str = "plc_free_address";
/// The full CPU name a free address belongs to.
pub const CPU_KEY: &str = "plc_address_cpu";
/// Marked for deletion (PLC-029).
pub const DELETE_KEY: &str = "marked_for_deletion";
pub const GROUP_KEY: &str = "symbolic_address_group";

/// The direction of a row (PLC-029).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Input,
    Output,
    Undefined,
}

impl Direction {
    pub fn label(self) -> &'static str {
        match self {
            Direction::Input => "Input",
            Direction::Output => "Output",
            Direction::Undefined => "Undefined",
        }
    }
}

/// A row of the assignment list.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub cpu: String,
    pub address: String,
    pub data_type: String,
    /// The manual symbolic address, else the automatic one.
    pub symbolic: String,
    pub group: String,
    pub function_text: String,
    /// The card's DT and the point's plug:designation (used rows).
    pub dt: String,
    pub point: String,
    pub direction: Direction,
    pub marked: bool,
    /// The points carrying the address (used), or the free entry.
    pub points: Vec<ObjectId>,
    pub free: Option<ObjectId>,
    /// The free entry is a segment's PLC row (PRE-013).
    pub planned: bool,
}

impl Row {
    pub fn is_free(&self) -> bool {
        self.free.is_some()
    }
}

fn text_in(v: Option<&Value>, lang: &Lang) -> String {
    match v {
        Some(Value::MlText(m)) => m.get(lang, lang).unwrap_or("").to_string(),
        Some(v) => v.as_text().unwrap_or("").to_string(),
        None => String::new(),
    }
}

fn direction(o: &Object) -> Direction {
    match plc::kind(o) {
        Some(k) if k.is_io() && k.is_input() => Direction::Input,
        Some(k) if k.is_io() => Direction::Output,
        _ => Direction::Undefined,
    }
}

/// The direction of a free address by its identifier in `scheme` (PLC-029).
pub fn direction_of(scheme: &PlcScheme, address: &str) -> Direction {
    let mut types: Vec<_> = scheme.types.iter().collect();
    types.sort_by_key(|t| std::cmp::Reverse(t.code.len()));
    match types
        .into_iter()
        .find(|t| address.starts_with(t.code.as_str()))
    {
        Some(t) if t.io.is_input() => Direction::Input,
        Some(_) => Direction::Output,
        None => Direction::Undefined,
    }
}

fn natural(a: &str, b: &str) -> std::cmp::Ordering {
    crate::page::NaturalKey::new(a).cmp(&crate::page::NaturalKey::new(b))
}

/// The assignment list (PLC-029): used rows (one per addressed active I/O point and its
/// counterparts) and free rows, by CPU, then address; free rows without address last.
pub fn rows(
    doc: &Document,
    c: &Completion,
    lang: &Lang,
    symbolic: &crate::plc_symbolic::Options,
    scheme_of: &dyn Fn(&str) -> PlcScheme,
) -> Vec<Row> {
    let mut out: Vec<Row> = Vec::new();
    let mut by_identity: BTreeMap<[String; 4], usize> = BTreeMap::new();
    let tracking = crate::plc_symbolic::Tracking::new(doc, c, symbolic);
    for o in doc.of_class(function::CLASS) {
        if !plc::is_active_io(o) || !Function(o).is_logical() {
            continue;
        }
        let address = o.text(plc::ADDRESS_KEY);
        if address.is_empty() {
            continue;
        }
        if let Some(id) = plc::identity(doc, o, c)
            && let Some(k) = by_identity.get(&id)
        {
            out[*k].points.push(o.id);
            continue;
        }
        let card = plc::card(doc, o, c);
        let plug = plc::plug_designation(doc, o);
        let d = o
            .props
            .get(crate::symbol::POINT_DESIGNATION, 1)
            .and_then(Value::as_text)
            .unwrap_or("");
        let row = Row {
            cpu: plc::cpu(doc, o, c).unwrap_or_default(),
            address: address.to_string(),
            data_type: o.text(plc::DATA_TYPE_KEY).to_string(),
            symbolic: tracking.automatic(o),
            group: o.text(GROUP_KEY).to_string(),
            function_text: crate::path_text::automatic(doc, o, &Default::default())
                .map(crate::path_text::single_line)
                .map(|v| text_in(Some(&v), lang))
                .unwrap_or_default(),
            dt: card
                .map(|b| crate::device_tag::shown(doc, b, c))
                .unwrap_or_else(|| crate::device_tag::shown(doc, o, c)),
            point: if plug.is_empty() {
                d.to_string()
            } else {
                format!("{plug}:{d}")
            },
            direction: direction(o),
            marked: matches!(o.get(DELETE_KEY), Some(Value::Bool(true))),
            points: vec![o.id],
            free: None,
            planned: false,
        };
        if let Some(id) = plc::identity(doc, o, c) {
            by_identity.insert(id, out.len());
        }
        out.push(row);
    }
    for o in doc.of_class(FREE_CLASS) {
        let cpu = o.text(CPU_KEY).to_string();
        let address = o.text(plc::ADDRESS_KEY).to_string();
        out.push(Row {
            direction: direction_of(&scheme_of(&cpu), &address),
            cpu,
            address,
            data_type: o.text(plc::DATA_TYPE_KEY).to_string(),
            symbolic: o.text(plc::SYMBOLIC_ADDRESS_KEY).to_string(),
            group: o.text(GROUP_KEY).to_string(),
            function_text: text_in(o.get(function::FUNCTION_TEXT_KEY), lang),
            dt: String::new(),
            point: String::new(),
            marked: matches!(o.get(DELETE_KEY), Some(Value::Bool(true))),
            points: Vec::new(),
            free: Some(o.id),
            planned: false,
        });
    }
    out.extend(planned(doc, lang, &out));
    out.sort_by(|a, b| {
        a.cpu
            .cmp(&b.cpu)
            .then(a.address.is_empty().cmp(&b.address.is_empty()))
            .then_with(|| natural(&a.address, &b.address))
            .then_with(|| natural(&a.symbolic, &b.symbolic))
    });
    out
}

/// The planned inputs and outputs of the segments (PRE-013) that no row of `have` stands for:
/// a CPU's symbolic address, or its address, is known already once a point has taken it.
fn planned(doc: &Document, lang: &Lang, have: &[Row]) -> Vec<Row> {
    use crate::planning as pre;
    doc.of_class(pre::PLC_CLASS)
        .filter_map(|o| {
            let address = o.text(pre::ADDRESS_KEY).to_string();
            let symbolic = match o.text(pre::SYMBOLIC_KEY) {
                "" => pre::symbolic_address(doc, o),
                s => s.to_string(),
            };
            if address.is_empty() && symbolic.is_empty() {
                return None;
            }
            let cpu = [
                pre::CONFIGURATION_PROJECT_KEY,
                pre::STATION_KEY,
                pre::CPU_KEY,
            ]
            .map(|k| o.text(k))
            .into_iter()
            .filter(|t| !t.is_empty())
            .collect::<Vec<_>>()
            .join(".");
            let taken = have.iter().any(|r| {
                (cpu.is_empty() || r.cpu == cpu)
                    && if symbolic.is_empty() {
                        r.address == address
                    } else {
                        r.symbolic == symbolic
                    }
            });
            let direction = match o.get(pre::DIRECTION_KEY).and_then(Value::as_int) {
                Some(pre::DIRECTION_INPUT) => Direction::Input,
                Some(pre::DIRECTION_OUTPUT) => Direction::Output,
                _ => Direction::Undefined,
            };
            (!taken).then(|| Row {
                cpu,
                address,
                data_type: o.text(pre::DATA_TYPE_KEY).to_string(),
                symbolic,
                group: String::new(),
                function_text: text_in(o.get(pre::FUNCTION_TEXT_KEY), lang),
                dt: o
                    .parent
                    .and_then(|s| doc.get(s))
                    .map(|s| crate::segments::full_designation(doc, s))
                    .unwrap_or_default(),
                point: String::new(),
                direction,
                marked: false,
                points: Vec::new(),
                free: Some(o.id),
                planned: true,
            })
        })
        .collect()
}

/// The keys of what the list edits at `o`: a segment's PLC row has its own, and neither
/// group nor mark.
struct Keys {
    address: &'static str,
    data_type: &'static str,
    symbolic: &'static str,
    function_text: &'static str,
    more: bool,
}

impl Keys {
    fn of(o: &Object) -> Keys {
        use crate::planning as pre;
        if o.class == pre::PLC_CLASS {
            Keys {
                address: pre::ADDRESS_KEY,
                data_type: pre::DATA_TYPE_KEY,
                symbolic: pre::SYMBOLIC_KEY,
                function_text: pre::FUNCTION_TEXT_KEY,
                more: false,
            }
        } else {
            Keys {
                address: plc::ADDRESS_KEY,
                data_type: plc::DATA_TYPE_KEY,
                symbolic: plc::SYMBOLIC_ADDRESS_KEY,
                function_text: function::FUNCTION_TEXT_KEY,
                more: true,
            }
        }
    }
}

/// The property that holds the PLC address at `o`.
pub fn address_key(o: &Object) -> &'static str {
    Keys::of(o).address
}

/// What the lower area of the list edits (PLC-029).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Edit {
    pub address: String,
    pub data_type: String,
    pub symbolic: String,
    pub group: String,
    pub function_text: String,
    pub marked: bool,
}

impl Edit {
    pub fn of(r: &Row) -> Edit {
        Edit {
            address: r.address.clone(),
            data_type: r.data_type.clone(),
            symbolic: r.symbolic.clone(),
            group: r.group.clone(),
            function_text: r.function_text.clone(),
            marked: r.marked,
        }
    }
}

fn set_text(out: &mut Vec<Change>, o: &Object, key: &str, v: &str) {
    if o.text(key) != v {
        out.push(Change::SetProp {
            id: o.id,
            key: key.into(),
            slot: 0,
            value: (!v.is_empty()).then(|| Value::Text(v.to_string())),
        });
    }
}

fn set_ml(out: &mut Vec<Change>, o: &Object, key: &str, lang: &Lang, v: &str) {
    let mut m = match o.get(key) {
        Some(Value::MlText(m)) => m.clone(),
        _ => MlText::default(),
    };
    if m.get_exact(lang).unwrap_or("") == v {
        return;
    }
    m.set(lang.clone(), v);
    out.push(Change::SetProp {
        id: o.id,
        key: key.into(),
        slot: 0,
        value: (!m.is_empty()).then_some(Value::MlText(m)),
    });
}

/// The changes writing `edit` of row `r` back (PLC-029): to every point of a used row (the
/// symbolic address and function text as their manual values, only where they changed), or to
/// the free entry.
pub fn apply_edit(doc: &Document, r: &Row, edit: &Edit, lang: &Lang) -> Vec<Change> {
    let mut out = Vec::new();
    let targets: Vec<&Object> = r
        .points
        .iter()
        .chain(r.free.iter())
        .filter_map(|id| doc.get(*id))
        .collect();
    for o in targets {
        let keys = Keys::of(o);
        if edit.address != r.address {
            set_text(&mut out, o, keys.address, &edit.address);
        }
        if edit.data_type != r.data_type {
            set_text(&mut out, o, keys.data_type, &edit.data_type);
        }
        if edit.symbolic != r.symbolic {
            set_text(&mut out, o, keys.symbolic, &edit.symbolic);
        }
        if keys.more && edit.group != r.group {
            set_text(&mut out, o, GROUP_KEY, &edit.group);
        }
        if edit.function_text != r.function_text {
            set_ml(&mut out, o, keys.function_text, lang, &edit.function_text);
        }
        if keys.more && edit.marked != r.marked {
            out.push(Change::SetProp {
                id: o.id,
                key: DELETE_KEY.into(),
                slot: 0,
                value: edit.marked.then_some(Value::Bool(true)),
            });
        }
    }
    out
}

/// A new free row of CPU `cpu` (PLC-029: Add row), under `root`.
pub fn new_free(root: ObjectId, cpu: &str, e: &Edit, lang: &Lang) -> (ObjectId, Change) {
    let mut o = Object::new(FREE_CLASS);
    o.parent = Some(root);
    o.props.insert_raw(CPU_KEY, 0, Value::Text(cpu.into()));
    for (k, v) in [
        (plc::ADDRESS_KEY, &e.address),
        (plc::DATA_TYPE_KEY, &e.data_type),
        (plc::SYMBOLIC_ADDRESS_KEY, &e.symbolic),
        (GROUP_KEY, &e.group),
    ] {
        if !v.is_empty() {
            o.props.insert_raw(k, 0, Value::Text(v.clone()));
        }
    }
    if !e.function_text.is_empty() {
        o.props.insert_raw(
            function::FUNCTION_TEXT_KEY,
            0,
            Value::MlText(MlText::single(lang.clone(), &e.function_text)),
        );
    }
    (o.id, Change::Insert(o))
}

/// Why a new free row is refused (PLC-029): a symbolic address needs a data type.
pub fn new_free_error(e: &Edit) -> Option<String> {
    (!e.symbolic.is_empty() && e.data_type.is_empty())
        .then(|| "A new symbolic address needs a data type".into())
}

/// The changes deleting rows (PLC-029): free rows only; addresses built into the project
/// stay.
pub fn delete(rows: &[&Row]) -> Result<Vec<Change>, String> {
    if rows.iter().any(|r| !r.is_free()) {
        return Err("Addresses used in the project cannot be deleted".into());
    }
    if rows.iter().any(|r| r.planned) {
        return Err("Planned addresses are deleted at their segment".into());
    }
    Ok(rows
        .iter()
        .filter_map(|r| r.free)
        .map(Change::Remove)
        .collect())
}

/// Reassigns `rows` (PLC-020): from `start` (written with or without identifier) in the format
/// of addressing type `row` of `scheme`, in list order, without configuration values; for the
/// points (all their representations) and free entries of each row.
pub fn reassign(
    scheme: &PlcScheme,
    row: &crate::plc_address::AddressType,
    rows: &[&Row],
    start: &str,
) -> Result<Vec<(ObjectId, String)>, String> {
    let format = scheme.format(row.io);
    let mut v = format
        .read("", start.trim())
        .or_else(|| format.read(&row.code, start.trim()))
        .ok_or_else(|| {
            format!(
                "The start address {start} does not follow the format {}",
                format.to_text()
            )
        })?;
    let mut out = Vec::new();
    for r in rows {
        let a = format.render(&row.code, &v);
        for id in r.points.iter().chain(r.free.iter()) {
            out.push((*id, a.clone()));
        }
        v = format.step(&v, &row.increment);
    }
    Ok(out)
}

/// The changes returning the address of point `o` to the assignment list (PLC-027): the
/// address leaves it and its counterparts and becomes a free entry with its automatic
/// symbolic address and function text; manual ones are deleted from the points.
pub fn return_address(
    doc: &Document,
    o: &Object,
    root: ObjectId,
    c: &Completion,
    lang: &Lang,
    symbolic: &crate::plc_symbolic::Options,
) -> Result<Vec<Change>, String> {
    let address = o.text(plc::ADDRESS_KEY);
    if address.is_empty() {
        return Err("The point has no address to return".into());
    }
    let mut points = vec![o];
    points.extend(plc::counterparts(doc, o, c));
    let e = Edit {
        address: address.to_string(),
        data_type: o.text(plc::DATA_TYPE_KEY).to_string(),
        symbolic: crate::plc_symbolic::automatic(doc, o, c, symbolic),
        group: o.text(GROUP_KEY).to_string(),
        function_text: crate::path_text::automatic(doc, o, &Default::default())
            .map(|v| text_in(Some(&v), lang))
            .unwrap_or_default(),
        marked: false,
    };
    let cpu = plc::cpu(doc, o, c).unwrap_or_default();
    let (_, insert) = new_free(root, &cpu, &e, lang);
    let mut out = vec![insert];
    for p in points {
        for k in [
            plc::ADDRESS_KEY,
            plc::SYMBOLIC_ADDRESS_KEY,
            function::FUNCTION_TEXT_KEY,
        ] {
            if p.get(k).is_some() {
                out.push(Change::SetProp {
                    id: p.id,
                    key: k.into(),
                    slot: 0,
                    value: None,
                });
            }
        }
    }
    Ok(out)
}

/// The changes using address row `r` for point `o` (PLC-027): the address, symbolic address,
/// function text, data type and signal range go to it and its counterparts (at a supply point
/// the texts only where it has them); a free entry is used up, a planned one stays at its
/// segment.
pub fn use_address(
    doc: &Document,
    r: &Row,
    o: &Object,
    c: &Completion,
    lang: &Lang,
) -> Vec<Change> {
    let mut points = vec![o];
    points.extend(plc::counterparts(doc, o, c));
    let mut out = Vec::new();
    let source = r.free.and_then(|f| doc.get(f));
    for p in points {
        set_text(&mut out, p, plc::ADDRESS_KEY, &r.address);
        let supply = plc::kind(p) == Some(plc::Kind::Supply);
        if !supply || !p.text(plc::SYMBOLIC_ADDRESS_KEY).is_empty() {
            set_text(&mut out, p, plc::SYMBOLIC_ADDRESS_KEY, &r.symbolic);
        }
        if (!supply || p.get(function::FUNCTION_TEXT_KEY).is_some()) && !r.function_text.is_empty()
        {
            set_ml(
                &mut out,
                p,
                function::FUNCTION_TEXT_KEY,
                lang,
                &r.function_text,
            );
        }
        if !r.data_type.is_empty() {
            set_text(&mut out, p, plc::DATA_TYPE_KEY, &r.data_type);
        }
        if let Some(s) = source {
            let range = s.text(plc::SIGNAL_RANGE_KEY);
            if !range.is_empty() {
                set_text(&mut out, p, plc::SIGNAL_RANGE_KEY, range);
            }
        }
    }
    if let Some(f) = r.free.filter(|_| !r.planned) {
        out.push(Change::Remove(f));
    }
    out
}

/// The address space assignment of a CPU (PLC-033): per byte from the first to the last
/// occupied, the DT of the input card and of the output card there (empty where none).
pub fn address_space(doc: &Document, c: &Completion, cpu: &str) -> Vec<(u64, String, String)> {
    let mut inputs: BTreeMap<u64, String> = BTreeMap::new();
    let mut outputs: BTreeMap<u64, String> = BTreeMap::new();
    for o in doc.of_class(function::CLASS) {
        if !plc::is_box(o) || plc::card(doc, o, c).is_none_or(|b| b.id != o.id) {
            continue;
        }
        if plc::cpu(doc, o, c).unwrap_or_default() != cpu {
            continue;
        }
        let dt = crate::device_tag::shown(doc, o, c);
        for r in plc::address_ranges(o) {
            let side = if r.input { &mut inputs } else { &mut outputs };
            for b in r.start..r.end {
                side.insert(b, dt.clone());
            }
        }
    }
    let first = inputs.keys().chain(outputs.keys()).min().copied();
    let last = inputs.keys().chain(outputs.keys()).max().copied();
    let (Some(first), Some(last)) = (first, last) else {
        return Vec::new();
    };
    (first..=last)
        .map(|b| {
            (
                b,
                inputs.get(&b).cloned().unwrap_or_default(),
                outputs.get(&b).cloned().unwrap_or_default(),
            )
        })
        .collect()
}

/// The address space assignment as text (PLC-033): one line per byte, `;` separated (CSV) or
/// tab separated (TXT).
pub fn address_space_text(lines: &[(u64, String, String)], csv: bool) -> String {
    let sep = if csv { ";" } else { "\t" };
    lines
        .iter()
        .map(|(b, i, q)| format!("{b}{sep}{i}{sep}{q}\n"))
        .collect()
}

/// Whether `io` addresses are reassigned by addressing type `t` (PLC-020: input and output
/// bit rows re-address digital points, all others analog ones).
pub fn reassigns(t: &crate::plc_address::AddressType, io: Io) -> bool {
    t.io == io
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::page::PageType;
    use crate::plc::tests::{DI, P, c, t};
    use seized_geom::pt;

    fn lang() -> Lang {
        Lang::new("en")
    }

    fn list(p: &P) -> Vec<Row> {
        rows(&p.s.doc, &c(), &lang(), &Default::default(), &|_| {
            PlcScheme::default()
        })
    }

    fn root(p: &P) -> ObjectId {
        p.s.doc.get(p.page).unwrap().parent.unwrap()
    }

    #[test]
    fn returning_an_address_makes_a_free_row() {
        // PLC-027 acceptance: the free row keeps the automatic texts.
        let mut p = P::new(PageType::SchematicMultiLine);
        let x = p.point(
            DI,
            "A1",
            pt(0.0, 0.0),
            "1",
            &[
                (plc::ADDRESS_KEY, t("I0.0")),
                (plc::SYMBOLIC_ADDRESS_KEY, t("Level")),
            ],
        );
        let r = list(&p);
        assert_eq!(r.len(), 1);
        assert!(!r[0].is_free());
        let changes = return_address(
            &p.s.doc,
            p.o(x),
            root(&p),
            &c(),
            &lang(),
            &Default::default(),
        )
        .unwrap();
        p.s.commit("return", changes).unwrap();
        let r = list(&p);
        assert_eq!(r.len(), 1);
        assert!(r[0].is_free());
        assert_eq!(
            (r[0].address.as_str(), r[0].symbolic.as_str()),
            ("I0.0", "Level")
        );
        assert_eq!(p.o(x).text(plc::ADDRESS_KEY), "");
        // Used again: the point takes it, the free row goes.
        let changes = use_address(&p.s.doc, &r[0], p.o(x), &c(), &lang());
        p.s.commit("use", changes).unwrap();
        assert_eq!(p.o(x).text(plc::ADDRESS_KEY), "I0.0");
        assert_eq!(p.o(x).text(plc::SYMBOLIC_ADDRESS_KEY), "Level");
        assert!(list(&p).iter().all(|r| !r.is_free()));
    }

    #[test]
    fn reassigning_five_inputs_from_i10() {
        // PLC-020 acceptance.
        let mut p = P::new(PageType::SchematicMultiLine);
        let ids: Vec<ObjectId> = (0..5)
            .map(|k| {
                p.point(
                    DI,
                    "A1",
                    pt(20.0 * k as f64, 0.0),
                    &(k + 1).to_string(),
                    &[(plc::ADDRESS_KEY, t(&format!("I0.{k}")))],
                )
            })
            .collect();
        let r = list(&p);
        let s = PlcScheme::default();
        let bit = &s.types[0];
        let refs: Vec<&Row> = r.iter().collect();
        let a = reassign(&s, bit, &refs, "I10.0").unwrap();
        let changes = crate::plc_address::apply(&p.s.doc, &a);
        p.s.commit("reassign", changes).unwrap();
        let got: Vec<&str> = ids
            .iter()
            .map(|id| p.o(*id).text(plc::ADDRESS_KEY))
            .collect();
        assert_eq!(got, ["I10.0", "I10.1", "I10.2", "I10.3", "I10.4"]);
    }

    #[test]
    fn edits_go_to_the_points_and_free_rows_can_be_added_and_deleted() {
        // PLC-029.
        let mut p = P::new(PageType::SchematicMultiLine);
        let x = p.point(
            DI,
            "A1",
            pt(0.0, 0.0),
            "1",
            &[(plc::ADDRESS_KEY, t("I0.0"))],
        );
        let r = list(&p);
        let mut e = Edit::of(&r[0]);
        e.symbolic = "Start".into();
        e.function_text = "Start button".into();
        let changes = apply_edit(&p.s.doc, &r[0], &e, &lang());
        p.s.commit("edit", changes).unwrap();
        assert_eq!(p.o(x).text(plc::SYMBOLIC_ADDRESS_KEY), "Start");
        let free = Edit {
            address: "I5.0".into(),
            symbolic: "Spare".into(),
            ..Edit::default()
        };
        assert!(new_free_error(&free).is_some(), "needs a data type");
        let free = Edit {
            data_type: "BOOL".into(),
            ..free
        };
        let (_, insert) = new_free(root(&p), "", &free, &lang());
        p.s.commit("add", vec![insert]).unwrap();
        let r = list(&p);
        assert_eq!(r.len(), 2);
        assert_eq!(r[1].address, "I5.0");
        // A free row's edits go to its entry.
        let mut e = Edit::of(&r[1]);
        e.function_text = "Reserve".into();
        e.marked = true;
        let changes = apply_edit(&p.s.doc, &r[1], &e, &lang());
        p.s.commit("edit free", changes).unwrap();
        let r = list(&p);
        assert_eq!(r[1].function_text, "Reserve");
        assert!(r[1].marked);
        assert!(delete(&[&r[0]]).is_err(), "used rows stay");
        let changes = delete(&[&r[1]]).unwrap();
        p.s.commit("delete", changes).unwrap();
        assert_eq!(list(&p).len(), 1);
    }

    #[test]
    fn the_address_space_lists_occupied_bytes() {
        // PLC-033 acceptance: a 2-byte input card at 4 gives bytes 4 and 5.
        let mut p = P::new(PageType::SchematicMultiLine);
        p.add(
            plc::BOX_DEFINITION,
            "A1",
            None,
            &[
                (function::MAIN_KEY, Value::Bool(true)),
                (plc::START_ADDRESS_KEY, t("4")),
                (plc::LENGTH_INPUTS_KEY, t("16")),
            ],
        );
        let lines = address_space(&p.s.doc, &c(), "");
        assert_eq!(
            lines,
            vec![
                (4, "-A1".to_string(), String::new()),
                (5, "-A1".to_string(), String::new())
            ]
        );
        assert_eq!(address_space_text(&lines, true), "4;-A1;\n5;-A1;\n");
    }
}
