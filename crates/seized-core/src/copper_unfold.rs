//! Copper unfold views (T8.27, ADR-0141; spec MFG-030): a model view flagged as copper unfold
//! draws its busbars (or a bundle's) laid flat: the rectangle of the unfolded length by the
//! width, the bending lines, the dotted extents, the notes and the cut-outs.

use seized_geom::{Point, Rect, Shape, pt};

use crate::bending;
use crate::command::Change;
use crate::copper as cu;
use crate::drilling::{Cutout, DrillType};
use crate::format::Choice;
use crate::machining as mc;
use crate::model_view::{self as mv, Look, Settings};
use crate::object::{Document, Object, ObjectId};
use crate::value::{DisplayFormat, Lang, MlText, Value};

/// On a generated element: which part of the unfold it is (`outline`, `line`, `arrow`,
/// `extent`, `note`, `cutout`, `label`, `dimension`).
pub const PART_KEY: &str = "copper_unfold_part";
/// The gap between two rails of one view, model mm.
const GAP: f64 = 40.0;
/// A note's height on the paper, mm.
const NOTE: f64 = 2.5;
/// How long the arrow of an edgewise bend is on the paper, mm.
const ARROW: f64 = 4.0;

/// What a copper unfold view shows (MFG-030).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Show {
    pub pattern: bool,
    pub lines: bool,
    pub extents: bool,
    pub notes: bool,
}

impl Default for Show {
    fn default() -> Self {
        Show {
            pattern: true,
            lines: true,
            extents: true,
            notes: true,
        }
    }
}

impl Show {
    pub fn to_text(self) -> String {
        [
            (self.pattern, "pattern"),
            (self.lines, "lines"),
            (self.extents, "extents"),
            (self.notes, "notes"),
        ]
        .iter()
        .filter(|(on, _)| *on)
        .map(|(_, k)| *k)
        .collect::<Vec<_>>()
        .join(",")
    }

    pub fn of(text: &str) -> Show {
        let has = |k: &str| text.split(',').any(|t| t.trim() == k);
        Show {
            pattern: has("pattern"),
            lines: has("lines"),
            extents: has("extents"),
            notes: has("notes"),
        }
    }
}

/// The rails view `s` unfolds: each basic item that is a busbar, or a bundle's busbars.
pub fn rails<'a>(doc: &'a Document, s: &Settings) -> Vec<&'a Object> {
    let mut out: Vec<&Object> = Vec::new();
    for id in &s.items {
        let Some(o) = doc.get(*id) else { continue };
        if cu::is(o) {
            out.push(o);
        } else if o.class == cu::BUNDLE_CLASS {
            out.extend(cu::rails_of(doc, o.id));
        }
    }
    out
}

/// What a copper unfold view's content depends on, for its signature.
pub fn signature_text(
    doc: &Document,
    s: &Settings,
    from: mv::Sources<'_>,
    fmt: &DisplayFormat,
) -> String {
    let mut out = String::new();
    for o in rails(doc, s) {
        let unfold = bending::unfold(doc, o);
        let outlines: Vec<_> = unfold
            .iter()
            .flat_map(|u| &u.cutouts)
            .filter(|f| f.cutout.kind == DrillType::Outline)
            .map(|f| (from.outline)(&f.cutout.outline))
            .collect();
        let labels = s.labels.iter().map(|k| mv::label_text(doc, o, k, fmt));
        out.push_str(&format!(
            "{unfold:?} {outlines:?} {:?}\n",
            labels.collect::<Vec<_>>()
        ));
    }
    out
}

/// The generated elements of copper unfold view `id` (MFG-030), rails one above the other.
#[allow(clippy::too_many_arguments)]
pub fn generate(
    doc: &Document,
    id: ObjectId,
    s: &Settings,
    show: Show,
    page: ObjectId,
    frame: Rect,
    offset: (f64, f64),
    look: &Look,
    from: mv::Sources<'_>,
    (fmt, lang): (&DisplayFormat, &Lang),
) -> Vec<Change> {
    let unfolds: Vec<(&Object, bending::Unfold)> = rails(doc, s)
        .into_iter()
        .filter_map(|o| Some((o, bending::unfold(doc, o)?)))
        .collect();
    if unfolds.is_empty() {
        return Vec::new();
    }
    let width = unfolds.iter().map(|(_, u)| u.length).fold(0.0, f64::max);
    let height: f64 =
        unfolds.iter().map(|(_, u)| u.width).sum::<f64>() + GAP * (unfolds.len() - 1) as f64;
    let fw = frame.max.x - frame.min.x;
    let fh = frame.max.y - frame.min.y;
    let n = mv::scale_for(s, (width, height), (fw, fh));
    let mid = (
        (frame.min.x + frame.max.x) / 2.0 + offset.0,
        (frame.min.y + frame.max.y) / 2.0 + offset.1,
    );
    let mut changes = Vec::new();
    let mut tag = |mut c: Change, part: &str| {
        if let Change::Insert(o) = &mut c {
            o.props
                .insert_raw(mv::OF_KEY, 0, Value::Text(id.to_string()));
            o.props
                .insert_raw(PART_KEY, 0, Value::Text(part.to_string()));
            if o.class == crate::props::class::GRAPHICAL_ELEMENT {
                o.props
                    .insert_raw(crate::format::COLOR_KEY, 0, Value::Int(look.line));
                if s.edge_width > 0.0 && matches!(part, "outline" | "cutout") {
                    let key = crate::graphics::LINE_THICKNESS_KEY;
                    o.props.insert_raw(key, 0, Value::Coord(s.edge_width));
                }
            }
        }
        changes.push(c);
    };
    let quarter = f64::from(s.rotation % 4) * 90.0;
    let mut bottom = height;
    for (item, u) in &unfolds {
        bottom -= u.width;
        let y0 = bottom;
        let to_paper = |x: f64, y: f64| -> Point {
            let local = ((x - width / 2.0) / n, (y0 + y - height / 2.0) / n);
            let (x, y) = seized_geom::projection::turn(local, s.rotation);
            pt(mid.0 + x, mid.1 + y)
        };
        let line = |a: (f64, f64), b: (f64, f64)| {
            let shape = Shape::Line {
                a: to_paper(a.0, a.1),
                b: to_paper(b.0, b.1),
            };
            crate::graphics::new_element(page, shape).1
        };
        let closed = |points: Vec<Point>, bulges: Vec<f64>| {
            let shape = Shape::Polyline {
                points,
                closed: true,
                bulges,
            };
            crate::graphics::new_element(page, shape).1
        };
        let ring = vec![
            to_paper(0.0, 0.0),
            to_paper(u.length, 0.0),
            to_paper(u.length, u.width),
            to_paper(0.0, u.width),
        ];
        tag(closed(ring, Vec::new()), "outline");
        for b in &u.bends {
            if show.lines {
                tag(line((b.at, 0.0), (b.at, u.width)), "line");
                if b.edgewise {
                    // An arrow on the edge the rail is bent toward.
                    let (edge, out) = if b.angle >= 0.0 {
                        (u.width, 1.0)
                    } else {
                        (0.0, -1.0)
                    };
                    let tip = (b.at, edge + out * ARROW * n);
                    tag(line((b.at, edge), tip), "arrow");
                    for side in [-1.0, 1.0] {
                        let back = (b.at + side * ARROW * n / 5.0, edge + out * ARROW * n * 0.6);
                        tag(line(tip, back), "arrow");
                    }
                }
            }
            if show.extents {
                for x in [b.extents.0, b.extents.1] {
                    let mut c = line((x, 0.0), (x, u.width));
                    if let Change::Insert(o) = &mut c {
                        o.props.insert_raw(
                            crate::format::LINE_TYPE_KEY,
                            0,
                            Value::Int(crate::format::LineType::Dotted.code()),
                        );
                    }
                    tag(c, "extent");
                }
            }
            if show.notes {
                // On the bending line, along it.
                let at = to_paper(b.at, u.width / 2.0);
                let (_, c) = crate::text::new_text(
                    page,
                    at,
                    vec![
                        (
                            crate::text::CONTENT_KEY,
                            Value::MlText(MlText::single(lang.clone(), &b.note)),
                        ),
                        (
                            crate::text::ANGLE_KEY,
                            Value::Dec((quarter + 90.0).rem_euclid(180.0)),
                        ),
                    ],
                );
                tag(c, "note");
            }
        }
        if show.pattern {
            for f in &u.cutouts {
                let c = &f.cutout;
                let outline = (c.kind == DrillType::Outline).then(|| (from.outline)(&c.outline));
                match mc::contour(c, f.mirrored, outline.flatten().as_ref()) {
                    Some(v) => {
                        let points = v.iter().map(|(x, y, _)| to_paper(*x, *y)).collect();
                        let bulges = v.iter().map(|(_, _, b)| *b).collect();
                        tag(closed(points, bulges), "cutout");
                    }
                    // The cross of an outline whose file is missing.
                    None => {
                        let ((x, y), r) = (c.at, 3.0 * n);
                        tag(line((x - r, y), (x + r, y)), "cutout");
                        tag(line((x, y - r), (x, y + r)), "cutout");
                    }
                }
            }
        }
        if !s.labels.is_empty() {
            let at = to_paper(0.0, u.width);
            let at = pt(at.x, at.y + NOTE);
            for c in mv::label(doc, item, &s.labels, (page, at, 0.0), fmt, lang) {
                tag(c, "label");
            }
        }
        if s.auto_dimension {
            // Along the lower edge the ends, the bending lines and the cut-outs, along the
            // left one the cut-outs.
            let places = |inner: Vec<f64>, end: f64| {
                let mut v = inner;
                v.extend([0.0, end]);
                v.sort_by(f64::total_cmp);
                v.dedup_by(|a, b| (*a - *b).abs() < 0.01);
                v
            };
            let holes = |of: fn(&Cutout) -> f64| -> Vec<f64> {
                let shown = u.cutouts.iter().filter(|_| show.pattern);
                shown.map(|f| of(&f.cutout)).collect()
            };
            let mut along = holes(|c| c.at.0);
            along.extend(u.bends.iter().map(|b| b.at));
            let along = places(along, u.length);
            let below = along.into_iter().map(|x| to_paper(x, 0.0)).collect();
            let across = places(holes(|c| c.at.1), u.width);
            let left_of = across.into_iter().map(|y| to_paper(0.0, y)).collect();
            for (points, angle, gap) in [
                (below, quarter, -mv::DIMENSION_GAP),
                (left_of, quarter + 90.0, mv::DIMENSION_GAP),
            ] {
                let d = mv::dimension(page, points, angle, gap, n);
                tag(Change::Insert(d), "dimension");
            }
        }
        bottom -= GAP;
    }
    changes
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Session;
    use crate::copper_rail::{Rail, Style};
    use crate::props::{PropertyRegistry, class};
    use seized_geom::model3d::{Model, Rigid};

    #[test]
    fn a_two_bend_unfold_shows_two_lines_two_notes_and_one_rectangle() {
        // MFG-030 AC.
        let root = Object::new(class::PROJECT);
        let root_id = root.id;
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        s.commit_system("p", vec![Change::Insert(root)]).unwrap();
        let (space, c) = crate::layout_space::create(&s.doc, root_id, "1", "").unwrap();
        s.commit("ls", vec![c]).unwrap();
        let mut n = 0u32;
        let mut st = move |_m: &Model| {
            n += 1;
            Ok(format!("{n:064x}"))
        };
        let (panel, c) = crate::mechanics3d::mounting_panel(
            &s.doc,
            &[],
            space,
            &Rigid::IDENTITY,
            (800.0, 600.0, 3.0),
            &mut st,
        )
        .unwrap();
        s.commit("panel", c).unwrap();
        let surface = crate::logic3d::of_item(&s.doc, panel)
            .into_iter()
            .find(|o| crate::logic3d::kind(o) == Some(crate::logic3d::Kind::MountingSurface))
            .unwrap()
            .clone();
        let path = [(0.0, 0.0), (200.0, 0.0), (200.0, 150.0), (350.0, 150.0)];
        let rail = Rail::in_plane(&path, Style::Flat, 10.0, (30.0, 5.0), 0.0);
        let how = cu::Placing::default();
        let (id, mut c) = cu::place(&s.doc, &surface, (100.0, 100.0), &rail, how, &mut st).unwrap();
        let mut table = bending::Table::new(5.0);
        table.add_radius(10.0).unwrap();
        table.add_angle(90.0).unwrap();
        let tables = bending::Tables {
            tables: vec![table],
        };
        c.extend(bending::store_length(id, &rail, &tables));
        s.commit("rail", c).unwrap();
        let mut page = Object::new(class::PAGE);
        page.parent = Some(root_id);
        let page_id = page.id;
        s.commit_system("page", vec![Change::Insert(page)]).unwrap();
        let mut set = Settings::new(space);
        set.items = vec![id];
        set.unfold = Some(Show::default());
        let frame = Rect {
            min: pt(10.0, 10.0),
            max: pt(290.0, 200.0),
        };
        let (view, c) = mv::new(&s.doc, page_id, frame, &set);
        s.commit("view", vec![c]).unwrap();
        let fmt = crate::value::DisplayFormat::new(Lang::new("en"), Lang::new("en"));
        let ch = mv::update(
            &s.doc,
            view,
            mv::Sources {
                models: &|_: &Object| None,
                outline: &|_| None,
            },
            &fmt,
            &Lang::new("en"),
            &Look::default(),
        )
        .unwrap();
        s.commit("update", ch).unwrap();
        let count = |part: &str| {
            mv::generated(&s.doc, view)
                .iter()
                .filter(|o| o.text(PART_KEY) == part)
                .count()
        };
        assert_eq!(
            (
                count("outline"),
                count("line"),
                count("note"),
                count("extent")
            ),
            (1, 2, 2, 4)
        );
    }
}
