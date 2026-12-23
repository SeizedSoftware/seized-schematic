//! Routing between identification structures (T7.20, ADR-0110; spec CAB-055, CAB-061,
//! CAB-063): the main functions a structure routing point stands for, their unplaced
//! topology functions joined to the point by unplaced paths, and the connected-structures
//! filter that restricts them.

use crate::command::Change;
use crate::device_tag::Completion;
use crate::filter::Filter;
use crate::function::{self, Function, Representation};
use crate::identifier::{Block, DEVICE_BLOCKS};
use crate::object::{Document, Object, ObjectId};
use crate::topology as tp;
use crate::value::Value;

/// A structure routing point's connected-structures filter (CAB-061): a filter's rows, as
/// TOML.
pub const FILTER_KEY: &str = "topology_connected_structures_filter";
/// The structure routing point an unplaced topology function or path was generated for.
pub const GENERATED_FOR_KEY: &str = "topology_generated_for";

/// The identification structure of `o`: its non-device identifier blocks.
pub fn structure_of(o: &Object) -> Vec<(Block, String)> {
    DEVICE_BLOCKS
        .iter()
        .filter(|b| **b != Block::Device)
        .map(|b| (*b, Function(o).block(*b).to_string()))
        .collect()
}

/// The connected-structures filter of structure routing point `o` (CAB-061).
pub fn filter_of(o: &Object) -> Filter {
    toml::from_str(o.text(FILTER_KEY)).unwrap_or_default()
}

/// The change storing `filter` on structure routing point `id` (CAB-061).
pub fn set_filter(id: ObjectId, filter: &Filter) -> Change {
    let text = toml::to_string(filter).unwrap_or_default();
    Change::set(id, FILTER_KEY, Value::Text(text))
}

/// Whether `o` is a main function a structure routing point can stand for (CAB-063): a
/// logical main function of the schematic, not of the topology, nor a cable.
fn is_candidate(o: &Object) -> bool {
    let f = Function(o);
    o.class == function::CLASS
        && f.is_main()
        && f.is_logical()
        && f.representation() != Representation::Topology
        && !crate::cable::is_cable(o)
        && !crate::cable::is_shield(o)
        && !o.text(Block::Device.key()).is_empty()
}

/// The topology functions generated for structure routing point `srp`, with their paths.
pub fn generated(doc: &Document, srp: ObjectId) -> Vec<(&Object, Option<&Object>)> {
    let mark = srp.to_string();
    let paths: Vec<&Object> = doc
        .of_class(function::CLASS)
        .filter(|o| tp::is_path(o) && o.text(GENERATED_FOR_KEY) == mark)
        .collect();
    doc.of_class(function::CLASS)
        .filter(|o| tp::is_topology_function(o) && o.text(GENERATED_FOR_KEY) == mark)
        .map(|t| {
            let path = paths
                .iter()
                .copied()
                .find(|p| tp::ends(p).is_some_and(|(a, _)| a == t.id));
            (t, path)
        })
        .collect()
}

/// The project's main functions without a topology function (CAB-063), by DT.
pub fn without_topology<'a>(doc: &'a Document, c: &Completion) -> Vec<&'a Object> {
    let with_topology: std::collections::BTreeSet<String> = doc
        .of_class(function::CLASS)
        .filter(|o| tp::is_topology_function(o))
        .map(|o| Function(o).device_key(c))
        .collect();
    let mut v: Vec<(String, &Object)> = doc
        .of_class(function::CLASS)
        .filter(|o| is_candidate(o))
        .filter(|o| !with_topology.contains(&Function(o).device_key(c)))
        .map(|o| (crate::device_tag::shown(doc, o, c), o))
        .collect();
    v.sort_by(|a, b| crate::page::NaturalKey::new(&a.0).cmp(&crate::page::NaturalKey::new(&b.0)));
    v.into_iter().map(|(_, o)| o).collect()
}

/// Those of `srp`'s structure, which the automatic procedure takes (CAB-055).
pub fn candidates<'a>(doc: &'a Document, srp: &Object, c: &Completion) -> Vec<&'a Object> {
    let structure = structure_of(srp);
    without_topology(doc, c)
        .into_iter()
        .filter(|o| structure_of(o) == structure)
        .collect()
}

/// Whether function `f` of structure routing point `srp`'s structure passes the filters of
/// the other structure routing points connected to `srp` (CAB-061).
pub fn passes(
    doc: &Document,
    srp: ObjectId,
    f: &Object,
    fmt: &crate::value::DisplayFormat,
) -> bool {
    let tested = crate::filter::function_object(f);
    tp::network(doc, srp)
        .into_iter()
        .filter(|id| *id != srp)
        .filter_map(|id| doc.get(id))
        .filter(|o| tp::is_structure_routing_point(o))
        .all(|q| filter_of(q).matches(&tested, fmt))
}

/// The changes giving each of `functions` an unplaced topology function joined to
/// structure routing point `srp` by an unplaced automatic path (CAB-055, CAB-063).
pub fn generate(
    doc: &Document,
    srp: ObjectId,
    functions: &[ObjectId],
    c: &Completion,
) -> Result<Vec<Change>, String> {
    let point = doc
        .get(srp)
        .ok_or("the structure routing point no longer exists")?;
    if !tp::is_structure_routing_point(point) {
        return Err("Topology functions are generated at structure routing points".into());
    }
    let root = doc
        .of_class(crate::props::class::PROJECT)
        .next()
        .map(|o| o.id)
        .ok_or("no project")?;
    let mark = Value::Text(srp.to_string());
    let mut out = Vec::new();
    for id in functions {
        let (t, mut ch) = tp::new_unplaced_topology_function(doc, root, *id, c)?;
        if let Some(Change::Insert(o)) = ch.first_mut() {
            o.props.insert_raw(GENERATED_FOR_KEY, 0, mark.clone());
        }
        out.extend(ch);
        let path_tag = [(Block::Device, String::new())];
        let (_, mut ch) = function::create(doc, root, tp::ROUTING_PATH, &path_tag, c)?;
        if let Some(Change::Insert(o)) = ch.first_mut() {
            for (k, v) in [
                (
                    function::REPRESENTATION_KEY,
                    Value::Int(Representation::Topology.code()),
                ),
                (tp::SOURCE_KEY, Value::Text(t.to_string())),
                (tp::TARGET_KEY, Value::Text(srp.to_string())),
                (tp::LENGTH_KEY, Value::Dec(0.0)),
                (tp::AUTOMATIC_PATH_KEY, Value::Bool(true)),
                (GENERATED_FOR_KEY, mark.clone()),
            ] {
                o.props.insert_raw(k, 0, v);
            }
        }
        out.extend(ch);
    }
    Ok(out)
}

/// CAB-063 OK: the functions connected to `srp` become exactly `wanted`: missing ones
/// generated, generated ones no longer wanted removed with their paths.
pub fn set_connected(
    doc: &Document,
    srp: ObjectId,
    wanted: &[ObjectId],
    c: &Completion,
) -> Result<Vec<Change>, String> {
    let have = generated(doc, srp);
    let key_of = |id: &ObjectId| doc.get(*id).map(|o| Function(o).device_key(c));
    let wanted_keys: Vec<String> = wanted.iter().filter_map(key_of).collect();
    let mut out = Vec::new();
    for (t, path) in &have {
        if !wanted_keys.contains(&Function(t).device_key(c)) {
            out.push(Change::Remove(t.id));
            if let Some(p) = path {
                out.push(Change::Remove(p.id));
            }
        }
    }
    let have_keys: Vec<String> = have
        .iter()
        .map(|(t, _)| Function(t).device_key(c))
        .collect();
    let new: Vec<ObjectId> = wanted
        .iter()
        .copied()
        .filter(|id| key_of(id).is_some_and(|k| !have_keys.contains(&k)))
        .collect();
    out.extend(generate(doc, srp, &new, c)?);
    Ok(out)
}

/// The unplaced topology functions generated for structure routing point `srp`, in the
/// order they are placed (CAB-063).
pub fn unplaced(doc: &Document, srp: ObjectId, c: &Completion) -> Vec<ObjectId> {
    let mut v: Vec<(String, ObjectId)> = generated(doc, srp)
        .into_iter()
        .filter(|(t, _)| !Function(t).is_placed(doc))
        .map(|(t, _)| (crate::device_tag::shown(doc, t, c), t.id))
        .collect();
    v.sort_by(|a, b| crate::page::NaturalKey::new(&a.0).cmp(&crate::page::NaturalKey::new(&b.0)));
    v.into_iter().map(|(_, id)| id).collect()
}

/// Place > automatic (CAB-055, CAB-063): the unplaced functions generated for placed
/// structure routing point `srp` in columns of ten to its right, each joined to it.
pub fn place_automatically(
    doc: &Document,
    srp: ObjectId,
    c: &Completion,
) -> Result<Vec<Change>, String> {
    let point = doc
        .get(srp)
        .ok_or("the structure routing point no longer exists")?;
    let (Some(page), Some(at)) = (
        point.parent.filter(|_| Function(point).is_placed(doc)),
        tp::anchor(point),
    ) else {
        return Err("Place the structure routing point first".into());
    };
    // As far apart on paper at every scale, like the symbols.
    let scale = doc
        .get(page)
        .map_or(1.0, |p| crate::page::PageRef(p).scale());
    // Rows already taken by an earlier run are left out.
    let taken = |p: seized_geom::Point| {
        doc.children(page)
            .filter_map(tp::anchor)
            .any(|q| q.distance(p) < 1.0)
    };
    let mut places = (0..).map(|k| {
        let (column, row) = (k / 10, k % 10);
        at + seized_geom::Point::new(
            20.0 * scale * f64::from(column + 1),
            -15.0 * scale * f64::from(row),
        )
    });
    let mut symbols = crate::topology_symbols::Symbols::of(doc, page);
    let mut out = Vec::new();
    for id in unplaced(doc, srp, c) {
        let to = places.find(|p| !taken(*p)).expect("the places have no end");
        out.extend(tp::place_showing(doc, id, page, to, &mut symbols)?);
    }
    out.extend(symbols.library_changes(doc)?);
    Ok(out)
}

/// CAB-055 automatic: at each of `points` (every structure routing point when empty), the
/// candidates passing the connected points' filters generated.
pub fn generate_automatic(
    doc: &Document,
    points: &[ObjectId],
    c: &Completion,
    fmt: &crate::value::DisplayFormat,
) -> Result<Vec<Change>, String> {
    let all: Vec<ObjectId> = if points.is_empty() {
        doc.of_class(function::CLASS)
            .filter(|o| tp::is_structure_routing_point(o))
            .map(|o| o.id)
            .collect()
    } else {
        points.to_vec()
    };
    let mut out = Vec::new();
    // Functions generated at an earlier point of this run are not candidates again.
    let mut scratch = doc.clone();
    for srp in all {
        let Some(point) = scratch.get(srp) else {
            continue;
        };
        let chosen: Vec<ObjectId> = candidates(&scratch, point, c)
            .into_iter()
            .filter(|f| passes(&scratch, srp, f, fmt))
            .map(|f| f.id)
            .collect();
        let ch = generate(&scratch, srp, &chosen, c)?;
        crate::compress::apply_all(&mut scratch, &ch);
        out.extend(ch);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::filter::{Criterion, Operator, Row};
    use crate::routing::Options;
    use crate::routing::tests::{Net, pt};

    /// Structure routing point `+loc` at `at`, and a coil `-dt` of that location (no
    /// topology function).
    fn structure(n: &mut Net, page: ObjectId, loc: &str, at: seized_geom::Point) -> ObjectId {
        let tag = vec![
            (Block::LocationDesignation, loc.to_string()),
            (Block::Device, format!("SRP{loc}")),
        ];
        let (id, ch) = tp::new_routing_point(&n.s.doc, page, at, true, &tag, &n.c).unwrap();
        n.commit(ch);
        id
    }

    fn device(n: &mut Net, loc: &str, dt: &str) -> ObjectId {
        const COIL: &str = "electrical_engineering/coils_contacts_and_protective_circuits/coil/coil_2_connection_points/coil_general";
        let tag = vec![
            (Block::LocationDesignation, loc.to_string()),
            (Block::Device, dt.to_string()),
        ];
        let (f, ch) = function::create(&n.s.doc, n.root, COIL, &tag, &n.c).unwrap();
        n.commit(ch);
        n.commit(vec![Change::set(f, function::MAIN_KEY, Value::Bool(true))]);
        f
    }

    fn fmt() -> crate::value::DisplayFormat {
        let s = crate::settings::Settings::new(crate::settings::SettingsRegistry::standard());
        crate::value::DisplayFormat::from_settings(&s, crate::value::Lang::new("en"))
    }

    fn routed_pairs(n: &Net) -> Vec<(String, String)> {
        let name = |id: &str| {
            id.parse()
                .ok()
                .map(ObjectId)
                .and_then(|i| n.s.doc.get(i))
                .map(|o| o.text(Block::Device.key()).to_string())
                .unwrap_or_default()
        };
        let mut v: Vec<(String, String)> =
            n.s.doc
                .of_class(crate::routing::CLASS)
                .filter(|r| !tp::track(r).is_empty())
                .map(|r| {
                    (
                        name(r.text(crate::routing::SOURCE_KEY)),
                        name(r.text(crate::routing::TARGET_KEY)),
                    )
                })
                .collect();
        v.sort();
        v
    }

    #[test]
    fn two_enclosures_get_routing_connections_through_their_structure_points() {
        // CAB-055 acceptance: enclosures of different locations get unplaced routing
        // connections after the automatic procedure.
        let mut n = Net::new();
        let page = n.page();
        let a = structure(&mut n, page, "O1", pt(0.0, 0.0));
        let b = structure(&mut n, page, "O2", pt(100.0, 0.0));
        n.path(page, pt(0.0, 0.0), pt(100.0, 0.0), "P1", 5000.0);
        let k1 = device(&mut n, "O1", "K1");
        let k2 = device(&mut n, "O2", "K2");
        n.wire(k1, k2, "BK", "");
        assert_eq!(candidates(&n.s.doc, n.s.doc.get(a).unwrap(), &n.c).len(), 1);
        let ch = generate_automatic(&n.s.doc, &[], &n.c, &fmt()).unwrap();
        n.commit(ch);
        assert_eq!(generated(&n.s.doc, a).len(), 1);
        assert_eq!(generated(&n.s.doc, b).len(), 1);
        assert!(
            generated(&n.s.doc, a)
                .iter()
                .all(|(t, p)| !Function(t).is_placed(&n.s.doc) && p.is_some()),
            "unplaced, joined by a path"
        );
        assert_eq!(n.route(&Options::default()).routed, 1);
        assert_eq!(routed_pairs(&n), [("K1".to_string(), "K2".to_string())]);
        // Generating again finds nothing new.
        assert!(
            generate_automatic(&n.s.doc, &[], &n.c, &fmt())
                .unwrap()
                .is_empty()
        );
        // Place > automatic puts the function beside its point, its path a line between
        // them; nothing is left to place.
        let ch = place_automatically(&n.s.doc, a, &n.c).unwrap();
        n.commit(ch);
        assert!(unplaced(&n.s.doc, a, &n.c).is_empty());
        let (t, path) = generated(&n.s.doc, a)[0];
        assert_eq!(t.parent, Some(page));
        assert_eq!(
            crate::graphics::shape_of(path.unwrap()),
            Some(&seized_geom::Shape::Polyline {
                points: vec![pt(20.0, 0.0), pt(0.0, 0.0)],
                closed: false,
                bulges: Vec::new()
            })
        );
        // The dialog's OK with nothing connected removes them.
        let ch = set_connected(&n.s.doc, a, &[], &n.c).unwrap();
        n.commit(ch);
        assert!(generated(&n.s.doc, a).is_empty());
    }

    #[test]
    fn a_connected_structures_filter_restricts_the_other_structures() {
        // CAB-061 acceptance: with location O2 as the filter of the first point, no routing
        // connection involves =A1+O3-U3.
        let mut n = Net::new();
        let page = n.page();
        let p1 = structure(&mut n, page, "O1", pt(0.0, 0.0));
        structure(&mut n, page, "O2", pt(100.0, 0.0));
        structure(&mut n, page, "O3", pt(200.0, 0.0));
        n.path(page, pt(0.0, 0.0), pt(100.0, 0.0), "P1", 1000.0);
        n.path(page, pt(100.0, 0.0), pt(200.0, 0.0), "P2", 1000.0);
        let u1 = device(&mut n, "O1", "U1");
        let u2 = device(&mut n, "O2", "U2");
        let u3 = device(&mut n, "O3", "U3");
        n.wire(u1, u2, "BK", "");
        n.wire(u1, u3, "BN", "");
        n.wire(u2, u3, "BU", "");
        let filter = Filter {
            rows: vec![Row::Criterion(Criterion::new(
                Block::LocationDesignation.key(),
                Operator::Equal,
                "O2",
            ))],
        };
        n.commit(vec![set_filter(p1, &filter)]);
        assert_eq!(filter_of(n.s.doc.get(p1).unwrap()), filter);
        let ch = generate_automatic(&n.s.doc, &[], &n.c, &fmt()).unwrap();
        n.commit(ch);
        n.route(&Options::default());
        assert_eq!(routed_pairs(&n), [("U1".to_string(), "U2".to_string())]);
    }

    #[test]
    fn engraving_texts_drop_the_shared_leading_structure() {
        // API-053: identical leading structure identifiers are dropped; COMPLETE keeps an
        // equal mounting location.
        use crate::cable;
        let mut n = Net::new();
        let page = n.page();
        let k1 = device(&mut n, "O1", "K1");
        let k2 = device(&mut n, "O2", "K2");
        let k3 = device(&mut n, "O1", "K3");
        let (w, ch) =
            cable::new_line(&n.s.doc, page, pt(0.0, 50.0), pt(50.0, 50.0), false, &n.c).unwrap();
        n.commit(ch);
        n.commit(vec![Change::set(
            w,
            Block::Device.key(),
            Value::Text("W1".into()),
        )]);
        n.wire(k1, k2, "BK", "W1");
        let all = cable::cables(&n.s.doc, &n.c);
        let text = |complete| cable::engraving_text(&n.s.doc, &all[0], complete, &n.c).unwrap();
        assert_eq!(text(false), "+O1-K1 / +O2-K2");
        // Same location: dropped, unless complete.
        let (w2, ch) =
            cable::new_line(&n.s.doc, page, pt(0.0, 80.0), pt(50.0, 80.0), false, &n.c).unwrap();
        n.commit(ch);
        n.commit(vec![Change::set(
            w2,
            Block::Device.key(),
            Value::Text("W2".into()),
        )]);
        n.wire(k1, k3, "BN", "W2");
        let all = cable::cables(&n.s.doc, &n.c);
        let w2 = all.iter().find(|x| x.dt.ends_with("W2")).unwrap();
        assert_eq!(
            cable::engraving_text(&n.s.doc, w2, false, &n.c).unwrap(),
            "-K1 / -K3"
        );
        assert_eq!(
            cable::engraving_text(&n.s.doc, w2, true, &n.c).unwrap(),
            "+O1-K1 / +O1-K3"
        );
    }
}
