//! Keyboard shortcuts dialog (T0.8, spec UI-030).

use eframe::egui::{self, Event, KeyboardShortcut};
use seized_core::value::Value;

use crate::shortcut::{canonical, is_modifier};
use crate::state::AppState;

#[derive(Debug, Clone, Default)]
pub struct KeysUi {
    pub open: bool,
    pub search: String,
    pub selected: Option<String>,
    pub recording: bool,
    pub recorded: Option<String>,
    /// The first key of a sequence whose second is being recorded (ECU-088).
    pub first: Option<String>,
    pub message: Option<String>,
    /// The column the table is sorted by, and whether backwards (ECA-023).
    pub sort: Option<(Column, bool)>,
}

/// The columns of the table of keys (ECA-023, ECU-088).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Column {
    Command,
    Keys,
    Context,
}

impl Column {
    const ALL: [Column; 3] = [Column::Command, Column::Keys, Column::Context];

    fn label(self) -> &'static str {
        match self {
            Column::Command => "Command",
            Column::Keys => "Keys",
            Column::Context => "Context",
        }
    }
}

/// A command in the table of keys.
#[derive(Debug, Clone, PartialEq)]
struct Row {
    id: &'static str,
    command: String,
    description: &'static str,
    keys: String,
    context: String,
}

/// The commands matching `search` by name, id or key, in the order asked for; unsorted, as
/// the program lists them. Commands without a key come last when sorted by key.
fn rows(state: &AppState, search: &str, sort: Option<(Column, bool)>) -> Vec<Row> {
    let i = &state.i18n;
    let q = search.to_lowercase();
    let mut out: Vec<Row> = state
        .actions
        .defs()
        .map(|d| Row {
            id: d.id,
            command: i.tr(d.label).to_string(),
            description: d.description,
            keys: state.keymap.keys(d.id).join(", "),
            context: i.tr(d.scope.label()).to_string(),
        })
        .filter(|r| {
            q.is_empty()
                || r.command.to_lowercase().contains(&q)
                || r.id.contains(&q)
                || r.keys.to_lowercase().contains(&q)
        })
        .collect();
    if let Some((column, backwards)) = sort {
        out.sort_by(|a, b| {
            let (x, y) = match column {
                Column::Command => (&a.command, &b.command),
                Column::Keys => (&a.keys, &b.keys),
                Column::Context => (&a.context, &b.context),
            };
            let order = x.to_lowercase().cmp(&y.to_lowercase());
            x.is_empty()
                .cmp(&y.is_empty())
                .then(if backwards { order.reverse() } else { order })
        });
    }
    out
}

impl AppState {
    /// The table of keys as CSV (ECA-023): every command with its keys and context.
    pub(crate) fn keys_csv(&self) -> String {
        let mut table = vec![vec![
            "Command".to_string(),
            "Id".into(),
            "Keys".into(),
            "Context".into(),
        ]];
        table.extend(
            rows(self, "", self.keys_ui.sort)
                .into_iter()
                .map(|r| vec![r.command, r.id.to_string(), r.keys, r.context]),
        );
        seized_core::csv::write(&table, ';')
    }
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
            } if !is_modifier(*key) => Some(canonical(&KeyboardShortcut::new(*modifiers, *key))),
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
        && let Some(n) = state.mouse3d.buttons.first()
    {
        // HLIB-047: a button stands alone, not in a sequence.
        state.keys_ui.recorded = Some(crate::shortcut::button_name(*n));
        state.keys_ui.first = None;
        state.keys_ui.recording = false;
    } else if state.keys_ui.recording
        && let Some(k) = captured_key(ctx)
    {
        state.keys_ui.recorded = Some(match state.keys_ui.first.take() {
            Some(first) => crate::shortcut::sequence(&first, &k),
            None => k,
        });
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
            let listed = rows(state, &state.keys_ui.search, state.keys_ui.sort);
            egui::ScrollArea::vertical()
                .max_height(240.0)
                .show(ui, |ui| {
                    egui::Grid::new("keys")
                        .num_columns(3)
                        .striped(true)
                        .show(ui, |ui| {
                            for c in Column::ALL {
                                let (sorted, backwards) = match state.keys_ui.sort {
                                    Some((s, b)) => (s == c, b),
                                    None => (false, false),
                                };
                                let mark = match (sorted, backwards) {
                                    (false, _) => "",
                                    (true, false) => " ⏶",
                                    (true, true) => " ⏷",
                                };
                                if ui
                                    .button(format!("{}{mark}", i.tr(c.label())))
                                    .on_hover_text(i.tr("Sort by this column"))
                                    .clicked()
                                {
                                    state.keys_ui.sort = Some((c, sorted && !backwards));
                                }
                            }
                            ui.end_row();
                            for r in &listed {
                                let selected = state.keys_ui.selected.as_deref() == Some(r.id);
                                if ui
                                    .selectable_label(selected, &r.command)
                                    .on_hover_text(i.tr(r.description))
                                    .clicked()
                                {
                                    state.keys_ui.selected = Some(r.id.to_string());
                                    state.keys_ui.recorded = None;
                                    state.keys_ui.message = None;
                                }
                                // ADR-0169: a key the other scope also holds, red, with
                                // whom it shares it.
                                let shared = state.keymap.shadowing(r.id);
                                if shared.is_empty() {
                                    ui.label(&r.keys);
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
                                    ui.colored_label(ui.visuals().error_fg_color, &r.keys)
                                        .on_hover_text(format!(
                                            "{} {}",
                                            i.tr("Also bound, in another scope, to"),
                                            names.join(", ")
                                        ));
                                }
                                ui.weak(&r.context);
                                ui.end_row();
                            }
                        });
                });
            ui.horizontal(|ui| {
                if ui.button(i.tr("Reset all")).clicked() {
                    state.keymap.reset_all();
                    save(state);
                }
                if ui.button(i.tr("Export…")).clicked()
                    && let Some(f) = state.picker.save_file(
                        &state.config_base_dir(),
                        "keys.csv",
                        crate::picker::FileKind::Csv,
                    )
                {
                    state.keys_ui.message = std::fs::write(&f, state.keys_csv())
                        .err()
                        .map(|e| format!("{}: {e}", f.display()));
                }
            });
            if let Some(m) = &state.keys_ui.message {
                ui.label(m.as_str());
            }
            conflicts_ui(state, ui, &i);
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
                    state.keys_ui.first = None;
                }
                if let Some(first) = &state.keys_ui.first {
                    ui.label(first);
                }
                if let Some(k) = state.keys_ui.recorded.clone() {
                    ui.label(&k);
                    if let Some(why) = crate::shortcut::reserved(&k) {
                        // GED-006: refused with a message.
                        ui.colored_label(ui.visuals().error_fg_color, i.tr(why));
                        return;
                    }
                    let scope = state.actions.get(&id).map(|d| d.scope).unwrap_or_default();
                    // ECU-088: Alt+E then Alt+M.
                    if !k.contains(' ')
                        && crate::shortcut::button(&k).is_none()
                        && ui
                            .button(i.tr("Add a second key"))
                            .on_hover_text(i.tr("The two are then pressed one after the other"))
                            .clicked()
                    {
                        state.keys_ui.first = state.keys_ui.recorded.take();
                        state.keys_ui.recording = true;
                        return;
                    }
                    let names: Vec<String> = state
                        .keymap
                        .holders(&k, scope)
                        .into_iter()
                        .filter(|other| *other != id)
                        .map(|other| {
                            state
                                .actions
                                .get(other)
                                .map_or(other.to_string(), |d| i.tr(d.label).to_string())
                        })
                        .collect();
                    match names.is_empty() {
                        false => {
                            let name = names.join(", ");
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
                        true => {
                            if ui.button(i.tr("Assign")).clicked() {
                                let _ = state.keymap.assign(&id, &k, false);
                                state.keys_ui.recorded = None;
                                save(state);
                            }
                        }
                    }
                }
            });
        });
    state.keys_ui.open = open;
    if !open {
        state.keys_ui.recording = false;
        state.keys_ui.first = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_table_of_keys_is_sorted_filtered_and_exported() {
        // ECA-023: filterable, sortable by column, exported as CSV.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = crate::actions::tests::test_state(tmp.path());
        s.keymap = crate::shortcut::Keymap::from_defs(s.actions.defs());
        let by_key = rows(&s, "", Some((Column::Keys, false)));
        let held = by_key.iter().take_while(|r| !r.keys.is_empty()).count();
        assert!(held > 10 && by_key[held..].iter().all(|r| r.keys.is_empty()));
        assert!(by_key[..held].is_sorted_by_key(|r| r.keys.to_lowercase()));
        let back = rows(&s, "", Some((Column::Keys, true)));
        assert_eq!(back[0].keys, by_key[held - 1].keys);
        let undo = rows(&s, "ctrl+z", None);
        assert!(undo.iter().any(|r| r.id == "edit.undo"), "{undo:?}");
        let file = tmp.path().join("keys.csv");
        s.picker = Box::new(crate::picker::NoPicker {
            file: Some(file.clone()),
            ..Default::default()
        });
        s.keys_ui.open = true;
        let mut h = egui_kittest::Harness::builder()
            .with_size(egui::vec2(800.0, 700.0))
            .build_ui_state(
                |ui: &mut egui::Ui, s: &mut crate::actions::tests::Checked| {
                    let ctx = ui.ctx().clone();
                    show(s, &ctx);
                },
                s,
            );
        use egui_kittest::kittest::Queryable as _;
        h.run();
        h.get_by_label("Context").click();
        h.run();
        assert_eq!(h.state().keys_ui.sort, Some((Column::Context, false)));
        h.get_by_label("Context ⏶").click();
        h.run();
        assert_eq!(h.state().keys_ui.sort, Some((Column::Context, true)));
        h.get_by_label("Export…").click();
        h.run();
        let text = std::fs::read_to_string(file).unwrap();
        assert!(text.starts_with("Command;Id;Keys;Context"), "{text}");
        assert!(text.contains(";edit.undo;Ctrl+Z;"), "{text}");
    }
}
