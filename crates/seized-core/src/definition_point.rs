//! Connection definition points (T4.4, ADR-0043; spec CON-011, CON-025…027, CON-044).
//!
//! A connection definition point is placed on an autoconnect line and gives the
//! connections running under it its data: designation, colour, cross-section, length, DT
//! (the cable or conduit), function definition, representation type and the rest of
//! [`crate::connection_data::definition_point_keys`]. It is a dynamic symbol of the special
//! library ([`crate::connection_symbol::DEFINITION_POINT`]) but an object of its own class:
//! it has no connection points, shapes no line and is never a target, and it carries the
//! connection's properties, which the junctions of [`crate::connection_symbol::CLASS`] must
//! not list. Its data reach the connections only through the connection update.

use crate::command::Change;
use crate::component::{LIBRARY_KEY, NUMBER_KEY, VARIANT_KEY};
use crate::connection::{self, ConnectionRef, Options};
use crate::connection_data::{self as cd, ValidData};
use crate::connection_symbol::{self as cs, DEFINITION_POINT, LIBRARY};
use crate::graphics::GEOMETRY_KEY;
use crate::object::{Document, Object, ObjectId};
use crate::symbol::VariantName;
use crate::value::Value;
use seized_geom::{Point, Shape};

pub const CLASS: &str = "connection_definition_point";

/// The definition points placed on `page`.
pub fn on_page(doc: &Document, page: ObjectId) -> impl Iterator<Item = &Object> {
    doc.children(page).filter(|o| o.class == CLASS)
}

/// Gives definition point `o` the symbol `number` of `library` instead of the standard one
/// (CAB-019: the symbols chosen for cables and shields).
pub fn set_symbol(o: &mut Object, library: &str, number: u32) {
    o.props
        .insert_raw(LIBRARY_KEY, 0, Value::Text(library.into()));
    o.props
        .insert_raw(NUMBER_KEY, 0, Value::Int(i64::from(number)));
}

/// Whether `r` names the connection definition point symbol (DEV-041: its arrangements
/// may be the default for cable connections).
pub fn is_symbol(r: &crate::component::SymbolRef) -> bool {
    r.library == LIBRARY && r.number == DEFINITION_POINT
}

/// Where it lies.
pub fn insertion_point(o: &Object) -> Option<Point> {
    crate::component::insertion_point(o)
}

/// The variant for a line from `a` to `b` (CON-044: automatic placement picks the variant
/// matching the line direction): A on vertical lines, B on horizontal ones.
pub fn variant_for(a: Point, b: Point) -> VariantName {
    if (b.x - a.x).abs() > (b.y - a.y).abs() {
        VariantName::B
    } else {
        VariantName::A
    }
}

/// A new definition point on `page` at `at`, showing `variant`, with `data`.
pub(crate) fn new_object(
    page: ObjectId,
    at: Point,
    variant: VariantName,
    data: &[(&str, Value)],
) -> Object {
    let mut o = Object::new(CLASS);
    o.parent = Some(page);
    o.props
        .insert_raw(LIBRARY_KEY, 0, Value::Text(LIBRARY.into()));
    o.props
        .insert_raw(NUMBER_KEY, 0, Value::Int(i64::from(DEFINITION_POINT)));
    o.props
        .insert_raw(VARIANT_KEY, 0, Value::Text(variant.label().into()));
    o.props
        .insert_raw(GEOMETRY_KEY, 0, Value::Shape(Shape::Point { at }));
    for (k, v) in data {
        o.props.insert_raw(k, 0, v.clone());
    }
    o
}

/// The autoconnect line of `page` nearest `at` within `capture` mm, with the point of it
/// nearest `at`.
fn line_near(
    doc: &Document,
    page: ObjectId,
    at: Point,
    capture: f64,
) -> Option<((Point, Point), Point)> {
    connection::page_lines(doc, page)
        .into_iter()
        .map(|(a, b)| ((a, b), cs::nearest_on_segment(a, b, at)))
        .filter(|(_, on)| on.distance(at) <= capture)
        .min_by(|(_, p), (_, q)| p.distance(at).total_cmp(&q.distance(at)))
}

/// Place a definition point on the autoconnect line nearest `at` within `capture` mm
/// (CON-027), on the line's point nearest the click; `variant` none takes the one matching
/// the line (CON-044). None when no line is that close. The special library's symbol is
/// loaded first when the project lacks it.
pub fn place(
    doc: &Document,
    page: ObjectId,
    at: Point,
    capture: f64,
    variant: Option<VariantName>,
    data: &[(&str, Value)],
) -> Result<Option<(ObjectId, Vec<Change>)>, String> {
    let Some(((a, b), on)) = line_near(doc, page, at, capture) else {
        return Ok(None);
    };
    let mut changes = cs::ensure_symbol(doc, DEFINITION_POINT)?;
    let o = new_object(page, on, variant.unwrap_or(variant_for(a, b)), data);
    let id = o.id;
    changes.push(Change::Insert(o));
    Ok(Some((id, changes)))
}

/// Where segments `a`–`b` and `c`–`d` cross, ends included; none for parallel ones.
fn crossing(a: Point, b: Point, c: Point, d: Point) -> Option<Point> {
    let (r, s) = ((b.x - a.x, b.y - a.y), (d.x - c.x, d.y - c.y));
    let den = r.0 * s.1 - r.1 * s.0;
    if den.abs() < 1e-12 {
        return None;
    }
    let (qx, qy) = (c.x - a.x, c.y - a.y);
    let t = (qx * s.1 - qy * s.0) / den;
    let u = (qx * r.1 - qy * r.0) / den;
    let eps = 1e-9;
    ((-eps..=1.0 + eps).contains(&t) && (-eps..=1.0 + eps).contains(&u))
        .then(|| Point::new(a.x + t * r.0, a.y + t * r.1))
}

/// Dragging from `from` to `to` (CON-027): one definition point on every autoconnect line
/// of `page` the drag crosses, where it crosses, each with the variant matching its line
/// (CON-044) or `variant`, from the drag's start on. Lines of length zero are left out.
pub fn place_across(
    doc: &Document,
    page: ObjectId,
    from: Point,
    to: Point,
    variant: Option<VariantName>,
) -> Result<(Vec<ObjectId>, Vec<Change>), String> {
    let mut hits: Vec<(Point, VariantName)> = connection::page_lines(doc, page)
        .into_iter()
        .filter(|(a, b)| a.distance(*b) > 1e-6)
        .filter_map(|(a, b)| Some((crossing(from, to, a, b)?, variant_for(a, b))))
        .collect();
    hits.sort_by(|(p, _), (q, _)| p.distance(from).total_cmp(&q.distance(from)));
    hits.dedup_by(|(p, _), (q, _)| p.distance(*q) < 1e-6);
    if hits.is_empty() {
        return Ok((Vec::new(), Vec::new()));
    }
    let mut changes = cs::ensure_symbol(doc, DEFINITION_POINT)?;
    let mut ids = Vec::new();
    for (at, v) in hits {
        let o = new_object(page, at, variant.unwrap_or(v), &[]);
        ids.push(o.id);
        changes.push(Change::Insert(o));
    }
    Ok((ids, changes))
}

/// The definition point taking a property set on placed connection `c` (CON-026 automatic
/// placement, CON-044): its graphically first definition point, else a new one in the
/// middle of the first line of its course with a length, in the variant matching that line.
/// Returns the point and the changes inserting it (none for an existing one); `Err` when
/// the connection has no course on a page.
pub fn for_connection(
    doc: &Document,
    c: ConnectionRef<'_>,
    options: &Options,
) -> Result<(ObjectId, Vec<Change>, Option<Object>), String> {
    let w = connection::course_of(doc, c, options)
        .ok_or("The connection is not placed on a page any more; update connections first")?;
    if let Some(id) = w.definition_points.first() {
        return Ok((*id, Vec::new(), None));
    }
    let (a, b) = w
        .lines
        .iter()
        .copied()
        .find(|(a, b)| a.distance(*b) > 1e-6)
        .or_else(|| w.lines.first().copied())
        .ok_or("The connection has no line to place a definition point on")?;
    let page = *w.pages.first().ok_or("The connection has no page")?;
    let at = Point::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0);
    let changes = cs::ensure_symbol(doc, DEFINITION_POINT)?;
    let o = new_object(page, at, variant_for(a, b), &[]);
    Ok((o.id, changes, Some(o)))
}

/// Exchange source and target of placed connections `ids` (CON-025): on the definition
/// point of each (placed when it has none, CON-044), the exchange flag turned round and the
/// end-dependent pairs swapped, from the values the connection has now. The connection
/// update then turns the connection round. A definition point that takes only the
/// designation refuses (CON-027). One definition point shared by several of `ids` is
/// turned once.
pub fn exchange(
    doc: &Document,
    ids: &[ObjectId],
    options: &Options,
) -> Result<Vec<Change>, String> {
    let mut changes = Vec::new();
    let mut done: Vec<ObjectId> = Vec::new();
    for id in ids {
        let c = doc
            .get(*id)
            .and_then(ConnectionRef::of)
            .ok_or("Not a connection")?;
        let (point, mut ins, new) = for_connection(doc, c, options)?;
        if done.contains(&point) {
            continue;
        }
        done.push(point);
        let existing = doc.get(point);
        if existing.is_some_and(|o| cd::valid_data(o) == ValidData::OnlyDesignation) {
            return Err(
                "A connection definition point that takes only the connection designation cannot exchange source and target"
                    .into(),
            );
        }
        let mut data: Vec<(&str, Option<Value>)> =
            vec![(connection::EXCHANGE_KEY, Some(Value::Bool(!c.exchanged())))];
        for (s, t) in cd::END_PAIRS {
            data.push((s, c.0.get(t).cloned()));
            data.push((t, c.0.get(s).cloned()));
        }
        match new {
            Some(mut o) => {
                for (k, v) in data {
                    if let Some(v) = v {
                        o.props.insert_raw(k, 0, v);
                    }
                }
                ins.push(Change::Insert(o));
            }
            None => {
                let o = existing.ok_or("The definition point is gone")?;
                for (k, v) in data {
                    if o.get(k) != v.as_ref() {
                        ins.push(Change::SetProp {
                            id: point,
                            key: k.into(),
                            slot: 0,
                            value: v,
                        });
                    }
                }
            }
        }
        // `ensure_symbol` may repeat for several connections: load the symbol once.
        let loads_symbol = |c: &Change| match c {
            Change::Insert(o) => o.class != CLASS,
            _ => false,
        };
        if changes.iter().any(loads_symbol) {
            ins.retain(|c| !loads_symbol(c));
        }
        changes.extend(ins);
    }
    Ok(changes)
}

/// The connections a definition point lies on now, as the update would produce them: the
/// placed connections of its page whose course runs under it.
pub fn connections_of(doc: &Document, point: &Object, options: &Options) -> Vec<ObjectId> {
    let Some(page) = point.parent else {
        return Vec::new();
    };
    let wanted: Vec<_> = connection::derive(doc, &[page].into_iter().collect(), options)
        .into_iter()
        .filter(|w| w.definition_points.contains(&point.id))
        .collect();
    // Unplaced connections between the same ends are not under it (CON-034).
    connection::connections(doc)
        .filter(|c| c.administration() == connection::Administration::Placed)
        .filter(|c| {
            c.key().is_some_and(|k| {
                wanted.iter().any(|w| {
                    let (a, b) = (w.source.min(w.target), w.source.max(w.target));
                    k == (a, b)
                })
            })
        })
        .map(|c| c.0.id)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Session;
    use crate::connection_data::{CROSS_SECTION_KEY, DESIGNATION_KEY};
    use crate::format::Choice;
    use crate::props::PropertyRegistry;
    use crate::symbol_starter;
    use seized_geom::pt;

    /// One schematic page holding two coils one above the other, connected by a vertical
    /// line from (20, 100−5) down to (20, 60).
    fn page_with_line() -> (Session, ObjectId, [ObjectId; 2]) {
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

    fn the_connection(s: &Session) -> &Object {
        let all: Vec<_> = connection::connections(&s.doc).collect();
        assert_eq!(all.len(), 1, "one connection");
        all[0].0
    }

    fn line(s: &Session, page: ObjectId) -> (Point, Point) {
        connection::page_lines(&s.doc, page)[0]
    }

    #[test]
    fn a_definition_point_gives_the_connection_its_data() {
        let (mut s, page, _) = page_with_line();
        let (a, b) = line(&s, page);
        let mid = Point::new(a.x + 1.0, (a.y + b.y) / 2.0);
        let (id, changes) = place(
            &s.doc,
            page,
            mid,
            2.0,
            None,
            &[
                (DESIGNATION_KEY, Value::Text("W1".into())),
                (CROSS_SECTION_KEY, Value::Text("1.5".into())),
            ],
        )
        .unwrap()
        .unwrap();
        s.commit("cdp", changes).unwrap();
        // Snapped onto the line, in the vertical variant.
        let o = s.doc.get(id).unwrap();
        assert!((insertion_point(o).unwrap().x - a.x).abs() < 1e-9);
        assert_eq!(o.text(VARIANT_KEY), "A");
        let c = the_connection(&s);
        assert_eq!(c.text(DESIGNATION_KEY), "W1");
        assert_eq!(c.text(CROSS_SECTION_KEY), "1.5");
        // Deleting the point takes its data off the connection (the update owns them).
        s.commit("del", vec![Change::Remove(id)]).unwrap();
        assert_eq!(the_connection(&s).text(DESIGNATION_KEY), "");
    }

    #[test]
    fn moving_a_symbol_away_removes_the_connection_but_keeps_the_point() {
        // CON-001 acceptance.
        let (mut s, page, [upper, _]) = page_with_line();
        let (a, b) = line(&s, page);
        let (id, changes) = place(
            &s.doc,
            page,
            Point::new(a.x, (a.y + b.y) / 2.0),
            1.0,
            None,
            &[],
        )
        .unwrap()
        .unwrap();
        s.commit("cdp", changes).unwrap();
        let o = s.doc.get(upper).unwrap();
        let at = crate::component::insertion_point(o).unwrap();
        s.commit(
            "move",
            vec![Change::set(
                upper,
                GEOMETRY_KEY,
                Value::Shape(Shape::Point {
                    at: Point::new(at.x + 30.0, at.y),
                }),
            )],
        )
        .unwrap();
        assert_eq!(connection::connections(&s.doc).count(), 0);
        assert!(s.doc.get(id).is_some());
    }

    #[test]
    fn dragging_across_lines_places_one_point_per_line() {
        let (mut s, page, _) = page_with_line();
        let (a, b) = line(&s, page);
        let y = (a.y + b.y) / 2.0;
        let (ids, changes) =
            place_across(&s.doc, page, Point::new(0.0, y), Point::new(50.0, y), None).unwrap();
        assert_eq!(ids.len(), 1);
        s.commit("cdps", changes).unwrap();
        let (none, _) = place_across(
            &s.doc,
            page,
            Point::new(0.0, 0.0),
            Point::new(5.0, 0.0),
            None,
        )
        .unwrap();
        assert!(none.is_empty());
    }

    #[test]
    fn exchanging_swaps_the_ends_and_the_end_dependent_data() {
        // CON-025 acceptance: the stripping lengths change places.
        let (mut s, page, _) = page_with_line();
        let (a, b) = line(&s, page);
        let (id, changes) = place(
            &s.doc,
            page,
            Point::new(a.x, (a.y + b.y) / 2.0),
            1.0,
            None,
            &[
                ("stripping_length_source", Value::Dec(8.0)),
                ("stripping_length_target", Value::Dec(10.0)),
            ],
        )
        .unwrap()
        .unwrap();
        s.commit("cdp", changes).unwrap();
        let before = ConnectionRef(the_connection(&s));
        let (src, tgt) = (before.source().unwrap(), before.target().unwrap());
        let c = the_connection(&s).id;
        let options = s.connections.clone();
        let changes = exchange(&s.doc, &[c], &options).unwrap();
        s.commit("exchange", changes).unwrap();
        let after = ConnectionRef(the_connection(&s));
        assert_eq!((after.source(), after.target()), (Some(tgt), Some(src)));
        assert!(after.exchanged());
        assert_eq!(
            after.0.get("stripping_length_source"),
            Some(&Value::Dec(10.0))
        );
        assert_eq!(
            after.0.get("stripping_length_target"),
            Some(&Value::Dec(8.0))
        );
        assert_eq!(
            connections_of(&s.doc, s.doc.get(id).unwrap(), &options),
            vec![c]
        );
        // Exchanged back.
        let changes = exchange(&s.doc, &[c], &options).unwrap();
        s.commit("exchange", changes).unwrap();
        let back = ConnectionRef(the_connection(&s));
        assert_eq!((back.source(), back.target()), (Some(src), Some(tgt)));
    }

    #[test]
    fn exchanging_a_connection_without_a_point_places_one() {
        // CON-044: the default symbol goes where a property is set.
        let (mut s, page, _) = page_with_line();
        let c = the_connection(&s).id;
        let options = s.connections.clone();
        let changes = exchange(&s.doc, &[c], &options).unwrap();
        s.commit("exchange", changes).unwrap();
        let points: Vec<_> = on_page(&s.doc, page).collect();
        assert_eq!(points.len(), 1);
        assert_eq!(points[0].text(VARIANT_KEY), "A");
        assert!(ConnectionRef(the_connection(&s)).exchanged());
        // Only the designation: refused.
        let id = points[0].id;
        s.commit(
            "mode",
            vec![Change::set(
                id,
                cd::VALID_DATA_KEY,
                Value::Int(ValidData::OnlyDesignation.code()),
            )],
        )
        .unwrap();
        assert!(exchange(&s.doc, &[c], &options).is_err());
    }

    #[test]
    fn the_definition_point_s_representation_and_definition_override() {
        // CON-040: a graphic connection is left out of reports and numbering.
        let (mut s, page, _) = page_with_line();
        let (a, b) = line(&s, page);
        let graphic = connection::ConnectionRepresentation::Graphic.code();
        let (_, changes) = place(
            &s.doc,
            page,
            Point::new(a.x, (a.y + b.y) / 2.0),
            1.0,
            None,
            &[
                (connection::REPRESENTATION_KEY, Value::Int(graphic)),
                (
                    connection::DEFINITION_KEY,
                    Value::Text(connection::definition_for(
                        crate::point_logic::PointKind::Jumper,
                    )),
                ),
            ],
        )
        .unwrap()
        .unwrap();
        s.commit("cdp", changes).unwrap();
        let c = ConnectionRef(the_connection(&s));
        assert!(!c.representation().is_logical());
        assert!(c.0.text(connection::DEFINITION_KEY).ends_with("jumper"));
    }

    #[test]
    fn project_defaults_reach_new_connections() {
        // CON-042 acceptance; CON-030 colour names.
        let (mut s, page, _) = page_with_line();
        s.connections.defaults = cd::Defaults {
            values: vec![
                (CROSS_SECTION_KEY, Value::Text("0.75".into())),
                (cd::COLOR_KEY, Value::Text("BK".into())),
            ],
        };
        // The next update of the page brings them.
        let (a, b) = line(&s, page);
        let (_, changes) = place(
            &s.doc,
            page,
            Point::new(a.x, (a.y + b.y) / 2.0),
            1.0,
            None,
            &[],
        )
        .unwrap()
        .unwrap();
        s.commit("cdp", changes).unwrap();
        let c = the_connection(&s);
        assert_eq!(c.text(CROSS_SECTION_KEY), "0.75");
        let en = crate::value::Lang::new("en");
        match c.get(cd::COLOR_NAME_KEY) {
            Some(Value::MlText(m)) => assert_eq!(m.get(&en, &en), Some("Black")),
            other => panic!("colour name: {other:?}"),
        }
    }

    #[test]
    fn definition_points_reach_the_fingerprint() {
        let (mut s, page, _) = page_with_line();
        let before = connection::fingerprint(&s.doc, page);
        let (a, b) = line(&s, page);
        let (id, changes) = place(
            &s.doc,
            page,
            Point::new(a.x, (a.y + b.y) / 2.0),
            1.0,
            None,
            &[],
        )
        .unwrap()
        .unwrap();
        s.commit("cdp", changes).unwrap();
        let with = connection::fingerprint(&s.doc, page);
        assert_ne!(before, with);
        s.commit(
            "designate",
            vec![Change::set(id, DESIGNATION_KEY, Value::Text("1".into()))],
        )
        .unwrap();
        assert_ne!(connection::fingerprint(&s.doc, page), with);
        assert!(!connection::is_stale(&s.doc, page));
    }

    #[test]
    fn a_point_shows_the_data_of_the_connection_under_it_and_edits_its_own() {
        // CON-027: properties a point does not own come from the connection; GED-071: its
        // own data are edited directly, as far as its valid-data mode lets them through.
        let (mut s, page, _) = page_with_line();
        let (a, b) = line(&s, page);
        let y = (a.y + b.y) / 2.0;
        let mut ids = Vec::new();
        for (dy, data) in [
            (5.0, vec![]),
            (-5.0, vec![(DESIGNATION_KEY, Value::Text("W5".into()))]),
        ] {
            let (id, changes) = place(&s.doc, page, Point::new(a.x, y + dy), 1.0, None, &data)
                .unwrap()
                .unwrap();
            s.commit("cdp", changes).unwrap();
            ids.push(id);
        }
        let settings =
            crate::settings::Settings::new(crate::settings::SettingsRegistry::standard());
        let ctx = crate::derived::Context::new(
            &s.doc,
            &settings,
            crate::value::DisplayFormat::from_settings(&settings, crate::value::Lang::new("en")),
        );
        let first = s.doc.get(ids[0]).unwrap();
        assert_eq!(
            crate::derived::value(
                &ctx,
                first,
                "associated_connections_connection_designation",
                0
            ),
            Some(Value::Text("W5".into()))
        );
        assert!(cd::directly_editable(first, DESIGNATION_KEY));
        assert!(cd::directly_editable(first, CROSS_SECTION_KEY));
        assert!(!cd::directly_editable(first, connection::DEFINITION_KEY));
        let mut only = first.clone();
        only.props.insert_raw(
            cd::VALID_DATA_KEY,
            0,
            Value::Int(ValidData::OnlyDesignation.code()),
        );
        assert!(!cd::directly_editable(&only, CROSS_SECTION_KEY));
        // CON-044: the variant placed by hand, per page type.
        let mut settings = settings;
        assert_eq!(
            cd::manual_variant(&settings, crate::page::PageType::SchematicMultiLine),
            None
        );
        settings
            .set(cd::SINGLE_LINE_VARIANT_SETTING, Value::Text("B".into()))
            .unwrap();
        assert_eq!(
            cd::manual_variant(&settings, crate::page::PageType::SchematicSingleLine),
            Some(VariantName::B)
        );
    }

    #[test]
    fn the_next_free_designation_follows_the_highest() {
        // CON-027: Ctrl+N.
        let (mut s, page, _) = page_with_line();
        let (a, b) = line(&s, page);
        let (_, changes) = place(
            &s.doc,
            page,
            Point::new(a.x, (a.y + b.y) / 2.0),
            1.0,
            None,
            &[(DESIGNATION_KEY, Value::Text("W7".into()))],
        )
        .unwrap()
        .unwrap();
        s.commit("cdp", changes).unwrap();
        assert_eq!(cd::next_free_designation(&s.doc, "W"), "W8");
        assert_eq!(cd::next_free_designation(&s.doc, "W3"), "W8");
        assert_eq!(cd::next_free_designation(&s.doc, "X"), "X1");
    }
}
