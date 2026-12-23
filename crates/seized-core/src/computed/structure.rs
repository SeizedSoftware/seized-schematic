//! The structure identifiers of pages, functions, connections and layout spaces, taken apart:
//! main identifier, sub-identifiers, the form with its sign, the descriptions the project's
//! identifier table gives them (PDAT-005).

use super::{Rule, text};
use crate::derived::Context;
use crate::identifier::Block;
use crate::object::Object;
use crate::value::Value;

/// What of a structure identifier a property shows.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Aspect {
    /// The identifier itself (of an object that takes it from elsewhere).
    Whole,
    WithSign,
    /// The part before the first separator.
    Main,
    /// Everything after the main identifier.
    SubComplete,
    /// Sub-identifier level n, from 1.
    Sub(usize),
    /// What the displayed DT shows of it on the page: nothing when the surroundings give it.
    Visible,
    /// The description of the whole identifier, or of its main identifier.
    Description,
    MainDescription,
    /// Per level: the description of the identifier down to it.
    SubDescriptions,
    /// Per level: the identifier down to it, the main identifier first.
    Leading,
}

/// The blocks with structure properties and what their keys start with.
pub(super) const BLOCKS: [(Block, &str); 7] = [
    (Block::FunctionalAssignment, "functional_assignment"),
    (Block::FunctionDesignation, "function_designation"),
    (Block::InstallationSite, "installation_site"),
    (Block::LocationDesignation, "location_designation"),
    (Block::DocumentType, "document_type"),
    (Block::UserDefined, "user_defined_structure"),
    (Block::Device, "product"),
];

/// The structure rules of `class`: every catalogued read-only key made of a block's name and
/// one of `suffixes`.
pub(super) fn rules(class: &str, suffixes: &[(&str, Aspect)]) -> super::Rules {
    let known = catalogued(class);
    let mut out = Vec::new();
    for (block, base) in BLOCKS {
        for (suffix, aspect) in suffixes {
            let key = format!("{base}{suffix}");
            if known.iter().any(|k| *k == key) {
                let rule = match aspect {
                    Aspect::SubDescriptions | Aspect::Leading => Rule::Levels(block, *aspect),
                    a => Rule::Structure(block, *a),
                };
                out.push((key, rule));
            }
        }
    }
    out
}

/// The catalogue's read-only keys of `class`.
fn catalogued(class: &str) -> Vec<&'static str> {
    crate::props::PropertyRegistry::shared()
        .class(class)
        .filter(|d| d.read_only)
        .map(|d| d.key.as_str())
        .collect()
}

/// The value of `block` at `o`. A connection has no structure of its own: it takes its
/// source's. A page has no device block; its product is what its object identifier names
/// with the device sign (ADR-0026).
fn stored<'a>(ctx: &'a Context<'_>, o: &'a Object, block: Block) -> &'a str {
    if o.class == crate::connection::CLASS {
        return crate::connection::ConnectionRef(o)
            .source()
            .and_then(|e| ctx.doc.get(e.function))
            .map_or("", |f| f.text(block.key()));
    }
    if o.class == crate::props::class::PAGE && block == Block::Device {
        let sign = ctx.pages.syntax.sign(Block::Device);
        return o
            .text(Block::ObjectIdentifier.key())
            .strip_prefix(sign)
            .unwrap_or("");
    }
    o.text(block.key())
}

/// The levels of `whole`; one level when the project's syntax refuses it.
pub(super) fn parts<'v>(ctx: &Context<'_>, block: Block, whole: &'v str) -> Vec<&'v str> {
    ctx.pages
        .syntax
        .levels(block, whole)
        .unwrap_or_else(|_| vec![whole])
}

/// `whole` down to level `n` (0: the main identifier), as it is written.
pub(super) fn down_to<'v>(whole: &'v str, levels: &[&'v str], n: usize) -> &'v str {
    let end = levels.get(n).map_or(whole.len(), |l| {
        l.as_ptr() as usize - whole.as_ptr() as usize + l.len()
    });
    &whole[..end]
}

/// The description of identifier `id` of `block` in the project's table.
pub(super) fn description(ctx: &Context<'_>, block: Block, id: &str) -> Option<Value> {
    if id.is_empty() {
        return None;
    }
    use crate::identifier_db as db;
    ctx.doc
        .of_class(db::CLASS)
        .map(db::IdentifierRef)
        .find(|i| i.identifier() == id && i.block() == Some(block))?
        .0
        .get(db::DESCRIPTION_KEY)
        .filter(|v| v.as_ml().is_none_or(|m| !m.is_empty()))
        .cloned()
}

pub(super) fn value(ctx: &Context<'_>, o: &Object, block: Block, a: Aspect) -> Option<Value> {
    let whole = stored(ctx, o, block);
    if whole.is_empty() {
        return None;
    }
    let levels = parts(ctx, block, whole);
    match a {
        Aspect::Whole => text(whole),
        Aspect::WithSign => text(format!("{}{whole}", ctx.pages.syntax.sign(block))),
        Aspect::Main => text(*levels.first()?),
        Aspect::SubComplete => {
            let rest = &whole[down_to(whole, &levels, 0).len()..];
            text(
                rest.strip_prefix(ctx.pages.syntax.separator(block))
                    .unwrap_or(rest),
            )
        }
        Aspect::Sub(n) => text(*levels.get(n)?),
        Aspect::Visible => {
            let around = crate::boxes::context(ctx.doc, o, &ctx.completion);
            let shown = around.block(block) != whole;
            shown.then(|| text(whole)).flatten()
        }
        Aspect::Description => description(ctx, block, whole),
        Aspect::MainDescription => description(ctx, block, down_to(whole, &levels, 0)),
        Aspect::SubDescriptions | Aspect::Leading => None,
    }
}

pub(super) fn levels(ctx: &Context<'_>, o: &Object, block: Block, a: Aspect) -> Vec<Option<Value>> {
    let whole = stored(ctx, o, block);
    if whole.is_empty() {
        return Vec::new();
    }
    let levels = parts(ctx, block, whole);
    match a {
        Aspect::Leading => (0..levels.len())
            .map(|n| text(down_to(whole, &levels, n)))
            .collect(),
        Aspect::SubDescriptions => (1..levels.len())
            .map(|n| description(ctx, block, down_to(whole, &levels, n)))
            .collect(),
        _ => Vec::new(),
    }
}
