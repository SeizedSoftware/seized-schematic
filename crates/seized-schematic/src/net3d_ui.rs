//! Net optimisation in the 3D view (T14.10, ADR-0243; spec RTE-029, RTE-030): the dialog of
//! the automatic one with the preview of its result, and daisy chains clicked from placement
//! to placement.

use std::collections::{BTreeMap, HashMap};

use eframe::egui;
use seized_core::connection::{self, End};
use seized_core::connection_data as cd;
use seized_core::net_chain as nc;
use seized_core::object::{Object, ObjectId};
use seized_core::route3d;

use crate::i18n::I18n;
use crate::pick3d_ui::{LINE_COLOR, PREVIEW_COLOR, Pick, line};
use crate::state::AppState;
use crate::viewport3d::{Highlight, Mark3d};

const PREVIEW_TABLE: &str = "net_preview";
/// The columns of the preview (RTE-029).
const COLUMNS: [&str; 9] = [
    "Row",
    "Status",
    "Source",
    "Target",
    "Connection designation",
    "DT",
    "Colour / number",
    "Cross-section / diameter",
    "Part number [1]",
];

#[derive(Debug, Default)]
pub struct NetUi {
    options: nc::Options,
    /// Every net of the project, not only the selected ones.
    entire_project: bool,
    open: bool,
    preview: Option<(nc::Preview, Vec<[String; 8]>)>,
    sort: crate::table::Sort,
    manual: Option<Manual>,
    /// The net points of the placement clicked, to choose one of, and where they are listed.
    choice: Option<(Vec<End>, egui::Pos2)>,
    ring: bool,
    /// Do not route what the chains connect.
    unrouted: bool,
}

/// The daisy chains being clicked.
#[derive(Debug)]
struct Manual {
    net: nc::Net,
    /// The items its points are at.
    items: BTreeMap<ObjectId, Vec<End>>,
    chains: Vec<Vec<End>>,
    /// Whether every point is joined: the last dialog is open.
    done: bool,
}

impl Manual {
    fn new(state: &AppState, net: nc::Net) -> Option<Manual> {
        let doc = &state.session()?.doc;
        let c = state.completion();
        let mut items: BTreeMap<ObjectId, Vec<End>> = BTreeMap::new();
        for e in &net.points {
            let (item, _) = route3d::placement_of(doc, e.function, &c)?;
            items.entry(item.id).or_default().push(*e);
        }
        Some(Manual {
            net,
            items,
            chains: vec![Vec::new()],
            done: false,
        })
    }

    /// How many wires the chains lead to `e`.
    fn wires_at(&self, e: &End) -> usize {
        let pairs = self.chains.iter().flat_map(|c| c.windows(2));
        pairs.flatten().filter(|x| *x == e).count()
    }

    fn position(&self, e: &End) -> Option<seized_geom::view3d::Vec3> {
        let k = self.net.points.iter().position(|p| p == e)?;
        Some(self.net.positions.as_ref()?[k])
    }
}

impl AppState {
    /// The connections chosen in the lists or the view, and those at the selected items.
    pub(crate) fn chosen_connections(&self) -> Vec<ObjectId> {
        let mut out = self.marked_wires();
        let Some(doc) = self.session().map(|s| &s.doc) else {
            return out;
        };
        let c = self.completion();
        let items = &self.selection3d;
        if !items.is_empty() {
            let at_item = |e: End| {
                let placed = route3d::placement_of(doc, e.function, &c);
                placed.is_some_and(|(item, _)| items.contains(&item.id))
            };
            let at_items = connection::connections(doc)
                .filter(|k| [k.source(), k.target()].into_iter().flatten().any(at_item));
            out.extend(at_items.map(|k| k.0.id));
        }
        out.sort();
        out.dedup();
        out
    }

    /// Stores what a wiring tool changed. These are operations of the program: they write the
    /// read-only function definition and data the update derives, as the cable sync does
    /// (ADR-0135).
    pub(crate) fn commit_wiring(
        &mut self,
        label: &str,
        changes: Vec<seized_core::command::Change>,
    ) -> Result<(), String> {
        let label = self.i18n.tr(label).to_string();
        let project = self.project.as_mut().ok_or("no project is open")?;
        let stored = project.session.commit_system(&label, changes);
        stored.map_err(|e| e.to_string())
    }

    /// OK of the Optimize nets dialog: what it would make of the chosen nets.
    fn preview_nets(&mut self) -> Result<(), String> {
        let chosen = (!self.net_ui.entire_project).then(|| self.chosen_connections());
        if chosen.as_ref().is_some_and(Vec::is_empty) {
            return Err("Select the connections or items of a net".into());
        }
        let routing = self.routing_options_3d();
        let doc = &self.session().ok_or("no project is open")?.doc;
        let c = self.completion();
        let preview = nc::optimise(doc, chosen.as_deref(), &self.net_ui.options, &routing, &c);
        // RTE-029: what is too large is skipped, and the system messages say so.
        for (e, count) in &preview.skipped {
            let text = self
                .i18n
                .tr("The net at {point} has {n} connections, more than the maximum: skipped")
                .replace(
                    "{point}",
                    &crate::definition_point_ui::end_label(self, Some(*e)),
                )
                .replace("{n}", &count.to_string());
            self.log_message(
                seized_store::system_log::modules::APPLICATION,
                1,
                seized_store::system_log::Severity::Warning,
                &text,
                None,
            );
        }
        if preview.plans.is_empty() {
            return Err(if preview.skipped.is_empty() {
                "No complete net of that size is selected".into()
            } else {
                "Every net is above the maximum; see the system messages".into()
            });
        }
        let rows = self.preview_rows(&preview);
        self.net_ui.preview = Some((preview, rows));
        self.net_ui.open = false;
        Ok(())
    }

    /// The connections each net gets, or has where it stays.
    fn preview_rows(&self, preview: &nc::Preview) -> Vec<[String; 8]> {
        let Some(doc) = self.session().map(|s| &s.doc) else {
            return Vec::new();
        };
        let i = &self.i18n;
        let end = |e: Option<End>| crate::definition_point_ui::end_label(self, e);
        let row = |status: &str, o: &Object, a: Option<End>, b: Option<End>| {
            let part = seized_core::part_reference::references(doc, o.id);
            let tag = seized_core::device_tag::blocks_of(o);
            [
                i.tr(status).to_string(),
                end(a),
                end(b),
                o.text(cd::DESIGNATION_KEY).to_string(),
                seized_core::device_tag::full(&tag, &self.completion().syntax),
                o.text(cd::COLOR_KEY).to_string(),
                cd::cross_section_text(o),
                part.first().map_or(String::new(), |r| {
                    r.text(seized_core::part_reference::NUMBER_KEY).to_string()
                }),
            ]
        };
        let mut out = Vec::new();
        for plan in &preview.plans {
            let mut now = plan.net.connections.iter().filter_map(|id| doc.get(*id));
            if plan.status == nc::Status::New {
                // The first connection's data are those of all.
                let Some(first) = now.next() else { continue };
                let new = plan.pairs.iter();
                out.extend(new.map(|(a, b)| row("New", first, Some(*a), Some(*b))));
            } else {
                out.extend(now.map(|o| {
                    let k = connection::ConnectionRef(o);
                    row("Cannot be optimized", o, k.source(), k.target())
                }));
            }
        }
        out
    }

    /// Stores net plans and, when `route`, routes the new chains; the wires they replace lose
    /// their routes.
    fn apply_net_plans(&mut self, plans: &[nc::Plan], route: bool) -> Result<(), String> {
        let s = self.session().ok_or("no project is open")?;
        let (changes, new) = nc::apply(&s.doc, plans, &s.connections)?;
        let replaced = plans
            .iter()
            .filter(|p| p.status == nc::Status::New)
            .flat_map(|p| p.net.connections.iter().copied());
        let ids: Vec<ObjectId> = new.into_iter().chain(replaced).collect();
        if ids.is_empty() {
            return Ok(());
        }
        self.commit_wiring("Optimize nets", changes)?;
        if route {
            self.route_3d(Some(&ids))?;
        }
        Ok(())
    }

    /// Manual net optimisation begins (RTE-030), on the net chosen, else on that of the first
    /// placement clicked.
    pub(crate) fn manual_net_started(&mut self) {
        let chosen = self.chosen_connections();
        let c = self.completion();
        let nets = self.session().map_or(Vec::new(), |s| nc::nets(&s.doc, &c));
        let mut of_chosen = nets
            .into_iter()
            .filter(|n| n.positions.is_some() && n.connections.iter().any(|k| chosen.contains(k)));
        let one = of_chosen.next().filter(|_| of_chosen.next().is_none());
        self.net_ui.manual = one.and_then(|net| Manual::new(self, net));
        self.net_ui.choice = None;
    }

    /// The command was given up, unless its last dialog is what comes next.
    pub(crate) fn manual_net_cancelled(&mut self) {
        self.net_ui.choice = None;
        if self.net_ui.manual.as_ref().is_some_and(|m| !m.done) {
            self.net_ui.manual = None;
        }
    }

    /// A placement or one of its connection points clicked at `at` on the screen: the next
    /// point of the chain.
    pub(crate) fn manual_net_click(&mut self, p: &Pick, at: egui::Pos2) -> Result<(), String> {
        let c = self.completion();
        let doc = &self.session().ok_or("no project is open")?.doc;
        let item = p.item.ok_or("Pick a placement")?;
        let ends: Vec<End> = match &self.net_ui.manual {
            Some(m) => m.items.get(&item).cloned().unwrap_or_default(),
            None => nc::nets(doc, &c)
                .into_iter()
                .filter(|n| n.positions.is_some() && n.connections.len() > 1)
                .flat_map(|n| n.points)
                .filter(|e| {
                    let placed = route3d::placement_of(doc, e.function, &c);
                    placed.is_some_and(|(o, _)| o.id == item)
                })
                .collect(),
        };
        // A connection point clicked itself is the one.
        let named = p.point.and_then(|id| {
            let points = seized_core::routing3d::points(doc, doc.get(item)?, &c);
            let point = points.into_iter().find(|x| x.id == id)?;
            let named = |e: &&End| {
                let f = doc.get(e.function);
                f.is_some_and(|f| {
                    seized_core::routing::designation(f, e.point) == point.designation
                })
            };
            ends.iter().find(named).copied()
        });
        match (named, ends.as_slice()) {
            (Some(e), _) => self.manual_net_point(e),
            (None, []) => Err("The placement is not in the net".into()),
            (None, [e]) => self.manual_net_point(*e),
            (None, _) => {
                self.net_ui.choice = Some((ends, at));
                Ok(())
            }
        }
    }

    /// Point `e` is the next of the chain; with every point joined the last dialog opens.
    fn manual_net_point(&mut self, e: End) -> Result<(), String> {
        if self.net_ui.manual.is_none() {
            let c = self.completion();
            let doc = &self.session().ok_or("no project is open")?.doc;
            let net = nc::nets(doc, &c)
                .into_iter()
                .find(|n| n.points.contains(&e));
            let net = net.ok_or("The placement is not in the net")?;
            self.net_ui.manual = Manual::new(self, net);
        }
        let m = self.net_ui.manual.as_mut();
        let m = m.ok_or("Select a connection of a complete net")?;
        let block = m.net.block_of(&e);
        let chain = m.chains.last_mut().expect("there is always a chain");
        if chain.last().is_some_and(|l| m.net.block_of(l) == block) {
            return Err("The two points are joined already".into());
        }
        chain.push(e);
        if nc::is_complete(&m.net, &m.chains) {
            m.done = true;
            self.cancel_tool3d();
        }
        Ok(())
    }

    /// N: the next click starts a new chain.
    pub(crate) fn manual_net_new_chain(&mut self) {
        if let Some(m) = &mut self.net_ui.manual
            && m.chains.last().is_some_and(|c| c.len() > 1)
        {
            m.chains.push(Vec::new());
        }
    }

    /// How the view draws the placements while a net is clicked (RTE-030): those of the net
    /// by the wires they have, the others not at all in this list.
    pub(crate) fn net_highlights(&self) -> Option<HashMap<ObjectId, Highlight>> {
        let m = self.net_ui.manual.as_ref()?;
        let of = |ends: &Vec<End>| {
            let wires: Vec<usize> = ends.iter().map(|e| m.wires_at(e)).collect();
            // One point: by its wires. Several: by the points that have any.
            let (open, done) = match wires.as_slice() {
                [n] => (*n == 0, *n > 1),
                w => (w.iter().all(|n| *n == 0), w.iter().all(|n| *n > 0)),
            };
            if open {
                Highlight::Open
            } else if done {
                Highlight::Joined
            } else {
                Highlight::HalfJoined
            }
        };
        Some(m.items.iter().map(|(id, e)| (*id, of(e))).collect())
    }

    /// The chains clicked so far, with a line to `to`, where the mouse is.
    pub(crate) fn net_marks(&self, to: Option<&Pick>) -> Vec<Mark3d> {
        let Some(m) = &self.net_ui.manual else {
            return Vec::new();
        };
        let mut out: Vec<Mark3d> = m
            .chains
            .iter()
            .map(|c| c.iter().filter_map(|e| m.position(e)).collect::<Vec<_>>())
            .filter(|l| l.len() > 1)
            .map(|l| line(l, PREVIEW_COLOR, 3.0))
            .collect();
        let last = m.chains.last().and_then(|c| m.position(c.last()?));
        if let Some((from, to)) = last.zip(to) {
            out.push(line(vec![from, to.at], LINE_COLOR, 2.0));
        }
        out
    }
}

pub(crate) fn windows(state: &mut AppState, ctx: &egui::Context) {
    let i = state.i18n.clone();
    options_window(state, ctx, &i);
    preview_window(state, ctx, &i);
    choice_list(state, ctx, &i);
    chains_window(state, ctx, &i);
}

/// The options of the automatic optimisation (RTE-029).
fn options_window(state: &mut AppState, ctx: &egui::Context, i: &I18n) {
    if !state.net_ui.open {
        return;
    }
    let mut answer = None;
    egui::Window::new(i.tr("Optimize nets"))
        .id(egui::Id::unique("optimize_nets"))
        .collapsible(false)
        .resizable(false)
        .show(ctx, |ui| {
            let n = &mut state.net_ui;
            let o = &mut n.options;
            egui::Grid::new("optimize_nets_fields").show(ui, |ui| {
                for (label, v) in [
                    ("Apply to nets from number of connections", &mut o.min),
                    ("To number of connections", &mut o.max),
                ] {
                    let l = ui.label(i.tr(label));
                    ui.add(egui::DragValue::new(v).range(2..=2000))
                        .labelled_by(l.id);
                    ui.end_row();
                }
            });
            ui.checkbox(
                &mut o.partial,
                i.tr("Also optimize partially selected nets"),
            );
            ui.checkbox(&mut o.ring, i.tr("Close daisy chains into a ring"));
            ui.checkbox(&mut n.entire_project, i.tr("Apply to entire project"));
            answer = crate::app::ok_cancel(ui, i, "OK");
        });
    match answer {
        Some(true) => {
            if let Err(e) = state.preview_nets() {
                state.status = i.tr(&e).to_string();
            }
        }
        Some(false) => state.net_ui.open = false,
        None => {}
    }
}

fn preview_window(state: &mut AppState, ctx: &egui::Context, i: &I18n) {
    let Some((preview, rows)) = state.net_ui.preview.take() else {
        return;
    };
    let titles: Vec<String> = COLUMNS.iter().map(|t| i.tr(t).to_string()).collect();
    let mut memory = state.table_memory(PREVIEW_TABLE);
    let cells: Vec<Vec<String>> = rows
        .iter()
        .enumerate()
        .map(|(n, r)| {
            let first = (n + 1).to_string();
            std::iter::once(first).chain(r.iter().cloned()).collect()
        })
        .collect();
    let order = crate::nav_list::order(&cells, state.net_ui.sort);
    let mut out = None;
    let mut answer = None;
    egui::Window::new(i.tr("Preview of result"))
        .id(egui::Id::unique("net_preview"))
        .collapsible(false)
        .default_size([760.0, 340.0])
        .show(ctx, |ui| {
            egui::Panel::bottom("net_preview_answer").show(ui, |ui| {
                let sum = |f: fn(&nc::Plan) -> f64| preview.plans.iter().map(f).sum::<f64>();
                let length = i.tr("Total length: {before} mm before, {after} mm after");
                ui.label(
                    length
                        .replace("{before}", &format!("{:.0}", sum(|p| p.before)))
                        .replace("{after}", &format!("{:.0}", sum(|p| p.after))),
                );
                answer = crate::app::ok_cancel(ui, i, "OK");
            });
            out = Some(crate::table::show(
                ui,
                i,
                PREVIEW_TABLE,
                &titles,
                state.net_ui.sort,
                &mut memory,
                cells.len(),
                None,
                crate::table::Features::default(),
                |ui, r, c| {
                    ui.label(&cells[order[r]][c]);
                },
            ));
        });
    if let Some(out) = out {
        if out.memory_changed {
            state.set_table_memory(PREVIEW_TABLE, memory);
        }
        if let Some(sort) = out.sort_changed {
            state.net_ui.sort = sort;
        }
    }
    match answer {
        Some(true) => {
            if let Err(e) = state.apply_net_plans(&preview.plans, true) {
                state.status = i.tr(&e).to_string();
            }
        }
        Some(false) => {}
        None => state.net_ui.preview = Some((preview, rows)),
    }
}

/// The net points of the placement clicked, to choose one of.
fn choice_list(state: &mut AppState, ctx: &egui::Context, i: &I18n) {
    let Some((ends, at)) = state.net_ui.choice.take() else {
        return;
    };
    let mut chosen = None;
    let mut close = false;
    egui::Area::new(egui::Id::unique("net_point_list"))
        .fixed_pos(at)
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                ui.strong(i.tr("Connection points"));
                for e in &ends {
                    let name = crate::definition_point_ui::end_label(state, Some(*e));
                    if ui.button(name).clicked() {
                        chosen = Some(*e);
                    }
                }
                close = ui.button(i.tr("Close")).clicked();
            });
        });
    match chosen {
        Some(e) => {
            if let Err(e) = state.manual_net_point(e) {
                state.status = i.tr(&e).to_string();
            }
        }
        None if !close => state.net_ui.choice = Some((ends, at)),
        None => {}
    }
}

/// The dialog after the last click of a manual optimisation (RTE-030).
fn chains_window(state: &mut AppState, ctx: &egui::Context, i: &I18n) {
    let Some(m) = state.net_ui.manual.take_if(|m| m.done) else {
        return;
    };
    let mut answer = None;
    egui::Window::new(i.tr("Optimize nets manually"))
        .id(egui::Id::unique("net_chains"))
        .collapsible(false)
        .resizable(false)
        .show(ctx, |ui| {
            let n = &mut state.net_ui;
            ui.checkbox(&mut n.ring, i.tr("Close last daisy chains into a ring"));
            let mut route = !n.unrouted;
            ui.checkbox(&mut route, i.tr("Route connections"));
            n.unrouted = !route;
            answer = crate::app::ok_cancel(ui, i, "OK");
        });
    match answer {
        Some(true) => {
            if let Err(e) = state.apply_chains(&m) {
                state.status = i.tr(&e).to_string();
            }
        }
        Some(false) => {}
        None => state.net_ui.manual = Some(m),
    }
}

impl AppState {
    /// Back to the connections of the schematic, without the routes of the chains.
    fn undo_nets(&mut self) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let changes = nc::undo(doc);
        if changes.is_empty() {
            return Err("No net was optimized".into());
        }
        self.commit_wiring("Undo net optimization", changes)
    }

    fn apply_chains(&mut self, m: &Manual) -> Result<(), String> {
        let routing = self.routing_options_3d();
        let c = self.completion();
        let doc = &self.session().ok_or("no project is open")?.doc;
        let seed = *m
            .net
            .connections
            .first()
            .ok_or("The net has no connections")?;
        let ring = self.net_ui.ring;
        let plan = nc::manual(doc, seed, &m.chains, ring, &routing, &c)?;
        let route = !self.net_ui.unrouted;
        self.apply_net_plans(&[plan], route)
    }
}

pub fn register(r: &mut seized_core::action::ActionRegistry<AppState>) {
    use seized_core::action::{ActionDef, Effect};
    r.register(
        ActionDef::new(
            "routing3d.optimize_nets",
            "Optimize nets",
            "Connect the points of nets along the shortest daisy chains",
        )
        .ui_only()
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, _| {
            s.net_ui.open = true;
            Ok(())
        },
    );
    r.register(
        ActionDef::new(
            "routing3d.undo_net_optimization",
            "Undo net optimization",
            "Go back from the daisy chains to the connections of the schematic",
        )
        .effect(Effect::Edit)
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, _| s.undo_nets().map_err(crate::actions::fail),
    );
    for id in ["routing3d.optimize_nets", "routing3d.undo_net_optimization"] {
        r.enabled_when(id, AppState::can_edit);
    }
}
