//! Topology reports and what passes a routing path (T7.19, ADR-0110; spec CAB-062,
//! FDEF-054, RPT-016~): routed cables and connections, the routing path diagram and the
//! routing path list, and the Cables / connections of one path.

use crate::derived::Context;
use crate::device_tag::Completion;
use crate::form_fill::Record;
use crate::object::{Document, Object, ObjectId};
use crate::report::Item;
use crate::topology as tp;

/// Topology: routed cables / connections (FDEF-054).
pub const ROUTED: &str = "topology_routed_cables_connections";
/// Topology: routing path diagram (FDEF-054): per path, what passes it.
pub const PATH_DIAGRAM: &str = "topology_routing_path_diagram";
/// Topology: routing path list (FDEF-054): a record per path.
pub const PATH_LIST: &str = "topology_routing_path_list";

pub const TYPES: [&str; 3] = [ROUTED, PATH_DIAGRAM, PATH_LIST];

/// A routed cable or connection (CAB-062): a cable whose connections all passed is one,
/// by its main function; otherwise each connection.
#[derive(Debug, Clone, PartialEq)]
pub struct Passing<'a> {
    /// The cable's main function, or the connection.
    pub object: &'a Object,
    pub cable: bool,
    pub connections: Vec<ObjectId>,
    pub source: Option<&'a Object>,
    pub target: Option<&'a Object>,
    /// The paths passed, in order.
    pub track: Vec<ObjectId>,
}

/// What was routed through `path`, or anywhere when none, by DT (CAB-062): a cable once
/// when every routed connection of it passed, otherwise each connection.
pub fn passing<'a>(doc: &'a Document, path: Option<ObjectId>, c: &Completion) -> Vec<Passing<'a>> {
    // Multi-line connection → its track.
    let routed: Vec<(ObjectId, Vec<ObjectId>)> = doc
        .of_class(crate::routing::CLASS)
        .filter_map(|r| {
            let k = r
                .text(crate::routing::ROUTED_KEY)
                .parse()
                .ok()
                .map(ObjectId)?;
            Some((k, tp::track(r)))
        })
        .filter(|(_, track)| !track.is_empty())
        .filter(|(_, track)| path.is_none_or(|p| track.contains(&p)))
        .collect();
    let ends = |k: ObjectId| {
        let o = doc.get(k)?;
        let r = crate::connection::ConnectionRef::of(o)?;
        let end = |e: Option<crate::connection::End>| e.and_then(|e| doc.get(e.function));
        Some((end(r.source()), end(r.target())))
    };
    let mut taken = std::collections::BTreeSet::new();
    let mut out = Vec::new();
    for cable in crate::cable::cables(doc, c) {
        let mine: Vec<&(ObjectId, Vec<ObjectId>)> = routed
            .iter()
            .filter(|(k, _)| cable.connections.contains(k))
            .collect();
        let all_routed = cable.connections.iter().all(|k| {
            crate::routing::routing_connection_of(doc, *k).is_some_and(|r| !tp::track(r).is_empty())
        });
        if mine.is_empty() || mine.len() != cable.connections.len() || !all_routed {
            continue;
        }
        let Some(main) = cable.main(doc).and_then(|m| doc.get(m)) else {
            continue;
        };
        let (source, target) = ends(mine[0].0).unwrap_or((None, None));
        out.push(Passing {
            object: main,
            cable: true,
            connections: mine.iter().map(|(k, _)| *k).collect(),
            source,
            target,
            track: {
                let own = tp::track(main);
                if own.is_empty() {
                    mine[0].1.clone()
                } else {
                    own
                }
            },
        });
        taken.extend(mine.iter().map(|(k, _)| *k));
    }
    for (k, track) in &routed {
        if taken.contains(k) {
            continue;
        }
        let Some(o) = doc.get(*k) else { continue };
        let (source, target) = ends(*k).unwrap_or((None, None));
        out.push(Passing {
            object: o,
            cable: false,
            connections: vec![*k],
            source,
            target,
            track: track.clone(),
        });
    }
    let mut named: Vec<(String, Passing<'a>)> =
        out.into_iter().map(|p| (name(doc, &p, c), p)).collect();
    named.sort_by(|a, b| natural(&a.0, &b.0));
    named.into_iter().map(|(_, p)| p).collect()
}

fn natural(a: &str, b: &str) -> std::cmp::Ordering {
    crate::page::NaturalKey::new(a).cmp(&crate::page::NaturalKey::new(b))
}

/// The name a passing cable or connection is listed by (CAB-062): the cable's DT; a
/// connection's "source - target".
pub fn name(doc: &Document, p: &Passing<'_>, c: &Completion) -> String {
    if p.cable {
        return crate::device_tag::shown(doc, p.object, c);
    }
    let end = |o: Option<&Object>| {
        o.map(|o| crate::device_tag::shown(doc, o, c))
            .unwrap_or_default()
    };
    let own = crate::device_tag::shown(doc, p.object, c);
    let ends = format!("{} - {}", end(p.source), end(p.target));
    if own.is_empty() {
        ends
    } else {
        format!("{own}: {ends}")
    }
}

/// The routing paths of the project, by DT.
pub fn paths<'a>(doc: &'a Document, c: &Completion) -> Vec<&'a Object> {
    let v = doc
        .of_class(crate::function::CLASS)
        .filter(|o| tp::is_path(o) || crate::routing::is_partial(o));
    let mut named: Vec<(String, &'a Object)> = v
        .into_iter()
        .map(|o| (crate::device_tag::shown(doc, o, c), o))
        .collect();
    named.sort_by(|a, b| natural(&a.0, &b.0));
    named.into_iter().map(|(_, o)| o).collect()
}

/// A passing cable or connection with its ends and parts (FDEF-054's shared elements).
fn passing_record<'a>(doc: &'a Document, p: &Passing<'a>, c: &Completion) -> Record<'a> {
    let mut r = Record::with("record", p.object);
    r.objects.insert("cable_connection".into(), vec![p.object]);
    let (refs, parts) = crate::report::parts_of(doc, p.object);
    r.objects
        .insert("cable_connection_part_reference".into(), refs);
    r.objects.insert(
        "cable_connection_part".into(),
        parts.into_iter().map(|(_, p)| p).collect(),
    );
    ends_into(doc, &mut r, p.source, p.target);
    r.name = name(doc, p, c);
    r.device.clone_from(&r.name);
    r
}

/// The source and target devices of a record and their parts (FDEF-054).
fn ends_into<'a>(
    doc: &'a Document,
    r: &mut Record<'a>,
    source: Option<&'a Object>,
    target: Option<&'a Object>,
) {
    for (side, o) in [("source", source), ("target", target)] {
        let Some(o) = o else { continue };
        r.objects.insert(format!("device_{side}"), vec![o]);
        let (refs, parts) = crate::report::parts_of(doc, o);
        r.objects.insert(format!("part_reference_{side}"), refs);
        r.objects.insert(
            format!("part_{side}"),
            parts.into_iter().map(|(_, p)| p).collect(),
        );
    }
}

/// A path's own elements (FDEF-054): the path and its parts.
fn path_into<'a>(doc: &'a Document, r: &mut Record<'a>, path: &'a Object) {
    r.objects.insert("routing_path_topology".into(), vec![path]);
    let (refs, parts) = crate::report::parts_of(doc, path);
    r.objects
        .insert("routing_path_part_reference_topology".into(), refs);
    r.objects.insert(
        "routing_path_part_topology".into(),
        parts.into_iter().map(|(_, p)| p).collect(),
    );
}

/// The records of topology report type `report_type`; none for another type.
pub fn records<'a>(ctx: &Context<'a>, report_type: &str) -> Option<Vec<Item<'a>>> {
    let (doc, c) = (ctx.doc, &ctx.completion);
    let mut out = Vec::new();
    match report_type {
        ROUTED => {
            for (k, p) in passing(doc, None, c).iter().enumerate() {
                let mut r = passing_record(doc, p, c);
                r.sort_keys = vec![format!("{k:08}")];
                out.push(crate::report::plain(r));
            }
        }
        PATH_DIAGRAM => {
            for path in paths(doc, c) {
                let path_name = crate::device_tag::shown(doc, path, c);
                for (k, p) in passing(doc, Some(path.id), c).iter().enumerate() {
                    let mut r = passing_record(doc, p, c);
                    path_into(doc, &mut r, path);
                    r.header = Some(path);
                    r.group.clone_from(&path_name);
                    r.page_break.clone_from(&path_name);
                    r.device.clone_from(&path_name);
                    r.sort_keys = vec![path_name.clone(), format!("{k:08}")];
                    out.push(crate::report::plain(r));
                }
            }
        }
        PATH_LIST => {
            for (k, path) in paths(doc, c).into_iter().enumerate() {
                let mut r = Record::with("record", path);
                path_into(doc, &mut r, path);
                let (s, t) = tp::ends(path)
                    .map(|(s, t)| (doc.get(s), doc.get(t)))
                    .unwrap_or((None, None));
                ends_into(doc, &mut r, s, t);
                r.name = crate::device_tag::shown(doc, path, c);
                r.device.clone_from(&r.name);
                r.sort_keys = vec![format!("{k:08}")];
                out.push(crate::report::plain(r));
            }
        }
        _ => return None,
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Change;
    use crate::identifier::Block;
    use crate::routing::Options;
    use crate::routing::tests::{Net, pt};
    use crate::value::Value;

    /// K1 - P1 - RP1 - P2 - K2 with cable W1 of two wires and a loose wire, routed.
    fn routed() -> (Net, [ObjectId; 2], ObjectId) {
        let mut n = Net::new();
        let page = n.page();
        let k1 = n.device(page, "K1", pt(0.0, 0.0), 0.0, 0.0);
        let k2 = n.device(page, "K2", pt(200.0, 0.0), 0.0, 0.0);
        n.point(page, pt(100.0, 0.0), "RP1");
        let p1 = n.path(page, pt(0.0, 0.0), pt(100.0, 0.0), "P1", 1000.0);
        let p2 = n.path(page, pt(100.0, 0.0), pt(200.0, 0.0), "P2", 1000.0);
        let (cable, ch) =
            crate::cable::new_line(&n.s.doc, page, pt(0.0, 50.0), pt(50.0, 50.0), false, &n.c)
                .unwrap();
        n.commit(ch);
        n.commit(vec![Change::set(
            cable,
            Block::Device.key(),
            Value::Text("W1".into()),
        )]);
        n.wire(k1, k2, "BK", "W1");
        n.wire(k1, k2, "BN", "W1");
        let loose = n.wire(k1, k2, "BU", "");
        assert_eq!(n.route(&Options::default()).routed, 3);
        (n, [p1, p2], loose)
    }

    #[test]
    fn the_path_only_filter_shows_only_routing_paths() {
        // CAB-058 acceptance.
        use crate::topology::{NavKind, navigator};
        let (n, [p1, p2], _) = routed();
        let paths: Vec<ObjectId> = navigator(&n.s.doc, Some(NavKind::Path), &n.c)
            .into_iter()
            .map(|(_, _, o)| o.id)
            .collect();
        assert_eq!(paths, [p1, p2]);
        let all = navigator(&n.s.doc, None, &n.c);
        let kinds: std::collections::BTreeSet<NavKind> = all.iter().map(|(k, ..)| *k).collect();
        assert_eq!(kinds.len(), 3, "paths, points and targets");
    }

    #[test]
    fn a_complete_cable_is_one_row() {
        // CAB-062 acceptance: a cable whose connections all pass is listed once.
        let (n, [p1, _], loose) = routed();
        let rows = passing(&n.s.doc, Some(p1), &n.c);
        assert_eq!(
            rows.len(),
            2,
            "{:?}",
            rows.iter()
                .map(|p| name(&n.s.doc, p, &n.c))
                .collect::<Vec<_>>()
        );
        let cable = rows.iter().find(|p| p.cable).unwrap();
        assert_eq!(cable.connections.len(), 2);
        assert!(name(&n.s.doc, cable, &n.c).ends_with("W1"));
        assert!(rows.iter().any(|p| !p.cable && p.object.id == loose));
    }

    #[test]
    fn a_routing_path_report_lists_the_routed_cables() {
        // T7.19 acceptance: the routing path diagram lists, per path, the routed cables.
        let (n, [p1, p2], _) = routed();
        let settings =
            crate::settings::Settings::new(crate::settings::SettingsRegistry::standard());
        let fmt =
            crate::value::DisplayFormat::from_settings(&settings, crate::value::Lang::new("en"));
        let ctx = Context::new(&n.s.doc, &settings, fmt);
        let diagram = records(&ctx, PATH_DIAGRAM).unwrap();
        assert_eq!(diagram.len(), 4, "two rows under each of two paths");
        let under = |p: ObjectId| {
            diagram
                .iter()
                .filter(|i| i.record.header.is_some_and(|h| h.id == p))
                .count()
        };
        assert_eq!((under(p1), under(p2)), (2, 2));
        assert!(
            diagram
                .iter()
                .any(|i| i.record.objects["cable_connection"][0].text(Block::Device.key()) == "W1")
        );
        let list = records(&ctx, PATH_LIST).unwrap();
        assert_eq!(list.len(), 2);
        assert!(list[0].record.objects.contains_key("device_source"));
        assert_eq!(records(&ctx, ROUTED).unwrap().len(), 2);
        assert!(records(&ctx, "parts_list").is_none());
    }
}
