//! Updating detailed planning from pre-planning (T7.31, ADR-0113; spec PRE-024, PRE-027):
//! the DTs of linked functions and structure boxes renewed from their segments, and the
//! parts of linked main functions synchronised with their segments'.

use crate::command::Change;
use crate::device_tag::Completion;
use crate::function::Function;
use crate::identifier::Block;
use crate::object::{Document, Object, ObjectId};
use crate::part_reference as pr;
use crate::planning;
use crate::segments as sg;
use crate::value::Value;

/// What Update detailed planning does (PRE-024): each option off leaves its objects alone.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Options {
    pub place_macros: bool,
    pub device_tags: bool,
    pub placeholders: bool,
    pub piping: bool,
    pub parts: bool,
}

/// Segments `ids` and all their descendants.
pub fn with_descendants(doc: &Document, ids: &[ObjectId]) -> Vec<ObjectId> {
    let mut out: Vec<ObjectId> = Vec::new();
    let mut todo: Vec<ObjectId> = ids.to_vec();
    while let Some(id) = todo.pop() {
        if out.contains(&id) {
            continue;
        }
        out.push(id);
        todo.extend(sg::children(doc, id).into_iter().map(|o| o.id));
    }
    out
}

/// PRE-024 device tags: each function linked to segment `seg` takes the segment's DT again;
/// a linked structure box its structure identifiers.
fn device_tags(doc: &Document, seg: &Object, c: &Completion) -> Vec<Change> {
    let tag = planning::device_tag(doc, seg, c);
    let mut out = Vec::new();
    for id in planning::linked_functions(doc, seg.id) {
        let Some(f) = doc.get(id) else { continue };
        let structure_box = f.class == crate::boxes::STRUCTURE_BOX_CLASS;
        for b in crate::identifier::DEVICE_BLOCKS {
            if structure_box && b == Block::Device {
                continue;
            }
            let want = tag
                .iter()
                .find(|(x, _)| *x == b)
                .map(|(_, v)| v.clone())
                .unwrap_or_default();
            if f.text(b.key()) != want {
                out.push(Change::set(id, b.key(), Value::Text(want)));
            }
        }
    }
    out
}

/// The part rows synchronised (PRE-027): the function's rows that are also the segment's
/// in the function's order, then the segment's others in the segment's order; rows only
/// on the function are dropped.
pub fn synchronised(function: &[pr::Row], segment: &[(String, String)]) -> Vec<pr::Row> {
    let key = |r: &pr::Row| (r.number.clone(), r.variant.clone());
    let mut out: Vec<pr::Row> = function
        .iter()
        .filter(|r| segment.contains(&key(r)))
        .cloned()
        .collect();
    for (n, v) in segment {
        if !out.iter().any(|r| r.number == *n && r.variant == *v) {
            out.push(pr::Row::new(n, v));
        }
    }
    out
}

/// PRE-027: each linked main function of segment `seg` takes the segment's parts.
fn parts(doc: &Document, seg: &Object) -> Result<Vec<Change>, String> {
    let wanted = planning::parts(doc, seg);
    let mut out = Vec::new();
    for id in planning::linked_functions(doc, seg.id) {
        let Some(f) = doc.get(id) else { continue };
        if f.class != crate::function::CLASS || !Function(f).is_main() {
            continue;
        }
        let now = pr::rows(doc, id);
        let rows = synchronised(&now, &wanted);
        if rows != now {
            out.extend(pr::set_rows(doc, id, &rows)?);
        }
    }
    Ok(out)
}

/// Update detailed planning (PRE-024) for segments `ids` and their descendants.
pub fn update(
    doc: &Document,
    ids: &[ObjectId],
    o: &Options,
    c: &Completion,
) -> Result<Vec<Change>, String> {
    if o.place_macros || o.placeholders || o.piping {
        return Err(
            "Placing macros again, placeholder value sets and piping data are not updated yet"
                .into(),
        );
    }
    let mut out = Vec::new();
    for id in with_descendants(doc, ids) {
        let Some(seg) = doc.get(id).filter(|s| s.class == sg::CLASS) else {
            continue;
        };
        if o.device_tags {
            out.extend(device_tags(doc, seg, c));
        }
        if o.parts {
            out.extend(parts(doc, seg)?);
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Session;
    use crate::props::{PropertyRegistry, class};

    const COIL: &str = "electrical_engineering/coils_contacts_and_protective_circuits/coil/coil_2_connection_points/coil_general";

    fn project() -> (Session, ObjectId) {
        let root = Object::new(class::PROJECT);
        let root_id = root.id;
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        s.commit_system("p", vec![Change::Insert(root)]).unwrap();
        let ch = sg::ensure_builtin(&s.doc, root_id);
        s.commit_system("defs", ch).unwrap();
        (s, root_id)
    }

    #[test]
    fn a_changed_superior_location_reaches_the_placed_dts() {
        // PRE-024 acceptance.
        let (mut s, root) = project();
        let c = Completion::default();
        let (area, ch) = sg::new_segment(
            &s.doc,
            root,
            &sg::Basic::StructureSegment.builtin_name(),
            "A1",
        )
        .unwrap();
        s.commit("area", vec![ch]).unwrap();
        s.commit(
            "loc",
            vec![Change::set(
                area,
                sg::component_key(Block::LocationDesignation),
                Value::Text("O1".into()),
            )],
        )
        .unwrap();
        let (po, ch) = sg::new_segment(
            &s.doc,
            area,
            &sg::Basic::PlanningObject.builtin_name(),
            "M1",
        )
        .unwrap();
        s.commit("po", vec![ch]).unwrap();
        s.commit(
            "dt",
            vec![Change::set(
                po,
                sg::component_key(Block::Device),
                Value::Text("M1".into()),
            )],
        )
        .unwrap();
        let tag = planning::device_tag(&s.doc, s.doc.get(po).unwrap(), &c);
        let (f, ch) = crate::function::create(&s.doc, root, COIL, &tag, &c).unwrap();
        s.commit("f", ch).unwrap();
        s.commit("link", vec![planning::link(f, po)]).unwrap();
        assert_eq!(
            s.doc.get(f).unwrap().text(Block::LocationDesignation.key()),
            "O1"
        );
        // The superior location changes.
        s.commit(
            "loc",
            vec![Change::set(
                area,
                sg::component_key(Block::LocationDesignation),
                Value::Text("O2".into()),
            )],
        )
        .unwrap();
        let none = update(&s.doc, &[area], &Options::default(), &c).unwrap();
        assert!(none.is_empty(), "no option, no change");
        let ch = update(
            &s.doc,
            &[area],
            &Options {
                device_tags: true,
                ..Default::default()
            },
            &c,
        )
        .unwrap();
        s.commit("update", ch).unwrap();
        assert_eq!(
            s.doc.get(f).unwrap().text(Block::LocationDesignation.key()),
            "O2"
        );
        assert!(
            update(
                &s.doc,
                &[area],
                &Options {
                    piping: true,
                    ..Default::default()
                },
                &c
            )
            .is_err()
        );
    }

    #[test]
    fn parts_synchronise_keeping_the_functions_order() {
        // PRE-027: only-function rows go, shared keep the function's order, new are added.
        let f = vec![
            pr::Row::new("B", ""),
            pr::Row::new("X", ""),
            pr::Row::new("A", ""),
        ];
        let seg = vec![
            ("A".to_string(), String::new()),
            ("B".to_string(), String::new()),
            ("C".to_string(), String::new()),
        ];
        let numbers: Vec<String> = synchronised(&f, &seg)
            .into_iter()
            .map(|r| r.number)
            .collect();
        assert_eq!(numbers, ["B", "A", "C"]);
    }

    #[test]
    fn a_replaced_part_reaches_the_main_function() {
        // PRE-027 acceptance.
        let (mut s, root) = project();
        let c = Completion::default();
        let (area, ch) = sg::new_segment(
            &s.doc,
            root,
            &sg::Basic::StructureSegment.builtin_name(),
            "A1",
        )
        .unwrap();
        s.commit("area", vec![ch]).unwrap();
        let (po, ch) = sg::new_segment(
            &s.doc,
            area,
            &sg::Basic::PlanningObject.builtin_name(),
            "M1",
        )
        .unwrap();
        s.commit("po", vec![ch]).unwrap();
        let ch = pr::new_references(po, &[pr::Row::new("OLD.1", "")]).unwrap();
        s.commit("part", ch).unwrap();
        let (f, ch) =
            crate::function::create(&s.doc, root, COIL, &[(Block::Device, "M1".into())], &c)
                .unwrap();
        s.commit("f", ch).unwrap();
        s.commit(
            "main",
            vec![Change::set(f, crate::function::MAIN_KEY, Value::Bool(true))],
        )
        .unwrap();
        let ch = planning::assign(&s.doc, po, f).unwrap();
        s.commit("assign", ch).unwrap();
        assert_eq!(pr::rows(&s.doc, f)[0].number, "OLD.1");
        // The part is replaced at the planning object, then synchronised.
        let refs: Vec<ObjectId> = pr::references(&s.doc, po)
            .into_iter()
            .map(|o| o.id)
            .collect();
        let mut ch: Vec<Change> = refs.into_iter().map(Change::Remove).collect();
        ch.extend(pr::new_references(po, &[pr::Row::new("NEW.1", "")]).unwrap());
        s.commit("replace", ch).unwrap();
        let ch = update(
            &s.doc,
            &[po],
            &Options {
                parts: true,
                ..Default::default()
            },
            &c,
        )
        .unwrap();
        s.commit("sync", ch).unwrap();
        let now: Vec<String> = pr::rows(&s.doc, f).into_iter().map(|r| r.number).collect();
        assert_eq!(now, ["NEW.1"]);
    }
}
