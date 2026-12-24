//! Commands that pick on a nailboard's or cable drawing's page (T14.24, ADR-0285; spec
//! HDOC-022 to HDOC-024, HDOC-029, HDOC-030, HDOC-032, HDOC-034, HDOC-035, HDOC-040,
//! HDOC-042, HDOC-043, HDOC-046). They are tools of the page editor, so prompts, Esc, typed
//! coordinates and panning work as in every other command. A pick near a point of the
//! harness takes that point; where a command shapes something, the page shows it at the
//! cursor before the click.

use seized_core::command::Change;
use seized_core::harness_board as hb;
use seized_core::harness_board_annotations::{self as ba, Annotation};
use seized_core::harness_board_bound as bb;
use seized_core::harness_board_dims as bd;
use seized_core::harness_board_fans as bf;
use seized_core::harness_board_layers as bl;
use seized_core::harness_board_move as bm;
use seized_core::harness_board_points as bp;
use seized_core::harness_board_print as bpr;
use seized_core::harness_board_raster as br;
use seized_core::harness_board_segments::{self as bs, GapLabel, GridMode};
use seized_core::harness_board_sheet as bsh;
use seized_core::harness_board_tables as btab;
use seized_core::harness_doc as hd;
use seized_core::harness_nailboard::{self as nb, Layout};
use seized_core::harness_spot::Spot;
use seized_core::object::{Document, Object, ObjectId};
use seized_geom::{Dim, DimKind, Point, Shape, Transform, pt};

use crate::harness_keys_ui::Again;
use crate::harness_measure_ui::Links;
use crate::state::AppState;
use crate::tools::Tool;

/// How many times the pick tolerance a point of the harness catches the mouse from.
const CATCH: f64 = 2.5;

#[derive(Debug, Clone, PartialEq)]
pub enum BoardTool {
    /// Add to harness (HDOC-024): the elements selected before, to the point picked.
    Bind,
    /// A nail (HDOC-030): at a point, then where it stands.
    Nail { on: Option<Spot> },
    /// A fan point (HDOC-040).
    Fan,
    /// A part's symbol (HDOC-029): beside a point it is bound to, when `bind`.
    PartSymbol {
        part: ObjectId,
        bind: bool,
        on: Option<Spot>,
    },
    /// A symbol of an entity on the drawing (HDOC-029), bound to where the entity is.
    EntitySymbol { of: Option<ObjectId> },
    /// Move segment (HDOC-043): a segment, by the point at its far end, then its direction.
    /// With `about_far` it turns about that end instead, and the rest goes along (HPRJ-004).
    MoveSegment { far: Option<Spot>, about_far: bool },
    /// Move component (HDOC-043): a harness, sub-harness or cable unit.
    MovePart { from: Option<Point> },
    /// Shrink segment (HDOC-046): two points, then how long the stretch is drawn.
    Shrink { a: Option<Spot>, b: Option<Spot> },
    /// Inner and outer dimensions (HDOC-032).
    Dimension {
        inner: bool,
        a: Option<Spot>,
        b: Option<Spot>,
    },
    /// A spider diagram (HDOC-035): a special component, then the diagram's centre.
    Spider { of: Option<ObjectId> },
    /// A control point of the user's own (HDOC-030).
    UserPoint,
    /// An annotation (HDOC-022): its base, then its text.
    Annotation { at: Option<Point>, on: Option<Spot> },
    /// A table (HDOC-023), by its upper left corner.
    Table(Box<btab::Spec>),
    /// The raster (HDOC-034), by its lower left corner.
    Raster(br::Raster),
    /// A border or header of the library (HDOC-033), by its lower left corner.
    Sheet { part: ObjectId, lies: bsh::Lies },
    /// Measure distance (HPRJ-087): the points picked, on control points where one is near.
    Measure(Links<Point>),
    /// A print frame (HDOC-047), by its lower left corner: a new one, or `id` moved.
    PrintFrame {
        id: Option<ObjectId>,
        frame: Box<bpr::PrintFrame>,
    },
}

impl BoardTool {
    pub const MOVE_SEGMENT: BoardTool = BoardTool::MoveSegment {
        far: None,
        about_far: false,
    };

    pub fn label(&self) -> &'static str {
        match self {
            BoardTool::Bind => "Add to harness",
            BoardTool::Nail { .. } => "Place nail",
            BoardTool::Fan => "Add fan point",
            BoardTool::PartSymbol { .. } => "Place part symbol",
            BoardTool::EntitySymbol { .. } => "Place entity symbol",
            BoardTool::MoveSegment { .. } => "Move segment",
            BoardTool::MovePart { .. } => "Move component",
            BoardTool::Shrink { .. } => "Shrink segment",
            BoardTool::Dimension { inner: true, .. } => "Inner dimension",
            BoardTool::Dimension { .. } => "Outer dimension",
            BoardTool::Spider { .. } => "Spider diagram",
            BoardTool::UserPoint => "Add control point",
            BoardTool::Annotation { .. } => "Annotation",
            BoardTool::Table(_) => "Place table",
            BoardTool::Raster(_) => "Place raster",
            BoardTool::Sheet { .. } => "Place border or header",
            BoardTool::Measure(_) => "Measure distance",
            BoardTool::PrintFrame { id: None, .. } => "Place print frame",
            BoardTool::PrintFrame { .. } => "Move print frame",
        }
    }

    pub fn prompt(&self) -> &'static str {
        match self {
            BoardTool::Bind
            | BoardTool::Fan
            | BoardTool::Nail { on: None }
            | BoardTool::PartSymbol {
                bind: true,
                on: None,
                ..
            } => "Pick a control point",
            BoardTool::Nail { .. } => "Pick where the nail stands",
            BoardTool::PartSymbol { .. } => "Pick the symbol's lower left corner",
            BoardTool::EntitySymbol { of: None } => "Pick a connector, label, tie or component",
            BoardTool::EntitySymbol { .. } => "Pick the symbol's lower left corner",
            BoardTool::MoveSegment { far: None, .. } => {
                "Pick the segment to move; A changes its base point"
            }
            BoardTool::MoveSegment { .. } => "Pick the segment's new direction",
            BoardTool::MovePart { from: None } => "Pick the harness or cable unit to move",
            BoardTool::MovePart { .. } => "Pick its new position",
            BoardTool::Shrink { a: None, .. } | BoardTool::Dimension { a: None, .. } => {
                "Pick the first control point"
            }
            BoardTool::Shrink { b: None, .. } | BoardTool::Dimension { b: None, .. } => {
                "Pick the second control point"
            }
            BoardTool::Shrink { .. } => "Pick how long the segment is drawn",
            BoardTool::Dimension { .. } => "Pick where the dimension stands",
            BoardTool::Spider { of: None } => "Pick a special component",
            BoardTool::Spider { .. } => "Pick the diagram's center",
            BoardTool::UserPoint => "Pick a place on a bundle, cable or wire",
            BoardTool::Annotation { at: None, .. } => "Pick what the annotation points to",
            BoardTool::Annotation { .. } => "Pick where the text stands",
            BoardTool::Table(_) => "Pick the table's upper left corner",
            BoardTool::Raster(_) => "Pick the raster's lower left corner",
            BoardTool::Sheet { .. } => "Pick its lower left corner",
            BoardTool::Measure(l) if l.continued => {
                "Pick points to measure; the right mouse button ends the chain"
            }
            BoardTool::Measure(_) => "Pick two points to measure between",
            BoardTool::PrintFrame { .. } => "Pick the print frame's lower left corner",
        }
    }

    /// Whether the next pick takes something of the drawing: not to be snapped to the grid.
    pub fn picks(&self) -> bool {
        !matches!(
            self,
            BoardTool::PartSymbol { bind: false, .. }
                | BoardTool::PartSymbol { on: Some(_), .. }
                | BoardTool::EntitySymbol { of: Some(_) }
                | BoardTool::MovePart { from: Some(_) }
                | BoardTool::Spider { of: Some(_) }
                | BoardTool::Annotation { at: Some(_), .. }
                | BoardTool::Table(_)
                | BoardTool::Raster(_)
                | BoardTool::PrintFrame { .. }
                | BoardTool::Sheet { .. }
        )
    }

    pub fn reference(&self) -> Option<Point> {
        match self {
            BoardTool::MovePart { from } => *from,
            BoardTool::Annotation { at, .. } => *at,
            BoardTool::Measure(l) if !l.done => l.points.last().copied(),
            _ => None,
        }
    }

    pub fn in_progress(&self) -> bool {
        *self != self.fresh()
    }

    /// The command as it starts.
    pub fn fresh(&self) -> BoardTool {
        match self {
            BoardTool::Nail { .. } => BoardTool::Nail { on: None },
            BoardTool::PartSymbol { part, bind, .. } => BoardTool::PartSymbol {
                part: *part,
                bind: *bind,
                on: None,
            },
            BoardTool::EntitySymbol { .. } => BoardTool::EntitySymbol { of: None },
            BoardTool::MoveSegment { about_far, .. } => BoardTool::MoveSegment {
                far: None,
                about_far: *about_far,
            },
            BoardTool::MovePart { .. } => BoardTool::MovePart { from: None },
            BoardTool::Shrink { .. } => BoardTool::Shrink { a: None, b: None },
            BoardTool::Dimension { inner, .. } => BoardTool::Dimension {
                inner: *inner,
                a: None,
                b: None,
            },
            BoardTool::Spider { .. } => BoardTool::Spider { of: None },
            BoardTool::Annotation { .. } => BoardTool::Annotation { at: None, on: None },
            BoardTool::Measure(l) => BoardTool::Measure(Links {
                continued: l.continued,
                ..Links::default()
            }),
            t => t.clone(),
        }
    }
}

/// What the commands place, as the Nailboard window has it set.
#[derive(Debug, Clone, PartialEq)]
pub struct BoardOptions {
    pub nail_offset: f64,
    pub gap: f64,
    pub gap_label: GapLabel,
    pub dimension_offset: f64,
    pub bind_part: bool,
    /// The next annotation's text and look.
    pub annotation: Annotation,
    /// Which of an entity's symbols is placed, where it has several.
    pub entity_symbol: usize,
}

impl Default for BoardOptions {
    fn default() -> BoardOptions {
        BoardOptions {
            nail_offset: 0.0,
            gap: 20.0,
            gap_label: GapLabel::Shrinking,
            dimension_offset: 15.0,
            bind_part: true,
            annotation: Annotation::default(),
            entity_symbol: 0,
        }
    }
}

fn unit(d: Point) -> Point {
    d * (1.0 / d.length().max(1e-9))
}

/// Segment and near node of the segment whose far end is `far`.
fn held(l: &Layout, far: Spot) -> Option<(usize, usize, usize)> {
    let n = l.node_of(far)?;
    let k = l
        .from
        .get(n)
        .copied()
        .flatten()
        .or_else(|| l.segments.iter().position(|s| s.a == n || s.b == n))?;
    let s = &l.segments[k];
    let near = if s.b == n { s.a } else { s.b };
    Some((k, near, n))
}

/// How much shorter the stretch from `a` to `b` is drawn when its end is at `p` (HDOC-046):
/// the true length between them less what is drawn, on the gap grid.
fn shrinking(l: &Layout, board: &Object, a: Spot, b: Spot, p: Point) -> Option<f64> {
    let (na, nb_) = (l.node_of(a)?, l.node_of(b)?);
    let (length, _) = l.way(na, nb_)?;
    let (from, to) = (l.point(na), l.point(nb_));
    let drawn = (p - from).dot(unit(to - from)).max(0.0);
    let by = length - drawn;
    let step = bl::gap_step(board, length);
    Some(if step > 0.0 {
        (by / step).round() * step
    } else {
        by
    })
}

impl AppState {
    /// The nailboard or cable drawing whose page `page` is.
    pub(crate) fn board_of_page(&self, page: ObjectId) -> Option<ObjectId> {
        let doc = &self.session()?.doc;
        hb::document_of_page(doc, page).map(|b| b.id)
    }

    /// Starts harness drawing command `t` on the page of the open drawing.
    pub fn start_board_tool(&mut self, t: BoardTool) -> Result<(), String> {
        let board = self
            .harness_nailboard
            .ok_or("Open a nailboard or cable drawing")?;
        let page = self.board_page(board)?;
        self.open_page(page);
        let again = t.fresh();
        self.harness_mouse.repeat = Some(Again::new(move |s| s.start_board_tool(again.clone())));
        self.start_tool(Tool::Harness(t));
        Ok(())
    }

    /// The changes `f` finds for drawing `board`, then the drawing derived again: one undo
    /// step named `label`.
    pub fn board_step(
        &mut self,
        board: ObjectId,
        label: &str,
        f: impl FnOnce(&Document, &Object) -> Result<Vec<Change>, String>,
    ) -> Result<(), String> {
        let doc = self.project_doc()?;
        let changes = f(doc, doc.get(board).ok_or("The nailboard is gone")?)?;
        self.one_step(label, |s| {
            s.harness_project_commit(label, changes)?;
            s.update_nailboard(board)
        })
    }

    /// Move, rotate, scale and flip on a harness drawing's page (HDOC-042, HDOC-043): `None`
    /// where `page` is none.
    pub(crate) fn transform_board(
        &mut self,
        page: ObjectId,
        t: &Transform,
    ) -> Option<Result<(), String>> {
        let board = self.board_of_page(page)?;
        let doc = &self.session()?.doc;
        let ids: Vec<ObjectId> = self.selected_elements(page).iter().map(|e| e.id).collect();
        let moved = match bm::transform(doc, doc.get(board)?, page, &ids, t) {
            Ok(m) => m,
            Err(e) => return Some(Err(self.i18n.tr(&e).to_string())),
        };
        // What is drawn again takes new elements: the selection follows their source.
        let slots = self.board_slots(page);
        let was: Vec<_> = ids.iter().filter_map(|e| slots.get(e).cloned()).collect();
        let rest = moved.rest;
        let done = self.one_step("Edit elements", |s| {
            if !moved.changes.is_empty() {
                s.harness_project_commit("Edit elements", moved.changes)?;
            }
            if !rest.is_empty() {
                s.element_selection.ids = rest.iter().copied().collect();
                s.transform_page_elements(page, t, false)?;
            }
            if moved.derive {
                s.update_nailboard(board)?;
            }
            Ok(())
        });
        let mut now: indexmap::IndexSet<ObjectId> = rest.into_iter().collect();
        if done.is_ok() {
            let again = self.board_slots(page);
            now.extend(
                again
                    .iter()
                    .filter(|(_, s)| was.contains(s))
                    .map(|(e, _)| *e),
            );
        } else {
            now = ids.into_iter().collect();
        }
        self.element_selection.page = Some(page);
        self.element_selection.ids = now;
        Some(done)
    }

    /// The slot of each derived element of `page`: by it an element is found again after
    /// Update.
    fn board_slots(
        &self,
        page: ObjectId,
    ) -> std::collections::BTreeMap<ObjectId, seized_core::harness_display::Slot> {
        let Some(doc) = self.session().map(|s| &s.doc) else {
            return Default::default();
        };
        let elements = seized_core::graphics::elements(doc, page);
        seized_core::harness_display::slots(elements.into_iter())
            .into_iter()
            .collect()
    }

    /// A pick on `page` for the running harness drawing command; `None` when none runs.
    pub(crate) fn board_pick(
        &mut self,
        page: ObjectId,
        p: Point,
        tol: f64,
    ) -> Option<Result<(), String>> {
        let Tool::Harness(t) = self.tools.active.clone() else {
            return None;
        };
        self.tools.on_page(page);
        let Some(board) = self.board_of_page(page) else {
            return Some(Err("Open a nailboard or cable drawing".into()));
        };
        Some(match self.board_pick_step(board, page, t, p, tol) {
            Ok(next) => {
                self.tools.active = next.map_or(Tool::Idle, Tool::Harness);
                self.status = self.i18n.tr(self.tools.prompt()).to_string();
                Ok(())
            }
            Err(e) => Err(self.i18n.tr(&e).to_string()),
        })
    }

    /// The point of the harness at `p`.
    fn spot_at(&self, page: ObjectId, p: Point, tol: f64) -> Result<(Spot, Point), String> {
        bb::point_near(self.project_doc()?, page, p, tol * CATCH)
            .ok_or_else(|| "Pick a control point".to_string())
    }

    /// The source object of the element at `p` that `fits`.
    fn source_at(
        &self,
        page: ObjectId,
        p: Point,
        tol: f64,
        fits: impl Fn(&Object) -> bool,
    ) -> Option<ObjectId> {
        let doc = &self.session()?.doc;
        seized_core::graphics::elements(doc, page)
            .into_iter()
            .rev()
            .filter_map(|e| {
                let near = seized_core::graphics::shape_of(e)?.bounds().expand(tol);
                near.contains(p).then(|| hb::source_of(e)).flatten()
            })
            .find(|s| doc.get(*s).is_some_and(&fits))
    }

    /// Carries out one pick; the command as it goes on, none when it is over.
    fn board_pick_step(
        &mut self,
        board: ObjectId,
        page: ObjectId,
        t: BoardTool,
        p: Point,
        tol: f64,
    ) -> Result<Option<BoardTool>, String> {
        let o = self.board_options.clone();
        let label = t.label();
        match t.clone() {
            BoardTool::Bind => {
                let (at, _) = self.spot_at(page, p, tol)?;
                let ids: Vec<ObjectId> = self.element_selection.ids.iter().copied().collect();
                self.board_bound(board, label, |d, page| bb::bind(d, page, &ids, at))?;
                return Ok(None);
            }
            BoardTool::Nail { on: None } => {
                let (at, _) = self.spot_at(page, p, tol)?;
                return Ok(Some(BoardTool::Nail { on: Some(at) }));
            }
            BoardTool::Nail { on: Some(at) } => {
                let to = self.nail_place(page, at, p, tol)?;
                let settings = self.settings.clone();
                self.board_bound(board, label, |d, _| {
                    let b = d.get(board).ok_or("The nailboard is gone")?;
                    bb::place_nail(d, b, at, to, &settings)
                })?;
            }
            BoardTool::Fan => {
                let (at, _) = self.spot_at(page, p, tol)?;
                self.board_step(board, label, |d, b| {
                    bf::add(d, b, &nb::layout(d, b), at).map(|c| vec![c])
                })?;
            }
            BoardTool::PartSymbol {
                part,
                bind: true,
                on: None,
            } => {
                let (at, _) = self.spot_at(page, p, tol)?;
                return Ok(Some(BoardTool::PartSymbol {
                    part,
                    bind: true,
                    on: Some(at),
                }));
            }
            BoardTool::PartSymbol { part, on, .. } => {
                let settings = self.settings.clone();
                self.board_step(board, label, |d, b| {
                    let part = d.get(part).ok_or("The part is not in the project")?;
                    bb::place_part_symbol(d, b, part, p, on, &settings)
                })?;
            }
            BoardTool::EntitySymbol { of: None } => {
                let of = self
                    .source_at(page, p, tol, |x| x.class == hd::PLACEMENT_CLASS)
                    .ok_or(t.prompt())?;
                let doc = self.project_doc()?;
                let count = bb::entity_symbols(doc, doc.get(of).ok_or("It is gone")?).len();
                if count == 0 {
                    return Err("The part has no 2D symbol".into());
                }
                self.board_options.entity_symbol = 0;
                return Ok(Some(BoardTool::EntitySymbol { of: Some(of) }));
            }
            BoardTool::EntitySymbol { of: Some(of) } => {
                let settings = self.settings.clone();
                self.board_step(board, label, |d, b| {
                    let e = d.get(of).ok_or("The object is gone")?;
                    let all = bb::entity_symbols(d, e);
                    let (_, part) = all
                        .get(o.entity_symbol)
                        .or(all.first())
                        .ok_or("The part has no 2D symbol")?;
                    let part = d.get(*part).ok_or("The part is not in the project")?;
                    let l = nb::layout(d, b);
                    let node = l
                        .symbols
                        .iter()
                        .find(|(x, ..)| *x == of)
                        .map(|(_, n, _)| *n)
                        .or_else(|| l.node_of(of));
                    let on = node.and_then(|n| l.spots(n).first().copied());
                    bb::place_part_symbol(d, b, part, p, on, &settings)
                })?;
            }
            BoardTool::MoveSegment {
                far: None,
                about_far,
            } => {
                let doc = self.project_doc()?;
                let b = doc.get(board).ok_or("The nailboard is gone")?;
                if nb::is_cable_drawing(b) {
                    return Err("On a cable drawing, drag a segment's end instead".into());
                }
                let l = nb::layout(doc, b);
                let k = bm::segment_near(&l, None, p)
                    .filter(|k| bm::distance(&l, *k, p) <= tol * CATCH)
                    .ok_or(t.prompt())?;
                let (.., far) = bm::ends(&l, k).ok_or("This segment has no point to move it by")?;
                return Ok(Some(BoardTool::MoveSegment {
                    far: Some(far),
                    about_far,
                }));
            }
            BoardTool::MoveSegment {
                far: Some(far),
                about_far,
            } => {
                self.board_step(board, label, |d, b| {
                    let l = nb::layout(d, b);
                    let (_, near, n) = held(&l, far).ok_or("The segment is gone")?;
                    let first = l.spots(n).first().copied().unwrap_or(far);
                    if about_far {
                        let angle = (l.point(n) - p).angle();
                        return bm::move_segment_about(d, b, &l, first, near, angle);
                    }
                    let angle = (p - l.point(near)).angle();
                    bm::move_segment_to(d, b, &l, first, near, angle)
                })?;
            }
            BoardTool::MovePart { from: None } => {
                let doc = self.project_doc()?;
                let l = nb::layout(doc, doc.get(board).ok_or("The nailboard is gone")?);
                let near = |k: usize| bm::distance(&l, k, p) <= tol * CATCH;
                let on = bm::segment_near(&l, None, p).is_some_and(near)
                    || self
                        .source_at(page, p, tol, |x| x.class == hd::PLACEMENT_CLASS)
                        .is_some();
                if !on {
                    return Err(t.prompt().into());
                }
                return Ok(Some(BoardTool::MovePart { from: Some(p) }));
            }
            BoardTool::MovePart { from: Some(from) } => {
                self.board_step(board, label, |d, b| {
                    let l = nb::layout(d, b);
                    let k = bm::segment_near(&l, None, from).ok_or("The harness is gone")?;
                    let part = l.part_of(l.segments[k].a);
                    bm::transform_part(b, &l, &part, &Transform::translate(p - from))
                })?;
            }
            BoardTool::Shrink { a: None, .. } => {
                let (at, _) = self.spot_at(page, p, tol)?;
                return Ok(Some(BoardTool::Shrink {
                    a: Some(at),
                    b: None,
                }));
            }
            BoardTool::Shrink {
                a: Some(a),
                b: None,
            } => {
                let (b, _) = self.spot_at(page, p, tol)?;
                let doc = self.project_doc()?;
                let l = nb::layout(doc, doc.get(board).ok_or("The nailboard is gone")?);
                bp::check_stretch(doc, &l, a, b)?;
                return Ok(Some(BoardTool::Shrink {
                    a: Some(a),
                    b: Some(b),
                }));
            }
            BoardTool::Shrink {
                a: Some(a),
                b: Some(b),
            } => {
                let most = self.lengthening_limit();
                self.board_step(board, label, |d, n| {
                    let by = shrinking(&nb::layout(d, n), n, a, b, p)
                        .ok_or("The control points are not on this board")?;
                    if by.abs() < 1e-9 {
                        return Ok(bs::unshrink(n, a, b));
                    }
                    let s = bs::Shrink {
                        a,
                        b,
                        shrinking: by,
                        gap: o.gap.min(by.max(0.0)),
                        label: o.gap_label,
                    };
                    bs::shrink(d, n, s, most)
                })?;
            }
            BoardTool::Dimension { inner, a: None, .. } => {
                let (at, _) = self.dimension_spot(board, page, p, tol)?;
                return Ok(Some(BoardTool::Dimension {
                    inner,
                    a: Some(at),
                    b: None,
                }));
            }
            BoardTool::Dimension {
                inner,
                a: Some(a),
                b: None,
            } => {
                let (b, _) = self.dimension_spot(board, page, p, tol)?;
                if !inner {
                    return Ok(Some(BoardTool::Dimension {
                        inner,
                        a: Some(a),
                        b: Some(b),
                    }));
                }
                self.board_dimension(board, a, b, true, 0.0)?;
            }
            BoardTool::Dimension {
                a: Some(a),
                b: Some(b),
                ..
            } => {
                let at = bb::positions_on_page(self.project_doc()?, page);
                let (Some(pa), Some(pb)) = (at.get(&a.on_path()), at.get(&b.on_path())) else {
                    return Err("The control points are not on this board".into());
                };
                let off = offset_of(*pa, *pb, p);
                self.board_options.dimension_offset = off;
                self.board_dimension(board, a, b, false, off)?;
            }
            BoardTool::Spider { of: None } => {
                let special = |x: &Object| {
                    x.class == hd::PLACEMENT_CLASS
                        && hd::item_type(x).is_some_and(|t| t.is_special_component())
                };
                let of = self.source_at(page, p, tol, special).ok_or(t.prompt())?;
                return Ok(Some(BoardTool::Spider { of: Some(of) }));
            }
            BoardTool::Spider { of: Some(of) } => {
                self.board_step(board, label, |d, b| {
                    bd::new_spider(d, b, of, p).map(|(_, c)| vec![c])
                })?;
            }
            BoardTool::UserPoint => {
                self.board_step(board, label, |d, b| {
                    let l = nb::layout(d, b);
                    bp::place_near(d, &l, p)
                        .filter(|x| x.point.distance(p) <= tol * CATCH)
                        .ok_or("Pick a place on a bundle, cable or wire")?;
                    bp::add(d, b, p).map(|(_, c)| vec![c])
                })?;
            }
            BoardTool::Annotation { at: None, .. } => {
                let (on, at) = match self.spot_at(page, p, tol) {
                    Ok((s, at)) => (Some(s), at),
                    Err(_) => (None, p),
                };
                return Ok(Some(BoardTool::Annotation { at: Some(at), on }));
            }
            BoardTool::Annotation { at: Some(at), on } => {
                let mut a = o.annotation;
                if a.text.trim().is_empty() && a.formula.is_none() {
                    a.text = self.i18n.tr("Annotation").to_string();
                }
                a.at = (at.x, at.y);
                a.to = (p.x, p.y);
                a.on = on.map(|s| s.to_string());
                self.board_step(board, label, |_, b| Ok(vec![ba::add(b.id, &a).1]))?;
            }
            BoardTool::Table(spec) => {
                self.board_step(board, label, |d, b| btab::place(d, b, &spec, p))?;
                return Ok(None);
            }
            BoardTool::Sheet { part, mut lies } => {
                lies.at = (p.x, p.y);
                self.board_step(board, label, |d, b| {
                    let of = d.get(part).ok_or("The library item is gone")?;
                    let part = (
                        of.text(seized_core::parts::NUMBER_KEY),
                        of.text(seized_core::parts::VARIANT_KEY),
                    );
                    bsh::place(d, b, part, &lies).map(|(_, c)| vec![c])
                })?;
                return Ok(None);
            }
            BoardTool::PrintFrame { id, mut frame } => {
                frame.at = (p.x, p.y);
                self.board_step(board, label, |d, b| match id {
                    Some(id) => bpr::change(d, b, id, *frame),
                    None => bpr::place(d, b, *frame).map(|(_, c)| c),
                })?;
                return Ok(None);
            }
            BoardTool::Measure(mut l) => {
                l.add(self.spot_at(page, p, tol).map_or(p, |(_, at)| at));
                return Ok(Some(BoardTool::Measure(l)));
            }
            BoardTool::Raster(mut r) => {
                r.at = (p.x, p.y);
                self.board_step(board, label, |d, b| {
                    if br::of_board(d, b.id).is_some() {
                        br::change(d, b, r)
                    } else {
                        br::place(d, b, r)
                    }
                })?;
                return Ok(None);
            }
        }
        // The command stays, ready for the next.
        Ok(Some(t.fresh()))
    }

    /// Where a dimension can begin: a point of the harness, a symbol's own
    /// dimension point (HPRT-043), and on a cable drawing the edges of the parts on it.
    fn dimension_spot(
        &self,
        board: ObjectId,
        page: ObjectId,
        p: Point,
        tol: f64,
    ) -> Result<(Spot, Point), String> {
        let doc = self.project_doc()?;
        let b = doc.get(board).ok_or("The nailboard is gone")?;
        let near = bd::edges(doc, b)
            .into_iter()
            .filter(|(_, at)| at.distance(p) <= tol * CATCH)
            .min_by(|x, y| x.1.distance(p).total_cmp(&y.1.distance(p)));
        if let Some(found) = near {
            return Ok(found);
        }
        self.spot_at(page, p, tol)
    }

    /// Where a nail at `on` stands with the mouse at `p` (HDOC-030): at the wanted offset
    /// while the mouse is near it, else where the mouse is.
    fn nail_place(&self, page: ObjectId, on: Spot, p: Point, tol: f64) -> Result<Point, String> {
        let doc = self.project_doc()?;
        let size = bb::nail_look(
            doc,
            hb::document_of_page(doc, page).ok_or("The page belongs to no nailboard")?,
        )?
        .size;
        let places = bb::nail_places(doc, page, on, self.board_options.nail_offset, size)?;
        Ok(places
            .into_iter()
            .filter(|q| q.distance(p) <= tol * CATCH)
            .min_by(|a, b| a.distance(p).total_cmp(&b.distance(p)))
            .unwrap_or(p))
    }

    /// How many times its length a stretch may be drawn (HDOC-072).
    pub(crate) fn lengthening_limit(&self) -> f64 {
        self.settings.dec(bs::LENGTHENING_SETTING).max(1.0)
    }

    /// What the running harness drawing command shows at `cursor`; `None` when none runs.
    pub(crate) fn board_preview(
        &self,
        page: ObjectId,
        cursor: Point,
        tol: f64,
    ) -> Option<Vec<Shape>> {
        let Tool::Harness(t) = &self.tools.active else {
            return None;
        };
        Some(self.board_shapes(page, t, cursor, tol).unwrap_or_default())
    }

    fn board_shapes(
        &self,
        page: ObjectId,
        t: &BoardTool,
        p: Point,
        tol: f64,
    ) -> Option<Vec<Shape>> {
        let board = self.board_of_page(page)?;
        let doc = &self.session()?.doc;
        let b = doc.get(board)?;
        let caught = |at: Point| Shape::Circle {
            center: at,
            radius: tol * CATCH,
        };
        let line = |a: Point, b: Point| Shape::Line { a, b };
        let near = |edges: bool| -> Vec<Shape> {
            let found = if edges {
                self.dimension_spot(board, page, p, tol)
            } else {
                self.spot_at(page, p, tol)
            };
            found.map(|(_, at)| caught(at)).into_iter().collect()
        };
        Some(match t {
            BoardTool::Bind
            | BoardTool::Fan
            | BoardTool::Nail { on: None }
            | BoardTool::Shrink { a: None, .. }
            | BoardTool::PartSymbol {
                bind: true,
                on: None,
                ..
            } => near(false),
            BoardTool::Dimension { a: None, .. } => near(true),
            BoardTool::Nail { on: Some(on) } => {
                let center = self.nail_place(page, *on, p, tol).ok()?;
                let look = bb::nail_look(doc, hb::document_of_page(doc, page)?).ok()?;
                let r = look.size / 2.0;
                let mut out = match look.part {
                    Some(p) => symbol_at(doc, p, center - pt(r, r)),
                    None => vec![Shape::Circle { center, radius: r }],
                };
                out.push(line(bb::point_on_page(doc, page, *on)?, center));
                out
            }
            BoardTool::PartSymbol { part, .. } => symbol_at(doc, *part, p),
            BoardTool::EntitySymbol { of: Some(of) } => {
                let all = bb::entity_symbols(doc, doc.get(*of)?);
                let k = self.board_options.entity_symbol.min(all.len().max(1) - 1);
                symbol_at(doc, all.get(k)?.1, p)
            }
            BoardTool::MoveSegment {
                far: Some(far),
                about_far,
            } => {
                let l = nb::layout(doc, b);
                let (_, near, n) = held(&l, *far)?;
                let (base, end) = if *about_far { (n, near) } else { (near, n) };
                let at = l.point(base);
                let step = bl::environment(b, bl::ROTATION_STEP_KEY);
                let mode = GridMode::of(b);
                // Measured from the near end whichever stays, as the segment is stored.
                let way = if *about_far { at - p } else { p - at };
                let angle = bs::snap(way.angle(), step, mode);
                let length = (l.point(end) - at).length();
                let drawn = if *about_far { angle + 180.0 } else { angle };
                let mut out = vec![line(at, at.polar(length, drawn))];
                if mode.shows() {
                    out.extend(bs::rotation_grid(at, step, length * 1.2));
                }
                out
            }
            BoardTool::MoveSegment { far: None, .. } | BoardTool::UserPoint => {
                let l = nb::layout(doc, b);
                let k = bm::segment_near(&l, None, p)?;
                if bm::distance(&l, k, p) > tol * CATCH {
                    return None;
                }
                if *t == BoardTool::UserPoint {
                    vec![caught(bp::place_near(doc, &l, p)?.point)]
                } else {
                    l.run(&l.segments[k])
                        .windows(2)
                        .map(|w| line(w[0], w[1]))
                        .collect()
                }
            }
            BoardTool::MovePart { from: Some(from) } => {
                let l = nb::layout(doc, b);
                let k = bm::segment_near(&l, None, *from)?;
                let part = l.part_of(l.segments[k].a);
                let by = p - *from;
                l.segments
                    .iter()
                    .filter(|s| part.contains(&s.a))
                    .flat_map(|s| {
                        l.run(s)
                            .windows(2)
                            .map(|w| line(w[0] + by, w[1] + by))
                            .collect::<Vec<_>>()
                    })
                    .collect()
            }
            BoardTool::Shrink {
                a: Some(a),
                b: None,
            } => {
                let mut v = near(false);
                v.push(line(bb::point_on_page(doc, page, *a)?, p));
                v
            }
            BoardTool::Shrink {
                a: Some(a),
                b: Some(to),
            } => {
                let l = nb::layout(doc, b);
                let (na, nb_) = (l.node_of(*a)?, l.node_of(*to)?);
                let (length, _) = l.way(na, nb_)?;
                let by = shrinking(&l, b, *a, *to, p)?;
                let (from, d) = (l.point(na), unit(l.point(nb_) - l.point(na)));
                let across = pt(-d.y, d.x);
                let tick = |at: f64, half: f64| {
                    let c = from + d * at;
                    line(c - across * half, c + across * half)
                };
                let mut out = vec![
                    line(from, from + d * (length - by)),
                    tick(length - by, tol * 3.0),
                ];
                // HDOC-010: the gap grid shows only now.
                let step = bl::gap_step(b, length);
                let most = length * self.lengthening_limit();
                if step > 0.0 {
                    let first = (length / step).fract() * step;
                    out.extend(
                        (0..)
                            .map(|k| first + step * f64::from(k))
                            .take_while(|x| *x <= most)
                            .take(400)
                            .map(|x| tick(x, tol)),
                    );
                }
                let angle = bl::environment(b, bl::GAP_ANGLE_KEY);
                out.extend(bs::rotation_grid(from, angle, most));
                out
            }
            BoardTool::Dimension {
                a: Some(a),
                b: None,
                ..
            } => {
                let mut v = near(true);
                v.push(line(bb::point_on_page(doc, page, *a)?, p));
                v
            }
            BoardTool::Measure(l) => {
                let mut points = l.points.clone();
                let mut out = Vec::new();
                if !l.done {
                    out = near(false);
                    points.push(self.spot_at(page, p, tol).map_or(p, |(_, at)| at));
                }
                out.extend(points.windows(2).map(|w| {
                    Shape::Dimension(Dim {
                        kind: DimKind::Aligned,
                        chain: Default::default(),
                        points: w.to_vec(),
                        angle: (w[1] - w[0]).angle(),
                        offset: 0.0,
                        radius: 0.0,
                        value_at: None,
                    })
                }));
                out
            }
            BoardTool::Dimension {
                a: Some(a),
                b: Some(to),
                ..
            } => {
                let (pa, pb) = (
                    bb::point_on_page(doc, page, *a)?,
                    bb::point_on_page(doc, page, *to)?,
                );
                vec![Shape::Dimension(Dim {
                    kind: DimKind::Aligned,
                    chain: Default::default(),
                    points: vec![pa, pb],
                    angle: (pb - pa).angle(),
                    offset: offset_of(pa, pb, p),
                    radius: 0.0,
                    value_at: None,
                })]
            }
            BoardTool::Spider { of: Some(_) } => {
                let set = seized_core::harness_display::active(doc, b);
                vec![Shape::Circle {
                    center: p,
                    radius: set.number("special.leg_length"),
                }]
            }
            BoardTool::Annotation { at: None, .. } => near(false),
            BoardTool::Annotation { at: Some(at), .. } => vec![line(*at, p)],
            BoardTool::Sheet { part, lies } => {
                let lies = bsh::Lies {
                    at: (p.x, p.y),
                    ..lies.clone()
                };
                bsh::covers(doc, *part, &lies)
                    .map(|r| Shape::rect(r.min, r.max))
                    .into_iter()
                    .collect()
            }
            BoardTool::PrintFrame { frame, .. } => bpr::shapes(&bpr::PrintFrame {
                at: (p.x, p.y),
                ..(**frame).clone()
            }),
            BoardTool::Raster(r) => {
                let at = br::Raster {
                    at: (p.x, p.y),
                    ..*r
                };
                at.shapes().0
            }
            BoardTool::Table(spec) => {
                let (w, h) = btab::size(doc, b, spec);
                vec![Shape::rect(pt(p.x, p.y - h), pt(p.x + w, p.y))]
            }
            BoardTool::EntitySymbol { of: None }
            | BoardTool::Spider { of: None }
            | BoardTool::MovePart { from: None } => Vec::new(),
        })
    }
}

/// How far `p` is off the line from `a` to `b`, to its left positive.
fn offset_of(a: Point, b: Point, p: Point) -> f64 {
    let d = unit(b - a);
    (p - a).dot(pt(-d.y, d.x))
}

/// Part `part`'s symbol with its lower left corner at `p`.
fn symbol_at(doc: &Document, part: ObjectId, p: Point) -> Vec<Shape> {
    let shapes = seized_core::harness_window2d::symbol_shapes(
        doc,
        part,
        seized_core::harness_window2d::Use::Nailboard,
        Point::ORIGIN,
        0.0,
    );
    let Some(r) = shapes
        .iter()
        .map(Shape::bounds)
        .reduce(seized_geom::Rect::union)
    else {
        return Vec::new();
    };
    let t = Transform::translate(p - r.min);
    shapes.iter().map(|s| s.transform(&t)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::Checked;

    const TOL: f64 = 1.0;

    struct Board {
        s: Checked,
        id: ObjectId,
        page: ObjectId,
        _tmp: tempfile::TempDir,
    }

    impl Board {
        fn new() -> Board {
            let tmp = tempfile::tempdir().unwrap();
            let (s, id) = crate::harness_nailboard_ui::tests::with_nailboard(tmp.path());
            let page = s.board_page(id).unwrap();
            Board {
                s,
                id,
                page,
                _tmp: tmp,
            }
        }

        fn doc(&self) -> &Document {
            self.s.project_doc().unwrap()
        }

        fn board(&self) -> &Object {
            self.doc().get(self.id).unwrap()
        }

        fn layout(&self) -> Layout {
            nb::layout(self.doc(), self.board())
        }

        fn run(&mut self, t: BoardTool, picks: &[Point]) {
            self.s.start_board_tool(t).unwrap();
            for p in picks {
                self.pick(*p).unwrap();
            }
        }

        fn pick(&mut self, p: Point) -> Result<(), String> {
            self.s.pick_with(self.page, p, TOL, false)
        }

        /// The first segment of the drawing: its far and near point.
        fn segment(&self) -> (Spot, Point, Point) {
            let l = self.layout();
            let (far, near, spot) = bm::ends(&l, 0).unwrap();
            (spot, l.point(far), l.point(near))
        }

        fn undo(&mut self) {
            self.s.project.as_mut().unwrap().session.undo().unwrap();
        }
    }

    fn middle(a: Point, b: Point) -> Point {
        pt((a.x + b.x) / 2.0, (a.y + b.y) / 2.0)
    }

    #[test]
    fn a_segment_picked_and_pointed_elsewhere_turns_in_one_undo_step() {
        // HDOC-010, HDOC-043 AC: the rotation grid shows while the segment moves, and the
        // direction snaps to it.
        let mut b = Board::new();
        let (spot, far, near) = b.segment();
        let length = far.distance(near);
        b.run(BoardTool::MOVE_SEGMENT, &[middle(far, near)]);
        let to = near.polar(80.0, 88.0);
        let shown = b.s.board_preview(b.page, to, TOL).unwrap();
        assert!(shown.len() > 4, "the turned segment and the grid");
        b.pick(to).unwrap();
        let l = b.layout();
        let now = l.point(l.node_of(spot).unwrap());
        let base = l.point(bm::ends(&l, 0).unwrap().1);
        assert!(((now - base).angle() - 90.0).abs() < 1e-6, "snapped");
        assert!((now.distance(base) - length).abs() < 1e-6, "its length");
        let on_page = bb::point_on_page(b.doc(), b.page, spot).unwrap();
        assert!(on_page.approx_eq(now), "the page follows");
        // The command goes on with the next segment, without the grid.
        assert_eq!(b.s.tools.active, Tool::Harness(BoardTool::MOVE_SEGMENT));
        b.undo();
        let l = b.layout();
        assert!(l.point(l.node_of(spot).unwrap()).approx_eq(far));
        let on_page = bb::point_on_page(b.doc(), b.page, spot).unwrap();
        assert!(on_page.approx_eq(far), "one step back brings the page back");
    }

    #[test]
    fn a_nail_catches_at_its_offset_and_goes_with_the_segment() {
        // HDOC-030 AC: offset 10 stays 10 after moving the segment.
        let mut b = Board::new();
        let (spot, far, _) = b.segment();
        b.s.board_options.nail_offset = 10.0;
        let size = bb::NAIL_SIZE;
        let place = bb::nail_places(b.doc(), b.page, spot, 10.0, size).unwrap()[0];
        // Near the right place the nail jumps to it.
        b.run(BoardTool::Nail { on: None }, &[far, place + pt(1.0, 1.0)]);
        let nail = |b: &Board| {
            b.doc()
                .children(b.page)
                .find(|e| bb::is_nail(e))
                .and_then(seized_core::graphics::shape_of)
                .map(|s| s.bounds())
                .map(|r| middle(r.min, r.max))
                .unwrap()
        };
        assert!(nail(&b).approx_eq(place), "{:?} {place:?}", nail(&b));
        let gap = place.distance(far);
        let (_, far, near) = b.segment();
        b.run(
            BoardTool::MOVE_SEGMENT,
            &[middle(far, near), near.polar(50.0, 90.0)],
        );
        let at = bb::point_on_page(b.doc(), b.page, spot).unwrap();
        assert!((nail(&b).distance(at) - gap).abs() < 1e-6);
        // Away from the right place it stands where the mouse is.
        let free = at + pt(33.0, 21.0);
        b.run(BoardTool::Nail { on: None }, &[at, free]);
        let all: Vec<Point> = b
            .doc()
            .children(b.page)
            .filter(|e| bb::is_nail(e))
            .filter_map(seized_core::graphics::shape_of)
            .map(|s| middle(s.bounds().min, s.bounds().max))
            .collect();
        assert_eq!(all.len(), 2, "several nails at one point");
        assert!(all.iter().any(|p| p.approx_eq(free)));
    }

    #[test]
    fn a_stretch_is_shrunk_by_pointing_on_the_gap_grid() {
        // HDOC-046 with HDOC-010: two points, then how long the stretch is drawn.
        let mut b = Board::new();
        let (spot, far, near) = b.segment();
        let l = b.layout();
        let other = l.spots(bm::ends(&l, 0).unwrap().1)[0];
        let length = far.distance(near);
        let step = bl::gap_step(b.board(), length);
        let want = near + unit(far - near) * (length * 0.6 + step / 5.0);
        b.run(BoardTool::Shrink { a: None, b: None }, &[near, far, want]);
        let all = bs::Adjust::of(b.board()).shrinks;
        let s = all.first().expect("shrunk");
        assert_eq!((s.a, s.b), (other, spot));
        let steps = s.shrinking / step;
        assert!((steps - steps.round()).abs() < 1e-6, "on the grid: {steps}");
        let l = b.layout();
        let (n, f) = (l.node_of(other).unwrap(), l.node_of(spot).unwrap());
        assert!((l.point(n).distance(l.point(f)) - (length - s.shrinking)).abs() < 1e-6);
        // Pointing at its full length takes the gap away.
        let (from, to) = (l.point(n), l.point(f));
        let full = from + unit(to - from) * length;
        b.run(BoardTool::Shrink { a: None, b: None }, &[from, to, full]);
        assert!(bs::Adjust::of(b.board()).shrinks.is_empty());
    }

    #[test]
    fn points_fans_dimensions_and_annotations_are_picked_on_the_page() {
        // HDOC-022, HDOC-030, HDOC-032, HDOC-040.
        let mut b = Board::new();
        let (spot, far, near) = b.segment();
        let on = middle(far, near);
        b.run(BoardTool::UserPoint, &[on + pt(0.5, 0.5)]);
        let user = bp::all(b.doc(), b.id)[0].id;
        let at = bb::point_on_page(b.doc(), b.page, Spot::At(user)).unwrap();
        assert!(at.distance(on) < 1.0, "slid onto the path");
        assert!(b.pick(on + pt(0.0, 400.0)).is_err(), "nothing there");
        b.run(BoardTool::Fan, &[far]);
        assert_eq!(bf::all(b.doc(), b.id).len(), 1);
        assert!(b.pick(far).is_err(), "one for a point");
        let t = BoardTool::Dimension {
            inner: false,
            a: None,
            b: None,
        };
        let d = unit(far - near);
        b.run(t, &[near, far, on + pt(-d.y, d.x) * 25.0]);
        let dims: Vec<f64> = b
            .doc()
            .children(b.page)
            .filter(|e| !e.text(bd::DIM_A_KEY).is_empty())
            .filter_map(|e| e.get(bd::DIM_OFFSET_KEY)?.as_dec())
            .collect();
        assert_eq!(dims.len(), 1);
        assert!((dims[0].abs() - 25.0).abs() < 1e-6, "{dims:?}");
        b.s.board_options.annotation.text = "Tape here".into();
        let text = far + pt(30.0, 30.0);
        b.run(BoardTool::Annotation { at: None, on: None }, &[far, text]);
        let a = Annotation::of(ba::all(b.doc(), b.id)[0]);
        assert_eq!((a.text.as_str(), a.to), ("Tape here", (text.x, text.y)));
        assert_eq!(a.on.map(|s| Spot::parse(&s)), Some(Some(spot)));
    }

    #[test]
    fn dragging_a_harness_with_the_move_command_moves_it_alone() {
        // HDOC-043 AC: the other sub-harness stays; on the page the selection stays too.
        let mut b = Board::new();
        let l = b.layout();
        let part = l.part_of(l.segments[0].a);
        let (_, far, near) = b.segment();
        let by = pt(-40.0, 120.0);
        let on = middle(far, near);
        b.run(BoardTool::MovePart { from: None }, &[on, on + by]);
        let after = b.layout();
        for n in 0..l.nodes.len() {
            let want = if part.contains(&n) {
                l.point(n) + by
            } else {
                l.point(n)
            };
            assert!(after.point(n).approx_eq(want), "{n}");
        }
        // The same with Move of the page editor on a selected line of the harness.
        let line = b
            .doc()
            .children(b.page)
            .find(|e| {
                e.text(seized_core::harness_display::ROLE_KEY) == "bundle"
                    && hb::source_of(e) == Some(after.segments[0].source)
            })
            .map(|e| e.id)
            .unwrap();
        b.s.element_selection.page = Some(b.page);
        b.s.element_selection.ids = [line].into_iter().collect();
        let (spot, far, near) = b.segment();
        let to = near.polar(far.distance(near), 90.0);
        let t = Transform::translate(to - far);
        b.s.transform_elements(b.page, &t, false).unwrap();
        assert_eq!(b.s.element_selection.ids.len(), 1, "its new line");
        assert!(b.doc().get(b.s.element_selection.ids[0]).is_some());
        let now = bb::point_on_page(b.doc(), b.page, spot).unwrap();
        assert!(!now.approx_eq(far));
        assert!((now.distance(near) - far.distance(near)).abs() < 1e-6);
    }
}
