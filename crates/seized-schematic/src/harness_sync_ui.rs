//! Wire harness data exchange in the app (T7.22, ADR-0111, ADR-0266; spec CAB-072…074): the
//! synchronisation dialog with a column per property and side, and the export dialog.

use eframe::egui;
use seized_core::harness::Kind;
use seized_core::harness_exchange as hx;
use seized_core::object::ObjectId;
use seized_core::sync::Status;

use crate::i18n::I18n;
use crate::state::AppState;

/// The Synchronize wire harness data dialog (CAB-073).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SyncDialog {
    pub rows: Vec<hx::Row>,
    /// What the file says of the wire harnesses and cable units themselves (HWS-046).
    pub groups: Vec<seized_core::harness_exchange_parts::FileGroup>,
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
    /// CAB-072: the synchronisation of exchange file `path` with the project.
    pub fn open_harness_import(&mut self, path: &std::path::Path) -> Result<usize, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let file = hx::File::read(&text)?;
        let doc = &self.session().ok_or("no project is open")?.doc;
        let rows = hx::compare(
            doc,
            &file,
            &self.completion(),
            &self.library_format(),
            hx::Scope::Harnesses,
        );
        let n = rows.len();
        self.harness_nav.sync = Some(SyncDialog {
            rows,
            groups: file.groups,
            ..Default::default()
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
        let mut changes = hx::apply(
            &s.doc,
            &d.rows,
            &self.completion(),
            &s.connections,
            &self.lang,
        )?;
        // The definitions the rows made count as well.
        let mut after = s.doc.clone();
        seized_core::command::apply_raw(&mut after, changes.clone());
        changes.extend(seized_core::harness_exchange_parts::set_groups(
            &after, &d.groups, &self.lang,
        )?);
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
        let ctx = self
            .derived_in(self.lang.clone())
            .ok_or("no project is open")?;
        let name = self.project.as_ref().map(|p| p.name()).unwrap_or_default();
        let mut file = hx::export(&ctx, &d.definitions, d.entire, &name);
        if exists && supplement == Some(true) {
            let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
            let mut old = hx::File::read(&text)?;
            old.supplement(file);
            file = old;
        }
        std::fs::write(path, file.write()).map_err(|e| format!("{}: {e}", path.display()))?;
        Ok(ExportOutcome::Written)
    }

    /// CAB-074: the export dialog for the definitions selected in the editor, else in the
    /// navigator; a component stands for its harness's definitions.
    pub fn open_harness_export(&mut self) {
        let selection: Vec<ObjectId> = if self.element_selection.ids.is_empty() {
            self.harness_nav.selected.clone()
        } else {
            self.element_selection.ids.iter().copied().collect()
        };
        let definitions = self.session().map_or_else(Vec::new, |s| {
            seized_core::harness::harnesses(&s.doc)
                .into_iter()
                .filter(|h| {
                    h.definitions
                        .iter()
                        .chain(&h.components)
                        .any(|id| selection.contains(id))
                })
                .flat_map(|h| {
                    // Of a harness selected by its definitions, those selected.
                    let chosen: Vec<ObjectId> = h
                        .definitions
                        .iter()
                        .copied()
                        .filter(|id| selection.contains(id))
                        .collect();
                    if chosen.is_empty() {
                        h.definitions
                    } else {
                        chosen
                    }
                })
                .collect()
        });
        self.harness_nav.export = Some(ExportDialog {
            definitions,
            ..Default::default()
        });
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

/// The table of one tab, whose columns are configured apart: its memory id, its class and
/// the properties shown until the user configures others.
fn table_of(functions: bool) -> (&'static str, &'static str, Vec<&'static str>) {
    let names = [Kind::Harness.name_key(), Kind::CableUnit.name_key()];
    if functions {
        let keys = names.into_iter().chain(hx::FUNCTION_KEYS).collect();
        ("harness_sync_functions", seized_core::function::CLASS, keys)
    } else {
        let keys = names.into_iter().chain(hx::CONNECTION_KEYS).collect();
        (
            "harness_sync_connections",
            seized_core::connection::CLASS,
            keys,
        )
    }
}

impl AppState {
    /// The property columns of the synchronisation's tab (CAB-073): the configured ones,
    /// else those the exchange carries; with `relevant_only` those some row changes.
    pub fn sync_columns(&self, d: &SyncDialog) -> Vec<String> {
        let (id, _, shipped) = table_of(d.functions_tab);
        let mut keys = self.table_memory(id).extra;
        if keys.is_empty() {
            keys = shipped.into_iter().map(String::from).collect();
        }
        if d.relevant_only {
            let changed = |k: &String| {
                d.rows
                    .iter()
                    .filter(|r| r.is_function() == d.functions_tab)
                    .any(|r| r.changed.iter().any(|(key, _, _)| key == k))
            };
            keys.retain(changed);
        }
        keys
    }

    /// The rows the synchronisation shows, by index: those of the tab and the status which
    /// pass the wire harness filter.
    pub fn sync_rows(&self, d: &SyncDialog) -> Vec<usize> {
        let Some(doc) = self.session().map(|s| &s.doc) else {
            return Vec::new();
        };
        d.rows
            .iter()
            .enumerate()
            .filter(|(_, r)| {
                r.is_function() == d.functions_tab && d.status.is_none_or(|s| s == r.status)
            })
            .filter(|(_, r)| self.nav_passes(crate::filter_ui::NavList::Harness, &r.as_object(doc)))
            .map(|(k, _)| k)
            .collect()
    }
}

/// The columns before the properties': the source's side starts after them.
const FIXED: [&str; 5] = ["Row", "Status", "Action", "Full DT", "Marked for deletion"];

/// The rows as a table (CAB-073): fixed columns, then each property's value in the source,
/// then each one's in the project. A changed field is darker and its tooltip says what the
/// project has.
fn sync_table(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, d: &mut SyncDialog) {
    let (id, class, _) = table_of(d.functions_tab);
    let keys = state.sync_columns(d);
    let rows = state.sync_rows(d);
    let fmt = state.library_format();
    let fixed: Vec<&str> = FIXED
        .into_iter()
        .filter(|t| !d.relevant_only || *t != "Marked for deletion")
        .collect();
    let mut titles: Vec<String> = fixed.iter().map(|t| i.tr(t).to_string()).collect();
    for side in ["Source", "Project"] {
        titles.extend(keys.iter().map(|k| {
            let name = state
                .session()
                .and_then(|s| s.registry.get(class, k))
                .map_or(k.as_str(), |p| p.name.as_str());
            format!("{}: {}", i.tr(side), i.tr(name))
        }));
    }
    let projects: Vec<Vec<String>> = rows
        .iter()
        .map(|r| {
            let o = d.rows[*r]
                .project
                .and_then(|id| state.session()?.doc.get(id));
            keys.iter()
                .map(|k| {
                    o.and_then(|o| o.get(k))
                        .map(|v| v.display(&fmt))
                        .unwrap_or_default()
                })
                .collect()
        })
        .collect();
    let mut memory = state.table_memory(id);
    let out = crate::table::show(
        ui,
        i,
        id,
        &titles,
        None,
        &mut memory,
        rows.len(),
        None,
        crate::table::Features {
            configurable: true,
            keyboard: false,
            ..Default::default()
        },
        |ui, r, c| {
            let row = &mut d.rows[rows[r]];
            let Some(property) = c.checked_sub(fixed.len()) else {
                match c {
                    0 => {
                        ui.label((rows[r] + 1).to_string());
                    }
                    1 => {
                        ui.label(i.tr(status_name(row.status)));
                    }
                    2 => {
                        let choices = row.status.actions(row.marked_delete());
                        egui::ComboBox::from_id_salt(("harness_action", rows[r]))
                            .selected_text(i.tr(action_name(row.action)))
                            .show_ui(ui, |ui| {
                                for a in choices {
                                    ui.selectable_value(&mut row.action, a, i.tr(action_name(a)));
                                }
                            })
                            .response
                            .widget_info(|| {
                                egui::WidgetInfo::labeled(
                                    egui::Role::ComboBox,
                                    true,
                                    format!("{} {}", i.tr("Action"), row.name),
                                )
                            });
                    }
                    3 => {
                        ui.label(&row.name);
                    }
                    _ => {
                        ui.label(if row.marked_delete() { i.tr("Yes") } else { "" });
                    }
                }
                return;
            };
            let Some(property) = property.checked_sub(keys.len()) else {
                let key = &keys[property];
                let text = row.source_value(key).unwrap_or_default();
                if let Some((_, _, mine)) = row.changed.iter().find(|(k, _, _)| k == key) {
                    let shade = ui.visuals().widgets.inactive.bg_fill;
                    ui.label(
                        egui::RichText::new(if text.is_empty() { " " } else { text })
                            .background_color(shade),
                    )
                    .on_hover_text(format!("{}: {mine}", i.tr("Project")));
                } else {
                    ui.label(text);
                }
                return;
            };
            ui.label(&projects[r][property]);
        },
    );
    if out.memory_changed {
        state.set_table_memory(id, memory);
    }
    if out.configure {
        state.nav_columns = Some(crate::nav_list::ColumnsDialog {
            table: id.to_string(),
            class: class.to_string(),
            keys,
        });
    }
}

/// The synchronisation (CAB-073) and export (CAB-074) windows.
pub fn windows(state: &mut AppState, ctx: &egui::Context) {
    let i = state.i18n.clone();
    if let Some(mut d) = state.harness_nav.sync.take() {
        let (mut ok, mut cancel) = (false, false);
        egui::Window::new(i.tr("Synchronize wire harness data"))
            .default_width(860.0)
            .default_height(480.0)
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
                                Status::Changed,
                                Status::Deleted,
                                Status::Identical,
                                Status::New,
                                Status::Invalid,
                            ] {
                                ui.selectable_value(&mut d.status, Some(s), i.tr(status_name(s)));
                            }
                        });
                    ui.checkbox(&mut d.relevant_only, i.tr("Only relevant columns"));
                });
                crate::filter_ui::nav_selector(state, ui, crate::filter_ui::NavList::Harness);
                ui.label(
                    i.tr("Filters do not limit the import: every row is applied with its action."),
                );
                ui.horizontal(|ui| {
                    ok = ui.button(i.tr("OK")).clicked();
                    cancel = ui.button(i.tr("Cancel")).clicked();
                });
                sync_table(state, ui, &i, &mut d);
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
                ui.label(i.tr("Sources"));
                ui.indent("harness_export_sources", |ui| {
                    // CAB-074: the entire project leaves the source empty.
                    if !d.entire {
                        for id in &d.definitions {
                            ui.label(state.harness_label(*id));
                        }
                    }
                });
                ui.checkbox(&mut d.entire, i.tr("Apply to entire project"));
                ui.horizontal(|ui| {
                    let l = ui.label(i.tr("File"));
                    ui.text_edit_singleline(&mut d.file).labelled_by(l.id);
                    if ui.button(i.tr("Browse…")).clicked()
                        && let Some(f) = state.picker.save_file(
                            &state.projects_dir,
                            "harness.json",
                            crate::picker::FileKind::HarnessExchange,
                        )
                    {
                        d.file = f.display().to_string();
                    }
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;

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
