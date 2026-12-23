//! Parts on paths (T10.45; spec HWS-008, HWS-010, HWS-011): special components placed on a
//! control point of a bundle, wire or protection, or offset from one along its segment,
//! and taken off again leaving the point; a control point pulled through a clip (onto its
//! clip point) or a clip moved onto a control point; and the bill of materials, where an
//! assembly or device with Break up in bill of materials gives way to its parts.

use crate::command::Change;
use crate::harness_doc as hd;
use crate::harness_library::{self as hl, ItemType};
use crate::harness_navigator as hn;
use crate::harness_part_logic as lg;
use crate::harness_paths as hpa;
use crate::object::{Document, Object, ObjectId};
use crate::parts::Part;
use crate::value::Value;

/// On a special component: the control point it sits on.
pub const ON_POINT_KEY: &str = "harness_placement.on_point";
/// On an assembly or device part: its parts replace it in bills of materials.
pub const BREAK_UP_KEY: &str = "part.harness_break_up_in_bom";
/// On an assembly or device part: derived drawings show its own symbol.
pub const PREFER_SYMBOL_KEY: &str = "part.harness_prefer_assembly_symbol";

fn position(c: &Object) -> [f64; 3] {
    hpa::CP_POSITION_KEYS.map(|k| c.get(k).and_then(Value::as_dec).unwrap_or(0.0))
}

/// The control point special component `o` sits on.
pub fn on_point(o: &Object) -> Option<ObjectId> {
    ObjectId::parse(o.text(ON_POINT_KEY))
}

/// Where along path `path` the point `distance` from control point `cp` lies, towards the
/// next point (`forward`) or the previous one; within that segment only (HWS-008).
fn offset_point(
    doc: &Document,
    path: &Object,
    cp: ObjectId,
    forward: bool,
    distance: f64,
) -> Result<[f64; 3], String> {
    let cps = hpa::control_points(doc, path.id);
    let k = cps
        .iter()
        .position(|c| c.id == cp)
        .ok_or("Choose a control point of the path")?;
    let pts = hpa::points(doc, path);
    // Point k + 1 of the path is control point k.
    let here = pts[k + 1].at;
    let there = if forward { pts[k + 2].at } else { pts[k].at };
    let span = (there - here).length();
    if distance <= 0.0 || distance >= span {
        return Err(format!(
            "The offset must lie within the segment (0 to {span:.1} mm)"
        ));
    }
    let p = here + (there - here) * (distance / span);
    Ok([p.x, p.y, p.z])
}

/// Place a special component (HWS-008): part `part` (the project's copy, a special
/// component) in `document` on control point `cp` of a path, or `offset` (`forward`,
/// distance) from it along its segment on a new control point there.
pub fn place_on_path(
    doc: &Document,
    document: ObjectId,
    part: &Object,
    cp: ObjectId,
    offset: Option<(bool, f64)>,
) -> Result<(ObjectId, Vec<Change>), String> {
    let t = hl::item_type(part)
        .filter(|t| t.is_special_component())
        .ok_or_else(|| format!("{} is no special component", Part(part).number()))?;
    let c = doc
        .get(cp)
        .filter(|c| c.class == hpa::CONTROL_POINT_CLASS)
        .ok_or("Choose a control point")?;
    let path = c.parent.and_then(|p| doc.get(p)).ok_or("No such path")?;
    let mut out = Vec::new();
    let (point, at) = match offset {
        None => (cp, position(c)),
        Some((forward, distance)) => {
            let at = offset_point(doc, path, cp, forward, distance)?;
            let made = hpa::add_control_point(doc, path, at);
            let new = made
                .iter()
                .find_map(|ch| match ch {
                    Change::Insert(o) if o.class == hpa::CONTROL_POINT_CLASS => Some(o.id),
                    _ => None,
                })
                .ok_or("No control point was made")?;
            out.extend(made);
            (new, at)
        }
    };
    let (name, counter) = hn::next_designation(doc, document, t);
    out.extend(counter);
    let (id, placed) = hd::new_placement(
        document,
        Part(part).number(),
        Part(part).variant(),
        t,
        &name,
        at,
    );
    out.push(placed);
    out.push(Change::set(
        id,
        ON_POINT_KEY,
        Value::Text(point.0.to_string()),
    ));
    Ok((id, out))
}

/// Remove special component from bundle (HWS-008): component `id` off its point, moved to
/// `to`; the control point stays on the path.
pub fn remove_from_path(doc: &Document, id: ObjectId, to: [f64; 3]) -> Result<Vec<Change>, String> {
    let o = doc.get(id).ok_or("No such part")?;
    on_point(o).ok_or("The part sits on no path")?;
    let mut out = vec![Change::SetProp {
        id,
        key: ON_POINT_KEY.into(),
        slot: 0,
        value: None,
    }];
    out.extend(
        hd::TRANSFORM_KEYS[..3]
            .iter()
            .zip(to)
            .map(|(k, v)| Change::set(id, k, Value::Dec(v))),
    );
    Ok(out)
}

/// The first clip point of placed leading part `clip` (HWS-010).
fn clip_point(doc: &Document, clip: &Object) -> Result<[f64; 3], String> {
    lg::placed_clip_points(doc, clip)
        .first()
        .map(|(_, p)| *p)
        .ok_or_else(|| format!("{} has no clip point", clip.text(hd::NAME_KEY)))
}

/// Merge control points with a clip (HWS-010): control point `cp` moves onto clip `clip`'s
/// clip point.
pub fn point_onto_clip(
    doc: &Document,
    cp: ObjectId,
    clip: ObjectId,
) -> Result<Vec<Change>, String> {
    doc.get(cp)
        .filter(|c| c.class == hpa::CONTROL_POINT_CLASS)
        .ok_or("Choose a control point")?;
    let at = clip_point(doc, doc.get(clip).ok_or("No such clip")?)?;
    Ok(hpa::CP_POSITION_KEYS
        .iter()
        .zip(at)
        .map(|(k, v)| Change::set(cp, k, Value::Dec(v)))
        .collect())
}

/// The other way round (HWS-010): clip `clip` moves so its clip point lands on control
/// point `cp`.
pub fn clip_onto_point(
    doc: &Document,
    document: ObjectId,
    clip: ObjectId,
    cp: ObjectId,
) -> Result<Vec<Change>, String> {
    let c = doc
        .get(cp)
        .filter(|c| c.class == hpa::CONTROL_POINT_CLASS)
        .ok_or("Choose a control point")?;
    let from = clip_point(doc, doc.get(clip).ok_or("No such clip")?)?;
    let to = position(c);
    crate::harness_manipulate::move_objects(
        doc,
        document,
        &[clip],
        [to[0] - from[0], to[1] - from[1], to[2] - from[2]],
        false,
    )
}

/// A bill of materials line: part number, variant and how many.
#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    pub number: String,
    pub variant: String,
    pub quantity: usize,
}

/// Document `document`'s bill of materials (HWS-011, HWS-019): its placements and
/// non-graphical accessories, as [`bill_of_materials_of`] counts them.
pub fn bill_of_materials(doc: &Document, document: ObjectId) -> Vec<Line> {
    let objects: Vec<&Object> = doc.children(document).collect();
    bill_of_materials_of(doc, &objects)
}

/// The bill of materials of `objects` (HWS-011, HWS-019; HDOC-026 for a drawing's
/// harnesses): each placed part once per placement and each non-graphical accessory, in
/// bills of materials unless suppressed; an assembly or device with Break up in bill of
/// materials is left out and its inserted parts counted instead (those stored in the
/// project are suppressed as their own flags say). Other objects are ignored.
pub fn bill_of_materials_of(doc: &Document, objects: &[&Object]) -> Vec<Line> {
    let mut out: Vec<Line> = Vec::new();
    let mut add = |n: &str, v: &str| match out.iter_mut().find(|l| l.number == n && l.variant == v)
    {
        Some(l) => l.quantity += 1,
        None => out.push(Line {
            number: n.to_string(),
            variant: v.to_string(),
            quantity: 1,
        }),
    };
    for o in objects.iter().filter(|o| o.class == hd::PLACEMENT_CLASS) {
        let (n, v) = (o.text(hd::PART_KEY), o.text(hd::VARIANT_KEY));
        let part = crate::part_reference::stored(doc, n, v);
        let breaks_up = part.is_some_and(|p| {
            matches!(
                hl::item_type(p),
                Some(ItemType::Assembly | ItemType::Device)
            ) && p.get(BREAK_UP_KEY).and_then(Value::as_bool) == Some(true)
        });
        if breaks_up {
            for (_, i) in lg::contents(doc, part.expect("checked").id) {
                let shown = crate::part_reference::stored(doc, &i.number, &i.variant)
                    .is_none_or(crate::harness_part::in_bill_of_materials);
                if shown {
                    add(&i.number, &i.variant);
                }
            }
        } else if part.is_none_or(crate::harness_part::in_bill_of_materials) {
            add(n, v);
        }
    }
    // HWS-019: non-graphical accessories count as their parts.
    for a in objects
        .iter()
        .filter(|o| o.class == crate::harness_accessories::CLASS)
    {
        let (n, v) = (
            a.text(crate::harness_accessories::PART_KEY),
            a.text(crate::harness_accessories::VARIANT_KEY),
        );
        if crate::part_reference::stored(doc, n, v)
            .is_none_or(crate::harness_part::in_bill_of_materials)
        {
            add(n, v);
        }
    }
    out.sort_by(|a, b| (&a.number, &a.variant).cmp(&(&b.number, &b.variant)));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::apply_raw;
    use crate::harness_paths::{Draft, End, PathKind};
    use seized_geom::harness_path::Interpolation;

    /// A project document with parts FUSE, CLIP (a clip point 10 above its origin), C, an
    /// assembly ASM holding two C and a fuse, and bundle B1 from 0 through 100 to 200.
    fn fixture() -> (Document, ObjectId, ObjectId) {
        let mut doc = Document::new();
        let root = Object::new(crate::props::class::PROJECT);
        let mut store = Object::new(crate::parts::DATABASE_CLASS);
        store.parent = Some(root.id);
        let sid = store.id;
        doc.insert(root);
        doc.insert(store);
        let d = Object::new(crate::harness_project::DOCUMENT_CLASS);
        let document = d.id;
        doc.insert(d);
        let mut part = |n: &str, t: ItemType| {
            let mut p = Object::new(crate::parts::CLASS);
            p.parent = Some(sid);
            p.props
                .insert_raw(crate::parts::NUMBER_KEY, 0, Value::Text(n.into()));
            p.props
                .insert_raw(hl::TYPE_KEY, 0, Value::Text(t.key().into()));
            let id = p.id;
            doc.insert(p);
            id
        };
        part("FUSE", ItemType::Fuse);
        let clip = part("CLIP", ItemType::Clip);
        part("C", ItemType::Connector);
        let asm = part("ASM", ItemType::Assembly);
        let at = seized_geom::primitives::Placement {
            t: seized_geom::view3d::v3(0.0, 0.0, 10.0),
            ..Default::default()
        };
        let (_, cs) = crate::harness_window3d::add_aux(
            &doc,
            clip,
            &seized_geom::design::Aux::ClipPoint {
                radius: 5.0,
                max_bundle: 20.0,
                min_bundle: 1.0,
            },
            &at,
            "CP1",
        )
        .unwrap();
        apply_raw(&mut doc, cs);
        for n in ["C", "C", "FUSE"] {
            let mut o = Object::new(crate::harness_window3d::CLASS);
            o.parent = Some(asm);
            let i = lg::Insert {
                number: n.into(),
                variant: String::new(),
                graphical: true,
                length: None,
            };
            o.props.insert_raw(
                lg::INSERT_KEY,
                0,
                Value::Text(serde_json::to_string(&i).unwrap()),
            );
            doc.insert(o);
        }
        let mut dr = Draft::new(PathKind::Bundle, Interpolation::Spline);
        dr.start = Some(End::Free([0.0; 3]));
        dr.points = vec![[100.0, 0.0, 0.0]];
        let (b, cs) = hpa::finish(&doc, document, &dr, End::Free([200.0, 0.0, 0.0]), None).unwrap();
        apply_raw(&mut doc, cs);
        (doc, document, b)
    }

    fn stored<'a>(doc: &'a Document, n: &str) -> &'a Object {
        crate::part_reference::stored(doc, n, "").unwrap()
    }

    #[test]
    fn a_fuse_offset_50_mm_from_a_point_and_removed_leaves_a_control_point() {
        let (mut doc, document, b) = fixture();
        let cp = hpa::control_points(&doc, b)[0].id;
        // Only special components; within the segment.
        assert!(place_on_path(&doc, document, stored(&doc, "C"), cp, None).is_err());
        assert!(
            place_on_path(
                &doc,
                document,
                stored(&doc, "FUSE"),
                cp,
                Some((true, 150.0))
            )
            .is_err()
        );
        // HWS-008 AC: 50 mm on towards the end.
        let (fuse, cs) =
            place_on_path(&doc, document, stored(&doc, "FUSE"), cp, Some((true, 50.0))).unwrap();
        apply_raw(&mut doc, cs);
        assert_eq!(hd::position(doc.get(fuse).unwrap()), [150.0, 0.0, 0.0]);
        let point = on_point(doc.get(fuse).unwrap()).unwrap();
        assert_eq!(hpa::control_points(&doc, b).len(), 2);
        // Removed and moved off: its control point stays on the bundle.
        let cs = remove_from_path(&doc, fuse, [150.0, 80.0, 0.0]).unwrap();
        apply_raw(&mut doc, cs);
        assert!(on_point(doc.get(fuse).unwrap()).is_none());
        assert_eq!(hd::position(doc.get(fuse).unwrap()), [150.0, 80.0, 0.0]);
        assert!(doc.get(point).is_some());
        assert_eq!(hpa::control_points(&doc, b).len(), 2);
    }

    #[test]
    fn a_bundle_point_merged_with_a_clip_and_a_clip_onto_a_point() {
        let (mut doc, document, b) = fixture();
        let (clip, c) = hd::new_placement(
            document,
            "CLIP",
            "",
            ItemType::Clip,
            "CL1",
            [50.0, 50.0, 0.0],
        );
        apply_raw(&mut doc, vec![c]);
        let cp = hpa::control_points(&doc, b)[0].id;
        // HWS-010 AC: the control point sits on the clip point.
        let cs = point_onto_clip(&doc, cp, clip).unwrap();
        apply_raw(&mut doc, cs);
        assert_eq!(position(doc.get(cp).unwrap()), [50.0, 50.0, 10.0]);
        // The other way: the clip moves so its clip point is on the point.
        let cs = hpa::CP_POSITION_KEYS
            .iter()
            .zip([100.0, 0.0, 0.0])
            .map(|(k, v)| Change::set(cp, k, Value::Dec(v)))
            .collect();
        apply_raw(&mut doc, cs);
        let cs = clip_onto_point(&doc, document, clip, cp).unwrap();
        apply_raw(&mut doc, cs);
        assert_eq!(hd::position(doc.get(clip).unwrap()), [100.0, 0.0, -10.0]);
        assert!(point_onto_clip(&doc, cp, b).is_err());
        // HLIB-052: the clip takes 1 to 20 mm; a thicker bundle through it is a task.
        let limits = |doc: &mut Document, d: f64| {
            let c = Change::set(b, hpa::DIAMETER_KEY, Value::Dec(d));
            apply_raw(doc, vec![c]);
            let cs = crate::harness_tasks::process(&crate::harness_tasks::Context {
                doc,
                document,
                load: &|_| None,
            });
            apply_raw(doc, cs);
            crate::harness_tasks::tasks(doc, document)
                .into_iter()
                .map(crate::harness_tasks::text)
                .filter(|t| t.contains("mm across where"))
                .collect::<Vec<_>>()
        };
        assert!(limits(&mut doc, 12.0).is_empty());
        let found = limits(&mut doc, 25.0);
        assert_eq!(found.len(), 1);
        assert!(found[0].contains("25 mm across where CL1 takes ≤ 20 mm"));
        assert_eq!(limits(&mut doc, 0.5).len(), 1);
    }

    #[test]
    fn with_break_up_an_assemblys_parts_replace_it_in_the_bill_of_materials() {
        let (mut doc, document, _) = fixture();
        let (_, c) = hd::new_placement(document, "ASM", "", ItemType::Assembly, "A1", [0.0; 3]);
        apply_raw(&mut doc, vec![c]);
        let lines = |doc: &Document| {
            bill_of_materials(doc, document)
                .into_iter()
                .map(|l| (l.number, l.quantity))
                .collect::<Vec<_>>()
        };
        assert_eq!(lines(&doc), vec![("ASM".to_string(), 1)]);
        // HWS-011 AC: with break up on, its parts replace it; a suppressed one stays out.
        let asm = stored(&doc, "ASM").id;
        let fuse = stored(&doc, "FUSE").id;
        apply_raw(
            &mut doc,
            vec![
                Change::set(asm, BREAK_UP_KEY, Value::Bool(true)),
                Change::set(
                    fuse,
                    "part.suppress_in_bill_of_materials",
                    Value::Bool(true),
                ),
            ],
        );
        assert_eq!(lines(&doc), vec![("C".to_string(), 2)]);
    }
}
