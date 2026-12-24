//! The wiring manager (T8.9, T14.10, ADR-0241; spec RTE-006): the routing-relevant
//! connections of what is selected, with their status and first message, filtered by status,
//! routed, exported and their routes deleted from the list.

use std::collections::BTreeSet;

use eframe::egui;
use seized_core::format::Choice;
use seized_core::object::ObjectId;
use seized_core::wirefab as wf;
use seized_core::wiring3d::{self as w3, Status};

use crate::i18n::I18n;
use crate::nav_commands::{Common, ListMode};
use crate::nav_list::Cell;
use crate::state::AppState;

/// The wiring manager's state.
#[derive(Debug, Clone, Default)]
pub struct WiringUi {
    pub filter: Option<Status>,
    /// Only the open layout space's connections (RTE-006: one enclosure at a time).
    pub open_space_only: bool,
    pub selected: Vec<ObjectId>,
    /// The row a Shift click selects from.
    anchor: Option<ObjectId>,
    /// Wire fabrication export (RTE-034): the machine, re-export, the last run's report.
    pub machine: usize,
    pub reexport: bool,
    pub report: Option<crate::wirefab_ui::Report>,
    /// The list's sorting.
    pub mode: ListMode,
    /// What the list shows the connections of, following the selection made last.
    follow: Follow,
    /// The connections whose routes the 3D view marks (Go to 3D connection).
    pub marked: Vec<ObjectId>,
    /// The rows computed last and what they were computed from.
    cache: Option<(CacheKey, Vec<w3::Row>)>,
}

/// The selections the manager follows, as last seen, and the one made last (RTE-006).
#[derive(Debug, Clone, Default)]
struct Follow {
    seen: Vec<Vec<ObjectId>>,
    current: Vec<ObjectId>,
}

/// The document and settings revisions, the selection, the space filter and the machine.
type CacheKey = (u64, u64, Vec<ObjectId>, Option<ObjectId>, usize);

/// The list's columns (RTE-006); more are added with Configure representation.
const COLUMNS: [&str; 12] = [
    "Function definition",
    "Layout space",
    "Source",
    "Target",
    "Colour / number",
    "Connection designation",
    "Cross-section / diameter",
    "Length",
    "Category",
    "Message number",
    "Message",
    "Status",
];
const SOURCE: usize = 2;
const TARGET: usize = 3;

const LIST: crate::nav_list::List<'static> = crate::nav_list::List {
    id: "wiring_manager",
    class: seized_core::connection::CLASS,
    titles: &COLUMNS,
};

impl AppState {
    /// The routing options from the settings, with the project's and the parts database's
    /// termination parts to choose from (RTE-004).
    fn routing_options_3d(&self) -> seized_core::route3d::Options {
        let docs = self
            .session()
            .map(|s| &s.doc)
            .into_iter()
            .chain(self.parts.as_ref().map(|p| &p.session.doc));
        seized_core::route3d::Options {
            termination_parts: seized_core::termination3d::termination_parts(docs),
            ..seized_core::route3d::Options::from_settings(&self.settings)
        }
    }

    /// Stores what routing computed: lengths, tracks and terminations are the program's own,
    /// one undo step. Termination parts taken from the parts database are stored in the
    /// project with it.
    fn commit_routes(
        &mut self,
        label: &str,
        mut changes: Vec<seized_core::command::Change>,
    ) -> Result<(), String> {
        use seized_core::command::Change;
        use seized_core::part_reference as pr;
        let label = self.i18n.tr(label).to_string();
        let doc = &self.session().ok_or("no project is open")?.doc;
        if let Some(central) = self.parts.as_ref().map(|p| &p.session.doc) {
            let wanted: BTreeSet<(String, String)> = changes
                .iter()
                .filter_map(|c| match c {
                    Change::Insert(o) if o.class == pr::CLASS => Some((
                        o.text(pr::NUMBER_KEY).to_string(),
                        o.text(pr::VARIANT_KEY).to_string(),
                    )),
                    _ => None,
                })
                .filter(|(n, v)| {
                    pr::stored(doc, n, v).is_none()
                        && seized_core::parts::find(central, n, v).is_some()
                })
                .collect();
            if !wanted.is_empty() {
                let wanted: Vec<_> = wanted.into_iter().collect();
                changes.extend(pr::store_parts(doc, central, &wanted)?);
            }
        }
        let options = &self.session().ok_or("no project is open")?.connections;
        let changes = seized_core::route3d::on_definition_points(doc, changes, options);
        self.project
            .as_mut()
            .ok_or("no project is open")?
            .session
            .commit_system(&label, changes)
            .map_err(|e| e.to_string())?;
        self.update_hose_lengths()
    }

    /// Route (RTE-002, RTE-006): connections `only`, else every routable one whose ends are
    /// placed in a layout space.
    pub fn route_3d(
        &mut self,
        only: Option<&[ObjectId]>,
    ) -> Result<seized_core::route3d::Summary, String> {
        let p = self.project.as_ref().ok_or("no project is open")?;
        let o = self.routing_options_3d();
        let c = self.completion();
        let (changes, summary) = seized_core::route3d::route(&p.session.doc, p.root, only, &o, &c);
        self.commit_routes("Route", changes)?;
        self.status = format!(
            "{} {}, {} {}",
            summary.routed,
            self.i18n.tr("routed"),
            summary.unrouted,
            self.i18n.tr("without a track")
        );
        Ok(summary)
    }

    /// Free routing (RTE-021, MFG-046, FLU-034): connections `ids` along their own curves,
    /// pipes along orthogonal piping runs.
    pub fn free_route_connections_3d(
        &mut self,
        ids: &[ObjectId],
    ) -> Result<seized_core::route3d::Summary, String> {
        let p = self.project.as_ref().ok_or("no project is open")?;
        let o = self.routing_options_3d();
        let c = self.completion();
        let (changes, summary) =
            seized_core::free_route3d::free_route(&p.session.doc, p.root, ids, &o, &c);
        self.commit_routes("Free routing", changes)?;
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

    /// The wiring manager's rows (RTE-006): the connections of the selection followed, of
    /// the open layout space alone when asked.
    pub fn wiring_rows(&mut self) -> Vec<w3::Row> {
        let Some(s) = self.session() else {
            return Vec::new();
        };
        let space = self
            .view3d
            .layout_space
            .filter(|_| self.wiring_ui.open_space_only);
        let machine = self.wiring_ui.machine;
        let key: CacheKey = (
            s.doc.revision(),
            self.settings.revision(),
            self.wiring_ui.follow.current.clone(),
            space,
            machine,
        );
        if let Some((k, rows)) = &self.wiring_ui.cache
            && *k == key
        {
            return rows.clone();
        }
        let c = self.completion();
        let selected = if key.2.is_empty() {
            None
        } else {
            w3::of_selection(&s.doc, &key.2, &c)
        };
        let wires = wf::wires(&s.doc, None, self.dual_sleeves(), &c);
        let scheme = self.wire_fabrication_scheme(wf::Machine::ALL[machine.min(5)]);
        let states = wf::states(&s.doc, &wires, &scheme);
        let mut rows = w3::rows(&s.doc, selected.as_ref(), &states, &c);
        if space.is_some() {
            rows.retain(|r| r.space == space);
        }
        self.wiring_ui.cache = Some((key, rows.clone()));
        rows
    }

    /// Takes over a selection made elsewhere since the last look (RTE-006: the content
    /// follows it): in the 3D view and its navigators, the connections, device and cable
    /// navigators or the page editor.
    fn follow_selection(&mut self) {
        let space: Vec<ObjectId> = if self.layout_space_selection.is_empty() {
            self.view3d.layout_space.into_iter().collect()
        } else {
            self.layout_space_selection.clone()
        };
        let now = vec![
            space,
            self.selection3d.clone(),
            self.mounting_nav.selected.clone(),
            self.connection_nav.selected.clone(),
            self.device_nav.selected.clone(),
            self.cable_nav.selected.clone(),
            self.element_selection.ids.iter().copied().collect(),
        ];
        let f = &mut self.wiring_ui.follow;
        if f.seen == now {
            return;
        }
        // On the first look nothing is newer than anything else: the innermost counts.
        let changed = now
            .iter()
            .enumerate()
            .rev()
            .find(|(k, ids)| !ids.is_empty() && f.seen.get(*k) != Some(*ids));
        if let Some((_, ids)) = changed {
            f.current.clone_from(ids);
        } else if now.iter().all(Vec::is_empty) {
            f.current.clear();
        }
        f.seen = now;
    }

    /// What the manager's title names (RTE-006): the first selected object, or the project.
    fn followed_name(&self) -> String {
        let Some(s) = self.session() else {
            return String::new();
        };
        let Some(o) = self
            .wiring_ui
            .follow
            .current
            .first()
            .and_then(|id| s.doc.get(*id))
        else {
            return self.i18n.tr("Entire project").to_string();
        };
        let c = self.completion();
        if o.class == seized_core::layout_space::CLASS {
            return seized_core::layout_space::label(o);
        }
        if o.class == seized_core::props::class::PAGE {
            return seized_core::page::PageRef(o).full_name(&self.page_structure);
        }
        if let Some(k) = seized_core::connection::ConnectionRef::of(o) {
            let end = |e| crate::definition_point_ui::end_label(self, e);
            return format!("{} – {}", end(k.source()), end(k.target()));
        }
        let dt = seized_core::device_tag::shown(&s.doc, o, &c);
        if dt.is_empty() {
            o.text(seized_core::placement3d::NAME_KEY).to_string()
        } else {
            dt
        }
    }

    /// The text of a row's message in the program's language.
    fn wiring_message(&self, m: &w3::Message) -> (String, String, String) {
        match m {
            w3::Message::Rule(number, args) => {
                let Some(rule) = seized_core::check::rule(*number) else {
                    return (String::new(), format!("{number:06}"), String::new());
                };
                let args: Vec<String> = args.iter().map(|a| self.i18n.tr(a).to_string()).collect();
                (
                    self.i18n.tr(rule.category().name()).to_string(),
                    format!("{number:06}"),
                    seized_core::check::render(self.i18n.tr(rule.text()), &args),
                )
            }
            w3::Message::Export(why) => (
                self.i18n
                    .tr(seized_core::check::Category::Warning.name())
                    .to_string(),
                String::new(),
                why.clone(),
            ),
        }
    }

    /// Go to 3D connection (RTE-006): its layout space opened, its route marked and in
    /// sight.
    pub fn go_to_route_3d(&mut self, id: ObjectId) -> Result<(), String> {
        use seized_geom::view3d::v3;
        let doc = &self.session().ok_or("no project is open")?.doc;
        let r = seized_core::routing::routing_connection_of(doc, id)
            .filter(|r| seized_core::route3d::is_routed(r))
            .ok_or("The connection has no route in a layout space")?;
        let space = ObjectId::parse(r.text(seized_core::route3d::SPACE_KEY))
            .ok_or("The layout space is gone")?;
        let points = seized_core::route3d::route_points(r);
        self.open_layout_space(space)?;
        self.sync_view3d();
        let first = *points.first().ok_or("The connection has no route")?;
        let (lo, hi) = points.iter().fold((first, first), |(lo, hi), p| {
            (
                v3(lo.x.min(p.x), lo.y.min(p.y), lo.z.min(p.z)),
                v3(hi.x.max(p.x), hi.y.max(p.y), hi.z.max(p.z)),
            )
        });
        self.view3d.zoom_to(lo, hi);
        self.wiring_ui.marked = vec![id];
        Ok(())
    }

    /// Go to 3D source / target (RTE-006): the end's placement.
    pub fn go_to_end_3d(&mut self, id: ObjectId, source: bool) -> Result<(), String> {
        let c = self.completion();
        let doc = &self.session().ok_or("no project is open")?.doc;
        let k = doc
            .get(id)
            .and_then(seized_core::connection::ConnectionRef::of)
            .ok_or("Not a connection")?;
        let end = if source { k.source() } else { k.target() }.ok_or("That end is empty")?;
        let item = seized_core::route3d::placement_of(doc, end.function, &c)
            .ok_or("The device is not placed in a layout space")?
            .0
            .id;
        self.go_to_items_3d(&[item])
    }

    /// The marks of the connections Go to 3D connection went to.
    pub(crate) fn marked_routes(&self) -> Vec<crate::viewport3d::Mark3d> {
        let (Some(space), Some(s)) = (self.view3d.layout_space, self.session()) else {
            return Vec::new();
        };
        let space = space.to_string();
        self.wiring_ui
            .marked
            .iter()
            .filter_map(|id| seized_core::routing::routing_connection_of(&s.doc, *id))
            .filter(|r| r.text(seized_core::route3d::SPACE_KEY) == space)
            .map(|r| crate::viewport3d::Mark3d::Line {
                points: seized_core::route3d::route_points(r),
                color: MARK_COLOR,
                width: 3.0,
            })
            .collect()
    }
}

/// The route Go to 3D connection went to.
const MARK_COLOR: egui::Color32 = egui::Color32::from_rgb(255, 140, 0);

enum Ask {
    Route(Vec<ObjectId>),
    FreeRoute(Vec<ObjectId>),
    Delete(Vec<ObjectId>),
    Export(Vec<ObjectId>),
    Select(ObjectId, egui::Modifiers),
    Edit(Vec<ObjectId>),
    Device(ObjectId, bool),
    Go(Go, ObjectId),
    Synchronize(Vec<ObjectId>),
    Common(Common),
}

/// Where the context menu leads (RTE-006).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Go {
    Connection2d,
    Connection3d,
    End2d { source: bool },
    End3d { source: bool },
}

/// A row's context menu, opened on cell `at` (RTE-006).
fn row_menu(
    ui: &mut egui::Ui,
    i: &I18n,
    id: ObjectId,
    these: &[ObjectId],
    at: Cell<'_>,
    edit: bool,
    ask: &mut Option<Ask>,
) {
    let mut go = vec![
        ("Go to 2D connection", Go::Connection2d),
        ("Go to 3D connection", Go::Connection3d),
    ];
    if at == Cell::Own(SOURCE) {
        go.push(("Go to 2D source", Go::End2d { source: true }));
        go.push(("Go to 3D source", Go::End3d { source: true }));
    } else if at == Cell::Own(TARGET) {
        go.push(("Go to 2D target", Go::End2d { source: false }));
        go.push(("Go to 3D target", Go::End3d { source: false }));
    }
    for (label, to) in go {
        if ui.button(i.tr(label)).clicked() {
            *ask = Some(Ask::Go(to, id));
            ui.close();
        }
    }
    ui.separator();
    for (label, make) in [
        ("Route", Ask::Route as fn(Vec<ObjectId>) -> Ask),
        ("Free routing", Ask::FreeRoute),
        ("Delete route", Ask::Delete),
    ] {
        if ui
            .add_enabled(edit, egui::Button::new(i.tr(label)))
            .clicked()
        {
            *ask = Some(make(these.to_vec()));
            ui.close();
        }
    }
    ui.separator();
    if ui.button(i.tr("Properties (global)")).clicked() {
        *ask = Some(Ask::Edit(these.to_vec()));
        ui.close();
    }
    if ui
        .button(i.tr("Synchronize selection in navigators"))
        .clicked()
    {
        *ask = Some(Ask::Synchronize(these.to_vec()));
        ui.close();
    }
    if let Some(c) = crate::nav_commands::menu(ui, i, these, crate::nav_commands::Rows::Other, None)
    {
        *ask = Some(Ask::Common(c));
    }
}

/// The wiring manager (RTE-006).
pub fn show(state: &mut AppState, ui: &mut egui::Ui) {
    let i = state.i18n.clone();
    if state.session().is_none() {
        ui.label(i.tr("No project is open."));
        return;
    }
    state.follow_selection();
    let edit = state.can_edit();
    let mut ask = None;
    let all = state.wiring_rows();
    let title = if all.is_empty() {
        i.tr("No valid selection").to_string()
    } else {
        state.followed_name()
    };
    ui.strong(title);
    if ui.input(|k| k.key_pressed(egui::Key::F5)) {
        state.wiring_ui.cache = None;
    }
    let mut w = std::mem::take(&mut state.wiring_ui);
    ui.horizontal_wrapped(|ui| {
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
        if ui
            .button(i.tr("Update"))
            .on_hover_text(i.tr("Evaluate the current selection again"))
            .clicked()
        {
            w.follow = Follow::default();
            w.cache = None;
        }
        if ui
            .button(i.tr("Entire project"))
            .on_hover_text(i.tr("List every connection until something else is selected"))
            .clicked()
        {
            w.follow.current.clear();
        }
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
    ui.horizontal_wrapped(|ui| {
        let can = edit && !targets.is_empty();
        if ui
            .add_enabled(can, egui::Button::new(i.tr("Route")))
            .clicked()
        {
            ask = Some(Ask::Route(targets.clone()));
        }
        if ui
            .add_enabled(can, egui::Button::new(i.tr("Free routing")))
            .on_hover_text(i.tr(
                "Route along a curve of its own outside the routing path network; pipes run orthogonally",
            ))
            .clicked()
        {
            ask = Some(Ask::FreeRoute(targets.clone()));
        }
        if ui
            .add_enabled(can, egui::Button::new(i.tr("Delete route")))
            .clicked()
        {
            ask = Some(Ask::Delete(targets.clone()));
        }
        ui.separator();
        let machines = wf::Machine::ALL;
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
    let selected_machine = wf::Machine::ALL[w.machine.min(5)];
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
    let shown = table(state, ui, &i, &w, &rows, edit, &mut ask);
    let order = shown.shown.clone();
    let machine = selected_machine;
    let reexport = w.reexport;
    state.wiring_ui = w;
    shown.apply(state, &LIST, |s| &mut s.wiring_ui.mode);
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
        Some(Ask::Route(ids)) => state.route_3d(Some(&ids)).map(|_| ()),
        Some(Ask::FreeRoute(ids)) => state.free_route_connections_3d(&ids).map(|_| ()),
        Some(Ask::Delete(ids)) => state.delete_connection_routes_3d(&ids),
        Some(Ask::Select(id, keys)) => {
            let w = &mut state.wiring_ui;
            crate::nav_commands::select(&mut w.selected, &mut w.anchor, id, keys, &order);
            Ok(())
        }
        Some(Ask::Edit(ids)) => match ids.as_slice() {
            [id] => {
                state.open_connection_global(*id);
                Ok(())
            }
            _ => state.edit_properties(ids),
        },
        Some(Ask::Device(id, source)) => state.open_end_properties(id, source),
        Some(Ask::Go(to, id)) => match to {
            Go::Connection2d => state.go_to_connection(id),
            Go::Connection3d => state.go_to_route_3d(id),
            Go::End2d { source } => state.go_to_end(id, source),
            Go::End3d { source } => state.go_to_end_3d(id, source),
        },
        Some(Ask::Synchronize(ids)) => {
            state.connection_nav.selected.clone_from(&ids);
            state.wiring_ui.marked = ids;
            // The manager stays on what it lists.
            state.keep_followed();
            Ok(())
        }
        Some(Ask::Common(c)) => {
            crate::nav_commands::run(state, c, None);
            Ok(())
        }
        None => Ok(()),
    };
    if let Err(e) = result.and_then(|_| match machine_ask {
        Some(a) => state.run_machine(a),
        None => Ok(()),
    }) {
        state.status = i.tr(&e).to_string();
    }
}

/// The list of `rows`.
fn table(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    w: &WiringUi,
    rows: &[&w3::Row],
    edit: bool,
    ask: &mut Option<Ask>,
) -> crate::nav_list::ListOut {
    let Some(doc) = state.session().map(|s| &s.doc) else {
        return Default::default();
    };
    let defs = seized_core::function_definitions::library();
    let by_id: std::collections::HashMap<ObjectId, &w3::Row> =
        rows.iter().map(|r| (r.connection, *r)).collect();
    let ids: Vec<ObjectId> = rows.iter().map(|r| r.connection).collect();
    let own = |id: ObjectId, c: usize| {
        let Some(r) = by_id.get(&id) else {
            return String::new();
        };
        let message = || r.message.as_ref().map(|m| state.wiring_message(m));
        match c {
            0 => defs
                .get(&r.definition)
                .map_or_else(|| r.definition.clone(), |d| i.tr(d.name()).to_string()),
            1 => r
                .space
                .and_then(|s| doc.get(s))
                .map(seized_core::layout_space::label)
                .unwrap_or_default(),
            SOURCE => r.source.clone(),
            TARGET => r.target.clone(),
            4 => r.color.clone(),
            5 => r.designation.clone(),
            6 => r.cross_section.clone(),
            7 => r.length.map_or_else(String::new, |l| format!("{l:.0} mm")),
            8 => message().map(|m| m.0).unwrap_or_default(),
            9 => message().map(|m| m.1).unwrap_or_default(),
            10 => message().map(|m| m.2).unwrap_or_default(),
            _ => i.tr(r.status.label()).to_string(),
        }
    };
    let about = |id| vec![id];
    LIST.show_cells(
        state,
        ui,
        i,
        &w.mode,
        &ids,
        about,
        own,
        |ui, id, at, text| {
            let on = w.selected.contains(&id);
            // An empty cell shows a dash: a widget needs a name to be reached.
            let text = if text.is_empty() { "–" } else { &text };
            let cell = ui.selectable_label(on, text);
            if cell.double_clicked() {
                *ask = Some(match at {
                    Cell::Own(SOURCE) => Ask::Device(id, true),
                    Cell::Own(TARGET) => Ask::Device(id, false),
                    _ if on => Ask::Edit(w.selected.clone()),
                    _ => Ask::Edit(vec![id]),
                });
            } else if cell.clicked() {
                *ask = Some(Ask::Select(id, ui.input(|k| k.modifiers)));
            }
            let these = if on { w.selected.clone() } else { vec![id] };
            cell.context_menu(|ui| row_menu(ui, i, id, &these, at, edit, ask));
        },
    )
}

impl AppState {
    /// The device at an end of connection `id` in its properties dialog (RTE-006).
    fn open_end_properties(&mut self, id: ObjectId, source: bool) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let k = doc
            .get(id)
            .and_then(seized_core::connection::ConnectionRef::of)
            .ok_or("Not a connection")?;
        let end = if source { k.source() } else { k.target() }.ok_or("That end is empty")?;
        self.edit_properties(vec![end.function])
    }

    /// The selections as they are now count as seen: one made by the manager itself does
    /// not change what it lists.
    fn keep_followed(&mut self) {
        let current = self.wiring_ui.follow.current.clone();
        self.follow_selection();
        self.wiring_ui.follow.current = current;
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
        s.route_3d(Some(&ids)).unwrap();
        let rows = s.wiring_rows();
        assert_eq!(count(&rows, Status::NotRouted), 0);
        assert_eq!(count(&rows, Status::Routed), 1);
        s.delete_connection_routes_3d(&ids).unwrap();
        assert_eq!(count(&s.wiring_rows(), Status::NotRouted), 1);
    }
}
