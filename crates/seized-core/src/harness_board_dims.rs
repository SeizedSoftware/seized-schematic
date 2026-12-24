//! Inner and outer dimensions and spider diagrams on nailboards (T10.66; spec HDOC-032,
//! HDOC-035).
//!
//! A board dimension measures the true length between two control points: the shortest
//! way through the board's segments, never the straight distance on the sheet. The value
//! is the dimension's manual value. Update moves its points to where the control points
//! now are and measures again; dimensions drawn with the plain dimension command are left
//! as they are.
//!
//! A spider diagram shows the wires on a special component, one leg each, with the pin
//! name and the wire name as the leg's text unless the user typed another.

use std::collections::BTreeMap;

use seized_geom::{Dim, DimKind, Point, Shape};

use crate::command::Change;
use crate::format::Choice;
use crate::harness_display::{self as hdi, DisplaySet};
use crate::harness_doc as hd;
use crate::harness_drawing::{SymbolPoint, shown_length, symbol_points};
use crate::harness_nailboard::{self as nb, Layout};
use crate::harness_paths::{self as hpa, End};
use crate::harness_spot::Spot;
use crate::object::{Document, Object, ObjectId};
use crate::value::{Lang, MlText, Value};

/// A board dimension's control points, and whether it is an inner one.
pub const DIM_A_KEY: &str = "harness_board.dim_a";
pub const DIM_B_KEY: &str = "harness_board.dim_b";
pub const DIM_INNER_KEY: &str = "harness_board.dim_inner";
/// How far an outer dimension stands off its points (mm).
pub const DIM_OFFSET_KEY: &str = "harness_board.dim_offset";

/// A spider diagram (HDOC-035).
pub const SPIDER_CLASS: &str = "harness_spider";
/// Its special component (a placement).
pub const SPIDER_OF_KEY: &str = "harness_spider.of";
pub const SPIDER_AT_KEYS: [&str; 2] = ["harness_spider.x", "harness_spider.y"];
pub const SPIDER_LEG_KEY: &str = "harness_spider.leg_length";
/// The legs' own texts: `wire-id text` per line.
pub const SPIDER_TEXTS_KEY: &str = "harness_spider.texts";
/// The legs whose ends were moved by hand: `wire-id dx dy` per line, from where they would be.
pub const SPIDER_ENDS_KEY: &str = "harness_spider.ends";
pub const LEG_LENGTH: f64 = 30.0;

/// Where `s` is in `l`: its node, how far beyond that it counts along the path, and the
/// point itself.
fn on(l: &Layout, points: &[SymbolPoint], s: Spot) -> Option<(usize, f64, Point)> {
    match s {
        Spot::Symbol { object, point } => points
            .iter()
            .find(|p| p.object == object && p.point == point)
            .map(|p| (p.node, p.length, p.at)),
        s => l.node_of(s).map(|n| (n, 0.0, l.point(n))),
    }
}

/// The dimension's geometry and value between `a` and `b` in `l`.
fn measured(
    l: &Layout,
    points: &[SymbolPoint],
    a: Spot,
    b: Spot,
    offset: f64,
    width: &dyn Fn(ObjectId) -> f64,
) -> Result<(Dim, f64), String> {
    let (Some((na, la, mut pa)), Some((nb_, lb, mut pb))) = (on(l, points, a), on(l, points, b))
    else {
        return Err("The control points are not on this board".into());
    };
    let (way, _) = l
        .way(na, nb_)
        .ok_or("The control points lie in different parts")?;
    let mut len = way + la + lb;
    // HDOC-032: from or to the edge of a part on the path, projected onto it. A cable
    // drawing's rows run to the right.
    let right = pb.x >= pa.x;
    for (s, p, outward) in [(a, &mut pa, !right), (b, &mut pb, right)] {
        let by = match s {
            Spot::Left(m) => -width(m) / 2.0,
            Spot::Right(m) => width(m) / 2.0,
            _ => continue,
        };
        p.x += by;
        len += if outward { by } else { -by };
    }
    Ok((
        Dim {
            kind: DimKind::Aligned,
            chain: Default::default(),
            points: vec![pa, pb],
            angle: (pb.y - pa.y).atan2(pb.x - pa.x).to_degrees(),
            offset,
            radius: 0.0,
            value_at: None,
        },
        len,
    ))
}

/// Where dimensions of `board` can begin and end besides its control points, on its sheet: the
/// symbols' own dimension points (HPRT-043), and on a cable drawing the left and right edges
/// of the ties, clips, labels and special components (HDOC-032).
pub fn edges(doc: &Document, board: &Object) -> Vec<(Spot, Point)> {
    let l = nb::layout(doc, board);
    let points = symbol_points(doc, board, &l).into_iter().map(|p| {
        let (object, point) = (p.object, p.point);
        (Spot::Symbol { object, point }, p.at)
    });
    if !nb::is_cable_drawing(board) {
        return points.collect();
    }
    let set = hdi::active(doc, board);
    l.marks
        .iter()
        .flat_map(|(m, n)| {
            let at = l.point(*n);
            let half = Point::new(crate::harness_drawing::mark_width(doc, *m, &set) / 2.0, 0.0);
            [(Spot::Left(*m), at - half), (Spot::Right(*m), at + half)]
        })
        .chain(points)
        .collect()
}

/// Inner (HDOC-032: neighbouring control points, the value inside the bundle) or outer
/// dimension (two points of one part, set off by `offset`) of nailboard `board` between
/// `a` and `b`.
pub fn dimension(
    doc: &Document,
    board: &Object,
    a: Spot,
    b: Spot,
    inner: bool,
    offset: f64,
    settings: &crate::settings::Settings,
) -> Result<Vec<Change>, String> {
    if inner && nb::is_cable_drawing(board) {
        return Err("Inner dimensions are for nailboards".into());
    }
    if a == b {
        return Err("Pick two different control points".into());
    }
    let page = ObjectId::parse(board.text(nb::PAGE_KEY)).ok_or("The nailboard has no page")?;
    let l = nb::layout(doc, board);
    let set = hdi::active(doc, board);
    if inner {
        let (na, nb_) = (l.node_of(a), l.node_of(b));
        if !l
            .segments
            .iter()
            .map(|s| [Some(s.a), Some(s.b)])
            .any(|s| s == [na, nb_] || s == [nb_, na])
        {
            return Err("An inner dimension needs neighbouring control points".into());
        }
    }
    let offset = if inner { 0.0 } else { offset };
    let (dim, len) = measured(&l, &symbol_points(doc, board, &l), a, b, offset, &|m| {
        crate::harness_drawing::mark_width(doc, m, &set)
    })?;
    let (_, c) = crate::dimension::new_dimension(page, dim, settings);
    let Change::Insert(mut o) = c else {
        unreachable!()
    };
    // HDOC-012: the set's look is that of inner, outer and plain dimensions.
    for (k, v) in hdi::style(&set, "dimension", &o.class) {
        o.props.insert_raw(k, 0, v);
    }
    // HDOC-072: what the project says of the dimensions drawn by hand goes before it.
    for (k, v) in crate::harness_project_prefs::dimension_look(settings) {
        o.props.insert_raw(k, 0, v);
    }
    for (k, v) in [
        (DIM_A_KEY, Value::Text(a.to_string())),
        (DIM_B_KEY, Value::Text(b.to_string())),
        (DIM_INNER_KEY, Value::Bool(inner)),
        (DIM_OFFSET_KEY, Value::Dec(offset)),
        (crate::dimension::AUTOMATIC_KEY, Value::Bool(false)),
        (
            crate::dimension::MANUAL_KEY,
            Value::Text(shown_length(&set, len)),
        ),
        (crate::dimension::IN_LINE_KEY, Value::Bool(inner)),
    ] {
        o.props.insert_raw(k, 0, v);
    }
    Ok(vec![Change::Insert(o)])
}

/// The changes refreshing the board dimensions of `page` from layout `l` (HDOC-050): their
/// points where the control points are now, their values measured again. One whose points
/// left the board stays as it was.
pub fn refresh_dimensions(
    doc: &Document,
    board: &Object,
    page: ObjectId,
    l: &Layout,
    set: &DisplaySet,
) -> Vec<Change> {
    let points = symbol_points(doc, board, l);
    let mut out = Vec::new();
    for e in crate::graphics::elements(doc, page) {
        let (Some(a), Some(b)) = (
            Spot::parse(e.text(DIM_A_KEY)),
            Spot::parse(e.text(DIM_B_KEY)),
        ) else {
            continue;
        };
        let offset = e.get(DIM_OFFSET_KEY).and_then(Value::as_dec).unwrap_or(0.0);
        let Ok((dim, len)) = measured(l, &points, a, b, offset, &|m| {
            crate::harness_drawing::mark_width(doc, m, set)
        }) else {
            continue;
        };
        out.push(crate::graphics::set_shape(e.id, Shape::Dimension(dim)));
        out.push(Change::set(
            e.id,
            crate::dimension::MANUAL_KEY,
            Value::Text(shown_length(set, len)),
        ));
    }
    out
}

/// The wires on placement `pl` of `document`: the wire, its pin's name and its own name.
pub fn wires_at(
    doc: &Document,
    document: ObjectId,
    pl: ObjectId,
) -> Vec<(ObjectId, String, String)> {
    let mut out = Vec::new();
    for w in doc
        .children(document)
        .filter(|o| o.class == hd::PATH_CLASS && o.text(hd::PATH_KIND_KEY) == "wire")
    {
        for side in [hpa::EndSide::A, hpa::EndSide::B] {
            if let End::Pin { placement, pin } = hpa::end(w, side)
                && placement == pl
            {
                let pin = doc
                    .get(pin)
                    .map(|p| p.text(crate::harness_pins::DESIGNATION_KEY).to_string())
                    .unwrap_or_default();
                out.push((w.id, pin, w.text(hd::NAME_KEY).to_string()));
            }
        }
    }
    out
}

/// A spider diagram's own leg texts.
pub fn leg_texts(s: &Object) -> BTreeMap<ObjectId, String> {
    s.text(SPIDER_TEXTS_KEY)
        .lines()
        .filter_map(|l| {
            let (id, t) = l.split_once(' ')?;
            Some((ObjectId::parse(id)?, t.to_string()))
        })
        .collect()
}

/// A new spider diagram of nailboard `board` for special component `pl`, centred at `at`
/// (HDOC-035).
pub fn new_spider(
    doc: &Document,
    board: &Object,
    pl: ObjectId,
    at: Point,
) -> Result<(ObjectId, Change), String> {
    let o = doc.get(pl).ok_or("The component is gone")?;
    if !hd::item_type(o).is_some_and(|t| t.is_special_component()) {
        return Err("Spider diagrams are for special components".into());
    }
    let mut s = Object::new(SPIDER_CLASS);
    s.parent = Some(board.id);
    s.props
        .insert_raw(SPIDER_OF_KEY, 0, Value::Text(pl.to_string()));
    s.props.insert_raw(SPIDER_AT_KEYS[0], 0, Value::Dec(at.x));
    s.props.insert_raw(SPIDER_AT_KEYS[1], 0, Value::Dec(at.y));
    let leg = hdi::active(doc, board).number("special.leg_length");
    s.props.insert_raw(SPIDER_LEG_KEY, 0, Value::Dec(leg));
    Ok((s.id, Change::Insert(s)))
}

/// Leg text (HDOC-035): wire `w`'s leg on spider `s` shows `text`; empty brings back the
/// pin and wire name.
pub fn set_leg_text(s: &Object, w: ObjectId, text: &str) -> Change {
    let mut t = leg_texts(s);
    if text.trim().is_empty() {
        t.remove(&w);
    } else {
        t.insert(w, text.trim().replace('\n', " "));
    }
    let lines: Vec<String> = t.iter().map(|(k, v)| format!("{} {v}", k.0)).collect();
    Change::set(s.id, SPIDER_TEXTS_KEY, Value::Text(lines.join("\n")))
}

/// How far spider `s`'s leg ends were moved.
fn leg_ends(s: &Object) -> BTreeMap<ObjectId, Point> {
    s.text(SPIDER_ENDS_KEY)
        .lines()
        .filter_map(|l| {
            let v: Vec<&str> = l.split(' ').collect();
            let [w, x, y] = v[..] else { return None };
            Some((
                ObjectId::parse(w)?,
                Point::new(x.parse().ok()?, y.parse().ok()?),
            ))
        })
        .collect()
}

/// The end of the leg whose text is element `e` moved by `by` (HDOC-035: end handles).
pub(crate) fn move_leg(
    doc: &Document,
    s: &Object,
    e: &Object,
    by: Point,
    set: &DisplaySet,
) -> Option<Change> {
    let at = crate::graphics::shape_of(e)?.bounds().min;
    let (w, ..) = legs(doc, s, set)
        .into_iter()
        .min_by(|a, b| a.1.distance(at).total_cmp(&b.1.distance(at)))?;
    let mut ends = leg_ends(s);
    let had = ends.entry(w).or_insert(Point::new(0.0, 0.0));
    *had = *had + by;
    let lines: Vec<String> = ends
        .iter()
        .map(|(w, p)| format!("{w} {} {}", p.x, p.y))
        .collect();
    Some(Change::set(
        s.id,
        SPIDER_ENDS_KEY,
        Value::Text(lines.join("\n")),
    ))
}

/// Spider diagram `s` moved or scaled by `t` (HDOC-035: centre handle).
pub(crate) fn transform_spider(s: &Object, t: &seized_geom::Transform) -> Vec<Change> {
    let v = |k: &str| s.get(k).and_then(Value::as_dec).unwrap_or(0.0);
    let at = t.apply(Point::new(v(SPIDER_AT_KEYS[0]), v(SPIDER_AT_KEYS[1])));
    let leg = s
        .get(SPIDER_LEG_KEY)
        .and_then(Value::as_dec)
        .unwrap_or(LEG_LENGTH);
    vec![
        Change::set(s.id, SPIDER_AT_KEYS[0], Value::Dec(at.x)),
        Change::set(s.id, SPIDER_AT_KEYS[1], Value::Dec(at.y)),
        Change::set(s.id, SPIDER_LEG_KEY, Value::Dec(leg * t.scale_factor())),
    ]
}

/// Spider `s`'s legs: the wire, the leg's end and its text.
pub fn legs(doc: &Document, s: &Object, set: &DisplaySet) -> Vec<(ObjectId, Point, String)> {
    let Some(pl) = ObjectId::parse(s.text(SPIDER_OF_KEY)) else {
        return Vec::new();
    };
    let Some(document) = doc.get(pl).and_then(|o| o.parent) else {
        return Vec::new();
    };
    let v = |k: &str| s.get(k).and_then(Value::as_dec).unwrap_or(0.0);
    let at = Point::new(v(SPIDER_AT_KEYS[0]), v(SPIDER_AT_KEYS[1]));
    let len = s
        .get(SPIDER_LEG_KEY)
        .and_then(Value::as_dec)
        .unwrap_or(LEG_LENGTH);
    let own = leg_texts(s);
    let ends = leg_ends(s);
    let wires = wires_at(doc, document, pl);
    let n = wires.len().max(1) as f64;
    wires
        .into_iter()
        .enumerate()
        .map(|(k, (w, pin, name))| {
            let a = std::f64::consts::TAU * k as f64 / n;
            let by = ends.get(&w).copied().unwrap_or(Point::new(0.0, 0.0));
            let end = Point::new(at.x + len * a.cos(), at.y + len * a.sin()) + by;
            let text = own.get(&w).cloned().unwrap_or_else(|| {
                match set.text("special.leg_text").as_str() {
                    "Pin" => pin,
                    "Wire" => name,
                    "Color" => doc
                        .get(w)
                        .map(|o| o.text(hpa::COLOR_KEY).to_string())
                        .unwrap_or_default(),
                    _ => format!("{pin} {name}").trim().to_string(),
                }
            });
            (w, end, text)
        })
        .collect()
}

/// The spider diagrams of `board` drawn on `page` laid out as `l`, each leg a line from the
/// centre with its text at the end; with the display configuration's switch on, one is made
/// beside each special component that has none (HDOC-013).
pub(crate) fn draw_spiders(
    doc: &Document,
    board: &Object,
    page: ObjectId,
    l: &Layout,
) -> Vec<Change> {
    let set = hdi::active(doc, board);
    let mut out = Vec::new();
    let mut all: Vec<Object> = spiders(doc, board.id).into_iter().cloned().collect();
    if set.flag("special.diagram") {
        let leg = set.number("special.leg_length");
        for (m, n) in &l.marks {
            let key = m.to_string();
            if all.iter().any(|s| s.text(SPIDER_OF_KEY) == key) {
                continue;
            }
            let at = l.point(*n) + Point::new(0.0, -2.0 * leg);
            if let Ok((_, Change::Insert(s))) = new_spider(doc, board, *m, at) {
                all.push(s.clone());
                out.push(Change::Insert(s));
            }
        }
    }
    let (font, color) = (
        set.number("special.leg_font").round() as i64,
        set.color("special.diagram_color"),
    );
    for s in &all {
        let v = |k: &str| s.get(k).and_then(Value::as_dec).unwrap_or(0.0);
        let at = Point::new(v(SPIDER_AT_KEYS[0]), v(SPIDER_AT_KEYS[1]));
        for (_, end, text) in legs(doc, s, &set) {
            let line = crate::graphics::new_element(page, Shape::Line { a: at, b: end }).1;
            out.push(hdi::tagged(line, s.id, "spider", &set, []));
            // The text goes on outwards from its leg.
            let side = if end.x < at.x - 1e-6 {
                crate::text::Alignment::MiddleRight
            } else {
                crate::text::Alignment::MiddleLeft
            };
            let content = Value::MlText(MlText::single(Lang::new("en"), &text));
            let text = crate::text::new_text(page, end, [(crate::text::CONTENT_KEY, content)]).1;
            let own = [
                (crate::text::ALIGNMENT_KEY, Value::Int(side.code())),
                (crate::text::FONT_KEY, Value::Int(font)),
                (crate::format::COLOR_KEY, Value::Int(color)),
            ];
            out.push(hdi::tagged(text, s.id, "spider", &set, own));
        }
    }
    out
}

/// The spider diagrams of `board`.
pub fn spiders(doc: &Document, board: ObjectId) -> Vec<&Object> {
    doc.children(board)
        .filter(|o| o.class == SPIDER_CLASS)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::apply_raw;
    use crate::harness_groups as hg;
    use crate::harness_library::ItemType;
    use crate::harness_nailboard::tests::document;
    use crate::harness_paths::{Draft, PathKind};
    use crate::harness_project::DocKind;
    use seized_geom::harness_path::Interpolation;

    fn settings() -> crate::settings::Settings {
        crate::settings::Settings::new(crate::settings::SettingsRegistry::standard())
    }

    fn path(
        doc: &mut Document,
        ws: ObjectId,
        kind: PathKind,
        start: End,
        pts: Vec<[f64; 3]>,
        end: End,
    ) -> ObjectId {
        let mut d = Draft::new(kind, Interpolation::RoundedCorners);
        d.start = Some(start);
        d.points = pts;
        let (p, cs) = hpa::finish(doc, ws, &d, end, None).unwrap();
        apply_raw(doc, cs);
        p
    }

    /// A workspace harness: a bundle through P (500, 0) and Q (500, 300), 300 mm apart, and a
    /// second bundle from P round by (900, 0) to Q, 900 mm; splice S1 with two wires to S2. Its
    /// nailboard, updated.
    fn board() -> (Document, ObjectId, ObjectId, [Spot; 3], ObjectId) {
        let mut doc = Document::new();
        let root = Object::new(crate::props::class::PROJECT);
        let rid = root.id;
        let mut store = Object::new(crate::parts::DATABASE_CLASS);
        store.parent = Some(rid);
        let mut sp = Object::new(crate::parts::CLASS);
        sp.parent = Some(store.id);
        sp.props
            .insert_raw(crate::parts::NUMBER_KEY, 0, Value::Text("SP".into()));
        sp.props.insert_raw(
            crate::harness_library::TYPE_KEY,
            0,
            Value::Text(ItemType::Splice.key().into()),
        );
        let mut pin = Object::new(crate::harness_pins::PIN_CLASS);
        pin.parent = Some(sp.id);
        pin.props.insert_raw(
            crate::harness_pins::DESIGNATION_KEY,
            0,
            Value::Text("1".into()),
        );
        let pin_id = pin.id;
        for o in [root, store, sp, pin] {
            doc.insert(o);
        }
        let ws = document(&mut doc, DocKind::Workspace);
        let (h, c) = hg::create(&doc, ws, None).unwrap();
        apply_raw(&mut doc, vec![c]);
        let b = path(
            &mut doc,
            ws,
            PathKind::Bundle,
            End::Free([0.0; 3]),
            vec![[500.0, 0.0, 0.0], [500.0, 300.0, 0.0]],
            End::Free([700.0, 300.0, 0.0]),
        );
        let round = path(
            &mut doc,
            ws,
            PathKind::Bundle,
            End::Free([500.0, 0.0, 0.0]),
            vec![[900.0, 0.0, 0.0]],
            End::Free([500.0, 300.0, 0.0]),
        );
        let (splice, c) = hd::new_placement(ws, "SP", "", ItemType::Splice, "S1", [0.0, 0.0, 0.0]);
        let (far, c2) = hd::new_placement(ws, "SP", "", ItemType::Splice, "S2", [-100.0, 0.0, 0.0]);
        apply_raw(&mut doc, vec![c, c2]);
        for y in [50.0, -50.0] {
            path(
                &mut doc,
                ws,
                PathKind::Wire,
                End::Pin {
                    placement: splice,
                    pin: pin_id,
                },
                vec![[-50.0, y, 0.0]],
                End::Pin {
                    placement: far,
                    pin: pin_id,
                },
            );
        }
        for p in [b, round] {
            let cs = hg::assign(&doc, ws, p, Some(h), false);
            apply_raw(&mut doc, cs);
        }
        let n = document(&mut doc, DocKind::Nailboard);
        let mut page = Object::new(crate::props::class::PAGE);
        page.parent = Some(rid);
        let pid = page.id;
        doc.insert(page);
        let c = nb::set_sources(
            &doc,
            doc.get(n).unwrap(),
            &[nb::Source {
                document: ws,
                harness: h,
            }],
        )
        .unwrap();
        apply_raw(
            &mut doc,
            vec![
                c,
                Change::set(n, nb::PAGE_KEY, Value::Text(pid.0.to_string())),
            ],
        );
        update(&mut doc, n);
        let cps: Vec<Spot> = hpa::control_points(&doc, b)
            .iter()
            .map(|c| c.id.into())
            .collect();
        let round_cp = hpa::control_points(&doc, round)[0].id.into();
        (doc, n, pid, [cps[0], cps[1], round_cp], splice)
    }

    fn update(doc: &mut Document, n: ObjectId) {
        let cs = nb::update(doc, doc.get(n).unwrap(), &settings(), 0).unwrap();
        apply_raw(doc, cs);
    }

    fn value(doc: &Document, page: ObjectId) -> String {
        crate::graphics::elements(doc, page)
            .into_iter()
            .find(|e| !e.text(DIM_A_KEY).is_empty())
            .map(|e| e.text(crate::dimension::MANUAL_KEY).to_string())
            .unwrap()
    }

    #[test]
    fn two_control_points_joined_by_two_paths_show_the_shorter() {
        // T10.66 AC: two control points joined by two paths show the shorter length.
        let (mut doc, n, page, [p, q, round], _) = board();
        let cs = dimension(&doc, doc.get(n).unwrap(), p, q, false, 15.0, &settings()).unwrap();
        apply_raw(&mut doc, cs);
        assert_eq!(value(&doc, page), "300");
        assert!(dimension(&doc, doc.get(n).unwrap(), p, p, false, 15.0, &settings()).is_err());
        // An inner dimension needs neighbours; P and the detour's corner are, P and nothing
        // else on the far side is not.
        assert!(dimension(&doc, doc.get(n).unwrap(), p, round, true, 0.0, &settings()).is_ok());
        // Update keeps the board dimension and measures it again.
        update(&mut doc, n);
        assert_eq!(value(&doc, page), "300");
    }

    #[test]
    fn a_spider_diagram_shows_a_changed_leg_text() {
        // T10.66 AC: a splice's spider diagram takes a changed leg text.
        let (mut doc, n, page, _, splice) = board();
        let set = hdi::active(&doc, doc.get(n).unwrap());
        let (s, c) = new_spider(&doc, doc.get(n).unwrap(), splice, Point::new(50.0, 50.0)).unwrap();
        apply_raw(&mut doc, vec![c]);
        let ls = legs(&doc, doc.get(s).unwrap(), &set);
        assert_eq!(ls.len(), 2);
        assert!(ls.iter().all(|(_, _, t)| t.starts_with("1 ")), "{ls:?}");
        let w = ls[0].0;
        let c = set_leg_text(doc.get(s).unwrap(), w, "to the dashboard");
        apply_raw(&mut doc, vec![c]);
        let ls = legs(&doc, doc.get(s).unwrap(), &set);
        assert_eq!(ls.iter().find(|l| l.0 == w).unwrap().2, "to the dashboard");
        update(&mut doc, n);
        let key = s.0.to_string();
        let drawn = crate::graphics::elements(&doc, page)
            .into_iter()
            .filter(|e| e.text(nb::OF_KEY) == key)
            .count();
        assert_eq!(drawn, 4, "a line and a text per leg");
        let cs = crate::harness_board::remove_own(&doc, page, s);
        apply_raw(&mut doc, cs);
        assert!(
            !crate::graphics::elements(&doc, page)
                .iter()
                .any(|e| e.text(nb::OF_KEY) == key)
        );
        // Only special components take spider diagrams.
        let bundle = doc.get(splice).unwrap().parent.unwrap();
        assert!(new_spider(&doc, doc.get(n).unwrap(), bundle, Point::new(0.0, 0.0)).is_err());
    }
}
