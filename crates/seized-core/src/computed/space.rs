//! Layout spaces, 3D items, cut-outs and model views (PRPB-022, PRPB-025 to PRPB-027).

use super::{Rule, Rules, flag, one, text};
use crate::derived::Context;
use crate::drilling::{self, DrillType, Subtype};
use crate::format::Choice;
use crate::function::CLASS as FUNCTION;
use crate::identifier::Block;
use crate::object::Object;
use crate::value::Value;
use crate::{devices3d, layout_space, mechanics3d, model_view, placement3d, routing3d};

pub(super) fn rules() -> Vec<(&'static str, Rules)> {
    vec![
        (layout_space::CLASS, layout_space_rules()),
        (model_view::CLASS, model_view_rules()),
        (FUNCTION, item_rules()),
        (FUNCTION, mechanical_rules()),
        (crate::drilling::CUTOUT_CLASS, cutout_rules()),
        (
            routing3d::PATH_CLASS,
            vec![one(routing3d::PATH_AUTOMATIC_LENGTH_KEY, |_, o| {
                Some(Value::Dec(routing3d::automatic_length(o)))
            })],
        ),
    ]
}

fn layout_space_rules() -> Rules {
    /// Its structure identifiers and its name.
    fn full(ctx: &Context<'_>, o: &Object) -> Option<Value> {
        let blocks: Vec<(Block, &str)> = layout_space::structure_blocks()
            .map(|b| (b, o.text(b.key())))
            .collect();
        let prefix = ctx.pages.syntax.format_blocks(blocks);
        let name = o.text(layout_space::NAME_KEY);
        if prefix.is_empty() {
            text(name)
        } else {
            text(format!("{prefix}/{name}"))
        }
    }
    vec![
        one("layout_space_name_full", full),
        one("layout_space_name_identifying", full),
        one("layout_space_name_in_reports", |_, o| {
            text(layout_space::label(o))
        }),
    ]
}

/// The layout space model view `o` shows.
fn space_of<'a>(ctx: &Context<'a>, o: &Object) -> Option<&'a Object> {
    ctx.doc.get(model_view::Settings::of(o)?.space)
}

fn model_view_rules() -> Rules {
    vec![
        one("model_view_layout_space_name", |c, o| {
            text(space_of(c, o)?.text(layout_space::NAME_KEY))
        }),
        one("model_view_layout_space_description", |c, o| {
            space_of(c, o)?.get(layout_space::DESCRIPTION_KEY).cloned()
        }),
        one("model_view_basic_item", |c, o| {
            let names: Vec<String> = model_view::Settings::of(o)?
                .items
                .iter()
                .filter_map(|id| Some(devices3d::label(c.doc, c.doc.get(*id)?)))
                .filter(|n| !n.is_empty())
                .collect();
            text(names.join(", "))
        }),
    ]
}

/// 3D item `o`; the rules below do not apply to other functions.
fn item(o: &Object) -> Option<&Object> {
    placement3d::is_item(o).then_some(o)
}

/// What an item is mounted on, when that is another item.
fn below<'a>(ctx: &Context<'a>, o: &Object) -> Option<&'a Object> {
    ctx.doc
        .get(item(o)?.parent?)
        .filter(|p| placement3d::is_item(p))
}

/// Whether item `o` has a child of the logic kind `kind` (P3D-018).
fn has(ctx: &Context<'_>, o: &Object, kind: crate::logic3d::Kind) -> Option<Value> {
    let item = item(o)?;
    flag(
        ctx.doc
            .children(item.id)
            .any(|x| crate::logic3d::kind(x) == Some(kind)),
    )
}

/// The mounting panel item `o` sits on, itself or through what carries it.
fn panel_of<'a>(ctx: &Context<'a>, o: &Object) -> Option<&'a Object> {
    std::iter::successors(below(ctx, o), |p| below(ctx, p))
        .find(|p| p.text(crate::function::DEFINITION_KEY) == mechanics3d::MOUNTING_PANEL_DEFINITION)
}

pub(super) fn item_rules() -> Rules {
    use crate::logic3d::Kind;
    let mut r = vec![
        one("item_designation", |_, o| {
            text(item(o)?.text(placement3d::NAME_KEY))
        }),
        one("full_item_designation", |c, o| {
            text(devices3d::label(c.doc, item(o)?))
        }),
        one("designation_of_the_part_placement_automatic", |c, o| {
            let dt = super::shown(c, item(o)?, crate::symbol_starter::DT_KEY);
            if dt.is_empty() {
                text(devices3d::label(c.doc, o))
            } else {
                text(dt)
            }
        }),
        one("grouping_sign_for_item_designation_automatic", |c, o| {
            text(mechanics3d::groupings(c.doc, item(o)?).into_iter().next()?)
        }),
        // Every grouping sign above the item, the enclosure's first, and its own name.
        one("designation_in_mechanics_structure", |c, o| {
            let mut path = mechanics3d::groupings(c.doc, item(o)?);
            path.reverse();
            path.push(o.text(placement3d::NAME_KEY).to_string());
            path.retain(|p| !p.is_empty());
            text(path.join("."))
        }),
        one("layout_space_name_of_the_part_placement", |c, o| {
            let space = placement3d::layout_space_of(c.doc, item(o)?)?;
            text(c.doc.get(space)?.text(layout_space::NAME_KEY))
        }),
        one("superior_mounting_surface", |c, o| {
            text(devices3d::label(c.doc, below(c, o)?))
        }),
        one("mounting_panel_identifying", |c, o| {
            text(devices3d::label(c.doc, panel_of(c, o)?))
        }),
        one("mounting_site_of_mounting_panel", |c, o| {
            panel_of(c, o)?.get("mounting_site_describing").cloned()
        }),
        one("has_base_points", |c, o| has(c, o, Kind::BasePoint)),
        one("has_mounting_grid", |c, o| has(c, o, Kind::MountingGrid)),
        one("has_mounting_lines", |c, o| has(c, o, Kind::MountingLine)),
        one("has_mounting_points", |c, o| has(c, o, Kind::MountingPoint)),
        one("thermal_design_air_conditioning_field_automatic", |c, o| {
            crate::thermal::field_of(c.doc, item(o)?).map(Value::Int)
        }),
        one("thermal_design_simultaneity_factor_automatic", |c, o| {
            let own = crate::thermal::number(item(o)?, crate::thermal::SIMULTANEITY_KEY);
            Some(Value::Dec(
                own.unwrap_or_else(|| crate::thermal::project_factor(c.doc)),
            ))
        }),
    ];
    r.extend(
        POINT_PROPERTIES
            .iter()
            .map(|(key, of)| (key.to_string(), Rule::Point(of))),
    );
    r
}

/// What a 3D item is and which trades it serves: its own trade, else its part's.
pub(super) fn mechanical_rules() -> Rules {
    use crate::trade::Trade;
    fn serves(ctx: &Context<'_>, o: &Object, t: Trade) -> Option<Value> {
        let own = crate::trade::of(item(o)?);
        let part = crate::placement3d::part_of(ctx.doc, o);
        let by_part = part
            .zip(t.part_key())
            .is_some_and(|(p, k)| matches!(p.get(k), Some(Value::Bool(true))));
        flag(t.includes(own) || by_part)
    }
    vec![
        one("object_name", |_, o| {
            text(item(o)?.text(placement3d::NAME_KEY))
        }),
        one("trade_electrical_engineering", |c, o| {
            serves(c, o, Trade::ElectricalEngineering)
        }),
        one("trade_fluid_power", |c, o| serves(c, o, Trade::FluidPower)),
        one("trade_process_engineering", |c, o| {
            serves(c, o, Trade::ProcessEngineering)
        }),
    ]
}

/// Properties of a placement's connection points (RTE-012), and the pattern point property
/// each reads.
const POINT_PROPERTIES: [(&str, &str); 40] = [
    (
        "connection_point_pattern_additional_length",
        "additional_length",
    ),
    (
        "connection_point_pattern_bus_interface_name",
        "bus_interface_name",
    ),
    (
        "connection_point_pattern_connection_category",
        "connection_category",
    ),
    (
        "connection_point_pattern_connection_dimension",
        "connection_dimension",
    ),
    (
        "connection_point_pattern_dual_sleeve_prescribed",
        "dual_sleeve_prescribed",
    ),
    (
        "connection_point_pattern_internal_external_index",
        "internal_external_index",
    ),
    ("connection_point_pattern_level", "level"),
    ("connection_point_pattern_max_awg", "max_awg"),
    (
        "connection_point_pattern_max_cross_section",
        "max_cross_section",
    ),
    (
        "connection_point_pattern_max_number_of_connections",
        "max_number_of_connections",
    ),
    ("connection_point_pattern_min_awg", "min_awg"),
    (
        "connection_point_pattern_min_cross_section",
        "min_cross_section",
    ),
    (
        "connection_point_pattern_plug_designation",
        "plug_designation",
    ),
    (
        "connection_point_pattern_routing_direction",
        "routing_direction",
    ),
    (
        "connection_point_pattern_terminal_designation",
        "terminal_designation",
    ),
    (
        "connection_point_pattern_wire_termination_processing_3d_panel",
        "wire_termination_processing_3d_panel_layout",
    ),
    ("connection_point_pattern_x_position", "x_position"),
    ("connection_point_pattern_x_vector", "x_vector"),
    ("connection_point_pattern_y_position", "y_position"),
    ("connection_point_pattern_y_vector", "y_vector"),
    ("connection_point_pattern_z_position", "z_position"),
    ("connection_point_pattern_z_vector", "z_vector"),
    ("clamping_space_offset", "clamping_space_offset"),
    ("max_tightening_torque", "max_tightening_torque"),
    ("min_tightening_torque", "min_tightening_torque"),
    ("shaft_diameter", "shaft_diameter"),
    ("socket_size", "socket_size"),
    ("stripping_length", "stripping_length"),
    ("x_end_point_clamping_space", "x_end_point_clamping_space"),
    ("x_position_tool", "x_position_tool"),
    (
        "x_starting_point_clamping_space",
        "x_starting_point_clamping_space",
    ),
    ("x_vector_tool", "x_vector_tool"),
    ("y_end_point_clamping_space", "y_end_point_clamping_space"),
    ("y_position_tool", "y_position_tool"),
    (
        "y_starting_point_clamping_space",
        "y_starting_point_clamping_space",
    ),
    ("y_vector_tool", "y_vector_tool"),
    ("z_end_point_clamping_space", "z_end_point_clamping_space"),
    ("z_position_tool", "z_position_tool"),
    (
        "z_starting_point_clamping_space",
        "z_starting_point_clamping_space",
    ),
    ("z_vector_tool", "z_vector_tool"),
];

/// Property `of` of each connection point of item `o`, in the pattern's order.
pub(super) fn points(ctx: &Context<'_>, o: &Object, of: &str) -> Vec<Option<Value>> {
    if item(o).is_none() {
        return Vec::new();
    }
    let key = format!("cpp_point.{of}");
    routing3d::point_objects(ctx.doc, o, &ctx.completion)
        .into_iter()
        .map(|p| p.get(&key).cloned())
        .collect()
}

/// Dimension `n` of cut-out `o` when its drill type is one of `kinds`.
fn dimension(o: &Object, n: usize, kinds: &[DrillType]) -> Option<Value> {
    let (c, _) = drilling::cutout_of(o)?;
    kinds
        .contains(&c.kind)
        .then_some(Value::Dec(c.dimensions[n]))
}

pub(super) fn cutout_rules() -> Rules {
    use DrillType::*;
    vec![
        one("cut_out_diameter_of_the_hole", |_, o| {
            dimension(o, 0, &[Drill])
        }),
        one("cut_out_nominal_diameter_of_the_threaded_hole", |c, o| {
            text(format!(
                "M{}",
                dimension(o, 0, &[Thread])?.display(&c.display)
            ))
        }),
        one("cut_out_edge_length", |_, o| {
            dimension(o, 0, &[Hexagon, Octagon])
        }),
        one("cut_out_length", |_, o| dimension(o, 0, &[Slot])),
        one("cut_out_width", |c, o| {
            text(dimension(o, 0, &[Rectangle])?.display(&c.display))
        }),
        one("cut_out_height", |c, o| {
            text(dimension(o, 1, &[Rectangle, Slot])?.display(&c.display))
        }),
        one("cut_out_radius_chamfer_distance", |_, o| {
            let (c, _) = drilling::cutout_of(o)?;
            (c.kind == Rectangle && c.subtype != Subtype::Square)
                .then_some(Value::Dec(c.dimensions[2]))
        }),
        one("cut_out_outline", |c, o| {
            let (cut, _) = drilling::cutout_of(o)?;
            if cut.kind == Outline {
                text(cut.outline)
            } else {
                super::named(c, cut.kind.name())
            }
        }),
        one("layout_space_name_of_the_part_placement", |c, o| {
            let space = placement3d::layout_space_of(c.doc, c.doc.get(o.parent?)?)?;
            text(c.doc.get(space)?.text(layout_space::NAME_KEY))
        }),
    ]
}
