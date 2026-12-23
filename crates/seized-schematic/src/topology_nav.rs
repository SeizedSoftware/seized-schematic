//! The topology navigator (T7.19, ADR-0110; spec CAB-058, CAB-062): routing paths, routing
//! points and targets with their predefined filters, and the Cables / connections of a
//! routing path.

use eframe::egui;
use seized_core::action::ActionRegistry;
use seized_core::object::ObjectId;
use seized_core::report_topology as rt;
use seized_core::topology::{self as tp, NavKind};

use crate::state::AppState;

/// The navigator's state (CAB-058).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TopologyNav {
    /// The predefined filter: paths, points or targets only; none shows all.
    pub only: Option<NavKind>,
    pub find: String,
    pub selected: Vec<ObjectId>,
    /// The routing path whose Cables / connections dialog is open (CAB-062).
    pub contents: Option<ObjectId>,
    /// The Generate topology functions dialog (CAB-063).
    pub generate: Option<GenerateDialog>,
    /// The order lengths window (CAB-050).
    pub order_lengths: bool,
}

/// The Generate topology functions dialog of a structure routing point (CAB-063): main
/// functions without topology on the left, those connected to the point on the right.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct GenerateDialog {
    pub point: ObjectId,
    pub available: Vec<(ObjectId, String)>,
    pub connected: Vec<(ObjectId, String)>,
    pub left: Vec<ObjectId>,
    pub right: Vec<ObjectId>,
}

impl GenerateDialog {
    /// The arrow buttons: the selection of one side moved to the other.
    pub fn move_selected(&mut self, to_connected: bool) {
        let (from, to, sel) = if to_connected {
            (&mut self.available, &mut self.connected, &mut self.left)
        } else {
            (&mut self.connected, &mut self.available, &mut self.right)
        };
        let moved: Vec<(ObjectId, String)> = from
            .iter()
            .filter(|(id, _)| sel.contains(id))
            .cloned()
            .collect();
        from.retain(|(id, _)| !sel.contains(id));
        to.extend(moved);
        sel.clear();
    }
}

/// A row of the Cables / connections dialog (CAB-062).
#[derive(Debug, Clone, PartialEq)]
pub struct ContentRow {
    pub id: ObjectId,
    pub cable: bool,
    pub name: String,
    pub source: String,
    pub target: String,
    pub track: String,
}

impl AppState {
    fn topology_step(
        &mut self,
        label: &str,
        changes: Vec<seized_core::command::Change>,
    ) -> Result<(), String> {
        if changes.is_empty() {
            return Ok(());
        }
        if !self.can_edit() {
            return Err("the project is open read-only".into());
        }
        let label = self.i18n.tr(label).to_string();
        let p = self.project.as_mut().ok_or("no project is open")?;
        p.session.commit(&label, changes).map_err(|e| e.to_string())
    }

    /// CAB-055 automatic: topology functions generated at structure routing points
    /// `points` (all when empty); the count of functions generated.
    pub fn generate_topology_functions(&mut self, points: &[ObjectId]) -> Result<usize, String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let changes = seized_core::topology_structures::generate_automatic(
            doc,
            points,
            &self.completion(),
            &self.display_format(),
        )?;
        let n = changes
            .iter()
            .filter(|c| matches!(c, seized_core::command::Change::Insert(_)))
            .count()
            / 2;
        self.topology_step("Generate topology functions", changes)?;
        Ok(n)
    }

    /// CAB-063: the dialog of structure routing point `point`.
    pub fn open_generate_dialog(&mut self, point: ObjectId) -> Result<(), String> {
        use seized_core::topology_structures as ts;
        let c = self.completion();
        let doc = &self.session().ok_or("no project is open")?.doc;
        let o = doc.get(point).ok_or("the point no longer exists")?;
        if !tp::is_structure_routing_point(o) {
            return Err("Topology functions are generated at structure routing points".into());
        }
        let name = |o: &seized_core::object::Object| seized_core::device_tag::shown(doc, o, &c);
        // A generated topology function stands for its device's main function.
        let connected = ts::generated(doc, point)
            .into_iter()
            .map(|(t, _)| {
                let key = seized_core::function::Function(t).device_key(&c);
                let main = doc
                    .of_class(seized_core::function::CLASS)
                    .find(|f| {
                        !tp::is_topology_function(f)
                            && seized_core::function::Function(f).device_key(&c) == key
                    })
                    .unwrap_or(t);
                (main.id, name(main))
            })
            .collect();
        let available = ts::candidates(doc, o, &c)
            .into_iter()
            .map(|f| (f.id, name(f)))
            .collect();
        self.topology_nav.generate = Some(GenerateDialog {
            point,
            available,
            connected,
            ..Default::default()
        });
        Ok(())
    }

    /// CAB-063 OK: the point's generated functions become those on the right.
    pub fn apply_generate_dialog(&mut self) -> Result<(), String> {
        let d = self
            .topology_nav
            .generate
            .clone()
            .ok_or("The dialog is not open")?;
        let doc = &self.session().ok_or("no project is open")?.doc;
        let wanted: Vec<ObjectId> = d.connected.iter().map(|(id, _)| *id).collect();
        let changes = seized_core::topology_structures::set_connected(
            doc,
            d.point,
            &wanted,
            &self.completion(),
        )?;
        self.topology_step("Generate topology functions", changes)?;
        self.topology_nav.generate = None;
        Ok(())
    }

    /// API-053 EngravingText: the engraving texts of cables `dts` (all when empty);
    /// how many were written.
    pub fn write_engraving_texts(
        &mut self,
        dts: &[String],
        complete: bool,
    ) -> Result<usize, String> {
        use seized_core::cable;
        let c = self.completion();
        let lang = self.lang.clone();
        let doc = &self.session().ok_or("no project is open")?.doc;
        let mut changes = Vec::new();
        for k in cable::cables(doc, &c) {
            if !dts.is_empty() && !dts.iter().any(|d| k.dt == *d || k.dt.ends_with(d.as_str())) {
                continue;
            }
            let (Some(text), Some(main)) =
                (cable::engraving_text(doc, &k, complete, &c), k.main(doc))
            else {
                continue;
            };
            changes.push(seized_core::command::Change::set(
                main,
                cable::ENGRAVING_KEY,
                seized_core::value::Value::MlText(seized_core::value::MlText::single(
                    lang.clone(),
                    text,
                )),
            ));
        }
        let n = changes.len();
        self.topology_step("Engraving text", changes)?;
        Ok(n)
    }

    /// CAB-062: what passes routing path `path`, a complete cable once.
    pub fn path_contents(&self, path: ObjectId) -> Vec<ContentRow> {
        let Some(s) = self.session() else {
            return Vec::new();
        };
        let (doc, c) = (&s.doc, self.completion());
        let shown = |o: Option<&seized_core::object::Object>| {
            o.map(|o| seized_core::device_tag::shown(doc, o, &c))
                .unwrap_or_default()
        };
        rt::passing(doc, Some(path), &c)
            .iter()
            .map(|p| ContentRow {
                id: p.object.id,
                cable: p.cable,
                name: rt::name(doc, p, &c),
                source: shown(p.source),
                target: shown(p.target),
                track: p
                    .track
                    .iter()
                    .filter_map(|id| doc.get(*id))
                    .map(|o| seized_core::device_tag::shown(doc, o, &c))
                    .collect::<Vec<_>>()
                    .join(";"),
            })
            .collect()
    }
}

fn kind_label(k: NavKind) -> &'static str {
    match k {
        NavKind::Path => "Routing path",
        NavKind::Point => "Routing point",
        NavKind::Target => "Target",
    }
}

/// What a click in the navigator asks for.
enum Ask {
    Generate(ObjectId),
    GenerateAutomatic(ObjectId),
    GoTo(ObjectId),
    Properties(ObjectId, bool),
    Contents(ObjectId),
    Route,
}

/// The navigator panel (CAB-058).
pub fn show(state: &mut AppState, ui: &mut egui::Ui) {
    let i = state.i18n.clone();
    if state.session().is_none() {
        ui.label(i.tr("No project is open."));
        return;
    }
    let mut nav = state.topology_nav.clone();
    ui.horizontal(|ui| {
        ui.selectable_value(&mut nav.only, None, i.tr("All"));
        for k in [NavKind::Path, NavKind::Point, NavKind::Target] {
            ui.selectable_value(&mut nav.only, Some(k), i.tr(kind_label(k)));
        }
    });
    ui.horizontal(|ui| {
        ui.label(i.tr("Find"));
        ui.text_edit_singleline(&mut nav.find);
        if ui.button(i.tr("Order lengths…")).clicked() {
            nav.order_lengths = true;
        }
    });
    let c = state.completion();
    let doc = &state.session().expect("checked above").doc;
    let find = nav.find.to_lowercase();
    let rows: Vec<(NavKind, String, ObjectId)> = tp::navigator(doc, nav.only, &c)
        .into_iter()
        .filter(|(_, name, _)| find.is_empty() || name.to_lowercase().contains(&find))
        .map(|(k, name, o)| (k, name, o.id))
        .collect();
    let mut ask: Option<Ask> = None;
    egui::ScrollArea::vertical().show(ui, |ui| {
        for (k, name, id) in &rows {
            let on = nav.selected.contains(id);
            let text = format!("[{}] {name}", i.tr(kind_label(*k)));
            let r = ui.selectable_label(on, text);
            if r.clicked() {
                if ui.input(|inp| inp.modifiers.command) {
                    if on {
                        nav.selected.retain(|x| x != id);
                    } else {
                        nav.selected.push(*id);
                    }
                } else {
                    nav.selected = vec![*id];
                }
            }
            if r.double_clicked() {
                ask = Some(Ask::GoTo(*id));
            }
            r.context_menu(|ui| {
                if ui.button(i.tr("Go to (graphic)")).clicked() {
                    ask = Some(Ask::GoTo(*id));
                    ui.close();
                }
                if *k == NavKind::Path && ui.button(i.tr("Cables / connections…")).clicked() {
                    ask = Some(Ask::Contents(*id));
                    ui.close();
                }
                if ui.button(i.tr("Route")).clicked() {
                    ask = Some(Ask::Route);
                    ui.close();
                }
                let srp = doc.get(*id).is_some_and(tp::is_structure_routing_point);
                if srp && ui.button(i.tr("Generate topology functions…")).clicked() {
                    ask = Some(Ask::Generate(*id));
                    ui.close();
                }
                if srp
                    && ui
                        .button(i.tr("Generate functions automatically"))
                        .clicked()
                {
                    ask = Some(Ask::GenerateAutomatic(*id));
                    ui.close();
                }
                if ui.button(i.tr("Properties")).clicked() {
                    ask = Some(Ask::Properties(*id, false));
                    ui.close();
                }
                if ui.button(i.tr("Properties (global)")).clicked() {
                    ask = Some(Ask::Properties(*id, true));
                    ui.close();
                }
            });
        }
    });
    state.topology_nav = nav;
    match ask {
        Some(Ask::Generate(id)) => {
            if let Err(e) = state.open_generate_dialog(id) {
                state.status = e;
            }
        }
        Some(Ask::GenerateAutomatic(id)) => match state.generate_topology_functions(&[id]) {
            Ok(n) => state.status = format!("{} {n}", i.tr("Topology functions generated:")),
            Err(e) => state.status = e,
        },
        Some(Ask::GoTo(id)) => {
            if let Err(e) = state.go_to_function(id) {
                state.status = e;
            }
        }
        Some(Ask::Properties(id, global)) => state.open_properties(id, global),
        Some(Ask::Contents(id)) => state.topology_nav.contents = Some(id),
        Some(Ask::Route) => match state.route(None) {
            Ok(s) => {
                state.status = format!("{} {}", i.tr("Connections routed:"), s.routed);
            }
            Err(e) => state.status = e,
        },
        None => {}
    }
}

/// The Generate topology functions window (CAB-063) and the order lengths (CAB-050).
pub fn extra_windows(state: &mut AppState, ctx: &egui::Context) {
    let i = state.i18n.clone();
    if let Some(mut d) = state.topology_nav.generate.take() {
        let (mut ok, mut cancel) = (false, false);
        egui::Window::new(i.tr("Generate topology functions"))
            .collapsible(false)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let list = |ui: &mut egui::Ui,
                                title: &str,
                                items: &[(ObjectId, String)],
                                sel: &mut Vec<ObjectId>| {
                        ui.vertical(|ui| {
                            ui.strong(i.tr(title));
                            egui::ScrollArea::vertical()
                                .id_salt(title)
                                .max_height(260.0)
                                .show(ui, |ui| {
                                    for (id, name) in items {
                                        let on = sel.contains(id);
                                        if ui.selectable_label(on, name).clicked() {
                                            if on {
                                                sel.retain(|x| x != id);
                                            } else {
                                                sel.push(*id);
                                            }
                                        }
                                    }
                                });
                        });
                    };
                    list(
                        ui,
                        "Main functions without topology",
                        &d.available,
                        &mut d.left,
                    );
                    ui.vertical(|ui| {
                        if ui.button(">").clicked() {
                            d.move_selected(true);
                        }
                        if ui.button("<").clicked() {
                            d.move_selected(false);
                        }
                    });
                    list(
                        ui,
                        "Connected topology functions",
                        &d.connected,
                        &mut d.right,
                    );
                });
                ui.horizontal(|ui| {
                    ok = ui.button(i.tr("OK")).clicked();
                    cancel = ui.button(i.tr("Cancel")).clicked();
                });
            });
        if !cancel {
            state.topology_nav.generate = Some(d);
        }
        if ok && let Err(e) = state.apply_generate_dialog() {
            state.status = e;
        }
    }
    if state.topology_nav.order_lengths {
        let rows = state
            .session()
            .map(|s| seized_core::routing::order_lengths(&s.doc))
            .unwrap_or_default();
        let mut open = true;
        egui::Window::new(i.tr("Order lengths"))
            .open(&mut open)
            .show(ctx, |ui| {
                egui::Grid::new("order_lengths")
                    .striped(true)
                    .show(ui, |ui| {
                        for h in [
                            "Part number",
                            "Total length",
                            "Delivery length",
                            "Units",
                            "Order length",
                        ] {
                            ui.strong(i.tr(h));
                        }
                        ui.end_row();
                        for r in &rows {
                            ui.label(&r.part);
                            ui.label(format!("{:.0} mm", r.total));
                            ui.label(r.delivery.map(|d| format!("{d:.0} mm")).unwrap_or_default());
                            ui.label(r.units().map(|u| u.to_string()).unwrap_or_default());
                            ui.label(r.metres().map(|m| format!("{m} m")).unwrap_or_default());
                            ui.end_row();
                        }
                    });
            });
        state.topology_nav.order_lengths = open;
    }
}

/// The Cables / connections window of a routing path (CAB-062).
pub fn contents_window(state: &mut AppState, ctx: &egui::Context) {
    let Some(path) = state.topology_nav.contents else {
        return;
    };
    let i = state.i18n.clone();
    let rows = state.path_contents(path);
    let title = state
        .session()
        .and_then(|s| s.doc.get(path))
        .map(|o| {
            seized_core::device_tag::shown(
                &state.session().expect("open").doc,
                o,
                &state.completion(),
            )
        })
        .unwrap_or_default();
    let mut open = true;
    let mut ask: Option<(ObjectId, u8)> = None;
    egui::Window::new(format!("{}: {title}", i.tr("Cables / connections")))
        .id(egui::Id::unique("path_contents_window"))
        .open(&mut open)
        .show(ctx, |ui| {
            egui::Grid::new("path_contents")
                .striped(true)
                .show(ui, |ui| {
                    for h in ["DT", "Source", "Target", "Routing track"] {
                        ui.strong(i.tr(h));
                    }
                    ui.end_row();
                    for r in &rows {
                        let l = ui.selectable_label(false, &r.name);
                        l.context_menu(|ui| {
                            if r.cable && ui.button(i.tr("Edit cable…")).clicked() {
                                ask = Some((r.id, 0));
                                ui.close();
                            }
                            if ui.button(i.tr("Properties")).clicked() {
                                ask = Some((r.id, 1));
                                ui.close();
                            }
                            if ui.button(i.tr("Properties (global)")).clicked() {
                                ask = Some((r.id, 2));
                                ui.close();
                            }
                        });
                        ui.label(&r.source);
                        ui.label(&r.target);
                        ui.label(&r.track);
                        ui.end_row();
                    }
                });
        });
    if !open {
        state.topology_nav.contents = None;
    }
    match ask {
        Some((id, 0)) => match state.edit_cable_dialog(id) {
            Ok(d) => state.dialog = Some(crate::state::Dialog::EditCable(d)),
            Err(e) => state.status = e,
        },
        Some((id, k)) => state.open_properties(id, k == 2),
        None => {}
    }
}

pub fn register(r: &mut ActionRegistry<AppState>) {
    r.register(
        seized_core::action::ActionDef::new(
            "data.topology_navigator",
            "Topology",
            "Open the topology navigator: routing paths, routing points and targets",
        ),
        |s: &mut AppState, _| {
            crate::dock::toggle_panel(&mut s.dock, &mut s.flyouts, crate::dock::Tab::Topology);
            Ok(())
        },
    );
    r.enabled_when("data.topology_navigator", AppState::has_project);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::command::Change;
    use seized_core::identifier::Block;
    use seized_core::value::Value;

    #[test]
    fn a_routing_path_lists_a_complete_cable_once() {
        // CAB-062 acceptance through the app's dialog rows.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let page = s
            .create_page("1", seized_core::PageType::Topology, "", "", "")
            .unwrap();
        let c = s.completion();
        let doc = &s.session().unwrap().doc;
        let pt = seized_geom::Point::new;
        let tag = |dt: &str| vec![(Block::Device, dt.to_string())];
        let commit = |s: &mut AppState, ch: Vec<Change>| {
            s.project.as_mut().unwrap().session.commit("t", ch).unwrap();
        };
        let (a, ch) =
            tp::new_routing_point(doc, page, pt(0.0, 0.0), false, &tag("RP1"), &c).unwrap();
        commit(&mut s, ch);
        let doc = &s.session().unwrap().doc;
        let (b, ch) =
            tp::new_routing_point(doc, page, pt(100.0, 0.0), false, &tag("RP2"), &c).unwrap();
        commit(&mut s, ch);
        let doc = &s.session().unwrap().doc;
        let (path, ch) =
            tp::new_path(doc, page, &[pt(0.0, 0.0), pt(100.0, 0.0)], &tag("P1"), &c).unwrap();
        commit(&mut s, ch);
        // Two connections of cable W1 and their routing connections through the path.
        let root = s.project.as_ref().unwrap().root;
        let mut ch = Vec::new();
        let mut ks = Vec::new();
        for _ in 0..2 {
            let mut k = seized_core::object::Object::new(seized_core::connection::CLASS);
            k.parent = Some(root);
            for (key, v) in [
                (
                    seized_core::connection::SOURCE_FUNCTION_KEY,
                    Value::Text(a.to_string()),
                ),
                (seized_core::connection::SOURCE_POINT_KEY, Value::Int(1)),
                (
                    seized_core::connection::TARGET_FUNCTION_KEY,
                    Value::Text(b.to_string()),
                ),
                (seized_core::connection::TARGET_POINT_KEY, Value::Int(1)),
                (Block::Device.key(), Value::Text("W1".into())),
            ] {
                k.props.insert_raw(key, 0, v);
            }
            let mut r = seized_core::object::Object::new(seized_core::routing::CLASS);
            r.parent = Some(root);
            r.props.insert_raw(
                seized_core::routing::ROUTED_KEY,
                0,
                Value::Text(k.id.to_string()),
            );
            r.props
                .insert_raw(tp::TRACK_IDS_KEY, 0, Value::Text(path.to_string()));
            ks.push(k.id);
            ch.extend([Change::Insert(k), Change::Insert(r)]);
        }
        commit(&mut s, ch);
        let doc = &s.session().unwrap().doc;
        let (w, ch) =
            seized_core::cable::new_line(doc, page, pt(0.0, 50.0), pt(50.0, 50.0), false, &c)
                .unwrap();
        commit(&mut s, ch);
        commit(
            &mut s,
            vec![Change::set(
                w,
                Block::Device.key(),
                Value::Text("W1".into()),
            )],
        );
        let rows = s.path_contents(path);
        assert_eq!(rows.len(), 1, "{rows:?}");
        assert!(rows[0].cable);
        assert!(rows[0].track.ends_with("P1"));
    }

    #[test]
    fn three_devices_moved_and_confirmed_become_unplaced_topology_functions() {
        // CAB-063 acceptance: moving three devices to the connected list and confirming
        // creates three unplaced topology functions linked to the point.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let page = s
            .create_page("1", seized_core::PageType::Topology, "", "", "")
            .unwrap();
        let c = s.completion();
        let root = s.project.as_ref().unwrap().root;
        let loc = |dt: &str| {
            vec![
                (Block::LocationDesignation, "O1".to_string()),
                (Block::Device, dt.to_string()),
            ]
        };
        let doc = &s.session().unwrap().doc;
        let (srp, ch) = tp::new_routing_point(
            doc,
            page,
            seized_geom::Point::new(0.0, 0.0),
            true,
            &loc("SRP1"),
            &c,
        )
        .unwrap();
        s.project.as_mut().unwrap().session.commit("p", ch).unwrap();
        const COIL: &str = "electrical_engineering/coils_contacts_and_protective_circuits/coil/coil_2_connection_points/coil_general";
        for dt in ["K1", "K2", "K3", "K4"] {
            let doc = &s.session().unwrap().doc;
            let (f, mut ch) = seized_core::function::create(doc, root, COIL, &loc(dt), &c).unwrap();
            ch.push(Change::set(
                f,
                seized_core::function::MAIN_KEY,
                Value::Bool(true),
            ));
            s.project.as_mut().unwrap().session.commit("f", ch).unwrap();
        }
        s.open_generate_dialog(srp).unwrap();
        let d = s.topology_nav.generate.as_mut().unwrap();
        assert_eq!(d.available.len(), 4);
        d.left = d.available.iter().take(3).map(|(id, _)| *id).collect();
        d.move_selected(true);
        assert_eq!((d.available.len(), d.connected.len()), (1, 3));
        s.apply_generate_dialog().unwrap();
        let doc = &s.session().unwrap().doc;
        let made = seized_core::topology_structures::generated(doc, srp);
        assert_eq!(made.len(), 3);
        assert!(
            made.iter()
                .all(|(t, p)| !seized_core::function::Function(t).is_placed(doc) && p.is_some())
        );
        // Reopened, the dialog shows them connected; moving one back removes it.
        s.open_generate_dialog(srp).unwrap();
        let d = s.topology_nav.generate.as_mut().unwrap();
        assert_eq!((d.available.len(), d.connected.len()), (1, 3));
        d.right = vec![d.connected[0].0];
        d.move_selected(false);
        s.apply_generate_dialog().unwrap();
        let doc = &s.session().unwrap().doc;
        assert_eq!(
            seized_core::topology_structures::generated(doc, srp).len(),
            2
        );
    }
}
