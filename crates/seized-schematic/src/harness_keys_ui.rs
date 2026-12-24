//! The commands the harness windows share, with their keys (T14.23; spec HPRJ-003 to HPRJ-005,
//! HLIB-004): Hide, Move, Zoom to area and the others act in the window worked in, whether
//! that is a 3D document, a harness drawing, or a library part's 2D or 3D window.

use std::rc::Rc;

use seized_core::action::{ActionDef, ActionError, Effect, KeyScope};
use seized_core::command::Change;
use seized_core::graphics::Restack;
use seized_core::harness_board_layers as bl;
use seized_core::harness_board_segments::GridMode as Rotation;
use seized_core::harness_doc as hd;
use seized_core::harness_project_prefs as pp;
use seized_core::harness_window2d::{self as w2, GridMode};
use seized_core::harness_window3d as w3;
use seized_core::harness_workdesk as wd;
use seized_core::object::ObjectId;
use seized_core::value::Value;

use crate::handles3d::Handles;
use crate::harness_board_tools::BoardTool;
use crate::harness_window2d_view_ui::Drag;
use crate::harness_window3d_tools_ui::{Aid, Tool as Tool3d};
use crate::state::AppState;
use crate::tools::Tool;

/// The harness window worked in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    /// A library part's 2D windows.
    Part2d,
    /// A library part's 3D window.
    Part3d,
    /// A workspace, workdesk or cablespace.
    Document,
    /// A nailboard or cable drawing, by its page.
    Drawing(ObjectId),
}

/// Kinds of [`Place`], for the commands that do not go everywhere.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum In {
    Part2d,
    Part3d,
    Document,
    Drawing,
}

impl Place {
    fn kind(self) -> In {
        match self {
            Place::Part2d => In::Part2d,
            Place::Part3d => In::Part3d,
            Place::Document => In::Document,
            Place::Drawing(_) => In::Drawing,
        }
    }
}

type Run = fn(&mut AppState) -> Result<(), String>;

type Repeat = dyn Fn(&mut AppState) -> Result<(), String>;

/// What Space starts again (HPRJ-003): the last command that took clicks, as it was started.
#[derive(Clone)]
pub struct Again(Rc<Repeat>);

impl Again {
    pub fn new(again: impl Fn(&mut AppState) -> Result<(), String> + 'static) -> Again {
        Again(Rc::new(again))
    }
}

impl std::fmt::Debug for Again {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Again")
    }
}

/// What was copied in a library part's window (HLIB-004): the objects, no longer in a part.
#[derive(Debug, Clone)]
pub enum LibraryClip {
    Space(Vec<seized_core::object::Object>),
    Drawing(Vec<seized_core::object::Object>),
}

const NOWHERE: &str = "Open a 3D document, a harness drawing or a library part";

impl AppState {
    /// The harness window worked in: a library part covers the work area; of a drawing and a
    /// 3D document side by side the one with the mouse or the keys counts.
    pub(crate) fn harness_place(&self) -> Result<Place, String> {
        if self.open_window3d_part().is_some() {
            return Ok(Place::Part3d);
        }
        if self.harness_w2d.is_some() {
            return Ok(Place::Part2d);
        }
        let document = self.open_harness_document_id();
        let page = self
            .selected_page
            .filter(|p| self.board_of_page(*p).is_some());
        match page {
            _ if document.is_some() && self.view3d.hovered => Ok(Place::Document),
            Some(p) if self.editor_has_keys() || document.is_none() => Ok(Place::Drawing(p)),
            _ if document.is_some() => Ok(Place::Document),
            _ => Err(NOWHERE.into()),
        }
    }

    /// The environments whose keys work now, the narrowest first (ADR-0169).
    pub(crate) fn key_scopes(&self) -> &'static [KeyScope] {
        if self.harness_window.as_ref().is_some_and(|w| w.hovered) {
            return &[KeyScope::HarnessLibrary];
        }
        if self.harness_structure.as_ref().is_some_and(|t| t.hovered) {
            return &[KeyScope::HarnessStructure];
        }
        match self.harness_place() {
            Ok(Place::Part2d) if self.harness_w2d.as_ref().is_some_and(|w| w.hovered) => {
                &[KeyScope::Harness]
            }
            Ok(Place::Part3d) if self.view3d.hovered => &[
                KeyScope::HarnessPlacing,
                KeyScope::Harness,
                KeyScope::View3d,
            ],
            Ok(Place::Document) if self.view3d.hovered => &[
                KeyScope::HarnessPlacing,
                KeyScope::Harness3d,
                KeyScope::Harness,
                KeyScope::View3d,
            ],
            Ok(Place::Drawing(_)) if !self.view3d.hovered && self.editor_has_keys() => &[
                KeyScope::HarnessPlacing,
                KeyScope::HarnessDrawing,
                KeyScope::Harness,
            ],
            _ if self.view3d.hovered => &[KeyScope::View3d],
            _ => &[],
        }
    }

    /// Whether action `id` keeps its key where the user works: a command of the harness
    /// windows only in those it goes to, so that the key is free for a wider one elsewhere. Of
    /// HPRJ-005's keys a cable-assembly project lacks the single wire's (HPRJ-088).
    pub(crate) fn harness_key_applies(&self, id: &str) -> bool {
        use seized_core::harness_project::Flavour;
        if id == "harness.draw_wire" {
            return self
                .project_doc()
                .map_or(true, |d| Flavour::of(d) != Flavour::CableAssembly);
        }
        if let Some(p) = PLACING.iter().find(|p| p.id == id) {
            return self.key_counts(p.when);
        }
        COMMANDS
            .iter()
            .find(|c| c.id == id)
            .is_none_or(|c| self.harness_place().is_ok_and(|p| c.goes(p)))
    }

    /// Whether a command runs that the keys of `when` are for.
    fn key_counts(&self, when: When) -> bool {
        match when {
            When::Points if self.open_window3d_part().is_some() => self.window3d_takes_points(),
            When::Points => self.harness_waits_for_points(),
            When::Part => self.harness_waits_for_points() && self.harness_placing().is_some(),
            When::Aligning => self.harness_align.is_some(),
            When::Drawing => self.harness_drawing.is_some(),
            When::Segment => matches!(
                self.tools.active,
                Tool::Harness(BoardTool::MoveSegment { .. })
            ),
        }
    }

    /// Puts what the part navigator is told of a command that failed into it.
    fn tell_navigator(&mut self, r: Result<(), String>) -> Result<(), String> {
        if let Some(n) = &mut self.harness_navigator {
            n.message = r.as_ref().err().cloned();
        }
        r
    }

    /// Ends the other commands that take clicks and notes how the one starting now is started
    /// again with Space.
    pub(crate) fn harness_command_anew(
        &mut self,
        again: impl Fn(&mut AppState) -> Result<(), String> + 'static,
    ) {
        self.harness_clicks_anew();
        self.harness_mouse.repeat = Some(Again::new(again));
    }

    /// Space (HPRJ-003): the last command that took clicks once more.
    pub(crate) fn repeat_harness_command(&mut self) -> Result<(), String> {
        match self.harness_mouse.repeat.clone() {
            Some(again) => again.0(self),
            None => Ok(()),
        }
    }

    /// Hide or Show the selection.
    fn hide_in_harness_window(&mut self, hide: bool) -> Result<(), String> {
        match self.harness_place()? {
            Place::Document => self.hide_harness_selection(hide),
            Place::Drawing(page) => {
                let of_page = self.element_selection.page == Some(page);
                let ids: Vec<ObjectId> = self
                    .element_selection
                    .ids
                    .iter()
                    .copied()
                    .filter(|_| of_page)
                    .collect();
                if ids.is_empty() {
                    return Err("Select an object first".into());
                }
                self.set_board_state(&ids, hd::HIDDEN_KEY, hide)
            }
            Place::Part3d => {
                let ids = self.window3d_selection();
                if ids.is_empty() {
                    return Err("Select an object first".into());
                }
                self.show_window3d(&ids, !hide)
            }
            Place::Part2d => {
                let ids = self.window2d_drawn(false)?;
                if ids.is_empty() {
                    return Err("Select an object first".into());
                }
                let w = self.harness_w2d.as_mut().ok_or(NOWHERE)?;
                if hide {
                    w.hidden.extend(ids);
                } else {
                    w.hidden.retain(|id| !ids.contains(id));
                }
                Ok(())
            }
        }
    }

    /// Hide all but selected.
    fn hide_others_in_harness_window(&mut self) -> Result<(), String> {
        match self.harness_place()? {
            Place::Document => self.hide_all_harness_but_selected(),
            Place::Drawing(page) => {
                let board = self.board_of_page(page).ok_or(NOWHERE)?;
                self.board_hide_all_but_selected(board)
            }
            Place::Part3d => {
                let kept = self.window3d_selection();
                let part = self.open_window3d_part().ok_or(NOWHERE)?;
                let doc = self.library_doc()?;
                let kept = w3::with_contents(doc, part, &kept);
                let mut others = w3::with_contents(doc, part, &[part]);
                others.retain(|id| !kept.contains(id));
                self.show_window3d(&others, false)
            }
            Place::Part2d => {
                let kept = self.window2d_drawn(false)?;
                let mut all = self.window2d_drawn(true)?;
                all.retain(|id| !kept.contains(id));
                let w = self.harness_w2d.as_mut().ok_or(NOWHERE)?;
                w.hidden = all.into_iter().collect();
                Ok(())
            }
        }
    }

    /// Show all.
    fn show_all_in_harness_window(&mut self) -> Result<(), String> {
        match self.harness_place()? {
            Place::Document => self.show_all_harness(),
            Place::Drawing(page) => {
                let board = self.board_of_page(page).ok_or(NOWHERE)?;
                self.board_clear_state(board, hd::HIDDEN_KEY)
            }
            Place::Part3d => {
                let part = self.open_window3d_part().ok_or(NOWHERE)?;
                self.show_window3d(&[part], true)
            }
            Place::Part2d => {
                self.harness_w2d.as_mut().ok_or(NOWHERE)?.hidden.clear();
                Ok(())
            }
        }
    }

    /// Shows or hides objects `ids` of the library part's 3D window with what they hold.
    fn show_window3d(&mut self, ids: &[ObjectId], on: bool) -> Result<(), String> {
        let part = self.open_window3d_part().ok_or(NOWHERE)?;
        let doc = self.library_doc()?;
        let cs: Vec<Change> = w3::with_contents(doc, part, ids)
            .iter()
            .filter(|id| doc.get(**id).is_some_and(|o| w3::visible(o) != on))
            .map(|id| Change::set(*id, w3::VISIBLE_KEY, Value::Bool(on)))
            .collect();
        if cs.is_empty() {
            return Ok(());
        }
        self.window3d_commit("Visibility", cs)
    }

    fn select_all_in_harness_window(&mut self) -> Result<(), String> {
        match self.harness_place()? {
            Place::Document => self.select_all_harness(),
            Place::Drawing(page) => {
                self.select_all_elements(page);
                Ok(())
            }
            Place::Part3d => {
                let part = self.open_window3d_part().ok_or(NOWHERE)?;
                let shapes = self.window3d_shapes().ok_or(NOWHERE)?;
                let doc = self.library_doc()?;
                // The outermost groups stand for their members.
                let mut all: Vec<ObjectId> = Vec::new();
                for s in &shapes.all {
                    let top = w3::outermost(doc, part, s.id);
                    if s.id != part
                        && doc.get(s.id).is_some_and(w3::selectable)
                        && !all.contains(&top)
                    {
                        all.push(top);
                    }
                }
                self.harness_w3d.as_mut().ok_or(NOWHERE)?.selection = all;
                Ok(())
            }
            Place::Part2d => {
                self.select_all_window2d();
                Ok(())
            }
        }
    }

    fn zoom_area_in_harness_window(&mut self) -> Result<(), String> {
        match self.harness_place()? {
            Place::Document => self.harness_mouse.zoom_area = !self.harness_mouse.zoom_area,
            Place::Drawing(_) => self.tools.interrupt(Tool::ZoomWindow { first: None }),
            Place::Part3d => {
                let w = self.harness_w3d.as_mut().ok_or(NOWHERE)?;
                w.view.zoom_area = !w.view.zoom_area;
            }
            Place::Part2d => {
                let w = self.harness_w2d.as_mut().ok_or(NOWHERE)?;
                let on = matches!(w.drag, Some(Drag::Zoom(_)));
                w.drag = (!on).then_some(Drag::Zoom(None));
            }
        }
        Ok(())
    }

    /// Move, Rotate and Scale: the handles of `h`, or off again; on a drawing the editor's
    /// command.
    fn handles_in_harness_window(&mut self, h: Handles) -> Result<(), String> {
        let handles = match self.harness_place()? {
            // R turns the part in hand too, while one is placed.
            Place::Document if h == Handles::Rotate && self.key_counts(When::Part) => {
                self.turn_harness_hold();
                return Ok(());
            }
            Place::Document => return self.toggle_harness_handles(h),
            Place::Drawing(_) => {
                self.start_tool(match h {
                    Handles::Move => Tool::Move { base: None },
                    Handles::Rotate => Tool::Rotate { pivot: None },
                    Handles::Scale => Tool::Scale,
                });
                return Ok(());
            }
            Place::Part3d => &mut self.harness_w3d.as_mut().ok_or(NOWHERE)?.view.handles,
            Place::Part2d => &mut self.harness_w2d.as_mut().ok_or(NOWHERE)?.handles,
        };
        *handles = (*handles != Some(h)).then_some(h);
        Ok(())
    }

    fn group_in_harness_window(&mut self) -> Result<(), String> {
        match self.harness_place()? {
            Place::Document => Err("Objects of a 3D document are grouped as a box".into()),
            Place::Drawing(_) => self.group_selection(),
            Place::Part3d => self.group_window3d().map(drop),
            Place::Part2d => self.group_window2d().map(drop),
        }
    }

    fn ungroup_in_harness_window(&mut self) -> Result<(), String> {
        match self.harness_place()? {
            Place::Document => Err("Objects of a 3D document are grouped as a box".into()),
            Place::Drawing(_) => self.ungroup_selection(),
            Place::Part3d => {
                let [g] = self.window3d_selection()[..] else {
                    return Err("Select one group".into());
                };
                self.ungroup_window3d(g)
            }
            Place::Part2d => self.ungroup_window2d(),
        }
    }

    fn restack_in_harness_window(&mut self, how: Restack) -> Result<(), String> {
        match self.harness_place()? {
            Place::Drawing(_) => self.restack_selection(how),
            Place::Part2d => self.restack_window2d(how),
            _ => Err("Only drawings have a front and a back".into()),
        }
    }

    /// Interactive visibility on or off.
    fn toggle_interactive_visibility(&mut self) -> Result<(), String> {
        if let Place::Drawing(page) = self.harness_place()? {
            let board = self.board_of_page(page).ok_or(NOWHERE)?;
            let on = self.board_reveals(page);
            return self.set_board_interactive(board, !on);
        }
        let v = &mut self.harness_panel_mut()?.view;
        v.interactive = !v.interactive;
        Ok(())
    }

    fn toggle_isolation(&mut self) -> Result<(), String> {
        if let Place::Drawing(page) = self.harness_place()? {
            let board = self.board_of_page(page).ok_or(NOWHERE)?;
            return self.toggle_board_isolation(board);
        }
        self.toggle_harness_isolation()
    }

    fn remove_highlight(&mut self, all: bool) -> Result<(), String> {
        if let Place::Drawing(page) = self.harness_place()? {
            if all {
                let board = self.board_of_page(page).ok_or(NOWHERE)?;
                return self.board_clear_state(board, hd::HIGHLIGHTED_KEY);
            }
            let ids: Vec<ObjectId> = self.selected_elements(page).iter().map(|e| e.id).collect();
            return self.set_board_state(&ids, hd::HIGHLIGHTED_KEY, false);
        }
        if all {
            self.remove_harness_highlights()
        } else {
            self.highlight_harness_selection(false, None)
        }
    }

    /// Keeps `clip` for Paste. The system clipboard takes a word for it: with nothing there the
    /// platform reports no Ctrl+V.
    pub(crate) fn put_library_clip(&mut self, clip: LibraryClip) -> Result<(), String> {
        let n = match &clip {
            LibraryClip::Space(v) | LibraryClip::Drawing(v) => v.len(),
        };
        self.system_clipboard
            .set_text(&format!("{n} library objects"))?;
        self.library_clip = Some(clip);
        Ok(())
    }

    /// Copy in the library part's window that is open, or with `cut` Cut.
    pub(crate) fn copy_library_objects(&mut self, cut: bool) -> Result<(), String> {
        if self.open_window3d_part().is_some() {
            let ids = self.window3d_selection();
            let clip = w3::copy(self.library_doc()?, &ids)?;
            self.put_library_clip(LibraryClip::Space(clip))?;
            return if cut {
                self.delete_window3d_selection()
            } else {
                Ok(())
            };
        }
        self.copy_window2d()?;
        if cut {
            self.delete_window2d()?;
        }
        Ok(())
    }

    /// Paste into the library part's window that is open.
    pub(crate) fn paste_library_objects(&mut self) -> Result<(), String> {
        let Some(part) = self.open_window3d_part() else {
            return self.paste_window2d();
        };
        let Some(LibraryClip::Space(clip)) = &self.library_clip else {
            return Err("Copy objects of a 3D window first".into());
        };
        let (made, changes) = w3::paste(self.library_doc()?, part, clip);
        self.window3d_commit("Paste", changes)?;
        let w = self.harness_w3d.as_mut().ok_or(NOWHERE)?;
        w.selection = made;
        // A copy lies on what it was copied from: to be moved off it.
        w.view.handles = Some(Handles::Move);
        Ok(())
    }

    /// Starts `t` on the drawing worked in.
    fn start_on_drawing(&mut self, t: BoardTool) -> Result<(), String> {
        let Place::Drawing(page) = self.harness_place()? else {
            return Err("Open a nailboard or cable drawing".into());
        };
        self.harness_nailboard = self.board_of_page(page);
        self.start_board_tool(t)
    }

    /// Move wire harness segment: on a nailboard, or a path's on a workdesk.
    fn start_move_segment(&mut self) -> Result<(), String> {
        if self.harness_place()? == Place::Document {
            return self.start_harness_bend();
        }
        self.start_on_drawing(BoardTool::MOVE_SEGMENT)
    }

    /// The base point of Move segment (HPRJ-004): the segment's other end from now on.
    pub(crate) fn swap_segment_base(&mut self) {
        if let Tool::Harness(BoardTool::MoveSegment { about_far, .. }) = &mut self.tools.active {
            *about_far = !*about_far;
        }
    }

    /// How points are taken from now on (HPRJ-004, HPRJ-005, HLIB-059): on the grid of a 2D
    /// window, a drawing or a workdesk. While a segment is moved, that is the grid of its
    /// angles.
    fn set_drawing_aid(&mut self, m: GridMode) -> Result<(), String> {
        let (shown, snaps) = (m.shows_grid(), m.snaps_to_grid());
        match self.harness_place()? {
            Place::Part2d => {
                let window = self.harness_w2d.as_ref().ok_or(NOWHERE)?.window;
                let v = Value::Text(m.key().into());
                self.set_window2d(window, w2::GRID_MODE_KEY, v)
            }
            Place::Drawing(page) => {
                let moves = matches!(
                    self.tools.active,
                    Tool::Harness(BoardTool::MoveSegment { .. })
                );
                if moves {
                    let board = self.board_of_page(page).ok_or(NOWHERE)?;
                    let m = match (shown, snaps) {
                        (true, true) => Rotation::Visible,
                        (true, false) => Rotation::FreeGrid,
                        (false, true) => Rotation::Invisible,
                        (false, false) => Rotation::Free,
                    };
                    let v = Value::Text(m.label().into());
                    let c = Change::set(board, bl::ROTATION_MODE_KEY, v);
                    return self.harness_project_commit("Rotation grid", vec![c]);
                }
                if !snaps && !shown {
                    self.canvas.snap_objects = m == GridMode::KeyPoints;
                }
                self.set_board_grid(
                    page,
                    &[(bl::GLOBAL_GRID_KEY, shown), (bl::GLOBAL_SNAP_KEY, snaps)],
                )
            }
            Place::Document => {
                let document = self.required_harness_document()?;
                if !wd::is_workdesk(self.project_doc()?, document) {
                    return Err("Only a workdesk has a grid".into());
                }
                self.set_setting(pp::GRID_SHOW_SETTING, Value::Bool(shown))?;
                self.set_setting(pp::GRID_SNAP_SETTING, Value::Bool(snaps))
            }
            Place::Part3d => Err("Only a workdesk has a grid".into()),
        }
    }

    /// What the next points are taken on: in a 3D document each aid is on or off, in a
    /// library part's window one of them counts.
    fn aim_in_harness_window(&mut self, aid: Aid) -> Result<(), String> {
        if self.harness_place()? == Place::Part3d {
            let t = &mut self.harness_w3d.as_mut().ok_or(NOWHERE)?.tools;
            t.aid = aid;
            t.constraint = None;
            return Ok(());
        }
        let aids = &mut self.harness_mouse.aids;
        let on = match aid {
            Aid::Surface => &mut aids.surface,
            Aid::Free => &mut aids.free,
            Aid::KeyPoint => &mut aids.key_point,
            _ => return Err("Only a library part's window has planes to choose".into()),
        };
        *on = !*on;
        Ok(())
    }

    /// Place control point.
    fn start_control_point(&mut self) -> Result<(), String> {
        if self.harness_place()? == Place::Part3d {
            let w = self.harness_w3d.as_mut().ok_or(NOWHERE)?;
            w.tools.tool = Tool3d::ControlPoint;
            return Ok(());
        }
        let id = self.selection3d.first().copied();
        let doc = self.project_doc()?;
        let path = id
            .filter(|id| doc.get(*id).is_some_and(|o| o.class == hd::PATH_CLASS))
            .ok_or("Select a path first")?;
        self.harness_add_point = Some(path);
        Ok(())
    }

    /// Add a 2D window to the library part worked on.
    fn add_part_window2d(&mut self) -> Result<(), String> {
        if let Some(part) = self.open_window3d_part() {
            self.add_window2d(part)?;
            return self.open_part_window2d(part);
        }
        let part = self.harness_w2d.as_ref().ok_or(NOWHERE)?.part;
        self.add_window2d(part).map(drop)
    }

    /// Save, and with `all` Save all (HPRJ-003, HLIB-004). What is changed is stored at once;
    /// what waits to be saved are the harness library's drafts, checked first. Those not
    /// savable are shown with what is wrong with them.
    pub(crate) fn save_harness_drafts(&mut self, all: bool) -> Result<(), String> {
        let mut ids = self.harness_drafts();
        if !all {
            let open = self.open_window3d_part().or_else(|| {
                let w2d = self.harness_w2d.as_ref().map(|w| w.part);
                w2d.or_else(|| self.harness_window.as_ref()?.part)
            });
            if let Some(part) = open {
                ids.retain(|id| *id == part);
            }
        }
        if ids.is_empty() {
            let text = "Everything is saved: changes are stored as they are made";
            self.status = self.i18n.tr(text).to_string();
            return Ok(());
        }
        let refused = self.save_harness_parts(&ids, false)?;
        self.status = format!(
            "{}: {}",
            self.i18n.tr("Parts saved"),
            ids.len() - refused.len()
        );
        if !refused.is_empty() {
            let w = self.harness_window.get_or_insert_with(Default::default);
            w.behind = false;
            w.saving = Some(refused.into_iter().map(|(id, _)| id).collect());
            w.closing = None;
        }
        Ok(())
    }
}

/// A command of the harness windows.
struct Command {
    id: &'static str,
    label: &'static str,
    text: &'static str,
    key: &'static str,
    /// The windows it goes to.
    places: &'static [In],
    /// Whether it changes the project or the library; else only the view and the tools.
    edits: bool,
    run: Run,
}

impl Command {
    fn goes(&self, p: Place) -> bool {
        self.places.contains(&p.kind())
    }
}

/// The commands whose keys count only while another one runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum When {
    /// One that waits for points in space.
    Points,
    /// A part is in hand.
    Part,
    Aligning,
    /// A path is drawn.
    Drawing,
    /// A segment of a drawing is moved.
    Segment,
}

struct Placing {
    id: &'static str,
    label: &'static str,
    text: &'static str,
    key: &'static str,
    when: When,
    run: Run,
}

const PLACING: &[Placing] = &[
    Placing {
        id: "harness.lock_x",
        label: "Lock axis X",
        text: "Hold the next points to axis X, or let go again",
        key: "X",
        when: When::Points,
        run: |s| {
            s.lock_harness_axis(0, false);
            Ok(())
        },
    },
    Placing {
        id: "harness.lock_y",
        label: "Lock axis Y",
        text: "Hold the next points to axis Y, or let go again",
        key: "Y",
        when: When::Points,
        run: |s| {
            s.lock_harness_axis(1, false);
            Ok(())
        },
    },
    Placing {
        id: "harness.lock_z",
        label: "Lock axis Z",
        text: "Hold the next points to axis Z, or let go again",
        key: "Z",
        when: When::Points,
        run: |s| {
            s.lock_harness_axis(2, false);
            Ok(())
        },
    },
    Placing {
        id: "harness.lock_yz",
        label: "Lock YZ plane",
        text: "Hold the next points to the YZ plane, or let go again",
        key: "Shift+X",
        when: When::Points,
        run: |s| {
            s.lock_harness_axis(0, true);
            Ok(())
        },
    },
    Placing {
        id: "harness.lock_xz",
        label: "Lock XZ plane",
        text: "Hold the next points to the XZ plane, or let go again",
        key: "Shift+Y",
        when: When::Points,
        run: |s| {
            s.lock_harness_axis(1, true);
            Ok(())
        },
    },
    Placing {
        id: "harness.lock_xy",
        label: "Lock XY plane",
        text: "Hold the next points to the XY plane, or let go again",
        key: "Shift+Z",
        when: When::Points,
        run: |s| {
            s.lock_harness_axis(2, true);
            Ok(())
        },
    },
    Placing {
        id: "harness.turn_placed",
        label: "Rotate while placing",
        text: "Turn the part in hand by the angle of the part navigator",
        key: "T",
        when: When::Part,
        run: |s| {
            s.turn_harness_hold();
            Ok(())
        },
    },
    Placing {
        id: "harness.switch_system",
        label: "Switch coordinate system",
        text: "Hold the part in hand by its next coordinate system",
        key: "G",
        when: When::Part,
        run: |s| {
            let r = s.next_harness_base();
            s.tell_navigator(r)
        },
    },
    Placing {
        id: "harness.next_mounting_point",
        label: "Next mounting point",
        text: "Put the part in hand on the next mounting point",
        key: "ArrowRight",
        when: When::Part,
        run: |s| {
            let r = s.cycle_harness_mount(false);
            s.tell_navigator(r)
        },
    },
    Placing {
        id: "harness.previous_mounting_point",
        label: "Previous mounting point",
        text: "Put the part in hand on the previous mounting point",
        key: "ArrowLeft",
        when: When::Part,
        run: |s| {
            let r = s.cycle_harness_mount(true);
            s.tell_navigator(r)
        },
    },
    Placing {
        id: "harness.reverse_alignment",
        label: "Reverse reference direction",
        text: "Align the other way round",
        key: "N",
        when: When::Aligning,
        run: |s| {
            s.flip_harness_align();
            Ok(())
        },
    },
    Placing {
        id: "harness.remove_last_point",
        label: "Remove last control point",
        text: "Take back the last point of the path being drawn",
        key: "Backspace",
        when: When::Drawing,
        run: |s| {
            if let Some(d) = &mut s.harness_drawing {
                d.backspace();
            }
            Ok(())
        },
    },
    Placing {
        id: "harness.segment_base",
        label: "Set base point",
        text: "Move the segment about its other end",
        key: "A",
        when: When::Segment,
        run: |s| {
            s.swap_segment_base();
            Ok(())
        },
    },
];

const ALL: &[In] = &[In::Document, In::Drawing, In::Part2d, In::Part3d];
const PROJECT: &[In] = &[In::Document, In::Drawing];
const FLAT: &[In] = &[In::Drawing, In::Part2d];
const GRID: &[In] = &[In::Document, In::Drawing, In::Part2d];
const GROUPS: &[In] = &[In::Drawing, In::Part2d, In::Part3d];
const SPACE: &[In] = &[In::Document, In::Part3d];
const LIBRARY: &[In] = &[In::Part2d, In::Part3d];

const COMMANDS: &[Command] = &[
    Command {
        id: "harness.hide",
        label: "Hide",
        text: "Hide the selected objects of the open harness document, drawing or library part",
        key: "H",
        places: ALL,
        edits: true,
        run: |s| s.hide_in_harness_window(true),
    },
    Command {
        id: "harness.show",
        label: "Show",
        text: "Show the selected objects of the open harness document, drawing or library part",
        key: "S",
        places: ALL,
        edits: true,
        run: |s| s.hide_in_harness_window(false),
    },
    Command {
        id: "harness.hide_others",
        label: "Hide all but selected",
        text: "Hide every object of the open harness document, drawing or library part but the selected ones",
        key: "Ctrl+H",
        places: ALL,
        edits: true,
        run: AppState::hide_others_in_harness_window,
    },
    Command {
        id: "harness.show_all",
        label: "Show all",
        text: "Show every object of the open harness document, drawing or library part",
        key: "Alt+H",
        places: ALL,
        edits: true,
        run: AppState::show_all_in_harness_window,
    },
    Command {
        id: "harness.remove_highlight",
        label: "Remove permanent highlight",
        text: "Take the highlight off the selected objects of the open harness document or drawing",
        key: "Shift+P",
        places: PROJECT,
        edits: true,
        run: |s| s.remove_highlight(false),
    },
    Command {
        id: "harness.remove_highlights",
        label: "Remove all permanent highlights",
        text: "Take the highlight off every object of the open harness document or drawing",
        key: "Ctrl+Shift+P",
        places: PROJECT,
        edits: true,
        run: |s| s.remove_highlight(true),
    },
    Command {
        id: "harness.group",
        label: "Create group",
        text: "Group the selected objects of a library part or a harness drawing",
        key: "Ctrl+G",
        places: GROUPS,
        edits: true,
        run: AppState::group_in_harness_window,
    },
    Command {
        id: "harness.ungroup",
        label: "Delete group",
        text: "Dissolve the selected group of a library part or a harness drawing",
        key: "Ctrl+Shift+G",
        places: GROUPS,
        edits: true,
        run: AppState::ungroup_in_harness_window,
    },
    Command {
        id: "harness.forward",
        label: "Bring forward",
        text: "Move the selected elements in front of the next one",
        key: "Ctrl+Plus",
        places: FLAT,
        edits: true,
        run: |s| s.restack_in_harness_window(Restack::Forward),
    },
    Command {
        id: "harness.to_front",
        label: "Bring to front",
        text: "Move the selected elements in front of all others",
        key: "Ctrl+Alt+Plus",
        places: FLAT,
        edits: true,
        run: |s| s.restack_in_harness_window(Restack::Front),
    },
    Command {
        id: "harness.backward",
        label: "Send backward",
        text: "Move the selected elements behind the next one",
        key: "Ctrl+Minus",
        places: FLAT,
        edits: true,
        run: |s| s.restack_in_harness_window(Restack::Backward),
    },
    Command {
        id: "harness.to_back",
        label: "Send to back",
        text: "Move the selected elements behind all others",
        key: "Ctrl+Alt+Minus",
        places: FLAT,
        edits: true,
        run: |s| s.restack_in_harness_window(Restack::Back),
    },
    Command {
        id: "harness.free_drawing",
        label: "Free drawing",
        text: "Neither show the grid nor draw points to it",
        key: "Alt+F",
        places: GRID,
        edits: true,
        run: |s| s.set_drawing_aid(GridMode::Free),
    },
    Command {
        id: "harness.free_grid",
        label: "Free grid",
        text: "Show the grid without drawing points to it",
        key: "Alt+V",
        places: GRID,
        edits: true,
        run: |s| s.set_drawing_aid(GridMode::FreeGrid),
    },
    Command {
        id: "harness.visible_grid",
        label: "Visible grid",
        text: "Show the grid and draw points to it",
        key: "Alt+B",
        places: GRID,
        edits: true,
        run: |s| s.set_drawing_aid(GridMode::VisibleGrid),
    },
    Command {
        id: "harness.invisible_grid",
        label: "Invisible grid",
        text: "Draw points to the grid without showing it",
        key: "Alt+C",
        places: GRID,
        edits: true,
        run: |s| s.set_drawing_aid(GridMode::InvisibleGrid),
    },
    Command {
        id: "harness.key_points",
        label: "Key points",
        text: "Draw points to the key points of other objects, without the grid",
        key: "Alt+K",
        places: FLAT,
        edits: true,
        run: |s| s.set_drawing_aid(GridMode::KeyPoints),
    },
    Command {
        id: "harness.add_window2d",
        label: "Add 2D window",
        text: "Add a 2D window to the open library part",
        key: "Ctrl+F2",
        places: LIBRARY,
        edits: true,
        run: AppState::add_part_window2d,
    },
    Command {
        id: "harness.remove_window2d",
        label: "Remove 2D window",
        text: "Remove the 2D window shown from its library part",
        key: "Ctrl+Shift+F2",
        places: &[In::Part2d],
        edits: true,
        run: AppState::remove_window2d,
    },
    Command {
        id: "harness.interactive_visibility",
        label: "Interactive visibility",
        text: "Show hidden objects see-through and hide or show them with a click",
        key: "A",
        places: PROJECT,
        edits: false,
        run: AppState::toggle_interactive_visibility,
    },
    Command {
        id: "harness.isolate",
        label: "Isolation mode",
        text: "Draw only the selected objects, or all again",
        key: "Ctrl+I",
        places: PROJECT,
        edits: false,
        run: AppState::toggle_isolation,
    },
    Command {
        id: "harness.select_all",
        label: "Select all",
        text: "Select every object drawn in the open harness document, drawing or library part",
        key: "Ctrl+A",
        places: ALL,
        edits: false,
        run: AppState::select_all_in_harness_window,
    },
    Command {
        id: "harness.zoom_area",
        label: "Zoom to area",
        text: "Zoom to the frame drawn next",
        key: "Z",
        places: ALL,
        edits: false,
        run: AppState::zoom_area_in_harness_window,
    },
    Command {
        id: "harness.move",
        label: "Move",
        text: "Move the selection",
        key: "M",
        places: ALL,
        edits: false,
        run: |s| s.handles_in_harness_window(Handles::Move),
    },
    Command {
        id: "harness.rotate",
        label: "Rotate",
        text: "Turn the selection",
        key: "R",
        places: ALL,
        edits: false,
        run: |s| s.handles_in_harness_window(Handles::Rotate),
    },
    Command {
        id: "harness.scale",
        label: "Scale",
        text: "Scale the selection; in a 3D document an imported model",
        key: "Ctrl+Alt+S",
        places: ALL,
        edits: false,
        run: |s| s.handles_in_harness_window(Handles::Scale),
    },
    Command {
        id: "harness.move_segment",
        label: "Move wire harness segment",
        text: "Turn a segment of a nailboard, or of a path on a workdesk, about its base point",
        key: "Alt+M",
        places: PROJECT,
        edits: false,
        run: AppState::start_move_segment,
    },
    Command {
        id: "harness.add_gap",
        label: "Add gap",
        text: "Draw a stretch of a nailboard shorter than it is",
        key: "Ctrl+L",
        places: &[In::Drawing],
        edits: false,
        run: |s| s.start_on_drawing(BoardTool::Shrink { a: None, b: None }),
    },
    Command {
        id: "harness.control_point",
        label: "Place control point",
        text: "Add a control point to a path where the next click aims",
        key: ".",
        places: SPACE,
        edits: false,
        run: AppState::start_control_point,
    },
    Command {
        id: "harness.aim_surface",
        label: "On surfaces",
        text: "Whether points are taken on the surfaces of parts",
        key: "L",
        places: SPACE,
        edits: false,
        run: |s| s.aim_in_harness_window(Aid::Surface),
    },
    Command {
        id: "harness.aim_free",
        label: "In free space",
        text: "Whether points are taken in free space",
        key: "J",
        places: SPACE,
        edits: false,
        run: |s| s.aim_in_harness_window(Aid::Free),
    },
    Command {
        id: "harness.aim_key_point",
        label: "On key points",
        text: "Whether points are taken on pins, mounting points and other key points",
        key: "K",
        places: SPACE,
        edits: false,
        run: |s| s.aim_in_harness_window(Aid::KeyPoint),
    },
    Command {
        id: "harness.aim_plane",
        label: "On a plane",
        text: "Points are taken in the auxiliary plane clicked next",
        key: "P",
        places: &[In::Part3d],
        edits: false,
        run: |s| s.aim_in_harness_window(Aid::Plane),
    },
];

/// Registers the commands with their keys.
pub fn register(r: &mut seized_core::action::ActionRegistry<AppState>) {
    for c in COMMANDS {
        let d = ActionDef::new(c.id, c.label, c.text)
            .shortcut(Some(c.key))
            .scope(KeyScope::Harness);
        let d = if c.edits {
            d.effect(Effect::Edit)
        } else {
            d.ui_only()
        };
        let run = c.run;
        r.register(d, move |s: &mut AppState, _| {
            run(s).map_err(ActionError::Failed)
        });
        r.enabled_when(c.id, |s| s.harness_place().is_ok_and(|p| c.goes(p)));
    }
    for p in PLACING {
        let run = p.run;
        r.register(
            ActionDef::new(p.id, p.label, p.text)
                .shortcut(Some(p.key))
                .scope(KeyScope::HarnessPlacing)
                .ui_only(),
            move |s: &mut AppState, _| run(s).map_err(ActionError::Failed),
        );
        r.enabled_when(p.id, |s| s.key_counts(p.when));
    }
    for (id, label, text, key, all) in [
        (
            "harness.save",
            "Save",
            "Save the open part of the harness library; projects are stored as they are changed",
            "Ctrl+S",
            false,
        ),
        (
            "harness.save_all",
            "Save all",
            "Save every changed part of the harness library; projects are stored as they are changed",
            "Ctrl+Shift+S",
            true,
        ),
    ] {
        r.register(
            ActionDef::new(id, label, text)
                .shortcut(Some(key))
                .effect(Effect::Edit),
            move |s: &mut AppState, _| s.save_harness_drafts(all).map_err(ActionError::Failed),
        );
    }
    // Over the library window.
    let library = |id, label, text, key| {
        ActionDef::new(id, label, text)
            .shortcut(Some(key))
            .scope(KeyScope::HarnessLibrary)
    };
    r.register(
        library(
            "harness.library_new_part",
            "New part",
            "Create a part in the category chosen in the harness library",
            "Ctrl+N",
        )
        .ui_only(),
        |s: &mut AppState, _| {
            let category = s.harness_window.as_ref().and_then(|w| w.category.clone());
            s.harness_dialog = Some(crate::harness_library_window_ui::new_part(
                &s.harness_categories(),
                category.as_deref(),
            ));
            Ok(())
        },
    );
    r.register(
        library(
            "harness.library_reload",
            "Reload categories",
            "Show what others changed in the harness library and file parts without a category",
            "F5",
        )
        .effect(Effect::Edit),
        |s: &mut AppState, _| s.reload_harness_categories().map_err(ActionError::Failed),
    );
    for id in ["harness.library_new_part", "harness.library_reload"] {
        r.enabled_when(id, |s| s.harness_library.is_some());
    }
}
