//! Electrical options and configurations in the 3D document panel (T10.31; spec HPRJ-021,
//! HPRJ-022, HPRJ-023): the configuration selector of a 3D document ("Not specified" shows
//! everything), the project's options and a variant's configurations at their nodes of the
//! structure tab, and the selected object's Electrical options field.

use eframe::egui;
use seized_core::harness_options as op;
use seized_core::object::{Document, Object, ObjectId};

use crate::harness_library_ui::Ask;
use crate::i18n::I18n;
use crate::state::AppState;

/// The electrical configuration a 3D document shows (HPRJ-023).
pub fn document_panel(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    document: ObjectId,
    asks: &mut Vec<Ask>,
) {
    let Some(doc) = state.session().map(|s| &s.doc) else {
        return;
    };
    let Some(d) = doc.get(document) else { return };
    let variant = d.parent;
    // HPRJ-023: the configuration shown.
    let current = d.text(op::SELECTED_KEY).to_string();
    ui.horizontal(|ui| {
        ui.label(i.tr("Configuration"));
        let shown = if current.is_empty() {
            i.tr(op::NOT_SPECIFIED).to_string()
        } else {
            current.clone()
        };
        egui::ComboBox::from_id_salt("harness_configuration")
            .selected_text(shown)
            .show_ui(ui, |ui| {
                let mut pick = |name: String, label: String| {
                    if ui.selectable_label(current == name, label).clicked() && current != name {
                        asks.push(Box::new(move |s: &mut AppState| {
                            let c =
                                op::select(&s.session().ok_or("No project")?.doc, document, &name)?;
                            s.harness_project_commit("Configuration", vec![c])
                        }));
                    }
                };
                pick(String::new(), i.tr(op::NOT_SPECIFIED).to_string());
                for c in variant
                    .map(|v| op::configurations(doc, v))
                    .unwrap_or_default()
                {
                    let n = c.text(op::NAME_KEY).to_string();
                    pick(n.clone(), n);
                }
            })
            .response
            .accessible_name(i.tr("Configuration"));
    });
}

/// A box for pasted rows and the button that adds them; the text once it is pressed.
fn paste_box(ui: &mut egui::Ui, i: &I18n, hint: &str, button: &str) -> Option<String> {
    let id = ui.make_persistent_id(("harness_options_paste", hint));
    let mut text: String = ui.data(|m| m.get_temp(id)).unwrap_or_default();
    let l = ui.label(i.tr(hint));
    ui.add(crate::widgets::multiline(&mut text).desired_rows(2))
        .labelled_by(l.id);
    let taken = (ui.button(i.tr(button)).clicked()).then(|| std::mem::take(&mut text));
    ui.data_mut(|m| m.insert_temp(id, text));
    taken
}

/// A cell of a table row: true once `text` holds a new value.
fn cell(ui: &mut egui::Ui, id: ObjectId, name: String, width: f32, text: &mut String) -> bool {
    crate::widgets::kept(ui, (id, &name), text, |ui, t| {
        ui.add(crate::widgets::text_field(t, width))
            .accessible_name(&name)
    })
}

/// The project's electrical options (HPRJ-021), at its node of the structure tab.
pub fn options_section(ui: &mut egui::Ui, i: &I18n, doc: &Document, asks: &mut Vec<Ask>) {
    let options = op::options(doc);
    egui::CollapsingHeader::new(i.tr("Electrical options"))
        .id_salt("electrical_options")
        .default_open(true)
        .show(ui, |ui| {
            egui::Grid::new("harness_options")
                .striped(true)
                .show(ui, |ui| {
                    if !options.is_empty() {
                        ui.strong(i.tr("Name"));
                        ui.strong(i.tr("Description"));
                        ui.end_row();
                    }
                    for o in options {
                        let id = o.id;
                        let mut name = o.text(op::NAME_KEY).to_string();
                        let mut description = o.text(op::DESCRIPTION_KEY).to_string();
                        let of = |what: &str| format!("{}: {}", o.text(op::NAME_KEY), i.tr(what));
                        let mut changed = cell(ui, id, of("Name"), 100.0, &mut name);
                        changed |= cell(ui, id, of("Description"), 160.0, &mut description);
                        if changed {
                            asks.push(Box::new(move |s: &mut AppState| {
                                let doc = s.project_doc()?;
                                let cs = op::edit_option(doc, id, &name, &description)?;
                                s.harness_project_commit("Electrical options", cs)
                            }));
                        }
                        if delete(ui, i, of("Delete")) {
                            asks.push(Box::new(move |s: &mut AppState| {
                                let cs = op::delete_option(s.project_doc()?, id);
                                s.harness_project_commit("Electrical options", cs)
                            }));
                        }
                        ui.end_row();
                    }
                });
            if crate::widgets::add_button(ui, i.tr("Add electrical option"), true) {
                asks.push(Box::new(|s: &mut AppState| {
                    let doc = s.project_doc()?;
                    let (_, c) = op::add_option(doc, &op::new_option_name(doc), "")?;
                    s.harness_project_commit("Electrical options", vec![c])
                }));
            }
            let hint = "Paste rows (name; description)";
            if let Some(text) = paste_box(ui, i, hint, "Add pasted options") {
                asks.push(Box::new(move |s: &mut AppState| {
                    let cs = op::paste_options(s.project_doc()?, &text)?;
                    s.harness_project_commit("Electrical options", cs)
                }));
            }
        });
}

/// The button deleting a row.
fn delete(ui: &mut egui::Ui, i: &I18n, name: String) -> bool {
    let r = ui.small_button("✖").on_hover_text(i.tr("Delete"));
    r.accessible_name(&name).clicked()
}

/// The electrical configurations of `variant` (HPRJ-022), at its node of the structure tab:
/// a column for each option of the project.
pub fn configurations_section(
    ui: &mut egui::Ui,
    i: &I18n,
    doc: &Document,
    variant: ObjectId,
    asks: &mut Vec<Ask>,
) {
    let names: Vec<&str> = op::options(doc)
        .iter()
        .map(|o| o.text(op::NAME_KEY))
        .collect();
    let configurations = op::configurations(doc, variant);
    egui::CollapsingHeader::new(i.tr("Electrical configurations"))
        .id_salt("electrical_configurations")
        .default_open(true)
        .show(ui, |ui| {
            egui::ScrollArea::horizontal().show(ui, |ui| {
                egui::Grid::new("harness_configurations")
                    .striped(true)
                    .show(ui, |ui| {
                        if !configurations.is_empty() {
                            ui.strong(i.tr("Name"));
                            for n in &names {
                                ui.strong(*n);
                            }
                            ui.strong(i.tr("Number"));
                            ui.strong(i.tr("Description"));
                            ui.end_row();
                        }
                        for o in configurations {
                            configuration_row(ui, i, o, &names, asks);
                            ui.end_row();
                        }
                    });
            });
            if crate::widgets::add_button(ui, i.tr("Add configuration"), true) {
                asks.push(Box::new(move |s: &mut AppState| {
                    let doc = s.project_doc()?;
                    let c = op::Configuration {
                        name: op::new_configuration_name(doc, variant),
                        ..Default::default()
                    };
                    let (_, c) = op::add_configuration(doc, variant, &c)?;
                    s.harness_project_commit("Electrical configurations", vec![c])
                }));
            }
            let hint = "Paste rows (name; one mark per option; number; description)";
            if let Some(text) = paste_box(ui, i, hint, "Add pasted configurations") {
                asks.push(Box::new(move |s: &mut AppState| {
                    let cs = op::paste_configurations(s.project_doc()?, variant, &text)?;
                    s.harness_project_commit("Electrical configurations", cs)
                }));
            }
        });
}

fn configuration_row(ui: &mut egui::Ui, i: &I18n, o: &Object, names: &[&str], asks: &mut Vec<Ask>) {
    let id = o.id;
    let own = o.text(op::NAME_KEY);
    let of = |what: &str| format!("{own}: {what}");
    let mut c = op::Configuration::of(o);
    let mut changed = cell(ui, id, of(i.tr("Name")), 100.0, &mut c.name);
    for n in names {
        let mut on = c.options.iter().any(|x| x == n);
        let r = ui.checkbox(&mut on, "");
        if r.accessible_name(of(n)).changed() {
            c.options.retain(|x| x != n);
            if on {
                c.options.push((*n).into());
            }
            changed = true;
        }
    }
    changed |= cell(ui, id, of(i.tr("Number")), 70.0, &mut c.number);
    changed |= cell(ui, id, of(i.tr("Description")), 130.0, &mut c.description);
    if changed {
        asks.push(Box::new(move |s: &mut AppState| {
            let cs = op::edit_configuration(s.project_doc()?, id, &c)?;
            s.harness_project_commit("Electrical configurations", cs)
        }));
    }
    if delete(ui, i, of(i.tr("Delete"))) {
        asks.push(Box::new(move |s: &mut AppState| {
            let cs = op::delete_configuration(s.project_doc()?, id);
            s.harness_project_commit("Electrical configurations", cs)
        }));
    }
}

/// The electrical options of object `o` (HPRJ-021), one box for each the project has.
pub fn object_options(
    ui: &mut egui::Ui,
    i: &I18n,
    doc: &Document,
    o: &Object,
    asks: &mut Vec<Ask>,
) {
    if op::options(doc).is_empty() {
        return;
    }
    let mine = op::object_options(o);
    let oid = o.id;
    ui.horizontal_wrapped(|ui| {
        ui.label(i.tr("Electrical options"));
        for opt in op::options(doc) {
            let n = opt.text(op::NAME_KEY).to_string();
            let mut on = mine.contains(&n);
            if ui.checkbox(&mut on, &n).changed() {
                let mut next = mine.clone();
                if on {
                    next.push(n);
                } else {
                    next.retain(|x| *x != n);
                }
                asks.push(Box::new(move |s: &mut AppState| {
                    let cs = op::set_object_options(s.project_doc()?, oid, &next)?;
                    s.harness_project_commit("Electrical options", cs)
                }));
            }
        }
    });
}
