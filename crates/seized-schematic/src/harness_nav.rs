//! The wire harness navigator (T7.21, ADR-0111; spec CAB-070, CAB-071, CAB-075): wire
//! harnesses and cable units with their definitions and components, new definitions,
//! renaming with the components, deleting and placing definitions.

use eframe::egui;
use seized_core::action::ActionRegistry;
use seized_core::format::Choice;
use seized_core::harness::{self, Kind};
use seized_core::object::ObjectId;

use seized_core::harness_exchange as hx;

use crate::state::AppState;

/// The New definition dialog (CAB-075).
#[derive(Debug, Clone, PartialEq)]
pub struct NewDefinition {
    pub kind: Kind,
    pub name: String,
    pub dt: String,
}

/// The Rename dialog (CAB-075).
#[derive(Debug, Clone, PartialEq)]
pub struct Rename {
    pub kind: Kind,
    pub old: String,
    pub new: String,
}

/// The navigator's state.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct HarnessNav {
    pub selected: Option<ObjectId>,
    pub new: Option<NewDefinition>,
    pub rename: Option<Rename>,
    /// Definitions asked to be deleted, awaiting the prompt's answer.
    pub delete: Option<Vec<ObjectId>>,
    /// The Synchronize wire harness data dialog (CAB-073).
    pub sync: Option<SyncDialog>,
    /// The export dialog (CAB-074).
    pub export: Option<ExportDialog>,
}

/// The Synchronize wire harness data dialog (CAB-073).
#[derive(Debug, Clone, PartialEq)]
pub struct SyncDialog {
    pub rows: Vec<hx::Row>,
    pub functions_tab: bool,
    /// Shown statuses; none: all.
    pub status: Option<seized_core::sync::Status>,
    /// Only the full DT, status, action and changed columns.
    pub relevant_only: bool,
}

/// The export dialog (CAB-074).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ExportDialog {
    pub definitions: Vec<ObjectId>,
    pub entire: bool,
    pub file: String,
    /// The file exists: supplement (true) or overwrite (false) once asked.
    pub asked: bool,
}

/// What an export did, or that it asks first (CAB-074).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportOutcome {
    Written,
    /// The file exists: supplement or overwrite.
    Ask,
}

impl AppState {
    fn harness_step(
        &mut self,
        label: &str,
        changes: Vec<seized_core::command::Change>,
    ) -> Result<(), String> {
        if changes.is_empty() {
            return Ok(());
        }
        if !self.can_edit() {
            return Err("the project is open read-only".into());
        }
        let label = self.i18n.tr(label).to_string();
        let p = self.project.as_mut().ok_or("no project is open")?;
        p.session.commit(&label, changes).map_err(|e| e.to_string())
    }

    /// CAB-075 New: an unplaced definition.
    pub fn new_harness_definition(&mut self, d: &NewDefinition) -> Result<ObjectId, String> {
        if d.name.trim().is_empty() {
            return Err("Enter the name".into());
        }
        let doc = &self.session().ok_or("no project is open")?.doc;
        let (id, changes) =
            harness::new_definition(doc, d.kind, &d.name, &d.dt, &self.completion())?;
        self.harness_step("New wire harness definition", changes)?;
        Ok(id)
    }

    /// CAB-075 Rename: the harness or unit and its components.
    pub fn rename_harness(&mut self, r: &Rename) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let changes = harness::rename(doc, r.kind, &r.old, &r.new)?;
        self.harness_step("Rename wire harness", changes)
    }

    /// CAB-071: definition `id` placed on the page in focus at its lower left.
    pub fn place_harness_definition(&mut self, id: ObjectId) -> Result<(), String> {
        let page = self
            .element_selection
            .page
            .or_else(|| crate::dock::page_tabs(&self.dock).first().copied())
            .ok_or("Open the page to place it on")?;
        let doc = &self.session().ok_or("no project is open")?.doc;
        let changes = harness::place(doc, id, page, seized_geom::Point::new(20.0, 20.0))?;
        self.harness_step("Place wire harness definition", changes)
    }

    /// CAB-072: the synchronisation of exchange file `path` with the project.
    pub fn open_harness_import(&mut self, path: &std::path::Path) -> Result<usize, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let file = hx::File::read(&text)?;
        let doc = &self.session().ok_or("no project is open")?.doc;
        let rows = hx::compare(
            doc,
            &file,
            &self.completion(),
            &self.display_format(),
            hx::Scope::Harnesses,
        );
        let n = rows.len();
        self.harness_nav.sync = Some(SyncDialog {
            rows,
            functions_tab: false,
            status: None,
            relevant_only: false,
        });
        Ok(n)
    }

    /// OK of the synchronisation (CAB-072): every row's action, whatever is shown.
    pub fn apply_harness_sync(&mut self) -> Result<(), String> {
        let d = self
            .harness_nav
            .sync
            .clone()
            .ok_or("The dialog is not open")?;
        let s = self.session().ok_or("no project is open")?;
        let changes = hx::apply(
            &s.doc,
            &d.rows,
            &self.completion(),
            &s.connections,
            &self.lang,
        )?;
        self.harness_step("Import wire harness data", changes)?;
        self.harness_nav.sync = None;
        Ok(())
    }

    /// CAB-074: export with `d`; an existing file asks first unless `supplement` answers.
    pub fn export_harness(
        &mut self,
        d: &ExportDialog,
        supplement: Option<bool>,
    ) -> Result<ExportOutcome, String> {
        let path = std::path::Path::new(d.file.trim());
        if d.file.trim().is_empty() {
            return Err("Enter the file".into());
        }
        let exists = path.exists();
        if exists && supplement.is_none() {
            return Ok(ExportOutcome::Ask);
        }
        let doc = &self.session().ok_or("no project is open")?.doc;
        let name = self.project.as_ref().map(|p| p.name()).unwrap_or_default();
        let mut file = hx::export(
            doc,
            &d.definitions,
            d.entire,
            &name,
            &self.completion(),
            &self.display_format(),
        );
        if exists && supplement == Some(true) {
            let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
            let mut old = hx::File::read(&text)?;
            old.supplement(file);
            file = old;
        }
        std::fs::write(path, file.write()).map_err(|e| format!("{}: {e}", path.display()))?;
        Ok(ExportOutcome::Written)
    }

    /// CAB-075 Delete: definitions with their placements.
    pub fn delete_harness_definitions(&mut self, ids: &[ObjectId]) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let changes: Vec<_> = ids
            .iter()
            .filter(|id| {
                doc.get(**id)
                    .is_some_and(|o| harness::definition_kind(o).is_some())
            })
            .map(|id| seized_core::command::Change::Remove(*id))
            .collect();
        self.harness_step("Delete wire harness definition", changes)
    }
}

/// What a click asks for.
enum Ask {
    Import,
    Export,
    Select(ObjectId),
    New(Kind),
    Rename(Kind, String),
    Delete(Vec<ObjectId>),
    Place(ObjectId),
    GoTo(ObjectId),
    Properties(ObjectId),
}

/// The navigator panel (CAB-075).
pub fn show(state: &mut AppState, ui: &mut egui::Ui) {
    let i = state.i18n.clone();
    let Some(s) = state.session() else {
        ui.label(i.tr("No project is open."));
        return;
    };
    let doc = &s.doc;
    let c = state.completion();
    let all = harness::harnesses(doc);
    let selected = state.harness_nav.selected;
    let mut ask: Option<Ask> = None;
    ui.horizontal(|ui| {
        for k in Kind::ALL {
            if ui
                .button(format!("{} {}…", i.tr("New"), i.tr(k.name())))
                .clicked()
            {
                ask = Some(Ask::New(*k));
            }
        }
        if ui.button(i.tr("Import…")).clicked() {
            ask = Some(Ask::Import);
        }
        if ui.button(i.tr("Export…")).clicked() {
            ask = Some(Ask::Export);
        }
    });
    egui::ScrollArea::vertical().show(ui, |ui| {
        for h in &all {
            let title = format!("{}: {}", i.tr(h.kind.name()), h.name);
            let r = egui::CollapsingHeader::new(title)
                .id_salt(("harness", h.kind.code(), &h.name))
                .default_open(true)
                .show(ui, |ui| {
                    let row =
                        |ui: &mut egui::Ui, id: ObjectId, text: String, ask: &mut Option<Ask>| {
                            let r = ui.selectable_label(selected == Some(id), text);
                            if r.clicked() {
                                *ask = Some(Ask::Select(id));
                            }
                            if r.double_clicked() {
                                *ask = Some(Ask::GoTo(id));
                            }
                            let definition =
                                doc.get(id).and_then(harness::definition_kind).is_some();
                            r.context_menu(|ui| {
                                if definition && ui.button(i.tr("Place")).clicked() {
                                    *ask = Some(Ask::Place(id));
                                    ui.close();
                                }
                                if definition && ui.button(i.tr("Delete")).clicked() {
                                    *ask = Some(Ask::Delete(vec![id]));
                                    ui.close();
                                }
                                if ui.button(i.tr("Go to (graphic)")).clicked() {
                                    *ask = Some(Ask::GoTo(id));
                                    ui.close();
                                }
                                if ui.button(i.tr("Properties")).clicked() {
                                    *ask = Some(Ask::Properties(id));
                                    ui.close();
                                }
                            });
                        };
                    for id in &h.definitions {
                        let Some(o) = doc.get(*id) else { continue };
                        let placed = seized_core::function::Function(o).is_placed(doc);
                        let dt = seized_core::device_tag::shown(doc, o, &c);
                        let text = if placed { dt } else { format!("({dt})") };
                        row(ui, *id, text, &mut ask);
                    }
                    // Components by the category of their function definition.
                    let mut groups: std::collections::BTreeMap<String, Vec<ObjectId>> =
                        Default::default();
                    for id in &h.components {
                        let Some(o) = doc.get(*id) else { continue };
                        let group = if o.class == seized_core::connection::CLASS {
                            i.tr("Connections").to_string()
                        } else {
                            seized_core::function::Function(o)
                                .definition()
                                .map(|d| d.path[2].clone())
                                .unwrap_or_default()
                        };
                        groups.entry(group).or_default().push(*id);
                    }
                    for (group, ids) in groups {
                        ui.collapsing(group, |ui| {
                            for id in ids {
                                let Some(o) = doc.get(id) else { continue };
                                let text = match seized_core::connection::ConnectionRef::of(o) {
                                    Some(k) => {
                                        let end = |e: Option<seized_core::connection::End>| {
                                            e.and_then(|e| doc.get(e.function))
                                                .map(|f| seized_core::device_tag::shown(doc, f, &c))
                                                .unwrap_or_default()
                                        };
                                        format!("{} -> {}", end(k.source()), end(k.target()))
                                    }
                                    None => seized_core::device_tag::shown(doc, o, &c),
                                };
                                row(ui, id, text, &mut ask);
                            }
                        });
                    }
                });
            r.header_response.context_menu(|ui| {
                if ui.button(i.tr("Rename…")).clicked() {
                    ask = Some(Ask::Rename(h.kind, h.name.clone()));
                    ui.close();
                }
            });
        }
    });
    match ask {
        Some(Ask::Import) => {
            if let Some(f) = state.picker.open_file(
                &state.projects_dir,
                crate::picker::FileKind::HarnessExchange,
            ) && let Err(e) = state.open_harness_import(&f)
            {
                state.status = e;
            }
        }
        Some(Ask::Export) => {
            let definitions = state
                .harness_nav
                .selected
                .into_iter()
                .filter(|id| {
                    state
                        .session()
                        .and_then(|s| s.doc.get(*id))
                        .and_then(harness::definition_kind)
                        .is_some()
                })
                .collect();
            state.harness_nav.export = Some(ExportDialog {
                definitions,
                ..Default::default()
            });
        }
        Some(Ask::Select(id)) => state.harness_nav.selected = Some(id),
        Some(Ask::New(kind)) => {
            state.harness_nav.new = Some(NewDefinition {
                kind,
                name: String::new(),
                dt: String::new(),
            });
        }
        Some(Ask::Rename(kind, old)) => {
            state.harness_nav.rename = Some(Rename {
                kind,
                new: old.clone(),
                old,
            });
        }
        Some(Ask::Delete(ids)) => state.harness_nav.delete = Some(ids),
        Some(Ask::Place(id)) => {
            if let Err(e) = state.place_harness_definition(id) {
                state.status = e;
            }
        }
        Some(Ask::GoTo(id)) => {
            if let Err(e) = state.go_to_function(id) {
                state.status = e;
            }
        }
        Some(Ask::Properties(id)) => state.open_properties(id, false),
        None => {}
    }
}

fn status_name(s: seized_core::sync::Status) -> &'static str {
    match s {
        seized_core::sync::Status::New => "New",
        seized_core::sync::Status::Identical => "Identical",
        seized_core::sync::Status::Changed => "Changed",
        seized_core::sync::Status::Invalid => "Invalid",
        seized_core::sync::Status::Deleted => "Deleted",
    }
}

fn action_name(a: seized_core::sync::Action) -> &'static str {
    match a {
        seized_core::sync::Action::None => "None",
        seized_core::sync::Action::Import => "Import",
        seized_core::sync::Action::Change => "Change",
        seized_core::sync::Action::Delete => "Delete",
    }
}

/// The synchronisation (CAB-073) and export (CAB-074) windows.
fn exchange_windows(state: &mut AppState, ctx: &egui::Context) {
    let i = state.i18n.clone();
    if let Some(mut d) = state.harness_nav.sync.take() {
        let (mut ok, mut cancel) = (false, false);
        egui::Window::new(i.tr("Synchronize wire harness data"))
            .default_width(760.0)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut d.functions_tab, true, i.tr("Functions"));
                    ui.selectable_value(&mut d.functions_tab, false, i.tr("Connections"));
                    let shown = d.status.map_or_else(
                        || i.tr("All").to_string(),
                        |s| i.tr(status_name(s)).to_string(),
                    );
                    egui::ComboBox::from_label(i.tr("Status"))
                        .selected_text(shown)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut d.status, None, i.tr("All"));
                            for s in [
                                seized_core::sync::Status::Changed,
                                seized_core::sync::Status::Deleted,
                                seized_core::sync::Status::Identical,
                                seized_core::sync::Status::New,
                                seized_core::sync::Status::Invalid,
                            ] {
                                ui.selectable_value(&mut d.status, Some(s), i.tr(status_name(s)));
                            }
                        });
                    ui.checkbox(&mut d.relevant_only, i.tr("Only relevant columns"));
                });
                ui.label(
                    i.tr("Filters do not limit the import: every row is applied with its action."),
                );
                egui::ScrollArea::both().max_height(380.0).show(ui, |ui| {
                    egui::Grid::new("harness_sync")
                        .striped(true)
                        .show(ui, |ui| {
                            for h in ["Row", "Status", "Action", "Name", "Changed"] {
                                ui.strong(i.tr(h));
                            }
                            ui.end_row();
                            let tab = d.functions_tab;
                            let filter = d.status;
                            let relevant = d.relevant_only;
                            for (k, r) in d.rows.iter_mut().enumerate() {
                                if r.is_function() != tab || filter.is_some_and(|s| s != r.status) {
                                    continue;
                                }
                                if relevant && r.status == seized_core::sync::Status::Identical {
                                    continue;
                                }
                                ui.label((k + 1).to_string());
                                ui.label(i.tr(status_name(r.status)));
                                let choices = r.status.actions(r.marked_delete());
                                egui::ComboBox::from_id_salt(("harness_action", k))
                                    .selected_text(i.tr(action_name(r.action)))
                                    .show_ui(ui, |ui| {
                                        for a in choices {
                                            ui.selectable_value(
                                                &mut r.action,
                                                a,
                                                i.tr(action_name(a)),
                                            );
                                        }
                                    });
                                ui.label(&r.name);
                                let changed = r
                                    .changed
                                    .iter()
                                    .map(|(key, file, mine)| format!("{key}: {file} ({mine})"))
                                    .collect::<Vec<_>>()
                                    .join("; ");
                                ui.label(changed);
                                ui.end_row();
                            }
                        });
                });
                ui.horizontal(|ui| {
                    ok = ui.button(i.tr("OK")).clicked();
                    cancel = ui.button(i.tr("Cancel")).clicked();
                });
            });
        if !cancel {
            state.harness_nav.sync = Some(d);
        }
        if ok && let Err(e) = state.apply_harness_sync() {
            state.status = e;
        }
    }
    if let Some(mut d) = state.harness_nav.export.take() {
        let (mut ok, mut cancel) = (false, false);
        let mut answer: Option<bool> = None;
        egui::Window::new(i.tr("Export wire harness data"))
            .collapsible(false)
            .show(ctx, |ui| {
                ui.label(format!("{}: {}", i.tr("Definitions"), d.definitions.len()));
                ui.checkbox(&mut d.entire, i.tr("Apply to entire project"));
                ui.horizontal(|ui| {
                    ui.label(i.tr("File"));
                    ui.text_edit_singleline(&mut d.file);
                });
                if d.asked {
                    ui.label(i.tr("The file exists. Supplement it, or overwrite it?"));
                    ui.horizontal(|ui| {
                        if ui.button(i.tr("Supplement")).clicked() {
                            answer = Some(true);
                        }
                        if ui.button(i.tr("Overwrite")).clicked() {
                            answer = Some(false);
                        }
                    });
                }
                ui.horizontal(|ui| {
                    ok = ui.button(i.tr("OK")).clicked();
                    cancel = ui.button(i.tr("Cancel")).clicked();
                });
            });
        if cancel {
            return;
        }
        if ok || answer.is_some() {
            match state.export_harness(&d, answer) {
                Ok(ExportOutcome::Written) => {
                    state.status = i.tr("Wire harness data exported").to_string();
                    return;
                }
                Ok(ExportOutcome::Ask) => d.asked = true,
                Err(e) => state.status = e,
            }
        }
        state.harness_nav.export = Some(d);
    }
}

/// The New, Rename and Delete windows (CAB-075), and the exchange windows.
pub fn windows(state: &mut AppState, ctx: &egui::Context) {
    exchange_windows(state, ctx);
    let i = state.i18n.clone();
    if let Some(mut d) = state.harness_nav.new.take() {
        let (mut ok, mut cancel) = (false, false);
        egui::Window::new(format!("{} {}", i.tr("New"), i.tr(d.kind.name())))
            .id(egui::Id::unique("harness_new_window"))
            .collapsible(false)
            .show(ctx, |ui| {
                egui::Grid::new("harness_new")
                    .num_columns(2)
                    .show(ui, |ui| {
                        ui.label(i.tr(match d.kind {
                            Kind::Harness => "Wire harness name",
                            Kind::CableUnit => "Cable unit name",
                        }));
                        ui.text_edit_singleline(&mut d.name);
                        ui.end_row();
                        ui.label(i.tr("Displayed DT"));
                        ui.text_edit_singleline(&mut d.dt);
                        ui.end_row();
                    });
                ui.horizontal(|ui| {
                    ok = ui.button(i.tr("OK")).clicked();
                    cancel = ui.button(i.tr("Cancel")).clicked();
                });
            });
        if ok {
            match state.new_harness_definition(&d) {
                Ok(id) => state.harness_nav.selected = Some(id),
                Err(e) => {
                    state.status = e;
                    state.harness_nav.new = Some(d);
                }
            }
        } else if !cancel {
            state.harness_nav.new = Some(d);
        }
    }
    if let Some(mut r) = state.harness_nav.rename.take() {
        let (mut ok, mut cancel) = (false, false);
        egui::Window::new(i.tr("Rename"))
            .collapsible(false)
            .show(ctx, |ui| {
                ui.text_edit_singleline(&mut r.new);
                ui.horizontal(|ui| {
                    ok = ui.button(i.tr("OK")).clicked();
                    cancel = ui.button(i.tr("Cancel")).clicked();
                });
            });
        if ok {
            if let Err(e) = state.rename_harness(&r) {
                state.status = e;
                state.harness_nav.rename = Some(r);
            }
        } else if !cancel {
            state.harness_nav.rename = Some(r);
        }
    }
    if let Some(ids) = state.harness_nav.delete.take() {
        let (mut yes, mut no) = (false, false);
        egui::Window::new(i.tr("Delete"))
            .collapsible(false)
            .show(ctx, |ui| {
                ui.label(i.tr("Delete the definition and its placement?"));
                ui.horizontal(|ui| {
                    yes = ui.button(i.tr("Yes")).clicked();
                    no = ui.button(i.tr("No")).clicked();
                });
            });
        if yes {
            if let Err(e) = state.delete_harness_definitions(&ids) {
                state.status = e;
            }
        } else if !no {
            state.harness_nav.delete = Some(ids);
        }
    }
}

pub fn register(r: &mut ActionRegistry<AppState>) {
    r.register(
        seized_core::action::ActionDef::new(
            "data.harness_navigator",
            "Wire harnesses",
            "Open the wire harness navigator: wire harnesses and cable units with their parts and components",
        ),
        |s: &mut AppState, _| {
            crate::dock::toggle_panel(&mut s.dock, &mut s.flyouts, crate::dock::Tab::Harnesses);
            Ok(())
        },
    );
    r.enabled_when("data.harness_navigator", AppState::has_project);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;

    #[test]
    fn a_new_definition_placed_and_renamed_from_the_navigator() {
        // CAB-071 acceptance: a placed definition appears in the navigator; CAB-075: renamed
        // with its components.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let page = s
            .create_page("1", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        s.element_selection.page = Some(page);
        let id = s
            .new_harness_definition(&NewDefinition {
                kind: Kind::Harness,
                name: "H1".into(),
                dt: "WH1".into(),
            })
            .unwrap();
        s.place_harness_definition(id).unwrap();
        let doc = &s.session().unwrap().doc;
        assert_eq!(doc.get(id).unwrap().parent, Some(page));
        let all = harness::harnesses(doc);
        assert_eq!((all.len(), all[0].name.as_str()), (1, "H1"));
        s.rename_harness(&Rename {
            kind: Kind::Harness,
            old: "H1".into(),
            new: "H2".into(),
        })
        .unwrap();
        let doc = &s.session().unwrap().doc;
        assert_eq!(harness::harnesses(doc)[0].name, "H2");
        s.delete_harness_definitions(&[id]).unwrap();
        assert!(s.session().unwrap().doc.get(id).is_none());
    }

    #[test]
    fn exporting_into_an_existing_file_asks_first() {
        // CAB-074 acceptance.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let file = tmp.path().join("harness.json");
        let d = ExportDialog {
            entire: true,
            file: file.to_string_lossy().into(),
            ..Default::default()
        };
        assert_eq!(s.export_harness(&d, None).unwrap(), ExportOutcome::Written);
        assert_eq!(s.export_harness(&d, None).unwrap(), ExportOutcome::Ask);
        assert_eq!(
            s.export_harness(&d, Some(true)).unwrap(),
            ExportOutcome::Written
        );
        // Read back through the import: nothing to do.
        assert_eq!(s.open_harness_import(&file).unwrap(), 0);
        s.apply_harness_sync().unwrap();
    }
}
