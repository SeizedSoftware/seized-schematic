//! Unplaced connections and the connection operations of the connections navigator (T4.5,
//! ADR-0044; spec CON-024…026, CON-029, CON-033…035, CON-040).
//!
//! An unplaced connection is a connection object of type of administration *unplaced*: it
//! names its ends like a placed one, either may be empty, and it holds its data itself,
//! since no definition point carries them. The connection update never touches it (ADR-0037
//! updates placed connections only). Its ends stay when their functions are deleted, so the
//! navigator shows empty cells until they are entered again (CON-033).
//!
//! Data set on a *placed* connection go to its definition point (CON-026): the graphically
//! first one, else a new one placed on its course (CON-044), and only as far as that point's
//! valid-data mode lets them through (CON-027). The update then brings them back onto the
//! connection.

use std::collections::BTreeMap;

use crate::command::Change;
use crate::connection::{
    self, ADMINISTRATION_KEY, Administration, CLASS, ConnectionRef, ConnectionRepresentation,
    DEFINITION_KEY, End, Options, REPRESENTATION_KEY, SOURCE_FUNCTION_KEY, SOURCE_POINT_KEY,
    TARGET_FUNCTION_KEY, TARGET_POINT_KEY,
};
use crate::connection_data::{self as cd, ValidData};
use crate::definition_point as dp;
use crate::format::Choice;
use crate::object::{Document, Object, ObjectId};
use crate::value::Value;
use seized_geom::Point;

/// The project root, the parent of connections.
fn root_of(doc: &Document) -> Option<ObjectId> {
    doc.of_class(crate::props::class::PROJECT)
        .next()
        .map(|o| o.id)
}

fn end_props(source: Option<End>, target: Option<End>) -> [(&'static str, Option<Value>); 4] {
    let id = |e: Option<End>| e.map(|e| Value::Text(e.function.to_string()));
    let point = |e: Option<End>| e.map(|e| Value::Int(e.point as i64));
    [
        (SOURCE_FUNCTION_KEY, id(source)),
        (SOURCE_POINT_KEY, point(source)),
        (TARGET_FUNCTION_KEY, id(target)),
        (TARGET_POINT_KEY, point(target)),
    ]
}

/// The ends of an unplaced connection as entered: with both, decided by the rules of
/// CON-024 (point logic, then device tags); with one, as given.
fn oriented(
    doc: &Document,
    a: Option<End>,
    b: Option<End>,
    options: &Options,
) -> (Option<End>, Option<End>) {
    match (a, b) {
        (Some(a), Some(b)) => {
            let (s, t) = connection::orient(doc, a, b, options);
            (Some(s), Some(t))
        }
        other => other,
    }
}

/// A new unplaced connection (CON-033: New in the connections navigator) between function
/// points `a` and `b`, either of which may be missing; its data are the project defaults
/// (CON-042) with `definition`, or the definition of its connection point type.
pub fn new_object(
    doc: &Document,
    a: Option<End>,
    b: Option<End>,
    definition: Option<&str>,
    options: &Options,
) -> Result<Object, String> {
    for e in [a, b].into_iter().flatten() {
        let o = doc
            .get(e.function)
            .filter(|o| o.class == crate::function::CLASS)
            .ok_or("Source and target must be existing functions")?;
        let points = crate::function::Function(o).point_count();
        if e.point == 0 || e.point > points.max(1) {
            return Err(format!("The function has no connection point {}", e.point));
        }
    }
    let (source, target) = oriented(doc, a, b, options);
    let mut o = Object::new(CLASS);
    o.parent = root_of(doc);
    for (k, v) in end_props(source, target) {
        if let Some(v) = v {
            o.props.insert_raw(k, 0, v);
        }
    }
    let kind = source
        .or(target)
        .and_then(|e| {
            let f = doc.get(e.function)?;
            Some(crate::function::Function(f).logic().get(e.point - 1)?.kind)
        })
        .unwrap_or_default();
    o.props
        .insert_raw(connection::KIND_KEY, 0, Value::Int(kind.code()));
    o.props.insert_raw(
        DEFINITION_KEY,
        0,
        Value::Text(definition.map_or_else(|| connection::definition_for(kind), str::to_string)),
    );
    o.props.insert_raw(
        ADMINISTRATION_KEY,
        0,
        Value::Int(Administration::Unplaced.code()),
    );
    o.props.insert_raw(
        REPRESENTATION_KEY,
        0,
        Value::Int(ConnectionRepresentation::MultiLine.code()),
    );
    for (k, v) in cd::resolve(&options.defaults, &[]) {
        o.props.insert_raw(k, 0, v);
    }
    for (k, v) in cd::derived(
        &cd::resolve(&options.defaults, &[]),
        &options.colors,
        &options.source,
        options.length_unit,
    ) {
        o.props.insert_raw(k, 0, v);
    }
    Ok(o)
}

/// PRE-060: the unplaced functions at the other ends of placed function `f`'s connections,
/// in the order of its connection points.
pub fn unplaced_neighbours(doc: &Document, f: ObjectId) -> Vec<ObjectId> {
    let mut ends: Vec<(usize, ObjectId)> = connection::connections(doc)
        .filter_map(|k| {
            let (s, t) = (k.source()?, k.target()?);
            if s.function == f {
                Some((s.point, t.function))
            } else if t.function == f {
                Some((t.point, s.function))
            } else {
                None
            }
        })
        .filter(|(_, other)| {
            doc.get(*other)
                .is_some_and(|o| !crate::function::Function(o).is_placed(doc))
        })
        .collect();
    ends.sort();
    let mut out: Vec<ObjectId> = Vec::new();
    for (_, id) in ends {
        if !out.contains(&id) {
            out.push(id);
        }
    }
    out
}

/// Whether `o` is an unplaced connection.
pub fn is_unplaced(o: &Object) -> bool {
    ConnectionRef::of(o).is_some_and(|c| c.administration() == Administration::Unplaced)
}

/// The changes giving unplaced connection `id` the ends `a` and `b` (CON-033: repairing
/// one whose function was deleted; CON-024: changing the direction of a partial
/// connection). Both given: oriented by the rules; one: as given.
pub fn set_ends(
    doc: &Document,
    id: ObjectId,
    a: Option<End>,
    b: Option<End>,
    options: &Options,
) -> Result<Vec<Change>, String> {
    let o = doc.get(id).filter(|o| is_unplaced(o)).ok_or(
        "Source and target of a placed connection come from the page; only unplaced ones take them",
    )?;
    let probe = new_object(doc, a, b, None, options)?;
    let (s, t) = (
        ConnectionRef(&probe).source(),
        ConnectionRef(&probe).target(),
    );
    Ok(end_props(s, t)
        .into_iter()
        .filter(|(k, v)| o.get(k) != v.as_ref())
        .map(|(k, v)| Change::SetProp {
            id,
            key: k.into(),
            slot: 0,
            value: v,
        })
        .collect())
}

/// The changes deleting connections `ids` in the navigator (CON-036): unplaced ones only;
/// placed ones come and go with their lines.
pub fn delete(doc: &Document, ids: &[ObjectId]) -> Result<Vec<Change>, String> {
    let mut changes = Vec::new();
    for id in ids {
        let o = doc.get(*id).ok_or("The connection is gone")?;
        if !is_unplaced(o) {
            return Err(
                "Only unplaced connections are deleted; placed ones follow their lines".into(),
            );
        }
        changes.push(Change::Remove(*id));
    }
    Ok(changes)
}

/// The data a connection hands on: every key a definition point gives, as the connection
/// has it now.
fn data_of(o: &Object) -> Vec<(&'static str, Value)> {
    cd::definition_point_keys()
        .filter_map(|k| Some((k, o.get(k)?.clone())))
        .collect()
}

/// The changes setting `values` on connection `id` (CON-026, CON-029: navigator edits are
/// written back to definition points; CON-040): on an unplaced connection directly; on a
/// placed one onto its definition point, placed when it has none. A value `None` clears.
/// A definition point that takes only the designation refuses every other key (CON-027).
pub fn set_data(
    doc: &Document,
    id: ObjectId,
    values: &[(&str, Option<Value>)],
    options: &Options,
) -> Result<Vec<Change>, String> {
    let o = doc.get(id).ok_or("The connection is gone")?;
    let c = ConnectionRef::of(o).ok_or("Not a connection")?;
    if c.administration() == Administration::MultiLine {
        return crate::multi_line::set_data(doc, o, values);
    }
    if is_unplaced(o) {
        let representation_allowed = |v: &Option<Value>| {
            matches!(
                v.as_ref()
                    .and_then(Value::as_int)
                    .map(ConnectionRepresentation::from_code),
                None | Some(
                    ConnectionRepresentation::MultiLine | ConnectionRepresentation::SingleLine
                )
            )
        };
        if values
            .iter()
            .any(|(k, v)| *k == REPRESENTATION_KEY && !representation_allowed(v))
        {
            return Err("An unplaced connection is multi-line or single-line (CON-040)".into());
        }
        return Ok(set_props(o, values));
    }
    // ADR-0267: a net-based connection keeps its data at its net definition point, by its
    // net IDs, except what a definition point on its lines says already. Set on the
    // connection too, so that they show before the next update.
    if c.administration() == Administration::NetBased {
        let (on_points, own) = split_by_points(doc, o, values);
        let mut changes = Vec::new();
        for (point, key, value) in on_points {
            changes.push(Change::SetProp {
                id: point,
                key: key.into(),
                slot: 0,
                value,
            });
        }
        // What it differs in only: the rest it inherits from the net.
        let own: Vec<(&str, Option<Value>)> = own
            .into_iter()
            .filter(|(k, v)| o.get(k) != v.as_ref())
            .collect();
        if !own.is_empty() {
            changes.push(crate::net::set_connection_data(doc, c, &own)?);
        }
        changes.extend(set_props(o, values));
        return Ok(changes);
    }
    // Only what the connection's data differ in goes to the point: the rest it inherits.
    let differing: Vec<&(&str, Option<Value>)> = values
        .iter()
        .filter(|(k, v)| o.get(k) != v.as_ref())
        .collect();
    if differing.is_empty() {
        return Ok(Vec::new());
    }
    let (point, mut changes, new) = dp::for_connection(doc, c, options)?;
    let mode = doc.get(point).map_or(ValidData::All, cd::valid_data);
    if let Some((k, _)) = differing.iter().find(|(k, _)| !cd::passes(mode, k)) {
        return Err(format!(
            "The connection definition point takes only the connection designation, not {k}"
        ));
    }
    match new {
        Some(mut p) => {
            for (k, v) in differing {
                if let Some(v) = v {
                    p.props.insert_raw(k, 0, v.clone());
                }
            }
            changes.push(Change::Insert(p));
        }
        None => {
            let p = doc.get(point).ok_or("The definition point is gone")?;
            changes.extend(
                differing
                    .into_iter()
                    .filter(|(k, v)| p.get(k) != v.as_ref())
                    .map(|(k, v)| Change::SetProp {
                        id: point,
                        key: (*k).into(),
                        slot: 0,
                        value: v.clone(),
                    }),
            );
        }
    }
    Ok(changes)
}

/// The changes giving `o` those of `values` it differs in.
fn set_props(o: &Object, values: &[(&str, Option<Value>)]) -> Vec<Change> {
    values
        .iter()
        .filter(|(k, v)| o.get(k) != v.as_ref())
        .map(|(k, v)| Change::SetProp {
            id: o.id,
            key: (*k).into(),
            slot: 0,
            value: v.clone(),
        })
        .collect()
}

type PointValue<'a> = (ObjectId, &'a str, Option<Value>);

/// `values` of net-based connection `o` apart: those a definition point on its lines gives,
/// with that point, and the rest.
fn split_by_points<'a>(
    doc: &Document,
    o: &Object,
    values: &[(&'a str, Option<Value>)],
) -> (Vec<PointValue<'a>>, Vec<(&'a str, Option<Value>)>) {
    let points: Vec<&Object> = connection::stored_definition_points(o)
        .into_iter()
        .filter_map(|p| doc.get(p))
        .collect();
    let (mut on_points, mut own) = (Vec::new(), Vec::new());
    for (k, v) in values {
        let giving = points.iter().find(|p| {
            p.get(k).is_some_and(|x| !cd::is_empty(x)) && cd::passes(cd::valid_data(p), k)
        });
        match giving {
            Some(p) => on_points.push((p.id, *k, v.clone())),
            None => own.push((*k, v.clone())),
        }
    }
    (on_points, own)
}

/// Exchange source and target of connections `ids` (CON-025, also from the navigator):
/// placed ones through their definition points ([`dp::exchange`]); net-based ones at their
/// net definition point; unplaced ones directly, their ends and end-dependent pairs swapped
/// and the flag turned round.
pub fn exchange(
    doc: &Document,
    ids: &[ObjectId],
    options: &Options,
) -> Result<Vec<Change>, String> {
    let (unplaced, placed): (Vec<ObjectId>, Vec<ObjectId>) = ids
        .iter()
        .copied()
        .partition(|id| doc.get(*id).is_some_and(is_unplaced));
    let (net, placed): (Vec<ObjectId>, Vec<ObjectId>) = placed.into_iter().partition(|id| {
        doc.get(*id)
            .is_some_and(|o| ConnectionRef(o).administration() == Administration::NetBased)
    });
    let mut changes = dp::exchange(doc, &placed, options)?;
    // Several connections of one definition point: each sees the ones before.
    let mut scratch = doc.clone();
    for id in net {
        let c = scratch
            .get(id)
            .map(ConnectionRef)
            .ok_or("The connection is gone")?;
        let mut set: Vec<(&str, Option<Value>)> =
            vec![(connection::EXCHANGE_KEY, Some(Value::Bool(!c.exchanged())))];
        for (s, t) in cd::END_PAIRS {
            set.push((s, c.0.get(t).cloned()));
            set.push((t, c.0.get(s).cloned()));
        }
        let mut turned = set_data(&scratch, id, &set, options)?;
        turned.extend(set_props(c.0, &end_props(c.target(), c.source())));
        crate::compress::apply_all(&mut scratch, &turned);
        changes.extend(turned);
    }
    for id in unplaced {
        let o = doc.get(id).ok_or("The connection is gone")?;
        let c = ConnectionRef(o);
        let mut set: Vec<(&str, Option<Value>)> = end_props(c.target(), c.source()).into();
        set.push((connection::EXCHANGE_KEY, Some(Value::Bool(!c.exchanged()))));
        for (s, t) in cd::END_PAIRS {
            set.push((s, o.get(t).cloned()));
            set.push((t, o.get(s).cloned()));
        }
        changes.extend(
            set.into_iter()
                .filter(|(k, v)| o.get(k) != v.as_ref())
                .map(|(k, v)| Change::SetProp {
                    id,
                    key: k.into(),
                    slot: 0,
                    value: v,
                }),
        );
    }
    // What 3D routing keeps for each end turns round with it.
    changes.extend(crate::route3d::exchange(doc, ids));
    Ok(changes)
}

/// The one placed connection under definition point `point`; an error when it lies on
/// none or several (CON-034, CON-035: only for definition points tied to one connection).
fn single_connection(
    doc: &Document,
    point: &Object,
    options: &Options,
) -> Result<ObjectId, String> {
    match dp::connections_of(doc, point, options).as_slice() {
        [one] => Ok(*one),
        [] => Err(
            "The connection definition point lies on no connection; update connections first"
                .into(),
        ),
        _ => Err("The connection definition point belongs to several connections".into()),
    }
}

/// Delete placement of definition points `points` (CON-035): each becomes an unplaced
/// connection between the same ends with the data its connection has, and is removed; the
/// placed connection stays, without its data, as long as its line does. Only for points
/// tied to one connection.
pub fn delete_placements(
    doc: &Document,
    points: &[ObjectId],
    options: &Options,
) -> Result<Vec<Change>, String> {
    let mut changes = Vec::new();
    for id in points {
        let p = doc
            .get(*id)
            .filter(|o| o.class == dp::CLASS)
            .ok_or("Not a connection definition point")?;
        let c = doc
            .get(single_connection(doc, p, options)?)
            .ok_or("The connection is gone")?;
        let r = ConnectionRef(c);
        let mut o = Object::new(CLASS);
        o.parent = root_of(doc);
        for (k, v) in end_props(r.source(), r.target()) {
            if let Some(v) = v {
                o.props.insert_raw(k, 0, v);
            }
        }
        for k in [
            connection::KIND_KEY,
            cd::COLOR_NAME_KEY,
            cd::LENGTH_FULL_KEY,
        ] {
            if let Some(v) = c.get(k) {
                o.props.insert_raw(k, 0, v.clone());
            }
        }
        for (k, v) in data_of(c) {
            o.props.insert_raw(k, 0, v);
        }
        // CON-040: unplaced connections are multi-line or single-line.
        let rep = match r.representation() {
            ConnectionRepresentation::SingleLine => ConnectionRepresentation::SingleLine,
            _ => ConnectionRepresentation::MultiLine,
        };
        o.props
            .insert_raw(REPRESENTATION_KEY, 0, Value::Int(rep.code()));
        o.props.insert_raw(
            ADMINISTRATION_KEY,
            0,
            Value::Int(Administration::Unplaced.code()),
        );
        changes.push(Change::Insert(o));
        changes.push(Change::Remove(*id));
    }
    Ok(changes)
}

/// Place connection `id` on the autoconnect line of `page` nearest `at` within `capture`
/// mm (CON-035): a definition point there takes its data; an unplaced connection is then
/// deleted. Returns the definition point with the changes; none when no line is that close.
pub fn place(
    doc: &Document,
    id: ObjectId,
    page: ObjectId,
    at: Point,
    capture: f64,
) -> Result<Option<(ObjectId, Vec<Change>)>, String> {
    let o = doc
        .get(id)
        .filter(|o| o.class == CLASS)
        .ok_or("Not a connection")?;
    let data = data_of(o);
    let Some((point, mut changes)) = dp::place(doc, page, at, capture, None, &data)? else {
        return Ok(None);
    };
    if is_unplaced(o) {
        changes.push(Change::Remove(id));
    }
    Ok(Some((point, changes)))
}

/// How well connection `c` fits definition point `point`'s connection with ends `ends`
/// (CON-034): both ends matching first, then one, then unplaced ones without ends, then the
/// rest; `None` for an unplaced connection whose one end does not match.
fn fit(c: ConnectionRef<'_>, ends: (End, End)) -> Option<u8> {
    let matches = |e: Option<End>| e.is_some_and(|e| e == ends.0 || e == ends.1);
    let (s, t) = (c.source(), c.target());
    let hits = usize::from(matches(s)) + usize::from(matches(t));
    let unplaced = c.administration() == Administration::Unplaced;
    match (hits, s.is_none() && t.is_none()) {
        (2, _) => Some(0),
        (1, _) => Some(1),
        (_, true) if unplaced => Some(2),
        // An unplaced connection with an end that does not match cannot be used.
        _ if unplaced && (s.is_some() || t.is_some()) => None,
        _ => Some(3),
    }
}

/// The connections definition point `point` can take its data from (CON-034), best first:
/// both ends matching its connection's, then one, then unplaced ones without ends, then
/// other placed ones. Its own connection is left out. A point of a cable (association
/// Cable, CAB-015) is offered only connections in cables, whose cable DT it takes along.
pub fn candidates(
    doc: &Document,
    point: &Object,
    options: &Options,
) -> Result<Vec<ObjectId>, String> {
    let own = single_connection(doc, point, options)?;
    let ends = doc
        .get(own)
        .and_then(|o| ConnectionRef(o).key())
        .ok_or("The connection has no ends")?;
    let cable_only = crate::cable::is_cable_point(point);
    let in_cable =
        |c: &ConnectionRef<'_>| !c.0.text(crate::identifier::Block::Device.key()).is_empty();
    let mut ranked: Vec<(u8, ObjectId)> = connection::connections(doc)
        .filter(|c| c.0.id != own && (!cable_only || in_cable(c)))
        .filter_map(|c| Some((fit(c, ends)?, c.0.id)))
        .collect();
    ranked.sort();
    Ok(ranked.into_iter().map(|(_, id)| id).collect())
}

/// Use existing connection `from` at definition point `point` (CON-034): the point takes
/// its data; an unplaced one is deleted, a placed one stays as a duplicate to edit later.
/// Only for points tied to one connection.
pub fn use_existing(
    doc: &Document,
    point: ObjectId,
    from: ObjectId,
    options: &Options,
) -> Result<Vec<Change>, String> {
    let p = doc
        .get(point)
        .filter(|o| o.class == dp::CLASS)
        .ok_or("Not a connection definition point")?;
    single_connection(doc, p, options)?;
    let source = doc
        .get(from)
        .filter(|o| o.class == CLASS)
        .ok_or("Not a connection")?;
    let wanted: BTreeMap<&str, Value> = data_of(source).into_iter().collect();
    let mut changes: Vec<Change> = cd::definition_point_keys()
        .filter(|k| p.get(k) != wanted.get(k))
        .map(|k| Change::SetProp {
            id: point,
            key: k.into(),
            slot: 0,
            value: wanted.get(k).cloned(),
        })
        .collect();
    if is_unplaced(source) {
        changes.push(Change::Remove(from));
    }
    Ok(changes)
}

/// Orients the unplaced connections among `ids` again (CON-036: the unplaced connections of
/// the selected devices in a manual update, all of them with Shift): those with both ends
/// take source and target by the rules of CON-024, as the project settings say now.
pub fn update(doc: &Document, ids: &[ObjectId], options: &Options) -> Vec<Change> {
    let mut changes = Vec::new();
    for id in ids {
        let Some(o) = doc.get(*id).filter(|o| is_unplaced(o)) else {
            continue;
        };
        let c = ConnectionRef(o);
        let (Some(a), Some(b)) = (c.source(), c.target()) else {
            continue;
        };
        if doc.get(a.function).is_none() || doc.get(b.function).is_none() {
            continue;
        }
        let (s, t) = connection::orient(doc, a, b, options);
        // The exchange flag swaps the result, as for placed ones (CON-024 step 4).
        let (s, t) = if c.exchanged() { (t, s) } else { (s, t) };
        if (s, t) != (a, b) {
            changes.extend(
                end_props(Some(s), Some(t))
                    .into_iter()
                    .map(|(k, v)| Change::SetProp {
                        id: *id,
                        key: k.into(),
                        slot: 0,
                        value: v,
                    }),
            );
        }
    }
    changes
}

/// The unplaced connections with an end at one of `functions` (CON-036).
pub fn of_functions(doc: &Document, functions: &[ObjectId]) -> Vec<ObjectId> {
    connection::connections(doc)
        .filter(|c| c.administration() == Administration::Unplaced)
        .filter(|c| {
            [c.source(), c.target()]
                .into_iter()
                .flatten()
                .any(|e| functions.contains(&e.function))
        })
        .map(|c| c.0.id)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Session;
    use crate::connection_data::{CROSS_SECTION_KEY, DESIGNATION_KEY};
    use crate::props::PropertyRegistry;
    use crate::symbol::VariantName;
    use crate::symbol_starter;
    use seized_geom::pt;

    /// One schematic page with two coils joined by a vertical line; the coils' ids.
    fn setup() -> (Session, ObjectId, [ObjectId; 2]) {
        let root = Object::new(crate::props::class::PROJECT);
        let root_id = root.id;
        let mut page = Object::new(crate::props::class::PAGE);
        page.parent = Some(root_id);
        let page_id = page.id;
        let mut doc = Document::new();
        doc.insert(root.clone());
        let mut changes = vec![Change::Insert(root)];
        let (_, c) =
            crate::project_symbols::add(&doc, root_id, &symbol_starter::library()).unwrap();
        changes.extend(c);
        changes.push(Change::Insert(page));
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        s.commit_system("setup", changes).unwrap();
        let mut coils = [ObjectId::new(); 2];
        for (k, y) in [100.0, 60.0].into_iter().enumerate() {
            let sym = crate::component::symbol(&s.doc, symbol_starter::NAME, 1).unwrap();
            let (id, c) = crate::component::place(
                &s.doc,
                page_id,
                symbol_starter::NAME,
                &sym,
                VariantName::A,
                pt(20.0, y),
                &Default::default(),
            )
            .unwrap();
            s.commit("place", c).unwrap();
            coils[k] = id;
        }
        (s, page_id, coils)
    }

    fn mid(s: &Session, page: ObjectId) -> Point {
        let (a, b) = connection::page_lines(&s.doc, page)[0];
        Point::new(a.x, (a.y + b.y) / 2.0)
    }

    fn of(s: &Session, admin: Administration) -> Vec<Object> {
        connection::connections(&s.doc)
            .filter(|c| c.administration() == admin)
            .map(|c| c.0.clone())
            .collect()
    }

    fn end(function: ObjectId, point: usize) -> End {
        End { function, point }
    }

    #[test]
    fn an_unplaced_connection_keeps_its_ends_when_their_functions_go() {
        // CON-033: created in the navigator between existing functions, oriented by the
        // device tags (CON-024); a deleted function leaves an empty end; repaired by
        // entering the end again.
        let (mut s, _, [k1, k2]) = setup();
        let options = s.connections.clone();
        let o = new_object(&s.doc, Some(end(k2, 1)), Some(end(k1, 2)), None, &options).unwrap();
        let id = o.id;
        assert!(new_object(&s.doc, Some(end(ObjectId::new(), 1)), None, None, &options).is_err());
        s.commit_system("new", vec![Change::Insert(o)]).unwrap();
        let c = ConnectionRef(s.doc.get(id).unwrap());
        assert_eq!(c.source(), Some(end(k1, 2)), "K1 is the smaller DT");
        assert_eq!(c.administration(), Administration::Unplaced);
        s.commit("delete K2", vec![Change::Remove(k2)]).unwrap();
        let c = ConnectionRef(s.doc.get(id).unwrap());
        assert_eq!(c.target().map(|e| e.function), Some(k2));
        assert!(s.doc.get(k2).is_none(), "an empty end");
        let changes = set_ends(&s.doc, id, Some(end(k1, 2)), None, &options).unwrap();
        s.commit_system("repair", changes).unwrap();
        assert_eq!(ConnectionRef(s.doc.get(id).unwrap()).target(), None);
        // Only unplaced ones are deleted in the navigator.
        let placed = of(&s, Administration::Placed);
        assert!(placed.is_empty());
        let changes = delete(&s.doc, &[id]).unwrap();
        s.commit("delete", changes).unwrap();
        assert!(s.doc.get(id).is_none());
    }

    #[test]
    fn delete_placement_of_a_definition_point_leaves_an_unplaced_connection() {
        // CON-035 acceptance; placing it again moves its data back onto a point.
        let (mut s, page, _) = setup();
        let options = s.connections.clone();
        let at = mid(&s, page);
        let (point, changes) = dp::place(
            &s.doc,
            page,
            at,
            1.0,
            None,
            &[(DESIGNATION_KEY, Value::Text("W1".into()))],
        )
        .unwrap()
        .unwrap();
        s.commit("cdp", changes).unwrap();
        let changes = delete_placements(&s.doc, &[point], &options).unwrap();
        s.commit_system("unplace", changes).unwrap();
        let unplaced = of(&s, Administration::Unplaced);
        assert_eq!(unplaced.len(), 1);
        assert_eq!(unplaced[0].text(DESIGNATION_KEY), "W1");
        let placed = of(&s, Administration::Placed);
        assert_eq!(placed.len(), 1, "the line's connection stays");
        assert_eq!(placed[0].text(DESIGNATION_KEY), "");
        assert!(s.doc.get(point).is_none());
        // Place: the data move to a definition point; the unplaced one goes.
        let (_, changes) = place(&s.doc, unplaced[0].id, page, at, 1.0)
            .unwrap()
            .unwrap();
        s.commit("place", changes).unwrap();
        assert!(of(&s, Administration::Unplaced).is_empty());
        assert_eq!(
            of(&s, Administration::Placed)[0].text(DESIGNATION_KEY),
            "W1"
        );
    }

    #[test]
    fn a_definition_point_uses_an_existing_connection() {
        // CON-034 acceptance: the unplaced connection disappears after adoption; one with
        // both ends matching ranks first.
        let (mut s, page, [k1, k2]) = setup();
        let options = s.connections.clone();
        let (point, changes) = dp::place(&s.doc, page, mid(&s, page), 1.0, None, &[])
            .unwrap()
            .unwrap();
        s.commit("cdp", changes).unwrap();
        let placed = ConnectionRef(&of(&s, Administration::Placed)[0])
            .key()
            .unwrap();
        let mut matching =
            new_object(&s.doc, Some(placed.0), Some(placed.1), None, &options).unwrap();
        matching
            .props
            .insert_raw(DESIGNATION_KEY, 0, Value::Text("W7".into()));
        let loose = new_object(&s.doc, None, None, None, &options).unwrap();
        let other = new_object(&s.doc, Some(end(k1, 1)), Some(end(k2, 2)), None, &options).unwrap();
        let ids = (matching.id, loose.id);
        s.commit_system(
            "new",
            vec![
                Change::Insert(matching),
                Change::Insert(loose),
                Change::Insert(other),
            ],
        )
        .unwrap();
        let ranked = candidates(&s.doc, s.doc.get(point).unwrap(), &options).unwrap();
        assert_eq!(
            ranked,
            vec![ids.0, ids.1],
            "a mismatching unplaced one is not offered"
        );
        let changes = use_existing(&s.doc, point, ids.0, &options).unwrap();
        s.commit("use", changes).unwrap();
        assert!(s.doc.get(ids.0).is_none());
        assert_eq!(
            of(&s, Administration::Placed)[0].text(DESIGNATION_KEY),
            "W7"
        );
    }

    #[test]
    fn a_cable_point_is_offered_only_cable_connections() {
        // CAB-015: with association Cable, a point of a cable chooses among the cables'
        // connections and takes the cable DT along.
        let (mut s, page, _) = setup();
        let options = s.connections.clone();
        let device = crate::identifier::Block::Device.key();
        let (point, changes) = dp::place(
            &s.doc,
            page,
            mid(&s, page),
            1.0,
            None,
            &[(device, Value::Text("W3".into()))],
        )
        .unwrap()
        .unwrap();
        s.commit("cdp", changes).unwrap();
        let mut wire = new_object(&s.doc, None, None, None, &options).unwrap();
        wire.props.insert_raw(device, 0, Value::Text("W1".into()));
        wire.props
            .insert_raw(DESIGNATION_KEY, 0, Value::Text("BN".into()));
        let loose = new_object(&s.doc, None, None, None, &options).unwrap();
        let ids = (wire.id, loose.id);
        s.commit_system("new", vec![Change::Insert(wire), Change::Insert(loose)])
            .unwrap();
        let p = s.doc.get(point).unwrap();
        assert!(crate::cable::is_cable_point(p));
        assert_eq!(candidates(&s.doc, p, &options).unwrap(), vec![ids.0]);
        let changes = use_existing(&s.doc, point, ids.0, &options).unwrap();
        s.commit("use", changes).unwrap();
        let p = s.doc.get(point).unwrap();
        assert_eq!((p.text(device), p.text(DESIGNATION_KEY)), ("W1", "BN"));
        // An individual connection's point sees them all.
        s.commit(
            "individual",
            vec![Change::SetProp {
                id: point,
                key: crate::cable::ASSOCIATION_KEY.into(),
                slot: 0,
                value: Some(Value::Int(crate::cable::ASSOCIATION_INDIVIDUAL)),
            }],
        )
        .unwrap();
        let p = s.doc.get(point).unwrap();
        assert!(candidates(&s.doc, p, &options).unwrap().contains(&ids.1));
    }

    #[test]
    fn data_set_on_a_placed_connection_go_to_its_definition_point() {
        // CON-044 acceptance: editing a placed connection's property places the default
        // definition point; CON-027 acceptance: one that takes only the designation refuses
        // a cross-section.
        let (mut s, page, _) = setup();
        let options = s.connections.clone();
        let c = of(&s, Administration::Placed)[0].id;
        let changes = set_data(
            &s.doc,
            c,
            &[(CROSS_SECTION_KEY, Some(Value::Text("2.5".into())))],
            &options,
        )
        .unwrap();
        s.commit("edit", changes).unwrap();
        let points: Vec<ObjectId> = dp::on_page(&s.doc, page).map(|o| o.id).collect();
        assert_eq!(points.len(), 1);
        assert_eq!(s.doc.get(c).unwrap().text(CROSS_SECTION_KEY), "2.5");
        s.commit(
            "mode",
            vec![Change::set(
                points[0],
                cd::VALID_DATA_KEY,
                Value::Int(ValidData::OnlyDesignation.code()),
            )],
        )
        .unwrap();
        assert!(
            set_data(
                &s.doc,
                c,
                &[(CROSS_SECTION_KEY, Some(Value::Text("4".into())))],
                &options
            )
            .is_err()
        );
        assert!(
            set_data(
                &s.doc,
                c,
                &[(DESIGNATION_KEY, Some(Value::Text("X".into())))],
                &options
            )
            .is_ok()
        );
    }

    #[test]
    fn unplaced_connections_are_exchanged_and_oriented_directly() {
        let (mut s, _, [k1, k2]) = setup();
        let options = s.connections.clone();
        let mut o = new_object(&s.doc, Some(end(k1, 2)), Some(end(k2, 1)), None, &options).unwrap();
        o.props
            .insert_raw("stripping_length_source", 0, Value::Dec(8.0));
        let id = o.id;
        s.commit_system("new", vec![Change::Insert(o)]).unwrap();
        let changes = exchange(&s.doc, &[id], &options).unwrap();
        s.commit_system("exchange", changes).unwrap();
        let c = ConnectionRef(s.doc.get(id).unwrap());
        assert_eq!(c.source(), Some(end(k2, 1)));
        assert!(c.exchanged());
        assert_eq!(c.0.get("stripping_length_target"), Some(&Value::Dec(8.0)));
        // An update keeps the exchanged orientation; without the flag it orients again.
        assert!(update(&s.doc, &[id], &options).is_empty());
        s.commit_system(
            "flag",
            vec![Change::set(
                id,
                connection::EXCHANGE_KEY,
                Value::Bool(false),
            )],
        )
        .unwrap();
        let changes = update(&s.doc, &[id], &options);
        s.commit_system("update", changes).unwrap();
        assert_eq!(
            ConnectionRef(s.doc.get(id).unwrap()).source(),
            Some(end(k1, 2))
        );
        assert_eq!(of_functions(&s.doc, &[k2]), vec![id]);
        // Unplaced connections are multi-line or single-line (CON-040).
        let graphic = ConnectionRepresentation::Graphic.code();
        assert!(
            set_data(
                &s.doc,
                id,
                &[(REPRESENTATION_KEY, Some(Value::Int(graphic)))],
                &options
            )
            .is_err()
        );
    }
}
