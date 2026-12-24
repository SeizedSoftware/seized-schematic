//! Cable mapping, prefabricated and ribbon cables (T10.44; spec HPRT-022, HPRT-023,
//! HPRT-024, HWS-004): in the library, the connectable objects a cable carries at its two
//! ends and its wire-to-pin table, the prefabricated cable's mandatory fixed length and the
//! ribbon cable's supplied lengths; in a document, a cable placed with its mapped objects,
//! its wires on their mapped pins, a prefabricated cable and its objects one structure.

use crate::command::Change;
use crate::harness_cable::{self as hc};
use crate::harness_cable_place as cp;
use crate::harness_doc as hd;
use crate::harness_library::{self as hl, ItemType};
use crate::harness_navigator::{self as hn, At};
use crate::harness_paths::{self as hpa, End, EndSide};
use crate::harness_pins as pn;
use crate::object::{Document, Object, ObjectId};
use crate::parts;
use crate::value::Value;

/// The objects a cable carries at its ends (HPRT-022): `number` or `number\tvariant`.
pub const END_KEYS: [&str; 2] = ["part.harness_cable_end_a", "part.harness_cable_end_b"];
/// A row of the wire-to-pin table, under the cable part.
pub const MAP_CLASS: &str = "harness_cable_map";
/// The wire node the row maps.
pub const MAP_NODE_KEY: &str = "harness_cable_map.node";
/// Which end: `a` or `b`.
pub const MAP_END_KEY: &str = "harness_cable_map.end";
/// The pin's designation on the end object; empty: unconnected at that end.
pub const MAP_PIN_KEY: &str = "harness_cable_map.pin";
/// A ribbon cable's supplied lengths, mm, separated by line breaks or semicolons, with
/// Fixed lengths only (HPRT-024).
pub const LENGTHS_KEY: &str = "part.harness_supplied_lengths";
pub const LENGTHS_ONLY_KEY: &str = "part.harness_fixed_lengths_only";
pub const WIDTH_KEY: &str = "part.harness_ribbon_width";
pub const HEIGHT_KEY: &str = "part.harness_ribbon_height";
/// On a placement: the prefabricated cable it belongs to (HWS-004).
pub const PREFAB_KEY: &str = "harness_placement.prefab_cable";

fn end_key(side: EndSide) -> &'static str {
    END_KEYS[side.index()]
}

fn end_text(side: EndSide) -> &'static str {
    match side {
        EndSide::A => "a",
        EndSide::B => "b",
    }
}

/// The object cable `cable` carries at end `side`: number and variant.
pub fn end_object(cable: &Object, side: EndSide) -> Option<(String, String)> {
    let t = cable.text(end_key(side));
    if t.trim().is_empty() {
        return None;
    }
    let (n, v) = t.split_once('\t').unwrap_or((t, ""));
    Some((n.trim().to_string(), v.trim().to_string()))
}

/// Whether item `o` may be carried at an end of a cable of type `cable` (HPRT-022).
pub fn may_carry(doc: &Document, cable: ItemType, o: &Object) -> bool {
    use ItemType::*;
    let Some(t) = hl::item_type(o) else {
        return false;
    };
    match cable {
        Cable => matches!(t, Connector | ConnectableObject | Terminal | Assembly),
        PrefabricatedCable => {
            matches!(t, Connector | ConnectableObject | Terminal) || t.is_device_category()
        }
        // Only objects with a ribbon grouped pin that is not inline.
        RibbonCable => {
            matches!(t, Connector | ConnectableObject | Terminal)
                && pn::top_pins(doc, o.id).iter().any(|p| {
                    pn::kind(p) == pn::PinKind::RibbonGrouped
                        && p.get(pn::INLINE_KEY).and_then(Value::as_bool) != Some(true)
                })
        }
        _ => false,
    }
}

/// The changes making cable `cable` (in library `doc`) carry part `number`/`variant` at end
/// `side`, or nothing with `None` (HPRT-022): refused for an object its type may not carry.
pub fn set_end(
    doc: &Document,
    cable: ObjectId,
    side: EndSide,
    object: Option<(&str, &str)>,
) -> Result<Vec<Change>, String> {
    let c = doc.get(cable).ok_or("No such cable")?;
    let t = hl::item_type(c)
        .filter(|t| {
            matches!(
                t,
                ItemType::Cable | ItemType::PrefabricatedCable | ItemType::RibbonCable
            )
        })
        .ok_or("Only cables carry objects")?;
    let text = match object {
        None => String::new(),
        Some((n, v)) => {
            let o = parts::find(doc, n, v).ok_or_else(|| format!("{n} is not in the library"))?;
            if !may_carry(doc, t, o) {
                return Err(format!("A {} cannot carry {n}", t.label().to_lowercase()));
            }
            if v.is_empty() {
                n.to_string()
            } else {
                format!("{n}\t{v}")
            }
        }
    };
    Ok(vec![Change::set(cable, end_key(side), Value::Text(text))])
}

/// The wire-to-pin table of cable `cable`: each row's wire node, end and pin (none:
/// unconnected there).
pub fn mapping(doc: &Document, cable: ObjectId) -> Vec<(ObjectId, EndSide, Option<String>)> {
    doc.children(cable)
        .filter(|o| o.class == MAP_CLASS)
        .filter_map(|o| {
            let node = ObjectId::parse(o.text(MAP_NODE_KEY))?;
            let side = match o.text(MAP_END_KEY) {
                "a" => EndSide::A,
                "b" => EndSide::B,
                _ => return None,
            };
            let pin = o.text(MAP_PIN_KEY).trim();
            Some((node, side, (!pin.is_empty()).then(|| pin.to_string())))
        })
        .collect()
}

/// The changes mapping wire node `node` of cable `cable` at end `side` to the end object's
/// pin `pin` (none: unconnected there), replacing that row (HPRT-022).
pub fn set_pin(
    doc: &Document,
    cable: ObjectId,
    node: ObjectId,
    side: EndSide,
    pin: Option<&str>,
) -> Result<Vec<Change>, String> {
    if !hc::wires(doc, cable).iter().any(|w| w.id == node) {
        return Err("Choose a wire of the cable".into());
    }
    let c = doc.get(cable).ok_or("No such cable")?;
    if let Some(d) = pin {
        let (n, v) = end_object(c, side).ok_or("The end carries no object")?;
        let o = parts::find(doc, &n, &v).ok_or_else(|| format!("{n} is not in the library"))?;
        if !pn::pins(doc, o.id)
            .iter()
            .any(|p| p.text(pn::DESIGNATION_KEY) == d)
        {
            return Err(format!("{n} has no pin {d}"));
        }
    }
    let mut out: Vec<Change> = doc
        .children(cable)
        .filter(|o| {
            o.class == MAP_CLASS
                && o.text(MAP_NODE_KEY) == node.0.to_string()
                && o.text(MAP_END_KEY) == end_text(side)
        })
        .map(|o| Change::Remove(o.id))
        .collect();
    out.push(row(cable, node, side, pin.unwrap_or("")));
    Ok(out)
}

/// A new row of cable `cable`'s table: wire `node` goes to `pin` at end `side`.
pub(crate) fn row(cable: ObjectId, node: ObjectId, side: EndSide, pin: &str) -> Change {
    let mut row = Object::new(MAP_CLASS);
    row.parent = Some(cable);
    for (k, v) in [
        (MAP_NODE_KEY, node.0.to_string()),
        (MAP_END_KEY, end_text(side).to_string()),
        (MAP_PIN_KEY, pin.to_string()),
    ] {
        row.props.insert_raw(k, 0, Value::Text(v));
    }
    Change::Insert(row)
}

/// The errors of cable `o` (HPRT-023, HPRT-024): a prefabricated cable needs its fixed
/// length; a ribbon cable its width and height, and its supplied lengths with Fixed lengths
/// only.
pub fn problems(o: &Object) -> Vec<String> {
    let dec = |k: &str| {
        o.get(k)
            .and_then(|v| v.as_quantity().map(|q| q.base).or_else(|| v.as_dec()))
    };
    let mut out = Vec::new();
    match hl::item_type(o) {
        Some(ItemType::PrefabricatedCable)
            if dec(hc::FIXED_LENGTH_KEY).is_none_or(|l| l <= 0.0) =>
        {
            out.push("A prefabricated cable needs its fixed length".to_string());
        }
        Some(ItemType::RibbonCable) => {
            if dec(WIDTH_KEY).is_none() || dec(HEIGHT_KEY).is_none() {
                out.push("A ribbon cable needs its width and height".to_string());
            }
            if o.get(LENGTHS_ONLY_KEY).and_then(Value::as_bool) == Some(true)
                && lengths(o).is_empty()
            {
                out.push("Fixed lengths only needs the supplied lengths".to_string());
            }
        }
        _ => {}
    }
    out
}

/// A ribbon cable's supplied lengths, mm (HPRT-024).
pub fn lengths(o: &Object) -> Vec<f64> {
    o.text(LENGTHS_KEY)
        .split(['\n', ';'])
        .filter_map(|l| l.trim().replace(',', ".").parse().ok())
        .collect()
}

/// The fixed lengths check of a placed ribbon cable `o` (HPRT-024): with Fixed lengths
/// only, its Length must not exceed the longest supplied one. The message when it does.
pub fn supplied_length_problem(doc: &Document, o: &Object) -> Option<String> {
    let part = crate::part_reference::stored(doc, o.text(hpa::PART_KEY), o.text(hpa::VARIANT_KEY))?;
    if part.get(LENGTHS_ONLY_KEY).and_then(Value::as_bool) != Some(true) {
        return None;
    }
    let longest = lengths(part).into_iter().fold(0.0, f64::max);
    let length = crate::harness_routing::length(doc, o);
    (length > longest + 1e-9).then(|| {
        format!(
            "{} is {length:.0} mm, longer than the longest supplied length ({longest:.0} mm)",
            o.text(hd::NAME_KEY)
        )
    })
}

/// The pin of placed `placement` (of stored part `part`) a cable end goes to: its grouped
/// or connection pin, else its first pin.
fn end_pin(doc: &Document, part: &Object) -> Option<ObjectId> {
    let top = pn::top_pins(doc, part.id);
    top.iter()
        .find(|p| pn::kind(p).is_container() || pn::kind(p) == pn::PinKind::Connection)
        .or(top.first())
        .map(|p| p.id)
}

/// Where a cable that carries objects is placed (HWS-004).
pub struct Way<'a> {
    pub start: End,
    pub points: &'a [[f64; 3]],
    pub end: End,
    /// The cable's end at `start`: the user may place the second object first.
    pub first: EndSide,
}

/// Places cable `number`/`variant` (stored in the project with its mapped objects) along
/// `way` (HPRT-022, HWS-004): each mapped object is placed at its end, the cable ends on it
/// and each wire on its mapped pin (or the object's grouped pin when unmapped there); the
/// last control point goes beside the object placed second. A prefabricated cable and its
/// objects are marked one structure. Returns the cable and the objects placed.
pub fn place_mapped(
    doc: &Document,
    document: ObjectId,
    number: &str,
    variant: &str,
    way: &Way<'_>,
) -> Result<(ObjectId, Vec<ObjectId>, Vec<Change>), String> {
    let cable = crate::part_reference::stored(doc, number, variant)
        .ok_or_else(|| format!("{number} is not in the project"))?;
    let prefab = hl::item_type(cable) == Some(ItemType::PrefabricatedCable);
    let mut work = doc.clone();
    let mut out = Vec::new();
    let mut points = way.points.to_vec();
    let mut ends = [way.start, way.end];
    if way.first == EndSide::B {
        points.reverse();
        ends.reverse();
    }
    let mut placed: Vec<(EndSide, ObjectId, Option<&Object>)> = Vec::new();
    for side in [EndSide::A, EndSide::B] {
        let Some((n, v)) = end_object(cable, side) else {
            continue;
        };
        let at = hpa::end_position(doc, ends[side.index()]).ok_or("The end has no place")?;
        let part = crate::part_reference::stored(doc, &n, &v)
            .ok_or_else(|| format!("{n} is not in the project"))?;
        let (id, cs) = hn::place(&work, document, part, At::Free(at))?;
        crate::command::apply_raw(&mut work, cs.clone());
        out.extend(cs);
        placed.push((side, id, Some(part)));
    }
    let end_of = |side: EndSide| {
        placed
            .iter()
            .find(|(s, _, _)| *s == side)
            .and_then(|(_, id, part)| {
                Some(End::Pin {
                    placement: *id,
                    pin: end_pin(doc, part.as_ref()?)?,
                })
            })
            .unwrap_or(ends[side.index()])
    };
    let last = match way.first {
        EndSide::A => EndSide::B,
        EndSide::B => EndSide::A,
    };
    if placed.iter().any(|(s, ..)| *s == last)
        && let Some(pin) = hpa::end_position(&work, end_of(last))
    {
        beside(&mut points, last, pin, hc::auto_diameter(doc, cable.id));
    }
    let (id, cs) = cp::place(
        &work,
        document,
        number,
        variant,
        end_of(EndSide::A),
        &points,
        end_of(EndSide::B),
        false,
    )?;
    crate::command::apply_raw(&mut work, cs.clone());
    out.extend(cs);
    // The content's ends: on the end object's grouped pin, then each mapped wire on its pin.
    for (side, placement, part) in &placed {
        let Some(part) = part else { continue };
        let group = end_pin(doc, part);
        let rows = mapping(doc, cable.id);
        for c in cp::content(&work, document, id) {
            if !cp::can_connect(&work, c) {
                continue;
            }
            let node = ObjectId::parse(c.text(cp::NODE_KEY));
            let mapped = rows
                .iter()
                .find(|(n, s, _)| Some(*n) == node && s == side)
                .and_then(|(_, _, pin)| pin.as_deref())
                .and_then(|d| {
                    pn::pins(doc, part.id)
                        .into_iter()
                        .find(|p| p.text(pn::DESIGNATION_KEY) == d)
                        .map(|p| p.id)
                });
            if let Some(pin) = mapped.or(group) {
                out.extend(hpa::end_changes(
                    c.id,
                    *side,
                    End::Pin {
                        placement: *placement,
                        pin,
                    },
                ));
            }
        }
        if prefab {
            out.push(Change::set(
                *placement,
                PREFAB_KEY,
                Value::Text(id.0.to_string()),
            ));
        }
    }
    Ok((id, placed.iter().map(|(_, p, _)| *p).collect(), out))
}

/// The control point next to end `side` moved beside the pin at `pin`, in the direction the
/// cable comes from (HWS-004), two diameters away.
fn beside(points: &mut [[f64; 3]], side: EndSide, pin: [f64; 3], diameter: Option<f64>) {
    let k = match side {
        EndSide::A => 0,
        EndSide::B => points.len().saturating_sub(1),
    };
    let Some(p) = points.get_mut(k) else { return };
    let v = |[x, y, z]: [f64; 3]| seized_geom::view3d::v3(x, y, z);
    let away = v(*p) - v(pin);
    let near = 2.0 * diameter.unwrap_or(hpa::DEFAULT_BUNDLE_DIAMETER);
    if away.length() > near {
        let at = v(pin) + away * (near / away.length());
        *p = [at.x, at.y, at.z];
    }
}

/// Release cable end (HWS-004): end `side` of cable `cable` off the object it is bound to,
/// free where it is; its wires stay on their pins.
pub fn release(doc: &Document, cable: ObjectId, side: EndSide) -> Result<Vec<Change>, String> {
    let o = doc.get(cable).ok_or("No such cable")?;
    let e = hpa::end(o, side);
    if !matches!(e, End::Pin { .. }) {
        return Err("The cable end is bound to no object".into());
    }
    let at = hpa::end_position(doc, e).ok_or("The end has no place")?;
    Ok(hpa::end_changes(cable, side, End::Free(at)))
}

/// Whether the ends of `o` are cable ends that can be released: a cable, no content of one.
pub fn has_cable_ends(o: &Object) -> bool {
    o.text(hd::PATH_KIND_KEY) == "cable" && cp::cable_of(o).is_none()
}

/// The prefabricated cable structure object `id` belongs to (HWS-004): the cable, its
/// content and its mapped objects; empty when it belongs to none.
pub fn structure(doc: &Document, document: ObjectId, id: ObjectId) -> Vec<ObjectId> {
    let Some(o) = doc.get(id) else {
        return Vec::new();
    };
    let cable = ObjectId::parse(o.text(PREFAB_KEY)).or_else(|| cp::cable_of(o));
    let Some(cable) = cable.filter(|c| {
        doc.get(*c).is_some_and(|c| {
            crate::part_reference::stored(doc, c.text(hpa::PART_KEY), c.text(hpa::VARIANT_KEY))
                .and_then(hl::item_type)
                == Some(ItemType::PrefabricatedCable)
        })
    }) else {
        return Vec::new();
    };
    let mut out = vec![cable];
    out.extend(cp::content(doc, document, cable).iter().map(|o| o.id));
    out.extend(
        doc.children(document)
            .filter(|o| ObjectId::parse(o.text(PREFAB_KEY)) == Some(cable))
            .map(|o| o.id),
    );
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::apply_raw;
    use crate::harness_cable::Node;

    fn part(doc: &mut Document, root: ObjectId, number: &str, t: ItemType) -> ObjectId {
        let mut p = Object::new(parts::CLASS);
        p.parent = Some(root);
        p.props
            .insert_raw(parts::NUMBER_KEY, 0, Value::Text(number.into()));
        p.props
            .insert_raw(hl::TYPE_KEY, 0, Value::Text(t.key().into()));
        let id = p.id;
        doc.insert(p);
        id
    }

    fn child(
        doc: &mut Document,
        parent: ObjectId,
        class: &str,
        props: &[(&str, Value)],
    ) -> ObjectId {
        let mut o = Object::new(class);
        o.parent = Some(parent);
        for (k, v) in props {
            o.props.insert_raw(k, 0, v.clone());
        }
        let id = o.id;
        doc.insert(o);
        id
    }

    /// A library with cable `cable` of type `t` (a jacket of wires w1, w2, w3) and connector
    /// C with pins 1 to 3; but for a ribbon cable (C has no ribbon grouped pin), the cable
    /// carries C at both ends, each wire mapped to the pin of its number.
    fn library(t: ItemType) -> (Document, ObjectId) {
        let mut doc = Document::new();
        let db = parts::new_database("Lib");
        let root = db.id;
        doc.insert(db);
        let cab = part(&mut doc, root, "CAB", t);
        let c = part(&mut doc, root, "C", ItemType::Connector);
        for d in ["1", "2", "3"] {
            child(
                &mut doc,
                c,
                pn::PIN_CLASS,
                &[(pn::DESIGNATION_KEY, Value::Text(d.into()))],
            );
        }
        let jacket = child(
            &mut doc,
            cab,
            hc::NODE_CLASS,
            &[(hc::NODE_KIND_KEY, Value::Text(Node::Insulator.key().into()))],
        );
        for (k, n) in ["w1", "w2", "w3"].iter().enumerate() {
            child(
                &mut doc,
                jacket,
                hc::NODE_CLASS,
                &[
                    (hc::NODE_KIND_KEY, Value::Text(Node::Wire.key().into())),
                    (hc::NODE_NAME_KEY, Value::Text((*n).into())),
                    (hc::NODE_ORDER_KEY, Value::Int(k as i64)),
                ],
            );
        }
        if t == ItemType::RibbonCable {
            assert!(set_end(&doc, cab, EndSide::A, Some(("C", ""))).is_err());
            return (doc, cab);
        }
        for side in [EndSide::A, EndSide::B] {
            let cs = set_end(&doc, cab, side, Some(("C", ""))).unwrap();
            apply_raw(&mut doc, cs);
        }
        for (k, w) in hc::wires(&doc, cab)
            .iter()
            .map(|w| w.id)
            .collect::<Vec<_>>()
            .into_iter()
            .enumerate()
        {
            for side in [EndSide::A, EndSide::B] {
                let d = (k + 1).to_string();
                let cs = set_pin(&doc, cab, w, side, Some(&d)).unwrap();
                apply_raw(&mut doc, cs);
            }
        }
        (doc, cab)
    }

    /// A project document with CAB and C stored from `lib`.
    fn project(lib: &Document) -> (Document, ObjectId) {
        let mut doc = Document::new();
        doc.insert(Object::new(crate::props::class::PROJECT));
        let d = Object::new(crate::harness_project::DOCUMENT_CLASS);
        let document = d.id;
        doc.insert(d);
        let cs = crate::part_reference::store_parts(
            &doc,
            lib,
            &[("CAB".into(), String::new()), ("C".into(), String::new())],
        )
        .unwrap();
        apply_raw(&mut doc, cs);
        (doc, document)
    }

    fn straight() -> Way<'static> {
        Way {
            start: End::Free([0.0; 3]),
            points: &[],
            end: End::Free([300.0, 0.0, 0.0]),
            first: EndSide::A,
        }
    }

    #[test]
    fn a_three_wire_cable_mapped_to_two_connectors_places_with_both() {
        let (lib, cab) = library(ItemType::Cable);
        // Only allowed objects are carried; pins must exist.
        let w = hc::wires(&lib, cab)[0].id;
        assert!(set_pin(&lib, cab, w, EndSide::A, Some("9")).is_err());
        assert!(set_end(&lib, cab, EndSide::A, Some(("CAB", ""))).is_err());
        let (mut doc, document) = project(&lib);
        // HPRT-022 AC: placed, both connectors come with it and the wires are on their pins.
        let (cable, objects, cs) = place_mapped(&doc, document, "CAB", "", &straight()).unwrap();
        apply_raw(&mut doc, cs);
        assert_eq!(objects.len(), 2);
        let wires = cp::content(&doc, document, cable);
        assert_eq!(wires.len(), 3);
        for w in &wires {
            let pins = hpa::connected_pins(&doc, w);
            assert_eq!(pins.len(), 2, "{pins:?}");
            let n = &w.text(hd::NAME_KEY)[1..];
            assert!(
                pins.iter().all(|p| p.ends_with(&format!(":{n}"))),
                "{pins:?}"
            );
        }
        // Not prefabricated: no structure.
        assert!(structure(&doc, document, cable).is_empty());
        // Released, the end stays when its connector goes; the wires are still on it.
        let cs = release(&doc, cable, EndSide::B).unwrap();
        apply_raw(&mut doc, cs);
        assert!(release(&doc, cable, EndSide::B).is_err());
        let end = |doc: &Document| hpa::end(doc.get(cable).unwrap(), EndSide::B);
        let was = end(&doc);
        let by = [50.0, 0.0, 0.0];
        let cs = crate::harness_manipulate::move_objects(&doc, document, &[objects[1]], by, false);
        apply_raw(&mut doc, cs.unwrap());
        assert_eq!(end(&doc), was);
        let w = cp::content(&doc, document, cable)[0];
        assert_eq!(hpa::connected_pins(&doc, w).len(), 2);
    }

    #[test]
    fn the_second_object_may_be_placed_first_and_the_last_point_goes_beside_the_other() {
        // HWS-004.
        let (lib, _) = library(ItemType::Cable);
        let (mut doc, document) = project(&lib);
        let way = Way {
            start: End::Free([0.0; 3]),
            points: &[[100.0, 0.0, 0.0], [150.0, 0.0, 0.0]],
            end: End::Free([300.0, 0.0, 0.0]),
            first: EndSide::B,
        };
        let (cable, objects, cs) = place_mapped(&doc, document, "CAB", "", &way).unwrap();
        apply_raw(&mut doc, cs);
        let at = |k: usize| hd::position(doc.get(objects[k]).unwrap())[0];
        assert_eq!((at(0), at(1)), (300.0, 0.0), "A's object comes second");
        let points = hpa::points(&doc, doc.get(cable).unwrap());
        assert_eq!(points.len(), 4);
        let beside = (points[1].at - points[0].at).length();
        assert!(beside > 0.0 && beside < 50.0, "{beside}");
        assert_eq!(points[2].at.x, 100.0);
    }

    #[test]
    fn a_prefabricated_cable_needs_its_fixed_length_and_moves_and_goes_as_one() {
        let (mut lib, cab) = library(ItemType::PrefabricatedCable);
        // HPRT-023 AC: saving without fixed length is refused.
        assert!(!problems(lib.get(cab).unwrap()).is_empty());
        apply_raw(
            &mut lib,
            vec![Change::set(cab, hc::FIXED_LENGTH_KEY, Value::Dec(500.0))],
        );
        assert!(problems(lib.get(cab).unwrap()).is_empty());
        let (mut doc, document) = project(&lib);
        let (cable, objects, cs) = place_mapped(&doc, document, "CAB", "", &straight()).unwrap();
        apply_raw(&mut doc, cs);
        // HWS-004 AC: moving one connector drags the cable end.
        let cs = crate::harness_manipulate::move_objects(
            &doc,
            document,
            &[objects[1]],
            [50.0, 0.0, 0.0],
            false,
        )
        .unwrap();
        apply_raw(&mut doc, cs);
        let end = hpa::end_position(&doc, hpa::end(doc.get(cable).unwrap(), EndSide::B)).unwrap();
        assert_eq!(end[0], 350.0);
        // Deleting one wire deletes the whole assembly.
        let wire = cp::content(&doc, document, cable)[0].id;
        assert_eq!(structure(&doc, document, wire).len(), 1 + 3 + 2);
        let cs = crate::harness_delete::delete(&doc, document, &[wire]);
        apply_raw(&mut doc, cs);
        assert!(doc.get(cable).is_none() && objects.iter().all(|o| doc.get(*o).is_none()));
        assert!(doc.children(document).all(|o| o.class != hd::PATH_CLASS));
    }

    #[test]
    fn a_ribbon_longer_than_its_longest_supplied_length_is_reported() {
        let (mut lib, cab) = library(ItemType::RibbonCable);
        assert!(!problems(lib.get(cab).unwrap()).is_empty());
        apply_raw(
            &mut lib,
            vec![
                Change::set(cab, WIDTH_KEY, Value::Dec(20.0)),
                Change::set(cab, HEIGHT_KEY, Value::Dec(1.3)),
                Change::set(cab, LENGTHS_ONLY_KEY, Value::Bool(true)),
            ],
        );
        assert_eq!(problems(lib.get(cab).unwrap()).len(), 1);
        // HPRT-024 AC: supplied in 1 m and 2 m; a 3 m ribbon is reported.
        apply_raw(
            &mut lib,
            vec![Change::set(
                cab,
                LENGTHS_KEY,
                Value::Text("1000\n2000".into()),
            )],
        );
        assert!(problems(lib.get(cab).unwrap()).is_empty());
        let (mut doc, document) = project(&lib);
        let (cable, cs) = cp::place(
            &doc,
            document,
            "CAB",
            "",
            End::Free([0.0; 3]),
            &[],
            End::Free([3000.0, 0.0, 0.0]),
            false,
        )
        .unwrap();
        apply_raw(&mut doc, cs);
        let m = supplied_length_problem(&doc, doc.get(cable).unwrap()).unwrap();
        assert!(m.contains("3000 mm"), "{m}");
    }
}
