//! Choosing termination parts by their technical data and checking a connection's wire
//! against its connection points (spec RTE-004, ADR-0241): sleeves by cross-section or AWG
//! and sleeve length, cable lugs by their cross-section range, crimp contacts by contact
//! type, contact version and plug diameter; the conductor class against the point's
//! permissible conductor types; the wires at a point against its maximum.

use std::collections::BTreeMap;

use crate::check::{Issue, numbers};
use crate::connection::{self, End as ConnectionEnd};
use crate::object::{Document, Object, ObjectId};
use crate::part_data as pd;
use crate::part_reference as pr;
use crate::parts::Part;
use crate::value::Value;
use crate::wiring3d::{self as w3, End, Termination};

/// The pattern point's values besides those of [`crate::wiring3d`] (PRPA-026).
pub const POINT_CONDUCTOR_TYPES_KEY: &str = "cpp_point.permissible_conductor_types";
pub const POINT_MAX_CONNECTIONS_KEY: &str = "cpp_point.max_number_of_connections";
pub const POINT_MIN_AWG_KEY: &str = "cpp_point.min_awg";
pub const POINT_MAX_AWG_KEY: &str = "cpp_point.max_awg";
pub const POINT_STRIPPING_KEY: &str = "cpp_point.stripping_length";
/// The part's values (PRPA-013).
pub const CONDUCTOR_CLASS_KEY: &str = "part.conductor_class";
pub const PART_MIN_KEY: &str = "part.conductor_cross_section_min";
pub const PART_MAX_KEY: &str = "part.conductor_cross_section_max";
pub const SLEEVE_LENGTH_KEY: &str = "part.conductor_end_sleeve_sleeve_length";
pub const SLEEVE_TOTAL_KEY: &str = "part.conductor_end_sleeve_total_length";
pub const CONTACT_TYPE_KEY: &str = "part.crimp_contact_contact_type";
pub const CONTACT_VERSION_KEY: &str = "part.crimp_contact_contact_version";
pub const CONTACT_DIAMETER_KEY: &str = "part.crimp_contact_diameter_plug";
const CROSS_SECTION_KEY: &str = crate::harness_pins::CROSS_SECTION_KEY;
const AWG_KEY: &str = crate::harness_pins::AWG_KEY;

/// A number property in its base unit (mm, mm²), above zero.
pub(crate) fn positive(o: &Object, key: &str) -> Option<f64> {
    w3::number(o, key).filter(|x| *x > 0.0)
}

/// An AWG gauge text's area, mm².
fn awg_area(text: &str) -> Option<f64> {
    crate::harness_pins::parse_awg(text).map(|n| crate::harness_pins::awg(n).1)
}

/// What kind of termination part a part is, by the technical data it has.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Kind {
    Sleeve {
        length: Option<f64>,
        total: Option<f64>,
    },
    Contact {
        kind: i64,
        version: i64,
        diameter: Option<f64>,
    },
    Lug,
}

/// A part that can terminate a wire (RTE-004).
#[derive(Debug, Clone, PartialEq)]
pub struct TerminationPart {
    pub number: String,
    pub variant: String,
    kind: Kind,
    /// The cross-section it takes, mm²: one, or a range.
    exact: Option<f64>,
    min: Option<f64>,
    max: Option<f64>,
}

impl TerminationPart {
    /// Part `o` as a termination part; none when its data makes it no sleeve, contact or
    /// cable lug.
    fn of(o: &Object) -> Option<TerminationPart> {
        let int = |k: &str| o.get(k).and_then(Value::as_int).unwrap_or(0);
        let length = positive(o, SLEEVE_LENGTH_KEY);
        let total = positive(o, SLEEVE_TOTAL_KEY);
        let diameter = positive(o, CONTACT_DIAMETER_KEY);
        let (min, max) = (positive(o, PART_MIN_KEY), positive(o, PART_MAX_KEY));
        let kind = if length.is_some() || total.is_some() {
            Kind::Sleeve { length, total }
        } else if diameter.is_some()
            || int(CONTACT_TYPE_KEY) != 0
            || o.text(crate::parts::SUBGROUP_KEY) == "crimp_contact"
        {
            Kind::Contact {
                kind: int(CONTACT_TYPE_KEY),
                version: int(CONTACT_VERSION_KEY),
                diameter,
            }
        } else if (min.is_some() || max.is_some())
            && matches!(
                o.text(crate::parts::SUBGROUP_KEY),
                "" | "undefined" | "general" | "part_source" | "part_target"
            )
            && matches!(
                o.text(crate::parts::GROUP_KEY),
                "" | "undefined" | "general" | "connections" | "cables"
            )
        {
            Kind::Lug
        } else {
            return None;
        };
        let p = Part(o);
        if p.number().is_empty() {
            return None;
        }
        Some(TerminationPart {
            number: p.number().to_string(),
            variant: p.variant().to_string(),
            kind,
            exact: positive(o, CROSS_SECTION_KEY).or_else(|| awg_area(o.text(AWG_KEY))),
            min,
            max,
        })
    }

    /// Whether it takes a wire of `cs` mm². Nominal sizes are compared within 3 %: an AWG
    /// gauge's area is a rounded number.
    fn takes(&self, cs: f64) -> bool {
        if self.min.is_some() || self.max.is_some() {
            return self.min.is_none_or(|m| cs + 1e-6 >= m)
                && self.max.is_none_or(|m| cs <= m + 1e-6);
        }
        self.exact.is_some_and(|e| (e - cs).abs() <= 0.03 * e)
    }
}

/// The termination parts of `docs` (the project's own parts, then the parts database), each
/// number and variant once, the first document's winning.
pub fn termination_parts<'a>(docs: impl IntoIterator<Item = &'a Document>) -> Vec<TerminationPart> {
    let mut out: BTreeMap<(String, String), TerminationPart> = BTreeMap::new();
    for doc in docs {
        for o in doc.of_class(crate::parts::CLASS) {
            if let Some(p) = TerminationPart::of(o) {
                out.entry((p.number.clone(), p.variant.clone()))
                    .or_insert(p);
            }
        }
    }
    out.into_values().collect()
}

/// The contact data a crimp contact must agree with: of the device's own part.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Contact {
    pub kind: i64,
    pub version: i64,
    pub diameter: Option<f64>,
}

impl Contact {
    /// What device function `f`'s part says of its contacts.
    pub fn of_device(doc: &Document, f: ObjectId) -> Contact {
        pr::references(doc, f)
            .first()
            .and_then(|r| pr::stored(doc, r.text(pr::NUMBER_KEY), r.text(pr::VARIANT_KEY)))
            .map(|p| {
                let int = |k: &str| p.get(k).and_then(Value::as_int).unwrap_or(0);
                Contact {
                    kind: int(CONTACT_TYPE_KEY),
                    version: int(CONTACT_VERSION_KEY),
                    diameter: positive(p, CONTACT_DIAMETER_KEY),
                }
            })
            .unwrap_or_default()
    }
}

/// The part among `parts` terminating a wire of `cs` mm² with termination `t` at pattern
/// point `p` (RTE-004): for a crimp a contact where the device's part names contact data,
/// else a sleeve; for a cable lug a lug. Of several sleeves the one nearest the point's
/// stripping length without exceeding it wins, then the shortest; of several lugs the one
/// with the narrowest range.
pub fn choose<'a>(
    parts: &'a [TerminationPart],
    t: Termination,
    p: &Object,
    cs: f64,
    contact: Contact,
) -> Option<&'a TerminationPart> {
    let fitting = parts.iter().filter(|x| x.takes(cs));
    let least = |rated: Vec<(f64, f64, &'a TerminationPart)>| {
        rated
            .into_iter()
            .min_by(|a, b| {
                a.0.total_cmp(&b.0)
                    .then(a.1.total_cmp(&b.1))
                    .then_with(|| a.2.number.cmp(&b.2.number))
            })
            .map(|(_, _, x)| x)
    };
    match t {
        Termination::CableLug => least(
            fitting
                .filter(|x| x.kind == Kind::Lug)
                .map(|x| {
                    let width = x.max.unwrap_or(f64::MAX) - x.min.unwrap_or(0.0);
                    (width, 0.0, x)
                })
                .collect(),
        ),
        Termination::Crimp if contact != Contact::default() => {
            let agrees = |asked: i64, has: i64| asked == 0 || asked == has;
            least(
                fitting
                    .filter_map(|x| match x.kind {
                        Kind::Contact {
                            kind,
                            version,
                            diameter,
                        } if agrees(contact.kind, kind)
                            && agrees(contact.version, version)
                            && contact.diameter.is_none_or(|d| {
                                diameter.is_some_and(|own| (own - d).abs() < 1e-6)
                            }) =>
                        {
                            Some((0.0, 0.0, x))
                        }
                        _ => None,
                    })
                    .collect(),
            )
        }
        Termination::Crimp => {
            let stripping = positive(p, POINT_STRIPPING_KEY);
            least(
                fitting
                    .filter_map(|x| match x.kind {
                        Kind::Sleeve { length, total } => {
                            let off = match (stripping, length) {
                                (Some(s), Some(l)) if l <= s + 1e-6 => s - l,
                                // Longer than the stripped wire: only when nothing else fits.
                                (Some(s), Some(l)) => 1e6 + l - s,
                                (Some(_), None) => 1e6,
                                (None, l) => l.unwrap_or(0.0),
                            };
                            Some((off, total.unwrap_or(0.0), x))
                        }
                        _ => None,
                    })
                    .collect(),
            )
        }
        _ => None,
    }
}

/// The conductor classes pattern point `p` permits (IEC 60228: 1 solid, 2 stranded, 5
/// flexible, 6 extra flexible): its number's digits, so that 125 permits 1, 2 and 5. Empty
/// permits all.
pub fn permitted_classes(p: &Object) -> Vec<i64> {
    let text = match p.get(POINT_CONDUCTOR_TYPES_KEY) {
        Some(Value::Int(n)) if *n > 0 => n.to_string(),
        Some(Value::Text(t)) => t.clone(),
        _ => return Vec::new(),
    };
    text.chars()
        .filter_map(|c| c.to_digit(10))
        .filter(|d| *d > 0)
        .map(i64::from)
        .collect()
}

/// How many wires end at each connection point.
#[derive(Debug, Clone, Default)]
pub struct WiresAtPoints(BTreeMap<ConnectionEnd, usize>);

impl WiresAtPoints {
    /// Of the connections 3D routing takes.
    pub fn of(doc: &Document) -> WiresAtPoints {
        let mut out = BTreeMap::new();
        for k in connection::connections(doc).filter(crate::route3d::routable) {
            for e in [k.source(), k.target()].into_iter().flatten() {
                *out.entry(e).or_default() += 1;
            }
        }
        WiresAtPoints(out)
    }

    pub(crate) fn at(&self, e: ConnectionEnd) -> usize {
        self.0.get(&e).copied().unwrap_or(0)
    }
}

/// Something wrong between a connection's wire and one of its connection points.
#[derive(Debug, Clone, PartialEq)]
pub struct Fault {
    pub number: u32,
    pub args: Vec<String>,
}

impl Fault {
    fn new<const N: usize>(number: u32, args: [String; N]) -> Fault {
        Fault {
            number,
            args: args.into(),
        }
    }

    /// The message in English, as a check run lists it.
    pub fn text(&self) -> String {
        crate::check::rule(self.number)
            .map_or_else(String::new, |r| crate::check::render(r.text(), &self.args))
    }

    /// No routing track joins the ends of connection `k` (RTE-006), or none does through the
    /// mechanical feedthroughs it passes (CON-014).
    pub fn no_track(doc: &Document, k: &Object, c: &crate::device_tag::Completion) -> Fault {
        let through = crate::route_control3d::passed_devices(doc, k, c);
        if through.is_empty() {
            Fault::new(numbers::NO_ROUTING_TRACK, [])
        } else {
            Fault::new(numbers::NO_TRACK_THROUGH, [through.join(", ")])
        }
    }

    /// No termination part for a wire of `cs` mm² was found at point `p`.
    pub fn no_part(end: End, p: &Object, cs: Option<f64>) -> Fault {
        Fault::new(
            numbers::TERMINATION_PART,
            [
                cs.map_or_else(|| "?".into(), |c| c.to_string()),
                end.label().into(),
                p.text(pd::POINT_DESIGNATION_KEY).into(),
            ],
        )
    }
}

/// The faults of connection `k`'s wire at its end `end`, whose pattern point is `p`, with
/// `wires` wires on it (RTE-004's validation): the cross-section range, the conductor class
/// and the number of wires.
pub fn faults(doc: &Document, k: &Object, end: End, p: &Object, wires: usize) -> Vec<Fault> {
    let mut out = Vec::new();
    let point = || p.text(pd::POINT_DESIGNATION_KEY).to_string();
    if let Some(cs) = w3::cross_section(k) {
        // A gauge is the thinner the higher its number: both ends of the range are sorted.
        let awg = |key| awg_area(p.text(key));
        let gauges = (awg(POINT_MIN_AWG_KEY), awg(POINT_MAX_AWG_KEY));
        let gauges = match gauges {
            (Some(a), Some(b)) => (Some(a.min(b)), Some(a.max(b))),
            other => other,
        };
        let min = positive(p, w3::POINT_MIN_KEY).or(gauges.0);
        let max = positive(p, w3::POINT_MAX_KEY).or(gauges.1);
        if min.is_some_and(|m| cs < m * 0.999) || max.is_some_and(|m| cs > m * 1.001) {
            let shown = |x: Option<f64>| {
                x.map_or_else(|| "-".into(), |m| ((m * 100.0).round() / 100.0).to_string())
            };
            out.push(Fault::new(
                numbers::TERMINATION_CROSS_SECTION,
                [
                    ((cs * 100.0).round() / 100.0).to_string(),
                    end.label().into(),
                    point(),
                    shown(min),
                    shown(max),
                ],
            ));
        }
    }
    let permitted = permitted_classes(p);
    let class = w3::wire_part(doc, k)
        .and_then(|part| part.get(CONDUCTOR_CLASS_KEY)?.as_int())
        .filter(|c| *c > 0);
    if let Some(class) = class
        && !permitted.is_empty()
        && !permitted.contains(&class)
    {
        out.push(Fault::new(
            numbers::TERMINATION_CONDUCTOR_CLASS,
            [
                class.to_string(),
                end.label().into(),
                point(),
                permitted
                    .iter()
                    .map(i64::to_string)
                    .collect::<Vec<_>>()
                    .join(", "),
            ],
        ));
    }
    if let Some(max) = positive(p, POINT_MAX_CONNECTIONS_KEY)
        && wires as f64 > max
    {
        out.push(Fault::new(
            numbers::TERMINATION_WIRES,
            [
                wires.to_string(),
                end.label().into(),
                point(),
                max.to_string(),
            ],
        ));
    }
    out
}

/// Each routed connection's faults at both ends, a termination without its part included.
fn connection_faults(ctx: &crate::check::CheckContext<'_>) -> Vec<(ObjectId, Fault)> {
    let doc = ctx.doc;
    let c = ctx.completion;
    let wires = WiresAtPoints::of(doc);
    let mut out = Vec::new();
    for r in doc
        .of_class(crate::routing::CLASS)
        .filter(|r| crate::route3d::is_routed(r))
    {
        let Some(k) = crate::routing::routed_connection(r).and_then(|id| doc.get(id)) else {
            continue;
        };
        for (end, e, p) in w3::pattern_points(doc, k, c) {
            out.extend(
                faults(doc, k, end, &p, wires.at(e))
                    .into_iter()
                    .map(|f| (k.id, f)),
            );
            let t = p
                .get(w3::POINT_TERMINATION_KEY)
                .and_then(Value::as_int)
                .map_or(Termination::Undefined, crate::format::Choice::from_code);
            if matches!(t, Termination::Crimp | Termination::CableLug)
                && !pr::references(doc, k.id)
                    .iter()
                    .any(|r| w3::allocated(r) == end.allocation())
            {
                out.push((k.id, Fault::no_part(end, &p, w3::cross_section(k))));
            }
        }
    }
    out
}

fn issues_of(ctx: &crate::check::CheckContext<'_>, number: u32) -> Vec<Issue> {
    connection_faults(ctx)
        .into_iter()
        .filter(|(_, f)| f.number == number)
        .map(|(id, f)| Issue::new(id, number, f.args))
        .collect()
}

pub fn cross_section_issues(ctx: &crate::check::CheckContext<'_>) -> Vec<Issue> {
    issues_of(ctx, numbers::TERMINATION_CROSS_SECTION)
}

pub fn conductor_class_issues(ctx: &crate::check::CheckContext<'_>) -> Vec<Issue> {
    issues_of(ctx, numbers::TERMINATION_CONDUCTOR_CLASS)
}

pub fn part_issues(ctx: &crate::check::CheckContext<'_>) -> Vec<Issue> {
    issues_of(ctx, numbers::TERMINATION_PART)
}

pub fn wires_issues(ctx: &crate::check::CheckContext<'_>) -> Vec<Issue> {
    issues_of(ctx, numbers::TERMINATION_WIRES)
}

/// A routing connection of a layout space that found no way (RTE-006).
pub fn unrouted_issues(ctx: &crate::check::CheckContext<'_>) -> Vec<Issue> {
    unrouted(ctx, numbers::NO_ROUTING_TRACK)
}

/// One that found none through its mechanical feedthroughs (CON-014).
pub fn unrouted_through_issues(ctx: &crate::check::CheckContext<'_>) -> Vec<Issue> {
    unrouted(ctx, numbers::NO_TRACK_THROUGH)
}

fn unrouted(ctx: &crate::check::CheckContext<'_>, number: u32) -> Vec<Issue> {
    ctx.doc
        .of_class(crate::routing::CLASS)
        .filter(|r| {
            !crate::routing::is_topology(r) && r.text(crate::route3d::POINTS_KEY).is_empty()
        })
        .filter_map(crate::routing::routed_connection)
        .filter_map(|id| {
            let f = Fault::no_track(ctx.doc, ctx.doc.get(id)?, ctx.completion);
            (f.number == number).then(|| Issue::new(id, number, f.args))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Change;
    use crate::connection_data as cd;
    use crate::format::Choice;
    use crate::route3d::{
        Options,
        tests::{P, crimp_point},
    };
    use crate::units::{Quantity, UnitGroup};

    fn part(number: &str, values: &[(&str, Value)]) -> Object {
        let mut o = Object::new(crate::parts::CLASS);
        o.props
            .insert_raw(crate::parts::NUMBER_KEY, 0, Value::Text(number.into()));
        for (k, v) in values {
            o.props.insert_raw(k, 0, v.clone());
        }
        o
    }

    fn mm2(x: f64) -> Value {
        Value::Quantity(Quantity::in_base(UnitGroup::Area, x))
    }

    fn mm(x: f64) -> Value {
        Value::Quantity(Quantity::in_base(UnitGroup::Length, x))
    }

    fn list(parts: &[Object]) -> Vec<TerminationPart> {
        parts.iter().filter_map(TerminationPart::of).collect()
    }

    fn point(values: &[(&str, Value)]) -> Object {
        let mut o = Object::new(pd::POINT_CLASS);
        for (k, v) in values {
            o.props.insert_raw(k, 0, v.clone());
        }
        o
    }

    #[test]
    fn sleeves_lugs_and_contacts_are_chosen_by_their_technical_data() {
        // RTE-004: sleeves by cross-section (mm² or AWG) and lengths, cable lugs by their
        // range, crimp contacts by type, version and plug diameter.
        let parts = list(&[
            part(
                "S-LONG",
                &[(CROSS_SECTION_KEY, mm2(2.5)), (SLEEVE_LENGTH_KEY, mm(18.0))],
            ),
            part(
                "S-SHORT",
                &[
                    (CROSS_SECTION_KEY, mm2(2.5)),
                    (SLEEVE_LENGTH_KEY, mm(8.0)),
                    (SLEEVE_TOTAL_KEY, Value::Dec(14.0)),
                ],
            ),
            part(
                "S-AWG14",
                &[
                    (AWG_KEY, Value::Text("14".into())),
                    (SLEEVE_LENGTH_KEY, mm(8.0)),
                ],
            ),
            part(
                "LUG-WIDE",
                &[(PART_MIN_KEY, mm2(1.5)), (PART_MAX_KEY, mm2(16.0))],
            ),
            part(
                "LUG",
                &[(PART_MIN_KEY, mm2(6.0)), (PART_MAX_KEY, mm2(10.0))],
            ),
            part(
                "PIN",
                &[
                    (CONTACT_TYPE_KEY, Value::Int(1)),
                    (CONTACT_VERSION_KEY, Value::Int(2)),
                    (CONTACT_DIAMETER_KEY, Value::Dec(1.6)),
                    (PART_MIN_KEY, mm2(0.5)),
                    (PART_MAX_KEY, mm2(2.5)),
                ],
            ),
            part("WIRE", &[(CROSS_SECTION_KEY, mm2(2.5))]),
        ]);
        assert!(parts.iter().all(|p| p.number != "WIRE"));
        let none = Contact::default();
        let of = |t, p: &Object, cs, contact| {
            choose(&parts, t, p, cs, contact).map(|x| x.number.as_str())
        };
        let (crimp, lug) = (Termination::Crimp, Termination::CableLug);
        let p = point(&[(POINT_STRIPPING_KEY, Value::Dec(10.0))]);
        assert_eq!(of(crimp, &p, 2.5, none), Some("S-SHORT"));
        let deep = point(&[(POINT_STRIPPING_KEY, Value::Dec(18.0))]);
        assert_eq!(of(crimp, &deep, 2.5, none), Some("S-LONG"));
        assert_eq!(of(crimp, &p, 2.08, none), Some("S-AWG14"));
        assert_eq!(of(crimp, &p, 4.0, none), None);
        assert_eq!(of(lug, &p, 6.0, none), Some("LUG"));
        assert_eq!(of(lug, &p, 4.0, none), Some("LUG-WIDE"));
        let contact = |diameter| Contact {
            kind: 1,
            version: 0,
            diameter: Some(diameter),
        };
        assert_eq!(of(crimp, &p, 1.5, contact(1.6)), Some("PIN"));
        assert_eq!(of(crimp, &p, 1.5, contact(2.5)), None);
    }

    #[test]
    fn routing_allocates_the_part_the_data_fits_and_the_checks_name_the_faults() {
        // RTE-004: a crimp without a part number takes one by technical data; conductor
        // class, wire count and a missing part are reported.
        let mut p = P::new();
        p.duct((0.0, 500.0), (800.0, 500.0));
        let a = p.device("-K1", (100.0, 600.0));
        let b = p.device("-K2", (600.0, 600.0));
        let at = crimp_point(&mut p, a);
        p.s.commit(
            "pattern",
            vec![
                Change::set(at, w3::POINT_PART_KEY, Value::Text(String::new())),
                Change::set(at, POINT_CONDUCTOR_TYPES_KEY, Value::Int(12)),
                Change::set(at, POINT_MAX_CONNECTIONS_KEY, Value::Int(1)),
            ],
        )
        .unwrap();
        let ks = [p.wire(a, b, "BK"), p.wire(a, b, "BU")];
        let mut changes: Vec<Change> = ["2.5", "4"]
            .into_iter()
            .zip(ks)
            .map(|(cs, k)| Change::set(k, cd::CROSS_SECTION_KEY, Value::Text(cs.into())))
            .collect();
        // The first wire's own part has flexible strands.
        let wire = part("H07V-K", &[(CONDUCTOR_CLASS_KEY, Value::Int(5))]);
        let mut store = Object::new(crate::parts::DATABASE_CLASS);
        store.parent = Some(p.root);
        let mut wire = wire;
        wire.parent = Some(store.id);
        changes.push(Change::Insert(store));
        changes.push(Change::Insert(wire));
        changes.extend(pr::new_references(ks[0], &[pr::Row::new("H07V-K", "")]).unwrap());
        p.s.commit_system("wires", changes).unwrap();
        let o = Options {
            termination_parts: list(&[part(
                "S-2.5",
                &[(CROSS_SECTION_KEY, mm2(2.5)), (SLEEVE_LENGTH_KEY, mm(8.0))],
            )]),
            ..Options::default()
        };
        for _ in 0..2 {
            p.route(None, &o);
            let r = pr::references(&p.s.doc, ks[0]);
            let numbers: Vec<&str> = r.iter().map(|r| r.text(pr::NUMBER_KEY)).collect();
            assert_eq!(
                numbers,
                ["H07V-K", "S-2.5"],
                "the wire's own part stays first"
            );
            assert_eq!(w3::allocated(r[1]), w3::Allocation::Source);
        }
        assert!(pr::references(&p.s.doc, ks[1]).is_empty());
        let c = crate::device_tag::Completion::default();
        let points = w3::pattern_points(&p.s.doc, p.s.doc.get(ks[0]).unwrap(), &c);
        let (end, e, at) = &points[0];
        let wires = WiresAtPoints::of(&p.s.doc);
        let found = faults(
            &p.s.doc,
            p.s.doc.get(ks[0]).unwrap(),
            *end,
            at,
            wires.at(*e),
        );
        assert_eq!(
            found.iter().map(|f| f.number).collect::<Vec<_>>(),
            [
                numbers::TERMINATION_CONDUCTOR_CLASS,
                numbers::TERMINATION_WIRES
            ]
        );
        assert_eq!(
            found[0].text(),
            "Conductor class 5 is not permitted at the source connection point A1 (permitted: 1, 2)"
        );
        // The wiring manager's row shows the first.
        let rows = w3::rows(&p.s.doc, None, &Default::default(), &c);
        let row = rows.iter().find(|r| r.connection == ks[0]).unwrap();
        assert!(matches!(
            row.message,
            Some(w3::Message::Rule(numbers::TERMINATION_CONDUCTOR_CLASS, _))
        ));
    }

    #[test]
    fn gauges_and_diameters_are_compared_in_square_millimetres() {
        let mut k = Object::new(connection::CLASS);
        let mut set = |cs: &str, unit: cd::CrossSectionUnit| {
            k.props
                .insert_raw(cd::CROSS_SECTION_KEY, 0, Value::Text(cs.into()));
            k.props
                .insert_raw(cd::CROSS_SECTION_UNIT_KEY, 0, Value::Int(unit.code()));
            (w3::cross_section(&k).unwrap() * 100.0).round() / 100.0
        };
        assert_eq!(set("14", cd::CrossSectionUnit::Awg), 2.08);
        assert_eq!(set("3", cd::CrossSectionUnit::Mm), 7.07);
        assert_eq!(set("2,5", cd::CrossSectionUnit::Mm2), 2.5);
        assert_eq!(set("250", cd::CrossSectionUnit::Kcmil), 126.68);
    }
}
