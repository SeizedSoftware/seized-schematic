//! Enclosure weight and engraving texts (T8.28, ADR-0142; spec MFG-045, AUTO-036, API-053~):
//! each enclosure's total weight from its parts, length-variable items and routed connections,
//! the two weight checks, and the engraving text of a cable from its ends' device tags.

use crate::command::Change;
use crate::mechanics3d as m3;
use crate::object::{Document, Object, ObjectId};
use crate::placement3d as p3;
use crate::thermal::number;
use crate::value::Value;
use seized_geom::view3d::{Vec3, v3};

/// On an enclosure placement: its total weight (kg).
pub const TOTAL_KEY: &str = "total_weight";
/// The part's weight (kg), filled from "weight" when the parts database is saved.
pub const PART_WEIGHT_FULL_KEY: &str = "part.weight_full";
pub const PART_WEIGHT_KEY: &str = "part.weight";
/// The part's weight per length (kg/m).
pub const PART_WEIGHT_LENGTH_KEY: &str = "part.weight_length";

/// The enclosures of the project.
pub fn enclosures(doc: &Document) -> Vec<&Object> {
    doc.of_class(crate::function::CLASS)
        .filter(|o| {
            p3::is_item(o) && o.text(crate::function::DEFINITION_KEY) == m3::ENCLOSURE_DEFINITION
        })
        .collect()
}

/// The weight of `part`; an assembly's or a module's without one is that of its components,
/// supplemental parts too. None where a weight is missing. `within` guards against a part
/// that contains itself.
fn weight_of(doc: &Document, part: &Object, within: &mut Vec<ObjectId>) -> Option<f64> {
    let own = number(part, PART_WEIGHT_FULL_KEY).or_else(|| number(part, PART_WEIGHT_KEY));
    if own.is_some() || within.contains(&part.id) {
        return own;
    }
    let components = crate::part_structure::components(doc, part);
    if components.is_empty() {
        return None;
    }
    within.push(part.id);
    let each = components.into_iter().map(|(row, part)| {
        let count = number(row, crate::part_structure::POS_QUANTITY_KEY).unwrap_or(1.0);
        Some(weight_of(doc, part, within)? * count)
    });
    let total = each.sum();
    within.pop();
    total
}

/// The weight of the parts of placement `o`, the main one and those added to it, and whether
/// each of them has one.
fn part_weight(doc: &Document, o: &Object) -> (f64, bool) {
    use crate::part_reference as pr;
    let rows = pr::rows(doc, p3::part_holder(doc, o).id);
    let each = rows.iter().map(|r| {
        let part = pr::stored(doc, &r.number, &r.variant)?;
        // P3D-044: the items of an assembly are weighed on their own.
        if let Some(left) = crate::assembly3d::supplements(doc, o, part) {
            let each = left
                .into_iter()
                .map(|(p, n)| Some(weight_of(doc, p, &mut Vec::new())? * n as f64));
            return each.sum();
        }
        Some(weight_of(doc, part, &mut Vec::new())? * r.count.max(1) as f64)
    });
    each.fold((0.0, true), |(total, all), w| {
        (total + w.unwrap_or(0.0), all && w.is_some())
    })
}

fn weight_per_length(doc: &Document, o: &Object) -> Option<f64> {
    number(crate::placement3d::part_of(doc, o)?, PART_WEIGHT_LENGTH_KEY)
}

fn below<'a>(doc: &'a Document, id: ObjectId, out: &mut Vec<&'a Object>) {
    for c in doc.children(id).filter(|c| p3::is_item(c)) {
        out.push(c);
        below(doc, c.id, out);
    }
}

/// The world-axis box of item `o`.
pub fn world_box(doc: &Document, o: &Object) -> Option<(Vec3, Vec3)> {
    let (a, b) = crate::collision3d::stored_bounds(doc, o)?;
    let w = p3::world(doc, o);
    let mut lo = v3(f64::MAX, f64::MAX, f64::MAX);
    let mut hi = v3(f64::MIN, f64::MIN, f64::MIN);
    for x in [a.x, b.x] {
        for y in [a.y, b.y] {
            for z in [a.z, b.z] {
                let p = w.apply(v3(x, y, z));
                lo = v3(lo.x.min(p.x), lo.y.min(p.y), lo.z.min(p.z));
                hi = v3(hi.x.max(p.x), hi.y.max(p.y), hi.z.max(p.z));
            }
        }
    }
    Some((lo, hi))
}

/// The routed connections inside enclosure `e`: their routing objects whose route starts
/// within its box, with the routed length (mm) and the connection.
fn routed_in<'a>(doc: &'a Document, e: &Object) -> Vec<(&'a Object, f64)> {
    let Some((lo, hi)) = world_box(doc, e) else {
        return Vec::new();
    };
    let inside = |p: Vec3| {
        p.x >= lo.x - 1e-6
            && p.x <= hi.x + 1e-6
            && p.y >= lo.y - 1e-6
            && p.y <= hi.y + 1e-6
            && p.z >= lo.z - 1e-6
            && p.z <= hi.z + 1e-6
    };
    doc.of_class(crate::routing::CLASS)
        .filter_map(|r| {
            let first = *crate::route3d::route_points(r).first()?;
            if !inside(first) {
                return None;
            }
            let k = ObjectId::parse(r.text(crate::routing::ROUTED_KEY)).and_then(|u| doc.get(u))?;
            Some((k, number(r, crate::routing::LENGTH_KEY).unwrap_or(0.0)))
        })
        .collect()
}

/// What an enclosure's total is made of (MFG-045), and the placements whose part has no
/// weight.
#[derive(Debug, Clone, PartialEq)]
pub struct Weight {
    pub total: f64,
    pub missing: Vec<ObjectId>,
}

/// The total weight of enclosure `e` (MFG-045): its part, every placement below it (length-
/// variable items by weight per length), and the connections routed inside it.
pub fn weight(doc: &Document, e: &Object) -> Weight {
    let mut total = part_weight(doc, e).0;
    let mut missing = Vec::new();
    let mut items = Vec::new();
    below(doc, e.id, &mut items);
    for o in items {
        // Only placements with a part count; device logic and pure groupings carry none.
        if crate::placement3d::part_of(doc, o).is_none() {
            continue;
        }
        let length = m3::varies_in_length(o)
            .then(|| number(o, m3::LENGTH_KEY))
            .flatten();
        let w = match (length, weight_per_length(doc, o)) {
            (Some(l), Some(per)) => (per * l / 1000.0, true),
            _ => part_weight(doc, o),
        };
        total += w.0;
        if !w.1 {
            missing.push(o.id);
        }
    }
    for (k, l) in routed_in(doc, e) {
        if let Some(per) = weight_per_length(doc, k) {
            total += per * l / 1000.0;
        }
    }
    Weight { total, missing }
}

/// Calculate total enclosure weight (MFG-045, AUTO-036): every enclosure's total written.
pub fn calculate(doc: &Document) -> Vec<Change> {
    enclosures(doc)
        .iter()
        .map(|e| Change::set(e.id, TOTAL_KEY, Value::Dec(weight(doc, e).total)))
        .collect()
}

/// The two weight checks (MFG-045): placements in an enclosure without weight, and
/// enclosures whose stored total is missing or differs from a fresh calculation.
pub fn checks(doc: &Document) -> Vec<(ObjectId, String)> {
    let mut out = Vec::new();
    for e in enclosures(doc) {
        let w = weight(doc, e);
        let name = crate::devices3d::label(doc, e);
        for id in &w.missing {
            if let Some(o) = doc.get(*id) {
                out.push((
                    *id,
                    format!(
                        "{} in enclosure {name} has no weight",
                        crate::devices3d::label(doc, o)
                    ),
                ));
            }
        }
        match number(e, TOTAL_KEY) {
            Some(t) if (t - w.total).abs() < 1e-6 => {}
            Some(_) => out.push((
                e.id,
                format!("The total weight of enclosure {name} has changed since it was calculated"),
            )),
            None => out.push((
                e.id,
                format!("The total weight of enclosure {name} has not been calculated"),
            )),
        }
    }
    out
}

/// The engraving text of a cable from its source's and target's full device tags (AUTO-036):
/// without `complete`, the structure identifiers both share from the left are dropped; with
/// it, equal location identifiers (`+`) stay.
pub fn engraving(source: &str, target: &str, complete: bool) -> String {
    /// A tag's blocks: each starts with its prefix (`=`, `+`, `-`, …), doubled prefixes kept.
    fn blocks(tag: &str) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        let prefixes = ['=', '+', '-', '&', '#'];
        let mut prev: Option<char> = None;
        for ch in tag.trim().chars() {
            let starts = prefixes.contains(&ch) && prev.is_none_or(|p| p != ch);
            if starts || out.is_empty() {
                out.push(String::new());
            }
            out.last_mut().expect("a block").push(ch);
            prev = Some(ch);
        }
        out
    }
    let (s, t) = (blocks(source), blocks(target));
    let mut k = 0;
    while k < s.len()
        && k < t.len()
        && s[k] == t[k]
        && !s[k].starts_with('-')
        && !(complete && s[k].starts_with('+'))
    {
        k += 1;
    }
    format!("{} / {}", s[k..].concat(), t[k..].concat())
}

/// The function key engraving texts are written to (AUTO-036).
pub const ENGRAVING_KEY: &str = "engraving_text";

/// CreateEngravingText (AUTO-036): every cable's engraving text from its source's and
/// target's full device tags, written to its main function in `lang`.
pub fn engraving_changes(
    doc: &Document,
    c: &crate::device_tag::Completion,
    st: &crate::page::PageStructure,
    ends: crate::cable::Ends,
    complete: bool,
    lang: &crate::value::Lang,
) -> Vec<Change> {
    use crate::function::Function;
    crate::cable::cables(doc, c)
        .iter()
        .filter_map(|cable| {
            let main = cable.main(doc)?;
            let (s, t) = crate::cable::source_target(doc, cable, c, st, ends)?;
            let tag = |id| doc.get(id).map(|o| Function(o).device_tag(&c.syntax));
            let text = engraving(&tag(s)?, &tag(t)?, complete);
            Some(Change::set(
                main,
                ENGRAVING_KEY,
                Value::MlText(crate::value::MlText::single(lang.clone(), text)),
            ))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Session;
    use crate::props::{PropertyRegistry, class};
    use crate::units::{Quantity, UnitGroup};
    use seized_geom::model3d::{Model, Rigid};

    #[test]
    fn engraving_texts_drop_shared_leading_identifiers() {
        // AUTO-036 AC: Complete:0 drops shared leading structure identifiers.
        assert_eq!(
            engraving("=A1+S1-K1", "=A1+S2-X1", false),
            "+S1-K1 / +S2-X1"
        );
        assert_eq!(engraving("=A1+S1-K1", "=A1+S1-X1", false), "-K1 / -X1");
        assert_eq!(engraving("=A1+S1-K1", "=A1+S1-X1", true), "+S1-K1 / +S1-X1");
    }

    fn part(s: &mut Session, root: ObjectId, number: &str, values: Vec<(&str, Value)>) {
        let store = match crate::part_reference::store(&s.doc) {
            Some(st) => st.id,
            None => {
                let mut st = Object::new(crate::parts::DATABASE_CLASS);
                st.parent = Some(root);
                let id = st.id;
                s.commit_system("store", vec![Change::Insert(st)]).unwrap();
                id
            }
        };
        let mut p = Object::new(crate::parts::CLASS);
        p.parent = Some(store);
        p.props
            .insert_raw(crate::parts::NUMBER_KEY, 0, Value::Text(number.into()));
        for (k, v) in values {
            p.props.insert_raw(k, 0, v);
        }
        s.commit_system("part", vec![Change::Insert(p)]).unwrap();
    }

    fn assign(s: &mut Session, id: ObjectId, number: &str) {
        let refs = crate::part_reference::new_references(
            id,
            &[crate::part_reference::Row::new(number, "")],
        )
        .unwrap();
        s.commit_system("ref", refs).unwrap();
    }

    #[test]
    fn enclosure_40_kg_two_2_kg_parts_and_3_m_of_cable() {
        // MFG-045 AC: 40 kg + 2 × 2 kg + 3 m at 0.1 kg/m = 44.3 kg.
        let root = Object::new(class::PROJECT);
        let root_id = root.id;
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        s.commit_system("p", vec![Change::Insert(root)]).unwrap();
        let (space, c) = crate::layout_space::create(&s.doc, root_id, "1", "").unwrap();
        s.commit("ls", vec![c]).unwrap();
        let mut n = 0u32;
        let mut st = move |_m: &Model| {
            n += 1;
            Ok(format!("{n:064x}"))
        };
        let (enc, _, c) = m3::enclosure(
            &s.doc,
            space,
            &Rigid::IDENTITY,
            (800.0, 300.0, 1000.0),
            m3::EnclosureType::Body,
            &mut st,
        )
        .unwrap();
        s.commit("enc", c).unwrap();
        let kg = |w| {
            Value::Quantity(Quantity {
                group: UnitGroup::Mass,
                base: w,
            })
        };
        part(
            &mut s,
            root_id,
            "ENC",
            vec![(PART_WEIGHT_FULL_KEY, kg(40.0))],
        );
        part(
            &mut s,
            root_id,
            "DEV",
            vec![(PART_WEIGHT_FULL_KEY, kg(2.0))],
        );
        part(
            &mut s,
            root_id,
            "CABLE",
            vec![(
                PART_WEIGHT_LENGTH_KEY,
                Value::Quantity(Quantity {
                    group: UnitGroup::MassPerLength,
                    base: 0.1,
                }),
            )],
        );
        assign(&mut s, enc, "ENC");
        // Two devices below the enclosure.
        for x in [100.0, 300.0] {
            let o = p3::new_item(
                enc,
                "K",
                "",
                &Rigid {
                    translation: v3(x, 100.0, 100.0),
                    rotation: seized_geom::model3d::Quat::IDENTITY,
                },
                "electrical/relay",
            );
            let id = o.id;
            s.commit("dev", vec![Change::Insert(o)]).unwrap();
            assign(&mut s, id, "DEV");
        }
        // A connection with the cable part routed 3 m inside the enclosure.
        let mut k = Object::new(crate::connection::CLASS);
        k.parent = Some(root_id);
        let kid = k.id;
        s.commit_system("k", vec![Change::Insert(k)]).unwrap();
        assign(&mut s, kid, "CABLE");
        let mut r = Object::new(crate::routing::CLASS);
        r.parent = Some(root_id);
        for (key, v) in [
            (crate::routing::ROUTED_KEY, Value::Text(kid.to_string())),
            (crate::routing::LENGTH_KEY, Value::Dec(3000.0)),
            (
                crate::route3d::POINTS_KEY,
                Value::Text("100,100,100;400,100,100".into()),
            ),
        ] {
            r.props.insert_raw(key, 0, v);
        }
        s.commit_system("route", vec![Change::Insert(r)]).unwrap();
        let e = s.doc.get(enc).unwrap();
        let w = weight(&s.doc, e);
        assert!((w.total - 44.3).abs() < 1e-9, "{w:?}");
        assert!(
            checks(&s.doc)
                .iter()
                .any(|(_, m)| m.contains("not been calculated"))
        );
        // An assembly without a weight has its components', a supplemental part's too; the
        // parts added to a placement count with their quantity.
        part(&mut s, root_id, "PLATE", vec![(PART_WEIGHT_KEY, kg(0.5))]);
        part(&mut s, root_id, "SET", Vec::new());
        let find = |s: &Session, n| crate::part_reference::stored(&s.doc, n, "").unwrap().id;
        let set = find(&s, "SET");
        let values = [
            (
                crate::part_structure::POS_PART_KEY,
                Value::Text("PLATE".into()),
            ),
            (crate::part_structure::POS_QUANTITY_KEY, Value::Int(2)),
        ];
        let (_, row) = crate::part_structure::POSITIONS.add(&s.doc, set, &values);
        s.commit_system("row", vec![row]).unwrap();
        let main = Change::set(enc, "main_function", Value::Bool(true));
        s.commit("main", vec![main]).unwrap();
        let mut rows = crate::part_reference::rows(&s.doc, enc);
        let mut added = crate::part_reference::Row::new("SET", "");
        added.count = 3;
        rows.push(added);
        let c = crate::part_reference::set_rows(&s.doc, enc, &rows).unwrap();
        s.commit_system("rows", c).unwrap();
        let w = weight(&s.doc, s.doc.get(enc).unwrap());
        assert!((w.total - 47.3).abs() < 1e-9, "{w:?}");
        assert!(w.missing.is_empty());
        // A computed result: a system change, the total read-only to users.
        let c = calculate(&s.doc);
        s.commit_system("calc", c).unwrap();
        assert!(checks(&s.doc).is_empty(), "{:?}", checks(&s.doc));
    }
}
