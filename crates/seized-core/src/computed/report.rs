//! What reports show of a whole terminal strip, plug or cable at its definition (PRPB-030 to
//! PRPB-032).

use super::{Rules, count, one, text};
use crate::derived::Context;
use crate::function::{CLASS as FUNCTION, Function};
use crate::function_definitions::ReportRole;
use crate::object::{Object, ObjectId};
use crate::page::PageRef;
use crate::plug::{self, PinEnd};
use crate::point_logic::Potential;
use crate::props::class;
use crate::terminal;
use crate::value::Value;

pub(super) fn rules() -> Vec<(&'static str, Rules)> {
    let mut r = strip_rules();
    r.extend(plug_rules());
    r.extend(cable_rules());
    vec![(FUNCTION, r)]
}

/// The first page of a report of type `report` that shows one of `ids`.
fn report_page(ctx: &Context<'_>, report: &str, ids: &[ObjectId]) -> Option<Value> {
    let ids: Vec<String> = ids.iter().map(ToString::to_string).collect();
    let pages = ctx.page_index();
    let first = pages
        .order()
        .iter()
        .filter_map(|p| ctx.doc.get(*p))
        .filter(|p| p.class == class::PAGE)
        .filter(|p| {
            crate::report::block_of(p)
                .and_then(|b| ctx.doc.get(b))
                .is_some_and(|b| b.text(crate::report::TYPE_KEY) == report)
        })
        .find(|p| {
            ctx.doc
                .children(p.id)
                .any(|t| ids.iter().any(|id| id == t.text(crate::report::SOURCE_KEY)))
        })?;
    text(PageRef(first).full_name(&ctx.pages))
}

/// The potential type function `o`'s points carry, the first that has one.
fn potential(o: &Object) -> Potential {
    Function(o)
        .logic()
        .iter()
        .map(|p| p.potential)
        .find(|p| *p != Potential::Undefined)
        .unwrap_or_default()
}

/// How many of `ids` carry a potential `keep` passes.
fn carrying(ctx: &Context<'_>, ids: &[ObjectId], keep: fn(Potential) -> bool) -> Option<Value> {
    count(
        ids.iter()
            .filter_map(|id| ctx.doc.get(*id))
            .filter(|t| keep(potential(t)))
            .count(),
    )
}

/// N, PE and shield are counted apart; the rest are general.
fn general(p: Potential) -> bool {
    !matches!(
        p,
        Potential::N | Potential::PE | Potential::PEN | Potential::SH
    )
}

fn neutral(p: Potential) -> bool {
    p == Potential::N
}

fn protective(p: Potential) -> bool {
    matches!(p, Potential::PE | Potential::PEN)
}

fn shield(p: Potential) -> bool {
    p == Potential::SH
}

/// The accessories (end plates, partitions) on the device of `o`.
fn accessories(ctx: &Context<'_>, o: &Object) -> usize {
    ctx.device(o.id)
        .iter()
        .filter_map(|id| ctx.doc.get(*id))
        .filter(|f| {
            Function(f)
                .definition()
                .is_some_and(|d| d.report == ReportRole::Accessory)
        })
        .count()
}

/// The strip whose definition `o` is.
fn strip(ctx: &Context<'_>, o: &Object) -> Option<terminal::Strip> {
    terminal::is_strip_definition(o)
        .then(|| terminal::strip_of(ctx.doc, o.id, &ctx.completion))
        .flatten()
}

fn designation(ctx: &Context<'_>, id: Option<&ObjectId>) -> Option<Value> {
    text(terminal::designation(ctx.doc.get(*id?)?))
}

fn strip_page(ctx: &Context<'_>, o: &Object, report: &str) -> Option<Value> {
    let s = strip(ctx, o)?;
    let mut ids = s.terminals;
    ids.push(o.id);
    report_page(ctx, report, &ids)
}

pub(super) fn strip_rules() -> Rules {
    vec![
        one("terminal_strips_first_terminal", |c, o| {
            designation(c, strip(c, o)?.terminals.first())
        }),
        one("terminal_strips_last_terminal", |c, o| {
            designation(c, strip(c, o)?.terminals.last())
        }),
        one("terminal_strips_number_of_n_terminals", |c, o| {
            carrying(c, &strip(c, o)?.terminals, neutral)
        }),
        one("terminal_strips_number_of_pe_terminals", |c, o| {
            carrying(c, &strip(c, o)?.terminals, protective)
        }),
        one("terminal_strips_number_of_sh_terminals", |c, o| {
            carrying(c, &strip(c, o)?.terminals, shield)
        }),
        one("terminal_strips_number_of_general_terminals", |c, o| {
            carrying(c, &strip(c, o)?.terminals, general)
        }),
        one("terminal_strips_number_of_terminals", |c, o| {
            count(strip(c, o)?.terminals.len())
        }),
        one("terminal_strips_number_of_main_terminals", |c, o| {
            let s = strip(c, o)?;
            let main = s
                .terminals
                .iter()
                .filter_map(|t| c.doc.get(*t))
                .filter(|t| terminal::is_main(t));
            count(main.count())
        }),
        one(
            "terminal_strips_number_of_terminals_and_accessories_for",
            |c, o| count(strip(c, o)?.terminals.len() + accessories(c, o)),
        ),
        // Terminals, accessories and the definition itself.
        one(
            "terminal_strips_total_number_of_objects_on_terminal",
            |c, o| {
                strip(c, o)?;
                count(c.device(o.id).len())
            },
        ),
        one("terminal_strips_page_name_of_terminal_diagram", |c, o| {
            strip_page(c, o, "terminal_diagram")
        }),
        one("terminal_strips_page_name_of_terminal_line_up", |c, o| {
            strip_page(c, o, "terminal_line_up_diagram")
        }),
        one(
            "terminal_strips_page_name_of_terminal_connection_diagram",
            |c, o| strip_page(c, o, "terminal_connection_diagram"),
        ),
    ]
}

/// The plug whose definition `o` is.
fn plug_of(ctx: &Context<'_>, o: &Object) -> Option<Vec<ObjectId>> {
    plug::is_plug_definition(o)
        .then(|| plug::plug_of(ctx.doc, o.id, &ctx.completion))
        .flatten()
        .map(|p| p.pins)
}

fn pins(ctx: &Context<'_>, o: &Object, keep: fn(PinEnd) -> bool) -> Option<Value> {
    let ends = plug_of(ctx, o)?;
    count(
        ends.iter()
            .filter_map(|p| ctx.doc.get(*p))
            .filter(|p| keep(plug::gender(p)))
            .count(),
    )
}

fn plug_page(ctx: &Context<'_>, o: &Object, report: &str) -> Option<Value> {
    let mut ids = plug_of(ctx, o)?;
    ids.push(o.id);
    report_page(ctx, report, &ids)
}

pub(super) fn plug_rules() -> Rules {
    vec![
        one("plugs_first_pin", |c, o| {
            designation(c, plug_of(c, o)?.first())
        }),
        one("plugs_last_pin", |c, o| {
            designation(c, plug_of(c, o)?.last())
        }),
        one("plugs_number_of_n_pins", |c, o| {
            carrying(c, &plug_of(c, o)?, neutral)
        }),
        one("plugs_number_of_pe_pins", |c, o| {
            carrying(c, &plug_of(c, o)?, protective)
        }),
        one("plugs_number_of_sh_pins", |c, o| {
            carrying(c, &plug_of(c, o)?, shield)
        }),
        one("plugs_number_of_general_pins", |c, o| {
            carrying(c, &plug_of(c, o)?, general)
        }),
        one("plugs_number_of_female_pins", |c, o| {
            pins(c, o, |e| e == PinEnd::Female)
        }),
        one("plugs_number_of_male_pins", |c, o| {
            pins(c, o, |e| e == PinEnd::Male)
        }),
        one("plugs_number_of_pins_male_and_female_pin", |c, o| {
            pins(c, o, |e| !matches!(e, PinEnd::Female | PinEnd::Male))
        }),
        one("plugs_number_of_pins_and_accessories_for_plug", |c, o| {
            count(plug_of(c, o)?.len() + accessories(c, o))
        }),
        one("plugs_total_number_of_pins", |c, o| {
            count(plug_of(c, o)?.len())
        }),
        one("plugs_page_name_of_plug_diagram", |c, o| {
            plug_page(c, o, "plug_diagram")
        }),
        one("plugs_page_name_of_pin_connection_diagram", |c, o| {
            plug_page(c, o, "pin_connection_diagram")
        }),
    ]
}

/// The cable `o` defines.
fn cable(ctx: &Context<'_>, o: &Object) -> Option<crate::cable::Cable> {
    crate::cable::is_cable(o)
        .then(|| crate::cable::cable_of(ctx.doc, o.id, &ctx.completion))
        .flatten()
}

/// How many conductors of cable `o` carry a potential `keep` passes.
fn conductors(ctx: &Context<'_>, o: &Object, keep: fn(Potential) -> bool) -> Option<Value> {
    count(
        cable(ctx, o)?
            .connections
            .iter()
            .filter_map(|k| ctx.doc.get(*k))
            .filter(|k| keep(crate::potential::potential_type(k)))
            .count(),
    )
}

/// The conductors of cable `o` connected at both ends.
fn used(ctx: &Context<'_>, c: &crate::cable::Cable) -> usize {
    c.connections
        .iter()
        .filter_map(|k| ctx.doc.get(*k))
        .filter(|k| {
            let k = crate::connection::ConnectionRef(k);
            let there = |e: Option<crate::connection::End>| {
                e.is_some_and(|e| ctx.doc.get(e.function).is_some())
            };
            there(k.source()) && there(k.target())
        })
        .count()
}

/// The conductors cable `o` has: as its part or definition says, else those connected.
fn conductor_count(o: &Object, c: &crate::cable::Cable) -> usize {
    let stated = match o.get(crate::cable::CONNECTIONS_KEY) {
        Some(Value::Int(n)) => usize::try_from(*n).ok(),
        Some(Value::Text(t)) => t.trim().parse().ok(),
        _ => None,
    };
    stated.unwrap_or(0).max(c.connections.len())
}

fn cable_page(ctx: &Context<'_>, o: &Object, report: &str) -> Option<Value> {
    let c = cable(ctx, o)?;
    let mut ids = c.functions;
    ids.extend(c.connections);
    report_page(ctx, report, &ids)
}

pub(super) fn cable_rules() -> Rules {
    vec![
        one("cables_number_of_n_conductors", |c, o| {
            conductors(c, o, neutral)
        }),
        one("cables_number_of_pe_conductors", |c, o| {
            conductors(c, o, protective)
        }),
        one("cables_number_of_general_connections", |c, o| {
            conductors(c, o, general)
        }),
        one("cables_number_of_all_connections", |c, o| {
            let k = cable(c, o)?;
            count(conductor_count(o, &k))
        }),
        one("cables_number_of_used_connections", |c, o| {
            count(used(c, &cable(c, o)?))
        }),
        one("cables_number_of_free_connections", |c, o| {
            let k = cable(c, o)?;
            count(conductor_count(o, &k) - used(c, &k))
        }),
        one("cables_number_of_shields", |c, o| {
            count(cable(c, o)?.logical_shields(c.doc).len())
        }),
        // The conductors between the cable's own source and target device.
        one(
            "cables_number_of_connections_to_this_target_this",
            |c, o| {
                let k = cable(c, o)?;
                let (s, t) =
                    crate::cable::source_target(c.doc, &k, &c.completion, &c.pages, c.cable_ends)?;
                let (s, t) = (c.device(s), c.device(t));
                let between = k
                    .connections
                    .iter()
                    .filter_map(|k| c.doc.get(*k))
                    .filter(|k| {
                        let k = crate::connection::ConnectionRef(k);
                        let (Some(a), Some(b)) = (k.source(), k.target()) else {
                            return false;
                        };
                        (s.contains(&a.function) && t.contains(&b.function))
                            || (t.contains(&a.function) && s.contains(&b.function))
                    });
                count(between.count())
            },
        ),
        one("cables_connection_splicers_passed_through", |c, o| {
            let mut names: Vec<&str> = Vec::new();
            for k in &cable(c, o)?.connections {
                let Some(k) = c.doc.get(*k) else { continue };
                for n in k.text(crate::routing::SPLICERS_KEY).split(';') {
                    let n = n.trim();
                    if !n.is_empty() && !names.contains(&n) {
                        names.push(n);
                    }
                }
            }
            text(names.join("; "))
        }),
        one("cables_page_name_of_the_cable_diagram", |c, o| {
            cable_page(c, o, "cable_diagram")
        }),
        one("cables_page_name_of_cable_connection_diagram", |c, o| {
            cable_page(c, o, "cable_connection_diagram")
        }),
    ]
}
