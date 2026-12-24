//! Segment editing on nailboards (T10.65; spec HDOC-038, HDOC-043, HDOC-046).
//!
//! The board's own layout edits are kept on the nailboard and applied each time the layout
//! is flattened (ADR-0158), on top of the derivation from the source:
//! * **Move segment** gives the segment ending at a control point its own direction, and
//!   what lies beyond comes along. The radial grid snaps the angle to the local rotation
//!   grid's step.
//! * **Move harness or sub-harness** shifts one connected part of the board; the others stay.
//! * **Shrink segment** shortens the segment between two neighbouring control points by the
//!   shrinking length, and draws a gap of the gap length with its label.
//!
//! The bending radius check marks red and dashed the segments at a control point whose
//! board radius is below what its path's part permits.

use std::collections::BTreeMap;

use crate::command::Change;
use crate::harness_nailboard as nb;
use crate::harness_spot::Spot;
use crate::object::{Document, Object, ObjectId};
use crate::value::Value;

/// The segments' own directions: `control-point degrees` per line.
pub const ANGLES_KEY: &str = "harness_nailboard.angles";
/// The moved parts: `control-point dx dy` per line, one control point per part.
pub const OFFSETS_KEY: &str = "harness_nailboard.offsets";
/// The parts turned, flipped or scaled as a whole: `control-point a b c d` per line, one
/// control point per part, with the rows of the 2 by 2 matrix.
pub const TURNS_KEY: &str = "harness_nailboard.turns";
/// The shrunk segments: `a b shrinking gap label` per line.
pub const SHRINKS_KEY: &str = "harness_nailboard.shrinks";
/// How many times its length Shrink segment may draw a stretch (HDOC-046, HDOC-072).
pub const LENGTHENING_SETTING: &str = "project.harness.max_lengthening";
/// The bending radius check is on (HDOC-038).
pub const CHECK_KEY: &str = "harness_nailboard.radius_check";
/// The check's colour (red) and line type (dashed).
pub const CHECK_COLOR: i64 = 247;
pub const CHECK_LINE_TYPE: i64 = 1;

/// How the radial grid treats a moved segment's angle (HDOC-043).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GridMode {
    /// No grid: the angle as moved.
    Free,
    /// Snapping to the step without showing the grid.
    Invisible,
    /// The grid shown, the angle free.
    FreeGrid,
    /// The grid shown and snapped to.
    Visible,
}

impl GridMode {
    pub const ALL: [GridMode; 4] = [
        GridMode::Free,
        GridMode::Invisible,
        GridMode::FreeGrid,
        GridMode::Visible,
    ];

    /// How nailboard `board` moves segments: the grid shown and snapped to unless chosen
    /// otherwise.
    pub fn of(board: &Object) -> GridMode {
        let k = board.text(crate::harness_board_layers::ROTATION_MODE_KEY);
        GridMode::ALL
            .into_iter()
            .find(|m| m.label() == k)
            .unwrap_or(GridMode::Visible)
    }

    pub fn label(self) -> &'static str {
        match self {
            GridMode::Free => "Free movement",
            GridMode::Invisible => "Invisible grid",
            GridMode::FreeGrid => "Free grid",
            GridMode::Visible => "Visible grid",
        }
    }

    /// Whether the angle snaps to the step.
    pub fn snaps(self) -> bool {
        matches!(self, GridMode::Invisible | GridMode::Visible)
    }

    /// Whether the rotation grid is drawn while moving (HDOC-010: only during Move segments).
    pub fn shows(self) -> bool {
        matches!(self, GridMode::FreeGrid | GridMode::Visible)
    }
}

/// `angle` (degrees) as the radial grid takes it with `step`.
pub fn snap(angle: f64, step: f64, mode: GridMode) -> f64 {
    if mode.snaps() && step > 0.0 {
        (angle / step).round() * step
    } else {
        angle
    }
}

/// The rays of the rotation grid around `at` with `step` degrees and `length` mm.
pub fn rotation_grid(at: seized_geom::Point, step: f64, length: f64) -> Vec<seized_geom::Shape> {
    if step <= 0.0 {
        return Vec::new();
    }
    let n = (360.0 / step).floor() as usize;
    (0..n)
        .map(|k| {
            let a = (k as f64 * step).to_radians();
            seized_geom::Shape::Line {
                a: at,
                b: seized_geom::Point::new(at.x + length * a.cos(), at.y + length * a.sin()),
            }
        })
        .collect()
}

/// The label a gap shows (HDOC-046).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GapLabel {
    /// The shortened, displayed length.
    Shrinking,
    /// The omitted length.
    GapLength,
    /// The gap as a percentage of the shrinking.
    Ratio,
    /// The gap symbol only.
    SymbolOnly,
}

impl GapLabel {
    pub const ALL: [GapLabel; 4] = [
        GapLabel::Shrinking,
        GapLabel::GapLength,
        GapLabel::Ratio,
        GapLabel::SymbolOnly,
    ];

    pub fn key(self) -> &'static str {
        match self {
            GapLabel::Shrinking => "shrinking",
            GapLabel::GapLength => "gap",
            GapLabel::Ratio => "ratio",
            GapLabel::SymbolOnly => "symbol",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            GapLabel::Shrinking => "Shrinking",
            GapLabel::GapLength => "Gap length",
            GapLabel::Ratio => "Residual length ratio",
            GapLabel::SymbolOnly => "Only gap symbol",
        }
    }

    fn of_key(k: &str) -> Option<GapLabel> {
        GapLabel::ALL.into_iter().find(|g| g.key() == k)
    }

    /// The label's text for `shrink`; none for the symbol only.
    pub fn text(self, s: &Shrink, displayed: f64) -> Option<String> {
        let mm = |v: f64| format!("{} mm", (v * 10.0).round() / 10.0);
        match self {
            GapLabel::Shrinking => Some(mm(displayed)),
            GapLabel::GapLength => Some(mm(s.shrinking)),
            GapLabel::Ratio => {
                (s.shrinking > 0.0).then(|| format!("{} %", (s.gap / s.shrinking * 100.0).round()))
            }
            GapLabel::SymbolOnly => None,
        }
    }
}

/// A shrunk segment (HDOC-046).
#[derive(Debug, Clone, PartialEq)]
pub struct Shrink {
    pub a: Spot,
    pub b: Spot,
    /// How much shorter the segment is drawn (mm).
    pub shrinking: f64,
    /// The gap drawn in it (mm).
    pub gap: f64,
    pub label: GapLabel,
}

/// The board's own layout edits.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Adjust {
    pub angles: BTreeMap<Spot, f64>,
    pub offsets: BTreeMap<Spot, [f64; 2]>,
    /// Applied to a part about its first node, before the offsets.
    pub turns: BTreeMap<Spot, [f64; 4]>,
    pub shrinks: Vec<Shrink>,
    /// The parts stand where they do on the workdesk (HDOC-013's Retain positions).
    pub retained: bool,
}

impl Adjust {
    /// Nailboard `nb`'s edits.
    pub fn of(nb: &Object) -> Adjust {
        let lines = |k: &str| -> Vec<Vec<String>> {
            nb.text(k)
                .lines()
                .map(|l| l.split_whitespace().map(String::from).collect())
                .collect()
        };
        let id = |s: &String| Spot::parse(s);
        let num = |s: &String| s.parse::<f64>().ok();
        Adjust {
            angles: lines(ANGLES_KEY)
                .iter()
                .filter_map(|v| Some((id(v.first()?)?, num(v.get(1)?)?)))
                .collect(),
            offsets: lines(OFFSETS_KEY)
                .iter()
                .filter_map(|v| Some((id(v.first()?)?, [num(v.get(1)?)?, num(v.get(2)?)?])))
                .collect(),
            turns: lines(TURNS_KEY)
                .iter()
                .filter_map(|v| {
                    let m = |k: usize| num(v.get(k)?);
                    Some((id(v.first()?)?, [m(1)?, m(2)?, m(3)?, m(4)?]))
                })
                .collect(),
            shrinks: lines(SHRINKS_KEY)
                .iter()
                .filter_map(|v| {
                    Some(Shrink {
                        a: id(v.first()?)?,
                        b: id(v.get(1)?)?,
                        shrinking: num(v.get(2)?)?,
                        gap: num(v.get(3)?)?,
                        label: GapLabel::of_key(v.get(4)?)?,
                    })
                })
                .collect(),
            retained: false,
        }
    }

    /// The changes storing these edits on nailboard `nb`.
    pub fn store(&self, nb: ObjectId) -> Vec<Change> {
        let angles: Vec<String> = self
            .angles
            .iter()
            .map(|(k, a)| format!("{} {a}", k))
            .collect();
        let offsets: Vec<String> = self
            .offsets
            .iter()
            .map(|(k, [x, y])| format!("{} {x} {y}", k))
            .collect();
        let turns: Vec<String> = self
            .turns
            .iter()
            .map(|(k, [a, b, c, d])| format!("{} {a} {b} {c} {d}", k))
            .collect();
        let shrinks: Vec<String> = self
            .shrinks
            .iter()
            .map(|s| {
                format!(
                    "{} {} {} {} {}",
                    s.a,
                    s.b,
                    s.shrinking,
                    s.gap,
                    s.label.key()
                )
            })
            .collect();
        vec![
            Change::set(nb, ANGLES_KEY, Value::Text(angles.join("\n"))),
            Change::set(nb, OFFSETS_KEY, Value::Text(offsets.join("\n"))),
            Change::set(nb, TURNS_KEY, Value::Text(turns.join("\n"))),
            Change::set(nb, SHRINKS_KEY, Value::Text(shrinks.join("\n"))),
        ]
    }

    /// The shrink of the segment between `a` and `b`, either way round.
    pub fn shrink_between(&self, a: Spot, b: Spot) -> Option<&Shrink> {
        self.shrinks
            .iter()
            .find(|s| (s.a == a && s.b == b) || (s.a == b && s.b == a))
    }

    fn in_shrink(&self, cp: ObjectId) -> bool {
        self.shrinks
            .iter()
            .any(|s| s.a == Spot::At(cp) || s.b == Spot::At(cp))
    }
}

/// The segment ending at `at` points at `angle` degrees (HDOC-043).
pub fn set_angle(nb: &Object, at: Spot, angle: f64) -> Vec<Change> {
    let mut a = Adjust::of(nb);
    a.angles.insert(at, angle.rem_euclid(360.0));
    a.store(nb.id)
}

/// Shrink segment (HDOC-046) between control points `a` and `b` of one part of nailboard
/// `nb`: refused at a point with a board bending radius, for a gap longer than the shrinking
/// or a shrinking not shorter than the way between them. A negative shrinking draws the
/// stretch longer, up to `most` times its length (HDOC-072), without a gap.
pub fn shrink(
    doc: &Document,
    nb: &Object,
    mut s: Shrink,
    most: f64,
) -> Result<Vec<Change>, String> {
    if nb::is_cable_drawing(nb) {
        return Err("A cable drawing's lengths are not to scale: drag them instead".into());
    }
    if s.a == s.b {
        return Err("Pick two different control points".into());
    }
    let radii = nb::radii(nb);
    if [s.a, s.b]
        .iter()
        .any(|p| radii.get(&p.id()).is_some_and(|r| *r > 0.0))
    {
        return Err("A control point with a bending radius cannot be used to shrink".into());
    }
    if s.shrinking < 0.0 {
        s.gap = 0.0;
        s.label = GapLabel::SymbolOnly;
    } else if s.shrinking == 0.0 || s.gap < 0.0 || s.gap > s.shrinking {
        return Err("The gap must lie between 0 and the shrinking length".into());
    }
    let l = nb::layout(doc, nb);
    let (Some(na), Some(nb_)) = (l.node_of(s.a), l.node_of(s.b)) else {
        return Err("The control points are not on this board".into());
    };
    let (length, _) = l
        .way(na, nb_)
        .ok_or("The control points lie in different parts")?;
    if s.shrinking >= length {
        return Err(format!(
            "The shrinking must be shorter than the {length:.1} mm between the points"
        ));
    }
    if s.shrinking < 0.0 && length - s.shrinking > length * most + 1e-9 {
        return Err(format!(
            "The stretch may be drawn at most {:.1} mm long",
            length * most
        ));
    }
    crate::harness_board_points::check_stretch(doc, &l, s.a, s.b)?;
    let mut a = Adjust::of(nb);
    a.shrinks
        .retain(|x| !((x.a == s.a && x.b == s.b) || (x.a == s.b && x.b == s.a)));
    a.shrinks.push(s);
    Ok(a.store(nb.id))
}

/// Delete gap (HDOC-046): the segment between `a` and `b` back to its length.
pub fn unshrink(nb: &Object, a: Spot, b: Spot) -> Vec<Change> {
    let mut adj = Adjust::of(nb);
    adj.shrinks
        .retain(|x| !((x.a == a && x.b == b) || (x.a == b && x.b == a)));
    adj.store(nb.id)
}

/// Whether a board bending radius may be set at `cp` (HDOC-038: not on a shrink point).
pub fn radius_allowed(nb: &Object, cp: ObjectId) -> bool {
    !Adjust::of(nb).in_shrink(cp)
}

/// Whether the check is on.
pub fn checking(nb: &Object) -> bool {
    nb.get(CHECK_KEY).and_then(Value::as_bool) == Some(true)
}

/// The control points whose board bending radius is below what their path permits
/// (HDOC-038).
pub fn undersized(doc: &Document, nb: &Object) -> Vec<ObjectId> {
    nb::radii(nb)
        .into_iter()
        .filter(|(cp, r)| {
            let path = doc.get(*cp).and_then(|c| c.parent).and_then(|p| doc.get(p));
            path.and_then(|p| crate::harness_task_checks::min_bending_radius(doc, p))
                .is_some_and(|min| *r > 0.0 && *r < min - 1e-9)
        })
        .map(|(cp, _)| cp)
        .collect()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::command::apply_raw;
    use crate::harness_nailboard::tests::document;
    use crate::harness_paths as hpa;
    use crate::harness_project::DocKind;

    /// A workspace harness of two bundles far apart: the first from the origin through
    /// control point 1 (500 mm along) and control point 2 (300 mm on) to its end; the second
    /// alone. Its nailboard.
    pub(crate) fn board() -> (Document, ObjectId, ObjectId, [Spot; 2]) {
        use crate::harness_groups as hg;
        use crate::harness_paths::{Draft, End, PathKind};
        let mut doc = Document::new();
        let root = Object::new(crate::props::class::PROJECT);
        let rid = root.id;
        doc.insert(root);
        let ws = document(&mut doc, DocKind::Workspace);
        let (h, c) = hg::create(&doc, ws, None).unwrap();
        apply_raw(&mut doc, vec![c]);
        let bundle = |doc: &mut Document, start: [f64; 3], pts: Vec<[f64; 3]>, end: [f64; 3]| {
            let mut d = Draft::new(
                PathKind::Bundle,
                seized_geom::harness_path::Interpolation::RoundedCorners,
            );
            d.start = Some(End::Free(start));
            d.points = pts;
            let (b, cs) = hpa::finish(doc, ws, &d, End::Free(end), None).unwrap();
            apply_raw(doc, cs);
            let cs = hg::assign(doc, ws, b, Some(h), false);
            apply_raw(doc, cs);
            b
        };
        let b = bundle(
            &mut doc,
            [0.0; 3],
            vec![[500.0, 0.0, 0.0], [500.0, 300.0, 0.0]],
            [700.0, 300.0, 0.0],
        );
        bundle(
            &mut doc,
            [5000.0, 0.0, 0.0],
            vec![[5100.0, 0.0, 0.0]],
            [5200.0, 0.0, 0.0],
        );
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
        let cps = hpa::control_points(&doc, b);
        let ids = [Spot::At(cps[0].id), Spot::At(cps[1].id)];
        (doc, n, b, ids)
    }

    fn layout(doc: &Document, n: ObjectId) -> nb::Layout {
        nb::layout(doc, doc.get(n).unwrap())
    }

    fn at(l: &nb::Layout, cp: Spot) -> [f64; 2] {
        l.nodes[l.node_of(cp).unwrap()]
    }

    fn close(a: [f64; 2], b: [f64; 2]) -> bool {
        (a[0] - b[0]).abs() < 1e-6 && (a[1] - b[1]).abs() < 1e-6
    }

    #[test]
    fn a_moved_segment_takes_its_snapped_angle_and_keeps_its_length() {
        let (mut doc, n, _, [c1, c2]) = board();
        assert_eq!(snap(88.0, 15.0, GridMode::Visible), 90.0);
        assert_eq!(snap(88.0, 15.0, GridMode::FreeGrid), 88.0);
        let cs = set_angle(
            doc.get(n).unwrap(),
            c2,
            snap(88.0, 15.0, GridMode::Invisible),
        );
        apply_raw(&mut doc, cs);
        let l = layout(&doc, n);
        let (p1, p2) = (at(&l, c1), at(&l, c2));
        assert!(
            close([p2[0] - p1[0], p2[1] - p1[1]], [0.0, 300.0]),
            "{p1:?} {p2:?}"
        );
        assert_eq!(
            rotation_grid(seized_geom::Point::new(0.0, 0.0), 15.0, 50.0).len(),
            24
        );
    }

    #[test]
    fn a_moved_sub_harness_leaves_the_other_in_place() {
        // T10.65 AC: a moved sub-harness leaves the other in place.
        let (mut doc, n, b, [c1, _]) = board();
        let before = layout(&doc, n);
        // The other bundle's nodes: those no segment of the first touches.
        let mine: Vec<usize> = before
            .segments
            .iter()
            .filter(|g| g.source == b)
            .flat_map(|g| [g.a, g.b])
            .collect();
        let other: Vec<usize> = (0..before.nodes.len())
            .filter(|k| !mine.contains(k))
            .collect();
        assert!(!other.is_empty());
        let part = before.part_of(before.node_of(c1).unwrap());
        let cs = crate::harness_board_move::transform_part(
            doc.get(n).unwrap(),
            &before,
            &part,
            &seized_geom::Transform::translate(seized_geom::pt(0.0, 250.0)),
        )
        .unwrap();
        apply_raw(&mut doc, cs);
        let after = layout(&doc, n);
        let (a, b) = (at(&before, c1), at(&after, c1));
        assert!(close([b[0] - a[0], b[1] - a[1]], [0.0, 250.0]));
        for k in other {
            assert!(
                close(before.nodes[k], after.nodes[k]),
                "the other part stayed"
            );
        }
    }

    #[test]
    fn a_shrunk_segment_shows_each_label_type() {
        // T10.65 AC: shrinking 100 mm with a 20 mm gap shows each label type.
        let (mut doc, n, _, [c1, c2]) = board();
        let s = |label| Shrink {
            a: c1,
            b: c2,
            shrinking: 100.0,
            gap: 20.0,
            label,
        };
        assert!(
            shrink(
                &doc,
                doc.get(n).unwrap(),
                Shrink {
                    gap: 120.0,
                    ..s(GapLabel::Ratio)
                },
                2.0,
            )
            .is_err()
        );
        assert!(
            shrink(
                &doc,
                doc.get(n).unwrap(),
                Shrink {
                    shrinking: 300.0,
                    ..s(GapLabel::Ratio)
                },
                2.0,
            )
            .is_err()
        );
        let cs = shrink(&doc, doc.get(n).unwrap(), s(GapLabel::Shrinking), 2.0).unwrap();
        apply_raw(&mut doc, cs);
        let l = layout(&doc, n);
        let (p1, p2) = (at(&l, c1), at(&l, c2));
        let drawn = ((p2[0] - p1[0]).powi(2) + (p2[1] - p1[1]).powi(2)).sqrt();
        assert!((drawn - 200.0).abs() < 1e-6);
        let (.., g, d) = &l.gaps[0];
        let texts: Vec<Option<String>> = GapLabel::ALL.iter().map(|k| k.text(g, *d)).collect();
        assert_eq!(
            texts,
            [
                Some("200 mm".into()),
                Some("100 mm".into()),
                Some("20 %".into()),
                None
            ]
        );
        // HDOC-072 AC: coefficient 2 permits 100 % lengthening, and no more.
        let longer = |by: f64| Shrink {
            shrinking: -by,
            ..s(GapLabel::Shrinking)
        };
        assert!(shrink(&doc, doc.get(n).unwrap(), longer(300.0), 2.0).is_ok());
        assert!(shrink(&doc, doc.get(n).unwrap(), longer(301.0), 2.0).is_err());
        // A shrink point takes no bending radius.
        assert!(nb::set_radius(&doc, doc.get(n).unwrap(), c1.id(), 80.0).is_err());
        let cs = unshrink(doc.get(n).unwrap(), c1, c2);
        apply_raw(&mut doc, cs);
        assert!(layout(&doc, n).gaps.is_empty());
    }

    #[test]
    fn an_undersized_radius_is_drawn_red_dashed_in_check_mode() {
        // T10.65 AC: an undersized radius is drawn red dashed.
        let (mut doc, n, b, [c1, _]) = board();
        let root = doc
            .of_class(crate::props::class::PROJECT)
            .next()
            .unwrap()
            .id;
        let mut store = Object::new(crate::parts::DATABASE_CLASS);
        store.parent = Some(root);
        let mut part = Object::new(crate::parts::CLASS);
        part.parent = Some(store.id);
        doc.insert(store);
        part.props
            .insert_raw(crate::parts::NUMBER_KEY, 0, Value::Text("BUNDLE".into()));
        part.props
            .insert_raw(crate::free_route3d::MIN_RADIUS_KEY, 0, Value::Dec(500.0));
        doc.insert(part);
        doc.get_mut(b)
            .unwrap()
            .props
            .insert_raw(hpa::PART_KEY, 0, Value::Text("BUNDLE".into()));
        let original = nb::original_radius(&doc, c1.id());
        let c = nb::set_radius(&doc, doc.get(n).unwrap(), c1.id(), original + 10.0).unwrap();
        apply_raw(
            &mut doc,
            vec![c, Change::set(n, CHECK_KEY, Value::Bool(true))],
        );
        assert_eq!(undersized(&doc, doc.get(n).unwrap()), [c1.id()]);
        let settings =
            crate::settings::Settings::new(crate::settings::SettingsRegistry::standard());
        let cs = nb::update(&doc, doc.get(n).unwrap(), &settings, 0).unwrap();
        apply_raw(&mut doc, cs);
        let page = ObjectId::parse(doc.get(n).unwrap().text(nb::PAGE_KEY)).unwrap();
        let red = crate::graphics::elements(&doc, page)
            .into_iter()
            .filter(|e| {
                e.get(crate::format::COLOR_KEY).and_then(Value::as_int) == Some(CHECK_COLOR)
            })
            .filter(|e| {
                e.get(crate::format::LINE_TYPE_KEY).and_then(Value::as_int) == Some(CHECK_LINE_TYPE)
            })
            .count();
        assert_eq!(red, 2, "both segments at the bend");
    }
}
