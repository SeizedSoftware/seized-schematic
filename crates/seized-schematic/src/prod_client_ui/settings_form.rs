//! The administrator's settings of production guidance (BLD-046 to BLD-048, BLD-050).

use std::collections::BTreeMap;

use eframe::egui;
use seized_core::prod_admin::SettingsChange;
use seized_core::prod_devices::{Device, Interface, Workplace, Workplaces};
use seized_core::prod_notes::{MAX_TAGS, Tag};
use seized_core::prod_order::WorkStep;
use seized_core::prod_schemes::{
    self as ps, Button, ButtonScheme, ColumnScheme, DEFAULT_SCHEME, PropertyList, Schemes,
    Workflow, buttons, properties,
};

use super::step_label;
use super::work::button_label;
use crate::i18n::I18n;
use crate::picker::FileKind;
use crate::state::AppState;

const STEPS: [WorkStep; 3] = [
    WorkStep::RailsAndDucts,
    WorkStep::Components,
    WorkStep::Connections,
];

/// The graphics a tag can have (BLD-034): the collection is the program's own icons.
const GRAPHICS: [(&str, &str); 8] = [
    (crate::icons::ui::FAVORITE, "Star"),
    (crate::icons::ui::WARNING, "Warning"),
    (crate::icons::ui::ERROR, "Error"),
    (crate::icons::ui::FAULT, "Fault"),
    (crate::icons::ui::SAFETY, "Safety"),
    (crate::icons::ui::REVISION, "Revision"),
    (crate::icons::ui::DEVICE, "Device"),
    (crate::icons::ui::FILE_TEXT, "Text"),
];

fn field(ui: &mut egui::Ui, i: &I18n, label: &str, text: &mut String) {
    ui.horizontal(|ui| {
        let l = ui.label(i.tr(label));
        ui.text_edit_singleline(text).labelled_by(l.id);
    });
}

fn secret(ui: &mut egui::Ui, i: &I18n, label: &str, text: &mut String) {
    let l = ui.label(i.tr(label));
    ui.add(
        egui::TextEdit::singleline(text)
            .password(true)
            .desired_width(120.0),
    )
    .labelled_by(l.id);
}

/// A limit that can be switched off.
fn limit(
    ui: &mut egui::Ui,
    i: &I18n,
    label: &str,
    v: &mut Option<u32>,
    start: u32,
    range: std::ops::RangeInclusive<u32>,
) {
    ui.horizontal(|ui| {
        let mut on = v.is_some();
        if ui.checkbox(&mut on, i.tr(label)).changed() {
            *v = on.then_some(start);
        }
        if let Some(n) = v {
            let r = ui.add(egui::DragValue::new(n).range(range));
            crate::widgets::name_control(r, i.tr(label));
        }
    });
}

pub(super) fn show(state: &mut AppState, ui: &mut egui::Ui, result: &mut Result<(), String>) {
    let i = state.i18n.clone();
    let Some((mut s, mut new_code)) = state
        .production_client
        .as_ref()
        .and_then(|p| Some((p.settings.clone()?, p.new_code.clone())))
    else {
        return;
    };
    let mut save = false;
    ui.horizontal(|ui| {
        ui.heading(i.tr("Settings"));
        save = ui.button(i.tr("Save")).clicked();
    });
    let section = |ui: &mut egui::Ui, id: &str, title: &str, add: &mut dyn FnMut(&mut egui::Ui)| {
        egui::CollapsingHeader::new(i.tr(title))
            .id_salt(("production_settings", id))
            .show(ui, |ui| add(ui));
    };
    section(ui, "general", "General", &mut |ui| {
        ui.horizontal(|ui| {
            let l = ui.label(i.tr("Working directory"));
            ui.text_edit_singleline(&mut s.working_directory)
                .labelled_by(l.id);
            if ui.button(i.tr("Choose folder…")).clicked()
                && let Some(d) = state.picker.pick_folder(&state.projects_dir)
            {
                s.working_directory = d.display().to_string();
            }
        });
        field(ui, &i, "Help URL", &mut s.help_url);
        field(ui, &i, "Parts portal URL", &mut s.parts_url);
        ui.weak(i.tr("{part} stands for the part number"));
        ui.horizontal(|ui| secret(ui, &i, "New access code", &mut new_code));
        limit(
            ui,
            &i,
            "Orders kept at most",
            &mut s.cleanup.max_orders,
            100,
            1..=100_000,
        );
        limit(
            ui,
            &i,
            "Orders removed after idle days",
            &mut s.cleanup.idle_days,
            365,
            1..=36_500,
        );
    });
    section(ui, "mail", "Mail server", &mut |ui| {
        field(ui, &i, "Address", &mut s.mail.address);
        ui.horizontal(|ui| {
            let l = ui.label(i.tr("Port"));
            ui.add(egui::DragValue::new(&mut s.mail.port))
                .labelled_by(l.id);
            ui.label(i.tr("Encryption"));
            for (code, label) in [("none", "None"), ("starttls", "STARTTLS"), ("tls", "TLS")] {
                let on =
                    s.mail.encryption == code || (code == "none" && s.mail.encryption.is_empty());
                if ui.selectable_label(on, i.tr(label)).clicked() {
                    s.mail.encryption = code.into();
                }
            }
        });
        field(ui, &i, "Sender", &mut s.mail.sender);
        field(ui, &i, "From address", &mut s.mail.from);
        ui.horizontal(|ui| secret(ui, &i, "Mail password", &mut s.mail.password));
    });
    section(ui, "workflow", "Workflow", &mut |ui| {
        let w = &mut s.workflow;
        for (on, label) in [
            (&mut w.smart_filter, "Smart filter"),
            (&mut w.column_resizing, "Column resizing"),
            (&mut w.order_information, "Order information"),
            (
                &mut w.messages.already_installed,
                "Ask before resetting installed items",
            ),
            (
                &mut w.messages.type_finished,
                "Say when a connection type is finished",
            ),
        ] {
            ui.checkbox(on, i.tr(label));
        }
        limit(
            ui,
            &i,
            "Auto log-out after minutes",
            &mut w.auto_logout_minutes,
            30,
            1..=480,
        );
    });
    section(ui, "editing", "Editing elements", &mut |ui| {
        ui.weak(i.tr("These change only while nobody works on an order."));
        ui.checkbox(
            &mut s.workflow.edit_properties,
            i.tr("Edit element properties"),
        );
        ui.checkbox(&mut s.workflow.add_elements, i.tr("Add new elements"));
        for step in STEPS {
            egui::CollapsingHeader::new(i.tr(step_label(step)))
                .id_salt(("production_rules", step.key()))
                .show(ui, |ui| rules(state, ui, &i, &mut s.workflow, step, result));
        }
    });
    section(ui, "columns", "Column schemes", &mut |ui| {
        columns(ui, &i, &mut s.schemes)
    });
    section(ui, "properties", "Property lists", &mut |ui| {
        property_lists(ui, &i, &mut s.schemes)
    });
    section(ui, "buttons", "Button schemes", &mut |ui| {
        button_schemes(ui, &i, &mut s.schemes)
    });
    section(ui, "tags", "Tags", &mut |ui| {
        ui.checkbox(&mut s.tags_enabled, i.tr("Tags on items"));
        tags(ui, &i, &mut s.tags);
    });
    section(ui, "workplaces", "Workplaces", &mut |ui| {
        workplaces(ui, &i, &mut s.workplaces)
    });
    if save {
        *result = state.save_production_settings(&SettingsChange {
            settings: s,
            new_access_code: Some(new_code.clone()).filter(|c| !c.is_empty()),
        });
        if result.is_ok()
            && let Some(p) = state.production_client.as_mut()
        {
            p.new_code.clear();
            p.message = Some(i.tr("The settings are saved.").to_string());
        } else if let Some(p) = state.production_client.as_mut() {
            p.new_code = new_code;
        }
    } else if let Some(p) = state.production_client.as_mut() {
        p.settings = Some(s);
        p.new_code = new_code;
    }
}

/// The values each property of `step` offers, typed or from a text file, and its lock
/// (BLD-038).
fn rules(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    w: &mut Workflow,
    step: WorkStep,
    result: &mut Result<(), String>,
) {
    let r = w.edit_rules.entry(step).or_default();
    egui::Grid::new(("production_rule_rows", step.key()))
        .num_columns(4)
        .show(ui, |ui| {
            for p in ps::settable_properties(step) {
                let l = ui.label(i.tr(p));
                let mut locked = r.locked.iter().any(|x| x == p);
                let check = ui.checkbox(&mut locked, i.tr("Locked"));
                if check.changed() {
                    r.locked.retain(|x| x != p);
                    if locked {
                        r.locked.push(p.to_string());
                    }
                }
                let mut text = r.ranges.get(p).map(|v| v.join("; ")).unwrap_or_default();
                let edit = egui::TextEdit::singleline(&mut text)
                    .hint_text(i.tr("Any value, or values with ; between"));
                if ui.add(edit).labelled_by(l.id).changed() {
                    // The last separator stays while the next value is typed.
                    let values: Vec<String> = text
                        .split(';')
                        .map(|x| x.trim_start().to_string())
                        .collect();
                    set_range(&mut r.ranges, p, values);
                }
                if ui.small_button(i.tr("From file…")).clicked()
                    && let Some(f) = state
                        .picker
                        .open_file(&state.projects_dir, FileKind::TextTable)
                {
                    match std::fs::read_to_string(&f) {
                        Ok(t) => set_range(&mut r.ranges, p, ps::range_from_text(&t)),
                        Err(e) => *result = Err(format!("{}: {e}", f.display())),
                    }
                }
                ui.end_row();
            }
        });
    if r.ranges.is_empty() && r.locked.is_empty() {
        w.edit_rules.remove(&step);
    }
}

fn set_range(ranges: &mut BTreeMap<String, Vec<String>>, property: &str, values: Vec<String>) {
    if values.iter().all(String::is_empty) {
        ranges.remove(property);
    } else {
        ranges.insert(property.to_string(), values);
    }
}

/// An entry of an ordered list under the mouse: the list it belongs to and its place.
#[derive(Clone)]
struct Dragged(egui::Id, usize);

/// `list` as chips: dragged onto another a chip takes its place (BLD-047), its cross takes it
/// out.
fn ordered<T: Clone>(
    ui: &mut egui::Ui,
    i: &I18n,
    id: egui::Id,
    list: &mut Vec<T>,
    label: impl Fn(&T) -> String,
) {
    let mut moved = None;
    let mut out = None;
    ui.horizontal_wrapped(|ui| {
        for (k, x) in list.iter().enumerate() {
            let text = label(x);
            let r = ui
                .add(egui::Button::new(&text).sense(egui::Sense::click_and_drag()))
                .on_hover_text(i.tr("Drag to change the order"));
            r.dnd_set_drag_payload(Dragged(id, k));
            if let Some(d) = crate::widgets::dropped::<Dragged>(&r)
                && d.0 == id
            {
                moved = Some((d.1, k));
            }
            let cross = ui.small_button("×");
            let name = format!("{} {text}", i.tr("Remove"));
            if crate::widgets::name_control(cross, &name).clicked() {
                out = Some(k);
            }
        }
    });
    if let Some((from, to)) = moved
        && from < list.len()
    {
        let x = list.remove(from);
        list.insert(to.min(list.len()), x);
    }
    if let Some(k) = out {
        list.remove(k);
    }
}

/// A scheme's step and name; the default's name is fixed. Whether it is to go.
fn scheme_head(ui: &mut egui::Ui, i: &I18n, step: WorkStep, name: &mut String) -> bool {
    ui.horizontal(|ui| {
        ui.strong(i.tr(step_label(step)));
        if name == DEFAULT_SCHEME {
            ui.label(i.tr(DEFAULT_SCHEME));
        } else {
            let l = ui.label(i.tr("Name"));
            ui.text_edit_singleline(name).labelled_by(l.id);
        }
        ui.small_button(i.tr("Remove")).clicked()
    })
    .inner
}

/// The name of a new scheme: the default first, then numbered ones not yet `taken`.
fn new_name(taken: &[&String]) -> String {
    if !taken.iter().any(|n| *n == DEFAULT_SCHEME) {
        return DEFAULT_SCHEME.to_string();
    }
    (1..)
        .map(|n| format!("Scheme {n}"))
        .find(|n| !taken.contains(&n))
        .unwrap_or_default()
}

fn add_buttons(ui: &mut egui::Ui, i: &I18n, steps: &[WorkStep]) -> Option<WorkStep> {
    let mut add = None;
    ui.horizontal(|ui| {
        for step in steps {
            let label = format!("{} {}", i.tr("Add scheme"), i.tr(step_label(*step)));
            if ui.small_button(label).clicked() {
                add = Some(*step);
            }
        }
    });
    add
}

fn columns(ui: &mut egui::Ui, i: &I18n, s: &mut Schemes) {
    let mut remove = None;
    for (k, c) in s.columns.iter_mut().enumerate() {
        ui.push_id(("production_columns", k), |ui| {
            if scheme_head(ui, i, c.step, &mut c.name) {
                remove = Some(k);
            }
            ordered(ui, i, ui.scope_id(), &mut c.columns, |x| {
                i.tr(x).to_string()
            });
            ui.menu_button(i.tr("Add column"), |ui| {
                for p in properties(c.step) {
                    if !c.columns.iter().any(|x| x == p) && ui.button(i.tr(p)).clicked() {
                        c.columns.push(p.to_string());
                    }
                }
            });
            ui.separator();
        });
    }
    if let Some(k) = remove {
        s.columns.remove(k);
    }
    if let Some(step) = add_buttons(ui, i, &STEPS) {
        let taken: Vec<&String> = s
            .columns
            .iter()
            .filter(|c| c.step == step)
            .map(|c| &c.name)
            .collect();
        let name = new_name(&taken);
        let columns = s.columns(step, None);
        s.columns.push(ColumnScheme {
            step,
            name,
            columns,
        });
    }
}

fn property_lists(ui: &mut egui::Ui, i: &I18n, s: &mut Schemes) {
    let mut remove = None;
    for (k, l) in s.properties.iter_mut().enumerate() {
        ui.push_id(("production_properties", k), |ui| {
            if scheme_head(ui, i, l.step, &mut l.name) {
                remove = Some(k);
            }
            ui.horizontal_wrapped(|ui| {
                for (slot, value) in l.properties.iter_mut().enumerate() {
                    let r = egui::ComboBox::from_id_salt(("production_property", slot))
                        .selected_text(i.tr(value))
                        .show_ui(ui, |ui| {
                            for p in properties(l.step) {
                                ui.selectable_value(value, p.to_string(), i.tr(p));
                            }
                        })
                        .response;
                    crate::widgets::name_control(r, i.tr("Property"));
                }
            });
            ui.separator();
        });
    }
    if let Some(k) = remove {
        s.properties.remove(k);
    }
    if let Some(step) = add_buttons(ui, i, &STEPS[..2]) {
        let taken: Vec<&String> = s
            .properties
            .iter()
            .filter(|l| l.step == step)
            .map(|l| &l.name)
            .collect();
        let name = new_name(&taken);
        let properties = s.property_list(step, None);
        s.properties.push(PropertyList {
            step,
            name,
            properties,
        });
    }
}

fn button_schemes(ui: &mut egui::Ui, i: &I18n, s: &mut Schemes) {
    let mut remove = None;
    for (k, b) in s.buttons.iter_mut().enumerate() {
        ui.push_id(("production_buttons", k), |ui| {
            if scheme_head(ui, i, b.step, &mut b.name) {
                remove = Some(k);
            }
            let label = |x: &Button| i.tr(button_label(*x)).to_string();
            ordered(ui, i, ui.scope_id().with("shown"), &mut b.actions, label);
            ui.weak(i.tr("Behind \"More actions\""));
            ordered(ui, i, ui.scope_id().with("more"), &mut b.more, label);
            ui.horizontal(|ui| {
                for (more, title) in [(false, "Add button"), (true, "Add behind")] {
                    ui.menu_button(i.tr(title), |ui| {
                        for x in buttons(b.step) {
                            if !b.actions.contains(x)
                                && !b.more.contains(x)
                                && ui.button(i.tr(button_label(*x))).clicked()
                            {
                                if more {
                                    b.more.push(*x);
                                } else {
                                    b.actions.push(*x);
                                }
                            }
                        }
                    });
                }
            });
            ui.separator();
        });
    }
    if let Some(k) = remove {
        s.buttons.remove(k);
    }
    if let Some(step) = add_buttons(ui, i, &STEPS) {
        let taken: Vec<&String> = s
            .buttons
            .iter()
            .filter(|b| b.step == step)
            .map(|b| &b.name)
            .collect();
        let name = new_name(&taken);
        let (actions, more) = s.button_scheme(step, None, &Workflow::default(), |_| false);
        s.buttons.push(ButtonScheme {
            step,
            name,
            actions,
            more,
        });
    }
}

/// The tags (BLD-034): at most five, each with its name and graphic.
fn tags(ui: &mut egui::Ui, i: &I18n, tags: &mut Vec<Tag>) {
    let mut remove = None;
    for (k, t) in tags.iter_mut().enumerate() {
        ui.push_id(("production_tag", k), |ui| {
            ui.horizontal(|ui| {
                let l = ui.label(i.tr("Name"));
                ui.add(egui::TextEdit::singleline(&mut t.name).desired_width(140.0))
                    .labelled_by(l.id);
                let shown = GRAPHICS
                    .iter()
                    .find(|(id, _)| *id == t.graphic)
                    .map_or("No graphic", |(_, n)| *n);
                let r = egui::ComboBox::from_id_salt("graphic")
                    .selected_text(i.tr(shown))
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut t.graphic, String::new(), i.tr("No graphic"));
                        for (id, n) in GRAPHICS {
                            ui.horizontal(|ui| {
                                crate::icons::badge(ui, id, i.tr(n));
                                ui.selectable_value(&mut t.graphic, id.to_string(), i.tr(n));
                            });
                        }
                    })
                    .response;
                crate::widgets::name_control(r, i.tr("Graphic"));
                if ui.small_button(i.tr("Remove")).clicked() {
                    remove = Some(k);
                }
            });
        });
    }
    if let Some(k) = remove {
        tags.remove(k);
    }
    if ui
        .add_enabled(tags.len() < MAX_TAGS, egui::Button::new(i.tr("Add tag")))
        .clicked()
    {
        tags.push(Tag::default());
    }
}

/// The workplaces, their PINs and devices (BLD-048).
fn workplaces(ui: &mut egui::Ui, i: &I18n, w: &mut Workplaces) {
    ui.checkbox(&mut w.enabled, i.tr("People sign in at a workplace"));
    ui.checkbox(&mut w.pin_protection, i.tr("PIN protection"));
    let lacking = w.lacking_pins();
    let protected = w.pin_protection;
    let mut remove = None;
    for (k, p) in w.list.iter_mut().enumerate() {
        ui.push_id(("production_workplace", k), |ui| {
            ui.horizontal(|ui| {
                let l = ui.label(i.tr("Workplace"));
                ui.add(egui::DragValue::new(&mut p.id).range(0..=999))
                    .labelled_by(l.id);
                let l = ui.label(i.tr("Name"));
                ui.add(egui::TextEdit::singleline(&mut p.name).desired_width(140.0))
                    .labelled_by(l.id);
                // Without the protection the PINs stay stored but cannot be edited.
                ui.add_enabled_ui(protected, |ui| secret(ui, i, "PIN", &mut p.pin));
                if lacking.contains(&p.id) {
                    ui.colored_label(ui.visuals().error_fg_color, i.tr("No PIN"));
                }
                if ui.small_button(i.tr("Remove")).clicked() {
                    remove = Some(k);
                }
            });
            ui.indent("devices", |ui| devices(ui, i, &mut p.devices));
        });
    }
    if let Some(k) = remove {
        w.list.remove(k);
    }
    if ui.button(i.tr("Add workplace")).clicked() {
        w.list.push(Workplace {
            id: w.list.iter().map(|w| w.id + 1).max().unwrap_or(1),
            name: String::new(),
            pin: String::new(),
            devices: Vec::new(),
        });
    }
}

fn devices(ui: &mut egui::Ui, i: &I18n, devices: &mut Vec<Device>) {
    const KINDS: [(Interface, &str, &str); 2] = [
        (Interface::Printer, "Label printer", "Add label printer"),
        (
            Interface::WireFabrication,
            "Wire-fabrication machine",
            "Add wire-fabrication machine",
        ),
    ];
    let mut remove = None;
    for (k, d) in devices.iter_mut().enumerate() {
        ui.horizontal(|ui| {
            for (kind, label, _) in KINDS {
                if d.interface == kind {
                    ui.label(i.tr(label));
                }
            }
            for (label, text) in [("Name", &mut d.name), ("Address", &mut d.address)] {
                let l = ui.label(i.tr(label));
                ui.add(egui::TextEdit::singleline(text).desired_width(140.0))
                    .labelled_by(l.id);
            }
            if ui.small_button(i.tr("Remove")).clicked() {
                remove = Some(k);
            }
        });
    }
    if let Some(k) = remove {
        devices.remove(k);
    }
    ui.horizontal(|ui| {
        for (interface, _, label) in KINDS {
            if ui.small_button(i.tr(label)).clicked() {
                devices.push(Device {
                    interface,
                    name: String::new(),
                    address: String::new(),
                });
            }
        }
    });
}
