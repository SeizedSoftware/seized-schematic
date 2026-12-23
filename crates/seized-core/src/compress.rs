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
pub const RULES: &[Rule] = &[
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
    rule("general.forms", "Remove project data", "Unused forms"),
    rule(
        "general.plot_frames",
        "Remove project data",
        "Unused plot frames",
    ),
    rule("general.parts", "Remove project data", "Unused parts"),
    rule(
        "general.part_variants",
        "Remove project data",
        "Unused part variants",
    ),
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
        "general.wire_fabrication",
        "Remove project data",
        "Output data of manufactured connections",
    ),
    rule(
        "general.automatic_pages",
        "Remove project data",
        "\"Automatically generated\" property of pages",
    ),
    rule(
        "general.unrouted",
        "Remove project data",
        "Connections not on the routing path network (topology)",
    ),
    rule(
        "general.user_properties",
        "Remove project data",
        "User-defined properties marked \"do not use anymore\"",
    ),
    rule(
        "general.selection_lists",
        "Remove project data",
        "Unused entries in selection lists of user-defined properties",
    ),
    rule(
        "general.segment_definitions",
        "Remove project data",
        "Unused segment definitions marked \"do not use anymore\"",
    ),
    rule(
        "general.segment_values",
        "Remove project data",
        "Segment properties not configured in the segment definition",
    ),
    rule(
        "general.segment_links",
        "Remove project data",
        "Invalid links of segments",
    ),
    rule(
        "general.plc_structure",
        "Remove project data",
        "PLC structure data at PLC auxiliary functions",
    ),
    rule(
        "general.plc_guids",
        "Remove project data",
        "Identifiers from the PLC data exchange",
    ),
    rule(
        "general.bus_data",
        "Remove project data",
        "Bus data at bus ports not in single-line representation",
    ),
    rule(
        "general.arrangements",
        "Remove project data",
        "Unused user-defined property arrangements",
    ),
    rule(
        "general.definition_points",
        "Remove project data",
        "Connection definition points without connections",
    ),
    rule("devices.spare", "Revise devices", "Remove spare devices"),
    rule(
        "devices.duplicates",
        "Revise devices",
        "Remove unplaced duplicate functions",
    ),
    rule(
        "devices.surplus",
        "Revise devices",
        "Remove unplaced surplus device functions",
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
        "unplaced.device_points",
        "Remove unplaced functions",
        "Device connection points",
    ),
    rule(
        "unplaced.plc_boxes",
        "Remove unplaced functions",
        "PLC boxes",
    ),
    rule(
        "unplaced.plc_points",
        "Remove unplaced functions",
        "PLC connection points",
    ),
    rule(
        "unplaced.terminals",
        "Remove unplaced functions",
        "Terminals",
    ),
    rule("unplaced.pins", "Remove unplaced functions", "Plugs (pins)"),
    rule(
        "unplaced.strips_filled",
        "Remove unplaced functions",
        "Terminal strip definitions with terminals",
    ),
    rule(
        "unplaced.plugs_filled",
        "Remove unplaced functions",
        "Plug definitions with pins",
    ),
    rule(
        "unplaced.single_line",
        "Remove unplaced functions",
        "Single-line functions",
    ),
    rule(
        "unplaced.external",
        "Remove unplaced functions",
        "Functions of external representation",
    ),
    rule(
        "unplaced.other",
        "Remove unplaced functions",
        "All other functions",
    ),
    rule(
        "unplaced.strips_empty",
        "Remove unplaced functions",
        "Terminal strip definitions without terminals",
    ),
    rule(
        "unplaced.plugs_empty",
        "Remove unplaced functions",
        "Plug definitions without pins",
    ),
    rule(
        "connections.incorrect",
        "Remove unplaced connections",
        "Incorrect (missing ends)",
    ),
    rule(
        "connections.duplicate",
        "Remove unplaced connections",
        "Duplicate",
    ),
    rule(
        "connections.other",
        "Remove unplaced connections",
        "All other connections",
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
    rule(
        "placed.strips_empty",
        "Remove placed functions",
        "Terminal strip definitions without terminals",
    ),
    rule(
        "placed.plugs_empty",
        "Remove placed functions",
        "Plug definitions without pins",
    ),
    rule(
        "unplaced_devices.general",
        "Remove completely unplaced devices",
        "General devices",
    ),
    rule(
        "unplaced_devices.strips",
        "Remove completely unplaced devices",
        "Terminal strips",
    ),
    rule(
        "unplaced_devices.plugs",
        "Remove completely unplaced devices",
        "Plugs",
    ),
    rule(
        "unplaced_devices.plc",
        "Remove completely unplaced devices",
        "PLC",
    ),
    rule(
        "unplaced_devices.cables",
        "Remove completely unplaced devices",
        "Cables",
    ),
    rule(
        "no_main.general",
        "Remove unplaced functions without main functions",
        "General devices",
    ),
    rule(
        "no_main.strips",
        "Remove unplaced functions without main functions",
        "Terminal strips / terminals",
    ),
    rule(
        "no_main.plugs",
        "Remove unplaced functions without main functions",
        "Plugs / pins",
    ),
    rule(
        "no_main.plc",
        "Remove unplaced functions without main functions",
        "PLC devices / connection points",
    ),
    rule(
        "no_main.cables",
        "Remove unplaced functions without main functions",
        "Cables / connections in cable",
    ),
    rule("comments.all", "Comments", "Remove all comments"),
    rule(
        "nets.invalid_connections",
        "Net definition points",
        "Delete invalid connections",
    ),
    rule(
        "nets.merge",
        "Net definition points",
        "Merge net definition points",
    ),
    rule(
        "nets.superfluous",
        "Net definition points",
        "Remove superfluous net definition points",
    ),
    rule(
        "nets.all",
        "Net definition points",
        "Remove all net definition points and correct connection symbols",
    ),
    rule(
        "revision.comparison_results",
        "Revision control",
        "Results of property comparison",
    ),
    rule(
        "3d.no_main",
        "3D data",
        "Remove part placements without main function",
    ),
    rule(
        "3d.points",
        "3D data",
        "Remove unused connection points at part placements",
    ),
    rule(
        "3d.routes",
        "3D data",
        "Remove routing connections made invalid by net optimization",
    ),
    rule("3d.unplaced", "3D data", "Remove unplaced functions"),
    rule("3d.surfaces", "3D data", "Remove empty mounting surfaces"),
    rule(
        "3d.view_references",
        "3D data",
        "Remove invalid items and connections from layout space views",
    ),
    rule("protection.device", "Protection", "Device protection"),
    rule(
        "protection.manual",
        "Protection",
        "Manual change protection",
    ),
    rule(
        "protection.subproject",
        "Protection",
        "Automatic change protection: filed-off subprojects",
    ),
    rule(
        "protection.pre_planning",
        "Protection",
        "Automatic change protection: pages from macros in pre-planning",
    ),
    rule(
        "protection.import_3d",
        "Protection",
        "Automatic change protection: import of 3D layout spaces",
    ),
    rule(
        "protection.working_section",
        "Protection",
        "Automatic change protection: completed working sections",
    ),
];

/// The rules the program carries out outside the document (files and schemes), after
/// the document's: their keys and labels.
pub const APP_RULES: &[Rule] = &[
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
    rule(
        "general.search_results",
        "Remove project data",
        "List of search results",
    ),
    rule(
        "reorganize.project",
        "Reorganize project",
        "Reorganize project database",
    ),
    rule(ADVANCED_REORGANIZE, "Reorganize project", "Advanced mode"),
];

/// The rule ticking its node leaves alone (PRJ-040): it regenerates the connections, so it
/// is ticked by itself.
pub const ADVANCED_REORGANIZE: &str = "reorganize.advanced";

/// The scheme value naming the page filter scheme that limits a run (PRJ-040, PRJ-044).
pub const FILTER_KEY: &str = "filter";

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
    /// How pages sort: the first net definition point of a net is the graphically first.
    pub pages: &'a crate::page::PageStructure,
    /// The texts of the project's settings: the forms and plot frames they name are used.
    pub settings: &'a [String],
    /// How the data types of PLC connection points are found (PRJ-046).
    pub determination: &'a crate::plc_exchange::Determination,
    /// Whether the run may touch an object (PRJ-040): a filter or a working section leaves
    /// the others alone.
    pub scope: &'a dyn Fn(&Document, &Object) -> bool,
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
        apply_all(&mut scratch, &changes);
        all.extend(changes);
        done.push(Done { rule: *r, count });
    }
    (all, done)
}

/// [`apply_to`] for each of `changes`, in order.
pub(crate) fn apply_all(doc: &mut Document, changes: &[Change]) {
    for c in changes {
        apply_to(doc, c);
    }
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

pub(crate) fn clear(o: &Object, key: &str) -> Option<Change> {
    o.get(key).is_some().then(|| Change::SetProp {
        id: o.id,
        key: key.into(),
        slot: 0,
        value: None,
    })
}

/// The changes removing those of `ids` in scope with everything below them, and how many.
pub(crate) fn removed(
    doc: &Document,
    ctx: &Context<'_>,
    mut ids: Vec<ObjectId>,
) -> (Vec<Change>, usize) {
    ids.retain(|id| doc.get(*id).is_some_and(|o| (ctx.scope)(doc, o)));
    ids.sort();
    ids.dedup();
    let n = ids.len();
    (remove_tree(doc, ids), n)
}

/// The unplaced functions of `doc` whose report role `role` says.
pub(crate) fn unplaced(doc: &Document, role: impl Fn(Option<ReportRole>) -> bool) -> Vec<&Object> {
    doc.of_class(crate::function::CLASS)
        .filter(|o| !Function(o).is_placed(doc))
        .filter(|o| role(Function(o).definition().map(|d| d.report)))
        .collect()
}

/// The changes of rule `key` on `doc` and how many objects it touched.
fn run(key: &str, doc: &Document, ctx: &Context<'_>) -> (Vec<Change>, usize) {
    use ReportRole as R;
    let removed = |ids: Vec<ObjectId>| removed(doc, ctx, ids);
    let in_scope = |o: &&Object| (ctx.scope)(doc, o);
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
            let (parts, _) = crate::parts_sync::unused(doc);
            removed(parts)
        }
        "general.part_variants" => {
            let (_, variants) = crate::parts_sync::unused(doc);
            removed(variants)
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
                .filter(in_scope)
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
                .filter(in_scope)
                .filter_map(|o| clear(o, crate::groups::PROTECTED_KEY))
                .collect();
            let n = c.len();
            (c, n)
        }
        "general.macro_property" => {
            let c: Vec<Change> = doc
                .iter()
                .filter(in_scope)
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
        "unplaced.cables" => removed(ids(unplaced(doc, |r| {
            matches!(r, Some(R::Cable | R::Shield))
        }))),
        "unplaced.device_boxes" => removed(ids(unplaced(doc, |r| r == Some(R::DeviceBox)))),
        "placed.placeholders" => removed(of_class(crate::placeholder::CLASS)),
        "placed.macro_boxes" => removed(of_class(crate::macro_box::CLASS)),
        "comments.all" => {
            let mut ids = of_class(crate::comment::CLASS);
            ids.retain(|id| doc.get(*id).is_some_and(|o| in_scope(&o)));
            let n = ids.len();
            (crate::comment::delete(doc, &ids), n)
        }
        "revision.comparison_results" => removed(of_class(crate::compare::RESULT_CLASS)),
        "3d.view_references" => crate::saved_views3d::compress(doc),
        _ => crate::compress_rules::run(key, doc, ctx),
    }
}

pub(crate) fn ids(v: Vec<&Object>) -> Vec<ObjectId> {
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
            pages: &crate::page::PageStructure::default(),
            settings: &[],
            determination: &Default::default(),
            scope: &|_, _| true,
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
