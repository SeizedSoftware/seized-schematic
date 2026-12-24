//! Control points the user adds on a nailboard or cable drawing (T14.24, ADR-0285; spec
//! HDOC-030): a place along a bundle, cable or wire that only the drawing knows. Whatever
//! can be done at a control point of the 3D document can be done at one: nails,
//! dimensions, moved and shrunk segments. It is stored as its path's segment and the length
//! along it, so it stays there when the path changes.

use seized_geom::Point;

use crate::command::Change;
use crate::harness_board_move::segment_near;
use crate::harness_doc as hd;
use crate::harness_drawing_layout::{
    USER_AT_KEY, USER_PATH_KEY, USER_POINT_CLASS, USER_SEGMENT_KEY,
};
use crate::harness_nailboard::{self as nb, Layout};
use crate::harness_paths as hpa;
use crate::harness_spot::Spot;
use crate::object::{Document, Object, ObjectId};
use crate::value::Value;

/// A place on a path of a drawing.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Place {
    pub path: ObjectId,
    /// Which of its segments, and how far along that segment, mm.
    pub segment: usize,
    pub at: f64,
    /// Where that is on the sheet.
    pub point: Point,
}

/// The place on the paths of `l` nearest to `p` (HDOC-030: coordinates are snapped onto the
/// path). None on a part of the drawing that is no path of its own, like the stretch between
/// a bundle and a wire's end.
pub fn place_near(doc: &Document, l: &Layout, p: Point) -> Option<Place> {
    let k = segment_near(l, None, p)?;
    let s = &l.segments[k];
    let path = doc.get(s.source)?;
    if !crate::harness_routing::routed(path).is_empty() {
        return None;
    }
    let r = l.run(s);
    let (a, b) = (r[r.len() - 2], r[r.len() - 1]);
    let (_, point) = seized_geom::segment_nearest(p, a, b);
    // The pieces of the path's segment in their order, walked from its start.
    let points = hpa::control_points(doc, path.id);
    let start = match s.index.checked_sub(1) {
        None => Spot::End(path.id, hpa::EndSide::A),
        Some(k) => Spot::At(points.get(k)?.id),
    };
    let mut node = l.node_of(start)?;
    let mut before = 0.0;
    for (j, piece) in l.segments.iter().enumerate() {
        if (piece.source, piece.index) != (s.source, s.index) {
            continue;
        }
        let forward = piece.a == node;
        if j == k {
            let along = (point - a).length() / (b - a).length().max(1e-9);
            let share = if forward { along } else { 1.0 - along };
            return Some(Place {
                path: path.id,
                segment: s.index,
                at: before + share * piece.length,
                point,
            });
        }
        before += piece.length;
        node = if forward { piece.b } else { piece.a };
    }
    None
}

/// Add control point (HDOC-030) to drawing `board` where its paths are nearest to `p`.
pub fn add(doc: &Document, board: &Object, p: Point) -> Result<(ObjectId, Change), String> {
    let l = nb::layout(doc, board);
    let place = place_near(doc, &l, p).ok_or("Pick a bundle, cable or wire")?;
    let path = doc.get(place.path).ok_or("The path is gone")?;
    if crate::harness_ribbon::is_ribbon(doc, path) {
        return Err("A ribbon cable takes no control points: its folds give its shape".into());
    }
    let count = all(doc, board.id).len();
    let mut o = Object::new(USER_POINT_CLASS);
    o.parent = Some(board.id);
    for (k, v) in [
        (hd::NAME_KEY, Value::Text(format!("P{}", count + 1))),
        (USER_PATH_KEY, Value::Text(place.path.to_string())),
        (USER_SEGMENT_KEY, Value::Int(place.segment as i64)),
        (USER_AT_KEY, Value::Dec(place.at)),
    ] {
        o.props.insert_raw(k, 0, v);
    }
    Ok((o.id, Change::Insert(o)))
}

/// The control points the user added to `board`.
pub fn all(doc: &Document, board: ObjectId) -> Vec<&Object> {
    doc.children(board)
        .filter(|o| o.class == USER_POINT_CLASS)
        .collect()
}

/// User point `o` slid along its path to where that is nearest to `p`.
pub(crate) fn slide(doc: &Document, l: &Layout, o: &Object, p: Point) -> Option<Vec<Change>> {
    let to = place_near(doc, l, p).filter(|x| x.path.to_string() == o.text(USER_PATH_KEY))?;
    Some(vec![
        Change::set(o.id, USER_SEGMENT_KEY, Value::Int(to.segment as i64)),
        Change::set(o.id, USER_AT_KEY, Value::Dec(to.at)),
    ])
}

/// Whether a stretch between points `a` and `b` of `l` may be shrunk (HDOC-046): two points
/// from the source must be neighbours, one of the user's own may lie anywhere in the same
/// part; the two ends of one path are none.
pub fn check_stretch(doc: &Document, l: &Layout, a: Spot, b: Spot) -> Result<(), String> {
    if let (Spot::End(p, _), Spot::End(q, _)) = (a, b)
        && p == q
    {
        return Err("The two ends of one path cannot be used together".into());
    }
    let own = |s: Spot| {
        doc.get(s.id())
            .is_some_and(|o| o.class != hpa::CONTROL_POINT_CLASS)
            && matches!(s, Spot::At(_))
    };
    if own(a) || own(b) {
        return Ok(());
    }
    let (Some(na), Some(nb_)) = (l.node_of(a), l.node_of(b)) else {
        return Err("The control points are not on this board".into());
    };
    let (_, way) = l
        .way(na, nb_)
        .ok_or("The control points lie in different parts")?;
    let between = way[1..way.len().max(2) - 1]
        .iter()
        .any(|n| l.spots(*n).iter().any(|s| !own(*s)));
    if between {
        return Err("Pick neighbouring control points, or one of your own".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::apply_raw;
    use crate::harness_project::DocKind;
    use crate::harness_sample as sample;

    fn settings() -> crate::settings::Settings {
        crate::settings::Settings::new(crate::settings::SettingsRegistry::standard())
    }

    #[test]
    fn a_point_lands_on_its_path_and_cuts_its_segment_at_true_length() {
        // HDOC-030: the coordinates are snapped onto the path, on both kinds of drawing.
        for kind in [DocKind::Nailboard, DocKind::CableDrawing] {
            let mut s = sample::build(Document::new());
            let (b, _) = s.drawing(kind, None, &settings());
            let l = nb::layout(&s.doc, s.doc.get(b).unwrap());
            let total: f64 = l.segments.iter().map(|x| x.length).sum();
            let k = (0..l.segments.len())
                .find(|k| l.segments[*k].source == s.bundles[0] && l.segments[*k].length > 50.0)
                .unwrap();
            let r = l.run(&l.segments[k]);
            let (p, q) = (r[r.len() - 2], r[r.len() - 1]);
            let want = p + (q - p) * 0.25;
            let up = seized_geom::pt(-(q.y - p.y), q.x - p.x) * (3.0 / (q - p).length());
            let (id, c) = add(&s.doc, s.doc.get(b).unwrap(), want + up).unwrap();
            apply_raw(&mut s.doc, vec![c]);
            let after = nb::layout(&s.doc, s.doc.get(b).unwrap());
            let sum: f64 = after.segments.iter().map(|x| x.length).sum();
            assert!((sum - total).abs() < 1e-6);
            assert_eq!(after.segments.len(), l.segments.len() + 1);
            let n = after.node_of(id).unwrap();
            let near = after
                .segments
                .iter()
                .filter(|x| x.a == n || x.b == n)
                .map(|x| x.length)
                .fold(f64::INFINITY, f64::min);
            assert!(
                (near - l.segments[k].length * 0.25).abs() < 1e-6,
                "{near} of {}",
                l.segments[k].length
            );
            if kind == DocKind::Nailboard {
                assert!(after.point(n).distance(want) < 1e-6);
            }
        }
    }
}
