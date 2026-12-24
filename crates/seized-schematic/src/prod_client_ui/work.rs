//! The work list of a step (BLD-035 to BLD-038, BLD-040, BLD-041, BLD-045 to BLD-047): its
//! filters, the table under the chosen column scheme, the selected item's properties and
//! actions, and the dialogs that edit and add elements.

use std::collections::{BTreeMap, BTreeSet};

use eframe::egui;
use egui_extras::{Column, TableBuilder};
use seized_core::prod_notes as pn;
use seized_core::prod_order::{ConnectionKind, ModificationKind, WorkState, WorkStep};
use seized_core::prod_schemes::{self as ps, Button, DEFAULT_SCHEME, FilterField};
use seized_core::prod_work::{self as pw, Direction, End, ItemRef, Scope};

use super::{Done, ProductionClient, WorkRow, notes, step_label};
use crate::i18n::I18n;
use crate::prod_order_ui::{ListView, ProductionView};
use crate::state::AppState;

/// The dialog that edits items (BLD-038) or, with none, adds an element to `step` (BLD-046).
#[derive(Debug, Clone, PartialEq)]
pub struct EditDialog {
    pub step: WorkStep,
    pub items: Vec<ItemRef>,
    /// The fields typed into; the others stay as they are.
    pub typed: BTreeMap<String, String>,
}

/// An installed item about to be reset (BLD-046: "already installed").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reset {
    pub index: usize,
}

pub fn kind_label(k: ConnectionKind) -> &'static str {
    match k {
        ConnectionKind::Wire => "Wires",
        ConnectionKind::WireJumper => "Wire jumpers",
        ConnectionKind::Cable => "Cables",
        ConnectionKind::Tube => "Tubes",
    }
}

fn kind_icon(k: ConnectionKind) -> &'static str {
    match k {
        ConnectionKind::Wire => "data.connections_navigator",
        ConnectionKind::WireJumper => "insert.jumper",
        ConnectionKind::Cable => "data.cables",
        ConnectionKind::Tube => "data.configure_hose_lines",
    }
}

pub fn modification_label(k: ModificationKind) -> &'static str {
    match k {
        ModificationKind::Uninstall => "Uninstall",
        ModificationKind::DismantleAndReuse => "Dismantle and reuse",
        ModificationKind::Move => "Move to",
    }
}

pub(super) fn button_label(b: Button) -> &'static str {
    match b {
        Button::Install => "Install",
        Button::Lock => "Lock",
        Button::Annotations => "Annotations",
        Button::Tags => "Tags",
        Button::Properties => "Properties",
        Button::Edit => "Edit",
        Button::PrintLabels => "Print labels",
        Button::SendToMachine => "Send to machine",
        Button::PartsPortal => "Parts portal",
        Button::ShowPage => "Show schematic page",
    }
}

/// The colours of daisy chains' shared points (BLD-040): one after the other around the
/// colour wheel by the golden angle, so neighbours differ and none repeats.
fn chain_colour(number: usize) -> egui::Color32 {
    let hue = (number as f32 * 0.381_966).fract();
    egui::ecolor::Hsva::new(hue, 0.75, 0.8, 1.0).into()
}

impl AppState {
    /// Whether an item of the current step can be edited, or an element added (BLD-038): the
    /// administrator allows it and the order comes from a spreadsheet.
    fn production_allows(&self, switch: fn(&ps::Workflow) -> bool) -> bool {
        let (Some(p), Some(v)) = (&self.production_client, &self.production) else {
            return false;
        };
        switch(&p.workflow.workflow) && v.order.data.project.is_empty() && !v.order.check_mode
    }

    /// The fields of the edit dialog `d` (BLD-038): the property, its value (empty where the
    /// items differ), whether it can be changed, and the values the administrator offers.
    pub fn production_edit_fields(&self, d: &EditDialog) -> Vec<EditField> {
        let (Some(p), Some(v)) = (&self.production_client, &self.production) else {
            return Vec::new();
        };
        let (o, workflow) = (&v.order, &p.workflow.workflow);
        let adding = d.items.is_empty();
        let identity: &[&str] = match d.step {
            _ if !adding => &[],
            WorkStep::RailsAndDucts => &["Designation", "Type"],
            WorkStep::Components => &["Device tag"],
            WorkStep::Connections => &["Source", "Target"],
            WorkStep::Modifications => &[],
        };
        identity
            .iter()
            .map(|p| p.to_string())
            .chain(pw::edit_properties(o, d.step))
            .map(|property| {
                let mut values = d
                    .items
                    .iter()
                    .map(|r| ps::value(o, r.step, r.index, &property));
                let first = values.next().unwrap_or_default();
                let same = values.all(|x| x == first);
                EditField {
                    // The locks are for the elements the order came with.
                    editable: adding || pw::editable(o, workflow, d.step, &property),
                    choices: match property.as_str() {
                        "Type" if adding => vec!["Rail".into(), "Duct".into()],
                        _ => workflow
                            .rules(d.step)
                            .and_then(|r| r.ranges.get(&property))
                            .cloned()
                            .unwrap_or_default(),
                    },
                    value: if same { first } else { String::new() },
                    property,
                }
            })
            .collect()
    }

    /// Applies the edit dialog `d`: an edit of every property typed into, or a new element.
    pub fn production_apply_edit(&mut self, d: &EditDialog) -> Done {
        if d.items.is_empty() {
            return self.production_add(d.typed.clone());
        }
        for f in self.production_edit_fields(d) {
            if let Some(new) = d.typed.get(&f.property).filter(|t| **t != f.value) {
                self.production_edit(d.items.clone(), &f.property, new)?;
            }
        }
        Ok(())
    }

    /// A click on the status of item `index` (BLD-035, BLD-037): installs an open item; an
    /// installed one is open again, once confirmed when the administrator wants the question
    /// (BLD-046).
    pub fn production_toggle(&mut self, index: usize) -> Done {
        let (Some(v), Some(p)) = (&self.production, &mut self.production_client) else {
            return Err("Open a work step".into());
        };
        let step = v.step.ok_or("Open a work step")?;
        if step == WorkStep::Modifications {
            return self.production_click(index);
        }
        if step == WorkStep::Connections && v.order.check_mode {
            return self.production_check(index);
        }
        let state = pw::state(&v.order, ItemRef { step, index }).unwrap_or_default();
        let installed = !matches!(state, WorkState::Open | WorkState::Partial);
        if installed && p.workflow.workflow.messages.already_installed {
            p.reset = Some(Reset { index });
            return Ok(());
        }
        self.production_switch(index)
    }

    /// Installs item `index`, or takes the installation back.
    fn production_switch(&mut self, index: usize) -> Done {
        let v = self.production.as_ref().ok_or("Open a work step")?;
        let step = v.step.ok_or("Open a work step")?;
        if step != WorkStep::Connections {
            return self.production_click(index);
        }
        match pw::state(&v.order, ItemRef { step, index }) {
            Some(WorkState::Open | WorkState::Partial) => self.production_install(index, None),
            _ => self.production_work(pw::WorkAction::Set {
                items: vec![ItemRef { step, index }],
                state: WorkState::Open,
            }),
        }
    }
}

/// A field of the edit dialog.
#[derive(Debug, Clone, PartialEq)]
pub struct EditField {
    pub property: String,
    pub value: String,
    pub editable: bool,
    pub choices: Vec<String>,
}

/// The shortcut keys (BLD-044, opt-in): I installs the item opened, F11 shows the 3D view
/// alone, D its dimensions, Esc closes the topmost dialog. None while checking (BLD-041) or
/// typing.
pub(super) fn shortcuts(state: &mut AppState, ctx: &egui::Context) -> Done {
    let (Some(p), Some(v)) = (state.production_client.as_mut(), state.production.as_ref()) else {
        return Ok(());
    };
    if !p.user.shortcuts || v.order.check_mode || ctx.egui_wants_keyboard_input() {
        return Ok(());
    }
    let pressed = |k| ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, k));
    if pressed(egui::Key::Escape) {
        if p.reset.take().is_none()
            && p.edit.take().is_none()
            && p.properties.take().is_none()
            && p.annotations.take().is_none()
        {
            p.user_open = false;
            state.production3d.full = false;
        }
        return Ok(());
    }
    if p.page != super::Page::Work {
        return Ok(());
    }
    if pressed(egui::Key::F11) {
        state.production3d.full = !state.production3d.full;
    }
    if pressed(egui::Key::D) {
        state.production3d.dimensions = !state.production3d.dimensions;
    }
    match v.selected {
        Some(k) if pressed(egui::Key::I) => state.production_toggle(k),
        _ => Ok(()),
    }
}

/// The work page: the filters, the table and the selected item's details.
pub(super) fn show(state: &mut AppState, ui: &mut egui::Ui, result: &mut Done) {
    let Some(v) = state.production.clone() else {
        return;
    };
    if state
        .production_client
        .as_ref()
        .is_some_and(|p| p.user.compact_buttons)
    {
        ui.spacing_mut().button_padding = egui::vec2(3.0, 1.0);
        ui.spacing_mut().item_spacing = egui::vec2(4.0, 3.0);
    }
    filters(state, ui, &v, result);
    ui.separator();
    if let Some(index) = v.selected
        && v.step.is_some_and(|s| s != WorkStep::Modifications)
    {
        egui::Panel::bottom("production_details")
            .resizable(true)
            .default_size(170.0)
            .min_size(120.0)
            .show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| details(state, ui, &v, index, result));
            });
    }
    egui::CentralPanel::default()
        .frame(egui::Frame::NONE)
        .show(ui, |ui| table(state, ui, &v, result));
}

/// A switch with its icon, and its text beside it when the user wants it (BLD-044).
fn switch(ui: &mut egui::Ui, text: bool, on: bool, icon: &str, label: &str) -> bool {
    let size = ui.text_style_height(&egui::TextStyle::Button).round();
    let colour = ui.visuals().strong_text_color();
    let image = crate::icons::image(ui.ctx(), icon, size, colour);
    let b = match (image, text) {
        (Some(img), true) => egui::Button::image_and_text(img, label),
        (Some(img), false) => egui::Button::image(img.alt_text(label)),
        (None, _) => egui::Button::new(label),
    };
    ui.add(b.selected(on)).on_hover_text(label).clicked()
}

/// A choice of a filter: everything, or one of `values`.
fn pick(
    ui: &mut egui::Ui,
    id: &str,
    all: &str,
    chosen: &mut Option<String>,
    values: impl IntoIterator<Item = (String, String)>,
) {
    let values: Vec<(String, String)> = values.into_iter().collect();
    let shown = chosen
        .as_ref()
        .map(|c| {
            values
                .iter()
                .find(|(v, _)| v == c)
                .map_or_else(|| c.clone(), |(_, label)| label.clone())
        })
        .unwrap_or_else(|| all.to_string());
    let r = egui::ComboBox::from_id_salt(id)
        .selected_text(shown)
        .show_ui(ui, |ui| {
            ui.selectable_value(chosen, None, all);
            for (value, label) in values {
                ui.selectable_value(chosen, Some(value), label);
            }
        })
        .response;
    crate::widgets::name_control(r, all);
}

fn own(values: Vec<String>) -> impl Iterator<Item = (String, String)> {
    values.into_iter().map(|v| (v.clone(), v))
}

/// The filters and views of the step (BLD-035 to BLD-037, BLD-046).
fn filters(state: &mut AppState, ui: &mut egui::Ui, v: &ProductionView, result: &mut Done) {
    let i = state.i18n.clone();
    let (Some(step), Some(text)) = (
        v.step,
        state.production_client.as_ref().map(|p| p.user.button_text),
    ) else {
        return;
    };
    let mut new = v.clone();
    ui.horizontal_wrapped(|ui| match step {
        WorkStep::RailsAndDucts | WorkStep::Components => {
            let enclosures = state.production_filter_choices(FilterField::Enclosure);
            let marks: Vec<(String, String)> = enclosures
                .into_iter()
                .map(|e| {
                    // BLD-032: the enclosure's own instructions show in the chooser.
                    let account = v.order.in_use_by.clone().unwrap_or_default();
                    let told = pn::instructions_at(&v.order, pn::Level::Enclosure, None, &e);
                    let mark = notes::indicator_label(pn::indicator(told, &account));
                    let label = format!("{e} {}", i.tr(mark)).trim().to_string();
                    (e, label)
                })
                .collect();
            pick(
                ui,
                "production_enclosure",
                i.tr("All enclosures"),
                &mut new.filter.enclosure,
                marks,
            );
            if step == WorkStep::Components {
                pick(
                    ui,
                    "production_site",
                    i.tr("All mounting sites"),
                    &mut new.filter.mounting_site,
                    own(state.production_filter_choices(FilterField::MountingSite)),
                );
                for (view, icon, label) in [
                    (ListView::Single, crate::icons::ui::DEVICE, "Single view"),
                    (ListView::Multi, crate::icons::ui::RAIL, "Multi view"),
                    (ListView::Strips, "data.terminal_strips", "Terminal strips"),
                ] {
                    if switch(ui, text, new.view == view, icon, i.tr(label)) {
                        new.view = view;
                    }
                }
            }
        }
        WorkStep::Connections => connection_filters(state, ui, &mut new, text),
        WorkStep::Modifications => {}
    });
    if step == WorkStep::Modifications {
        return;
    }
    ui.horizontal_wrapped(|ui| {
        if step == WorkStep::Components {
            scan(state, ui, result);
        }
        let count = new.marked.len();
        let label = if count == 0 {
            i.tr("Mark several").to_string()
        } else {
            format!("{} ({count})", i.tr("Mark several"))
        };
        ui.toggle_value(&mut new.marking, label)
            .on_hover_text(i.tr("A click marks items for a joint action"));
        if !new.marking {
            new.marked.clear();
        }
        if state.production_allows(|w| w.add_elements)
            && !new.lists_cables()
            && ui.button(i.tr("Add element")).clicked()
            && let Some(p) = state.production_client.as_mut()
        {
            p.edit = Some(EditDialog {
                step,
                items: Vec::new(),
                typed: BTreeMap::new(),
            });
        }
        schemes(state, ui, step, new.lists_cables(), result);
    });
    // Only what this row changes: the scan and the actions wrote the rest themselves.
    if let Some(v) = state.production.as_mut() {
        v.filter = new.filter;
        v.connections = new.connections;
        v.view = new.view;
        v.marking = new.marking;
        v.marked = new.marked;
    }
}

/// The schemes the user picks for the step (BLD-045), where there is a choice.
fn schemes(
    state: &mut AppState,
    ui: &mut egui::Ui,
    step: WorkStep,
    cables: bool,
    result: &mut Done,
) {
    let i = state.i18n.clone();
    let Some(p) = state.production_client.clone() else {
        return;
    };
    let (s, w) = (&p.workflow.schemes, &p.user.workflow);
    type Of = fn(&mut ps::UserWorkflow) -> &mut BTreeMap<WorkStep, String>;
    let all: [(&str, Vec<String>, Option<&str>, Of); 3] = [
        (
            "Columns",
            // BLD-037: a list of cables has fixed columns.
            if cables {
                Vec::new()
            } else {
                s.column_scheme_names(step)
            },
            ProductionClient::chosen(&w.column_scheme, step),
            |w| &mut w.column_scheme,
        ),
        (
            "Property list",
            s.property_list_names(step),
            ProductionClient::chosen(&w.property_list, step),
            |w| &mut w.property_list,
        ),
        (
            "Buttons",
            s.button_scheme_names(step),
            ProductionClient::chosen(&w.button_scheme, step),
            |w| &mut w.button_scheme,
        ),
    ];
    for (label, names, chosen, of) in all {
        if names.len() < 2 {
            continue;
        }
        let shown = |n: &str| {
            if n == DEFAULT_SCHEME {
                i.tr(DEFAULT_SCHEME).to_string()
            } else {
                n.to_string()
            }
        };
        let chosen = chosen.unwrap_or(DEFAULT_SCHEME);
        let r = egui::ComboBox::from_id_salt(("production_scheme", label))
            .selected_text(format!("{}: {}", i.tr(label), shown(chosen)))
            .show_ui(ui, |ui| {
                for name in &names {
                    if ui.selectable_label(name == chosen, shown(name)).clicked() {
                        *result = state.production_choose(name, of);
                    }
                }
            })
            .response;
        crate::widgets::name_control(r, i.tr(label));
    }
}

/// The scan field (BLD-036, BLD-043).
fn scan(state: &mut AppState, ui: &mut egui::Ui, result: &mut Done) {
    let i = state.i18n.clone();
    let l = ui.label(i.tr("Barcode or GTIN"));
    let Some(p) = state.production_client.as_mut() else {
        return;
    };
    let r = ui
        .add(egui::TextEdit::singleline(&mut p.search).desired_width(140.0))
        .labelled_by(l.id);
    if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
        // The next scan types over this one.
        let code = std::mem::take(&mut p.search);
        *result = state.production_search(&code).map(drop);
        r.request_focus();
    }
}

/// The connections step's filters (BLD-037, BLD-040).
fn connection_filters(state: &AppState, ui: &mut egui::Ui, v: &mut ProductionView, text: bool) {
    let i = state.i18n.clone();
    let choices = state.production_connection_choices();
    let f = &mut v.connections;
    // A single type leaves nothing to switch.
    if choices.kinds.len() > 1 {
        if switch(ui, text, f.kind.is_none(), "view.layers", i.tr("All types")) {
            f.kind = None;
        }
        for k in &choices.kinds {
            if switch(
                ui,
                text,
                f.kind == Some(*k),
                kind_icon(*k),
                i.tr(kind_label(*k)),
            ) {
                f.kind = Some(*k);
            }
        }
    }
    let l = ui.label(i.tr("Search"));
    ui.add(egui::TextEdit::singleline(&mut f.text).desired_width(120.0))
        .labelled_by(l.id);
    for (scope, label) in [
        (Scope::Source, "Source"),
        (Scope::Target, "Target"),
        (Scope::Both, "Both"),
    ] {
        ui.selectable_value(&mut f.scope, scope, i.tr(label));
    }
    if !choices.potentials.is_empty() || f.potential.is_some() {
        let all = i.tr("All potentials");
        pick(
            ui,
            "production_potential",
            all,
            &mut f.potential,
            own(choices.potentials),
        );
    }
    if !choices.enclosures.is_empty() || f.enclosure.is_some() {
        let all = i.tr("All enclosures");
        pick(
            ui,
            "production_place",
            all,
            &mut f.enclosure,
            own(choices.enclosures),
        );
        ui.add_enabled_ui(f.enclosure.is_some(), |ui| {
            let of = |d| match d {
                Direction::StartsHere => "Starts here",
                Direction::EndsHere => "Ends here",
                Direction::StartsOrEnds => "Starts or ends here",
                Direction::StartsAndEnds => "Starts and ends here",
            };
            let r = egui::ComboBox::from_id_salt("production_direction")
                .selected_text(i.tr(of(f.direction)))
                .show_ui(ui, |ui| {
                    for d in [
                        Direction::StartsHere,
                        Direction::EndsHere,
                        Direction::StartsOrEnds,
                        Direction::StartsAndEnds,
                    ] {
                        ui.selectable_value(&mut f.direction, d, i.tr(of(d)));
                    }
                })
                .response;
            crate::widgets::name_control(r, i.tr("Direction"));
        });
    }
    if !choices.chains.is_empty() || f.chain.is_some() {
        let mut chosen = f.chain.map(|c| c.to_string());
        let named = choices
            .chains
            .iter()
            .map(|c| (c.to_string(), format!("{} {}", i.tr("Chain"), c + 1)));
        pick(
            ui,
            "production_chain",
            i.tr("All chains"),
            &mut chosen,
            named,
        );
        f.chain = chosen.and_then(|c| c.parse().ok());
    }
}

/// The status of an item as an icon to click (BLD-035), in the user's style: discs with a
/// sign, or squares filled as far as the item is done. Its name is what a screen reader and
/// the tooltip say.
fn status_icon(ui: &mut egui::Ui, s: WorkState, squares: bool, name: &str) -> egui::Response {
    let side = ui.spacing().interact_size.y.clamp(16.0, 26.0);
    let (rect, r) = ui.allocate_exact_size(egui::Vec2::splat(side), egui::Sense::click());
    let colour = match s {
        WorkState::Open => ui.visuals().weak_text_color(),
        WorkState::Partial | WorkState::ToBeChecked => egui::Color32::from_rgb(0xd0, 0x82, 0x00),
        WorkState::Done => egui::Color32::from_rgb(0x2e, 0x8b, 0x57),
        WorkState::Checked => egui::Color32::from_rgb(0x1f, 0x77, 0xb4),
        WorkState::Faulty | WorkState::MustUninstall => egui::Color32::from_rgb(0xc6, 0x28, 0x28),
        WorkState::Removed => egui::Color32::from_rgb(0x75, 0x75, 0x75),
    };
    let p = ui.painter();
    let (c, h) = (rect.center(), side * 0.42);
    let at = |x: f32, y: f32| c + egui::vec2(x, y) * h;
    let line = egui::Stroke::new((side * 0.1).max(1.5), egui::Color32::WHITE);
    let edge = egui::Stroke::new((side * 0.08).max(1.5), colour);
    let filled = !matches!(
        s,
        WorkState::Open | WorkState::Partial | WorkState::ToBeChecked
    );
    if squares {
        let square = egui::Rect::from_center_size(c, egui::Vec2::splat(2.0 * h));
        p.rect_stroke(square, 1.0, edge, egui::StrokeKind::Inside);
        let share = match s {
            WorkState::Open => 0.0,
            WorkState::Partial | WorkState::ToBeChecked => 0.5,
            _ => 1.0,
        };
        let mut part = square;
        part.set_top(square.bottom() - 2.0 * h * share);
        p.rect_filled(part, 1.0, colour);
    } else if filled {
        p.circle_filled(c, h, colour);
    } else {
        p.circle_stroke(c, h, edge);
    }
    let sign = |points: &[(f32, f32)], stroke| {
        for w in points.windows(2) {
            p.line_segment([at(w[0].0, w[0].1), at(w[1].0, w[1].1)], stroke);
        }
    };
    match s {
        WorkState::Open => {}
        WorkState::Partial if squares => {}
        // The left half: one end is done.
        WorkState::Partial => sign(&[(-0.6, 0.0), (0.0, 0.0)], edge),
        WorkState::ToBeChecked => sign(&[(0.0, -0.55), (0.0, 0.15)], edge),
        WorkState::Done => sign(&[(-0.45, 0.05), (-0.1, 0.4), (0.5, -0.35)], line),
        WorkState::Checked => {
            sign(&[(-0.65, 0.05), (-0.35, 0.35), (0.15, -0.35)], line);
            sign(&[(-0.05, 0.35), (0.55, -0.35)], line);
        }
        WorkState::Faulty => {
            sign(&[(-0.4, -0.4), (0.4, 0.4)], line);
            sign(&[(-0.4, 0.4), (0.4, -0.4)], line);
        }
        WorkState::Removed => sign(&[(-0.5, 0.0), (0.5, 0.0)], line),
        WorkState::MustUninstall => {
            sign(&[(0.0, 0.5), (0.0, -0.45)], line);
            sign(&[(-0.35, -0.1), (0.0, -0.45), (0.35, -0.1)], line);
        }
    }
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
    r.on_hover_text(name)
}

/// A row of the table: a rail with what it carries (BLD-036, the multi view), or an item.
enum Line {
    Node(pw::RailNode),
    Item(usize, WorkRow),
}

/// What a click in the table asks for.
enum Asked {
    Toggle(usize),
    /// Everything on a rail, door or panel, the rail with it.
    Node(pw::RailNode, WorkState),
    MarkAll(Vec<usize>),
    Open(usize, egui::Modifiers),
}

/// The work list under the chosen columns.
fn table(state: &mut AppState, ui: &mut egui::Ui, v: &ProductionView, result: &mut Done) {
    let i = state.i18n.clone();
    let (Some(step), Some(p)) = (v.step, state.production_client.clone()) else {
        return;
    };
    let mut rows = state.production_work_list();
    if rows.is_empty() {
        ui.label(i.tr("Nothing is listed here."));
        return;
    }
    let order: Vec<usize> = rows.iter().map(|(k, _)| *k).collect();
    let nodes = if step == WorkStep::Components && v.view == ListView::Multi {
        pw::by_rail(&v.order)
    } else {
        Vec::new()
    };
    let mut lines: Vec<Line> = Vec::new();
    if nodes.is_empty() {
        lines.extend(rows.into_iter().map(|(k, r)| Line::Item(k, r)));
    } else {
        for node in &nodes {
            let (mine, rest): (Vec<_>, Vec<_>) = rows
                .into_iter()
                .partition(|(k, _)| node.components.contains(k));
            rows = rest;
            if !mine.is_empty() {
                lines.push(Line::Node(node.clone()));
                lines.extend(mine.into_iter().map(|(k, r)| Line::Item(k, r)));
            }
        }
    }
    let columns = if step == WorkStep::Modifications {
        vec!["Device tag".to_string(), "Modification".to_string()]
    } else {
        state.production_columns()
    };
    // BLD-040: the shared points' colours need the chain column with source or target, and
    // no other filter than the chain's own.
    let has = |c: &str| columns.iter().any(|x| x == c);
    let shared = if step == WorkStep::Connections
        && has("Chain")
        && (has("Source") || has("Target"))
        && v.connections.keeps_chain_colours()
    {
        pw::shared_points(&v.order)
    } else {
        BTreeMap::new()
    };
    let resizing = p.workflow.workflow.column_resizing;
    let key = |c: &str| format!("{}:{c}", step.key());
    let height = p.user.row_height.points();
    ui.spacing_mut().interact_size.y = height.min(26.0);
    let mut table = TableBuilder::new(ui)
        .id_salt(("production_table", step.key(), &columns, resizing))
        .striped(true)
        .sense(egui::Sense::click())
        .auto_shrink([false, false])
        .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
        .column(Column::exact(30.0))
        .column(Column::exact(64.0));
    for c in &columns {
        let kept = p.user.column_widths.get(&key(c)).filter(|_| resizing);
        table = table.column(
            kept.map_or_else(Column::auto, |w| Column::initial(*w))
                .at_least(40.0)
                .resizable(resizing)
                .clip(resizing),
        );
    }
    let mut asked = None;
    let mut widths: Vec<f32> = Vec::new();
    table
        .header(22.0, |mut h| {
            h.col(|_| {});
            h.col(|_| {});
            for c in &columns {
                h.col(|ui| {
                    ui.strong(i.tr(c));
                });
            }
        })
        .body(|body| {
            widths = body.widths().to_vec();
            body.rows(height, lines.len(), |mut row| {
                let line = &lines[row.index()];
                match line {
                    Line::Node(n) => node_row(&mut row, &i, v, n, &p, &mut asked),
                    Line::Item(k, r) => {
                        row.set_selected(v.selected == Some(*k) || v.marked.contains(k));
                        item_row(
                            &mut row, &i, v, step, *k, r, &columns, &shared, &p, &mut asked,
                        );
                    }
                }
            });
        });
    if resizing && ui.input(|i| i.pointer.any_released()) {
        keep_widths(
            state,
            &columns,
            key,
            widths.get(2..).unwrap_or_default(),
            result,
        );
    }
    match asked {
        None => {}
        Some(Asked::Toggle(k)) => *result = state.production_toggle(k),
        Some(Asked::Node(n, to)) => {
            *result = match n.rail {
                Some(k) => state.production_rail_node(k, to),
                None => state.production_set_all(&n.components, to),
            };
        }
        Some(Asked::MarkAll(all)) => {
            if let Some(v) = state.production.as_mut() {
                v.marking = true;
                v.marked = all.into_iter().collect();
            }
        }
        Some(Asked::Open(k, with)) => {
            if let Some(v) = state.production.as_mut() {
                select(v, &order, k, with);
            }
        }
    }
}

/// Opens item `k` of the listed `order`; with Ctrl or while marking it is marked or unmarked,
/// with Shift everything from the item opened before to it is marked.
fn select(v: &mut ProductionView, order: &[usize], k: usize, with: egui::Modifiers) {
    let place = |x: usize| order.iter().position(|y| *y == x);
    if with.shift
        && let (Some(a), Some(b)) = (v.selected.and_then(place), place(k))
    {
        v.marking = true;
        v.marked.extend(&order[a.min(b)..=a.max(b)]);
    } else if with.command || v.marking {
        v.marking = true;
        if !v.marked.remove(&k) {
            v.marked.insert(k);
        }
    }
    v.selected = Some(k);
}

/// Keeps the columns' widths in the user's settings once the mouse is let go (BLD-046).
fn keep_widths(
    state: &mut AppState,
    columns: &[String],
    key: impl Fn(&str) -> String,
    widths: &[f32],
    result: &mut Done,
) {
    let Some(p) = state.production_client.as_mut() else {
        return;
    };
    let mut changed = false;
    for (c, w) in columns.iter().zip(widths) {
        let old = p.user.column_widths.get(&key(c)).copied();
        if old.is_none_or(|o| (o - w).abs() > 0.5) {
            p.user.column_widths.insert(key(c), w.round());
            changed = true;
        }
    }
    if changed {
        *result = state.production_save_user();
    }
}

/// A node of the multi view: its state sets everything on it, its name marks it all.
fn node_row(
    row: &mut egui_extras::TableRow<'_, '_>,
    i: &I18n,
    v: &ProductionView,
    node: &pw::RailNode,
    p: &ProductionClient,
    asked: &mut Option<Asked>,
) {
    let all = &node.components;
    let done = |k: &usize| v.order.data.components[*k].state != WorkState::Open;
    let count = all.iter().filter(|k| done(k)).count();
    row.col(|ui| {
        // What is mounted on nothing known is not one piece of work.
        if node.on.is_empty() {
            return;
        }
        let (state, to, label) = if count == all.len() {
            (
                WorkState::Done,
                WorkState::Open,
                "Take everything on it off",
            )
        } else if count == 0 {
            (WorkState::Open, WorkState::Done, "Install all")
        } else {
            (WorkState::Partial, WorkState::Done, "Install all")
        };
        if status_icon(ui, state, p.user.alternative_icons, i.tr(label)).clicked() {
            *asked = Some(Asked::Node(node.clone(), to));
        }
    });
    row.col(|ui| {
        ui.label(format!("{count}/{}", all.len()));
    });
    row.col(|ui| {
        let title = if node.on.is_empty() {
            i.tr("On no rail")
        } else {
            &node.on
        };
        if ui
            .add(egui::Button::new(egui::RichText::new(title).strong()).frame(false))
            .on_hover_text(i.tr("Mark everything on it"))
            .clicked()
        {
            *asked = Some(Asked::MarkAll(all.clone()));
        }
    });
}

#[allow(clippy::too_many_arguments)]
fn item_row(
    row: &mut egui_extras::TableRow<'_, '_>,
    i: &I18n,
    v: &ProductionView,
    step: WorkStep,
    k: usize,
    r: &WorkRow,
    columns: &[String],
    shared: &BTreeMap<&str, usize>,
    p: &ProductionClient,
    asked: &mut Option<Asked>,
) {
    let item = ItemRef { step, index: k };
    row.col(|ui| {
        let name = format!("{} {}", i.tr(ps::state_name(r.state)), r.item);
        if status_icon(ui, r.state, p.user.alternative_icons, &name).clicked() {
            *asked = Some(Asked::Toggle(k));
        }
    });
    row.col(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        if step != WorkStep::Modifications {
            marks(ui, i, v, item, p);
        }
    });
    let wire = v
        .order
        .data
        .connections
        .get(k)
        .filter(|_| step == WorkStep::Connections);
    for (c, cell) in columns.iter().zip(&r.cells) {
        row.col(|ui| {
            let point = match (wire, c.as_str()) {
                (Some(w), "Source") => Some(&w.from),
                (Some(w), "Target") => Some(&w.to),
                _ => None,
            };
            if let Some(n) = point.and_then(|x| shared.get(x.as_str())) {
                swatch(ui, chain_colour(*n));
            }
            if c == "Colour"
                && p.user.workflow.colour_field
                && let Some(c) = wire.and_then(|w| seized_core::connection_data::rgba(&w.color))
            {
                swatch(
                    ui,
                    egui::Rgba::from_rgba_unmultiplied(c[0], c[1], c[2], c[3]).into(),
                );
            }
            let label = egui::Label::new(cell).selectable(false);
            // Without columns to widen, a column grows with a status that gets longer.
            ui.add(if p.workflow.workflow.column_resizing {
                label.truncate()
            } else {
                label.extend()
            });
        });
    }
    let r = row.response();
    if r.clicked() && asked.is_none() {
        *asked = Some(Asked::Open(k, r.ctx.input(|i| i.modifiers)));
    }
}

/// A small field of `colour`, edged so that white and black show on any ground.
fn swatch(ui: &mut egui::Ui, colour: egui::Color32) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(14.0, 12.0), egui::Sense::hover());
    let edge = ui.visuals().widgets.noninteractive.fg_stroke;
    ui.painter()
        .rect(rect, 2.0, colour, edge, egui::StrokeKind::Inside);
}

/// What is known of an item beside its state: locked, edited, commented on, instructions,
/// tags.
fn marks(ui: &mut egui::Ui, i: &I18n, v: &ProductionView, r: ItemRef, p: &ProductionClient) {
    use crate::icons::{badge, marker, ui as icons};
    let o = &v.order;
    if let Some(who) = o.locks.get(&r.key()) {
        let name = o.people.get(who).unwrap_or(who);
        badge(
            ui,
            icons::CHANGE_PROTECTION,
            &format!("{} {name}", i.tr("Locked by")),
        );
    }
    if o.groups.contains_key(&r.key()) {
        badge(
            ui,
            icons::SEGMENT_LINK,
            i.tr("Grouped: worked together with its neighbours"),
        );
    }
    if pw::edited(o, r) {
        badge(ui, icons::DIRECT_EDITING, i.tr("Edited"));
    }
    if o.comments.iter().any(|c| c.target == Some(r)) {
        badge(ui, icons::FILE_TEXT, i.tr("Has comments"));
    }
    let account = o.in_use_by.clone().unwrap_or_default();
    let told = pn::instructions_at(o, pn::Level::Item, Some(r.step), &pn::item_label(o, r));
    notes::mark(ui, i, pn::indicator(told, &account));
    for t in pn::tags_of(o, r) {
        let graphic = p
            .workflow
            .tags
            .iter()
            .find(|x| x.name == t)
            .map(|x| x.graphic.as_str())
            .filter(|g| !g.is_empty())
            .unwrap_or("bookmark");
        let colour = ui.visuals().hyperlink_color;
        if crate::icons::image(ui.ctx(), graphic, 12.0, colour).is_some() {
            marker(ui, graphic, &t, colour);
        } else {
            ui.small(&t);
        }
    }
}

/// The selected item's properties and actions (BLD-035, BLD-037, BLD-045, BLD-047).
fn details(
    state: &mut AppState,
    ui: &mut egui::Ui,
    v: &ProductionView,
    index: usize,
    result: &mut Done,
) {
    let i = state.i18n.clone();
    let Some(step) = v.step else { return };
    let r = ItemRef { step, index };
    let several = v.marked.contains(&index) && v.marked.len() > 1;
    ui.horizontal(|ui| {
        ui.strong(pn::item_label(&v.order, r));
        if several {
            ui.label(format!(
                "{} {} {}",
                i.tr("The actions are for"),
                v.marked.len(),
                i.tr("marked items")
            ));
        }
    });
    if step == WorkStep::Connections
        && !v.order.check_mode
        && let Some(w) = v.order.data.connections.get(index)
    {
        // BLD-037: an end at a time, or the whole at once.
        ui.horizontal_wrapped(|ui| {
            for (end, done, label) in [
                (Some(End::Source), w.source_done, "Source"),
                (Some(End::Target), w.target_done, "Target"),
                (None, w.source_done && w.target_done, "Whole"),
            ] {
                let mark = if done { i.tr("installed") } else { "" };
                let text = format!("{} {mark}", i.tr(label));
                if ui
                    .add_enabled(!done, egui::Button::new(text.trim()))
                    .clicked()
                {
                    *result = state.production_install(index, end);
                }
            }
        });
    }
    if step == WorkStep::Connections && state.production3d_shown() {
        // Where it is in the 3D view beside the list.
        ui.horizontal_wrapped(|ui| {
            use crate::prod_scene::Side;
            for (side, label) in [
                (Side::Source, "Go to source"),
                (Side::Target, "Go to target"),
            ] {
                if ui.button(i.tr(label)).clicked() {
                    *result = state.production_zoom_end(side);
                }
            }
            let mut on = state.production3d.animated.is_some();
            if ui.toggle_value(&mut on, i.tr("Animation")).clicked() {
                state.production3d.animated = on.then(|| ui.input(|i| i.time));
            }
        });
    }
    ui.horizontal_wrapped(|ui| {
        let (shown, more) = state.production_buttons();
        for b in shown {
            action(state, ui, v, r, b, result);
        }
        if !more.is_empty() {
            ui.menu_button(i.tr("More actions"), |ui| {
                for b in more {
                    action(state, ui, v, r, b, result);
                }
            });
        }
        if several {
            bulk_state(state, ui, index, result);
        }
        if v.view == ListView::Strips && step == WorkStep::Components {
            let grouped = v.order.groups.contains_key(&r.key());
            let label = if grouped { "Ungroup" } else { "Group" };
            if ui
                .add_enabled(grouped || several, egui::Button::new(i.tr(label)))
                .on_disabled_hover_text(i.tr("Mark terminals side by side with the same part"))
                .clicked()
            {
                *result = state.production_group(index, !grouped);
            }
        }
    });
    let shown = state.production_details();
    egui::Grid::new("production_properties")
        .num_columns(4)
        .show(ui, |ui| {
            for pair in shown.chunks(2) {
                for (k, x) in pair {
                    ui.weak(i.tr(k));
                    ui.label(if x.is_empty() { "–" } else { x });
                }
                ui.end_row();
            }
        });
}

/// The states an administrator's workshop sets on several items at once (BLD-035).
fn bulk_state(state: &mut AppState, ui: &mut egui::Ui, index: usize, result: &mut Done) {
    let i = state.i18n.clone();
    ui.menu_button(i.tr("Set status"), |ui| {
        for s in [
            WorkState::Open,
            WorkState::Done,
            WorkState::ToBeChecked,
            WorkState::Removed,
            WorkState::MustUninstall,
        ] {
            if ui.button(i.tr(ps::state_name(s))).clicked() {
                *result = state.production_set(index, s);
            }
        }
    });
}

/// Button `b` of a scheme for item `r` (BLD-047).
fn action(
    state: &mut AppState,
    ui: &mut egui::Ui,
    v: &ProductionView,
    r: ItemRef,
    b: Button,
    result: &mut Done,
) {
    let i = state.i18n.clone();
    let locked = v.order.locks.contains_key(&r.key());
    let several = v.marked.contains(&r.index) && v.marked.len() > 1;
    if b == Button::Tags {
        // Nothing to put on while the administrator has the tags switched off.
        let tags = state
            .production_client
            .as_ref()
            .map(|p| p.workflow.tags.clone())
            .unwrap_or_default();
        if !tags.is_empty() {
            ui.menu_button(i.tr(button_label(b)), |ui| {
                let have = pn::tags_of(&v.order, r);
                for t in &tags {
                    let mut on = have.contains(&t.name);
                    if ui.checkbox(&mut on, &t.name).changed() {
                        *result = state
                            .production_targets(r.index)
                            .and_then(|items| state.production_tag(items, &t.name, on));
                    }
                }
            });
        }
        return;
    }
    if b == Button::SendToMachine {
        super::devices::machine_menu(state, ui, i.tr(button_label(b)), r.index, result);
        return;
    }
    if b == Button::PartsPortal {
        // Nothing to open without a portal or a part.
        if let Some(url) = state.production_part_page(r.index)
            && ui.button(i.tr(button_label(b))).clicked()
        {
            ui.ctx().open_url(egui::OpenUrl::new_tab(url));
        }
        return;
    }
    if b == Button::ShowPage {
        // An item nobody drew, or a page without a picture, offers nothing.
        if state.production_schematic(r).is_some() && ui.button(i.tr(button_label(b))).clicked() {
            *result = state.production_show_schematic(r);
        }
        return;
    }
    let installed = pw::state(&v.order, r).is_some_and(|s| s != WorkState::Open);
    let label = match b {
        Button::Install if v.order.check_mode => "Check",
        Button::Install if installed => "Take off",
        Button::Lock if locked => "Unlock",
        b => button_label(b),
    };
    let enabled = match b {
        Button::Edit => state.production_allows(|w| w.edit_properties),
        // A locked item stays as it is (BLD-037).
        Button::Install => !locked,
        _ => true,
    };
    if !ui
        .add_enabled(enabled, egui::Button::new(i.tr(label)))
        .clicked()
    {
        return;
    }
    match b {
        Button::Install if several => {
            let to = if installed {
                WorkState::Open
            } else {
                WorkState::Done
            };
            *result = state.production_set(r.index, to);
        }
        Button::Install => *result = state.production_toggle(r.index),
        Button::Lock => *result = state.production_lock(r.index, !locked),
        Button::PrintLabels => match state
            .production_targets(r.index)
            .map(|items| items.iter().map(|r| r.index).collect::<Vec<_>>())
        {
            Ok(k) => {
                let dialog = state.production_print_dialog(k);
                if let Some(p) = state.production_client.as_mut() {
                    p.print = Some(dialog);
                }
            }
            Err(e) => *result = Err(e),
        },
        Button::SendToMachine | Button::PartsPortal | Button::ShowPage => {}
        Button::Annotations | Button::Properties | Button::Edit | Button::Tags => {
            let items = state.production_targets(r.index);
            if let Some(p) = state.production_client.as_mut() {
                match (b, items) {
                    (Button::Annotations, _) => p.annotations = Some(Some(r)),
                    (Button::Properties, _) => p.properties = Some(r),
                    (Button::Edit, Ok(items)) => {
                        p.edit = Some(EditDialog {
                            step: r.step,
                            items,
                            typed: BTreeMap::new(),
                        });
                    }
                    (_, Err(e)) => *result = Err(e),
                    _ => {}
                }
            }
        }
    }
}

pub(super) fn say(state: &mut AppState, message: &str) {
    let text = state.i18n.tr(message).to_string();
    if let Some(p) = state.production_client.as_mut() {
        p.message = Some(text);
    }
}

/// Reads the holders the wire-fabrication machine gave the wires (BLD-048) from its file.
pub(super) fn read_holders(state: &mut AppState) -> Done {
    let Some(path) = state
        .picker
        .open_file(&state.projects_dir, crate::picker::FileKind::Csv)
    else {
        return Ok(());
    };
    let r = state.production_machine_file(&path)?;
    let i = state.i18n.clone();
    if let Some(p) = state.production_client.as_mut() {
        p.message = Some(format!(
            "{} {}, {} {}",
            r.assigned,
            i.tr("holders assigned"),
            r.unknown.len(),
            i.tr("wires unknown")
        ));
    }
    Ok(())
}

/// The dialogs of the work page.
pub(super) fn dialogs(state: &mut AppState, ctx: &egui::Context, result: &mut Done) {
    reset_dialog(state, ctx, result);
    edit_dialog(state, ctx, result);
    super::devices::print_dialog(state, ctx);
    super::schematic::window(state, ctx);
    properties_dialog(state, ctx);
}

/// "Already installed" (BLD-046).
fn reset_dialog(state: &mut AppState, ctx: &egui::Context, result: &mut Done) {
    let i = state.i18n.clone();
    let (Some(Reset { index }), Some(v)) = (
        state.production_client.as_ref().and_then(|p| p.reset),
        state.production.as_ref(),
    ) else {
        return;
    };
    let label = v
        .step
        .map(|step| pn::item_label(&v.order, ItemRef { step, index }))
        .unwrap_or_default();
    let mut answer = None;
    egui::Window::new(i.tr("Already installed"))
        .id(egui::Id::unique("production_reset"))
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .show(ctx, |ui| {
            ui.label(format!(
                "{label}: {}",
                i.tr("this is installed already. Set it back to open?")
            ));
            answer = crate::app::ok_cancel(ui, &i, i.tr("Set back"));
        });
    let Some(yes) = answer else { return };
    if let Some(p) = state.production_client.as_mut() {
        p.reset = None;
    }
    if yes {
        *result = state.production_switch(index);
    }
}

/// The edit and add dialog (BLD-038, BLD-046): a field per property, a locked one greyed
/// out, one with a value range offering its values.
fn edit_dialog(state: &mut AppState, ctx: &egui::Context, result: &mut Done) {
    let i = state.i18n.clone();
    let Some(mut d) = state
        .production_client
        .as_ref()
        .and_then(|p| p.edit.clone())
    else {
        return;
    };
    let fields = state.production_edit_fields(&d);
    let title = if d.items.is_empty() {
        "Add element"
    } else {
        "Edit properties"
    };
    let mut answer = None;
    egui::Window::new(i.tr(title))
        .id(egui::Id::unique("production_edit_window"))
        .pivot(egui::Align2::CENTER_CENTER)
        .default_pos(ctx.content_rect().center())
        .collapsible(false)
        .show(ctx, |ui| {
            ui.label(match d.items.as_slice() {
                [] => i.tr(step_label(d.step)).to_string(),
                [r] => state
                    .production
                    .as_ref()
                    .map(|v| pn::item_label(&v.order, *r))
                    .unwrap_or_default(),
                many => format!("{} {}", many.len(), i.tr("items")),
            });
            egui::ScrollArea::vertical()
                .max_height(420.0)
                .show(ui, |ui| {
                    egui::Grid::new("production_edit")
                        .num_columns(2)
                        .show(ui, |ui| {
                            for f in &fields {
                                let l = ui.label(i.tr(&f.property));
                                let mut text = d
                                    .typed
                                    .get(&f.property)
                                    .cloned()
                                    .unwrap_or_else(|| f.value.clone());
                                let before = text.clone();
                                ui.add_enabled_ui(f.editable, |ui| {
                                    if f.choices.is_empty() {
                                        ui.text_edit_singleline(&mut text).labelled_by(l.id);
                                    } else {
                                        egui::ComboBox::from_id_salt((
                                            "production_value",
                                            &f.property,
                                        ))
                                        .selected_text(&text)
                                        .show_ui(ui, |ui| {
                                            for c in &f.choices {
                                                ui.selectable_value(&mut text, c.clone(), c);
                                            }
                                        })
                                        .response
                                        .labelled_by(l.id);
                                    }
                                });
                                if text != before {
                                    d.typed.insert(f.property.clone(), text);
                                }
                                ui.end_row();
                            }
                        });
                });
            answer = crate::app::ok_cancel(ui, &i, i.tr("Apply"));
        });
    let keep = match answer {
        Some(true) => {
            *result = state.production_apply_edit(&d);
            result.is_err()
        }
        Some(false) => false,
        None => true,
    };
    if let Some(p) = state.production_client.as_mut() {
        p.edit = keep.then_some(d);
    }
}

/// Every property of an item and what was changed on it (BLD-035, BLD-038).
fn properties_dialog(state: &mut AppState, ctx: &egui::Context) {
    let i = state.i18n.clone();
    let (Some(r), Some(v)) = (
        state.production_client.as_ref().and_then(|p| p.properties),
        state.production.as_ref(),
    ) else {
        return;
    };
    let o = &v.order;
    let mut open = true;
    egui::Window::new(i.tr("Properties"))
        .id(egui::Id::unique("production_properties_window"))
        .pivot(egui::Align2::CENTER_CENTER)
        .default_pos(ctx.content_rect().center())
        .open(&mut open)
        .default_height(420.0)
        .vscroll(true)
        .show(ctx, |ui| {
            ui.strong(pn::item_label(o, r));
            egui::Grid::new("production_all_properties")
                .striped(true)
                .show(ui, |ui| {
                    let own: BTreeSet<&str> = ps::properties(r.step).iter().copied().collect();
                    let more = o.data.columns.iter().map(String::as_str);
                    for k in ps::properties(r.step)
                        .iter()
                        .copied()
                        .chain(more.filter(|c| !own.contains(c)))
                    {
                        let x = ps::value(o, r.step, r.index, k);
                        if !x.is_empty() {
                            ui.label(i.tr(k));
                            ui.label(x);
                            ui.end_row();
                        }
                    }
                });
            let changes: Vec<_> = o.history.iter().filter(|c| c.item == r).collect();
            if changes.is_empty() {
                return;
            }
            ui.separator();
            ui.strong(i.tr("Changes"));
            let time = state.display_format().date_time;
            egui::Grid::new("production_changes")
                .striped(true)
                .show(ui, |ui| {
                    for h in ["Property", "Before", "After", "Changed by", "Changed on"] {
                        ui.weak(i.tr(h));
                    }
                    ui.end_row();
                    for c in changes {
                        ui.label(i.tr(&c.property));
                        ui.label(&c.old);
                        ui.label(&c.new);
                        ui.label(o.people.get(&c.account).unwrap_or(&c.account));
                        ui.label(time.date_time(c.at));
                        ui.end_row();
                    }
                });
        });
    if !open && let Some(p) = state.production_client.as_mut() {
        p.properties = None;
    }
}
