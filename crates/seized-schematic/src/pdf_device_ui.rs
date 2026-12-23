//! The PDF scheme's Device pages, Device properties and Part properties tabs (ADR-0102;
//! spec PAGE-048, PAGE-049) and its output language list (PAGE-050).

use eframe::egui;
use seized_core::device_pages::{Area, BreakUp, Config, Property};
use seized_core::filter::{Criterion, Operator, Row};
use seized_core::value::Lang;

use crate::i18n::I18n;
use crate::state::AppState;

/// Up, down and remove buttons of row `n` of `len`; what was clicked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Move {
    Up(usize),
    Down(usize),
    Remove(usize),
}

fn row_buttons(ui: &mut egui::Ui, i: &I18n, n: usize, len: usize, out: &mut Option<Move>) {
    if ui
        .add_enabled(n > 0, egui::Button::new(i.tr("Up")))
        .clicked()
    {
        *out = Some(Move::Up(n));
    }
    if ui
        .add_enabled(n + 1 < len, egui::Button::new(i.tr("Down")))
        .clicked()
    {
        *out = Some(Move::Down(n));
    }
    if crate::icons::icon_button(ui, crate::icons::ui::REMOVE, i.tr("Remove row")).clicked() {
        *out = Some(Move::Remove(n));
    }
}

fn apply<T>(v: &mut Vec<T>, m: Option<Move>) {
    match m {
        Some(Move::Up(n)) => v.swap(n, n - 1),
        Some(Move::Down(n)) => v.swap(n, n + 1),
        Some(Move::Remove(n)) => {
            v.remove(n);
        }
        None => {}
    }
}

/// A property chooser of class `class`, by name.
fn property_combo(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    id: impl std::hash::Hash + std::fmt::Debug,
    class: &str,
    key: &mut String,
) {
    let registry: &seized_core::props::PropertyRegistry = match state.session() {
        Some(s) => &s.registry,
        None => seized_core::props::PropertyRegistry::shared(),
    };
    let name = registry
        .get(class, key)
        .map_or_else(|| key.clone(), |d| i.tr(&d.name).to_string());
    let mut defs: Vec<(String, String)> = registry
        .listed(class)
        .map(|d| (i.tr(&d.name).to_string(), d.key.clone()))
        .collect();
    defs.sort();
    egui::ComboBox::from_id_salt(id)
        .selected_text(name)
        .height(320.0)
        .width(220.0)
        .show_ui(ui, |ui| {
            for (name, k) in defs {
                ui.selectable_value(key, k, name);
            }
        });
}

/// A properties tab's table (PAGE-049): property and its name in `lang`, in output order.
fn properties_table(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    salt: &str,
    class: &str,
    props: &mut Vec<Property>,
    lang: &Lang,
) {
    let mut moved = None;
    let len = props.len();
    egui::Grid::new((salt, "grid"))
        .striped(true)
        .show(ui, |ui| {
            let property = ui.strong(i.tr("Property"));
            let name = ui.strong(format!("{} ({})", i.tr("Name"), lang.0));
            ui.end_row();
            for (n, p) in props.iter_mut().enumerate() {
                ui.scope(|ui| property_combo(state, ui, i, (salt, n), class, &mut p.key))
                    .response
                    .labelled_by(property.id);
                let mut text = p.name.get_exact(lang).unwrap_or("").to_string();
                if ui
                    .text_edit_singleline(&mut text)
                    .labelled_by(name.id)
                    .changed()
                {
                    if text.trim().is_empty() {
                        p.name.0.remove(lang);
                    } else {
                        p.name.set(lang.clone(), text);
                    }
                }
                ui.horizontal(|ui| row_buttons(ui, i, n, len, &mut moved));
                ui.end_row();
            }
        });
    apply(props, moved);
    if ui.button(i.tr("Add property")).clicked() {
        props.push(Property::new(""));
    }
}

fn break_up(ui: &mut egui::Ui, i: &I18n, label: &str, b: &mut BreakUp) {
    ui.horizontal(|ui| {
        ui.checkbox(&mut b.on, i.tr(label));
        ui.add_enabled(
            b.on,
            egui::Checkbox::new(&mut b.supplemental, i.tr("Include supplemental parts")),
        );
    });
}

/// The three tabs (PAGE-048, PAGE-049); names are edited in `lang`.
pub fn device_tabs(state: &AppState, ui: &mut egui::Ui, i: &I18n, cfg: &mut Config, lang: &Lang) {
    ui.checkbox(&mut cfg.tree, i.tr("Output device tree"));
    ui.checkbox(&mut cfg.generate, i.tr("Generate device pages"));
    ui.add_enabled_ui(cfg.generate, |ui| {
        egui::CollapsingHeader::new(i.tr("Device pages"))
            .id_salt("pdf_device_pages")
            .show(ui, |ui| {
                ui.strong(i.tr("Device filter"));
                ui.weak(i.tr("Rows on the main function's properties, all of which must apply"));
                let mut remove = None;
                egui::Grid::new("pdf_device_filter").show(ui, |ui| {
                    for (n, row) in cfg.filter.rows.iter_mut().enumerate() {
                        let Row::Criterion(c) = row else {
                            continue;
                        };
                        ui.checkbox(&mut c.active, "");
                        property_combo(
                            state,
                            ui,
                            i,
                            ("pdf_device_filter_key", n),
                            seized_core::function::CLASS,
                            &mut c.key,
                        );
                        egui::ComboBox::from_id_salt(("pdf_device_filter_op", n))
                            .selected_text(c.op.symbol())
                            .width(48.0)
                            .show_ui(ui, |ui| {
                                for op in Operator::ALL {
                                    ui.selectable_value(&mut c.op, op, op.symbol());
                                }
                            });
                        ui.text_edit_singleline(&mut c.value);
                        if crate::icons::icon_button(
                            ui,
                            crate::icons::ui::REMOVE,
                            i.tr("Remove row"),
                        )
                        .clicked()
                        {
                            remove = Some(n);
                        }
                        ui.end_row();
                    }
                });
                if let Some(n) = remove {
                    cfg.filter.rows.remove(n);
                }
                if ui.button(i.tr("Add criterion")).clicked() {
                    cfg.filter.rows.push(Row::Criterion(Criterion::new(
                        seized_core::function::FUNCTION_TEXT_KEY,
                        Operator::Equal,
                        "*",
                    )));
                }
                ui.separator();
                ui.strong(i.tr("Areas"));
                let mut moved = None;
                let len = cfg.areas.len();
                for (n, a) in cfg.areas.iter_mut().enumerate() {
                    ui.horizontal(|ui| {
                        ui.checkbox(&mut a.on, i.tr(a.area.label()));
                        row_buttons(ui, i, n, len, &mut moved);
                    });
                }
                // An area is never removed, only switched off.
                if !matches!(moved, Some(Move::Remove(_))) {
                    apply(&mut cfg.areas, moved);
                }
                ui.checkbox(
                    &mut cfg.function_references,
                    i.tr("Output references to function representations"),
                );
                ui.checkbox(
                    &mut cfg.report_references,
                    i.tr("Output references to reports"),
                );
            });
        egui::CollapsingHeader::new(i.tr(Area::DeviceProperties.label()))
            .id_salt("pdf_device_properties")
            .show(ui, |ui| {
                properties_table(
                    state,
                    ui,
                    i,
                    "pdf_device_props",
                    seized_core::function::CLASS,
                    &mut cfg.device_properties,
                    lang,
                );
            });
        egui::CollapsingHeader::new(i.tr(Area::PartProperties.label()))
            .id_salt("pdf_part_properties")
            .show(ui, |ui| {
                properties_table(
                    state,
                    ui,
                    i,
                    "pdf_part_props",
                    seized_core::parts::CLASS,
                    &mut cfg.part_properties,
                    lang,
                );
                break_up(ui, i, "Break up assemblies", &mut cfg.assemblies);
                break_up(ui, i, "Break up modules", &mut cfg.modules);
                ui.horizontal(|ui| {
                    let l = ui.label(i.tr("Up to level"));
                    ui.add(egui::DragValue::new(&mut cfg.up_to_level).range(1..=20))
                        .labelled_by(l.id);
                });
            });
    });
}

/// The output languages as an ordered list (PAGE-050), stored comma-separated in `list`:
/// languages are added from the project's translation languages; an empty list outputs
/// the project's PDF output languages, else its display languages.
pub fn languages_list(state: &AppState, ui: &mut egui::Ui, i: &I18n, list: &mut String) {
    let mut langs = seized_core::translation::list(list);
    let mut moved = None;
    let len = langs.len();
    for (n, l) in langs.iter().enumerate() {
        ui.horizontal(|ui| {
            ui.label(l);
            row_buttons(ui, i, n, len, &mut moved);
        });
    }
    if langs.is_empty() {
        ui.weak(i.tr("Empty: the project's PDF output languages, else its display languages"));
    }
    apply(&mut langs, moved);
    let available: Vec<String> = state
        .translation_languages()
        .into_iter()
        .filter(|l| !langs.contains(l))
        .collect();
    egui::ComboBox::from_id_salt("pdf_language_add")
        .selected_text(i.tr("New"))
        .show_ui(ui, |ui| {
            for l in available {
                if ui.selectable_label(false, &l).clicked() {
                    langs.push(l);
                }
            }
        });
    *list = langs.join(", ");
}
