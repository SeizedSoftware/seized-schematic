//! Pages (PRPC-010 to PRPC-016).

use super::structure::{self, Aspect};
use super::{Rules, count, many, one, text, time_of, times_of};
use crate::derived::Context;
use crate::identifier::Block;
use crate::object::Object;
use crate::page::{PageRef, PageType};
use crate::props::class;
use crate::value::Value;

pub(super) fn rules() -> Vec<(&'static str, Rules)> {
    let mut suffixes = vec![
        ("_main_identifier".to_string(), Aspect::Main),
        (
            "_main_identifier_description".into(),
            Aspect::MainDescription,
        ),
        ("_sub_identifier_complete".into(), Aspect::SubComplete),
        ("_with_preceding_sign".into(), Aspect::WithSign),
        ("_description".into(), Aspect::Description),
        ("_leading_identifiers".into(), Aspect::Leading),
    ];
    suffixes.extend((1..=9).map(|n| (format!("_sub_identifier_{n}"), Aspect::Sub(n))));
    let suffixes: Vec<(&str, Aspect)> = suffixes.iter().map(|(s, a)| (s.as_str(), *a)).collect();
    let mut r = structure::rules(class::PAGE, &suffixes);
    r.extend(name_rules());
    r.extend(order_rules());
    vec![(class::PAGE, r)]
}

/// The page name's number and subpage ("12.a").
fn counters(o: &Object) -> Option<(&str, Option<&str>)> {
    crate::page::PageName::split(PageRef(o).name()).ok()
}

fn name_rules() -> Rules {
    vec![
        // The product of the page's identity: the device its object identifier names.
        one("product", |c, o| {
            structure::value(c, o, Block::Device, Aspect::Whole)
        }),
        one("page_number", |_, o| text(counters(o)?.0)),
        one("counter_page_number", |c, o| {
            let (n, _) = c.page_index().sheet_number(o.id)?;
            text(n.to_string())
        }),
        one("page_counter", |_, o| text(counters(o)?.0)),
        one("page_subcounter", |_, o| text(counters(o)?.1?)),
        one("object_identifier", |_, o| {
            text(o.text(Block::ObjectIdentifier.key()))
        }),
        one("page_name_identifying", |c, o| {
            text(PageRef(o).full_name(&c.pages))
        }),
        one("structure_path_in_identity", |c, o| {
            text(PageRef(o).structure_prefix(&c.pages))
        }),
        // The parts of the page's identity without their signs, in the order of the scheme.
        many("raw_structure_parts_in_identity", |_, o| {
            crate::identifier::PAGE_BLOCKS
                .iter()
                .map(|b| o.text(b.key()))
                .filter(|v| !v.is_empty())
                .map(text)
                .collect()
        }),
        // A fluid page's higher-level function number is its function designation (ADR-0108).
        many(
            "higher_level_function_number_leading_identifiers",
            |c, o| {
                let fluid = crate::trade::of_page(o).is_some_and(crate::trade::Trade::is_fluid)
                    || PageRef(o).page_type() == PageType::FluidSchematic;
                if !fluid {
                    return Vec::new();
                }
                structure::levels(c, o, Block::FunctionDesignation, Aspect::Leading)
            },
        ),
        one("page_type_id", |_, o| {
            let t = PageRef(o).page_type();
            let at = PageType::ALL.iter().position(|p| *p == t)?;
            count(at + 1)
        }),
        one("scale_ratio", |_, o| {
            let p = PageRef(o);
            if !crate::coords::has_scale(p.page_type()) {
                return None;
            }
            let s = p.scale();
            // Enlargements are written the other way round, 2:1.
            if s < 1.0 {
                text(format!("{}:1", plain(1.0 / s)))
            } else {
                text(format!("1:{}", plain(s)))
            }
        }),
        many("revision_time_change_tracking", |c, o| {
            times_of(c, o, crate::revision::DATE_KEY)
        }),
        one("creation_time", |c, o| time_of(c, o, "creation_date")),
        one("modification_time_automatic", |c, o| {
            time_of(c, o, "modification_date_automatic")
        }),
        // What the revision management draws across an unfinished page (GED revision).
        one("watermark_revision", |c, o| {
            let draft = matches!(o.get(crate::revision::DRAFT_KEY), Some(Value::Bool(true)));
            draft.then(|| text(c.revision_watermark.clone())).flatten()
        }),
    ]
}

fn plain(v: f64) -> String {
    let r = (v * 1000.0).round() / 1000.0;
    r.to_string()
}

/// The page `step` places after `o` in page order.
fn neighbour(ctx: &Context<'_>, o: &Object, step: isize) -> Option<Value> {
    let pages = ctx.page_index();
    let at = pages.position(o.id)?.checked_add_signed(step)?;
    let p = ctx.doc.get(*pages.order().get(at)?)?;
    text(PageRef(p).full_name(&ctx.pages))
}

/// The pages of `o`'s structure identifiers, in page order.
fn of_structure<'a>(ctx: &Context<'a>, o: &Object) -> Vec<&'a Object> {
    let prefix = PageRef(o).structure_prefix(&ctx.pages);
    ctx.page_index()
        .order()
        .iter()
        .filter_map(|p| ctx.doc.get(*p))
        .filter(|p| PageRef(p).structure_prefix(&ctx.pages) == prefix)
        .collect()
}

fn order_rules() -> Rules {
    vec![
        one("next_page", |c, o| neighbour(c, o, 1)),
        one("previous_page", |c, o| neighbour(c, o, -1)),
        one("number_of_pages_per_structure", |c, o| {
            count(of_structure(c, o).len())
        }),
        one("highest_page_number_per_structure", |c, o| {
            let pages = of_structure(c, o);
            let highest = pages.iter().filter_map(|p| counters(p)).max_by(|a, b| {
                crate::page::NaturalKey::new(a.0).cmp(&crate::page::NaturalKey::new(b.0))
            })?;
            text(highest.0)
        }),
    ]
}
