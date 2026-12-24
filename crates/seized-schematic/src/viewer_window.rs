//! The web viewer inside the program (T14.31; spec CLD-070, CLD-078, CLD-079): the viewer's own
//! page in a window, where the system can show one, as the place where the red-linings of a
//! project are read, hidden and given a status. They are drawn in the browser only.

use eframe::egui;
use seized_core::action::{ActionDef, ActionError, ActionRegistry};

use crate::cloud_ui::load_connection;
use crate::state::AppState;

/// The version of a stored project the window shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ViewerWindow {
    /// The project's item in data management.
    pub item: String,
    pub name: String,
    pub version: i64,
}

impl ViewerWindow {
    /// The viewer's address on `server`, saying what to show and that the program shows it.
    fn address(&self, server: &str) -> String {
        format!(
            "{}/viewer/#client=1&item={}&version={}",
            server.trim_end_matches('/'),
            self.item,
            self.version
        )
    }
}

impl AppState {
    /// Shows the current version of the project stored as `item` (CLD-070).
    pub fn show_in_viewer(&mut self, item: &str) -> Result<(), String> {
        let c = load_connection(&self.config.root)
            .ok_or("Connect to the data management server first")?;
        let shown = self.cloud_client(&c)?.viewer_projects()?;
        let project = shown
            .into_iter()
            .find(|p| p.item == item)
            .ok_or("The project is not in the web viewer")?;
        self.view_version(&project)
    }

    /// Shows the current version of viewer project `p`.
    pub fn view_version(&mut self, p: &seized_core::viewer::ViewerProject) -> Result<(), String> {
        let version = p.current().ok_or("The project has no version")?.number;
        self.viewer_window = Some(ViewerWindow {
            item: p.item.clone(),
            name: p.name.clone(),
            version,
        });
        Ok(())
    }

    /// Shows the open project as it was published last.
    fn show_open_project(&mut self) -> Result<(), String> {
        let name = self.project_name();
        if name.is_empty() {
            return Err("no project is open".into());
        }
        let c = load_connection(&self.config.root)
            .ok_or("Connect to the data management server first")?;
        let project = self
            .cloud_client(&c)?
            .viewer_projects()?
            .into_iter()
            .find(|p| p.name.eq_ignore_ascii_case(&name))
            .ok_or("The project is not in the web viewer")?;
        self.view_version(&project)
    }
}

/// Draws the window while it is open.
pub fn window(state: &mut AppState, ctx: &egui::Context) {
    let Some(w) = state.viewer_window.clone() else {
        return;
    };
    let Some(c) = load_connection(&state.config.root) else {
        state.viewer_window = None;
        return;
    };
    let i = state.i18n.clone();
    let url = w.address(&c.url);
    let mut open = true;
    let mut browser = false;
    egui::Window::new(format!("{}: {}", i.tr("Web viewer"), w.name))
        .id(egui::Id::unique("web_viewer"))
        .open(&mut open)
        .default_size([1000.0, 640.0])
        .min_size([320.0, 240.0])
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(format!("{} {}", i.tr("Version"), w.version));
                browser = ui.button(i.tr("Open in the browser")).clicked();
            });
            browser |= crate::web_page::show(ui, &i, &url, ui.available_size(), false);
        });
    if browser {
        // There red-linings are drawn, too.
        state.launch = Some(url.replace("#client=1&", "#"));
    }
    if !open {
        state.viewer_window = None;
    }
}

pub fn register(r: &mut ActionRegistry<AppState>) {
    r.register(
        ActionDef::new(
            "view.web_viewer",
            "Show in web viewer",
            "Show the open project as published last, with its red-linings, and set their status",
        )
        .ui_only(),
        |s: &mut AppState, _| s.show_open_project().map_err(ActionError::Failed),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_address_names_the_version_and_the_program() {
        let w = ViewerWindow {
            item: "i1".into(),
            name: "Plant".into(),
            version: 3,
        };
        assert_eq!(
            w.address("https://cloud.example.com/"),
            "https://cloud.example.com/viewer/#client=1&item=i1&version=3"
        );
    }
}
