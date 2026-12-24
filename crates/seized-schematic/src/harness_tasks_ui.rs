//! The Tasks panel (T10.54, T14.23, ADR-0162; spec HWS-037 to HWS-040), docked on the right:
//! Perform task processing; the tasks the active filter shows, each with Resolve task, in the
//! accent colour when it resolves by itself, or Show when only the user can do it; Resolve
//! all, and Resolve selected only while every ticked task resolves by itself. A click on a
//! task selects what it is about, a double-click zooms to it. User tasks (resolved ones
//! greyed and struck through); what plugins find; and the task manager: filter
//! configurations by ticked task types, added, deleted, exported and imported.

use std::path::Path;

use eframe::egui;
use seized_core::harness_attached as at;
use seized_core::harness_doc as hd;
use seized_core::harness_paths as hpa;
use seized_core::harness_tasks::{self as tk, Filter};
use seized_core::object::{Object, ObjectId};
use seized_core::value::Value;

use crate::harness_library_ui::Ask;
use crate::picker::FileKind;
use crate::state::AppState;

/// The panel's state between frames.
#[derive(Debug, Clone, Default)]
pub struct Panel {
    ticked: Vec<ObjectId>,
    user_text: String,
    manager: bool,
    edit: Filter,
    message: Option<String>,
}

/// What Resolve task begins for the tasks that need the user; the others are only shown.
const WITH_THE_USER: [&str; 10] = [
    "missing_object",
    "missing_path",
    "latent_wire",
    "unconnected_wire",
    "unconnected_pins",
    "missing_attached",
    "newer_part",
    "newer_model",
    "prototype_in_use",
    "function_definition",
];

impl AppState {
    /// Perform task processing (HWS-037) on the open 3D document, plugins' checks included.
    pub fn process_harness_tasks(&mut self) -> Result<usize, String> {
        let document = self.required_harness_document()?;
        let from_plugins = self.plugin_tasks(document);
        let mut cs = {
            let doc = self.project_doc()?;
            tk::process(&tk::Context {
                doc,
                document,
                load: &|h| self.model_by_hash(h),
                library: self.library_doc().ok(),
                file_hash: &AppState::model_file_hash,
            })
        };
        cs.extend(tk::plugin_tasks(document, from_plugins));
        self.harness_project_commit("Task processing", cs)?;
        Ok(tk::tasks(self.project_doc()?, document).len())
    }

    /// Resolve (HWS-037) tasks `ids`; each distinct error reported once. A cable length
    /// task (HWS-039) looks for family members in the project, so the open library's members
    /// of the cables' families are stored first.
    pub fn resolve_harness_tasks(&mut self, ids: &[ObjectId]) -> Result<(), String> {
        let document = self.required_harness_document()?;
        self.store_family_members(ids)?;
        let (cs, errors) = tk::resolve(self.project_doc()?, document, ids);
        if !cs.is_empty() {
            self.harness_project_commit("Resolve tasks", cs)?;
        }
        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors.join("\n"))
        }
    }

    fn store_family_members(&mut self, ids: &[ObjectId]) -> Result<(), String> {
        let Ok(library) = self.library_doc() else {
            return Ok(());
        };
        let doc = self.project_doc()?;
        let families: Vec<String> = ids
            .iter()
            .filter_map(|i| doc.get(*i))
            .filter(|t| t.text(tk::TYPE_KEY) == "cable_length")
            .filter_map(|t| doc.get(tk::object(t)?))
            .filter_map(|c| {
                seized_core::part_reference::stored(
                    doc,
                    c.text(seized_core::harness_paths::PART_KEY),
                    c.text(seized_core::harness_paths::VARIANT_KEY),
                )
            })
            .map(|p| p.text("part.family").trim().to_string())
            .filter(|f| !f.is_empty())
            .collect();
        if families.is_empty() {
            return Ok(());
        }
        let wanted: Vec<(String, String)> = seized_core::parts::parts(library)
            .filter(|p| families.iter().any(|f| p.text("part.family").trim() == f))
            .map(|p| {
                let p = seized_core::parts::Part(p);
                (p.number().to_string(), p.variant().to_string())
            })
            .collect();
        let cs = seized_core::part_reference::store_parts(doc, library, &wanted)?;
        if !cs.is_empty() {
            self.harness_project_commit("Store part", cs)?;
        }
        Ok(())
    }

    /// A user task (HWS-037) on the first selected object, if any.
    pub fn add_harness_user_task(&mut self, text: &str) -> Result<ObjectId, String> {
        let document = self.required_harness_document()?;
        let (id, c) = tk::add_user_task(document, text, self.selection3d.first().copied())?;
        self.harness_project_commit("User task", vec![c])?;
        Ok(id)
    }

    /// The document's filter configurations, `active` the one shown (HWS-037).
    pub fn set_harness_task_filters(
        &mut self,
        filters: &[Filter],
        active: &str,
    ) -> Result<(), String> {
        let document = self.required_harness_document()?;
        let cs = vec![
            tk::set_filters(document, filters)?,
            seized_core::command::Change::set(
                document,
                tk::ACTIVE_FILTER_KEY,
                Value::Text(active.into()),
            ),
        ];
        self.harness_project_commit("Task filters", cs)
    }

    /// Export (HWS-037): the filter configurations to `path`.
    pub fn export_harness_task_filters(&self, path: &Path) -> Result<(), String> {
        let document = self.required_harness_document()?;
        let text = tk::export_filters(&tk::filters(self.project_doc()?, document));
        std::fs::write(path, text).map_err(|e| format!("{}: {e}", path.display()))
    }

    /// Import (HWS-037): filter configurations from `path`, replacing those named alike.
    pub fn import_harness_task_filters(&mut self, path: &Path) -> Result<(), String> {
        let document = self.required_harness_document()?;
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let doc = self.project_doc()?;
        let mut all = tk::filters(doc, document);
        for f in tk::import_filters(&text)? {
            all.retain(|g| g.name != f.name);
            all.push(f);
        }
        let active = doc
            .get(document)
            .map_or(String::new(), |d| d.text(tk::ACTIVE_FILTER_KEY).to_string());
        self.set_harness_task_filters(&all, &active)
    }

    /// Resolve task (HWS-037) `id`: by itself when it can, else with what the user needs for
    /// it opened. What cannot be resolved from here is only shown.
    pub fn resolve_harness_task(&mut self, id: ObjectId) -> Result<(), String> {
        let t = self
            .project_doc()?
            .get(id)
            .ok_or("The task no longer exists")?
            .clone();
        if tk::automatic(&t) {
            let done = self.resolve_harness_tasks(&[id]);
            if done.is_err() && t.text(tk::TYPE_KEY) == "cable_length" {
                // HWS-039: no member of the family is long enough, another part is chosen.
                self.show_harness_task(id, false)?;
                self.open_harness_navigator()?;
            }
            return done;
        }
        self.show_harness_task(id, false)?;
        let args: Vec<&str> = t.text(tk::ARGS_KEY).lines().collect();
        let Some(o) = tk::object(&t) else {
            return Ok(());
        };
        match t.text(tk::TYPE_KEY) {
            // HPRJ-044: placed from the library, else the navigator opens.
            "missing_object" => {
                let [name, part] = args[..] else {
                    return Ok(());
                };
                self.resolve_harness_name(name, part.trim_matches('-'))
                    .map(drop)
            }
            // It is drawn with a part of the navigator, or the file is imported again.
            "missing_path" => self.open_harness_navigator(),
            "latent_wire" => self.activate_harness_wire(o),
            "unconnected_wire" | "unconnected_pins" => self.connect_harness_open_end(o),
            "missing_attached" => {
                self.harness_auto_place = Some(crate::harness_attached_ui::AutoPlace::required());
                Ok(())
            }
            "newer_part" => {
                self.harness_updating = Some(Default::default());
                Ok(())
            }
            "newer_model" => {
                let doc = self.project_doc()?;
                let imported = doc
                    .get(o)
                    .is_some_and(seized_core::harness_doc_exchange::is_imported);
                if !imported {
                    return Err("The part's 3D window in the library holds the model: import it there again".into());
                }
                self.update_harness_model(o)
            }
            // HWS-040: cables and ribbon cables are not replaced, everything else is.
            "prototype_in_use" => {
                let doc = self.project_doc()?;
                let cable = doc
                    .get(o)
                    .and_then(seized_core::harness_cable_place::cable_of);
                if cable == Some(o) {
                    return Err("A prototype cable is not replaced by a library cable".into());
                }
                self.open_harness_navigator()
            }
            _ => Ok(()),
        }
    }

    /// The connections editor for what is not connected: the pins of placed part `id`, or the
    /// part wire `id` is on without a pin of its own.
    fn connect_harness_open_end(&mut self, id: ObjectId) -> Result<(), String> {
        let doc = self.project_doc()?;
        let o = doc.get(id).ok_or("It no longer exists")?;
        let open = |s: &hpa::EndSide| match hpa::end(o, *s) {
            hpa::End::Pin { placement, pin } => doc
                .get(pin)
                .is_some_and(|p| seized_core::harness_pins::kind(p).is_container())
                .then_some(placement),
            _ => None,
        };
        let host = if o.class == hd::PLACEMENT_CLASS {
            Some(id)
        } else {
            hpa::ENDS.iter().find_map(open)
        };
        let host = host.ok_or("The wire's end is free: draw it to a pin")?;
        self.harness_connections_editor = Some(crate::harness_connections_ui::Editor {
            host: Some(host),
            ..Default::default()
        });
        Ok(())
    }

    /// Selects what task `id` is about, attached parts by what they are on, and with `zoom`
    /// brings it into view.
    pub fn show_harness_task(&mut self, id: ObjectId, zoom: bool) -> Result<(), String> {
        let doc = self.project_doc()?;
        let t = doc.get(id).ok_or("The task no longer exists")?;
        let shown: Vec<ObjectId> = tk::objects(t)
            .into_iter()
            .filter_map(|o| doc.get(o))
            .flat_map(|o| -> Vec<ObjectId> {
                if o.class == at::CLASS {
                    let on = [at::WIRE_KEY, at::PLACEMENT_KEY];
                    on.iter()
                        .filter_map(|k| ObjectId::parse(o.text(k)))
                        .collect()
                } else if o.class == seized_core::harness_cable_units::CLASS {
                    let content = seized_core::harness_cable_units::content(o);
                    content.into_iter().map(|i| i.object).collect()
                } else if o.class == seized_core::harness_project::DOCUMENT_CLASS {
                    Vec::new()
                } else {
                    vec![o.id]
                }
            })
            .collect();
        if zoom && !shown.is_empty() {
            self.zoom_to_harness(&shown)?;
        }
        self.selection3d = shown;
        Ok(())
    }

    /// The tasks the active filter shows.
    fn shown_harness_tasks(&self) -> Vec<&Object> {
        let (Ok(doc), Some(document)) = (self.project_doc(), self.open_harness_document_id())
        else {
            return Vec::new();
        };
        let mut all = tk::tasks(doc, document);
        all.retain(|t| tk::shown(doc, document, t));
        all
    }

    /// Resolve all tasks (HWS-037): every listed one that resolves by itself.
    pub fn resolve_all_harness_tasks(&mut self) -> Result<(), String> {
        let open = |t: &&Object| tk::automatic(t) && !tk::is_resolved(t);
        let all: Vec<ObjectId> = self
            .shown_harness_tasks()
            .into_iter()
            .filter(open)
            .map(|t| t.id)
            .collect();
        self.resolve_harness_tasks(&all)
    }

    /// Resolve selected tasks (HWS-037): the ticked ones, when all of them resolve by
    /// themselves.
    pub fn resolve_ticked_harness_tasks(&mut self) -> Result<(), String> {
        let ticked = self.harness_tasks.ticked.clone();
        if !tk::can_resolve_selected(self.project_doc()?, &ticked) {
            return Err("Tick only tasks that resolve by themselves".into());
        }
        self.resolve_harness_tasks(&ticked)
    }
}

/// The Tasks panel (HWS-037) of the open 3D document.
pub fn show(state: &mut AppState, ui: &mut egui::Ui) {
    let i = state.i18n.clone();
    if state.open_harness_document_id().is_none() {
        ui.label(i.tr("Open a workspace or workdesk"));
        return;
    }
    let mut p = std::mem::take(&mut state.harness_tasks);
    let mut asks: Vec<Ask> = Vec::new();
    header(state, ui, &i, &mut p, &mut asks);
    if let Some(m) = &p.message {
        ui.colored_label(ui.visuals().error_fg_color, m);
    }
    ui.separator();
    if p.manager {
        manager(state, ui, &i, &mut p, &mut asks);
        ui.separator();
    }
    egui::ScrollArea::vertical()
        .auto_shrink(false)
        .show(ui, |ui| list(state, ui, &i, &mut p, &mut asks));
    state.harness_tasks = p;
    // A message stands until the next command.
    if !asks.is_empty() {
        state.harness_tasks.message = None;
    }
    for a in asks {
        if let Err(e) = a(state) {
            state.harness_tasks.message = Some(e);
        }
    }
}

fn header(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    p: &mut Panel,
    asks: &mut Vec<Ask>,
) {
    let (Ok(doc), Some(document)) = (state.project_doc(), state.open_harness_document_id()) else {
        return;
    };
    let filters = tk::filters(doc, document);
    let active = tk::active_filter(doc, document).map(|f| f.name);
    ui.horizontal_wrapped(|ui| {
        if ui.button(i.tr("Perform task processing")).clicked() {
            asks.push(Box::new(|s: &mut AppState| {
                s.process_harness_tasks().map(drop)
            }));
        }
        egui::ComboBox::from_id_salt("harness_task_filter")
            .selected_text(active.as_deref().unwrap_or(i.tr("All tasks")))
            .show_ui(ui, |ui| {
                let all = (None, i.tr("All tasks"));
                let named = filters
                    .iter()
                    .map(|f| (Some(f.name.as_str()), f.name.as_str()));
                for (name, label) in std::iter::once(all).chain(named) {
                    if ui
                        .selectable_label(active.as_deref() == name, label)
                        .clicked()
                    {
                        let (all, name) = (filters.clone(), name.unwrap_or_default().to_string());
                        asks.push(Box::new(move |s: &mut AppState| {
                            s.set_harness_task_filters(&all, &name)
                        }));
                    }
                }
            })
            .response
            .accessible_name(i.tr("Filter"));
        ui.toggle_value(&mut p.manager, i.tr("Task manager"));
    });
    ui.horizontal_wrapped(|ui| commands(state, ui, i, p, asks));
    ui.horizontal(|ui| {
        ui.add(crate::widgets::text_field(&mut p.user_text, 160.0))
            .accessible_name(i.tr("User task"));
        if crate::widgets::add_button(ui, i.tr("Add user task"), true) {
            let t = std::mem::take(&mut p.user_text);
            asks.push(Box::new(move |s: &mut AppState| {
                s.add_harness_user_task(&t).map(drop)
            }));
        }
    });
}

/// Resolve all and Resolve selected, in the panel's header and a task's context menu. `true`
/// when one was chosen.
fn commands(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    p: &Panel,
    asks: &mut Vec<Ask>,
) -> bool {
    let shown = state.shown_harness_tasks();
    let any = shown
        .iter()
        .any(|t| tk::automatic(t) && !tk::is_resolved(t));
    let ticked = state
        .project_doc()
        .is_ok_and(|doc| tk::can_resolve_selected(doc, &p.ticked));
    let mut chosen = false;
    let all = egui::Button::new(i.tr("Resolve all tasks"));
    if ui.add_enabled(any, all).clicked() {
        asks.push(Box::new(AppState::resolve_all_harness_tasks));
        chosen = true;
    }
    let selected = egui::Button::new(i.tr("Resolve selected tasks"));
    if ui.add_enabled(ticked, selected).clicked() {
        asks.push(Box::new(AppState::resolve_ticked_harness_tasks));
        chosen = true;
    }
    chosen
}

fn list(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    p: &mut Panel,
    asks: &mut Vec<Ask>,
) {
    let shown = state.shown_harness_tasks();
    p.ticked.retain(|t| shown.iter().any(|s| s.id == *t));
    for t in &shown {
        let id = t.id;
        let resolve: Ask = Box::new(move |s: &mut AppState| s.resolve_harness_task(id));
        let resolved = tk::is_resolved(t);
        let by_itself = tk::automatic(t) && !resolved;
        let resolves = by_itself || WITH_THE_USER.contains(&t.text(tk::TYPE_KEY));
        ui.horizontal_wrapped(|ui| {
            let mut on = p.ticked.contains(&id);
            if ui
                .checkbox(&mut on, "")
                .on_hover_text(i.tr("Select the task"))
                .changed()
            {
                if on {
                    p.ticked.push(id);
                } else {
                    p.ticked.retain(|x| *x != id);
                }
            }
            if resolves {
                let mut label = egui::RichText::new(i.tr("Resolve task"));
                if by_itself {
                    label = label.color(ui.visuals().hyperlink_color);
                }
                if ui.small_button(label).clicked() {
                    asks.push(resolve);
                }
            }
            let text = tk::text_with(t, &|l| i.tr(l).to_string());
            let mut text = egui::RichText::new(text);
            if resolved {
                text = text.strikethrough().color(ui.visuals().weak_text_color());
            }
            let row = ui
                .add(egui::Label::new(text).sense(egui::Sense::click()))
                .on_hover_text(i.tr("Double-click to zoom to it"));
            let zoom = row.double_clicked();
            if row.clicked() || zoom {
                asks.push(Box::new(move |s: &mut AppState| {
                    s.show_harness_task(id, zoom)
                }));
            }
            row.context_menu(|ui| {
                let one: [(&str, bool, Ask); 3] = [
                    (
                        "Resolve task",
                        resolves,
                        Box::new(move |s| s.resolve_harness_task(id)),
                    ),
                    (
                        "Show",
                        true,
                        Box::new(move |s| s.show_harness_task(id, false)),
                    ),
                    (
                        "Zoom to",
                        true,
                        Box::new(move |s| s.show_harness_task(id, true)),
                    ),
                ];
                for (label, on, ask) in one {
                    if ui.add_enabled(on, egui::Button::new(i.tr(label))).clicked() {
                        asks.push(ask);
                        ui.close();
                    }
                }
                ui.separator();
                if commands(state, ui, i, p, asks) {
                    ui.close();
                }
            });
        });
    }
}

/// The task manager (HWS-037): filter configurations by ticked task types.
fn manager(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    p: &mut Panel,
    asks: &mut Vec<Ask>,
) {
    let (Ok(doc), Some(document)) = (state.project_doc(), state.open_harness_document_id()) else {
        return;
    };
    let filters = tk::filters(doc, document);
    let active = tk::active_filter(doc, document).map_or(String::new(), |f| f.name);
    ui.horizontal(|ui| {
        let label = ui.label(i.tr("Name"));
        ui.add(crate::widgets::text_field(&mut p.edit.name, 160.0))
            .labelled_by(label.id);
    });
    egui::ScrollArea::vertical()
        .id_salt("harness_task_types")
        .max_height(220.0)
        .show(ui, |ui| {
            for (key, name) in tk::choices() {
                let mut on = p.edit.types.iter().any(|k| k == key);
                if ui.checkbox(&mut on, i.tr(name)).changed() {
                    if on {
                        p.edit.types.push(key.to_string());
                    } else {
                        p.edit.types.retain(|k| k != key);
                    }
                }
            }
        });
    ui.horizontal_wrapped(|ui| {
        let named: Vec<Filter> = filters
            .iter()
            .filter(|f| f.name != p.edit.name)
            .cloned()
            .collect();
        if ui.button(i.tr("Save filter")).clicked() {
            let (mut all, active) = (named.clone(), active.clone());
            all.push(p.edit.clone());
            asks.push(Box::new(move |s: &mut AppState| {
                s.set_harness_task_filters(&all, &active)
            }));
        }
        if ui.button(i.tr("Delete filter")).clicked() {
            let active = if active == p.edit.name {
                String::new()
            } else {
                active.clone()
            };
            asks.push(Box::new(move |s: &mut AppState| {
                s.set_harness_task_filters(&named, &active)
            }));
        }
        if ui.button(i.tr("Export…")).clicked() {
            asks.push(Box::new(|s: &mut AppState| {
                let file = format!("tasks.{}", tk::FILTER_EXTENSION);
                let dir = s.projects_dir.clone();
                match s.picker.save_file(&dir, &file, FileKind::TaskFilters) {
                    Some(f) => s.export_harness_task_filters(&f),
                    None => Ok(()),
                }
            }));
        }
        if ui.button(i.tr("Import…")).clicked() {
            asks.push(Box::new(|s: &mut AppState| {
                let dir = s.projects_dir.clone();
                match s.picker.open_file(&dir, FileKind::TaskFilters) {
                    Some(f) => s.import_harness_task_filters(&f),
                    None => Ok(()),
                }
            }));
        }
    });
    ui.horizontal_wrapped(|ui| {
        for f in &filters {
            if ui.small_button(&f.name).clicked() {
                p.edit = f.clone();
            }
        }
    });
}

pub fn register(r: &mut seized_core::action::ActionRegistry<AppState>) {
    use seized_core::action::{ActionDef, ActionError, Effect, KeyScope};
    r.register(
        ActionDef::new(
            "harness.tasks",
            "Tasks",
            "Open the tasks list, which says what is wrong or missing in the open harness document",
        )
        .scope(KeyScope::Harness3d)
        .ui_only(),
        |s: &mut AppState, _| {
            crate::dock::toggle_panel(&mut s.dock, &mut s.flyouts, crate::dock::Tab::HarnessTasks);
            Ok(())
        },
    );
    type Run = fn(&mut AppState) -> Result<(), String>;
    let commands: [(&str, &str, &str, Run); 3] = [
        (
            "harness.task_processing",
            "Perform task processing",
            "Check the open harness document and list the tasks",
            |s| s.process_harness_tasks().map(drop),
        ),
        (
            "harness.resolve_all_tasks",
            "Resolve all tasks",
            "Resolve every listed task that needs no decision",
            AppState::resolve_all_harness_tasks,
        ),
        (
            "harness.resolve_selected_tasks",
            "Resolve selected tasks",
            "Resolve the ticked tasks",
            AppState::resolve_ticked_harness_tasks,
        ),
    ];
    for (id, name, description, run) in commands {
        r.register(
            ActionDef::new(id, name, description)
                .scope(KeyScope::Harness3d)
                .effect(Effect::Edit),
            move |s: &mut AppState, _| run(s).map_err(ActionError::Failed),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::harness_paths::PathKind;
    use seized_core::harness_project as hpj;

    /// The open workspace of a new harness project.
    fn workspace(s: &mut AppState, dir: &Path) -> ObjectId {
        let variants = ["A".to_string()];
        let flavour = hpj::Flavour::Harness;
        s.create_harness_project(&dir.join("work"), "Car", &variants, None, flavour)
            .unwrap();
        let doc = &s.session().unwrap().doc;
        let v = hpj::variants(doc)[0].id;
        let ws = hpj::documents(doc, v, hpj::DocKind::Workspace)[0].id;
        s.open_harness_document(ws).unwrap();
        ws
    }

    #[test]
    fn tasks_processed_resolved_and_filtered_from_the_app() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let ws = workspace(&mut s, tmp.path());
        s.start_harness_path(PathKind::Bundle).unwrap();
        for p in [[0.0; 3], [100.0, 0.0, 0.0]] {
            s.harness_path_point(p).unwrap();
        }
        let b = s.finish_harness_path(None).unwrap();
        assert_eq!(s.process_harness_tasks().unwrap(), 1);
        s.add_harness_user_task("Check the routing").unwrap();
        let doc = &s.session().unwrap().doc;
        let ids: Vec<ObjectId> = tk::tasks(doc, ws).iter().map(|t| t.id).collect();
        assert!(tk::can_resolve_selected(doc, &ids));
        s.resolve_harness_tasks(&ids).unwrap();
        let doc = &s.session().unwrap().doc;
        assert!(doc.get(b).is_none());
        // The user task stays, resolved.
        assert_eq!(tk::tasks(doc, ws).len(), 1);
        let f = Filter {
            name: "Bundles".into(),
            types: vec!["empty_bundle".into()],
        };
        s.set_harness_task_filters(&[f], "Bundles").unwrap();
        let file = tmp.path().join("t.sstf");
        s.export_harness_task_filters(&file).unwrap();
        s.set_harness_task_filters(&[], "").unwrap();
        s.import_harness_task_filters(&file).unwrap();
        let doc = &s.session().unwrap().doc;
        assert_eq!(tk::filters(doc, ws).len(), 1);
    }

    #[test]
    fn a_task_shows_its_object_and_begins_what_the_user_does_for_it() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let ws = workspace(&mut s, tmp.path());
        // A model whose file changes after it was imported.
        let file = tmp.path().join("box.stl");
        let stl = |x: f64| {
            format!(
                "solid a\nfacet normal 0 0 1\nouter loop\nvertex 0 0 0\nvertex {x} 0 0\n\
                 vertex 0 {x} 0\nendloop\nendfacet\nendsolid a\n"
            )
        };
        std::fs::write(&file, stl(10.0)).unwrap();
        let m = s.import_harness_model(ws, &file).unwrap();
        assert_eq!(s.process_harness_tasks().unwrap(), 0);
        std::fs::write(&file, stl(30.0)).unwrap();
        assert_eq!(s.process_harness_tasks().unwrap(), 1);
        let task = |s: &AppState| tk::tasks(&s.session().unwrap().doc, ws)[0].id;
        s.selection3d.clear();
        let t = task(&s);
        s.show_harness_task(t, true).unwrap();
        assert_eq!(s.selection3d, [m]);
        s.resolve_harness_task(t).unwrap();
        assert_eq!(s.process_harness_tasks().unwrap(), 0);
        let doc = &s.session().unwrap().doc;
        let (_, hi) = s.harness_bounds(doc, doc.get(m).unwrap());
        assert!((hi.x - 30.0).abs() < 1e-6, "{hi:?}");
        // Ticking a task that needs the user takes Resolve selected away.
        std::fs::write(&file, stl(20.0)).unwrap();
        s.process_harness_tasks().unwrap();
        s.add_harness_user_task("Look").unwrap();
        let doc = &s.session().unwrap().doc;
        s.harness_tasks.ticked = tk::tasks(doc, ws).iter().map(|t| t.id).collect();
        assert!(s.resolve_ticked_harness_tasks().is_err());
        s.resolve_all_harness_tasks().unwrap();
        let doc = &s.session().unwrap().doc;
        let done = tk::tasks(doc, ws)
            .iter()
            .filter(|t| tk::is_resolved(t))
            .count();
        assert_eq!((tk::tasks(doc, ws).len(), done), (2, 1));
    }
}
