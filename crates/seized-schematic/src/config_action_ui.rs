//! The editor of sequence actions (ECC-023, ECM-028): the attributes that say where an action
//! is offered, and the table of commands it runs. The edits wait in a draft until Save, as in
//! the component editor. A command of the model is a link: Alt+click opens its editor.

use eframe::egui;

use crate::config_assist_ui::Fields;
use crate::config_workbench_ui::{Ask, library_folder_image, report};
use crate::state::AppState;
use seized_core::config_action as ca;
use seized_core::config_assist::Place;
use seized_core::config_component as cc;
use seized_core::object::{Document, ObjectId};

/// The commands an action can call: the configurator's own, then the model's by absolute name.
fn commands(state: &AppState, doc: &Document) -> Vec<String> {
    let mut v: Vec<String> = state
        .actions
        .defs()
        .map(|d| d.id.to_string())
        .filter(|id| ca::is_command(id))
        .collect();
    v.push(ca::ABORT_ON_ERROR.into());
    v.sort();
    v.dedup();
    let mut own: Vec<String> = doc
        .of_class(seized_core::config_method::COMMAND_CLASS)
        .map(|o| seized_core::config_model::absolute_name(doc, o.id))
        .collect();
    own.sort();
    v.extend(own);
    v
}

impl AppState {
    /// New sequence action `name` in library or unit `parent`, opened in its editor. It is
    /// offered on every mechatronic component until its editor names another class.
    pub fn new_config_action(&mut self, parent: ObjectId, name: &str) -> Result<ObjectId, String> {
        let doc = self.config_doc().ok_or("Choose a model file")?;
        let (id, c) = ca::add_action(doc, parent, name, name, cc::MECHATRONIC, "1")?;
        self.config_commit("New action", vec![c])?;
        self.open_config_editor(id)?;
        Ok(id)
    }

    /// Whether the editor of action `id` has edits not saved.
    pub(crate) fn config_action_dirty(&self, id: ObjectId) -> bool {
        self.config_workbench
            .as_ref()
            .and_then(|w| w.actions.get(&id))
            .is_some_and(|d| {
                self.config_doc()
                    .and_then(|doc| ca::sequence(doc, id))
                    .is_some_and(|saved| saved != *d)
            })
    }

    /// Save of the action editor: the draft in one step, then the model written.
    pub fn save_config_action(&mut self, id: ObjectId) -> Result<(), String> {
        let draft = self
            .workbench()?
            .actions
            .get(&id)
            .cloned()
            .ok_or("The editor is not open")?;
        let doc = self.config_doc().ok_or("Choose a model file")?;
        let cs = ca::set_sequence(doc, id, &draft)?;
        if !cs.is_empty() {
            self.config_commit("Edit action", cs)?;
        }
        let fresh = self.config_doc().and_then(|doc| ca::sequence(doc, id));
        if let Some(fresh) = fresh {
            self.workbench()?.actions.insert(id, fresh);
        }
        self.write_config_model()
    }
}

/// The editor page of action `id`.
pub fn editor(state: &mut AppState, ui: &mut egui::Ui, id: ObjectId) {
    let mut asks: Vec<Ask> = Vec::new();
    let i = state.i18n.clone();
    let dirty = state.config_action_dirty(id);
    let offered = state
        .config_doc()
        .map(|doc| commands(state, doc))
        .unwrap_or_default();
    // What each argument of a command is called.
    let registry = state.actions.clone();
    let colours = state.code_colours();
    let Some((doc, d)) = state.config_workbench.as_mut().and_then(|w| {
        let doc = &w.model.as_ref()?.session.doc;
        let saved = ca::sequence(doc, id)?;
        Some((doc, w.actions.entry(id).or_insert(saved)))
    }) else {
        ui.label(i.tr("The editor's component is not open"));
        return;
    };
    let fields = Fields {
        i: &i,
        doc,
        colours,
    };
    ui.horizontal(|ui| {
        ui.strong(format!("{} {}", i.tr("Action"), d.name));
        if ui
            .add_enabled(dirty, egui::Button::new(i.tr("Save")))
            .clicked()
        {
            asks.push(Box::new(move |s: &mut AppState| s.save_config_action(id)));
        }
        if ui.button(i.tr("Close")).clicked() {
            asks.push(Box::new(move |s: &mut AppState| {
                s.close_config_editor(id);
                Ok(())
            }));
        }
    });
    ui.separator();
    let known = cc::class_named(doc, &d.for_class).is_some() || cc::is_system_type(&d.for_class);
    egui::Grid::new(("config_action", id))
        .num_columns(2)
        .show(ui, |ui| {
            for (label, hint, value) in [
                ("Name", "", &mut d.name),
                ("Label", "", &mut d.label),
                (
                    "Popup path",
                    "The submenus it stands in, separated by /",
                    &mut d.path,
                ),
                (
                    "For class",
                    "Offered on this class, its subclasses and their components",
                    &mut d.for_class,
                ),
                (
                    "Selected objects",
                    "How many it takes: 1, 1..2, 3..6 or + for any number",
                    &mut d.count,
                ),
                ("Image", "", &mut d.image),
            ] {
                let l = ui.label(i.tr(label));
                let mut edit = egui::TextEdit::singleline(value);
                if label == "For class" && !known {
                    edit = edit.text_color(ui.visuals().error_fg_color);
                }
                let r = ui.add(edit).labelled_by(l.id);
                if !hint.is_empty() {
                    r.on_hover_text(i.tr(hint));
                }
                ui.end_row();
            }
            ui.label(i.tr("Offered in"));
            ui.horizontal(|ui| {
                ui.checkbox(&mut d.in_library, i.tr("Libraries"));
                ui.checkbox(&mut d.in_project, i.tr("Projects"));
                ui.checkbox(&mut d.toolbar, i.tr("Project toolbar"));
            });
            ui.end_row();
        });
    ui.separator();
    ui.strong(i.tr("Commands, run in this order"));
    // Its arguments are evaluated on the first selected component.
    let at = Place {
        classes: cc::class_named(doc, &d.for_class)
            .map(|c| c.id)
            .into_iter()
            .collect(),
        ..Place::default()
    };
    let (mut remove, mut swap) = (None, None);
    let count = d.calls.len();
    egui::ScrollArea::vertical().show(ui, |ui| {
        for (k, (command, arguments)) in d.calls.iter_mut().enumerate() {
            ui.push_id(("config_call", k), |ui| {
                ui.horizontal(|ui| {
                    ui.label(format!("{}.", k + 1));
                    match seized_core::config_method::command_named(doc, command) {
                        // ECC-023: the relation to a command of the model is navigable.
                        Some(c) => {
                            let target = c.id;
                            let r = ui
                                .link(command.as_str())
                                .on_hover_text(i.tr("Alt+click: open the command"));
                            if r.clicked() && ui.input(|x| x.modifiers.alt) {
                                asks.push(Box::new(move |s: &mut AppState| {
                                    s.open_config_editor(target)
                                }));
                            }
                        }
                        None => {
                            let text = registry
                                .get(command)
                                .map_or(String::new(), |a| i.tr(a.description).to_string());
                            ui.label(command.as_str()).on_hover_text(text);
                        }
                    }
                    for (label, to) in [
                        ("Move up", k.checked_sub(1)),
                        ("Move down", (k + 1 < count).then_some(k + 1)),
                    ] {
                        if ui
                            .add_enabled(to.is_some(), egui::Button::new(i.tr(label)).small())
                            .clicked()
                        {
                            swap = to.map(|to| (k, to));
                        }
                    }
                    if ui.small_button(i.tr("Remove")).clicked() {
                        remove = Some(k);
                    }
                });
                let names: Vec<String> = match registry.get(command) {
                    Some(def) => def
                        .params
                        .iter()
                        .map(|p| i.tr(p.name).to_string())
                        .collect(),
                    // A command of the model declares no arguments: one more field than are
                    // filled stands ready.
                    None if seized_core::config_method::command_named(doc, command).is_some() => (1
                        ..=arguments.len() + 1)
                        .map(|n| format!("{} {n}", i.tr("Argument")))
                        .collect(),
                    None => Vec::new(),
                };
                arguments.resize(names.len().max(arguments.len()), String::new());
                ui.indent("arguments", |ui| {
                    egui::Grid::new("config_arguments")
                        .num_columns(2)
                        .show(ui, |ui| {
                            for (n, text) in arguments.iter_mut().enumerate() {
                                let l = ui.label(names.get(n).map_or("", String::as_str));
                                fields
                                    .formula(ui, ("argument", n), text, 280.0, true, &at)
                                    .labelled_by(l.id);
                                ui.end_row();
                            }
                        });
                });
                // Fields left empty at the end are not arguments.
                while arguments.last().is_some_and(String::is_empty) {
                    arguments.pop();
                }
            });
        }
    });
    if let Some((a, b)) = swap {
        d.calls.swap(a, b);
    }
    if let Some(k) = remove {
        d.calls.remove(k);
    }
    let l = ui.label(i.tr("Add command"));
    egui::ComboBox::from_id_salt(("config_add_call", id))
        .selected_text("…")
        .width(280.0)
        .show_ui(ui, |ui| {
            for c in &offered {
                if ui.selectable_label(false, c).clicked() {
                    d.calls.push((c.clone(), Vec::new()));
                }
            }
        })
        .response
        .labelled_by(l.id);
    report(state, asks);
}

/// The buttons of the actions that stand in the project catalog's toolbar and apply to the
/// marked objects (ECC-023); the others are greyed out, so the toolbar does not jump.
pub(crate) fn toolbar(
    ui: &mut egui::Ui,
    images: &crate::prefs_ui::ImageFolders,
    doc: &Document,
    marked: &[ObjectId],
    asks: &mut Vec<Ask>,
) {
    let mut shown: Vec<ca::Sequence> = Vec::new();
    let mut ids = Vec::new();
    for o in doc.of_class(ca::ACTION_CLASS) {
        if let Some(s) = ca::sequence(doc, o.id).filter(|s| s.toolbar) {
            shown.push(s);
            ids.push(o.id);
        }
    }
    let usable: Vec<ObjectId> = ca::actions_for(doc, marked).iter().map(|a| a.id).collect();
    for (s, id) in shown.iter().zip(ids) {
        let label = if s.label.is_empty() {
            &s.name
        } else {
            &s.label
        };
        let button = match library_folder_image(ui, images, &s.image) {
            Some(t) => {
                egui::Button::image_and_text(egui::Image::new((t, egui::vec2(16.0, 16.0))), label)
            }
            None => egui::Button::new(label),
        };
        if ui.add_enabled(usable.contains(&id), button).clicked() {
            let marked = marked.to_vec();
            asks.push(Box::new(move |s: &mut AppState| {
                s.run_config_action_reported(id, &marked)
            }));
        }
    }
}
