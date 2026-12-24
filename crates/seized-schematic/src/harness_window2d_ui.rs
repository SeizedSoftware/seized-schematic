//! A library part's 2D windows in the desktop (T10.23, T14.25, ADR-0160; spec HLIB-057 to
//! HLIB-064): the page editor's canvas and drawing commands over the library document, in the
//! place of the work area as the 3D window is. The part's windows are tabs (Ctrl+F2 adds
//! one, Ctrl+Shift+F2 removes it); the navigation tree stands on the left, the commands and
//! properties on the right, and the running command's bar with typed coordinates below. The
//! mouse is in `harness_window2d_view_ui`, the properties in `harness_window2d_props_ui`.

use std::path::{Path, PathBuf};

use eframe::egui;
use seized_core::command::Change;
use seized_core::graphics::{self, Restack};
use seized_core::groups;
use seized_core::harness_points2d as p2;
use seized_core::harness_prefs as prefs;
use seized_core::harness_table::{self as ht, Table, TextStyle};
use seized_core::harness_window2d as w2;
use seized_core::object::{Document, ObjectId};
use seized_core::value::Value;
use seized_geom::{Dim, DimKind, Point, Shape, Transform, pt};

use crate::curves::Curve;
use crate::handles3d::Handles;
use crate::harness_keys_ui::LibraryClip;
use crate::harness_library_ui::Ask;
use crate::harness_tree_ui::{Row, Tree};
use crate::harness_window2d_view_ui::{Drag, Fit};
use crate::i18n::I18n;
use crate::state::AppState;
use crate::tools::{Outcome, Tool};
use crate::widgets::text_field;

/// What the navigation tree lists and what is selected (HLIB-057): the drawing's objects,
/// and what every window has of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Node {
    Environment,
    Background,
    Grid,
    ConnectingPoint,
    /// An element, a group or a point.
    Object(ObjectId),
}

/// The commands the page editor has no counterpart for: they take points and draw when they
/// have enough (HLIB-060 to HLIB-063).
#[derive(Debug, Clone, PartialEq)]
pub enum Pick {
    /// A dimensionless point.
    Point,
    /// The first corner, the width's end, the height.
    Rectangle,
    /// As a rectangle, with rows and columns.
    Grid,
    /// Centre, end of the major axis, minor half-axis.
    Ellipse,
    /// Any number of control points; Finish ends it.
    Spline,
    Text,
    /// Its base, then where its note stands.
    Annotation,
    /// The two measured points, then where the dimension line runs.
    Dimension,
    /// The table's top-left, then its bottom-right corner.
    Table(Box<Table>),
    /// A point cable drawings and nailboards measure to (HPRT-043).
    DimensionPoint,
    /// The lower-left corner of an imported drawing.
    Drawing(PathBuf),
}

impl Pick {
    /// How many points it takes; none: until Finish.
    fn needed(&self) -> Option<usize> {
        match self {
            Pick::Point | Pick::Text | Pick::DimensionPoint | Pick::Drawing(_) => Some(1),
            Pick::Annotation | Pick::Table(_) => Some(2),
            Pick::Rectangle | Pick::Grid | Pick::Ellipse | Pick::Dimension => Some(3),
            Pick::Spline => None,
        }
    }

    /// What the next point is, with `n` taken.
    fn prompt(&self, n: usize) -> &'static str {
        match (self, n) {
            (Pick::Point | Pick::DimensionPoint, _) => "Pick where the point goes",
            (Pick::Text, _) => "Pick where the text goes",
            (Pick::Drawing(_), _) => "Pick where the drawing's lower left corner goes",
            (Pick::Rectangle | Pick::Grid, 0) => "Pick the first corner",
            (Pick::Rectangle | Pick::Grid, 1) => "Pick the end of the width",
            (Pick::Rectangle | Pick::Grid, _) => "Pick the height",
            (Pick::Ellipse, 0) => "Pick the centre",
            (Pick::Ellipse, 1) => "Pick the end of the major axis",
            (Pick::Ellipse, _) => "Pick the minor half-axis",
            (Pick::Spline, _) => "Pick control points; the right mouse button finishes",
            (Pick::Annotation, 0) => "Pick what the annotation points at",
            (Pick::Annotation, _) => "Pick where the note stands",
            (Pick::Dimension, 0) => "Pick the first point to measure",
            (Pick::Dimension, 1) => "Pick the second point to measure",
            (Pick::Dimension, _) => "Pick where the dimension stands",
            (Pick::Table(_), 0) => "Pick the table's upper left corner",
            (Pick::Table(_), _) => "Pick the table's lower right corner",
        }
    }

    /// The dimension between the first two of `p`, standing at the third.
    fn dimension(p: &[Point]) -> Option<Dim> {
        let &[a, b, at] = p else { return None };
        let d = b - a;
        let l = d.length();
        (l > seized_geom::EPS).then(|| Dim {
            kind: DimKind::Aligned,
            chain: Default::default(),
            points: vec![a, b],
            angle: d.y.atan2(d.x).to_degrees(),
            offset: (at - a).dot(pt(-d.y / l, d.x / l)),
            radius: 0.0,
            value_at: None,
        })
    }

    /// What `points` make; none while they are too few or make nothing.
    pub fn shapes(&self, p: &[Point], rows: usize, columns: usize) -> Vec<Shape> {
        let line = |a: Point, b: Point| vec![Shape::Line { a, b }];
        match (self, p) {
            (Pick::Point | Pick::DimensionPoint, [at]) => vec![Shape::Point { at: *at }],
            (Pick::Rectangle, [a, b, c]) => w2::rectangle(*a, *b, *c).into_iter().collect(),
            (Pick::Grid, [a, b, c]) => {
                w2::grid_shapes(*a, *b, *c, rows, columns).unwrap_or_default()
            }
            (Pick::Ellipse, [a, b, c]) => w2::ellipse(*a, *b, *c).into_iter().collect(),
            (Pick::Spline, p) if p.len() > 2 => w2::spline(p),
            (Pick::Dimension, p) if p.len() == 3 => Pick::dimension(p)
                .map(Shape::Dimension)
                .into_iter()
                .collect(),
            (Pick::Table(_), [a, b]) => vec![Shape::rect(*a, *b)],
            (_, [a, b]) => line(*a, *b),
            _ => Vec::new(),
        }
    }
}

/// The running command.
#[derive(Debug, Clone, PartialEq, Default)]
pub enum Command {
    /// Pointing and selecting (HLIB-058).
    #[default]
    Pointer,
    /// One of the page editor's commands (HLIB-060).
    Editor(Tool),
    Pick(Pick, Vec<Point>),
    /// Measure distance (HLIB-045): between two points, or a chain with its total until it is
    /// ended.
    Measure {
        chain: bool,
        points: Vec<Point>,
        ended: bool,
    },
}

impl Command {
    /// The point a typed length and angle start from.
    fn reference(&self) -> Option<Point> {
        match self {
            Command::Pointer => None,
            Command::Editor(t) => t.reference(),
            Command::Pick(_, p) => p.last().copied(),
            Command::Measure { points, ended, .. } => points.last().copied().filter(|_| !ended),
        }
    }

    fn prompt(&self) -> &'static str {
        match self {
            Command::Pointer => "Select and drag objects",
            Command::Editor(t) => t.prompt(),
            Command::Pick(k, p) => k.prompt(p.len()),
            Command::Measure { chain: false, .. } => "Pick two points to measure between",
            Command::Measure { .. } => {
                "Pick points to measure; the right mouse button ends the chain"
            }
        }
    }

    /// Whether Finish ends it with the points it has.
    fn finishes(&self) -> bool {
        matches!(
            self,
            Command::Editor(Tool::Polyline { .. })
                | Command::Pick(Pick::Spline, _)
                | Command::Measure { chain: true, .. }
        )
    }
}

/// An open part's 2D windows.
pub struct Window2d {
    pub part: ObjectId,
    pub window: ObjectId,
    pub view: crate::canvas::CanvasView,
    /// The view to change to once the drawing's size on screen is known.
    pub fit: Option<Fit>,
    pub command: Command,
    /// What Space starts again.
    last: Command,
    pub selection: Vec<Node>,
    /// The elements and points hidden while this window is open (HLIB-004).
    pub hidden: std::collections::BTreeSet<ObjectId>,
    pub tree: Tree<Node>,
    /// The search over the window's objects (HLIB-057).
    find: String,
    /// Under the mouse in the tree.
    pub tree_hover: Option<Node>,
    pub handles: Option<Handles>,
    pub drag: Option<Drag>,
    /// Where the mouse is, or was last, over the drawing, and whether it is.
    pub cursor: Point,
    pub hovered: bool,
    pub rows: usize,
    pub columns: usize,
    /// The typed coordinates, or length and angle, of the command bar.
    typed: [String; 2],
    polar: bool,
    /// The typed move, angle and factor of the pointer.
    by: [String; 2],
    angle: String,
    factor: String,
    /// What new texts and annotations say and look like (HLIB-061).
    pub text: String,
    pub font: TextStyle,
    /// Table settings (HLIB-062), while open.
    pub table: Option<crate::harness_window2d_table_ui::TableDialog>,
    /// The formula editor open on a text (HDOC-017) or a wire symbol element's property
    /// (HPRT-039).
    pub formula: Option<FormulaEdit>,
    /// Symbol derivation (HPRT-045), while open.
    pub derivation: Option<Box<crate::harness_derivation_ui::DerivationDialog>>,
    pub message: Option<String>,
}

/// A formula being edited: for an element's text (no property) or one of its driven
/// properties, ending in the type that needs.
pub struct FormulaEdit {
    pub target: ObjectId,
    pub property: Option<&'static str>,
    pub want: seized_core::formula::Type,
    pub formula: seized_core::formula::Formula,
}

impl Window2d {
    fn new(part: ObjectId, window: ObjectId) -> Window2d {
        let zero = || ["0".to_string(), "0".to_string()];
        Window2d {
            part,
            window,
            view: Default::default(),
            fit: Some(Fit::Background),
            command: Command::Pointer,
            last: Command::Pointer,
            hidden: Default::default(),
            selection: Vec::new(),
            tree: Tree::default(),
            find: String::new(),
            tree_hover: None,
            handles: None,
            drag: None,
            cursor: Point::ORIGIN,
            hovered: false,
            rows: 2,
            columns: 2,
            typed: zero(),
            polar: false,
            by: zero(),
            angle: "90".into(),
            factor: "2".into(),
            text: String::new(),
            font: TextStyle::default(),
            table: None,
            formula: None,
            derivation: None,
            message: None,
        }
    }

    /// The selected objects.
    pub fn objects(&self) -> Vec<ObjectId> {
        self.selection
            .iter()
            .filter_map(|n| match n {
                Node::Object(id) => Some(*id),
                _ => None,
            })
            .collect()
    }

    fn show(&mut self, window: ObjectId) {
        self.window = window;
        self.selection.clear();
        self.hidden.clear();
        self.command = Command::Pointer;
        self.drag = None;
        self.fit = Some(Fit::Background);
    }

    /// Starts `command`, which ends the running one; its measurement goes (HLIB-045).
    pub fn start(&mut self, command: Command) {
        if command != Command::Pointer {
            self.last = command.clone();
        }
        self.command = command;
        self.drag = None;
    }
}

impl AppState {
    /// The elements and points the selection stands for, or with `all` everything in the
    /// window.
    pub(crate) fn window2d_drawn(&self, all: bool) -> Result<Vec<ObjectId>, String> {
        let (window, selection) = self.window2d()?;
        let doc = self.library_doc()?;
        if !all {
            return Ok(w2::resolve(doc, &selection));
        }
        let points = p2::in_window(doc, window);
        let elements = graphics::elements(doc, window);
        Ok(elements.into_iter().chain(points).map(|o| o.id).collect())
    }

    /// Copy (HLIB-004): the selection onto the library windows' own clipboard.
    pub(crate) fn copy_window2d(&mut self) -> Result<(), String> {
        let (_, selection) = self.window2d()?;
        let clip = w2::copy(self.library_doc()?, &selection)?;
        self.put_library_clip(LibraryClip::Drawing(clip))
    }

    /// Paste: what was copied from a 2D window, its lower left corner where the mouse is.
    pub(crate) fn paste_window2d(&mut self) -> Result<(), String> {
        let Some(LibraryClip::Drawing(clip)) = &self.library_clip else {
            return Err("Copy elements of a 2D window first".into());
        };
        let w = self.harness_w2d.as_ref().ok_or(NOT_OPEN)?;
        let bounds = clip
            .iter()
            .filter_map(graphics::shape_of)
            .map(Shape::bounds)
            .reduce(seized_geom::Rect::union);
        let by = bounds.map_or(Point::ORIGIN, |b| w.cursor - b.min);
        let (made, changes) = w2::paste(clip, w.window, by);
        self.library_commit("Paste", changes)?;
        self.select_window2d(made);
        Ok(())
    }

    /// Opens part `part`'s 2D windows (HLIB-057), adding the first when it has none, in the
    /// place of its 3D window.
    pub fn open_part_window2d(&mut self, part: ObjectId) -> Result<(), String> {
        let doc = self.library_doc()?;
        doc.get(part).ok_or("No such part")?;
        let window = match w2::windows(doc, part).first() {
            Some(w) => w.id,
            None => self.add_window2d(part)?,
        };
        self.close_window3d();
        // The page editor is out of sight: Del and paste must not reach its selection.
        self.canvas.has_keys = false;
        if let Some(l) = &mut self.harness_window {
            l.behind = true;
        }
        self.harness_w2d = Some(Window2d {
            font: prefs::text2d(&self.settings),
            ..Window2d::new(part, window)
        });
        Ok(())
    }

    /// Adds a 2D window to part `part` (Ctrl+F2) and shows it.
    pub fn add_window2d(&mut self, part: ObjectId) -> Result<ObjectId, String> {
        let (id, mut c) = w2::add_window(self.library_doc()?, part);
        // HLIB-068: the new window's paper and grid.
        if let Change::Insert(o) = &mut c {
            for (key, setting) in [
                (w2::WIDTH_KEY, prefs::PAPER_WIDTH_SETTING),
                (w2::HEIGHT_KEY, prefs::PAPER_HEIGHT_SETTING),
                (w2::GRID_X_KEY, prefs::GRID_WIDTH_SETTING),
                (w2::GRID_Y_KEY, prefs::GRID_HEIGHT_SETTING),
            ] {
                let v = self.settings.dec(setting);
                if v > 0.0 {
                    o.props.insert_raw(key, 0, Value::Dec(v));
                }
            }
        }
        self.library_commit("Add 2D window", vec![c])?;
        if let Some(w) = &mut self.harness_w2d {
            w.show(id);
        }
        Ok(id)
    }

    /// Removes the shown 2D window (Ctrl+Shift+F2); another one of the part is shown.
    pub fn remove_window2d(&mut self) -> Result<(), String> {
        let w = self.harness_w2d.as_ref().ok_or(NOT_OPEN)?;
        let (part, window) = (w.part, w.window);
        let cs = w2::remove_window(self.library_doc()?, window)?;
        self.library_commit("Remove 2D window", cs)?;
        match w2::windows(self.library_doc()?, part).first().map(|o| o.id) {
            Some(n) => self.harness_w2d.as_mut().expect("open").show(n),
            None => self.harness_w2d = None,
        }
        Ok(())
    }

    /// The shown window and the selected objects.
    pub(crate) fn window2d(&self) -> Result<(ObjectId, Vec<ObjectId>), String> {
        let w = self.harness_w2d.as_ref().ok_or(NOT_OPEN)?;
        Ok((w.window, w.objects()))
    }

    pub(crate) fn select_window2d(&mut self, ids: impl IntoIterator<Item = ObjectId>) {
        if let Some(w) = &mut self.harness_w2d {
            w.selection = ids.into_iter().map(Node::Object).collect();
        }
    }

    /// Adds `shapes` to the shown window as elements (HLIB-060), a drawing of several as a
    /// group, and selects what it made.
    pub fn draw_window2d(&mut self, shapes: Vec<Shape>) -> Result<Vec<ObjectId>, String> {
        let (window, _) = self.window2d()?;
        let (ids, mut cs): (Vec<ObjectId>, Vec<Change>) = shapes
            .into_iter()
            .map(|s| graphics::new_element(window, s))
            .unzip();
        let mut made = ids.clone();
        if ids.len() > 1 {
            let (g, grouped) = groups::group(window, &ids, None);
            cs.extend(grouped);
            made = vec![g];
        }
        self.library_commit("Draw", cs)?;
        self.select_window2d(made);
        Ok(ids)
    }

    /// Transforms the selection (HLIB-058), the connecting point with it.
    pub fn transform_window2d(&mut self, t: &Transform) -> Result<(), String> {
        let (window, sel) = self.window2d()?;
        let doc = self.library_doc()?;
        let mut cs = w2::transform(doc, &sel, t);
        let nodes = &self.harness_w2d.as_ref().ok_or(NOT_OPEN)?.selection;
        if let (true, Some(o)) = (nodes.contains(&Node::ConnectingPoint), doc.get(window)) {
            let (p, a) = w2::connecting_point(o);
            let to = t.apply(p);
            let x = t.apply_vector(pt(a.to_radians().cos(), a.to_radians().sin()));
            for (k, v) in [
                (w2::CP_X_KEY, to.x),
                (w2::CP_Y_KEY, to.y),
                (w2::CP_ROTATION_KEY, x.y.atan2(x.x).to_degrees()),
            ] {
                cs.push(Change::set(window, k, Value::Dec(v)));
            }
        }
        if cs.is_empty() {
            return Err("Select objects first".into());
        }
        self.library_commit("Edit", cs)
    }

    /// Flip horizontal or vertical (HLIB-058).
    pub fn flip_window2d(&mut self, horizontal: bool) -> Result<(), String> {
        let (_, sel) = self.window2d()?;
        let cs = w2::flip(self.library_doc()?, &sel, horizontal)?;
        self.library_commit("Flip", cs)
    }

    /// Group (at least two objects) and Ungroup (HLIB-058).
    pub fn group_window2d(&mut self) -> Result<ObjectId, String> {
        let (window, sel) = self.window2d()?;
        let doc = self.library_doc()?;
        // Points belong to the window, not to a drawing in it.
        let sel: Vec<ObjectId> = sel
            .into_iter()
            .filter(|id| doc.get(*id).is_some_and(|o| o.class != p2::CLASS))
            .collect();
        if sel.len() < 2 {
            return Err("Select at least two objects to group".into());
        }
        let (g, cs) = groups::group(window, &sel, None);
        self.library_commit("Group", cs)?;
        self.select_window2d([g]);
        Ok(g)
    }

    pub fn ungroup_window2d(&mut self) -> Result<(), String> {
        let (_, sel) = self.window2d()?;
        let doc = self.library_doc()?;
        let inner = direct(doc, &sel);
        let cs = w2::ungroup(doc, &sel)?;
        self.library_commit("Ungroup", cs)?;
        self.select_window2d(inner);
        Ok(())
    }

    /// Merge group (HPRT-047).
    pub fn merge_window2d(&mut self) -> Result<ObjectId, String> {
        let (window, sel) = self.window2d()?;
        let (g, cs) = w2::merge(self.library_doc()?, window, &sel)?;
        self.library_commit("Merge group", cs)?;
        self.select_window2d([g]);
        Ok(g)
    }

    /// Explode symbol (HPRT-046, HPRT-047): the selected merged groups become editable.
    pub fn explode_window2d(&mut self) -> Result<(), String> {
        let (_, sel) = self.window2d()?;
        let doc = self.library_doc()?;
        let cs = sel
            .iter()
            .map(|id| w2::explode(doc, *id))
            .collect::<Result<Vec<_>, _>>()?;
        self.library_commit("Explode symbol", cs)
    }

    /// The stacking order (HLIB-058).
    pub fn restack_window2d(&mut self, how: Restack) -> Result<(), String> {
        let (window, sel) = self.window2d()?;
        let doc = self.library_doc()?;
        let cs = graphics::restack(doc, window, &w2::resolve(doc, &sel), how);
        self.library_commit("Arrange", cs)
    }

    /// Deletes the selection with the groups it empties, or the measurement (HLIB-045). The
    /// connecting point and the points of the 3D window stay (HPRT-028, HPRT-042).
    pub fn delete_window2d(&mut self) -> Result<(), String> {
        let (window, sel) = self.window2d()?;
        if let Some(w) = &mut self.harness_w2d
            && matches!(w.command, Command::Measure { .. })
        {
            w.command = Command::Pointer;
            return Ok(());
        }
        let doc = self.library_doc()?;
        let gone: std::collections::HashSet<ObjectId> =
            w2::resolve(doc, &sel).into_iter().collect();
        let mut cs = Vec::new();
        for id in &gone {
            cs.push(match doc.get(*id) {
                Some(o) if o.class == p2::CLASS => p2::remove(doc, *id)?,
                _ => Change::Remove(*id),
            });
        }
        cs.extend(
            groups::emptied(doc, window, &gone)
                .into_iter()
                .map(Change::Remove),
        );
        self.library_commit("Delete", cs)?;
        self.select_window2d([]);
        Ok(())
    }

    /// The running command's next point, as it is (HLIB-060): with its last one the command
    /// draws and ends, and Space starts it again.
    pub fn window2d_point(&mut self, p: Point) -> Result<(), String> {
        let w = self.harness_w2d.as_mut().ok_or(NOT_OPEN)?;
        match &mut w.command {
            Command::Pointer => Ok(()),
            Command::Editor(t) => match t.pick(p) {
                Outcome::Draw(shapes) => {
                    w.command = Command::Pointer;
                    self.draw_window2d(shapes).map(drop)
                }
                Outcome::Transform(t) => {
                    w.command = Command::Pointer;
                    self.transform_window2d(&t)
                }
                _ => Ok(()),
            },
            Command::Measure {
                chain,
                points,
                ended,
            } => {
                if *ended || (!*chain && points.len() == 2) {
                    points.clear();
                    *ended = false;
                }
                points.push(p);
                Ok(())
            }
            Command::Pick(pick, points) => {
                points.push(p);
                if pick.needed() != Some(points.len()) {
                    return Ok(());
                }
                let (pick, points) = (pick.clone(), std::mem::take(points));
                w.command = Command::Pointer;
                self.finish_window2d_pick(pick, points)
            }
        }
    }

    /// Finish, the right mouse button and Space: ends a polyline, a polygon, a spline or a
    /// chain of measurements with the points it has.
    pub fn finish_window2d(&mut self) -> Result<(), String> {
        let w = self.harness_w2d.as_mut().ok_or(NOT_OPEN)?;
        match &mut w.command {
            Command::Editor(t @ Tool::Polyline { .. }) => {
                let shapes = t.complete();
                if shapes.is_empty() {
                    return Err("It needs more points".into());
                }
                w.command = Command::Pointer;
                self.draw_window2d(shapes).map(drop)
            }
            Command::Pick(Pick::Spline, points) => {
                let points = std::mem::take(points);
                w.command = Command::Pointer;
                self.finish_window2d_pick(Pick::Spline, points)
            }
            Command::Measure {
                chain: true, ended, ..
            } => {
                *ended = true;
                Ok(())
            }
            _ => Ok(()),
        }
    }

    /// Space (HLIB-060): finishes the running command, or starts the last one again.
    pub fn repeat_window2d(&mut self) -> Result<(), String> {
        let w = self.harness_w2d.as_mut().ok_or(NOT_OPEN)?;
        if w.command == Command::Pointer {
            let last = w.last.clone();
            w.start(last);
            return Ok(());
        }
        self.finish_window2d()
    }

    fn finish_window2d_pick(&mut self, pick: Pick, mut p: Vec<Point>) -> Result<(), String> {
        let w = self.harness_w2d.as_ref().ok_or(NOT_OPEN)?;
        let (window, rows, columns) = (w.window, w.rows, w.columns);
        let text = w.text.clone();
        match pick {
            Pick::Text => self.add_window2d_text(p[0], &text).map(drop),
            Pick::Annotation => self.add_window2d_annotation(p[0], p[1], &text).map(drop),
            Pick::Dimension => {
                let doc = self.library_doc()?;
                // HLIB-061: the ends taken from key points stay on them.
                let held = w2::anchored(doc, window, &mut p[..2], EXACT);
                let dim = Pick::dimension(&p).ok_or("The dimension needs two points")?;
                let (id, c) = seized_core::dimension::new_dimension(window, dim, &self.settings);
                // HLIB-068: the window's font, not the project's.
                let f = prefs::text2d(&self.settings);
                let mut cs = vec![
                    c,
                    Change::set(id, seized_core::text::FONT_KEY, Value::Int(f.font)),
                    Change::set(id, seized_core::text::SIZE_KEY, Value::Coord(f.size)),
                ];
                cs.extend(held.map(|v| Change::set(id, w2::ANCHORS_KEY, v)));
                self.library_commit("Dimension", cs)?;
                self.select_window2d([id]);
                Ok(())
            }
            Pick::Table(t) => {
                let (g, cs) = ht::add(window, &t, p[0], p[1]);
                self.library_commit("Table", cs)?;
                self.select_window2d([g]);
                Ok(())
            }
            Pick::DimensionPoint => {
                let (id, c) = p2::add_dimension_point(self.library_doc()?, window, p[0], "")?;
                self.library_commit("Dimension point", vec![c])?;
                self.select_window2d([id]);
                Ok(())
            }
            Pick::Drawing(file) => self.import_window2d(&file, Some(p[0])).map(drop),
            Pick::Point | Pick::Rectangle | Pick::Grid | Pick::Ellipse | Pick::Spline => {
                let shapes = pick.shapes(&p, rows, columns);
                if shapes.is_empty() {
                    return Err("These points make no shape".into());
                }
                self.draw_window2d(shapes).map(drop)
            }
        }
    }

    fn window2d_text(&self, window: ObjectId, at: Point, text: &str) -> (ObjectId, Change) {
        use seized_core::text as tx;
        let f = self
            .harness_w2d
            .as_ref()
            .map(|w| w.font)
            .unwrap_or_default();
        let text = if text.trim().is_empty() {
            self.i18n.tr("Text").to_string()
        } else {
            text.to_string()
        };
        tx::new_text(
            window,
            at,
            [
                (tx::CONTENT_KEY, Value::Text(text)),
                (tx::SIZE_KEY, Value::Coord(f.size)),
                (tx::FONT_KEY, Value::Int(f.font)),
                (tx::BOLD_KEY, Value::Bool(f.bold)),
                (tx::ITALIC_KEY, Value::Bool(f.italic)),
            ],
        )
    }

    /// A text at `p` (HLIB-061).
    pub fn add_window2d_text(&mut self, p: Point, text: &str) -> Result<ObjectId, String> {
        let (window, _) = self.window2d()?;
        let (id, c) = self.window2d_text(window, p, text);
        self.library_commit("Text", vec![c])?;
        self.select_window2d([id]);
        Ok(id)
    }

    /// An annotation (HLIB-061): the note's text at `note`, a leader from `base` to it, both
    /// grouped so they move together. A base on a key point follows it.
    pub fn add_window2d_annotation(
        &mut self,
        base: Point,
        note: Point,
        text: &str,
    ) -> Result<ObjectId, String> {
        let (window, _) = self.window2d()?;
        let held = w2::anchored(self.library_doc()?, window, &mut [base], EXACT);
        let (t, ct) = self.window2d_text(window, note, text);
        let (l, cl) = graphics::new_element(window, Shape::Line { a: base, b: note });
        let (g, cg) = groups::group(window, &[t, l], None);
        let mut cs = vec![ct, cl];
        cs.extend(held.map(|v| Change::set(l, w2::ANCHORS_KEY, v)));
        cs.extend(cg);
        self.library_commit("Annotation", cs)?;
        self.select_window2d([g]);
        Ok(g)
    }

    /// Exports the shown 2D window to DXF, or DWG through the converter (HLIB-063, ADR-0017).
    pub fn export_window2d(&mut self, file: &std::path::Path) -> Result<(), String> {
        use seized_io::dxf;
        let (window, _) = self.window2d()?;
        let doc = self.library_doc()?;
        let display = self.library_format();
        let languages = self.display_languages();
        let content = seized_io::scene::content_of(
            doc,
            window,
            &seized_io::scene::SceneOptions {
                settings: &self.settings,
                languages: &languages,
                project: None,
                display: &display,
                show_invisible: false,
                hidden_color: None,
                empty_text: None,
                edit_background: false,
            },
        )
        .ok_or("No such 2D window")?;
        let layers: Vec<dxf::LayerInfo> = seized_core::layers::Layers::of(doc)
            .iter()
            .map(|l| dxf::LayerInfo {
                id: l.id,
                name: l.name.clone(),
                color: l.color,
                visible: l.visible,
                print: l.print,
            })
            .collect();
        let page = dxf::ExportPage {
            content: &content,
            // HLIB-059: the background is not part of the drawing.
            frame: None,
            layers: &layers,
            fonts: Default::default(),
            blocks: Default::default(),
            symbols: Default::default(),
            invisible_attributes: false,
            frame_block: false,
            exact_text_colors: !self
                .settings
                .bool(seized_core::harness_exchange_prefs::INDEXED_COLORS_SETTING),
        };
        let maps = dxf::Maps::default();
        // HLIB-063: the 2010 format.
        let version = dxf::VERSIONS
            .iter()
            .find(|v| v.0 == "R2010")
            .map(|v| v.1)
            .expect("R2010 is offered");
        let bytes = dxf::export(&page, version, &maps, &mut |_| None)?;
        let dwg = file
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("dwg"));
        let bytes = if dwg {
            let converter = self.settings.text(crate::dxf_ui::CONVERTER_SETTING);
            if converter.trim().is_empty() {
                return Err("DWG needs a converter: set it in the settings (Interfaces)".into());
            }
            let name = file.with_extension("dxf");
            let name = name
                .file_name()
                .map(|n| n.to_string_lossy())
                .unwrap_or_default();
            crate::dxf_ui::oda_convert(&converter, &name, &bytes, "DWG", "ACAD2010")?
        } else {
            bytes
        };
        std::fs::write(file, bytes).map_err(|e| format!("{}: {e}", file.display()))
    }

    /// Imports a DXF or DWG drawing into the shown 2D window (HLIB-063), its lower left corner
    /// at `at`, or at its own place; the imported elements keep only the common properties.
    /// Returns how many came in.
    pub fn import_window2d(&mut self, file: &Path, at: Option<Point>) -> Result<usize, String> {
        let (window, _) = self.window2d()?;
        let converter = self.settings.text(crate::dxf_ui::CONVERTER_SETTING);
        let drawing = crate::dxf_import_ui::read_drawing(file, &converter, &self.i18n)?;
        let mut objs = crate::dxf_import_ui::objects(
            window,
            &drawing.elements,
            &Default::default(),
            &seized_io::dxf::Maps::default(),
        );
        let area = objs
            .iter()
            .filter_map(|o| graphics::shape_of(o).map(Shape::bounds))
            .reduce(seized_geom::Rect::union);
        if let (Some(at), Some(area)) = (at, area) {
            let t = Transform::translate(at - area.min);
            for o in &mut objs {
                if let Some(s) = graphics::shape_of(o).map(|s| s.transform(&t)) {
                    o.props
                        .insert_raw(graphics::GEOMETRY_KEY, 0, Value::Shape(s));
                }
            }
        }
        let n = objs.len();
        // HPRT-046: one symbol named after the file, merged until exploded.
        let ids: Vec<ObjectId> = objs
            .iter()
            .filter(|o| groups::group_of(o).is_none())
            .map(|o| o.id)
            .collect();
        let mut cs: Vec<Change> = objs.into_iter().map(Change::Insert).collect();
        let mut made = None;
        if !ids.is_empty() {
            let (g, merged) = w2::imported_symbol(window, &ids, file);
            cs.extend(merged);
            made = Some(g);
        }
        self.library_commit("Import drawing", cs)?;
        self.select_window2d(made);
        Ok(n)
    }

    /// Edit > Import > Drawing: asks for the file; the next click places it (HLIB-063).
    fn import_window2d_dialog(&mut self) -> Result<(), String> {
        let Some(f) = self
            .picker
            .open_file(&self.projects_dir, crate::picker::FileKind::Cad)
        else {
            return Ok(());
        };
        let w = self.harness_w2d.as_mut().ok_or(NOT_OPEN)?;
        w.start(Command::Pick(Pick::Drawing(f), Vec::new()));
        Ok(())
    }

    /// Edit > Export > Drawing: asks where the DXF or DWG file goes (HLIB-063).
    fn export_window2d_dialog(&mut self) -> Result<(), String> {
        let w = self.harness_w2d.as_ref().ok_or(NOT_OPEN)?;
        let number = self
            .library_doc()?
            .get(w.part)
            .map(|o| seized_core::parts::Part(o).number().to_string())
            .unwrap_or_default();
        let Some(f) = self.model_target(
            &seized_core::harness_exchange_prefs::file_name_2d(&self.settings, &number),
            crate::picker::FileKind::Cad,
            "dxf",
        ) else {
            return Ok(());
        };
        self.export_window2d(&f)
    }

    /// Sets a property of the window or of an element.
    pub(crate) fn set_window2d(
        &mut self,
        id: ObjectId,
        key: &'static str,
        v: Value,
    ) -> Result<(), String> {
        // HPRT-047: nothing in a merged group is edited.
        w2::check_editable(self.library_doc()?, &[id])?;
        self.library_commit("Property", vec![Change::set(id, key, v)])
    }
}

const NOT_OPEN: &str = "Open the 2D windows";

/// A point is on a key point within this, mm: the grid mode put it there.
const EXACT: f64 = 1e-6;

/// What the groups of `ids` hold directly.
fn direct(doc: &Document, ids: &[ObjectId]) -> Vec<ObjectId> {
    doc.iter()
        .filter(|o| groups::group_of(o).is_some_and(|g| ids.contains(&g)))
        .map(|o| o.id)
        .collect()
}

/// The rows of the navigation tree of window `window` (HLIB-057): what every window has,
/// then its drawing from the front to the back, groups holding their members, then its
/// points.
pub fn tree_rows(doc: &Document, window: ObjectId, i: &I18n) -> Vec<Row<Node>> {
    let row = |id: Node, depth: usize, label: String, parent: bool| Row {
        id,
        depth,
        label,
        parent,
    };
    let mut out = vec![row(Node::Environment, 0, i.tr("Environment").into(), true)];
    for (n, label) in [
        (Node::Background, "Background"),
        (Node::Grid, "Grid"),
        (Node::ConnectingPoint, "Connecting point"),
    ] {
        out.push(row(n, 1, i.tr(label).into(), false));
    }
    let elements = graphics::elements(doc, window);
    // A group stands where its front element does.
    let mut held: std::collections::HashMap<Option<ObjectId>, Vec<ObjectId>> = Default::default();
    for o in elements.iter().rev() {
        let mut at = *o;
        loop {
            let g = groups::group_of(at).filter(|g| doc.get(*g).is_some());
            let list = held.entry(g).or_default();
            if list.contains(&at.id) {
                break;
            }
            list.push(at.id);
            match g.and_then(|g| doc.get(g)) {
                Some(g) => at = g,
                None => break,
            }
        }
    }
    let mut stack: Vec<(usize, ObjectId)> = held
        .get(&None)
        .into_iter()
        .flatten()
        .rev()
        .map(|id| (0, *id))
        .collect();
    while let Some((depth, id)) = stack.pop() {
        let Some(o) = doc.get(id) else { continue };
        let inner = held.get(&Some(id)).map(Vec::as_slice).unwrap_or_default();
        out.push(row(
            Node::Object(id),
            depth,
            label(doc, o, i),
            !inner.is_empty(),
        ));
        stack.extend(inner.iter().rev().map(|c| (depth + 1, *c)));
    }
    for o in p2::in_window(doc, window) {
        let name = o.text(p2::NAME_KEY);
        let kind = match o.text(p2::KIND_KEY) {
            p2::END => "End point",
            p2::CLIP => "Clip point",
            p2::PIN => "Pin",
            _ => "Dimension point",
        };
        let name = format!("{} {name}", i.tr(kind));
        out.push(row(Node::Object(o.id), 0, name.trim().into(), false));
    }
    out
}

/// What object `o` is called in the tree: its name, else what it is, a text with what it
/// says.
pub fn label(doc: &Document, o: &seized_core::object::Object, i: &I18n) -> String {
    let name = o.text(w2::ELEMENT_NAME_KEY);
    if !name.is_empty() {
        return name.to_string();
    }
    if ht::of(doc, o.id).is_some() {
        return i.tr("Table").into();
    }
    if groups::is_group(o) {
        return i.tr("Group").into();
    }
    let kind = i.tr(graphics::kind_name(o));
    match o.get(seized_core::text::CONTENT_KEY) {
        Some(Value::Text(t)) => format!("{kind} {}", t.lines().next().unwrap_or_default()),
        _ => kind.into(),
    }
}

/// The 2D windows over the work area (HLIB-057).
pub fn show(state: &mut AppState, ui: &mut egui::Ui) {
    let Some(mut w) = state.harness_w2d.take() else {
        return;
    };
    let known = state
        .library_doc()
        .is_ok_and(|d| d.get(w.part).is_some() && d.get(w.window).is_some());
    if !known {
        return;
    }
    if let Ok(doc) = state.library_doc() {
        w.selection.retain(|n| match n {
            Node::Object(id) => doc.get(*id).is_some(),
            _ => true,
        });
    }
    let i = state.i18n.clone();
    let mut asks: Vec<Ask> = Vec::new();
    let mut open = true;
    egui::Panel::top("w2d_bar").show(ui, |ui| bar(state, ui, &i, &mut w, &mut open, &mut asks));
    egui::Panel::left("w2d_tree")
        .default_size(190.0)
        .show(ui, |ui| navigation(state, ui, &i, &mut w));
    egui::Panel::right("w2d_tools")
        .default_size(330.0)
        .show(ui, |ui| {
            if let Some(m) = &w.message {
                ui.colored_label(ui.visuals().warn_fg_color, i.tr(m));
            }
            egui::ScrollArea::vertical()
                .auto_shrink(false)
                .show(ui, |ui| {
                    commands(ui, &i, &mut w, &mut asks);
                    ui.separator();
                    crate::harness_window2d_props_ui::panel(state, ui, &i, &mut w, &mut asks);
                    if ui.button(i.tr("Symbol derivation…")).clicked() {
                        w.derivation = Some(Default::default());
                    }
                });
        });
    egui::Panel::bottom("w2d_command").show(ui, |ui| command_bar(ui, &i, &mut w, &mut asks));
    let bg =
        seized_core::color::Background::from_key(&state.settings.text("user.graphics.background"));
    crate::harness_window2d_table_ui::window(ui.ctx(), &i, bg, &mut w, &mut asks);
    crate::harness_derivation_ui::window(state, ui.ctx(), &i, &mut w, &mut asks);
    let input = crate::harness_window2d_view_ui::draw(state, ui, &mut w);
    if !open {
        return;
    }
    state.harness_w2d = Some(w);
    if let Some(input) = input {
        asks.push(Box::new(move |s: &mut AppState| s.window2d_mouse(&input)));
    }
    // What went wrong stays to be read until something else is done.
    for a in asks {
        let r = a(state);
        if let Some(w) = &mut state.harness_w2d {
            w.message = r.err();
        }
    }
    state.window2d_keys(ui.ctx());
}

/// The window tabs, the views, and the ways to the part's other windows.
fn bar(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    w: &mut Window2d,
    open: &mut bool,
    asks: &mut Vec<Ask>,
) {
    let Ok(doc) = state.library_doc() else { return };
    let part = w.part;
    ui.horizontal_wrapped(|ui| {
        if let Some(o) = doc.get(part) {
            ui.strong(seized_core::parts::Part(o).number());
        }
        for o in w2::windows(doc, part) {
            if ui
                .selectable_label(o.id == w.window, o.text(w2::NAME_KEY))
                .clicked()
            {
                w.show(o.id);
            }
        }
        if ui
            .small_button("+")
            .on_hover_text(format!("{} (Ctrl+F2)", i.tr("Add 2D window")))
            .clicked()
        {
            asks.push(Box::new(move |s: &mut AppState| {
                s.add_window2d(part).map(drop)
            }));
        }
        if ui
            .small_button("−")
            .on_hover_text(format!("{} (Ctrl+Shift+F2)", i.tr("Remove 2D window")))
            .clicked()
        {
            asks.push(Box::new(|s: &mut AppState| s.remove_window2d()));
        }
        ui.separator();
        if ui.small_button(i.tr("Fit")).clicked() {
            w.fit = Some(Fit::Drawing);
        }
        if ui.small_button(i.tr("Fit to background")).clicked() {
            w.fit = Some(Fit::Background);
        }
        let to = egui::Button::new(i.tr("Zoom to")).small();
        if ui.add_enabled(!w.selection.is_empty(), to).clicked() {
            w.fit = Some(Fit::Selection);
        }
        let on = matches!(w.drag, Some(Drag::Zoom(_)));
        let area = egui::Button::selectable(on, i.tr("Zoom to area")).small();
        if ui.add(area).clicked() {
            w.drag = (!on).then_some(Drag::Zoom(None));
        }
        crate::harness_window3d_ui::highlighting(state, ui, i, asks);
        ui.separator();
        if ui.button(i.tr("Import drawing")).clicked() {
            asks.push(Box::new(|s: &mut AppState| s.import_window2d_dialog()));
        }
        if ui.button(i.tr("Export drawing")).clicked() {
            asks.push(Box::new(|s: &mut AppState| s.export_window2d_dialog()));
        }
        ui.separator();
        let library = |s: &mut AppState| {
            s.harness_window.get_or_insert_with(Default::default).behind = false;
            Ok(())
        };
        if ui.button(i.tr("Harness library")).clicked() {
            asks.push(Box::new(library));
        }
        if ui.button(i.tr("3D window")).clicked() {
            asks.push(Box::new(move |s: &mut AppState| s.open_part_window3d(part)));
        }
        if ui.button(i.tr("Close")).clicked() {
            *open = false;
        }
    });
}

/// The search and the tree (HLIB-057).
fn navigation(state: &AppState, ui: &mut egui::Ui, i: &I18n, w: &mut Window2d) {
    let Ok(doc) = state.library_doc() else { return };
    ui.add(text_field(&mut w.find, 170.0).hint_text(i.tr("Search")))
        .accessible_name(i.tr("Search"));
    let mut rows = tree_rows(doc, w.window, i);
    let find = w.find.trim().to_lowercase();
    if !find.is_empty() {
        rows.retain(|r| r.label.to_lowercase().contains(&find));
        for r in &mut rows {
            (r.depth, r.parent) = (0, false);
        }
    }
    let (hovered, opened) = w.tree.show(ui, &rows, &mut w.selection);
    w.tree_hover = hovered;
    if opened.is_some() {
        w.fit = Some(Fit::Selection);
    }
}

/// The commands (HLIB-058, HLIB-060 to HLIB-063).
fn commands(ui: &mut egui::Ui, i: &I18n, w: &mut Window2d, asks: &mut Vec<Ask>) {
    let curve = |c: Curve| Command::Editor(Tool::Curve(c));
    let pick = |p: Pick| Command::Pick(p, Vec::new());
    let polyline = |closed: bool| {
        Command::Editor(Tool::Polyline {
            points: Vec::new(),
            closed,
        })
    };
    let measure = |chain: bool| Command::Measure {
        chain,
        points: Vec::new(),
        ended: false,
    };
    let none = Vec::<Point>::new;
    let groups: [(&str, Vec<(&str, Command)>); 5] = [
        (
            "Lines",
            vec![
                ("Line", Command::Editor(Tool::Line { start: None })),
                ("Polyline", polyline(false)),
                ("Spline", pick(Pick::Spline)),
                ("Point", pick(Pick::Point)),
            ],
        ),
        (
            "Rectangular",
            vec![
                ("Rectangle", pick(Pick::Rectangle)),
                ("Polygon", polyline(true)),
                ("Grid", pick(Pick::Grid)),
            ],
        ),
        (
            "Circular",
            vec![
                ("Circle", curve(Curve::Circle { center: None })),
                (
                    "Circle through three points",
                    curve(Curve::Circle3 { points: none() }),
                ),
                (
                    "Arc about centre",
                    curve(Curve::ArcCenter {
                        center: None,
                        radius: None,
                        start: None,
                        sector: false,
                    }),
                ),
                (
                    "Arc through three points",
                    curve(Curve::Arc3 { points: none() }),
                ),
                ("Ellipse", pick(Pick::Ellipse)),
                (
                    "Ellipse through three points",
                    curve(Curve::Ellipse3 { points: none() }),
                ),
            ],
        ),
        (
            "Auxiliary",
            vec![
                ("Text", pick(Pick::Text)),
                ("Annotation", pick(Pick::Annotation)),
                ("Dimension", pick(Pick::Dimension)),
                ("Dimension point", pick(Pick::DimensionPoint)),
            ],
        ),
        (
            "Measure distance",
            vec![("Linear", measure(false)), ("Continued", measure(true))],
        ),
    ];
    let pointer = egui::Button::selectable(w.command == Command::Pointer, i.tr("Pointer"));
    if ui.add(pointer.small()).clicked() {
        w.start(Command::Pointer);
    }
    for (title, list) in groups {
        ui.horizontal_wrapped(|ui| {
            ui.weak(i.tr(title));
            for (name, c) in list {
                let on = w.command != Command::Pointer && w.last == c;
                if ui
                    .add(egui::Button::selectable(on, i.tr(name)).small())
                    .clicked()
                {
                    w.start(c);
                }
            }
            if title == "Auxiliary" && ui.small_button(i.tr("Table…")).clicked() {
                w.table = Some(crate::harness_window2d_table_ui::TableDialog::new(w.font));
            }
        });
    }
    let some = !w.objects().is_empty();
    ui.add_enabled_ui(some, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.weak(i.tr("Arrange"));
            let all: [(&str, Ask); 10] = [
                (
                    "Group",
                    Box::new(|s: &mut AppState| s.group_window2d().map(drop)),
                ),
                ("Ungroup", Box::new(|s: &mut AppState| s.ungroup_window2d())),
                (
                    "Merge group",
                    Box::new(|s: &mut AppState| s.merge_window2d().map(drop)),
                ),
                (
                    "Explode symbol",
                    Box::new(|s: &mut AppState| s.explode_window2d()),
                ),
                (
                    "Flip horizontally",
                    Box::new(|s: &mut AppState| s.flip_window2d(true)),
                ),
                (
                    "Flip vertically",
                    Box::new(|s: &mut AppState| s.flip_window2d(false)),
                ),
                (
                    "Bring to front",
                    Box::new(|s: &mut AppState| s.restack_window2d(Restack::Front)),
                ),
                (
                    "Bring forward",
                    Box::new(|s: &mut AppState| s.restack_window2d(Restack::Forward)),
                ),
                (
                    "Send backward",
                    Box::new(|s: &mut AppState| s.restack_window2d(Restack::Backward)),
                ),
                (
                    "Send to back",
                    Box::new(|s: &mut AppState| s.restack_window2d(Restack::Back)),
                ),
            ];
            for (label, ask) in all {
                if ui.small_button(i.tr(label)).clicked() {
                    asks.push(ask);
                }
            }
            let mirror = Command::Editor(Tool::Mirror { first: None });
            if ui.small_button(i.tr("Mirror")).clicked() {
                w.start(mirror);
            }
        });
    });
}

pub(crate) fn num(t: &str) -> Option<f64> {
    let v: f64 = t.trim().replace(',', ".").parse().ok()?;
    v.is_finite().then_some(v)
}

/// The command bar (HLIB-058, HLIB-060): what the running command waits for, its next point
/// as typed coordinates or as a length and an angle from the last one, and its options; with
/// the pointer, the handles and the typed move, turn and scale.
fn command_bar(ui: &mut egui::Ui, i: &I18n, w: &mut Window2d, asks: &mut Vec<Ask>) {
    ui.horizontal_wrapped(|ui| {
        ui.strong(i.tr(w.command.prompt()));
        if w.command == Command::Pointer {
            pointer_bar(ui, i, w, asks);
            return;
        }
        let options = match &w.command {
            Command::Pick(p, _) => Some(p.clone()),
            _ => None,
        };
        if let Some(Pick::Text | Pick::Annotation) = options {
            let l = ui.label(i.tr("Text")).id;
            ui.add(text_field(&mut w.text, 140.0)).labelled_by(l);
            crate::harness_window2d_table_ui::font_fields(ui, i, "w2d_text", &mut w.font);
        }
        if let Some(Pick::Grid) = options {
            for (label, v) in [("Rows", &mut w.rows), ("Columns", &mut w.columns)] {
                let l = ui.label(i.tr(label)).id;
                ui.add(egui::DragValue::new(v).range(1..=200))
                    .labelled_by(l);
            }
        }
        let from = w.command.reference();
        ui.add_enabled(
            from.is_some(),
            egui::Checkbox::new(&mut w.polar, i.tr("Length and angle")),
        );
        let polar = w.polar && from.is_some();
        let names = if polar {
            ["Length", "Angle"]
        } else {
            ["X", "Y"]
        };
        for (name, t) in names.into_iter().zip(&mut w.typed) {
            let l = ui.label(i.tr(name)).id;
            ui.add(text_field(t, 60.0)).labelled_by(l);
        }
        if ui.button(i.tr("OK")).clicked() {
            let [a, b] = [0, 1].map(|k| num(&w.typed[k]));
            match (a, b, from.filter(|_| polar)) {
                (Some(l), Some(a), Some(from)) => {
                    let p = from.polar(l, a);
                    asks.push(Box::new(move |s: &mut AppState| s.window2d_point(p)));
                }
                (Some(x), Some(y), None) => {
                    asks.push(Box::new(move |s: &mut AppState| s.window2d_point(pt(x, y))));
                }
                _ => w.message = Some("Type two numbers".into()),
            }
        }
        if w.command.finishes() && ui.button(i.tr("Finish")).clicked() {
            asks.push(Box::new(|s: &mut AppState| s.finish_window2d()));
        }
        if let Command::Measure { points, .. } = &w.command
            && points.len() > 1
        {
            let total: f64 = points.windows(2).map(|p| p[0].distance(p[1])).sum();
            ui.label(format!("{} {total:.2} mm", i.tr("Total")));
        }
        if ui.button(i.tr("Cancel")).clicked() {
            w.start(Command::Pointer);
        }
    });
}

/// Move, Rotate and Scale of the selection (HLIB-058): the handles to drag, and the same as
/// typed values and buttons.
fn pointer_bar(ui: &mut egui::Ui, i: &I18n, w: &mut Window2d, asks: &mut Vec<Ask>) {
    if w.selection.is_empty() {
        return;
    }
    for (h, label, tip) in [
        (Handles::Move, "Move", "Drag an arrow, or the object itself"),
        (
            Handles::Rotate,
            "Rotate",
            "Drag the ring; Ctrl turns in steps of 15°",
        ),
        (Handles::Scale, "Scale", "Drag the end of the line"),
    ] {
        let on = w.handles == Some(h);
        let b = egui::Button::selectable(on, i.tr(label)).small();
        if ui.add(b).on_hover_text(i.tr(tip)).clicked() {
            w.handles = (!on).then_some(h);
        }
    }
    let mut ask = |t: Box<dyn FnOnce(Point) -> Transform>| {
        asks.push(Box::new(move |s: &mut AppState| {
            let at = s.window2d_pivot().ok_or("Select objects first")?;
            s.transform_window2d(&t(at))
        }));
    };
    match w.handles {
        Some(Handles::Move) => {
            for (name, t) in ["X", "Y"].into_iter().zip(&mut w.by) {
                let l = ui.label(name).id;
                ui.add(text_field(t, 50.0)).labelled_by(l);
            }
            let [x, y] = [0, 1].map(|k| num(&w.by[k]));
            if ui.button(i.tr("OK")).clicked() {
                match (x, y) {
                    (Some(x), Some(y)) => ask(Box::new(move |_| Transform::translate(pt(x, y)))),
                    _ => w.message = Some("Type two numbers".into()),
                }
            }
        }
        Some(Handles::Rotate) => {
            let l = ui.label(i.tr("Angle")).id;
            ui.add(text_field(&mut w.angle, 50.0)).labelled_by(l);
            let a = num(&w.angle);
            for (label, way) in [("Counter-clockwise", 1.0), ("Clockwise", -1.0)] {
                if ui.button(i.tr(label)).clicked() {
                    match a {
                        Some(a) => ask(Box::new(move |c| Transform::rotate(way * a, c))),
                        None => w.message = Some("Type a number".into()),
                    }
                }
            }
        }
        Some(Handles::Scale) => {
            let l = ui.label(i.tr("Factor")).id;
            ui.add(text_field(&mut w.factor, 50.0)).labelled_by(l);
            let f = num(&w.factor).filter(|f| *f > 0.0);
            if ui.button(i.tr("OK")).clicked() {
                match f {
                    Some(f) => ask(Box::new(move |c| Transform::scale(f, c))),
                    None => w.message = Some("The scale must be more than 0".into()),
                }
            }
        }
        None => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use crate::harness_window2d_table_ui::TableDialog;
    use seized_core::harness_library::ItemType;
    use seized_core::harness_part as hp;

    #[test]
    fn windows_drawing_with_the_editor_commands_and_the_arc_through_three_points() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_harness_library(tmp.path(), "Lib", "").unwrap();
        let data = hp::NewItem {
            number: "C-1".into(),
            category: "Connectors".into(),
            ..hp::NewItem::default()
        };
        let part = s.create_harness_item(ItemType::Connector, &data).unwrap();
        s.open_part_window2d(part).unwrap();
        // T10.23 AC: a second 2D window is added.
        s.add_window2d(part).unwrap();
        assert_eq!(w2::windows(s.library_doc().unwrap(), part).len(), 2);
        // A rectangle by its corner, width and height.
        s.harness_w2d.as_mut().unwrap().command = Command::Pick(Pick::Rectangle, Vec::new());
        s.click_window2d(pt(0.0, 0.0), false).unwrap();
        s.click_window2d(pt(10.0, 0.0), false).unwrap();
        s.click_window2d(pt(10.0, 5.0), false).unwrap();
        let (window, _) = s.window2d().unwrap();
        let rect = graphics::elements(s.library_doc().unwrap(), window)[0].id;
        // T10.23 AC: an arc through three points spans the first two.
        s.harness_w2d.as_mut().unwrap().command =
            Command::Editor(Tool::Curve(Curve::Arc3 { points: Vec::new() }));
        for p in [pt(20.0, 0.0), pt(30.0, 0.0), pt(25.0, 4.0)] {
            s.click_window2d(p, false).unwrap();
        }
        let doc = s.library_doc().unwrap();
        let arc = graphics::elements(doc, window)
            .into_iter()
            .filter_map(graphics::shape_of)
            .find_map(|sh| match sh {
                Shape::Arc(a) => Some(*a),
                _ => None,
            })
            .unwrap();
        let ends = [arc.start_point(), arc.end_point()];
        for want in [pt(20.0, 0.0), pt(30.0, 0.0)] {
            assert!(ends.iter().any(|e| (*e - want).length() < 1e-6), "{ends:?}");
        }
        // Select the rectangle, scale it 2 by the properties: it doubles.
        s.click_window2d(pt(5.0, 0.0), false).unwrap();
        let cs = w2::set_rotation_and_scale(s.library_doc().unwrap(), rect, 0.0, 2.0).unwrap();
        s.library_commit("scale", cs).unwrap();
        let b = graphics::shape_of(s.library_doc().unwrap().get(rect).unwrap())
            .unwrap()
            .bounds();
        assert!((b.width() - 20.0).abs() < 1e-9);
        // An ellipse by its axes and a grid; the stack and the flip work on the selection.
        s.harness_w2d.as_mut().unwrap().command = Command::Pick(Pick::Grid, Vec::new());
        for p in [pt(0.0, 20.0), pt(30.0, 20.0), pt(0.0, 40.0)] {
            s.click_window2d(p, false).unwrap();
        }
        s.select_window2d([rect]);
        s.restack_window2d(Restack::Front).unwrap();
        s.flip_window2d(false).unwrap();
        let n = graphics::elements(s.library_doc().unwrap(), window).len();
        // Rectangle, arc, grid outline with one inner row and column line.
        assert_eq!(n, 5);
        s.delete_window2d().unwrap();
        assert_eq!(
            graphics::elements(s.library_doc().unwrap(), window).len(),
            4
        );
        s.remove_window2d().unwrap();
        assert_eq!(w2::windows(s.library_doc().unwrap(), part).len(), 1);
    }

    #[test]
    fn a_table_from_a_csv_range_with_header_and_note() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_harness_library(tmp.path(), "Lib", "").unwrap();
        let data = hp::NewItem {
            number: "C-1".into(),
            category: "Connectors".into(),
            ..hp::NewItem::default()
        };
        let part = s.create_harness_item(ItemType::Connector, &data).unwrap();
        s.open_part_window2d(part).unwrap();
        let csv = tmp.path().join("pins.csv");
        std::fs::write(&csv, "No;Name;Color\n1;A;red\n2;B;blue\n3;C;green\n").unwrap();
        let w = s.harness_w2d.as_mut().unwrap();
        let mut d = TableDialog {
            file: csv.display().to_string(),
            separator: ";".into(),
            columns: "2-3".into(),
            rows: "1-3".into(),
            ..TableDialog::default()
        };
        d.table.header = true;
        d.table.note = Some("Colours per DIN".into());
        d.import().unwrap();
        assert_eq!(d.table.cells.len(), 3);
        w.start(Command::Pick(Pick::Table(Box::new(d.table)), Vec::new()));
        s.click_window2d(pt(0.0, 40.0), false).unwrap();
        s.click_window2d(pt(40.0, 10.0), false).unwrap();
        let g = s.harness_w2d.as_ref().unwrap().objects()[0];
        let doc = s.library_doc().unwrap();
        let t = seized_core::harness_table::of(doc, g).unwrap();
        assert!(t.header && t.note.is_some());
        assert_eq!(t.cells[0], ["Name", "Color"]);
        // The group holds the cell texts, the note and the lines.
        let texts = seized_core::groups::members(doc, g)
            .into_iter()
            .filter(|id| {
                doc.get(*id)
                    .is_some_and(|o| o.class == seized_core::props::class::TEXT)
            })
            .count();
        assert_eq!(texts, 7);
    }

    #[test]
    fn a_drawing_exported_to_dxf_and_reimported_keeps_its_entity_count() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_harness_library(tmp.path(), "Lib", "").unwrap();
        let data = hp::NewItem {
            number: "C-1".into(),
            category: "Connectors".into(),
            ..hp::NewItem::default()
        };
        let part = s.create_harness_item(ItemType::Connector, &data).unwrap();
        s.open_part_window2d(part).unwrap();
        s.draw_window2d(vec![
            Shape::Line {
                a: pt(0.0, 0.0),
                b: pt(10.0, 0.0),
            },
            Shape::Circle {
                center: pt(5.0, 5.0),
                radius: 2.0,
            },
            Shape::rect(pt(0.0, 0.0), pt(10.0, 10.0)),
        ])
        .unwrap();
        s.add_window2d_text(pt(1.0, 12.0), "Label").unwrap();
        let file = tmp.path().join("c1.dxf");
        s.export_window2d(&file).unwrap();
        // T10.24 AC: re-imported into a new window, the entity count is the same.
        s.add_window2d(part).unwrap();
        assert_eq!(s.import_window2d(&file, None).unwrap(), 4);
        let (window, _) = s.window2d().unwrap();
        assert_eq!(
            graphics::elements(s.library_doc().unwrap(), window).len(),
            4
        );
        assert!(s.export_window2d(&tmp.path().join("c1.dwg")).is_err());

        // HLIB-069: with the setting off a text of its own colour has that colour exactly.
        let text = s.add_window2d_text(pt(1.0, 20.0), "Red").unwrap();
        s.library_commit(
            "Color",
            vec![Change::set(
                text,
                seized_core::format::COLOR_KEY,
                Value::Int(1),
            )],
        )
        .unwrap();
        let exact = |s: &mut crate::actions::tests::Checked| {
            s.export_window2d(&file).unwrap();
            let bytes = std::fs::read(&file).unwrap();
            let d = dxf_crate::Drawing::load(&mut bytes.as_slice()).unwrap();
            let v: Vec<i32> = d.entities().map(|e| e.common.color_24_bit).collect();
            v.into_iter().filter(|c| *c != 0).collect::<Vec<_>>()
        };
        assert!(exact(&mut s).is_empty(), "indexed only");
        let setting = seized_core::harness_exchange_prefs::INDEXED_COLORS_SETTING;
        s.set_setting(setting, Value::Bool(false)).unwrap();
        let [r, g, b] = seized_core::color::rgb(1, seized_core::color::Background::White);
        assert_eq!(exact(&mut s), [i32::from_be_bytes([0, r, g, b])]);
    }

    #[test]
    fn merging_exploding_and_deriving_from_the_app() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_harness_library(tmp.path(), "Lib", "").unwrap();
        let data = hp::NewItem {
            number: "P-1".into(),
            category: "Parts".into(),
            ..hp::NewItem::default()
        };
        let part = s.create_harness_item(ItemType::Part, &data).unwrap();
        s.open_part_window2d(part).unwrap();
        let ids = [0.0, 5.0].map(|y| {
            let line = Shape::Line {
                a: pt(0.0, y),
                b: pt(5.0, y),
            };
            s.draw_window2d(vec![line]).unwrap()[0]
        });
        s.select_window2d(ids);
        let g = s.merge_window2d().unwrap();
        // HPRT-047: a merged group's lines take no edits and it is not ungrouped.
        assert!(
            s.set_window2d(
                ids[0],
                seized_core::graphics::LINE_THICKNESS_KEY,
                Value::Coord(1.0)
            )
            .is_err()
        );
        assert!(s.ungroup_window2d().is_err());
        s.explode_window2d().unwrap();
        s.set_window2d(
            ids[0],
            seized_core::graphics::LINE_THICKNESS_KEY,
            Value::Coord(1.0),
        )
        .unwrap();
        assert!(!w2::is_merged(s.library_doc().unwrap().get(g).unwrap()));
        // A part with nothing in its 3D window has nothing to derive; with a body it does.
        assert!(s.derive_window2d(&Default::default()).is_err());
        let (_, cs) = seized_core::harness_window3d::add_primitive(
            part,
            &seized_geom::primitives::Primitive::Cuboid {
                dx: 10.0,
                dy: 10.0,
                dz: 10.0,
            },
            &seized_geom::primitives::Placement::default(),
            "Body",
        )
        .unwrap();
        s.library_commit("body", cs).unwrap();
        let d = s.derive_window2d(&Default::default()).unwrap();
        assert!(w2::is_merged(s.library_doc().unwrap().get(d).unwrap()));
    }

    #[test]
    fn texts_annotations_and_a_formula_text() {
        use seized_core::formula::{Formula, Scope, Step, Type};
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_harness_library(tmp.path(), "Lib", "").unwrap();
        let data = hp::NewItem {
            number: "C-1".into(),
            category: "Connectors".into(),
            ..hp::NewItem::default()
        };
        let part = s.create_harness_item(ItemType::Connector, &data).unwrap();
        s.open_part_window2d(part).unwrap();
        s.harness_w2d.as_mut().unwrap().text = "Note".into();
        s.harness_w2d.as_mut().unwrap().command = Command::Pick(Pick::Annotation, Vec::new());
        s.click_window2d(pt(0.0, 0.0), false).unwrap();
        s.click_window2d(pt(20.0, 10.0), false).unwrap();
        s.harness_w2d.as_mut().unwrap().command = Command::Pick(Pick::Text, Vec::new());
        s.click_window2d(pt(5.0, 30.0), false).unwrap();
        let (window, _) = s.window2d().unwrap();
        let doc = s.library_doc().unwrap();
        let texts: Vec<_> = graphics::elements(doc, window)
            .into_iter()
            .filter(|o| o.class == seized_core::props::class::TEXT)
            .map(|o| o.id)
            .collect();
        assert_eq!(texts.len(), 2);
        // The annotation's text and leader form one group.
        assert_eq!(
            doc.iter()
                .filter(|o| seized_core::groups::is_group(o) && o.parent == Some(window))
                .count(),
            1
        );
        // A text bound to the part number: shown evaluated with the part as context.
        let f = Formula {
            steps: vec![
                Step::Property {
                    scope: Scope::Part,
                    key: seized_core::parts::NUMBER_KEY.into(),
                    name: "Part number".into(),
                    ty: Type::Text,
                },
                Step::Prefix("No. ".into()),
            ],
        };
        assert!(f.complete(Type::Text));
        s.set_window2d(texts[1], seized_core::formula::FORMULA_KEY, f.to_value())
            .unwrap();
        let doc = s.library_doc().unwrap();
        let o = doc.get(texts[1]).unwrap();
        let fmt = s.library_format();
        let env = seized_core::formula::Env {
            doc,
            object: Some(o),
            part: doc.get(part),
            document: None,
            project: None,
            format: &fmt,
        };
        assert_eq!(
            seized_core::formula::show(&Formula::of(o).unwrap(), &env),
            "No. C-1"
        );
    }
}
