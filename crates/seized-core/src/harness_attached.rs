//! Attached parts (T10.47; spec HWS-014, HWS-015, HWS-016, HWS-018, HPRJ-059): cavity
//! seals on pins with a wire, cavity plugs on pins without one, multiple seals on parts
//! whose library data allow them, wire terminals on wire ends or pins (non-graphical, or
//! graphical with a placed part of their own); all of their host's wire harness. Auto place
//! attached parts adds, removes or thins them out by the library's assignments, choosing
//! by the wires' totals: several wires on one pin lie side by side.

use crate::command::Change;
use crate::harness_cable as hc;
use crate::harness_cable_units as cu;
use crate::harness_doc as hd;
use crate::harness_groups as hg;
use crate::harness_library::{self as hl, ItemType};
use crate::harness_part_extras as px;
use crate::harness_paths::{self as hpa, End, EndField, EndSide};
use crate::harness_pins as pn;
use crate::harness_special as hs;
use crate::object::{Document, Object, ObjectId};
use crate::parts::{self, Part};
use crate::value::Value;
use seized_geom::model3d::Quat;

pub const CLASS: &str = "harness_attached";
pub const KIND_KEY: &str = "harness_attached.kind";
/// The host: a placed part and its pin, or a wire and its end.
pub const PLACEMENT_KEY: &str = "harness_attached.placement";
/// The pin a wire terminal was on before it moved to the wire's end (HPRT-012): the placement
/// and the pin.
pub const HOME_KEY: &str = "harness_attached.home";
pub const PIN_KEY: &str = "harness_attached.pin";
pub const WIRE_KEY: &str = "harness_attached.wire";
pub const SIDE_KEY: &str = "harness_attached.side";
pub const PART_KEY: &str = "harness_attached.part";
pub const VARIANT_KEY: &str = "harness_attached.variant";
/// A graphical one's placed part.
pub const SHOWN_KEY: &str = "harness_attached.shown";
/// On the terminal of a further wire on a pin: the terminal the wires share, which alone is
/// counted (HPRJ-059).
pub const SHARED_KEY: &str = "harness_attached.shared";

/// The kinds of attached part.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Seal,
    Plug,
    MultipleSeal,
    Terminal,
}

impl Kind {
    pub const ALL: [Kind; 4] = [Kind::Seal, Kind::Plug, Kind::MultipleSeal, Kind::Terminal];

    pub fn key(self) -> &'static str {
        match self {
            Kind::Seal => "seal",
            Kind::Plug => "plug",
            Kind::MultipleSeal => "multiple_seal",
            Kind::Terminal => "terminal",
        }
    }

    pub fn of(o: &Object) -> Option<Kind> {
        Kind::ALL.into_iter().find(|k| k.key() == o.text(KIND_KEY))
    }

    pub fn item_type(self) -> ItemType {
        match self {
            Kind::Seal => ItemType::CavitySeal,
            Kind::Plug => ItemType::CavityPlug,
            Kind::MultipleSeal => ItemType::MultipleSeal,
            Kind::Terminal => ItemType::WireTerminal,
        }
    }
}

pub fn side_text(side: EndSide) -> &'static str {
    match side {
        EndSide::A => "a",
        EndSide::B => "b",
    }
}

fn dec(o: &Object, k: &str) -> Option<f64> {
    o.get(k)
        .and_then(|v| v.as_quantity().map(|q| q.base).or_else(|| v.as_dec()))
}

/// The wire ends on pin `pin` of placement `placement`.
pub fn wires_on(
    doc: &Document,
    document: ObjectId,
    placement: ObjectId,
    pin: ObjectId,
) -> Vec<(ObjectId, EndSide)> {
    doc.children(document)
        .filter(|o| o.class == hd::PATH_CLASS && o.text(hd::PATH_KIND_KEY) == "wire")
        .flat_map(|w| {
            [EndSide::A, EndSide::B]
                .into_iter()
                .filter_map(move |s| match hpa::end(w, s) {
                    End::Pin {
                        placement: p,
                        pin: q,
                    } if p == placement && q == pin => Some((w.id, s)),
                    _ => None,
                })
        })
        .collect()
}

/// On a placed terminal, attached or free-standing: the number of the crimp applicator chosen
/// for it (HPRT-034); without one the first of its part's list.
pub const APPLICATOR_KEY: &str = "harness_terminal.applicator";

/// Whether `o` is a wire terminal in a document: on a pin or a wire end, or standing free.
pub fn is_terminal(o: &Object) -> bool {
    Kind::of(o) == Some(Kind::Terminal)
        || (o.class == hd::PLACEMENT_CLASS && hd::item_type(o) == Some(ItemType::WireTerminal))
}

/// The crimp applicators that suit placed terminal `t`, in its part's order of priority.
pub fn applicators<'d>(doc: &'d Document, t: &Object) -> Vec<&'d Object> {
    if !is_terminal(t) {
        return Vec::new();
    }
    let (n, v) = crate::harness_report_cells::part_of(t);
    crate::part_reference::stored(doc, &n, &v)
        .map(|p| crate::harness_cable::applicators(doc, p))
        .unwrap_or_default()
}

/// The crimp applicator placed terminal `t` is crimped with (HPRT-034).
pub fn applicator<'d>(doc: &'d Document, t: &Object) -> Option<&'d Object> {
    let all = applicators(doc, t);
    let chosen = t.text(APPLICATOR_KEY);
    all.iter()
        .find(|a| !chosen.is_empty() && a.text(crate::parts::NUMBER_KEY) == chosen)
        .or(all.first())
        .copied()
}

/// The change choosing crimp applicator `number` for placed terminal `t`, one of its list.
pub fn choose_applicator(doc: &Document, t: &Object, number: &str) -> Result<Change, String> {
    if !applicators(doc, t)
        .iter()
        .any(|a| a.text(crate::parts::NUMBER_KEY) == number)
    {
        return Err(format!("{number} is no crimp applicator of the terminal"));
    }
    Ok(Change::set(
        t.id,
        APPLICATOR_KEY,
        Value::Text(number.into()),
    ))
}

/// Place a wire terminal where pin `pin` of `placement` was pointed at (HWS-018): on the end
/// of the first wire there without one, on the pin itself while no wire is on it.
pub fn place_terminal_at(
    doc: &Document,
    document: ObjectId,
    placement: ObjectId,
    pin: ObjectId,
    number: &str,
    variant: &str,
) -> Result<(ObjectId, Change), String> {
    let ends = wires_on(doc, document, placement, pin);
    if ends.is_empty() {
        return place_terminal_on_pin(doc, document, placement, pin, number, variant);
    }
    let taken = |w: ObjectId, s: EndSide| {
        all(doc, document).iter().any(|a| {
            Kind::of(a) == Some(Kind::Terminal)
                && ObjectId::parse(a.text(WIRE_KEY)) == Some(w)
                && a.text(SIDE_KEY) == side_text(s)
        })
    };
    let (w, s) = ends
        .into_iter()
        .find(|(w, s)| !taken(*w, *s))
        .ok_or("Every wire there has its terminal")?;
    let (id, change) = place_terminal_on_end(doc, document, w, s, number, variant)?;
    let Change::Insert(mut o) = change else {
        return Ok((id, change));
    };
    // The same part again where the wires share one: it is the first one's.
    if let Some(first) = first_of(doc, document, placement, pin)
        && one_terminal(doc, document, placement, pin)
        && (first.text(PART_KEY), first.text(VARIANT_KEY)) == (number, variant)
    {
        o.props
            .insert_raw(SHARED_KEY, 0, Value::Text(first.id.0.to_string()));
    }
    Ok((id, Change::Insert(o)))
}

/// The terminals on the wire ends on pin `pin` of `placement`.
fn terminals_on(
    doc: &Document,
    document: ObjectId,
    placement: ObjectId,
    pin: ObjectId,
) -> Vec<&Object> {
    let ends = wires_on(doc, document, placement, pin);
    let there = |a: &&Object| {
        Kind::of(a) == Some(Kind::Terminal)
            && ends.iter().any(|(w, s)| {
                ObjectId::parse(a.text(WIRE_KEY)) == Some(*w) && a.text(SIDE_KEY) == side_text(*s)
            })
    };
    all(doc, document).into_iter().filter(there).collect()
}

/// The terminal on pin `pin` of `placement` the others there would share.
fn first_of(
    doc: &Document,
    document: ObjectId,
    placement: ObjectId,
    pin: ObjectId,
) -> Option<&Object> {
    let there = terminals_on(doc, document, placement, pin);
    there.into_iter().find(|a| a.text(SHARED_KEY).is_empty())
}

/// Whether the wires on pin `pin` of `placement` share a terminal.
pub fn one_terminal(
    doc: &Document,
    document: ObjectId,
    placement: ObjectId,
    pin: ObjectId,
) -> bool {
    let host = doc.get(placement);
    let part = host.and_then(|h| {
        crate::part_reference::stored(doc, h.text(hd::PART_KEY), h.text(hd::VARIANT_KEY))
    });
    match (host, part, doc.get(pin)) {
        (Some(h), Some(part), Some(pin)) => shares_terminal(doc, document, h, part, pin),
        _ => false,
    }
}

/// Use one wire terminal for multiple wires (HPRJ-073), `on` or off, for every pin of
/// `placement`: terminals of the same part on one pin become one, or each wire has its own.
pub fn share_terminals(
    doc: &Document,
    document: ObjectId,
    placement: ObjectId,
    on: bool,
) -> Result<Vec<Change>, String> {
    let host = doc.get(placement).ok_or("No such part")?;
    let part =
        crate::part_reference::stored(doc, host.text(hd::PART_KEY), host.text(hd::VARIANT_KEY))
            .ok_or("The part is not in the project")?;
    let mut out = vec![Change::set(placement, ONE_TERMINAL_KEY, Value::Bool(on))];
    for pin in pn::pins(doc, part.id) {
        let there = terminals_on(doc, document, placement, pin.id);
        let first = there.iter().find(|a| a.text(SHARED_KEY).is_empty());
        for a in &there {
            let key = |o: &Object| {
                (
                    o.text(PART_KEY).to_string(),
                    o.text(VARIANT_KEY).to_string(),
                )
            };
            let of = first.filter(|f| on && f.id != a.id && key(f) == key(a));
            let value = of.map(|f| Value::Text(f.id.0.to_string()));
            if value.is_some() != !a.text(SHARED_KEY).is_empty() {
                out.push(Change::SetProp {
                    id: a.id,
                    key: SHARED_KEY.into(),
                    slot: 0,
                    value,
                });
            }
        }
    }
    Ok(out)
}

/// The attached parts of document `document`.
pub fn all(doc: &Document, document: ObjectId) -> Vec<&Object> {
    doc.children(document)
        .filter(|o| o.class == CLASS)
        .collect()
}

/// The pins of a grouped pin `group` of `placement` the selection dialog offers for `kind`
/// (HWS-014, HWS-015): with a wire for a seal, without one for a plug.
pub fn usable_pins(
    doc: &Document,
    document: ObjectId,
    placement: ObjectId,
    group: ObjectId,
    kind: Kind,
) -> Vec<ObjectId> {
    doc.children(group)
        .filter(|p| p.class == pn::PIN_CLASS)
        .filter(|p| {
            let wired = !wires_on(doc, document, placement, p.id).is_empty();
            match kind {
                Kind::Seal => wired,
                Kind::Plug => !wired,
                _ => true,
            }
        })
        .map(|p| p.id)
        .collect()
}

fn new(
    document: ObjectId,
    kind: Kind,
    number: &str,
    variant: &str,
    harness: Option<Value>,
) -> Object {
    let mut o = Object::new(CLASS);
    o.parent = Some(document);
    for (k, v) in [
        (KIND_KEY, kind.key()),
        (PART_KEY, number),
        (VARIANT_KEY, variant),
    ] {
        o.props.insert_raw(k, 0, Value::Text(v.into()));
    }
    if let Some(h) = harness {
        o.props.insert_raw(hg::MEMBER_KEY, 0, h);
    }
    o
}

fn stored_of<'a>(
    doc: &'a Document,
    number: &str,
    variant: &str,
    kind: Kind,
) -> Result<&'a Object, String> {
    let p = crate::part_reference::stored(doc, number, variant)
        .ok_or_else(|| format!("{number} is not in the project"))?;
    if hl::item_type(p) != Some(kind.item_type()) {
        return Err(format!(
            "{number} is no {}",
            kind.item_type().label().to_lowercase()
        ));
    }
    Ok(p)
}

/// Place a cavity seal or plug (HWS-014, HWS-015) on pin `pin` of `placement`: a seal on a
/// pin with a wire, a plug on one without (a special component takes a plug without a pin).
pub fn place_on_pin(
    doc: &Document,
    document: ObjectId,
    kind: Kind,
    placement: ObjectId,
    pin: Option<ObjectId>,
    number: &str,
    variant: &str,
) -> Result<(ObjectId, Change), String> {
    stored_of(doc, number, variant, kind)?;
    let host = doc.get(placement).ok_or("No such part")?;
    match (kind, pin) {
        (Kind::Seal, Some(p)) if wires_on(doc, document, placement, p).is_empty() => {
            return Err("A seal goes on a pin with a wire".into());
        }
        (Kind::Plug, Some(p)) if !wires_on(doc, document, placement, p).is_empty() => {
            return Err("A plug goes on a pin without a wire".into());
        }
        (Kind::Plug, None) if !hd::item_type(host).is_some_and(ItemType::is_special_component) => {
            return Err("Choose the pin to plug".into());
        }
        (Kind::Seal | Kind::Terminal, None) => return Err("Choose the pin".into()),
        (Kind::MultipleSeal, _) => return Err("A multiple seal goes on the part".into()),
        _ => {}
    }
    let mut o = new(
        document,
        kind,
        number,
        variant,
        host.get(hg::MEMBER_KEY).cloned(),
    );
    o.props
        .insert_raw(PLACEMENT_KEY, 0, Value::Text(placement.0.to_string()));
    if let Some(p) = pin {
        o.props.insert_raw(PIN_KEY, 0, Value::Text(p.0.to_string()));
    }
    Ok((o.id, Change::Insert(o)))
}

/// Place a multiple seal (HWS-016) on placed part `placement`: only on one whose library
/// data carry the multiple seal property.
pub fn place_multiple_seal(
    doc: &Document,
    document: ObjectId,
    placement: ObjectId,
    number: &str,
    variant: &str,
) -> Result<(ObjectId, Change), String> {
    stored_of(doc, number, variant, Kind::MultipleSeal)?;
    let host = doc.get(placement).ok_or("No such part")?;
    let part =
        crate::part_reference::stored(doc, host.text(hd::PART_KEY), host.text(hd::VARIANT_KEY))
            .ok_or("The part is not in the project")?;
    if part.get(pn::MULTIPLE_SEAL_KEY).and_then(Value::as_bool) != Some(true) {
        return Err(format!(
            "{} takes no multiple seal",
            host.text(hd::NAME_KEY)
        ));
    }
    let mut o = new(
        document,
        Kind::MultipleSeal,
        number,
        variant,
        host.get(hg::MEMBER_KEY).cloned(),
    );
    o.props
        .insert_raw(PLACEMENT_KEY, 0, Value::Text(placement.0.to_string()));
    Ok((o.id, Change::Insert(o)))
}

/// Place a wire terminal (HWS-018) on end `side` of `wire`, non-graphical.
pub fn place_terminal_on_end(
    doc: &Document,
    document: ObjectId,
    wire: ObjectId,
    side: EndSide,
    number: &str,
    variant: &str,
) -> Result<(ObjectId, Change), String> {
    stored_of(doc, number, variant, Kind::Terminal)?;
    let w = doc.get(wire).ok_or("No such wire")?;
    let mut o = new(
        document,
        Kind::Terminal,
        number,
        variant,
        w.get(hg::MEMBER_KEY).cloned(),
    );
    o.props
        .insert_raw(WIRE_KEY, 0, Value::Text(wire.0.to_string()));
    o.props
        .insert_raw(SIDE_KEY, 0, Value::Text(side_text(side).into()));
    Ok((o.id, Change::Insert(o)))
}

/// Place a wire terminal on pin `pin` of `placement` (HWS-018: "wire terminal on pin").
pub fn place_terminal_on_pin(
    doc: &Document,
    document: ObjectId,
    placement: ObjectId,
    pin: ObjectId,
    number: &str,
    variant: &str,
) -> Result<(ObjectId, Change), String> {
    stored_of(doc, number, variant, Kind::Terminal)?;
    let host = doc.get(placement).ok_or("No such part")?;
    let mut o = new(
        document,
        Kind::Terminal,
        number,
        variant,
        host.get(hg::MEMBER_KEY).cloned(),
    );
    o.props
        .insert_raw(PLACEMENT_KEY, 0, Value::Text(placement.0.to_string()));
    o.props
        .insert_raw(PIN_KEY, 0, Value::Text(pin.0.to_string()));
    Ok((o.id, Change::Insert(o)))
}

/// Where attached part `o` is and how it lies: its pin's or its wire end's place, turned like
/// the part that pin is on.
pub fn place(doc: &Document, o: &Object) -> Option<([f64; 3], Quat)> {
    let at = position(doc, o)?;
    let host = match end_of(doc, o) {
        Some(hpa::End::Pin { placement, .. }) => Some(placement),
        Some(_) => None,
        None => ObjectId::parse(o.text(PLACEMENT_KEY)),
    };
    let turned = host
        .and_then(|h| doc.get(h))
        .map_or(Quat::IDENTITY, crate::harness_manipulate::orientation);
    Some((at, turned))
}

/// The wire end terminal `o` is on.
fn end_of(doc: &Document, o: &Object) -> Option<hpa::End> {
    let w = ObjectId::parse(o.text(WIRE_KEY)).and_then(|w| doc.get(w))?;
    let side = if o.text(SIDE_KEY) == "a" {
        EndSide::A
    } else {
        EndSide::B
    };
    Some(hpa::end(w, side))
}

fn position(doc: &Document, o: &Object) -> Option<[f64; 3]> {
    if let Some(e) = end_of(doc, o) {
        return hpa::end_position(doc, e);
    }
    let p = ObjectId::parse(o.text(PLACEMENT_KEY)).and_then(|p| doc.get(p))?;
    match ObjectId::parse(o.text(PIN_KEY)).and_then(|q| doc.get(q)) {
        Some(pin) => Some(hpa::pin_position(doc, p, pin)),
        None => Some(hd::position(p)),
    }
}

/// Switch visualisation (HWS-018): a non-graphical attached part gets a placed part of its
/// own (geometry) at its host, a graphical one loses it.
pub fn switch_visualisation(
    doc: &Document,
    document: ObjectId,
    id: ObjectId,
) -> Result<Vec<Change>, String> {
    let o = doc
        .get(id)
        .filter(|o| o.class == CLASS)
        .ok_or("No such attached part")?;
    if let Some(shown) = ObjectId::parse(o.text(SHOWN_KEY)) {
        return Ok(vec![
            Change::Remove(shown),
            Change::SetProp {
                id,
                key: SHOWN_KEY.into(),
                slot: 0,
                value: None,
            },
        ]);
    }
    let kind = Kind::of(o).ok_or("Unknown attached part")?;
    let (at, turned) = place(doc, o).ok_or("The attached part has no place")?;
    let (name, counter) =
        crate::harness_navigator::next_designation(doc, document, kind.item_type());
    let (p, c) = hd::new_placement(
        document,
        o.text(PART_KEY),
        o.text(VARIANT_KEY),
        kind.item_type(),
        &name,
        at,
    );
    let mut out = vec![c, Change::set(id, SHOWN_KEY, Value::Text(p.0.to_string()))];
    let turn = [turned.w, turned.x, turned.y, turned.z];
    for (k, v) in hd::TRANSFORM_KEYS[3..].iter().zip(turn) {
        out.push(Change::set(p, k, Value::Dec(v)));
    }
    if let Some(h) = o.get(hg::MEMBER_KEY) {
        out.push(Change::set(p, hg::MEMBER_KEY, h.clone()));
    }
    out.extend(counter);
    Ok(out)
}

/// The wire terminals on pin `pin` of `placement` move to end `side` of `wire`, newly
/// connected there (HPRT-012: a wire terminal on pin follows the wire).
pub fn follow_wire(
    doc: &Document,
    document: ObjectId,
    placement: ObjectId,
    pin: ObjectId,
    wire: ObjectId,
    side: EndSide,
) -> Vec<Change> {
    all(doc, document)
        .into_iter()
        .filter(|o| {
            Kind::of(o) == Some(Kind::Terminal)
                && ObjectId::parse(o.text(PLACEMENT_KEY)) == Some(placement)
                && ObjectId::parse(o.text(PIN_KEY)) == Some(pin)
        })
        .flat_map(|o| {
            [
                clear(o.id, PLACEMENT_KEY),
                clear(o.id, PIN_KEY),
                Change::set(o.id, HOME_KEY, Value::Text(home(placement, pin))),
                Change::set(o.id, WIRE_KEY, Value::Text(wire.0.to_string())),
                Change::set(o.id, SIDE_KEY, Value::Text(side_text(side).into())),
            ]
        })
        .collect()
}

/// The terminals that moved to end `side` of `wire` from the pin it leaves go back onto that
/// pin (HPRT-012).
pub fn leave_pin(
    doc: &Document,
    document: ObjectId,
    placement: ObjectId,
    pin: ObjectId,
    wire: ObjectId,
    side: EndSide,
) -> Vec<Change> {
    let home = home(placement, pin);
    all(doc, document)
        .into_iter()
        .filter(|o| {
            Kind::of(o) == Some(Kind::Terminal)
                && ObjectId::parse(o.text(WIRE_KEY)) == Some(wire)
                && o.text(SIDE_KEY) == side_text(side)
                && o.text(HOME_KEY) == home
        })
        .flat_map(|o| {
            [
                clear(o.id, WIRE_KEY),
                clear(o.id, SIDE_KEY),
                clear(o.id, HOME_KEY),
                Change::set(o.id, PLACEMENT_KEY, Value::Text(placement.0.to_string())),
                Change::set(o.id, PIN_KEY, Value::Text(pin.0.to_string())),
            ]
        })
        .collect()
}

/// How `HOME_KEY` names pin `pin` of `placement`.
pub fn home(placement: ObjectId, pin: ObjectId) -> String {
    format!("{} {}", placement.0, pin.0)
}

fn clear(id: ObjectId, key: &str) -> Change {
    Change::SetProp {
        id,
        key: key.into(),
        slot: 0,
        value: None,
    }
}

/// The wires on one pin taken together (HPRJ-059): side by side, their outside diameters
/// summed (a diameter derived from a cross-section to 0.01 mm, as listed) and the
/// cross-section of that total diameter.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Totals {
    pub diameter: f64,
    pub section: f64,
}

/// The totals of wire ends `ends` (HPRJ-059).
pub fn totals(doc: &Document, ends: &[(ObjectId, EndSide)]) -> Totals {
    let mut d = 0.0;
    for (w, side) in ends {
        let Some(o) = doc.get(*w) else { continue };
        let each = hpa::end_value(doc, o, *side, EndField::OutsideDiameter).or_else(|| {
            hpa::end_value(doc, o, *side, EndField::CrossSection)
                .map(|a| (pn::bare_diameter(a) * 100.0).round() / 100.0)
        });
        d += each.unwrap_or(0.0);
    }
    Totals {
        diameter: d,
        section: ((std::f64::consts::PI * (d / 2.0).powi(2)) * 1000.0).round() / 1000.0,
    }
}

/// What Auto place attached parts does (HPRJ-059).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Add,
    Remove,
    DeleteRedundant,
}

/// Auto place attached parts' choices (HPRJ-059).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Options {
    pub mode: Mode,
    pub terminals: bool,
    pub terminals_on_pins: bool,
    pub seals: bool,
    pub plugs: bool,
    /// Only parts the library flags required.
    pub required_only: bool,
    /// Replace attached parts placed by hand by the suitable library ones.
    pub replace: bool,
    /// One terminal for all the wires on a pin, whatever the pin says.
    pub one_terminal: bool,
    /// The wire terminals get geometry.
    pub graphical: bool,
    /// What is attached goes into its host's cable unit.
    pub cable_units: bool,
}

impl Options {
    fn wants(&self, k: Kind) -> bool {
        match k {
            Kind::Seal => self.seals,
            Kind::Plug => self.plugs,
            Kind::Terminal => self.terminals || self.terminals_on_pins,
            Kind::MultipleSeal => false,
        }
    }
}

/// A line of the result list (HPRJ-059): an error or what was done.
#[derive(Debug, Clone, PartialEq)]
pub struct Logged {
    pub error: bool,
    pub text: String,
}

/// The library parts assigned to `part` (in `library`) of `kind`, with their required flag.
pub(crate) fn assigned<'a>(
    library: &'a Document,
    part: &Object,
    kind: Kind,
) -> Vec<(&'a Object, bool)> {
    let Some(lp) = parts::find(library, Part(part).number(), Part(part).variant()) else {
        return Vec::new();
    };
    px::placed_accessories(library, lp.id)
        .into_iter()
        .filter_map(|l| {
            let p = parts::find(
                library,
                l.text(px::LINK_NUMBER_KEY),
                l.text(px::LINK_VARIANT_KEY),
            )?;
            (hl::item_type(p) == Some(kind.item_type())).then(|| {
                (
                    p,
                    l.get(px::LINK_MANDATORY_KEY).and_then(Value::as_bool) == Some(true),
                )
            })
        })
        .collect()
}

/// Whether library part `c` suits `kind` here (HPRJ-059): a terminal by the wires' total
/// cross-section (and diameter with insulation crimp), a seal by total diameter and cavity
/// size, a plug by cavity size.
pub(crate) fn suits(c: &Object, kind: Kind, t: Totals, cavity: Option<f64>) -> bool {
    let same_cavity = || match (dec(c, hs::CAVITY_SIZE_KEY), cavity) {
        (Some(a), Some(b)) => (a - b).abs() < 1e-6,
        (None, _) => true,
        (Some(_), None) => false,
    };
    match kind {
        Kind::Terminal => hc::suits(c, t.section, t.diameter),
        Kind::Seal => {
            let lo = dec(c, hs::DIAMETER_MIN_KEY).unwrap_or(0.0);
            let hi = dec(c, hs::DIAMETER_MAX_KEY).unwrap_or(f64::MAX);
            lo - 1e-9 <= t.diameter && t.diameter <= hi + 1e-9 && same_cavity()
        }
        Kind::Plug => same_cavity(),
        Kind::MultipleSeal => false,
    }
}

/// On a placed part: whether the wires on one of its pins share a terminal (HPRJ-073), set in
/// the connections editor.
pub const ONE_TERMINAL_KEY: &str = "harness_placement.one_terminal";

/// Whether the wires on pin `pin` of placement `host` share a terminal (HPRJ-059, HPRJ-073):
/// as `host` says, else as the pin or the part does, else as the document.
fn shares_terminal(
    doc: &Document,
    document: ObjectId,
    host: &Object,
    part: &Object,
    pin: &Object,
) -> bool {
    use crate::harness_doc_prefs as prefs;
    host.get(ONE_TERMINAL_KEY)
        .or_else(|| pn::setting(part, pin, pn::MULTIPLE_TERMINAL_KEY))
        .and_then(Value::as_bool)
        .unwrap_or_else(|| {
            doc.get(document)
                .is_some_and(|d| prefs::on(d, prefs::ONE_TERMINAL_KEY))
        })
}

/// Auto place attached parts (HPRJ-059) over document `document`, choosing from `library`:
/// the changes (the chosen parts are to be stored first: their numbers are returned too)
/// and the result list.
pub fn auto_place(
    doc: &Document,
    library: &Document,
    document: ObjectId,
    o: Options,
) -> (Vec<Change>, Vec<(String, String)>, Vec<Logged>) {
    let mut out = Vec::new();
    let mut wanted: Vec<(String, String)> = Vec::new();
    let mut log = Vec::new();
    let mut placed: Vec<ObjectId> = Vec::new();
    let existing = all(doc, document);
    match o.mode {
        Mode::Remove => {
            for a in existing
                .iter()
                .filter(|a| Kind::of(a).is_some_and(|k| o.wants(k)))
            {
                out.push(Change::Remove(a.id));
                if let Some(s) = ObjectId::parse(a.text(SHOWN_KEY)) {
                    out.push(Change::Remove(s));
                }
            }
            log.push(Logged {
                error: false,
                text: format!("{} attached parts removed", out.len()),
            });
            return (out, wanted, log);
        }
        Mode::DeleteRedundant => {
            let mut seen: Vec<String> = Vec::new();
            for a in &existing {
                let host = format!(
                    "{}|{}|{}|{}|{}",
                    a.text(KIND_KEY),
                    a.text(PLACEMENT_KEY),
                    a.text(PIN_KEY),
                    a.text(WIRE_KEY),
                    a.text(SIDE_KEY)
                );
                // A terminal on a pin that has a wire is redundant.
                let on_wired_pin = Kind::of(a) == Some(Kind::Terminal)
                    && match (
                        ObjectId::parse(a.text(PLACEMENT_KEY)),
                        ObjectId::parse(a.text(PIN_KEY)),
                    ) {
                        (Some(p), Some(q)) => !wires_on(doc, document, p, q).is_empty(),
                        _ => false,
                    };
                if seen.contains(&host) || on_wired_pin {
                    out.push(Change::Remove(a.id));
                } else {
                    seen.push(host);
                }
            }
            log.push(Logged {
                error: false,
                text: format!("{} redundant attached parts deleted", out.len()),
            });
            return (out, wanted, log);
        }
        Mode::Add => {}
    }
    let mut work = doc.clone();
    let mut want = |n: &str, v: &str| {
        let k = (n.to_string(), v.to_string());
        if !wanted.contains(&k) {
            wanted.push(k);
        }
    };
    for p in doc
        .children(document)
        .filter(|x| x.class == hd::PLACEMENT_CLASS)
    {
        let Some(part) =
            crate::part_reference::stored(doc, p.text(hd::PART_KEY), p.text(hd::VARIANT_KEY))
        else {
            continue;
        };
        for pin in pn::pins(doc, part.id) {
            let ends = wires_on(doc, document, p.id, pin.id);
            let t = totals(doc, &ends);
            let cavity = pn::setting(part, pin, hs::CAVITY_SIZE_KEY)
                .and_then(|v| v.as_quantity().map(|q| q.base).or_else(|| v.as_dec()));
            let mut kinds = Vec::new();
            if ends.is_empty() {
                if o.plugs {
                    kinds.push(Kind::Plug);
                }
                if o.terminals_on_pins {
                    kinds.push(Kind::Terminal);
                }
            } else {
                if o.seals {
                    kinds.push(Kind::Seal);
                }
                if o.terminals {
                    kinds.push(Kind::Terminal);
                }
            }
            for kind in kinds {
                let here = existing.iter().filter(|a| {
                    Kind::of(a) == Some(kind)
                        && (ObjectId::parse(a.text(PLACEMENT_KEY)) == Some(p.id)
                            && ObjectId::parse(a.text(PIN_KEY)) == Some(pin.id)
                            || ends.iter().any(|(w, s)| {
                                ObjectId::parse(a.text(WIRE_KEY)) == Some(*w)
                                    && a.text(SIDE_KEY) == side_text(*s)
                            }))
                });
                let present: Vec<ObjectId> = here.map(|a| a.id).collect();
                if !present.is_empty() && !o.replace {
                    continue;
                }
                let candidates = assigned(library, part, kind);
                let chosen = if kind == Kind::Terminal && ends.is_empty() {
                    // On a pin without a wire: the first terminal listed, dimensions aside.
                    candidates.iter().find(|(_, req)| !o.required_only || *req)
                } else {
                    candidates
                        .iter()
                        .filter(|(_, req)| !o.required_only || *req)
                        .find(|(c, _)| suits(c, kind, t, cavity))
                };
                let label = crate::harness_prefs::device_pin(
                    p.text(hd::NAME_KEY),
                    pin.text(pn::DESIGNATION_KEY),
                );
                let Some((c, _)) = chosen else {
                    if !candidates.is_empty() {
                        log.push(Logged {
                            error: true,
                            text: format!(
                                "{label}: no {} suits",
                                kind.item_type().label().to_lowercase()
                            ),
                        });
                    }
                    continue;
                };
                out.extend(present.iter().map(|id| Change::Remove(*id)));
                let (n, v) = (Part(c).number(), Part(c).variant());
                want(n, v);
                let mut made = |host: &dyn Fn(&mut Object)| {
                    let mut x = new(document, kind, n, v, p.get(hg::MEMBER_KEY).cloned());
                    host(&mut x);
                    let id = x.id;
                    work.insert(x.clone());
                    out.push(Change::Insert(x));
                    placed.push(id);
                    id
                };
                match (kind, ends.as_slice()) {
                    (Kind::Terminal, []) | (Kind::Seal | Kind::Plug, _) => {
                        let (pid, qid) = (p.id, pin.id);
                        made(&|x| {
                            x.props
                                .insert_raw(PLACEMENT_KEY, 0, Value::Text(pid.0.to_string()));
                            x.props
                                .insert_raw(PIN_KEY, 0, Value::Text(qid.0.to_string()));
                        });
                    }
                    (Kind::Terminal, ends) => {
                        // The same terminal on every wire end there, or one each.
                        let one = o.one_terminal || shares_terminal(doc, document, p, part, pin);
                        let mut first = None;
                        for (w, s) in ends {
                            let id = made(&|x| {
                                x.props
                                    .insert_raw(WIRE_KEY, 0, Value::Text(w.0.to_string()));
                                x.props
                                    .insert_raw(SIDE_KEY, 0, Value::Text(side_text(*s).into()));
                                if let Some(f) = first.filter(|_| one) {
                                    let f: ObjectId = f;
                                    x.props
                                        .insert_raw(SHARED_KEY, 0, Value::Text(f.0.to_string()));
                                }
                            });
                            first = first.or(Some(id));
                        }
                    }
                    _ => {}
                }
                log.push(Logged {
                    error: false,
                    text: format!("{label}: {n}"),
                });
            }
        }
    }
    let counted = |x: &Object| x.text(SHARED_KEY).is_empty();
    for id in placed {
        let Some(x) = work.get(id).cloned() else {
            continue;
        };
        if o.graphical && Kind::of(&x) == Some(Kind::Terminal) && counted(&x) {
            // The part itself is stored with the changes: only its place matters here.
            if let Ok(cs) = switch_visualisation(&work, document, id) {
                crate::command::apply_raw(&mut work, cs.clone());
                out.extend(cs);
            }
        }
        if o.cable_units {
            let host = ObjectId::parse(x.text(WIRE_KEY)).or(ObjectId::parse(x.text(PLACEMENT_KEY)));
            let unit = host.and_then(|h| cu::unit_of(&work, document, h));
            if let Some(c) = unit.and_then(|u| cu::add(&work, document, u, &[id]).ok()) {
                crate::command::apply_raw(&mut work, vec![c.clone()]);
                out.push(c);
            }
        }
    }
    (out, wanted, log)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::command::apply_raw;
    use crate::harness_paths::{Draft, PathKind};
    use seized_geom::harness_path::Interpolation;

    fn obj(doc: &mut Document, parent: ObjectId, class: &str, props: &[(&str, Value)]) -> ObjectId {
        let mut o = Object::new(class);
        o.parent = Some(parent);
        for (k, v) in props {
            o.props.insert_raw(k, 0, v.clone());
        }
        let id = o.id;
        doc.insert(o);
        id
    }

    fn part(
        doc: &mut Document,
        root: ObjectId,
        n: &str,
        t: ItemType,
        props: &[(&str, Value)],
    ) -> ObjectId {
        let mut all = vec![
            (parts::NUMBER_KEY, Value::Text(n.into())),
            (hl::TYPE_KEY, Value::Text(t.key().into())),
        ];
        all.extend(props.iter().cloned());
        obj(doc, root, parts::CLASS, &all)
    }

    pub(crate) struct Fx {
        pub doc: Document,
        pub lib: Document,
        pub document: ObjectId,
        pub x1: ObjectId,
        pub x2: ObjectId,
        /// X1's grouped pin and its pins 1 to 3.
        pub group: ObjectId,
        pub pins: Vec<ObjectId>,
    }

    /// A library with connector C (a grouped pin of pins 1 to 3, cavity 2.5) assigned
    /// terminals T-S (to 1.5 mm²) and T-L (2 to 4 mm², 1.5 to 2.5 mm with insulation crimp),
    /// seal S (1 to 3 mm, cavity 2.5) and plug P (cavity 2.5); terminal TP and multiple
    /// seal MS; wire parts W1 (1 mm²) and W05 (0.5 mm²). The project holds them all, X1 and
    /// X2 placed.
    pub(crate) fn fixture() -> Fx {
        let mut lib = Document::new();
        let db = parts::new_database("Lib");
        let root = db.id;
        lib.insert(db);
        let dec = |v: f64| Value::Dec(v);
        let c = part(
            &mut lib,
            root,
            "C",
            ItemType::Connector,
            &[(hs::CAVITY_SIZE_KEY, dec(2.5))],
        );
        let g = obj(
            &mut lib,
            c,
            pn::PIN_CLASS,
            &[(pn::PIN_KIND_KEY, Value::Text("grouped".into()))],
        );
        for d in ["1", "2", "3"] {
            obj(
                &mut lib,
                g,
                pn::PIN_CLASS,
                &[(pn::DESIGNATION_KEY, Value::Text(d.into()))],
            );
        }
        part(
            &mut lib,
            root,
            "T-S",
            ItemType::WireTerminal,
            &[
                (hc::SECTION_MIN_KEY, dec(0.1)),
                (hc::SECTION_MAX_KEY, dec(1.5)),
                (hc::INSULATION_CRIMP_KEY, Value::Bool(false)),
            ],
        );
        part(
            &mut lib,
            root,
            "T-L",
            ItemType::WireTerminal,
            &[
                (hc::SECTION_MIN_KEY, dec(2.0)),
                (hc::SECTION_MAX_KEY, dec(4.0)),
                ("part.outside_diameter_min", dec(1.5)),
                ("part.outside_diameter_max", dec(2.5)),
            ],
        );
        part(
            &mut lib,
            root,
            "S",
            ItemType::CavitySeal,
            &[
                (hs::DIAMETER_MIN_KEY, dec(1.0)),
                (hs::DIAMETER_MAX_KEY, dec(3.0)),
                (hs::CAVITY_SIZE_KEY, dec(2.5)),
            ],
        );
        part(
            &mut lib,
            root,
            "P",
            ItemType::CavityPlug,
            &[(hs::CAVITY_SIZE_KEY, dec(2.5))],
        );
        part(&mut lib, root, "MS", ItemType::MultipleSeal, &[]);
        part(
            &mut lib,
            root,
            "W1",
            ItemType::Wire,
            &[(pn::CROSS_SECTION_KEY, dec(1.0))],
        );
        part(
            &mut lib,
            root,
            "W05",
            ItemType::Wire,
            &[(pn::CROSS_SECTION_KEY, dec(0.5))],
        );
        for n in ["T-S", "T-L", "S", "P"] {
            let (_, ch) = px::add_accessory(&lib, c, n, "", "1").unwrap();
            apply_raw(&mut lib, vec![ch]);
        }
        let mut doc = Document::new();
        doc.insert(Object::new(crate::props::class::PROJECT));
        let d = Object::new(crate::harness_project::DOCUMENT_CLASS);
        let document = d.id;
        doc.insert(d);
        let all: Vec<(String, String)> = ["C", "T-S", "T-L", "S", "P", "MS", "W1", "W05"]
            .iter()
            .map(|n| (n.to_string(), String::new()))
            .collect();
        let cs = crate::part_reference::store_parts(&doc, &lib, &all).unwrap();
        apply_raw(&mut doc, cs);
        let (x1, c1) = hd::new_placement(document, "C", "", ItemType::Connector, "X1", [0.0; 3]);
        let (x2, c2) = hd::new_placement(
            document,
            "C",
            "",
            ItemType::Connector,
            "X2",
            [100.0, 0.0, 0.0],
        );
        apply_raw(&mut doc, vec![c1, c2]);
        let stored = crate::part_reference::stored(&doc, "C", "").unwrap().id;
        let group = pn::top_pins(&doc, stored)[0].id;
        let pins = pn::pins(&doc, stored).iter().map(|p| p.id).collect();
        Fx {
            doc,
            lib,
            document,
            x1,
            x2,
            group,
            pins,
        }
    }

    pub(crate) fn wire(f: &mut Fx, number: &str, pin: usize) -> ObjectId {
        let mut d = Draft::new(PathKind::Wire, Interpolation::Spline);
        d.start = Some(End::Pin {
            placement: f.x1,
            pin: f.pins[pin],
        });
        let end = End::Pin {
            placement: f.x2,
            pin: f.pins[pin],
        };
        let (w, cs) = hpa::finish(&f.doc, f.document, &d, end, Some((number, ""))).unwrap();
        apply_raw(&mut f.doc, cs);
        w
    }

    const ADD: Options = Options {
        mode: Mode::Add,
        terminals: true,
        terminals_on_pins: false,
        seals: false,
        plugs: false,
        required_only: false,
        replace: false,
        one_terminal: true,
        graphical: false,
        cable_units: false,
    };

    #[test]
    fn two_wires_on_one_pin_take_the_terminal_covering_their_totals() {
        let mut f = fixture();
        wire(&mut f, "W1", 0);
        wire(&mut f, "W05", 0);
        let ends = wires_on(&f.doc, f.document, f.x1, f.pins[0]);
        // HPRJ-059 AC: 1.13 + 0.80 = 1.93 mm side by side, 2.926 mm².
        let t = totals(&f.doc, &ends);
        assert!(
            (t.diameter - 1.93).abs() < 1e-9 && (t.section - 2.926).abs() < 1e-9,
            "{t:?}"
        );
        let (cs, wanted, log) = auto_place(&f.doc, &f.lib, f.document, ADD);
        assert_eq!(wanted, vec![("T-L".to_string(), String::new())], "{log:?}");
        apply_raw(&mut f.doc, cs);
        // The same terminal on both wires on X1:1 and on X2:1, each counted once.
        let terms = all(&f.doc, f.document);
        assert_eq!(terms.len(), 4);
        assert!(terms.iter().all(|a| a.text(PART_KEY) == "T-L"));
        let counted = crate::harness_report_types::bill(&f.doc, &terms);
        assert_eq!(counted.len(), 2);
        // Adding again places nothing new; Delete redundant keeps one per end; Remove all.
        assert!(auto_place(&f.doc, &f.lib, f.document, ADD).0.is_empty());
        let (cs, _, _) = auto_place(
            &f.doc,
            &f.lib,
            f.document,
            Options {
                mode: Mode::Remove,
                ..ADD
            },
        );
        apply_raw(&mut f.doc, cs);
        assert!(all(&f.doc, f.document).is_empty());
    }

    #[test]
    fn wires_on_a_pin_share_a_terminal_when_the_editor_says_so() {
        let mut f = fixture();
        wire(&mut f, "W1", 1);
        wire(&mut f, "W2", 1);
        let place = |f: &mut Fx| {
            let made = place_terminal_at(&f.doc, f.document, f.x1, f.pins[1], "T-S", "");
            let (id, c) = made.unwrap();
            apply_raw(&mut f.doc, vec![c]);
            id
        };
        let shared = |f: &Fx, id| f.doc.get(id).unwrap().text(SHARED_KEY).to_string();
        let (a, b) = (place(&mut f), place(&mut f));
        assert_eq!((shared(&f, a), shared(&f, b)), Default::default());
        // HPRJ-073: one for both, and each its own again.
        for on in [true, false] {
            let cs = share_terminals(&f.doc, f.document, f.x1, on).unwrap();
            apply_raw(&mut f.doc, cs);
            assert_eq!(one_terminal(&f.doc, f.document, f.x1, f.pins[1]), on);
            assert_eq!([a, b].map(|id| shared(&f, id).is_empty()), [true, !on]);
        }
        // Placed by hand they are shared too.
        let cs = share_terminals(&f.doc, f.document, f.x1, true).unwrap();
        apply_raw(&mut f.doc, cs);
        apply_raw(&mut f.doc, vec![Change::Remove(b)]);
        let c = place(&mut f);
        assert_eq!(shared(&f, c), a.0.to_string());
    }

    #[test]
    fn seals_on_wired_pins_plugs_on_empty_ones_and_multiple_seals_only_where_allowed() {
        let mut f = fixture();
        wire(&mut f, "W1", 1);
        // HWS-014, HWS-015 ACs: the dialog offers wired pins for a seal, the others for a plug.
        assert_eq!(
            usable_pins(&f.doc, f.document, f.x1, f.group, Kind::Seal),
            vec![f.pins[1]]
        );
        assert_eq!(
            usable_pins(&f.doc, f.document, f.x1, f.group, Kind::Plug),
            vec![f.pins[0], f.pins[2]]
        );
        assert!(
            place_on_pin(
                &f.doc,
                f.document,
                Kind::Seal,
                f.x1,
                Some(f.pins[0]),
                "S",
                ""
            )
            .is_err()
        );
        assert!(
            place_on_pin(
                &f.doc,
                f.document,
                Kind::Plug,
                f.x1,
                Some(f.pins[1]),
                "P",
                ""
            )
            .is_err()
        );
        let (_, c) = place_on_pin(
            &f.doc,
            f.document,
            Kind::Seal,
            f.x1,
            Some(f.pins[1]),
            "S",
            "",
        )
        .unwrap();
        apply_raw(&mut f.doc, vec![c]);
        // Auto place seals and plugs fills the rest of X1 and all of X2.
        let opts = Options {
            seals: true,
            plugs: true,
            terminals: false,
            ..ADD
        };
        let (cs, _, _) = auto_place(&f.doc, &f.lib, f.document, opts);
        apply_raw(&mut f.doc, cs);
        let count = |k: Kind| {
            all(&f.doc, f.document)
                .iter()
                .filter(|a| Kind::of(a) == Some(k))
                .count()
        };
        assert_eq!((count(Kind::Seal), count(Kind::Plug)), (2, 4));
        // HWS-016 AC: refused without the property, placed with it.
        assert!(place_multiple_seal(&f.doc, f.document, f.x1, "MS", "").is_err());
        let c = crate::part_reference::stored(&f.doc, "C", "").unwrap().id;
        apply_raw(
            &mut f.doc,
            vec![Change::set(c, pn::MULTIPLE_SEAL_KEY, Value::Bool(true))],
        );
        assert!(place_multiple_seal(&f.doc, f.document, f.x1, "MS", "").is_ok());
    }

    #[test]
    fn a_terminal_switched_to_graphical_and_one_on_a_pin_following_its_new_wire() {
        let mut f = fixture();
        let w = wire(&mut f, "W1", 0);
        let (t, c) = place_terminal_on_end(&f.doc, f.document, w, EndSide::A, "T-S", "").unwrap();
        apply_raw(&mut f.doc, vec![c]);
        // HWS-018 AC: switched to graphical it has geometry, and back.
        let cs = switch_visualisation(&f.doc, f.document, t).unwrap();
        apply_raw(&mut f.doc, cs);
        let shown = ObjectId::parse(f.doc.get(t).unwrap().text(SHOWN_KEY)).unwrap();
        assert_eq!(f.doc.get(shown).unwrap().class, hd::PLACEMENT_CLASS);
        let cs = switch_visualisation(&f.doc, f.document, t).unwrap();
        apply_raw(&mut f.doc, cs);
        assert!(f.doc.get(shown).is_none());
        // A terminal on X1's empty pin 3 moves to a wire end connected there.
        let (tp, c) =
            place_terminal_on_pin(&f.doc, f.document, f.x1, f.pins[2], "T-S", "").unwrap();
        apply_raw(&mut f.doc, vec![c]);
        let mut d = Draft::new(PathKind::Wire, Interpolation::Spline);
        d.start = Some(End::Pin {
            placement: f.x1,
            pin: f.group,
        });
        let (w2, cs) = hpa::finish(
            &f.doc,
            f.document,
            &d,
            End::Pin {
                placement: f.x2,
                pin: f.pins[2],
            },
            None,
        )
        .unwrap();
        apply_raw(&mut f.doc, cs);
        let cs = crate::harness_connections::connect(&f.doc, w2, EndSide::A, f.pins[2]).unwrap();
        apply_raw(&mut f.doc, cs);
        let o = f.doc.get(tp).unwrap();
        assert_eq!(ObjectId::parse(o.text(WIRE_KEY)), Some(w2));
        assert!(o.text(PIN_KEY).is_empty());
        // HPRT-012: the wire goes to another pin; the terminal is back on its own.
        let on = |pin| End::Pin {
            placement: f.x1,
            pin,
        };
        let (from, to) = (on(f.pins[2]), on(f.pins[1]));
        let cs = crate::harness_connections::reconnect(&f.doc, w2, from, to).unwrap();
        apply_raw(&mut f.doc, cs);
        let o = f.doc.get(tp).unwrap();
        assert_eq!(ObjectId::parse(o.text(PIN_KEY)), Some(f.pins[2]));
        assert!(o.text(WIRE_KEY).is_empty() && o.text(HOME_KEY).is_empty());
        // And with the wire again when it comes back.
        let cs = crate::harness_connections::reconnect(&f.doc, w2, to, from).unwrap();
        apply_raw(&mut f.doc, cs);
        let o = f.doc.get(tp).unwrap();
        assert_eq!(ObjectId::parse(o.text(WIRE_KEY)), Some(w2));
        // Deleting X1 takes the attached parts on it.
        let (_, c) = place_on_pin(
            &f.doc,
            f.document,
            Kind::Plug,
            f.x1,
            Some(f.pins[1]),
            "P",
            "",
        )
        .unwrap();
        apply_raw(&mut f.doc, vec![c]);
        let cs = crate::harness_delete::delete(&f.doc, f.document, &[f.x1]);
        apply_raw(&mut f.doc, cs);
        assert!(
            all(&f.doc, f.document)
                .iter()
                .all(|a| Kind::of(a) != Some(Kind::Plug))
        );
    }
}
