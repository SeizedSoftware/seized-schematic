//! Connections, their definition points and interruption points (PRPB-007 to PRPB-015).

use super::structure::{self, Aspect};
use super::{Rules, flag, many, named, one, text};
use crate::connection::{CLASS, ConnectionRef, End};
use crate::connection_data::{self as data, CrossSectionUnit, LengthUnit};
use crate::derived::Context;
use crate::device_tag;
use crate::format::Choice;
use crate::function::Function;
use crate::identifier::Block;
use crate::object::Object;
use crate::value::Value;

/// A numbered variant of a connection's parts, and its subset of a length.
const SUBSET_KEY: &str = "subset_length";
const SUBSET_SLOTS: u16 = 50;

pub(super) fn rules() -> Vec<(&'static str, Rules)> {
    let mut c = structure::rules(
        CLASS,
        &[
            ("_automatic", Aspect::Whole),
            ("_main_identifier_automatic", Aspect::Main),
            ("_with_preceding_sign", Aspect::WithSign),
            ("_description", Aspect::Description),
            ("_main_identifier_description", Aspect::MainDescription),
            ("_sub_identifier_description", Aspect::SubDescriptions),
        ],
    );
    c.extend(end_rules());
    c.extend(data_rules());
    c.extend(fluid_rules());
    vec![
        (CLASS, c),
        (crate::definition_point::CLASS, definition_point_rules()),
        (crate::interruption::CLASS, interruption_rules()),
    ]
}

/// The function at one end of connection `o`, and its point.
fn end<'a>(ctx: &Context<'a>, o: &Object, source: bool) -> Option<(&'a Object, End)> {
    let k = ConnectionRef(o);
    let e = if source { k.source() } else { k.target() }?;
    Some((ctx.doc.get(e.function)?, e))
}

/// Where the function at an end lies, as cross-references write places.
fn placement(ctx: &Context<'_>, o: &Object, source: bool) -> Option<Value> {
    let (f, _) = end(ctx, o, source)?;
    text(crate::xref::location(
        ctx.doc,
        f,
        None,
        &ctx.pages,
        &ctx.xref.format,
    ))
}

/// Whether the point at an end is internal or external, as the connection point patterns
/// count it (1 internal, 2 external); nothing where the function has no internal points.
fn side(ctx: &Context<'_>, o: &Object, source: bool) -> Option<Value> {
    let (f, e) = end(ctx, o, source)?;
    let sides = crate::terminal::internal_sides(ctx.doc, f);
    if !crate::terminal::is_terminal(f) && !sides.contains(&true) {
        return None;
    }
    let internal = *sides.get(e.point.checked_sub(1)?)?;
    Some(Value::Int(if internal { 1 } else { 2 }))
}

/// The function definition of the device at an end: what identifies it as an object.
fn identification(ctx: &Context<'_>, o: &Object, source: bool) -> Option<Value> {
    let (f, _) = end(ctx, o, source)?;
    let dt = device_tag::full(&device_tag::blocks_of(f), &ctx.completion.syntax);
    if dt.is_empty() {
        return named(ctx, Function(f).definition()?.name());
    }
    text(dt)
}

/// One coordinate of a routed connection's first or last route point (mm, in its layout
/// space).
fn route_end(ctx: &Context<'_>, o: &Object, source: bool, axis: usize) -> Option<Value> {
    let route = crate::routing::routing_connection_of(ctx.doc, o.id)?;
    let points = crate::route3d::route_points(route);
    let p = if source {
        points.first()
    } else {
        points.last()
    }?;
    Some(Value::Coord([p.x, p.y, p.z][axis]))
}

/// The wiring cut-outs (RTE-017) and mechanical feedthroughs (CON-014) a connection's route
/// passes, in order: a cut-out by its name or else by what it lies in, a feedthrough by its
/// device.
fn feedthroughs(ctx: &Context<'_>, o: &Object) -> Vec<String> {
    let Some(route) = crate::routing::routing_connection_of(ctx.doc, o.id) else {
        return Vec::new();
    };
    let devices: Vec<crate::object::ObjectId> = crate::connection::feedthroughs(o)
        .into_iter()
        .filter_map(|f| crate::route3d::placement_of(ctx.doc, f.function, &ctx.completion))
        .map(|(item, _)| item.id)
        .collect();
    crate::topology::track(route)
        .into_iter()
        .filter_map(|id| ctx.doc.get(id))
        .filter(|x| x.class == crate::routing_aids3d::CUTOUT_CLASS || devices.contains(&x.id))
        .map(|x| {
            if x.class != crate::routing_aids3d::CUTOUT_CLASS {
                return crate::devices3d::label(ctx.doc, x);
            }
            let own = x.text(crate::placement3d::NAME_KEY);
            if !own.is_empty() {
                return own.to_string();
            }
            x.parent
                .and_then(|p| ctx.doc.get(p))
                .map(|p| crate::devices3d::label(ctx.doc, p))
                .unwrap_or_default()
        })
        .collect()
}

/// A connection's source device identifier.
fn source_device<'a>(ctx: &Context<'a>, o: &Object) -> Option<&'a str> {
    Some(end(ctx, o, true)?.0.text(Block::Device.key())).filter(|d| !d.is_empty())
}

fn end_rules() -> Rules {
    vec![
        one("source_placement", |c, o| placement(c, o, true)),
        one("target_placement", |c, o| placement(c, o, false)),
        one("internal_external_index_source", |c, o| side(c, o, true)),
        one("internal_external_index_target", |c, o| side(c, o, false)),
        one("object_identification_source", |c, o| {
            identification(c, o, true)
        }),
        one("object_identification_target", |c, o| {
            identification(c, o, false)
        }),
        one("routing_track_source_x_coordinate", |c, o| {
            route_end(c, o, true, 0)
        }),
        one("routing_track_source_y_coordinate", |c, o| {
            route_end(c, o, true, 1)
        }),
        one("routing_track_source_z_coordinate", |c, o| {
            route_end(c, o, true, 2)
        }),
        one("routing_track_target_x_coordinate", |c, o| {
            route_end(c, o, false, 0)
        }),
        one("routing_track_target_y_coordinate", |c, o| {
            route_end(c, o, false, 1)
        }),
        one("routing_track_target_z_coordinate", |c, o| {
            route_end(c, o, false, 2)
        }),
        one("mechanical_feedthroughs_available", |c, o| {
            flag(!crate::connection::feedthroughs(o).is_empty() || !feedthroughs(c, o).is_empty())
        }),
        one("routed_mechanical_feedthroughs", |c, o| {
            text(feedthroughs(c, o).join("; "))
        }),
        one("dt_identifying_without_project_structures", |c, o| {
            text(source_device(c, o)?)
        }),
        one(
            "dt_identifying_without_project_structures_with_preceding_sign",
            |c, o| {
                let sign = c.completion.syntax.sign(Block::Device);
                text(format!("{sign}{}", source_device(c, o)?))
            },
        ),
        // The designation of the terminal's connection point at one of the ends.
        one(
            "connection_associated_terminal_connection_point_connection_point",
            |c, o| {
                [true, false]
                    .into_iter()
                    .filter_map(|s| end(c, o, s))
                    .find(|(f, _)| crate::terminal::is_terminal(f))
                    .and_then(|(f, e)| {
                        let slot = u16::try_from(e.point).ok()?;
                        text(
                            f.props
                                .get(crate::symbol::POINT_DESIGNATION, slot)?
                                .as_text()?,
                        )
                    })
            },
        ),
    ]
}

/// The unit a cross-section is shown in: the one chosen, else the project's.
pub(super) fn section_unit(ctx: &Context<'_>, o: &Object, key: &str) -> Option<Value> {
    let own = CrossSectionUnit::from_code(o.get(key).and_then(Value::as_int).unwrap_or(0));
    let unit = match own {
        CrossSectionUnit::AsInProject => ctx.cross_section_unit,
        u => u,
    };
    (unit != CrossSectionUnit::Undefined).then(|| text(unit.name()))?
}

/// The subsets of a connection's parts, converted by `write`.
fn subsets(
    ctx: &Context<'_>,
    o: &Object,
    write: impl Fn(&Context<'_>, f64) -> Option<Value>,
) -> Vec<Option<Value>> {
    let mut out: Vec<Option<Value>> = (1..=SUBSET_SLOTS)
        .map(|n| match o.props.get(SUBSET_KEY, n)? {
            // Stored in the base unit, millimetres.
            Value::Quantity(q) => write(ctx, q.base),
            _ => None,
        })
        .collect();
    while out.last().is_some_and(Option::is_none) {
        out.pop();
    }
    out
}

fn in_project(ctx: &Context<'_>, mm: f64) -> f64 {
    LengthUnit::Mm.convert(mm, ctx.project_length_unit, ctx.project_length_unit)
}

fn data_rules() -> Rules {
    vec![
        one("connection_definition_point_exists", |_, o| {
            flag(!crate::connection::stored_definition_points(o).is_empty())
        }),
        one("conduit_connection", |_, o| {
            let association = o.get(crate::cable::ASSOCIATION_KEY).and_then(Value::as_int);
            flag(association.is_some_and(|a| {
                [
                    crate::cable::ASSOCIATION_CONDUIT,
                    crate::cable::ASSOCIATION_LINE,
                ]
                .contains(&a)
            }))
        }),
        one(
            "unit_for_connection_cross_section_diameter_automatic",
            |c, o| {
                o.get(data::CROSS_SECTION_KEY)?;
                section_unit(c, o, data::CROSS_SECTION_UNIT_KEY)
            },
        ),
        one(
            "alternative_connection_cross_section_diameter_with_unit",
            |c, o| {
                let value = o.get(data::ALTERNATIVE_KEY)?.display(&c.display);
                if value.is_empty() {
                    return None;
                }
                match section_unit(c, o, data::ALTERNATIVE_UNIT_KEY) {
                    Some(Value::Text(unit)) => text(c.display.with_unit(&value, &unit)),
                    _ => text(value),
                }
            },
        ),
        many("subset_length_full", |c, o| {
            subsets(c, o, |c, mm| {
                super::function::with_length_unit(c, mm, LengthUnit::Mm)
            })
        }),
        many("subset_length_in_unit_of_project", |c, o| {
            subsets(c, o, |c, mm| Some(Value::Dec(in_project(c, mm))))
        }),
        many("subset_length_with_unit_of_project", |c, o| {
            subsets(c, o, |c, mm| {
                super::function::with_length_unit(c, in_project(c, mm), c.project_length_unit)
            })
        }),
        many("quantity_subset_in_unit_of_project", |c, o| {
            subsets(c, o, |c, mm| {
                text(Value::Dec(in_project(c, mm)).display(&c.display))
            })
        }),
    ]
}

/// The higher-level function number of a fluid line: its source's function designation.
fn plant<'a>(ctx: &Context<'a>, o: &Object) -> Option<&'a str> {
    super::function::plant(end(ctx, o, true)?.0)
}

fn fluid_rules() -> Rules {
    vec![
        one("higher_level_function_number", |c, o| text(plant(c, o)?)),
        one("higher_level_function_number_automatic", |c, o| {
            text(plant(c, o)?)
        }),
        one(
            "higher_level_function_number_main_identifier_automatic",
            |c, o| {
                plant(c, o)?;
                structure::value(c, o, Block::FunctionDesignation, Aspect::Main)
            },
        ),
        one(
            "higher_level_function_number_with_preceding_sign",
            |c, o| {
                plant(c, o)?;
                structure::value(c, o, Block::FunctionDesignation, Aspect::WithSign)
            },
        ),
        one("higher_level_function_number_description", |c, o| {
            plant(c, o)?;
            structure::value(c, o, Block::FunctionDesignation, Aspect::Description)
        }),
        one(
            "higher_level_function_number_main_identifier_description",
            |c, o| {
                plant(c, o)?;
                structure::value(c, o, Block::FunctionDesignation, Aspect::MainDescription)
            },
        ),
    ]
}

/// The first value `of` gives for the connections under definition point `o` (CON-027).
fn associated(
    ctx: &Context<'_>,
    o: &Object,
    of: impl Fn(&Object) -> Option<Value>,
) -> Option<Value> {
    crate::definition_point::connections_of(ctx.doc, o, &Default::default())
        .into_iter()
        .find_map(|c| of(ctx.doc.get(c)?))
}

fn definition_point_rules() -> Rules {
    vec![
        one("associated_connections_device_tag_identifying", |c, o| {
            associated(c, o, |k| {
                let (f, _) = end(c, k, true)?;
                text(Function(f).device_key(&c.completion))
            })
        }),
        one("associated_connections_potential_type", |c, o| {
            associated(c, o, |k| k.get("potential_type").cloned())
        }),
        one("associated_connections_trade", |c, o| {
            associated(c, o, |k| Some(Value::Int(crate::trade::of(k).code())))
        }),
        one("associated_connections_subtrade", |c, o| {
            associated(c, o, |k| k.get(crate::trade::SUBTRADE_KEY).cloned())
        }),
    ]
}

fn interruption_rules() -> Rules {
    use crate::interruption as ip;
    // The reference with the functions its connection reaches, whatever the project shows.
    fn configured(ctx: &Context<'_>, o: &Object, reached: bool) -> Option<Value> {
        let x = ip::XrefSettings {
            display: true,
            target_at_pair: reached,
            target_at_star: reached,
            ..ctx.interruption_xref.clone()
        };
        text(ip::cross_reference(ctx.doc, o, &ctx.pages, &x))
    }
    vec![
        // What it carries on: its own description, else its partner's.
        one("interruption_point_description_automatic", |c, o| {
            let own = |p: &Object| {
                p.get(ip::DESCRIPTION_KEY)
                    .filter(|v| !v.display(&c.display).is_empty())
                    .cloned()
            };
            own(o).or_else(|| ip::partners(c.doc, o).into_iter().find_map(own))
        }),
        one("counter_target_in_cross_reference", |c, o| {
            let targets: Vec<String> = ip::partners(c.doc, o)
                .into_iter()
                .flat_map(|p| {
                    ip::targets(
                        c.doc,
                        p,
                        &c.pages,
                        &c.interruption_xref.format,
                        o.parent.and_then(|q| c.doc.get(q)),
                    )
                })
                .collect();
            text(targets.join(", "))
        }),
        one("cross_reference_configurable", |c, o| {
            configured(c, o, true)
        }),
        // NFPA 79 writes sheet and line: the page names without structure identifiers.
        one("cross_reference_for_nfpa_standard", |c, o| {
            let mut x = c.interruption_xref.clone();
            x.display = true;
            x.format.full_structure = false;
            x.target_at_pair = false;
            x.target_at_star = false;
            text(ip::cross_reference(c.doc, o, &c.pages, &x))
        }),
        one("target_of_interruption_point", |c, o| {
            text(
                ip::targets(
                    c.doc,
                    o,
                    &c.pages,
                    &c.interruption_xref.format,
                    o.parent.and_then(|q| c.doc.get(q)),
                )
                .join(", "),
            )
        }),
        one(
            "separator_between_interruption_point_and_cross_reference",
            |c, _| text(c.interruption_xref.separator.clone()),
        ),
    ]
}
