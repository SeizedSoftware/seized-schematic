//! Cable ties and labels (T10.46; spec HWS-012, HWS-013, HPRJ-083, HPRJ-089): parts sitting
//! on a path at a length along it (ties on bundles, labels on bundles, cables and wires),
//! of the path's wire harness; placed at a length or offset from a control point; Repeat
//! cable tie spreads ties evenly by a count or a spacing, the other derived.

use seized_geom::view3d::Vec3;

use crate::command::Change;
use crate::harness_doc as hd;
use crate::harness_groups as hg;
use crate::harness_library::{self as hl, ItemType};
use crate::harness_navigator as hn;
use crate::harness_paths::{self as hpa, End, EndSide};
use crate::harness_special::{LabelPlace, resolve_label};
use crate::object::{Document, Object, ObjectId};
use crate::parts::Part;
use crate::value::Value;

/// On a tie or label: the path it sits on, and how far along it, mm.
pub const ON_PATH_KEY: &str = "harness_placement.on_path";
pub const AT_LENGTH_KEY: &str = "harness_placement.at_length";

/// The surface protection a tie was put on (HPRJ-083): Repeat spreads the ties over what it
/// covers.
pub const ON_PROTECTION_KEY: &str = "harness_placement.on_protection";
/// A tie nearer to a control point than this, mm, sits on it.
const ON_POINT: f64 = 0.5;

/// The line of path `o`: a wire or cable through its organizers.
fn line(doc: &Document, o: &Object) -> Vec<Vec3> {
    if crate::harness_routing::routed(o).is_empty() {
        hpa::evaluate(doc, o).polyline
    } else {
        crate::harness_course::course(doc, o)
    }
}

/// How long path `o` is where ties and labels sit on it.
pub fn length(doc: &Document, o: &Object) -> f64 {
    line(doc, o)
        .windows(2)
        .map(|w| (w[1] - w[0]).length())
        .sum()
}

/// The point `length` mm along path `o`.
pub fn point_at(doc: &Document, o: &Object, length: f64) -> Option<[f64; 3]> {
    let line = line(doc, o);
    let mut left = length;
    for w in line.windows(2) {
        let d = (w[1] - w[0]).length();
        if left <= d && d > 0.0 {
            let p = w[0] + (w[1] - w[0]) * (left / d);
            return Some([p.x, p.y, p.z]);
        }
        left -= d;
    }
    None
}

/// Where label `label` sits (HPRT-032): what its text's variables stand for. Without a path
/// nothing is known.
pub fn label_place(doc: &Document, label: &Object) -> LabelPlace {
    let Some(carrier) = ObjectId::parse(label.text(ON_PATH_KEY)).and_then(|p| doc.get(p)) else {
        return LabelPlace::default();
    };
    let name = |o: &Object| o.text(hd::NAME_KEY).to_string();
    let end = |side| match hpa::end(carrier, side) {
        End::Pin { placement, pin } => (
            doc.get(placement).map(name).unwrap_or_default(),
            doc.get(pin)
                .map(|p| p.text(crate::harness_pins::DESIGNATION_KEY).to_string())
                .unwrap_or_default(),
        ),
        End::Aux(a) => (doc.get(a).map(name).unwrap_or_default(), String::new()),
        End::Free(_) => Default::default(),
    };
    let ((connector_1, pin_1), (connector_2, pin_2)) = (end(EndSide::A), end(EndSide::B));
    let cable = crate::harness_cable_place::cable_of(carrier)
        .filter(|c| *c != carrier.id)
        .and_then(|c| doc.get(c));
    // A cable's wire has no version of its own: the cable's.
    let version = [Some(carrier), cable]
        .into_iter()
        .flatten()
        .map(|o| o.text(hpa::VARIANT_KEY))
        .find(|v| !v.is_empty())
        .unwrap_or_default();
    LabelPlace {
        name: name(carrier),
        version: version.to_string(),
        connector_1,
        connector_2,
        pin_1,
        pin_2,
        parent_cable: cable.map(name).unwrap_or_default(),
    }
}

/// The text of placed label `label` with its variables resolved (HPRT-032); empty when its
/// part has none.
pub fn label_text(doc: &Document, label: &Object) -> String {
    crate::part_reference::stored(doc, label.text(hd::PART_KEY), label.text(hd::VARIANT_KEY))
        .map(|part| resolve_label(doc, part, &label_place(doc, label)))
        .unwrap_or_default()
}

/// The variables placed label `label`'s text holds, each with its name and what it stands
/// for there (HPRT-032).
pub fn label_values(doc: &Document, label: &Object) -> Vec<(&'static str, String)> {
    let Some(part) =
        crate::part_reference::stored(doc, label.text(hd::PART_KEY), label.text(hd::VARIANT_KEY))
    else {
        return Vec::new();
    };
    let text = part.text(crate::harness_special::LABEL_TEXT_KEY);
    crate::harness_special::LABEL_VARIABLES
        .iter()
        .zip(crate::harness_special::label_values(
            doc,
            part,
            &label_place(doc, label),
        ))
        .filter(|((variable, _), _)| text.contains(variable))
        .map(|((_, name), value)| (*name, value))
        .collect()
}

/// How far along path `o` its point nearest `at` lies, mm.
pub fn length_at(doc: &Document, o: &Object, at: Vec3) -> f64 {
    let mut best = (f64::MAX, 0.0);
    let mut walked = 0.0;
    for w in line(doc, o).windows(2) {
        let ab = w[1] - w[0];
        let d = ab.length();
        let t = if d > 0.0 {
            ((at - w[0]).dot(ab) / (d * d)).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let gap = (w[0] + ab * t - at).length();
        if gap < best.0 {
            best = (gap, walked + d * t);
        }
        walked += d;
    }
    best.1
}

/// Whether a part of type `t` may sit on a path of kind `kind` (HWS-012, HWS-013): ties on
/// bundles, labels on bundles, cables and wires.
fn may_sit(t: ItemType, kind: &str) -> bool {
    match t {
        ItemType::CableTie => kind == "bundle",
        ItemType::Label => matches!(kind, "bundle" | "cable" | "wire"),
        _ => false,
    }
}

/// Place a cable tie or label (HWS-012, HWS-013): part `part` (the project's copy) on path
/// `path` at `length` mm along it, of the path's wire harness.
pub fn place(
    doc: &Document,
    document: ObjectId,
    part: &Object,
    path: ObjectId,
    length: f64,
) -> Result<(ObjectId, Vec<Change>), String> {
    let t = hl::item_type(part).ok_or("The part has no harness type")?;
    let p = doc.get(path).ok_or("No such path")?;
    if !may_sit(t, p.text(hd::PATH_KIND_KEY)) {
        return Err(format!(
            "A {} does not go on a {}",
            t.label().to_lowercase(),
            p.text(hd::PATH_KIND_KEY)
        ));
    }
    let at = point_at(doc, p, length).ok_or("The length is beyond the path")?;
    let (name, counter) = hn::next_designation(doc, document, t);
    let (id, c) = hd::new_placement(
        document,
        Part(part).number(),
        Part(part).variant(),
        t,
        &name,
        at,
    );
    let mut out = vec![c];
    out.extend(counter);
    out.push(Change::set(
        id,
        ON_PATH_KEY,
        Value::Text(path.0.to_string()),
    ));
    out.push(Change::set(id, AT_LENGTH_KEY, Value::Dec(length)));
    if let Some(h) = p.get(hg::MEMBER_KEY) {
        out.push(Change::set(id, hg::MEMBER_KEY, h.clone()));
    }
    Ok((id, out))
}

/// Place offset from control point `cp` (HWS-012, HWS-013): `distance` mm towards the
/// path's end (`forward`) or its start, within the control point's segment.
pub fn place_from_point(
    doc: &Document,
    document: ObjectId,
    part: &Object,
    cp: ObjectId,
    forward: bool,
    distance: f64,
) -> Result<(ObjectId, Vec<Change>), String> {
    let c = doc
        .get(cp)
        .filter(|c| c.class == hpa::CONTROL_POINT_CLASS)
        .ok_or("Choose a control point")?;
    let path = c.parent.and_then(|p| doc.get(p)).ok_or("No such path")?;
    let cps = hpa::control_points(doc, path.id);
    let k = cps.iter().position(|x| x.id == cp).ok_or("No such point")?;
    let pts = hpa::points(doc, path);
    let (here, there) = (
        pts[k + 1].at,
        if forward { pts[k + 2].at } else { pts[k].at },
    );
    let base = length_at(doc, path, here);
    let other = length_at(doc, path, there);
    let length = if forward {
        base + distance
    } else {
        base - distance
    };
    if distance <= 0.0 || (forward && length >= other) || (!forward && length <= other) {
        return Err("The offset must lie within the control point's segment".into());
    }
    place(doc, document, part, path.id, length)
}

/// How Repeat cable tie spreads its ties (HPRJ-083, HPRJ-089).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Repeat {
    Count(usize),
    Spacing(f64),
}

/// The count and spacing over a path of `length` (HPRJ-089): from a count, the spacing
/// that spreads them evenly; from a spacing, the count it fits and that even spacing.
pub fn resolve(r: Repeat, length: f64) -> Result<(usize, f64), String> {
    let count = match r {
        Repeat::Count(n) => n,
        Repeat::Spacing(s) if s > 0.0 => ((length / s).round() as usize).saturating_sub(1),
        Repeat::Spacing(_) => 0,
    };
    if count == 0 {
        return Err("The ties need a count or a spacing that fits the path".into());
    }
    Ok((count, length / (count + 1) as f64))
}

/// A piece of a bundle: from one length along it to another, run backwards when the second
/// is the smaller.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Stretch {
    path: ObjectId,
    from: f64,
    to: f64,
}

impl Stretch {
    fn length(&self) -> f64 {
        (self.to - self.from).abs()
    }
}

/// What protection `p` covers, one piece after the other.
fn covered(doc: &Document, p: &Object) -> Vec<Stretch> {
    let pieces: Vec<(Stretch, Vec3, Vec3)> = crate::harness_protection::covers(p)
        .into_iter()
        .filter_map(|s| {
            let o = doc.get(s.organizer)?;
            let long = |k| {
                crate::harness_course::segment(doc, o, k)
                    .map(|l| l.windows(2).map(|w| (w[1] - w[0]).length()).sum::<f64>())
            };
            let from: f64 = (0..s.index).filter_map(long).sum();
            let run = crate::harness_course::segment(doc, o, s.index)?;
            let to = from + long(s.index)?;
            let path = o.id;
            Some((Stretch { path, from, to }, *run.first()?, *run.last()?))
        })
        .collect();
    let gap = |a: Vec3, b: Vec3| (a - b).length();
    let mut out = Vec::new();
    let mut end = None;
    for (k, (s, a, b)) in pieces.iter().enumerate() {
        let back = match (end, pieces.get(k + 1)) {
            (Some(e), _) => gap(e, *b) < gap(e, *a),
            // The first ends where the second begins.
            (None, Some((_, c, d))) => gap(*a, *c).min(gap(*a, *d)) < gap(*b, *c).min(gap(*b, *d)),
            _ => false,
        };
        end = Some(if back { *a } else { *b });
        out.push(if back {
            Stretch {
                from: s.to,
                to: s.from,
                ..*s
            }
        } else {
            *s
        });
    }
    out
}

/// The path and the length along it `length` mm along `stretches`.
fn on_stretch(stretches: &[Stretch], length: f64) -> Option<(ObjectId, f64)> {
    let mut left = length;
    for s in stretches {
        let long = s.length();
        if left <= long + 1e-9 {
            let at = s.from + (s.to - s.from).signum() * left.min(long);
            return Some((s.path, at));
        }
        left -= long;
    }
    None
}

/// Place a cable tie or label where `at` is nearest to on `on`, a path or a surface
/// protection (HPRJ-083, HPRJ-089).
pub fn place_at(
    doc: &Document,
    document: ObjectId,
    part: &Object,
    on: ObjectId,
    at: Vec3,
) -> Result<(ObjectId, Vec<Change>), String> {
    let o = doc.get(on).ok_or("No such path")?;
    if o.class != crate::harness_protection::CLASS {
        return place(doc, document, part, on, length_at(doc, o, at));
    }
    let (path, length) = covered(doc, o)
        .into_iter()
        .filter_map(|s| {
            let b = doc.get(s.path)?;
            let l = length_at(doc, b, at).clamp(s.from.min(s.to), s.from.max(s.to));
            let [x, y, z] = point_at(doc, b, l)?;
            let off = (Vec3 { x, y, z } - at).length();
            Some((s.path, l, off))
        })
        .min_by(|a, b| a.2.total_cmp(&b.2))
        .map(|(p, l, _)| (p, l))
        .ok_or("The surface protection covers nothing")?;
    let (id, mut cs) = place(doc, document, part, path, length)?;
    cs.push(Change::set(
        id,
        ON_PROTECTION_KEY,
        Value::Text(on.0.to_string()),
    ));
    Ok((id, cs))
}

/// Repeat cable tie (HPRJ-083): tie `tie` and as many copies as `r` asks spread evenly
/// along its path, or along what the surface protection it was put on covers; the tie itself
/// takes the first place. With the changes, which of them come to sit on a control point.
pub fn repeat(
    doc: &Document,
    document: ObjectId,
    tie: ObjectId,
    r: Repeat,
) -> Result<(Vec<Change>, Vec<usize>), String> {
    let t = doc.get(tie).ok_or("No such tie")?;
    let path = ObjectId::parse(t.text(ON_PATH_KEY))
        .and_then(|p| doc.get(p))
        .ok_or("The tie sits on no path")?;
    if hd::item_type(t) != Some(ItemType::CableTie) {
        return Err("Repeat takes a cable tie".into());
    }
    let protection = ObjectId::parse(t.text(ON_PROTECTION_KEY)).and_then(|p| doc.get(p));
    let stretches = match protection {
        Some(p) => covered(doc, p),
        None => vec![Stretch {
            path: path.id,
            from: 0.0,
            to: length(doc, path),
        }],
    };
    let total = stretches.iter().map(Stretch::length).sum();
    let (count, spacing) = resolve(r, total)?;
    let part = crate::part_reference::stored(doc, t.text(hd::PART_KEY), t.text(hd::VARIANT_KEY))
        .ok_or("The tie's part is not in the project")?;
    let mut work = doc.clone();
    let mut out = Vec::new();
    let mut on_points = Vec::new();
    for k in 1..=count {
        let (path, length) = on_stretch(&stretches, spacing * k as f64).ok_or("Beyond the path")?;
        let on = doc.get(path).ok_or("No such path")?;
        let at = point_at(doc, on, length).ok_or("Beyond the path")?;
        let near = |p: &&Object| {
            let q = crate::harness_manipulate::origin(doc, p);
            (0..3).map(|i| (q[i] - at[i]).powi(2)).sum::<f64>() < ON_POINT * ON_POINT
        };
        if hpa::control_points(doc, path).iter().any(near) {
            on_points.push(k);
        }
        let cs = if k == 1 {
            let mut cs: Vec<Change> = hd::TRANSFORM_KEYS[..3]
                .iter()
                .zip(at)
                .map(|(key, v)| Change::set(tie, key, Value::Dec(v)))
                .collect();
            cs.push(Change::set(
                tie,
                ON_PATH_KEY,
                Value::Text(path.0.to_string()),
            ));
            cs.push(Change::set(tie, AT_LENGTH_KEY, Value::Dec(length)));
            cs
        } else {
            let (id, mut cs) = place(&work, document, part, path, length)?;
            if let Some(p) = protection {
                cs.push(Change::set(
                    id,
                    ON_PROTECTION_KEY,
                    Value::Text(p.id.0.to_string()),
                ));
            }
            cs
        };
        crate::command::apply_raw(&mut work, cs.clone());
        out.extend(cs);
    }
    Ok((out, on_points))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::apply_raw;
    use crate::harness_paths::{Draft, End, PathKind};
    use seized_geom::harness_path::Interpolation;

    /// A project document with tie T and label L parts and a bundle of `length` along X
    /// (a control point at the middle), of wire harness WH.
    fn fixture(length: f64) -> (Document, ObjectId, ObjectId) {
        let mut doc = Document::new();
        let root = Object::new(crate::props::class::PROJECT);
        let mut store = Object::new(crate::parts::DATABASE_CLASS);
        store.parent = Some(root.id);
        let sid = store.id;
        doc.insert(root);
        doc.insert(store);
        for (n, t) in [("T", ItemType::CableTie), ("L", ItemType::Label)] {
            let mut p = Object::new(crate::parts::CLASS);
            p.parent = Some(sid);
            p.props
                .insert_raw(crate::parts::NUMBER_KEY, 0, Value::Text(n.into()));
            p.props
                .insert_raw(hl::TYPE_KEY, 0, Value::Text(t.key().into()));
            doc.insert(p);
        }
        let d = Object::new(crate::harness_project::DOCUMENT_CLASS);
        let document = d.id;
        doc.insert(d);
        let mut dr = Draft::new(PathKind::Bundle, Interpolation::RoundedCorners);
        dr.start = Some(End::Free([0.0; 3]));
        dr.points = vec![[length / 2.0, 0.0, 0.0]];
        let (b, cs) =
            hpa::finish(&doc, document, &dr, End::Free([length, 0.0, 0.0]), None).unwrap();
        apply_raw(&mut doc, cs);
        apply_raw(
            &mut doc,
            vec![Change::set(b, hg::MEMBER_KEY, Value::Text("WH".into()))],
        );
        (doc, document, b)
    }

    fn part<'a>(doc: &'a Document, n: &str) -> &'a Object {
        crate::part_reference::stored(doc, n, "").unwrap()
    }

    fn ties_at(doc: &Document, document: ObjectId) -> Vec<f64> {
        let mut v: Vec<f64> = doc
            .children(document)
            .filter(|o| hd::item_type(o) == Some(ItemType::CableTie))
            .map(|o| o.get(AT_LENGTH_KEY).and_then(Value::as_dec).unwrap())
            .collect();
        v.sort_by(f64::total_cmp);
        v
    }

    #[test]
    fn four_ties_spread_evenly_and_a_spacing_derives_the_count() {
        let (mut doc, document, b) = fixture(300.0);
        let (tie, cs) = place(&doc, document, part(&doc, "T"), b, 10.0).unwrap();
        apply_raw(&mut doc, cs);
        assert_eq!(doc.get(tie).unwrap().text(hg::MEMBER_KEY), "WH");
        // HWS-012 AC: count 4 on 300 mm: spacing 60, ties at 60 … 240.
        assert_eq!(resolve(Repeat::Count(4), 300.0).unwrap(), (4, 60.0));
        let (cs, on_points) = repeat(&doc, document, tie, Repeat::Count(4)).unwrap();
        assert!(on_points.is_empty());
        apply_raw(&mut doc, cs);
        assert_eq!(ties_at(&doc, document), vec![60.0, 120.0, 180.0, 240.0]);
        assert_eq!(hd::position(doc.get(tie).unwrap()), [60.0, 0.0, 0.0]);
        // HPRJ-089 AC: a spacing typed after recomputes the count.
        assert_eq!(resolve(Repeat::Spacing(100.0), 300.0).unwrap(), (2, 100.0));
        assert!(resolve(Repeat::Spacing(400.0), 300.0).is_err());
    }

    #[test]
    fn a_tie_repeated_at_50_on_a_200_mm_bundle() {
        let (mut doc, document, b) = fixture(200.0);
        let (tie, cs) = place(&doc, document, part(&doc, "T"), b, 10.0).unwrap();
        apply_raw(&mut doc, cs);
        // HPRJ-083 AC: evenly spaced at 50.
        let (cs, on_points) = repeat(&doc, document, tie, Repeat::Spacing(50.0)).unwrap();
        // The second meets the bundle's control point.
        assert_eq!(on_points, vec![2]);
        apply_raw(&mut doc, cs);
        assert_eq!(ties_at(&doc, document), vec![50.0, 100.0, 150.0]);
    }

    #[test]
    fn ties_on_a_surface_protection_spread_over_what_it_covers() {
        let (mut doc, document, b) = fixture(200.0);
        let mut p = Object::new(crate::harness_protection::CLASS);
        p.parent = Some(document);
        let protection = p.id;
        doc.insert(p);
        // It covers the bundle's second half.
        let half = crate::harness_routing::Segment {
            organizer: b,
            index: 1,
        };
        apply_raw(
            &mut doc,
            vec![crate::harness_protection::set_covers(protection, &[half])],
        );
        let at = seized_geom::view3d::v3(20.0, 5.0, 0.0);
        let (tie, cs) = place_at(&doc, document, part(&doc, "T"), protection, at).unwrap();
        apply_raw(&mut doc, cs);
        assert_eq!(ties_at(&doc, document), vec![100.0]);
        let (cs, _) = repeat(&doc, document, tie, Repeat::Count(3)).unwrap();
        apply_raw(&mut doc, cs);
        assert_eq!(ties_at(&doc, document), vec![125.0, 150.0, 175.0]);
    }

    #[test]
    fn a_label_20_mm_from_a_point_has_its_hosts_harness() {
        let (mut doc, document, b) = fixture(200.0);
        let cp = hpa::control_points(&doc, b)[0].id;
        // HWS-013 AC.
        let (l, cs) = place_from_point(&doc, document, part(&doc, "L"), cp, true, 20.0).unwrap();
        apply_raw(&mut doc, cs);
        let o = doc.get(l).unwrap();
        assert_eq!(o.text(hg::MEMBER_KEY), "WH");
        assert!((hd::position(o)[0] - 120.0).abs() < 1e-6);
        // Within the segment only; a tie never on a wire.
        assert!(place_from_point(&doc, document, part(&doc, "L"), cp, false, 150.0).is_err());
        assert!(place(&doc, document, part(&doc, "T"), b, 500.0).is_err());
    }

    #[test]
    fn a_placed_label_shows_the_name_and_version_of_what_it_sits_on() {
        let (mut doc, document, b) = fixture(200.0);
        let label = part(&doc, "L").id;
        apply_raw(
            &mut doc,
            vec![
                Change::set(
                    label,
                    crate::harness_special::LABEL_TEXT_KEY,
                    Value::Text("Cable $NAME$ $VERSION$".into()),
                ),
                Change::set(b, hd::NAME_KEY, Value::Text("W1".into())),
                Change::set(b, hpa::VARIANT_KEY, Value::Text("B".into())),
            ],
        );
        let (l, cs) = place(&doc, document, part(&doc, "L"), b, 50.0).unwrap();
        apply_raw(&mut doc, cs);
        let o = doc.get(l).unwrap();
        // HPRT-032 AC.
        assert_eq!(label_text(&doc, o), "Cable W1 B");
        assert_eq!(
            label_values(&doc, o),
            [
                ("Object name", "W1".to_string()),
                ("Version of the cable", "B".to_string())
            ]
        );
    }
}
