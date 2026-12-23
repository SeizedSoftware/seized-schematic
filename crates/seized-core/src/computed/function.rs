//! Functions: their device tag taken apart, their device, definition, parts, PLC card and
//! connection point targets.

use super::structure::{self, Aspect};
use super::{Rules, flag, many, named, one, shown, text};
use crate::connection_data::LengthUnit;
use crate::derived::Context;
use crate::device_tag::{self, DeviceIdentifier};
use crate::function::{self, CLASS, Function, Representation};
use crate::function_definitions::ReportRole;
use crate::identifier::Block;
use crate::object::Object;
use crate::part_reference as pr;
use crate::props::class;
use crate::value::Value;

pub(super) fn rules() -> Vec<(&'static str, Rules)> {
    let mut r = structure::rules(
        CLASS,
        &[
            ("_visible", Aspect::Visible),
            ("_main_identifier", Aspect::Main),
            ("_sub_identifier_complete", Aspect::SubComplete),
            ("_main_identifier_description", Aspect::MainDescription),
        ],
    );
    r.extend(device_tag_rules());
    r.extend(device_rules());
    r.extend(definition_rules());
    r.extend(part_rules());
    r.extend(cable_rules());
    r.extend(plc_rules());
    r.extend(point_rules());
    r.extend(place_rules());
    r.extend(page_rules());
    r.extend(symbol_rules());
    vec![(CLASS, r)]
}

// Device tags (PRPB-006).

/// The device identifier of `o` as (superior, nested): `A1-K2` in a device box is `A1` and
/// `K2`; without nesting the second is empty.
fn nested<'a>(ctx: &Context<'_>, o: &'a Object) -> (&'a str, &'a str) {
    let id = o.text(Block::Device.key());
    id.rsplit_once(ctx.completion.syntax.sign(Block::Device))
        .unwrap_or((id, ""))
}

fn superior(ctx: &Context<'_>, o: &Object) -> DeviceIdentifier {
    DeviceIdentifier::parse(nested(ctx, o).0)
}

fn subordinate(ctx: &Context<'_>, o: &Object) -> DeviceIdentifier {
    DeviceIdentifier::parse(nested(ctx, o).1)
}

/// A device identifier with the device sign.
fn signed(ctx: &Context<'_>, id: &str) -> Option<Value> {
    if id.is_empty() {
        return None;
    }
    text(format!("{}{id}", ctx.completion.syntax.sign(Block::Device)))
}

/// The identifying blocks of `o`'s device structure that have a value here.
fn identifying(ctx: &Context<'_>, o: &Object) -> Vec<&'static str> {
    let scheme = ctx.completion.structures.for_function(o);
    device_tag::blocks_of(o)
        .iter()
        .filter(|(b, v)| !v.is_empty() && (*b == Block::Device || scheme.identifies(*b)))
        .map(|(b, _)| b.label())
        .collect()
}

/// The terminal or pin designation that names `o` within its strip or plug.
fn own_designation(o: &Object) -> Option<&str> {
    (crate::terminal::is_terminal(o) || crate::plug::is_pin(o))
        .then(|| crate::terminal::designation(o))
        .filter(|d| !d.is_empty())
}

/// `dt` naming the function itself: a terminal's or pin's designation behind it.
fn name(o: &Object, dt: &str) -> Option<Value> {
    match own_designation(o) {
        Some(d) => text(format!("{dt}:{d}")),
        None => text(dt),
    }
}

/// The parts of a fluid device tag (ISO 1219-2, FLU-017).
fn fluid(o: &Object) -> Option<crate::fluid_tag::Parts> {
    crate::fluid_tag::is_fluid(o)
        .then(|| crate::fluid_tag::Parts::parse(o.text(Block::Device.key())))
        .flatten()
}

/// The plant number of a fluid device: its function designation (ADR-0108).
pub(super) fn plant(o: &Object) -> Option<&str> {
    crate::fluid_tag::is_fluid(o)
        .then(|| o.text(Block::FunctionDesignation.key()))
        .filter(|v| !v.is_empty())
}

fn device_tag_rules() -> Rules {
    vec![
        one("dt_identifying", |c, o| {
            text(Function(o).device_key(&c.completion))
        }),
        one("dt_project_structures_only", |c, o| {
            let blocks = device_tag::blocks_of(o);
            text(
                c.completion.syntax.format_blocks(
                    blocks
                        .iter()
                        .filter(|(b, _)| *b != Block::Device)
                        .map(|(b, v)| (*b, v.as_str())),
                ),
            )
        }),
        one("dt_full_without_project_structures", |_, o| {
            text(o.text(Block::Device.key()))
        }),
        one(
            "dt_full_without_project_structures_with_preceding_sign",
            |c, o| signed(c, o.text(Block::Device.key())),
        ),
        one("dt_identifying_without_subordinate_dt", |c, o| {
            let (upper, lower) = nested(c, o);
            let whole = Function(o).device_key(&c.completion);
            if lower.is_empty() {
                return text(whole);
            }
            let cut = lower.len() + c.completion.syntax.sign(Block::Device).len();
            (!upper.is_empty()).then(|| text(&whole[..whole.len().checked_sub(cut)?]))?
        }),
        one("dt_superior_without_project_structures", |c, o| {
            let (upper, lower) = nested(c, o);
            (!lower.is_empty()).then(|| text(upper))?
        }),
        one(
            "dt_superior_without_project_structures_with_preceding_sign",
            |c, o| {
                let (upper, lower) = nested(c, o);
                (!lower.is_empty()).then(|| signed(c, upper))?
            },
        ),
        one("dt_subordinate_without_project_structures", |c, o| {
            text(nested(c, o).1)
        }),
        one(
            "dt_subordinate_without_project_structures_with_preceding_sign",
            |c, o| signed(c, nested(c, o).1),
        ),
        one("dt_prefix", |c, o| text(superior(c, o).prefix)),
        one("dt_identifier", |c, o| text(superior(c, o).letters)),
        one("dt_counter", |c, o| text(superior(c, o).counter)),
        one("dt_subcounter", |c, o| text(superior(c, o).subcounter)),
        one("dt_subordinate_prefix", |c, o| {
            text(subordinate(c, o).prefix)
        }),
        one("dt_subordinate_identifier", |c, o| {
            text(subordinate(c, o).letters)
        }),
        one("dt_subordinate_counter", |c, o| {
            text(subordinate(c, o).counter)
        }),
        one("dt_subordinate_subcounter", |c, o| {
            text(subordinate(c, o).subcounter)
        }),
        one("identifying_dt_elements", |c, o| {
            text(identifying(c, o).join(", "))
        }),
        one("identifying_name_elements", |c, o| {
            let mut v = identifying(c, o);
            if own_designation(o).is_some() {
                v.push("Terminal / pin designation");
            }
            text(v.join(", "))
        }),
        one("name_full", |c, o| {
            name(o, &Function(o).device_tag(&c.completion.syntax))
        }),
        one("name_identifying", |c, o| {
            name(o, &Function(o).device_key(&c.completion))
        }),
        one("name_visible", |c, o| {
            name(o, &shown(c, o, crate::symbol_starter::DT_KEY))
        }),
        one("media_code", |_, o| text(fluid(o)?.media)),
        one("circuit_number", |_, o| text(fluid(o)?.circuit.to_string())),
        one("item_number_2", |_, o| text(fluid(o)?.item.to_string())),
        one("higher_level_function_number_main_identifier", |c, o| {
            let v = plant(o)?;
            let sep = c.completion.syntax.separator(Block::FunctionDesignation);
            text(v.split(sep).next().unwrap_or(v))
        }),
        one("higher_level_function_number_visible", |c, o| {
            let v = plant(o)?;
            let around = crate::boxes::context(c.doc, o, &c.completion);
            (around.block(Block::FunctionDesignation) != v).then(|| text(v))?
        }),
    ]
}

// The device a function belongs to.

/// The main function of `o`'s device.
fn main_of<'a>(ctx: &Context<'a>, o: &Object) -> Option<&'a Object> {
    ctx.device(o.id)
        .iter()
        .filter_map(|id| ctx.doc.get(*id))
        .find(|f| Function(f).is_main())
}

/// Whether `o` exists in representation `r`: some function of its device is shown so. The
/// terminals of a strip share its DT, so among them the same designation counts.
fn exists_as(ctx: &Context<'_>, o: &Object, r: Representation) -> Option<Value> {
    let designation = own_designation(o);
    flag(
        ctx.device(o.id)
            .iter()
            .filter_map(|id| ctx.doc.get(*id))
            .any(|f| {
                Function(f).representation() == r
                    && (designation.is_none() || own_designation(f) == designation)
            }),
    )
}

/// Whether a cross-reference target `keep` passes, written as cross-references are.
fn references(ctx: &Context<'_>, o: &Object, keep: impl Fn(Function<'_>) -> bool) -> Option<Value> {
    let refs: Vec<String> =
        crate::xref::targets(ctx.doc, o, &ctx.completion, &ctx.xref, &ctx.pages)
            .into_iter()
            .filter(|g| keep(Function(g)))
            .map(|g| crate::xref::location(ctx.doc, g, o.parent, &ctx.pages, &ctx.xref.format))
            .filter(|t| !t.is_empty())
            .collect();
    text(crate::xref::layout(
        &refs,
        ctx.xref.per_line,
        ctx.xref.by_column,
    ))
}

fn device_rules() -> Rules {
    let mut v = vec![
        one("function_definition_of_main_function", |c, o| {
            named(c, Function(main_of(c, o)?).definition()?.name())
        }),
        one("technical_characteristics_of_main_function", |c, o| {
            text(shown(c, main_of(c, o)?, pr::TECHNICAL_FUNCTION_KEY))
        }),
        // The text every function of the device with a text has; none when they differ.
        one("function_text_common", |c, o| {
            let device = c.device(o.id);
            let mut texts = device
                .iter()
                .filter_map(|id| c.doc.get(*id)?.get(function::FUNCTION_TEXT_KEY))
                .filter(|v| !v.display(&c.display).is_empty());
            let first = texts.next()?;
            texts.all(|t| t == first).then(|| first.clone())
        }),
        // Several functions form its device: navigators list them beneath it.
        one("grouped_by_device", |c, o| flag(c.device(o.id).len() > 1)),
        one("cross_reference_only_main_functions", |c, o| {
            references(c, o, |g| g.is_main())
        }),
        one("overview_cross_reference", |c, o| {
            references(c, o, |g| g.representation() == Representation::Overview)
        }),
        one("distributed_terminals_cross_reference", |c, o| {
            if !crate::distributed::is_distributed(o) {
                return None;
            }
            references(c, o, |_| true)
        }),
        // Every placement of the device, in page order.
        many("all_placements", |c, o| {
            let device = c.device(o.id);
            let mut placed: Vec<&Object> = device
                .iter()
                .filter_map(|id| c.doc.get(*id))
                .filter(|f| Function(f).is_placed(c.doc))
                .collect();
            crate::xref::graphic_order(c.doc, &c.pages, &mut placed);
            placed
                .into_iter()
                .take(50)
                .map(|f| {
                    text(crate::xref::location(
                        c.doc,
                        f,
                        None,
                        &c.pages,
                        &c.xref.format,
                    ))
                })
                .collect()
        }),
        one("device_group_main_function", |c, o| {
            let group = crate::groups::device_group_of(c.doc, o.id)?;
            let (a, b) = crate::groups::device_group_mains(c.doc, group)?;
            flag(o.id == a || o.id == b)
        }),
        one("dt_identifying_of_device_group_main_function", |c, o| {
            let group = crate::groups::device_group_of(c.doc, o.id)?;
            let (main, _) = crate::groups::device_group_mains(c.doc, group)?;
            text(Function(c.doc.get(main)?).device_key(&c.completion))
        }),
        // FUN-023: what a comparison of properties reads of the contact image.
        one(
            "revision_contact_image_text_for_property_comparison",
            |c, o| {
                crate::contact_image::of(c.doc, o)?;
                let entries: Vec<String> =
                    crate::contact_image::entries(c.doc, o, &c.completion, &c.xref, &c.pages)
                        .into_iter()
                        .map(|e| {
                            format!("{} {}", e.designations.join(" "), e.location)
                                .trim()
                                .to_string()
                        })
                        .collect();
                text(entries.join("; "))
            },
        ),
        // The sign between a strip's or plug's DT and the designations in it.
        one(
            "separator_for_terminal_strip_and_plug_definitions",
            |_, o| {
                (crate::terminal::is_strip_definition(o) || crate::plug::is_plug_definition(o))
                    .then(|| text(":"))?
            },
        ),
    ];
    type Exists = super::One;
    let shown_as: [(&str, Exists); 12] = [
        (
            "function_exists_with_multi_line_representation_type",
            |c, o| exists_as(c, o, Representation::MultiLine),
        ),
        (
            "function_exists_with_single_line_representation_type",
            |c, o| exists_as(c, o, Representation::SingleLine),
        ),
        (
            "function_exists_with_overview_representation_type",
            |c, o| exists_as(c, o, Representation::Overview),
        ),
        (
            "function_exists_with_pair_cross_reference_representation_type",
            |c, o| exists_as(c, o, Representation::PairCrossReference),
        ),
        (
            "function_exists_with_p_and_i_diagram_representation",
            |c, o| exists_as(c, o, Representation::PAndI),
        ),
        (
            "function_exists_with_topology_representation_type",
            |c, o| exists_as(c, o, Representation::Topology),
        ),
        (
            "function_exists_with_functional_representation_type",
            |c, o| exists_as(c, o, Representation::Functional),
        ),
        (
            "function_exists_with_function_overview_fluid_power",
            |c, o| exists_as(c, o, Representation::FluidFunctionOverview),
        ),
        (
            "function_exists_with_additional_representation_multi_line",
            |c, o| exists_as(c, o, Representation::AdditionalMultiLine),
        ),
        (
            "function_exists_with_additional_representation_fluid_power",
            |c, o| exists_as(c, o, Representation::AdditionalFluidPower),
        ),
        (
            "function_exists_with_additional_representation_p_and_i",
            |c, o| exists_as(c, o, Representation::AdditionalPAndI),
        ),
        (
            "function_exists_with_fluid_power_representation_type",
            |c, o| exists_as(c, o, Representation::FluidPower),
        ),
    ];
    let known = crate::props::PropertyRegistry::shared();
    v.extend(
        shown_as
            .into_iter()
            .filter(|(k, _)| known.get(CLASS, k).is_some())
            .map(|(k, f)| one(k, f)),
    );
    v
}

// Its definition.

fn path(ctx: &Context<'_>, o: &Object, level: usize) -> Option<Value> {
    named(ctx, Function(o).definition()?.path.get(level)?)
}

fn definition_rules() -> Rules {
    vec![
        one("function_definition", |c, o| path(c, o, 4)),
        one("function_definition_area", |c, o| path(c, o, 1)),
        one("function_definition_category", |c, o| path(c, o, 2)),
        one("function_definition_group", |c, o| path(c, o, 3)),
        // The definition in words: where it is in the library, from the discipline down.
        one("function_definition_description", |c, o| {
            let d = Function(o).definition()?;
            let names: Vec<String> = d
                .path
                .iter()
                .map(|p| c.translate(&c.display.lang.0, p))
                .collect();
            text(names.join(" / "))
        }),
        one("can_have_parts_data", |_, o| {
            flag(Function(o).takes_parts())
        }),
    ]
}

// Its parts.

/// Part property `key` of each part row of `o`, from the project's copies.
fn of_parts(ctx: &Context<'_>, o: &Object, key: &str) -> Vec<Option<Value>> {
    pr::references(ctx.doc, o.id)
        .into_iter()
        .map(|r| {
            pr::stored(ctx.doc, r.text(pr::NUMBER_KEY), r.text(pr::VARIANT_KEY))?
                .props
                .get(key, 0)
                .cloned()
        })
        .collect()
}

fn part_rules() -> Rules {
    vec![
        many("identifier_for_reports", |c, o| {
            of_parts(c, o, "part.identifier_for_reports")
        }),
        many("type_designation_of_part", |c, o| {
            of_parts(c, o, "part.type_number")
        }),
        many("part_designation", |c, o| {
            of_parts_slot(c, o, "part.part_designation_n", 1)
        }),
        one("x_extension_of_part", |c, o| {
            Some(Value::Dec(
                crate::devices3d::part_dimensions(c.doc, o.id)?.0,
            ))
        }),
        one("y_extension_of_part", |c, o| {
            Some(Value::Dec(
                crate::devices3d::part_dimensions(c.doc, o.id)?.1,
            ))
        }),
        // The name of the first part's template the function stands for.
        one("function_template_description", |c, o| {
            let r = pr::references(c.doc, o.id).into_iter().next()?;
            let part = pr::stored(c.doc, r.text(pr::NUMBER_KEY), r.text(pr::VARIANT_KEY))?;
            let own = Function(o).definition()?;
            let t = crate::function_template::templates(c.doc, part.id)
                .into_iter()
                .find(|t| {
                    crate::function_definitions::library()
                        .get(t.text(crate::function_template::DEFINITION_KEY))
                        .is_some_and(|d| own.fits(d))
                })?;
            t.get("func_tpl.description").cloned()
        }),
    ]
}

/// [`of_parts`] for one slot of an indexed part property.
fn of_parts_slot(ctx: &Context<'_>, o: &Object, key: &str, slot: u16) -> Vec<Option<Value>> {
    pr::references(ctx.doc, o.id)
        .into_iter()
        .map(|r| {
            pr::stored(ctx.doc, r.text(pr::NUMBER_KEY), r.text(pr::VARIANT_KEY))?
                .props
                .get(key, slot)
                .cloned()
        })
        .collect()
}

// Cables (PRPB-001).

/// Cable `o`'s length in the project's unit.
fn project_length(ctx: &Context<'_>, o: &Object) -> Option<f64> {
    let own = o.get(crate::cable::LENGTH_KEY).and_then(Value::as_dec)?;
    let unit = crate::cable::length_unit_of(o, ctx.project_length_unit);
    Some(unit.convert(own, ctx.project_length_unit, ctx.project_length_unit))
}

/// A number with a length unit behind it, as the project writes units.
pub(super) fn with_length_unit(ctx: &Context<'_>, value: f64, unit: LengthUnit) -> Option<Value> {
    use crate::format::Choice;
    let number = Value::Dec(value).display(&ctx.display);
    text(ctx.display.with_unit(&number, unit.name()))
}

/// The end of cable `o` at `key` with the plug designation of the function there.
fn end_with_plug(ctx: &Context<'_>, o: &Object, source: bool) -> Option<Value> {
    if !crate::cable::is_cable(o) {
        return None;
    }
    let cable = crate::cable::cable_of(ctx.doc, o.id, &ctx.completion)?;
    let (s, t) =
        crate::cable::source_target(ctx.doc, &cable, &ctx.completion, &ctx.pages, ctx.cable_ends)?;
    let end = ctx.doc.get(if source { s } else { t })?;
    let dt = device_tag::shown(ctx.doc, end, &ctx.completion);
    let plug = end.text(crate::plc::PLUG_KEY);
    if plug.is_empty() {
        text(dt)
    } else {
        text(format!("{dt}:{plug}"))
    }
}

fn cable_rules() -> Rules {
    vec![
        one("cables_source_with_plug_designation", |c, o| {
            end_with_plug(c, o, true)
        }),
        one("cables_target_with_plug_designation", |c, o| {
            end_with_plug(c, o, false)
        }),
        one("cable_conduit_length_full", |c, o| {
            let own = o.get(crate::cable::LENGTH_KEY).and_then(Value::as_dec)?;
            with_length_unit(
                c,
                own,
                crate::cable::length_unit_of(o, c.project_length_unit),
            )
        }),
        one("cable_conduit_length_in_unit_of_the_project", |c, o| {
            project_length(c, o).map(Value::Dec)
        }),
        one("cable_conduit_length_with_unit_of_project", |c, o| {
            with_length_unit(c, project_length(c, o)?, c.project_length_unit)
        }),
        one(
            "cable_conduit_unit_for_cross_section_diameter_automatic",
            |c, o| {
                o.get(crate::cable::CROSS_SECTION_KEY)?;
                super::connection::section_unit(c, o, crate::cable::CROSS_SECTION_UNIT_KEY)
            },
        ),
    ]
}

// PLC (PRPB-002, PRPB-004): what a function takes from its card when it has none itself.

fn from_card(ctx: &Context<'_>, o: &Object, key: &str) -> Option<Value> {
    crate::plc::kind(o)?;
    let own = |x: &Object| {
        x.get(key)
            .filter(|v| !v.display(&ctx.display).is_empty())
            .cloned()
    };
    own(o).or_else(|| {
        own(crate::plc::card(
            ctx.doc,
            ctx.doc.get(o.id)?,
            &ctx.completion,
        )?)
    })
}

fn plc_rules() -> Rules {
    use crate::plc;
    vec![
        one("logical_network_name_indirect", |c, o| {
            from_card(c, o, plc::LOGICAL_NETWORK_KEY)
        }),
        one("plc_card_is_placed_on_rack_id_indirect", |c, o| {
            from_card(c, o, plc::ON_RACK_KEY)
        }),
        one("physical_network_bus_id_item_number_indirect", |c, o| {
            from_card(c, o, plc::BUS_ID_KEY)
        }),
        one("physical_network_bus_id_item_number_indirect_2", |c, o| {
            from_card(c, o, plc::BUS_ID_2_KEY)
        }),
        one("physical_network_name_indirect", |c, o| {
            from_card(c, o, plc::PHYSICAL_NETWORK_KEY)
        }),
        one("position_slot_module_indirect", |c, o| {
            from_card(c, o, plc::POSITION_KEY)
        }),
        one("start_address_of_plc_card_indirect", |c, o| {
            from_card(c, o, plc::START_ADDRESS_KEY)
        }),
        // The start address that counts for the function: its subdevice's, else the card's.
        one("start_address_of_plc_card_indirect_computed", |c, o| {
            plc::kind(o)?;
            let card = plc::card(c.doc, c.doc.get(o.id)?, &c.completion)?;
            let output = o.text(function::DEFINITION_KEY).contains("_do")
                || o.text(function::DEFINITION_KEY).contains("_ao");
            plc::subdevice_start(card, o, output)
                .and_then(text)
                .or_else(|| text(card.text(plc::START_ADDRESS_KEY)))
        }),
        one("bus_interface_name_indirect", |c, o| {
            from_card(c, o, plc::INTERFACE_KEY)
        }),
        one(
            "bus_interface_main_bus_port_indirect",
            |c, o| match from_card(c, o, plc::MAIN_PORT_KEY)? {
                Value::Bool(b) => flag(b),
                _ => None,
            },
        ),
        one("bus_system_indirect", |c, o| {
            from_card(c, o, plc::BUS_SYSTEM_KEY)
        }),
        one("bus_interface_name_with_plug_designation", |_, o| {
            let interface = o.text(plc::INTERFACE_KEY);
            match o.text(plc::PLUG_KEY) {
                _ if interface.is_empty() => None,
                "" => text(interface),
                plug => text(format!("{interface}:{plug}")),
            }
        }),
        one("plc_address_with_displayed_dt", |c, o| {
            let address = o.text(plc::ADDRESS_KEY);
            if address.is_empty() {
                return None;
            }
            let dt = shown(c, o, crate::symbol_starter::DT_KEY);
            text(format!("{dt} {address}").trim())
        }),
    ]
}

// Connection points.

/// The designations of `o`'s connection points that have one.
fn designations(o: &Object) -> Vec<&str> {
    (1..=Function(o).point_count().min(usize::from(u16::MAX)))
        .filter_map(|p| {
            o.props
                .get(crate::symbol::POINT_DESIGNATION, p as u16)?
                .as_text()
        })
        .filter(|d| !d.is_empty())
        .collect()
}

/// The designations behind plug designation `plug`: `X1:1`, `X1:2`.
fn with_plug(o: &Object, plug: &str) -> Option<Value> {
    let d = designations(o);
    if d.is_empty() || plug.is_empty() {
        return text(d.join(" "));
    }
    let all: Vec<String> = d.iter().map(|d| format!("{plug}:{d}")).collect();
    text(all.join(" "))
}

/// For each connection point of `o`, what its connections lead to, the DT of each end as
/// `dt` writes it.
fn targets(ctx: &Context<'_>, o: &Object, dt: impl Fn(&Object) -> String) -> Vec<Option<Value>> {
    let n = Function(o).point_count();
    let mut found: Vec<Vec<String>> = vec![Vec::new(); n];
    for k in crate::connection::connections(ctx.doc) {
        let (Some(s), Some(t)) = (k.source(), k.target()) else {
            continue;
        };
        for (here, there) in [(s, t), (t, s)] {
            if here.function != o.id {
                continue;
            }
            let (Some(list), Some(f)) = (
                here.point.checked_sub(1).and_then(|p| found.get_mut(p)),
                ctx.doc.get(there.function),
            ) else {
                continue;
            };
            list.push(crate::connection::end_name(&dt(f), f, there.point));
        }
    }
    found
        .into_iter()
        .map(|mut v| {
            v.sort();
            v.dedup();
            text(v.join("; "))
        })
        .collect()
}

fn point_rules() -> Rules {
    vec![
        many("name_of_target_connection_point", |c, o| {
            targets(c, o, |f| device_tag::shown(c.doc, f, &c.completion))
        }),
        many("name_of_target_connection_point_full", |c, o| {
            targets(c, o, |f| Function(f).device_tag(&c.completion.syntax))
        }),
        one(
            "connection_point_designation_with_plug_designation",
            |_, o| with_plug(o, o.text(crate::plc::PLUG_KEY)),
        ),
        one(
            "connection_point_designation_with_plug_designation_automatic",
            |c, o| with_plug(o, &shown(c, o, crate::plc::PLUG_AUTOMATIC_KEY)),
        ),
        one("connection_point_designation_with_displayed_dt", |c, o| {
            let dt = shown(c, o, crate::symbol_starter::DT_KEY);
            let all: Vec<String> = designations(o)
                .iter()
                .map(|d| format!("{dt}:{d}"))
                .collect();
            text(all.join(" "))
        }),
        one(
            "name_complete_with_connection_point_designations",
            |c, o| {
                let dt = Function(o).device_tag(&c.completion.syntax);
                let d = designations(o);
                if dt.is_empty() || d.is_empty() {
                    return text(dt);
                }
                text(format!("{dt}:{}", d.join(",")))
            },
        ),
        // The one potential type its points carry; none when they differ.
        one("potential_type_of_connection_points", |_, o| {
            let logic = Function(o).logic();
            let mut kinds = logic
                .iter()
                .map(|p| p.potential)
                .filter(|p| *p != crate::point_logic::Potential::Undefined);
            let first = kinds.next()?;
            kinds.all(|k| k == first).then(|| Value::Int(first.code()))
        }),
        // What tells functions of one DT apart: a PLC point's plug and designation, a
        // terminal's or pin's designation.
        one("additional_identifying_name_element", |_, o| {
            let role = Function(o).definition()?.report;
            match role {
                ReportRole::PlcPoint => with_plug(o, o.text(crate::plc::PLUG_KEY)),
                _ => own_designation(o).and_then(text),
            }
        }),
    ]
}

// Where it lies.

/// The page of `o` and the point it is placed at.
fn place<'a>(ctx: &Context<'a>, o: &Object) -> Option<(&'a Object, seized_geom::Point)> {
    let page = ctx.doc.get(o.parent?).filter(|p| p.class == class::PAGE)?;
    Some((page, crate::boxes::anchor(o)?))
}

/// The page, column and row of a placed function: what lists sort and filter placements by.
pub(super) fn place_rules() -> Rules {
    vec![
        one("column_number", |c, o| {
            let (page, at) = place(c, o)?;
            text(crate::plot_frame::column_at(c.doc, page, at.x))
        }),
        one("row_number", |c, o| {
            let (page, at) = place(c, o)?;
            text(crate::plot_frame::row_at(c.doc, page, at.y))
        }),
        one("page_description", |c, o| {
            place(c, o)?.0.get("page_description").cloned()
        }),
        // The function's place in the drawing, whatever cross-references leave out.
        one("graphical_placement", |c, o| {
            let mut f = c.xref.format.clone();
            f.page = crate::xref::PageShown::Always;
            f.page_only = false;
            f.full_structure = true;
            text(crate::xref::location(c.doc, o, None, &c.pages, &f))
        }),
    ]
}

/// The page of a placed function, by the names the catalogue gives a reference to a page.
pub(super) fn page_rules() -> Rules {
    vec![
        one("page_name", |c, o| text(place(c, o)?.0.text("page_name"))),
        one("page_name_full", |c, o| {
            text(crate::page::PageRef(place(c, o)?.0).full_name(&c.pages))
        }),
        one("page_type", |c, o| {
            named(c, crate::page::PageRef(place(c, o)?.0).page_type().label())
        }),
        one("representation_type_report_type", |_, o| {
            text(Function(o).representation().label())
        }),
    ]
}

// Its symbol.

fn symbol(ctx: &Context<'_>, o: &Object) -> Option<crate::symbol::Symbol> {
    let s = crate::component::SymbolRef::of(o)?;
    crate::project_symbols::find(ctx.doc, &s.library, s.number)
}

/// A component's symbol by name: it stores the library and the number only.
pub(super) fn symbol_rules() -> Rules {
    vec![
        one("symbol_name", |c, o| text(symbol(c, o)?.name)),
        one("symbol_description_function", |c, o| {
            text(symbol(c, o)?.description)
        }),
    ]
}
