//! Back and forward through views (T2.5; spec GED-007): every zoom change and every change of
//! the current page is a step; Back shows the view before it, Forward the one after.

use eframe::egui::Vec2;
use seized_core::object::ObjectId;

use crate::state::AppState;

/// How many steps are kept each way.
const LIMIT: usize = 100;

/// A view: the page and how it is shown.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct View {
    pub page: ObjectId,
    pub zoom: f32,
    pub pan: Vec2,
}

/// The views before and after the current one.
#[derive(Debug, Default, Clone)]
pub struct ViewHistory {
    back: Vec<View>,
    forward: Vec<View>,
}

impl ViewHistory {
    /// The view changes; `before` is the view it leaves. Views ahead are dropped.
    pub fn record(&mut self, before: View) {
        if self.back.last() == Some(&before) {
            return;
        }
        self.back.push(before);
        if self.back.len() > LIMIT {
            self.back.remove(0);
        }
        self.forward.clear();
    }

    /// The view to go back to from `current`, which Forward then returns to.
    pub fn back(&mut self, current: View) -> Option<View> {
        let to = self.back.pop()?;
        self.forward.push(current);
        Some(to)
    }

    /// The view to go forward to from `current`.
    pub fn forward(&mut self, current: View) -> Option<View> {
        let to = self.forward.pop()?;
        self.back.push(current);
        Some(to)
    }

    pub fn can_back(&self) -> bool {
        !self.back.is_empty()
    }

    pub fn can_forward(&self) -> bool {
        !self.forward.is_empty()
    }

    /// Views of pages that are gone are left out.
    pub fn retain(&mut self, keep: impl Fn(ObjectId) -> bool) {
        self.back.retain(|v| keep(v.page));
        self.forward.retain(|v| keep(v.page));
    }
}

impl AppState {
    /// The current page as it is shown.
    pub fn current_view(&self) -> Option<View> {
        Some(View {
            page: self.selected_page?,
            zoom: self.canvas.zoom,
            pan: self.canvas.pan,
        })
    }

    /// Back (`back`) or Forward one view (GED-007).
    pub fn step_view(&mut self, back: bool) -> Result<(), String> {
        let current = self.current_view().ok_or("no page is open")?;
        let pages: Vec<ObjectId> = self
            .session()
            .map(|s| {
                s.doc
                    .of_class(seized_core::props::class::PAGE)
                    .map(|o| o.id)
                    .collect()
            })
            .unwrap_or_default();
        self.views.retain(|id| pages.contains(&id));
        let to = if back {
            self.views.back(current)
        } else {
            self.views.forward(current)
        }
        .ok_or(if back {
            "no earlier view"
        } else {
            "no later view"
        })?;
        if to.page != current.page {
            // The page change is this step, not a new one.
            let views = std::mem::take(&mut self.views);
            self.open_page(to.page);
            crate::panels::sync_canvas(self);
            self.views = views;
        }
        self.canvas.set_view(to.zoom, to.pan);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn view(page: ObjectId, zoom: f32) -> View {
        View {
            page,
            zoom,
            pan: Vec2::ZERO,
        }
    }

    #[test]
    fn back_and_forward_step_through_the_views_in_order() {
        let (p, q) = (ObjectId::new(), ObjectId::new());
        let mut h = ViewHistory::default();
        h.record(view(p, 1.0));
        h.record(view(p, 2.0));
        h.record(view(q, 2.0));
        let now = view(q, 3.0);
        assert_eq!(h.back(now), Some(view(q, 2.0)));
        assert_eq!(h.back(view(q, 2.0)), Some(view(p, 2.0)));
        assert_eq!(h.forward(view(p, 2.0)), Some(view(q, 2.0)));
        assert_eq!(h.forward(view(q, 2.0)), Some(now));
        assert!(!h.can_forward());
        h.back(now);
        h.record(view(q, 2.0));
        assert!(!h.can_forward(), "a new change drops the views ahead");
        h.retain(|id| id != p);
        assert_eq!(h.back(view(q, 5.0)), Some(view(q, 2.0)));
        assert_eq!(
            h.back(view(q, 2.0)),
            None,
            "views of deleted pages are dropped"
        );
    }
}
