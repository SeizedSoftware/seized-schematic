//! Phase busbars, net optimisation and bundling in the application (T8.19, ADR-0135; spec
//! RTE-008, RTE-009, RTE-029…032): the Generate list for the selected 3D items with
//! convert, revert and assign, automatic and manual net optimisation with their preview,
//! and the bundling schemes with the general settings and the editable preview.

use eframe::egui;
use seized_core::connection::{self, End};
use seized_core::net_chain as nc;
use seized_core::object::ObjectId;
use seized_core::phase_busbar as pb;
use seized_core::scheme::SchemeSet;
use seized_core::value::Value;
use seized_core::wire_bundles as wb;

use crate::i18n::I18n;
use crate::state::AppState;

/// The scheme group holding the ordered list of bundling schemes (RTE-031).
const BUNDLING_GROUP: &str = "routing3d.bundling_schemes";
/// The user scheme of that group holding the list; the shipped default is read-only.
const LIST_SCHEME: &str = "List";

/// One bundling scheme as the dialog edits it (RTE-032): the filter as `key=value` pairs and
/// the criteria as `side:key` items, comma-separated.
#[derive(Debug, Clone, PartialEq, Default, serde::Serialize, serde::Deserialize)]
pub struct SchemeRow {
    pub name: String,
    pub description: String,
    pub filter: String,
    pub sorting: String,
    pub new_bundle: String,
}

fn criteria(text: &str) -> Result<Vec<wb::Criterion>, String> {
    text.split(',')
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .map(|t| {
            let (side, key) = t.split_once(':').unwrap_or(("connection", t));
            let side = match side.trim() {
                "source" => wb::Side::Source,
                "target" => wb::Side::Target,
                "connection" => wb::Side::Connection,
                other => return Err(format!("{other}: write source, target or connection")),
            };
            Ok(wb::Criterion::new(side, key.trim()))
        })
        .collect()
}

impl SchemeRow {
    /// The core scheme it stands for.
    pub fn scheme(&self) -> Result<wb::Scheme, String> {
        use seized_core::filter::{Criterion, Filter, Operator, Row};
        let rows = self
            .filter
            .split(',')
            .map(str::trim)
            .filter(|t| !t.is_empty())
            .map(|t| {
                let (k, v) = t
                    .split_once('=')
                    .ok_or_else(|| format!("{t}: write the filter as property=value"))?;
                Ok(Row::Criterion(Criterion::new(
                    k.trim(),
                    Operator::Equal,
                    v.trim(),
                )))
            })
            .collect::<Result<Vec<Row>, String>>()?;
        Ok(wb::Scheme {
            name: self.name.clone(),
            description: self.description.clone(),
            filter: Filter { rows },
            sorting: criteria(&self.sorting)?,
            new_bundle: criteria(&self.new_bundle)?,
        })
    }
}

/// The section's inputs and results.
#[derive(Debug, Clone, PartialEq)]
pub struct WiringToolsUi {
    /// The Generate dialog's rows for the selected items, ticked for the context commands.
    pub busbars: Vec<(pb::Row, bool)>,
    /// Assign phase busbar: DT and part.
    pub busbar_dt: String,
    pub busbar_part: String,
    pub nets: nc::Options,
    /// Apply to the entire project, not only the selected items' connections.
    pub entire_project: bool,
    pub net_preview: Option<nc::Preview>,
    /// Manual chains: points as `DT:point`, blank-separated; `;` starts a new chain (N).
    pub manual: String,
    pub manual_ring: bool,
    pub manual_route: bool,
    pub schemes: Vec<SchemeRow>,
    /// Whether `schemes` were read from the user's saved list yet.
    pub schemes_loaded: bool,
    pub bundling: wb::Settings,
    pub bundle_preview: Vec<wb::Row>,
    /// The Bundle dialog of the connections navigator (CON-039), open on these connections.
    pub bundle_only: Option<Vec<ObjectId>>,
}

impl Default for WiringToolsUi {
    fn default() -> Self {
        WiringToolsUi {
            busbars: Vec::new(),
            busbar_dt: String::new(),
            busbar_part: String::new(),
            nets: nc::Options::default(),
            entire_project: false,
            net_preview: None,
            manual: String::new(),
            manual_ring: false,
            manual_route: true,
            schemes: vec![SchemeRow {
                name: "Default".into(),
                ..SchemeRow::default()
            }],
            schemes_loaded: false,
            bundling: wb::Settings::default(),
            bundle_preview: Vec::new(),
            bundle_only: None,
        }
    }
}

/// A command of the section.
#[derive(Debug, Clone, PartialEq)]
pub enum WiringAsk {
    /// RTE-009: list the connections of the selected items.
    ListBusbars,
    Generate,
    DeleteBusbars,
    AssignBusbar,
    /// RTE-029: preview, then OK.
    OptimiseNets,
    ApplyNets,
    /// RTE-030.
    ManualNets,
    UndoNets,
    /// RTE-031.
    AddScheme,
    RemoveScheme(usize),
    MoveScheme(usize, bool),
    SaveSchemes,
    Bundle,
    ApplyBundles,
}

impl AppState {
    /// The connections with an end on one of the selected 3D items' devices.
    fn connections_of_selection(&self) -> Vec<ObjectId> {
        let Some(s) = self.session() else {
            return Vec::new();
        };
        let c = self.completion();
        connection::connections(&s.doc)
            .filter(|k| {
                [k.source(), k.target()].into_iter().flatten().any(|e| {
                    seized_core::route3d::placement_of(&s.doc, e.function, &c)
                        .is_some_and(|(item, _)| self.selection3d.contains(&item.id))
                })
            })
            .map(|k| k.0.id)
            .collect()
    }

    fn commit_wiring(
        &mut self,
        label: &str,
        changes: Vec<seized_core::command::Change>,
    ) -> Result<(), String> {
        let label = self.i18n.tr(label).to_string();
        // ADR-0135: these are program operations writing the read-only function definition
        // and data the update derives, as the cable sync does.
        self.project
            .as_mut()
            .ok_or("no project is open")?
            .session
            .commit_system(&label, changes)
            .map_err(|e| e.to_string())
    }

    /// The bundling schemes saved for the user, in order (RTE-031).
    pub fn bundling_schemes(&self) -> Vec<SchemeRow> {
        let mut set = SchemeSet::new(BUNDLING_GROUP, Default::default());
        let user = self.env.user();
        let _ = seized_store::scheme_store::load(&mut set, &self.config, &user, None);
        set.get(LIST_SCHEME)
            .and_then(|s| match s.values.get("schemes") {
                Some(Value::Text(t)) => serde_json::from_str(t).ok(),
                _ => None,
            })
            .unwrap_or_else(|| WiringToolsUi::default().schemes)
    }

    fn save_bundling_schemes(&self, rows: &[SchemeRow]) -> Result<(), String> {
        let values = std::collections::BTreeMap::from([(
            "schemes".to_string(),
            Value::Text(serde_json::to_string(rows).map_err(|e| e.to_string())?),
        )]);
        let mut set = SchemeSet::new(BUNDLING_GROUP, Default::default());
        set.create(
            LIST_SCHEME,
            "",
            seized_core::scheme::SchemeOrigin::User,
            values,
        )
        .map_err(|e| e.to_string())?;
        self.save_user_schemes(&set)
    }

    /// Opens the Bundle dialog on connections `ids` (CON-039).
    pub fn open_bundling(&mut self, ids: Vec<ObjectId>) {
        if !self.wiring_tools.schemes_loaded {
            self.wiring_tools.schemes = self.bundling_schemes();
            self.wiring_tools.schemes_loaded = true;
        }
        self.wiring_tools.bundle_only = Some(ids);
    }

    /// Runs a command of the section.
    pub fn run_wiring_tool(&mut self, ask: WiringAsk) -> Result<(), String> {
        let ui = self.wiring_tools.clone();
        let c = self.completion();
        match ask {
            WiringAsk::ListBusbars => {
                let doc = &self.session().ok_or("no project is open")?.doc;
                let rows = pb::candidates(doc, &self.selection3d, &c);
                self.wiring_tools.busbars = rows.into_iter().map(|r| (r, false)).collect();
                Ok(())
            }
            WiringAsk::Generate | WiringAsk::DeleteBusbars => {
                let ids: Vec<ObjectId> = ui
                    .busbars
                    .iter()
                    .filter(|(_, on)| *on)
                    .map(|(r, _)| r.connection)
                    .collect();
                if ids.is_empty() {
                    return Err("Tick the connections".into());
                }
                let s = self.session().ok_or("no project is open")?;
                let (changes, label) = if ask == WiringAsk::Generate {
                    (
                        pb::convert(&s.doc, &ids, &s.connections)?,
                        "Generate phase busbar connection",
                    )
                } else {
                    (
                        pb::revert(&s.doc, &ids, &s.connections)?,
                        "Delete phase busbar connection",
                    )
                };
                self.commit_wiring(label, changes)?;
                self.run_wiring_tool(WiringAsk::ListBusbars)
            }
            WiringAsk::AssignBusbar => {
                let ids: Vec<ObjectId> = ui
                    .busbars
                    .iter()
                    .filter(|(_, on)| *on)
                    .map(|(r, _)| r.connection)
                    .collect();
                let tag = [(
                    seized_core::identifier::Block::Device,
                    ui.busbar_dt.trim().trim_start_matches('-').to_string(),
                )];
                let s = self.session().ok_or("no project is open")?;
                let changes = pb::assign(&s.doc, &ids, &tag, &ui.busbar_part, &s.connections, &c)?;
                self.commit_wiring("Assign phase busbar", changes)?;
                self.run_wiring_tool(WiringAsk::ListBusbars)
            }
            WiringAsk::OptimiseNets => {
                let only = (!ui.entire_project).then(|| self.connections_of_selection());
                let doc = &self.session().ok_or("no project is open")?.doc;
                let preview = nc::optimise(doc, only.as_deref(), &ui.nets, &c);
                if preview.skipped > 0 {
                    self.status = format!(
                        "{}: {}",
                        self.i18n.tr("Nets above the maximum, skipped"),
                        preview.skipped
                    );
                }
                self.wiring_tools.net_preview = Some(preview);
                Ok(())
            }
            WiringAsk::ApplyNets => {
                let preview = ui.net_preview.ok_or("Optimize nets first")?;
                self.apply_net_plans(&preview.plans, true)?;
                self.wiring_tools.net_preview = None;
                Ok(())
            }
            WiringAsk::ManualNets => {
                let chains: Vec<Vec<End>> = {
                    let doc = &self.session().ok_or("no project is open")?.doc;
                    ui.manual
                        .split(';')
                        .map(|chain| {
                            chain
                                .split_whitespace()
                                .map(|t| crate::routing_aids_ui::end_of(doc, &c, t))
                                .collect::<Result<Vec<End>, String>>()
                        })
                        .filter(|r| r.as_ref().map_or(true, |v| !v.is_empty()))
                        .collect::<Result<_, String>>()?
                };
                let first = *chains
                    .first()
                    .and_then(|ch| ch.first())
                    .ok_or("Click the points of the net in order")?;
                let doc = &self.session().ok_or("no project is open")?.doc;
                let seed = connection::connections(doc)
                    .filter(seized_core::route3d::routable)
                    .find(|k| k.source() == Some(first) || k.target() == Some(first))
                    .map(|k| k.0.id)
                    .ok_or("The first point is in no net of the 3D wiring")?;
                let plan = nc::manual(doc, seed, &chains, ui.manual_ring, &c)?;
                self.apply_net_plans(&[plan], ui.manual_route)
            }
            WiringAsk::UndoNets => {
                let doc = &self.session().ok_or("no project is open")?.doc;
                let changes = nc::undo(doc);
                self.commit_wiring("Undo net optimization", changes)
            }
            WiringAsk::AddScheme => {
                let n = self.wiring_tools.schemes.len() + 1;
                self.wiring_tools.schemes.push(SchemeRow {
                    name: format!("Scheme {n}"),
                    ..SchemeRow::default()
                });
                Ok(())
            }
            WiringAsk::RemoveScheme(k) => {
                if k < self.wiring_tools.schemes.len() {
                    self.wiring_tools.schemes.remove(k);
                }
                Ok(())
            }
            WiringAsk::MoveScheme(k, up) => {
                let v = &mut self.wiring_tools.schemes;
                let other = if up { k.checked_sub(1) } else { Some(k + 1) };
                if let Some(o) = other.filter(|o| *o < v.len())
                    && k < v.len()
                {
                    v.swap(k, o);
                }
                Ok(())
            }
            WiringAsk::SaveSchemes => self.save_bundling_schemes(&ui.schemes),
            WiringAsk::Bundle => {
                let schemes = ui
                    .schemes
                    .iter()
                    .map(SchemeRow::scheme)
                    .collect::<Result<Vec<_>, String>>()?;
                let selected = ui
                    .bundle_only
                    .clone()
                    .unwrap_or_else(|| self.connections_of_selection());
                let doc = &self.session().ok_or("no project is open")?.doc;
                let routed = wb::routed(doc);
                // RTE-031: the entire project when asked or when nothing is selected.
                let ids: Vec<ObjectId> = if ui.entire_project || selected.is_empty() {
                    routed
                } else {
                    routed
                        .into_iter()
                        .filter(|k| selected.contains(k))
                        .collect()
                };
                let fmt = self.display_format();
                self.wiring_tools.bundle_preview =
                    wb::bundle(doc, &ids, &schemes, &ui.bundling, &fmt, &c);
                Ok(())
            }
            WiringAsk::ApplyBundles => {
                let doc = &self.session().ok_or("no project is open")?.doc;
                let changes = wb::apply(doc, &ui.bundle_preview);
                self.commit_wiring("Bundle", changes)?;
                self.wiring_tools.bundle_preview.clear();
                Ok(())
            }
        }
    }

    /// Writes net plans and, when `route`, routes the new chain and drops the superseded
    /// connections' routes.
    fn apply_net_plans(&mut self, plans: &[nc::Plan], route: bool) -> Result<(), String> {
        let s = self.session().ok_or("no project is open")?;
        let (changes, new) = nc::apply(&s.doc, plans, &s.connections)?;
        let replaced: Vec<ObjectId> = plans
            .iter()
            .filter(|p| p.status == nc::Status::New)
            .flat_map(|p| p.net.connections.iter().copied())
            .collect();
        self.commit_wiring("Optimize nets", changes)?;
        if route {
            let ids: Vec<ObjectId> = new.into_iter().chain(replaced).collect();
            self.route_connections_3d(&ids)?;
        }
        Ok(())
    }
}

fn status_text(i: &I18n, s: nc::Status) -> String {
    i.tr(match s {
        nc::Status::New => "New",
        nc::Status::CannotBeOptimized => "Cannot be optimized",
    })
    .to_string()
}

/// The section of the layout space navigator: what it asks for.
pub fn section(
    ui: &mut egui::Ui,
    w: &mut WiringToolsUi,
    i: &I18n,
    edit: bool,
) -> Option<WiringAsk> {
    // A cell, so the button helper and the rows' own buttons can both set it.
    let ask = std::cell::Cell::new(None);
    let button = |ui: &mut egui::Ui, enabled: bool, text: &str, a: WiringAsk| {
        if ui
            .add_enabled(enabled, egui::Button::new(i.tr(text)))
            .clicked()
        {
            ask.set(Some(a));
        }
    };
    egui::CollapsingHeader::new(i.tr("Phase busbars, nets and bundles")).show(ui, |ui| {
        // RTE-008, RTE-009.
        ui.label(i.tr("Phase busbar connections"));
        button(
            ui,
            true,
            "Connections of the selected items",
            WiringAsk::ListBusbars,
        );
        for (row, on) in &mut w.busbars {
            ui.horizontal(|ui| {
                ui.checkbox(on, "");
                ui.label(format!(
                    "{}  {} - {}  {}",
                    row.dt, row.source, row.target, row.definition
                ));
            });
        }
        ui.horizontal(|ui| {
            button(
                ui,
                edit,
                "Generate phase busbar connection",
                WiringAsk::Generate,
            );
            button(
                ui,
                edit,
                "Delete phase busbar connection",
                WiringAsk::DeleteBusbars,
            );
        });
        ui.horizontal(|ui| {
            ui.label(i.tr("DT"));
            ui.add(egui::TextEdit::singleline(&mut w.busbar_dt).desired_width(70.0));
            ui.label(i.tr("Part number"));
            ui.add(egui::TextEdit::singleline(&mut w.busbar_part).desired_width(90.0));
        });
        button(ui, edit, "Assign phase busbar", WiringAsk::AssignBusbar);
        ui.separator();
        // RTE-029, RTE-030.
        ui.label(i.tr("Optimize nets"));
        ui.horizontal(|ui| {
            ui.label(i.tr("Number of connections"));
            ui.add(egui::DragValue::new(&mut w.nets.min).range(2..=2000));
            ui.add(egui::DragValue::new(&mut w.nets.max).range(2..=2000));
        });
        ui.checkbox(
            &mut w.nets.partial,
            i.tr("Also optimize partially selected nets"),
        );
        ui.checkbox(&mut w.nets.ring, i.tr("Close daisy chains into a ring"));
        ui.checkbox(&mut w.entire_project, i.tr("Apply to entire project"));
        ui.horizontal(|ui| {
            button(ui, true, "Optimize nets", WiringAsk::OptimiseNets);
            button(ui, edit, "Undo net optimization", WiringAsk::UndoNets);
        });
        if let Some(p) = &w.net_preview {
            for (n, plan) in p.plans.iter().enumerate() {
                ui.label(format!(
                    "{}  {}  {} {}  {:.0} -> {:.0} mm",
                    n + 1,
                    status_text(i, plan.status),
                    plan.net.connections.len(),
                    i.tr("connections"),
                    plan.before,
                    plan.after
                ));
            }
            button(ui, edit, "OK", WiringAsk::ApplyNets);
        }
        ui.add(
            egui::TextEdit::singleline(&mut w.manual)
                .hint_text("-K1:A1 -K3:A1 -K2:A1; -K1:A1 -K4:A1"),
        )
        .on_hover_text(i.tr("The points in click order; a semicolon starts a new chain"));
        ui.horizontal(|ui| {
            ui.checkbox(
                &mut w.manual_ring,
                i.tr("Close last daisy chains into a ring"),
            );
            ui.checkbox(&mut w.manual_route, i.tr("Route connections"));
            button(ui, edit, "Manual", WiringAsk::ManualNets);
        });
        ui.separator();
        if let Some(a) = bundling_ui(ui, w, i, edit) {
            ask.set(Some(a));
        }
    });
    ask.into_inner()
}

/// The bundling schemes and preview (RTE-031, RTE-032), in the layout space navigator and
/// the connections navigator's Bundle dialog.
fn bundling_ui(
    ui: &mut egui::Ui,
    w: &mut WiringToolsUi,
    i: &I18n,
    edit: bool,
) -> Option<WiringAsk> {
    let ask = std::cell::Cell::new(None);
    let button = |ui: &mut egui::Ui, on: bool, label: &str, a: WiringAsk| {
        if ui.add_enabled(on, egui::Button::new(i.tr(label))).clicked() {
            ask.set(Some(a));
        }
    };
    // RTE-031, RTE-032.
    ui.label(i.tr("Bundle routing connections"));
    let count = w.schemes.len();
    for (k, row) in w.schemes.iter_mut().enumerate() {
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut row.name).desired_width(80.0));
            ui.add(
                egui::TextEdit::singleline(&mut row.description)
                    .hint_text(i.tr("Description"))
                    .desired_width(100.0),
            );
            if ui
                .add_enabled(k > 0, egui::Button::new(i.tr("Up")))
                .clicked()
            {
                ask.set(Some(WiringAsk::MoveScheme(k, true)));
            }
            if ui
                .add_enabled(k + 1 < count, egui::Button::new(i.tr("Down")))
                .clicked()
            {
                ask.set(Some(WiringAsk::MoveScheme(k, false)));
            }
            if ui.small_button(i.tr("Delete")).clicked() {
                ask.set(Some(WiringAsk::RemoveScheme(k)));
            }
        });
        for (label, text, hint) in [
            ("Filter", &mut row.filter, "color_number=RD"),
            (
                "Sorting",
                &mut row.sorting,
                "source:dt, connection:cross_section",
            ),
            (
                "New bundle if property value has changed",
                &mut row.new_bundle,
                "connection:color_number",
            ),
        ] {
            ui.horizontal(|ui| {
                ui.label(i.tr(label));
                ui.add(egui::TextEdit::singleline(text).hint_text(hint));
            });
        }
    }
    ui.horizontal(|ui| {
        if ui.button(i.tr("New")).clicked() {
            ask.set(Some(WiringAsk::AddScheme));
        }
        if ui.button(i.tr("Save")).clicked() {
            ask.set(Some(WiringAsk::SaveSchemes));
        }
    });
    let b = &mut w.bundling;
    ui.horizontal(|ui| {
        ui.label(i.tr("Start value"));
        ui.add(egui::DragValue::new(&mut b.start).range(0..=1_000_000));
        ui.label(i.tr("Increment"));
        ui.add(egui::DragValue::new(&mut b.increment).range(1..=1000));
    });
    ui.horizontal(|ui| {
        let mut wires = b.max_wires.unwrap_or(0);
        ui.label(i.tr("Max. number of wires"));
        if ui
            .add(egui::DragValue::new(&mut wires).range(0..=1000))
            .changed()
        {
            b.max_wires = (wires > 0).then_some(wires);
        }
        let mut section = b.max_cross_section.unwrap_or(0.0);
        ui.label(i.tr("Max. total cross-section"));
        if ui
            .add(egui::DragValue::new(&mut section).range(0.0..=10_000.0))
            .changed()
        {
            b.max_cross_section = (section > 0.0).then_some(section);
        }
    });
    ui.horizontal(|ui| {
        ui.checkbox(
            &mut b.chains_first,
            i.tr("Bundle daisy chains with priority"),
        );
        ui.label(i.tr("Beginning at number of wires"));
        ui.add(egui::DragValue::new(&mut b.chains_from).range(0..=1000));
    });
    button(ui, edit, "Bundle", WiringAsk::Bundle);
    for row in &mut w.bundle_preview {
        ui.horizontal(|ui| {
            ui.label(format!("{} - {}  {}", row.source, row.target, row.existing));
            ui.add(egui::TextEdit::singleline(&mut row.new).desired_width(40.0));
        });
    }
    if !w.bundle_preview.is_empty() {
        button(ui, edit, "OK", WiringAsk::ApplyBundles);
    }
    ask.into_inner()
}

/// The Bundle dialog of the connections navigator, while open (CON-039).
pub fn bundle_window(state: &mut AppState, ctx: &egui::Context) {
    if state.wiring_tools.bundle_only.is_none() {
        return;
    }
    let i = state.i18n.clone();
    let edit = state.can_edit();
    let mut open = true;
    let mut w = std::mem::take(&mut state.wiring_tools);
    let mut ask = None;
    egui::Window::new(i.tr("Bundle routing connections"))
        .open(&mut open)
        .show(ctx, |ui| ask = bundling_ui(ui, &mut w, &i, edit));
    state.wiring_tools = w;
    if let Some(ask) = ask {
        let done = ask == WiringAsk::ApplyBundles;
        match state.run_wiring_tool(ask) {
            Ok(()) => open &= !done,
            Err(e) => state.status = e,
        }
    }
    if !open {
        state.wiring_tools.bundle_only = None;
        state.wiring_tools.bundle_preview.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn busbars_nets_and_bundles_from_the_navigator() {
        // RTE-009, RTE-029…031 through the application.
        let tmp = tempfile::tempdir().unwrap();
        let (mut s, _, k) = crate::routing3d_ui::routing_tests::wired(tmp.path());
        // The fixture's wire as the navigator makes one: an unplaced conductor.
        s.project
            .as_mut()
            .unwrap()
            .session
            .commit_system(
                "unplaced",
                vec![
                    seized_core::command::Change::set(
                        k,
                        connection::ADMINISTRATION_KEY,
                        Value::Int(2),
                    ),
                    seized_core::command::Change::set(
                        k,
                        connection::DEFINITION_KEY,
                        Value::Text(
                            "general/general_special_functions/connection/connection_definition/conductor_wire".into(),
                        ),
                    ),
                ],
            )
            .unwrap();
        let doc = &s.session().unwrap().doc;
        let items: Vec<ObjectId> =
            seized_core::placement3d::items_in(doc, s.view3d.layout_space.unwrap())
                .into_iter()
                .filter(|o| {
                    !o.text(seized_core::identifier::Block::Device.key())
                        .is_empty()
                })
                .map(|o| o.id)
                .collect();
        s.selection3d = items;
        // Bundling: the routed wire gets bundle 1.
        s.route_connections_3d(&[k]).unwrap();
        s.wiring_tools.entire_project = true;
        s.run_wiring_tool(WiringAsk::Bundle).unwrap();
        assert_eq!(s.wiring_tools.bundle_preview.len(), 1);
        s.wiring_tools.bundle_preview[0].new = "7".into();
        s.run_wiring_tool(WiringAsk::ApplyBundles).unwrap();
        let doc = &s.session().unwrap().doc;
        assert_eq!(doc.get(k).unwrap().text(wb::BUNDLE_KEY), "7");
        // Schemes: added, moved, saved and read back; a bad criterion is refused.
        s.run_wiring_tool(WiringAsk::AddScheme).unwrap();
        s.run_wiring_tool(WiringAsk::MoveScheme(1, true)).unwrap();
        assert_eq!(s.wiring_tools.schemes[0].name, "Scheme 2");
        s.run_wiring_tool(WiringAsk::SaveSchemes).unwrap();
        assert_eq!(s.bundling_schemes(), s.wiring_tools.schemes);
        s.wiring_tools.schemes[0].sorting = "left:dt".into();
        assert!(s.run_wiring_tool(WiringAsk::Bundle).is_err());
        s.run_wiring_tool(WiringAsk::RemoveScheme(0)).unwrap();
        // Nets: one connection only, nothing to optimise; manual needs every point.
        s.run_wiring_tool(WiringAsk::OptimiseNets).unwrap();
        assert!(
            s.wiring_tools
                .net_preview
                .as_ref()
                .unwrap()
                .plans
                .iter()
                .all(|p| p.status == nc::Status::CannotBeOptimized)
        );
        s.wiring_tools.manual = "-K1:A1".into();
        assert!(s.run_wiring_tool(WiringAsk::ManualNets).is_err());
        s.wiring_tools.manual = "-K2:A1 -K1:A1".into();
        s.run_wiring_tool(WiringAsk::ManualNets).unwrap();
        let doc = &s.session().unwrap().doc;
        assert!(nc::superseded(doc.get(k).unwrap()));
        assert!(seized_core::routing::routing_connection_of(doc, k).is_none());
        s.run_wiring_tool(WiringAsk::UndoNets).unwrap();
        // Phase busbars: listed for the selected items, converted, assigned, reverted.
        s.run_wiring_tool(WiringAsk::ListBusbars).unwrap();
        assert_eq!(s.wiring_tools.busbars.len(), 1);
        assert!(
            s.run_wiring_tool(WiringAsk::Generate).is_err(),
            "nothing ticked"
        );
        s.wiring_tools.busbars[0].1 = true;
        s.run_wiring_tool(WiringAsk::Generate).unwrap();
        let doc = &s.session().unwrap().doc;
        assert!(pb::is_connection(doc.get(k).unwrap()));
        s.wiring_tools.busbars[0].1 = true;
        s.wiring_tools.busbar_dt = "-WB1".into();
        s.wiring_tools.busbar_part = "CU-10x3".into();
        s.run_wiring_tool(WiringAsk::AssignBusbar).unwrap();
        let doc = &s.session().unwrap().doc;
        assert!(
            doc.of_class(seized_core::function::CLASS)
                .any(pb::is_busbar)
        );
        s.wiring_tools.busbars[0].1 = true;
        s.run_wiring_tool(WiringAsk::DeleteBusbars).unwrap();
        let doc = &s.session().unwrap().doc;
        assert!(!pb::is_connection(doc.get(k).unwrap()));
    }
}
