//! Tidying definition points (AUTO-043): the connection definition points of a net collapsed
//! into one potential definition point, and the net definition points of a net united or, when
//! they hold no net-based connections, replaced by connection definition points.

use std::collections::{BTreeMap, BTreeSet};

use seized_geom::Point;

use crate::command::Change;
use crate::connection::{self, Options, Wanted};
use crate::connection_data as cd;
use crate::object::{Document, Object, ObjectId};
use crate::value::Value;
use crate::{cable, definition_point, net, potential};

/// The placed connections of the project by net, in the order the update derives them.
fn by_net(doc: &Document, options: &Options) -> Vec<Vec<Wanted>> {
    let pages: BTreeSet<ObjectId> = doc
        .of_class(crate::props::class::PAGE)
        .map(|p| p.id)
        .collect();
    let mut nets = net::ProjectNets::of(doc);
    let mut out: Vec<(connection::End, Vec<Wanted>)> = Vec::new();
    for w in connection::derive(doc, &pages, options) {
        let root = nets.root(w.source);
        match out.iter_mut().find(|(r, _)| *r == root) {
            Some((_, wires)) => wires.push(w),
            None => out.push((root, vec![w])),
        }
    }
    out.into_iter().map(|(_, wires)| wires).collect()
}

/// What definition point `o` gives a connection.
fn given(o: &Object) -> impl Iterator<Item = (&'static str, &Value)> {
    cd::definition_point_keys()
        .filter_map(|k| Some((k, o.get(k)?)))
        .filter(|(_, v)| !cd::is_empty(v))
}

/// Whether `o` is a connection definition point of its own: a cable's points and those a
/// cable line made belong to the cable.
fn own_point(o: &Object) -> bool {
    o.class == definition_point::CLASS
        && !cable::is_cable_point(o)
        && o.text(cable::DEFINED_BY_KEY).is_empty()
}

/// CorrectConnections: in every net whose connections all have a definition point giving the
/// same line format, and that no potential definition reaches yet, one potential definition
/// point named `correction-1`, `correction-2`, … takes the format over from them. Then the
/// connection definition points that give nothing are deleted. Returns the changes and how
/// many potential definition points they place.
pub fn correct_connections(
    doc: &Document,
    options: &Options,
) -> Result<(Vec<Change>, usize), String> {
    let mut changes = Vec::new();
    let mut names: BTreeSet<String> = doc
        .of_class(potential::CLASS)
        .map(|o| o.text(potential::NAME_KEY).to_string())
        .collect();
    let with_potential: BTreeSet<_> = connection::connections(doc)
        .filter(|c| !c.0.text(potential::NAME_KEY).is_empty())
        .filter_map(|c| c.key())
        .collect();
    let mut freed: BTreeSet<ObjectId> = BTreeSet::new();
    let mut placed = 0;
    for wires in by_net(doc, options) {
        let named = wires.iter().any(|w| {
            !w.potential_points.is_empty()
                || with_potential.contains(&(w.source.min(w.target), w.source.max(w.target)))
        });
        if named {
            continue;
        }
        let format = |w: &Wanted| -> Vec<Option<Value>> {
            let points: Vec<&Object> = w
                .definition_points
                .iter()
                .filter_map(|p| doc.get(*p))
                .filter(|o| own_point(o))
                .collect();
            cd::FORMAT
                .iter()
                .map(|k| {
                    points
                        .iter()
                        .find_map(|o| o.get(k).filter(|v| !cd::is_empty(v)).cloned())
                })
                .collect()
        };
        let Some(first) = wires.first() else { continue };
        let shared = format(first);
        if shared.iter().all(Option::is_none) || wires.iter().any(|w| format(w) != shared) {
            continue;
        }
        let Some((page, (a, b))) = first.pages.first().copied().zip(
            first
                .lines
                .iter()
                .copied()
                .find(|(a, b)| a.distance(*b) > 1e-6),
        ) else {
            continue;
        };
        let name = (1..)
            .map(|n| format!("correction-{n}"))
            .find(|n| !names.contains(n))
            .expect("numbers do not end");
        let mut data = vec![(potential::NAME_KEY, Value::Text(name.clone()))];
        data.extend(
            cd::FORMAT
                .into_iter()
                .zip(shared)
                .filter_map(|(k, v)| Some((k, v?))),
        );
        // Beside the middle, where a connection's own definition point goes.
        let at = Point::new(a.x + (b.x - a.x) / 4.0, a.y + (b.y - a.y) / 4.0);
        let Some((_, mut c)) = potential::place_on_line(doc, page, at, 0.1, None, &data)? else {
            continue;
        };
        if placed > 0 {
            // The first one brought the symbol.
            c.retain(|c| matches!(c, Change::Insert(o) if o.class == potential::CLASS));
        }
        changes.extend(c);
        names.insert(name);
        placed += 1;
        freed.extend(
            wires
                .iter()
                .flat_map(|w| w.definition_points.iter().copied()),
        );
    }
    for o in doc
        .of_class(definition_point::CLASS)
        .filter(|o| own_point(o))
    {
        let taken = freed.contains(&o.id);
        if given(o).all(|(k, _)| taken && cd::FORMAT.contains(&k)) {
            changes.push(Change::Remove(o.id));
        } else if taken {
            changes.extend(clear(o, &cd::FORMAT));
        }
    }
    Ok((changes, placed))
}

/// The changes removing `keys` from `o`, those it has.
fn clear<'a>(o: &'a Object, keys: &'a [&'static str]) -> impl Iterator<Item = Change> + 'a {
    keys.iter()
        .filter(|k| o.get(k).is_some())
        .map(|k| Change::SetProp {
            id: o.id,
            key: (*k).into(),
            slot: 0,
            value: None,
        })
}

/// The net definition points of each net, the order of the connections they lie on.
fn net_points_by_net(doc: &Document) -> Vec<Vec<&Object>> {
    let mut nets = net::ProjectNets::of(doc);
    let mut out: Vec<(connection::End, Vec<&Object>)> = Vec::new();
    for (id, seed) in nets.seeds.clone() {
        let Some(o) = doc.get(id) else { continue };
        let root = nets.root(seed);
        match out.iter_mut().find(|(r, _)| *r == root) {
            Some((_, points)) => points.push(o),
            None => out.push((root, vec![o])),
        }
    }
    out.into_iter().map(|(_, points)| points).collect()
}

/// UniteNetPoints: the first net definition point of each net takes the daisy chains of the
/// net's others, and the data it has none of itself; the others are deleted. Returns the
/// changes and how many points they delete.
pub fn unite_net_points(doc: &Document) -> (Vec<Change>, usize) {
    let mut changes = Vec::new();
    let mut gone = 0;
    for points in net_points_by_net(doc) {
        let [keep, others @ ..] = &points[..] else {
            continue;
        };
        if others.is_empty() {
            continue;
        }
        let mut chains = net::chains(keep);
        let mut data: BTreeMap<&str, Value> = BTreeMap::new();
        let mut own = net::own_data(keep);
        let mut order = net::target_order(keep);
        for o in others {
            for d in net::own_data(o) {
                if !own.iter().any(|x| x.ids == d.ids) {
                    own.push(d);
                }
            }
            for (id, t) in net::target_order(o) {
                order.entry(id).or_insert(t);
            }
            for c in net::chains(o) {
                if !chains.contains(&c) {
                    chains.push(c);
                }
            }
            let name = o
                .get(net::NAME_KEY)
                .filter(|v| !cd::is_empty(v))
                .map(|v| (net::NAME_KEY, v));
            for (k, v) in given(o).chain(name) {
                if keep.get(k).is_none_or(cd::is_empty) {
                    data.entry(k).or_insert_with(|| v.clone());
                }
            }
            changes.push(Change::Remove(o.id));
            gone += 1;
        }
        if chains != net::chains(keep) {
            changes.push(net::set_chains(keep.id, &chains));
            changes.push(net::set_own_data(keep.id, &own));
            changes.push(net::set_target_order(keep.id, &order));
        }
        changes.extend(data.into_iter().map(|(k, v)| Change::set(keep.id, k, v)));
    }
    (changes, gone)
}

/// RemoveSuperfluousNetPoints: a net definition point without daisy chains and without a net
/// name only gives data. Each is deleted, its data going to a connection definition point on
/// every placed connection of its net, where that has none of its own. Returns the changes
/// and how many points they delete.
pub fn remove_superfluous_net_points(
    doc: &Document,
    options: &Options,
) -> Result<(Vec<Change>, usize), String> {
    let mut changes: Vec<Change> = Vec::new();
    let mut gone = 0;
    let mut loaded = false;
    let mut nets = net::ProjectNets::of(doc);
    for (id, seed) in nets.seeds.clone() {
        let Some(point) = doc.get(id) else { continue };
        if !net::chains(point).is_empty() || !point.text(net::NAME_KEY).is_empty() {
            continue;
        }
        let root = nets.root(seed);
        let data: Vec<(&str, &Value)> = given(point)
            .filter(|(k, _)| !cd::only_from_definition_points(k))
            .collect();
        if !data.is_empty() {
            for c in connection::connections(doc)
                .filter(|c| c.administration() == connection::Administration::Placed)
                .filter(|c| c.source().is_some_and(|s| nets.root(s) == root))
            {
                let (at, symbol, new) = definition_point::for_connection(doc, c, options)?;
                if !symbol.is_empty() && !loaded {
                    changes.extend(symbol);
                    loaded = true;
                }
                match new {
                    Some(mut o) => {
                        for (k, v) in &data {
                            o.props.insert_raw(k, 0, (*v).clone());
                        }
                        changes.push(Change::Insert(o));
                    }
                    None => {
                        let Some(o) = doc.get(at) else { continue };
                        changes.extend(
                            data.iter()
                                .filter(|(k, _)| o.get(k).is_none_or(cd::is_empty))
                                .map(|(k, v)| Change::set(at, k, (*v).clone())),
                        );
                    }
                }
            }
        }
        changes.push(Change::Remove(id));
        gone += 1;
    }
    Ok((changes, gone))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Session;
    use crate::net::tests::{column, run, setup};
    use seized_geom::pt;

    const COLOR: &str = "autoconnecting_line_color_compatibility";

    fn lines(s: &Session, page: ObjectId) -> Vec<Point> {
        connection::page_lines(&s.doc, page)
            .into_iter()
            .map(|(a, b)| pt((a.x + b.x) / 2.0, (a.y + b.y) / 2.0))
            .collect()
    }

    fn define(s: &mut Session, page: ObjectId, at: Point, data: &[(&str, Value)]) -> ObjectId {
        let (id, c) = definition_point::place(&s.doc, page, at, 1.0, None, data)
            .unwrap()
            .unwrap();
        s.commit("cdp", c).unwrap();
        id
    }

    fn net_point(s: &mut Session, page: ObjectId, at: Point, data: &[(&str, Value)]) -> ObjectId {
        let (id, c) = net::place_on_line(&s.doc, page, at, 1.0, None, data)
            .unwrap()
            .unwrap();
        s.commit("ndp", c).unwrap();
        id
    }

    #[test]
    fn one_line_format_of_a_net_becomes_a_potential_definition_point() {
        // AUTO-043 CorrectConnections: a colour every connection of the net has goes to one
        // potential definition point "correction-1"; a point left empty is deleted, one with
        // a cross-section keeps it. A net with two colours stays.
        let (mut s, page) = setup();
        column(&mut s, page, true);
        let at = lines(&s, page);
        assert_eq!(at.len(), 2);
        let red = [(COLOR, Value::Int(1))];
        let plain = define(&mut s, page, at[0], &red);
        let sized = define(
            &mut s,
            page,
            at[1],
            &[
                (COLOR, Value::Int(3)),
                (cd::CROSS_SECTION_KEY, Value::Text("2.5".into())),
            ],
        );
        run(&mut s);
        let options = s.connections.clone();
        assert_eq!(correct_connections(&s.doc, &options).unwrap(), (vec![], 0));
        s.commit("same", vec![Change::set(sized, COLOR, Value::Int(1))])
            .unwrap();
        let (c, n) = correct_connections(&s.doc, &options).unwrap();
        assert_eq!(n, 1);
        s.commit("correct", c).unwrap();
        run(&mut s);
        let points: Vec<&Object> = s.doc.of_class(potential::CLASS).collect();
        assert_eq!(points.len(), 1);
        assert_eq!(points[0].text(potential::NAME_KEY), "correction-1");
        assert!(s.doc.get(plain).is_none());
        let left = s.doc.get(sized).unwrap();
        assert_eq!(left.get(COLOR), None);
        assert_eq!(left.text(cd::CROSS_SECTION_KEY), "2.5");
        for k in connection::connections(&s.doc) {
            assert_eq!(k.0.get(COLOR), Some(&Value::Int(1)), "the look stays");
        }
        assert_eq!(correct_connections(&s.doc, &options).unwrap(), (vec![], 0));
    }

    #[test]
    fn a_net_keeps_one_net_definition_point_with_every_chain() {
        // AUTO-043 acceptance: after UniteNetPoints every net has at most one.
        let (mut s, page) = setup();
        column(&mut s, page, true);
        let at = lines(&s, page);
        let a = net_point(&mut s, page, at[0], &[]);
        let b = net_point(
            &mut s,
            page,
            at[1],
            &[(net::NAME_KEY, Value::Text("N1".into()))],
        );
        run(&mut s);
        s.commit(
            "chains",
            vec![
                net::set_chains(a, &[vec![1, 2]]),
                net::set_chains(b, &[vec![2, 3]]),
            ],
        )
        .unwrap();
        run(&mut s);
        let made = |s: &Session| {
            connection::connections(&s.doc)
                .filter(|c| c.administration() == connection::Administration::NetBased)
                .count()
        };
        assert_eq!(made(&s), 2);
        let (c, n) = unite_net_points(&s.doc);
        assert_eq!(n, 1);
        s.commit("unite", c).unwrap();
        run(&mut s);
        let points: Vec<&Object> = s.doc.of_class(net::CLASS).collect();
        assert_eq!(points.len(), 1);
        assert_eq!(points[0].text(net::NAME_KEY), "N1");
        assert_eq!(net::chains(points[0]).len(), 2);
        assert_eq!(made(&s), 2, "every net-based connection of the net");
        assert_eq!(unite_net_points(&s.doc), (vec![], 0));
    }

    #[test]
    fn a_net_definition_point_that_only_gives_data_goes_into_the_connections() {
        // AUTO-043 RemoveSuperfluousNetPoints: no property is lost.
        let (mut s, page) = setup();
        column(&mut s, page, true);
        let at = lines(&s, page);
        net_point(
            &mut s,
            page,
            at[0],
            &[(cd::CROSS_SECTION_KEY, Value::Text("4".into()))],
        );
        run(&mut s);
        let options = s.connections.clone();
        let (c, n) = remove_superfluous_net_points(&s.doc, &options).unwrap();
        assert_eq!(n, 1);
        s.commit("remove", c).unwrap();
        run(&mut s);
        assert_eq!(s.doc.of_class(net::CLASS).count(), 0);
        let sizes: Vec<&str> = connection::connections(&s.doc)
            .map(|k| k.0.text(cd::CROSS_SECTION_KEY))
            .collect();
        assert_eq!(sizes, ["4", "4"]);
        // One with a name or chains stays.
        net_point(
            &mut s,
            page,
            at[0],
            &[(net::NAME_KEY, Value::Text("N1".into()))],
        );
        run(&mut s);
        let left = remove_superfluous_net_points(&s.doc, &options).unwrap();
        assert_eq!(left, (vec![], 0));
    }
}
