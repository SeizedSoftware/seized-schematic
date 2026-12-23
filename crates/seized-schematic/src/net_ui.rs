//! Net definition points in the app (T7.23, ADR-0112; spec CON-045…047): placing them on
//! a net's line and their properties: the Net definition tab (name and data) and the Net
//! connections tab (the net's points with their IDs, the daisy chains, the connections the
//! point stores and the net's others).

use eframe::egui;
use seized_core::action::ActionRegistry;
use seized_core::command::Change;
use seized_core::connection_data as cd;
use seized_core::net;
use seized_core::object::ObjectId;
use seized_core::value::Value;
use seized_geom::Point;

use crate::state::AppState;
use crate::tools::Tool;

/// A point of the net as the Net connections tab lists it.
#[derive(Debug, Clone, PartialEq)]
pub struct PointRow {
    pub function: ObjectId,
    pub point: usize,
    pub name: String,
    /// Its net ID as edited.
    pub id: String,
}

/// The net definition point's dialog (CON-047).
#[derive(Debug, Clone, PartialEq)]
pub struct NetPointDialog {
    pub id: ObjectId,
    pub connections_tab: bool,
    pub name: String,
    pub cross_section: String,
    pub color: String,
    /// One daisy chain per line, IDs separated by commas.
    pub chains: String,
    pub points: Vec<PointRow>,
    /// The connections the point stores, and the net's others, as shown.
    pub stored: Vec<String>,
    pub others: Vec<String>,
    pub invalid: Vec<u32>,
    pub error: Option<String>,
}

impl AppState {
    /// CON-047: a net definition point on the line at `at`; its properties open.
    pub fn place_net_point(&mut self, page: ObjectId, at: Point, tol: f64) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let (id, changes) =
            net::place_on_line(doc, page, at, tol, &[])?.ok_or("Click a connection line")?;
        let label = self.i18n.tr("Insert net definition point").to_string();
        self.commit_on_page(page, label, changes)?;
        self.open_net_point(id);
        Ok(())
    }

    /// The dialog of net definition point `id` (CON-047).
    pub fn open_net_point(&mut self, id: ObjectId) {
        let c = self.completion();
        let Some(s) = self.session() else { return };
        let doc = &s.doc;
        let Some(o) = doc.get(id).filter(|o| net::is(o)) else {
            return;
        };
        let seed = net::seeds(doc, &s.connections)
            .into_iter()
            .find(|(p, _)| *p == id)
            .map(|(_, e)| e);
        let points = seed.map(|e| net::net_points(doc, e)).unwrap_or_default();
        let ids = net::ids_in(doc, &points);
        let rows = points
            .iter()
            .filter_map(|e| {
                let f = doc.get(e.function)?;
                let designation = f
                    .props
                    .get(seized_core::symbol::POINT_DESIGNATION, e.point as u16)
                    .and_then(Value::as_text)
                    .unwrap_or("")
                    .to_string();
                let my = ids
                    .iter()
                    .find(|(_, x)| **x == *e)
                    .map(|(n, _)| n.to_string());
                Some(PointRow {
                    function: e.function,
                    point: e.point,
                    name: format!(
                        "{}:{designation}",
                        seized_core::device_tag::shown(doc, f, &c)
                    ),
                    id: my.unwrap_or_default(),
                })
            })
            .collect();
        let name_of = |k: &seized_core::connection::ConnectionRef<'_>| {
            let end = |e: Option<seized_core::connection::End>| {
                e.and_then(|e| doc.get(e.function))
                    .map(|f| seized_core::device_tag::shown(doc, f, &c))
                    .unwrap_or_default()
            };
            format!("{} - {}", end(k.source()), end(k.target()))
        };
        let stored: Vec<String> = net::managed(doc, id).map(|k| name_of(&k)).collect();
        let mark = id.to_string();
        let others: Vec<String> = net::connections_in(doc, &points)
            .into_iter()
            .filter(|k| k.0.text(net::MANAGED_BY_KEY) != mark)
            .map(|k| name_of(&k))
            .collect();
        let chains = net::chains(o)
            .iter()
            .map(|c| c.iter().map(u32::to_string).collect::<Vec<_>>().join(","))
            .collect::<Vec<_>>()
            .join("\n");
        self.net_point = Some(NetPointDialog {
            id,
            connections_tab: false,
            name: o.text(net::NAME_KEY).to_string(),
            cross_section: o.text(cd::CROSS_SECTION_KEY).to_string(),
            color: o.text(cd::COLOR_KEY).to_string(),
            chains,
            points: rows,
            stored,
            others,
            invalid: net::status(doc, o, &points).invalid,
            error: None,
        });
    }

    /// OK of the dialog (CON-047): the data, the chains and the edited IDs, then the nets
    /// updated so its connections follow.
    pub fn apply_net_point(&mut self, d: &NetPointDialog) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let name = d.name.trim();
        if !name.is_empty()
            && doc
                .of_class(net::CLASS)
                .any(|o| o.id != d.id && o.text(net::NAME_KEY) == name)
        {
            return Err(format!("The net name {name} is used already"));
        }
        let mut chains: Vec<Vec<u32>> = Vec::new();
        for line in d.chains.lines().filter(|l| !l.trim().is_empty()) {
            let chain: Result<Vec<u32>, _> =
                line.split(',').map(|n| n.trim().parse::<u32>()).collect();
            chains.push(chain.map_err(|_| format!("{line}: net IDs are whole numbers"))?);
        }
        let text = |v: &str| (!v.trim().is_empty()).then(|| Value::Text(v.trim().to_string()));
        let mut changes: Vec<Change> = [
            (net::NAME_KEY, text(name)),
            (cd::CROSS_SECTION_KEY, text(&d.cross_section)),
            (cd::COLOR_KEY, text(&d.color)),
        ]
        .into_iter()
        .map(|(k, v)| Change::SetProp {
            id: d.id,
            key: k.into(),
            slot: 0,
            value: v,
        })
        .collect();
        changes.push(net::set_chains(d.id, &chains));
        // Edited IDs, per function.
        let mut by_function: std::collections::BTreeMap<
            ObjectId,
            std::collections::BTreeMap<usize, u32>,
        > = Default::default();
        for r in &d.points {
            let Some(f) = doc.get(r.function) else {
                continue;
            };
            let ids = by_function
                .entry(r.function)
                .or_insert_with(|| net::ids_of(f));
            match r.id.trim().parse::<u32>() {
                Ok(n) => {
                    ids.insert(r.point, n);
                }
                Err(_) if r.id.trim().is_empty() => {
                    ids.remove(&r.point);
                }
                Err(_) => return Err(format!("{}: a net ID is a whole number", r.name)),
            }
        }
        for (f, ids) in by_function {
            if doc.get(f).is_some_and(|o| net::ids_of(o) != ids) {
                changes.push(net::set_ids(f, &ids));
            }
        }
        if !self.can_edit() {
            return Err("the project is open read-only".into());
        }
        let label = self.i18n.tr("Net definition point").to_string();
        let p = self.project.as_mut().ok_or("no project is open")?;
        p.session
            .commit(&label, changes)
            .map_err(|e| e.to_string())?;
        let options = p.session.connections.clone();
        let update = seized_core::potential::update(&p.session.doc, &options);
        p.session
            .commit_system(&label, update)
            .map_err(|e| e.to_string())?;
        Ok(())
    }
}

/// The dialog's window (CON-047).
pub fn window(state: &mut AppState, ctx: &egui::Context) {
    let Some(mut d) = state.net_point.take() else {
        return;
    };
    let i = state.i18n.clone();
    let (mut ok, mut cancel) = (false, false);
    crate::multi_user_ui::set_held_by(ctx, state.dialog_held_by());
    egui::Window::new(i.tr("Net definition point"))
        .default_width(520.0)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.selectable_value(&mut d.connections_tab, false, i.tr("Net definition"));
                ui.selectable_value(&mut d.connections_tab, true, i.tr("Net connections"));
            });
            ui.separator();
            crate::multi_user_ui::fields(ui, &i, |ui| {
                if d.connections_tab {
                    ui.strong(i.tr("Connection points"));
                    egui::Grid::new("net_points").striped(true).show(ui, |ui| {
                        ui.strong(i.tr("Connection point"));
                        ui.strong(i.tr("Net ID"));
                        ui.end_row();
                        for r in &mut d.points {
                            ui.label(&r.name);
                            ui.add(egui::TextEdit::singleline(&mut r.id).desired_width(50.0));
                            ui.end_row();
                        }
                    });
                    ui.strong(i.tr("Daisy chains"));
                    ui.label(i.tr("One chain per line: net IDs separated by commas"));
                    ui.add(crate::widgets::multiline(&mut d.chains));
                    if !d.invalid.is_empty() {
                        let ids: Vec<String> = d.invalid.iter().map(u32::to_string).collect();
                        ui.colored_label(
                            egui::Color32::RED,
                            format!("{}: {}", i.tr("Invalid net IDs"), ids.join(", ")),
                        );
                    }
                    ui.strong(i.tr("Stored connections"));
                    for k in &d.stored {
                        ui.label(k);
                    }
                    ui.strong(i.tr("Other connections"));
                    for k in &d.others {
                        ui.label(k);
                    }
                } else {
                    egui::Grid::new("net_definition")
                        .num_columns(2)
                        .show(ui, |ui| {
                            ui.label(i.tr("Net name"));
                            ui.text_edit_singleline(&mut d.name);
                            ui.end_row();
                            ui.label(i.tr("Cross-section / diameter"));
                            ui.text_edit_singleline(&mut d.cross_section);
                            ui.end_row();
                            ui.label(i.tr("Color / number"));
                            ui.text_edit_singleline(&mut d.color);
                            ui.end_row();
                        });
                }
            });
            if let Some(e) = &d.error {
                ui.colored_label(egui::Color32::RED, e);
            }
            ui.horizontal(|ui| {
                let may = !crate::multi_user_ui::view_only(ui.ctx());
                ok = ui.add_enabled(may, egui::Button::new(i.tr("OK"))).clicked();
                cancel = ui.button(i.tr("Cancel")).clicked();
            });
        });
    crate::multi_user_ui::set_held_by(ctx, None);
    state.dialog_refresh |= crate::multi_user_ui::refresh_pressed(ctx);
    if cancel {
        return;
    }
    if ok {
        match state.apply_net_point(&d) {
            Ok(()) => return,
            Err(e) => d.error = Some(e),
        }
    }
    state.net_point = Some(d);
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
        s.apply_net_point(&d).unwrap();
        let doc = &s.session().unwrap().doc;
        let k = seized_core::connection::connections(doc).next().unwrap();
        assert_eq!(k.0.text(cd::COLOR_KEY), "BU");
        assert_eq!(k.0.text(net::NAME_KEY), "N1");
    }
}
