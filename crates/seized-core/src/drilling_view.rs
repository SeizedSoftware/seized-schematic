//! 2D drilling views and the cut-out legend (T8.24 part 2, ADR-0126; spec MFG-017, MFG-018,
//! RPT-016~): a model view flagged as a drilling view draws the machining fields of its basic
//! items, each field's rectangle and its holes, cut-outs and outlines in field coordinates,
//! and records each cut-out for the cut-out legend.

use seized_geom::{Point, Rect, Shape, pt};

use crate::command::Change;
use crate::drilling::{self as dr, DrillType};
use crate::format::Choice;
use crate::machining as mc;
use crate::model_view::{self as mv, Settings};
use crate::object::{Document, Object, ObjectId};
use crate::placement3d as p3;
use crate::value::Value;

/// The cut-out legend report type (MFG-018, RPT-016).
pub const CUT_OUT_LEGEND: &str = "cut_out_legend";
/// The gap between two fields of one view, in model mm.
const FIELD_GAP: f64 = 50.0;

/// The NC-relevant items view `s` draws (MFG-017): each basic item, or the next item above it
/// that is NC-relevant; without basic items every NC-relevant item of the layout space.
pub fn items(doc: &Document, s: &Settings) -> Vec<ObjectId> {
    if s.items.is_empty() {
        let all = [s.space];
        return mc::selection(doc, &all, false)
            .into_iter()
            .filter(|id| doc.get(*id).is_some_and(mc::nc_relevant))
            .collect();
    }
    let mut out = Vec::new();
    for id in &s.items {
        let mut at = doc.get(*id);
        let mut depth = 0;
        while let Some(o) = at.filter(|_| depth < 256) {
            let surface_item = match crate::logic3d::kind(o) {
                Some(crate::logic3d::Kind::MountingSurface) => o.parent.and_then(|p| doc.get(p)),
                _ => Some(o),
            };
            if let Some(i) =
                surface_item.filter(|i| crate::placement3d::is_item(i) && mc::nc_relevant(i))
            {
                if !out.contains(&i.id) {
                    out.push(i.id);
                }
                break;
            }
            at = o.parent.and_then(|p| doc.get(p));
            depth += 1;
        }
    }
    out
}

/// The surface fields view `s` shows (MFG-017): length-variable items' own holes are
/// machined on the item, not shown on the panel's view, so only surface fields.
pub fn fields(doc: &Document, s: &Settings) -> Vec<mc::Field> {
    mc::fields(doc, &items(doc, s), mc::Zero::default())
        .fields
        .into_iter()
        .filter(|f| f.surface.is_some())
        .collect()
}

/// What a drilling view's content depends on, for its signature (MFG-017): the fields, the
/// user outlines cut out and the items mounted there.
pub fn signature_text(doc: &Document, s: &Settings, ctx: &mv::Context<'_>) -> String {
    let fields = fields(doc, s);
    let mut outlines: Vec<&str> = fields
        .iter()
        .flat_map(|f| &f.features)
        .filter(|f| f.cutout.kind == DrillType::Outline)
        .map(|f| f.cutout.outline.as_str())
        .collect();
    outlines.sort_unstable();
    outlines.dedup();
    let outlines: Vec<_> = outlines
        .into_iter()
        .map(|name| (name, (ctx.outline)(name).and_then(|o| o.vertices())))
        .collect();
    let mounted: Vec<_> = fields
        .iter()
        .filter_map(|f| doc.get(f.surface?))
        .flat_map(|surface| crate::collision3d::items_on(doc, surface))
        .flat_map(|id| doc.subtree(id))
        .filter_map(|id| doc.get(id))
        .filter(|o| p3::is_item(o) && !crate::devices3d::hidden(doc, o))
        .map(|o| {
            let box_of = crate::collision3d::stored_bounds(doc, o);
            (o.text(p3::MODEL_KEY), p3::world(doc, o), box_of)
        })
        .collect();
    let labels = mv::label_signature(doc, s, &labelled(doc, s, &fields, ctx), ctx);
    format!("{fields:?}{outlines:?}{mounted:?}{labels}")
}

/// The items a drilling view labels (MFG-017): those drilled, and those mounted on them.
fn labelled<'a>(
    doc: &'a Document,
    s: &Settings,
    fields: &[mc::Field],
    ctx: &mv::Context<'_>,
) -> Vec<&'a Object> {
    if s.labeling.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    for f in fields {
        out.extend(doc.get(f.item));
        out.extend(mc::mounted(doc, f, ctx.models).into_iter().map(|m| m.0));
    }
    out
}

fn polyline(points: Vec<Point>, bulges: Vec<f64>) -> Shape {
    Shape::Polyline {
        points,
        closed: true,
        bulges,
    }
}

/// The generated elements of drilling view `id` (MFG-017): fields side by side, each its
/// rectangle, the items mounted on it and its cut-outs' contours (a user outline whose file
/// is missing as a cross at its origin), with automatic dimensioning the places of its
/// cut-outs, and for each cut-out a record of its data in field coordinates for the legend.
#[allow(clippy::too_many_arguments)]
pub fn generate(
    doc: &Document,
    id: ObjectId,
    s: &Settings,
    page: ObjectId,
    frame: Rect,
    offset: (f64, f64),
    ctx: &mv::Context<'_>,
) -> Vec<Change> {
    let fields = fields(doc, s);
    if fields.is_empty() {
        return Vec::new();
    }
    let width: f64 =
        fields.iter().map(|f| f.size.0).sum::<f64>() + FIELD_GAP * (fields.len() - 1) as f64;
    let height = fields.iter().map(|f| f.size.1).fold(0.0, f64::max);
    let fw = frame.max.x - frame.min.x;
    let fh = frame.max.y - frame.min.y;
    let n = mv::scale_for(s, (width, height), (fw, fh));
    let mid = (
        (frame.min.x + frame.max.x) / 2.0 + offset.0,
        (frame.min.y + frame.max.y) / 2.0 + offset.1,
    );
    let drawn = |mut c: Change, color: i64, width: f64| {
        if let Change::Insert(o) = &mut c {
            o.props
                .insert_raw(mv::OF_KEY, 0, Value::Text(id.to_string()));
            if o.class == crate::props::class::GRAPHICAL_ELEMENT {
                o.props
                    .insert_raw(crate::format::COLOR_KEY, 0, Value::Int(color));
                if width > 0.0 {
                    let key = crate::graphics::LINE_THICKNESS_KEY;
                    o.props.insert_raw(key, 0, Value::Coord(width));
                }
            }
        }
        c
    };
    let tag = |c: Change| drawn(c, ctx.look.line, s.edge_width);
    let mut changes = Vec::new();
    let mut left = 0.0;
    let mut position = 0i64;
    for f in &fields {
        let x0 = left;
        let to_paper = |x: f64, y: f64| -> Point {
            let local = ((x0 + x - width / 2.0) / n, (y - height / 2.0) / n);
            let (x, y) = seized_geom::projection::turn(local, s.rotation);
            pt(mid.0 + x, mid.1 + y)
        };
        let (w, h) = f.size;
        let rect = vec![
            to_paper(0.0, 0.0),
            to_paper(w, 0.0),
            to_paper(w, h),
            to_paper(0.0, h),
        ];
        changes.push(tag(crate::graphics::new_element(
            page,
            polyline(rect, Vec::new()),
        )
        .1));
        for (a, b) in mc::silhouettes(doc, f, ctx.models, mv::PAPER_CELL * n, s.silhouettes) {
            let shape = Shape::Line {
                a: to_paper(a.0, a.1),
                b: to_paper(b.0, b.1),
            };
            let line = crate::graphics::new_element(page, shape).1;
            changes.push(drawn(line, ctx.look.hidden, 0.0));
        }
        if !s.labeling.is_empty() {
            let field = Rect::from_corners(pt(0.0, 0.0), pt(f.size.0, f.size.1));
            let own = doc.get(f.item).map(|o| (o, field));
            let texts = f64::from(s.rotation % 4) * 90.0;
            for (o, r) in own.into_iter().chain(mc::mounted(doc, f, ctx.models)) {
                let at = to_paper((r.min.x + r.max.x) / 2.0, (r.min.y + r.max.y) / 2.0);
                changes.extend(
                    mv::label(doc, s, o, (page, at, texts), ctx)
                        .into_iter()
                        .map(&tag),
                );
            }
        }
        if s.auto_dimension {
            // Along the lower and the left edge of the field: where its cut-outs lie.
            let places = |of: fn(&dr::Cutout) -> f64, end: f64| {
                let own = f.features.iter().map(|x| of(&x.cutout));
                let mut v: Vec<f64> = own.chain([0.0, end]).collect();
                v.sort_by(f64::total_cmp);
                v.dedup_by(|a, b| (*a - *b).abs() < 0.01);
                v
            };
            let quarter = f64::from(s.rotation % 4) * 90.0;
            let below = places(|c| c.at.0, w).into_iter().map(|x| to_paper(x, 0.0));
            let left_of = places(|c| c.at.1, h).into_iter().map(|y| to_paper(0.0, y));
            for (points, angle, gap) in [
                (below.collect(), quarter, -mv::DIMENSION_GAP),
                (left_of.collect(), quarter + 90.0, mv::DIMENSION_GAP),
            ] {
                let d = mv::dimension(page, points, angle, gap, n);
                changes.push(tag(Change::Insert(d)));
            }
        }
        for feature in &f.features {
            let c = &feature.cutout;
            let outline = (c.kind == DrillType::Outline).then(|| (ctx.outline)(&c.outline));
            match mc::contour(c, feature.mirrored, outline.flatten().as_ref()) {
                Some(v) => {
                    let points = v.iter().map(|(x, y, _)| to_paper(*x, *y)).collect();
                    // A quarter turn keeps bulges; the view never mirrors.
                    let bulges = v.iter().map(|(_, _, b)| *b).collect();
                    changes.push(tag(crate::graphics::new_element(
                        page,
                        polyline(points, bulges),
                    )
                    .1));
                }
                None => {
                    for (a, b) in [((-3.0, 0.0), (3.0, 0.0)), ((0.0, -3.0), (0.0, 3.0))] {
                        let shape = Shape::Line {
                            a: to_paper(c.at.0 + a.0 * n, c.at.1 + a.1 * n),
                            b: to_paper(c.at.0 + b.0 * n, c.at.1 + b.1 * n),
                        };
                        changes.push(tag(crate::graphics::new_element(page, shape).1));
                    }
                }
            }
            changes.push(tag(Change::Insert(record(page, c, position))));
            position += 1;
        }
        left += w + FIELD_GAP;
    }
    changes
}

/// A cut-out's data for the legend (MFG-018): an object of the drilling pattern item class
/// on the view's page, in field coordinates.
fn record(page: ObjectId, c: &dr::Cutout, position: i64) -> Object {
    let mut o = Object::new(dr::ITEM_CLASS);
    o.parent = Some(page);
    let p = &mut o.props;
    p.insert_raw(dr::DRILL_TYPE_KEY, 0, Value::Int(c.kind.code()));
    p.insert_raw(dr::SUBTYPE_KEY, 0, Value::Int(c.subtype.code()));
    p.insert_raw(dr::X_KEY, 0, Value::Dec(c.at.0));
    p.insert_raw(dr::Y_KEY, 0, Value::Dec(c.at.1));
    p.insert_raw(dr::ANGLE_KEY, 0, Value::Dec(c.angle));
    for (k, v) in dr::DIMENSION_KEYS.iter().zip(c.dimensions) {
        p.insert_raw(k, 0, Value::Dec(v));
    }
    if c.kind == DrillType::Outline {
        p.insert_raw(dr::OUTLINE_KEY, 0, Value::Text(c.outline.clone()));
    }
    p.insert_raw(dr::ITEM_POSITION_KEY, 0, Value::Int(position));
    o
}

/// Whether view `o` is a drilling view (MFG-017).
pub fn is(o: &Object) -> bool {
    o.class == mv::CLASS && matches!(o.get(mv::DRILLING_KEY), Some(Value::Bool(true)))
}

/// The cut-outs view `id` lists in its legend, in drawing order (MFG-018).
pub fn cut_outs(doc: &Document, id: ObjectId) -> Vec<&Object> {
    let mut v: Vec<&Object> = mv::generated(doc, id)
        .into_iter()
        .filter(|o| o.class == dr::ITEM_CLASS)
        .collect();
    v.sort_by_key(|o| o.get(dr::ITEM_POSITION_KEY).and_then(Value::as_int));
    v
}

/// The cut-out legend's records (MFG-018, RPT-016): per drilling view not suppressing its
/// legend, one per cut-out, the view the header and page break.
pub fn records(doc: &Document) -> Vec<crate::report::Item<'_>> {
    use crate::form_fill::Record;
    let mut out = Vec::new();
    for view in mv::views(doc).into_iter().filter(|v| is(v)) {
        if matches!(view.get(mv::SUPPRESS_LEGEND_KEY), Some(Value::Bool(true))) {
            continue;
        }
        let name = format!("Drilling view {}", view.text(mv::NAME_KEY));
        for (k, o) in cut_outs(doc, view.id).into_iter().enumerate() {
            let mut r = Record::with("record", o);
            r.objects.insert("cut_out".into(), vec![o]);
            r.objects.insert("3d_model_view".into(), vec![view]);
            r.header = Some(view);
            r.form = mv::legend_form(view);
            r.group = name.clone();
            r.device = name.clone();
            r.name = format!(
                "{} {}",
                DrillType::from_code(
                    o.get(dr::DRILL_TYPE_KEY)
                        .and_then(Value::as_int)
                        .unwrap_or(0),
                )
                .name(),
                k + 1
            );
            r.page_break = name.clone();
            r.sort_keys = vec![name.clone(), format!("{k:08}")];
            out.push(crate::report::plain(r));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Session;
    use crate::drilling::{Cutout, Subtype};
    use crate::mechanics3d as m3;
    use crate::props::{PropertyRegistry, class};
    use seized_geom::model3d::{Model, Rigid};

    fn session() -> (Session, ObjectId, ObjectId, ObjectId) {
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
        let (panel, c) = m3::mounting_panel(
            &s.doc,
            &[],
            space,
            &Rigid::IDENTITY,
            (600.0, 400.0, 3.0),
            &mut st,
        )
        .unwrap();
        s.commit("panel", c).unwrap();
        let surface = crate::logic3d::of_item(&s.doc, panel)
            .into_iter()
            .find(|o| crate::logic3d::kind(o) == Some(crate::logic3d::Kind::MountingSurface))
            .unwrap()
            .id;
        let mut page = Object::new(class::PAGE);
        page.parent = Some(root_id);
        let page_id = page.id;
        s.commit_system("page", vec![Change::Insert(page)]).unwrap();
        (s, space, surface, page_id)
    }

    fn cut(
        s: &mut Session,
        surface: ObjectId,
        kind: DrillType,
        at: (f64, f64),
        d: [f64; 3],
    ) -> ObjectId {
        let sf = s.doc.get(surface).unwrap().clone();
        let c = Cutout {
            kind,
            subtype: Subtype::Square,
            at,
            angle: 0.0,
            dimensions: d,
            outline: String::new(),
            always: false,
        };
        let o = dr::insert(&s.doc, &sf, &c).unwrap();
        let id = o.id;
        s.commit("cut", vec![Change::Insert(o)]).unwrap();
        id
    }

    #[test]
    fn a_drilling_view_and_its_cut_out_legend() {
        // MFG-018 AC: a view with 3 holes and a rectangle gives a 4-row legend. MFG-017 AC:
        // a change leaves the view as it is until Update; a frozen view stays.
        let (mut s, space, surface, page) = session();
        for x in [50.0, 100.0, 150.0] {
            cut(
                &mut s,
                surface,
                DrillType::Drill,
                (x, 100.0),
                [6.0, 0.0, 0.0],
            );
        }
        let rect = cut(
            &mut s,
            surface,
            DrillType::Rectangle,
            (300.0, 200.0),
            [40.0, 20.0, 0.0],
        );
        let mut set = Settings::new(space);
        set.drilling = true;
        let frame = Rect {
            min: pt(20.0, 20.0),
            max: pt(220.0, 160.0),
        };
        let (view, c) = mv::new(&s.doc, page, frame, &set);
        s.commit("view", vec![c]).unwrap();
        let ch = mv::testing::updated(&s.doc, view).unwrap();
        s.commit("update", ch).unwrap();
        assert_eq!(cut_outs(&s.doc, view).len(), 4);
        assert_eq!(records(&s.doc).len(), 4);
        // The field rectangle and four contours drawn.
        let drawn = mv::generated(&s.doc, view)
            .into_iter()
            .filter(|o| o.class == class::GRAPHICAL_ELEMENT)
            .count();
        assert_eq!(drawn, 5);
        // A change: the view is out of date but unchanged until Update.
        let vo = s.doc.get(view).unwrap().clone();
        assert!(!mv::testing::is_outdated(&s.doc, &vo));
        s.commit("del", vec![Change::Remove(rect)]).unwrap();
        let vo = s.doc.get(view).unwrap().clone();
        assert!(mv::testing::is_outdated(&s.doc, &vo));
        assert_eq!(cut_outs(&s.doc, view).len(), 4);
        // Frozen: Update is refused and the view stays.
        s.commit(
            "freeze",
            vec![Change::set(view, mv::FROZEN_KEY, Value::Bool(true))],
        )
        .unwrap();
        assert!(mv::testing::updated(&s.doc, view).is_err());
        s.commit(
            "thaw",
            vec![Change::set(view, mv::FROZEN_KEY, Value::Bool(false))],
        )
        .unwrap();
        let ch = mv::testing::updated(&s.doc, view).unwrap();
        s.commit("update", ch).unwrap();
        assert_eq!(cut_outs(&s.doc, view).len(), 3);
        // Suppressed: no legend.
        s.commit(
            "sup",
            vec![Change::set(
                view,
                mv::SUPPRESS_LEGEND_KEY,
                Value::Bool(true),
            )],
        )
        .unwrap();
        assert!(records(&s.doc).is_empty());
    }

    #[test]
    fn a_drilling_view_draws_outlines_items_and_dimensions() {
        // MFG-017: a user outline from its file, the mounted item by its edges or as a
        // rectangle, the places of the cut-outs and the edge width.
        let (mut s, space, surface, page) = session();
        let sf = s.doc.get(surface).unwrap().clone();
        let c = Cutout {
            kind: DrillType::Outline,
            subtype: Subtype::Square,
            at: (300.0, 200.0),
            angle: 0.0,
            dimensions: [0.0; 3],
            outline: "Window".into(),
            always: false,
        };
        let o = dr::insert(&s.doc, &sf, &c).unwrap();
        s.commit("cut", vec![Change::Insert(o)]).unwrap();
        let mut store = |_: &Model| Ok("f".repeat(64));
        let points = ((100.0, 100.0), (400.0, 100.0));
        let (kind, center) = (m3::LengthKind::MountingRail, m3::LengthHandle::Center);
        let (_, c) = m3::length_item(&sf, kind, (35.0, 7.5), points, center, &mut store).unwrap();
        s.commit("rail", c).unwrap();
        let mut outline = crate::outline::Outline::new(crate::outline::Kind::Nc);
        outline.elements.push(crate::outline::Element::Circle {
            center: pt(0.0, 0.0),
            radius: 20.0,
        });
        let rail = std::sync::Arc::new(Model::cuboid(
            seized_geom::view3d::v3(0.0, 0.0, 0.0),
            seized_geom::view3d::v3(300.0, 35.0, 7.5),
        ));
        let models = |_: &Object| Some(rail.clone());
        let window = |name: &str| (name == "Window").then(|| outline.clone());
        let mut set = Settings::new(space);
        set.drilling = true;
        set.auto_dimension = true;
        set.edge_width = 0.5;
        let frame = Rect {
            min: pt(0.0, 0.0),
            max: pt(600.0, 400.0),
        };
        let of = |set: &Settings, ctx: &mv::Context<'_>| -> Vec<Object> {
            let id = ObjectId::new();
            generate(&s.doc, id, set, page, frame, (0.0, 0.0), ctx)
                .into_iter()
                .filter_map(|c| match c {
                    Change::Insert(o) => Some(o),
                    _ => None,
                })
                .collect()
        };
        mv::testing::with(|c| {
            let from = &mv::Context {
                models: &models,
                outline: &window,
                ..*c
            };
            let all = of(&set, from);
            let dimensions = all.iter().filter(|o| o.class == class::DIMENSION);
            assert_eq!(dimensions.count(), 2);
            let bulged = |o: &&Object| {
                matches!(crate::graphics::shape_of(o), Some(Shape::Polyline { bulges, .. })
                if bulges.iter().any(|b| *b != 0.0))
            };
            let ring = all.iter().find(bulged).unwrap();
            assert_eq!(
                ring.get(crate::graphics::LINE_THICKNESS_KEY),
                Some(&Value::Coord(0.5))
            );
            let lines = |v: &[Object]| -> Vec<(Point, Point)> {
                v.iter()
                    .filter_map(|o| match crate::graphics::shape_of(o)? {
                        Shape::Line { a, b } => Some((*a, *b)),
                        _ => None,
                    })
                    .collect()
            };
            // Drawn at 1:1 in the middle of the frame: the rail's edges where it lies.
            let rail_lines = lines(&all);
            assert!(!rail_lines.is_empty());
            for (a, b) in &rail_lines {
                for p in [a, b] {
                    assert!((99.9..=400.1).contains(&p.x), "{p:?}");
                    assert!((82.4..=117.6).contains(&p.y), "{p:?}");
                }
            }
            // Item labeling: the panel and the rail on it.
            assert!(all.iter().all(|o| o.class != class::TEXT));
            set.labeling = crate::view_schemes::DEFAULT.into();
            let texts = |v: Vec<Object>| v.iter().filter(|o| o.class == class::TEXT).count();
            assert_eq!(texts(of(&set, from)), 2);
            set.silhouettes = false;
            assert_eq!(lines(&of(&set, from)).len(), 4);
            // Its file gone, the outline is a cross and the view out of date.
            let gone = &mv::Context {
                outline: &|_| None,
                ..*from
            };
            assert_eq!(lines(&of(&set, gone)).len(), 6);
            assert_ne!(
                signature_text(&s.doc, &set, from),
                signature_text(&s.doc, &set, gone)
            );
        });
    }
}
