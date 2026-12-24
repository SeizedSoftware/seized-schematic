//! The function definitions of a harness part's pins (spec HPRT-009, HLIB-029): the
//! definitions with their pins on the left, the unassigned pins on the right, pins dragged
//! between them, and the actions on both.

use eframe::egui;
use seized_core::function_definitions as fd;
use seized_core::function_template as ft;
use seized_core::harness_functions::{Move, Sheet, unassigned};
use seized_core::harness_pins as pn;
use seized_core::object::ObjectId;

use crate::function_definitions_ui::{Answer, DefinitionsDialog, Offer, dialog_ui};
use crate::harness_library_ui::{Ask, LibraryWindow};
use crate::i18n::I18n;
use crate::state::AppState;

/// What the chosen function definition is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Purpose {
    Add,
    Edit,
    AssignNew,
}

/// The tab's selection and its open function definition chooser.
#[derive(Debug, Default)]
pub struct Tab {
    pub definitions: Vec<ObjectId>,
    pub pins: Vec<ObjectId>,
    choosing: Option<(Purpose, DefinitionsDialog)>,
    /// The pin the pin settings scroll to (Edit pin).
    pub edit_pin: Option<ObjectId>,
}

/// The pins being dragged.
#[derive(Debug, Clone)]
struct Dragged(Vec<ObjectId>);

impl AppState {
    /// Runs `f` on part `part`'s function definitions, as one step.
    pub fn edit_harness_functions(
        &mut self,
        part: ObjectId,
        f: impl FnOnce(&mut Sheet) -> Result<(), String>,
    ) -> Result<(), String> {
        let doc = self.library_doc()?;
        let mut sheet = Sheet::of(doc, part)?;
        f(&mut sheet)?;
        let changes = sheet.changes(doc);
        self.library_commit("Function definitions", changes)
    }
}

type Edit = Box<dyn FnOnce(&mut Sheet) -> Result<(), String>>;

/// The two panes with their commands.
pub fn section(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    w: &mut LibraryWindow,
    part: ObjectId,
    ask: &mut Option<Ask>,
) {
    let Ok(sheet) = state.library_doc().and_then(|d| Sheet::of(d, part)) else {
        return;
    };
    let t = &mut w.functions;
    t.definitions
        .retain(|id| sheet.templates.iter().any(|x| x.id == *id));
    t.pins.retain(|id| sheet.pins.iter().any(|x| x.id == *id));
    let mut edit: Option<Edit> = None;
    ui.columns(2, |cols| {
        definitions(&mut cols[0], i, t, &sheet, &mut edit);
        unassigned_pins(&mut cols[1], i, t, &sheet, &mut edit);
    });
    chooser(state, ui.ctx(), i, t, &mut edit);
    if let Some(f) = edit {
        *ask = Some(Box::new(move |s: &mut AppState| {
            s.edit_harness_functions(part, f)
        }));
    }
}

fn definitions(ui: &mut egui::Ui, i: &I18n, t: &mut Tab, sheet: &Sheet, edit: &mut Option<Edit>) {
    ui.strong(i.tr("Function definitions"));
    ui.horizontal_wrapped(|ui| {
        for (to, sign, tip) in [
            (Move::Top, "⏫", "Move to top"),
            (Move::Up, "⏶", "Move up"),
            (Move::Down, "⏷", "Move down"),
            (Move::Bottom, "⏬", "Move to bottom"),
        ] {
            let one = match (t.definitions.as_slice(), t.pins.as_slice()) {
                ([d], []) => Some((*d, true)),
                ([], [p]) => Some((*p, false)),
                _ => None,
            };
            if ui
                .add_enabled(one.is_some(), egui::Button::new(sign))
                .on_hover_text(i.tr(tip))
                .clicked()
                && let Some((id, definition)) = one
            {
                *edit = Some(Box::new(move |s| {
                    if definition {
                        s.move_definition(id, to)
                    } else {
                        s.move_pin(id, to)
                    }
                }));
            }
        }
        if crate::widgets::add_button(ui, i.tr("Add…"), true) {
            t.choosing = Some((Purpose::Add, choose()));
        }
        if ui
            .add_enabled(
                !t.definitions.is_empty(),
                egui::Button::new(i.tr("Edit function definition…")),
            )
            .clicked()
        {
            t.choosing = Some((Purpose::Edit, choose()));
        }
        if ui
            .add_enabled(
                !(t.definitions.is_empty() && t.pins.is_empty()),
                egui::Button::new(i.tr("Remove")),
            )
            .on_hover_text(i.tr("Removes function definitions, takes pins out of theirs"))
            .clicked()
        {
            let (d, p) = (t.definitions.clone(), t.pins.clone());
            *edit = Some(Box::new(move |s| {
                s.unassign(&p);
                s.remove(&d);
                Ok(())
            }));
        }
    });
    for d in &sheet.templates {
        let name = fd::library()
            .get(d.text(ft::DEFINITION_KEY))
            .map_or(d.text(ft::DEFINITION_KEY), fd::Definition::name);
        let zone = ui.dnd_drop_zone::<Dragged, _>(egui::Frame::group(ui.style()), |ui| {
            let on = t.definitions.contains(&d.id);
            let r = ui.selectable_label(on, i.tr(name));
            if r.clicked() {
                select(ui, &mut t.definitions, d.id);
                t.pins.clear();
            }
            r.context_menu(|ui| {
                if ui.button(i.tr("Unassign pins")).clicked() {
                    let pins: Vec<ObjectId> = sheet.slots(d).iter().filter_map(|s| s.pin).collect();
                    *edit = Some(Box::new(move |s| {
                        s.unassign(&pins);
                        Ok(())
                    }));
                    ui.close();
                }
            });
            for s in sheet.slots(d) {
                ui.horizontal(|ui| {
                    ui.add_space(16.0);
                    match s.pin.and_then(|id| sheet.pins.iter().find(|p| p.id == id)) {
                        Some(p) => pin(ui, i, t, sheet, p, s.surplus),
                        None if s.designation.is_empty() => {
                            ui.weak(i.tr("(empty)"));
                        }
                        None => {
                            ui.weak(format!("{} {}", s.designation, i.tr("(empty)")));
                        }
                    }
                });
            }
        });
        if let (_, Some(dropped)) = zone {
            let (id, pins) = (d.id, dropped.0.clone());
            *edit = Some(Box::new(move |s| s.assign(id, &pins)));
        }
    }
    if sheet.templates.is_empty() {
        ui.weak(i.tr("The part has no function definitions."));
    }
}

fn unassigned_pins(
    ui: &mut egui::Ui,
    i: &I18n,
    t: &mut Tab,
    sheet: &Sheet,
    edit: &mut Option<Edit>,
) {
    ui.strong(i.tr("Unassigned pins"));
    let free = sheet.unassigned();
    ui.horizontal_wrapped(|ui| {
        if ui
            .add_enabled(
                sheet.has_empty_slot(),
                egui::Button::new(i.tr("Generate pins based on function definition")),
            )
            .clicked()
        {
            *edit = Some(Box::new(|s| {
                s.generate();
                Ok(())
            }));
        }
        if ui
            .add_enabled(
                !t.pins.is_empty(),
                egui::Button::new(i.tr("Assign to new function definition…")),
            )
            .clicked()
        {
            t.choosing = Some((Purpose::AssignNew, choose()));
        }
        if ui
            .add_enabled(
                !sheet.pins.is_empty(),
                egui::Button::new(i.tr("Assign default function definitions")),
            )
            .on_hover_text(i.tr("Replaces all function definitions of the part"))
            .clicked()
        {
            *edit = Some(Box::new(Sheet::assign_defaults));
        }
    });
    let zone = ui.dnd_drop_zone::<Dragged, _>(egui::Frame::group(ui.style()), |ui| {
        ui.set_min_size(egui::vec2(ui.available_width(), 60.0));
        for p in &free {
            pin(ui, i, t, sheet, p, false);
        }
        if free.is_empty() {
            ui.weak(i.tr("Every pin is assigned."));
        }
    });
    if let (_, Some(dropped)) = zone {
        let pins = dropped.0.clone();
        *edit = Some(Box::new(move |s| {
            s.unassign(&pins);
            Ok(())
        }));
    }
}

/// A pin to select and to drag, red when its definition has no place for it.
fn pin(
    ui: &mut egui::Ui,
    i: &I18n,
    t: &mut Tab,
    sheet: &Sheet,
    p: &seized_core::object::Object,
    surplus: bool,
) {
    let name = match pn::full_name(sheet.item(), p) {
        n if n.is_empty() => p.text(pn::DESIGNATION_KEY).to_string(),
        n => n,
    };
    let mut text = egui::RichText::new(name);
    if surplus {
        text = text.color(ui.visuals().error_fg_color);
    }
    let on = t.pins.contains(&p.id);
    let r = ui
        .selectable_label(on, text)
        .interact(egui::Sense::click_and_drag());
    if r.drag_started() {
        // The whole selection goes along when one of its pins is dragged.
        let pins = if on { t.pins.clone() } else { vec![p.id] };
        r.dnd_set_drag_payload(Dragged(pins));
    }
    if r.clicked() {
        select(ui, &mut t.pins, p.id);
        t.definitions.clear();
    }
    r.context_menu(|ui| {
        if ui.button(i.tr("Edit pin")).clicked() {
            t.edit_pin = Some(p.id);
            ui.close();
        }
    });
}

/// A click selects one, with Ctrl it adds or removes.
fn select(ui: &egui::Ui, selected: &mut Vec<ObjectId>, id: ObjectId) {
    if !ui.input(|k| k.modifiers.command) {
        *selected = vec![id];
    } else if selected.contains(&id) {
        selected.retain(|x| *x != id);
    } else {
        selected.push(id);
    }
}

fn choose() -> DefinitionsDialog {
    DefinitionsDialog {
        choosing: true,
        offer: Offer {
            exact_only: true,
            ..Offer::default()
        },
        ..DefinitionsDialog::default()
    }
}

fn chooser(
    state: &mut AppState,
    ctx: &egui::Context,
    i: &I18n,
    t: &mut Tab,
    edit: &mut Option<Edit>,
) {
    let Some((purpose, d)) = &mut t.choosing else {
        return;
    };
    let purpose = *purpose;
    let mut answer = Answer::Open;
    let mut open = true;
    egui::Window::new(i.tr("Function definitions"))
        .id(egui::Id::unique("harness_function_chooser"))
        .open(&mut open)
        .resizable(false)
        .show(ctx, |ui| answer = dialog_ui(state, ui, i, d));
    match answer {
        Answer::Open if open => return,
        Answer::Open | Answer::Closed => {}
        Answer::Chosen(key) => {
            let (ids, pins) = (t.definitions.clone(), t.pins.clone());
            *edit = Some(match purpose {
                Purpose::Add => Box::new(move |s| s.add(&key).map(drop)),
                Purpose::Edit => Box::new(move |s| s.replace(&ids, &key)),
                Purpose::AssignNew => Box::new(move |s| s.assign_new(&key, &pins)),
            });
        }
    }
    t.choosing = None;
}

/// How many pins of part `part` still need a function definition, for the tab's label.
pub fn open_pins(state: &AppState, part: ObjectId) -> usize {
    state
        .library_doc()
        .map_or(0, |doc| unassigned(doc, part).len())
}
