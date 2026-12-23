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
use crate::planning_place as place;
use crate::segments as sg;
use crate::value::Value;

/// What Update detailed planning does (PRE-024): each option off leaves its objects alone.
/// Placing the macros again and the value sets of their placeholder objects read macro
/// files, so the program does those two; [`update`] does the rest.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Options {
    pub place_macros: bool,
    pub device_tags: bool,
    pub placeholders: bool,
    pub piping: bool,
    pub parts: bool,
    pub overwrites: Overwrites,
}

/// The project's device settings for synchronising (DEV-060), applied to the reference data
/// of parts on both sides (PRE-027): an empty value at the segment clears the function's; a
/// filled one fills the function's empty one. A filled value always replaces a filled one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Overwrites {
    pub empty: bool,
    pub filled: bool,
}

impl Default for Overwrites {
    fn default() -> Overwrites {
        Overwrites {
            empty: false,
            filled: true,
        }
    }
}

impl Overwrites {
    /// `f` with the reference data of its segment's row `s`.
    fn onto(self, f: &pr::Row, s: &pr::Row) -> pr::Row {
        let mut out = s.clone();
        if s.source.is_empty() && !self.empty || f.source.is_empty() && !self.filled {
            out.source.clone_from(&f.source);
        }
        if !self.filled {
            out.data.retain(|k, _| f.data.contains_key(k));
        }
        if !self.empty {
            for (k, v) in &f.data {
                out.data.entry(k.clone()).or_insert_with(|| v.clone());
            }
        }
        out
    }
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

/// PRE-024: the functions without a segment on devices linked to `seg` that have one main
/// function only, linked to it as well: a contactor's contacts, the single-line view of a
/// motor.
fn link_devices(doc: &Document, seg: &Object, c: &Completion) -> Vec<Change> {
    let mut out: Vec<Change> = Vec::new();
    for id in planning::linked_functions(doc, seg.id) {
        let device: Vec<&Object> = crate::function::device_of(doc, id, c)
            .into_iter()
            .filter_map(|f| doc.get(f))
            .collect();
        if device.iter().filter(|f| Function(f).is_main()).count() != 1 {
            continue;
        }
        for f in device {
            let change = planning::link(f.id, seg.id);
            if planning::linked_segment(f).is_none() && !out.contains(&change) {
                out.push(change);
            }
        }
    }
    out
}

/// PRE-024 device tags: each function linked to segment `seg` takes the segment's DT again,
/// a linked structure box its structure identifiers; a number the online numbering gave
/// stays. Placed PLC connection points take their address's symbolic address.
fn device_tags(doc: &Document, seg: &Object, c: &Completion) -> Vec<Change> {
    let mut out = Vec::new();
    let fixed = place::fixed_device(doc, seg, c);
    let linked = doc
        .iter()
        .filter(|o| place::assignable(o) && planning::linked_segment(o) == Some(seg.id));
    for f in linked {
        let item = f.text(place::ITEM_KEY).parse().ok().map(ObjectId);
        let row = item
            .and_then(|i| doc.get(i))
            .filter(|o| o.class == planning::PLC_CLASS);
        if let Some(row) = row {
            for (k, v) in place::plc_data(doc, row) {
                if k == crate::plc::SYMBOLIC_ADDRESS_KEY && f.text(k) != v {
                    out.push(Change::set(f.id, k, Value::Text(v)));
                }
            }
            continue;
        }
        if crate::placement3d::is_item(f) {
            continue;
        }
        let page = f
            .parent
            .and_then(|p| doc.get(p))
            .filter(|p| p.class == crate::props::class::PAGE);
        let keeps_device = f.class == crate::boxes::STRUCTURE_BOX_CLASS || !fixed;
        for (b, want) in place::device_tag(doc, seg, page, "", "", c) {
            if (b == Block::Device && keeps_device) || f.text(b.key()) == want {
                continue;
            }
            out.push(Change::set(f.id, b.key(), Value::Text(want)));
        }
    }
    out
}

/// `changes` with the new DTs of the functions linked to the segments they move below others
/// (PRE-028), in the tree or by their boxes.
pub fn with_moved_tags(doc: &Document, changes: Vec<Change>, c: &Completion) -> Vec<Change> {
    let moved: Vec<ObjectId> = changes
        .iter()
        .filter(|c| matches!(c, Change::SetParent { .. }))
        .map(Change::target)
        .filter(|id| doc.get(*id).is_some_and(|o| o.class == sg::CLASS))
        .collect();
    if moved.is_empty() {
        return changes;
    }
    let mut draft = crate::draft::Draft::new(doc);
    draft.apply(changes);
    for id in with_descendants(draft.doc(), &moved) {
        let tags = draft
            .doc()
            .get(id)
            .filter(|s| s.class == sg::CLASS)
            .map(|seg| device_tags(draft.doc(), seg, c));
        draft.apply(tags.unwrap_or_default());
    }
    draft.into_changes()
}

/// The part rows synchronised (PRE-027): the function's rows that are also the segment's
/// in the function's order, with the segment's reference data, then the segment's others in
/// the segment's order; rows only on the function are dropped.
pub fn synchronised(function: &[pr::Row], segment: &[pr::Row], o: Overwrites) -> Vec<pr::Row> {
    let same = |a: &pr::Row, b: &pr::Row| a.number == b.number && a.variant == b.variant;
    let mut out: Vec<pr::Row> = function
        .iter()
        .filter_map(|r| Some(o.onto(r, segment.iter().find(|s| same(r, s))?)))
        .collect();
    for s in segment {
        if !out.iter().any(|r| same(r, s)) {
            out.push(s.clone());
        }
    }
    out
}

/// The changes giving function `f` the parts `segment` of its segment (PRE-027). Device
/// protection does not stop it: it keeps parts from being changed by hand.
pub fn synchronise(
    doc: &Document,
    f: ObjectId,
    segment: &[pr::Row],
    o: Overwrites,
) -> Result<Vec<Change>, String> {
    let now = pr::rows(doc, f);
    let rows = synchronised(&now, segment, o);
    if rows == now {
        return Ok(Vec::new());
    }
    let mut out: Vec<Change> = pr::references(doc, f)
        .iter()
        .map(|r| Change::Remove(r.id))
        .collect();
    out.extend(pr::new_references(f, &rows)?);
    Ok(out)
}

/// PRE-027: each linked main function of segment `seg` takes the segment's parts; a segment
/// without parts leaves them.
fn parts(doc: &Document, seg: &Object, o: Overwrites) -> Result<Vec<Change>, String> {
    let wanted = pr::rows(doc, seg.id);
    let mut out = Vec::new();
    if wanted.is_empty() {
        return Ok(out);
    }
    for id in planning::linked_functions(doc, seg.id) {
        let main = doc
            .get(id)
            .is_some_and(|f| Function(f).is_main() && !crate::placement3d::is_item(f));
        if main {
            out.extend(synchronise(doc, id, &wanted, o)?);
        }
    }
    Ok(out)
}

/// PRE-024, PRE-048 piping data: the piping definition points of piping planning object
/// `seg` that give a pipe class or a substance take its data again, where none does the
/// graphically first of them; the functions along their pipings and the linked functions
/// its pipe class.
pub fn piping_data(doc: &Document, seg: &Object) -> Vec<Change> {
    use crate::piping as pp;
    if sg::basic_of(doc, seg) != Some(sg::Basic::PipingPlanningObject) {
        return Vec::new();
    }
    let of = seg.id.to_string();
    let all: Vec<&Object> = doc
        .of_class(pp::CLASS)
        .filter(|p| p.text(pp::PLANNING_OBJECT_KEY) == of)
        .collect();
    let defines = |p: &&&Object| {
        [pp::PIPE_CLASS_KEY, pp::SUBSTANCE_KEY]
            .iter()
            .any(|k| !p.text(k).trim().is_empty())
    };
    let mut points: Vec<&Object> = all.iter().filter(defines).copied().collect();
    if points.is_empty() {
        points.extend(pp::graphically_first(doc, &all));
    }
    let mut functions: Vec<&Object> = doc
        .of_class(crate::function::CLASS)
        .filter(|f| planning::linked_segment(f) == Some(seg.id))
        .collect();
    let on: std::collections::BTreeSet<String> = all.iter().map(|p| p.id.to_string()).collect();
    for c in crate::connection::connections(doc) {
        if !on.contains(c.0.text(pp::PDP_KEY)) {
            continue;
        }
        for e in [c.source(), c.target()].into_iter().flatten() {
            functions.extend(
                doc.get(e.function)
                    .filter(|f| f.class == crate::function::CLASS),
            );
        }
    }
    functions.sort_by_key(|f| f.id);
    functions.dedup_by_key(|f| f.id);
    let points = points.into_iter().map(|p| (p, &pp::PLANNED_KEYS[..]));
    let functions = functions
        .into_iter()
        .map(|f| (f, &[pp::PIPE_CLASS_KEY][..]));
    points
        .chain(functions)
        .flat_map(|(o, keys)| keys.iter().map(move |k| (o, *k)))
        .map(|(o, k)| (o, k, pp::planned(seg, k)))
        .filter(|(o, k, v)| o.get(k) != v.as_ref())
        .map(|(o, k, value)| Change::SetProp {
            id: o.id,
            key: k.into(),
            slot: 0,
            value,
        })
        .collect()
}

/// Update detailed planning (PRE-024) for segments `ids` and their descendants: device tags
/// and symbolic addresses, piping data and parts, as `o` says.
pub fn update(
    doc: &Document,
    ids: &[ObjectId],
    o: &Options,
    c: &Completion,
) -> Result<Vec<Change>, String> {
    let mut draft = crate::draft::Draft::new(doc);
    for id in with_descendants(doc, ids) {
        let Some(seg) = doc.get(id).filter(|s| s.class == sg::CLASS) else {
            continue;
        };
        if o.device_tags {
            let links = link_devices(draft.doc(), seg, c);
            draft.apply(links);
            let tags = device_tags(draft.doc(), seg, c);
            draft.apply(tags);
        }
        if o.piping {
            draft.apply(piping_data(doc, seg));
        }
        if o.parts {
            let changes = parts(draft.doc(), seg, o.overwrites)?;
            draft.apply(changes);
        }
    }
    Ok(draft.changes(doc))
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
        let tag = place::device_tag(&s.doc, s.doc.get(po).unwrap(), None, "", "", &c);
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
        // PRE-028: moved to another area it is numbered again.
        let kind = sg::Basic::StructureSegment.builtin_name();
        let (other, ch) = sg::new_segment(&s.doc, root, &kind, "A2").unwrap();
        s.commit("other", vec![ch]).unwrap();
        let key = sg::component_key(Block::LocationDesignation);
        let to = Change::set(other, key, Value::Text("O3".into()));
        s.commit("loc", vec![to]).unwrap();
        let ch = crate::segment_tree::move_to(&s.doc, &[po], other).unwrap();
        s.commit("move", with_moved_tags(&s.doc, ch, &c)).unwrap();
        assert_eq!(
            s.doc.get(f).unwrap().text(Block::LocationDesignation.key()),
            "O3"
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
        let seg = ["A", "B", "C"].map(|n| pr::Row::new(n, ""));
        let numbers: Vec<String> = synchronised(&f, &seg, Overwrites::default())
            .into_iter()
            .map(|r| r.number)
            .collect();
        assert_eq!(numbers, ["B", "A", "C"]);
        // The reference data of a part on both follows the project's device settings.
        let data = |pairs: &[(&str, &str)]| pr::Row {
            data: pairs
                .iter()
                .map(|(k, v)| (k.to_string(), Value::Text(v.to_string())))
                .collect(),
            ..pr::Row::new("A", "")
        };
        let f = [data(&[("both", "f"), ("function", "f")])];
        let seg = [data(&[("both", "s"), ("segment", "s")])];
        for (empty, filled, want) in [
            (false, true, &["both=s", "function=f", "segment=s"][..]),
            (true, true, &["both=s", "segment=s"]),
            (false, false, &["both=s", "function=f"]),
        ] {
            let got: Vec<String> = synchronised(&f, &seg, Overwrites { empty, filled })[0]
                .data
                .iter()
                .map(|(k, v)| format!("{k}={}", v.as_text().unwrap()))
                .collect();
            assert_eq!(got, want, "{empty} {filled}");
        }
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
        let ch = place::assign(&s.doc, place::Item::segment(po), f).unwrap();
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

    #[test]
    fn an_update_links_the_rest_of_a_device_and_renews_plc_addresses() {
        // PRE-024: a coil's contact without a reference is linked with the coil; the
        // symbolic address of a placed point follows its row; options off change nothing.
        let (mut s, root) = project();
        let c = Completion::default();
        let kind = sg::Basic::PlanningObject.builtin_name();
        let area = sg::Basic::StructureSegment.builtin_name();
        let (area, ch) = sg::new_segment(&s.doc, root, &area, "A").unwrap();
        s.commit("area", vec![ch]).unwrap();
        let (po, ch) = sg::new_segment(&s.doc, area, &kind, "K1").unwrap();
        s.commit("po", vec![ch]).unwrap();
        let tag = [(Block::Device, "K1".to_string())];
        let mut ids = Vec::new();
        for main in [true, false] {
            let (f, ch) = crate::function::create(&s.doc, root, COIL, &tag, &c).unwrap();
            s.commit("f", ch).unwrap();
            s.commit(
                "main",
                vec![Change::set(f, crate::function::MAIN_KEY, Value::Bool(main))],
            )
            .unwrap();
            ids.push(f);
        }
        let ch = place::assign(&s.doc, place::Item::segment(po), ids[0]).unwrap();
        s.commit("assign", ch).unwrap();
        let (row, ch) = planning::new_plc_row(&s.doc, po, None).unwrap();
        s.commit("row", vec![ch]).unwrap();
        s.commit(
            "input",
            vec![
                Change::set(
                    row,
                    planning::DIRECTION_KEY,
                    Value::Int(planning::DIRECTION_INPUT),
                ),
                Change::set(
                    row,
                    planning::SYMBOLIC_COMPONENT_KEY,
                    Value::Text("I1".into()),
                ),
            ],
        )
        .unwrap();
        let item = place::Item {
            segment: po,
            part: Some(row),
        };
        let (points, ch) =
            place::functions(&s.doc, root, &[item], place::Target::default(), &c).unwrap();
        s.commit("point", ch).unwrap();
        let address = |s: &Session| {
            let p = s.doc.get(points[0]).unwrap();
            p.text(crate::plc::SYMBOLIC_ADDRESS_KEY).to_string()
        };
        assert_eq!(address(&s), "I1");
        s.commit(
            "component",
            vec![Change::set(
                area,
                planning::SEGMENT_SYMBOLIC_KEY,
                Value::Text("HK1".into()),
            )],
        )
        .unwrap();
        let none = update(&s.doc, &[area], &Options::default(), &c).unwrap();
        assert!(none.is_empty(), "no option on: {none:?}");
        let o = Options {
            device_tags: true,
            ..Default::default()
        };
        let ch = update(&s.doc, &[area], &o, &c).unwrap();
        s.commit("update", ch).unwrap();
        assert_eq!(address(&s), "HK1I1");
        let contact = s.doc.get(ids[1]).unwrap();
        assert_eq!(planning::linked_segment(contact), Some(po));
        assert!(update(&s.doc, &[area], &o, &c).unwrap().is_empty());
    }
}
