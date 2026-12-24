//! Cable parts (T5.13, ADR-0074; spec CAB-024…027, CAB-030): a cable part's conductors as
//! function templates, choosing a part for a cable by a selection scheme, and assigning the
//! part's conductors to the cable's connections, automatically or by moving and exchanging.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::cable::{self, Cable, SHIELDED_BY_KEY};
use crate::command::Change;
use crate::connection_data as cd;
use crate::function_definitions::ReportRole;
use crate::function_template as ft;
use crate::object::{Document, Object, ObjectId};
use crate::parts::{self, Part};
use crate::point_logic::Potential;
use crate::value::Value;

/// A conductor template's colour/number (ADR-0074).
pub const COLOR_KEY: &str = "func_tpl.connection_color_number";
/// A conductor template's pair index.
pub const PAIR_KEY: &str = "func_tpl.pair_index";
/// A conductor template's potential type, as the potential codes of connections.
pub const POTENTIAL_KEY: &str = "func_tpl.potential_type";
/// The shield a conductor template runs in.
pub const SHIELD_KEY: &str = "func_tpl.shield_designation";
/// A conductor template's cross-section (the catalogue's key).
pub const CROSS_SECTION_KEY: &str = "func_tpl.connection_point_cross_section_diameter";

/// The product group of cable parts.
pub const GROUP: &str = "cables";

/// MD-031: the summarized parts list's total cable length of a part in a report block.
pub const TOTAL_CABLE_LENGTH_KEY: &str = "part_ref_sum.total_cable_length";
/// The record element whose placeholders read it, always added up in a combined line.
pub const SUMMARY_ELEMENT: &str = "part_reference_summary";

/// What part reference `r` adds to its part's total cable length (MD-031): its cable's
/// length when the part is a cable part (product group cables, subgroup undefined), once
/// per cable: only the cable's first reference to the part counts.
pub fn counted_length(doc: &Document, r: &Object) -> Option<f64> {
    let f = r.parent.and_then(|p| doc.get(p))?;
    if !cable::is_cable(f) {
        return None;
    }
    let number = r.text(crate::part_reference::NUMBER_KEY);
    let part =
        crate::part_reference::stored(doc, number, r.text(crate::part_reference::VARIANT_KEY))?;
    let subgroup = part.text(parts::SUBGROUP_KEY);
    if part.text(parts::GROUP_KEY) != GROUP || !(subgroup.is_empty() || subgroup == "undefined") {
        return None;
    }
    let first = crate::part_reference::references(doc, f.id)
        .into_iter()
        .find(|x| x.text(crate::part_reference::NUMBER_KEY) == number)?;
    if first.id != r.id {
        return None;
    }
    f.get(cable::LENGTH_KEY).and_then(Value::as_dec)
}
/// The cable's property excluding it from automatic selection (CAB-024).
pub const MANUAL_ONLY_KEY: &str = "allow_manual_cable_selection_only";

/// The number of connections a cable's entry means (CAB-024): a number followed by PE, PEN
/// or N counts the protective conductor among them (`4PE` is 4, one PE); other letters are
/// ignored (`4G`, `4X` are 4); number letter number multiplies (`3x3` is 9); number plus
/// number adds (`3+3` is 6). Returns the total and how many are protective conductors.
pub fn connections_of(entry: &str) -> Option<(u32, u32)> {
    let s = entry.trim();
    if let Some((a, b)) = s.split_once('+') {
        let (x, p) = connections_of(a)?;
        let (y, q) = connections_of(b)?;
        return Some((x + y, p + q));
    }
    let digits = |t: &str| -> (Option<u32>, usize) {
        let n = t.find(|c: char| !c.is_ascii_digit()).unwrap_or(t.len());
        (t[..n].parse().ok(), n)
    };
    let (first, k) = digits(s);
    let first = first?;
    let rest = &s[k..];
    let letters = rest
        .find(|c: char| c.is_ascii_digit())
        .unwrap_or(rest.len());
    let (word, tail) = (&rest[..letters], &rest[letters..]);
    if !tail.is_empty() {
        let (second, m) = digits(tail);
        if m != tail.len() {
            return None;
        }
        return Some((first * second?, 0));
    }
    let pe = matches!(word.trim().to_uppercase().as_str(), "PE" | "PEN" | "N");
    Some((first, u32::from(pe && first > 0)))
}

/// Whether template `t` is a conductor (ADR-0074): its definition is a connection's.
pub fn is_conductor(t: &Object) -> bool {
    crate::function_definitions::library()
        .get(t.text(ft::DEFINITION_KEY))
        .is_some_and(|d| d.report == ReportRole::Connection)
}

/// The conductor templates of `part` in `doc`, in part order.
pub fn conductors(doc: &Document, part: ObjectId) -> Vec<&Object> {
    ft::templates(doc, part)
        .into_iter()
        .filter(|t| is_conductor(t))
        .collect()
}

pub(crate) fn potential_of(v: Option<&Value>) -> Potential {
    v.and_then(Value::as_int)
        .and_then(Potential::from_code)
        .unwrap_or_default()
}

pub(crate) fn protective(p: Potential) -> bool {
    matches!(p, Potential::PE | Potential::PEN)
}

/// What a cable part offers (CAB-024).
#[derive(Debug, Clone, PartialEq)]
pub struct Facts {
    pub part: ObjectId,
    pub manufacturer: String,
    pub cable_type: String,
    /// Conductors, protective ones included.
    pub conductors: u32,
    /// Its PE and PEN conductors.
    pub pe: u32,
    pub voltage: Option<f64>,
}

fn number(v: Option<&Value>) -> Option<f64> {
    match v? {
        Value::Dec(d) => Some(*d),
        Value::Int(i) => Some(*i as f64),
        Value::Text(t) => t
            .trim()
            .trim_end_matches(['V', 'v'])
            .trim()
            .replace(',', ".")
            .parse()
            .ok(),
        _ => None,
    }
}

impl Facts {
    pub fn of(doc: &Document, part: &Object) -> Facts {
        let cs = conductors(doc, part.id);
        Facts {
            part: part.id,
            manufacturer: part.text(parts::MANUFACTURER_KEY).to_string(),
            cable_type: part.text("part.type_number").to_string(),
            conductors: cs.len() as u32,
            pe: cs
                .iter()
                .filter(|t| protective(potential_of(t.get(POTENTIAL_KEY))))
                .count() as u32,
            voltage: number(part.get("part.nominal_voltage")),
        }
    }
}

/// The cable parts of `doc`: variants of the product group Cables with conductors.
pub fn cable_parts(doc: &Document) -> Vec<Facts> {
    doc.of_class(parts::CLASS)
        .filter(|p| p.text(parts::GROUP_KEY) == GROUP)
        .map(|p| Facts::of(doc, p))
        .filter(|f| f.conductors > 0)
        .collect()
}

/// A row of a selection scheme's preselection list (CAB-025).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Preselection {
    /// Empty: any.
    #[serde(default)]
    pub manufacturer: String,
    /// PE conductors wanted (0, 1, 2); none: any.
    #[serde(default)]
    pub pe: Option<u32>,
    /// The connection counts the row allows; empty: any.
    #[serde(default)]
    pub connections: Vec<u32>,
    /// The maximum usable voltage; none: unlimited.
    #[serde(default)]
    pub voltage: Option<f64>,
    /// The cable type the row stands for; empty: any.
    #[serde(default)]
    pub cable_type: String,
}

/// An automatic cable selection scheme (CAB-025).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SelectionScheme {
    #[serde(default)]
    pub rows: Vec<Preselection>,
    /// From this many connections on, `spare` spare connections are added.
    #[serde(default)]
    pub spare_from: u32,
    #[serde(default)]
    pub spare: u32,
    /// The computed need (connections plus spares) compared with the cable's entry, the
    /// larger taken.
    #[serde(default)]
    pub adjust: bool,
    /// The part's values also fill the cable's empty fields; off, only fields holding one.
    #[serde(default)]
    pub transfer_all: bool,
}

/// The user's automatic selection schemes and the last one used (CAB-025).
pub const SCHEMES_SETTING: &str = "user.cables.selection.schemes";
pub const CURRENT_SETTING: &str = "user.cables.selection.scheme";
pub const DEFAULT_SCHEME: &str = "Default";

/// The schemes stored in `text`, with an empty Default.
pub fn schemes(text: &str) -> crate::numbering::Schemes<SelectionScheme> {
    let mut v = crate::numbering::read_schemes(text);
    v.entry(DEFAULT_SCHEME.to_string())
        .or_insert(crate::numbering::Scheme {
            description: String::new(),
            value: SelectionScheme::default(),
        });
    v
}

/// What a cable needs (CAB-024).
#[derive(Debug, Clone, PartialEq)]
pub struct Need {
    pub connections: u32,
    pub voltage: Option<f64>,
    /// A cable type typed on the cable.
    pub cable_type: String,
}

/// The need of `cable` (CAB-024, CAB-025): its connections (shields not counted) plus the
/// scheme's spares where it has enough, compared with the number entered on the main
/// function: the entry wins unless `adjust` takes the larger.
pub fn need_of(doc: &Document, cable: &Cable, scheme: &SelectionScheme) -> Need {
    let main = cable.main(doc).and_then(|m| doc.get(m));
    let counted = cable.connections.len() as u32;
    let computed = if scheme.spare > 0 && counted >= scheme.spare_from {
        counted + scheme.spare
    } else {
        counted
    };
    let entered = main
        .map(|m| m.text(cable::CONNECTIONS_KEY))
        .and_then(connections_of)
        .map(|(n, _)| n);
    let connections = match entered {
        Some(e) if scheme.adjust => e.max(computed),
        Some(e) => e,
        None => computed,
    };
    Need {
        connections,
        voltage: main.and_then(|m| number(m.get(cable::VOLTAGE_KEY))),
        cable_type: main
            .map(|m| m.text(cable::TYPE_KEY).to_string())
            .unwrap_or_default(),
    }
}

/// The part automatic selection takes for `need` (CAB-024, CAB-025): the scheme's rows in
/// order, the first giving a part; within a row the fewest adequate conductors, then the
/// lowest adequate voltage, then the first manufacturer. A cable type typed on the cable that
/// no row names is chosen by itself, with a fitting count.
pub fn select(parts: &[Facts], need: &Need, scheme: &SelectionScheme) -> Option<ObjectId> {
    let fits = |f: &Facts, row: Option<&Preselection>| {
        if f.conductors < need.connections {
            return false;
        }
        if let (Some(n), Some(v)) = (need.voltage, f.voltage)
            && v < n
        {
            return false;
        }
        let Some(row) = row else { return true };
        (row.manufacturer.is_empty() || row.manufacturer == f.manufacturer)
            && row.pe.is_none_or(|p| p == f.pe)
            && (row.connections.is_empty() || row.connections.contains(&f.conductors))
            && row.voltage.is_none_or(|v| f.voltage.is_none_or(|x| x <= v))
            && (row.cable_type.is_empty() || row.cable_type == f.cable_type)
    };
    let best = |candidates: Vec<&Facts>| {
        candidates
            .into_iter()
            .min_by(|a, b| {
                a.conductors.cmp(&b.conductors).then(
                    a.voltage
                        .unwrap_or(f64::MAX)
                        .total_cmp(&b.voltage.unwrap_or(f64::MAX)),
                )
            })
            .map(|f| f.part)
    };
    let typed =
        !need.cable_type.is_empty() && !scheme.rows.iter().any(|r| r.cable_type == need.cable_type);
    if typed {
        return best(
            parts
                .iter()
                .filter(|f| f.cable_type == need.cable_type && fits(f, None))
                .collect(),
        );
    }
    if scheme.rows.is_empty() {
        return best(parts.iter().filter(|f| fits(f, None)).collect());
    }
    scheme
        .rows
        .iter()
        .find_map(|row| best(parts.iter().filter(|f| fits(f, Some(row))).collect()))
}

/// The identifying data of a connection or template (CAB-027): definition, shield, pair
/// index, potential type, colour/number, cross-section.
#[derive(Debug, Clone, Default, PartialEq)]
struct Identity {
    definition: String,
    shield: String,
    pair: String,
    potential: Potential,
    color: String,
    cross_section: String,
}

fn text(v: Option<&Value>) -> String {
    match v {
        Some(Value::Text(t)) => t.trim().to_string(),
        Some(Value::Dec(d)) => d.to_string(),
        Some(Value::Int(i)) => i.to_string(),
        _ => String::new(),
    }
}

impl Identity {
    fn of_template(t: &Object) -> Identity {
        Identity {
            definition: t.text(ft::DEFINITION_KEY).to_string(),
            shield: text(t.get(SHIELD_KEY)),
            pair: text(t.get(PAIR_KEY)),
            potential: potential_of(t.get(POTENTIAL_KEY)),
            color: text(t.get(COLOR_KEY)),
            cross_section: text(t.get(CROSS_SECTION_KEY)),
        }
    }

    fn of_connection(c: &Object) -> Identity {
        Identity {
            definition: c.text(crate::connection::DEFINITION_KEY).to_string(),
            shield: text(c.get(SHIELDED_BY_KEY)),
            pair: text(c.get(cd::PAIR_INDEX_KEY)),
            potential: crate::potential::potential_type(c),
            color: text(c.get(cd::COLOR_KEY)),
            cross_section: text(c.get(cd::CROSS_SECTION_KEY)),
        }
    }

    /// Whether connection `c` fits template `self` (CAB-027): each value the template has,
    /// the connection has too; a shielded template also takes an unshielded connection.
    fn fits(&self, c: &Identity) -> bool {
        let same = |t: &str, x: &str| t.is_empty() || t == x;
        same(&self.definition, &c.definition)
            && (self.shield.is_empty() || c.shield.is_empty() || self.shield == c.shield)
            && same(&self.pair, &c.pair)
            && (self.potential == Potential::Undefined || self.potential == c.potential)
            && same(&self.color, &c.color)
            && same(&self.cross_section, &c.cross_section)
    }
}

/// The templates `connections` (in CAB-010 order) overlay (CAB-026, ADR-0074): each the first
/// free fitting one, shielded matches before unshielded ones.
pub fn pairs(
    doc: &Document,
    connections: &[ObjectId],
    templates: &[&Object],
) -> Vec<(ObjectId, Option<ObjectId>)> {
    let ids: Vec<Identity> = templates.iter().map(|t| Identity::of_template(t)).collect();
    let mut used = vec![false; templates.len()];
    let mut out = Vec::new();
    // Two rounds: connections matching a shield exactly first.
    let mut chosen: BTreeMap<ObjectId, usize> = BTreeMap::new();
    for exact in [true, false] {
        for c in connections {
            if chosen.contains_key(c) {
                continue;
            }
            let Some(o) = doc.get(*c) else { continue };
            let me = Identity::of_connection(o);
            let pick = (0..templates.len()).find(|k| {
                !used[*k] && ids[*k].fits(&me) && (!exact || ids[*k].shield == me.shield)
            });
            if let Some(k) = pick {
                used[k] = true;
                chosen.insert(*c, k);
            }
        }
    }
    for c in connections {
        out.push((*c, chosen.get(c).map(|k| templates[*k].id)));
    }
    out
}

/// The data template `t` gives a connection (CAB-026, CAB-027).
fn template_data(t: &Object) -> Vec<(&'static str, Value)> {
    let mut v = Vec::new();
    let def = t.text(ft::DEFINITION_KEY);
    if !def.is_empty() {
        v.push((crate::connection::DEFINITION_KEY, Value::Text(def.into())));
    }
    for (tk, ck) in [
        (COLOR_KEY, cd::COLOR_KEY),
        (PAIR_KEY, cd::PAIR_INDEX_KEY),
        (CROSS_SECTION_KEY, cd::CROSS_SECTION_KEY),
        (SHIELD_KEY, SHIELDED_BY_KEY),
    ] {
        let x = text(t.get(tk));
        if !x.is_empty() {
            v.push((ck, Value::Text(x)));
        }
    }
    let p = potential_of(t.get(POTENTIAL_KEY));
    if p != Potential::Undefined {
        v.push((crate::potential::TYPE_KEY, Value::Int(p.code())));
    }
    v
}

/// Where a connection's data is written (ADR-0074): its cable definition points (else its
/// definition points); an unplaced connection itself.
fn data_holders(doc: &Document, c: &Object) -> Vec<ObjectId> {
    let points = crate::connection::stored_definition_points(c);
    let cable: Vec<ObjectId> = points
        .iter()
        .copied()
        .filter(|p| doc.get(*p).is_some_and(cable::is_cable_point))
        .collect();
    match (cable.is_empty(), points.is_empty()) {
        (false, _) => cable,
        (true, false) => points,
        (true, true) => vec![c.id],
    }
}

/// The changes giving connection `c` template `t`'s data (CAB-026): with `overwrite` the
/// template's values replace the connection's, else only empty values are filled.
pub fn give(doc: &Document, c: ObjectId, t: &Object, overwrite: bool) -> Vec<Change> {
    let Some(o) = doc.get(c) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for holder in data_holders(doc, o) {
        let Some(h) = doc.get(holder) else { continue };
        for (k, v) in template_data(t) {
            // A definition point has no potential type: its connection's follows from the
            // circuit, and a protective conductor only goes to a protective connection.
            if k == crate::potential::TYPE_KEY && h.class != crate::connection::CLASS {
                continue;
            }
            let empty = h.get(k).is_none_or(cd::is_empty);
            if (overwrite || empty) && h.get(k) != Some(&v) {
                out.push(Change::set(holder, k, v));
            }
        }
    }
    out
}

/// How automatic assignment treats existing data (CAB-027).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Assign {
    /// Only the potential type compared; the part's data overwrites.
    ReassignAll,
    /// Only where identifying data matches; existing data kept, missing data added.
    KeepExisting,
}

/// Automatic assignment (CAB-027) of the conductors `templates` to `connections` (in
/// CAB-010 order).
pub fn assign(
    doc: &Document,
    connections: &[ObjectId],
    templates: &[&Object],
    how: Assign,
) -> Vec<Change> {
    let mut out = Vec::new();
    match how {
        Assign::KeepExisting => {
            for (c, t) in pairs(doc, connections, templates) {
                if let Some(t) = t.and_then(|t| doc_template(templates, t)) {
                    out.extend(give(doc, c, t, false));
                }
            }
        }
        Assign::ReassignAll => out.extend(by_potential(doc, connections, templates, true)),
    }
    out
}

/// The templates handed to `connections` in order by potential type alone (CAB-027
/// "Reassign all"), their data given with or without `overwrite`.
fn by_potential(
    doc: &Document,
    connections: &[ObjectId],
    templates: &[&Object],
    overwrite: bool,
) -> Vec<Change> {
    let mut out = Vec::new();
    let mut used = vec![false; templates.len()];
    for c in connections {
        let Some(o) = doc.get(*c) else { continue };
        let p = crate::potential::potential_type(o);
        let pick = (0..templates.len()).find(|k| {
            let tp = potential_of(templates[*k].get(POTENTIAL_KEY));
            !used[*k] && (tp == p || (p == Potential::Undefined && !protective(tp)))
        });
        if let Some(k) = pick {
            used[k] = true;
            out.extend(give(doc, *c, templates[k], overwrite));
        }
    }
    out
}

/// The project's standard cable (CAB-013): part number and variant of the project cable
/// settings; empty: none.
pub const STANDARD_SETTING: &str = "project.cables.standard_cable";
pub const STANDARD_VARIANT_SETTING: &str = "project.cables.standard_cable_variant";

/// A new cable drawn over `connections` with the standard cable `templates` (CAB-013): the
/// conductors handed out in order by potential type, filling only empty values (existing
/// connection properties are not changed); the cable takes no part.
pub fn standard_cable(
    doc: &Document,
    connections: &[ObjectId],
    templates: &[&Object],
) -> Vec<Change> {
    by_potential(doc, connections, templates, false)
}

fn doc_template<'a>(templates: &[&'a Object], id: ObjectId) -> Option<&'a Object> {
    templates.iter().copied().find(|t| t.id == id)
}

/// Whether a connection of potential `from` may go to a template of potential `to`
/// (CAB-026): PE/PEN and SH stay among themselves.
fn compatible(from: Potential, to: Potential) -> bool {
    let class = |p: Potential| match p {
        Potential::PE | Potential::PEN => 1,
        Potential::SH => 2,
        _ => 0,
    };
    class(from) == class(to)
}

/// Manual assignment (CAB-026): connection `c` moved to the free template `t`; refused for
/// another potential class or another shield. The template's data overwrites the
/// connection's.
pub fn move_to(
    doc: &Document,
    connections: &[ObjectId],
    templates: &[&Object],
    c: ObjectId,
    t: ObjectId,
) -> Result<Vec<Change>, String> {
    let o = doc.get(c).ok_or("No such connection")?;
    let tpl = doc_template(templates, t).ok_or("No such function template")?;
    if pairs(doc, connections, templates)
        .iter()
        .any(|(x, y)| *x != c && *y == Some(t))
    {
        return Err("The function template is taken: exchange the connections".into());
    }
    let me = Identity::of_connection(o);
    let there = Identity::of_template(tpl);
    if !compatible(me.potential, there.potential) {
        return Err("PE/PEN and SH connections stay with templates of their potential type".into());
    }
    if !me.shield.is_empty() && !there.shield.is_empty() && me.shield != there.shield {
        return Err("A connection does not move to another shield".into());
    }
    Ok(give(doc, c, tpl, true))
}

/// Manual exchange (CAB-026): connections `a` and `b` swap pair index, colour/number and
/// cross-section; only of one potential type and one shield.
pub fn exchange(doc: &Document, a: ObjectId, b: ObjectId) -> Result<Vec<Change>, String> {
    let (x, y) = (
        doc.get(a).ok_or("No such connection")?,
        doc.get(b).ok_or("No such connection")?,
    );
    let (ix, iy) = (Identity::of_connection(x), Identity::of_connection(y));
    if ix.potential != iy.potential {
        return Err("Only connections of one potential type are exchanged".into());
    }
    if ix.shield != iy.shield {
        return Err("Connections of different shields are not exchanged".into());
    }
    let mut out = Vec::new();
    for (from, to) in [(x, y), (y, x)] {
        for holder in data_holders(doc, to) {
            for k in [cd::PAIR_INDEX_KEY, cd::COLOR_KEY, cd::CROSS_SECTION_KEY] {
                out.push(Change::SetProp {
                    id: holder,
                    key: k.into(),
                    slot: 0,
                    value: from.get(k).cloned(),
                });
            }
        }
    }
    Ok(out)
}

/// The label of a part for messages: number (variant).
pub fn label(doc: &Document, part: ObjectId) -> String {
    doc.get(part).map(|p| Part(p).label()).unwrap_or_default()
}

/// A step of inserting a cable part as a device (CAB-012).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InsertStep {
    /// The cable definition line.
    Definition,
    /// A cable connection: a definition point with conductor template `template`'s data.
    Connection(ObjectId),
    /// A shield named so, ahead of the shielded conductor.
    Shield(String),
}

/// The steps of inserting a cable part (CAB-012): the cable definition, then each conductor
/// in part order, a shield before a conductor of potential SH, named by its colour/number
/// (once per name).
pub fn insert_steps(doc: &Document, part: ObjectId) -> Vec<InsertStep> {
    let mut out = vec![InsertStep::Definition];
    let mut shields: Vec<String> = Vec::new();
    for t in conductors(doc, part) {
        if potential_of(t.get(POTENTIAL_KEY)) == Potential::SH {
            let name = text(t.get(COLOR_KEY));
            if !shields.contains(&name) {
                shields.push(name.clone());
                out.push(InsertStep::Shield(name));
            }
        }
        out.push(InsertStep::Connection(t.id));
    }
    out
}

/// The definition point data a conductor template gives (CAB-012): its data and the
/// cable's DT blocks.
pub fn point_data(
    t: &Object,
    cable_tag: &[(crate::identifier::Block, String)],
) -> Vec<(&'static str, Value)> {
    let mut v = template_data(t);
    v.retain(|(k, _)| *k != crate::connection::DEFINITION_KEY);
    for (b, x) in cable_tag {
        v.push((b.key(), Value::Text(x.clone())));
    }
    v
}

/// What connecting missing cable connections made (CAB-011).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Missing {
    pub connections: usize,
    pub terminals: usize,
}

/// The terminal definition a spare terminal of potential `p` takes (CAB-011): a PE or SH
/// terminal for those potentials, else the terminal with saddle jumper of two points.
fn spare_definition(p: Potential) -> Option<String> {
    let lib = crate::function_definitions::library();
    let two = |d: &&crate::function_definitions::Definition| {
        d.report == ReportRole::Terminal
            && !d.deprecated
            && !d.general
            && d.point_count() == Some(2)
    };
    let of = |want: Potential| {
        lib.definitions
            .iter()
            .filter(two)
            .find(|d| d.logic(2).iter().any(|l| l.potential == want))
    };
    let pick = match p {
        Potential::PE | Potential::PEN => of(Potential::PE),
        Potential::SH => of(Potential::SH),
        _ => None,
    };
    pick.or_else(|| {
        lib.definitions
            .iter()
            .filter(two)
            .find(|d| d.key.contains("saddle"))
    })
    .or_else(|| lib.definitions.iter().find(two))
    .map(|d| d.key.clone())
}

/// The next designation at the end of a strip: one past its largest number.
fn next_designation(doc: &Document, s: &crate::terminal::Strip, taken: usize) -> String {
    let max = s
        .terminals
        .iter()
        .filter_map(|t| doc.get(*t))
        .filter_map(|t| crate::terminal::designation(t).trim().parse::<u64>().ok())
        .max()
        .unwrap_or(0);
    (max + 1 + taken as u64).to_string()
}

/// Connect cable connections (CAB-011): for each conductor of the cable's part no
/// connection overlays, a spare unplaced terminal in each of the two strips the cable
/// connects, numbered at their ends, and an unplaced connection of the cable between them
/// with the conductor's data. The new terminals are wired on the side (external or
/// internal) the strip's existing cable connection uses. Refused unless a connection of the
/// cable joins two terminals.
pub fn connect_missing(
    doc: &Document,
    cable: &Cable,
    order: &[ObjectId],
    templates: &[&Object],
    options: &crate::connection::Options,
    c: &crate::device_tag::Completion,
) -> Result<(Vec<Change>, Missing), String> {
    use crate::connection::{ConnectionRef, End};
    let used: Vec<ObjectId> = pairs(doc, order, templates)
        .into_iter()
        .filter_map(|(_, t)| t)
        .collect();
    let free: Vec<&Object> = templates
        .iter()
        .copied()
        .filter(|t| !used.contains(&t.id))
        .collect();
    // The two strips, and the side each is wired on.
    let ends = order.iter().find_map(|k| {
        let r = ConnectionRef(doc.get(*k)?);
        let (a, b) = (r.source()?, r.target()?);
        let side = |e: End| -> Option<(crate::terminal::Strip, bool)> {
            let f = doc
                .get(e.function)
                .filter(|f| crate::terminal::is_terminal(f))?;
            let internal = crate::function::Function(f)
                .logic()
                .get(e.point.saturating_sub(1))
                .is_some_and(|l| l.internal);
            Some((crate::terminal::strip_of(doc, e.function, c)?, internal))
        };
        Some((side(a)?, side(b)?))
    });
    let Some(((sa, ia), (sb, ib))) = ends else {
        return Err("The cable connects no two terminals".into());
    };
    let root = doc
        .of_class(crate::props::class::PROJECT)
        .next()
        .ok_or("No project")?
        .id;
    let main = cable
        .main(doc)
        .and_then(|m| doc.get(m))
        .ok_or("The cable has no main function")?;
    let cable_tag = crate::device_tag::blocks_of(main);
    let mut scratch = doc.clone();
    let mut out = Vec::new();
    let mut made = Missing::default();
    for (n, t) in free.iter().enumerate() {
        let potential = potential_of(t.get(POTENTIAL_KEY));
        let def =
            spare_definition(potential).ok_or("No terminal definition for a spare terminal")?;
        let mut new_end = |s: &crate::terminal::Strip, internal: bool| -> Result<End, String> {
            let blocks = s
                .definition
                .or(s.terminals.first().copied())
                .and_then(|f| scratch.get(f))
                .map(crate::device_tag::blocks_of)
                .unwrap_or_default();
            let (id, mut ch) = crate::function::create(&scratch, root, &def, &blocks, c)?;
            if let Some(Change::Insert(o)) = ch.first_mut() {
                o.props.insert_raw(
                    crate::terminal::DESIGNATION_KEY,
                    0,
                    Value::Text(next_designation(doc, s, n)),
                );
                o.props
                    .insert_raw(crate::function::MAIN_TERMINAL_KEY, 0, Value::Bool(true));
                scratch.insert(o.clone());
            }
            out.extend(ch);
            out.extend(crate::terminal::positions_for_new(
                &scratch,
                &blocks,
                &[id],
                c,
            ));
            made.terminals += 1;
            let point = scratch
                .get(id)
                .map(|o| crate::function::Function(o).logic())
                .and_then(|l| l.iter().position(|p| p.internal == internal))
                .map_or(1, |k| k + 1);
            Ok(End {
                function: id,
                point,
            })
        };
        let a = new_end(&sa, ia)?;
        let b = new_end(&sb, ib)?;
        let mut k = crate::unplaced::new_object(
            &scratch,
            Some(a),
            Some(b),
            Some(t.text(ft::DEFINITION_KEY)),
            options,
        )?;
        for (bl, v) in &cable_tag {
            k.props.insert_raw(bl.key(), 0, Value::Text(v.clone()));
        }
        for (key, v) in template_data(t) {
            k.props.insert_raw(key, 0, v);
        }
        scratch.insert(k.clone());
        out.push(Change::Insert(k));
        made.connections += 1;
    }
    Ok((out, made))
}

/// The origin of a project part (ADR-0074, until the bill of materials' ADR-0068): a part
/// reference under the project root carrying this key belongs to the project, not to a
/// function. Adding up cable lengths makes the ones of origin [`CABLE_LENGTHS`].
pub const PROJECT_PART_KEY: &str = "part_ref.project_part";
pub const CABLE_LENGTHS: &str = "cable_lengths";
/// A cable's flag keeping it out of the length summation (CAB-031).
pub const EXCLUDE_LENGTH_KEY: &str = "cable_exclude_from_length_summation";

/// Metres per unit of length; an unknown unit counts as metres.
fn metres(unit: &str) -> f64 {
    match unit.trim().to_lowercase().as_str() {
        "mm" => 0.001,
        "cm" => 0.01,
        "km" => 1000.0,
        "in" => 0.0254,
        "ft" => 0.3048,
        _ => 1.0,
    }
}

/// One complete cable type of the summation (CAB-031).
#[derive(Debug, Clone, PartialEq)]
pub struct LengthRow {
    /// Cable type, number of connections, cross-section and its unit.
    pub complete_type: String,
    /// The main functions of the cables added up.
    pub cables: Vec<ObjectId>,
    /// Their sum and the longest, in metres.
    pub calculated: f64,
    pub longest: f64,
    /// The part: the longest cable's, unless chosen otherwise.
    pub part: Option<(String, String)>,
    /// The part's length (its price unit), in metres.
    pub part_length: Option<f64>,
    /// How many of the part (calculated length / part length, rounded up); editable.
    pub required: u32,
}

/// The first cable part of a main function (the group Cables), as stored in the project.
fn cable_part_row(doc: &Document, main: ObjectId) -> Option<(crate::part_reference::Row, &Object)> {
    crate::part_reference::rows(doc, main)
        .into_iter()
        .find_map(|r| {
            let p = crate::part_reference::stored(doc, &r.number, &r.variant)?;
            (p.text(parts::GROUP_KEY) == GROUP).then_some((r, p))
        })
}

/// The length a part comes in (CAB-031): its price unit in its quantity unit.
pub fn part_length(part: &Object) -> Option<f64> {
    let n = number(part.get("part.price_unit"))?;
    // The unit is multilingual text; unit symbols read the same in every language.
    let unit = match part.get("part.quantity_unit") {
        Some(Value::MlText(m)) => m
            .languages()
            .find_map(|l| m.get_exact(l))
            .unwrap_or("")
            .to_string(),
        v => text(v),
    };
    (n > 0.0).then(|| n * metres(&unit))
}

/// Adding up cable lengths (CAB-031): the project's cables with a length, by complete cable
/// type; excluded and prefabricated cables left out.
pub fn length_rows(
    doc: &Document,
    c: &crate::device_tag::Completion,
    project_unit: crate::connection_data::LengthUnit,
) -> Vec<LengthRow> {
    let mut rows: Vec<LengthRow> = Vec::new();
    for cable in cable::cables(doc, c) {
        let Some(main) = cable.main(doc).and_then(|m| doc.get(m)) else {
            continue;
        };
        if matches!(main.get(EXCLUDE_LENGTH_KEY), Some(Value::Bool(true))) {
            continue;
        }
        let part = cable_part_row(doc, main.id);
        if part
            .as_ref()
            .is_some_and(|(_, p)| p.text(parts::SUBGROUP_KEY) == "prefabricated")
        {
            continue;
        }
        let Some(length) = number(main.get(cable::LENGTH_KEY)).filter(|l| *l > 0.0) else {
            continue;
        };
        // CAB-019: the cable's unit (a choice), the project's for "as in project".
        let length = length
            * cable::length_unit_of(main, project_unit)
                .mm()
                .map_or(1.0, |mm| mm / 1000.0);
        let complete_type = format!(
            "{} {}x{} {}",
            main.text(cable::TYPE_KEY),
            main.text(cable::CONNECTIONS_KEY),
            text(main.get(cable::CROSS_SECTION_KEY)),
            main.text(cable::CROSS_SECTION_UNIT_KEY)
        )
        .trim()
        .to_string();
        let k = match rows.iter().position(|r| r.complete_type == complete_type) {
            Some(k) => k,
            None => {
                rows.push(LengthRow {
                    complete_type,
                    cables: Vec::new(),
                    calculated: 0.0,
                    longest: 0.0,
                    part: None,
                    part_length: None,
                    required: 0,
                });
                rows.len() - 1
            }
        };
        let row = &mut rows[k];
        row.cables.push(main.id);
        row.calculated += length;
        if length > row.longest {
            row.longest = length;
            if let Some((r, p)) = &part {
                row.part = Some((r.number.clone(), r.variant.clone()));
                row.part_length = part_length(p);
            }
        }
    }
    for r in &mut rows {
        r.required = required(r.calculated, r.part_length);
    }
    rows.sort_by(|a, b| a.complete_type.cmp(&b.complete_type));
    rows
}

/// How many parts of `part_length` cover `calculated` (CAB-031); without a length, none.
pub fn required(calculated: f64, part_length: Option<f64>) -> u32 {
    part_length.map_or(0, |l| (calculated / l - 1e-9).ceil().max(0.0) as u32)
}

/// The changes the summation's OK makes (CAB-031): the old cable project parts removed, a
/// project part per row with a part and a quantity, and the quantity of the added-up cables'
/// own cable parts set to zero.
pub fn apply_lengths(doc: &Document, root: ObjectId, rows: &[LengthRow]) -> Vec<Change> {
    let mut out: Vec<Change> = doc
        .of_class(crate::part_reference::CLASS)
        .filter(|r| r.text(PROJECT_PART_KEY) == CABLE_LENGTHS)
        .map(|r| Change::Remove(r.id))
        .collect();
    for row in rows {
        let Some((number, variant)) = &row.part else {
            continue;
        };
        if row.required == 0 {
            continue;
        }
        let mut o = Object::new(crate::part_reference::CLASS);
        o.parent = Some(root);
        o.props.insert_raw(
            crate::part_reference::NUMBER_KEY,
            0,
            Value::Text(number.clone()),
        );
        o.props.insert_raw(
            crate::part_reference::VARIANT_KEY,
            0,
            Value::Text(variant.clone()),
        );
        o.props.insert_raw(
            crate::part_reference::COUNT_KEY,
            0,
            Value::Int(i64::from(row.required)),
        );
        o.props
            .insert_raw(PROJECT_PART_KEY, 0, Value::Text(CABLE_LENGTHS.into()));
        out.push(Change::Insert(o));
        for main in &row.cables {
            for r in crate::part_reference::references(doc, *main) {
                let is_cable = crate::part_reference::stored(
                    doc,
                    r.text(crate::part_reference::NUMBER_KEY),
                    r.text(crate::part_reference::VARIANT_KEY),
                )
                .is_some_and(|p| p.text(parts::GROUP_KEY) == GROUP);
                if is_cable && r.get(crate::part_reference::COUNT_KEY) != Some(&Value::Int(0)) {
                    out.push(Change::set(
                        r.id,
                        crate::part_reference::COUNT_KEY,
                        Value::Int(0),
                    ));
                }
            }
        }
    }
    out
}

/// The project's cable project parts (CAB-031).
pub fn cable_project_parts(doc: &Document) -> Vec<&Object> {
    doc.of_class(crate::part_reference::CLASS)
        .filter(|r| r.text(PROJECT_PART_KEY) == CABLE_LENGTHS)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Session;
    use crate::props::PropertyRegistry;

    #[test]
    fn connection_entries_count_as_the_spec_says() {
        // CAB-024, CAB-030 acceptance: 3x3 is 9.
        assert_eq!(connections_of("4PE"), Some((4, 1)));
        assert_eq!(connections_of("4G"), Some((4, 0)));
        assert_eq!(connections_of("4X"), Some((4, 0)));
        assert_eq!(connections_of("3x3"), Some((9, 0)));
        assert_eq!(connections_of("3a3"), Some((9, 0)));
        assert_eq!(connections_of("3+3"), Some((6, 0)));
        assert_eq!(connections_of("7"), Some((7, 0)));
        assert_eq!(connections_of("x"), None);
    }

    fn facts(n: u32, v: f64) -> Facts {
        Facts {
            part: ObjectId::new(),
            manufacturer: "ACME".into(),
            cable_type: "NYY".into(),
            conductors: n,
            pe: 0,
            voltage: Some(v),
        }
    }

    #[test]
    fn selection_takes_the_smallest_adequate_part() {
        // CAB-024 acceptance: 5 cores at 300 V take the 300 V part, not the 500 V one.
        // CAB-025 acceptance: 10 connections with +2 spares take a 12-core cable.
        let parts = [
            facts(5, 500.0),
            facts(5, 300.0),
            facts(7, 300.0),
            facts(12, 300.0),
        ];
        let need = Need {
            connections: 5,
            voltage: Some(300.0),
            cable_type: String::new(),
        };
        let scheme = SelectionScheme::default();
        assert_eq!(select(&parts, &need, &scheme), Some(parts[1].part));
        let scheme = SelectionScheme {
            spare_from: 10,
            spare: 2,
            ..Default::default()
        };
        let mut doc = Document::new();
        let mut main = Object::new(crate::function::CLASS);
        main.props
            .insert_raw(crate::function::MAIN_KEY, 0, Value::Bool(true));
        let cable = Cable {
            dt: "W1".into(),
            functions: vec![main.id],
            shields: Vec::new(),
            connections: (0..10).map(|_| ObjectId::new()).collect(),
        };
        doc.insert(main);
        let need = need_of(&doc, &cable, &scheme);
        assert_eq!(need.connections, 12);
        assert_eq!(select(&parts, &need, &scheme), Some(parts[3].part));
        // A row restricting the counts: the row's choice, else the next row.
        let rows = SelectionScheme {
            rows: vec![
                Preselection {
                    connections: vec![7],
                    ..Default::default()
                },
                Preselection::default(),
            ],
            ..Default::default()
        };
        let need = Need {
            connections: 5,
            voltage: None,
            cable_type: String::new(),
        };
        assert_eq!(select(&parts, &need, &rows), Some(parts[2].part));
    }

    /// A conductor template under `part` with colour, potential.
    fn template(
        s: &mut Session,
        part: ObjectId,
        def: &str,
        color: &str,
        potential: Potential,
    ) -> ObjectId {
        let (t, c) = ft::add(&s.doc, part, def).unwrap();
        s.commit("t", vec![c]).unwrap();
        let mut ch = Vec::new();
        if !color.is_empty() {
            ch.push(Change::set(t, COLOR_KEY, Value::Text(color.into())));
        }
        if potential != Potential::Undefined {
            ch.push(Change::set(t, POTENTIAL_KEY, Value::Int(potential.code())));
        }
        if !ch.is_empty() {
            s.commit("d", ch).unwrap();
        }
        t
    }

    fn connection(s: &mut Session, def: &str, color: &str, potential: Potential) -> ObjectId {
        let mut o = Object::new(crate::connection::CLASS);
        o.props.insert_raw(
            crate::connection::DEFINITION_KEY,
            0,
            Value::Text(def.into()),
        );
        if !color.is_empty() {
            o.props
                .insert_raw(cd::COLOR_KEY, 0, Value::Text(color.into()));
        }
        if potential != Potential::Undefined {
            o.props
                .insert_raw(crate::potential::TYPE_KEY, 0, Value::Int(potential.code()));
        }
        let id = o.id;
        s.commit_system("c", vec![Change::Insert(o)]).unwrap();
        id
    }

    #[test]
    fn assignment_keeps_and_reassigns_moves_and_exchanges() {
        // CAB-027 acceptance: keep-existing leaves a manually coloured wire alone while
        // blank-colour templates fill the empty ones. CAB-026 acceptance: a PE conductor
        // does not move to a non-PE template; exchanging swaps colours.
        let wire = crate::function_definitions::library()
            .definitions
            .iter()
            .find(|d| d.report == ReportRole::Connection && !d.general && !d.deprecated)
            .unwrap()
            .key
            .clone();
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        let mut p = Object::new(parts::CLASS);
        let part = p.id;
        p.props
            .insert_raw(parts::NUMBER_KEY, 0, Value::Text("W".into()));
        s.commit_system("p", vec![Change::Insert(p)]).unwrap();
        let t_bk = template(&mut s, part, &wire, "BK", Potential::Undefined);
        let t_any = template(&mut s, part, &wire, "", Potential::Undefined);
        let t_pe = template(&mut s, part, &wire, "GNYE", Potential::PE);
        let red = connection(&mut s, &wire, "RD", Potential::Undefined);
        let blank = connection(&mut s, &wire, "", Potential::Undefined);
        let pe = connection(&mut s, &wire, "", Potential::PE);
        let conns = [red, blank, pe];
        let templates: Vec<&Object> = conductors(&s.doc, part);
        assert_eq!(templates.len(), 3);
        let ch = assign(&s.doc, &conns, &templates, Assign::KeepExisting);
        s.commit("keep", ch).unwrap();
        let color =
            |s: &Session, c: ObjectId| s.doc.get(c).unwrap().text(cd::COLOR_KEY).to_string();
        assert_eq!(color(&s, red), "RD", "the manual colour stays");
        // A template value must be the connection's (CAB-027: 5/blank does not match): the
        // red wire, first in order, takes the blank template; the blank-coloured PE
        // conductor fits none yet.
        assert_eq!(color(&s, pe), "");
        let templates: Vec<&Object> = conductors(&s.doc, part);
        let found = pairs(&s.doc, &conns, &templates);
        assert_eq!(found[0].1, Some(t_any));
        assert_eq!(found[1].1, None);
        assert_eq!(found[2].1, None);
        // The PE conductor goes to the PE template by hand, not to BK.
        assert!(move_to(&s.doc, &conns, &templates, pe, t_bk).is_err());
        let ch = move_to(&s.doc, &conns, &templates, pe, t_pe).unwrap();
        s.commit("pe", ch).unwrap();
        assert_eq!(color(&s, pe), "GNYE");
        let templates: Vec<&Object> = conductors(&s.doc, part);
        let ch = move_to(&s.doc, &conns, &templates, red, t_bk).unwrap();
        s.commit("move", ch).unwrap();
        assert_eq!(color(&s, red), "BK");
        let ch = exchange(&s.doc, red, blank).unwrap();
        s.commit("exchange", ch).unwrap();
        assert_eq!(color(&s, blank), "BK");
        assert!(exchange(&s.doc, red, pe).is_err(), "other potential type");
        // Reassign all overwrites by potential type.
        let templates: Vec<&Object> = conductors(&s.doc, part);
        let ch = assign(&s.doc, &conns, &templates, Assign::ReassignAll);
        s.commit("all", ch).unwrap();
        assert_eq!(color(&s, red), "BK");
        assert_eq!(color(&s, pe), "GNYE");
    }

    #[test]
    fn adding_up_three_57_m_cables() {
        // CAB-031 acceptance: three cables of 57 m of one type: one project part, 171 m
        // calculated, 57 m longest, 2 drums of 100 m (editable to 3).
        let mut db = Session::new(Document::new(), PropertyRegistry::standard())
            .with_rules(Box::new(parts::Rules));
        let root = parts::new_database("C");
        let droot = root.id;
        db.commit_system("db", vec![Change::Insert(root)]).unwrap();
        let (p, c) = parts::new_part(&db.doc, droot, "NYY-4", "").unwrap();
        db.commit("p", vec![c]).unwrap();
        let set = |k: &str, v: Value| Change::set(p, k, v);
        db.commit(
            "data",
            vec![
                set(
                    parts::GENERIC_GROUP_KEY,
                    Value::Text("electrical_engineering".into()),
                ),
                set(parts::GROUP_KEY, Value::Text(GROUP.into())),
                set("part.price_unit", Value::Int(100)),
                set(
                    "part.quantity_unit",
                    Value::MlText(crate::value::MlText::single(
                        crate::value::Lang::new("en"),
                        "m",
                    )),
                ),
            ],
        )
        .unwrap();
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        let project = Object::new(crate::props::class::PROJECT);
        let proot = project.id;
        s.commit_system("p", vec![Change::Insert(project)]).unwrap();
        let ch =
            crate::part_reference::store_parts(&s.doc, &db.doc, &[("NYY-4".into(), String::new())])
                .unwrap();
        s.commit("store", ch).unwrap();
        let c = crate::device_tag::Completion::default();
        let key = cable::definition_key(false).unwrap();
        let mut mains = Vec::new();
        for (dt, len) in [("W1", "57"), ("W2", "57"), ("W3", "57"), ("W4", "")] {
            let tag = vec![(crate::identifier::Block::Device, dt.to_string())];
            let (id, mut ch) = crate::function::create(&s.doc, proot, &key, &tag, &c).unwrap();
            if let Some(Change::Insert(o)) = ch.first_mut() {
                for (k, v) in [
                    (cable::TYPE_KEY, "NYY"),
                    (cable::CONNECTIONS_KEY, "4"),
                    (cable::LENGTH_KEY, len),
                    (cable::LENGTH_UNIT_KEY, ""),
                ] {
                    if !v.is_empty() {
                        o.props.insert_raw(k, 0, Value::Text(v.into()));
                    }
                }
                o.props
                    .insert_raw(crate::function::MAIN_KEY, 0, Value::Bool(true));
            }
            s.commit("cable", ch).unwrap();
            let ch = crate::part_reference::set_rows(
                &s.doc,
                id,
                &[crate::part_reference::Row::new("NYY-4", "")],
            )
            .unwrap();
            s.commit("part", ch).unwrap();
            mains.push(id);
        }
        let rows = length_rows(&s.doc, &c, crate::connection_data::LengthUnit::M);
        assert_eq!(rows.len(), 1, "one complete cable type; W4 has no length");
        let r = &rows[0];
        assert!((r.calculated - 171.0).abs() < 1e-9 && (r.longest - 57.0).abs() < 1e-9);
        assert_eq!(r.part, Some(("NYY-4".into(), String::new())));
        assert_eq!(r.required, 2);
        let mut edited = rows.clone();
        edited[0].required = 3;
        s.commit("apply", apply_lengths(&s.doc, proot, &edited))
            .unwrap();
        let project_parts = cable_project_parts(&s.doc);
        assert_eq!(project_parts.len(), 1);
        assert_eq!(
            project_parts[0].get(crate::part_reference::COUNT_KEY),
            Some(&Value::Int(3))
        );
        assert_eq!(
            crate::part_reference::rows(&s.doc, mains[0])[0].count,
            0,
            "reset"
        );
        assert_eq!(
            crate::part_reference::rows(&s.doc, mains[3])[0].count,
            1,
            "not added up"
        );
        // Running it again replaces the project part.
        s.commit("again", apply_lengths(&s.doc, proot, &edited))
            .unwrap();
        assert_eq!(cable_project_parts(&s.doc).len(), 1);
        // CAB-019: a length without a unit is in the project's unit; a cable's own unit (a
        // choice) counts as it says: W1 in millimetres adds 0.057 m.
        let km = length_rows(&s.doc, &c, crate::connection_data::LengthUnit::Km);
        assert!((km[0].calculated - 171_000.0).abs() < 1e-6);
        use crate::format::Choice as _;
        s.commit(
            "mm",
            vec![Change::set(
                mains[0],
                cable::LENGTH_UNIT_KEY,
                Value::Int(crate::connection_data::LengthUnit::Mm.code()),
            )],
        )
        .unwrap();
        let rows = length_rows(&s.doc, &c, crate::connection_data::LengthUnit::M);
        assert!(
            (rows[0].calculated - 114.057).abs() < 1e-9,
            "{}",
            rows[0].calculated
        );
        // CAB-032 acceptance: with cable project parts on, the summarized parts list holds
        // the aggregated drums; the cables' own parts are a choice of their own.
        use crate::report::{BreakUp, CableParts, summarized_parts_list};
        let lines = |cables: CableParts| -> (usize, usize) {
            let items =
                summarized_parts_list(&s.doc, &c, &BreakUp::NONE, &cables, &Default::default());
            let project = items
                .iter()
                .filter(|i| {
                    i.record.objects["part_reference"][0].text(PROJECT_PART_KEY) == CABLE_LENGTHS
                })
                .count();
            (project, items.len() - project)
        };
        assert_eq!(lines(CableParts::default()), (1, 4));
        let only_project = CableParts {
            cables: false,
            ..Default::default()
        };
        assert_eq!(lines(only_project), (1, 0));
        let no_project = CableParts {
            project_parts: false,
            ..Default::default()
        };
        assert_eq!(lines(no_project), (0, 4));
    }

    #[test]
    fn a_standard_cable_fills_plain_wires() {
        // CAB-013 acceptance: a standard 4-core cable over 3 plain wires gives them the
        // first three core definitions; a value a wire has stays.
        let wire = crate::function_definitions::library()
            .definitions
            .iter()
            .find(|d| d.report == ReportRole::Connection && !d.general && !d.deprecated)
            .unwrap()
            .key
            .clone();
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        let p = Object::new(parts::CLASS);
        let part = p.id;
        s.commit_system("p", vec![Change::Insert(p)]).unwrap();
        for color in ["BK", "BU", "BN", "GY"] {
            template(&mut s, part, &wire, color, Potential::Undefined);
        }
        let a = connection(&mut s, &wire, "", Potential::Undefined);
        let b = connection(&mut s, &wire, "", Potential::Undefined);
        let c = connection(&mut s, &wire, "RD", Potential::Undefined);
        let templates = conductors(&s.doc, part);
        let ch = standard_cable(&s.doc, &[a, b, c], &templates);
        s.commit("standard", ch).unwrap();
        let color = |id: ObjectId| s.doc.get(id).unwrap().text(cd::COLOR_KEY).to_string();
        assert_eq!(color(a), "BK");
        assert_eq!(color(b), "BU");
        assert_eq!(color(c), "RD", "existing properties are not changed");
    }

    #[test]
    fn missing_cores_get_spare_terminals_and_connections() {
        // CAB-011 acceptance: a 5-core cable with 3 cores connected gives 2 new unplaced
        // connections and 4 spare terminals (2 per strip).
        use crate::connection::End;
        let lib = crate::function_definitions::library();
        let wire = lib
            .definitions
            .iter()
            .find(|d| d.report == ReportRole::Connection && !d.general && !d.deprecated)
            .unwrap()
            .key
            .clone();
        let term = spare_definition(Potential::Undefined).unwrap();
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        let project = Object::new(crate::props::class::PROJECT);
        let root = project.id;
        s.commit_system("p", vec![Change::Insert(project)]).unwrap();
        let c = crate::device_tag::Completion::default();
        let terminal = |s: &mut Session, strip: &str, n: usize| {
            let tag = vec![(crate::identifier::Block::Device, strip.to_string())];
            let (id, mut ch) = crate::function::create(&s.doc, root, &term, &tag, &c).unwrap();
            if let Some(Change::Insert(o)) = ch.first_mut() {
                o.props.insert_raw(
                    crate::terminal::DESIGNATION_KEY,
                    0,
                    Value::Text(n.to_string()),
                );
            }
            s.commit("t", ch).unwrap();
            id
        };
        let options = crate::connection::Options::default();
        let mut conns = Vec::new();
        for n in 1..=3 {
            let a = terminal(&mut s, "X1", n);
            let b = terminal(&mut s, "X2", n);
            let mut k = crate::unplaced::new_object(
                &s.doc,
                Some(End {
                    function: a,
                    point: 1,
                }),
                Some(End {
                    function: b,
                    point: 1,
                }),
                Some(&wire),
                &options,
            )
            .unwrap();
            k.props.insert_raw(
                crate::identifier::Block::Device.key(),
                0,
                Value::Text("W1".into()),
            );
            conns.push(k.id);
            s.commit("k", vec![Change::Insert(k)]).unwrap();
        }
        let p = Object::new(parts::CLASS);
        let part = p.id;
        s.commit_system("part", vec![Change::Insert(p)]).unwrap();
        for _ in 0..5 {
            template(&mut s, part, &wire, "", Potential::Undefined);
        }
        let mut main = Object::new(crate::function::CLASS);
        main.props.insert_raw(
            crate::function::DEFINITION_KEY,
            0,
            Value::Text(cable::definition_key(false).unwrap()),
        );
        main.props.insert_raw(
            crate::identifier::Block::Device.key(),
            0,
            Value::Text("W1".into()),
        );
        let main_id = main.id;
        s.commit("cable", vec![Change::Insert(main)]).unwrap();
        let cable = Cable {
            dt: "W1".into(),
            functions: vec![main_id],
            shields: Vec::new(),
            connections: conns.clone(),
        };
        let templates = conductors(&s.doc, part);
        let (ch, made) = connect_missing(&s.doc, &cable, &conns, &templates, &options, &c).unwrap();
        assert_eq!(
            made,
            Missing {
                connections: 2,
                terminals: 4
            }
        );
        drop(templates);
        s.commit("connect", ch).unwrap();
        let strips = crate::terminal::strips(&s.doc, &c);
        let sizes: Vec<usize> = strips.iter().map(|x| x.terminals.len()).collect();
        assert_eq!(sizes, [5, 5]);
        let names: Vec<&str> = strips[0]
            .terminals
            .iter()
            .map(|t| crate::terminal::designation(s.doc.get(*t).unwrap()))
            .collect();
        assert_eq!(names, ["1", "2", "3", "4", "5"], "numbered at the end");
        // Without two terminals at its ends it is refused.
        let lone = Cable {
            connections: Vec::new(),
            ..cable
        };
        let templates = conductors(&s.doc, part);
        assert!(connect_missing(&s.doc, &lone, &[], &templates, &options, &c).is_err());
    }

    #[test]
    fn a_shielded_core_inserts_its_shield_first() {
        // CAB-012 acceptance: templates cable definition, conductor 1, conductor SH (SH):
        // cable definition, connection 1, shield SH, connection SH.
        let wire = crate::function_definitions::library()
            .definitions
            .iter()
            .find(|d| d.report == ReportRole::Connection && !d.general && !d.deprecated)
            .unwrap()
            .key
            .clone();
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        let p = Object::new(parts::CLASS);
        let part = p.id;
        s.commit_system("p", vec![Change::Insert(p)]).unwrap();
        let one = template(&mut s, part, &wire, "1", Potential::Undefined);
        let sh = template(&mut s, part, &wire, "SH", Potential::SH);
        assert_eq!(
            insert_steps(&s.doc, part),
            [
                InsertStep::Definition,
                InsertStep::Connection(one),
                InsertStep::Shield("SH".into()),
                InsertStep::Connection(sh),
            ]
        );
        let tag = vec![(crate::identifier::Block::Device, "W1".to_string())];
        let data = point_data(s.doc.get(one).unwrap(), &tag);
        assert!(data.contains(&(cd::COLOR_KEY, Value::Text("1".into()))));
        assert!(
            data.iter()
                .any(|(k, _)| *k == crate::identifier::Block::Device.key())
        );
    }

    #[test]
    fn of_two_main_functions_the_one_with_the_part_is_main() {
        // CAB-004: a cable shown by two lines both flagged main resolves to the one that
        // carries the part (parts are entered at the main function only).
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        let project = Object::new(crate::props::class::PROJECT);
        let root = project.id;
        s.commit_system("p", vec![Change::Insert(project)]).unwrap();
        let c = crate::device_tag::Completion::default();
        let key = cable::definition_key(false).unwrap();
        let tag = vec![(crate::identifier::Block::Device, "W1".to_string())];
        let mut ids = Vec::new();
        for _ in 0..2 {
            let (id, mut ch) = crate::function::create(&s.doc, root, &key, &tag, &c).unwrap();
            if let Some(Change::Insert(o)) = ch.first_mut() {
                o.props
                    .insert_raw(crate::function::MAIN_KEY, 0, Value::Bool(true));
            }
            s.commit("line", ch).unwrap();
            ids.push(id);
        }
        let cable = |s: &Session| cable::cables(&s.doc, &c).remove(0);
        assert_eq!(
            cable(&s).main(&s.doc),
            Some(ids[0]),
            "the first without a part"
        );
        let ch = crate::part_reference::set_rows(
            &s.doc,
            ids[1],
            &[crate::part_reference::Row::new("NYY", "")],
        )
        .unwrap();
        s.commit("part", ch).unwrap();
        assert_eq!(cable(&s).main(&s.doc), Some(ids[1]));
    }
}
