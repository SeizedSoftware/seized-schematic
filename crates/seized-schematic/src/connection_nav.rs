//! The connections navigator (T4.5, ADR-0044; spec CON-025, CON-029, CON-033…036, CON-039,
//! CON-040): every connection of the project as a tree, each connection under its source's
//! and its target's DT, or as a sortable list; Find; New (an unplaced connection), Delete
//! (unplaced ones), Place, Exchange source and target, Go to and Properties.

use crate::i18n::I18n;
use crate::state::{AppState, Dialog};
use eframe::egui;
use seized_core::connection::{self, Administration, ConnectionRef, End};
use seized_core::connection_data as cd;
use seized_core::format::Choice;
use seized_core::object::ObjectId;
use seized_core::page::NaturalKey;
use seized_core::unplaced;

/// The navigator's state.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ConnectionNav {
    pub find: String,
    pub selected: Vec<ObjectId>,
    /// Tree or list (CON-039), with the list's preselection and sorting.
    pub mode: crate::nav_commands::ListMode,
}

/// The New connection dialog (CON-033): a connection definition and the ends.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct NewDialog {
    pub definition: String,
    pub source: Option<End>,
    pub target: Option<End>,
}

/// One connection as listed.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub id: ObjectId,
    pub designation: String,
    pub source: String,
    pub target: String,
    pub definition: String,
    pub color: String,
    pub cross_section: String,
    pub administration: Administration,
    pub pages: String,
    /// CON-039: the potential the last project-wide update gave it.
    pub potential: String,
    /// CON-039: its (first) part number.
    pub part: String,
}

/// The list's columns (CON-039, CON-029: sortable by type of administration).
pub const COLUMNS: [&str; 10] = [
    "Connection designation",
    "Source",
    "Target",
    "Function definition",
    "Colour / number",
    "Cross-section / diameter",
    "Type of administration",
    "Pages",
    "Potential name",
    "Part number [1]",
];

impl Row {
    pub(crate) fn cell(&self, i: &I18n, c: usize) -> String {
        match c {
            0 => self.designation.clone(),
            1 => self.source.clone(),
            2 => self.target.clone(),
            3 => self.definition.clone(),
            4 => self.color.clone(),
            5 => self.cross_section.clone(),
            6 => i.tr(self.administration.name()).to_string(),
            7 => self.pages.clone(),
            8 => self.potential.clone(),
            _ => self.part.clone(),
        }
    }
}

impl AppState {
    /// Every connection of the project as a row, filtered by Find, by source (the list view
    /// sorts by its columns).
    pub fn connection_rows(&self) -> Vec<Row> {
        let Some(s) = self.session() else {
            return Vec::new();
        };
        let i = &self.i18n;
        let defs = seized_core::function_definitions::library();
        let mut rows: Vec<Row> = connection::connections(&s.doc)
            // CAB-005: connections an external shield makes external are not listed.
            .filter(|c| !seized_core::cable::externally_shielded(&s.doc, c.0))
            .map(|c| {
                let definition = c.0.text(connection::DEFINITION_KEY);
                Row {
                    id: c.0.id,
                    designation: c.0.text(cd::DESIGNATION_KEY).to_string(),
                    source: crate::definition_point_ui::end_label(self, c.source()),
                    target: crate::definition_point_ui::end_label(self, c.target()),
                    definition: defs
                        .get(definition)
                        .map_or_else(|| definition.to_string(), |d| i.tr(d.name()).to_string()),
                    color: c.0.text(cd::COLOR_KEY).to_string(),
                    cross_section: cd::cross_section_text(c.0),
                    administration: c.administration(),
                    potential: c.0.text(seized_core::potential::NAME_KEY).to_string(),
                    part: c
                        .0
                        .text(seized_core::connection_data::PART_NUMBER_KEY)
                        .to_string(),
                    pages: c
                        .pages()
                        .iter()
                        .filter_map(|p| s.doc.get(*p))
                        .map(|p| seized_core::page::PageRef(p).full_name(&self.page_structure))
                        .collect::<Vec<_>>()
                        .join(", "),
                }
            })
            .collect();
        rows.retain(|r| {
            s.doc
                .get(r.id)
                .is_some_and(|o| self.nav_passes(crate::filter_ui::NavList::Connections, o))
        });
        let find = self.connection_nav.find.to_lowercase();
        if !find.is_empty() {
            rows.retain(|r| {
                (0..COLUMNS.len()).any(|c| r.cell(i, c).to_lowercase().contains(&find))
            });
        }
        rows.sort_by(|a, b| {
            NaturalKey::new(&a.designation)
                .cmp(&NaturalKey::new(&b.designation))
                .then_with(|| NaturalKey::new(&a.source).cmp(&NaturalKey::new(&b.source)))
        });
        rows
    }

    /// Creates an unplaced connection (CON-033: New), one undoable step.
    pub fn new_connection(&mut self, d: &NewDialog) -> Result<ObjectId, String> {
        let s = self.session().ok_or("no project is open")?;
        let definition = (!d.definition.is_empty()).then_some(d.definition.as_str());
        let o = unplaced::new_object(&s.doc, d.source, d.target, definition, &s.connections)?;
        let id = o.id;
        self.commit_connections(
            "New connection",
            vec![seized_core::command::Change::Insert(o)],
        )?;
        self.connection_nav.selected = vec![id];
        Ok(id)
    }

    /// Commits connection changes the user asked for that touch what the update owns on
    /// placed connections (ends, definition, administration), as one undoable step.
    pub(crate) fn commit_connections(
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
        p.session
            .commit_system(&label, changes)
            .map_err(|e| e.to_string())
    }

    /// Deletes the selected unplaced connections (CON-036).
    pub fn delete_connections(&mut self, ids: &[ObjectId]) -> Result<(), String> {
        let s = self.session().ok_or("no project is open")?;
        let changes = unplaced::delete(&s.doc, ids)?;
        self.commit_connections("Delete connections", changes)?;
        self.connection_nav.selected.retain(|id| !ids.contains(id));
        Ok(())
    }

    /// Exchange source and target from the navigator (CON-025).
    pub fn exchange_connections(&mut self, ids: &[ObjectId]) -> Result<(), String> {
        let s = self.session().ok_or("no project is open")?;
        let changes = unplaced::exchange(&s.doc, ids, &s.connections)?;
        self.commit_connections("Exchange source and target", changes)
    }

    /// Place (CON-035): the connections are placed with the next clicks on lines, one per
    /// click, until the last.
    pub fn start_placing_connections(&mut self, ids: Vec<ObjectId>) -> Result<(), String> {
        if self.open_pages().is_empty() {
            return Err("Open a page to place connections on".into());
        }
        if ids.is_empty() {
            return Err("Select connections to place".into());
        }
        self.start_tool(crate::tools::Tool::PlaceConnections { queue: ids });
        Ok(())
    }

    /// A pick of the Place command: the first queued connection goes onto the line nearest
    /// the click; the command ends with the last.
    pub(crate) fn place_next_connection(
        &mut self,
        page: ObjectId,
        at: seized_geom::Point,
        tol: f64,
        queue: Vec<ObjectId>,
    ) -> Result<(), String> {
        let Some((first, rest)) = queue.split_first() else {
            self.tools.cancel();
            return Ok(());
        };
        let doc = &self.session().ok_or("no project is open")?.doc;
        let Some((_, changes)) = unplaced::place(doc, *first, page, at, tol)? else {
            return Err("Click a connection line".into());
        };
        let label = self.i18n.tr("Place connection").to_string();
        self.commit_on_page(page, label, changes)?;
        if rest.is_empty() {
            self.tools.cancel();
        } else if let crate::tools::Tool::PlaceConnections { queue } = &mut self.tools.active {
            *queue = rest.to_vec();
        }
        Ok(())
    }

    /// Go to (graphic) (CON-039): the connection's first definition point, else its source
    /// (or target) function on its page.
    pub fn go_to_connection(&mut self, id: ObjectId) -> Result<(), String> {
        let s = self.session().ok_or("no project is open")?;
        let c = s
            .doc
            .get(id)
            .and_then(ConnectionRef::of)
            .ok_or("Not a connection")?;
        if let Some(w) = connection::course_of(&s.doc, c, &s.connections)
            && let Some(point) = w.definition_points.first().copied()
        {
            return self.go_to_element(point);
        }
        let end = [c.source(), c.target()]
            .into_iter()
            .flatten()
            .find(|e| {
                s.doc
                    .get(e.function)
                    .is_some_and(|o| seized_core::function::Function(o).is_placed(&s.doc))
            })
            .ok_or("Neither end of the connection is placed")?;
        self.go_to_function(end.function)
    }

    /// Opens the page of element `id` with it selected.
    pub(crate) fn go_to_element(&mut self, id: ObjectId) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let o = doc.get(id).ok_or("the element is gone")?;
        let page = o.parent.ok_or("the element is not placed")?;
        let at = seized_core::component::insertion_point(o);
        self.open_page(page);
        self.element_selection.page = Some(page);
        self.element_selection.ids = [id].into_iter().collect();
        if let Some(at) = at {
            self.jump_to(page, at, false)?;
        }
        Ok(())
    }

    /// Go to source / target (CON-039).
    pub fn go_to_end(&mut self, id: ObjectId, source: bool) -> Result<(), String> {
        let s = self.session().ok_or("no project is open")?;
        let c = s
            .doc
            .get(id)
            .and_then(ConnectionRef::of)
            .ok_or("Not a connection")?;
        let end = if source { c.source() } else { c.target() };
        let end = end.ok_or("That end is empty")?;
        self.go_to_function(end.function)
    }
}

/// What a click asks of the application, done after drawing.
enum Ask {
    Select(ObjectId, bool),
    Properties(Vec<ObjectId>),
    /// EDT-059, CON-039: the connection with its representations.
    PropertiesGlobal(ObjectId),
    GoTo(ObjectId),
    GoToEnd(ObjectId, bool),
    New,
    Delete(Vec<ObjectId>),
    Place(Vec<ObjectId>),
    Exchange(Vec<ObjectId>),
    /// The protection dialog on these connections (DEV-067).
    Protect(Vec<ObjectId>),
    /// Route these connections through the topology (CON-039, CAB-045), in the layout
    /// space or freely there.
    Route(RouteIn, Vec<ObjectId>),
    /// The automatic bundling dialog on these connections (CON-039).
    Bundle(Vec<ObjectId>),
    /// A connection numbering command on these connections (NUM-015).
    Numbering(crate::connection_numbering_ui::Command, Vec<ObjectId>),
    /// A command the navigators share.
    Common(crate::nav_commands::Common),
}

/// Where the connections navigator routes (CON-039).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RouteIn {
    Topology,
    LayoutSpace,
    Freely,
}

fn row_menu(
    ui: &mut egui::Ui,
    i: &I18n,
    row: &Row,
    these: Vec<ObjectId>,
    mode: &crate::nav_commands::ListMode,
    ask: &mut Option<Ask>,
) {
    if ui.button(i.tr("Properties")).clicked() {
        *ask = Some(Ask::Properties(these.clone()));
        ui.close();
    }
    if ui.button(i.tr("Properties (global)")).clicked() {
        *ask = Some(Ask::PropertiesGlobal(row.id));
        ui.close();
    }
    if ui.button(i.tr("Go to (graphic)")).clicked() {
        *ask = Some(Ask::GoTo(row.id));
        ui.close();
    }
    if ui.button(i.tr("Go to source")).clicked() {
        *ask = Some(Ask::GoToEnd(row.id, true));
        ui.close();
    }
    if ui.button(i.tr("Go to target")).clicked() {
        *ask = Some(Ask::GoToEnd(row.id, false));
        ui.close();
    }
    if ui.button(i.tr("Place")).clicked() {
        *ask = Some(Ask::Place(these.clone()));
        ui.close();
    }
    if ui.button(i.tr("Exchange source and target")).clicked() {
        *ask = Some(Ask::Exchange(these.clone()));
        ui.close();
    }
    if ui.button(i.tr("Protection…")).clicked() {
        *ask = Some(Ask::Protect(these.clone()));
        ui.close();
    }
    for (label, how) in [
        ("Route (topology)", RouteIn::Topology),
        ("Route (layout space)", RouteIn::LayoutSpace),
        ("Free routing (layout space)", RouteIn::Freely),
    ] {
        if ui.button(i.tr(label)).clicked() {
            *ask = Some(Ask::Route(how, these.clone()));
            ui.close();
        }
    }
    if ui.button(i.tr("Bundle…")).clicked() {
        *ask = Some(Ask::Bundle(these.clone()));
        ui.close();
    }
    // NUM-015: numbering from the connections navigator.
    {
        use crate::connection_numbering_ui::Command;
        for command in [Command::Place, Command::Designate, Command::Delete] {
            if ui.button(format!("{}…", i.tr(command.title()))).clicked() {
                *ask = Some(Ask::Numbering(command, these.clone()));
                ui.close();
            }
        }
    }
    if let Some(c) =
        crate::nav_commands::menu(ui, i, &these, crate::nav_commands::Rows::Other, Some(mode))
    {
        *ask = Some(Ask::Common(c));
    }
    if ui
        .add_enabled(
            row.administration == Administration::Unplaced,
            egui::Button::new(i.tr("Delete")),
        )
        .clicked()
    {
        *ask = Some(Ask::Delete(these));
        ui.close();
    }
}

pub(crate) fn row_label(row: &Row) -> String {
    let name = if row.designation.is_empty() {
        format!("{} – {}", row.source, row.target)
    } else {
        format!("{}: {} – {}", row.designation, row.source, row.target)
    };
    match row.administration {
        Administration::Placed => name,
        a => format!("{name} ({})", a.name()),
    }
}

/// The panel.
/// The list view's columns (CON-039, CON-029: sortable by type of administration), then the
/// configured ones.
const LIST: crate::nav_list::List<'static> = crate::nav_list::List {
    id: "connection_nav_list",
    class: seized_core::connection::CLASS,
    titles: &COLUMNS,
};

/// The navigator's view and selection, for the shared commands.
fn view(s: &mut AppState) -> (&mut crate::nav_commands::ListMode, &mut Vec<ObjectId>) {
    (&mut s.connection_nav.mode, &mut s.connection_nav.selected)
}

pub fn show(state: &mut AppState, ui: &mut egui::Ui) {
    let before = state.connection_nav.selected.clone();
    show_navigator(state, ui);
    // UI-040: the graphical preview shows what a navigator selected last.
    if state.connection_nav.selected != before {
        state.preview_ids = state.connection_nav.selected.clone();
    }
}

fn show_navigator(state: &mut AppState, ui: &mut egui::Ui) {
    let i = state.i18n.clone();
    ui.heading(i.tr("Connections"));
    if state.session().is_none() {
        ui.weak(i.tr("No project open."));
        return;
    }
    let mut ask = None;
    ui.horizontal(|ui| {
        if ui
            .add_enabled(state.can_edit(), egui::Button::new(i.tr("New…")))
            .on_hover_text(i.tr("A new unplaced connection between two connection points"))
            .clicked()
        {
            ask = Some(Ask::New);
        }
        // CON-039: Show / Hide routing connections.
        let mut shown = state.settings.bool(seized_core::routing::SHOW_SETTING);
        if ui
            .checkbox(&mut shown, i.tr("Routing connections"))
            .on_hover_text(i.tr("Show the routing connections on topology pages"))
            .changed()
            && let Err(e) = state.set_setting(
                seized_core::routing::SHOW_SETTING,
                seized_core::value::Value::Bool(shown),
            )
        {
            state.status = e;
        }
        let l = ui.label(i.tr("Find"));
        ui.text_edit_singleline(&mut state.connection_nav.find)
            .labelled_by(l.id);
    });
    crate::filter_ui::nav_selector(state, ui, crate::filter_ui::NavList::Connections);
    ui.horizontal(|ui| {
        state.connection_nav.mode.bar(ui, &i);
    });
    let mode = state.connection_nav.mode.clone();
    let mut rows = state.connection_rows();
    if mode.list {
        rows.retain(|r| mode.shows(r.id));
    }
    let selected = state.connection_nav.selected.clone();
    let these = |id: ObjectId| {
        if selected.contains(&id) {
            selected.clone()
        } else {
            vec![id]
        }
    };
    let mut list_out = None;
    if state.connection_nav.mode.list {
        let by_id: std::collections::HashMap<ObjectId, &Row> =
            rows.iter().map(|r| (r.id, r)).collect();
        let ids: Vec<ObjectId> = rows.iter().map(|r| r.id).collect();
        let own =
            |id: ObjectId, c: usize| by_id.get(&id).map_or_else(String::new, |r| r.cell(&i, c));
        list_out = Some(LIST.show(
            state,
            ui,
            &i,
            &state.connection_nav.mode,
            &ids,
            own,
            |ui, id, text| {
                let Some(row) = by_id.get(&id) else { return };
                // An empty cell shows a dash: a widget needs a name to be reached.
                let text = if text.is_empty() {
                    "–".to_string()
                } else {
                    text
                };
                let resp = ui.selectable_label(selected.contains(&row.id), text);
                if resp.clicked() {
                    ask = Some(Ask::Select(row.id, ui.input(|inp| inp.modifiers.command)));
                }
                if resp.double_clicked() {
                    ask = Some(Ask::Properties(vec![row.id]));
                }
                resp.context_menu(|ui| row_menu(ui, &i, row, these(row.id), &mode, &mut ask));
            },
        ));
    } else {
        // CON-039: each connection under its source's and its target's device.
        let device = |label: &str| {
            label
                .rsplit_once(':')
                .map_or(label, |(dt, _)| dt)
                .to_string()
        };
        let mut groups: std::collections::BTreeMap<String, Vec<usize>> = Default::default();
        for (k, r) in rows.iter().enumerate() {
            let (s, t) = (device(&r.source), device(&r.target));
            groups.entry(s.clone()).or_default().push(k);
            if t != s {
                groups.entry(t).or_default().push(k);
            }
        }
        let mut keys: Vec<String> = groups.keys().cloned().collect();
        keys.sort_by(|a, b| NaturalKey::new(a).cmp(&NaturalKey::new(b)));
        egui::ScrollArea::vertical().show(ui, |ui| {
            for key in keys {
                let title = if key.is_empty() {
                    i.tr("Without DT").to_string()
                } else {
                    key.clone()
                };
                egui::CollapsingHeader::new(title)
                    .id_salt(("connection_device", &key))
                    .default_open(true)
                    .show(ui, |ui| {
                        for k in &groups[&key] {
                            let row = &rows[*k];
                            let resp =
                                ui.selectable_label(selected.contains(&row.id), row_label(row));
                            if resp.clicked() {
                                ask = Some(Ask::Select(
                                    row.id,
                                    ui.input(|inp| inp.modifiers.command),
                                ));
                            }
                            if resp.double_clicked() {
                                ask = Some(Ask::Properties(vec![row.id]));
                            }
                            resp.context_menu(|ui| {
                                row_menu(ui, &i, row, these(row.id), &mode, &mut ask)
                            });
                        }
                    });
            }
        });
    }
    if let Some(out) = list_out {
        out.apply(state, &LIST, |s| &mut s.connection_nav.mode);
    }
    let result = match ask {
        Some(Ask::Select(id, add)) => {
            let sel = &mut state.connection_nav.selected;
            if add {
                if let Some(k) = sel.iter().position(|x| *x == id) {
                    sel.remove(k);
                } else {
                    sel.push(id);
                }
            } else {
                *sel = vec![id];
            }
            Ok(())
        }
        Some(Ask::Protect(ids)) => state.open_protection(ids),
        Some(Ask::Route(how, ids)) => match how {
            RouteIn::Topology => state.route(Some(&ids)).map(|_| ()),
            RouteIn::LayoutSpace => state.route_3d(Some(&ids)).map(|_| ()),
            RouteIn::Freely => state.free_route_connections_3d(&ids).map(|s| {
                state.status = format!("{} {}", state.i18n.tr("Connections routed:"), s.routed);
            }),
        },
        Some(Ask::Bundle(ids)) => {
            state.open_bundling(ids);
            Ok(())
        }
        Some(Ask::Numbering(command, ids)) => {
            let mut d = state.connection_numbering_dialog(command);
            d.pages = Vec::new();
            d.connections = ids;
            state.dialog = Some(Dialog::ConnectionNumbering(d));
            Ok(())
        }
        Some(Ask::Common(c)) => {
            crate::nav_commands::run(state, c, Some(view));
            Ok(())
        }
        Some(Ask::Properties(ids)) => state.edit_properties(ids),
        Some(Ask::PropertiesGlobal(id)) => {
            state.open_connection_global(id);
            Ok(())
        }
        Some(Ask::GoTo(id)) => state.go_to_connection(id),
        Some(Ask::GoToEnd(id, source)) => state.go_to_end(id, source),
        Some(Ask::New) => {
            state.dialog = Some(Dialog::NewConnection(Box::default()));
            Ok(())
        }
        Some(Ask::Delete(ids)) => {
            state.dialog = Some(Dialog::ConfirmDeleteConnections { ids });
            Ok(())
        }
        Some(Ask::Place(ids)) => state.start_placing_connections(ids),
        Some(Ask::Exchange(ids)) => state.exchange_connections(&ids),
        None => Ok(()),
    };
    if let Err(e) = result {
        state.status = e;
    }
}

/// The New connection dialog (CON-033); true when it closes.
pub fn new_dialog_ui(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, d: &mut NewDialog) -> bool {
    let defs = crate::definition_point_ui::connection_definitions(state);
    egui::Grid::new("new_connection")
        .num_columns(2)
        .show(ui, |ui| {
            let l = ui.label(i.tr("Function definition"));
            let current = defs.iter().find(|(k, _)| *k == d.definition).map_or_else(
                || i.tr("From the connection points").to_string(),
                |(_, n)| i.tr(n).to_string(),
            );
            egui::ComboBox::from_id_salt("new_connection_definition")
                .selected_text(current)
                .show_ui(ui, |ui| {
                    ui.selectable_value(
                        &mut d.definition,
                        String::new(),
                        i.tr("From the connection points"),
                    );
                    for (k, n) in &defs {
                        ui.selectable_value(&mut d.definition, k.to_string(), i.tr(n));
                    }
                })
                .response
                .labelled_by(l.id);
            ui.end_row();
            crate::definition_point_ui::ends_rows(state, ui, i, &mut d.source, &mut d.target);
        });
    match crate::app::ok_cancel(ui, i, "OK") {
        Some(true) => match state.new_connection(d) {
            Ok(_) => true,
            Err(e) => {
                state.status = e;
                false
            }
        },
        Some(false) => true,
        None => false,
    }
}
