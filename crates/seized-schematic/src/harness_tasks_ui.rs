//! The Tasks panel (T10.54, ADR-0162; spec HWS-037, HWS-038), a section of the document
//! panel: Perform task processing; the tasks the active filter shows, each with Resolve
//! task when it resolves by itself (in the accent colour) or Show (selecting its object)
//! when it needs the user; Resolve all, and Resolve selected only while every ticked task
//! resolves by itself; user tasks (resolved ones greyed and struck through); and the task
//! manager: filter configurations by ticked task types, added, deleted, exported and
//! imported.

use std::path::Path;

use eframe::egui;
use seized_core::harness_tasks::{self as tk, Filter, Resolution};
use seized_core::object::ObjectId;
use seized_core::value::Value;

use crate::harness_library_ui::Ask;
use crate::picker::FileKind;
use crate::state::AppState;

impl AppState {
    /// Perform task processing (HWS-037) on the open 3D document.
    pub fn process_harness_tasks(&mut self) -> Result<usize, String> {
        let document = self.required_harness_document()?;
        let cs = {
            let doc = self.project_doc()?;
            tk::process(&tk::Context {
                doc,
                document,
                load: &|h| self.model_by_hash(h),
            })
        };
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
}

/// The section's state between frames.
#[derive(Debug, Clone, Default)]
struct Panel {
    ticked: Vec<ObjectId>,
    user_text: String,
    manager: bool,
    edit: Filter,
}

/// The document panel's Tasks section.
pub fn section(state: &AppState, ui: &mut egui::Ui, i: &crate::i18n::I18n, asks: &mut Vec<Ask>) {
    let Ok(doc) = state.project_doc() else { return };
    let Some(document) = state.open_harness_document_id() else {
        return;
    };
    let salt = egui::Id::unique("harness_tasks_panel");
    let mut p: Panel = ui.data_mut(|x| x.get_temp(salt)).unwrap_or_default();
    egui::CollapsingHeader::new(i.tr("Tasks"))
        .id_salt("harness_tasks_section")
        .show(ui, |ui| {
            let filters = tk::filters(doc, document);
            let active = tk::active_filter(doc, document).map(|f| f.name);
            ui.horizontal(|ui| {
                if ui.button(i.tr("Perform task processing")).clicked() {
                    asks.push(Box::new(|s: &mut AppState| {
                        s.process_harness_tasks().map(drop)
                    }));
                }
                egui::ComboBox::from_id_salt("harness_task_filter")
                    .selected_text(
                        active
                            .clone()
                            .unwrap_or_else(|| i.tr("All tasks").to_string()),
                    )
                    .show_ui(ui, |ui| {
                        let mut choice: Option<String> = None;
                        if ui
                            .selectable_label(active.is_none(), i.tr("All tasks"))
                            .clicked()
                        {
                            choice = Some(String::new());
                        }
                        for f in &filters {
                            if ui
                                .selectable_label(active.as_deref() == Some(&f.name), &f.name)
                                .clicked()
                            {
                                choice = Some(f.name.clone());
                            }
                        }
                        if let Some(c) = choice {
                            let all = filters.clone();
                            asks.push(Box::new(move |s: &mut AppState| {
                                s.set_harness_task_filters(&all, &c)
                            }));
                        }
                    })
                    .response
                    .accessible_name(i.tr("Filter"));
                ui.toggle_value(&mut p.manager, i.tr("Task manager"));
            });
            let shown: Vec<&seized_core::object::Object> = tk::tasks(doc, document)
                .into_iter()
                .filter(|t| tk::shown(doc, document, t))
                .collect();
            p.ticked.retain(|t| shown.iter().any(|s| s.id == *t));
            for t in &shown {
                let id = t.id;
                ui.horizontal(|ui| {
                    let mut on = p.ticked.contains(&id);
                    if ui.checkbox(&mut on, "").changed() {
                        if on {
                            p.ticked.push(id);
                        } else {
                            p.ticked.retain(|x| *x != id);
                        }
                    }
                    let mut text = egui::RichText::new(tk::text_with(t, &|l| i.tr(l).to_string()));
                    if tk::is_resolved(t) {
                        text = text.strikethrough().color(ui.visuals().weak_text_color());
                    }
                    ui.label(text);
                    let resolution = tk::task_type(t.text(tk::TYPE_KEY)).map(|ty| ty.resolution);
                    if tk::automatic(t) && !tk::is_resolved(t) {
                        let b = egui::Button::new(
                            egui::RichText::new(i.tr("Resolve task"))
                                .color(ui.visuals().hyperlink_color),
                        );
                        if ui.add(b).clicked() {
                            asks.push(Box::new(move |s: &mut AppState| {
                                s.resolve_harness_tasks(&[id])
                            }));
                        }
                    } else if t.text(tk::TYPE_KEY) == "missing_object" {
                        // HPRJ-044: placed from the library, else the navigator opens.
                        let args: Vec<String> =
                            t.text(tk::ARGS_KEY).lines().map(str::to_string).collect();
                        if let [name, part] = &args[..]
                            && ui.small_button(i.tr("Resolve task")).clicked()
                        {
                            let (name, part) = (name.clone(), part.trim_matches('-').to_string());
                            asks.push(Box::new(move |s: &mut AppState| {
                                s.resolve_harness_name(&name, &part, false).map(drop)
                            }));
                        }
                    } else if resolution == Some(Resolution::Interactive)
                        && let Some(o) = tk::object(t)
                        && ui.small_button(i.tr("Show")).clicked()
                    {
                        asks.push(Box::new(move |s: &mut AppState| {
                            s.selection3d = vec![o];
                            Ok(())
                        }));
                    }
                });
            }
            ui.horizontal(|ui| {
                let all: Vec<ObjectId> = shown
                    .iter()
                    .filter(|t| tk::automatic(t))
                    .map(|t| t.id)
                    .collect();
                if ui
                    .add_enabled(
                        !all.is_empty(),
                        egui::Button::new(i.tr("Resolve all tasks")),
                    )
                    .clicked()
                {
                    asks.push(Box::new(move |s: &mut AppState| {
                        s.resolve_harness_tasks(&all)
                    }));
                }
                let sel = p.ticked.clone();
                if ui
                    .add_enabled(
                        tk::can_resolve_selected(doc, &sel),
                        egui::Button::new(i.tr("Resolve selected tasks")),
                    )
                    .clicked()
                {
                    asks.push(Box::new(move |s: &mut AppState| {
                        s.resolve_harness_tasks(&sel)
                    }));
                }
            });
            ui.horizontal(|ui| {
                ui.text_edit_singleline(&mut p.user_text);
                if ui.button(i.tr("Add user task")).clicked() {
                    let t = std::mem::take(&mut p.user_text);
                    asks.push(Box::new(move |s: &mut AppState| {
                        s.add_harness_user_task(&t).map(drop)
                    }));
                }
            });
            if p.manager {
                ui.separator();
                ui.horizontal(|ui| {
                    ui.label(i.tr("Name"));
                    ui.text_edit_singleline(&mut p.edit.name);
                });
                for ty in tk::types() {
                    let mut on = p.edit.types.iter().any(|k| k == ty.key);
                    if ui.checkbox(&mut on, i.tr(ty.key)).changed() {
                        if on {
                            p.edit.types.push(ty.key.to_string());
                        } else {
                            p.edit.types.retain(|k| k != ty.key);
                        }
                    }
                }
                ui.horizontal(|ui| {
                    if ui.button(i.tr("Save filter")).clicked() {
                        let mut all = filters.clone();
                        let f = p.edit.clone();
                        all.retain(|g| g.name != f.name);
                        all.push(f);
                        let a = active.clone().unwrap_or_default();
                        asks.push(Box::new(move |s: &mut AppState| {
                            s.set_harness_task_filters(&all, &a)
                        }));
                    }
                    if ui.button(i.tr("Delete filter")).clicked() {
                        let mut all = filters.clone();
                        let name = p.edit.name.clone();
                        all.retain(|g| g.name != name);
                        let a = active.clone().filter(|a| *a != name).unwrap_or_default();
                        asks.push(Box::new(move |s: &mut AppState| {
                            s.set_harness_task_filters(&all, &a)
                        }));
                    }
                    if ui.button(i.tr("Export…")).clicked() {
                        asks.push(Box::new(|s: &mut AppState| {
                            let file = format!("tasks.{}", tk::FILTER_EXTENSION);
                            match s.picker.save_file(
                                &s.projects_dir.clone(),
                                &file,
                                FileKind::TaskFilters,
                            ) {
                                Some(f) => s.export_harness_task_filters(&f),
                                None => Ok(()),
                            }
                        }));
                    }
                    if ui.button(i.tr("Import…")).clicked() {
                        asks.push(Box::new(|s: &mut AppState| {
                            match s
                                .picker
                                .open_file(&s.projects_dir.clone(), FileKind::TaskFilters)
                            {
                                Some(f) => s.import_harness_task_filters(&f),
                                None => Ok(()),
                            }
                        }));
                    }
                });
                for f in &filters {
                    if ui.small_button(&f.name).clicked() {
                        p.edit = f.clone();
                    }
                }
            }
        });
    ui.data_mut(|x| x.insert_temp(salt, p));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::harness_paths::PathKind;
    use seized_core::harness_project as hpj;

    #[test]
    fn tasks_processed_resolved_and_filtered_from_the_app() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_harness_project(
            &tmp.path().join("work"),
            "Car",
            &["A".to_string()],
            None,
            hpj::Flavour::Harness,
        )
        .unwrap();
        let doc = &s.session().unwrap().doc;
        let v = hpj::variants(doc)[0].id;
        let ws = hpj::documents(doc, v, hpj::DocKind::Workspace)[0].id;
        s.open_harness_document(ws).unwrap();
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
}
