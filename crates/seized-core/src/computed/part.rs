//! Parts, part references and the parts database (PRPA).

use super::{Rules, count, flag, many, named, one, text};
use crate::connection_data::LengthUnit;
use crate::derived::Context;
use crate::format::Choice;
use crate::function::Function;
use crate::identifier::Block;
use crate::object::Object;
use crate::part_reference as pr;
use crate::part_structure as ps;
use crate::parts;
use crate::value::Value;

pub(super) fn rules() -> Vec<(&'static str, Rules)> {
    vec![
        (parts::CLASS, part_rules()),
        (pr::CLASS, reference_rules()),
        (parts::DATABASE_CLASS, database_rules()),
    ]
}

/// The full name of the address part `o` names by its code under `key`.
fn address(ctx: &Context<'_>, o: &Object, key: &str) -> Option<Value> {
    let code = o.text(key);
    if code.is_empty() {
        return None;
    }
    let long = parts::address(ctx.doc, code)?.text(parts::LONG_NAME_KEY);
    text(long)
}

/// Whether part `o` contains a part of record type `t`, at any level.
fn contains(ctx: &Context<'_>, o: &Object, t: parts::RecordType) -> Option<Value> {
    flag(ps::components(ctx.doc, o).iter().any(|(_, p)| {
        let code = p.get(parts::RECORD_TYPE_KEY).and_then(Value::as_int);
        parts::RecordType::from_code(code.unwrap_or(0)) == t
    }))
}

fn part_rules() -> Rules {
    vec![
        one("part.manufacturer_name", |c, o| {
            address(c, o, parts::MANUFACTURER_KEY)
        }),
        one("part.supplier_name", |c, o| {
            address(c, o, parts::SUPPLIER_KEY)
        }),
        one("part.contains_assemblies", |c, o| {
            contains(c, o, parts::RecordType::Assembly)
        }),
        one("part.contains_modules", |c, o| {
            contains(c, o, parts::RecordType::Module)
        }),
        one("part.contains_supplemental_parts", |c, o| {
            contains(c, o, parts::RecordType::Supplemental)
        }),
        one("part.number_of_pe_conductors", |c, o| {
            let f = crate::cable_parts::Facts::of(c.doc, o);
            (f.conductors > 0).then_some(Value::Int(i64::from(f.pe)))
        }),
        many("part.free_properties_value_and_unit_full", |c, o| {
            (1..=1000u16)
                .map_while(|n| {
                    let known = o
                        .props
                        .get("part.free_properties_displayed_name", n)
                        .is_some()
                        || o.props.get("part.free_properties_value", n).is_some();
                    known.then(|| {
                        let v = o
                            .props
                            .get("part.free_properties_value", n)?
                            .display(&c.display);
                        let unit = o
                            .props
                            .get("part.free_properties_unit", n)
                            .and_then(Value::as_text)
                            .unwrap_or("");
                        match (v.is_empty(), unit.is_empty()) {
                            (true, _) => None,
                            (_, true) => text(v),
                            _ => text(c.display.with_unit(&v, unit)),
                        }
                    })
                })
                .collect()
        }),
        // The data sheet's bend radius: the smallest radius the part may be bent to.
        one("part.bending_radius", |c, o| {
            text(o.get("part.min_bending_radius")?.display(&c.display))
        }),
        one("part.weight_full", |c, o| {
            let kg = crate::thermal::number(o, "part.weight")?;
            text(
                c.display
                    .with_unit(&Value::Dec(kg).display(&c.display), "kg"),
            )
        }),
    ]
}

/// The function part reference `o` belongs to.
fn owner<'a>(ctx: &Context<'a>, o: &Object) -> Option<&'a Object> {
    ctx.doc
        .get(o.parent?)
        .filter(|f| f.class == crate::function::CLASS)
}

fn stored<'a>(ctx: &Context<'a>, o: &Object) -> Option<&'a Object> {
    pr::stored(ctx.doc, o.text(pr::NUMBER_KEY), o.text(pr::VARIANT_KEY))
}

/// A part reference's subset of a length: the number and its unit.
fn subset(ctx: &Context<'_>, o: &Object) -> Option<(f64, LengthUnit)> {
    // CAB-050: a routing path's follows its routing length.
    if owner(ctx, o).is_some_and(crate::topology::is_path) {
        return crate::routing::reference_length(ctx.doc, o, ctx.project_length_unit)
            .map(|mm| (mm, LengthUnit::Mm));
    }
    let v = o.get(pr::SUBSET_KEY).and_then(Value::as_dec)?;
    let unit = LengthUnit::from_code(
        o.get(pr::SUBSET_UNIT_KEY)
            .and_then(Value::as_int)
            .unwrap_or(0),
    );
    Some(match unit {
        LengthUnit::AsInProject => (v, ctx.project_length_unit),
        u => (v, u),
    })
}

fn subset_in_project(ctx: &Context<'_>, o: &Object) -> Option<f64> {
    let (v, unit) = subset(ctx, o)?;
    Some(unit.convert(v, ctx.project_length_unit, ctx.project_length_unit))
}

/// The name of a nested device's level, with its pin or terminal designation.
fn product(ctx: &Context<'_>, o: &Object, key: &str) -> Option<Value> {
    super::value(ctx, owner(ctx, o)?, key, 0)
}

fn reference_rules() -> Rules {
    vec![
        one("part_ref.dt", |c, o| {
            text(Function(owner(c, o)?).device_tag(&c.completion.syntax))
        }),
        one("part_ref.name_without_project_structures", |c, o| {
            text(owner(c, o)?.text(Block::Device.key()))
        }),
        one(
            "part_ref.name_without_project_structures_with_preceding_sign",
            |c, o| {
                product(
                    c,
                    o,
                    "dt_full_without_project_structures_with_preceding_sign",
                )
            },
        ),
        one(
            "part_ref.subordinate_product_designation_incl_name_supplement",
            |c, o| product(c, o, "dt_subordinate_without_project_structures"),
        ),
        one(
            "part_ref.superior_product_designation_incl_name_supplement",
            |c, o| product(c, o, "dt_superior_without_project_structures"),
        ),
        one(
            "part_ref.higher_level_function_number_sub_identifier_complete",
            |c, o| {
                let f = owner(c, o)?;
                super::function::plant(f)?;
                super::structure::value(
                    c,
                    f,
                    Block::FunctionDesignation,
                    super::Aspect::SubComplete,
                )
            },
        ),
        // FLU-016: the discipline of the device the part belongs to.
        one("part_ref.trade_of_part_reference", |c, o| {
            Some(Value::Int(crate::trade::of(owner(c, o)?).code()))
        }),
        one("part_ref.subtrade_of_part_reference", |c, o| {
            owner(c, o)?.get(crate::trade::SUBTRADE_KEY).cloned()
        }),
        one("part_ref.mounting_site_describing_common", |c, o| {
            owner(c, o)?.get("mounting_site_describing").cloned()
        }),
        one("part_ref.part_of_a_part_definition", |c, o| {
            use crate::function_definitions::ReportRole;
            let role = Function(owner(c, o)?).definition()?.report;
            flag(role == ReportRole::PartDefinition)
        }),
        one("part_ref.number_of_units_quantity_unplaced_3d", |c, o| {
            let f = owner(c, o)?;
            let n = o.get(pr::COUNT_KEY).and_then(Value::as_int).unwrap_or(1);
            let in_space = crate::placement3d::layout_space_of(c.doc, f).is_some()
                || crate::route3d::placement_of(c.doc, f.id, &c.completion).is_some();
            Some(Value::Int(if in_space { 0 } else { n }))
        }),
        // The mounting panel under the device in its layout space.
        one("part_ref.mounting_panel", |c, o| {
            let (mut at, _) = crate::route3d::placement_of(c.doc, owner(c, o)?.id, &c.completion)?;
            for _ in 0..256 {
                if crate::mechanics3d::panel_size(at).is_some() {
                    return text(crate::devices3d::label(c.doc, at));
                }
                at = c.doc.get(at.parent?)?;
            }
            None
        }),
        one("part_ref.used_drilling_pattern_name", |c, o| {
            text(stored(c, o)?.text("part.drilling_pattern"))
        }),
        one(
            "part_ref.graphical_macro_without_macro_directory_name",
            |c, o| {
                let own = o.text("part_ref.graphical_macro");
                let path = if own.is_empty() {
                    stored(c, o)?.text(crate::part_macro::GRAPHICAL_KEY)
                } else {
                    own
                };
                text(path.rsplit(['/', '\\']).next().unwrap_or(path))
            },
        ),
        one("part_ref.quantity_subset_in_unit_of_project", |c, o| {
            text(Value::Dec(subset_in_project(c, o)?).display(&c.display))
        }),
        one("part_ref.subset_length_full", |c, o| {
            let (v, unit) = subset(c, o)?;
            super::function::with_length_unit(c, v, unit)
        }),
        one("part_ref.subset_length_in_unit_of_project", |c, o| {
            subset_in_project(c, o).map(Value::Dec)
        }),
        one("part_ref.subset_length_with_unit_of_project", |c, o| {
            super::function::with_length_unit(c, subset_in_project(c, o)?, c.project_length_unit)
        }),
        one("part_ref.safety_related_values_use_case_in_use", |c, o| {
            use_case(c, o).map(|(n, _)| Value::Int(n))
        }),
        one(
            "part_ref.safety_related_values_use_case_in_use_name",
            |c, o| {
                let row = use_case(c, o)?.1;
                let level = ps::SAFETY_LEVEL_KEYS
                    .iter()
                    .rev()
                    .find_map(|k| row.get(k).filter(|v| !v.display(&c.display).is_empty()))?;
                Some(level.clone())
            },
        ),
    ]
}

/// The safety use case the reference's device uses (PART-030): the number chosen at the
/// function for this part, else the part's only one.
fn use_case<'a>(ctx: &Context<'a>, o: &Object) -> Option<(i64, &'a Object)> {
    let rows = ps::SAFETY_VALUES.of(ctx.doc, stored(ctx, o)?.id);
    let at = pr::references(ctx.doc, o.parent?)
        .iter()
        .position(|r| r.id == o.id)?;
    let chosen = owner(ctx, o)?
        .props
        .get("safety_related_values_use_case_in_use", at as u16 + 1)
        .and_then(Value::as_int);
    let n = match chosen {
        Some(n) => n,
        None if rows.len() == 1 => 1,
        None => return None,
    };
    let row = rows.get(usize::try_from(n).ok()?.checked_sub(1)?)?;
    Some((n, row))
}

/// The number of records of `class`.
fn records(ctx: &Context<'_>, class: &str) -> Option<Value> {
    count(ctx.doc.of_class(class).count())
}

/// The part groups of the database: each generic product group with parts, and how many.
fn tree(ctx: &Context<'_>) -> std::collections::BTreeMap<String, usize> {
    let mut out = std::collections::BTreeMap::new();
    for p in parts::parts(ctx.doc) {
        let g = p.text(parts::GENERIC_GROUP_KEY);
        let g = if g.is_empty() {
            crate::product_groups::UNDEFINED
        } else {
            g
        };
        *out.entry(g.to_string()).or_default() += 1;
    }
    out
}

/// The display name of generic product group `key`.
fn product_group(key: &str) -> &str {
    crate::product_groups::classification()
        .generic
        .get(key)
        .map_or(key, String::as_str)
}

fn database_rules() -> Rules {
    vec![
        one("parts_db.number_of_part_variants", |c, _| {
            count(parts::parts(c.doc).count())
        }),
        one("parts_db.number_of_parts", |c, _| {
            let numbers: std::collections::BTreeSet<&str> = parts::parts(c.doc)
                .map(|p| p.text(parts::NUMBER_KEY))
                .collect();
            count(numbers.len())
        }),
        one("parts_db.number_of_accessory_lists", |c, _| {
            records(c, ps::LIST_CLASS)
        }),
        one("parts_db.number_of_accessory_placements", |c, _| {
            records(c, ps::PLACEMENT_CLASS)
        }),
        one("parts_db.number_of_connection_point_patterns", |c, _| {
            records(c, crate::part_data::PATTERN_CLASS)
        }),
        one("parts_db.number_of_drilling_patterns", |c, _| {
            records(c, crate::drilling::PATTERN_CLASS)
        }),
        one("parts_db.number_of_customers", |c, _| {
            addresses(c, |k| k == parts::AddressKind::Customer)
        }),
        one("parts_db.number_of_manufacturers_suppliers", |c, _| {
            addresses(c, |k| k != parts::AddressKind::Customer)
        }),
        // The tree's top nodes: the generic product groups the database has parts of.
        many("parts_db.name_of_the_configured_tree_node", |c, _| {
            tree(c).keys().map(|g| named(c, product_group(g))).collect()
        }),
        many("parts_db.quantity_in_the_configured_tree_node", |c, _| {
            tree(c).values().map(|n| count(*n)).collect()
        }),
        many("parts_db.type_of_the_configured_tree_node", |c, _| {
            tree(c)
                .keys()
                .map(|_| named(c, "Generic product group"))
                .collect()
        }),
    ]
}

fn addresses(ctx: &Context<'_>, keep: impl Fn(parts::AddressKind) -> bool) -> Option<Value> {
    count(
        ctx.doc
            .of_class(parts::ADDRESS_CLASS)
            .filter(|a| {
                keep(parts::AddressKind::from_code(
                    a.get(parts::ADDRESS_KIND_KEY)
                        .and_then(Value::as_int)
                        .unwrap_or(0),
                ))
            })
            .count(),
    )
}
