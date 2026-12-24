//! Phase busbars in the 3D view (T14.10, ADR-0243; spec RTE-008…010): the dialog that turns
//! the connections between framed items into phase busbar connections and back, the DT and
//! part they get, and the dimensions of a busbar without a 3D macro.

use eframe::egui;
use seized_core::connection;
use seized_core::object::ObjectId;
use seized_core::phase_busbar as pb;

use crate::i18n::I18n;
use crate::nav_commands::ListMode;
use crate::state::AppState;

const LIST: crate::nav_list::List<'static> = crate::nav_list::List {
    id: "phase_busbars",
    class: connection::CLASS,
    titles: &["DT", "Function definition", "Source", "Target"],
};

/// How much a busbar without dimensions reaches beyond the outer connection points, mm.
const OVERHANG: f64 = 10.0;
/// The height and depth proposed for it, mm.
const SECTION: (f64, f64) = (10.0, 3.0);

#[derive(Debug, Default)]
pub struct BusbarUi {
    /// The 3D items whose connections the dialog lists, while it is open.
    items: Option<Vec<ObjectId>>,
    selected: Vec<ObjectId>,
    anchor: Option<ObjectId>,
    mode: ListMode,
    assign: Option<Assign>,
    chooser: Option<Box<crate::parts_editor::PartsEditor>>,
    /// Whether the dimensions of the busbar being placed are asked for.
    dimensions: bool,
}

/// The Assign phase busbar dialog.
#[derive(Debug, Default)]
struct Assign {
    ids: Vec<ObjectId>,
    tag: String,
    part: Option<(String, String)>,
    /// The DT selection, with what is typed to find a DT in it.
    devices: Option<String>,
    error: Option<String>,
}

#[derive(Debug)]
enum Ask {
    Select(ObjectId, egui::Modifiers),
    SelectAll,
    Generate(Vec<ObjectId>),
    Delete(Vec<ObjectId>),
    Assign(Vec<ObjectId>),
}

impl AppState {
    /// Lists the connections between the selected items (RTE-008).
    pub(crate) fn list_busbars(&mut self) {
        self.busbar_ui.items = Some(self.selection3d.clone());
    }

    fn change_busbars(&mut self, ids: &[ObjectId], to_busbar: bool) -> Result<(), String> {
        let s = self.session().ok_or("no project is open")?;
        let (label, changes) = if to_busbar {
            (
                "Generate phase busbar connection",
                pb::convert(&s.doc, ids, &s.connections)?,
            )
        } else {
            (
                "Delete phase busbar connection",
                pb::revert(&s.doc, ids, &s.connections)?,
            )
        };
        self.commit_wiring(label, changes)
    }

    /// OK of Assign phase busbar (RTE-009): the part goes into the project with it.
    fn assign_busbar(&mut self, d: &Assign) -> Result<(), String> {
        use seized_core::device_tag as dt;
        let c = self.completion();
        let s = self.session().ok_or("no project is open")?;
        let tag = dt::from_displayed(&d.tag, &dt::Context::default(), &c.syntax, &c.dt)
            .map_err(|e| e.to_string())?;
        let mut changes = Vec::new();
        if let Some(part) = &d.part
            && let Some(central) = self.parts.as_ref().map(|p| &p.session.doc)
        {
            let part = std::slice::from_ref(part);
            changes = seized_core::part_reference::store_parts(&s.doc, central, part)?;
        }
        let part = d.part.as_ref().map(|(n, v)| (n.as_str(), v.as_str()));
        changes.extend(pb::assign(&s.doc, &d.ids, &tag, part, &s.connections, &c)?);
        self.commit_wiring("Assign phase busbar", changes)
    }

    /// The tags of the project's devices, of the phase busbars alone or of all.
    fn device_choices(&self, busbars: bool) -> Vec<String> {
        let Some(doc) = self.session().map(|s| &s.doc) else {
            return Vec::new();
        };
        let c = self.completion();
        let mut out: Vec<String> = doc
            .of_class(seized_core::function::CLASS)
            .filter(|o| !busbars || pb::is_busbar(o))
            .map(|o| {
                let blocks = seized_core::device_tag::blocks_of(o);
                seized_core::device_tag::full(&blocks, &c.syntax)
            })
            .filter(|t| !t.is_empty())
            .collect();
        out.sort_by(|a, b| {
            seized_core::page::NaturalKey::new(a).cmp(&seized_core::page::NaturalKey::new(b))
        });
        out.dedup();
        out
    }

    /// Placing `devices` begins (RTE-010): a phase busbar whose part says no size is asked
    /// for its dimensions, proposed as long as the connection points it joins lie apart.
    pub(crate) fn busbar_picked_up(&mut self, devices: &[ObjectId]) {
        self.busbar_ui.dimensions = false;
        let Some(id) = devices.first().copied() else {
            return;
        };
        let Some(doc) = self.session().map(|s| &s.doc) else {
            return;
        };
        let sized = self.tools3d.bodies.contains_key(&id)
            || seized_core::devices3d::part_dimensions(doc, id).is_some();
        let Some(busbar) = doc.get(id).filter(|o| !sized && pb::is_busbar(o)) else {
            return;
        };
        let reach = pb::reach(doc, busbar, &self.completion());
        self.place_ui.dimensions = (reach + 2.0 * OVERHANG, SECTION.0, SECTION.1);
        self.busbar_ui.dimensions = true;
    }

    /// Whether the dimensions of what is being placed are still asked for.
    pub(crate) fn asks_dimensions(&self) -> bool {
        self.busbar_ui.dimensions
    }
}

pub(crate) fn windows(state: &mut AppState, ctx: &egui::Context) {
    let i = state.i18n.clone();
    generate_window(state, ctx, &i);
    assign_window(state, ctx, &i);
    dimensions_window(state, ctx, &i);
}

fn generate_window(state: &mut AppState, ctx: &egui::Context, i: &I18n) {
    let Some(items) = state.busbar_ui.items.clone() else {
        return;
    };
    let Some(doc) = state.session().map(|s| &s.doc) else {
        state.busbar_ui.items = None;
        return;
    };
    let rows = pb::candidates(doc, &items, &state.completion());
    let ids: Vec<ObjectId> = rows.iter().map(|r| r.connection).collect();
    let mut b = std::mem::take(&mut state.busbar_ui);
    b.selected.retain(|id| ids.contains(id));
    let edit = state.can_edit();
    let mut open = true;
    let mut ask = None;
    let mut shown = None;
    egui::Window::new(i.tr("Generate phase busbar connections"))
        .id(egui::Id::unique("phase_busbars"))
        .open(&mut open)
        .default_size([620.0, 320.0])
        .show(ctx, |ui| {
            if rows.is_empty() {
                ui.weak(i.tr("No connection has both ends at the selected items"));
                return;
            }
            // The list takes the rest of the window.
            egui::Panel::bottom("phase_busbar_commands").show(ui, |ui| {
                ui.horizontal(|ui| {
                    let these = b.selected.clone();
                    let any = edit && !these.is_empty();
                    for (label, a) in [
                        (
                            "Generate phase busbar connection",
                            Ask::Generate(these.clone()),
                        ),
                        ("Delete phase busbar connection", Ask::Delete(these.clone())),
                        ("Assign phase busbar…", Ask::Assign(these)),
                    ] {
                        if ui
                            .add_enabled(any, egui::Button::new(i.tr(label)))
                            .clicked()
                        {
                            ask = Some(a);
                        }
                    }
                })
            });
            let own = |id: ObjectId, c: usize| {
                let Some(r) = rows.iter().find(|r| r.connection == id) else {
                    return String::new();
                };
                match c {
                    0 => r.dt.clone(),
                    1 => i.tr(&r.definition).to_string(),
                    2 => r.source.clone(),
                    _ => r.target.clone(),
                }
            };
            shown = Some(LIST.show_cells(
                state,
                ui,
                i,
                &b.mode,
                &ids,
                |id| vec![id],
                own,
                |ui, id, _, text| {
                    let on = b.selected.contains(&id);
                    // An empty cell shows a dash: a widget needs a name to be reached.
                    let text = if text.is_empty() { "–" } else { &text };
                    let cell = ui.selectable_label(on, text);
                    if cell.clicked() {
                        ask = Some(Ask::Select(id, ui.input(|k| k.modifiers)));
                    }
                    let these = if on { b.selected.clone() } else { vec![id] };
                    cell.context_menu(|ui| ask = menu(ui, i, &these, edit).or(ask.take()));
                },
            ));
        });
    if !open {
        b.items = None;
    }
    state.busbar_ui = b;
    let order = shown.as_ref().map_or(Vec::new(), |s| s.shown.clone());
    if let Some(s) = shown {
        s.apply(state, &LIST, |s| &mut s.busbar_ui.mode);
    }
    let done = match ask {
        Some(Ask::Select(id, keys)) => {
            let b = &mut state.busbar_ui;
            crate::nav_commands::select(&mut b.selected, &mut b.anchor, id, keys, &order);
            Ok(())
        }
        Some(Ask::SelectAll) => {
            state.busbar_ui.selected = ids;
            Ok(())
        }
        Some(Ask::Generate(ids)) => state.change_busbars(&ids, true),
        Some(Ask::Delete(ids)) => state.change_busbars(&ids, false),
        Some(Ask::Assign(ids)) => {
            // What the connections have already is proposed.
            let tag = rows.iter().find(|r| ids.contains(&r.connection));
            state.busbar_ui.assign = Some(Assign {
                tag: tag.map_or(String::new(), |r| r.dt.clone()),
                ids,
                ..Assign::default()
            });
            Ok(())
        }
        None => Ok(()),
    };
    if let Err(e) = done {
        state.status = i.tr(&e).to_string();
    }
}

fn menu(ui: &mut egui::Ui, i: &I18n, these: &[ObjectId], edit: bool) -> Option<Ask> {
    let mut ask = None;
    for (enabled, label, a) in [
        (
            edit,
            "Generate phase busbar connection",
            Ask::Generate(these.to_vec()),
        ),
        (
            edit,
            "Delete phase busbar connection",
            Ask::Delete(these.to_vec()),
        ),
        (edit, "Assign phase busbar…", Ask::Assign(these.to_vec())),
        (true, "Select all", Ask::SelectAll),
    ] {
        if ui
            .add_enabled(enabled, egui::Button::new(i.tr(label)))
            .clicked()
        {
            ask = Some(a);
            ui.close();
        }
    }
    ask
}

fn assign_window(state: &mut AppState, ctx: &egui::Context, i: &I18n) {
    let Some(mut d) = state.busbar_ui.assign.take() else {
        return;
    };
    let busbars = state.device_choices(true);
    let mut answer = None;
    let mut choose_part = false;
    egui::Window::new(i.tr("Assign phase busbar"))
        .id(egui::Id::unique("assign_phase_busbar"))
        .collapsible(false)
        .resizable(false)
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            egui::Grid::new("assign_phase_busbar_fields")
                .num_columns(3)
                .show(ui, |ui| {
                    let l = ui.label(i.tr("DT"));
                    ui.add(crate::widgets::text_field(&mut d.tag, 180.0))
                        .labelled_by(l.id);
                    ui.horizontal(|ui| {
                        ui.add_enabled_ui(!busbars.is_empty(), |ui| {
                            ui.menu_button(crate::ribbon_ui::ARROW, |ui| {
                                for tag in &busbars {
                                    if ui.button(tag).clicked() {
                                        d.tag.clone_from(tag);
                                    }
                                }
                            })
                            .response
                            .on_hover_text(i.tr("Phase busbars of the project"));
                        });
                        if ui.button("…").on_hover_text(i.tr("DT selection")).clicked() {
                            d.devices = Some(String::new());
                        }
                    });
                    ui.end_row();
                    ui.label(i.tr("Part"));
                    let named = |(n, v): &(String, String)| match v.as_str() {
                        "" | "1" => n.clone(),
                        v => format!("{n} ({v})"),
                    };
                    ui.label(d.part.as_ref().map_or("–".into(), named));
                    choose_part = ui.button(i.tr("Part selection…")).clicked();
                    ui.end_row();
                });
            if let Some(e) = &d.error {
                ui.colored_label(ui.visuals().error_fg_color, i.tr(e));
            }
            if d.devices.is_none() && state.busbar_ui.chooser.is_none() {
                answer = crate::app::ok_cancel(ui, i, "OK");
            }
        });
    if let Some(find) = d.devices.take() {
        d.devices = device_window(state, ctx, i, find, &mut d.tag);
    }
    if choose_part {
        match state.parts_database() {
            Ok(_) => {
                let chooser = crate::parts_editor::PartsEditor::chooser();
                state.busbar_ui.chooser = Some(Box::new(chooser));
            }
            Err(e) => d.error = Some(e),
        }
    }
    let mut chooser = state.busbar_ui.chooser.take();
    let part = crate::parts_editor::choose_part(state, ctx, i, "phase_busbar_part", &mut chooser);
    state.busbar_ui.chooser = chooser;
    d.part = part.or(d.part);
    match answer {
        Some(false) => return,
        Some(true) => match state.assign_busbar(&d) {
            Ok(()) => return,
            Err(e) => d.error = Some(e),
        },
        None => {}
    }
    state.busbar_ui.assign = Some(d);
}

/// The DT selection: the tags of the project's devices holding `find`; one clicked goes into
/// `tag`. What is typed to find it, while the window stays open.
fn device_window(
    state: &AppState,
    ctx: &egui::Context,
    i: &I18n,
    mut find: String,
    tag: &mut String,
) -> Option<String> {
    let mut open = true;
    let mut chosen = false;
    egui::Window::new(i.tr("DT selection"))
        .id(egui::Id::unique("phase_busbar_dt"))
        .collapsible(false)
        .default_size([260.0, 320.0])
        .order(egui::Order::Foreground)
        .open(&mut open)
        .show(ctx, |ui| {
            let l = ui.label(i.tr("Find"));
            ui.add(crate::widgets::text_field(&mut find, 200.0))
                .labelled_by(l.id);
            let wanted = find.trim().to_lowercase();
            let mut tags = state.device_choices(false);
            tags.retain(|t| t.to_lowercase().contains(&wanted));
            let height = ui.spacing().interact_size.y;
            let area = egui::ScrollArea::vertical().auto_shrink(false);
            area.show_rows(ui, height, tags.len(), |ui, shown| {
                for t in &tags[shown] {
                    if ui.selectable_label(t == tag, t).clicked() {
                        tag.clone_from(t);
                        chosen = true;
                    }
                }
            });
        });
    let cancelled = ctx.input(|i| i.key_pressed(egui::Key::Escape));
    (open && !chosen && !cancelled).then_some(find)
}

/// The Dimensions dialog of a phase busbar without a 3D macro (RTE-010).
fn dimensions_window(state: &mut AppState, ctx: &egui::Context, i: &I18n) {
    use crate::tools3d_ui::Command;
    let placing = state.tools3d.running.as_ref();
    if !placing.is_some_and(|r| r.command == Command::Devices) {
        state.busbar_ui.dimensions = false;
    }
    if !state.busbar_ui.dimensions {
        return;
    }
    let mut answer = None;
    egui::Window::new(i.tr("Dimensions"))
        .id(egui::Id::unique("phase_busbar_dimensions"))
        .collapsible(false)
        .resizable(false)
        .show(ctx, |ui| {
            let (w, h, d) = &mut state.place_ui.dimensions;
            egui::Grid::new("phase_busbar_dimensions_fields").show(ui, |ui| {
                for (label, v) in [("Width", w), ("Height", h), ("Depth", d)] {
                    let l = ui.label(i.tr(label));
                    ui.add(egui::DragValue::new(v).range(0.5..=10_000.0).suffix(" mm"))
                        .labelled_by(l.id);
                    ui.end_row();
                }
            });
            answer = crate::app::ok_cancel(ui, i, "OK");
        });
    match answer {
        Some(true) => state.busbar_ui.dimensions = false,
        Some(false) => state.cancel_tool3d(),
        None => {}
    }
}

pub fn register(r: &mut seized_core::action::ActionRegistry<AppState>) {
    use seized_core::action::ActionDef;
    r.register(
        ActionDef::new(
            "routing3d.phase_busbars",
            "Generate phase busbar connections",
            "Replace the connections between framed devices by a phase busbar",
        )
        .ui_only()
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, _| {
            s.start_framed(crate::wiring_commands3d_ui::Framed::Busbars)
                .map_err(crate::actions::fail)
        },
    );
    r.enabled_when("routing3d.phase_busbars", |s| s.mouse_space().is_some());
}
