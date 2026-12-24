//! Copper unfold views (T8.27, ADR-0141; spec MFG-030): a model view flagged as copper unfold
//! draws its busbars (or a bundle's) laid flat: the rectangle of the unfolded length by the
//! width, the bending lines, the dotted extents, the notes and the cut-outs.

use seized_geom::{Point, Rect, Shape, pt};

use crate::bending;
use crate::command::Change;
use crate::copper as cu;
use crate::format::Choice;
use crate::model_view::{self as mv, Look, Settings};
use crate::object::{Document, Object, ObjectId};
use crate::value::{Lang, MlText, Value};

/// On a generated element: which part of the unfold it is (`outline`, `line`, `extent`,
/// `note`, `cutout`).
pub const PART_KEY: &str = "copper_unfold_part";
/// The gap between two rails of one view, model mm.
const GAP: f64 = 40.0;
/// A note's height on the paper, mm.
const NOTE: f64 = 2.5;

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
pub fn signature_text(doc: &Document, s: &Settings) -> String {
    let unfolds: Vec<Option<bending::Unfold>> = rails(doc, s)
        .iter()
        .map(|o| bending::unfold(doc, o))
        .collect();
    format!("{unfolds:?}")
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
    lang: &Lang,
) -> Vec<Change> {
    let unfolds: Vec<bending::Unfold> = rails(doc, s)
        .iter()
        .filter_map(|o| bending::unfold(doc, o))
        .collect();
    if unfolds.is_empty() {
        return Vec::new();
    }
    let width = unfolds.iter().map(|u| u.length).fold(0.0, f64::max);
    let height: f64 =
        unfolds.iter().map(|u| u.width).sum::<f64>() + GAP * (unfolds.len() - 1) as f64;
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
            }
        }
        changes.push(c);
    };
    let mut bottom = height;
    for u in &unfolds {
        bottom -= u.width;
        let y0 = bottom;
        let to_paper = |x: f64, y: f64| -> Point {
            let local = ((x - width / 2.0) / n, (y0 + y - height / 2.0) / n);
            let (x, y) = seized_geom::projection::turn(local, s.rotation);
            pt(mid.0 + x, mid.1 + y)
        };
        let ring = vec![
            to_paper(0.0, 0.0),
            to_paper(u.length, 0.0),
            to_paper(u.length, u.width),
            to_paper(0.0, u.width),
        ];
        tag(
            crate::graphics::new_element(
                page,
                Shape::Polyline {
                    points: ring,
                    closed: true,
                    bulges: Vec::new(),
                },
            )
            .1,
            "outline",
        );
        for b in &u.bends {
            if show.lines {
                let shape = Shape::Line {
                    a: to_paper(b.at, 0.0),
                    b: to_paper(b.at, u.width),
                };
                tag(crate::graphics::new_element(page, shape).1, "line");
            }
            if show.extents {
                for x in [b.extents.0, b.extents.1] {
                    let (_, mut c) = crate::graphics::new_element(
                        page,
                        Shape::Line {
                            a: to_paper(x, 0.0),
                            b: to_paper(x, u.width),
                        },
                    );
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
                let at = to_paper(b.at, u.width);
                let at = pt(at.x, at.y + NOTE / 2.0);
                let (_, c) = crate::text::new_text(
                    page,
                    at,
                    vec![(
                        crate::text::CONTENT_KEY,
                        Value::MlText(MlText::single(lang.clone(), &b.note)),
                    )],
                );
                tag(c, "note");
            }
        }
        if show.pattern {
            for c in &u.cutouts {
                if let Some(v) = crate::machining::contour(c, false, None) {
                    let points = v.iter().map(|(x, y, _)| to_paper(*x, *y)).collect();
                    let bulges = v.iter().map(|(_, _, b)| *b).collect();
                    tag(
                        crate::graphics::new_element(
                            page,
                            Shape::Polyline {
                                points,
                                closed: true,
                                bulges,
                            },
                        )
                        .1,
                        "cutout",
                    );
                }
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
        let rail = cu::Rail {
            path: vec![(0.0, 0.0), (200.0, 0.0), (200.0, 150.0), (350.0, 150.0)],
            radius: 10.0,
            radii: Vec::new(),
            style: cu::Style::Flat,
            width: 30.0,
            thickness: 5.0,
            delivery: 0.0,
        };
        let (id, mut c) = cu::place(&s.doc, &surface, (100.0, 100.0), &rail, &mut st).unwrap();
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
