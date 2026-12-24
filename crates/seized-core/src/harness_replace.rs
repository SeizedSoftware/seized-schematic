//! Replacing and updating placed parts (T10.52; spec HPRJ-063, HPRJ-064). Replace puts
//! another library part in a placed object's place under the rules of its family: cables
//! by cables and ribbon cables by ribbon cables, their wires kept by name and surplus ones
//! latent; connectable objects by connectable objects or wire terminals, leading parts,
//! clips and grommets each by their own kind, special components by special components,
//! the pins wires end on matched (a [`Mismatch`] lists what the new part lacks). Update
//! parts from library takes each newer library part into the project and every object
//! using it, or none when one of them breaks the rules.

use std::collections::HashMap;

use crate::command::Change;
use crate::harness_cable_place as hcp;
use crate::harness_doc as hd;
use crate::harness_library::{self as hl, ItemType};
use crate::harness_paths::{self as hpa, End, EndSide};
use crate::harness_pins as pn;
use crate::object::{Document, Object, ObjectId};
use crate::parts::Part;
use crate::value::Value;

/// What a replacement needs and the new part lacks (HPRJ-063: the data mismatch dialog).
pub type Mismatch = Vec<String>;

/// The families replacement stays within (HPRJ-063).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Family {
    Cable,
    RibbonCable,
    Connectable,
    LeadingPart,
    Clip,
    Grommet,
    Special,
    Other,
}

fn family(t: Option<ItemType>) -> Family {
    use ItemType::*;
    match t {
        Some(Cable | PrefabricatedCable) => Family::Cable,
        Some(RibbonCable) => Family::RibbonCable,
        Some(Splice | Fuse | Light | Capacitor | Resistor) => Family::Special,
        Some(LeadingPart) => Family::LeadingPart,
        Some(Clip) => Family::Clip,
        Some(Grommet) => Family::Grommet,
        Some(t) if t.is_connectable() => Family::Connectable,
        _ => Family::Other,
    }
}

/// Whether a placed object of type `old` may become one of type `new` (HPRJ-063).
pub fn compatible(old: Option<ItemType>, new: Option<ItemType>) -> bool {
    match (family(old), family(new)) {
        // A connectable object by any connectable object or a wire terminal.
        (Family::Connectable, Family::Connectable) => true,
        (Family::Connectable, _) => new == Some(ItemType::WireTerminal),
        (Family::Other, _) => false,
        (a, b) => a == b,
    }
}

fn designation(p: &Object) -> &str {
    p.text(pn::DESIGNATION_KEY)
}

fn container_of<'a>(doc: &'a Document, p: &Object) -> Option<&'a Object> {
    doc.get(p.parent?)
        .filter(|c| c.class == pn::PIN_CLASS && pn::kind(c).is_container())
}

fn inline(p: &Object) -> bool {
    p.get(pn::INLINE_KEY).and_then(Value::as_bool) == Some(true)
}

/// The new part's container answering old container `c` (HPRJ-063): of the same kind
/// (ribbon only for ribbon, inline only for inline); its name need not match.
fn container_for<'a>(new_doc: &'a Document, new_part: ObjectId, c: &Object) -> Option<&'a Object> {
    pn::top_pins(new_doc, new_part)
        .into_iter()
        .find(|n| pn::kind(n) == pn::kind(c) && inline(n) == inline(c))
}

/// The pins the paths of `doc` end on at placements `users`, with whether only wires end
/// there.
fn used_pins(doc: &Document, users: &[ObjectId]) -> Vec<(ObjectId, bool)> {
    let mut out: Vec<(ObjectId, bool)> = Vec::new();
    for o in doc.iter().filter(|o| o.class == hd::PATH_CLASS) {
        for side in [EndSide::A, EndSide::B] {
            if let End::Pin { placement, pin } = hpa::end(o, side)
                && users.contains(&placement)
            {
                let wire = o.text(hd::PATH_KIND_KEY) == "wire";
                match out.iter_mut().find(|(p, _)| *p == pin) {
                    Some((_, w)) => *w &= wire,
                    None => out.push((pin, wire)),
                }
            }
        }
    }
    out
}

/// The old pins of `used` mapped to pins of `new_part` (HPRJ-063): by designation;
/// grouped pins by kind, their members by designation within; a pin and a grouped pin's
/// member interchange only where nothing but wires ends. What does not map is listed.
fn pin_map(
    old_doc: &Document,
    new_doc: &Document,
    new_part: ObjectId,
    used: &[(ObjectId, bool)],
) -> Result<HashMap<String, ObjectId>, Mismatch> {
    let mut map = HashMap::new();
    let mut missing: Mismatch = Vec::new();
    let new_pins = pn::pins(new_doc, new_part);
    for (pin, only_wires) in used {
        let Some(p) = old_doc.get(*pin) else { continue };
        let name = designation(p);
        let target = if pn::kind(p).is_container() {
            match container_for(new_doc, new_part, p) {
                Some(c) => Some(c.id),
                None => {
                    missing.push(format!(
                        "a {} pin for the wires on grouped pin {}",
                        pn::kind(p).key().replace('_', " "),
                        name
                    ));
                    None
                }
            }
        } else if let Some(c) = container_of(old_doc, p) {
            let within = container_for(new_doc, new_part, c).and_then(|nc| {
                new_doc
                    .children(nc.id)
                    .find(|m| m.class == pn::PIN_CLASS && designation(m) == name)
            });
            match within {
                Some(m) => Some(m.id),
                None if *only_wires => new_pins
                    .iter()
                    .find(|n| designation(n) == name && container_of(new_doc, n).is_none())
                    .map(|n| n.id),
                None => None,
            }
        } else {
            new_pins
                .iter()
                .find(|n| designation(n) == name)
                .filter(|n| *only_wires || container_of(new_doc, n).is_none())
                .map(|n| n.id)
        };
        match target {
            Some(t) => {
                map.insert(pin.0.to_string(), t);
            }
            None if pn::kind(p).is_container() => {}
            None => missing.push(format!("pin {name}")),
        }
    }
    if missing.is_empty() {
        Ok(map)
    } else {
        Err(missing)
    }
}

/// The changes pointing the references to placement `id`'s pins at `map`'s pins: wire
/// ends on it and attached parts on its pins.
fn repoint(doc: &Document, id: ObjectId, map: &HashMap<String, ObjectId>) -> Vec<Change> {
    let mut out = Vec::new();
    for o in doc.iter() {
        if o.class == hd::PATH_CLASS {
            for side in [EndSide::A, EndSide::B] {
                if let End::Pin { placement, pin } = hpa::end(o, side)
                    && placement == id
                    && let Some(new) = map.get(&pin.0.to_string())
                {
                    out.extend(hpa::end_changes(
                        o.id,
                        side,
                        End::Pin {
                            placement,
                            pin: *new,
                        },
                    ));
                }
            }
        }
        // The pin a wire terminal goes back to is one of the new part, too (HPRT-012).
        if let Some((at, pin)) = o.text(crate::harness_attached::HOME_KEY).split_once(' ')
            && at == id.0.to_string()
            && let Some(new) = map.get(pin)
        {
            let home = crate::harness_attached::home(id, *new);
            out.push(Change::set(
                o.id,
                crate::harness_attached::HOME_KEY,
                Value::Text(home),
            ));
        }
        if ObjectId::parse(o.text(crate::harness_attached::PLACEMENT_KEY)) == Some(id)
            && let Some(new) = map.get(o.text(crate::harness_attached::PIN_KEY))
        {
            out.push(Change::set(
                o.id,
                crate::harness_attached::PIN_KEY,
                Value::Text(new.0.to_string()),
            ));
        }
    }
    out
}

/// Replace (HPRJ-063): placed part `id` of `doc` becomes `part` (the project's copy). Its
/// name, terminal designation and place stay.
pub fn replace_placement(
    doc: &Document,
    id: ObjectId,
    part: &Object,
) -> Result<Vec<Change>, Mismatch> {
    let o = doc
        .get(id)
        .filter(|o| o.class == hd::PLACEMENT_CLASS)
        .ok_or_else(|| vec!["a placed part to replace".to_string()])?;
    let (old_t, new_t) = (hd::item_type(o), hl::item_type(part));
    if !compatible(old_t, new_t) {
        return Err(vec![format!(
            "a part of the kind of {} instead of {}",
            old_t.map_or("?", |t| t.label()),
            new_t.map_or("?", |t| t.label())
        )]);
    }
    let map = pin_map(doc, doc, part.id, &used_pins(doc, &[id]))?;
    let mut out = vec![
        Change::set(id, hd::PART_KEY, Value::Text(Part(part).number().into())),
        Change::set(
            id,
            hd::VARIANT_KEY,
            Value::Text(Part(part).variant().into()),
        ),
    ];
    if let Some(t) = new_t {
        out.push(Change::set(id, hd::TYPE_KEY, Value::Text(t.key().into())));
    }
    out.extend(repoint(doc, id, &map));
    out.extend(crate::harness_leading::follow_part(doc, o, doc, part)?);
    Ok(out)
}

/// Replace (HPRJ-063) for cable `cable` of `document`: it becomes cable part `part`; its
/// wires stay where their names are in the new cable, the new cable's other wires come
/// latent, and its levels are made anew through the same points. Every active wire's name
/// must be in the new cable: the name its part gave it, which `before` tells, where that part
/// still is as it was; a wire renamed in the document keeps its own name.
pub fn replace_cable(
    before: &Document,
    doc: &Document,
    document: ObjectId,
    cable: ObjectId,
    part: &Object,
) -> Result<Vec<Change>, Mismatch> {
    let o = doc
        .get(cable)
        .filter(|o| hcp::cable_of(o) == Some(cable))
        .ok_or_else(|| vec!["a cable to replace".to_string()])?;
    let old_part =
        crate::part_reference::stored(doc, o.text(hpa::PART_KEY), o.text(hpa::VARIANT_KEY));
    if !compatible(old_part.and_then(hl::item_type), hl::item_type(part)) {
        return Err(vec![
            "a cable for a cable and a ribbon cable for a ribbon cable".into(),
        ]);
    }
    let old = hcp::content(doc, document, cable);
    let is_wire = |x: &Object| x.text(hd::PATH_KIND_KEY) == "wire";
    let named = |w: &Object| {
        ObjectId::parse(w.text(hcp::NODE_KEY))
            .and_then(|n| before.get(n))
            .map_or(w.text(hd::NAME_KEY), |n| {
                n.text(crate::harness_cable::NODE_NAME_KEY)
            })
            .to_string()
    };
    // The new content, as placing the new cable through the same points would make it.
    let pts = hpa::points(doc, o);
    let at = |p: &seized_geom::harness_path::ControlPoint| [p.at.x, p.at.y, p.at.z];
    let (Some(first), Some(last)) = (pts.first(), pts.last()) else {
        return Err(vec!["a cable with two ends".into()]);
    };
    let inner: Vec<[f64; 3]> = pts[1..pts.len() - 1].iter().map(at).collect();
    let (made, cs) = hcp::place(
        doc,
        document,
        Part(part).number(),
        Part(part).variant(),
        End::Free(at(first)),
        &inner,
        End::Free(at(last)),
        true,
    )
    .map_err(|e| vec![e])?;
    let mut work = doc.clone();
    crate::command::apply_raw(&mut work, cs);
    let fresh = hcp::content(&work, document, made);
    let missing: Mismatch = old
        .iter()
        .filter(|w| is_wire(w) && !hcp::latent(w))
        .filter(|w| {
            !fresh
                .iter()
                .any(|f| is_wire(f) && f.text(hd::NAME_KEY) == named(w))
        })
        .map(|w| format!("wire {}", w.text(hd::NAME_KEY)))
        .collect();
    if !missing.is_empty() {
        return Err(missing);
    }
    // The new cable's content hangs on the old cable path.
    let to_old: HashMap<String, ObjectId> = [(made.0.to_string(), cable)].into();
    let mut out = vec![
        Change::set(
            cable,
            hpa::PART_KEY,
            Value::Text(Part(part).number().into()),
        ),
        Change::set(
            cable,
            hpa::VARIANT_KEY,
            Value::Text(Part(part).variant().into()),
        ),
    ];
    if let Some(d) = work.get(made).and_then(|m| m.get(hpa::DIAMETER_KEY)) {
        out.push(Change::set(cable, hpa::DIAMETER_KEY, d.clone()));
    }
    let branches: Vec<ObjectId> = crate::harness_ribbon::branches(doc, document, cable).collect();
    let mut kept = branches.clone();
    for f in &fresh {
        let mut n = (*f).clone();
        crate::object::remap_ids(&mut n, &to_old);
        let same = old
            .iter()
            .find(|w| is_wire(w) && is_wire(f) && named(w) == f.text(hd::NAME_KEY));
        match same {
            // The old wire stays with its ends: its node and route follow the new cable.
            Some(w) => {
                kept.push(w.id);
                out.push(Change::set(
                    w.id,
                    hcp::NODE_KEY,
                    Value::Text(f.text(hcp::NODE_KEY).into()),
                ));
                // A wire in a branch of a ribbon cable stays in it.
                let branched = crate::harness_routing::routed(w)
                    .last()
                    .is_some_and(|s| branches.contains(&s.organizer));
                if !branched {
                    out.push(Change::set(
                        w.id,
                        crate::harness_routing::ROUTED_KEY,
                        Value::Text(n.text(crate::harness_routing::ROUTED_KEY).into()),
                    ));
                }
            }
            None => out.push(Change::Insert(n)),
        }
    }
    // The old levels and the wires the new cable lacks go.
    for w in &old {
        if !kept.contains(&w.id) {
            out.extend(crate::command::remove_subtree(doc, w.id));
        }
    }
    Ok(out)
}

/// Replace (HPRJ-063): object `id` of `document`, a placed part or a cable, by `part`.
pub fn replace(
    doc: &Document,
    document: ObjectId,
    id: ObjectId,
    part: &Object,
) -> Result<Vec<Change>, Mismatch> {
    match doc.get(id) {
        Some(o) if o.class == hd::PATH_CLASS => replace_cable(doc, doc, document, id, part),
        Some(_) => replace_placement(doc, id, part),
        None => Err(vec!["an object to replace".into()]),
    }
}

/// One part of an update (HPRJ-064): replaced, or not with what broke the rules.
#[derive(Debug, Clone, PartialEq)]
pub struct Updated {
    pub number: String,
    pub variant: String,
    pub problems: Mismatch,
}

impl Updated {
    pub fn replaced(&self) -> bool {
        self.problems.is_empty()
    }
}

/// The objects of the project's harness documents using part `number`/`variant`.
fn users<'a>(doc: &'a Document, number: &str, variant: &str) -> Vec<&'a Object> {
    doc.iter()
        .filter(|o| {
            (o.class == hd::PLACEMENT_CLASS
                && o.text(hd::PART_KEY) == number
                && o.text(hd::VARIANT_KEY) == variant)
                || (o.class == hd::PATH_CLASS
                    && hcp::cable_of(o) == Some(o.id)
                    && o.text(hpa::PART_KEY) == number
                    && o.text(hpa::VARIANT_KEY) == variant)
        })
        .collect()
}

/// The parts of `wanted` the library holds newer than the project (HPRJ-064's list).
pub fn outdated(project: &Document, library: &Document) -> Vec<(String, String)> {
    crate::parts_sync::rows(project, library)
        .into_iter()
        .filter(|r| r.status == crate::parts_sync::Status::SystemNewer)
        .map(|r| (r.number, r.variant))
        .collect()
}

/// Update parts from library (HPRJ-064): each part of `wanted` taken anew from `library`
/// with every object using it, under the rules of Replace; a part one of whose objects
/// breaks them is not taken. Returns the outcome per part and the changes.
pub fn update(
    project: &Document,
    library: &Document,
    wanted: &[(String, String)],
) -> Result<(Vec<Updated>, Vec<Change>), String> {
    let mut out = Vec::new();
    let mut result = Vec::new();
    let mut work = project.clone();
    for (n, v) in wanted {
        let cs = crate::parts_sync::to_project(&work, library, &[(n.clone(), v.clone())])?;
        let mut next = work.clone();
        crate::command::apply_raw(&mut next, cs.clone());
        let Some(new_part) = crate::part_reference::stored(&next, n, v) else {
            continue;
        };
        let mut problems: Mismatch = Vec::new();
        let mut follow: Vec<Change> = Vec::new();
        for u in users(&work, n, v) {
            if u.class == hd::PATH_CLASS {
                // A cable's content is made anew from the new copy's tree.
                let Some(document) = u.parent else { continue };
                match replace_cable(&work, &next, document, u.id, new_part) {
                    Ok(c) => follow.extend(c),
                    Err(m) => problems.extend(
                        m.into_iter()
                            .map(|x| format!("{}: {x}", u.text(hd::NAME_KEY))),
                    ),
                }
                continue;
            }
            // The pins the old copy had, read where they still are.
            let pins = pin_map(&work, &next, new_part.id, &used_pins(&work, &[u.id]));
            let ways = crate::harness_leading::follow_part(&work, u, &next, new_part);
            for r in [pins.map(|map| repoint(&next, u.id, &map)), ways] {
                match r {
                    Ok(c) => follow.extend(c),
                    Err(m) => problems.extend(
                        m.into_iter()
                            .map(|x| format!("{}: {x}", u.text(hd::NAME_KEY))),
                    ),
                }
            }
        }
        if problems.is_empty() {
            crate::command::apply_raw(&mut next, follow.clone());
            out.extend(cs);
            out.extend(follow);
            work = next;
        }
        result.push(Updated {
            number: n.clone(),
            variant: v.clone(),
            problems,
        });
    }
    Ok((result, out))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::apply_raw;
    use crate::harness_cable::{self as hc, Node};

    /// A parts database with cables CAB4 (wires w1 … w4) and CAB5 (w1 … w5) and connectors
    /// C and D with pins 1 and 2, each stamped at `stamp`.
    fn library(stamp: i64) -> Document {
        let mut lib = Document::new();
        let root = crate::parts::new_database("L");
        let rid = root.id;
        lib.insert(root);
        let part = |lib: &mut Document, n: &str, t: ItemType| {
            let (id, c) = crate::parts::new_part(lib, rid, n, "").unwrap();
            apply_raw(lib, vec![c]);
            apply_raw(
                lib,
                vec![
                    Change::set(id, hl::TYPE_KEY, Value::Text(t.key().into())),
                    Change::set(id, crate::parts::MODIFIED_KEY, Value::DateTime(stamp)),
                ],
            );
            id
        };
        for (n, k) in [("CAB4", 4), ("CAB5", 5)] {
            let id = part(&mut lib, n, ItemType::Cable);
            for w in 1..=k {
                let mut node = Object::new(hc::NODE_CLASS);
                node.parent = Some(id);
                node.props
                    .insert_raw(hc::NODE_KIND_KEY, 0, Value::Text(Node::Wire.key().into()));
                node.props
                    .insert_raw(hc::NODE_NAME_KEY, 0, Value::Text(format!("w{w}")));
                node.props.insert_raw(hc::NODE_ORDER_KEY, 0, Value::Int(w));
                lib.insert(node);
            }
        }
        for n in ["C", "D"] {
            let id = part(&mut lib, n, ItemType::Connector);
            for d in ["1", "2"] {
                let mut p = Object::new(pn::PIN_CLASS);
                p.parent = Some(id);
                p.props
                    .insert_raw(pn::DESIGNATION_KEY, 0, Value::Text(d.into()));
                lib.insert(p);
            }
        }
        lib
    }

    fn project(lib: &Document) -> (Document, ObjectId) {
        let mut doc = Document::new();
        doc.insert(Object::new(crate::props::class::PROJECT));
        let wanted: Vec<(String, String)> = ["CAB4", "CAB5", "C", "D"]
            .iter()
            .map(|n| (n.to_string(), String::new()))
            .collect();
        let cs = crate::part_reference::store_parts(&doc, lib, &wanted).unwrap();
        apply_raw(&mut doc, cs);
        let d = Object::new(crate::harness_project::DOCUMENT_CLASS);
        let document = d.id;
        doc.insert(d);
        (doc, document)
    }

    fn stored(doc: &Document, n: &str) -> Object {
        crate::part_reference::stored(doc, n, "").unwrap().clone()
    }

    fn pin(doc: &Document, part: &str, d: &str) -> ObjectId {
        let p = stored(doc, part);
        pn::pins(doc, p.id)
            .into_iter()
            .find(|x| designation(x) == d)
            .unwrap()
            .id
    }

    #[test]
    fn a_four_wire_cable_replaced_by_a_five_wire_one_leaves_the_fifth_latent() {
        let lib = library(1);
        let (mut doc, document) = project(&lib);
        let (cable, cs) = hcp::place(
            &doc,
            document,
            "CAB4",
            "",
            End::Free([0.0; 3]),
            &[[50.0, 10.0, 0.0]],
            End::Free([100.0, 0.0, 0.0]),
            false,
        )
        .unwrap();
        apply_raw(&mut doc, cs);
        let before: Vec<ObjectId> = hcp::content(&doc, document, cable)
            .iter()
            .map(|o| o.id)
            .collect();
        let cs = replace(&doc, document, cable, &stored(&doc, "CAB5")).unwrap();
        apply_raw(&mut doc, cs);
        let after = hcp::content(&doc, document, cable);
        assert_eq!(after.len(), 5);
        for id in &before {
            let w = doc.get(*id).unwrap();
            assert!(!hcp::latent(w), "{} stays active", w.text(hd::NAME_KEY));
        }
        let fifth = after.iter().find(|w| w.text(hd::NAME_KEY) == "w5").unwrap();
        assert!(hcp::latent(fifth));
        assert_eq!(doc.get(cable).unwrap().text(hpa::PART_KEY), "CAB5");
        // The shape stays: its control point is the same.
        assert_eq!(hpa::control_points(&doc, cable).len(), 1);
        // Back to four wires: w5 is latent, so not checked, and goes.
        let cs = replace(&doc, document, cable, &stored(&doc, "CAB4")).unwrap();
        apply_raw(&mut doc, cs);
        assert_eq!(hcp::content(&doc, document, cable).len(), 4);
        // A connector is no cable.
        assert!(replace(&doc, document, cable, &stored(&doc, "C")).is_err());
    }

    #[test]
    fn a_connector_replaced_keeps_its_wires_on_pins_of_the_same_names() {
        let lib = library(1);
        let (mut doc, document) = project(&lib);
        let (x1, c) = hd::new_placement(document, "C", "", ItemType::Connector, "X1", [0.0; 3]);
        let (x2, c2) = hd::new_placement(
            document,
            "C",
            "",
            ItemType::Connector,
            "X2",
            [100.0, 0.0, 0.0],
        );
        apply_raw(&mut doc, vec![c, c2]);
        let mut d = hpa::Draft::new(crate::harness_paths::PathKind::Wire, Default::default());
        d.start = Some(End::Pin {
            placement: x1,
            pin: pin(&doc, "C", "2"),
        });
        let (w, cs) = hpa::finish(
            &doc,
            document,
            &d,
            End::Pin {
                placement: x2,
                pin: pin(&doc, "C", "1"),
            },
            None,
        )
        .unwrap();
        apply_raw(&mut doc, cs);
        let cs = replace(&doc, document, x1, &stored(&doc, "D")).unwrap();
        apply_raw(&mut doc, cs);
        assert!(matches!(
            hpa::end(doc.get(w).unwrap(), EndSide::A),
            End::Pin { placement, pin: p } if placement == x1 && p == pin(&doc, "D", "2")
        ));
        // X2's end, on the same part's pin 1, is untouched.
        assert!(matches!(
            hpa::end(doc.get(w).unwrap(), EndSide::B),
            End::Pin { pin: p, .. } if p == pin(&doc, "C", "1")
        ));
        // A cable part is not a connector.
        assert_eq!(
            replace(&doc, document, x2, &stored(&doc, "CAB4"))
                .unwrap_err()
                .len(),
            1
        );
    }

    #[test]
    fn update_replaces_a_changed_connector_and_strikes_one_breaking_the_pin_rules() {
        let lib = library(1);
        let (mut doc, document) = project(&lib);
        let mut placed = Vec::new();
        for (n, x) in [("C", 0.0), ("D", 100.0)] {
            let (id, c) = hd::new_placement(document, n, "", ItemType::Connector, n, [x, 0.0, 0.0]);
            apply_raw(&mut doc, vec![c]);
            placed.push(id);
        }
        // A wire from C's pin 1 to D's pin 1.
        let mut d = hpa::Draft::new(crate::harness_paths::PathKind::Wire, Default::default());
        d.start = Some(End::Pin {
            placement: placed[0],
            pin: pin(&doc, "C", "1"),
        });
        let end = End::Pin {
            placement: placed[1],
            pin: pin(&doc, "D", "1"),
        };
        let (w, cs) = hpa::finish(&doc, document, &d, end, None).unwrap();
        apply_raw(&mut doc, cs);
        // Both change in the library; D's pin 1 becomes 9.
        let mut newer = library(1);
        for n in ["C", "D"] {
            let id = crate::parts::find(&newer, n, "").unwrap().id;
            apply_raw(
                &mut newer,
                vec![Change::set(
                    id,
                    crate::parts::MODIFIED_KEY,
                    Value::DateTime(2),
                )],
            );
        }
        let d_part = crate::parts::find(&newer, "D", "").unwrap().id;
        let d1 = pn::pins(&newer, d_part)
            .into_iter()
            .find(|p| designation(p) == "1")
            .unwrap()
            .id;
        apply_raw(
            &mut newer,
            vec![Change::set(
                d1,
                pn::DESIGNATION_KEY,
                Value::Text("9".into()),
            )],
        );
        let wanted = outdated(&doc, &newer);
        assert_eq!(wanted.len(), 2);
        let (result, cs) = update(&doc, &newer, &wanted).unwrap();
        apply_raw(&mut doc, cs);
        let c = result.iter().find(|r| r.number == "C").unwrap();
        let dd = result.iter().find(|r| r.number == "D").unwrap();
        assert!(c.replaced());
        assert!(!dd.replaced());
        assert!(dd.problems[0].contains("pin 1"), "{:?}", dd.problems);
        // The wire's C end is on the new copy's pin 1; its D end on the old copy, kept.
        let o = doc.get(w).unwrap();
        assert!(
            matches!(hpa::end(o, EndSide::A), End::Pin { pin: p, .. } if p == pin(&doc, "C", "1"))
        );
        assert!(
            matches!(hpa::end(o, EndSide::B), End::Pin { pin: p, .. } if p == pin(&doc, "D", "1"))
        );
        // Nothing points at a pin that is gone.
        assert!(
            doc.iter()
                .all(|o| o.parent.is_none_or(|p| doc.get(p).is_some()))
        );
    }
}
