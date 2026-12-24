//! Routing paths through bundles, bundle diameters and wire lengths (T10.9, T10.40,
//! ADR-0156; spec HPRJ-052 … HPRJ-058, HPRJ-094): the containment rules, the routing graph of
//! organizer segments joined within the document's connection threshold, auto, manual and
//! semi-automatic routing, routing and unrouting one segment, unrouting by the target
//! toggles, bundle diameters by the table method, and a wire's raw length and Length.

use std::collections::BTreeMap;

use seized_geom::harness_path as hpath;
use seized_geom::view3d::{Vec3, v3};

use crate::command::Change;
use crate::harness_doc as hd;
use crate::harness_doc_prefs as prefs;
use crate::harness_paths::{self as hpa, End, EndField, EndSide};
use crate::harness_pins as pn;
use crate::object::{Document, Object, ObjectId};
use crate::routing3d::{Edge, Entry, Network};
use crate::value::Value;

/// The segments a path is routed through, one `bundle-id index` per line, in order.
pub const ROUTED_KEY: &str = "harness_path.routed";
/// How near two organizer ends join in the routing graph, mm (HPRJ-052).
pub const THRESHOLD_KEY: &str = "harness_document.connection_threshold";
pub const DEFAULT_THRESHOLD: f64 = 5.0;
/// The document's global extra length added to every wire, mm (HPRJ-094).
pub const EXTRA_LENGTH_KEY: &str = "harness_document.extra_length";
/// HDOC-074: the global extra length by length ranges, `upper-bound-mm=percent` per line,
/// ascending; a length beyond the last bound takes the last percentage.
pub const EXTRA_RANGES_KEY: &str = "harness_document.extra_length_ranges";
/// HDOC-073: how bundle diameters are calculated, `table` (the default) or `virtual`.
pub const DIAMETER_METHOD_KEY: &str = "harness_document.diameter_method";
pub const VIRTUAL: &str = "virtual";

/// One span of an organizer between two of its consecutive points (ADR-0156).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Segment {
    pub organizer: ObjectId,
    pub index: usize,
}

/// The containment rules (ADR-0156): whether a path of kind `inner` may run through one of
/// kind `outer`. One function for manual and auto routing and the tasks list.
pub fn may_contain(outer: &str, inner: &str) -> bool {
    matches!(
        (outer, inner),
        (
            "bundle" | "twist" | "tray" | "duct",
            "wire" | "cable" | "bundle" | "twist"
        ) | ("cable", "wire")
            | ("leading" | "clip", "wire" | "cable" | "bundle" | "twist")
    )
}

/// Whether paths of kind `kind` are organizers other paths run through: bundles, cables,
/// twists, cable trays and cable ducts.
pub fn is_organizer(kind: &str) -> bool {
    matches!(kind, "bundle" | "cable" | "twist" | "tray" | "duct")
}

/// The organizers of `document`: those paths, and its leading parts, clips and grommets
/// (HWS-010).
pub fn organizers(doc: &Document, document: ObjectId) -> impl Iterator<Item = &Object> {
    doc.children(document).filter(|o| {
        o.class == hd::PATH_CLASS && is_organizer(kind(o))
            || crate::harness_leading::kind(o).is_some()
    })
}

/// Whether an organizer of kind `kind` takes a diameter from its content: bundles and
/// twists (HWS-025).
fn grows(kind: &str) -> bool {
    matches!(kind, "bundle" | "twist")
}

/// The routing commands' target toggles (HPRJ-053).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Targets {
    pub into_bundles: bool,
    pub into_cables: bool,
    /// Into cable trays (HWS-026).
    pub into_trays: bool,
    /// Into cable ducts (HWS-027).
    pub into_ducts: bool,
    /// Into leading parts and grommets, and into clips (HWS-010).
    pub into_leading: bool,
    pub into_clips: bool,
    /// Routing through the path's own control points: kept when on, removed when off.
    pub control_points: bool,
}

impl Targets {
    /// The routing commands are offered only with an organizer target (HPRJ-053: disabled
    /// with none or Control points alone).
    pub fn enabled(&self) -> bool {
        self.into_bundles
            || self.into_cables
            || self.into_trays
            || self.into_ducts
            || self.into_leading
            || self.into_clips
    }

    fn admits(&self, outer: &str) -> bool {
        match outer {
            // Twists are routed into as bundles are (HWS-025).
            "bundle" | "twist" => self.into_bundles,
            "cable" => self.into_cables,
            "tray" => self.into_trays,
            "duct" => self.into_ducts,
            crate::harness_leading::LEADING => self.into_leading,
            crate::harness_leading::CLIP => self.into_clips,
            _ => false,
        }
    }
}

fn kind(o: &Object) -> &str {
    crate::harness_leading::kind(o).unwrap_or_else(|| o.text(hd::PATH_KIND_KEY))
}

/// The segments stored in `text`, one `organizer-id index` per line, in order.
pub fn segments(text: &str) -> Vec<Segment> {
    text.lines()
        .filter_map(|l| {
            let (id, k) = l.trim().split_once(' ')?;
            Some(Segment {
                organizer: ObjectId::parse(id)?,
                index: k.trim().parse().ok()?,
            })
        })
        .collect()
}

/// Segments `segs` as stored.
pub fn segments_text(segs: &[Segment]) -> String {
    let text: Vec<String> = segs
        .iter()
        .map(|s| format!("{} {}", s.organizer.0, s.index))
        .collect();
    text.join("\n")
}

/// Path `o`'s routed segments, in order.
pub fn routed(o: &Object) -> Vec<Segment> {
    segments(o.text(ROUTED_KEY))
}

const NO_TARGET: &str = "Choose what to route into first, for example Into bundles";

/// The change putting `lead` of path `id`'s own control points before its organizers and the
/// rest behind them; none: they wait until it is unrouted.
fn set_lead(id: ObjectId, lead: Option<usize>) -> Change {
    Change::SetProp {
        id,
        key: crate::harness_course::LEAD_KEY.into(),
        slot: 0,
        value: lead.map(|k| Value::Int(k as i64)),
    }
}

/// The change routing path `id` through `segs`, in order.
pub(crate) fn set_routed(id: ObjectId, segs: &[Segment]) -> Change {
    Change::set(id, ROUTED_KEY, Value::Text(segments_text(segs)))
}

/// The routes of the paths running through organizer `o`, and what protections cover of it,
/// once `f` has put each of its segments, given by index and whether it is run backwards, into
/// the new ones.
pub(crate) fn rerouted(
    doc: &Document,
    o: &Object,
    f: &dyn Fn(usize, bool) -> Vec<usize>,
) -> Vec<Change> {
    let points = hpa::points(doc, o);
    let Some(document) = o.parent else {
        return Vec::new();
    };
    doc.children(document)
        .filter(|p| [hd::PATH_CLASS, crate::harness_protection::CLASS].contains(&p.class.as_str()))
        .filter_map(|p| {
            let cover = p.class == crate::harness_protection::CLASS;
            let old = if cover {
                crate::harness_protection::covers(p)
            } else {
                routed(p)
            };
            let through = |k: usize| old.get(k).filter(|s| s.organizer == o.id).map(|s| s.index);
            let start = hpa::points(doc, p).first().map(|c| c.at);
            let mut new: Vec<Segment> = Vec::new();
            for (n, s) in old.iter().enumerate() {
                let Some(k) = through(n) else {
                    new.push(*s);
                    continue;
                };
                let before = n.checked_sub(1).and_then(through);
                let after = through(n + 1);
                let back = match (before, after, start) {
                    (Some(b), _, _) if b != k => b > k,
                    (_, Some(a), _) if a != k => a < k,
                    // Alone in the organizer: entered at the end nearer the path's start.
                    (_, _, Some(at)) if k + 1 < points.len() => {
                        (points[k + 1].at - at).length() < (points[k].at - at).length()
                    }
                    _ => false,
                };
                for index in f(k, back) {
                    let s = Segment {
                        organizer: o.id,
                        index,
                    };
                    if new.last() != Some(&s) {
                        new.push(s);
                    }
                }
            }
            (new != old).then(|| match cover {
                true => crate::harness_protection::set_covers(p.id, &new),
                false => set_routed(p.id, &new),
            })
        })
        .collect()
}

/// The routes through organizer `o` when its segment `k` gets a point within it: they run
/// through both its halves.
pub(crate) fn split_segment(doc: &Document, o: &Object, k: usize) -> Vec<Change> {
    rerouted(doc, o, &|s, back| match s.cmp(&k) {
        std::cmp::Ordering::Less => vec![s],
        std::cmp::Ordering::Greater => vec![s + 1],
        std::cmp::Ordering::Equal if back => vec![s + 1, s],
        std::cmp::Ordering::Equal => vec![s, s + 1],
    })
}

/// The routes through organizer `o` when its point `k` goes, joining the segments beside it.
pub(crate) fn join_segments(doc: &Document, o: &Object, k: usize) -> Vec<Change> {
    rerouted(doc, o, &|s, _| vec![if s >= k { s - 1 } else { s }])
}

/// The paths routed through organizer `organizer` (ADR-0156: its content).
pub fn content(doc: &Document, document: ObjectId, organizer: ObjectId) -> Vec<ObjectId> {
    doc.children(document)
        .filter(|o| o.class == hd::PATH_CLASS)
        .filter(|o| routed(o).iter().any(|s| s.organizer == organizer))
        .map(|o| o.id)
        .collect()
}

/// Document `document`'s connection threshold, mm (HPRJ-052).
pub(crate) fn threshold(doc: &Document, document: ObjectId) -> f64 {
    doc.get(document)
        .and_then(|d| d.get(THRESHOLD_KEY))
        .and_then(Value::as_dec)
        .unwrap_or(DEFAULT_THRESHOLD)
}

pub fn span(doc: &Document, o: &Object, k: usize) -> f64 {
    if crate::harness_leading::kind(o).is_some() {
        let way = crate::harness_leading::ways(doc, o).into_iter().nth(k);
        return way.map_or(0.0, |w| seized_geom::leading::length(&w));
    }
    let pts = hpa::points(doc, o);
    let r = o
        .get(hpa::RADIUS_KEY)
        .and_then(Value::as_dec)
        .unwrap_or(0.0);
    hpath::span_length(&pts, hpa::interpolation(o), r, k, k + 1)
}

/// The routing graph (HPRJ-052): every admitted organizer's points as nodes, joined within
/// the connection threshold, and its segments as edges; with each edge's segment. Routing
/// that is fully `automatic` never goes through twists (HWS-025).
pub fn graph(
    doc: &Document,
    document: ObjectId,
    inner: &Object,
    t: &Targets,
    automatic: bool,
) -> (Network, BTreeMap<(usize, usize), Segment>) {
    let tol = threshold(doc, document);
    let mut net = Network::default();
    let mut segs = BTreeMap::new();
    // HDOC-074: hidden organizers are passed by where the document says so.
    let visible = doc
        .get(document)
        .is_some_and(|d| prefs::on(d, prefs::ROUTE_VISIBLE_KEY));
    for o in organizers(doc, document).filter(|o| {
        o.id != inner.id
            && !(visible
                && (hd::hidden(o) || crate::harness_options::filtered_out(doc, document, o)))
            && t.admits(kind(o))
            && may_contain(kind(o), kind(inner))
            // A bundle never runs through what runs through it.
            && !routed(o).iter().any(|s| s.organizer == inner.id)
            // HPRJ-058: the organizer's electrical class filter.
            && crate::harness_route_class::admits(doc, o, inner)
            // HWS-003: a cable holds its own content only.
            && crate::harness_cable_place::admits(o, inner)
            && !(automatic && kind(o) == "twist")
    }) {
        let ends: Vec<[Vec3; 2]> = if crate::harness_leading::kind(o).is_some() {
            let ways = crate::harness_course::segments(doc, o);
            ways.into_iter().map(|(_, e)| e).collect()
        } else {
            let points = hpa::points(doc, o);
            points.windows(2).map(|w| [w[0].at, w[1].at]).collect()
        };
        for (k, e) in ends.into_iter().enumerate() {
            let w = e.map(|p| {
                let known = net.nodes.iter().position(|n| (*n - p).length() <= tol);
                known.unwrap_or_else(|| {
                    net.nodes.push(p);
                    net.nodes.len() - 1
                })
            });
            if w[0] != w[1] {
                net.edges.push(Edge {
                    a: w[0],
                    b: w[1],
                    length: span(doc, o, k),
                    source: o.id,
                    entry: Entry::Ends,
                });
                let s = Segment {
                    organizer: o.id,
                    index: k,
                };
                segs.insert((w[0], w[1]), s);
                segs.insert((w[1], w[0]), s);
            }
        }
    }
    // HWS-027: ducts close to each other are joined.
    crate::harness_ducts::link(doc, &mut net, &mut segs);
    (net, segs)
}

fn ends(doc: &Document, o: &Object) -> Option<(Vec3, Vec3)> {
    let pts = hpa::points(doc, o);
    Some((pts.first()?.at, pts.last()?.at))
}

/// The changes removing path `o`'s own control points when it is routed (HPRJ-053: kept
/// with the Control points option).
fn drop_control_points(doc: &Document, o: &Object, t: &Targets) -> Vec<Change> {
    if t.control_points {
        return Vec::new();
    }
    hpa::control_points(doc, o.id)
        .into_iter()
        .map(|c| Change::Remove(c.id))
        .collect()
}

/// The nodes auto routing enters and leaves the graph by: every one, or, where the document
/// keeps control points out of it (HDOC-074), the organizers' ends.
fn doors(
    doc: &Document,
    document: ObjectId,
    net: &Network,
    segs: &BTreeMap<(usize, usize), Segment>,
) -> Vec<usize> {
    if doc
        .get(document)
        .is_none_or(|d| prefs::on(d, prefs::BRANCH_POINTS_KEY))
    {
        return (0..net.nodes.len()).collect();
    }
    let tol = threshold(doc, document);
    let organizers: std::collections::BTreeSet<ObjectId> =
        segs.values().map(|s| s.organizer).collect();
    let ends: Vec<Vec3> = organizers
        .iter()
        .filter_map(|o| doc.get(*o))
        .flat_map(|o| match crate::harness_leading::kind(o) {
            Some(_) => {
                let ways = crate::harness_course::segments(doc, o);
                ways.into_iter().flat_map(|(_, e)| e).collect()
            }
            None => ends(doc, o).map_or(Vec::new(), |(a, b)| vec![a, b]),
        })
        .collect();
    (0..net.nodes.len())
        .filter(|k| ends.iter().any(|e| (*e - net.nodes[*k]).length() <= tol))
        .collect()
}

/// The stretch of path `o` that is pulled through organizers: all of it, or, where its
/// control points stay, the longest between two of them (HPRJ-053). Returns its ends and how
/// many control points lie before it.
fn stretch(doc: &Document, o: &Object, t: &Targets) -> Option<(Vec3, Vec3, Option<usize>)> {
    let points: Vec<Vec3> = hpa::points(doc, o).iter().map(|p| p.at).collect();
    if !t.control_points || points.len() < 3 {
        return Some((*points.first()?, *points.last()?, None));
    }
    let long = |k: &usize| (points[k + 1] - points[*k]).length();
    let k = (0..points.len() - 1).max_by(|a, b| long(a).total_cmp(&long(b)))?;
    Some((points[k], points[k + 1], Some(k)))
}

/// Auto route (HPRJ-053): path `id` through the shortest way of the routing graph between
/// the nodes nearest its two ends; its own control points removed unless the option keeps
/// them; the diameters of the bundles it leaves and enters recomputed. Where nothing leads
/// from one end to the other, it goes through the nearest clip (HWS-010).
pub fn auto_route(
    doc: &Document,
    document: ObjectId,
    id: ObjectId,
    t: &Targets,
) -> Result<Vec<Change>, String> {
    if !t.enabled() {
        return Err(NO_TARGET.into());
    }
    let o = doc.get(id).ok_or("No such path")?;
    let (mut net, mut segs) = graph(doc, document, o, t, true);
    let (a, b, lead) = stretch(doc, o, t).ok_or("The path has no ends")?;
    let doors = doors(doc, document, &net, &segs);
    // HWS-027: ducts along the Y axis of the pin come before others.
    let y = |side| match hpa::end(o, side) {
        End::Pin { placement, .. } => doc
            .get(placement)
            .map(|p| crate::harness_manipulate::orientation(p).rotate(v3(0.0, 1.0, 0.0))),
        _ => None,
    };
    let open = [(a, EndSide::A), (b, EndSide::B)]
        .map(|(p, s)| crate::harness_ducts::open_at(doc, &mut net, &mut segs, p, y(s)));
    let nearest = |p: Vec3, open: &[(usize, f64)]| {
        doors
            .iter()
            .map(|k| (*k, 0.0))
            .chain(open.iter().copied())
            .min_by(|x, y| {
                let far = |(k, first): &(usize, f64)| (net.nodes[*k] - p).length() - first;
                far(x).total_cmp(&far(y))
            })
            .map(|(k, _)| k)
    };
    let mut route = nearest(a, &open[0])
        .zip(nearest(b, &open[1]))
        .and_then(|(a, b)| crate::route3d::shortest(&net, a, b))
        .map(|(nodes, _)| path_segments(&nodes, &segs))
        .unwrap_or_default();
    if route.is_empty() {
        route.extend(nearest_clip(doc, document, o, t));
    }
    if route.is_empty() {
        return Err(format!(
            "{} has no way through the organizers",
            o.text(hd::NAME_KEY)
        ));
    }
    Ok(apply_found_route(doc, document, o, route, lead, t))
}

/// The clip point nearest to where path `o` runs, of the clips it may go through.
fn nearest_clip(doc: &Document, document: ObjectId, o: &Object, t: &Targets) -> Option<Segment> {
    let line = crate::harness_course::course(doc, o);
    let far = |p: Vec3| {
        line.windows(2)
            .map(|w| {
                let d = w[1] - w[0];
                let k = ((p - w[0]).dot(d) / d.dot(d).max(1e-12)).clamp(0.0, 1.0);
                (w[0] + d * k - p).length()
            })
            .fold(f64::MAX, f64::min)
    };
    organizers(doc, document)
        .filter(|c| {
            kind(c) == crate::harness_leading::CLIP
                && t.admits(kind(c))
                && may_contain(kind(c), kind(o))
        })
        .flat_map(|c| crate::harness_course::segments(doc, c))
        .min_by(|(_, [a, _]), (_, [b, _])| far(*a).total_cmp(&far(*b)))
        .map(|(s, _)| s)
}

/// The segments of a way through the routing graph: the steps between joined ducts belong
/// to none, and a duct's edge split where another joins it is still one segment
/// (HWS-027).
fn path_segments(nodes: &[usize], segs: &BTreeMap<(usize, usize), Segment>) -> Vec<Segment> {
    let mut route: Vec<Segment> = nodes
        .windows(2)
        .filter_map(|w| segs.get(&(w[0], w[1])).copied())
        .collect();
    route.dedup();
    route
}

/// A way the routing graph found applied, the ducts it crosses marked connected (HWS-027).
fn apply_found_route(
    doc: &Document,
    document: ObjectId,
    o: &Object,
    route: Vec<Segment>,
    lead: Option<usize>,
    t: &Targets,
) -> Vec<Change> {
    let marks = crate::harness_ducts::mark_connected(doc, &route);
    let mut out = apply_route(doc, document, o, route, lead, t);
    out.extend(marks);
    out
}

fn apply_route(
    doc: &Document,
    document: ObjectId,
    o: &Object,
    route: Vec<Segment>,
    lead: Option<usize>,
    t: &Targets,
) -> Vec<Change> {
    let mut touched: Vec<ObjectId> = routed(o).iter().map(|s| s.organizer).collect();
    touched.extend(route.iter().map(|s| s.organizer));
    let mut out = vec![set_routed(o.id, &route), set_lead(o.id, lead)];
    out.extend(drop_control_points(doc, o, t));
    out.extend(recompute_after(doc, document, o.id, &route, &touched));
    out
}

/// Manual route (HPRJ-054): path `id` through `route`, the segments clicked in order; each
/// must admit the path and join the one before it.
pub fn manual_route(
    doc: &Document,
    document: ObjectId,
    id: ObjectId,
    route: &[Segment],
    t: &Targets,
) -> Result<Vec<Change>, String> {
    if !t.enabled() {
        return Err(NO_TARGET.into());
    }
    let o = doc.get(id).ok_or("No such path")?;
    let tol = threshold(doc, document);
    let mut prev: Option<(Vec3, Vec3, bool)> = None;
    for s in route {
        let org = doc.get(s.organizer).ok_or("No such organizer")?;
        if !t.admits(kind(org))
            || !may_contain(kind(org), kind(o))
            || !crate::harness_cable_place::admits(org, o)
        {
            return Err(format!(
                "A {} cannot run through {}",
                kind(o),
                org.text(hd::NAME_KEY)
            ));
        }
        let Some([a, b]) = crate::harness_course::segment_ends(doc, org, s.index) else {
            return Err(format!("{} has no such segment", org.text(hd::NAME_KEY)));
        };
        // From one leading part to the next the path goes by itself.
        let leads = crate::harness_leading::kind(org).is_some();
        if let Some((pa, pb, led)) = prev {
            let near = |x: Vec3| [pa, pb].iter().any(|p| (*p - x).length() <= tol);
            if !near(a) && !near(b) && !leads && !led {
                return Err("The segments do not join".into());
            }
        }
        prev = Some((a, b, leads));
    }
    let lead = stretch(doc, o, t).and_then(|s| s.2);
    Ok(apply_route(doc, document, o, route.to_vec(), lead, t))
}

/// The two end points of segment `s`.
fn segment_ends(doc: &Document, s: Segment) -> Option<(Vec3, Vec3)> {
    let [a, b] = crate::harness_course::segment_ends(doc, doc.get(s.organizer)?, s.index)?;
    Some((a, b))
}

/// Route path segment (HPRJ-055): path `id` also through organizer segment `target`, at
/// the end of its route the segment joins (at the end when it joins neither); its own
/// control points stay, `from` of them before the target, or as many as lie before the
/// stretch nearest to it. The containment rules hold, the class filter does not (it is
/// routing by hand).
pub fn route_segment(
    doc: &Document,
    document: ObjectId,
    id: ObjectId,
    from: Option<usize>,
    target: Segment,
    t: &Targets,
) -> Result<Vec<Change>, String> {
    if !t.enabled() {
        return Err(NO_TARGET.into());
    }
    let o = doc.get(id).ok_or("No such path")?;
    let org = doc.get(target.organizer).ok_or("No such organizer")?;
    if !t.admits(kind(org))
        || !may_contain(kind(org), kind(o))
        || !crate::harness_cable_place::admits(org, o)
    {
        return Err(format!(
            "A {} cannot run through {}",
            kind(o),
            org.text(hd::NAME_KEY)
        ));
    }
    let (ta, tb) = segment_ends(doc, target)
        .ok_or_else(|| format!("{} has no such segment", org.text(hd::NAME_KEY)))?;
    let mut route = routed(o);
    if route.contains(&target) {
        return Err(format!(
            "{} runs through that segment already",
            o.text(hd::NAME_KEY)
        ));
    }
    let tol = threshold(doc, document);
    let joins = |s: &Segment| {
        segment_ends(doc, *s).is_some_and(|(a, b)| {
            [a, b]
                .iter()
                .any(|p| [ta, tb].iter().any(|q| (*p - *q).length() <= tol))
        })
    };
    // With one segment routed, both ends of the route are that segment: the one nearer the
    // path's start goes first.
    let start = ends(doc, o).map(|e| e.0);
    let from_start = |s: Segment| {
        segment_ends(doc, s).map_or(f64::MAX, |(a, b)| {
            start.map_or(0.0, |p| (a - p).length().min((b - p).length()))
        })
    };
    let front = match route.as_slice() {
        [only] => joins(only) && from_start(target) < from_start(*only),
        [first, .., last] => joins(first) && !joins(last),
        [] => false,
    };
    if front {
        route.insert(0, target);
    } else {
        route.push(target);
    }
    let touched: Vec<ObjectId> = route.iter().map(|s| s.organizer).collect();
    let mut out = vec![set_routed(id, &route)];
    let own: Vec<Vec3> = hpa::points(doc, o).iter().map(|p| p.at).collect();
    if route.len() == 1 && own.len() > 2 {
        // How much longer the stretch from point k to the next gets by way of the target.
        let detour = |k: &usize| {
            let (a, b) = (own[*k], own[k + 1]);
            let by = |p: Vec3, q: Vec3| (p - a).length() + (b - q).length();
            by(ta, tb).min(by(tb, ta)) - (b - a).length()
        };
        let nearest = || (0..own.len() - 1).min_by(|x, y| detour(x).total_cmp(&detour(y)));
        out.push(set_lead(id, from.or_else(nearest)));
    }
    out.extend(recompute_after(doc, document, id, &route, &touched));
    Ok(out)
}

/// Unroute path segment (HPRJ-055): path `id` out of organizer segment `target` only; the
/// rest of its route and its control points stay.
pub fn unroute_segment(
    doc: &Document,
    document: ObjectId,
    id: ObjectId,
    target: Segment,
) -> Result<Vec<Change>, String> {
    let o = doc.get(id).ok_or("No such path")?;
    let before = routed(o);
    if !before.contains(&target) {
        return Err(format!(
            "{} does not run through that segment",
            o.text(hd::NAME_KEY)
        ));
    }
    let kept: Vec<Segment> = before.iter().copied().filter(|s| *s != target).collect();
    let mut out = vec![set_routed(id, &kept)];
    out.extend(recompute_after(
        doc,
        document,
        id,
        &kept,
        &[target.organizer],
    ));
    Ok(out)
}

/// Semi-automatic routing (HPRJ-056): stand-alone wire `id` through the shortest way of the
/// routing graph between the organizer points nearest `from` and `to`, each within the
/// connection threshold, gaps bridged as the threshold allows; nothing is routed when there
/// is no way. Its control points go as in auto route.
pub fn route_between(
    doc: &Document,
    document: ObjectId,
    id: ObjectId,
    from: Vec3,
    to: Vec3,
    t: &Targets,
) -> Result<Vec<Change>, String> {
    if !t.enabled() {
        return Err(NO_TARGET.into());
    }
    let o = doc.get(id).ok_or("No such path")?;
    let in_cable = routed(o)
        .iter()
        .any(|s| doc.get(s.organizer).is_some_and(|c| kind(c) == "cable"));
    if kind(o) != "wire" || in_cable {
        return Err("Semi-automatic routing takes stand-alone wires".into());
    }
    let (net, segs) = graph(doc, document, o, t, false);
    let tol = threshold(doc, document);
    let near = |p: Vec3, what: &str| {
        net.nearest(p)
            .filter(|n| (net.nodes[*n] - p).length() <= tol)
            .ok_or_else(|| format!("There is no organizer point at the {what}"))
    };
    let (na, nb) = (near(from, "start")?, near(to, "end")?);
    let route = crate::route3d::shortest(&net, na, nb)
        .map(|(nodes, _)| path_segments(&nodes, &segs))
        .unwrap_or_default();
    if route.is_empty() {
        return Err(format!(
            "{} has no way between the two points",
            o.text(hd::NAME_KEY)
        ));
    }
    let lead = stretch(doc, o, t).and_then(|s| s.2);
    Ok(apply_found_route(doc, document, o, route, lead, t))
}

/// Unroute (HPRJ-053): the segments of the admitted kinds go; others stay.
pub fn unroute(
    doc: &Document,
    document: ObjectId,
    id: ObjectId,
    t: &Targets,
) -> Result<Vec<Change>, String> {
    if !t.enabled() {
        return Err(NO_TARGET.into());
    }
    let o = doc.get(id).ok_or("No such path")?;
    let before = routed(o);
    let kept: Vec<Segment> = before
        .iter()
        .copied()
        .filter(|s| doc.get(s.organizer).is_some_and(|org| !t.admits(kind(org))))
        .collect();
    let touched: Vec<ObjectId> = before.iter().map(|s| s.organizer).collect();
    let mut out = vec![set_routed(id, &kept)];
    out.extend(recompute_after(doc, document, id, &kept, &touched));
    Ok(out)
}

/// The changes setting the diameters of `bundles` as if path `moved` were routed through
/// `route` (ADR-0156: diameters follow their content).
fn recompute_after(
    doc: &Document,
    document: ObjectId,
    moved: ObjectId,
    route: &[Segment],
    bundles: &[ObjectId],
) -> Vec<Change> {
    let mut seen = Vec::new();
    let mut out = Vec::new();
    for b in bundles {
        if seen.contains(b) {
            continue;
        }
        seen.push(*b);
        let Some(o) = doc.get(*b).filter(|o| grows(kind(o))) else {
            continue;
        };
        let mut members: Vec<ObjectId> = content(doc, document, *b)
            .into_iter()
            .filter(|m| *m != moved)
            .collect();
        if route.iter().any(|s| s.organizer == *b) {
            members.push(moved);
        }
        let d = diameter_of(doc, o, &members);
        out.push(Change::set(*b, hpa::DIAMETER_KEY, Value::Dec(d)));
    }
    out
}

/// The outside diameter of path `o` as content of a bundle, mm.
pub fn outside(doc: &Document, o: &Object) -> f64 {
    match kind(o) {
        "bundle" | "twist" => o
            .get(hpa::DIAMETER_KEY)
            .and_then(Value::as_dec)
            .unwrap_or(hpa::DEFAULT_BUNDLE_DIAMETER),
        _ => hpa::end_value(doc, o, EndSide::A, EndField::OutsideDiameter).unwrap_or(0.0),
    }
}

/// The ratio of the smallest enclosing circle to each of n equal circles, n = 1 … 30 (the
/// circle-packing table, ADR-0156).
const PACKING: [f64; 30] = [
    1.0, 2.0, 2.1547, 2.4142, 2.7013, 3.0, 3.0, 3.3048, 3.6131, 3.8130, 3.9238, 4.0296, 4.2360,
    4.3284, 4.5213, 4.6154, 4.7920, 4.8637, 4.8637, 5.1223, 5.2523, 5.4397, 5.5452, 5.6517, 5.7517,
    5.8281, 5.9063, 6.0149, 6.1381, 6.1977,
];

/// The table method (ADR-0156): the diameter enclosing `d.len()` circles of the root mean
/// square of `d`; beyond the table, by the area with a packing factor of 0.8.
pub fn bundle_diameter(d: &[f64]) -> Option<f64> {
    if d.is_empty() {
        return None;
    }
    let n = d.len();
    let rms = (d.iter().map(|x| x * x).sum::<f64>() / n as f64).sqrt();
    Some(match PACKING.get(n - 1) {
        Some(k) => rms * k,
        None => rms * (n as f64 / 0.8).sqrt(),
    })
}

/// Virtual placing (HDOC-073): circles of diameters `d` placed one by one, largest first,
/// each where it touches those placed (one or two of them) without overlapping and keeps the
/// enclosing circle smallest. Each circle's middle about the enclosing circle's, in the
/// order of `d` (a circle of no size sits in the middle), and the enclosing diameter.
pub fn virtual_places(d: &[f64]) -> (Vec<[f64; 2]>, f64) {
    let mut order: Vec<usize> = (0..d.len()).filter(|k| d[*k] > 0.0).collect();
    order.sort_by(|a, b| d[*b].total_cmp(&d[*a]));
    let mut middles = vec![[0.0; 2]; d.len()];
    let Some((first, rest)) = order.split_first() else {
        return (middles, 0.0);
    };
    let mut placed: Vec<([f64; 2], f64)> = vec![([0.0, 0.0], d[*first] / 2.0)];
    // The circle round the middle of the bounding box that encloses all of `set`.
    let enclosing = |set: &[([f64; 2], f64)]| {
        let (mut lo, mut hi) = ([f64::MAX; 2], [f64::MIN; 2]);
        for (c, r) in set {
            for k in 0..2 {
                lo[k] = lo[k].min(c[k] - r);
                hi[k] = hi[k].max(c[k] + r);
            }
        }
        let m = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0];
        let radius = set
            .iter()
            .map(|(c, r)| ((c[0] - m[0]).hypot(c[1] - m[1])) + r)
            .fold(0.0, f64::max);
        (m, radius)
    };
    for k in rest {
        let r = d[*k] / 2.0;
        let mut candidates: Vec<[f64; 2]> = Vec::new();
        for (a, ra) in &placed {
            for k in 0..24 {
                let t = f64::from(k) * std::f64::consts::PI / 12.0;
                candidates.push([a[0] + (ra + r) * t.cos(), a[1] + (ra + r) * t.sin()]);
            }
        }
        // Tangent to two placed circles: the intersections of their grown circles.
        for (i, (a, ra)) in placed.iter().enumerate() {
            for (b, rb) in &placed[i + 1..] {
                let (r1, r2) = (ra + r, rb + r);
                let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
                let dist = dx.hypot(dy);
                if dist < 1e-12 || dist > r1 + r2 || dist < (r1 - r2).abs() {
                    continue;
                }
                let along = (r1 * r1 - r2 * r2 + dist * dist) / (2.0 * dist);
                let h = (r1 * r1 - along * along).max(0.0).sqrt();
                let (ux, uy) = (dx / dist, dy / dist);
                let base = [a[0] + along * ux, a[1] + along * uy];
                candidates.push([base[0] - h * uy, base[1] + h * ux]);
                candidates.push([base[0] + h * uy, base[1] - h * ux]);
            }
        }
        let best = candidates
            .into_iter()
            .filter(|c| {
                placed
                    .iter()
                    .all(|(p, rp)| (c[0] - p[0]).hypot(c[1] - p[1]) >= rp + r - 1e-9)
            })
            .map(|c| {
                let mut with = placed.clone();
                with.push((c, r));
                (enclosing(&with).1, c)
            })
            .min_by(|x, y| x.0.total_cmp(&y.0))
            .map(|(_, c)| c)
            .expect("a circle touching the largest one never overlaps the others");
        placed.push((best, r));
    }
    let (m, radius) = enclosing(&placed);
    for (k, (c, _)) in order.iter().zip(&placed) {
        middles[*k] = [c[0] - m[0], c[1] - m[1]];
    }
    (middles, 2.0 * radius)
}

/// The diameter by [`virtual_places`]: slower than the table and closer to the real content.
pub fn virtual_diameter(d: &[f64]) -> Option<f64> {
    Some(virtual_places(d).1).filter(|x| *x > 0.0)
}

/// Bundle `o`'s diameter with `members`: by its document's method (HDOC-073), else its
/// empty diameter.
fn diameter_of(doc: &Document, o: &Object, members: &[ObjectId]) -> f64 {
    let ds: Vec<f64> = members
        .iter()
        .filter_map(|m| doc.get(*m))
        .map(|m| outside(doc, m))
        .filter(|d| *d > 0.0)
        .collect();
    let method = o
        .parent
        .and_then(|d| doc.get(d))
        .map_or("", |d| d.text(DIAMETER_METHOD_KEY));
    let computed = if method == VIRTUAL {
        virtual_diameter(&ds)
    } else {
        bundle_diameter(&ds)
    };
    computed.unwrap_or_else(|| {
        o.get(hpa::EMPTY_DIAMETER_KEY)
            .and_then(Value::as_dec)
            .unwrap_or(hpa::DEFAULT_BUNDLE_DIAMETER)
    })
}

/// The pieces of path `o`'s way in order (ADR-0156): each with the organizer it runs through,
/// none where it runs by itself, and its length. Unrouted it is its own curve; routed, it
/// goes from its start to the first segment, along the segments, and on to its end.
pub fn pieces(doc: &Document, o: &Object) -> Vec<(Option<ObjectId>, f64)> {
    if routed(o).is_empty() {
        return vec![(None, hpa::evaluate(doc, o).length())];
    }
    let [before, behind] = crate::harness_course::leads(doc, o);
    let own = |points: &[hpath::ControlPoint]| hpa::evaluate_through(o, points).length();
    let (Some(start), Some(end)) = (before.last(), behind.first()) else {
        return Vec::new();
    };
    let mut out = vec![(None, own(&before))];
    let mut at = start.at;
    for run in crate::harness_course::runs(doc, o) {
        let s = run.segment;
        let Some(org) = doc.get(s.organizer) else {
            continue;
        };
        // HWS-025: a twist holds its span times its twist factor.
        let factor = if kind(org) == "twist" {
            hpa::twist_factor(org)
        } else {
            1.0
        };
        out.push((None, (run.from - at).length()));
        // HWS-003: a cable's level runs as the levels above it do.
        let long = if crate::harness_course::level(org) {
            raw_length(doc, org)
        } else if run.part {
            (run.to - run.from).length()
        } else {
            span(doc, org, s.index)
        };
        out.push((Some(org.id), long * factor));
        at = run.to;
    }
    out.push((None, (end.at - at).length()));
    out.push((None, own(&behind)));
    out
}

/// The raw length of path `o`: its [`pieces`] together.
pub fn raw_length(doc: &Document, o: &Object) -> f64 {
    pieces(doc, o).iter().map(|(_, l)| l).sum()
}

/// The global extra length of path `o`, mm: its document's fixed one (HPRJ-094) and the
/// share the range of its raw length adds (HDOC-074).
pub fn global_extra(doc: &Document, o: &Object) -> f64 {
    let Some(d) = o.parent.and_then(|d| doc.get(d)) else {
        return 0.0;
    };
    let raw = raw_length(doc, o);
    d.get(EXTRA_LENGTH_KEY)
        .and_then(Value::as_dec)
        .unwrap_or(0.0)
        + raw * range_percent(d.text(EXTRA_RANGES_KEY), raw) / 100.0
}

/// The fixed extra length of the pin at end `side`, mm (ADR-0154).
pub fn pin_extra(doc: &Document, o: &Object, side: EndSide) -> f64 {
    let End::Pin { placement, pin } = hpa::end(o, side) else {
        return 0.0;
    };
    let Some(p) = doc.get(placement) else {
        return 0.0;
    };
    let Some(part) =
        crate::part_reference::stored(doc, p.text(hd::PART_KEY), p.text(hd::VARIANT_KEY))
    else {
        return 0.0;
    };
    doc.get(pin)
        .and_then(|pin| pn::setting(part, pin, "part.harness_extra_length"))
        .and_then(|v| v.as_quantity().map(|q| q.base).or_else(|| v.as_dec()))
        .unwrap_or(0.0)
}

/// A wire's Length (HPRJ-094, ADR-0156): its raw length, the document's global extra length,
/// its pins' fixed extra lengths and its loops' lengths (HPRJ-082), up to the next multiple
/// of the project's rounding step (HDOC-068). Never stored.
pub fn length(doc: &Document, o: &Object) -> f64 {
    crate::harness_reports::rounded(doc, exact_length(doc, o))
}

/// [`length`] before it is rounded.
pub fn exact_length(doc: &Document, o: &Object) -> f64 {
    raw_length(doc, o)
        + global_extra(doc, o)
        + pin_extra(doc, o, EndSide::A)
        + pin_extra(doc, o, EndSide::B)
        + crate::harness_loops::embedded(doc, o)
}

/// The extra length ranges of HDOC-074 as text: `(upper bound mm, percent)` ascending; bad
/// lines are left out.
pub fn extra_ranges(text: &str) -> Vec<(f64, f64)> {
    let mut v: Vec<(f64, f64)> = text
        .lines()
        .filter_map(|l| {
            let (b, p) = l.split_once('=')?;
            Some((b.trim().parse().ok()?, p.trim().parse().ok()?))
        })
        .filter(|(b, _): &(f64, f64)| *b > 0.0)
        .collect();
    v.sort_by(|a, b| a.0.total_cmp(&b.0));
    v
}

/// The percentage ranges `text` give a raw length of `raw` mm: the first range reaching it,
/// beyond the last the last one's; 0 without ranges.
pub fn range_percent(text: &str, raw: f64) -> f64 {
    let r = extra_ranges(text);
    r.iter()
        .find(|(b, _)| raw <= *b)
        .or(r.last())
        .map_or(0.0, |(_, p)| *p)
}

/// The paths of `document` the Auto route command takes (HPRJ-053): All, Wires, Cables or
/// the selection, routable kinds only.
pub fn routable(
    doc: &Document,
    document: ObjectId,
    scope: Scope,
    selection: &[ObjectId],
) -> Vec<ObjectId> {
    doc.children(document)
        .filter(|o| o.class == hd::PATH_CLASS)
        .filter(|o| match scope {
            Scope::All => true,
            Scope::Wires => kind(o) == "wire",
            Scope::Cables => kind(o) == "cable",
            Scope::Selection => selection.contains(&o.id),
        })
        .filter(|o| ["wire", "cable", "bundle"].contains(&kind(o)))
        .map(|o| o.id)
        .collect()
}

/// How near a click ray must pass a leading part's way to pick it, mm.
const LEADING_REACH: f64 = 10.0;

/// The distance between the ray from `origin` along unit `dir` and segment `a` to `b`.
fn ray_gap(origin: Vec3, dir: Vec3, a: Vec3, b: Vec3) -> f64 {
    let u = b - a;
    let w = a - origin;
    let (uu, ud) = (u.dot(u), u.dot(dir));
    let (uw, dw) = (u.dot(w), dir.dot(w));
    let den = uu - ud * ud;
    let s = if den.abs() < 1e-12 {
        0.0
    } else {
        ((ud * dw - uw) / den).clamp(0.0, 1.0)
    };
    // The ray's parameter for the point of the segment, kept in front of the eye.
    let p = a + u * s;
    let t = (p - origin).dot(dir).max(0.0);
    (p - (origin + dir * t)).length()
}

/// The organizer segment a click ray passes nearest (HPRJ-054: Manual route's targets),
/// within the organizer's radius and the connection threshold; segments are taken straight
/// between their two points.
pub fn pick_segment(
    doc: &Document,
    document: ObjectId,
    origin: Vec3,
    dir: Vec3,
) -> Option<Segment> {
    let tol = threshold(doc, document);
    let dir = dir.normalized();
    let gap = |a, b| ray_gap(origin, dir, a, b);
    organizers(doc, document)
        .flat_map(|o| {
            let within = match crate::harness_leading::kind(o) {
                // A way inside the part is hidden by it: near is enough.
                Some(_) => LEADING_REACH,
                None => {
                    let d = o.get(hpa::DIAMETER_KEY).and_then(Value::as_dec);
                    d.unwrap_or(0.0) / 2.0
                }
            };
            crate::harness_course::segments(doc, o)
                .into_iter()
                .map(move |(s, [a, b])| (s, gap(a, b), within + tol))
        })
        .filter(|(_, d, within)| d <= within)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(s, _, _)| s)
}

/// The stretch of path `id` between two of its own points a click ray passes, by its number
/// (HPRJ-055: the source segment of Route path segment).
pub fn pick_stretch(doc: &Document, id: ObjectId, origin: Vec3, dir: Vec3) -> Option<usize> {
    let o = doc.get(id)?;
    let points = hpa::points(doc, o);
    let reach = outside(doc, o) / 2.0 + DEFAULT_THRESHOLD;
    points
        .windows(2)
        .map(|w| ray_gap(origin, dir.normalized(), w[0].at, w[1].at))
        .enumerate()
        .filter(|(_, d)| *d <= reach)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(k, _)| k)
}

/// What Auto route takes (HPRJ-053).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    All,
    Selection,
    Wires,
    Cables,
}

#[cfg(test)]
mod tests {
    #[test]
    fn virtual_placing_gives_its_own_diameter_and_ranges_their_percent() {
        // HDOC-073 AC: virtual placing differs from the table.
        assert_eq!(virtual_diameter(&[4.0]), Some(4.0));
        assert!((virtual_diameter(&[2.0, 2.0]).unwrap() - 4.0).abs() < 1e-9);
        let three = [2.0, 2.0, 2.0];
        let (v, t) = (
            virtual_diameter(&three).unwrap(),
            bundle_diameter(&three).unwrap(),
        );
        assert!(
            v >= t - 1e-9 && (v - t).abs() > 1e-3,
            "virtual {v} table {t}"
        );
        assert_eq!(virtual_diameter(&[]), None);
        // HDOC-074 AC: 1 % up to 1 m, 2 % up to 5 m and beyond.
        let r = "5000=2\n1000=1\nbad";
        assert_eq!(extra_ranges(r), vec![(1000.0, 1.0), (5000.0, 2.0)]);
        assert_eq!(range_percent(r, 800.0), 1.0);
        assert_eq!(range_percent(r, 1000.0), 1.0);
        assert_eq!(range_percent(r, 3000.0), 2.0);
        assert_eq!(range_percent(r, 9000.0), 2.0);
        assert_eq!(range_percent("", 9000.0), 0.0);
    }

    use super::*;
    use crate::command::apply_raw;
    use crate::harness_library::ItemType;
    use crate::harness_paths::{Draft, PathKind};
    use seized_geom::harness_path::Interpolation;

    struct Fixture {
        doc: Document,
        document: ObjectId,
        x1: (ObjectId, ObjectId),
        x2: (ObjectId, ObjectId),
    }

    /// Two connectors X1 at the origin and X2 at x = 200, each with one pin whose fixed
    /// extra length is 3; wires of outside diameter 2.
    fn fixture() -> Fixture {
        let mut doc = Document::new();
        let d = Object::new(crate::harness_project::DOCUMENT_CLASS);
        let document = d.id;
        doc.insert(d);
        // The project's parts copy.
        let root = Object::new(crate::props::class::PROJECT);
        let mut store = Object::new(crate::parts::DATABASE_CLASS);
        store.parent = Some(root.id);
        let sid = store.id;
        doc.insert(root);
        doc.insert(store);
        let mut part = Object::new(crate::parts::CLASS);
        part.parent = Some(sid);
        part.props
            .insert_raw(crate::parts::NUMBER_KEY, 0, Value::Text("C".into()));
        part.props
            .insert_raw("part.harness_extra_length", 0, Value::Dec(3.0));
        let mut pin = Object::new(pn::PIN_CLASS);
        pin.parent = Some(part.id);
        pin.props
            .insert_raw(pn::DESIGNATION_KEY, 0, Value::Text("1".into()));
        let mut wire = Object::new(crate::parts::CLASS);
        wire.parent = Some(sid);
        wire.props
            .insert_raw(crate::parts::NUMBER_KEY, 0, Value::Text("W".into()));
        wire.props
            .insert_raw(pn::OUTSIDE_DIAMETER_KEY, 0, Value::Dec(2.0));
        let pin_id = pin.id;
        for o in [part, pin, wire] {
            doc.insert(o);
        }
        let (x1, c1) = hd::new_placement(document, "C", "", ItemType::Connector, "X1", [0.0; 3]);
        let (x2, c2) = hd::new_placement(
            document,
            "C",
            "",
            ItemType::Connector,
            "X2",
            [200.0, 0.0, 0.0],
        );
        apply_raw(&mut doc, vec![c1, c2]);
        Fixture {
            doc,
            document,
            x1: (x1, pin_id),
            x2: (x2, pin_id),
        }
    }

    fn path(f: &mut Fixture, kind: PathKind, a: End, pts: &[[f64; 3]], b: End) -> ObjectId {
        let mut d = Draft::new(kind, Interpolation::RoundedCorners);
        d.start = Some(a);
        d.points = pts.to_vec();
        let part = (kind == PathKind::Wire).then_some(("W", ""));
        let (id, cs) = hpa::finish(&f.doc, f.document, &d, b, part).unwrap();
        apply_raw(&mut f.doc, cs);
        id
    }

    fn pin(p: (ObjectId, ObjectId)) -> End {
        End::Pin {
            placement: p.0,
            pin: p.1,
        }
    }

    const BUNDLES: Targets = Targets {
        into_bundles: true,
        into_cables: false,
        into_trays: false,
        into_ducts: false,
        into_leading: false,
        into_clips: false,
        control_points: false,
    };

    #[test]
    fn the_toggles_enable_the_commands() {
        // T10.9 AC: with all options off the commands are disabled; Into bundles enables.
        assert!(!Targets::default().enabled());
        assert!(
            !Targets {
                control_points: true,
                ..Targets::default()
            }
            .enabled()
        );
        assert!(BUNDLES.enabled());
        assert!(may_contain("bundle", "wire") && may_contain("cable", "wire"));
        assert!(!may_contain("wire", "bundle") && !may_contain("cable", "bundle"));
    }

    #[test]
    fn a_stand_alone_wire_auto_routes_into_the_bundle_between_its_connectors() {
        let mut f = fixture();
        let (p1, p2) = (pin(f.x1), pin(f.x2));
        // A bundle from X1 to X2 in two segments, and a wire straight between them with one
        // control point of its own.
        let b = path(
            &mut f,
            PathKind::Bundle,
            End::Free([0.0; 3]),
            &[[100.0, 50.0, 0.0]],
            End::Free([200.0, 0.0, 0.0]),
        );
        let w = path(&mut f, PathKind::Wire, p1, &[[100.0, -20.0, 0.0]], p2);
        let cs = auto_route(&f.doc, f.document, w, &BUNDLES).unwrap();
        apply_raw(&mut f.doc, cs);
        let o = f.doc.get(w).unwrap();
        assert_eq!(
            routed(o),
            vec![
                Segment {
                    organizer: b,
                    index: 0
                },
                Segment {
                    organizer: b,
                    index: 1
                }
            ]
        );
        // T10.9 AC: listed by both segments' bundle; its own control point is gone.
        assert_eq!(content(&f.doc, f.document, b), vec![w]);
        assert!(hpa::control_points(&f.doc, w).is_empty());
        // T10.9 AC: Length is the routed segment lengths plus both pins' extra lengths.
        let seg = 2.0 * (100.0f64 * 100.0 + 50.0 * 50.0).sqrt();
        let o = f.doc.get(w).unwrap();
        assert!(
            (raw_length(&f.doc, o) - seg).abs() < 1e-6,
            "{}",
            raw_length(&f.doc, o)
        );
        assert!((length(&f.doc, o) - (seg + 6.0)).abs() < 1e-6);
        // T10.9 AC: with Into bundles off Unroute leaves the wire in its bundle.
        let cables = Targets {
            into_cables: true,
            ..Targets::default()
        };
        let cs = unroute(&f.doc, f.document, w, &cables).unwrap();
        apply_raw(&mut f.doc, cs);
        assert_eq!(routed(f.doc.get(w).unwrap()).len(), 2);
        let cs = unroute(&f.doc, f.document, w, &BUNDLES).unwrap();
        apply_raw(&mut f.doc, cs);
        assert!(routed(f.doc.get(w).unwrap()).is_empty());
        assert!(auto_route(&f.doc, f.document, w, &Targets::default()).is_err());
    }

    #[test]
    fn manual_routing_and_diameters() {
        let mut f = fixture();
        let (p1, p2) = (pin(f.x1), pin(f.x2));
        let b = path(
            &mut f,
            PathKind::Bundle,
            End::Free([0.0; 3]),
            &[[100.0, 0.0, 0.0]],
            End::Free([200.0, 0.0, 0.0]),
        );
        f.doc
            .get_mut(b)
            .unwrap()
            .props
            .insert_raw(hpa::EMPTY_DIAMETER_KEY, 0, Value::Dec(1.0));
        let w1 = path(&mut f, PathKind::Wire, p1, &[], p2);
        let w2 = path(&mut f, PathKind::Wire, p1, &[], p2);
        // T10.9 AC: routed manually through two consecutive segments, listed by both.
        let route = [
            Segment {
                organizer: b,
                index: 0,
            },
            Segment {
                organizer: b,
                index: 1,
            },
        ];
        let cs = manual_route(&f.doc, f.document, w1, &route, &BUNDLES).unwrap();
        apply_raw(&mut f.doc, cs);
        assert_eq!(content(&f.doc, f.document, b), vec![w1]);
        // T10.9 AC: two wires pulled through the empty bundle update its diameter.
        let cs = manual_route(&f.doc, f.document, w2, &route, &BUNDLES).unwrap();
        apply_raw(&mut f.doc, cs);
        let d = f
            .doc
            .get(b)
            .unwrap()
            .get(hpa::DIAMETER_KEY)
            .and_then(Value::as_dec)
            .unwrap();
        assert!((d - 4.0).abs() < 1e-9, "{d}");
        // Segments that do not join are refused, and so is a wire as an organizer.
        let far = path(
            &mut f,
            PathKind::Bundle,
            End::Free([0.0, 500.0, 0.0]),
            &[],
            End::Free([200.0, 500.0, 0.0]),
        );
        let gap = [
            Segment {
                organizer: b,
                index: 0,
            },
            Segment {
                organizer: far,
                index: 0,
            },
        ];
        assert!(manual_route(&f.doc, f.document, w1, &gap, &BUNDLES).is_err());
        let bad = [Segment {
            organizer: w2,
            index: 0,
        }];
        assert!(manual_route(&f.doc, f.document, w1, &bad, &BUNDLES).is_err());
        // Unrouting both leaves the empty diameter.
        for w in [w1, w2] {
            let cs = unroute(&f.doc, f.document, w, &BUNDLES).unwrap();
            apply_raw(&mut f.doc, cs);
        }
        let d = f
            .doc
            .get(b)
            .unwrap()
            .get(hpa::DIAMETER_KEY)
            .and_then(Value::as_dec);
        assert_eq!(d, Some(1.0));
    }

    #[test]
    fn a_routed_bundle_loses_its_added_control_point() {
        // T10.9 AC: a bundle's added control point is removed when the bundle is routed
        // through another bundle.
        let mut f = fixture();
        let outer = path(
            &mut f,
            PathKind::Bundle,
            End::Free([0.0; 3]),
            &[],
            End::Free([200.0, 0.0, 0.0]),
        );
        let inner = path(
            &mut f,
            PathKind::Bundle,
            End::Free([0.0, 2.0, 0.0]),
            &[],
            End::Free([200.0, 2.0, 0.0]),
        );
        let cs = hpa::add_control_point(&f.doc, f.doc.get(inner).unwrap(), [100.0, 10.0, 0.0]);
        apply_raw(&mut f.doc, cs);
        assert_eq!(hpa::control_points(&f.doc, inner).len(), 1);
        let cs = auto_route(&f.doc, f.document, inner, &BUNDLES).unwrap();
        apply_raw(&mut f.doc, cs);
        assert!(hpa::control_points(&f.doc, inner).is_empty());
        assert_eq!(content(&f.doc, f.document, outer), vec![inner]);
        // With the Control points option the point stays.
        let keep = Targets {
            control_points: true,
            ..BUNDLES
        };
        let cs = hpa::add_control_point(&f.doc, f.doc.get(inner).unwrap(), [100.0, 10.0, 0.0]);
        apply_raw(&mut f.doc, cs);
        let cs = auto_route(&f.doc, f.document, inner, &keep).unwrap();
        apply_raw(&mut f.doc, cs);
        assert_eq!(hpa::control_points(&f.doc, inner).len(), 1);
    }

    #[test]
    fn a_click_picks_the_segment_under_it() {
        let mut f = fixture();
        let b = path(
            &mut f,
            PathKind::Bundle,
            End::Free([0.0; 3]),
            &[[100.0, 0.0, 0.0]],
            End::Free([200.0, 0.0, 0.0]),
        );
        let down = Vec3 {
            x: 0.0,
            y: 0.0,
            z: -1.0,
        };
        let at = |x: f64| Vec3 {
            x,
            y: 1.0,
            z: 100.0,
        };
        assert_eq!(
            pick_segment(&f.doc, f.document, at(150.0), down),
            Some(Segment {
                organizer: b,
                index: 1
            })
        );
        assert_eq!(
            pick_segment(&f.doc, f.document, at(30.0), down),
            Some(Segment {
                organizer: b,
                index: 0
            })
        );
        let away = Vec3 {
            x: 50.0,
            y: 300.0,
            z: 100.0,
        };
        assert_eq!(pick_segment(&f.doc, f.document, away, down), None);
    }

    #[test]
    fn the_table_method() {
        assert_eq!(bundle_diameter(&[]), None);
        assert_eq!(bundle_diameter(&[2.0]), Some(2.0));
        assert_eq!(bundle_diameter(&[2.0, 2.0]), Some(4.0));
        assert!((bundle_diameter(&[2.0; 7]).unwrap() - 6.0).abs() < 1e-9);
        // Beyond the table, by the area.
        let d = bundle_diameter(&[1.0; 40]).unwrap();
        assert!((d - (40.0f64 / 0.8).sqrt()).abs() < 1e-9);
    }

    #[test]
    fn one_segment_routed_and_unrouted_and_a_wire_routed_across_a_gap_within_the_threshold() {
        let mut f = fixture();
        let (p1, p2) = (pin(f.x1), pin(f.x2));
        // Two bundles end to end with a 4 mm gap (threshold 5), and a third 20 mm on.
        let b1 = path(
            &mut f,
            PathKind::Bundle,
            End::Free([0.0; 3]),
            &[[50.0, 0.0, 0.0]],
            End::Free([100.0, 0.0, 0.0]),
        );
        let b2 = path(
            &mut f,
            PathKind::Bundle,
            End::Free([104.0, 0.0, 0.0]),
            &[],
            End::Free([200.0, 0.0, 0.0]),
        );
        let b3 = path(
            &mut f,
            PathKind::Bundle,
            End::Free([220.0, 0.0, 0.0]),
            &[],
            End::Free([300.0, 0.0, 0.0]),
        );
        let w = path(&mut f, PathKind::Wire, p1, &[[60.0, -30.0, 0.0]], p2);
        // HPRJ-055 AC: one segment of the wire through b1's second segment, its control
        // point kept, and out again.
        let seg = Segment {
            organizer: b1,
            index: 1,
        };
        let cs = route_segment(&f.doc, f.document, w, None, seg, &BUNDLES).unwrap();
        apply_raw(&mut f.doc, cs);
        assert_eq!(routed(f.doc.get(w).unwrap()), vec![seg]);
        assert_eq!(hpa::control_points(&f.doc, w).len(), 1);
        assert!(f.doc.get(b1).unwrap().get(hpa::DIAMETER_KEY).is_some());
        assert!(route_segment(&f.doc, f.document, w, None, seg, &BUNDLES).is_err());
        // A segment joining the first one goes in front of it.
        let first = Segment {
            organizer: b1,
            index: 0,
        };
        let cs = route_segment(&f.doc, f.document, w, None, first, &BUNDLES).unwrap();
        apply_raw(&mut f.doc, cs);
        assert_eq!(routed(f.doc.get(w).unwrap()), vec![first, seg]);
        let cs = unroute_segment(&f.doc, f.document, w, seg).unwrap();
        apply_raw(&mut f.doc, cs);
        assert_eq!(routed(f.doc.get(w).unwrap()), vec![first]);
        assert!(unroute_segment(&f.doc, f.document, w, seg).is_err());
        // HPRJ-056 AC: from b1's start to b2's end across the 4 mm gap.
        let v = |x: f64| seized_geom::view3d::v3(x, 0.0, 0.0);
        let cs = route_between(&f.doc, f.document, w, v(1.0), v(199.0), &BUNDLES).unwrap();
        apply_raw(&mut f.doc, cs);
        let through: Vec<ObjectId> = routed(f.doc.get(w).unwrap())
            .iter()
            .map(|s| s.organizer)
            .collect();
        assert_eq!(through, vec![b1, b1, b2]);
        // Not across the 20 mm gap to b3, and nothing changes.
        assert!(route_between(&f.doc, f.document, w, v(0.0), v(300.0), &BUNDLES).is_err());
        assert!(
            !routed(f.doc.get(w).unwrap())
                .iter()
                .any(|s| s.organizer == b3)
        );
        // A point far from every organizer is refused.
        assert!(
            route_between(
                &f.doc,
                f.document,
                w,
                v(0.0),
                v(160.0) + seized_geom::view3d::v3(0.0, 90.0, 0.0),
                &BUNDLES
            )
            .is_err()
        );
    }

    #[test]
    fn a_denied_class_keeps_auto_routing_out_and_manual_routing_overrides_it() {
        use crate::harness_route_class as rc;
        let mut f = fixture();
        let (p1, p2) = (pin(f.x1), pin(f.x2));
        let b = path(
            &mut f,
            PathKind::Bundle,
            End::Free([0.0; 3]),
            &[],
            End::Free([200.0, 0.0, 0.0]),
        );
        let w = path(&mut f, PathKind::Wire, p1, &[], p2);
        // HPRJ-058 AC: class HV denied on the bundle; the wire is HV.
        apply_raw(
            &mut f.doc,
            rc::set_filter(b, rc::Mode::Deny, &["HV".into()]),
        );
        apply_raw(&mut f.doc, vec![rc::set_classes(w, &["hv".into()])]);
        assert_eq!(rc::classes(&f.doc, f.doc.get(w).unwrap()), vec!["hv"]);
        assert!(auto_route(&f.doc, f.document, w, &BUNDLES).is_err());
        let seg = Segment {
            organizer: b,
            index: 0,
        };
        let cs = manual_route(&f.doc, f.document, w, &[seg], &BUNDLES).unwrap();
        apply_raw(&mut f.doc, cs);
        assert_eq!(routed(f.doc.get(w).unwrap()), vec![seg]);
        // An allow-list of LV keeps the HV wire out too; the library wire's own class
        // counts, so a wire part of class LV gets in.
        apply_raw(
            &mut f.doc,
            rc::set_filter(b, rc::Mode::Allow, &["LV".into()]),
        );
        assert!(auto_route(&f.doc, f.document, w, &BUNDLES).is_err());
        apply_raw(&mut f.doc, vec![rc::set_classes(w, &[])]);
        let part = crate::part_reference::stored(&f.doc, "W", "").unwrap().id;
        apply_raw(
            &mut f.doc,
            vec![Change::set(
                part,
                pn::ELECTRICAL_CLASS_KEY,
                Value::Text("LV".into()),
            )],
        );
        assert!(auto_route(&f.doc, f.document, w, &BUNDLES).is_ok());
        assert_eq!(rc::known(&f.doc, f.document), vec!["LV"]);
    }

    #[test]
    fn a_twist_with_factor_1_2_holds_12_cm_of_wire_in_10_cm_and_auto_route_skips_it() {
        let mut f = fixture();
        let (p1, p2) = (pin(f.x1), pin(f.x2));
        let t = path(
            &mut f,
            PathKind::Twist,
            End::Free([50.0, 0.0, 0.0]),
            &[],
            End::Free([150.0, 0.0, 0.0]),
        );
        assert_eq!(f.doc.get(t).unwrap().text(hd::NAME_KEY), "TW1");
        apply_raw(
            &mut f.doc,
            vec![Change::set(t, hpa::TWIST_FACTOR_KEY, Value::Dec(1.2))],
        );
        let w = path(&mut f, PathKind::Wire, p1, &[], p2);
        // HWS-025: fully automatic routing does not go through twists.
        assert!(auto_route(&f.doc, f.document, w, &BUNDLES).is_err());
        let seg = Segment {
            organizer: t,
            index: 0,
        };
        let cs = manual_route(&f.doc, f.document, w, &[seg], &BUNDLES).unwrap();
        apply_raw(&mut f.doc, cs);
        // HWS-025 AC: 50 mm in, 100 mm of twist holding 120 mm, 50 mm out.
        assert!((raw_length(&f.doc, f.doc.get(w).unwrap()) - 220.0).abs() < 1e-9);
        // The twist takes its diameter from its content, as a bundle does.
        assert!(f.doc.get(t).unwrap().get(hpa::DIAMETER_KEY).is_some());
        assert!(is_organizer("twist") && may_contain("bundle", "twist"));
    }
}
