//! Layout spaces in 3D windows of their own (P3D-004: Open in new window). Every window has
//! its view; the one worked in is `AppState::view3d`, which all 3D commands use, and the
//! others wait in `AppState::views3d`. A click into a window makes it the one worked in.

use eframe::egui;
use seized_core::layout_space;
use seized_core::object::ObjectId;
use seized_core::placement3d;

use crate::dock::Tab;
use crate::state::AppState;

/// A 3D view: the layout space whose window it is, or none for the 3D view of the workspace.
pub type Slot = Option<ObjectId>;

impl AppState {
    /// Open in new window (P3D-004): layout space `id` in a 3D window of its own, or the
    /// window it has already.
    pub fn open_layout_space_window(&mut self, id: ObjectId) -> Result<(), String> {
        self.session()
            .ok_or("no project is open")?
            .doc
            .get(id)
            .filter(|o| o.class == layout_space::CLASS)
            .ok_or("the layout space no longer exists")?;
        crate::dock::open_window(&mut self.dock, Tab::LayoutSpace(id), crate::dock::LARGE);
        self.activate_view3d(Some(id));
        // PRJ-054: one user at a time changes a layout space.
        self.lock_opened_page(id, "layout space");
        Ok(())
    }

    /// Makes `slot` the 3D view worked in. A running command ends: it belongs to the layout
    /// space it was started in.
    pub fn activate_view3d(&mut self, slot: Slot) {
        if self.active_view3d == slot {
            return;
        }
        self.cancel_tool3d();
        let next = self.take_view3d(slot);
        let last = std::mem::replace(&mut self.view3d, next);
        self.views3d.insert(self.active_view3d, last);
        self.active_view3d = slot;
    }

    /// The waiting view of `slot`, a new one for a window restored with the workspace.
    fn take_view3d(&mut self, slot: Slot) -> crate::viewport3d::Viewport3d {
        let mut view = self.views3d.remove(&slot).unwrap_or_default();
        if let Some(id) = slot
            && view.layout_space != Some(id)
        {
            view.open(id);
        }
        view
    }

    /// The user turned to `slot`: what was selected in another layout space is let go, so
    /// that no command reaches items out of sight.
    fn turn_to_view3d(&mut self, slot: Slot) {
        let before = self.view3d.layout_space;
        self.activate_view3d(slot);
        if self.view3d.layout_space != before {
            self.selection3d.clear();
        }
    }

    /// The tab focused last decides where 3D commands go, however it was focused.
    pub fn follow_focused_view3d(&mut self) {
        if self.focused_view3d == self.focused_tab {
            return;
        }
        self.focused_view3d = self.focused_tab;
        match self.focused_tab {
            Some(Tab::View3d) => self.turn_to_view3d(None),
            Some(Tab::LayoutSpace(id)) => self.turn_to_view3d(Some(id)),
            _ => {}
        }
    }

    /// Closes the windows of layout spaces the current project does not have (any more), and
    /// forgets the views of closed windows.
    pub fn settle_views3d(&mut self) {
        for id in crate::dock::layout_space_tabs(&self.dock) {
            if self.session().is_none_or(|s| s.doc.get(id).is_none())
                && let Some(path) = self.dock.find_tab(&Tab::LayoutSpace(id))
            {
                self.dock.remove_tab(path);
            }
        }
        let open = crate::dock::layout_space_tabs(&self.dock);
        let closed = |slot: &Slot| slot.is_some_and(|id| !open.contains(&id));
        if closed(&self.active_view3d) {
            self.activate_view3d(None);
        }
        self.views3d.retain(|slot, _| !closed(slot));
    }
}

/// The 3D view of `slot`, in its tab.
pub fn show(state: &mut AppState, ui: &mut egui::Ui, slot: Slot) {
    if state.active_view3d == slot {
        crate::tools3d_ui::show(state, ui);
        return;
    }
    // Drawn as if it were the one worked in, but without that one's command, and with what
    // is selected in its own layout space only.
    let view = state.take_view3d(slot);
    let active = std::mem::replace(&mut state.view3d, view);
    let tools = std::mem::take(&mut state.tools3d);
    let selected = std::mem::take(&mut state.selection3d);
    if let Some(s) = state.session() {
        let space = state.view3d.layout_space;
        let here = |id: &ObjectId| {
            let o = s.doc.get(*id);
            o.and_then(|o| placement3d::layout_space_of(&s.doc, o)) == space
        };
        state.selection3d = selected.iter().copied().filter(here).collect();
    }
    let waiting = state.pending_action.is_some();
    let area = ui.max_rect();
    crate::tools3d_ui::show_waiting(state, ui);
    state.tools3d = tools;
    state.selection3d = selected;
    let view = std::mem::replace(&mut state.view3d, active);
    state.views3d.insert(slot, view);
    // Something dragged here from a navigator is dropped into this layout space.
    let turned =
        ui.input(|i| i.pointer.any_pressed()) || egui::DragAndDrop::has_any_payload(ui.ctx());
    if (turned && ui.rect_contains_pointer(area)) || state.pending_action.is_some() != waiting {
        state.turn_to_view3d(slot);
        ui.ctx().request_repaint();
    }
}
