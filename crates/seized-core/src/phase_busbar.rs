//! Phase busbars (T8.19, ADR-0135; spec RTE-008, RTE-009, RTE-010): connections replaced by
//! a mechanical conductor, converted in the Generate dialog or drawn over in the schematic,
//! left out of routing and wire fabrication, and given a DT and part to be placed in 3D.

use crate::command::Change;
use crate::connection::{self, ConnectionRepresentation, Options};
use crate::connection_data as cd;
use crate::device_tag::Completion;
use crate::function::Function;
use crate::identifier::{Block, DEVICE_BLOCKS};
use crate::object::{Document, Object, ObjectId};
use crate::value::Value;
use seized_geom::view3d::{Vec3, v3};

/// The connection definition of a phase busbar connection.
pub fn connection_definition() -> String {
    connection_definition_named("phase_busbar_connection")
}

fn connection_definition_named(name: &str) -> String {
    format!("general/general_special_functions/connection/connection_definition/{name}")
}

/// The definition of a phase busbar itself: the net-connecting *Phase busbar* of the group
/// "Phase busbar definition".
pub fn busbar_definition() -> Option<String> {
    crate::function_definitions::library()
        .definitions
        .iter()
        .find(|d| d.path[3] == "Phase busbar definition" && !d.deprecated)
        .map(|d| d.key.clone())
}

/// Whether connection `k` is a phase busbar connection.
pub fn is_connection(k: &Object) -> bool {
    k.text(connection::DEFINITION_KEY) == connection_definition()
}

/// Whether function `o` is a phase busbar.
pub fn is_busbar(o: &Object) -> bool {
    o.class == crate::function::CLASS
        && busbar_definition().is_some_and(|d| Function(o).definition_key() == d)
}

/// One row of the Generate dialog (RTE-009).
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub connection: ObjectId,
    /// The connection's DT: the busbar's once assigned.
    pub dt: String,
    pub definition: String,
    pub source: String,
    pub target: String,
}

/// The connections the Generate dialog lists for the 3D items `items` (RTE-008): those not
/// single-line whose two ends are placed in them, routable or already phase busbar
/// connections.
pub fn candidates(doc: &Document, items: &[ObjectId], c: &Completion) -> Vec<Row> {
    let in_items = |f: ObjectId| {
        crate::route3d::placement_of(doc, f, c).is_some_and(|(item, _)| items.contains(&item.id))
    };
    let shown = |e: Option<connection::End>| {
        e.and_then(|e| {
            let f = doc.get(e.function)?;
            Some(format!(
                "{}:{}",
                crate::device_tag::shown(doc, f, c),
                crate::routing::designation(f, e.point)
            ))
        })
        .unwrap_or_default()
    };
    let mut out: Vec<Row> = connection::connections(doc)
        .filter(|k| k.representation() != ConnectionRepresentation::SingleLine)
        .filter(|k| crate::route3d::routable(k) || is_connection(k.0))
        .filter(|k| {
            matches!((k.source(), k.target()), (Some(s), Some(t)) if in_items(s.function) && in_items(t.function))
        })
        .map(|k| Row {
            connection: k.0.id,
            dt: crate::device_tag::full(
                &crate::device_tag::blocks_of(k.0),
                &c.syntax,
            ),
            definition: crate::function_definitions::library()
                .get(k.0.text(connection::DEFINITION_KEY))
                .map(|d| d.path[4].clone())
                .unwrap_or_default(),
            source: shown(k.source()),
            target: shown(k.target()),
        })
        .collect();
    out.sort_by(|a, b| (&a.source, &a.target).cmp(&(&b.source, &b.target)));
    out
}

/// The data a conversion or revert clears (RTE-009: "deletes all other properties"): the
/// inherited data and the DT.
fn cleared() -> impl Iterator<Item = &'static str> {
    cd::INHERITED
        .into_iter()
        .chain(DEVICE_BLOCKS.iter().map(|b| b.key()))
}

fn set_definition(
    doc: &Document,
    ids: &[ObjectId],
    definition: &str,
    options: &Options,
) -> Result<Vec<Change>, String> {
    let mut out = Vec::new();
    for id in ids {
        let o = doc.get(*id).ok_or("The connection is gone")?;
        let mut values: Vec<(&str, Option<Value>)> = vec![(
            connection::DEFINITION_KEY,
            Some(Value::Text(definition.into())),
        )];
        values.extend(
            cleared()
                .filter(|k| o.get(k).is_some_and(|v| !cd::is_empty(v)))
                .map(|k| (k, None)),
        );
        out.extend(crate::unplaced::set_data(doc, *id, &values, options)?);
    }
    // RTE-009: a 3D routing connection goes with the conversion and the revert alike; the
    // reverted wire is routed again by the next Route.
    out.extend(crate::route3d::delete_routes(doc, ids));
    Ok(out)
}

/// Generate phase busbar connection (RTE-009): connections `ids` become phase busbar
/// connections, every other datum cleared and their 3D routes deleted.
pub fn convert(doc: &Document, ids: &[ObjectId], options: &Options) -> Result<Vec<Change>, String> {
    set_definition(doc, ids, &connection_definition(), options)
}

/// Delete phase busbar connection (RTE-009): connections `ids` are conductor/wire again,
/// with every other datum cleared.
pub fn revert(doc: &Document, ids: &[ObjectId], options: &Options) -> Result<Vec<Change>, String> {
    let ids: Vec<ObjectId> = ids
        .iter()
        .copied()
        .filter(|id| doc.get(*id).is_some_and(is_connection))
        .collect();
    set_definition(
        doc,
        &ids,
        &connection_definition_named("conductor_wire"),
        options,
    )
}

/// Assign phase busbar (RTE-009): the busbar with DT `tag` (created, on no page, when there
/// is none) gets part `part` (number and variant) when given, and connections `ids` take its
/// DT. The busbar is then a device of the 3D mounting layout navigator.
pub fn assign(
    doc: &Document,
    ids: &[ObjectId],
    tag: &[(Block, String)],
    part: Option<(&str, &str)>,
    options: &Options,
    c: &Completion,
) -> Result<Vec<Change>, String> {
    if !tag
        .iter()
        .any(|(b, v)| *b == Block::Device && !v.trim().is_empty())
    {
        return Err("Enter the DT of the phase busbar".into());
    }
    if let Some(id) = ids
        .iter()
        .find(|id| !doc.get(**id).is_some_and(is_connection))
    {
        return Err(format!("{id} is not a phase busbar connection"));
    }
    let key = busbar_definition().ok_or("No phase busbar definition")?;
    let wanted = crate::device_tag::full(tag, &c.syntax);
    let existing = doc
        .of_class(crate::function::CLASS)
        .filter(|o| is_busbar(o))
        .find(|o| crate::device_tag::full(&crate::device_tag::blocks_of(o), &c.syntax) == wanted)
        .map(|o| o.id);
    let mut out = Vec::new();
    let busbar = match existing {
        Some(id) => id,
        None => {
            let root = doc
                .of_class(crate::props::class::PROJECT)
                .next()
                .ok_or("No project")?
                .id;
            let (id, ch) = crate::function::create(doc, root, &key, tag, c)?;
            out.extend(ch);
            id
        }
    };
    if let Some((number, variant)) = part
        && crate::part_reference::references(doc, busbar).is_empty()
    {
        out.extend(crate::part_reference::new_references(
            busbar,
            &[crate::part_reference::Row::new(number, variant)],
        )?);
    }
    for id in ids {
        let values: Vec<(&str, Option<Value>)> = DEVICE_BLOCKS
            .iter()
            .map(|b| {
                let v = tag
                    .iter()
                    .find(|(x, _)| x == b)
                    .map(|(_, v)| v.clone())
                    .filter(|v| !v.is_empty());
                (b.key(), v.map(Value::Text))
            })
            .collect();
        out.extend(crate::unplaced::set_data(doc, *id, &values, options)?);
    }
    Ok(out)
}

/// Where a phase busbar goes on a mounting surface to lie on its connection points.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Seat {
    /// Its middle, in the surface's coordinates.
    pub at: (f64, f64),
    /// Its height over the surface.
    pub z: f64,
    /// 90 degrees when the points lie one above the other.
    pub angle: f64,
    /// How far apart the outer points are.
    pub length: f64,
}

/// The 3D connection points `busbar` joins: the ends of the phase busbar connections with
/// its DT.
fn joined_points(doc: &Document, busbar: &Object, c: &Completion) -> Vec<Vec3> {
    let dt = |o: &Object| crate::device_tag::full(&crate::device_tag::blocks_of(o), &c.syntax);
    let own = dt(busbar);
    connection::connections(doc)
        .filter(|k| is_connection(k.0) && dt(k.0) == own)
        .flat_map(|k| [k.source(), k.target()])
        .flatten()
        .filter_map(|e| {
            let f = doc.get(e.function)?;
            let (item, _) = crate::route3d::placement_of(doc, e.function, c)?;
            let designation = crate::routing::designation(f, e.point);
            Some(crate::route3d::end_point(doc, item, &designation, c).position)
        })
        .collect()
}

/// How far apart the outer connection points of `busbar` are, mm.
pub fn reach(doc: &Document, busbar: &Object, c: &Completion) -> f64 {
    let points = joined_points(doc, busbar, c);
    let apart = |a: &Vec3| {
        points
            .iter()
            .map(|b| (*a - *b).length())
            .fold(0.0, f64::max)
    };
    points.iter().map(apart).fold(0.0, f64::max)
}

/// The seat of `busbar` on mounting surface `surface` (RTE-010); none while none of its
/// connection points is placed.
pub fn seat(doc: &Document, busbar: &Object, surface: &Object, c: &Completion) -> Option<Seat> {
    let to_surface = crate::logic3d::world(doc, surface).inverse();
    let points: Vec<Vec3> = joined_points(doc, busbar, c)
        .into_iter()
        .map(|p| to_surface.apply(p))
        .collect();
    let first = *points.first()?;
    let (lo, hi) = points.iter().fold((first, first), |(lo, hi), p| {
        (
            v3(lo.x.min(p.x), lo.y.min(p.y), lo.z.min(p.z)),
            v3(hi.x.max(p.x), hi.y.max(p.y), hi.z.max(p.z)),
        )
    });
    let size = hi - lo;
    Some(Seat {
        at: ((lo.x + hi.x) / 2.0, (lo.y + hi.y) / 2.0),
        // On the highest point: it lies on none of the devices' bodies.
        z: hi.z,
        angle: if size.y > size.x { 90.0 } else { 0.0 },
        length: size.x.max(size.y),
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::command::Session;
    use crate::connection::Administration;
    use crate::format::Choice;
    use crate::props::{PropertyRegistry, class};
    use crate::route3d::tests::P;
    use seized_geom::pt;

    /// Makes the fixture's wire `k` an unplaced conductor, as the navigator creates one.
    pub(crate) fn unplaced(p: &mut P, k: ObjectId) {
        p.s.commit_system(
            "unplaced",
            vec![
                Change::set(
                    k,
                    connection::ADMINISTRATION_KEY,
                    Value::Int(Administration::Unplaced.code()),
                ),
                Change::set(
                    k,
                    connection::DEFINITION_KEY,
                    Value::Text(connection_definition_named("conductor_wire")),
                ),
            ],
        )
        .unwrap();
    }

    /// A multi-line page with three pairs of stacked coils autoconnected: three placed
    /// connections.
    pub(crate) fn coils_page() -> (Session, ObjectId) {
        let root = Object::new(class::PROJECT);
        let root_id = root.id;
        let mut doc = Document::new();
        doc.insert(root.clone());
        let mut changes = vec![Change::Insert(root)];
        let (_, ch) =
            crate::project_symbols::add(&doc, root_id, &crate::symbol_starter::library()).unwrap();
        changes.extend(ch);
        let mut page = Object::new(class::PAGE);
        page.parent = Some(root_id);
        page.props.insert_raw(
            "page_type",
            0,
            Value::Text(crate::page::PageType::SchematicMultiLine.key().into()),
        );
        let page_id = page.id;
        changes.push(Change::Insert(page));
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        s.commit_system("setup", changes).unwrap();
        let sym = crate::component::symbol(&s.doc, crate::symbol_starter::NAME, 1).unwrap();
        for x in [20.0, 60.0, 100.0] {
            for y in [200.0, 160.0] {
                let (_, ch) = crate::component::place(
                    &s.doc,
                    page_id,
                    crate::symbol_starter::NAME,
                    &sym,
                    crate::symbol::VariantName::A,
                    pt(x, y),
                    &Default::default(),
                )
                .unwrap();
                s.commit("coil", ch).unwrap();
            }
        }
        (s, page_id)
    }

    #[test]
    fn a_converted_connection_is_neither_routed_nor_exported_until_reverted() {
        // RTE-008 AC; RTE-009 AC: convert, assign DT and part, the busbar is a device to
        // place in 3D; delete it and the connection is conductor/wire again.
        let mut p = P::new();
        p.duct((0.0, 500.0), (800.0, 500.0));
        let a = p.device("-K1", (100.0, 600.0));
        let b = p.device("-K2", (600.0, 600.0));
        let k = p.wire(a, b, "BK");
        unplaced(&mut p, k);
        let (c, o) = (Completion::default(), Options::default());
        let o3 = crate::route3d::Options::default();
        assert_eq!(p.route(None, &o3).routed, 1);
        assert_eq!(
            crate::wirefab::wires(&p.s.doc, None, Default::default(), &c).len(),
            1
        );
        let items: Vec<ObjectId> = [a, b]
            .iter()
            .map(|f| crate::route3d::placement_of(&p.s.doc, *f, &c).unwrap().0.id)
            .collect();
        let rows = candidates(&p.s.doc, &items, &c);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].definition, "Conductor / wire");
        assert!(
            candidates(&p.s.doc, &items[..1], &c).is_empty(),
            "both ends"
        );
        let ch = convert(&p.s.doc, &[k], &o).unwrap();
        p.s.commit_system("convert", ch).unwrap();
        assert!(is_connection(p.s.doc.get(k).unwrap()));
        assert_eq!(
            p.s.doc
                .get(k)
                .unwrap()
                .text(crate::connection_data::COLOR_KEY),
            ""
        );
        assert_eq!(
            candidates(&p.s.doc, &items, &c)[0].definition,
            "Phase busbar connection"
        );
        assert!(crate::routing::routing_connection_of(&p.s.doc, k).is_none());
        p.route(None, &o3);
        assert!(crate::routing::routing_connection_of(&p.s.doc, k).is_none());
        assert!(crate::wirefab::wires(&p.s.doc, None, Default::default(), &c).is_empty());
        // Assign: a busbar device on no page, with its part; the connection takes its DT.
        let tag = [(Block::Device, "WB1".to_string())];
        assert!(assign(&p.s.doc, &[k], &[], None, &o, &c).is_err());
        let ch = assign(&p.s.doc, &[k], &tag, Some(("CU-10x3", "")), &o, &c).unwrap();
        p.s.commit_system("assign", ch).unwrap();
        let busbar =
            p.s.doc
                .of_class(crate::function::CLASS)
                .find(|f| is_busbar(f))
                .unwrap()
                .id;
        assert_eq!(
            crate::part_reference::rows(&p.s.doc, busbar)[0].number,
            "CU-10x3"
        );
        assert_eq!(p.s.doc.get(k).unwrap().text(Block::Device.key()), "WB1");
        assert!(
            crate::function::devices(&p.s.doc, &c)
                .iter()
                .any(|d| d.functions.contains(&busbar)),
            "listed for placing in 3D"
        );
        // Delete phase busbar connection: a conductor again, routed again.
        let ch = revert(&p.s.doc, &[k], &o).unwrap();
        p.s.commit_system("revert", ch).unwrap();
        let ko = p.s.doc.get(k).unwrap();
        assert!(
            ko.text(connection::DEFINITION_KEY)
                .ends_with("/conductor_wire")
        );
        assert_eq!(ko.text(Block::Device.key()), "");
        assert_eq!(p.route(None, &o3).routed, 1);
    }

    #[test]
    fn a_busbar_drawn_over_connections_makes_them_phase_busbar_connections() {
        // RTE-010: the connections a phase busbar line crosses take the phase busbar
        // connection definition and leave routing; the busbar has a DT.
        let (mut s, page_id) = coils_page();
        let lines = connection::page_lines(&s.doc, page_id);
        assert_eq!(lines.len(), 3, "{lines:?}");
        let y = (lines[0].0.y + lines[0].1.y) / 2.0;
        let c = Completion::default();
        let ks: Vec<ObjectId> = connection::connections(&s.doc).map(|k| k.0.id).collect();
        assert_eq!(ks.len(), 3);
        assert!(
            connection::connections(&s.doc).all(|k| crate::route3d::routable(&k)),
            "routed before"
        );
        let (w, ch) =
            crate::cable::new_phase_busbar_line(&s.doc, page_id, pt(0.0, y), pt(140.0, y), &c)
                .unwrap();
        s.commit("busbar", ch).unwrap();
        let busbar = s.doc.get(w).unwrap();
        assert!(is_busbar(busbar));
        assert!(!busbar.text(Block::Device.key()).is_empty(), "numbered");
        assert_eq!(connection::connections(&s.doc).count(), 3);
        for k in connection::connections(&s.doc) {
            assert!(
                is_connection(k.0),
                "{:?}",
                k.0.text(connection::DEFINITION_KEY)
            );
            assert!(!crate::route3d::routable(&k));
        }
    }
}
