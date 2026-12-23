//! Net definition points in the app (T7.23, T14.18, ADR-0112, ADR-0267; spec CON-009,
//! CON-045…047): placing them on a net's lines and their properties: the Net definition tab
//! (names and data) and the Net connections tab (the net's points with their IDs, the daisy
//! chains built by clicking them, the target order, the net's other connections).

use std::collections::BTreeMap;

use eframe::egui;
use seized_core::action::ActionRegistry;
use seized_core::command::Change;
use seized_core::connection::{ConnectionRef, End};
use seized_core::connection_data::{self as cd, CrossSectionUnit};
use seized_core::format::Choice;
use seized_core::net;
use seized_core::object::ObjectId;
use seized_core::potential as pt;
use seized_core::value::Value;
use seized_geom::Point;

use crate::i18n::I18n;
use crate::state::AppState;
use crate::tools::Tool;

/// The connection data the Net definition tab lists below its own fields (CON-047:
/// properties table).
const FURTHER: [&str; 12] = [
    cd::DESCRIPTION_KEY,
    cd::PAIR_INDEX_KEY,
    cd::TYPE_DESIGNATION_KEY,
    cd::REMARK_KEY,
    cd::PART_NUMBER_KEY,
    cd::PART_VARIANT_KEY,
    "wire_termination_processing_source",
    "wire_termination_processing_target",
    "source_sleeve_cross_section",
    "target_sleeve_cross_section",
    "stripping_length_source",
    "stripping_length_target",
];

/// A point of the net as the Net connections tab lists it.
#[derive(Debug, Clone, PartialEq)]
pub struct PointRow {
    pub end: End,
    pub name: String,
    /// Its net ID as edited.
    pub id: String,
}

impl PointRow {
    fn number(&self) -> Option<u32> {
        self.id.trim().parse().ok()
    }
}

/// What is selected in the table of daisy chains: a chain, or one of its points.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChainPick {
    pub chain: usize,
    pub point: Option<usize>,
}

/// The net definition point's dialog (CON-047).
#[derive(Debug, Clone, PartialEq)]
pub struct NetPointDialog {
    pub id: ObjectId,
    pub connections_tab: bool,
    pub name: String,
    pub potential: String,
    pub signal: String,
    pub cross_section: String,
    pub cross_unit: CrossSectionUnit,
    pub color: String,
    /// The further properties: key, name, value as edited.
    pub further: Vec<(&'static str, String, String)>,
    pub points: Vec<PointRow>,
    pub chains: Vec<Vec<u32>>,
    pub order: BTreeMap<u32, Vec<u32>>,
    /// The daisy chain being created: clicked points join it.
    pub building: Option<usize>,
    pub point: Option<usize>,
    pub pick: Option<ChainPick>,
    /// The point whose target order window is open.
    pub order_of: Option<u32>,
    /// The net's connections the point does not store.
    pub others: Vec<(ObjectId, String)>,
    pub error: Option<String>,
}

impl NetPointDialog {
    /// Begins a daisy chain at point `row` (CON-047: Create daisy chain, a double click).
    pub fn start_chain(&mut self, row: usize) {
        self.end_chain();
        if let Some(id) = self.points.get(row).and_then(PointRow::number) {
            self.chains.push(vec![id]);
            self.building = Some(self.chains.len() - 1);
        }
    }

    /// A click on point `row`: it joins the chain being created.
    pub fn click_point(&mut self, row: usize) {
        self.point = Some(row);
        if let Some(k) = self.building
            && let Some(id) = self.points.get(row).and_then(PointRow::number)
            && self.chains[k].last() != Some(&id)
        {
            self.chains[k].push(id);
        }
    }

    /// Ends the chain being created; one of a single point makes no connection and goes.
    pub fn end_chain(&mut self) {
        if let Some(k) = self.building.take()
            && self.chains[k].len() < 2
        {
            self.chains.remove(k);
        }
    }

    /// Deletes the selected chain or takes the selected point out of its chain.
    pub fn delete_picked(&mut self) {
        let Some(p) = self.pick.take() else { return };
        self.end_chain();
        let Some(chain) = self.chains.get_mut(p.chain) else {
            return;
        };
        if let Some(k) = p.point.filter(|k| *k < chain.len()) {
            chain.remove(k);
        }
        if p.point.is_none() || chain.len() < 2 {
            self.chains.remove(p.chain);
        }
    }

    /// Moves the selected chain among the chains, or the selected point within its chain.
    pub fn move_picked(&mut self, up: bool) {
        let step = |k: usize, n: usize| {
            let to = if up { k.checked_sub(1)? } else { k + 1 };
            (to < n).then_some(to)
        };
        let Some(p) = &mut self.pick else { return };
        match p.point {
            Some(k) => {
                let Some(chain) = self.chains.get_mut(p.chain) else {
                    return;
                };
                if let Some(to) = step(k, chain.len()) {
                    chain.swap(k, to);
                    p.point = Some(to);
                }
            }
            None => {
                if let Some(to) = step(p.chain, self.chains.len()) {
                    self.chains.swap(p.chain, to);
                    // The chain being created is known by its place.
                    if let Some(b) = &mut self.building {
                        if *b == p.chain {
                            *b = to;
                        } else if *b == to {
                            *b = p.chain;
                        }
                    }
                    p.chain = to;
                }
            }
        }
    }

    /// Moves the `k`-th target of point `id` (CON-047: Change target order).
    pub fn move_target(&mut self, id: u32, k: usize, up: bool) {
        let mut t = net::targets(&self.chains, &self.order, id);
        let to = if up { k.wrapping_sub(1) } else { k + 1 };
        if k < t.len() && to < t.len() {
            t.swap(k, to);
            self.order.insert(id, t);
        }
    }

    /// Into how many parts the chains leave the net (CON-047: unconnected chains must be
    /// connected to complete it); the net's other connections count too.
    pub fn parts(&self, others: &[(End, End)]) -> usize {
        let mut group: Vec<usize> = (0..self.points.len()).collect();
        let mut join = |a: Option<usize>, b: Option<usize>| {
            if let (Some(a), Some(b)) = (a, b) {
                let (ga, gb) = (group[a], group[b]);
                for g in &mut group {
                    if *g == gb {
                        *g = ga;
                    }
                }
            }
        };
        let by_id = |id: u32| self.points.iter().position(|p| p.number() == Some(id));
        for (a, b) in net::pairs(&self.chains) {
            join(by_id(a), by_id(b));
        }
        let by_end = |e: End| self.points.iter().position(|p| p.end == e);
        for (a, b) in others {
            join(by_end(*a), by_end(*b));
        }
        group.sort_unstable();
        group.dedup();
        group.len()
    }

    /// The two IDs of the connection the selected point of a chain makes with the next (the
    /// last one: with the one before).
    fn picked_pair(&self) -> Option<(u32, u32)> {
        let p = self.pick?;
        let chain = self.chains.get(p.chain)?;
        let k = p.point?.min(chain.len().checked_sub(2)?);
        Some((chain[k], chain[k + 1]))
    }
}

impl AppState {
    /// The options placing a net definition point takes from the settings.
    fn net_point_settings(&self) -> (Option<seized_core::symbol::VariantName>, bool) {
        (
            cd::net_variant(&self.settings),
            self.settings.bool(net::DEACTIVATE_TARGETS_SETTING),
        )
    }

    /// Commits `changes` of `page` with the project-wide update they cause, one step: net
    /// data reach every page of the net.
    fn commit_net_changes(
        &mut self,
        page: ObjectId,
        label: &str,
        changes: Vec<Change>,
    ) -> Result<(), String> {
        let s = self.session().ok_or("no project is open")?;
        let update = pt::update_after(&s.doc, &changes, &s.connections);
        let label = self.i18n.tr(label).to_string();
        self.commit_on_page_with(page, label, changes, update)
    }

    /// CON-047: a net definition point on the line at `at`; its properties open.
    pub fn place_net_point(&mut self, page: ObjectId, at: Point, tol: f64) -> Result<(), String> {
        let (variant, end_targets) = self.net_point_settings();
        let s = self.session().ok_or("no project is open")?;
        let (id, changes) =
            net::insert(&s.doc, page, at, tol, variant, end_targets, &s.connections)?
                .ok_or("Click a connection line")?;
        self.commit_net_changes(page, "Insert net definition point", changes)?;
        self.open_net_point(id);
        Ok(())
    }

    /// CON-047: one net definition point on every line a drag crosses, one step, without the
    /// dialog.
    pub(crate) fn place_net_points_across(
        &mut self,
        page: ObjectId,
        from: Point,
        to: Point,
    ) -> Result<(), String> {
        let (variant, end_targets) = self.net_point_settings();
        let s = self.session().ok_or("no project is open")?;
        let (ids, changes) =
            net::insert_across(&s.doc, page, from, to, variant, end_targets, &s.connections)?;
        if ids.is_empty() {
            return Ok(());
        }
        self.commit_net_changes(page, "Insert net definition point", changes)
    }

    /// Whether a press-drag places net definition points across lines.
    pub(crate) fn drags_net_points(&self) -> bool {
        matches!(self.tools.active, Tool::PlaceNetPoint)
    }

    fn net_connection_name(&self, c: ConnectionRef<'_>) -> String {
        let end = |e| crate::definition_point_ui::end_label(self, e);
        format!("{} – {}", end(c.source()), end(c.target()))
    }

    /// The dialog of net definition point `id` (CON-047).
    pub fn open_net_point(&mut self, id: ObjectId) {
        let Some(s) = self.session() else { return };
        let doc = &s.doc;
        let Some(o) = doc.get(id).filter(|o| net::is(o)) else {
            return;
        };
        let points = net::ProjectNets::of(doc).points_at(doc, id, &s.connections);
        let ids = net::ids_in(doc, &points);
        let rows = points
            .iter()
            .map(|e| PointRow {
                end: *e,
                name: crate::definition_point_ui::end_label(self, Some(*e)),
                id: ids
                    .iter()
                    .find(|(_, x)| *x == e)
                    .map(|(n, _)| n.to_string())
                    .unwrap_or_default(),
            })
            .collect();
        let others = net::connections_in(doc, &points)
            .into_iter()
            .filter(|k| net::manager(doc, k.0).is_none_or(|p| p.id != id))
            .map(|k| (k.0.id, self.net_connection_name(k)))
            .collect();
        let format = self.display_format();
        let further = FURTHER
            .into_iter()
            .filter_map(|key| {
                let def = s.registry.get(net::CLASS, key)?;
                let text = o.get(key).map(|v| v.display(&format)).unwrap_or_default();
                Some((key, def.name.clone(), text))
            })
            .collect();
        self.net_point = Some(NetPointDialog {
            id,
            connections_tab: false,
            name: o.text(net::NAME_KEY).to_string(),
            potential: o.text(pt::NAME_KEY).to_string(),
            signal: o.text(pt::SIGNAL_KEY).to_string(),
            cross_section: o.text(cd::CROSS_SECTION_KEY).to_string(),
            cross_unit: o
                .get(cd::CROSS_SECTION_UNIT_KEY)
                .and_then(Value::as_int)
                .map_or(CrossSectionUnit::AsInProject, CrossSectionUnit::from_code),
            color: o.text(cd::COLOR_KEY).to_string(),
            further,
            points: rows,
            chains: net::chains(o),
            order: net::target_order(o),
            building: None,
            point: None,
            pick: None,
            order_of: None,
            others,
            error: None,
        });
    }

    /// The changes OK and Apply make (CON-047): the data, the chains and target orders, the
    /// edited IDs.
    fn net_point_changes(&self, d: &NetPointDialog) -> Result<Vec<Change>, String> {
        let s = self.session().ok_or("no project is open")?;
        let doc = &s.doc;
        let o = doc.get(d.id).ok_or("the net definition point is gone")?;
        let name = d.name.trim();
        if !name.is_empty()
            && doc
                .of_class(net::CLASS)
                .any(|o| o.id != d.id && o.text(net::NAME_KEY) == name)
        {
            return Err(format!("The net name {name} is used already"));
        }
        let text = |v: &str| (!v.trim().is_empty()).then(|| Value::Text(v.trim().to_string()));
        let mut set: Vec<(&str, Option<Value>)> = vec![
            (net::NAME_KEY, text(name)),
            (pt::NAME_KEY, text(&d.potential)),
            (pt::SIGNAL_KEY, text(&d.signal)),
            (cd::CROSS_SECTION_KEY, text(&d.cross_section)),
            (
                cd::CROSS_SECTION_UNIT_KEY,
                text(&d.cross_section).map(|_| Value::Int(d.cross_unit.code())),
            ),
            (cd::COLOR_KEY, text(&d.color)),
        ];
        let format = self.display_format();
        for (key, name, typed) in &d.further {
            let was = o.get(key).map(|v| v.display(&format)).unwrap_or_default();
            if was == *typed {
                continue;
            }
            let def = s.registry.get(net::CLASS, key).ok_or("unknown property")?;
            let v = seized_core::props::parse_value(def, typed, o.get(key), &self.lang)
                .map_err(|e| format!("{}: {e}", self.i18n.tr(name)))?;
            set.push((key, v));
        }
        let mut changes: Vec<Change> = set
            .into_iter()
            .filter(|(k, v)| o.get(k) != v.as_ref())
            .map(|(k, v)| Change::SetProp {
                id: d.id,
                key: k.into(),
                slot: 0,
                value: v,
            })
            .collect();
        if d.chains != net::chains(o) {
            changes.push(net::set_chains(d.id, &d.chains));
        }
        if d.order != net::target_order(o) {
            changes.push(net::set_target_order(d.id, &d.order));
        }
        // Edited IDs, per function.
        let mut by_function: BTreeMap<ObjectId, BTreeMap<usize, u32>> = BTreeMap::new();
        let mut taken: BTreeMap<u32, &str> = BTreeMap::new();
        for r in &d.points {
            let Some(f) = doc.get(r.end.function) else {
                continue;
            };
            let ids = by_function
                .entry(r.end.function)
                .or_insert_with(|| net::ids_of(f));
            match r.number() {
                Some(n) => {
                    if let Some(other) = taken.insert(n, &r.name) {
                        return Err(format!("Net ID {n} is used twice: {other} and {}", r.name));
                    }
                    ids.insert(r.end.point, n);
                }
                None if r.id.trim().is_empty() => {
                    ids.remove(&r.end.point);
                }
                None => return Err(format!("{}: a net ID is a whole number", r.name)),
            }
        }
        for (f, ids) in by_function {
            if doc.get(f).is_some_and(|o| net::ids_of(o) != ids) {
                changes.push(net::set_ids(f, &ids));
            }
        }
        Ok(changes)
    }

    /// Apply of the dialog (CON-047), with the update of the nets.
    pub fn apply_net_point(&mut self, d: &NetPointDialog) -> Result<(), String> {
        let changes = self.net_point_changes(d)?;
        if changes.is_empty() {
            return Ok(());
        }
        let page = self
            .session()
            .and_then(|s| s.doc.get(d.id)?.parent)
            .ok_or("the net definition point is not placed")?;
        self.commit_net_changes(page, "Net definition point", changes)
    }

    /// The connection the dialog's selection means, the edits applied first: it exists only
    /// once its chain is stored.
    fn picked_net_connection(&mut self, d: &NetPointDialog) -> Result<ObjectId, String> {
        let (a, b) = d
            .picked_pair()
            .ok_or("Select a connection point in a daisy chain")?;
        self.apply_net_point(d)?;
        let s = self.session().ok_or("no project is open")?;
        let ids = net::members(&s.doc, d.id);
        let (Some(a), Some(b)) = (ids.get(&a), ids.get(&b)) else {
            return Err("The connection point is no longer in the net".into());
        };
        let key = (*a.min(b), *a.max(b));
        net::managed(&s.doc, d.id)
            .find(|c| c.key() == Some(key))
            .map(|c| c.0.id)
            .ok_or_else(|| "The connection is stored in another net definition point".into())
    }
}

/// What the Net connections tab asks for.
enum Ask {
    /// The properties of the selected daisy chain connection, or of another one.
    Edit(Option<ObjectId>),
    Exchange,
}

/// The dialog's window (CON-047).
pub fn window(state: &mut AppState, ctx: &egui::Context) {
    let Some(mut d) = state.net_point.take() else {
        return;
    };
    let i = state.i18n.clone();
    let (mut ok, mut apply, mut cancel) = (false, false, false);
    let mut ask = None;
    crate::multi_user_ui::set_held_by(ctx, state.dialog_held_by());
    egui::Window::new(i.tr("Net definition point"))
        .default_width(620.0)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.selectable_value(&mut d.connections_tab, false, i.tr("Net definition"));
                ui.selectable_value(&mut d.connections_tab, true, i.tr("Net connections"));
            });
            ui.separator();
            crate::multi_user_ui::fields(ui, &i, |ui| {
                egui::ScrollArea::vertical()
                    .vscroll(crate::multi_user_ui::scrolls(ui))
                    .max_height(460.0)
                    .show(ui, |ui| {
                        if d.connections_tab {
                            ask = connections_tab(state, ui, &i, &mut d);
                        } else {
                            definition_tab(state, ui, &i, &mut d);
                        }
                    });
            });
            if let Some(e) = &d.error {
                ui.colored_label(ui.visuals().error_fg_color, i.tr(e));
            }
            ui.horizontal(|ui| {
                let may = !crate::multi_user_ui::view_only(ui.ctx());
                ok = ui.add_enabled(may, egui::Button::new(i.tr("OK"))).clicked();
                apply = ui
                    .add_enabled(may, egui::Button::new(i.tr("Apply")))
                    .clicked();
                cancel = ui.button(i.tr("Cancel")).clicked();
            });
        });
    crate::multi_user_ui::set_held_by(ctx, None);
    state.dialog_refresh |= crate::multi_user_ui::refresh_pressed(ctx);
    if cancel {
        return;
    }
    if ok || apply {
        d.end_chain();
    }
    let result = match ask {
        Some(Ask::Edit(Some(id))) => {
            state.open_connection(id);
            Ok(false)
        }
        Some(Ask::Edit(None)) => state.picked_net_connection(&d).map(|id| {
            state.open_connection(id);
            true
        }),
        Some(Ask::Exchange) => state
            .picked_net_connection(&d)
            .and_then(|id| state.exchange_connections(&[id]))
            .map(|()| true),
        None if ok || apply => state.apply_net_point(&d).map(|()| true),
        None => Ok(false),
    };
    match result {
        Ok(true) if ok => return,
        // The stored state again: IDs given, connections made.
        Ok(true) => {
            state.open_net_point(d.id);
            if let Some(new) = &mut state.net_point {
                new.connections_tab = d.connections_tab;
                new.pick = d.pick;
            }
            return;
        }
        Ok(false) => {}
        Err(e) => d.error = Some(e),
    }
    if let Some(id) = d.order_of {
        target_order_window(ctx, &i, &mut d, id);
    }
    state.net_point = Some(d);
}

/// Names the user picks from: they cannot be defined here (CON-047).
fn name_combo(ui: &mut egui::Ui, i: &I18n, label: &str, names: &[String], value: &mut String) {
    let l = ui.label(i.tr(label));
    egui::ComboBox::from_id_salt(("net_name", label))
        .selected_text(value.as_str())
        .show_ui(ui, |ui| {
            ui.selectable_value(value, String::new(), i.tr("None"));
            for n in names {
                ui.selectable_value(value, n.clone(), n);
            }
        })
        .response
        .labelled_by(l.id);
    ui.end_row();
}

/// The Net definition tab.
fn definition_tab(state: &AppState, ui: &mut egui::Ui, i: &I18n, d: &mut NetPointDialog) {
    let names = |of: &dyn Fn(&seized_core::object::Object) -> String| -> Vec<String> {
        let mut v: Vec<String> = state
            .session()
            .into_iter()
            .flat_map(|s| s.doc.of_class(pt::CLASS))
            .map(of)
            .filter(|n| !n.is_empty())
            .collect();
        v.sort();
        v.dedup();
        v
    };
    egui::Grid::new("net_definition")
        .num_columns(2)
        .show(ui, |ui| {
            let potentials = names(&|o| pt::potential_name(o).to_string());
            let signals = names(&|o| pt::signal_name(o).to_string());
            name_combo(ui, i, "Potential name", &potentials, &mut d.potential);
            name_combo(ui, i, "Signal name", &signals, &mut d.signal);
            let l = ui.label(i.tr("Net name"));
            ui.text_edit_singleline(&mut d.name).labelled_by(l.id);
            ui.end_row();
            let l = ui.label(i.tr("Cross-section / diameter"));
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut d.cross_section).desired_width(80.0))
                    .labelled_by(l.id);
                crate::definition_point_ui::unit_combo(
                    ui,
                    i,
                    "net_cross_unit",
                    &mut d.cross_unit,
                    l.id,
                );
            });
            ui.end_row();
            let l = ui.label(i.tr("Connection colour / number"));
            ui.text_edit_singleline(&mut d.color).labelled_by(l.id);
            ui.end_row();
        });
    ui.strong(i.tr("Properties"));
    egui::Grid::new("net_properties")
        .num_columns(2)
        .striped(true)
        .show(ui, |ui| {
            for (_, name, value) in &mut d.further {
                let l = ui.label(i.tr(name));
                ui.text_edit_singleline(value).labelled_by(l.id);
                ui.end_row();
            }
        });
}

/// The Net connections tab.
fn connections_tab(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut NetPointDialog,
) -> Option<Ask> {
    let mut ask = None;
    ui.strong(i.tr("Connection points"));
    ui.horizontal(|ui| {
        if ui
            .add_enabled(
                d.point.is_some(),
                egui::Button::new(i.tr("Create daisy chain")),
            )
            .on_hover_text(i.tr(
                "Begins at the selected connection point; then click the others in their order",
            ))
            .clicked()
            && let Some(k) = d.point
        {
            d.start_chain(k);
        }
        if ui
            .add_enabled(
                d.building.is_some(),
                egui::Button::new(i.tr("End daisy chain")),
            )
            .clicked()
        {
            d.end_chain();
        }
        let id = d.point.and_then(|k| d.points[k].number());
        let several = id.filter(|n| net::targets(&d.chains, &d.order, *n).len() > 1);
        if ui
            .add_enabled(
                several.is_some(),
                egui::Button::new(i.tr("Change target order")),
            )
            .clicked()
        {
            d.order_of = several;
        }
    });
    let (mut clicked, mut double) = (None, None);
    egui::Grid::new("net_points")
        .num_columns(4)
        .striped(true)
        .show(ui, |ui| {
            for title in [
                "Connection point",
                "Symbol connection point number",
                "Net ID",
                "Number of targets",
            ] {
                ui.strong(i.tr(title));
            }
            ui.end_row();
            for (k, r) in d.points.iter_mut().enumerate() {
                let targets = r
                    .number()
                    .map_or(0, |n| net::targets(&d.chains, &d.order, n).len());
                let resp = ui.selectable_label(d.point == Some(k), &r.name);
                if resp.double_clicked() {
                    double = Some(k);
                } else if resp.clicked() {
                    clicked = Some(k);
                }
                ui.label(r.end.point.to_string());
                // Named apart from the point's own button.
                ui.add(egui::TextEdit::singleline(&mut r.id).desired_width(50.0))
                    .widget_info(|| {
                        egui::WidgetInfo::labeled(
                            egui::Role::TextInput,
                            true,
                            format!("{} {}", i.tr("Net ID"), r.name),
                        )
                    });
                ui.label(targets.to_string());
                ui.end_row();
            }
        });
    if let Some(k) = double {
        d.point = Some(k);
        d.start_chain(k);
    } else if let Some(k) = clicked {
        d.click_point(k);
    }
    ui.separator();
    ui.strong(i.tr("Daisy chains"));
    ui.horizontal(|ui| {
        let connection = d.picked_pair().is_some();
        if ui
            .add_enabled(connection, egui::Button::new(i.tr("Edit connection…")))
            .on_hover_text(i.tr("The connection from the selected point to the next one"))
            .clicked()
        {
            ask = Some(Ask::Edit(None));
        }
        if ui
            .add_enabled(
                connection,
                egui::Button::new(i.tr("Exchange source and target")),
            )
            .clicked()
        {
            ask = Some(Ask::Exchange);
        }
        ui.add_enabled_ui(d.pick.is_some(), |ui| {
            if ui.button(i.tr("Delete")).clicked() {
                d.delete_picked();
            }
            if ui.button(i.tr("Move up")).clicked() {
                d.move_picked(true);
            }
            if ui.button(i.tr("Move down")).clicked() {
                d.move_picked(false);
            }
        });
    });
    let name_of = |id: u32| {
        d.points
            .iter()
            .find(|p| p.number() == Some(id))
            .map(|p| p.name.clone())
    };
    for (c, chain) in d.chains.iter().enumerate() {
        // The heading takes the place of the separator: it selects the whole chain.
        let whole = ChainPick {
            chain: c,
            point: None,
        };
        let mut title = format!("{} {}", i.tr("Daisy chain"), c + 1);
        if d.building == Some(c) {
            title = format!("{title} ({})", i.tr("click the next connection point"));
        }
        if ui
            .selectable_label(d.pick == Some(whole), egui::RichText::new(title).strong())
            .clicked()
        {
            d.pick = Some(whole);
        }
        for (k, id) in chain.iter().enumerate() {
            let pick = ChainPick {
                chain: c,
                point: Some(k),
            };
            let text = match name_of(*id) {
                Some(n) => egui::RichText::new(format!("{id}   {n}")),
                None => egui::RichText::new(format!(
                    "{id}   {}",
                    i.tr("not a connection point of this net")
                ))
                .color(ui.visuals().error_fg_color),
            };
            ui.indent(("net_chain", c, k), |ui| {
                if ui.selectable_label(d.pick == Some(pick), text).clicked() {
                    d.pick = Some(pick);
                }
            });
        }
        ui.separator();
    }
    let other_ends: Vec<(End, End)> = state
        .session()
        .map(|s| {
            d.others
                .iter()
                .filter_map(|(id, _)| ConnectionRef(s.doc.get(*id)?).key())
                .collect()
        })
        .unwrap_or_default();
    let parts = d.parts(&other_ends);
    if !d.chains.is_empty() && parts > 1 {
        ui.colored_label(
            ui.visuals().warn_fg_color,
            i.tr("The net is in {} parts: connect the daisy chains to complete it")
                .replace("{}", &parts.to_string()),
        );
    }
    if !d.others.is_empty() {
        ui.strong(i.tr("Other connections"));
        for (id, name) in &d.others {
            if ui.selectable_label(false, name).double_clicked() {
                ask = Some(Ask::Edit(Some(*id)));
            }
        }
    }
    ask
}

/// Change target order (CON-047): the targets of one point, first first.
fn target_order_window(ctx: &egui::Context, i: &I18n, d: &mut NetPointDialog, id: u32) {
    let mut open = true;
    egui::Window::new(i.tr("Change target order"))
        .open(&mut open)
        .collapsible(false)
        .show(ctx, |ui| {
            let targets = net::targets(&d.chains, &d.order, id);
            let name = |d: &NetPointDialog, id: u32| {
                d.points
                    .iter()
                    .find(|p| p.number() == Some(id))
                    .map_or_else(|| id.to_string(), |p| p.name.clone())
            };
            ui.label(name(d, id));
            let mut step = None;
            egui::Grid::new("net_target_order").show(ui, |ui| {
                for (k, t) in targets.iter().enumerate() {
                    ui.label((k + 1).to_string());
                    ui.label(name(d, *t));
                    ui.add_enabled_ui(k > 0, |ui| {
                        if ui.button("⏶").on_hover_text(i.tr("Move up")).clicked() {
                            step = Some((k, true));
                        }
                    });
                    ui.add_enabled_ui(k + 1 < targets.len(), |ui| {
                        if ui.button("⏷").on_hover_text(i.tr("Move down")).clicked() {
                            step = Some((k, false));
                        }
                    });
                    ui.end_row();
                }
            });
            if let Some((k, up)) = step {
                d.move_target(id, k, up);
            }
        });
    if !open {
        d.order_of = None;
    }
}

pub fn register(r: &mut ActionRegistry<AppState>) {
    r.register(
        seized_core::action::ActionDef::new(
            "insert.net_definition_point",
            "Net definition point",
            "Place a net definition point on a connection line: the net's data and its daisy chains",
        ),
        |s: &mut AppState, _| {
            s.start_tool(Tool::PlaceNetPoint);
            Ok(())
        },
    );
    r.enabled_when("insert.net_definition_point", AppState::can_edit);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;

    #[test]
    fn a_net_point_lists_its_net_and_its_data_reach_the_connections() {
        // T7.23 acceptance through the dialog: the tab lists the net's connections; a
        // property set at the point reaches every member connection.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let page = s
            .create_page("1", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        for y in [190.0, 150.0] {
            let doc = &s.session().unwrap().doc;
            let sym = seized_core::component::symbol(doc, seized_core::symbol_starter::NAME, 1);
            let sym = match sym {
                Some(x) => x,
                None => {
                    let root = s.project.as_ref().unwrap().root;
                    let (_, c) = seized_core::project_symbols::add(
                        doc,
                        root,
                        &seized_core::symbol_starter::library(),
                    )
                    .unwrap();
                    s.project
                        .as_mut()
                        .unwrap()
                        .session
                        .commit("lib", c)
                        .unwrap();
                    seized_core::component::symbol(
                        &s.session().unwrap().doc,
                        seized_core::symbol_starter::NAME,
                        1,
                    )
                    .unwrap()
                }
            };
            let doc = &s.session().unwrap().doc;
            let (_, c) = seized_core::component::place(
                doc,
                page,
                seized_core::symbol_starter::NAME,
                &sym,
                seized_core::symbol::VariantName::A,
                seized_geom::pt(40.0, y),
                &Default::default(),
            )
            .unwrap();
            s.project
                .as_mut()
                .unwrap()
                .session
                .commit("coil", c)
                .unwrap();
        }
        s.update_connections(true).unwrap();
        let (a, b) = seized_core::connection::page_lines(&s.session().unwrap().doc, page)[0];
        let mid = Point::new(a.x, (a.y + b.y) / 2.0);
        s.place_net_point(page, mid, 1.0).unwrap();
        let mut d = s.net_point.clone().expect("the dialog opens");
        assert_eq!(d.others.len(), 1, "the net's connection is listed");
        d.name = "N1".into();
        d.color = "BU".into();
        // A property of the table below the tab's own fields.
        let kind = d
            .further
            .iter_mut()
            .find(|(k, ..)| *k == cd::TYPE_DESIGNATION_KEY)
            .unwrap();
        kind.2 = "H07V-K".into();
        s.apply_net_point(&d).unwrap();
        let doc = &s.session().unwrap().doc;
        let k = seized_core::connection::connections(doc).next().unwrap();
        assert_eq!(k.0.text(cd::COLOR_KEY), "BU");
        assert_eq!(k.0.text(cd::TYPE_DESIGNATION_KEY), "H07V-K");
        assert_eq!(k.0.text(net::NAME_KEY), "N1");
    }

    /// A dialog on a net of `n` points with IDs from 1.
    fn dialog(n: u32) -> NetPointDialog {
        NetPointDialog {
            id: ObjectId::new(),
            connections_tab: true,
            name: String::new(),
            potential: String::new(),
            signal: String::new(),
            cross_section: String::new(),
            cross_unit: CrossSectionUnit::AsInProject,
            color: String::new(),
            further: Vec::new(),
            points: (1..=n)
                .map(|k| PointRow {
                    end: End {
                        function: ObjectId::new(),
                        point: 1,
                    },
                    name: format!("-K{k}:1"),
                    id: k.to_string(),
                })
                .collect(),
            chains: Vec::new(),
            order: BTreeMap::new(),
            building: None,
            point: None,
            pick: None,
            order_of: None,
            others: Vec::new(),
            error: None,
        }
    }

    #[test]
    fn daisy_chains_are_built_by_clicking_the_points() {
        // CON-047: start point, the others in order, end; again for the next chain.
        let mut d = dialog(5);
        d.click_point(0);
        assert!(d.chains.is_empty(), "a click alone only selects");
        d.start_chain(0);
        d.click_point(1);
        d.click_point(1);
        d.click_point(2);
        assert_eq!(d.chains, [vec![1, 2, 3]], "a second click adds nothing");
        assert_eq!(d.parts(&[]), 3);
        // Starting the next one ends the first.
        d.start_chain(3);
        d.click_point(4);
        d.end_chain();
        d.start_chain(0);
        d.end_chain();
        assert_eq!(
            d.chains,
            [vec![1, 2, 3], vec![4, 5]],
            "one point is no chain"
        );
        assert_eq!(d.parts(&[]), 2);
        let other = (d.points[2].end, d.points[3].end);
        assert_eq!(d.parts(&[other]), 1, "a connection of the lines joins them");
    }

    #[test]
    fn chains_and_their_points_are_moved_and_deleted() {
        let mut d = dialog(5);
        d.chains = vec![vec![1, 2, 3], vec![4, 5]];
        let pick = |chain, point| Some(ChainPick { chain, point });
        d.pick = pick(0, Some(0));
        d.move_picked(true);
        assert_eq!(d.chains[0], [1, 2, 3], "it is the first already");
        d.move_picked(false);
        assert_eq!(
            (d.chains[0].clone(), d.pick),
            (vec![2, 1, 3], pick(0, Some(1)))
        );
        assert_eq!(d.picked_pair(), Some((1, 3)));
        d.pick = pick(1, None);
        d.move_picked(true);
        assert_eq!(d.chains, [vec![4, 5], vec![2, 1, 3]]);
        d.pick = pick(1, Some(1));
        d.delete_picked();
        assert_eq!(d.chains, [vec![4, 5], vec![2, 3]]);
        d.pick = pick(0, Some(1));
        d.delete_picked();
        assert_eq!(d.chains, [vec![2, 3]], "a chain of one point goes");
        d.pick = pick(0, None);
        d.delete_picked();
        assert!(d.chains.is_empty());
    }

    #[test]
    fn the_target_order_of_a_point_is_changed_with_the_arrows() {
        let mut d = dialog(4);
        d.chains = vec![vec![2, 1, 3], vec![1, 4]];
        d.move_target(1, 2, true);
        assert_eq!(net::targets(&d.chains, &d.order, 1), [2, 4, 3]);
        d.move_target(1, 0, true);
        d.move_target(1, 2, false);
        assert_eq!(net::targets(&d.chains, &d.order, 1), [2, 4, 3]);
    }
}
