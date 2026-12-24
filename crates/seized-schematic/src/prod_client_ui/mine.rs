//! The user's own settings (BLD-044, BLD-045), opened from the header, kept on the workshop
//! computer. Every change shows at once.

use std::collections::BTreeSet;

use eframe::egui;
use seized_core::prod_devices::{Interface, LabelField, Separator};
use seized_core::prod_schemes::RowHeight;

use crate::state::AppState;

/// The parts of a device tag, by the sign they start with.
const TAG_PARTS: [(&str, &str); 5] = [
    ("==", "Functional assignment"),
    ("=", "Higher-level function"),
    ("++", "Installation site"),
    ("+", "Mounting location"),
    (":", "Connection point"),
];

pub(super) fn dialog(state: &mut AppState, ctx: &egui::Context, result: &mut Result<(), String>) {
    let i = state.i18n.clone();
    let languages: Vec<(String, String)> =
        std::iter::once((String::new(), i.tr("As the application").to_string()))
            .chain(
                crate::i18n::I18n::languages()
                    .into_iter()
                    .map(|c| (c.to_string(), crate::help::language_name(c).to_string())),
            )
            .collect();
    let fonts = if state
        .production_client
        .as_ref()
        .is_some_and(|p| p.user_open)
    {
        state.fonts.families().to_vec()
    } else {
        Vec::new()
    };
    let Some(p) = state.production_client.as_mut().filter(|p| p.user_open) else {
        return;
    };
    // The labels are of no use without a printer (BLD-039).
    let printer = p.has_device(Interface::Printer);
    let before = p.user.clone();
    let mut open = true;
    egui::Window::new(i.tr("My settings"))
        .id(egui::Id::unique("production_user_settings"))
        .pivot(egui::Align2::CENTER_CENTER)
        .default_pos(ctx.content_rect().center())
        .open(&mut open)
        .default_width(420.0)
        .default_height(560.0)
        .vscroll(true)
        .show(ctx, |ui| {
            let u = &mut p.user;
            ui.strong(i.tr("Display"));
            ui.horizontal(|ui| {
                ui.label(i.tr("Design"));
                ui.selectable_value(&mut u.dark, false, i.tr("Light"));
                ui.selectable_value(&mut u.dark, true, i.tr("Dark"));
            });
            ui.horizontal(|ui| {
                ui.label(i.tr("Accent"));
                ui.selectable_value(&mut u.red, false, i.tr("Blue"));
                ui.selectable_value(&mut u.red, true, i.tr("Red"));
            });
            ui.horizontal(|ui| {
                ui.label(i.tr("Row height"));
                for (h, label) in [
                    (RowHeight::Large, "Large"),
                    (RowHeight::Medium, "Medium"),
                    (RowHeight::Small, "Small"),
                ] {
                    ui.selectable_value(&mut u.row_height, h, i.tr(label));
                }
            });
            ui.horizontal(|ui| {
                ui.label(i.tr("Status icons"));
                ui.selectable_value(&mut u.alternative_icons, false, i.tr("Discs"));
                ui.selectable_value(&mut u.alternative_icons, true, i.tr("Squares"));
            });
            ui.horizontal(|ui| {
                let l = ui.label(i.tr("Language"));
                let shown = languages
                    .iter()
                    .find(|(c, _)| *c == u.language)
                    .map(|(_, n)| n.as_str())
                    .unwrap_or(u.language.as_str())
                    .to_string();
                egui::ComboBox::from_id_salt("production_language")
                    .selected_text(shown)
                    .show_ui(ui, |ui| {
                        for (code, name) in &languages {
                            ui.selectable_value(&mut u.language, code.clone(), name);
                        }
                    })
                    .response
                    .labelled_by(l.id);
            });
            ui.checkbox(&mut u.button_text, i.tr("Text beside icons"));
            ui.checkbox(&mut u.shortcuts, i.tr("Shortcut keys"))
                .on_hover_text(
                    i.tr("I: install, F11: full screen, D: dimensions, Esc: close the dialog"),
                );
            ui.separator();
            ui.strong(i.tr("3D view"));
            ui.checkbox(&mut u.reduced_rotation, i.tr("Reduced rotation"));
            ui.checkbox(&mut u.overview_areas, i.tr("Overview and clipping areas"));
            ui.checkbox(&mut u.undock, i.tr("Allow undocking"));
            ui.checkbox(&mut u.compact_buttons, i.tr("Compact buttons"));
            ui.separator();
            ui.strong(i.tr("Work lists"));
            ui.checkbox(
                &mut u.workflow.simplified_connections,
                i.tr("Simplified connection details"),
            );
            ui.checkbox(&mut u.workflow.colour_field, i.tr("Colour field"));
            ui.label(i.tr("Parts of device tags shown"));
            ui.horizontal_wrapped(|ui| {
                for (sign, label) in TAG_PARTS {
                    toggle_part(ui, &mut u.workflow.hidden_tag_parts, sign, i.tr(label));
                }
            });
            if printer {
                ui.separator();
                ui.strong(i.tr("Labels"));
                labels(ui, &i, &mut u.labels, &fonts);
            }
        });
    p.user_open &= open;
    if p.user != before {
        *result = state.production_save_user();
    }
}

fn toggle_part(ui: &mut egui::Ui, hidden: &mut BTreeSet<String>, sign: &str, label: &str) {
    let mut shown = !hidden.contains(sign);
    if ui
        .checkbox(&mut shown, format!("{label} ({sign})"))
        .changed()
    {
        if shown {
            hidden.remove(sign);
        } else {
            hidden.insert(sign.to_string());
        }
    }
}

/// What a label carries, in order, and what separates it (BLD-039).
fn labels(
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    l: &mut seized_core::prod_devices::LabelSettings,
    fonts: &[String],
) {
    ui.horizontal_wrapped(|ui| {
        for (f, label) in [
            (LabelField::Designation, "Designation"),
            (LabelField::From, "Source"),
            (LabelField::To, "Target"),
            (LabelField::Color, "Colour"),
            (LabelField::CrossSection, "Cross-section"),
            (LabelField::Cable, "Cable"),
        ] {
            let mut on = l.fields.contains(&f);
            if ui.checkbox(&mut on, i.tr(label)).changed() {
                if on {
                    l.fields.push(f);
                } else {
                    l.fields.retain(|x| *x != f);
                }
            }
        }
    });
    ui.horizontal(|ui| {
        ui.label(i.tr("Label separator"));
        ui.selectable_value(&mut l.separator, Separator::Semicolon, ";");
        ui.selectable_value(&mut l.separator, Separator::Comma, ",");
        ui.selectable_value(&mut l.separator, Separator::Tab, i.tr("Tab"));
        ui.selectable_value(&mut l.separator, Separator::Space, i.tr("Space"));
        let mut own = match l.separator {
            Separator::Custom(c) => c.to_string(),
            _ => String::new(),
        };
        let name = ui.label(i.tr("Own separator"));
        if ui
            .add(egui::TextEdit::singleline(&mut own).desired_width(24.0))
            .labelled_by(name.id)
            .changed()
            && let Some(c) = own.chars().last()
        {
            l.separator = Separator::Custom(c);
        }
    });
    ui.label(i.tr("Labels drawn here, for a printer of the system"));
    ui.horizontal_wrapped(|ui| {
        let name = ui.label(i.tr("Font"));
        egui::ComboBox::from_id_salt("production_label_font")
            .selected_text(if l.font.is_empty() {
                i.tr("Built-in")
            } else {
                &l.font
            })
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut l.font, String::new(), i.tr("Built-in"));
                for f in fonts {
                    ui.selectable_value(&mut l.font, f.clone(), f);
                }
            })
            .response
            .labelled_by(name.id);
        for (label, value, range) in [
            ("Letter height", &mut l.letters, 1.0..=20.0),
            ("Label width", &mut l.label.0, 5.0..=300.0),
            ("Label height", &mut l.label.1, 3.0..=300.0),
        ] {
            let name = ui.label(i.tr(label));
            ui.add(
                egui::DragValue::new(value)
                    .range(range)
                    .speed(0.1)
                    .suffix(" mm"),
            )
            .labelled_by(name.id);
        }
    });
}
