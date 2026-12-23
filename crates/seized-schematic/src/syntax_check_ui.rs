//! The DT syntax error dialog (T3.4; spec DEV-069, PDAT-011): shown when identifiers being
//! applied break the project's syntax check. It marks the invalid characters, steps through
//! the violations, and lets the user correct (Cancel), accept (Ignore) or open the settings.

use crate::state::AppState;
use eframe::egui;
use seized_core::device_tag::{SyntaxCheck, Violation};
use seized_core::identifier::Block;

/// The dialog's state.
#[derive(Debug, Clone, PartialEq)]
pub struct SyntaxErrorDialog {
    pub violations: Vec<Violation>,
    pub index: usize,
    /// What the dialog that asked does when the errors are ignored (its OK closes it).
    pub close_after: bool,
}

impl AppState {
    /// Whether identifiers about to be applied may be: true when the check passes or the
    /// user ignored its errors for this apply; otherwise the error dialog opens and the
    /// asking dialog stays (PDAT-011).
    pub fn syntax_gate(&mut self, blocks: &[(Block, String)], close_after: bool) -> bool {
        let check = SyntaxCheck::from_settings(&self.settings);
        let violations = check.check_identifiers(blocks, &self.page_structure.syntax);
        self.syntax_gate_with(violations, close_after)
    }

    /// The gate for violations found otherwise (a device tag's, DEV-068).
    pub fn syntax_gate_with(&mut self, violations: Vec<Violation>, close_after: bool) -> bool {
        if self.syntax_ignored.take().is_some() {
            return true;
        }
        if violations.is_empty() {
            return true;
        }
        self.syntax_error = Some(SyntaxErrorDialog {
            violations,
            index: 0,
            close_after,
        });
        false
    }
}

/// Show the dialog, if one is open.
pub fn show(state: &mut AppState, ctx: &egui::Context) {
    let Some(mut d) = state.syntax_error.take() else {
        return;
    };
    let i = state.i18n.clone();
    let mut keep = true;
    egui::Window::new(i.tr("DT syntax check"))
        .collapsible(false)
        .resizable(false)
        .order(egui::Order::Foreground)
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .show(ctx, |ui| {
            let v = &d.violations[d.index.min(d.violations.len() - 1)];
            ui.label(format!("{}:", i.tr(v.block.label())));
            // The identifier with its invalid characters marked.
            let mut job = egui::text::LayoutJob::default();
            let normal = egui::TextFormat {
                font_id: egui::FontId::monospace(16.0),
                color: ui.visuals().text_color(),
                ..Default::default()
            };
            let bad = egui::TextFormat {
                background: ui.visuals().error_fg_color.gamma_multiply(0.35),
                color: ui.visuals().strong_text_color(),
                ..normal.clone()
            };
            for (k, c) in v.identifier.chars().enumerate() {
                let f = if v.positions.contains(&k) {
                    &bad
                } else {
                    &normal
                };
                job.append(&c.to_string(), 0.0, f.clone());
            }
            ui.label(job);
            for m in &v.messages {
                ui.label(i.tr(m));
            }
            ui.separator();
            ui.horizontal(|ui| {
                let many = d.violations.len() > 1;
                if ui
                    .add_enabled(many && d.index > 0, egui::Button::new("<"))
                    .on_hover_text(i.tr("Previous error"))
                    .clicked()
                {
                    d.index -= 1;
                }
                ui.label(format!("{} / {}", d.index + 1, d.violations.len()));
                if ui
                    .add_enabled(
                        many && d.index + 1 < d.violations.len(),
                        egui::Button::new(">"),
                    )
                    .on_hover_text(i.tr("Next error"))
                    .clicked()
                {
                    d.index += 1;
                }
                if ui.button(i.tr("Settings…")).clicked() {
                    state.settings_ui.open = true;
                    state.settings_ui.page = "Project/Devices/Syntax check".into();
                }
                if ui
                    .button(i.tr("Ignore"))
                    .on_hover_text(i.tr("Accept the errors and store the identifiers"))
                    .clicked()
                {
                    state.syntax_ignored = Some(d.close_after);
                    keep = false;
                }
                if ui.button(i.tr("Cancel")).clicked() {
                    keep = false;
                }
            });
        });
    if keep {
        state.syntax_error = Some(d);
    }
}
