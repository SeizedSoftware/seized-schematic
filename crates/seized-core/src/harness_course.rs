//! Where the paths of a 3D document really run (HPRJ-052, HWS-003, HWS-025 … HWS-027,
//! HDOC-073): a routed path follows the organizers it is routed through. What is in a bundle
//! or a cable is hidden by it, unless the bundle shows its true content; what is in a twist
//! winds round its middle; what is in a cable tray or duct lies side by side from the wall its
//! routing direction names. Derived whenever it is drawn, so that taking a conductor out, or
//! switching the electrical configuration, closes the gap it leaves.

use std::collections::BTreeMap;

use seized_geom::harness_path::ControlPoint;
use seized_geom::view3d::{self, Vec3, v3};

use crate::harness_doc as hd;
use crate::harness_doc_exchange::{drawn_diameter, shortened};
use crate::harness_paths::{self as hpa, PathKind};
use crate::harness_routing::{self as hr, Segment};
use crate::harness_trays::{self as ct, Direction};
use crate::object::{Document, Object, ObjectId};
use crate::value::Value;

/// How many of a routed path's own control points lie before its organizers; the others lie
/// behind them. Without it a routed path has no points of its own: those it was drawn with
/// wait until it is unrouted.
pub const LEAD_KEY: &str = "harness_path.lead_points";

/// A twist whose factor says nothing of its pitch turns once in this many diameters.
const PITCH: f64 = 12.0;
/// Points to a turn, and at most to a twist.
const TURN: f64 = 12.0;
const MOST_POINTS: f64 = 4000.0;

/// A path as it is seen.
#[derive(Debug, Clone, PartialEq)]
pub struct Drawn {
    pub path: ObjectId,
    /// The bundle or twist it is seen in, which has no body of its own then.
    pub within: Option<ObjectId>,
    pub line: Vec<Vec3>,
}

/// The control points a routed path has before its organizers and behind them.
pub fn leads(doc: &Document, o: &Object) -> [Vec<ControlPoint>; 2] {
    let mut points = hpa::points(doc, o);
    let whole = points.len();
    let Some(before) = o.get(LEAD_KEY).and_then(Value::as_int) else {
        // Only its ends.
        return match whole {
            0 | 1 => [points, Vec::new()],
            _ => [vec![points[0]], vec![points[whole - 1]]],
        };
    };
    let k = (before.max(0) as usize + 1).min(whole);
    let behind = points.split_off(k);
    [points, behind]
}

/// The points organizer `o`'s segments lie between. A level of a cable is one segment from end
/// to end, whatever points of its own it has beside the level above it.
pub(crate) fn stops(doc: &Document, o: &Object) -> Vec<Vec3> {
    let mut points: Vec<Vec3> = hpa::points(doc, o).iter().map(|p| p.at).collect();
    if level(o) && points.len() > 2 {
        points.drain(1..points.len() - 1);
    }
    points
}

/// The ends of segment `index` of organizer `o`: between two of its points, or a leading
/// part's way.
pub(crate) fn segment_ends(doc: &Document, o: &Object, index: usize) -> Option<[Vec3; 2]> {
    if crate::harness_leading::kind(o).is_some() {
        let way = crate::harness_leading::ways(doc, o)
            .into_iter()
            .nth(index)?;
        return Some([*way.first()?, *way.last()?]);
    }
    let points = stops(doc, o);
    Some([*points.get(index)?, *points.get(index + 1)?])
}

/// Every segment of organizer `o` with its ends.
pub(crate) fn segments(doc: &Document, o: &Object) -> Vec<(Segment, [Vec3; 2])> {
    let organizer = o.id;
    (0..)
        .map_while(|index| Some((Segment { organizer, index }, segment_ends(doc, o, index)?)))
        .collect()
}

/// Whether `o` is a level of a cable, laid through the level above it.
pub(crate) fn level(o: &Object) -> bool {
    !o.text(crate::harness_cable_place::CABLE_KEY).is_empty() && !hr::routed(o).is_empty()
}

/// A path's way through a segment of an organizer.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Run {
    pub segment: Segment,
    /// Where it comes in and goes out, on the organizer's own line.
    pub from: Vec3,
    pub to: Vec3,
    /// Run from the segment's end to its start.
    pub back: bool,
    /// Not the whole segment: in or out between a cable duct's fingers.
    pub part: bool,
}

/// How far along `a` to `b` the place nearest to `p` is, 0 to 1.
fn along(a: Vec3, b: Vec3, p: Vec3) -> f64 {
    let d = b - a;
    let l = d.dot(d);
    if l < 1e-12 {
        return 0.0;
    }
    ((p - a).dot(d) / l).clamp(0.0, 1.0)
}

/// The segments path `o` runs through: each entered at the end nearer to where the path is.
/// Into and out of a duct with fingers it goes at the nearest slot (HWS-027).
pub fn runs(doc: &Document, o: &Object) -> Vec<Run> {
    let [before, behind] = leads(doc, o);
    let Some(mut at) = before.last().map(|p| p.at) else {
        return Vec::new();
    };
    // Each segment with its ends, and whether it is open along its length.
    let ways: Vec<(Segment, [Vec3; 2], bool)> = hr::routed(o)
        .into_iter()
        .filter_map(|s| {
            let org = doc.get(s.organizer)?;
            let ends = segment_ends(doc, org, s.index)?;
            let open = crate::harness_ducts::is_duct(org) && !crate::harness_ducts::solid(doc, org);
            Some((s, ends, open))
        })
        .collect();
    let mut out = Vec::new();
    for (k, (segment, [a, b], open)) in ways.iter().enumerate() {
        let (segment, a, b) = (*segment, *a, *b);
        if !open {
            let back = (b - at).length() < (a - at).length();
            let (from, to) = if back { (b, a) } else { (a, b) };
            at = to;
            out.push(Run {
                segment,
                from,
                to,
                back,
                part: false,
            });
            continue;
        }
        let on = |t: f64| a + (b - a) * t;
        // Out where the way goes on from: the nearest place of what comes next.
        let next = match ways.get(k + 1) {
            Some((_, [c, d], next_open)) => {
                let off = |p: &Vec3| (on(along(a, b, *p)) - *p).length();
                let mut places = vec![*c, *d];
                if *next_open {
                    places.extend([a, b].map(|p| *c + (*d - *c) * along(*c, *d, p)));
                }
                places.into_iter().min_by(|p, q| off(p).total_cmp(&off(q)))
            }
            None => behind.first().map(|p| p.at),
        };
        let t = [along(a, b, at), along(a, b, next.unwrap_or(b))];
        let (from, to) = (on(t[0]), on(t[1]));
        at = to;
        out.push(Run {
            segment,
            from,
            to,
            back: t[1] < t[0],
            part: t[0].min(t[1]) > 1e-9 || t[0].max(t[1]) < 1.0 - 1e-9,
        });
    }
    out
}

/// The organizers' lines, each worked out once.
struct Lines<'a> {
    doc: &'a Document,
    known: BTreeMap<ObjectId, Vec<Vec3>>,
}

impl Lines<'_> {
    /// Path `o`'s middle line through its organizers' middles.
    fn course(&mut self, o: &Object) -> Vec<Vec3> {
        if let Some(line) = self.known.get(&o.id) {
            return line.clone();
        }
        // Paths that run through each other would never end.
        self.known.insert(o.id, Vec::new());
        let line = if hr::routed(o).is_empty() {
            hpa::evaluate(self.doc, o).polyline
        } else {
            self.stretches(o, &mut |_, line| line.to_vec())
                .into_iter()
                .flat_map(|(_, line)| line)
                .collect()
        };
        let line = crate::harness_doc_exchange::sheath_line(self.doc, o, line);
        self.known.insert(o.id, line.clone());
        line
    }

    /// Routed path `o` in stretches: its ends' own, and one for each organizer it passes,
    /// where `lay` puts it beside the organizer's line.
    fn stretches(
        &mut self,
        o: &Object,
        lay: &mut dyn FnMut(ObjectId, &[Vec3]) -> Vec<Vec3>,
    ) -> Vec<(Option<ObjectId>, Vec<Vec3>)> {
        let [before, behind] = leads(self.doc, o);
        let own = |points: &[ControlPoint]| hpa::evaluate_through(o, points).polyline;
        let mut out = vec![(None, own(&before))];
        for run in runs(self.doc, o) {
            let s = run.segment;
            let Some(org) = self.doc.get(s.organizer) else {
                continue;
            };
            let leading = crate::harness_leading::kind(org).is_some();
            let line = if leading {
                let ways = crate::harness_leading::ways(self.doc, org);
                ways.into_iter().nth(s.index).unwrap_or_default()
            } else {
                self.course(org)
            };
            if line.is_empty() {
                continue;
            }
            let mut piece = if leading {
                lay(org.id, &line)
            } else if run.part {
                // A duct is straight: its part between the two places, in its own direction.
                let whole = line[line.len() - 1] - line[0];
                let mut ends = [run.from, run.to];
                if run.back {
                    ends.reverse();
                }
                if (ends[1] - ends[0]).length() < 1e-9 {
                    ends[1] = ends[0] + whole.normalized() * 1e-3;
                }
                lay(org.id, &ends)
            } else {
                let laid = lay(org.id, &line);
                let at = joints(self.doc, org, &line);
                laid[at[s.index]..=at[s.index + 1]].to_vec()
            };
            if run.back {
                piece.reverse();
            }
            match out.last_mut() {
                Some((Some(last), line)) if *last == org.id => line.extend(piece),
                _ => out.push((Some(org.id), piece)),
            }
        }
        out.push((None, own(&behind)));
        out
    }
}

/// The places along `line` nearest to organizer `o`'s own points: where its segments meet.
fn joints(doc: &Document, o: &Object, line: &[Vec3]) -> Vec<usize> {
    let points = stops(doc, o);
    let last = points.len().saturating_sub(1);
    let mut from = 0;
    points
        .iter()
        .enumerate()
        .map(|(n, p)| {
            let far = |k: &usize| (line[*k] - *p).length();
            // In the line's order, also where it comes back to a place it was at before.
            let k = match n {
                0 => 0,
                n if n == last => line.len() - 1,
                _ => (from..line.len())
                    .min_by(|a, b| far(a).total_cmp(&far(b)))
                    .unwrap_or(from),
            };
            from = k;
            k
        })
        .collect()
}

/// The middle line of path `o` through its organizers.
pub fn course(doc: &Document, o: &Object) -> Vec<Vec3> {
    let known = BTreeMap::new();
    Lines { doc, known }.course(o)
}

/// Where segment `index` of organizer `o` runs.
pub fn segment(doc: &Document, o: &Object, index: usize) -> Option<Vec<Vec3>> {
    if crate::harness_leading::kind(o).is_some() {
        return crate::harness_leading::ways(doc, o).into_iter().nth(index);
    }
    let line = course(doc, o);
    let at = (!line.is_empty()).then(|| joints(doc, o, &line))?;
    Some(line[*at.get(index)?..=*at.get(index + 1)?].to_vec())
}

/// Circles of diameters `d` in a channel `width` by `height`, their middles across it from
/// its middle and up from its bottom: in rows along the wall `direction` names, thickest
/// first, from the corner it names or outwards from that wall's middle.
pub fn channel_places(d: &[f64], width: f64, height: f64, direction: Direction) -> Vec<[f64; 2]> {
    use Direction as D;
    // Rows lie along the bottom or the top; columns along the left or right wall.
    let upright = matches!(direction, D::Left | D::Right);
    let (length, depth) = if upright {
        (height, width)
    } else {
        (width, height)
    };
    let mut order: Vec<usize> = (0..d.len()).collect();
    order.sort_by(|a, b| d[*b].total_cmp(&d[*a]));
    let mut out = vec![[0.0; 2]; d.len()];
    let mut from = 0;
    let mut layer = 0.0;
    while from < order.len() {
        let mut used = 0.0;
        let mut to = from;
        while to < order.len() && (to == from || used + d[order[to]] <= length + 1e-9) {
            used += d[order[to]];
            to += 1;
        }
        let row = &order[from..to];
        let mut along = match direction {
            D::BottomLeft | D::TopLeft => 0.0,
            D::BottomRight | D::TopRight => length - used,
            _ => (length - used) / 2.0,
        };
        for k in row {
            let r = d[*k] / 2.0;
            let near = matches!(
                direction,
                D::BottomLeft | D::BottomCentre | D::BottomRight | D::Left
            );
            let deep = if near { layer + r } else { depth - layer - r };
            let place = along + r;
            out[*k] = if upright {
                [deep - width / 2.0, place]
            } else {
                [place - width / 2.0, deep]
            };
            along += d[*k];
        }
        layer += d[order[from]];
        from = to;
    }
    out
}

/// How an organizer lays what is in it.
enum Layout {
    /// Nothing in it is seen.
    Closed,
    /// Side by side across its line's frames; with the length of a turn in a twist.
    Round(BTreeMap<ObjectId, [f64; 2]>, Option<f64>),
    /// Across a channel and up from its bottom.
    Channel(BTreeMap<ObjectId, [f64; 2]>, Vec3),
}

impl Layout {
    fn of(doc: &Document, o: &Object, content: &[&Object]) -> Layout {
        let kind = o.text(hd::PATH_KIND_KEY);
        let d: Vec<f64> = content.iter().map(|c| drawn_diameter(doc, c)).collect();
        let named = |places: Vec<[f64; 2]>| content.iter().map(|c| c.id).zip(places).collect();
        if kind == PathKind::Tray.key() {
            let t = ct::dimensions(o);
            let direction = Direction::of(o.text(ct::DIRECTION_KEY));
            let places = channel_places(&d, t.width, t.height, direction);
            return Layout::Channel(named(places), v3(t.up[0], t.up[1], t.up[2]));
        }
        if kind == PathKind::Duct.key() {
            let (w, h) = crate::harness_ducts::dimensions(doc, o);
            let places = channel_places(&d, w, h, Direction::default());
            return Layout::Channel(named(places), crate::harness_ducts::up(o));
        }
        let twist = kind == PathKind::Twist.key();
        let open = o.get(hpa::TRUE_CONTENT_KEY).and_then(Value::as_bool) == Some(true)
            || crate::harness_leading::kind(o).is_some();
        if content.is_empty() || !(twist || open) {
            return Layout::Closed;
        }
        let (places, outer) = hr::virtual_places(&d);
        let turn = twist.then(|| {
            // HWS-025: along a helix a wire is as much longer as the twist factor says.
            let far = places.iter().map(|[x, y]| x.hypot(*y)).fold(0.0, f64::max);
            let more = hpa::twist_factor(o);
            let pitch = if more > 1.0 {
                std::f64::consts::TAU * far / (more * more - 1.0).sqrt()
            } else {
                outer * PITCH
            };
            pitch.max(outer).max(1.0)
        });
        Layout::Round(named(places), turn)
    }

    /// Where `path` lies along the organizer's `line`, point by point.
    fn lay(&self, path: ObjectId, line: &[Vec3]) -> Vec<Vec3> {
        let beside = |places: &BTreeMap<_, _>| places.get(&path).copied().unwrap_or([0.0; 2]);
        // A clip point has no direction to lie beside.
        if line.windows(2).all(|w| (w[1] - w[0]).length() < 1e-9) {
            return line.to_vec();
        }
        match self {
            Layout::Closed => line.to_vec(),
            Layout::Round(places, turn) => {
                let [x, y] = beside(places);
                let mut run = 0.0;
                view3d::frames(line)
                    .into_iter()
                    .enumerate()
                    .map(|(k, (a, b))| {
                        if k > 0 {
                            run += (line[k] - line[k - 1]).length();
                        }
                        let t = turn.map_or(0.0, |p| run / p * std::f64::consts::TAU);
                        let (sin, cos) = t.sin_cos();
                        line[k] + a * (x * cos - y * sin) + b * (x * sin + y * cos)
                    })
                    .collect()
            }
            Layout::Channel(places, up) => {
                let [x, y] = beside(places);
                view3d::uprights(line, *up)
                    .into_iter()
                    .zip(line)
                    .map(|((side, lift), p)| *p + side * x + lift * y)
                    .collect()
            }
        }
    }
}

/// `line` with points close enough together for turns `turn` long.
fn fine(line: &[Vec3], turn: f64) -> Vec<Vec3> {
    let whole: f64 = line.windows(2).map(|w| (w[1] - w[0]).length()).sum();
    let step = (turn / TURN).max(whole / MOST_POINTS).max(0.1);
    let mut out: Vec<Vec3> = line.first().copied().into_iter().collect();
    for w in line.windows(2) {
        let n = ((w[1] - w[0]).length() / step).ceil().max(1.0) as usize;
        out.extend((1..=n).map(|k| w[0] + (w[1] - w[0]) * (k as f64 / n as f64)));
    }
    out
}

/// The paths of `document` that `shown` admits, as they are seen: a path in several pieces
/// where organizers hide it in between.
pub fn drawn(doc: &Document, document: ObjectId, shown: &dyn Fn(&Object) -> bool) -> Vec<Drawn> {
    let paths: Vec<&Object> = doc
        .children(document)
        .filter(|o| o.class == hd::PATH_CLASS)
        .filter(|o| !crate::harness_cable_place::latent(o))
        .filter(|o| shown(o))
        .collect();
    let mut content: BTreeMap<ObjectId, Vec<&Object>> = BTreeMap::new();
    for p in &paths {
        for s in hr::routed(p) {
            let inside = content.entry(s.organizer).or_default();
            if inside.last().is_none_or(|last| last.id != p.id) {
                inside.push(p);
            }
        }
    }
    let layouts: BTreeMap<ObjectId, Layout> = content
        .iter()
        .filter_map(|(id, inside)| Some((*id, Layout::of(doc, doc.get(*id)?, inside))))
        .collect();
    let mut lines = Lines {
        doc,
        known: BTreeMap::new(),
    };
    for (id, layout) in &layouts {
        if let (Layout::Round(_, Some(turn)), Some(o)) = (layout, doc.get(*id)) {
            let line = fine(&lines.course(o), *turn);
            lines.known.insert(*id, line);
        }
    }
    let mut out: Vec<Drawn> = Vec::new();
    for o in paths {
        if hr::routed(o).is_empty() {
            if !matches!(layouts.get(&o.id), Some(Layout::Round(..))) {
                out.push(Drawn {
                    path: o.id,
                    within: None,
                    line: lines.course(o),
                });
            }
            continue;
        }
        if matches!(layouts.get(&o.id), Some(Layout::Round(..))) {
            continue;
        }
        let stretches = lines.stretches(o, &mut |org, line| match layouts.get(&org) {
            Some(l) => l.lay(o.id, line),
            None => line.to_vec(),
        });
        let mut piece = Drawn {
            path: o.id,
            within: None,
            line: Vec::new(),
        };
        let mut done = |piece: &mut Drawn, within| {
            let line = std::mem::take(&mut piece.line);
            if line.windows(2).any(|w| (w[1] - w[0]).length() > 1e-6) {
                out.push(Drawn {
                    line,
                    ..piece.clone()
                });
            }
            piece.within = within;
        };
        let mut hidden = None;
        for (org, line) in stretches {
            let layout = org.and_then(|id| layouts.get(&id));
            if matches!(layout, Some(Layout::Closed)) {
                // On to where the organizer begins, and from where it ends.
                piece.line.extend(line.first());
                done(&mut piece, None);
                hidden = line.last().copied();
                continue;
            }
            // A leading part keeps its body around what it leads.
            let within = org.filter(|id| {
                matches!(layout, Some(Layout::Round(..)))
                    && doc.get(*id).is_some_and(|o| o.class == hd::PATH_CLASS)
            });
            piece.line.extend(hidden.take());
            if within != piece.within {
                let joint = line.first().copied();
                piece.line.extend(joint);
                done(&mut piece, within);
            }
            piece.line.extend(line);
        }
        done(&mut piece, None);
        // A cable's sheath ends before the pins it is on, wherever it runs.
        let mut mine: Vec<&mut Drawn> = out.iter_mut().filter(|d| d.path == o.id).collect();
        let [first, last] = crate::harness_doc_exchange::sheath_cuts(doc, o);
        for d in &mut mine {
            d.line.dedup_by(|a, b| (*a - *b).length() < 1e-6);
        }
        if let Some(d) = mine.first_mut() {
            d.line = shortened(&d.line, first);
        }
        if let Some(d) = mine.last_mut() {
            d.line.reverse();
            d.line = shortened(&d.line, last);
            d.line.reverse();
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::{Change, apply_raw};
    use crate::harness_paths::{Draft, End};

    fn path(doc: &mut Document, d: ObjectId, kind: PathKind, pts: &[[f64; 3]]) -> ObjectId {
        let mut draft = Draft::new(kind, Default::default());
        let last = pts.len() - 1;
        // A wire starts and ends on pins.
        let mut end = |k: usize| match kind {
            PathKind::Wire => {
                let (id, c) = hpa::add_aux_pin(doc, d, pts[k]);
                apply_raw(doc, vec![c]);
                End::Aux(id)
            }
            _ => End::Free(pts[k]),
        };
        draft.start = Some(end(0));
        draft.points = pts[1..last].to_vec();
        let end = end(last);
        let (id, cs) = hpa::finish(doc, d, &draft, end, None).unwrap();
        apply_raw(doc, cs);
        id
    }

    fn through(doc: &mut Document, id: ObjectId, organizer: ObjectId) {
        let index = 0;
        let c = hr::set_routed(id, &[Segment { organizer, index }]);
        apply_raw(doc, vec![c]);
    }

    fn document() -> (Document, ObjectId) {
        let mut doc = Document::new();
        let o = Object::new(crate::harness_project::DOCUMENT_CLASS);
        let d = o.id;
        doc.insert(o);
        (doc, d)
    }

    #[test]
    fn a_wire_shows_outside_its_bundle_and_lies_in_its_tray() {
        let (mut doc, d) = document();
        let run = [[100.0, 0.0, 0.0], [300.0, 0.0, 0.0]];
        let bundle = path(&mut doc, d, PathKind::Bundle, &run);
        let w = path(
            &mut doc,
            d,
            PathKind::Wire,
            &[[0.0, 50.0, 0.0], [400.0, 50.0, 0.0]],
        );
        through(&mut doc, w, bundle);
        let of = |doc: &Document, id| {
            let mut v = drawn(doc, d, &|_| true);
            v.retain(|x| x.path == id);
            v
        };
        let v = of(&doc, w);
        assert_eq!(v.len(), 2);
        assert_eq!(v[0].line, [v3(0.0, 50.0, 0.0), v3(100.0, 0.0, 0.0)]);
        assert_eq!(v[1].line, [v3(300.0, 0.0, 0.0), v3(400.0, 50.0, 0.0)]);
        // HWS-003: with a point of its own before the bundle, which counts in its length.
        let bare = hr::raw_length(&doc, doc.get(w).unwrap());
        let cs = hpa::add_control_point(&doc, doc.get(w).unwrap(), [0.0, 0.0, 0.0]);
        apply_raw(&mut doc, cs);
        assert_eq!(hr::raw_length(&doc, doc.get(w).unwrap()), bare);
        apply_raw(&mut doc, vec![Change::set(w, LEAD_KEY, Value::Int(1))]);
        assert_eq!(of(&doc, w)[0].line.len(), 3);
        let more = 50.0 + 100.0 - 100f64.hypot(50.0);
        let now = hr::raw_length(&doc, doc.get(w).unwrap());
        assert!((now - bare - more).abs() < 1e-6, "{now} {bare}");

        // HWS-026: in a tray it is seen all the way, on the bottom beside the left wall.
        let tray = path(&mut doc, d, PathKind::Tray, &run);
        through(&mut doc, w, tray);
        let v = of(&doc, w);
        assert_eq!(v.len(), 1);
        let t = ct::dimensions(doc.get(tray).unwrap());
        let r = drawn_diameter(&doc, doc.get(w).unwrap()) / 2.0;
        let at = v3(100.0, t.width / 2.0 - r, r);
        assert!(
            v[0].line.iter().any(|p| (*p - at).length() < 1e-6),
            "{:?}",
            v[0].line
        );
    }

    #[test]
    fn conductors_lie_in_rows_from_the_wall_named() {
        let d = [2.0, 4.0, 2.0, 4.0];
        let at = channel_places(&d, 10.0, 20.0, Direction::BottomLeft);
        assert_eq!(at, [[4.0, 1.0], [-3.0, 2.0], [-4.0, 5.0], [1.0, 2.0]]);
        let at = channel_places(&d, 10.0, 20.0, Direction::TopRight);
        // The thickest rest under the top; the row ends at the right wall.
        assert_eq!(at[1], [-3.0, 18.0]);
        assert_eq!(at[2], [4.0, 15.0]);
        let at = channel_places(&d[..2], 10.0, 20.0, Direction::Left);
        assert_eq!(at, [[-4.0, 12.0], [-3.0, 9.0]]);
    }

    #[test]
    fn a_twist_is_drawn_as_the_wires_winding_in_it() {
        let (mut doc, d) = document();
        let run = [[0.0, 0.0, 0.0], [200.0, 0.0, 0.0]];
        let twist = path(&mut doc, d, PathKind::Twist, &run);
        let wires = [0, 1].map(|_| path(&mut doc, d, PathKind::Wire, &run));
        for w in wires {
            through(&mut doc, w, twist);
        }
        let c = Change::set(twist, hpa::TWIST_FACTOR_KEY, Value::Dec(1.2));
        apply_raw(&mut doc, vec![c]);
        let v = drawn(&doc, d, &|_| true);
        assert!(v.iter().all(|x| x.path != twist));
        for w in wires {
            let x = v.iter().find(|x| x.path == w && x.within == Some(twist));
            let l: f64 = x
                .unwrap()
                .line
                .windows(2)
                .map(|p| (p[1] - p[0]).length())
                .sum();
            // HWS-025: 20 cm of twist hold 24 cm of wire, seen as well as counted.
            assert!((l - 240.0).abs() < 6.0, "{l}");
        }
    }
}
