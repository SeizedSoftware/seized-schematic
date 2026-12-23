//! Workspace dialog: named panel layouts managed with the scheme toolbar (T0.9, UI-033).

use eframe::egui;
use seized_core::scheme::SchemeOrigin;

use crate::state::AppState;
use crate::widgets::{SchemeTarget, run_scheme_cmd, scheme_bar};

pub fn show(state: &mut AppState, ctx: &egui::Context, name_buf: &mut String) {
    if !state.show_workspaces {
        return;
    }
    let i = state.i18n.clone();
    let mut open = true;
    egui::Window::new(i.tr("Workspaces"))
        .open(&mut open)
        .resizable(false)
        .show(ctx, |ui| {
            let selected = state.selected_workspace.clone();
            let cmd = scheme_bar(ui, &i, "workspaces", &state.workspaces, &selected);
            ui.horizontal(|ui| {
                let l = ui.label(i.tr("Name"));
                ui.text_edit_singleline(name_buf).labelled_by(l.id);
            });
            ui.horizontal(|ui| {
                if ui.button(i.tr("Apply")).clicked()
                    && let Err(e) = state.apply_workspace(&selected)
                {
                    state.status = e;
                }
            });
            let result = cmd.map_or(Ok(()), |cmd| {
                let values = crate::state::workspace_values(
                    &state.dock,
                    &state.flyouts,
                    &state.settings.text("user.ribbon.customization"),
                );
                let out = run_scheme_cmd(
                    cmd,
                    SchemeTarget {
                        set: &mut state.workspaces,
                        selected: &selected,
                        origin: SchemeOrigin::User,
                        config_root: &state.config.root,
                    },
                    name_buf,
                    || values,
                    &i,
                )?;
                if let Some(n) = out.selected {
                    state.selected_workspace = n;
                }
                if let Some(m) = out.status {
                    state.status = m;
                }
                if out.changed {
                    state.save_user_schemes(&state.workspaces)?;
                }
                Ok(())
            });
            if let Err(e) = result {
                state.status = e;
            }
            ui.weak(i.tr("New/Copy use the name field; Import reads the file path typed there."));
        });
    state.show_workspaces = open;
}
