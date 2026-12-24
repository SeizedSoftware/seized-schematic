//! Thermal design (T8.28, ADR-0142; spec MFG-041, MFG-042, MFG-043): each placement's
//! air-conditioning field and power dissipation (devices from their parts and the
//! simultaneity factor, busbars from current, cross-section and conductivity), the totals per
//! field, the distribution check, and the power density classes.

use std::collections::BTreeMap;

use crate::command::Change;
use crate::object::{Document, Object, ObjectId};
use crate::placement3d as p3;
use crate::value::Value;
use seized_geom::view3d::v3;

/// On an enclosure or mounting panel: its air-conditioning field number.
pub const FIELD_KEY: &str = "thermal_design_air_conditioning_field";
/// On a placement: its own field, overriding the one above it.
pub const DEVICE_FIELD_KEY: &str = "thermal_design_air_conditioning_field_device";
/// On a placement: its calculated power dissipation (W).
pub const LOSS_KEY: &str = "thermal_design_device_power_dissipation";
/// On a placement: its own simultaneity factor.
pub const SIMULTANEITY_KEY: &str = "thermal_design_simultaneity_factor_device";
/// On a busbar placement: the operating current (A).
pub const CURRENT_KEY: &str = "thermal_design_operating_current";
/// On the project: the simultaneity factor (default 0).
pub const PROJECT_SIMULTANEITY_KEY: &str = "thermal_design_simultaneity_factor";
/// On the project: the total per field, slot n for field n.
pub const TOTAL_KEY: &str = "thermal_design_total_power_dissipation_for_air_conditioning_field";
/// On an enclosure or mounting panel: how the enclosure stands.
pub const SITUATION_KEY: &str = "thermal_design_installation_situation";
/// On an enclosure or mounting panel: the temperatures in °C the cooling is laid out for.
pub const TEMPERATURES: [(&str, &str); 4] = [
    ("thermal_design_max_external_temperature", "Max. external"),
    ("thermal_design_min_external_temperature", "Min. external"),
    ("thermal_design_max_internal_temperature", "Max. internal"),
    ("thermal_design_min_internal_temperature", "Min. internal"),
];
/// On the project: the supply voltage (V) and frequency (Hz) of the climate control units.
pub const VOLTAGE_KEY: &str = "thermal_design_voltage";
pub const FREQUENCY_KEY: &str = "thermal_design_frequency";
/// The part's maximum power dissipation (W).
pub const PART_MAX_KEY: &str = "part.max_power_dissipation";
pub const PART_SECTION_KEY: &str = "part.cross_section";
pub const PART_CONDUCTIVITY_KEY: &str = "part.conductivity_at_plus_20_c";
pub const PART_COEFFICIENT_KEY: &str = "part.temperature_coefficient";

crate::format::choice_enum!(
    /// How an enclosure stands (MFG-042), which decides how much of its surface gives off heat.
    Situation {
        SingleFree = 1 => "Single housing, free-standing",
        SingleWall = 2 => "Single housing against a wall",
        EndFree = 3 => "First or last housing of a row, free-standing",
        EndWall = 4 => "First or last housing of a row against a wall",
        MiddleFree = 5 => "Housing within a row, free-standing",
        MiddleWall = 6 => "Housing within a row against a wall",
        MiddleWallCovered = 7 => "Housing within a row against a wall, top covered",
    }
);

/// An air-conditioning field to calculate (MFG-042): the item that carries its number, the
/// layout space that is in, and what its placements give off now.
#[derive(Debug, Clone, PartialEq)]
pub struct FieldRow {
    pub field: i64,
    pub item: ObjectId,
    pub space: Option<ObjectId>,
    pub total: f64,
}

/// The fields with a number on an enclosure or mounting panel (MFG-042).
pub fn field_rows(doc: &Document) -> Vec<FieldRow> {
    let loads = fields(doc);
    let mut out: Vec<FieldRow> = doc
        .of_class(crate::function::CLASS)
        .filter(|o| p3::is_item(o))
        .filter_map(|o| {
            let field = number(o, FIELD_KEY).filter(|f| *f > 0.0)? as i64;
            Some(FieldRow {
                field,
                item: o.id,
                space: p3::layout_space_of(doc, o),
                total: loads
                    .iter()
                    .find(|l| l.field == field)
                    .map_or(0.0, |l| l.total),
            })
        })
        .collect();
    out.sort_by_key(|r| (r.field, r.item));
    out
}

/// A number from a property: decimals, integers, quantities in their base unit (W, mm², kg,
/// kg/m) and texts starting with a number ("57 MS/m").
pub fn number(o: &Object, key: &str) -> Option<f64> {
    match o.get(key)? {
        Value::Dec(d) | Value::Coord(d) => Some(*d),
        Value::Int(i) => Some(*i as f64),
        Value::Quantity(q) => Some(q.base),
        Value::Text(t) => t
            .split_whitespace()
            .next()
            .and_then(|n| n.replace(',', ".").parse().ok()),
        _ => None,
    }
}

/// The air-conditioning field of placement `o` (ADR-0142): its own, else the nearest item
/// above it with a field number.
pub fn field_of(doc: &Document, o: &Object) -> Option<i64> {
    if let Some(Value::Int(n)) = o.get(DEVICE_FIELD_KEY)
        && *n > 0
    {
        return Some(*n);
    }
    let mut at = Some(o);
    let mut depth = 0;
    while let Some(x) = at.filter(|_| depth < 256) {
        if let Some(Value::Int(n)) = x.get(FIELD_KEY)
            && *n > 0
        {
            return Some(*n);
        }
        at = x.parent.and_then(|p| doc.get(p)).filter(|p| p3::is_item(p));
        depth += 1;
    }
    None
}

/// A busbar's loss (MFG-042): P = I² · R · L with R = 1 / (σ · A) · (1 + α · 45 K) per
/// metre at the mean temperature of 65 °C; `length` in mm, `area` in mm², σ in MS/m.
pub fn busbar_loss(current: f64, length: f64, area: f64, sigma: f64, alpha: f64) -> f64 {
    if area <= 0.0 || sigma <= 0.0 {
        return 0.0;
    }
    let r_per_m = 1.0 / (sigma * area) * (1.0 + alpha * 45.0);
    current * current * r_per_m * length / 1000.0
}

/// The length a busbar placement carries current over (mm): a length-variable item's length
/// or a bent rail's unfolded length.
fn length_of(o: &Object) -> Option<f64> {
    if crate::copper::is(o) {
        return crate::bending::length(o)
            .or_else(|| crate::copper::rail(o).map(|r| r.unfolded_length()));
    }
    crate::mechanics3d::varies_in_length(o)
        .then(|| number(o, crate::mechanics3d::LENGTH_KEY))
        .flatten()
}

/// The power dissipation of placement `o` (MFG-042): a busbar's from its current, else a
/// device's maximum dissipation times the simultaneity factor (its own, else `project`).
pub fn loss(doc: &Document, o: &Object, project: f64) -> Option<f64> {
    let part = crate::placement3d::part_of(doc, o)?;
    if let Some(i) = number(o, CURRENT_KEY).filter(|i| *i > 0.0)
        && let (Some(a), Some(sigma), Some(l)) = (
            number(part, PART_SECTION_KEY),
            number(part, PART_CONDUCTIVITY_KEY),
            length_of(o),
        )
    {
        let alpha = number(part, PART_COEFFICIENT_KEY).unwrap_or(0.0);
        return Some(busbar_loss(i, l, a, sigma, alpha));
    }
    let max = number(part, PART_MAX_KEY)?;
    let factor = number(o, SIMULTANEITY_KEY).unwrap_or(project);
    Some(max * factor)
}

/// One field's loads.
#[derive(Debug, Clone, PartialEq)]
pub struct FieldLoads {
    pub field: i64,
    pub total: f64,
    pub loads: Vec<(ObjectId, f64)>,
}

/// The project's simultaneity factor (MFG-042: default 0).
pub fn project_factor(doc: &Document) -> f64 {
    doc.of_class(crate::props::class::PROJECT)
        .next()
        .and_then(|p| number(p, PROJECT_SIMULTANEITY_KEY))
        .unwrap_or(0.0)
}

/// Every placement's loss grouped by field (MFG-042).
pub fn fields(doc: &Document) -> Vec<FieldLoads> {
    let factor = project_factor(doc);
    let mut by: BTreeMap<i64, FieldLoads> = BTreeMap::new();
    for o in doc
        .of_class(crate::function::CLASS)
        .filter(|o| p3::is_item(o))
    {
        let (Some(field), Some(l)) = (field_of(doc, o), loss(doc, o, factor)) else {
            continue;
        };
        let f = by.entry(field).or_insert(FieldLoads {
            field,
            total: 0.0,
            loads: Vec::new(),
        });
        f.total += l;
        f.loads.push((o.id, l));
    }
    by.into_values().collect()
}

/// Calculate total power dissipation (MFG-042): each placement's loss and each chosen field's
/// total (all fields when `only` is none) written; other fields keep theirs.
pub fn calculate(doc: &Document, only: Option<&[i64]>) -> Vec<Change> {
    let Some(project) = doc.of_class(crate::props::class::PROJECT).next() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for f in fields(doc)
        .into_iter()
        .filter(|f| only.is_none_or(|o| o.contains(&f.field)))
    {
        for (id, l) in &f.loads {
            out.push(Change::set(*id, LOSS_KEY, Value::Dec(*l)));
        }
        if (1..100).contains(&f.field) {
            out.push(Change::SetProp {
                id: project.id,
                key: TOTAL_KEY.into(),
                slot: f.field as u16,
                value: Some(Value::Text(format!("{:.1} W", f.total))),
            });
        }
    }
    out
}

/// The item that carries field `field`'s number.
fn field_item(doc: &Document, field: i64) -> Option<&Object> {
    doc.of_class(crate::function::CLASS)
        .find(|o| p3::is_item(o) && matches!(o.get(FIELD_KEY), Some(Value::Int(n)) if *n == field))
}

/// The vertical middle of an item's world bounds, and a placement's centre height.
fn height(doc: &Document, o: &Object) -> Option<(f64, f64, f64)> {
    let (a, b) = crate::collision3d::stored_bounds(doc, o)?;
    let w = p3::world(doc, o);
    let zs: Vec<f64> = [a.x, b.x]
        .iter()
        .flat_map(|x| {
            [a.y, b.y]
                .into_iter()
                .flat_map(move |y| [a.z, b.z].into_iter().map(move |z| v3(*x, y, z)))
        })
        .map(|p| w.apply(p).z)
        .collect();
    let lo = zs.iter().copied().fold(f64::MAX, f64::min);
    let hi = zs.iter().copied().fold(f64::MIN, f64::max);
    Some((lo, hi, (lo + hi) / 2.0))
}

/// The distribution check (MFG-043): a field whose upper or lower half carries at least 25 %
/// more loss than the other, with the loss-weighted mean height.
pub fn distribution(doc: &Document) -> Vec<String> {
    let mut out = Vec::new();
    for f in fields(doc) {
        let Some((_, _, middle)) = field_item(doc, f.field).and_then(|o| height(doc, o)) else {
            continue;
        };
        let (mut upper, mut lower, mut moment) = (0.0, 0.0, 0.0);
        for (id, l) in &f.loads {
            let Some((_, _, z)) = doc.get(*id).and_then(|o| height(doc, o)) else {
                continue;
            };
            if z >= middle {
                upper += l;
            } else {
                lower += l;
            }
            moment += l * z;
        }
        let total = upper + lower;
        if total <= 0.0 {
            continue;
        }
        if upper >= 1.25 * lower && upper > lower || lower >= 1.25 * upper && lower > upper {
            out.push(format!(
                "unequal power dissipation layout in air-conditioning field {} (power dissipation center: {:.0} mm)",
                f.field,
                moment / total
            ));
        }
    }
    out
}

/// The power density of placement `o` (MFG-041): its part's maximum dissipation over its
/// footprint (the larger two extents of its bounds), W/dm².
pub fn density(doc: &Document, o: &Object) -> Option<f64> {
    let max = number(crate::placement3d::part_of(doc, o)?, PART_MAX_KEY)?;
    let (a, b) = crate::collision3d::stored_bounds(doc, o)?;
    let mut d = [(b.x - a.x).abs(), (b.y - a.y).abs(), (b.z - a.z).abs()];
    d.sort_by(|x, y| y.total_cmp(x));
    let area = d[0] * d[1] / 10_000.0;
    (area > 0.0).then_some(max / area)
}

/// The five density classes (MFG-041): up to 1, 2.5, 5 and 10 W/dm², and above.
pub fn density_class(d: f64) -> u8 {
    [1.0, 2.5, 5.0, 10.0]
        .iter()
        .position(|t| d <= *t)
        .map_or(4, |k| k as u8)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Session;
    use crate::props::{PropertyRegistry, class};
    use seized_geom::model3d::{Model, Rigid};

    #[test]
    fn a_busbar_of_800_a_over_1_m_of_40_mm2_copper() {
        // MFG-042 AC: 800 A, 1 m, 40 mm², 57 MS/m, 0.004 1/K at 65 °C.
        let p = busbar_loss(800.0, 1000.0, 40.0, 57.0, 0.004);
        let want = 800.0 * 800.0 * (1.0 / (57.0 * 40.0) * (1.0 + 0.004 * 45.0));
        assert!((p - want).abs() < 1e-9);
        assert!((p - 331.228).abs() < 0.01, "{p}");
    }

    #[test]
    fn density_classes() {
        assert_eq!(density_class(0.5), 0);
        assert_eq!(density_class(3.0), 2);
        assert_eq!(density_class(50.0), 4);
    }

    /// A project with an enclosure-like panel of field 1 and parts of the given dissipation
    /// placed at heights.
    fn project(loads: &[(f64, f64, (f64, f64))]) -> (Session, ObjectId, Vec<ObjectId>) {
        let root = Object::new(class::PROJECT);
        let root_id = root.id;
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        s.commit_system("p", vec![Change::Insert(root)]).unwrap();
        s.commit(
            "factor",
            vec![Change::set(
                root_id,
                PROJECT_SIMULTANEITY_KEY,
                Value::Dec(1.0),
            )],
        )
        .unwrap();
        let (space, c) = crate::layout_space::create(&s.doc, root_id, "1", "").unwrap();
        s.commit("ls", vec![c]).unwrap();
        let mut n = 0u32;
        let mut st = move |_m: &Model| {
            n += 1;
            Ok(format!("{n:064x}"))
        };
        // A panel standing upright: its Y along world Z.
        let upright = Rigid::from_frame(
            v3(0.0, 0.0, 0.0),
            v3(1.0, 0.0, 0.0),
            v3(0.0, 0.0, 1.0),
            v3(0.0, -1.0, 0.0),
        );
        let (panel, c) = crate::mechanics3d::mounting_panel(
            &s.doc,
            &[],
            space,
            &upright,
            (600.0, 1000.0, 3.0),
            &mut st,
        )
        .unwrap();
        s.commit("panel", c).unwrap();
        s.commit("field", vec![Change::set(panel, FIELD_KEY, Value::Int(1))])
            .unwrap();
        let mut ids = Vec::new();
        for (k, (watts, side, (x, y))) in loads.iter().enumerate() {
            // The part.
            let store = match crate::part_reference::store(&s.doc) {
                Some(st) => st.id,
                None => {
                    let mut st = Object::new(crate::parts::DATABASE_CLASS);
                    st.parent = Some(root_id);
                    let id = st.id;
                    s.commit_system("store", vec![Change::Insert(st)]).unwrap();
                    id
                }
            };
            let number = format!("P{k}");
            let mut part = Object::new(crate::parts::CLASS);
            part.parent = Some(store);
            part.props
                .insert_raw(crate::parts::NUMBER_KEY, 0, Value::Text(number.clone()));
            part.props.insert_raw(
                PART_MAX_KEY,
                0,
                Value::Quantity(crate::units::Quantity {
                    group: crate::units::UnitGroup::Power,
                    base: *watts,
                }),
            );
            s.commit_system("part", vec![Change::Insert(part)]).unwrap();
            // The device: a cube of `side` on the panel at (x, y).
            let model_side = *side;
            let o = p3::new_item(
                panel,
                &format!("K{k}"),
                "",
                &Rigid {
                    translation: v3(*x, *y, 3.0),
                    rotation: seized_geom::model3d::Quat::IDENTITY,
                },
                "electrical/relay",
            );
            let id = o.id;
            // Its bounds come from its placement area and front surface.
            let area = crate::logic3d::placement_area(id, &Rigid::IDENTITY, model_side, model_side);
            let front = crate::logic3d::mounting_surface(
                id,
                "Front",
                &Rigid {
                    translation: v3(0.0, 0.0, 50.0),
                    rotation: seized_geom::model3d::Quat::IDENTITY,
                },
                &[
                    (0.0, 0.0),
                    (model_side, 0.0),
                    (model_side, model_side),
                    (0.0, model_side),
                ],
            );
            s.commit(
                "dev",
                vec![
                    Change::Insert(o),
                    Change::Insert(area),
                    Change::Insert(front),
                ],
            )
            .unwrap();
            let refs = crate::part_reference::new_references(
                id,
                &[crate::part_reference::Row::new(&number, "")],
            )
            .unwrap();
            s.commit_system("ref", refs).unwrap();
            ids.push(id);
        }
        (s, root_id, ids)
    }

    #[test]
    fn totals_density_and_distribution() {
        // MFG-042: totals per field; MFG-041 AC: 100 W on a small footprint is a higher
        // class than on a large one; MFG-043 AC: all loads in the top half name the centre.
        let (mut s, root, ids) = project(&[
            (100.0, 100.0, (50.0, 800.0)),
            (100.0, 400.0, (300.0, 800.0)),
        ]);
        // A computed result: written as a system change, the loss read-only to users.
        let c = calculate(&s.doc, None);
        s.commit_system("calc", c).unwrap();
        let total = s.doc.get(root).unwrap().props.get(TOTAL_KEY, 1).cloned();
        assert_eq!(total, Some(Value::Text("200.0 W".into())));
        let small = density(&s.doc, s.doc.get(ids[0]).unwrap()).unwrap();
        let large = density(&s.doc, s.doc.get(ids[1]).unwrap()).unwrap();
        assert!(
            density_class(small) > density_class(large),
            "{small} {large}"
        );
        let messages = distribution(&s.doc);
        assert_eq!(messages.len(), 1, "{messages:?}");
        assert!(messages[0].contains("field 1"), "{messages:?}");
        assert!(messages[0].contains("power dissipation center"));
    }
}
