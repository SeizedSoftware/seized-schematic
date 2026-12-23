//! Routing in the application (T7.18, ADR-0110; spec CAB-046, CAB-054, CAB-056,
//! AUTO-042): Route over the project, changing a route through another path, the fill
//! capacities of the paths, and the topology actions.

use eframe::egui;
use seized_core::action::{ActionContext, ActionDef, ActionError, ActionRegistry, Param};
use seized_core::object::ObjectId;
use seized_core::routing::{self as rt, Summary};
use seized_core::topology as tp;

use crate::i18n::I18n;
use crate::state::{AppState, Dialog};

/// Change route (CAB-056): the project's routed connections, those on the path the change
/// started at chosen, moved to path `to` or, without one, back to the shortest track.
#[derive(Debug, Clone, PartialEq)]
pub struct RerouteDialog {
    /// The path the route is taken off; none when an unrouted line was dragged.
    pub from: Option<ObjectId>,
    /// Each multi-line connection routed or not, its label and whether it changes route.
    pub rows: Vec<(ObjectId, String, bool)>,
    pub to: Option<ObjectId>,
    /// Dropped away from any path: the specifications are cleared.
    pub clear: bool,
}

/// What a drag on a topology page moves (CAB-056): the route through a path, taken at its
/// middle snap point, or an unrouted line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RouteHandle {
    Path(ObjectId),
    Unrouted(ObjectId),
}

impl AppState {
    fn routing_step(
        &mut self,
        label: &str,
        changes: Vec<seized_core::command::Change>,
    ) -> Result<(), String> {
        if !self.can_edit() {
            return Err("the project is open read-only".into());
        }
        if changes.is_empty() {
            return Ok(());
        }
        let label = self.i18n.tr(label).to_string();
        let p = self.project.as_mut().ok_or("no project is open")?;
        p.session.commit(&label, changes).map_err(|e| e.to_string())
    }

    /// Route (CAB-046): the project's connections, or `only` those, routed through the
    /// network as one step.
    pub fn route(&mut self, only: Option<&[ObjectId]>) -> Result<Summary, String> {
        let p = self.project.as_ref().ok_or("no project is open")?;
        let root = p.root;
        let options = rt::Options::from_settings(&self.settings);
        let (changes, summary) =
            rt::route(&p.session.doc, root, only, &options, &self.completion());
        self.routing_step("Route", changes)?;
        let mut status = format!(
            "{} {}, {} {}",
            summary.routed,
            self.i18n.tr("routed"),
            summary.unrouted,
            self.i18n.tr("without a track")
        );
        for (problem, about) in &summary.messages {
            status.push_str(&format!("; {}: {about}", self.i18n.tr(problem.text())));
        }
        self.status = status;
        Ok(summary)
    }

    /// Route from a selection (CAB-046): of pages, functions, routing paths, cables or
    /// connections, wherever it was made.
    pub fn route_selection(&mut self, selection: &[ObjectId]) -> Result<Summary, String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let ids = rt::connections_in(doc, selection, &self.completion());
        if ids.is_empty() {
            return Err("The selection has no connections to route".into());
        }
        self.route(Some(&ids))
    }

    /// The Route command (CAB-046): what is selected in the editor, else the pages selected
    /// in the page navigator, else the project.
    fn route_command(&mut self) -> Result<Summary, String> {
        let selection: Vec<ObjectId> = if !self.element_selection.ids.is_empty() {
            self.element_selection.ids.iter().copied().collect()
        } else if !self.extra_selection.is_empty() {
            self.extra_selection
                .iter()
                .copied()
                .chain(self.selected_page)
                .collect()
        } else {
            return self.route(None);
        };
        self.route_selection(&selection)
    }

    /// UpdateSegmentsFilling (AUTO-042): every manual path's fill capacity.
    pub fn update_fill_capacities(&mut self) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let changes = rt::fill_capacities(doc);
        self.routing_step("Update fill capacities", changes)
    }

    /// The selected routing path on the page, if exactly one is selected.
    fn selected_path(&self) -> Option<ObjectId> {
        let doc = &self.session()?.doc;
        let paths: Vec<ObjectId> = self
            .element_selection
            .ids
            .iter()
            .copied()
            .filter(|id| doc.get(*id).is_some_and(tp::is_path))
            .collect();
        (paths.len() == 1).then(|| paths[0])
    }

    /// Opens Change route (CAB-056) listing every routed connection, those `on` holds
    /// chosen.
    pub(crate) fn reroute_dialog(
        &mut self,
        from: Option<ObjectId>,
        on: &[ObjectId],
    ) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let c = self.completion();
        let rows = doc
            .of_class(rt::CLASS)
            .filter(|r| rt::is_topology(r))
            .filter_map(|r| {
                let k = rt::routed_connection(r)?;
                let o = doc.get(k)?;
                // The ends name a connection that has neither cable nor designation yet.
                let end = |e| crate::definition_point_ui::end_label(self, e);
                let k_ref = seized_core::connection::ConnectionRef(o);
                let label = [
                    seized_core::device_tag::shown(doc, o, &c),
                    o.text(seized_core::connection_data::COLOR_KEY).to_string(),
                    format!("{} – {}", end(k_ref.source()), end(k_ref.target())),
                ]
                .join(" ");
                Some((k, label.trim().to_string(), on.contains(&k)))
            })
            .collect();
        self.dialog = Some(Dialog::Reroute(RerouteDialog {
            from,
            rows,
            to: None,
            clear: false,
        }));
        Ok(())
    }

    /// Opens Change route for the selected path (CAB-056): its connections preselected.
    pub fn open_reroute(&mut self) -> Result<(), String> {
        let from = self.selected_path().ok_or("Select one routing path")?;
        let on = self.connections_through(from);
        self.reroute_dialog(Some(from), &on)
    }

    fn connections_through(&self, path: ObjectId) -> Vec<ObjectId> {
        self.session().map_or_else(Vec::new, |s| {
            rt::through_path(&s.doc, path)
                .into_iter()
                .filter_map(rt::routed_connection)
                .collect()
        })
    }

    /// What pressing at `p` on `page` takes hold of to change a route (CAB-056).
    pub fn route_handle(
        &self,
        page: ObjectId,
        p: seized_geom::Point,
        tol: f64,
    ) -> Option<RouteHandle> {
        if !self.can_edit()
            || !self.settings.bool(rt::SHOW_SETTING)
            || !crate::topology_ui::is_topology_page(self, page)
        {
            return None;
        }
        let doc = &self.session()?.doc;
        let middle = doc.children(page).find(|o| {
            tp::is_path(o)
                && tp::middle(o).is_some_and(|m| m.distance(p) <= tol)
                && !rt::through_path(doc, o.id).is_empty()
        });
        if let Some(o) = middle {
            return Some(RouteHandle::Path(o.id));
        }
        rt::page_courses(doc, page)
            .into_iter()
            .filter(|c| !c.routed)
            .find(|c| {
                let line = seized_geom::Shape::Polyline {
                    points: c.points.clone(),
                    closed: false,
                    bulges: Vec::new(),
                };
                line.hit(p, tol, false)
            })
            .and_then(|c| c.routing_connection)
            .and_then(|id| rt::routed_connection(doc.get(id)?))
            .map(RouteHandle::Unrouted)
    }

    /// A drag of `handle` dropped at `p` (CAB-056): Change route onto the path there, or
    /// clearing the specification when there is none.
    pub fn drop_route(
        &mut self,
        page: ObjectId,
        handle: RouteHandle,
        p: seized_geom::Point,
        tol: f64,
    ) -> Result<(), String> {
        let to = self
            .session()
            .and_then(|s| tp::path_at(&s.doc, page, p, tol));
        let (from, on) = match handle {
            RouteHandle::Path(id) => (Some(id), self.connections_through(id)),
            RouteHandle::Unrouted(k) => (None, vec![k]),
        };
        if from.is_some() && to == from {
            return Ok(());
        }
        self.reroute_dialog(from, &on)?;
        if let Some(Dialog::Reroute(d)) = self.dialog.as_mut() {
            d.to = to;
            d.clear = to.is_none();
        }
        Ok(())
    }

    /// Change route's OK (CAB-056): the chosen connections take path `d.to` by
    /// specification, or lose theirs, and are routed again.
    pub fn apply_reroute(&mut self, d: &RerouteDialog) -> Result<(), String> {
        let ids: Vec<ObjectId> = d.rows.iter().filter(|r| r.2).map(|r| r.0).collect();
        let doc = &self.session().ok_or("no project is open")?.doc;
        let changes = if d.clear {
            rt::clear_specifications(doc, &ids)
        } else {
            rt::reroute_through(
                doc,
                &ids,
                d.to.ok_or("Choose the path the connections move to")?,
            )
        };
        self.routing_step("Change route", changes)?;
        self.route(Some(&ids)).map(|_| ())
    }

    /// The routing paths of the project with their DTs, for choosing a target.
    fn path_choices(&self) -> Vec<(ObjectId, String)> {
        let Some(s) = self.session() else {
            return Vec::new();
        };
        let c = self.completion();
        s.doc
            .of_class(seized_core::function::CLASS)
            .filter(|o| tp::is_path(o) && !rt::is_partial(o))
            .map(|o| (o.id, seized_core::device_tag::shown(&s.doc, o, &c)))
            .collect()
    }

    /// The Topology action (AUTO-042).
    fn topology_action(&mut self, c: &mut ActionContext) -> Result<(), ActionError> {
        match c.get("TYPE").unwrap_or("RouteConnections") {
            "RouteConnections" => {
                let s = self.route(None).map_err(ActionError::Failed)?;
                c.set(seized_core::action::RESULT, s.routed.to_string());
                Ok(())
            }
            "CreateFunctions" => {
                let n = self
                    .generate_topology_functions(&[])
                    .map_err(ActionError::Failed)?;
                c.set(seized_core::action::RESULT, n.to_string());
                Ok(())
            }
            other => Err(ActionError::InvalidArgument(format!(
                "Unknown TYPE {other}"
            ))),
        }
    }
}

/// The Change route dialog; true when it closes.
pub fn dialog_ui(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, d: &mut RerouteDialog) -> bool {
    let choices = state.path_choices();
    ui.label(i.tr("Routing connections that change route"));
    egui::ScrollArea::vertical()
        .max_height(260.0)
        .show(ui, |ui| {
            for (_, label, on) in &mut d.rows {
                ui.checkbox(on, label.as_str());
            }
        });
    ui.checkbox(&mut d.clear, i.tr("Clear the routing track specification"));
    let shown =
        d.to.and_then(|t| choices.iter().find(|(id, _)| *id == t))
            .map_or(String::new(), |(_, n)| n.clone());
    ui.add_enabled_ui(!d.clear, |ui| {
        egui::ComboBox::from_label(i.tr("New path"))
            .selected_text(shown)
            .show_ui(ui, |ui| {
                for (id, name) in choices.iter().filter(|(id, _)| Some(*id) != d.from) {
                    ui.selectable_value(&mut d.to, Some(*id), name);
                }
            });
    });
    let mut done = false;
    ui.horizontal(|ui| {
        if ui.button(i.tr("OK")).clicked() {
            match state.apply_reroute(d) {
                Ok(()) => done = true,
                Err(e) => state.status = e,
            }
        }
        if ui.button(i.tr("Cancel")).clicked() {
            done = true;
        }
    });
    done
}

pub fn register(r: &mut ActionRegistry<AppState>) {
    r.register(
        ActionDef::new(
            "topology.route",
            "Route",
            "Route the selected connections, or the project's, through the topology network",
        ),
        |s: &mut AppState, _| s.route_command().map(|_| ()).map_err(ActionError::Failed),
    );
    r.enabled_when("topology.route", AppState::can_edit);
    r.register(
        ActionDef::new(
            "topology.change_route",
            "Change route…",
            "Move connections routed through the selected path to another path",
        ),
        |s: &mut AppState, _| s.open_reroute().map_err(ActionError::Failed),
    );
    r.enabled_when("topology.change_route", |s| {
        s.can_edit() && s.selected_path().is_some()
    });
    const TOPOLOGY: &[Param] = &[
        Param::optional(
            "TYPE",
            "RouteConnections or CreateFunctions",
            "RouteConnections",
        )
        .one_of(&["RouteConnections", "CreateFunctions"]),
        Param::optional("PROJECTNAME", "The project; the open one when empty", ""),
    ];
    r.register(
        ActionDef::new(
            "Topology",
            "Topology",
            "Route the project's topology connections, or create topology functions",
        )
        .params(TOPOLOGY)
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, c| s.topology_action(c),
    );
    const PROJECT: &[Param] = &[Param::optional(
        "PROJECTNAME",
        "The project; the open one when empty",
        "",
    )];
    r.register(
        ActionDef::new(
            "UpdateSegmentsFilling",
            "Update fill capacities",
            "Compute the fill capacity of every manual routing path",
        )
        .params(PROJECT)
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, _| s.update_fill_capacities().map_err(ActionError::Failed),
    );
    const TEMPLATE: &[Param] = &[
        Param::optional("PROJECTNAME", "The project; the open one when empty", ""),
        Param::required("FILENAME", "The segment template file"),
        Param::optional("DESCRIPTION", "Its description (export)", ""),
    ];
    // API-053: segment templates are the segment definitions of pre-planning (PRE-006).
    r.register(
        ActionDef::new(
            "ExportSegmentsTemplate",
            "Export segment templates",
            "Export the project's segment definitions",
        )
        .params(TEMPLATE)
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, c| {
            let file = c.get("FILENAME").unwrap_or("").to_string();
            let ids: Vec<ObjectId> = s
                .session()
                .map(|p| {
                    seized_core::segments::definitions(&p.doc)
                        .into_iter()
                        .map(|o| o.id)
                        .collect()
                })
                .unwrap_or_default();
            s.export_segment_definitions(&ids, &file)
                .map_err(ActionError::Failed)
        },
    );
    r.register(
        ActionDef::new(
            "ImportSegmentsTemplate",
            "Import segment templates",
            "Import segment definitions the project lacks",
        )
        .params(TEMPLATE)
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, c| {
            let file = c.get("FILENAME").unwrap_or("").to_string();
            s.import_segment_definitions(&file)
                .map_err(ActionError::Failed)
        },
    );
    const ENGRAVING: &[Param] = &[
        Param::optional(
            "CABLE",
            "The cable DTs, separated by semicolons; empty: all",
            "",
        ),
        Param::optional("COMPLETE", "1: keep a shared mounting location", "0"),
    ];
    r.register(
        ActionDef::new(
            "EngravingText",
            "Engraving text",
            "Write the engraving text of cables from the device tags of their source and target",
        )
        .params(ENGRAVING)
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, c| {
            let dts: Vec<String> = c
                .get("CABLE")
                .unwrap_or("")
                .split(';')
                .map(str::trim)
                .filter(|d| !d.is_empty())
                .map(str::to_string)
                .collect();
            let n = s
                .write_engraving_texts(&dts, c.get("COMPLETE") == Some("1"))
                .map_err(ActionError::Failed)?;
            c.set(seized_core::action::RESULT, n.to_string());
            Ok(())
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::action::Channel;
    use seized_core::command::Change;
    use seized_core::page::PageType;
    use seized_core::value::Value;
    use seized_geom::Point;

    #[test]
    fn route_change_route_and_fill_capacities_from_the_app() {
        // CAB-046 acceptance: Route over the project fills the tracks of the eligible
        // connections; CAB-056: Change route moves the chosen one only; AUTO-042: the
        // Topology and UpdateSegmentsFilling actions.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        s.set_setting(tp::DIALOG_SETTING, Value::Bool(false))
            .unwrap();
        // Two coils facing each other autoconnect on the schematic.
        let ml = s
            .create_page("1", PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        let a = s
            .place_symbol(
                ml,
                Point::new(100.0, 200.0),
                "IEC_Symbol",
                1,
                seized_core::symbol::VariantName::A,
            )
            .unwrap();
        let b = s
            .place_symbol(
                ml,
                Point::new(100.0, 180.0),
                "IEC_Symbol",
                1,
                seized_core::symbol::VariantName::A,
            )
            .unwrap();
        s.update_connections(false).unwrap();
        let doc = &s.session().unwrap().doc;
        let wire = seized_core::connection::connections(doc)
            .next()
            .expect("a connection")
            .0
            .id;
        // Topology: both coils, two parallel paths between them.
        let topo = s.create_page("2", PageType::Topology, "", "", "").unwrap();
        s.drop_functions(topo, vec![a, b]);
        s.pick_with(topo, Point::new(0.0, 0.0), 1.0, false).unwrap();
        s.pick_with(topo, Point::new(100.0, 0.0), 1.0, false)
            .unwrap();
        s.start_tool(crate::tools::Tool::RoutingPoint { structure: false });
        s.pick_with(topo, Point::new(50.0, 50.0), 1.0, false)
            .unwrap();
        s.tools.cancel();
        for points in [
            vec![Point::new(0.0, 0.0), Point::new(100.0, 0.0)],
            vec![Point::new(0.0, 0.0), Point::new(50.0, 50.0)],
            vec![Point::new(50.0, 50.0), Point::new(100.0, 0.0)],
        ] {
            s.start_tool(crate::tools::Tool::RoutingPath {
                points: Vec::new(),
                existing: None,
            });
            for p in points {
                s.pick_with(topo, p, 1.0, false).unwrap();
            }
        }
        let mut c = ActionContext::from([("TYPE", "RouteConnections")]);
        s.run_action(Some(Channel::Script), "Topology", &mut c)
            .unwrap();
        assert_eq!(c.get(seized_core::action::RESULT), Some("1"));
        let doc = &s.session().unwrap().doc;
        let routed = rt::routing_connection_of(doc, wire).expect("routed");
        let direct = tp::track(routed);
        assert_eq!(direct.len(), 1, "the straight path is the shortest");
        // Change route: from the straight path to the first of the detour.
        s.element_selection.page = Some(topo);
        s.element_selection.ids = [direct[0]].into_iter().collect();
        s.open_reroute().unwrap();
        let Some(Dialog::Reroute(mut d)) = s.dialog.take() else {
            panic!("the dialog")
        };
        assert_eq!(d.rows.len(), 1);
        let detour = s
            .path_choices()
            .into_iter()
            .map(|(id, _)| id)
            .find(|id| *id != direct[0])
            .unwrap();
        d.to = Some(detour);
        s.apply_reroute(&d).unwrap();
        let doc = &s.session().unwrap().doc;
        let routed = rt::routing_connection_of(doc, wire).unwrap();
        assert_eq!(tp::track(routed).len(), 2);
        assert!(tp::track(routed).contains(&detour));
        // Fill capacities.
        s.project
            .as_mut()
            .unwrap()
            .session
            .commit(
                "cs",
                vec![Change::set(
                    detour,
                    rt::PATH_CROSS_SECTION_KEY,
                    Value::Dec(10.0),
                )],
            )
            .unwrap();
        s.run_action(
            Some(Channel::Script),
            "UpdateSegmentsFilling",
            &mut ActionContext::new(),
        )
        .unwrap();
        assert!(
            !s.session()
                .unwrap()
                .doc
                .get(detour)
                .unwrap()
                .text(rt::FILL_KEY)
                .is_empty()
        );
        // API-053: CreateFunctions generates at structure routing points; this project
        // has none, so nothing.
        let mut c = ActionContext::from([("TYPE", "CreateFunctions")]);
        s.run_action(Some(Channel::Script), "Topology", &mut c)
            .unwrap();
        assert_eq!(c.get(seized_core::action::RESULT), Some("0"));
    }
}
