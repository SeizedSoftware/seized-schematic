//! Electrical options and configurations in the 3D document panel (T10.31; spec HPRJ-021,
//! HPRJ-022, HPRJ-023): the configuration selector ("Not specified" shows everything), the
//! project's options and the document's variant's configurations with their paste boxes,
//! and the selected object's Electrical options field.

use eframe::egui;
use seized_core::harness_options as op;
use seized_core::object::ObjectId;

use crate::harness_library_ui::Ask;
use crate::state::AppState;

/// What the panel's paste boxes and new-configuration row hold between frames.
#[derive(Clone, Default)]
struct Draft {
    options: String,
    configurations: String,
    new: op::Configuration,
}

/// The 3D document panel's electrical options and configurations (HPRJ-021 … HPRJ-023).
pub fn document_panel(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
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
    let id = egui::Id::unique(("harness_options_draft", document));
    let mut draft: Draft = ui.data_mut(|m| m.get_temp(id)).unwrap_or_default();
    egui::CollapsingHeader::new(i.tr("Electrical options"))
        .id_salt("electrical_options")
        .show(ui, |ui| {
            for o in op::options(doc) {
                ui.horizontal(|ui| {
                    ui.strong(o.text(op::NAME_KEY));
                    ui.label(o.text(op::DESCRIPTION_KEY));
                });
            }
            ui.label(i.tr("Paste rows (name; description)"));
            ui.add(crate::widgets::multiline(&mut draft.options).desired_rows(2));
            if ui.button(i.tr("Add pasted options")).clicked() {
                let text = std::mem::take(&mut draft.options);
                asks.push(Box::new(move |s: &mut AppState| {
                    let cs = op::paste_options(&s.session().ok_or("No project")?.doc, &text)?;
                    s.harness_project_commit("Electrical options", cs)
                }));
            }
        });
    if let Some(v) = variant {
        let names: Vec<String> = op::options(doc)
            .iter()
            .map(|o| o.text(op::NAME_KEY).to_string())
            .collect();
        egui::CollapsingHeader::new(i.tr("Electrical configurations"))
            .id_salt("electrical_configurations")
            .show(ui, |ui| {
                egui::Grid::new("configurations")
                    .striped(true)
                    .show(ui, |ui| {
                        ui.strong(i.tr("Name"));
                        for n in &names {
                            ui.strong(n);
                        }
                        ui.strong(i.tr("Number"));
                        ui.strong(i.tr("Description"));
                        ui.end_row();
                        for c in op::configurations(doc, v) {
                            let has = op::configuration_options(c);
                            ui.label(c.text(op::NAME_KEY));
                            for n in &names {
                                ui.label(if has.contains(n) { "✔" } else { "" });
                            }
                            ui.label(c.text(op::NUMBER_KEY));
                            ui.label(c.text(op::DESCRIPTION_KEY));
                            ui.end_row();
                        }
                        // A new row.
                        ui.add(egui::TextEdit::singleline(&mut draft.new.name).desired_width(80.0));
                        for n in &names {
                            let mut on = draft.new.options.contains(n);
                            if ui.checkbox(&mut on, "").changed() {
                                if on {
                                    draft.new.options.push(n.clone());
                                } else {
                                    draft.new.options.retain(|x| x != n);
                                }
                            }
                        }
                        ui.add(
                            egui::TextEdit::singleline(&mut draft.new.number).desired_width(60.0),
                        );
                        ui.add(
                            egui::TextEdit::singleline(&mut draft.new.description)
                                .desired_width(100.0),
                        );
                        ui.end_row();
                    });
                if ui.button(i.tr("Add configuration")).clicked() {
                    let c = std::mem::take(&mut draft.new);
                    asks.push(Box::new(move |s: &mut AppState| {
                        let (_, ch) =
                            op::add_configuration(&s.session().ok_or("No project")?.doc, v, &c)?;
                        s.harness_project_commit("Configuration", vec![ch])
                    }));
                }
                ui.label(i.tr("Paste rows (name; one mark per option; number; description)"));
                ui.add(crate::widgets::multiline(&mut draft.configurations).desired_rows(2));
                if ui.button(i.tr("Add pasted configurations")).clicked() {
                    let text = std::mem::take(&mut draft.configurations);
                    asks.push(Box::new(move |s: &mut AppState| {
                        let cs = op::paste_configurations(
                            &s.session().ok_or("No project")?.doc,
                            v,
                            &text,
                        )?;
                        s.harness_project_commit("Electrical configurations", cs)
                    }));
                }
            });
    }
    ui.data_mut(|m| m.insert_temp(id, draft));
    // HPRJ-021: the selected electrical object's options.
    let Some(o) = state
        .selection3d
        .first()
        .and_then(|id| doc.get(*id))
        .filter(|o| {
            [
                seized_core::harness_doc::PLACEMENT_CLASS,
                seized_core::harness_doc::PATH_CLASS,
            ]
            .contains(&o.class.as_str())
        })
    else {
        return;
    };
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
                    let c =
                        op::set_object_options(&s.session().ok_or("No project")?.doc, oid, &next)?;
                    s.harness_project_commit("Electrical options", vec![c])
                }));
            }
        }
    });
}
