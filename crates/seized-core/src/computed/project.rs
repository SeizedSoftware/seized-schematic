//! The project and its master data: symbols, structure identifiers, user-defined
//! properties, property arrangements, options and planning segments.

use super::{Rules, count, many, named, one, text, time_of, times_of};
use crate::derived::Context;
use crate::format::Choice;
use crate::identifier::Block;
use crate::object::Object;
use crate::page::{PageRef, PageType};
use crate::props::class;
use crate::value::Value;

pub(super) fn rules() -> Vec<(&'static str, Rules)> {
    vec![
        (class::PROJECT, project_rules()),
        (crate::project_symbols::SYMBOL_CLASS, symbol_rules()),
        (
            crate::project_symbols::LIBRARY_CLASS,
            symbol_library_rules(),
        ),
        (crate::identifier_db::CLASS, identifier_rules()),
        (crate::user_properties::CLASS, user_property_rules()),
        (crate::project_arrangements::CLASS, arrangement_rules()),
        (crate::options::OPTION_CLASS, option_rules()),
        (
            crate::options::SECTION_CLASS,
            vec![one("project_option_section_name", |_, o| {
                text(o.text(crate::options::NAME_KEY))
            })],
        ),
        (crate::segments::CLASS, segment_rules()),
        (crate::placeholder::CLASS, placeholder_rules()),
        (crate::outline_page::POINT_CLASS, outline_point_rules()),
        (crate::macro_box::CLASS, macro_box_rules()),
        // What every object has.
        (
            super::ANY,
            vec![one("object_identification", |_, o| text(o.id.to_string()))],
        ),
        (crate::segment_template::CLASS, segment_template_rules()),
    ]
}

/// The number of pages `keep` passes, per page type: slot n is the n-th page type.
fn per_type(ctx: &Context<'_>, keep: impl Fn(&Object) -> bool) -> Vec<Option<Value>> {
    PageType::ALL
        .iter()
        .map(|t| {
            let n = ctx
                .doc
                .of_class(class::PAGE)
                .filter(|p| PageRef(p).page_type() == *t && keep(p))
                .count();
            if n == 0 { None } else { count(n) }
        })
        .collect()
}

const REVISED_KEY: &str = crate::revision::DATE_KEY;
const MODIFIED_KEY: &str = "modification_date_automatic";

/// The moment the value is read: what a page printed now is dated with.
fn now() -> Option<Value> {
    let since = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    i64::try_from(since.ok()?.as_secs())
        .ok()
        .map(Value::DateTime)
}

/// The page of `t` (of any type) edited last.
fn last_edited<'a>(ctx: &Context<'a>, t: Option<PageType>) -> Option<&'a Object> {
    ctx.doc
        .of_class(class::PAGE)
        .filter(|p| t.is_none_or(|t| PageRef(p).page_type() == t))
        .max_by_key(|p| match p.get(MODIFIED_KEY) {
            Some(Value::DateTime(d)) => *d,
            _ => i64::MIN,
        })
}

fn is_report(p: &Object) -> bool {
    crate::report::block_of(p).is_some()
}

fn project_rules() -> Rules {
    vec![
        one(crate::revision::LATEST_KEY, |c, _| {
            text(crate::revision::revisions(c.doc).pop()?.name)
        }),
        one("total_no_of_pages", |c, _| {
            count(c.doc.of_class(class::PAGE).count())
        }),
        one("created_pages", |c, _| {
            count(
                c.doc
                    .of_class(class::PAGE)
                    .filter(|p| !is_report(p))
                    .count(),
            )
        }),
        one("generated_report_pages", |c, _| {
            count(c.doc.of_class(class::PAGE).filter(|p| is_report(p)).count())
        }),
        one("number_of_layout_spaces", |c, _| {
            count(crate::layout_space::count(c.doc))
        }),
        many("number_of_pages_per_page_type", |c, _| {
            per_type(c, |_| true)
        }),
        many("number_of_frozen_pages_per_page_type", |c, _| {
            per_type(c, |p| {
                matches!(
                    p.get(crate::report::FROZEN_PAGE_KEY),
                    Some(Value::Bool(true))
                )
            })
        }),
        many("last_modification_date_per_page_type", |c, _| {
            PageType::ALL
                .iter()
                .map(|t| last_edited(c, Some(*t))?.get(MODIFIED_KEY).cloned())
                .collect()
        }),
        many("last_modification_time_per_page_type", |c, _| {
            PageType::ALL
                .iter()
                .map(|t| time_of(c, last_edited(c, Some(*t))?, MODIFIED_KEY))
                .collect()
        }),
        // The project changed when its last edited page did.
        one("modification_date", |c, _| {
            last_edited(c, None)?.get(MODIFIED_KEY).cloned()
        }),
        one("modification_time", |c, _| {
            time_of(c, last_edited(c, None)?, MODIFIED_KEY)
        }),
        one("last_editor_id", |c, _| {
            text(last_edited(c, None)?.text("last_editor_sign_in_name"))
        }),
        one("creation_time", |c, o| time_of(c, o, "creation_date")),
        many("revision_time_change_tracking", |c, o| {
            times_of(c, o, REVISED_KEY)
        }),
        one("last_translation_time", |c, o| {
            time_of(c, o, "last_translation_date")
        }),
        // The language the project's texts are written in (TRN).
        one("source_language", |c, _| text(c.display.source.0.clone())),
        one("unique_project_id", |_, o| text(o.id.to_string())),
        one("date", |_, _| now()),
        one("time_of_the_day", |c, _| match now()? {
            Value::DateTime(t) => text(c.display.date_time.time(t)),
            _ => None,
        }),
        one("project_status", |c, _| {
            named(c, crate::revision::state(c.doc).name())
        }),
        one("type_of_project", |c, _| {
            Some(Value::Int(if c.macro_project { 2 } else { 1 }))
        }),
    ]
}

fn symbol_rules() -> Rules {
    use crate::project_symbols as ps;
    fn symbol(ctx: &Context<'_>, o: &Object) -> Option<crate::symbol::Symbol> {
        let library = ctx.doc.get(o.parent?)?.text(ps::NAME_KEY);
        let number = o.get(ps::NUMBER_KEY).and_then(Value::as_int)?;
        ps::find(ctx.doc, library, u32::try_from(number).ok()?)
    }
    vec![
        // The trade its function definition belongs to.
        one("trade_function_definition", |c, o| {
            let f = symbol(c, o)?.function?;
            named(c, crate::trade::of_definition(&f).name())
        }),
        many("connection_point_number", |c, o| {
            let n = symbol(c, o).map_or(0, |s| s.point_count());
            (1..=n).map(|p| text(p.to_string())).collect()
        }),
    ]
}

fn symbol_library_rules() -> Rules {
    use crate::project_symbols as ps;
    fn symbols(ctx: &Context<'_>, o: &Object) -> Vec<crate::symbol::Symbol> {
        ps::symbols(ctx.doc, o.id).unwrap_or_default()
    }
    vec![
        one("number_of_symbols", |c, o| count(symbols(c, o).len())),
        one("number_of_symbol_variants", |c, o| {
            count(symbols(c, o).iter().map(|s| s.variants.len()).sum())
        }),
        one("number_of_locked_symbols", |c, o| {
            let locked = symbols(c, o).iter().filter(|s| s.prevent_placement).count();
            count(locked)
        }),
    ]
}

fn identifier_rules() -> Rules {
    use crate::identifier_db as db;
    fn levels<'a>(ctx: &Context<'_>, o: &'a Object) -> Vec<&'a str> {
        let i = db::IdentifierRef(o);
        let whole = o.text(db::IDENTIFIER_KEY);
        match i.block() {
            Some(b) => super::structure::parts(ctx, b, whole),
            None => vec![whole],
        }
    }
    /// The identifiers above `o`'s, the topmost first.
    fn above(ctx: &Context<'_>, o: &Object) -> Vec<(Block, String)> {
        let Some(b) = db::IdentifierRef(o).block() else {
            return Vec::new();
        };
        let l = levels(ctx, o);
        let whole = o.text(db::IDENTIFIER_KEY);
        (0..l.len().saturating_sub(1))
            .map(|n| (b, super::structure::down_to(whole, &l, n).to_string()))
            .collect()
    }
    vec![
        one(
            "complete_structure_identifier_with_preceding_sign",
            |c, o| {
                let b = db::IdentifierRef(o).block()?;
                let whole = o.text(db::IDENTIFIER_KEY);
                (!whole.is_empty())
                    .then(|| text(format!("{}{whole}", c.pages.syntax.sign(b))))
                    .flatten()
            },
        ),
        one("structure_identifier", |c, o| text(*levels(c, o).last()?)),
        many("structure_identifier_superior", |c, o| {
            above(c, o).into_iter().map(|(_, id)| text(id)).collect()
        }),
        many("structure_identifier_superior_name_component", |c, o| {
            let l = levels(c, o);
            l[..l.len().saturating_sub(1)]
                .iter()
                .map(|s| text(*s))
                .collect()
        }),
        many("structure_identifier_superior_description", |c, o| {
            above(c, o)
                .into_iter()
                .map(|(b, id)| super::structure::description(c, b, &id))
                .collect()
        }),
        one("identifier_block_id", |_, o| {
            let b = db::IdentifierRef(o).block()?;
            count(Block::ALL.iter().position(|x| *x == b)? + 1)
        }),
        one("usage_count", |c, o| {
            let b = db::IdentifierRef(o).block()?;
            let n = db::users_of(c.doc, b, o.text(db::IDENTIFIER_KEY)).len();
            text(n.to_string())
        }),
    ]
}

fn user_property_rules() -> Rules {
    use crate::user_properties as up;
    vec![
        one("usage_count", |c, o| {
            count(up::usage(c.doc, o.text(up::NAME_KEY)))
        }),
        one("part_reference_assigned", |_, o| {
            let p = up::UserProperty::of(o)?;
            Some(Value::Bool(p.part_references))
        }),
    ]
}

fn arrangement_rules() -> Rules {
    use crate::project_arrangements as pa;
    fn named_one(ctx: &Context<'_>, o: &Object) -> Option<pa::Named> {
        pa::all(ctx.doc).into_iter().find(|n| n.id == o.id)
    }
    vec![
        one("usage_count", |c, o| {
            count(pa::usage(c.doc, &named_one(c, o)?))
        }),
        one("standard_arrangement", |_, o| {
            Some(Value::Bool(matches!(
                o.get(pa::DEFAULT_KEY),
                Some(Value::Bool(true))
            )))
        }),
        one("identifying_name", |_, o| text(o.text(pa::NAME_KEY))),
        // The symbol variant it belongs to: library, number and variant.
        one("assignment", |c, o| {
            let s = named_one(c, o)?.symbol;
            text(format!("{}/{}/{}", s.library, s.number, s.variant.label()))
        }),
    ]
}

fn option_rules() -> Rules {
    use crate::options as op;
    vec![
        one("project_option_name", |_, o| text(o.text(op::NAME_KEY))),
        one("project_option_active", |_, o| {
            Some(Value::Bool(matches!(
                o.get(op::ON_KEY),
                Some(Value::Bool(true))
            )))
        }),
        one("project_option_group_name", |c, o| {
            let all = op::options(c.doc);
            let group = all.iter().find(|p| p.id == o.id)?.group?;
            text(c.doc.get(group)?.text(op::NAME_KEY))
        }),
    ]
}

fn segment_rules() -> Rules {
    use crate::segments as s;
    /// The segment's user-defined properties with a value, by name.
    fn own<'a>(
        ctx: &Context<'a>,
        o: &'a Object,
    ) -> Vec<(crate::user_properties::UserProperty, &'a Value)> {
        let mut v: Vec<_> = crate::user_properties::all(ctx.doc)
            .into_iter()
            .filter_map(|p| Some((o.get(&p.name)?, p)))
            .map(|(v, p)| (p, v))
            .collect();
        v.sort_by(|a, b| a.0.name.cmp(&b.0.name));
        v.truncate(100);
        v
    }
    vec![
        one("designation_visible", |c, o| {
            text(s::full_designation(c.doc, o))
        }),
        one("level_in_tree", |c, o| count(s::chain(c.doc, o).len())),
        // PRE-035: its first hook-up assembly.
        one("hook_up", |c, o| {
            let part = crate::planning::hook_up(c.doc, o.id)?;
            text(part.text(crate::parts::NUMBER_KEY))
        }),
        one("basic_segment_definition_name_identifying", |c, o| {
            text(s::basic_of(c.doc, o)?.builtin_name())
        }),
        one("basic_segment_definition_displayed_name", |c, o| {
            named(c, s::basic_of(c.doc, o)?.name())
        }),
        one("segment_definition_displayed_name", |c, o| {
            let d = s::Definition::of(s::definition_of(c.doc, o)?);
            text(match d.displayed.get(&c.display.lang, &c.display.source) {
                Some(name) => name.to_string(),
                None => d.name,
            })
        }),
        // Its place among the segments beside it.
        one("sort_code_segments", |c, o| {
            let beside = s::children(c.doc, o.parent?);
            count(beside.iter().position(|x| x.id == o.id)? + 1)
        }),
        // The structure identifiers its superiors and itself give, with their signs.
        one("structure_identifier_segment", |c, o| {
            let syntax = &c.pages.syntax;
            let blocks: Vec<(Block, String)> = crate::identifier::PAGE_BLOCKS
                .iter()
                .map(|b| (*b, s::complete(c.doc, o, *b, syntax)))
                .filter(|(_, v)| !v.is_empty())
                .collect();
            text(syntax.format_blocks(blocks.iter().map(|(b, v)| (*b, v.as_str()))))
        }),
        many("user_defined_property_name", |c, o| {
            own(c, o)
                .iter()
                .map(|(p, _)| text(p.label(&c.display.lang, &c.display.source)))
                .collect()
        }),
        many("user_defined_property_value", |c, o| {
            own(c, o)
                .iter()
                .map(|(_, v)| text(v.display(&c.display)))
                .collect()
        }),
    ]
}

pub(super) fn segment_template_rules() -> Rules {
    use crate::segment_template as st;
    vec![
        one("usage_count", |c, o| count(st::users(c.doc, o).len())),
        one("segment_template_name_identifying", |_, o| {
            text(o.text(st::NAME_KEY))
        }),
        // The kind before the name: names are unique within a kind only.
        one("designation_full", |c, o| {
            let kind = c.translate(&c.display.lang.0, st::kind(o).label());
            text(format!("{kind}: {}", o.text(st::NAME_KEY)))
        }),
    ]
}

/// A placeholder object's name, value sets and generation switches (MAC-018 to MAC-020).
pub(super) fn placeholder_rules() -> Rules {
    use crate::placeholder as ph;
    vec![
        one("placeholder_object_name", |_, o| text(o.text(ph::NAME_KEY))),
        many("value_set_name", |_, o| {
            ph::Data::of(o)
                .sets
                .iter()
                .take(100)
                .map(|s| text(s.name.clone()))
                .collect()
        }),
        one(
            "remove_placeholder_object_after_generation_with_template",
            |_, o| Some(Value::Bool(ph::removed_after_generation(o))),
        ),
        one("use_placeholder_object_in_template_generator", |_, o| {
            Some(Value::Bool(ph::used_in_generation(o)))
        }),
    ]
}

/// PRPA-030: what an outline definition point is called and is for.
pub(super) fn outline_point_rules() -> Rules {
    use crate::outline_page as op;
    vec![
        one("outline_pt.outline_definition_point_name", |_, o| {
            text(op::point(o)?.name())
        }),
        one("outline_pt.outline_definition_point_type", |_, o| {
            text(op::point(o)?.kind.label())
        }),
    ]
}

fn macro_box_rules() -> Rules {
    use crate::part_reference as pr;
    /// The first part of the functions in macro box `o`: the part the macro is made for.
    fn part<'a>(ctx: &Context<'a>, o: &Object) -> Option<&'a Object> {
        crate::macro_box::members(ctx.doc, o)
            .into_iter()
            .find_map(|f| pr::references(ctx.doc, f).into_iter().next())
    }
    vec![
        one("macro_associated_part_number_automatic", |c, o| {
            text(part(c, o)?.text(pr::NUMBER_KEY))
        }),
        one("macro_associated_part_variant_automatic", |c, o| {
            text(part(c, o)?.text(pr::VARIANT_KEY))
        }),
    ]
}
