//! Bundles (T7.6, ADR-0107; spec FLU-007, CON-015): bundle connection points gather thin
//! connections into a thick bundle line and split it again.
//!
//! A bundle connection point is a symbol of the special library placed as an object of its
//! own class, like an interruption point (ADR-0045): every point at the insertion point with
//! its own direction, each *thin* (a single connection) or *thick* (the bundle). The points
//! joined by autoconnect lines between thick points form a bundle; those lines are drawn
//! thick. Tracking ends at every bundle point as an open end; within a bundle the thin
//! points pair up by designation, and the connection update joins the halves reaching each
//! pair (`connection::bundled`).

use crate::command::Change;
use crate::object::{Document, Object, ObjectId};
use crate::symbol::VariantName;
use crate::value::Value;
use seized_geom::{Point, Shape};
use std::collections::BTreeSet;

pub const CLASS: &str = "bundle_connection_point";
/// The connections the point stands for, separated by `,` or `/` (CON-015).
pub const DESIGNATION_KEY: &str = "bundle_connection_point_designation";
pub const DESCRIPTION_KEY: &str = "bundle_connection_point_description";

/// The bundle connection point symbols of the special library (FLU-007). Viewed in variant
/// A: straight, thin left and thick right; angle, thin up and thick right; T-node, thick up
/// and down and the thin stem right; double junction, thick in all four directions;
/// distributor T-node, thick up and down and a thick stem right.
pub const STRAIGHT: u32 = 11;
pub const ANGLE: u32 = 12;
pub const T_NODE: u32 = 13;
pub const DOUBLE_JUNCTION: u32 = 14;
pub const DISTRIBUTOR: u32 = 15;
pub const SYMBOLS: [u32; 5] = [STRAIGHT, ANGLE, T_NODE, DOUBLE_JUNCTION, DISTRIBUTOR];

/// On an interruption point: the last connection update found a bundle continuing here from
/// its counterpart (FLU-008).
pub const CONTINUED_KEY: &str = "bundle_continued";

/// The thickness of a bundle line, mm.
pub const LINE_THICKNESS: f64 = 1.0;

/// Whether `o` is a bundle connection point.
pub fn is(o: &Object) -> bool {
    o.class == CLASS
}

/// The symbol number of bundle connection point `o`.
pub fn number(o: &Object) -> u32 {
    o.get(crate::component::NUMBER_KEY)
        .and_then(Value::as_int)
        .and_then(|n| u32::try_from(n).ok())
        .unwrap_or(0)
}

/// Whether point `point` (from 1) of bundle symbol `number` is thin: the first point of the
/// straight, the angle and the T-node; every other point is the bundle's.
pub fn is_thin(number: u32, point: usize) -> bool {
    point == 1 && matches!(number, STRAIGHT | ANGLE | T_NODE)
}

/// The designations of bundle connection point `o` (CON-015): its designation split at `,`
/// and `/`, empty parts left out.
pub fn designations(o: &Object) -> Vec<String> {
    o.text(DESIGNATION_KEY)
        .split([',', '/'])
        .map(str::trim)
        .filter(|d| !d.is_empty())
        .map(str::to_string)
        .collect()
}

/// The bundle connection points of `page`.
pub fn on_page(doc: &Document, page: ObjectId) -> impl Iterator<Item = &Object> {
    doc.children(page).filter(|o| is(o))
}

/// What a new bundle connection point is: its symbol, turn and designation.
#[derive(Debug, Clone, PartialEq)]
pub struct Placement {
    pub number: u32,
    pub variant: VariantName,
    pub designation: String,
}

/// Place bundle connection point `p` on `page` at `at` (FLU-007). The special library's
/// symbol is loaded first when the project lacks it.
pub fn place(
    doc: &Document,
    page: ObjectId,
    at: Point,
    p: &Placement,
) -> Result<(ObjectId, Vec<Change>), String> {
    use crate::connection_symbol as cs;
    if !SYMBOLS.contains(&p.number) {
        return Err(format!("Symbol {} is no bundle connection point", p.number));
    }
    let mut changes = cs::ensure_symbol(doc, p.number)?;
    let mut o = Object::new(CLASS);
    o.parent = Some(page);
    let props = &mut o.props;
    props.insert_raw(
        crate::component::LIBRARY_KEY,
        0,
        Value::Text(cs::LIBRARY.into()),
    );
    props.insert_raw(
        crate::component::NUMBER_KEY,
        0,
        Value::Int(i64::from(p.number)),
    );
    props.insert_raw(
        crate::component::VARIANT_KEY,
        0,
        Value::Text(p.variant.label().into()),
    );
    props.insert_raw(
        crate::graphics::GEOMETRY_KEY,
        0,
        Value::Shape(Shape::Point { at }),
    );
    if !p.designation.trim().is_empty() {
        props.insert_raw(
            DESIGNATION_KEY,
            0,
            Value::Text(p.designation.trim().to_string()),
        );
    }
    let id = o.id;
    changes.push(Change::Insert(o));
    Ok((id, changes))
}

/// Whether point `i` of `points` is thick: a bundle connection point's thick point.
fn thick_point(doc: &Document, points: &[crate::connection::PagePoint], i: usize) -> bool {
    let p = &points[i];
    doc.get(p.object)
        .is_some_and(|o| is(o) && !is_thin(number(o), p.point))
}

fn is_interruption(doc: &Document, points: &[crate::connection::PagePoint], i: usize) -> bool {
    doc.get(points[i].object)
        .is_some_and(crate::interruption::is)
}

/// The bundle lines among `lines` (FLU-007, FLU-008): between two thick points, or between
/// a thick point and an interruption point, which continues the bundle on another page.
fn thick(
    doc: &Document,
    points: &[crate::connection::PagePoint],
    lines: &[crate::connection::Line],
) -> Vec<(usize, usize)> {
    lines
        .iter()
        .filter(|l| {
            let (a, b) = (thick_point(doc, points, l.a), thick_point(doc, points, l.b));
            (a && b)
                || (a && is_interruption(doc, points, l.b))
                || (b && is_interruption(doc, points, l.a))
        })
        .map(|l| (l.a, l.b))
        .collect()
}

/// The bundle lines of `page` as segments (FLU-007, FLU-008). A line from an interruption
/// point that continues a bundle of another page is one only once the connections were
/// updated; the line leading into the interruption, on the source's page, at once.
pub fn thick_lines(doc: &Document, page: ObjectId) -> Vec<(Point, Point)> {
    if on_page(doc, page).next().is_none() {
        return Vec::new();
    }
    let points = crate::connection::page_points(doc, page);
    let lines = crate::connection::autoconnect_lines(
        &points,
        &crate::connection_symbol::break_points(doc, page),
    );
    let shown = |i: usize| {
        !is_interruption(doc, &points, i)
            || doc.get(points[i].object).is_some_and(|o| {
                matches!(o.get(CONTINUED_KEY), Some(Value::Bool(true)))
                    || crate::interruption::is_source(doc, o)
            })
    };
    thick(doc, &points, &lines)
        .into_iter()
        .filter(|(a, b)| shown(*a) && shown(*b))
        .map(|(a, b)| (points[a].at, points[b].at))
        .collect()
}

/// The pages a bundle on `pages` may continue to (FLU-008): `pages` and the pages of the
/// interruption points paired with those on them.
pub fn reach(doc: &Document, pages: &BTreeSet<ObjectId>) -> BTreeSet<ObjectId> {
    crate::connection::expand(doc, pages)
}

/// The bundle connection points of `pages` with the interruption points on their bundle
/// lines, and the bundle lines joining them.
fn network(
    doc: &Document,
    pages: &BTreeSet<ObjectId>,
) -> (Vec<ObjectId>, Vec<(ObjectId, ObjectId)>) {
    let mut nodes: Vec<ObjectId> = Vec::new();
    let mut edges: Vec<(ObjectId, ObjectId)> = Vec::new();
    for page in pages {
        if on_page(doc, *page).next().is_none() {
            continue;
        }
        nodes.extend(on_page(doc, *page).map(|o| o.id));
        let points = crate::connection::page_points(doc, *page);
        let lines = crate::connection::autoconnect_lines(
            &points,
            &crate::connection_symbol::break_points(doc, *page),
        );
        for (a, b) in thick(doc, &points, &lines) {
            for i in [a, b] {
                if is_interruption(doc, &points, i) && !nodes.contains(&points[i].object) {
                    nodes.push(points[i].object);
                }
            }
            edges.push((points[a].object, points[b].object));
        }
    }
    (nodes, edges)
}

/// The pairs of interruption points among `nodes` that continue a bundle (FLU-008): both on
/// a bundle line.
fn continued(doc: &Document, nodes: &[ObjectId]) -> Vec<(ObjectId, ObjectId)> {
    let ips: Vec<&Object> = nodes
        .iter()
        .filter_map(|id| doc.get(*id))
        .filter(|o| crate::interruption::is(o))
        .collect();
    let mut out = Vec::new();
    for o in &ips {
        for (a, b) in crate::interruption::pairs(&crate::interruption::group(doc, o)) {
            let both = [a, b].iter().all(|x| ips.iter().any(|i| i.id == x.id));
            if both && (a.id == o.id || b.id == o.id) && !out.contains(&(a.id, b.id)) {
                out.push((a.id, b.id));
            }
        }
    }
    out
}

/// What the connection update of `pages` notes on their interruption points (FLU-008):
/// whether a bundle continues there, which [`thick_lines`] then shows.
pub fn note_continuations(doc: &Document, pages: &BTreeSet<ObjectId>) -> Vec<Change> {
    let (nodes, _) = network(doc, pages);
    let continued: BTreeSet<ObjectId> = continued(doc, &nodes)
        .into_iter()
        .flat_map(|(a, b)| [a, b])
        .collect();
    pages
        .iter()
        .flat_map(|p| doc.children(*p))
        .filter(|o| crate::interruption::is(o))
        .filter_map(|o| {
            let new = continued.contains(&o.id).then_some(Value::Bool(true));
            (o.get(CONTINUED_KEY) != new.as_ref()).then(|| Change::SetProp {
                id: o.id,
                key: CONTINUED_KEY.into(),
                slot: 0,
                value: new,
            })
        })
        .collect()
}

/// The bundles on `pages` (ADR-0107): their bundle connection points joined by bundle
/// lines, and across pages through paired interruption points on bundle lines (FLU-008);
/// each bundle in placement order of its points. A bundle reaching a page outside `pages`
/// takes in that page's points.
pub fn bundles(doc: &Document, pages: &BTreeSet<ObjectId>) -> Vec<Vec<ObjectId>> {
    let (nodes, mut edges) = network(doc, &reach(doc, pages));

    edges.extend(continued(doc, &nodes));
    let mut parent: Vec<usize> = (0..nodes.len()).collect();
    fn root(parent: &mut [usize], mut k: usize) -> usize {
        while parent[k] != k {
            parent[k] = parent[parent[k]];
            k = parent[k];
        }
        k
    }
    let index = |id: ObjectId| nodes.iter().position(|x| *x == id);
    for (a, b) in edges {
        let (Some(x), Some(y)) = (index(a), index(b)) else {
            continue;
        };
        let (rx, ry) = (root(&mut parent, x), root(&mut parent, y));
        if rx != ry {
            parent[rx] = ry;
        }
    }
    let mut groups: Vec<(usize, Vec<ObjectId>)> = Vec::new();
    for (k, id) in nodes.iter().enumerate() {
        if !doc.get(*id).is_some_and(is) {
            continue;
        }
        let r = root(&mut parent, k);
        match groups.iter_mut().find(|(g, _)| *g == r) {
            Some((_, v)) => v.push(*id),
            None => groups.push((r, vec![*id])),
        }
    }
    groups.into_iter().map(|(_, v)| v).collect()
}

/// The designations of `bundle` with the points carrying each, in order of first use.
fn designated<'a>(doc: &'a Document, bundle: &[ObjectId]) -> Vec<(String, Vec<&'a Object>)> {
    let mut out: Vec<(String, Vec<&Object>)> = Vec::new();
    for o in bundle.iter().filter_map(|id| doc.get(*id)) {
        for d in designations(o) {
            match out.iter_mut().find(|(x, _)| *x == d) {
                Some((_, v)) => {
                    if !v.iter().any(|x| x.id == o.id) {
                        v.push(o);
                    }
                }
                None => out.push((d, vec![o])),
            }
        }
    }
    out
}

/// The pairs of bundle connection points of the bundles on `pages` (FLU-007): within each
/// bundle, the two points of each designation that occurs exactly twice.
pub fn pairs(doc: &Document, pages: &BTreeSet<ObjectId>) -> Vec<(ObjectId, ObjectId)> {
    let mut out = Vec::new();
    for b in bundles(doc, pages) {
        for (_, points) in designated(doc, &b) {
            if let [x, y] = points[..] {
                out.push((x.id, y.id));
            }
        }
    }
    out
}

/// The designations of the bundles on `pages` that do not pair (FLU-007): each with a
/// point carrying it and how often it occurs in its bundle, once or more than twice.
pub fn unpaired(doc: &Document, pages: &BTreeSet<ObjectId>) -> Vec<(ObjectId, String, usize)> {
    let mut out = Vec::new();
    for b in bundles(doc, pages) {
        for (d, points) in designated(doc, &b) {
            if points.len() != 2 {
                out.push((points[0].id, d, points.len()));
            }
        }
    }
    out
}

/// The bundle connection points connection `k` runs through (FLU-009): the thin points its
/// ends reach on its pages.
fn points_of(doc: &Document, k: crate::connection::ConnectionRef<'_>) -> Vec<ObjectId> {
    let ends = [k.source(), k.target()];
    let mut out = Vec::new();
    for page in k.pages() {
        for h in crate::connection::page_halves(doc, page, &Default::default()) {
            let thin = doc
                .get(h.open_end)
                .is_some_and(|o| is(o) && is_thin(number(o), h.open_point));
            if thin && ends.contains(&Some(h.end)) && !out.contains(&h.open_end) {
                out.push(h.open_end);
            }
        }
    }
    out
}

crate::format::choice_enum!(
    /// What replaces the designations of a cable's bundle connection points (FLU-009).
    Overwrite {
        Colors = 1 => "Colours",
        Numbers = 2 => "Numbers",
    }
);

/// Overwrite bundle connection points (FLU-009): for each of `connections` (a cable's) that
/// runs through a bundle, the designation its entry and exit share is replaced by the
/// connection's colour or number. Connections without the value are left alone.
pub fn overwrite_from(doc: &Document, connections: &[ObjectId], with: Overwrite) -> Vec<Change> {
    let key = match with {
        Overwrite::Colors => crate::connection_data::COLOR_KEY,
        Overwrite::Numbers => crate::connection_data::DESIGNATION_KEY,
    };
    // The designations as they become, per point.
    let mut now: Vec<(ObjectId, Vec<String>)> = Vec::new();
    for k in connections
        .iter()
        .filter_map(|id| doc.get(*id))
        .filter_map(crate::connection::ConnectionRef::of)
    {
        let value = k.0.text(key).trim().to_string();
        if value.is_empty() {
            continue;
        }
        let points = points_of(doc, k);
        let [p, q] = points[..] else { continue };
        let current = |id: ObjectId, now: &[(ObjectId, Vec<String>)]| {
            now.iter()
                .find(|(x, _)| *x == id)
                .map(|(_, d)| d.clone())
                .or_else(|| doc.get(id).map(designations))
                .unwrap_or_default()
        };
        let (dp, dq) = (current(p, &now), current(q, &now));
        let Some(shared) = dp.iter().find(|d| dq.contains(d)).cloned() else {
            continue;
        };
        for (id, mut d) in [(p, dp), (q, dq)] {
            for x in &mut d {
                if *x == shared {
                    x.clone_from(&value);
                }
            }
            match now.iter_mut().find(|(x, _)| *x == id) {
                Some((_, v)) => *v = d,
                None => now.push((id, d)),
            }
        }
    }
    now.into_iter()
        .filter_map(|(id, d)| {
            let text = d.join(",");
            (doc.get(id)?.text(DESIGNATION_KEY) != text)
                .then(|| Change::set(id, DESIGNATION_KEY, Value::Text(text)))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Session;
    use crate::connection::{self, Options};
    use crate::identifier::Block;
    use crate::props::{PropertyRegistry, class};
    use crate::symbol::Direction;
    use crate::symbol_starter;
    use seized_geom::pt;
    use std::collections::BTreeSet;

    /// A multi-line page with terminals X1 (upper left) and X2 (lower right) and the place
    /// of X1's lower point and X2's upper point.
    fn page() -> (Session, ObjectId, ObjectId, ObjectId, Point, Point) {
        let root = Object::new(class::PROJECT);
        let root_id = root.id;
        let mut doc = Document::new();
        doc.insert(root.clone());
        let mut changes = vec![Change::Insert(root)];
        let (_, c) =
            crate::project_symbols::add(&doc, root_id, &symbol_starter::library()).unwrap();
        changes.extend(c);
        let mut page = Object::new(class::PAGE);
        page.parent = Some(root_id);
        page.props
            .insert_raw("page_name", 0, Value::Text("1".into()));
        let page_id = page.id;
        changes.push(Change::Insert(page));
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        s.commit_system("setup", changes).unwrap();
        let mut put = |dt: &str, at: Point, facing: Direction| {
            let sym = crate::component::symbol(&s.doc, symbol_starter::NAME, 23).unwrap();
            let (id, mut ch) = crate::component::place(
                &s.doc,
                page_id,
                symbol_starter::NAME,
                &sym,
                VariantName::A,
                at,
                &Default::default(),
            )
            .unwrap();
            ch.push(Change::set(id, Block::Device.key(), Value::Text(dt.into())));
            s.commit("t", ch).unwrap();
            let o = s.doc.get(id).unwrap();
            let p = connection::object_points(&s.doc, o)
                .into_iter()
                .find(|p| p.direction == facing)
                .unwrap();
            (id, p.at)
        };
        let (x1, a) = put("X1", pt(20.0, 160.0), Direction::Down);
        let (x2, b) = put("X2", pt(100.0, 40.0), Direction::Up);
        (s, page_id, x1, x2, a, b)
    }

    fn bundle_point(
        s: &mut Session,
        page: ObjectId,
        number: u32,
        variant: VariantName,
        at: Point,
        designation: &str,
    ) -> ObjectId {
        let (id, ch) = place(
            &s.doc,
            page,
            at,
            &Placement {
                number,
                variant,
                designation: designation.into(),
            },
        )
        .unwrap();
        s.commit("b", ch).unwrap();
        id
    }

    fn joined(s: &Session, page: ObjectId, x1: ObjectId, x2: ObjectId) -> bool {
        connection::derive(&s.doc, &BTreeSet::from([page]), &Options::default())
            .iter()
            .any(|w| {
                let ends = [w.source.function, w.target.function];
                ends.contains(&x1) && ends.contains(&x2)
            })
    }

    #[test]
    fn paired_designations_join_through_a_thick_bundle() {
        // FLU-007: an entry angle and an exit angle of designation "1" join X1 and X2 with a
        // thick bundle line between them; removing one designation leaves it unpaired.
        let (mut s, page, x1, x2, a, b) = page();
        let y = (a.y + b.y) / 2.0;
        // Entry: thin up to X1, thick right. Exit: thin down to X2, thick left.
        let entry = bundle_point(&mut s, page, ANGLE, VariantName::A, pt(a.x, y), "1");
        let exit = bundle_point(&mut s, page, ANGLE, VariantName::C, pt(b.x, y), "1");
        assert_eq!(
            bundles(&s.doc, &BTreeSet::from([page])),
            [vec![entry, exit]]
        );
        assert_eq!(thick_lines(&s.doc, page), [(pt(a.x, y), pt(b.x, y))]);
        assert_eq!(pairs(&s.doc, &BTreeSet::from([page])), [(entry, exit)]);
        assert!(unpaired(&s.doc, &BTreeSet::from([page])).is_empty());
        assert!(joined(&s, page, x1, x2));
        // Removing the exit's designation: unpaired, nothing joined.
        s.commit(
            "d",
            vec![Change::set(
                exit,
                DESIGNATION_KEY,
                Value::Text(String::new()),
            )],
        )
        .unwrap();
        assert_eq!(
            unpaired(&s.doc, &BTreeSet::from([page])),
            [(entry, "1".to_string(), 1)]
        );
        assert!(!joined(&s, page, x1, x2));
        // The check run reports it.
        let settings =
            crate::settings::Settings::new(crate::settings::SettingsRegistry::standard());
        let ctx = crate::check::CheckContext {
            doc: &s.doc,
            completion: &Default::default(),
            settings: &settings,
            pages: None,
            objects: None,
        };
        let found = crate::check::rule(crate::check::numbers::BUNDLE_UNPAIRED)
            .unwrap()
            .check(&ctx);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].object, Some(entry));
        assert_eq!(found[0].args, ["1", "1"]);
    }

    #[test]
    fn several_designations_and_the_fingerprint() {
        // CON-015: "1/2" yields two designations; a third point of "1" is reported.
        let mut o = Object::new(CLASS);
        o.props
            .insert_raw(DESIGNATION_KEY, 0, Value::Text(" 1/2, 3 ".into()));
        assert_eq!(designations(&o), ["1", "2", "3"]);
        assert!(is_thin(STRAIGHT, 1) && !is_thin(STRAIGHT, 2));
        assert!(!is_thin(DOUBLE_JUNCTION, 1) && !is_thin(DISTRIBUTOR, 1));
        let (mut s, page, _, _, a, b) = page();
        let y = (a.y + b.y) / 2.0;
        let before = connection::fingerprint(&s.doc, page);
        let entry = bundle_point(&mut s, page, ANGLE, VariantName::A, pt(a.x, y), "1");
        bundle_point(&mut s, page, ANGLE, VariantName::C, pt(b.x, y), "1");
        assert_ne!(connection::fingerprint(&s.doc, page), before);
        let with = connection::fingerprint(&s.doc, page);
        s.commit(
            "d",
            vec![Change::set(
                entry,
                DESIGNATION_KEY,
                Value::Text("1,1".into()),
            )],
        )
        .unwrap();
        assert_ne!(
            connection::fingerprint(&s.doc, page),
            with,
            "designations count"
        );
    }

    #[test]
    fn a_bundle_continues_through_interruption_points() {
        // FLU-008: page 1 has X1, its entry angle and the bundle ending in interruption
        // point L1; page 2 has L1 again, the bundle and the exit angle to X2. The bundle is
        // thick on both pages and X1 and X2 are joined.
        let (mut s, page1, x1, _, a, _) = page();
        let root = s.doc.get(page1).unwrap().parent.unwrap();
        let mut p2 = Object::new(class::PAGE);
        p2.parent = Some(root);
        p2.props.insert_raw("page_name", 0, Value::Text("2".into()));
        let page2 = p2.id;
        s.commit_system("p2", vec![Change::Insert(p2)]).unwrap();
        let sym = crate::component::symbol(&s.doc, symbol_starter::NAME, 23).unwrap();
        let (x2, mut ch) = crate::component::place(
            &s.doc,
            page2,
            symbol_starter::NAME,
            &sym,
            VariantName::A,
            pt(100.0, 40.0),
            &Default::default(),
        )
        .unwrap();
        ch.push(Change::set(
            x2,
            Block::Device.key(),
            Value::Text("X2".into()),
        ));
        s.commit("x2", ch).unwrap();
        let b = connection::object_points(&s.doc, s.doc.get(x2).unwrap())
            .into_iter()
            .find(|p| p.direction == Direction::Up)
            .unwrap()
            .at;
        let y = 100.0;
        let entry = bundle_point(&mut s, page1, ANGLE, VariantName::A, pt(a.x, y), "1");
        let exit = bundle_point(&mut s, page2, ANGLE, VariantName::C, pt(b.x, y), "1");
        let ip = |s: &mut Session, page, at, variant| {
            let (_, ch) = crate::interruption::place(
                &s.doc,
                page,
                at,
                &crate::interruption::Placement {
                    variant,
                    name: vec![(Block::Device, "L1".into())],
                    description: String::new(),
                    sort_code: crate::interruption::DEFAULT_SORT,
                    star_source: false,
                },
            )
            .unwrap();
            s.commit("ip", ch).unwrap();
        };
        // Facing the entry's thick side (right) and the exit's (left).
        s.connections.auto = false;
        ip(&mut s, page1, pt(a.x + 60.0, y), VariantName::B);
        ip(&mut s, page2, pt(b.x - 60.0, y), VariantName::D);
        // FLU-008 acceptance: the continuation on page 2 is thick after the connections update.
        assert_eq!(thick_lines(&s.doc, page1).len(), 1);
        assert_eq!(thick_lines(&s.doc, page2).len(), 0);
        let ch = connection::update_stale(&s.doc, &Options::default());
        s.commit_system("update", ch).unwrap();
        assert_eq!(thick_lines(&s.doc, page1).len(), 1);
        assert_eq!(thick_lines(&s.doc, page2).len(), 1);
        assert_eq!(
            bundles(&s.doc, &BTreeSet::from([page1])),
            [vec![entry, exit]]
        );
        assert!(unpaired(&s.doc, &BTreeSet::from([page2])).is_empty());
        let pages = BTreeSet::from([page1]);
        let joined = connection::derive(&s.doc, &pages, &Options::default())
            .into_iter()
            .any(|w| {
                let ends = [w.source.function, w.target.function];
                ends.contains(&x1) && ends.contains(&x2) && w.pages.len() == 2
            });
        assert!(joined, "X1 and X2 through the bundle on two pages");
    }

    #[test]
    fn a_cables_colours_overwrite_the_bundle_designations() {
        // FLU-009: the connection through the bundle carries BK; overwriting puts BK at the
        // entry and the exit in place of 1.
        let (mut s, page, _, _, a, b) = page();
        let y = (a.y + b.y) / 2.0;
        let entry = bundle_point(&mut s, page, ANGLE, VariantName::A, pt(a.x, y), "1");
        let exit = bundle_point(&mut s, page, ANGLE, VariantName::C, pt(b.x, y), "1");
        let ch = connection::update_pages(&s.doc, &BTreeSet::from([page]), &Options::default());
        s.commit_system("u", ch).unwrap();
        let k: Vec<ObjectId> = connection::connections(&s.doc).map(|k| k.0.id).collect();
        assert_eq!(k.len(), 1);
        // A placed connection takes its colour from a definition point; set it on a copy.
        let mut doc = s.doc.clone();
        crate::compress::apply_to(
            &mut doc,
            &Change::set(
                k[0],
                crate::connection_data::COLOR_KEY,
                Value::Text("BK".into()),
            ),
        );
        let ch = overwrite_from(&doc, &k, Overwrite::Colors);
        assert_eq!(ch.len(), 2);
        for c in &ch {
            crate::compress::apply_to(&mut doc, c);
        }
        for id in [entry, exit] {
            assert_eq!(doc.get(id).unwrap().text(DESIGNATION_KEY), "BK");
        }
        assert!(
            overwrite_from(&doc, &k, Overwrite::Colors).is_empty(),
            "nothing left to change"
        );
        assert!(
            overwrite_from(&doc, &k, Overwrite::Numbers).is_empty(),
            "no designation"
        );
    }

    #[test]
    fn a_cable_drawn_across_the_thin_connections_takes_the_bundled_ones() {
        // FLU-010: a cable definition line across the thin connections before the entry
        // makes the connections through the bundle its conductors.
        let (mut s, page, _, _, a, b) = page();
        let y = (a.y + b.y) / 2.0;
        bundle_point(&mut s, page, ANGLE, VariantName::A, pt(a.x, y), "1");
        bundle_point(&mut s, page, ANGLE, VariantName::C, pt(b.x, y), "1");
        let c = crate::device_tag::Completion::default();
        let mid = (a.y + y) / 2.0;
        let (w1, mut ch) = crate::cable::new_line(
            &s.doc,
            page,
            pt(a.x - 10.0, mid),
            pt(a.x + 10.0, mid),
            false,
            &c,
        )
        .unwrap();
        ch.push(Change::set(
            w1,
            Block::Device.key(),
            Value::Text("W1".into()),
        ));
        s.commit("w", ch).unwrap();
        let ch = connection::update_pages(&s.doc, &BTreeSet::from([page]), &Options::default());
        s.commit_system("u", ch).unwrap();
        let cable = crate::cable::cable_of(&s.doc, w1, &c).unwrap();
        assert_eq!(
            cable.connections.len(),
            1,
            "the connection through the bundle"
        );
    }
}
