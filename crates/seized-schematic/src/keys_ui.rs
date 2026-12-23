//! Keyboard shortcuts dialog (T0.8, spec UI-030).

use eframe::egui::{self, Event, KeyboardShortcut};
use seized_core::value::Value;

use crate::shortcut::canonical;
use crate::state::AppState;

#[derive(Debug, Clone, Default)]
pub struct KeysUi {
    pub open: bool,
    pub search: String,
    pub selected: Option<String>,
    pub recording: bool,
    pub recorded: Option<String>,
    pub message: Option<String>,
}

/// Captures the first key press (with modifiers) of this frame.
fn captured_key(ctx: &egui::Context) -> Option<String> {
    ctx.input(|i| {
        i.events.iter().find_map(|e| match e {
            Event::Key {
                key,
                pressed: true,
                modifiers,
                ..
            } => Some(canonical(&KeyboardShortcut::new(*modifiers, *key))),
            _ => None,
        })
    })
}

fn save(state: &mut AppState) {
    let text = state.keymap.overrides();
    if let Err(e) = state.set_setting("user.keys.overrides", Value::Text(text)) {
        state.keys_ui.message = Some(e.clone());
        state.report_error(format!("Saving keyboard shortcuts failed: {e}"));
    }
}

/// The Conflicts list (ECA-023, ECU-088): keys several commands of one context hold; such a
/// key runs none of them until one gives it up.
fn conflicts_ui(state: &mut AppState, ui: &mut egui::Ui, i: &crate::i18n::I18n) {
    let conflicts = state.keymap.conflicts();
    if conflicts.is_empty() {
        return;
    }
    ui.colored_label(ui.visuals().error_fg_color, i.tr("Conflicts"));
    for (key, ids) in conflicts {
        let names: Vec<String> = ids
            .iter()
            .map(|id| {
                state
                    .actions
                    .get(id)
                    .map_or(id.clone(), |d| i.tr(d.label).to_string())
            })
            .collect();
        ui.label(format!("{key}: {}", names.join(", ")));
    }
}

pub fn show(state: &mut AppState, ctx: &egui::Context) {
    if !state.keys_ui.open {
        return;
    }
    if state.keys_ui.recording
        && let Some(k) = captured_key(ctx)
    {
        state.keys_ui.recorded = Some(k);
        state.keys_ui.recording = false;
    }
    let i = state.i18n.clone();
    let mut open = true;
    egui::Window::new(i.tr("Keyboard shortcuts"))
        .open(&mut open)
        .default_size([620.0, 420.0])
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                let l = ui.label(i.tr("Find"));
                ui.text_edit_singleline(&mut state.keys_ui.search)
                    .labelled_by(l.id);
            });
            ui.separator();
            let q = state.keys_ui.search.to_lowercase();
            egui::ScrollArea::vertical()
                .max_height(240.0)
                .show(ui, |ui| {
                    egui::Grid::new("keys")
                        .num_columns(2)
                        .striped(true)
                        .show(ui, |ui| {
                            for d in state.actions.defs().cloned().collect::<Vec<_>>() {
                                let label = i.tr(d.label);
                                if !q.is_empty()
                                    && !label.to_lowercase().contains(&q)
                                    && !d.id.contains(&q)
                                {
                                    continue;
                                }
                                let selected = state.keys_ui.selected.as_deref() == Some(d.id);
                                if ui
                                    .selectable_label(selected, label)
                                    .on_hover_text(i.tr(d.description))
                                    .clicked()
                                {
                                    state.keys_ui.selected = Some(d.id.to_string());
                                    state.keys_ui.recorded = None;
                                    state.keys_ui.message = None;
                                }
                                // ADR-0169: a key the other scope also holds, red, with
                                // whom it shares it.
                                let keys = state.keymap.keys(d.id).join(", ");
                                let shared = state.keymap.shadowing(d.id);
                                if shared.is_empty() {
                                    ui.label(keys);
                                } else {
                                    let names: Vec<String> = shared
                                        .iter()
                                        .map(|o| {
                                            state
                                                .actions
                                                .get(o)
                                                .map_or(o.clone(), |d| i.tr(d.label).to_string())
                                        })
                                        .collect();
                                    ui.colored_label(ui.visuals().error_fg_color, keys)
                                        .on_hover_text(format!(
                                            "{} {}",
                                            i.tr("Also bound, in another scope, to"),
                                            names.join(", ")
                                        ));
                                }
                                ui.end_row();
                            }
                        });
                });
            ui.separator();
            let Some(id) = state.keys_ui.selected.clone() else {
                ui.weak(i.tr("Select a command."));
                return;
            };
            ui.horizontal(|ui| {
                ui.label(i.tr("Current keys"));
                for k in state.keymap.keys(&id).to_vec() {
                    if ui
                        .button(format!("{k}  x"))
                        .on_hover_text(i.tr("Remove"))
                        .clicked()
                    {
                        state.keymap.remove(&id, &k);
                        save(state);
                    }
                }
            });
            ui.horizontal(|ui| {
                let rec_label = if state.keys_ui.recording {
                    i.tr("Press the new shortcut…")
                } else {
                    i.tr("Record shortcut")
                };
                if ui.button(rec_label).clicked() {
                    state.keys_ui.recording = true;
                    state.keys_ui.recorded = None;
                }
                if let Some(k) = state.keys_ui.recorded.clone() {
                    ui.label(&k);
                    if let Some(why) = crate::shortcut::reserved(&k) {
                        // GED-006: refused with a message.
                        ui.colored_label(ui.visuals().error_fg_color, i.tr(why));
                        return;
                    }
                    let scope = state.actions.get(&id).map(|d| d.scope).unwrap_or_default();
                    match state.keymap.action_for(&k, scope).map(str::to_string) {
                        Some(other) if other != id => {
                            let name = state
                                .actions
                                .get(&other)
                                .map(|d| i.tr(d.label).to_string())
                                .unwrap_or(other);
                            ui.colored_label(
                                ui.visuals().warn_fg_color,
                                format!("{} {name}", i.tr("Currently used by")),
                            );
                            if ui.button(i.tr("Assign anyway")).clicked() {
                                let _ = state.keymap.assign(&id, &k, true);
                                state.keys_ui.recorded = None;
                                save(state);
                            }
                            // ECA-023: both keep it, and the Conflicts list shows it.
                            if ui.button(i.tr("Keep both")).clicked() {
                                let _ = state.keymap.bind_also(&id, &k);
                                state.keys_ui.recorded = None;
                                save(state);
                            }
                        }
                        _ => {
                            if ui.button(i.tr("Assign")).clicked() {
                                let _ = state.keymap.assign(&id, &k, false);
                                state.keys_ui.recorded = None;
                                save(state);
                            }
                        }
                    }
                }
            });
            ui.separator();
            conflicts_ui(state, ui, &i);
            if ui.button(i.tr("Reset all")).clicked() {
                state.keymap.reset_all();
                save(state);
            }
            if let Some(m) = &state.keys_ui.message {
                ui.label(m.as_str());
            }
        });
    state.keys_ui.open = open;
    if !open {
        state.keys_ui.recording = false;
    }
}
