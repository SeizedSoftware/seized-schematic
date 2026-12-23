//! The wiring manager (T8.9; spec RTE-006): routing-relevant connections with their status,
//! filtered by status and layout space, routed and their routes deleted from the list.

use seized_core::object::ObjectId;
use seized_core::wiring3d::{self as w3, Status};

use crate::state::AppState;

/// The wiring manager's state.
#[derive(Debug, Clone, Default)]
pub struct WiringUi {
    pub filter: Option<Status>,
    /// Only the open layout space's connections (RTE-006: one enclosure at a time).
    pub open_space_only: bool,
    pub selected: Vec<ObjectId>,
    /// Wire fabrication export (RTE-034): the machine, re-export, the last run's report.
    pub machine: usize,
    pub reexport: bool,
    pub report: Option<crate::wirefab_ui::Report>,
}

impl AppState {
    /// Route (RTE-006): connections `ids` only.
    pub fn route_connections_3d(
        &mut self,
        ids: &[ObjectId],
    ) -> Result<seized_core::route3d::Summary, String> {
        let p = self.project.as_ref().ok_or("no project is open")?;
        let o = seized_core::route3d::Options::from_settings(&self.settings);
        let c = self.completion();
        let (changes, summary) =
            seized_core::route3d::route(&p.session.doc, p.root, Some(ids), &o, &c);
        let label = self.i18n.tr("Route").to_string();
        self.project
            .as_mut()
            .ok_or("no project is open")?
            .session
            .commit_system(&label, changes)
            .map_err(|e| e.to_string())?;
        self.update_hose_lengths()?;
        Ok(summary)
    }

    /// Free routing (RTE-021, MFG-046, FLU-034): connections `ids` along their own curves,
    /// pipes along orthogonal piping runs.
    pub fn free_route_connections_3d(
        &mut self,
        ids: &[ObjectId],
    ) -> Result<seized_core::route3d::Summary, String> {
        let p = self.project.as_ref().ok_or("no project is open")?;
        let o = seized_core::route3d::Options::from_settings(&self.settings);
        let c = self.completion();
        let (changes, summary) =
            seized_core::free_route3d::free_route(&p.session.doc, p.root, ids, &o, &c);
        let label = self.i18n.tr("Free routing").to_string();
        self.project
            .as_mut()
            .ok_or("no project is open")?
            .session
            .commit_system(&label, changes)
            .map_err(|e| e.to_string())?;
        self.update_hose_lengths()?;
        Ok(summary)
    }

    /// FLU-044: the hose lines' lengths and type codes from their routes, after routing.
    pub fn update_hose_lengths(&mut self) -> Result<(), String> {
        let (_, scheme) = seized_core::hose::scheme(&self.settings);
        let c = self.completion();
        let central = self.parts.as_ref().map(|p| &p.session.doc);
        let doc = &self.session().ok_or("no project is open")?.doc;
        let changes = seized_core::hose::routed_lengths(doc, central, &scheme, &c)?;
        if changes.is_empty() {
            return Ok(());
        }
        let label = self.i18n.tr("Hose line length").to_string();
        self.project
            .as_mut()
            .ok_or("no project is open")?
            .session
            .commit_system(&label, changes)
            .map_err(|e| e.to_string())
    }

    /// Delete route (RTE-006): of connections `ids`.
    pub fn delete_connection_routes_3d(&mut self, ids: &[ObjectId]) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let changes = seized_core::route3d::delete_routes(doc, ids);
        let label = self.i18n.tr("Delete route").to_string();
        self.project
            .as_mut()
            .ok_or("no project is open")?
            .session
            .commit_system(&label, changes)
            .map_err(|e| e.to_string())
    }

    /// The wiring manager's rows as filtered.
    pub fn wiring_rows(&self) -> Vec<w3::Row> {
        let Some(s) = self.session() else {
            return Vec::new();
        };
        let only = if self.wiring_ui.open_space_only {
            self.view3d.layout_space
        } else {
            None
        };
        w3::rows(&s.doc, only, &self.completion())
    }
}

enum Ask {
    Route(Vec<ObjectId>),
    FreeRoute(Vec<ObjectId>),
    Delete(Vec<ObjectId>),
    Export(Vec<ObjectId>),
}

/// The wiring manager (RTE-006).
pub fn show(state: &mut AppState, ui: &mut eframe::egui::Ui) {
    use eframe::egui;
    let i = state.i18n.clone();
    if state.session().is_none() {
        ui.label(i.tr("No project is open."));
        return;
    }
    let edit = state.can_edit();
    let all = state.wiring_rows();
    let mut w = std::mem::take(&mut state.wiring_ui);
    let mut ask = None;
    ui.horizontal(|ui| {
        ui.label(format!("{}: {}", i.tr("Total"), all.len()));
        for (status, n) in w3::counts(&all) {
            let on = w.filter == Some(status);
            if ui
                .selectable_label(on, format!("{} ({n})", i.tr(status.label())))
                .clicked()
            {
                w.filter = if on { None } else { Some(status) };
            }
        }
        ui.checkbox(&mut w.open_space_only, i.tr("Open layout space only"));
    });
    let rows: Vec<&w3::Row> = all
        .iter()
        .filter(|r| w.filter.is_none_or(|f| r.status == f))
        .collect();
    w.selected
        .retain(|id| rows.iter().any(|r| r.connection == *id));
    let targets: Vec<ObjectId> = if w.selected.is_empty() {
        rows.iter().map(|r| r.connection).collect()
    } else {
        w.selected.clone()
    };
    ui.horizontal(|ui| {
        if ui
            .add_enabled(
                edit && !targets.is_empty(),
                egui::Button::new(i.tr("Route")),
            )
            .clicked()
        {
            ask = Some(Ask::Route(targets.clone()));
        }
        if ui
            .add_enabled(
                edit && !targets.is_empty(),
                egui::Button::new(i.tr("Free routing")),
            )
            .on_hover_text(i.tr(
                "Route along a curve of its own outside the routing path network; pipes run orthogonally",
            ))
            .clicked()
        {
            ask = Some(Ask::FreeRoute(targets.clone()));
        }
        if ui
            .add_enabled(
                edit && !targets.is_empty(),
                egui::Button::new(i.tr("Delete route")),
            )
            .clicked()
        {
            ask = Some(Ask::Delete(targets.clone()));
        }
        ui.separator();
        let machines = seized_core::wirefab::Machine::ALL;
        egui::ComboBox::from_id_salt("wirefab_machine")
            .selected_text(i.tr(machines[w.machine.min(machines.len() - 1)].label()))
            .show_ui(ui, |ui| {
                for (k, m) in machines.iter().enumerate() {
                    ui.selectable_value(&mut w.machine, k, i.tr(m.label()));
                }
            });
        ui.checkbox(&mut w.reexport, i.tr("Export manufactured wirings again"));
        if ui
            .add_enabled(!targets.is_empty(), egui::Button::new(i.tr("Export")))
            .clicked()
        {
            ask = Some(Ask::Export(targets.clone()));
        }
        ui.label(if w.selected.is_empty() {
            i.tr("All listed rows").to_string()
        } else {
            format!("{} {}", w.selected.len(), i.tr("selected"))
        });
    });
    // ADR-0137: the selected machine's settings and the removal list.
    let selected_machine = seized_core::wirefab::Machine::ALL[w.machine.min(5)];
    let mut mui = std::mem::take(&mut state.machine_ui);
    let machine_ask = crate::wirefab_machine_ui::section(ui, &mut mui, selected_machine, &i);
    state.machine_ui = mui;
    // RTE-033: the last export's result.
    if let Some(r) = &w.report {
        ui.label(format!(
            "{} ({}): {} {}; {}",
            r.machine,
            r.scheme,
            r.exported,
            i.tr("connections exported"),
            r.files
                .iter()
                .map(|f| f.display().to_string())
                .collect::<Vec<_>>()
                .join(", ")
        ));
        for (wire, why) in &r.not_exported {
            ui.colored_label(
                egui::Color32::from_rgb(200, 120, 0),
                format!("{wire}: {why}"),
            );
        }
    }
    ui.separator();
    egui::ScrollArea::both().show(ui, |ui| {
        egui::Grid::new("wiring_manager")
            .striped(true)
            .show(ui, |ui| {
                for h in [
                    "",
                    "Source",
                    "Target",
                    "Colour",
                    "Cross-section",
                    "Length",
                    "Status",
                    "Message",
                ] {
                    ui.strong(i.tr(h));
                }
                ui.end_row();
                for r in &rows {
                    let mut on = w.selected.contains(&r.connection);
                    if ui.checkbox(&mut on, "").changed() {
                        if on {
                            w.selected.push(r.connection);
                        } else {
                            w.selected.retain(|x| *x != r.connection);
                        }
                    }
                    ui.label(&r.source);
                    ui.label(&r.target);
                    ui.label(&r.color);
                    ui.label(&r.cross_section);
                    ui.label(r.length.map_or_else(String::new, |l| format!("{l:.0} mm")));
                    ui.label(i.tr(r.status.label()));
                    ui.label(&r.message);
                    ui.end_row();
                }
            });
    });
    let machine = seized_core::wirefab::Machine::ALL[w.machine.min(5)];
    let reexport = w.reexport;
    state.wiring_ui = w;
    let result = match ask {
        Some(Ask::Export(ids)) => state
            .export_wire_fabrication(&crate::wirefab_ui::WireExport {
                machine,
                scheme: String::new(),
                directory: None,
                file_name: None,
                reexport,
                only: Some(ids),
            })
            .map(|r| state.wiring_ui.report = Some(r)),
        Some(Ask::Route(ids)) => state.route_connections_3d(&ids).map(|_| ()),
        Some(Ask::FreeRoute(ids)) => state.free_route_connections_3d(&ids).map(|_| ()),
        Some(Ask::Delete(ids)) => state.delete_connection_routes_3d(&ids),
        None => Ok(()),
    };
    if let Err(e) = result.and_then(|_| match machine_ask {
        Some(a) => state.run_machine(a),
        None => Ok(()),
    }) {
        state.status = e;
    }
}

pub fn register(r: &mut seized_core::action::ActionRegistry<AppState>) {
    use seized_core::action::ActionDef;
    r.register(
        ActionDef::new(
            "routing3d.wiring_manager",
            "Wiring manager",
            "List, filter, route and delete the routes of the connections placed in layout spaces",
        )
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, _| {
            crate::dock::toggle_panel(&mut s.dock, &mut s.flyouts, crate::dock::Tab::WiringManager);
            Ok(())
        },
    );
    r.enabled_when("routing3d.wiring_manager", AppState::has_project);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn routing_the_not_routed_rows_raises_the_routed_counter() {
        // RTE-006 AC through the application.
        let tmp = tempfile::tempdir().unwrap();
        let (mut s, _, k) = crate::routing3d_ui::routing_tests::wired(tmp.path());
        s.wiring_ui.open_space_only = true;
        let count = |rows: &[w3::Row], st: Status| rows.iter().filter(|r| r.status == st).count();
        let rows = s.wiring_rows();
        assert_eq!(count(&rows, Status::NotRouted), 1);
        let ids: Vec<ObjectId> = rows
            .iter()
            .filter(|r| r.status == Status::NotRouted)
            .map(|r| r.connection)
            .collect();
        assert_eq!(ids, [k]);
        s.route_connections_3d(&ids).unwrap();
        let rows = s.wiring_rows();
        assert_eq!(count(&rows, Status::NotRouted), 0);
        assert_eq!(count(&rows, Status::Routed), 1);
        s.delete_connection_routes_3d(&ids).unwrap();
        assert_eq!(count(&s.wiring_rows(), Status::NotRouted), 1);
    }
}
