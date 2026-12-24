//! Connecting, disconnecting and reconnecting wire ends, and wire end coatings (T10.41;
//! spec HPRJ-073, HPRJ-085).
//!
//! The connections editor works on a placed part with a grouped pin (a special component,
//! a grouped or ribbon grouped pin, a connection pin): a wire end on the group itself is
//! connected to the host but to none of its virtual pins, an *unconnected wire*; connecting
//! moves it onto a virtual pin, disconnecting moves it back onto the group. An auxiliary pin
//! takes a spare wire so the tasks list does not report it. Reconnect moves a wire end from
//! one pin (or auxiliary pin) to another. A coating on a wire end may not be longer than the
//! end's stripping length.

use crate::command::Change;
use crate::harness_doc as hd;
use crate::harness_paths::{self as hpa, End, EndField, EndSide};
use crate::harness_pins as pn;
use crate::object::{Document, Object, ObjectId};
use crate::value::Value;

/// Why a non-conductive shield goes on no pin (HWS-003).
pub(crate) const NON_CONDUCTIVE: &str = "A non-conductive shield connects to no pin";

/// A wire end in the editor: the wire, which end, and what the list shows of it.
#[derive(Debug, Clone, PartialEq)]
pub struct WireEnd {
    pub wire: ObjectId,
    pub side: EndSide,
    pub name: String,
    pub color: String,
    pub diameter: Option<f64>,
    /// The full name of the pin at the wire's other end, `X2:1` style.
    pub opposite: String,
}

/// A virtual pin of the host and the wire ends on it.
#[derive(Debug, Clone, PartialEq)]
pub struct PinRow {
    pub pin: ObjectId,
    pub name: String,
    pub color: String,
    pub wires: Vec<WireEnd>,
}

/// The connections editor's content for placement `host` (HPRJ-073).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Connections {
    /// The host's grouped pin: where an unconnected wire end sits.
    pub group: Option<ObjectId>,
    pub pins: Vec<PinRow>,
    pub unconnected: Vec<WireEnd>,
}

/// The full name of whatever end `e` is on, `X1:2` style.
pub(crate) fn end_name(doc: &Document, e: End) -> String {
    match e {
        End::Pin { placement, pin } => match (doc.get(placement), doc.get(pin)) {
            (Some(p), Some(q)) => crate::harness_prefs::device_pin(
                p.text(hd::NAME_KEY),
                &crate::harness_navigator::placed_pin_name(
                    hd::item_type(p).unwrap_or(crate::harness_library::ItemType::Connector),
                    p,
                    q,
                ),
            ),
            _ => String::new(),
        },
        End::Aux(id) => doc
            .get(id)
            .map(|a| a.text(hd::NAME_KEY).to_string())
            .unwrap_or_default(),
        End::Free(_) => String::new(),
    }
}

fn wire_end(doc: &Document, w: &Object, side: EndSide) -> WireEnd {
    WireEnd {
        wire: w.id,
        side,
        name: w.text(hd::NAME_KEY).to_string(),
        color: w.text(hpa::COLOR_KEY).to_string(),
        diameter: hpa::end_value(doc, w, side, EndField::OutsideDiameter),
        opposite: end_name(doc, hpa::end(w, side.other())),
    }
}

/// The wire ends of document `document` on placement `host`, with the pin each is on.
fn ends_on(doc: &Document, document: ObjectId, host: ObjectId) -> Vec<(ObjectId, WireEnd)> {
    doc.children(document)
        .filter(|o| o.class == hd::PATH_CLASS && crate::harness_cable_place::conductor(doc, o))
        .flat_map(|w| {
            [EndSide::A, EndSide::B]
                .into_iter()
                .filter_map(move |side| match hpa::end(w, side) {
                    End::Pin { placement, pin } if placement == host => {
                        Some((pin, wire_end(doc, w, side)))
                    }
                    _ => None,
                })
        })
        .collect()
}

/// The part placement `host` is of, in the project's copy.
fn part_of<'a>(doc: &'a Document, host: &Object) -> Option<&'a Object> {
    crate::part_reference::stored(doc, host.text(hd::PART_KEY), host.text(hd::VARIANT_KEY))
}

/// The connections editor (HPRJ-073) of placement `host` in `document`: its virtual pins
/// with the wire ends on each, and the wire ends on its grouped pin itself.
pub fn connections(
    doc: &Document,
    document: ObjectId,
    host: ObjectId,
) -> Result<Connections, String> {
    let h = doc.get(host).ok_or("No such object")?;
    let part = part_of(doc, h).ok_or("The part is not in the project")?;
    let group = pn::container(doc, part.id)
        .map(|g| g.id)
        .ok_or_else(|| format!("{} has no grouped pin", h.text(hd::NAME_KEY)))?;
    let ends = ends_on(doc, document, host);
    let t = hd::item_type(h).unwrap_or(crate::harness_library::ItemType::Connector);
    let pins = pn::pins(doc, part.id)
        .into_iter()
        .filter(|p| p.parent == Some(group))
        .map(|p| PinRow {
            pin: p.id,
            name: crate::harness_navigator::placed_pin_name(t, h, p),
            color: p.text(pn::COLOR_KEY).to_string(),
            wires: ends
                .iter()
                .filter(|(pin, _)| *pin == p.id)
                .map(|(_, e)| e.clone())
                .collect(),
        })
        .collect();
    Ok(Connections {
        group: Some(group),
        pins,
        unconnected: ends
            .into_iter()
            .filter(|(pin, _)| *pin == group)
            .map(|(_, e)| e)
            .collect(),
    })
}

/// Add wire (HPRJ-073): unconnected end `side` of `wire` onto virtual pin `pin` of its host.
pub fn connect(
    doc: &Document,
    wire: ObjectId,
    side: EndSide,
    pin: ObjectId,
) -> Result<Vec<Change>, String> {
    let w = doc.get(wire).ok_or("No such wire")?;
    if !crate::harness_cable_place::can_connect(doc, w) {
        return Err(NON_CONDUCTIVE.into());
    }
    let End::Pin { placement, pin: on } = hpa::end(w, side) else {
        return Err("The wire end is on no part".into());
    };
    let group = doc.get(on).ok_or("No such pin")?;
    if !pn::kind(group).is_container() {
        return Err("The wire end is connected already".into());
    }
    if doc.get(pin).and_then(|p| p.parent) != Some(on) {
        return Err("Choose a pin of the same part".into());
    }
    let mut out = hpa::end_changes(wire, side, End::Pin { placement, pin });
    // HPRT-012: a wire terminal on that pin moves to the wire end.
    if let Some(document) = w.parent {
        out.extend(crate::harness_attached::follow_wire(
            doc, document, placement, pin, wire, side,
        ));
    }
    Ok(out)
}

/// What changes on the pin end `side` of wire `w` leaves: its wire terminal is back on it
/// (HPRT-012).
fn left(doc: &Document, w: &Object, side: EndSide) -> Vec<Change> {
    match (hpa::end(w, side), w.parent) {
        (End::Pin { placement, pin }, Some(document)) => {
            crate::harness_attached::leave_pin(doc, document, placement, pin, w.id, side)
        }
        _ => Vec::new(),
    }
}

/// Remove wire (HPRJ-073): end `side` of `wire` off its virtual pin, back onto the host's
/// grouped pin.
pub fn disconnect(doc: &Document, wire: ObjectId, side: EndSide) -> Result<Vec<Change>, String> {
    let w = doc.get(wire).ok_or("No such wire")?;
    let End::Pin { placement, pin } = hpa::end(w, side) else {
        return Err("The wire end is on no part".into());
    };
    let group = doc
        .get(pin)
        .and_then(|p| p.parent)
        .and_then(|g| doc.get(g))
        .filter(|g| g.class == pn::PIN_CLASS && pn::kind(g).is_container())
        .ok_or("The wire end is on no virtual pin")?;
    let to = End::Pin {
        placement,
        pin: group.id,
    };
    let mut out = hpa::end_changes(wire, side, to);
    out.extend(left(doc, w, side));
    Ok(out)
}

/// Add auxiliary pin (HPRJ-073): a new auxiliary pin at the host takes unconnected end
/// `side` of `wire`, so the spare wire counts as connected.
pub fn to_auxiliary_pin(
    doc: &Document,
    document: ObjectId,
    wire: ObjectId,
    side: EndSide,
) -> Result<(ObjectId, Vec<Change>), String> {
    let w = doc.get(wire).ok_or("No such wire")?;
    let at = hpa::end_position(doc, hpa::end(w, side)).ok_or("The wire end has no place")?;
    let (id, c) = hpa::add_aux_pin(doc, document, at);
    let mut out = vec![c];
    out.extend(hpa::end_changes(wire, side, End::Aux(id)));
    Ok((id, out))
}

/// Whether Reconnect moves the ends of `o`: a wire, a conductive shield, a ribbon cable or a
/// branch of one.
pub fn reconnects(doc: &Document, o: &Object) -> bool {
    let conductor = crate::harness_cable_place::conductor(doc, o);
    o.class == hd::PATH_CLASS
        && !crate::harness_cable_place::latent(o)
        && (conductor || crate::harness_ribbon::ribbon(doc, o).is_some())
}

/// Reconnect (HPRJ-073): the end of `wire` on `from` moves to `to` (a pin of a placed part
/// or an auxiliary pin). A ribbon cable goes with its wires, onto a ribbon grouped pin.
pub fn reconnect(
    doc: &Document,
    wire: ObjectId,
    from: End,
    to: End,
) -> Result<Vec<Change>, String> {
    let w = doc.get(wire).ok_or("No such wire")?;
    if !crate::harness_cable_place::can_connect(doc, w) {
        return Err(NON_CONDUCTIVE.into());
    }
    if !reconnects(doc, w) {
        return Err("Click a wire or a ribbon cable".into());
    }
    let side = [EndSide::A, EndSide::B]
        .into_iter()
        .find(|s| hpa::end(w, *s) == from)
        .ok_or("The wire does not end there")?;
    if !crate::harness_cable_place::conductor(doc, w) {
        let End::Pin { placement, pin } = to else {
            return Err("A ribbon cable goes onto a ribbon grouped pin".into());
        };
        let document = w.parent.ok_or("The path is in no document")?;
        let mut out =
            crate::harness_cable_place::attach(doc, document, wire, side, placement, pin)?;
        // The terminals of the pins its wires leave are back on them.
        let gone: std::collections::BTreeSet<ObjectId> = out.iter().map(Change::target).collect();
        for c in gone.iter().filter(|c| **c != wire) {
            out.extend(doc.get(*c).map_or_else(Vec::new, |c| left(doc, c, side)));
        }
        return Ok(out);
    }
    match to {
        End::Pin { placement, pin } => {
            let p = doc.get(placement).ok_or("No such part")?;
            let part = part_of(doc, p).ok_or("The part is not in the project")?;
            if !pn::pins(doc, part.id).iter().any(|q| q.id == pin)
                && pn::container(doc, part.id).map(|g| g.id) != Some(pin)
            {
                return Err("Choose a pin of the part".into());
            }
        }
        End::Aux(id) => {
            doc.get(id)
                .filter(|o| o.class == hpa::AUX_PIN_CLASS)
                .ok_or("Choose a pin or an auxiliary pin")?;
        }
        End::Free(_) => return Err("Choose a pin or an auxiliary pin".into()),
    }
    if hpa::end(w, side.other()) == to {
        return Err("The wire's other end is there".into());
    }
    let mut out = hpa::end_changes(wire, side, to);
    out.extend(left(doc, w, side));
    // HPRT-012: a wire terminal on the new pin moves to the wire end.
    if let (End::Pin { placement, pin }, Some(document)) = (to, w.parent) {
        out.extend(crate::harness_attached::follow_wire(
            doc, document, placement, pin, wire, side,
        ));
    }
    Ok(out)
}

/// A wire end's coating (HPRJ-085): on or off, its length (mm) and material.
pub const COATING_KEYS: [&str; 2] = ["harness_path.a_coating", "harness_path.b_coating"];
pub const COATING_LENGTH_KEYS: [&str; 2] = [
    "harness_path.a_coating_length",
    "harness_path.b_coating_length",
];
pub const COATING_MATERIAL_KEYS: [&str; 2] = [
    "harness_path.a_coating_material",
    "harness_path.b_coating_material",
];

/// The coating of end `side` of wire `o`, when it has one: length and material.
pub fn coating(o: &Object, side: EndSide) -> Option<(f64, String)> {
    let k = side.index();
    (o.get(COATING_KEYS[k]).and_then(Value::as_bool) == Some(true)).then(|| {
        (
            o.get(COATING_LENGTH_KEYS[k])
                .and_then(Value::as_dec)
                .unwrap_or(0.0),
            o.text(COATING_MATERIAL_KEYS[k]).to_string(),
        )
    })
}

/// Sets the coating of end `side` of wire `o` (HPRJ-085), or takes it off with `None`: a
/// coating longer than the end's stripping length is refused.
pub fn set_coating(
    doc: &Document,
    o: &Object,
    side: EndSide,
    coating: Option<(f64, &str)>,
) -> Result<Vec<Change>, String> {
    let k = side.index();
    let Some((length, material)) = coating else {
        return Ok(vec![Change::set(o.id, COATING_KEYS[k], Value::Bool(false))]);
    };
    if length < 0.0 {
        return Err("A coating length cannot be negative".into());
    }
    let strip = hpa::end_value(doc, o, side, EndField::StrippingLength)
        .ok_or("The wire end has no stripping length")?;
    if length > strip {
        return Err(format!(
            "The coating ({length} mm) may not be longer than the stripping length ({strip} mm)"
        ));
    }
    Ok(vec![
        Change::set(o.id, COATING_KEYS[k], Value::Bool(true)),
        Change::set(o.id, COATING_LENGTH_KEYS[k], Value::Dec(length)),
        Change::set(
            o.id,
            COATING_MATERIAL_KEYS[k],
            Value::Text(material.trim().into()),
        ),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::apply_raw;
    use crate::harness_library::ItemType;
    use crate::harness_paths::{Draft, PathKind};
    use seized_geom::harness_path::Interpolation;

    fn pin(doc: &mut Document, parent: ObjectId, name: &str, kind: &str) -> ObjectId {
        let mut p = Object::new(pn::PIN_CLASS);
        p.parent = Some(parent);
        p.props
            .insert_raw(pn::DESIGNATION_KEY, 0, Value::Text(name.into()));
        p.props
            .insert_raw(pn::PIN_KIND_KEY, 0, Value::Text(kind.into()));
        let id = p.id;
        doc.insert(p);
        id
    }

    struct Fixture {
        doc: Document,
        document: ObjectId,
        x1: ObjectId,
        x2: ObjectId,
        group: ObjectId,
        pins: [ObjectId; 2],
        x2_pin: ObjectId,
    }

    /// X1 with a grouped pin holding pins 1 and 2 (stripping length 5), X2 with single pin
    /// 1, and the project's copies of both parts.
    fn fixture() -> Fixture {
        let mut doc = Document::new();
        let d = Object::new(crate::harness_project::DOCUMENT_CLASS);
        let document = d.id;
        doc.insert(d);
        let root = Object::new(crate::props::class::PROJECT);
        let mut store = Object::new(crate::parts::DATABASE_CLASS);
        store.parent = Some(root.id);
        let sid = store.id;
        doc.insert(root);
        doc.insert(store);
        let mut parts = Vec::new();
        for n in ["G", "S"] {
            let mut p = Object::new(crate::parts::CLASS);
            p.parent = Some(sid);
            p.props
                .insert_raw(crate::parts::NUMBER_KEY, 0, Value::Text(n.into()));
            p.props
                .insert_raw("part.harness_stripping_length", 0, Value::Dec(5.0));
            parts.push(p.id);
            doc.insert(p);
        }
        let group = pin(&mut doc, parts[0], "", "grouped");
        let p1 = pin(&mut doc, group, "1", "single");
        let p2 = pin(&mut doc, group, "2", "single");
        let x2_pin = pin(&mut doc, parts[1], "1", "single");
        let (x1, c1) = hd::new_placement(document, "G", "", ItemType::Connector, "X1", [0.0; 3]);
        let (x2, c2) = hd::new_placement(
            document,
            "S",
            "",
            ItemType::Connector,
            "X2",
            [100.0, 0.0, 0.0],
        );
        apply_raw(&mut doc, vec![c1, c2]);
        Fixture {
            doc,
            document,
            x1,
            x2,
            group,
            pins: [p1, p2],
            x2_pin,
        }
    }

    #[test]
    fn a_wire_connected_in_the_editor_and_reconnected_from_pin_1_to_pin_2() {
        let mut f = fixture();
        // A wire from X2:1 to X1's grouped pin: unconnected at X1.
        let mut d = Draft::new(PathKind::Wire, Interpolation::Spline);
        d.start = Some(End::Pin {
            placement: f.x2,
            pin: f.x2_pin,
        });
        let at_group = End::Pin {
            placement: f.x1,
            pin: f.group,
        };
        let (w, cs) = hpa::finish(&f.doc, f.document, &d, at_group, None).unwrap();
        apply_raw(&mut f.doc, cs);
        let c = connections(&f.doc, f.document, f.x1).unwrap();
        assert_eq!(c.unconnected.len(), 1);
        assert_eq!(c.pins.len(), 2);
        assert!(c.pins.iter().all(|p| p.wires.is_empty()));
        assert_eq!(c.unconnected[0].opposite, "X2:1");
        // Add wire onto pin 1.
        let cs = connect(&f.doc, w, EndSide::B, f.pins[0]).unwrap();
        apply_raw(&mut f.doc, cs);
        let c = connections(&f.doc, f.document, f.x1).unwrap();
        assert!(c.unconnected.is_empty());
        assert_eq!(c.pins[0].wires.len(), 1);
        assert!(connect(&f.doc, w, EndSide::B, f.pins[1]).is_err());
        // HPRJ-073 AC: Reconnect from pin 1 to pin 2; the opposite pin read from X2 follows.
        let opposite = |f: &Fixture| {
            let w = f.doc.get(w).unwrap();
            end_name(&f.doc, hpa::end(w, EndSide::B))
        };
        assert_eq!(opposite(&f), "X1:1");
        let from = End::Pin {
            placement: f.x1,
            pin: f.pins[0],
        };
        let to = End::Pin {
            placement: f.x1,
            pin: f.pins[1],
        };
        let cs = reconnect(&f.doc, w, from, to).unwrap();
        apply_raw(&mut f.doc, cs);
        assert_eq!(opposite(&f), "X1:2");
        let c = connections(&f.doc, f.document, f.x1).unwrap();
        assert_eq!(c.pins[1].wires[0].opposite, "X2:1");
        // The old end is gone, a pin of another part is no target, the other end's pin is
        // refused.
        assert!(reconnect(&f.doc, w, from, to).is_err());
        let x2_end = End::Pin {
            placement: f.x2,
            pin: f.x2_pin,
        };
        assert!(reconnect(&f.doc, w, to, x2_end).is_err());
        let foreign = End::Pin {
            placement: f.x2,
            pin: f.pins[0],
        };
        assert!(reconnect(&f.doc, w, to, foreign).is_err());
        // Remove wire puts it back on the group; an auxiliary pin then takes it.
        let cs = disconnect(&f.doc, w, EndSide::B).unwrap();
        apply_raw(&mut f.doc, cs);
        assert_eq!(
            connections(&f.doc, f.document, f.x1)
                .unwrap()
                .unconnected
                .len(),
            1
        );
        let (aux, cs) = to_auxiliary_pin(&f.doc, f.document, w, EndSide::B).unwrap();
        apply_raw(&mut f.doc, cs);
        assert_eq!(hpa::end(f.doc.get(w).unwrap(), EndSide::B), End::Aux(aux));
        assert!(
            connections(&f.doc, f.document, f.x1)
                .unwrap()
                .unconnected
                .is_empty()
        );
        // X2 has no grouped pin: no editor.
        assert!(connections(&f.doc, f.document, f.x2).is_err());
    }

    #[test]
    fn a_coating_longer_than_the_stripping_length_is_rejected() {
        let mut f = fixture();
        let mut d = Draft::new(PathKind::Wire, Interpolation::Spline);
        d.start = Some(End::Pin {
            placement: f.x2,
            pin: f.x2_pin,
        });
        let end = End::Pin {
            placement: f.x1,
            pin: f.pins[0],
        };
        let (w, cs) = hpa::finish(&f.doc, f.document, &d, end, None).unwrap();
        apply_raw(&mut f.doc, cs);
        let o = f.doc.get(w).unwrap();
        // HPRJ-085 AC: stripping length 5; a 6 mm coating is refused, 4 mm is taken.
        assert!(set_coating(&f.doc, o, EndSide::A, Some((6.0, "Tin"))).is_err());
        let cs = set_coating(&f.doc, o, EndSide::A, Some((4.0, "Tin"))).unwrap();
        apply_raw(&mut f.doc, cs);
        let o = f.doc.get(w).unwrap();
        assert_eq!(coating(o, EndSide::A), Some((4.0, "Tin".to_string())));
        assert_eq!(coating(o, EndSide::B), None);
        let cs = set_coating(&f.doc, o, EndSide::A, None).unwrap();
        apply_raw(&mut f.doc, cs);
        assert_eq!(coating(f.doc.get(w).unwrap(), EndSide::A), None);
    }
}
