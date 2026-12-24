//! What the configurator's editors share (ECC-027, ECC-030): their pages, one chosen and
//! others pinned beside it; the history of the editors visited; and holding Ctrl+Shift while
//! an editor opens, which leaves out a page that would not come up.

use eframe::egui;

use crate::config_workbench_ui::Ask;
use crate::dock::Tab;
use crate::state::AppState;
use seized_core::object::ObjectId;

/// The pages of one editor. Kept while the workbench is open, so an editor opens again on
/// the page it was closed on.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Pages {
    pub current: usize,
    pub pinned: Vec<usize>,
    /// Drawn since it opened: the keys count only for the first time.
    built: bool,
    skipped: bool,
}

impl Pages {
    /// The page selector; `names` has none for a page not offered.
    pub(crate) fn bar(&mut self, ui: &mut egui::Ui, i: &crate::i18n::I18n, names: &[Option<&str>]) {
        if !self.built {
            self.built = true;
            if ui.input(|x| x.modifiers.command && x.modifiers.shift) {
                *self = Pages {
                    built: true,
                    skipped: true,
                    ..Pages::default()
                };
            }
        }
        let offered = |k: usize| names.get(k).is_some_and(Option::is_some);
        self.pinned.retain(|k| offered(*k));
        if !offered(self.current) {
            self.current = 0;
        }
        for (k, name) in names.iter().enumerate() {
            let Some(name) = name else { continue };
            if ui.selectable_label(self.current == k, i.tr(name)).clicked() {
                self.current = k;
            }
        }
        let mut pin = self.pinned.contains(&self.current);
        if ui
            .toggle_value(&mut pin, i.tr("Pin"))
            .on_hover_text(i.tr("Keep this page in view beside the one chosen"))
            .changed()
        {
            self.pinned.retain(|k| *k != self.current);
            if pin {
                self.pinned.push(self.current);
            }
        }
    }

    /// The pages to draw, in their order: the chosen one and the pinned ones. None while the
    /// editor's opening was skipped; a button then brings the first page.
    pub(crate) fn shown(&mut self, ui: &mut egui::Ui, i: &crate::i18n::I18n) -> Vec<usize> {
        if self.skipped {
            ui.weak(i.tr("Ctrl+Shift was held: the page was left out"));
            if ui.button(i.tr("Show the page")).clicked() {
                self.skipped = false;
            }
            return Vec::new();
        }
        let mut v = self.pinned.clone();
        v.push(self.current);
        v.sort_unstable();
        v.dedup();
        v
    }

    /// Whether more than one page is drawn, which then need headings.
    pub(crate) fn several(&self) -> bool {
        self.pinned.iter().any(|k| *k != self.current)
    }

    /// The editor closed: opening it again counts as a first time.
    pub(crate) fn close(&mut self) {
        self.built = false;
        self.skipped = false;
    }
}

/// The editors in the order they were visited.
#[derive(Debug, Clone, Default)]
pub struct History {
    visited: Vec<ObjectId>,
    at: usize,
    /// The editor that had the focus last: only a change of it counts as a visit.
    focus: Option<ObjectId>,
}

impl History {
    const MOST: usize = 50;

    pub(crate) fn visit(&mut self, id: ObjectId) {
        if self.visited.get(self.at) == Some(&id) {
            return;
        }
        // Going elsewhere from the middle forgets the way forward.
        self.visited.truncate(self.at + 1);
        self.visited.push(id);
        if self.visited.len() > Self::MOST {
            self.visited.remove(0);
        }
        self.at = self.visited.len() - 1;
    }

    /// Records the editor that has the focus now, if it is another than before.
    pub(crate) fn follow(&mut self, focused: Option<ObjectId>) {
        if let Some(id) = focused
            && self.focus != focused
        {
            self.focus = focused;
            self.visit(id);
        }
    }

    /// The editor one step back or on, if there is one.
    fn beside(&self, forward: bool) -> Option<usize> {
        if forward {
            Some(self.at + 1).filter(|k| *k < self.visited.len())
        } else {
            self.at.checked_sub(1)
        }
    }

    /// The editors visited, the latest first, each once.
    fn recent(&self) -> Vec<ObjectId> {
        let mut out: Vec<ObjectId> = Vec::new();
        for id in self.visited.iter().rev() {
            if !out.contains(id) {
                out.push(*id);
            }
        }
        out.truncate(15);
        out
    }

    /// Forgets the objects `gone` says are no more.
    fn prune(&mut self, exists: impl Fn(ObjectId) -> bool) {
        let before = self.visited[..self.at.min(self.visited.len())]
            .iter()
            .filter(|id| exists(**id))
            .count();
        self.visited.retain(|id| exists(*id));
        self.at = before.min(self.visited.len().saturating_sub(1));
    }
}

impl AppState {
    /// Opens the editor one step back, or on again, in the history (ECC-027).
    pub fn step_config_history(&mut self, forward: bool) -> Result<(), String> {
        let w = self.workbench()?;
        let Some(k) = w.history.beside(forward) else {
            return Ok(());
        };
        w.history.at = k;
        // The focus stays as recorded: the editor left may be drawn once more as the focused
        // one, which is no visit.
        let id = w.history.visited[k];
        self.open_config_editor(id)
    }
}

/// Back, forward and the recent editors, for the global toolbar (ECC-027).
pub(crate) fn history_buttons(state: &mut AppState, ui: &mut egui::Ui, asks: &mut Vec<Ask>) {
    let i = state.i18n.clone();
    let focused = match state.focused_tab {
        Some(Tab::ConfigEditor(id)) => Some(id),
        _ => None,
    };
    let Some(w) = state.config_workbench.as_mut() else {
        return;
    };
    let Some(doc) = w.model.as_ref().map(|m| &m.session.doc) else {
        return;
    };
    w.history.prune(|id| doc.get(id).is_some());
    w.history.follow(focused);
    for (sign, label, forward) in [("⏴", "Previous editor", false), ("⏵", "Next editor", true)]
    {
        let r = ui
            .add_enabled(w.history.beside(forward).is_some(), egui::Button::new(sign))
            .on_hover_text(i.tr(label));
        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, i.tr(label)));
        if r.clicked() {
            asks.push(Box::new(move |s: &mut AppState| {
                s.step_config_history(forward)
            }));
        }
    }
    let recent = w.history.recent();
    ui.add_enabled_ui(!recent.is_empty(), |ui| {
        ui.menu_button(i.tr("Recent editors"), |ui| {
            for id in recent {
                let name = seized_core::config_model::absolute_name(doc, id);
                if ui.button(name).clicked() {
                    asks.push(Box::new(move |s: &mut AppState| s.open_config_editor(id)));
                    ui.close();
                }
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_history_goes_back_on_and_forgets_what_is_gone() {
        // ECC-027.
        let [a, b, c] = [ObjectId::new(), ObjectId::new(), ObjectId::new()];
        let mut h = History::default();
        for id in [a, b, b, c] {
            h.visit(id);
        }
        assert_eq!(h.recent(), [c, b, a]);
        h.at = h.beside(false).unwrap();
        assert_eq!(h.visited[h.at], b);
        assert_eq!(h.beside(true), Some(2));
        // The focus still on c, as in the frame the button was pressed in, changes nothing.
        h.focus = Some(c);
        h.follow(Some(c));
        assert_eq!(h.at, 1);
        // Elsewhere from the middle.
        h.follow(Some(a));
        assert_eq!(h.visited, [a, b, a]);
        assert!(h.beside(true).is_none());
        h.prune(|id| id != b);
        assert_eq!(h.visited[h.at], a);
        h.prune(|_| false);
        assert!(h.beside(false).is_none() && h.beside(true).is_none());
    }
}
