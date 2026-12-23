//! Flyouts (T2.22; spec UI-017): panels pinned to the right, top or bottom margin of the main
//! window. A pinned panel is hidden and stands as a tab in a strip at its margin; pointing
//! at the tab shows it over the work area, leaving both hides it; "Dock" restores docking.

use eframe::egui;

use crate::dock::{self, Side, Tab};
use crate::state::AppState;

/// Width of a flyout at the right margin, height of one at the top or bottom.
const DEPTH: f32 = 340.0;

/// A margin strip with the tabs of its flyouts.
pub struct Strip {
    side: Side,
    rect: egui::Rect,
}

/// The margin strips, laid out before the work area so it makes room for them.
pub fn strips(state: &mut AppState, ui: &mut egui::Ui) -> Vec<Strip> {
    let i = state.i18n.clone();
    let mut out = Vec::new();
    for side in Side::ALL {
        let tabs: Vec<Tab> = state
            .flyouts
            .iter()
            .filter(|(_, s)| *s == side)
            .map(|(t, _)| *t)
            .collect();
        if tabs.is_empty() {
            continue;
        }
        let id = ("flyouts", side.key());
        let panel = match side {
            Side::Right => egui::Panel::right(id),
            Side::Top => egui::Panel::top(id),
            Side::Bottom => egui::Panel::bottom(id),
        }
        .resizable(false);
        let layout = if side == Side::Right {
            egui::Layout::top_down(egui::Align::Min)
        } else {
            egui::Layout::left_to_right(egui::Align::Center)
        };
        let r = panel.show(ui, |ui| {
            ui.with_layout(layout, |ui| {
                for tab in tabs {
                    let open = state.flyout_open == Some(tab);
                    let resp = ui
                        .selectable_label(open, i.tr(tab.title()))
                        .on_hover_cursor(egui::CursorIcon::PointingHand);
                    // Pointing at the tab shows the panel; a click does too (touch).
                    if resp.hovered() || resp.clicked() {
                        state.flyout_open = Some(tab);
                    }
                }
            });
        });
        out.push(Strip {
            side,
            rect: r.response.rect,
        });
    }
    out
}

/// The flyout being shown, over the work area beside its strip; it hides when the pointer
/// leaves the strip and the panel.
pub fn show(state: &mut AppState, ctx: &egui::Context, strips: &[Strip]) {
    let Some(tab) = state.flyout_open else {
        return;
    };
    let side = state
        .flyouts
        .iter()
        .find(|(t, _)| *t == tab)
        .map(|(_, s)| *s);
    let Some(strip) = side.and_then(|s| strips.iter().find(|x| x.side == s)) else {
        state.flyout_open = None;
        return;
    };
    let r = strip.rect;
    let (pos, size) = match strip.side {
        Side::Right => (
            egui::pos2(r.left() - DEPTH, r.top()),
            egui::vec2(DEPTH, r.height()),
        ),
        Side::Top => (r.left_bottom(), egui::vec2(r.width(), DEPTH)),
        Side::Bottom => (
            egui::pos2(r.left(), r.top() - DEPTH),
            egui::vec2(r.width(), DEPTH),
        ),
    };
    let i = state.i18n.clone();
    let mut unpin = false;
    let area = egui::Area::new(egui::Id::unique(("flyout", tab)))
        .order(egui::Order::Foreground)
        .fixed_pos(pos)
        .show(ctx, |ui| {
            egui::Frame::window(ui.style()).show(ui, |ui| {
                let inner = size - egui::vec2(16.0, 16.0);
                ui.set_min_size(inner);
                ui.set_max_size(inner);
                ui.horizontal(|ui| {
                    ui.strong(i.tr(tab.title()));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        unpin = ui
                            .button(i.tr("Dock"))
                            .on_hover_text(i.tr("Dock the panel again"))
                            .clicked();
                    });
                });
                ui.separator();
                crate::panels::show(state, ui, tab);
            });
        });
    if unpin {
        dock::unpin(&mut state.dock, &mut state.flyouts, tab);
        state.flyout_open = None;
        ctx.request_repaint();
        return;
    }
    // Leaving hides it, unless a button is held or a list of the panel is open. One a
    // command opened stays until the pointer has been over it, or Esc.
    let inside = ctx
        .pointer_hover_pos()
        .is_some_and(|p| area.response.rect.contains(p) || strip.rect.contains(p));
    if inside {
        state.flyout_held = false;
    }
    if state.flyout_held && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        state.flyout_held = false;
        state.flyout_open = None;
        return;
    }
    if !inside
        && !state.flyout_held
        && !ctx.input(|i| i.pointer.any_down())
        && !egui::Popup::is_any_open(ctx)
    {
        state.flyout_open = None;
    }
}
