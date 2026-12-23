//! Compressing a project (spec PRJ-040…043): removing data the project no longer uses, by
//! the rules a compression scheme ticks.
//!
//! Each rule works on the project as the rules before it left it: they run in order against
//! a scratch copy, and their changes, concatenated, make one valid sequence that the caller
//! commits as one step. The report counts what each rule removed or changed.

use std::collections::BTreeSet;

use crate::command::Change;
use crate::function::Function;
use crate::function_definitions::ReportRole;
use crate::object::{Document, Object, ObjectId};
use crate::value::Value;

/// The project setting remembering the scheme last used (PRJ-040).
pub const LAST_SCHEME_SETTING: &str = "project.compress.scheme";

/// The group compression schemes are stored under (PRJ-040).
pub const SCHEME_GROUP: &str = "compress.schemes";

/// A compression rule: its key in a scheme, the tree node it sits under and its label.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rule {
    pub key: &'static str,
    pub group: &'static str,
    pub label: &'static str,
}

const fn rule(key: &'static str, group: &'static str, label: &'static str) -> Rule {
    Rule { key, group, label }
}

/// The rules the core carries out, in the order they run (PRJ-041…043).
pub const RULES: [Rule; 30] = [
    // PRJ-041: project data.
    rule(
        "general.messages",
        "Remove project data",
        "Message management",
    ),
    rule(
        "general.structure_identifiers",
        "Remove project data",
        "Unused structure identifiers",
    ),
    rule("general.layers", "Remove project data", "Unused layers"),
    rule(
        "general.symbol_libraries",
        "Remove project data",
        "Unused symbol libraries",
    ),
    rule("general.parts", "Remove project data", "Unused parts"),
    rule(
        "general.languages",
        "Remove project data",
        "Languages that are not translation languages",
    ),
    rule(
        "general.project_options",
        "Remove project data",
        "Project options",
    ),
    rule("general.groups", "Remove project data", "Element groups"),
    rule(
        "general.protected_groups",
        "Remove project data",
        "Protected groups",
    ),
    rule(
        "general.macro_property",
        "Remove project data",
        "Macro property of components",
    ),
    rule(
        "general.user_properties",
        "Remove project data",
        "User-defined properties marked \"do not use anymore\"",
    ),
    rule(
        "general.definition_points",
        "Remove project data",
        "Connection definition points without connections",
    ),
    rule(
        "general.bus_data",
        "Remove project data",
        "Bus data of bus ports not shown single-line",
    ),
    rule(
        "general.exchange_guids",
        "Remove project data",
        "Unused PLC exchange identifiers",
    ),
    // PRJ-042: unplaced functions and connections, placed objects.
    rule(
        "unplaced.terminals",
        "Remove unplaced functions",
        "Terminals",
    ),
    rule(
        "unplaced.strips_empty",
        "Remove unplaced functions",
        "Terminal strip definitions without terminals",
    ),
    rule("unplaced.pins", "Remove unplaced functions", "Plugs (pins)"),
    rule(
        "unplaced.plugs_empty",
        "Remove unplaced functions",
        "Plug definitions without pins",
    ),
    rule(
        "unplaced.plc",
        "Remove unplaced functions",
        "PLC boxes and PLC connection points",
    ),
    rule(
        "unplaced.cables",
        "Remove unplaced functions",
        "Cable and shield definitions",
    ),
    rule(
        "unplaced.device_boxes",
        "Remove unplaced functions",
        "Device boxes",
    ),
    rule(
        "unplaced.other",
        "Remove unplaced functions",
        "All other functions",
    ),
    rule(
        "connections.incorrect",
        "Remove unplaced connections",
        "Incorrect (missing ends)",
    ),
    rule(
        "connections.all",
        "Remove unplaced connections",
        "All unplaced connections",
    ),
    rule(
        "placed.placeholders",
        "Remove placed functions",
        "Placeholder objects",
    ),
    rule(
        "placed.macro_boxes",
        "Remove placed functions",
        "Macro boxes",
    ),
    // PRJ-043.
    rule("comments.all", "Comments", "Remove all comments"),
    rule(
        "revision.comparison_results",
        "Revision control",
        "Results of property comparison",
    ),
    rule(
        "protection.all",
        "Protection",
        "Device protection and change protection",
    ), // NEWS-017, ADR-0129.
    rule(
        "3d.view_references",
        "3D data",
        "Remove invalid items and connections from layout space views",
    ),
];

/// The rules the program carries out outside the document (files and schemes), after
/// the document's: their keys and labels.
pub const APP_RULES: [Rule; 2] = [
    rule(
        "general.stored_files",
        "Remove project data",
        "Unused stored external documents and images",
    ),
    rule(
        "general.filters",
        "Remove project data",
        "Project-specific navigator filter schemes",
    ),
];

/// The shipped compression schemes: the default one ticks nothing.
pub fn default_schemes() -> crate::scheme::SchemeSet {
    crate::scheme::SchemeSet::new(SCHEME_GROUP, Default::default())
}

/// The rule keys scheme values tick.
pub fn ticked(values: &std::collections::BTreeMap<String, Value>) -> BTreeSet<String> {
    values
        .iter()
        .filter(|(_, v)| matches!(v, Value::Bool(true)))
        .map(|(k, _)| k.clone())
        .collect()
}

/// What compression needs beside the document.
pub struct Context<'a> {
    pub completion: &'a crate::device_tag::Completion,
    pub connections: &'a crate::connection::Options,
    /// The project's translation languages; empty keeps every language.
    pub translation_languages: &'a [String],
}

/// What one rule did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Done {
    pub rule: Rule,
    pub count: usize,
}

/// The changes compressing `doc` by the rules `ticked` (keys of [`RULES`]), and what each did.
pub fn compress(
    doc: &Document,
    ticked: &BTreeSet<String>,
    ctx: &Context<'_>,
) -> (Vec<Change>, Vec<Done>) {
    let mut scratch = doc.clone();
    let mut all = Vec::new();
    let mut done = Vec::new();
    for r in RULES.iter().filter(|r| ticked.contains(r.key)) {
        let (changes, count) = run(r.key, &scratch, ctx);
        for c in &changes {
            apply_to(&mut scratch, c);
        }
        all.extend(changes);
        done.push(Done { rule: *r, count });
    }
    (all, done)
}

/// Applies `c` to the scratch copy, as the session would.
pub(crate) fn apply_to(doc: &mut Document, c: &Change) {
    match c {
        Change::Insert(o) => {
            doc.insert(o.clone());
        }
        Change::Remove(id) => {
            doc.remove(*id);
        }
        Change::SetProp {
            id,
            key,
            slot,
            value,
        } => {
            if let Some(o) = doc.get_mut(*id) {
                match value {
                    Some(v) => {
                        o.props.insert_raw(key, *slot, v.clone());
                    }
                    None => {
                        o.props.remove(key, *slot);
                    }
                }
            }
        }
        Change::SetParent { id, parent } => {
            if let Some(o) = doc.get_mut(*id) {
                o.parent = *parent;
            }
        }
    }
}

/// `ids` removed with everything below them.
fn remove_tree(doc: &Document, ids: impl IntoIterator<Item = ObjectId>) -> Vec<Change> {
    let mut seen = BTreeSet::new();
    let order: Vec<ObjectId> = ids
        .into_iter()
        .flat_map(|id| doc.subtree(id))
        .filter(|id| seen.insert(*id))
        .collect();
    // Children before their parents.
    order.into_iter().rev().map(Change::Remove).collect()
}

fn clear(o: &Object, key: &str) -> Option<Change> {
    o.get(key).is_some().then(|| Change::SetProp {
        id: o.id,
        key: key.into(),
        slot: 0,
        value: None,
    })
}

/// The unplaced functions of `doc` whose report role `role` says.
fn unplaced(doc: &Document, role: impl Fn(Option<ReportRole>) -> bool) -> Vec<&Object> {
    doc.of_class(crate::function::CLASS)
        .filter(|o| !Function(o).is_placed(doc))
        .filter(|o| role(Function(o).definition().map(|d| d.report)))
        .collect()
}

/// The changes of rule `key` on `doc` and how many objects it touched.
fn run(key: &str, doc: &Document, ctx: &Context<'_>) -> (Vec<Change>, usize) {
    use ReportRole as R;
    let removed = |ids: Vec<ObjectId>| {
        let n = ids.len();
        (remove_tree(doc, ids), n)
    };
    let of_class = |c: &str| doc.of_class(c).map(|o| o.id).collect::<Vec<_>>();
    match key {
        "general.messages" => {
            let mut ids = of_class(crate::check::MESSAGE_CLASS);
            ids.extend(of_class(crate::check::STATUS_CLASS));
            removed(ids)
        }
        "general.structure_identifiers" => {
            let mut ids = Vec::new();
            for b in crate::identifier::Block::ALL {
                let list = crate::identifier_db::identifiers(doc, b);
                let values: Vec<&str> = list.iter().map(|i| i.identifier()).collect();
                let sep = ctx.completion.syntax.sign(b);
                let usage = crate::identifier_db::usage(doc, b, &values, sep);
                ids.extend(
                    list.iter()
                        .zip(usage)
                        .filter(|(_, u)| *u == crate::identifier_db::Usage::Unused)
                        .map(|(i, _)| i.id()),
                );
            }
            removed(ids)
        }
        "general.layers" => {
            let layers = crate::layers::Layers::of(doc);
            let ids: Vec<ObjectId> = layers
                .iter()
                .filter(|l| !l.standard && !crate::layers::in_use(doc, l.id))
                .filter_map(|l| l.object)
                .collect();
            removed(ids)
        }
        "general.symbol_libraries" => {
            let ids: Vec<ObjectId> = doc
                .of_class(crate::project_symbols::LIBRARY_CLASS)
                .filter(|l| {
                    crate::project_symbols::usage(doc, l.text(crate::project_symbols::NAME_KEY)).1
                        == 0
                })
                .map(|l| l.id)
                .collect();
            removed(ids)
        }
        "general.parts" => {
            let c = crate::parts_sync::reorganize(doc);
            let n = c.iter().filter(|c| matches!(c, Change::Remove(_))).count();
            (c, n)
        }
        "general.languages" if !ctx.translation_languages.is_empty() => {
            let keep: BTreeSet<&str> = ctx
                .translation_languages
                .iter()
                .map(String::as_str)
                .collect();
            let others: BTreeSet<String> = doc
                .iter()
                .flat_map(|o| o.props.iter())
                .filter_map(|(_, _, v)| v.as_ml())
                .flat_map(|m| m.0.keys())
                .filter(|l| !keep.contains(l.0.as_str()))
                .map(|l| l.0.clone())
                .collect();
            let others: Vec<String> = others.into_iter().collect();
            let c = crate::translation::remove_languages(doc, &others);
            let n = c.len();
            (c, n)
        }
        "general.project_options" => {
            use crate::options as po;
            let mut ids = of_class(po::GROUP_CLASS);
            ids.extend(of_class(po::OPTION_CLASS));
            ids.extend(of_class(po::SECTION_CLASS));
            removed(ids)
        }
        "general.groups" => {
            // Groups inside groups: the outermost first, so each dissolves into the page.
            let groups: Vec<&Object> = doc
                .iter()
                .filter(|o| crate::groups::is_group(o))
                .filter(|o| {
                    !o.parent
                        .and_then(|p| doc.get(p))
                        .is_some_and(crate::groups::is_group)
                })
                .collect();
            let n = groups.len();
            let c = groups
                .into_iter()
                .flat_map(|g| crate::groups::dissolve(doc, g.id))
                .collect();
            (c, n)
        }
        "general.protected_groups" => {
            let c: Vec<Change> = doc
                .iter()
                .filter_map(|o| clear(o, crate::groups::PROTECTED_KEY))
                .collect();
            let n = c.len();
            (c, n)
        }
        "general.macro_property" => {
            let c: Vec<Change> = doc
                .iter()
                .flat_map(|o| {
                    [
                        clear(o, crate::macros::FUNCTION_MACRO_KEY),
                        clear(o, crate::macros::CONNECTION_MACRO_KEY),
                    ]
                })
                .flatten()
                .collect();
            let n = c.len();
            (c, n)
        }
        "general.user_properties" => {
            let (c, _) = crate::user_properties::remove_marked(doc);
            let n = c.iter().filter(|c| matches!(c, Change::Remove(_))).count();
            (c, n)
        }
        "general.bus_data" => {
            let c = crate::plc_exchange::drop_bus_data(doc, ctx.completion);
            let n = c.iter().map(Change::target).collect::<BTreeSet<_>>().len();
            (c, n)
        }
        "general.exchange_guids" => {
            let c = crate::plc_exchange::drop_unused_guids(doc, ctx.completion);
            let n = c.len();
            (c, n)
        }
        "general.definition_points" => {
            let ids: Vec<ObjectId> = doc
                .of_class(crate::definition_point::CLASS)
                .filter(|p| {
                    crate::definition_point::connections_of(doc, p, ctx.connections).is_empty()
                })
                .map(|p| p.id)
                .collect();
            removed(ids)
        }
        "unplaced.terminals" => removed(ids(unplaced(doc, |r| r == Some(R::Terminal)))),
        "unplaced.pins" => removed(ids(unplaced(doc, |r| r == Some(R::Pin)))),
        "unplaced.plc" => removed(ids(unplaced(doc, |r| {
            matches!(r, Some(R::PlcBox | R::PlcPoint))
        }))),
        "unplaced.cables" => removed(ids(unplaced(doc, |r| {
            matches!(r, Some(R::Cable | R::Shield))
        }))),
        "unplaced.device_boxes" => removed(ids(unplaced(doc, |r| r == Some(R::DeviceBox)))),
        "unplaced.strips_empty" => {
            let ids: Vec<ObjectId> = crate::terminal::strips(doc, ctx.completion)
                .into_iter()
                .filter(|s| s.terminals.is_empty())
                .filter_map(|s| s.definition)
                .filter(|d| doc.get(*d).is_some_and(|o| !Function(o).is_placed(doc)))
                .collect();
            removed(ids)
        }
        "unplaced.plugs_empty" => {
            let ids: Vec<ObjectId> = crate::plug::plugs(doc, ctx.completion)
                .into_iter()
                .filter(|p| p.pins.is_empty())
                .flat_map(|p| p.definitions)
                .filter(|d| doc.get(*d).is_some_and(|o| !Function(o).is_placed(doc)))
                .collect();
            removed(ids)
        }
        "unplaced.other" => removed(ids(unplaced(doc, |r| {
            !matches!(
                r,
                Some(
                    R::Terminal
                        | R::TerminalStrip
                        | R::Pin
                        | R::Plug
                        | R::PlcBox
                        | R::PlcPoint
                        | R::Cable
                        | R::Shield
                        | R::DeviceBox
                )
            )
        }))),
        "connections.incorrect" | "connections.all" => {
            let incorrect = key == "connections.incorrect";
            let ids: Vec<ObjectId> = doc
                .of_class(crate::connection::CLASS)
                .filter(|o| crate::unplaced::is_unplaced(o))
                .filter(|o| {
                    !incorrect
                        || crate::connection::ConnectionRef::of(o)
                            .is_some_and(|c| c.source().is_none() || c.target().is_none())
                })
                .map(|o| o.id)
                .collect();
            removed(ids)
        }
        "placed.placeholders" => removed(of_class(crate::placeholder::CLASS)),
        "placed.macro_boxes" => removed(of_class(crate::macro_box::CLASS)),
        "comments.all" => {
            let ids = of_class(crate::comment::CLASS);
            let n = ids.len();
            (crate::comment::delete(doc, &ids), n)
        }
        "revision.comparison_results" => removed(of_class(crate::compare::RESULT_CLASS)),
        "3d.view_references" => crate::saved_views3d::compress(doc),
        "protection.all" => {
            use crate::protection as p;
            let mut c = Vec::new();
            let mut n = 0;
            for o in doc.iter() {
                let mut any = false;
                for key in [p::SOURCES_KEY, p::SUSPENDED_KEY] {
                    if let Some(ch) = clear(o, key) {
                        c.push(ch);
                        any = true;
                    }
                }
                if matches!(o.get(p::DEVICE_KEY), Some(Value::Bool(true))) {
                    c.push(p::set_device(o.id, false));
                    any = true;
                }
                n += usize::from(any);
            }
            (c, n)
        }
        _ => (Vec::new(), 0),
    }
}

fn ids(v: Vec<&Object>) -> Vec<ObjectId> {
    v.into_iter().map(|o| o.id).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Session;
    use crate::props::{PropertyRegistry, class};

    #[test]
    fn every_rule_is_known_once() {
        let keys: BTreeSet<&str> = RULES.iter().map(|r| r.key).collect();
        assert_eq!(keys.len(), RULES.len());
    }

    #[test]
    fn unused_layers_comments_and_options_go() {
        // PRJ-040 AC: ticking "unused layers" removes empty layers and reports it; a layer
        // in use stays. PRJ-043: every comment goes with its replies.
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        let root = Object::new(class::PROJECT);
        let r = root.id;
        let mut page = Object::new(class::PAGE);
        page.parent = Some(r);
        let p = page.id;
        s.commit_system("root", vec![Change::Insert(root), Change::Insert(page)])
            .unwrap();
        let layers = crate::layers::Layers::of(&s.doc);
        let from = layers.get(crate::layers::GRAPHICS).unwrap().clone();
        let named = |name: &str| crate::layers::Layer {
            name: name.into(),
            ..from.clone()
        };
        let (used, c) = crate::layers::create(&layers, r, &named("Used"));
        s.commit_system("l1", c).unwrap();
        let layers = crate::layers::Layers::of(&s.doc);
        let (_, c) = crate::layers::create(&layers, r, &named("Empty"));
        s.commit_system("l2", c).unwrap();
        let (e, c) = crate::graphics::new_element(
            p,
            seized_geom::Shape::Line {
                a: seized_geom::Point::new(0.0, 0.0),
                b: seized_geom::Point::new(1.0, 1.0),
            },
        );
        s.commit_system("e", vec![c]).unwrap();
        s.commit_system(
            "on layer",
            vec![Change::set(e, crate::layers::LAYER_KEY, Value::Int(used))],
        )
        .unwrap();
        let (cid, c) = crate::comment::new(
            p,
            crate::comment::Kind::Text,
            Default::default(),
            "a",
            1,
            None,
        );
        s.commit_system("comment", vec![c]).unwrap();
        let (_, c) = crate::comment::new_reply(cid, Default::default(), "b", 2);
        s.commit_system("reply", vec![c]).unwrap();
        let completion = crate::device_tag::Completion::default();
        let options = crate::connection::Options::default();
        let ctx = Context {
            completion: &completion,
            connections: &options,
            translation_languages: &[],
        };
        let ticked: BTreeSet<String> = ["general.layers", "comments.all"]
            .into_iter()
            .map(String::from)
            .collect();
        let (changes, done) = compress(&s.doc, &ticked, &ctx);
        assert_eq!(done.len(), 2);
        assert_eq!(done[0].count, 1, "the empty layer");
        assert_eq!(done[1].count, 1);
        s.commit_system("compress", changes).unwrap();
        let left: Vec<i64> = crate::layers::Layers::of(&s.doc)
            .iter()
            .filter(|l| !l.standard)
            .map(|l| l.id)
            .collect();
        assert_eq!(left, [used], "only the layer in use");
        assert!(crate::comment::comments(&s.doc).is_empty());
        assert!(s.doc.of_class(crate::comment::REPLY_CLASS).next().is_none());
    }
}
