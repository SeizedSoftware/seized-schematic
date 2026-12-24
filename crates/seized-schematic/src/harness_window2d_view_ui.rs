//! The drawing of a library part's 2D window and the mouse over it (T14.25, ADR-0160; spec
//! HLIB-058, HLIB-059, HLIB-045): a click selects and a drag moves what lies under it, or
//! frames what is to be selected; the selection's own points reshape it and its handles move
//! it along an axis, turn and scale it; a running command takes the points, held by the
//! grid mode. Everything a drag does is shown before it is let go.

use std::collections::HashMap;

use eframe::egui;
use seized_core::command::Change;
use seized_core::graphics;
use seized_core::groups;
use seized_core::harness_points2d as p2;
use seized_core::harness_prefs as prefs;
use seized_core::harness_visibility::{HOVER_SETTING, TREE_SETTING};
use seized_core::harness_window2d as w2;
use seized_core::object::{Document, Object, ObjectId};
use seized_core::value::Value;
use seized_geom::{Point, Rect, Shape, Transform, pt};

use seized_core::harness_symbol as hs;

use crate::handles3d::Handles;
use crate::harness_window2d_ui::{Command, FormulaEdit, Node, Window2d};
use crate::state::AppState;
use crate::tools::Tool;

/// What the view shows whole (HLIB-058).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fit {
    Drawing,
    /// The area the drawing borders define.
    Background,
    Selection,
}

/// What the drag in progress does.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Drag {
    /// Zoom to area; without a corner it waits for the drag to begin.
    Zoom(Option<Point>),
    /// Frames what is selected.
    Frame(Point),
    /// Moves the selection, along X (0) or Y (1) when an arrow is dragged.
    Move {
        from: Point,
        axis: Option<usize>,
    },
    Turn {
        from: Point,
        pivot: Point,
    },
    Scale {
        from: Point,
        pivot: Point,
    },
    /// Moves a point of the element's own.
    Reshape {
        id: ObjectId,
        from: Point,
    },
}

/// What the mouse did over the drawing.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Event {
    Click,
    Double,
    Secondary,
    /// A drag begins where the button went down.
    Press(Point),
    Release,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Input {
    event: Event,
    at: Point,
    ctrl: bool,
}

/// The length of the handles' arms and a handle's reach, screen points.
const ARM: f64 = 60.0;
const REACH: f64 = 7.0;

/// Screen points as mm.
fn mm(w: &Window2d, points: f64) -> f64 {
    points / f64::from(w.view.zoom)
}

fn pos(p: Point) -> egui::Pos2 {
    egui::pos2(p.x as f32, p.y as f32)
}

/// An arrow from `p` pointing along `degrees`, 8 mm long.
fn arrow(p: seized_geom::Point, degrees: f64) -> [Shape; 3] {
    let d = pt(degrees.to_radians().cos(), degrees.to_radians().sin());
    let n = pt(-d.y, d.x);
    let tip = p + d * 8.0;
    [
        Shape::Line { a: p, b: tip },
        Shape::Line {
            a: tip,
            b: tip - d * 2.0 + n * 1.2,
        },
        Shape::Line {
            a: tip,
            b: tip - d * 2.0 - n * 1.2,
        },
    ]
}

/// Whether `part` is a wire symbol, whose elements formulas drive (HPRT-039).
pub(crate) fn wire_symbol(doc: &Document, part: ObjectId) -> bool {
    use seized_core::harness_library::{ItemType, item_type};
    doc.get(part).and_then(item_type) == Some(ItemType::WireSymbol)
}

/// How a point is drawn (HPRT-027, HPRT-041, HPRT-043): an end point as an arrow, a clip
/// point as one with a ring, a pin round or square in its size, a dimension point as a
/// cross. None of it is part of the drawing.
fn glyph(o: &Object) -> Vec<Shape> {
    let (p, a) = p2::placement(o);
    let circle = |radius: f64| Shape::Circle { center: p, radius };
    let line = |a: Point, b: Point| Shape::Line { a: p + a, b: p + b };
    match o.text(p2::KIND_KEY) {
        p2::CLIP => arrow(p, a).into_iter().chain([circle(2.0)]).collect(),
        p2::PIN => vec![p2::pin_shape(o, p)],
        p2::DIMENSION => vec![
            line(pt(-1.5, -1.5), pt(1.5, 1.5)),
            line(pt(-1.5, 1.5), pt(1.5, -1.5)),
        ],
        _ => arrow(p, a).to_vec(),
    }
}

/// `p` where the grid mode puts it (HLIB-059). What a drag moves does not hold itself.
fn snapped(doc: &Document, w: &Window2d, p: Point) -> Point {
    let Some(o) = doc.get(w.window) else { return p };
    let mut keys = w2::key_points(doc, w.window);
    if matches!(w.drag, Some(Drag::Move { .. } | Drag::Reshape { .. })) {
        let own: Vec<Point> = w2::resolve(doc, &w.objects())
            .iter()
            .filter_map(|id| graphics::shape_of(doc.get(*id)?))
            .flat_map(Shape::element_points)
            .collect();
        keys.retain(|k| !own.contains(k));
    }
    w2::snap(o, p, &keys, mm(w, REACH * 1.5))
}

/// The middle of the selection, points included: what turning and scaling keep in place.
fn pivot(doc: &Document, w: &Window2d) -> Option<Point> {
    let at = |p: Point| Rect::from_corners(p, p);
    let mut boxes: Vec<Rect> = w2::resolve(doc, &w.objects())
        .iter()
        .filter_map(|id| doc.get(*id))
        .filter_map(|o| match graphics::shape_of(o) {
            Some(s) => Some(s.bounds()),
            None => (o.class == p2::CLASS).then(|| at(p2::placement(o).0)),
        })
        .collect();
    if w.selection.contains(&Node::ConnectingPoint) {
        boxes.extend(doc.get(w.window).map(|o| at(w2::connecting_point(o).0)));
    }
    let b = boxes.into_iter().reduce(Rect::union)?;
    Some((b.min + b.max) * 0.5)
}

/// The handle of the selection under `p`.
fn grab(doc: &Document, w: &Window2d, p: Point) -> Option<Drag> {
    let c = pivot(doc, w)?;
    let (arm, reach) = (mm(w, ARM), mm(w, REACH));
    let near = |s: Shape| s.hit(p, reach, false);
    let to = |x: f64, y: f64| Shape::Line {
        a: c + pt(x, y) * 0.3,
        b: c + pt(x, y),
    };
    match w.handles? {
        Handles::Move => [to(arm, 0.0), to(0.0, arm)]
            .into_iter()
            .position(near)
            .map(|k| Drag::Move {
                from: p,
                axis: Some(k),
            }),
        Handles::Rotate => near(Shape::Circle {
            center: c,
            radius: arm,
        })
        .then_some(Drag::Turn { from: p, pivot: c }),
        Handles::Scale => {
            let end = c + pt(arm, arm) * 0.7;
            (p.distance(end) <= reach * 1.5).then_some(Drag::Scale { from: p, pivot: c })
        }
    }
}

/// The handles as drawn.
fn handle_shapes(w: &Window2d, c: Point) -> Vec<Shape> {
    let arm = mm(w, ARM);
    let line = |to: Point| Shape::Line { a: c, b: to };
    match w.handles {
        None => Vec::new(),
        Some(Handles::Move) => {
            let head = arm * 0.12;
            let mut out = Vec::new();
            for (d, n) in [(pt(1.0, 0.0), pt(0.0, 1.0)), (pt(0.0, 1.0), pt(-1.0, 0.0))] {
                let tip = c + d * arm;
                out.push(line(tip));
                for side in [n, n * -1.0] {
                    out.push(Shape::Line {
                        a: tip,
                        b: tip - d * head + side * (head * 0.6),
                    });
                }
            }
            out
        }
        Some(Handles::Rotate) => vec![Shape::Circle {
            center: c,
            radius: arm,
        }],
        Some(Handles::Scale) => {
            let end = c + pt(arm, arm) * 0.7;
            let r = pt(1.0, 1.0) * mm(w, 5.0);
            vec![line(end), Shape::rect(end - r, end + r)]
        }
    }
}

/// What the drag makes of the selection with the mouse at `at`; Ctrl turns by 15° steps.
fn motion(doc: &Document, w: &Window2d, at: Point, ctrl: bool) -> Option<Transform> {
    match w.drag? {
        Drag::Move { from, axis } => {
            let mut d = snapped(doc, w, at) - snapped(doc, w, from);
            match axis {
                Some(0) => d.y = 0.0,
                Some(_) => d.x = 0.0,
                None => {}
            }
            Some(Transform::translate(d))
        }
        Drag::Turn { from, pivot } => {
            let mut a = (at - pivot).angle() - (from - pivot).angle();
            if ctrl {
                a = (a / 15.0).round() * 15.0;
            }
            Some(Transform::rotate(a, pivot))
        }
        Drag::Scale { from, pivot } => {
            let f = at.distance(pivot) / from.distance(pivot).max(1e-6);
            Some(Transform::scale(f.max(0.01), pivot))
        }
        _ => None,
    }
}

/// The page-like content of the window as the canvas draws it: texts with a formula show
/// its value with the part as its context (ADR-0163).
fn content(state: &AppState, w: &Window2d) -> Option<seized_io::scene::PageContent> {
    let doc = state.library_doc().ok()?;
    let display = state.library_format();
    let languages = state.display_languages();
    let mut content = seized_io::scene::content_of(
        doc,
        w.window,
        &seized_io::scene::SceneOptions {
            settings: &state.settings,
            languages: &languages,
            project: None,
            display: &display,
            show_invisible: false,
            hidden_color: None,
            empty_text: None,
            edit_background: false,
        },
    )?;
    for it in &mut content.items {
        if let (Some(look), Some(o)) = (&mut it.text, doc.get(it.id))
            && let Some(f) = seized_core::formula::Formula::of(o)
        {
            let env = seized_core::formula::Env {
                doc,
                object: Some(o),
                part: doc.get(w.part),
                document: None,
                project: None,
                format: &display,
            };
            look.lines = vec![seized_core::formula::show(&f, &env)];
        }
    }
    Some(content)
}

/// The sheet the canvas draws: the window's background, without a frame.
fn sheet(size: (f64, f64)) -> seized_io::scene::FrameView {
    let mut frame = seized_core::plot_frame::built_in()[0].clone();
    frame.size_mm = size;
    frame.columns.count = 0;
    frame.rows.count = 0;
    frame.lines.clear();
    frame.fields.clear();
    let path_texts = frame.default_path_texts();
    seized_io::scene::FrameView {
        frame: std::rc::Rc::new(frame),
        scale: 1.0,
        size_mm: size,
        columns: Vec::new(),
        rows: Vec::new(),
        path_texts,
        fields: Vec::new(),
        hidden: false,
    }
}

/// What lies under `p`: a point before the drawing it marks, else the group or element.
fn under(
    doc: &Document,
    w: &Window2d,
    content: &seized_io::scene::PageContent,
    p: Point,
) -> Option<Node> {
    let tol = mm(w, REACH);
    let near = |at: Point, size: f64| p.distance(at) <= tol.max(size);
    let point = p2::in_window(doc, w.window).into_iter().rev().find(|o| {
        let size = o.get(p2::SIZE_KEY).and_then(Value::as_dec).unwrap_or(0.0);
        near(p2::placement(o).0, size)
    });
    if let Some(o) = point {
        return Some(Node::Object(o.id));
    }
    if doc
        .get(w.window)
        .is_some_and(|o| near(w2::connecting_point(o).0, 0.0))
    {
        return Some(Node::ConnectingPoint);
    }
    let it = content.hit(p, w.view.tolerance_mm())?;
    let unit = groups::unit_of(doc, it.id, true);
    let on = |id: ObjectId| {
        doc.get(id)
            .and_then(|o| o.get(w2::SELECTABLE_KEY)?.as_bool())
            != Some(false)
    };
    (on(unit) && on(it.id)).then_some(Node::Object(unit))
}

/// Draws the window and says what the mouse did.
pub fn draw(state: &AppState, ui: &mut egui::Ui, w: &mut Window2d) -> Option<Input> {
    let doc = state.library_doc().ok()?;
    let wo = doc.get(w.window)?;
    let content = content(state, w)?;
    let ((gx, gy), _) = w2::grid(wo);
    let ((bw, bh), shown) = w2::background(wo);
    w.view.grid_mm = gx.max(gy).max(0.01) as f32;
    w.view.show_grid = w2::grid_shown(wo);
    w.view.snap_grid = false;
    let ctrl = ui.input(|i| i.modifiers.command);
    let at = w.cursor;
    let resolved: indexmap::IndexSet<ObjectId> =
        w2::resolve(doc, &w.objects()).into_iter().collect();
    // What moves with a drag, as it is drawn: a text by its block.
    let mut subject: Vec<Shape> = content
        .items
        .iter()
        .filter(|it| resolved.contains(&it.id))
        .map(|it| it.outline().into_owned())
        .collect();
    // The points and the connecting point, the selected ones solid.
    // A dimension point's cross has a colour of its own (HDOC-066).
    let (mut marks, mut chosen, mut crosses) = (Vec::new(), Vec::new(), Vec::new());
    let (cp, turned) = w2::connecting_point(wo);
    let own = p2::in_window(doc, w.window);
    let glyphs = own
        .into_iter()
        .map(|o| (Node::Object(o.id), glyph(o)))
        .chain([(Node::ConnectingPoint, arrow(cp, turned).to_vec())]);
    for (n, shapes) in glyphs {
        if w.selection.contains(&n) || w.tree_hover == Some(n) {
            chosen.extend(shapes);
        } else if matches!(n, Node::Object(id) if doc.get(id).is_some_and(|o| o.text(p2::KIND_KEY) == p2::DIMENSION))
        {
            crosses.extend(shapes);
        } else {
            marks.extend(shapes);
        }
    }
    subject.extend(chosen.iter().cloned());
    let target = snapped(doc, w, at);
    let mut frame = None;
    match w.drag {
        Some(Drag::Frame(from) | Drag::Zoom(Some(from))) => frame = Some((pos(from), pos(at))),
        Some(Drag::Reshape { id, from }) => {
            if let Some(Change::SetProp {
                value: Some(Value::Shape(s)),
                ..
            }) = w2::reshape(doc, id, from, target)
            {
                marks.push(s);
            }
        }
        _ => {
            if let Some(t) = motion(doc, w, at, ctrl) {
                marks.extend(subject.iter().map(|s| s.transform(&t)));
            }
        }
    }
    match &w.command {
        Command::Pointer => {
            if w.drag.is_none()
                && let Some(c) = pivot(doc, w)
            {
                marks.extend(handle_shapes(w, c));
            }
        }
        Command::Editor(t) => marks.extend(t.preview(target, &subject)),
        Command::Pick(p, points) => {
            let mut points = points.clone();
            points.push(target);
            // A single point is under the mouse already.
            if points.len() > 1 {
                marks.extend(p.shapes(&points, w.rows, w.columns));
                marks.extend(points.windows(2).map(|p| Shape::Line { a: p[0], b: p[1] }));
            }
        }
        Command::Measure {
            chain,
            points,
            ended,
        } => {
            let mut points = points.clone();
            if !ended && !points.is_empty() && (*chain || points.len() < 2) {
                points.push(target);
            }
            marks.extend(points.windows(2).map(|p| Shape::Line { a: p[0], b: p[1] }));
        }
    }
    let works = w.command != Command::Pointer
        || matches!(w.drag, Some(Drag::Move { .. } | Drag::Reshape { .. }));
    w.view.snap_target =
        (works && target != at).then_some((target, crate::snap::SnapKind::ElementPoint));
    let hover = state.settings.bool(HOVER_SETTING);
    let pointing = w.command == Command::Pointer;
    let highlightable = |id: ObjectId| {
        let on = |id: ObjectId| {
            doc.get(id)
                .and_then(|o| o.get(w2::HIGHLIGHTABLE_KEY)?.as_bool())
                != Some(false)
        };
        hover && pointing && on(id) && on(groups::unit_of(doc, id, true))
    };
    let from_tree = match w.tree_hover {
        Some(Node::Object(id)) if state.settings.bool(TREE_SETTING) => w2::resolve(doc, &[id]),
        _ => Vec::new(),
    };
    let one = match w.selection[..] {
        [Node::Object(id)] => w2::check_editable(doc, &[id]).is_ok() && resolved.contains(&id),
        _ => false,
    };
    let (images, fonts) = (HashMap::new(), HashMap::new());
    let solid = ui.visuals().warn_fg_color;
    let crossed = crate::canvas::rgb(
        prefs::optional_color(&state.settings, prefs::DIMENSION_POINT_SETTING).unwrap_or_default(),
    );
    let scene = crate::canvas::Scene {
        content: &content,
        overlay: &marks,
        tracked: &[(crosses, crossed), (chosen, solid)],
        selected: &resolved,
        marked: &from_tree,
        unit_of: &|id| groups::unit_of(doc, id, true),
        along: &|_| Default::default(),
        pointed: &[],
        highlightable: &highlightable,
        handles: one && hover,
        window: frame,
        base: shown.then_some(egui::Pos2::ZERO),
        look: crate::canvas::Look::of(&state.settings, Some(prefs::WINDOW2D_SETTING)),
        crosshairs: false,
        insertion_points: false,
        point_arrows: &[],
        qr_shift_jis: false,
        images: &images,
        greeking: state.settings.int(seized_core::settings::GREEKING_SETTING) as f32,
        text_box_mm: None,
        fonts: &fonts,
        message_marks: &[],
    };
    let size = if shown { (bw, bh) } else { (0.0, 0.0) };
    let (response, _) = w.view.show(ui, &sheet(size), &scene);
    if let Some(c) = w.view.cursor_mm {
        w.cursor = pt(f64::from(c.x), f64::from(c.y));
    }
    w.hovered = response.contains_pointer();
    if let Some(fit) = w.fit.take() {
        let area = match fit {
            Fit::Background => None,
            Fit::Drawing => content
                .items
                .iter()
                .map(|it| it.outline().bounds())
                .reduce(Rect::union),
            Fit::Selection => subject.iter().map(Shape::bounds).reduce(Rect::union),
        };
        let area = area.unwrap_or_else(|| w2::background_area(wo));
        // A line has no height and a point no size: some of what is around them shows too.
        let edge = ((area.max - area.min).length() * 0.05).max(1.0);
        w.view.zoom_to(
            pos(area.min - pt(edge, edge)),
            pos(area.max + pt(edge, edge)),
        );
        ui.ctx().request_repaint();
    }
    lengths(ui, &response, w);
    let primary = egui::PointerButton::Primary;
    let event = if response.double_clicked() && w.command == Command::Pointer {
        Event::Double
    } else if response.secondary_clicked() {
        Event::Secondary
    } else if response.drag_started_by(primary) {
        let c = w.view.press_mm(ui)?;
        Event::Press(pt(f64::from(c.x), f64::from(c.y)))
    } else if response.drag_stopped_by(primary) {
        Event::Release
    } else if response.clicked() {
        Event::Click
    } else {
        return None;
    };
    Some(Input {
        event,
        at: w.cursor,
        ctrl,
    })
}

/// The measured lengths at their links, the total at the end of a chain (HLIB-045).
fn lengths(ui: &egui::Ui, response: &egui::Response, w: &Window2d) {
    let Command::Measure { chain, points, .. } = &w.command else {
        return;
    };
    let painter = ui.painter_at(response.rect);
    let say = |at: Point, text: String| {
        let at = w.view.screen_of(pos(at)) + egui::vec2(8.0, -8.0);
        let font = egui::FontId::proportional(13.0);
        let color = ui.visuals().strong_text_color();
        let g = painter.layout_no_wrap(text, font, color);
        let r = egui::Rect::from_min_size(at, g.size()).expand(3.0);
        painter.rect_filled(r, 2.0, ui.visuals().extreme_bg_color);
        painter.galley(at, g, color);
    };
    let mut total = 0.0;
    for p in points.windows(2) {
        let l = p[0].distance(p[1]);
        total += l;
        say((p[0] + p[1]) * 0.5, format!("{l:.2} mm"));
    }
    if *chain && points.len() > 2 {
        say(points[points.len() - 1], format!("Σ {total:.2} mm"));
    }
}

impl AppState {
    /// The middle of the selection in the shown window.
    pub(crate) fn window2d_pivot(&self) -> Option<Point> {
        pivot(self.library_doc().ok()?, self.harness_w2d.as_ref()?)
    }

    fn window2d_under(&self, p: Point) -> Option<Node> {
        let w = self.harness_w2d.as_ref()?;
        under(self.library_doc().ok()?, w, &content(self, w)?, p)
    }

    /// A click in the shown window at `p` (HLIB-058, HLIB-060): the running command takes it,
    /// held by the grid mode, else it selects what is under it; Ctrl adds or removes.
    pub fn click_window2d(&mut self, p: Point, ctrl: bool) -> Result<(), String> {
        let w = self.harness_w2d.as_ref().ok_or("Open the 2D windows")?;
        if w.command != Command::Pointer {
            let p = snapped(self.library_doc()?, w, p);
            return self.window2d_point(p);
        }
        let hit = self.window2d_under(p);
        let w = self.harness_w2d.as_mut().expect("open");
        match (hit, ctrl) {
            (Some(n), true) => match w.selection.iter().position(|x| *x == n) {
                Some(k) => {
                    w.selection.remove(k);
                }
                None => w.selection.push(n),
            },
            (Some(n), false) => w.selection = vec![n],
            (None, false) => w.selection.clear(),
            (None, true) => {}
        }
        Ok(())
    }

    /// What the mouse did in the shown window.
    pub(crate) fn window2d_mouse(&mut self, e: &Input) -> Result<(), String> {
        let w = self.harness_w2d.as_mut().ok_or("Open the 2D windows")?;
        let running = w.command != Command::Pointer;
        match e.event {
            Event::Click => self.click_window2d(e.at, e.ctrl),
            Event::Double => self.open_window2d_object(e.at),
            Event::Secondary => {
                // HLIB-060: the right button anchors a polygon's last point.
                if let Command::Editor(Tool::Polyline {
                    points,
                    closed: true,
                }) = &w.command
                    && points.len() > 1
                {
                    self.click_window2d(e.at, false)?;
                }
                self.finish_window2d()
            }
            Event::Press(p) => {
                if let Some(Drag::Zoom(from)) = &mut w.drag {
                    *from = Some(p);
                } else if !running {
                    self.press_window2d(p, e.ctrl);
                }
                Ok(())
            }
            // The mouse moved a little while it clicked.
            Event::Release if running && w.drag.is_none() => self.click_window2d(e.at, false),
            Event::Release => self.release_window2d(e.at, e.ctrl),
        }
    }

    /// The button went down at `p` and the mouse moves: what the drag does.
    fn press_window2d(&mut self, p: Point, ctrl: bool) {
        let Some(w) = self.harness_w2d.as_ref() else {
            return;
        };
        let Ok(doc) = self.library_doc() else { return };
        let mut drag = grab(doc, w, p);
        // HLIB-058: an object's own points reshape it while highlighting is on.
        if let (None, [Node::Object(id)], true) =
            (drag, &w.selection[..], self.settings.bool(HOVER_SETTING))
            && w2::check_editable(doc, &[*id]).is_ok()
            && let Some(s) = doc
                .get(*id)
                .filter(|o| o.class != seized_core::props::class::TEXT)
                .and_then(graphics::shape_of)
        {
            drag = s
                .element_points()
                .into_iter()
                .find(|q| q.distance(p) <= mm(w, REACH))
                .map(|from| Drag::Reshape { id: *id, from });
        }
        let under = self.window2d_under(p);
        let w = self.harness_w2d.as_mut().expect("open");
        w.drag = Some(drag.unwrap_or_else(|| match under {
            None => Drag::Frame(p),
            Some(n) => {
                if !w.selection.contains(&n) {
                    if !ctrl {
                        w.selection.clear();
                    }
                    w.selection.push(n);
                }
                Drag::Move {
                    from: p,
                    axis: None,
                }
            }
        }));
    }

    /// The drag ends at `at`: what it showed is done.
    fn release_window2d(&mut self, at: Point, ctrl: bool) -> Result<(), String> {
        let w = self.harness_w2d.as_ref().ok_or("Open the 2D windows")?;
        let doc = self.library_doc()?;
        let t = motion(doc, w, at, ctrl);
        let drag = w.drag;
        let done = match drag {
            Some(Drag::Frame(from)) => {
                let inside = framed(doc, w, from, at);
                let w = self.harness_w2d.as_mut().expect("open");
                if !ctrl {
                    w.selection.clear();
                }
                for n in inside {
                    if !w.selection.contains(&n) {
                        w.selection.push(n);
                    }
                }
                Ok(())
            }
            Some(Drag::Reshape { id, from }) => {
                match w2::reshape(doc, id, from, snapped(doc, w, at)) {
                    Some(c) => self.library_commit("Reshape", vec![c]),
                    None => Ok(()),
                }
            }
            Some(Drag::Zoom(Some(from))) => {
                let w = self.harness_w2d.as_mut().expect("open");
                w.view.zoom_to(pos(from), pos(at));
                Ok(())
            }
            _ => t.map_or(Ok(()), |t| self.transform_window2d(&t)),
        };
        if let Some(w) = &mut self.harness_w2d {
            w.drag = None;
        }
        done
    }

    /// A double-click: a table opens its settings, a text its formula (HDOC-017), another
    /// element of a wire symbol the first of its formulas (HPRT-039).
    fn open_window2d_object(&mut self, p: Point) -> Result<(), String> {
        self.click_window2d(p, false)?;
        let Some(Node::Object(id)) = self.window2d_under(p) else {
            return Ok(());
        };
        let doc = self.library_doc()?;
        let table = seized_core::harness_table::of(doc, id);
        let o = doc.get(id);
        let text = o
            .filter(|o| o.class == seized_core::props::class::TEXT)
            .map(|o| seized_core::formula::Formula::of(o).unwrap_or_default());
        let part = self.harness_w2d.as_ref().map(|w| w.part);
        let driven = o
            .filter(|_| part.is_some_and(|p| wire_symbol(doc, p)))
            .and_then(|o| {
                let (key, _, want) = *hs::driven(o).first()?;
                Some((key, want, hs::formulas(o).remove(key).unwrap_or_default()))
            });
        let w = self.harness_w2d.as_mut().expect("open");
        if let Some(t) = table {
            w.table = Some(crate::harness_window2d_table_ui::TableDialog::of(id, t));
        } else if let Some(formula) = text {
            w.formula = Some(FormulaEdit {
                target: id,
                property: None,
                want: seized_core::formula::Type::Text,
                formula,
            });
        } else if let Some((property, want, formula)) = driven {
            w.formula = Some(FormulaEdit {
                target: id,
                property: Some(property),
                want,
                formula,
            });
        }
        Ok(())
    }

    /// The keys over the drawing (HLIB-004, HLIB-058): Esc ends the command, then puts the
    /// handles away, then selects nothing; Space finishes or repeats; Backspace takes the
    /// last point back; Delete; the arrows move the selection by the grid, held to repeat.
    pub(crate) fn window2d_keys(&mut self, ctx: &egui::Context) {
        let Some(w) = &mut self.harness_w2d else {
            return;
        };
        if ctx.egui_wants_keyboard_input() {
            return;
        }
        use egui::Key;
        let part = w.part;
        let (pressed, held) = ctx.input(|i| {
            let keys: Vec<Key> = i
                .events
                .iter()
                .filter_map(|e| match e {
                    egui::Event::Key {
                        key, pressed: true, ..
                    } => Some(*key),
                    _ => None,
                })
                .collect();
            (keys, i.modifiers)
        });
        let hovered = w.hovered;
        for key in pressed {
            let r = match key {
                Key::F2 if held.command && held.shift => self.remove_window2d(),
                Key::F2 if held.command => self.add_window2d(part).map(drop),
                _ if !hovered => continue,
                Key::Escape => {
                    self.escape_window2d();
                    Ok(())
                }
                Key::Space => self.repeat_window2d(),
                Key::Backspace => {
                    self.step_back_window2d();
                    Ok(())
                }
                Key::Delete => self.delete_window2d(),
                Key::A if held.command => {
                    self.select_all_window2d();
                    Ok(())
                }
                Key::G if held.command && held.shift => self.ungroup_window2d(),
                Key::G if held.command => self.group_window2d().map(drop),
                Key::ArrowLeft => self.nudge_window2d(-1.0, 0.0, held.shift),
                Key::ArrowRight => self.nudge_window2d(1.0, 0.0, held.shift),
                Key::ArrowDown => self.nudge_window2d(0.0, -1.0, held.shift),
                Key::ArrowUp => self.nudge_window2d(0.0, 1.0, held.shift),
                Key::M | Key::R if !held.command => {
                    let h = if key == Key::M {
                        Handles::Move
                    } else {
                        Handles::Rotate
                    };
                    if let Some(w) = &mut self.harness_w2d {
                        w.handles = Some(h);
                    }
                    Ok(())
                }
                _ => continue,
            };
            if let Some(w) = &mut self.harness_w2d {
                w.message = r.err();
            }
        }
    }

    fn escape_window2d(&mut self) {
        let Some(w) = &mut self.harness_w2d else {
            return;
        };
        if w.command != Command::Pointer {
            w.command = Command::Pointer;
        } else if w.drag.take().is_none() && w.handles.take().is_none() {
            w.selection.clear();
        }
    }

    /// Takes the running command's last point back.
    fn step_back_window2d(&mut self) {
        if let Some(
            Command::Pick(_, points)
            | Command::Measure { points, .. }
            | Command::Editor(Tool::Polyline { points, .. }),
        ) = self.harness_w2d.as_mut().map(|w| &mut w.command)
        {
            points.pop();
        }
    }

    fn select_all_window2d(&mut self) {
        let (Ok(doc), Some(w)) = (self.library_doc(), self.harness_w2d.as_ref()) else {
            return;
        };
        let mut all = Vec::new();
        for o in graphics::elements(doc, w.window) {
            let n = Node::Object(groups::unit_of(doc, o.id, true));
            if !all.contains(&n) {
                all.push(n);
            }
        }
        self.harness_w2d.as_mut().expect("open").selection = all;
    }

    /// Moves the selection a grid distance, or 1 mm where the grid holds nothing; with Shift
    /// a tenth of it.
    fn nudge_window2d(&mut self, x: f64, y: f64, fine: bool) -> Result<(), String> {
        let w = self.harness_w2d.as_ref().ok_or("Open the 2D windows")?;
        if w.selection.is_empty() {
            return Ok(());
        }
        let o = self.library_doc()?.get(w.window).ok_or("No such window")?;
        let ((gx, gy), mode) = w2::grid(o);
        let step = |g: f64| {
            let g = if mode.snaps_to_grid() && g > 0.0 {
                g
            } else {
                1.0
            };
            if fine { g / 10.0 } else { g }
        };
        self.transform_window2d(&Transform::translate(pt(x * step(gx), y * step(gy))))
    }
}

/// What the frame from `a` to `b` selects (GED-023): drawn to the right what lies inside,
/// to the left also what it touches.
fn framed(doc: &Document, w: &Window2d, a: Point, b: Point) -> Vec<Node> {
    let r = Rect::from_corners(a, b);
    let touches = b.x < a.x;
    let mut out = Vec::new();
    for o in graphics::elements(doc, w.window) {
        let taken = graphics::shape_of(o).is_some_and(|s| s.inside(r) || touches && s.crosses(r));
        let on = |id: ObjectId| {
            doc.get(id)
                .and_then(|o| o.get(w2::SELECTABLE_KEY)?.as_bool())
                != Some(false)
        };
        let unit = groups::unit_of(doc, o.id, true);
        let n = Node::Object(unit);
        if taken && on(o.id) && on(unit) && !out.contains(&n) {
            out.push(n);
        }
    }
    let points = p2::in_window(doc, w.window).into_iter();
    out.extend(
        points
            .filter(|o| r.contains(p2::placement(o).0))
            .map(|o| Node::Object(o.id)),
    );
    out
}
