//! Cables in 3D documents (T10.43; spec HWS-003, HWS-006): a placed cable is a path of
//! kind cable (its top level) with a path for each of its content's levels and conductors,
//! made from the library content tree of the project's copy of the cable part. Each content
//! path belongs to the cable and runs through its parent level; a cable holds its own
//! content and nothing else. Attaching a cable end to a grouped or connection pin puts its
//! whole content there, to be assigned to the virtual pins in the connections editor. A
//! shield connects to a pin only when conductive. An empty cable's wires are latent until
//! activated.

use crate::command::Change;
use crate::harness_cable::{self as hc, Node};
use crate::harness_doc as hd;
use crate::harness_paths::{self as hpa, Draft, End, EndField, EndSide, PathKind};
use crate::harness_pins as pn;
use crate::harness_routing::{self as hr, Segment};
use crate::object::{Document, Object, ObjectId};
use crate::value::Value;

/// The cable (its top-level path) a content path belongs to.
pub const CABLE_KEY: &str = "harness_path.cable";
/// The content node of the cable part a content path stands for.
pub const NODE_KEY: &str = "harness_path.cable_node";
/// An empty cable's wire that is not active yet (HWS-006).
pub const LATENT_KEY: &str = "harness_path.latent";

fn node<'a>(doc: &'a Document, o: &Object) -> Option<&'a Object> {
    ObjectId::parse(o.text(NODE_KEY)).and_then(|id| doc.get(id))
}

/// The cable path `o` belongs to: itself when it is a top level.
pub fn cable_of(o: &Object) -> Option<ObjectId> {
    ObjectId::parse(o.text(CABLE_KEY)).or_else(|| {
        (o.text(hd::PATH_KIND_KEY) == "cable" && o.text(CABLE_KEY).is_empty()).then_some(o.id)
    })
}

/// The content paths of cable `cable`.
pub fn content(doc: &Document, document: ObjectId, cable: ObjectId) -> Vec<&Object> {
    doc.children(document)
        .filter(|o| o.class == hd::PATH_CLASS && ObjectId::parse(o.text(CABLE_KEY)) == Some(cable))
        .collect()
}

/// Whether path `inner` may run through cable path `organizer` (HWS-003: a cable holds
/// exactly its own content). Organizers of other kinds admit anything their rules allow.
pub fn admits(organizer: &Object, inner: &Object) -> bool {
    organizer.text(hd::PATH_KIND_KEY) != "cable" || cable_of(organizer) == cable_of(inner)
}

/// Whether path `o` may be connected to a pin (HWS-003): not a non-conductive shield.
pub fn can_connect(doc: &Document, o: &Object) -> bool {
    shield(doc, o) != Some(false)
}

/// Whether path `o` is a cable's shield, and then whether that is conductive.
pub fn shield(doc: &Document, o: &Object) -> Option<bool> {
    let n = node(doc, o).filter(|n| hc::node_kind(n) == Some(Node::Shield))?;
    Some(n.get(hc::NODE_CONDUCTIVE_KEY).and_then(Value::as_bool) == Some(true))
}

/// Whether the ends of path `o` go on pins of their own (HPRJ-073, HPRT-021): a wire, or a
/// conductive shield, also one around other conductors, which is a level of the cable.
pub fn conductor(doc: &Document, o: &Object) -> bool {
    match shield(doc, o) {
        Some(conductive) => conductive,
        None => o.text(hd::PATH_KIND_KEY) == "wire",
    }
}

/// Whether path `o` is a latent wire of an empty cable (HWS-006).
pub fn latent(o: &Object) -> bool {
    o.get(LATENT_KEY).and_then(Value::as_bool) == Some(true)
}

/// The path whose end `side` cable content `o` ends with: its cable, or the branch of a ribbon
/// cable it leaves along (HWS-005).
fn carrier<'d>(doc: &'d Document, o: &Object, side: EndSide) -> Option<&'d Object> {
    let cable = cable_of(o)?;
    let branch = hr::routed(o)
        .last()
        .filter(|_| side == EndSide::B)
        .and_then(|s| doc.get(s.organizer))
        .filter(|b| !b.text(crate::harness_ribbon::BRANCH_OF_KEY).is_empty());
    branch.or_else(|| doc.get(cable))
}

/// The change putting the ends `sides` of cable content `o` where its cable ends (HWS-003): on
/// the cable's grouped pin, to be assigned in the connections editor, or free beside it.
pub fn follow_cable(doc: &Document, o: &Object, sides: &[EndSide]) -> Vec<Change> {
    sides
        .iter()
        .filter_map(|side| Some((*side, carrier(doc, o, *side)?)))
        .flat_map(|(side, c)| hpa::end_changes(o.id, side, hpa::end(c, side)))
        .collect()
}

/// Disconnect (HPRJ-026, HWS-004): the ends `sides` of cable content `o` off their pins, free
/// where the cable ends.
pub fn free(doc: &Document, o: &Object, sides: &[EndSide]) -> Result<Vec<Change>, String> {
    let mut out = Vec::new();
    for side in sides {
        let c = carrier(doc, o, *side)
            .ok_or("Only a cable's wires and shields are taken off their pins")?;
        let at = hpa::end_position(doc, hpa::end(c, *side)).unwrap_or([0.0; 3]);
        out.extend(hpa::end_changes(o.id, *side, End::Free(at)));
    }
    Ok(out)
}

/// Activate wire (HWS-006): latent wire `o` becomes an ordinary one, its ends where the
/// cable's are.
pub fn activate(doc: &Document, o: &Object) -> Result<Vec<Change>, String> {
    if !latent(o) {
        return Err(format!("{} is active already", o.text(hd::NAME_KEY)));
    }
    let mut out = vec![Change::set(o.id, LATENT_KEY, Value::Bool(false))];
    out.extend(follow_cable(doc, o, &[EndSide::A, EndSide::B]));
    Ok(out)
}

/// Deactivate wire (HPRJ-026): wire `o` of a cable off its pins, and drawn no more.
pub fn deactivate(doc: &Document, o: &Object) -> Result<Vec<Change>, String> {
    if o.text(hd::PATH_KIND_KEY) != "wire" || shield(doc, o).is_some() || latent(o) {
        return Err(format!("{} is no active wire", o.text(hd::NAME_KEY)));
    }
    let mut out = free(doc, o, &[EndSide::A, EndSide::B])?;
    out.push(Change::set(o.id, LATENT_KEY, Value::Bool(true)));
    Ok(out)
}

/// Connect shield (HPRJ-026, HWS-003): conductive shield `o` onto the cable's grouped pins.
pub fn connect_shield(
    doc: &Document,
    o: &Object,
    sides: &[EndSide],
) -> Result<Vec<Change>, String> {
    match shield(doc, o) {
        Some(true) => Ok(follow_cable(doc, o, sides)),
        Some(false) => Err("A non-conductive shield connects to no pin".into()),
        None => Err(format!("{} is no shield", o.text(hd::NAME_KEY))),
    }
}

/// How far before its pin end `side` of cable level `o` is stripped, when the user set it
/// (HWS-003).
pub fn stripped(o: &Object, side: EndSide) -> Option<f64> {
    o.get(EndField::StrippingLength.key(side))
        .and_then(Value::as_dec)
}

/// The change stripping end `side` of cable level `o` by `length` mm, none for the document's
/// offset. An end in the open is stripped where it is put, not by a number.
pub fn set_stripped(o: &Object, side: EndSide, length: Option<f64>) -> Result<Change, String> {
    if o.text(hd::PATH_KIND_KEY) != PathKind::Cable.key() {
        return Err(format!("{} is no level of a cable", o.text(hd::NAME_KEY)));
    }
    if !matches!(hpa::end(o, side), End::Pin { .. }) {
        return Err("Drag the end to where the level is stripped".into());
    }
    if length.is_some_and(|l| l < 0.0) {
        return Err("Stripping length cannot be negative".into());
    }
    let key = EndField::StrippingLength.key(side);
    Ok(match length {
        Some(l) => Change::set(o.id, key, Value::Dec(l)),
        None => Change::SetProp {
            id: o.id,
            key: key.into(),
            slot: 0,
            value: None,
        },
    })
}

/// Whether end `e` takes a whole cable on: a grouped or connection pin, a ribbon grouped one
/// for a ribbon cable. Refused on any other pin (HWS-003, HWS-005).
fn gathers(doc: &Document, ribbon: bool, e: End) -> Result<bool, String> {
    let End::Pin { pin, .. } = e else {
        return Ok(false);
    };
    let k = pn::kind(doc.get(pin).ok_or("No such pin")?);
    if !(k.is_container() || k == pn::PinKind::Connection) {
        return Err("A cable's content attaches to a grouped or connection pin".into());
    }
    if ribbon && k != pn::PinKind::RibbonGrouped {
        return Err("A ribbon cable goes onto a ribbon grouped pin".into());
    }
    Ok(true)
}

/// Place cable (HWS-003, HWS-006): cable part `number`/`variant` (in the project's parts
/// copy) from `start` through `points` to `end` in `document`, with a path for each level
/// (insulator, shield, twisted group) and conductor (wire, shield) of its content, each
/// running through its parent level from the cable's ends, and on the grouped pin a cable end
/// is on; an `empty` cable's wires latent. Returns the cable path.
#[allow(clippy::too_many_arguments)]
pub fn place(
    doc: &Document,
    document: ObjectId,
    number: &str,
    variant: &str,
    start: End,
    points: &[[f64; 3]],
    end: End,
    empty: bool,
) -> Result<(ObjectId, Vec<Change>), String> {
    let part = crate::part_reference::stored(doc, number, variant)
        .ok_or_else(|| format!("{number} is not in the project"))?;
    use crate::harness_library::ItemType;
    if !matches!(
        crate::harness_library::item_type(part),
        Some(ItemType::Cable | ItemType::PrefabricatedCable | ItemType::RibbonCable)
    ) {
        return Err(format!("{number} is no cable"));
    }
    let mut d = Draft::new(PathKind::Cable, Default::default());
    d.start = Some(start);
    d.points = points.to_vec();
    let (cable, mut out) = hpa::finish(doc, document, &d, end, Some((number, variant)))?;
    if let Some(dia) = hc::auto_diameter(doc, part.id) {
        out.push(Change::set(cable, hpa::DIAMETER_KEY, Value::Dec(dia)));
    }
    // The content paths start and end where the cable does, free until attached.
    let ribbon = crate::harness_library::item_type(part) == Some(ItemType::RibbonCable);
    let mut on = [false; 2];
    for (side, e) in [(EndSide::A, start), (EndSide::B, end)] {
        // An object the part maps to its end has its own pins for the wires.
        if crate::harness_cable_map::end_object(part, side).is_none() {
            on[side.index()] = gathers(doc, ribbon, e)?;
        }
    }
    let at = |e: End| End::Free(hpa::end_position(doc, e).unwrap_or([0.0; 3]));
    let content_end = |side: usize, connects: bool| match [start, end][side] {
        e if on[side] && connects => e,
        e => at(e),
    };
    let segments = points.len() + 1;
    // A cable with one outer insulator (its jacket) is that insulator itself: its content
    // starts below it.
    let roots = hc::children(doc, part.id);
    let top = match roots.as_slice() {
        [jacket] if hc::node_kind(jacket) == Some(Node::Insulator) => jacket.id,
        _ => part.id,
    };
    let mut queue: Vec<(ObjectId, ObjectId)> = vec![(top, cable)];
    let mut n = 0;
    while let Some((parent_node, parent_path)) = queue.pop() {
        for c in hc::children(doc, parent_node) {
            let kind = match hc::node_kind(c) {
                Some(Node::Wire | Node::Shield) if hc::children(doc, c.id).is_empty() => "wire",
                Some(Node::Insulator | Node::Shield | Node::Twisted) => "cable",
                // Strength members are no path.
                _ => continue,
            };
            n += 1;
            let mut o = Object::new(hd::PATH_CLASS);
            o.parent = Some(document);
            o.props
                .insert_raw(hd::PATH_KIND_KEY, 0, Value::Text(kind.into()));
            let name = match c.text(hc::NODE_NAME_KEY) {
                "" => format!("{}.{n}", number),
                x => x.to_string(),
            };
            o.props.insert_raw(hd::NAME_KEY, 0, Value::Text(name));
            o.props.insert_raw(
                hpa::COLOR_KEY,
                0,
                Value::Text(c.text(hc::NODE_COLOR_KEY).into()),
            );
            o.props
                .insert_raw(CABLE_KEY, 0, Value::Text(cable.0.to_string()));
            o.props
                .insert_raw(NODE_KEY, 0, Value::Text(c.id.0.to_string()));
            if empty && kind == "wire" {
                o.props.insert_raw(LATENT_KEY, 0, Value::Bool(true));
            }
            if let Some(dia) = hc::node_diameter(doc, c) {
                o.props.insert_raw(
                    EndField::OutsideDiameter.key(EndSide::A),
                    0,
                    Value::Dec(dia),
                );
                o.props.insert_raw(
                    EndField::OutsideDiameter.key(EndSide::B),
                    0,
                    Value::Dec(dia),
                );
                o.props
                    .insert_raw(hpa::USER_DEFINED_KEYS[0], 0, Value::Bool(true));
                o.props
                    .insert_raw(hpa::USER_DEFINED_KEYS[1], 0, Value::Bool(true));
            }
            let id = o.id;
            let conducts = hc::node_kind(c) != Some(Node::Shield)
                || c.get(hc::NODE_CONDUCTIVE_KEY).and_then(Value::as_bool) == Some(true);
            let connects = conducts && !latent(&o);
            out.push(Change::Insert(o));
            out.extend(hpa::end_changes(id, EndSide::A, content_end(0, connects)));
            out.extend(hpa::end_changes(id, EndSide::B, content_end(1, connects)));
            // Through its parent level: the cable's segments for the top level's content,
            // the one straight segment of a lower level.
            let route: Vec<Segment> = if parent_path == cable {
                (0..segments)
                    .map(|index| Segment {
                        organizer: cable,
                        index,
                    })
                    .collect()
            } else {
                vec![Segment {
                    organizer: parent_path,
                    index: 0,
                }]
            };
            out.push(hr::set_routed(id, &route));
            if kind == "cable" {
                queue.push((c.id, id));
            }
        }
    }
    Ok((cable, out))
}

/// Attach (HWS-003): the cable's end `side` and every one of its content paths' ends there
/// onto grouped or connection pin `pin` of placement `placement`, to be assigned to its
/// virtual pins in the connections editor. Refused on any other pin.
pub fn attach(
    doc: &Document,
    document: ObjectId,
    cable: ObjectId,
    side: EndSide,
    placement: ObjectId,
    pin: ObjectId,
) -> Result<Vec<Change>, String> {
    use crate::harness_ribbon as rb;
    let o = doc.get(cable).ok_or("No such cable")?;
    // HWS-005: a branch's content is the wires running into it; a ribbon cable (or one of
    // its branches) goes onto ribbon grouped pins only.
    let branch_of = ObjectId::parse(o.text(rb::BRANCH_OF_KEY));
    let ribbon = branch_of.and_then(|r| doc.get(r)).unwrap_or(o);
    gathers(doc, rb::is_ribbon(doc, ribbon), End::Pin { placement, pin })?;
    let into_branch = |c: &Object| {
        hr::routed(c).iter().any(|s| {
            doc.get(s.organizer)
                .is_some_and(|b| !b.text(rb::BRANCH_OF_KEY).is_empty())
        })
    };
    let members: Vec<&Object> = match branch_of {
        Some(r) => content(doc, document, r)
            .into_iter()
            .filter(|c| hr::routed(c).iter().any(|s| s.organizer == cable))
            .collect(),
        // The cable's own content: not its branches nor what runs into them.
        None => content(doc, document, cable)
            .into_iter()
            .filter(|c| c.text(rb::BRANCH_OF_KEY).is_empty() && !into_branch(c))
            .collect(),
    };
    let e = End::Pin { placement, pin };
    let mut out = hpa::end_changes(cable, side, e);
    // A non-conductive shield stays free: it connects to no pin.
    for c in members.into_iter().filter(|c| can_connect(doc, c)) {
        out.extend(hpa::end_changes(c.id, side, e));
    }
    Ok(out)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::command::apply_raw;
    use crate::harness_connections as hcn;
    use crate::harness_library::{self as hl, ItemType};

    fn node(doc: &mut Document, parent: ObjectId, kind: Node, name: &str, order: i64) -> ObjectId {
        let mut n = Object::new(hc::NODE_CLASS);
        n.parent = Some(parent);
        n.props
            .insert_raw(hc::NODE_KIND_KEY, 0, Value::Text(kind.key().into()));
        n.props
            .insert_raw(hc::NODE_NAME_KEY, 0, Value::Text(name.into()));
        n.props.insert_raw(hc::NODE_ORDER_KEY, 0, Value::Int(order));
        if kind == Node::Wire {
            n.props
                .insert_raw(hc::NODE_DIAMETER_KEY, 0, Value::Dec(1.5));
        }
        let id = n.id;
        doc.insert(n);
        id
    }

    /// A project with cable CAB (a jacket holding a twisted pair of wires a and b and a
    /// non-conductive shield) and connector X1 with a grouped pin of pins 1 and 2 at 200.
    pub(crate) fn fixture() -> (Document, ObjectId, ObjectId, ObjectId) {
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
        let mut cab = Object::new(crate::parts::CLASS);
        cab.parent = Some(sid);
        cab.props
            .insert_raw(crate::parts::NUMBER_KEY, 0, Value::Text("CAB".into()));
        cab.props
            .insert_raw(hl::TYPE_KEY, 0, Value::Text(ItemType::Cable.key().into()));
        let cab_id = cab.id;
        doc.insert(cab);
        let jacket = node(&mut doc, cab_id, Node::Insulator, "Jacket", 0);
        let pair = node(&mut doc, jacket, Node::Twisted, "Pair", 0);
        node(&mut doc, pair, Node::Wire, "a", 0);
        node(&mut doc, pair, Node::Wire, "b", 1);
        node(&mut doc, jacket, Node::Shield, "S", 1);
        let mut con = Object::new(crate::parts::CLASS);
        con.parent = Some(sid);
        con.props
            .insert_raw(crate::parts::NUMBER_KEY, 0, Value::Text("C".into()));
        let con_id = con.id;
        doc.insert(con);
        let mut group = Object::new(pn::PIN_CLASS);
        group.parent = Some(con_id);
        group
            .props
            .insert_raw(pn::PIN_KIND_KEY, 0, Value::Text("grouped".into()));
        let gid = group.id;
        doc.insert(group);
        for d in ["1", "2"] {
            let mut p = Object::new(pn::PIN_CLASS);
            p.parent = Some(gid);
            p.props
                .insert_raw(pn::DESIGNATION_KEY, 0, Value::Text(d.into()));
            doc.insert(p);
        }
        let (x1, c) = hd::new_placement(
            document,
            "C",
            "",
            ItemType::Connector,
            "X1",
            [200.0, 0.0, 0.0],
        );
        apply_raw(&mut doc, vec![c]);
        (doc, document, x1, gid)
    }

    /// Cable CAB from the origin through a point to 200, its ends free.
    pub(crate) fn placed(doc: &mut Document, document: ObjectId) -> ObjectId {
        let ends = (End::Free([0.0; 3]), End::Free([200.0, 0.0, 0.0]));
        let way = [[100.0, 20.0, 0.0]];
        let (cable, cs) = place(doc, document, "CAB", "", ends.0, &way, ends.1, false).unwrap();
        apply_raw(doc, cs);
        cable
    }

    #[test]
    fn a_two_level_cable_on_a_grouped_pin_and_its_non_conductive_shield() {
        let (mut doc, document, x1, group) = fixture();
        let cable = placed(&mut doc, document);
        // The jacket's content: the pair (a level), its wires a and b, the shield.
        let names = |doc: &Document| {
            let mut v: Vec<String> = content(doc, document, cable)
                .iter()
                .map(|o| format!("{}:{}", o.text(hd::PATH_KIND_KEY), o.text(hd::NAME_KEY)))
                .collect();
            v.sort();
            v
        };
        assert_eq!(names(&doc), ["cable:Pair", "wire:S", "wire:a", "wire:b"]);
        let by = |doc: &Document, n: &str| {
            content(doc, document, cable)
                .into_iter()
                .find(|o| o.text(hd::NAME_KEY) == n)
                .unwrap()
                .id
        };
        let (pair, a, s) = (by(&doc, "Pair"), by(&doc, "a"), by(&doc, "S"));
        // The pair runs through the cable's two segments, its wires through the pair.
        assert_eq!(hr::routed(doc.get(pair).unwrap()).len(), 2);
        assert_eq!(hr::routed(doc.get(a).unwrap())[0].organizer, pair);
        // Its diameter from its content.
        assert!(doc.get(cable).unwrap().get(hpa::DIAMETER_KEY).is_some());
        // HWS-003 AC: the end onto X1's grouped pin: the wires wait on it to be assigned
        // in the connections editor (Assign wires to pins); the shield stays free.
        let pins = pn::pins(&doc, doc.get(group).unwrap().parent.unwrap())
            .into_iter()
            .map(|p| p.id)
            .collect::<Vec<_>>();
        assert!(attach(&doc, document, cable, EndSide::B, x1, pins[0]).is_err());
        let cs = attach(&doc, document, cable, EndSide::B, x1, group).unwrap();
        apply_raw(&mut doc, cs);
        let c = hcn::connections(&doc, document, x1).unwrap();
        let waiting: Vec<&str> = c.unconnected.iter().map(|e| e.name.as_str()).collect();
        assert!(waiting.contains(&"a") && waiting.contains(&"b"));
        assert!(!waiting.contains(&"S"));
        assert!(matches!(
            hpa::end(doc.get(s).unwrap(), EndSide::B),
            End::Free(_)
        ));
        let cs = hcn::connect(&doc, a, EndSide::B, pins[0]).unwrap();
        apply_raw(&mut doc, cs);
        // The non-conductive shield offers no connect.
        assert!(!can_connect(&doc, doc.get(s).unwrap()));
        assert!(
            hcn::reconnect(
                &doc,
                s,
                End::Free([200.0, 0.0, 0.0]),
                End::Pin {
                    placement: x1,
                    pin: pins[1]
                }
            )
            .is_err()
        );
        // A cable holds its own content only: a foreign wire does not run through it.
        let foreign = Object::new(hd::PATH_CLASS);
        assert!(!admits(doc.get(cable).unwrap(), &foreign));
        assert!(admits(doc.get(pair).unwrap(), doc.get(a).unwrap()));
    }

    #[test]
    fn a_conductive_shield_around_wires_goes_onto_a_pin_and_off_again() {
        let (mut doc, document, x1, group) = fixture();
        let shield = doc
            .iter()
            .find(|o| o.text(hc::NODE_NAME_KEY) == "S")
            .unwrap()
            .id;
        node(&mut doc, shield, Node::Wire, "c", 0);
        apply_raw(
            &mut doc,
            vec![Change::set(
                shield,
                hc::NODE_CONDUCTIVE_KEY,
                Value::Bool(true),
            )],
        );
        let ends = (End::Free([0.0; 3]), End::Free([200.0, 0.0, 0.0]));
        let (cable, cs) = place(&doc, document, "CAB", "", ends.0, &[], ends.1, false).unwrap();
        apply_raw(&mut doc, cs);
        let cs = attach(&doc, document, cable, EndSide::B, x1, group).unwrap();
        apply_raw(&mut doc, cs);
        let waiting = |doc: &Document| -> Vec<String> {
            let mut names: Vec<String> = hcn::connections(doc, document, x1)
                .unwrap()
                .unconnected
                .into_iter()
                .map(|e| e.name)
                .collect();
            names.sort();
            names
        };
        // The shield waits like the wires; the pair and the cable itself connect nowhere.
        assert_eq!(waiting(&doc), ["S", "a", "b", "c"]);
        let s = content(&doc, document, cable)
            .into_iter()
            .find(|o| o.text(hd::NAME_KEY) == "S")
            .unwrap()
            .id;
        let pin = pn::pins(&doc, doc.get(group).unwrap().parent.unwrap())[0].id;
        let cs = hcn::connect(&doc, s, EndSide::B, pin).unwrap();
        apply_raw(&mut doc, cs);
        assert_eq!(waiting(&doc), ["a", "b", "c"]);
        let cs = hcn::disconnect(&doc, s, EndSide::B).unwrap();
        apply_raw(&mut doc, cs);
        assert_eq!(waiting(&doc), ["S", "a", "b", "c"]);
    }

    #[test]
    fn an_empty_cable_has_latent_wires_until_activated() {
        let (mut doc, document, _, _) = fixture();
        let (cable, cs) = place(
            &doc,
            document,
            "CAB",
            "",
            End::Free([0.0; 3]),
            &[],
            End::Free([200.0, 0.0, 0.0]),
            true,
        )
        .unwrap();
        apply_raw(&mut doc, cs);
        // HWS-006 AC: its levels may end in free space; its wires are latent.
        let wires: Vec<ObjectId> = content(&doc, document, cable)
            .into_iter()
            .filter(|o| o.text(hd::PATH_KIND_KEY) == "wire")
            .map(|o| o.id)
            .collect();
        assert!(wires.iter().all(|w| latent(doc.get(*w).unwrap())));
        let c = activate(&doc, doc.get(wires[0]).unwrap()).unwrap();
        apply_raw(&mut doc, c);
        assert!(!latent(doc.get(wires[0]).unwrap()));
        assert!(activate(&doc, doc.get(wires[0]).unwrap()).is_err());
        // Not a cable: refused.
        assert!(
            place(
                &doc,
                document,
                "C",
                "",
                End::Free([0.0; 3]),
                &[],
                End::Free([1.0, 0.0, 0.0]),
                false
            )
            .is_err()
        );
    }
}
