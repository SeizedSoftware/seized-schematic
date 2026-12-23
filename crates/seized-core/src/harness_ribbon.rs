//! Ribbon cables in 3D documents (T10.44; spec HWS-005): a ribbon cable connects only to
//! ribbon grouped pins; its control points are straight, simply folded (up or down) or
//! double-folded (up or down, to the left or right); at a control point some of its wires
//! branch off to another connectable object, unless it carries mapped objects.

use crate::command::Change;
use crate::harness_cable_map as cm;
use crate::harness_cable_place as cp;
use crate::harness_doc as hd;
use crate::harness_library::{self as hl, ItemType};
use crate::harness_paths::{self as hpa, End, EndSide};
use crate::harness_pins as pn;
use crate::harness_routing::{self as hr, Segment};
use crate::object::{Document, Object, ObjectId};
use crate::value::Value;

/// A ribbon cable control point's fold (HWS-005).
pub const FOLD_KEY: &str = "harness_control_point.fold";
/// A branch: the ribbon cable it branches from, and the control point where.
pub const BRANCH_OF_KEY: &str = "harness_path.branch_of";
pub const BRANCH_AT_KEY: &str = "harness_path.branch_at";

/// How a ribbon cable runs through a control point (HWS-005).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Fold {
    #[default]
    Straight,
    Simple {
        up: bool,
    },
    Double {
        up: bool,
        left: bool,
    },
}

impl Fold {
    pub const ALL: [Fold; 7] = [
        Fold::Straight,
        Fold::Simple { up: true },
        Fold::Simple { up: false },
        Fold::Double {
            up: true,
            left: true,
        },
        Fold::Double {
            up: true,
            left: false,
        },
        Fold::Double {
            up: false,
            left: true,
        },
        Fold::Double {
            up: false,
            left: false,
        },
    ];

    pub fn key(self) -> &'static str {
        match self {
            Fold::Straight => "straight",
            Fold::Simple { up: true } => "simple_up",
            Fold::Simple { up: false } => "simple_down",
            Fold::Double {
                up: true,
                left: true,
            } => "double_up_left",
            Fold::Double {
                up: true,
                left: false,
            } => "double_up_right",
            Fold::Double {
                up: false,
                left: true,
            } => "double_down_left",
            Fold::Double {
                up: false,
                left: false,
            } => "double_down_right",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Fold::Straight => "Straight",
            Fold::Simple { up: true } => "Folded upwards",
            Fold::Simple { up: false } => "Folded downwards",
            Fold::Double {
                up: true,
                left: true,
            } => "Double-folded upwards, left",
            Fold::Double {
                up: true,
                left: false,
            } => "Double-folded upwards, right",
            Fold::Double {
                up: false,
                left: true,
            } => "Double-folded downwards, left",
            Fold::Double {
                up: false,
                left: false,
            } => "Double-folded downwards, right",
        }
    }

    pub fn of(o: &Object) -> Fold {
        Fold::ALL
            .into_iter()
            .find(|f| f.key() == o.text(FOLD_KEY))
            .unwrap_or_default()
    }
}

/// Whether path `o` is a ribbon cable (its part one).
pub fn is_ribbon(doc: &Document, o: &Object) -> bool {
    crate::part_reference::stored(doc, o.text(hpa::PART_KEY), o.text(hpa::VARIANT_KEY))
        .and_then(hl::item_type)
        == Some(ItemType::RibbonCable)
}

/// The change folding control point `point` of a ribbon cable (HWS-005).
pub fn set_fold(doc: &Document, point: ObjectId, fold: Fold) -> Result<Change, String> {
    let c = doc
        .get(point)
        .filter(|c| c.class == hpa::CONTROL_POINT_CLASS)
        .ok_or("Choose a control point")?;
    let path = c.parent.and_then(|p| doc.get(p)).ok_or("No such path")?;
    if !is_ribbon(doc, path) {
        return Err("Only a ribbon cable's points fold".into());
    }
    Ok(Change::set(point, FOLD_KEY, Value::Text(fold.key().into())))
}

/// Whether a ribbon cable end may go onto pin `pin` (HWS-005): a ribbon grouped pin only.
pub fn takes(doc: &Document, pin: ObjectId) -> bool {
    doc.get(pin)
        .is_some_and(|p| pn::kind(p) == pn::PinKind::RibbonGrouped)
}

/// Branch (HWS-005): the last `wires` wires of ribbon cable `ribbon` leave it at its control
/// point `point` along a new branch, free at the point until connected to another object.
/// Refused for a ribbon cable carrying mapped objects, and for all or none of its wires.
pub fn branch(
    doc: &Document,
    document: ObjectId,
    ribbon: ObjectId,
    point: ObjectId,
    wires: usize,
) -> Result<(ObjectId, Vec<Change>), String> {
    let r = doc.get(ribbon).ok_or("No such ribbon cable")?;
    if !is_ribbon(doc, r) {
        return Err("Only ribbon cables branch this way".into());
    }
    let part = crate::part_reference::stored(doc, r.text(hpa::PART_KEY), r.text(hpa::VARIANT_KEY))
        .ok_or("The ribbon cable is not in the project")?;
    if [EndSide::A, EndSide::B]
        .iter()
        .any(|s| cm::end_object(part, *s).is_some())
    {
        return Err("A ribbon cable with mapped objects cannot be branched".into());
    }
    let cps = hpa::control_points(doc, ribbon);
    let k = cps
        .iter()
        .position(|c| c.id == point)
        .ok_or("Choose a control point of the ribbon cable")?;
    let content: Vec<&Object> = cp::content(doc, document, ribbon)
        .into_iter()
        .filter(|o| o.text(hd::PATH_KIND_KEY) == "wire")
        .collect();
    if wires == 0 || wires >= content.len() {
        return Err(format!(
            "A branch takes 1 to {} of the wires",
            content.len().saturating_sub(1)
        ));
    }
    let at: [f64; 3] =
        hpa::CP_POSITION_KEYS.map(|key| cps[k].get(key).and_then(Value::as_dec).unwrap_or(0.0));
    let mut b = Object::new(hd::PATH_CLASS);
    b.parent = Some(document);
    for (key, v) in [
        (hd::PATH_KIND_KEY, "cable".to_string()),
        (hd::NAME_KEY, format!("{}.B", r.text(hd::NAME_KEY))),
        (BRANCH_OF_KEY, ribbon.0.to_string()),
        (BRANCH_AT_KEY, point.0.to_string()),
        (cp::CABLE_KEY, ribbon.0.to_string()),
    ] {
        b.props.insert_raw(key, 0, Value::Text(v));
    }
    let id = b.id;
    let mut out = vec![Change::Insert(b)];
    out.extend(hpa::end_changes(id, EndSide::A, End::Free(at)));
    out.extend(hpa::end_changes(id, EndSide::B, End::Free(at)));
    // The branch's wires: through the ribbon up to the point, then the branch.
    let mut route: Vec<Segment> = (0..=k)
        .map(|index| Segment {
            organizer: ribbon,
            index,
        })
        .collect();
    route.push(Segment {
        organizer: id,
        index: 0,
    });
    for w in &content[content.len() - wires..] {
        out.push(hr::set_routed(w.id, &route));
        out.extend(hpa::end_changes(w.id, EndSide::B, End::Free(at)));
    }
    Ok((id, out))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::apply_raw;
    use crate::harness_cable::{self as hc, Node};

    fn obj(
        doc: &mut Document,
        parent: Option<ObjectId>,
        class: &str,
        props: &[(&str, Value)],
    ) -> ObjectId {
        let mut o = Object::new(class);
        o.parent = parent;
        for (k, v) in props {
            o.props.insert_raw(k, 0, v.clone());
        }
        let id = o.id;
        doc.insert(o);
        id
    }

    /// A project with ribbon cable RIB (three wires) and connectors R (a ribbon grouped
    /// pin) and G (a plain grouped pin), placed: R twice, G once.
    fn fixture() -> (Document, ObjectId, [ObjectId; 3], ObjectId) {
        let mut doc = Document::new();
        let root = obj(&mut doc, None, crate::props::class::PROJECT, &[]);
        let document = obj(&mut doc, None, crate::harness_project::DOCUMENT_CLASS, &[]);
        let store = obj(&mut doc, Some(root), crate::parts::DATABASE_CLASS, &[]);
        let part = |doc: &mut Document, n: &str, t: ItemType| {
            obj(
                doc,
                Some(store),
                crate::parts::CLASS,
                &[
                    (crate::parts::NUMBER_KEY, Value::Text(n.into())),
                    (hl::TYPE_KEY, Value::Text(t.key().into())),
                ],
            )
        };
        let rib = part(&mut doc, "RIB", ItemType::RibbonCable);
        let jacket = obj(
            &mut doc,
            Some(rib),
            hc::NODE_CLASS,
            &[(hc::NODE_KIND_KEY, Value::Text(Node::Insulator.key().into()))],
        );
        for (k, n) in ["1", "2", "3"].iter().enumerate() {
            obj(
                &mut doc,
                Some(jacket),
                hc::NODE_CLASS,
                &[
                    (hc::NODE_KIND_KEY, Value::Text(Node::Wire.key().into())),
                    (hc::NODE_NAME_KEY, Value::Text(format!("w{n}"))),
                    (hc::NODE_ORDER_KEY, Value::Int(k as i64)),
                ],
            );
        }
        for (n, kind) in [("R", "ribbon_grouped"), ("G", "grouped")] {
            let p = part(&mut doc, n, ItemType::Connector);
            obj(
                &mut doc,
                Some(p),
                pn::PIN_CLASS,
                &[(pn::PIN_KIND_KEY, Value::Text(kind.into()))],
            );
        }
        let mut placed = Vec::new();
        for (n, x) in [("R", 300.0), ("R", 200.0), ("G", 0.0)] {
            let (id, c) =
                hd::new_placement(document, n, "", ItemType::Connector, n, [x, 100.0, 0.0]);
            apply_raw(&mut doc, vec![c]);
            placed.push(id);
        }
        (doc, document, [placed[0], placed[1], placed[2]], rib)
    }

    fn group(doc: &Document, placement: ObjectId) -> ObjectId {
        let p = doc.get(placement).unwrap();
        let part = crate::part_reference::stored(doc, p.text(hd::PART_KEY), "").unwrap();
        pn::top_pins(doc, part.id)[0].id
    }

    #[test]
    fn a_ribbon_with_a_double_fold_and_a_branch_to_a_second_connector() {
        let (mut doc, document, [r1, r2, g], rib) = fixture();
        let (ribbon, cs) = cp::place(
            &doc,
            document,
            "RIB",
            "",
            End::Free([0.0; 3]),
            &[[100.0, 0.0, 0.0]],
            End::Free([300.0, 0.0, 0.0]),
            false,
        )
        .unwrap();
        apply_raw(&mut doc, cs);
        let point = hpa::control_points(&doc, ribbon)[0].id;
        // HWS-005 AC: one double-folded point.
        let fold = Fold::Double {
            up: true,
            left: false,
        };
        let c = set_fold(&doc, point, fold).unwrap();
        apply_raw(&mut doc, vec![c]);
        assert_eq!(Fold::of(doc.get(point).unwrap()), fold);
        // A branch of one wire at that point, to the second connector.
        assert!(branch(&doc, document, ribbon, point, 3).is_err());
        let (b, cs) = branch(&doc, document, ribbon, point, 1).unwrap();
        apply_raw(&mut doc, cs);
        // A ribbon cable goes onto ribbon grouped pins only.
        assert!(cp::attach(&doc, document, ribbon, EndSide::B, g, group(&doc, g)).is_err());
        let cs = cp::attach(&doc, document, ribbon, EndSide::B, r1, group(&doc, r1)).unwrap();
        apply_raw(&mut doc, cs);
        let cs = cp::attach(&doc, document, b, EndSide::B, r2, group(&doc, r2)).unwrap();
        apply_raw(&mut doc, cs);
        let on = |doc: &Document, placement: ObjectId| {
            cp::content(doc, document, ribbon)
                .iter()
                .filter(|w| w.text(hd::PATH_KIND_KEY) == "wire")
                .filter(|w| matches!(hpa::end(w, EndSide::B), End::Pin { placement: p, .. } if p == placement))
                .count()
        };
        assert_eq!((on(&doc, r1), on(&doc, r2)), (2, 1));
        // The main end left the branch where it was attached.
        assert!(
            matches!(hpa::end(doc.get(b).unwrap(), EndSide::B), End::Pin { placement, .. } if placement == r2)
        );
        // HWS-005 AC: branching a ribbon cable that carries mapped objects is refused.
        apply_raw(
            &mut doc,
            vec![Change::set(rib, cm::END_KEYS[0], Value::Text("R".into()))],
        );
        assert!(branch(&doc, document, ribbon, point, 1).is_err());
    }
}
