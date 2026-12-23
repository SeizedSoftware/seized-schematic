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
use crate::harness_display::{self as hdi, DisplaySet};
use crate::harness_doc as hd;
use crate::harness_drawing::{SymbolPoint, shown_length, symbol_points};
use crate::harness_nailboard::{self as nb, Layout};
use crate::harness_paths::{self as hpa, End};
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
pub const LEG_LENGTH: f64 = 30.0;

/// What a board dimension measures to: a control point, or a custom dimension point of a
/// placed symbol (HPRT-043).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DimEnd {
    Control(ObjectId),
    Symbol { object: ObjectId, point: ObjectId },
}

impl std::fmt::Display for DimEnd {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            DimEnd::Control(cp) => write!(f, "{cp}"),
            DimEnd::Symbol { object, point } => write!(f, "{object}/{point}"),
        }
    }
}

impl DimEnd {
    fn parse(text: &str) -> Option<DimEnd> {
        match text.split_once('/') {
            Some((o, p)) => Some(DimEnd::Symbol {
                object: ObjectId::parse(o)?,
                point: ObjectId::parse(p)?,
            }),
            None => ObjectId::parse(text).map(DimEnd::Control),
        }
    }

    /// Its node, how far beyond it it counts, and where it is.
    fn on(self, l: &Layout, points: &[SymbolPoint]) -> Option<(usize, f64, Point)> {
        match self {
            DimEnd::Control(cp) => l.node_of(cp).map(|n| (n, 0.0, l.point(n))),
            DimEnd::Symbol { object, point } => points
                .iter()
                .find(|p| p.object == object && p.point == point)
                .map(|p| (p.node, p.length, p.at)),
        }
    }
}

/// The dimension's geometry and value between `a` and `b` in `l`.
fn measured(
    l: &Layout,
    points: &[SymbolPoint],
    a: DimEnd,
    b: DimEnd,
    offset: f64,
) -> Result<(Dim, f64), String> {
    let (Some((na, la, pa)), Some((nb_, lb, pb))) = (a.on(l, points), b.on(l, points)) else {
        return Err("The control points are not on this board".into());
    };
    let (way, _) = l
        .way(na, nb_)
        .ok_or("The control points lie in different parts")?;
    let len = way + la + lb;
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

/// Inner (HDOC-032: neighbouring control points, the value inside the bundle) or outer
/// dimension (two points of one part, set off by `offset`) of nailboard `board` between
/// `a` and `b`.
pub fn dimension(
    doc: &Document,
    board: &Object,
    a: DimEnd,
    b: DimEnd,
    inner: bool,
    offset: f64,
    settings: &crate::settings::Settings,
) -> Result<Vec<Change>, String> {
    if a == b {
        return Err("Pick two different control points".into());
    }
    let page = ObjectId::parse(board.text(nb::PAGE_KEY)).ok_or("The nailboard has no page")?;
    let l = nb::layout(doc, board);
    let set = hdi::active(doc, board);
    if inner {
        let node = |e: DimEnd| match e {
            DimEnd::Control(cp) => l.node_of(cp),
            DimEnd::Symbol { .. } => None,
        };
        let (na, nb_) = (node(a), node(b));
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
    let (dim, len) = measured(&l, &symbol_points(doc, board, &l), a, b, offset)?;
    let (_, c) = crate::dimension::new_dimension(page, dim, settings);
    let Change::Insert(mut o) = c else {
        unreachable!()
    };
    // HDOC-012: the set's look is that of inner, outer and plain dimensions.
    for (k, v) in hdi::style(&set, "dimension", &o.class) {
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
            DimEnd::parse(e.text(DIM_A_KEY)),
            DimEnd::parse(e.text(DIM_B_KEY)),
        ) else {
            continue;
        };
        let offset = e.get(DIM_OFFSET_KEY).and_then(Value::as_dec).unwrap_or(0.0);
        let Ok((dim, len)) = measured(l, &points, a, b, offset) else {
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
    board: ObjectId,
    pl: ObjectId,
    at: Point,
) -> Result<(ObjectId, Change), String> {
    let o = doc.get(pl).ok_or("The component is gone")?;
    if !hd::item_type(o).is_some_and(|t| t.is_special_component()) {
        return Err("Spider diagrams are for special components".into());
    }
    let mut s = Object::new(SPIDER_CLASS);
    s.parent = Some(board);
    s.props
        .insert_raw(SPIDER_OF_KEY, 0, Value::Text(pl.to_string()));
    s.props.insert_raw(SPIDER_AT_KEYS[0], 0, Value::Dec(at.x));
    s.props.insert_raw(SPIDER_AT_KEYS[1], 0, Value::Dec(at.y));
    s.props
        .insert_raw(SPIDER_LEG_KEY, 0, Value::Dec(LEG_LENGTH));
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

/// Spider `s`'s legs: the wire, the leg's end and its text.
pub fn legs(doc: &Document, s: &Object) -> Vec<(ObjectId, Point, String)> {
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
    let wires = wires_at(doc, document, pl);
    let n = wires.len().max(1) as f64;
    wires
        .into_iter()
        .enumerate()
        .map(|(k, (w, pin, name))| {
            let a = std::f64::consts::TAU * k as f64 / n;
            let end = Point::new(at.x + len * a.cos(), at.y + len * a.sin());
            let text = own.get(&w).cloned().unwrap_or(format!("{pin} {name}"));
            (w, end, text)
        })
        .collect()
}

/// The changes drawing the spider diagrams of `board` on `page` afresh: their old lines and
/// texts go, each leg a line from the centre with its text at the end.
pub fn draw_spiders(doc: &Document, board: &Object, page: ObjectId) -> Vec<Change> {
    let set = hdi::active(doc, board);
    let mut out = Vec::new();
    for s in spiders(doc, board.id) {
        let key = s.id.0.to_string();
        out.extend(
            crate::graphics::elements(doc, page)
                .into_iter()
                .filter(|e| e.text(nb::OF_KEY) == key)
                .map(|e| Change::Remove(e.id)),
        );
        let v = |k: &str| s.get(k).and_then(Value::as_dec).unwrap_or(0.0);
        let at = Point::new(v(SPIDER_AT_KEYS[0]), v(SPIDER_AT_KEYS[1]));
        let mut add = |c: Change| out.push(hdi::tagged(c, s.id, "spider", &set, []));
        for (_, end, text) in legs(doc, s) {
            add(crate::graphics::new_element(page, Shape::Line { a: at, b: end }).1);
            add(crate::text::new_text(
                page,
                end,
                [(
                    crate::text::CONTENT_KEY,
                    Value::MlText(MlText::single(Lang::new("en"), &text)),
                )],
            )
            .1);
        }
    }
    out
}

/// Remove spider diagram `s` with what it drew on `page`.
pub fn remove_spider(doc: &Document, page: ObjectId, s: ObjectId) -> Vec<Change> {
    let key = s.0.to_string();
    let mut out: Vec<Change> = crate::graphics::elements(doc, page)
        .into_iter()
        .filter(|e| e.text(nb::OF_KEY) == key)
        .map(|e| Change::Remove(e.id))
        .collect();
    out.push(Change::Remove(s));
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
    fn board() -> (Document, ObjectId, ObjectId, [ObjectId; 3], ObjectId) {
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
        let cps: Vec<ObjectId> = hpa::control_points(&doc, b).iter().map(|c| c.id).collect();
        let round_cp = hpa::control_points(&doc, round)[0].id;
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

    fn cp(id: ObjectId) -> DimEnd {
        DimEnd::Control(id)
    }

    #[test]
    fn two_control_points_joined_by_two_paths_show_the_shorter() {
        // T10.66 AC: two control points joined by two paths show the shorter length.
        let (mut doc, n, page, [p, q, round], _) = board();
        let cs = dimension(
            &doc,
            doc.get(n).unwrap(),
            cp(p),
            cp(q),
            false,
            15.0,
            &settings(),
        )
        .unwrap();
        apply_raw(&mut doc, cs);
        assert_eq!(value(&doc, page), "300");
        assert!(
            dimension(
                &doc,
                doc.get(n).unwrap(),
                cp(p),
                cp(p),
                false,
                15.0,
                &settings()
            )
            .is_err()
        );
        // An inner dimension needs neighbours; P and the detour's corner are, P and nothing
        // else on the far side is not.
        assert!(
            dimension(
                &doc,
                doc.get(n).unwrap(),
                cp(p),
                cp(round),
                true,
                0.0,
                &settings()
            )
            .is_ok()
        );
        // Update keeps the board dimension and measures it again.
        update(&mut doc, n);
        assert_eq!(value(&doc, page), "300");
    }

    #[test]
    fn a_spider_diagram_shows_a_changed_leg_text() {
        // T10.66 AC: a splice's spider diagram takes a changed leg text.
        let (mut doc, n, page, _, splice) = board();
        let (s, c) = new_spider(&doc, n, splice, Point::new(50.0, 50.0)).unwrap();
        apply_raw(&mut doc, vec![c]);
        let ls = legs(&doc, doc.get(s).unwrap());
        assert_eq!(ls.len(), 2);
        assert!(ls.iter().all(|(_, _, t)| t.starts_with("1 ")), "{ls:?}");
        let w = ls[0].0;
        let c = set_leg_text(doc.get(s).unwrap(), w, "to the dashboard");
        apply_raw(&mut doc, vec![c]);
        let ls = legs(&doc, doc.get(s).unwrap());
        assert_eq!(ls.iter().find(|l| l.0 == w).unwrap().2, "to the dashboard");
        update(&mut doc, n);
        let key = s.0.to_string();
        let drawn = crate::graphics::elements(&doc, page)
            .into_iter()
            .filter(|e| e.text(nb::OF_KEY) == key)
            .count();
        assert_eq!(drawn, 4, "a line and a text per leg");
        let cs = remove_spider(&doc, page, s);
        apply_raw(&mut doc, cs);
        assert!(
            !crate::graphics::elements(&doc, page)
                .iter()
                .any(|e| e.text(nb::OF_KEY) == key)
        );
        // Only special components take spider diagrams.
        let bundle = doc.get(splice).unwrap().parent.unwrap();
        assert!(new_spider(&doc, n, bundle, Point::new(0.0, 0.0)).is_err());
    }
}
