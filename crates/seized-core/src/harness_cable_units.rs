//! Cable units (T10.50; spec HWS-033, HPRJ-091): groupings of wires, cables, ties, labels
//! and other objects of a 3D document that drive cable drawings; not physical (never in
//! the bill of materials). Each object belongs to at most one unit; the content is a tree
//! shaped by the order objects were added (a path added after an organizer it runs
//! through hangs under it); the candidates offered with an object; one unit generated
//! per cable.

use crate::command::Change;
use crate::harness_doc as hd;
use crate::harness_drawing_layout::Segment;
use crate::harness_library::ItemType;
use crate::harness_paths::{self as hpa, End, EndSide};
use crate::harness_routing as hr;
use crate::harness_tasks::Said;
use crate::object::{Document, Object, ObjectId};
use crate::value::Value;

/// A cable unit, under its document.
pub const CLASS: &str = "harness_cable_unit";
/// The unit's content, one `object parent` per line in the order added; `-` for no parent.
pub const CONTENT_KEY: &str = "harness_cable_unit.content";
pub const PART_KEY: &str = "harness_cable_unit.part";
pub const ERP_KEY: &str = "harness_cable_unit.erp";
pub const DESCRIPTION_KEY: &str = "harness_cable_unit.description";
/// The prefix of generated names: CU1, CU2 …
const PREFIX: &str = "CU";

/// One entry of a unit's content tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Item {
    pub object: ObjectId,
    pub parent: Option<ObjectId>,
}

/// The units of `document`, by name.
pub fn units(doc: &Document, document: ObjectId) -> Vec<&Object> {
    let mut v: Vec<&Object> = doc
        .children(document)
        .filter(|o| o.class == CLASS)
        .collect();
    v.sort_by_key(|a| hd::natural(a.text(hd::NAME_KEY)));
    v
}

/// Unit `u`'s content in the order added.
pub fn content(u: &Object) -> Vec<Item> {
    u.text(CONTENT_KEY)
        .lines()
        .filter_map(|l| {
            let (o, p) = l.trim().split_once(' ')?;
            Some(Item {
                object: ObjectId::parse(o)?,
                parent: ObjectId::parse(p),
            })
        })
        .collect()
}

fn set_content(id: ObjectId, items: &[Item]) -> Change {
    let lines: Vec<String> = items
        .iter()
        .map(|i| {
            format!(
                "{} {}",
                i.object.0,
                i.parent.map_or("-".to_string(), |p| p.0.to_string())
            )
        })
        .collect();
    Change::set(id, CONTENT_KEY, Value::Text(lines.join("\n")))
}

/// The unit object `id` belongs to, if any.
pub fn unit_of(doc: &Document, document: ObjectId, id: ObjectId) -> Option<ObjectId> {
    units(doc, document)
        .into_iter()
        .find(|u| content(u).iter().any(|i| i.object == id))
        .map(|u| u.id)
}

/// Create (HWS-033): an empty unit named `name`, or the next free CU name.
pub fn create(
    doc: &Document,
    document: ObjectId,
    name: Option<&str>,
) -> Result<(ObjectId, Change), String> {
    crate::harness_project::groups_by_hand(doc, document)?;
    named(doc, document, name)
}

/// A unit named `name`, or by the next free name.
fn named(
    doc: &Document,
    document: ObjectId,
    name: Option<&str>,
) -> Result<(ObjectId, Change), String> {
    let taken: Vec<&str> = units(doc, document)
        .iter()
        .map(|u| u.text(hd::NAME_KEY))
        .collect();
    let name = match name.map(str::trim).filter(|n| !n.is_empty()) {
        Some(n) if taken.contains(&n) => return Err(format!("{n} exists already")),
        Some(n) => n.to_string(),
        None => (1..)
            .map(|n| format!("{PREFIX}{n}"))
            .find(|c| !taken.contains(&c.as_str()))
            .expect("a free name"),
    };
    let mut u = Object::new(CLASS);
    u.parent = Some(document);
    u.props.insert_raw(hd::NAME_KEY, 0, Value::Text(name));
    Ok((u.id, Change::Insert(u)))
}

/// The unit named `name` in `document`, made when missing (HPRJ-091: units from the hub).
pub fn ensure(doc: &Document, document: ObjectId, name: &str) -> (ObjectId, Vec<Change>) {
    match units(doc, document)
        .into_iter()
        .find(|u| u.text(hd::NAME_KEY) == name)
    {
        Some(u) => (u.id, Vec::new()),
        None => {
            let (id, c) = named(doc, document, Some(name)).expect("a free name");
            (id, vec![c])
        }
    }
}

fn unit(doc: &Document, id: ObjectId) -> Result<&Object, String> {
    doc.get(id)
        .filter(|o| o.class == CLASS)
        .ok_or_else(|| "Choose a cable unit".to_string())
}

/// Whether `o` may be in a unit: any object of a 3D document but the document's groups.
fn addable(o: &Object) -> bool {
    o.class != CLASS && o.class != crate::harness_groups::HARNESS_CLASS
}

/// Add to cable unit (HWS-033, HPRJ-091): `objects` appended to unit `id` in order; one in
/// another unit is refused, one in this unit already left as it is. A path routed through
/// an organizer of the unit hangs under it.
pub fn add(
    doc: &Document,
    document: ObjectId,
    id: ObjectId,
    objects: &[ObjectId],
) -> Result<Change, String> {
    let u = unit(doc, id)?;
    let mut items = content(u);
    for o in objects {
        let obj = doc
            .get(*o)
            .filter(|x| x.parent == Some(document) && addable(x))
            .ok_or("Only objects of the document go into a cable unit")?;
        if items.iter().any(|i| i.object == *o) {
            continue;
        }
        if let Some(other) = unit_of(doc, document, *o).filter(|x| *x != id) {
            let name = doc.get(other).map_or("", |x| x.text(hd::NAME_KEY));
            return Err(format!(
                "{} is in cable unit {name} already",
                obj.text(hd::NAME_KEY)
            ));
        }
        // The innermost organizer of the unit it runs through: the last one routed.
        let parent = hr::routed(obj)
            .iter()
            .rev()
            .map(|s| s.organizer)
            .find(|org| items.iter().any(|i| i.object == *org));
        items.push(Item { object: *o, parent });
    }
    Ok(set_content(id, &items))
}

/// Remove from cable unit (HWS-033): `objects` out of unit `id`; what hung under a removed
/// one stays as a top-level item.
pub fn remove(doc: &Document, id: ObjectId, objects: &[ObjectId]) -> Result<Change, String> {
    let u = unit(doc, id)?;
    let items: Vec<Item> = content(u)
        .into_iter()
        .filter(|i| !objects.contains(&i.object))
        .map(|i| Item {
            parent: i.parent.filter(|p| !objects.contains(p)),
            ..i
        })
        .collect();
    Ok(set_content(id, &items))
}

/// The object types automatic creation can bring along with a cable (HWS-033).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Include {
    pub connectable: bool,
    pub labels: bool,
    pub ties: bool,
    pub protections: bool,
}

impl Include {
    pub const ALL: Include = Include {
        connectable: true,
        labels: true,
        ties: true,
        protections: true,
    };
}

/// The candidates offered with object `id` (HWS-033, HPRJ-091): the object itself and,
/// for a cable or wire, the connectable objects at its ends, the labels and cable ties on
/// it and the surface protections over what it runs through, as `include` admits.
pub fn candidates(
    doc: &Document,
    document: ObjectId,
    id: ObjectId,
    include: Include,
) -> Vec<ObjectId> {
    let mut out = vec![id];
    let Some(o) = doc.get(id) else {
        return out;
    };
    if o.class != hd::PATH_CLASS || !matches!(o.text(hd::PATH_KIND_KEY), "cable" | "wire") {
        return out;
    }
    let mut push = |x: ObjectId| {
        if !out.contains(&x) {
            out.push(x);
        }
    };
    if include.connectable {
        for side in [EndSide::A, EndSide::B] {
            if let End::Pin { placement, .. } = hpa::end(o, side)
                && doc
                    .get(placement)
                    .and_then(hd::item_type)
                    .is_some_and(ItemType::is_connectable)
            {
                push(placement);
            }
        }
    }
    let on_it = id.0.to_string();
    for p in doc
        .children(document)
        .filter(|p| p.class == hd::PLACEMENT_CLASS)
    {
        if p.text(crate::harness_ties::ON_PATH_KEY) != on_it {
            continue;
        }
        match hd::item_type(p) {
            Some(ItemType::Label) if include.labels => push(p.id),
            Some(ItemType::CableTie) if include.ties => push(p.id),
            _ => {}
        }
    }
    if include.protections {
        let through: Vec<ObjectId> = hr::routed(o).iter().map(|s| s.organizer).collect();
        for p in doc
            .children(document)
            .filter(|p| p.class == crate::harness_protection::CLASS)
        {
            if crate::harness_protection::bundles(p)
                .iter()
                .any(|b| through.contains(b))
            {
                push(p.id);
            }
        }
    }
    out
}

/// Generate (HWS-033, automatic cable unit creation): one new unit per cable of `cables`
/// with its candidates as `include` admits, skipping objects already in a unit.
pub fn generate(
    doc: &Document,
    document: ObjectId,
    cables: &[ObjectId],
    include: Include,
) -> Result<(Vec<ObjectId>, Vec<Change>), String> {
    let mut work = doc.clone();
    let mut ids = Vec::new();
    let mut out = Vec::new();
    for c in cables {
        let cable = work
            .get(*c)
            .filter(|o| o.class == hd::PATH_CLASS && o.text(hd::PATH_KIND_KEY) == "cable")
            .ok_or("Choose cables")?;
        if unit_of(&work, document, cable.id).is_some() {
            return Err(format!(
                "{} is in a cable unit already",
                cable.text(hd::NAME_KEY)
            ));
        }
        let (u, c1) = create(&work, document, None)?;
        crate::command::apply_raw(&mut work, vec![c1.clone()]);
        let free: Vec<ObjectId> = candidates(&work, document, *c, include)
            .into_iter()
            .filter(|x| unit_of(&work, document, *x).is_none())
            .collect();
        let c2 = add(&work, document, u, &free)?;
        crate::command::apply_raw(&mut work, vec![c2.clone()]);
        ids.push(u);
        out.extend([c1, c2]);
    }
    Ok((ids, out))
}

/// Why unit `u` is not valid (HWS-040: "Cable unit is not valid"), empty when it is: it
/// holds no wire or cable, a path runs into a bundle or protection of the unit without
/// being in the unit, or no segment can be the main one because each is in a loop.
///
/// The main segment is what a drawing of the unit begins with. Of the segments beside the
/// connectors any can be it that leads from one part of the unit to another, so only a unit
/// all of whose segments are in loops has none.
pub fn problems(doc: &Document, document: ObjectId, u: &Object) -> Vec<Said> {
    let items: Vec<ObjectId> = content(u).iter().map(|i| i.object).collect();
    let mut out = Vec::new();
    let conductor = |o: &Object| {
        o.class == hd::PATH_CLASS && matches!(o.text(hd::PATH_KIND_KEY), "wire" | "cable")
    };
    if !items.iter().filter_map(|i| doc.get(*i)).any(conductor) {
        out.push(Said::new("it holds no wire or cable", []));
    }
    // What runs into the unit's bundles and the bundles its protections cover.
    let mut organizers: Vec<ObjectId> = Vec::new();
    for o in items.iter().filter_map(|i| doc.get(*i)) {
        if o.class == hd::PATH_CLASS && o.text(hd::PATH_KIND_KEY) == "bundle" {
            organizers.push(o.id);
        }
        if o.class == crate::harness_protection::CLASS {
            organizers.extend(crate::harness_protection::bundles(o));
        }
    }
    for org in organizers {
        for c in hr::content(doc, document, org) {
            if !items.contains(&c) {
                let name = |id| crate::harness_tasks::name(doc, id);
                out.push(Said::new(
                    "{1} runs into {2} without being in the unit",
                    [name(c), name(org)],
                ));
            }
        }
    }
    let paths = crate::harness_cable_drawing::with_wires(doc, document, items);
    let g = crate::harness_drawing_layout::graph(doc, &paths, None, false);
    if !g.segments.is_empty() && (0..g.segments.len()).all(|k| in_loop(&g.segments, k)) {
        out.push(Said::new("its main segment is in a loop", []));
    }
    out
}

/// Whether segment `k` closes a loop: its ends are joined by the others too.
fn in_loop(segments: &[Segment], k: usize) -> bool {
    let mut reached = vec![segments[k].a];
    let mut next = 0;
    while let Some(n) = reached.get(next).copied() {
        next += 1;
        for (_, s) in segments.iter().enumerate().filter(|(j, _)| *j != k) {
            let to = match n {
                n if n == s.a => s.b,
                n if n == s.b => s.a,
                _ => continue,
            };
            if !reached.contains(&to) {
                reached.push(to);
            }
        }
    }
    reached.contains(&segments[k].b)
}

/// The changes taking deleted objects `gone` out of the units of `document`.
pub(crate) fn forget(doc: &Document, document: ObjectId, gone: &[ObjectId]) -> Vec<Change> {
    units(doc, document)
        .into_iter()
        .filter(|u| !gone.contains(&u.id))
        .filter(|u| content(u).iter().any(|i| gone.contains(&i.object)))
        .filter_map(|u| remove(doc, u.id, gone).ok())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::apply_raw;
    use crate::harness_paths::{Draft, PathKind};
    use seized_geom::harness_path::Interpolation;

    fn fixture() -> (Document, ObjectId) {
        let mut doc = Document::new();
        let d = Object::new(crate::harness_project::DOCUMENT_CLASS);
        let document = d.id;
        doc.insert(d);
        (doc, document)
    }

    fn path(doc: &mut Document, document: ObjectId, kind: PathKind, y: f64) -> ObjectId {
        let mut d = Draft::new(kind, Interpolation::Spline);
        d.start = Some(End::Free([0.0, y, 0.0]));
        let (id, cs) = hpa::finish(doc, document, &d, End::Free([100.0, y, 0.0]), None).unwrap();
        apply_raw(doc, cs);
        id
    }

    fn placed(
        doc: &mut Document,
        document: ObjectId,
        t: ItemType,
        on: Option<ObjectId>,
    ) -> ObjectId {
        let (id, c) = hd::new_placement(document, "P", "", t, "X", [0.0; 3]);
        apply_raw(doc, vec![c]);
        if let Some(p) = on {
            apply_raw(
                doc,
                vec![Change::set(
                    id,
                    crate::harness_ties::ON_PATH_KEY,
                    Value::Text(p.0.to_string()),
                )],
            );
        }
        id
    }

    #[test]
    fn generating_units_for_three_cables_gives_three_units_with_their_labels() {
        let (mut doc, document) = fixture();
        let cables: Vec<ObjectId> = (0..3)
            .map(|k| path(&mut doc, document, PathKind::Cable, f64::from(k) * 50.0))
            .collect();
        let label = placed(&mut doc, document, ItemType::Label, Some(cables[0]));
        let tie = placed(&mut doc, document, ItemType::CableTie, Some(cables[1]));
        let only_labels = Include {
            labels: true,
            ..Include::default()
        };
        let (ids, cs) = generate(&doc, document, &cables, only_labels).unwrap();
        apply_raw(&mut doc, cs);
        assert_eq!(ids.len(), 3);
        assert_eq!(units(&doc, document).len(), 3);
        assert_eq!(unit_of(&doc, document, label), Some(ids[0]));
        // Ties were not asked for.
        assert_eq!(unit_of(&doc, document, tie), None);
        assert_eq!(
            units(&doc, document)
                .iter()
                .map(|u| u.text(hd::NAME_KEY))
                .collect::<Vec<_>>(),
            ["CU1", "CU2", "CU3"]
        );
        // Generating again for a cable in a unit is refused.
        assert!(generate(&doc, document, &cables[..1], Include::ALL).is_err());
    }

    #[test]
    fn a_label_added_to_one_unit_is_refused_by_a_second() {
        let (mut doc, document) = fixture();
        let cable = path(&mut doc, document, PathKind::Cable, 0.0);
        let label = placed(&mut doc, document, ItemType::Label, Some(cable));
        let (a, c) = create(&doc, document, None).unwrap();
        apply_raw(&mut doc, vec![c]);
        let (b, c) = create(&doc, document, Some("Spare")).unwrap();
        apply_raw(&mut doc, vec![c]);
        assert!(create(&doc, document, Some("Spare")).is_err());
        let c = add(&doc, document, a, &[label]).unwrap();
        apply_raw(&mut doc, vec![c]);
        let e = add(&doc, document, b, &[label]).unwrap_err();
        assert!(e.contains("CU1"), "{e}");
        // Adding it again to its own unit changes nothing.
        let c = add(&doc, document, a, &[label]).unwrap();
        apply_raw(&mut doc, vec![c]);
        assert_eq!(content(doc.get(a).unwrap()).len(), 1);
    }

    #[test]
    fn a_cable_added_after_its_bundle_hangs_under_it_and_stays_when_the_bundle_goes() {
        let (mut doc, document) = fixture();
        let bundle = path(&mut doc, document, PathKind::Bundle, 0.0);
        let cable = path(&mut doc, document, PathKind::Cable, 0.0);
        apply_raw(
            &mut doc,
            vec![hr::set_routed(
                cable,
                &[hr::Segment {
                    organizer: bundle,
                    index: 0,
                }],
            )],
        );
        let (u, c) = create(&doc, document, None).unwrap();
        apply_raw(&mut doc, vec![c]);
        let c = add(&doc, document, u, &[bundle, cable]).unwrap();
        apply_raw(&mut doc, vec![c]);
        assert_eq!(
            content(doc.get(u).unwrap()),
            vec![
                Item {
                    object: bundle,
                    parent: None
                },
                Item {
                    object: cable,
                    parent: Some(bundle)
                }
            ]
        );
        let c = remove(&doc, u, &[bundle]).unwrap();
        apply_raw(&mut doc, vec![c]);
        assert_eq!(
            content(doc.get(u).unwrap()),
            vec![Item {
                object: cable,
                parent: None
            }]
        );
        // Deleting the cable takes it out of the unit; the unit stays.
        let cs = crate::harness_delete::delete(&doc, document, &[cable]);
        apply_raw(&mut doc, cs);
        assert!(content(doc.get(u).unwrap()).is_empty());
    }
}
