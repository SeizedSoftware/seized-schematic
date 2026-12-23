//! The topology navigator (T7.19, ADR-0110; spec CAB-058, CAB-062): routing paths, routing
//! points and targets with their predefined filters, and the Cables / connections of a
//! routing path.

use eframe::egui;
use seized_core::action::ActionRegistry;
use seized_core::function::Function;
use seized_core::identifier::Block;
use seized_core::object::ObjectId;
use seized_core::page::NaturalKey;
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
    /// Tree or list, with the list's preselection and sorting.
    pub mode: crate::nav_commands::ListMode,
    /// The connection filter dialog (CAB-054).
    pub filter: Option<crate::topology_tabs::FilterWindow>,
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
    pub available: Vec<ObjectId>,
    pub connected: Vec<ObjectId>,
    pub left: Vec<ObjectId>,
    pub right: Vec<ObjectId>,
    /// The left side as tree or list.
    pub mode: crate::nav_commands::ListMode,
}

impl GenerateDialog {
    /// The arrow buttons: the selection of one side moved to the other.
    pub fn move_selected(&mut self, to_connected: bool) {
        let (from, to, sel) = if to_connected {
            (&mut self.available, &mut self.connected, &mut self.left)
        } else {
            (&mut self.connected, &mut self.available, &mut self.right)
        };
        to.extend(from.iter().copied().filter(|id| sel.contains(id)));
        from.retain(|id| !sel.contains(id));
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
    /// The connections routed as this row: a cable's all.
    pub connections: Vec<ObjectId>,
}

impl AppState {
    pub(crate) fn topology_step(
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
        // A generated topology function stands for its device's main function.
        let connected = ts::generated(doc, point)
            .into_iter()
            .map(|(t, _)| {
                let key = Function(t).device_key(&c);
                doc.of_class(seized_core::function::CLASS)
                    .filter(|f| !tp::is_topology_function(f) && Function(f).device_key(&c) == key)
                    .max_by_key(|f| Function(f).is_main())
                    .map_or(t.id, |f| f.id)
            })
            .collect();
        let available = ts::without_topology(doc, &c)
            .into_iter()
            .map(|f| f.id)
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
        let changes = seized_core::topology_structures::set_connected(
            doc,
            d.point,
            &d.connected,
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
                connections: seized_core::routing::connections_in(doc, &[p.object.id], &c),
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

/// One object as the navigator lists it (CAB-058).
#[derive(Debug, Clone, PartialEq)]
struct Row {
    id: ObjectId,
    kind: NavKind,
    /// A target standing for its device; an auxiliary function otherwise.
    main: bool,
    placed: bool,
    structure_point: bool,
    /// Its structure identifiers, and its DT.
    structure: String,
    name: String,
    definition: String,
    path_type: String,
    length: String,
    page: String,
}

impl Row {
    fn icon(&self) -> (&'static str, &'static str) {
        match self.kind {
            NavKind::Path => ("insert.routing_path", "Routing path"),
            NavKind::Point if self.structure_point => {
                ("insert.structure_routing_point", "Structure routing point")
            }
            NavKind::Point => ("insert.routing_point", "Routing point"),
            NavKind::Target if self.main => (crate::icons::ui::DEVICE, "Device"),
            NavKind::Target => (crate::icons::ui::FUNCTION_TOPOLOGY, "Auxiliary function"),
        }
    }

    fn cell(&self, i: &crate::i18n::I18n, column: usize) -> String {
        match column {
            0 => format!("{}{}", self.structure, self.name),
            1 => i.tr(self.icon().1).to_string(),
            2 => i.tr(&self.definition).to_string(),
            3 => self.path_type.clone(),
            4 => self.length.clone(),
            _ => self.page.clone(),
        }
    }
}

/// The list's columns (CAB-058, CAB-048), then the configured ones.
const LIST: crate::nav_list::List<'static> = crate::nav_list::List {
    id: "topology_nav_list",
    class: seized_core::function::CLASS,
    titles: &[
        "DT",
        "Kind",
        "Function definition",
        "Routing path type",
        "Routing length (mm)",
        "Page",
    ],
};

fn view(s: &mut AppState) -> (&mut crate::nav_commands::ListMode, &mut Vec<ObjectId>) {
    (&mut s.topology_nav.mode, &mut s.topology_nav.selected)
}

/// What a click in the navigator asks for.
enum Ask {
    Select(ObjectId, bool),
    Generate(ObjectId),
    GenerateAutomatic(ObjectId),
    /// A new unplaced routing point, path or target (CAB-058), with a definition to start
    /// from.
    New(&'static str),
    NewDevice,
    Place(Vec<ObjectId>),
    PlaceAutomatic(ObjectId),
    GoTo(ObjectId),
    Properties(ObjectId, bool),
    Contents(ObjectId),
    Filter(Vec<ObjectId>),
    Delete(Vec<ObjectId>),
    Common(crate::nav_commands::Common),
}

impl AppState {
    /// The navigator's rows under its kind filter, saved filter and Find field.
    fn topology_rows(&self) -> Vec<Row> {
        let Some(doc) = self.session().map(|s| &s.doc) else {
            return Vec::new();
        };
        let c = self.completion();
        let find = self.topology_nav.find.to_lowercase();
        tp::navigator(doc, self.topology_nav.only, &c)
            .into_iter()
            .filter(|(_, _, o)| {
                self.nav_passes(crate::filter_ui::NavList::Topology, o)
                    && (self.topology_nav.mode.list || self.topology_nav.mode.shows(o.id))
            })
            .map(|(kind, name, o)| {
                let (device, structure): (Vec<_>, Vec<_>) = seized_core::device_tag::blocks_of(o)
                    .into_iter()
                    .partition(|(b, _)| *b == Block::Device);
                let f = Function(o);
                let of_structure = seized_core::device_tag::full(&structure, &c.syntax);
                let own = seized_core::device_tag::full(&device, &c.syntax);
                Row {
                    id: o.id,
                    kind,
                    main: f.is_main(),
                    placed: f.is_placed(doc),
                    structure_point: tp::is_structure_routing_point(o),
                    structure: of_structure,
                    name: if own.is_empty() { name } else { own },
                    definition: f
                        .definition()
                        .map(|d| d.name().to_string())
                        .unwrap_or_default(),
                    path_type: tp::path_type(o, &self.lang, &self.lang).to_string(),
                    length: tp::length(o)
                        .filter(|_| kind != NavKind::Target)
                        .map(|l| format!("{l:.0}"))
                        .unwrap_or_default(),
                    page: o
                        .parent
                        .filter(|_| f.is_placed(doc))
                        .and_then(|p| doc.get(p))
                        .map(|p| seized_core::page::PageRef(p).full_name(&self.page_structure))
                        .unwrap_or_default(),
                }
            })
            .filter(|r| find.is_empty() || r.cell(&self.i18n, 0).to_lowercase().contains(&find))
            .collect()
    }

    /// The dialog generating an unplaced topology function (CAB-058): a routing point or
    /// path with its definition, a target with the definition chosen in it.
    fn new_topology_object(&mut self, definition: &str) {
        let full_dt = self
            .session()
            .filter(|_| !definition.is_empty())
            .map(|s| {
                let c = self.completion();
                let tag = seized_core::component::proposed_unplaced(&s.doc, &[], definition, &c);
                seized_core::device_tag::full(&tag, &c.syntax)
            })
            .unwrap_or_default();
        self.dialog = Some(crate::state::Dialog::GenerateFunctions(
            crate::device_nav::GenerateDialog {
                full_dt,
                definition: definition.to_string(),
                points: 1,
                topology: true,
                ..Default::default()
            },
        ));
    }

    fn run_topology_ask(&mut self, ask: Ask) -> Result<(), String> {
        match ask {
            Ask::Select(id, add) => {
                let sel = &mut self.topology_nav.selected;
                if !add {
                    *sel = vec![id];
                } else if sel.contains(&id) {
                    sel.retain(|x| *x != id);
                } else {
                    sel.push(id);
                }
                Ok(())
            }
            Ask::Generate(id) => self.open_generate_dialog(id),
            Ask::GenerateAutomatic(id) => {
                let n = self.generate_topology_functions(&[id])?;
                self.status = format!("{} {n}", self.i18n.tr("Topology functions generated:"));
                Ok(())
            }
            Ask::New(definition) => {
                self.new_topology_object(definition);
                Ok(())
            }
            Ask::NewDevice => {
                let mut d = self.new_device_dialog(Vec::new())?;
                d.topology = true;
                self.dialog = Some(crate::state::Dialog::NewDevice(Box::new(d)));
                Ok(())
            }
            Ask::Place(ids) => self.place_topology(&ids),
            Ask::PlaceAutomatic(id) => self.place_topology_automatically(id),
            Ask::GoTo(id) => self.go_to_function(id),
            Ask::Properties(id, global) => {
                self.open_properties(id, global);
                Ok(())
            }
            Ask::Contents(id) => {
                self.topology_nav.contents = Some(id);
                Ok(())
            }
            Ask::Filter(ids) => self.open_connection_filter(ids),
            Ask::Delete(ids) => {
                self.dialog = Some(crate::state::Dialog::ConfirmDeleteFunctions { ids });
                Ok(())
            }
            Ask::Common(c) => {
                crate::nav_commands::run(self, c, Some(view));
                Ok(())
            }
        }
    }
}

fn row_menu(
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    row: &Row,
    these: Vec<ObjectId>,
    mode: &crate::nav_commands::ListMode,
    ask: &mut Option<Ask>,
) {
    let mut item = |ui: &mut egui::Ui, label: &str, a: Ask| {
        if ui.button(i.tr(label)).clicked() {
            *ask = Some(a);
            ui.close();
        }
    };
    item(ui, "Properties", Ask::Properties(row.id, false));
    item(ui, "Properties (global)", Ask::Properties(row.id, true));
    item(ui, "Go to (graphic)", Ask::GoTo(row.id));
    item(ui, "Place", Ask::Place(these.clone()));
    if row.kind == NavKind::Path {
        item(ui, "Cables / connections…", Ask::Contents(row.id));
        item(ui, "Connection filter…", Ask::Filter(these.clone()));
    }
    if row.structure_point {
        item(ui, "Generate topology functions…", Ask::Generate(row.id));
        item(
            ui,
            "Generate functions automatically",
            Ask::GenerateAutomatic(row.id),
        );
        item(
            ui,
            "Place the generated functions automatically",
            Ask::PlaceAutomatic(row.id),
        );
    }
    item(ui, "Delete", Ask::Delete(these.clone()));
    if let Some(c) = crate::nav_commands::menu(
        ui,
        i,
        &these,
        crate::nav_commands::Rows::Functions,
        Some(mode),
    ) {
        *ask = Some(Ask::Common(c));
    }
}

/// The navigator panel (CAB-058).
pub fn show(state: &mut AppState, ui: &mut egui::Ui) {
    let before = state.topology_nav.selected.clone();
    show_navigator(state, ui);
    // UI-040: the graphical preview shows what a navigator selected last.
    if state.topology_nav.selected != before {
        state.preview_ids = state.topology_nav.selected.clone();
    }
}

fn show_navigator(state: &mut AppState, ui: &mut egui::Ui) {
    let i = state.i18n.clone();
    if state.session().is_none() {
        ui.label(i.tr("No project is open."));
        return;
    }
    let mut ask: Option<Ask> = None;
    ui.horizontal_wrapped(|ui| {
        let nav = &mut state.topology_nav;
        ui.selectable_value(&mut nav.only, None, i.tr("All"));
        for k in [NavKind::Path, NavKind::Point, NavKind::Target] {
            ui.selectable_value(&mut nav.only, Some(k), i.tr(kind_label(k)));
        }
        ui.separator();
        ui.add_enabled_ui(state.project.as_ref().is_some(), |ui| {
            ui.menu_button(i.tr("New"), |ui| {
                for (label, a) in [
                    ("Routing point…", Ask::New(tp::ROUTING_POINT)),
                    (
                        "Structure routing point…",
                        Ask::New(tp::STRUCTURE_ROUTING_POINT),
                    ),
                    ("Routing path…", Ask::New(tp::ROUTING_PATH)),
                    ("Target…", Ask::New("")),
                    ("Device…", Ask::NewDevice),
                ] {
                    if ui.button(i.tr(label)).clicked() {
                        ask = Some(a);
                        ui.close();
                    }
                }
            });
        });
        if ui.button(i.tr("Order lengths…")).clicked() {
            state.topology_nav.order_lengths = true;
        }
    });
    crate::filter_ui::nav_selector(state, ui, crate::filter_ui::NavList::Topology);
    ui.horizontal(|ui| {
        state.topology_nav.mode.bar(ui, &i);
        let l = ui.label(i.tr("Find"));
        ui.text_edit_singleline(&mut state.topology_nav.find)
            .labelled_by(l.id);
    });
    let rows = state.topology_rows();
    let mode = state.topology_nav.mode.clone();
    let selected = state.topology_nav.selected.clone();
    let these = |id: ObjectId| {
        if selected.contains(&id) {
            selected.clone()
        } else {
            vec![id]
        }
    };
    let mut show_row = |ui: &mut egui::Ui, row: &Row, text: String| {
        ui.horizontal(|ui| {
            let (icon, tip) = row.icon();
            crate::icons::badge(ui, icon, i.tr(tip));
            if !row.placed {
                crate::icons::badge(ui, crate::icons::ui::UNPLACED, i.tr("Unplaced"));
            }
            let text = if text.is_empty() { "–".into() } else { text };
            let r = ui.selectable_label(selected.contains(&row.id), text);
            if r.clicked() {
                ask = Some(Ask::Select(row.id, ui.input(|x| x.modifiers.command)));
            }
            if r.double_clicked() {
                ask = Some(if row.placed {
                    Ask::GoTo(row.id)
                } else {
                    Ask::Properties(row.id, false)
                });
            }
            r.context_menu(|ui| row_menu(ui, &i, row, these(row.id), &mode, &mut ask));
        });
    };
    let mut out = None;
    if mode.list {
        let by_id: std::collections::HashMap<ObjectId, &Row> = rows
            .iter()
            .filter(|r| mode.shows(r.id))
            .map(|r| (r.id, r))
            .collect();
        let ids: Vec<ObjectId> = rows
            .iter()
            .map(|r| r.id)
            .filter(|id| by_id.contains_key(id))
            .collect();
        let own =
            |id: ObjectId, c: usize| by_id.get(&id).map_or_else(String::new, |r| r.cell(&i, c));
        out = Some(LIST.show(state, ui, &i, &mode, &ids, own, |ui, id, text| {
            if let Some(row) = by_id.get(&id) {
                show_row(ui, row, text);
            }
        }));
    } else {
        // CAB-058: the full identifier structure as the tree's levels.
        let mut groups: std::collections::BTreeMap<NaturalKey, (String, Vec<&Row>)> =
            Default::default();
        for r in &rows {
            groups
                .entry(NaturalKey::new(&r.structure))
                .or_insert_with(|| (r.structure.clone(), Vec::new()))
                .1
                .push(r);
        }
        egui::ScrollArea::vertical().show(ui, |ui| {
            if groups.is_empty() {
                ui.weak(i.tr("No topology objects yet."));
            }
            for (structure, rows) in groups.values() {
                let title = if structure.is_empty() {
                    i.tr("Without structure identifier")
                } else {
                    structure
                };
                egui::CollapsingHeader::new(title)
                    .id_salt(("topology_structure", structure))
                    .default_open(true)
                    .show(ui, |ui| {
                        for r in rows {
                            show_row(ui, r, r.name.clone());
                        }
                    });
            }
        });
    }
    if let Some(out) = out {
        out.apply(state, &LIST, |s| &mut s.topology_nav.mode);
    }
    if let Some(ask) = ask
        && let Err(e) = state.run_topology_ask(ask)
    {
        state.status = e;
    }
}

/// The list of the Generate topology functions dialog (CAB-063), then the configured
/// columns.
const CANDIDATES: crate::nav_list::List<'static> = crate::nav_list::List {
    id: "topology_candidates",
    class: seized_core::function::CLASS,
    titles: &["DT", "Function definition"],
};

fn function_name(state: &AppState, id: ObjectId) -> String {
    state
        .session()
        .and_then(|s| {
            let o = s.doc.get(id)?;
            Some(seized_core::device_tag::shown(
                &s.doc,
                o,
                &state.completion(),
            ))
        })
        .unwrap_or_default()
}

/// A row that a click adds to or takes out of `selected`.
fn pick(ui: &mut egui::Ui, selected: &mut Vec<ObjectId>, id: ObjectId, name: String) {
    let on = selected.contains(&id);
    if ui.selectable_label(on, name).clicked() {
        if on {
            selected.retain(|x| *x != id);
        } else {
            selected.push(id);
        }
    }
}

/// The dialog's left side: by structure identifiers, or as a list.
fn available_ui(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    d: &mut GenerateDialog,
) -> Option<crate::nav_list::ListOut> {
    let doc = &state.session()?.doc;
    let shown: Vec<ObjectId> = d
        .available
        .iter()
        .copied()
        .filter(|id| doc.get(*id).is_some_and(|o| state.function_visible(o)))
        .collect();
    if d.mode.list {
        let own = |id: ObjectId, column: usize| {
            if column == 0 {
                function_name(state, id)
            } else {
                doc.get(id)
                    .and_then(|o| Function(o).definition().map(|x| x.name().to_string()))
                    .unwrap_or_default()
            }
        };
        let mode = d.mode.clone();
        return Some(
            CANDIDATES.show(state, ui, i, &mode, &shown, own, |ui, id, text| {
                pick(ui, &mut d.left, id, text)
            }),
        );
    }
    let c = state.completion();
    let mut groups: std::collections::BTreeMap<String, Vec<ObjectId>> = Default::default();
    for id in shown {
        let structure = doc
            .get(id)
            .map(seized_core::topology_structures::structure_of)
            .unwrap_or_default();
        groups
            .entry(seized_core::device_tag::full(&structure, &c.syntax))
            .or_default()
            .push(id);
    }
    egui::ScrollArea::vertical()
        .id_salt("topology_available")
        .max_height(260.0)
        .show(ui, |ui| {
            for (structure, ids) in groups {
                let title = if structure.is_empty() {
                    i.tr("Without structure identifier")
                } else {
                    &structure
                };
                egui::CollapsingHeader::new(title)
                    .id_salt(("candidates", &structure))
                    .default_open(true)
                    .show(ui, |ui| {
                        for id in ids {
                            pick(ui, &mut d.left, id, function_name(state, id));
                        }
                    });
            }
        });
    None
}

/// The Generate topology functions window (CAB-063) and the order lengths (CAB-050).
pub fn extra_windows(state: &mut AppState, ctx: &egui::Context) {
    let i = state.i18n.clone();
    if let Some(mut d) = state.topology_nav.generate.take() {
        let (mut ok, mut cancel) = (false, false);
        let mut out = None;
        egui::Window::new(i.tr("Generate topology functions"))
            .collapsible(false)
            .show(ctx, |ui| {
                // CAB-063: the device navigator's filter with its quick input.
                let f = crate::filter_ui::selector(ui, &i, "functions", &mut state.function_filter);
                crate::filter_ui::apply_selector(
                    state,
                    crate::filter_ui::FilterTarget::Functions,
                    f,
                );
                ui.horizontal(|ui| d.mode.bar(ui, &i));
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.set_min_size(egui::vec2(320.0, 280.0));
                        ui.strong(i.tr("Main functions without topology"));
                        out = available_ui(state, ui, &i, &mut d);
                    });
                    ui.vertical(|ui| {
                        if ui.button(">").clicked() {
                            d.move_selected(true);
                        }
                        if ui.button("<").clicked() {
                            d.move_selected(false);
                        }
                    });
                    ui.vertical(|ui| {
                        ui.strong(i.tr("Connected topology functions"));
                        egui::ScrollArea::vertical()
                            .id_salt("topology_connected")
                            .max_height(260.0)
                            .show(ui, |ui| {
                                for id in &d.connected {
                                    let name = function_name(state, *id);
                                    pick(ui, &mut d.right, *id, name);
                                }
                            });
                    });
                });
                ui.horizontal(|ui| {
                    ok = ui.button(i.tr("OK")).clicked();
                    cancel = ui.button(i.tr("Cancel")).clicked();
                });
            });
        if !cancel {
            state.topology_nav.generate = Some(d);
        }
        if let Some(out) = out {
            out.apply(state, &CANDIDATES, |s| {
                &mut s.topology_nav.generate.get_or_insert_default().mode
            });
        }
        if ok && let Err(e) = state.apply_generate_dialog() {
            state.status = e;
        }
    }
    if state.topology_nav.order_lengths {
        let rows = state
            .session()
            .map(|s| {
                seized_core::routing::order_lengths(
                    &s.doc,
                    seized_core::cable::project_length_unit(&state.settings),
                )
            })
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
                            if ui.button(i.tr("Change route…")).clicked() {
                                ask = Some((r.id, 3));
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
        Some((id, 3)) => {
            let chosen = rows
                .iter()
                .find(|r| r.id == id)
                .map_or(&[][..], |r| &r.connections);
            if let Err(e) = state.reroute_dialog(Some(path), chosen) {
                state.status = e;
            }
        }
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
        d.left = d.available[..3].to_vec();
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
        d.right = vec![d.connected[0]];
        d.move_selected(false);
        s.apply_generate_dialog().unwrap();
        let doc = &s.session().unwrap().doc;
        assert_eq!(
            seized_core::topology_structures::generated(doc, srp).len(),
            2
        );
    }
}
