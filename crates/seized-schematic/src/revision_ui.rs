//! Revisions in the app (T6.13, ADR-0090; spec PDAT-035…039, PDAT-051): Generate revision,
//! Complete pages, Complete project and Remove write protection, with their dialogs.

use eframe::egui;
use seized_core::object::ObjectId;
use seized_core::revision as rv;
use seized_core::value::MlText;

use crate::i18n::I18n;
use crate::state::{AppState, Dialog};

/// Generate revision (PDAT-037).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct GenerateDialog {
    pub name: String,
    pub comment: String,
    pub error: Option<String>,
}

/// Complete pages or the project (PDAT-038, PDAT-039).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct CompleteDialog {
    /// The pages to complete; none: the project.
    pub pages: Option<Vec<ObjectId>>,
    pub index: String,
    pub description: String,
    pub reason: String,
    /// Complete project: the project reports are generated anew first, so their pages get
    /// the index too (PDAT-039).
    pub update_reports: bool,
    pub error: Option<String>,
}

/// Delete revision markers and data (PDAT-050).
/// The deleted pages list (PDAT-049): index, description and reason are edited.
#[derive(Debug, Clone, PartialEq)]
pub struct DeletedPagesDialog {
    pub rows: Vec<rv::DeletedPage>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DeleteMarkersDialog {
    pub markers: bool,
    pub data: bool,
    /// The whole project, else the pages selected in the page navigator.
    pub project: bool,
    pub error: Option<String>,
}

/// Edit revision data (PDAT-055): the revisions with their pages, as edited.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct EditDialog {
    pub rows: Vec<RevisionRow>,
    /// The merged revision's name and comment.
    pub merge_name: String,
    pub merge_comment: String,
    pub confirm_delete: bool,
    pub error: Option<String>,
}

/// One revision of Edit revision data.
#[derive(Debug, Clone, PartialEq)]
pub struct RevisionRow {
    pub id: ObjectId,
    pub name: String,
    pub comment: String,
    pub user: String,
    pub date: i64,
    /// Selected for merging.
    pub selected: bool,
    pub pages: Vec<PageRow>,
}

/// One page completed in a revision.
#[derive(Debug, Clone, PartialEq)]
pub struct PageRow {
    pub page: ObjectId,
    pub slot: u16,
    pub label: String,
    pub index: String,
    pub description: String,
    pub reason: String,
    pub user: String,
}

impl AppState {
    /// The rows of Edit revision data (PDAT-055).
    fn revision_rows(&self) -> Vec<RevisionRow> {
        let Some(doc) = self.session().map(|s| &s.doc) else {
            return Vec::new();
        };
        let lang = self.source_lang();
        let text = |m: &MlText| m.get(&lang, &lang).unwrap_or("").to_string();
        rv::revisions(doc)
            .into_iter()
            .map(|r| {
                let comment = doc
                    .get(r.id)
                    .and_then(|o| o.get(rv::COMMENT_KEY))
                    .and_then(seized_core::value::Value::as_ml)
                    .map(text)
                    .unwrap_or_default();
                let pages = rv::pages_of(doc, &r.name)
                    .into_iter()
                    .map(|p| PageRow {
                        page: p.page,
                        slot: p.slot,
                        label: doc
                            .get(p.page)
                            .map(|o| seized_core::page::PageRef(o).full_name(&self.page_structure))
                            .unwrap_or_default(),
                        index: p.index,
                        description: text(&p.description),
                        reason: text(&p.reason),
                        user: p.user,
                    })
                    .collect();
                RevisionRow {
                    id: r.id,
                    name: r.name,
                    comment,
                    user: r.user,
                    date: r.date,
                    selected: false,
                    pages,
                }
            })
            .collect()
    }

    /// Opens Edit revision data (PDAT-055).
    pub fn ask_edit_revisions(&mut self) -> Result<(), String> {
        let p = self.project.as_ref().ok_or("no project is open")?;
        if p.is_read_only() {
            return Err("the project is open read-only".into());
        }
        let rows = self.revision_rows();
        if rows.is_empty() {
            return Err("The project has no revision".into());
        }
        self.dialog = Some(Dialog::EditRevisions(EditDialog {
            rows,
            ..Default::default()
        }));
        Ok(())
    }

    fn commit_revision_data(
        &mut self,
        label: &str,
        changes: Vec<seized_core::command::Change>,
    ) -> Result<(), String> {
        let label = self.i18n.tr(label).to_string();
        let p = self.project.as_mut().ok_or("no project is open")?;
        if p.is_read_only() {
            return Err("the project is open read-only".into());
        }
        p.session
            .commit_system(&label, changes)
            .map_err(|e| e.to_string())
    }

    /// Writes the edited names, comments, descriptions and reasons of `d` (PDAT-055).
    pub fn apply_revision_edits(&mut self, d: &EditDialog) -> Result<(), String> {
        let current = self.revision_rows();
        let doc = &self.session().ok_or("no project is open")?.doc;
        let mut changes = Vec::new();
        for (r, was) in d.rows.iter().zip(&current) {
            if r.name != was.name || r.comment != was.comment {
                changes.extend(rv::edit_revision(
                    doc,
                    r.id,
                    &r.name,
                    &self.source_text(&r.comment),
                )?);
            }
            for (p, before) in r.pages.iter().zip(&was.pages) {
                if p.description != before.description || p.reason != before.reason {
                    changes.extend(rv::edit_page_revision(
                        p.page,
                        p.slot,
                        &self.source_text(&p.description),
                        &self.source_text(&p.reason),
                    ));
                }
            }
        }
        if changes.is_empty() {
            return Ok(());
        }
        self.commit_revision_data("Edit revision data", changes)
    }

    /// Merges the selected revisions of `d` (PDAT-055).
    pub fn merge_revisions(&mut self, d: &EditDialog) -> Result<(), String> {
        let ids: Vec<ObjectId> = d.rows.iter().filter(|r| r.selected).map(|r| r.id).collect();
        let comment = self.source_text(&d.merge_comment);
        let doc = &self.session().ok_or("no project is open")?.doc;
        let changes = rv::merge(doc, &ids, &d.merge_name, &comment)?;
        self.commit_revision_data("Merge revisions", changes)
    }

    /// Deletes the latest revision (PDAT-055).
    pub fn delete_latest_revision(&mut self) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let changes = rv::delete_latest(doc)?;
        self.commit_revision_data("Delete latest revision", changes)
    }

    /// The project's revision index scheme (PDAT-054).
    pub fn revision_scheme(&self) -> Result<rv::IndexScheme, String> {
        let width = usize::try_from(self.settings.int(rv::WIDTH_SETTING)).unwrap_or(0);
        let filler = self
            .settings
            .text(rv::FILLER_SETTING)
            .chars()
            .next()
            .unwrap_or('0');
        rv::IndexScheme::parse(&self.settings.text(rv::SCHEME_SETTING), width, filler)
    }

    /// The suggested next revision index (PDAT-038, PDAT-054).
    pub fn next_revision_index(&self) -> String {
        let Some(doc) = self.session().map(|s| &s.doc) else {
            return String::new();
        };
        self.revision_scheme()
            .map(|s| s.next(rv::indices(doc)))
            .unwrap_or_default()
    }

    /// Opens Generate revision with a suggested name (PDAT-037).
    pub fn ask_generate_revision(&mut self) -> Result<(), String> {
        let p = self.project.as_ref().ok_or("no project is open")?;
        if p.is_read_only() {
            return Err("the project is open read-only".into());
        }
        let name = rv::suggested_name(&p.session.doc, &p.name());
        self.dialog = Some(Dialog::GenerateRevision(GenerateDialog {
            name,
            ..Default::default()
        }));
        Ok(())
    }

    /// Generates revision `d` (PDAT-037): from a completed project its protection is
    /// lifted in the same step.
    pub fn generate_revision(&mut self, d: &GenerateDialog) -> Result<(), String> {
        let comment = self.source_text(&d.comment);
        let (user, now) = (self.editor(), self.env.now());
        let p = self.project.as_mut().ok_or("no project is open")?;
        if p.is_read_only() {
            return Err("the project is open read-only".into());
        }
        let (_, changes) = rv::generate(&p.session.doc, p.root, &d.name, &comment, &user, now)?;
        let label = self.i18n.tr("Generate revision").to_string();
        let p = self.project.as_mut().ok_or("no project is open")?;
        p.session
            .commit_system(&label, changes)
            .map_err(|e| e.to_string())?;
        self.record_project_state()
    }

    /// The project file's state following the revision state (PRJ-002, ADR-0090): what
    /// project management shows, and a completed project opening read-only.
    fn record_project_state(&self) -> Result<(), String> {
        use seized_store::project_file::{ProjectState, set_state};
        let p = self.project.as_ref().ok_or("no project is open")?;
        let doc = &p.session.doc;
        let state = match rv::state(doc) {
            rv::State::Completed if rv::is_protected(doc) => ProjectState::Completed,
            _ if !rv::revisions(doc).is_empty() => ProjectState::Revision,
            _ => ProjectState::Normal,
        };
        set_state(&p.path, state).map_err(|e| e.to_string())
    }

    /// Opens Complete pages for the pages selected in the page navigator, else the page
    /// shown (PDAT-038); `project`: Complete project (PDAT-039).
    pub fn ask_complete(&mut self, project: bool) -> Result<(), String> {
        if !self.can_edit() {
            return Err("the project is write-protected or open read-only".into());
        }
        let pages = if project {
            None
        } else {
            let pages = self.selection();
            if pages.is_empty() {
                return Err("Select the pages to complete".into());
            }
            Some(pages)
        };
        self.dialog = Some(Dialog::CompleteRevision(CompleteDialog {
            pages,
            index: self.next_revision_index(),
            ..Default::default()
        }));
        Ok(())
    }

    /// Completes `d`'s pages, or the project (PDAT-038, PDAT-039). Returns how many pages
    /// were completed.
    pub fn complete(&mut self, d: &CompleteDialog) -> Result<usize, String> {
        if !self.can_edit() {
            return Err("the project is write-protected or open read-only".into());
        }
        if d.index.trim().is_empty() {
            return Err("Enter the revision index".into());
        }
        let scheme = self.revision_scheme()?;
        // PDAT-039: the reports first, so the pages they change complete with the rest
        // (selected pages too: the report pages among them are refreshed before completing).
        if d.update_reports {
            self.generate_project_reports()?;
        }
        let data = rv::Completion {
            index: d.index.trim().to_string(),
            description: self.source_text(&d.description),
            reason: self.source_text(&d.reason),
            user: self.editor(),
            date: self.env.now(),
        };
        let always = rv::page_types(&self.settings.text(rv::ALWAYS_COMPLETE_SETTING));
        let never = rv::page_types(&self.settings.text(rv::NEVER_COMPLETE_SETTING));
        let p = self.project.as_mut().ok_or("no project is open")?;
        let doc = &p.session.doc;
        let (changes, n, label) = match &d.pages {
            Some(pages) => {
                let pages = rv::to_complete(doc, pages, &always, &never);
                (
                    rv::complete_pages(doc, &pages, &data, &scheme),
                    pages.len(),
                    "Complete pages",
                )
            }
            None => {
                let all: Vec<ObjectId> = doc
                    .of_class(seized_core::props::class::PAGE)
                    .map(|o| o.id)
                    .collect();
                // A standard project completes no pages (PDAT-039); a revision project its
                // drafts and the always-complete types.
                let pages = if rv::state(doc) == rv::State::Revision {
                    rv::to_complete(doc, &all, &always, &never)
                } else {
                    Vec::new()
                };
                (
                    rv::complete_project(doc, &pages, &data, &scheme),
                    pages.len(),
                    "Complete project",
                )
            }
        };
        let label = self.i18n.tr(label).to_string();
        let p = self.project.as_mut().ok_or("no project is open")?;
        p.session
            .commit_system(&label, changes)
            .map_err(|e| e.to_string())?;
        self.record_project_state()?;
        // PDAT-039: a PDF of the completed project, when the project says so.
        if d.pages.is_none() && self.settings.bool(rv::PDF_ON_COMPLETION_SETTING) {
            let mut pdf = self.pdf_dialog();
            pdf.entire_project = true;
            self.export_pdf(&pdf)?;
        }
        Ok(n)
    }

    /// Delete revision markers and/or revision data (PDAT-050) of the selected pages or the
    /// project; the drafts of those pages are cleared with their data.
    pub fn delete_revision_markers(&mut self, d: &DeleteMarkersDialog) -> Result<(), String> {
        if !self.can_edit() {
            return Err("the project is write-protected or open read-only".into());
        }
        let selected = self.selection();
        let label = self.i18n.tr("Delete revision markers").to_string();
        let p = self.project.as_mut().ok_or("no project is open")?;
        let doc = &p.session.doc;
        let pages: Vec<ObjectId> = if d.project {
            doc.of_class(seized_core::props::class::PAGE)
                .map(|o| o.id)
                .collect()
        } else {
            selected
        };
        if pages.is_empty() {
            return Err("Select the pages".into());
        }
        let mut changes = Vec::new();
        if d.markers {
            changes.extend(rv::clear_markers(
                doc,
                (!d.project).then_some(pages.as_slice()),
            ));
        }
        if d.data {
            changes.extend(rv::clear_data(doc, &pages));
        }
        p.session
            .commit_system(&label, changes)
            .map_err(|e| e.to_string())
    }

    /// Opens the deleted pages list (PDAT-049).
    pub fn ask_deleted_pages(&mut self) -> Result<(), String> {
        let p = self.project.as_ref().ok_or("no project is open")?;
        self.dialog = Some(Dialog::DeletedPages(DeletedPagesDialog {
            rows: rv::deleted_pages(&p.session.doc),
            error: None,
        }));
        Ok(())
    }

    /// Writes the edited deleted pages list (PDAT-049).
    pub fn apply_deleted_pages(&mut self, d: &DeletedPagesDialog) -> Result<(), String> {
        if !self.can_edit() {
            return Err("the project is write-protected or open read-only".into());
        }
        let label = self.i18n.tr("Deleted pages").to_string();
        let p = self.project.as_mut().ok_or("no project is open")?;
        if rv::deleted_pages(&p.session.doc) == d.rows {
            return Ok(());
        }
        let changes: Vec<_> = rv::set_deleted_pages(&p.session.doc, &d.rows)
            .into_iter()
            .collect();
        p.session
            .commit_system(&label, changes)
            .map_err(|e| e.to_string())
    }

    /// Removes the write protection after the confirmation (PDAT-051).
    pub fn remove_write_protection(&mut self) -> Result<(), String> {
        let label = self.i18n.tr("Remove write protection").to_string();
        let p = self.project.as_mut().ok_or("no project is open")?;
        if p.is_read_only() {
            return Err("the project is open read-only".into());
        }
        let changes = rv::remove_protection(&p.session.doc);
        p.session
            .commit_system(&label, changes)
            .map_err(|e| e.to_string())?;
        self.record_project_state()
    }
}

/// Generate revision; returns true when it closes.
pub fn generate_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut GenerateDialog,
) -> bool {
    egui::Grid::new("generate_revision")
        .num_columns(2)
        .show(ui, |ui| {
            let l = ui.label(i.tr("Revision"));
            ui.text_edit_singleline(&mut d.name).labelled_by(l.id);
            ui.end_row();
            let l = ui.label(i.tr("Comment"));
            ui.text_edit_singleline(&mut d.comment).labelled_by(l.id);
            ui.end_row();
            ui.label(i.tr("User"));
            ui.label(state.editor());
            ui.end_row();
        });
    crate::backstage::show_error(ui, &d.error);
    match crate::app::ok_cancel(ui, i, "OK") {
        Some(true) => match state.generate_revision(d) {
            Ok(()) => true,
            Err(e) => {
                d.error = Some(e);
                false
            }
        },
        Some(false) => true,
        None => false,
    }
}

/// Complete pages / Complete project; returns true when it closes.
pub fn complete_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut CompleteDialog,
) -> bool {
    if let Some(p) = &d.pages {
        ui.label(format!("{} {}", p.len(), i.tr("page(s) selected")));
    }
    egui::Grid::new("complete_revision")
        .num_columns(2)
        .show(ui, |ui| {
            let l = ui.label(i.tr("Revision index"));
            ui.text_edit_singleline(&mut d.index).labelled_by(l.id);
            ui.end_row();
            let l = ui.label(i.tr("Description"));
            ui.text_edit_singleline(&mut d.description)
                .labelled_by(l.id);
            ui.end_row();
            let l = ui.label(i.tr("Reason for change"));
            ui.text_edit_singleline(&mut d.reason).labelled_by(l.id);
            ui.end_row();
            ui.label("");
            ui.checkbox(
                &mut d.update_reports,
                i.tr("Update reports before completing"),
            );
            ui.end_row();
            ui.label(i.tr("User"));
            ui.label(state.editor());
            ui.end_row();
        });
    crate::backstage::show_error(ui, &d.error);
    match crate::app::ok_cancel(ui, i, "OK") {
        Some(true) => match state.complete(d) {
            Ok(n) => {
                state.status = format!("{} {n}", i.tr("Pages completed:"));
                true
            }
            Err(e) => {
                d.error = Some(e);
                false
            }
        },
        Some(false) => true,
        None => false,
    }
}

/// Edit revision data (PDAT-055); returns true when it closes.
pub fn edit_ui(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, d: &mut EditDialog) -> bool {
    egui::ScrollArea::both().max_height(360.0).show(ui, |ui| {
        egui::Grid::new("edit_revisions")
            .striped(true)
            .show(ui, |ui| {
                for h in [
                    "",
                    "Revision",
                    "Comment",
                    "Page",
                    "Revision index",
                    "Description",
                    "Reason for change",
                    "User",
                ] {
                    ui.strong(i.tr(h));
                }
                ui.end_row();
                for r in &mut d.rows {
                    ui.checkbox(&mut r.selected, "");
                    ui.text_edit_singleline(&mut r.name);
                    ui.text_edit_singleline(&mut r.comment);
                    ui.label("");
                    ui.label("");
                    ui.label("");
                    ui.label("");
                    ui.label(&r.user);
                    ui.end_row();
                    for p in &mut r.pages {
                        ui.label("");
                        ui.label("");
                        ui.label("");
                        ui.label(&p.label);
                        ui.label(&p.index);
                        ui.text_edit_singleline(&mut p.description);
                        ui.text_edit_singleline(&mut p.reason);
                        ui.label(&p.user);
                        ui.end_row();
                    }
                }
            });
    });
    ui.separator();
    let selected = d.rows.iter().filter(|r| r.selected).count();
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Merged revision"));
        ui.text_edit_singleline(&mut d.merge_name).labelled_by(l.id);
        let l = ui.label(i.tr("Comment"));
        ui.text_edit_singleline(&mut d.merge_comment)
            .labelled_by(l.id);
        if ui
            .add_enabled(selected >= 2, egui::Button::new(i.tr("Merge revisions")))
            .clicked()
        {
            d.error = state.merge_revisions(d).err();
            if d.error.is_none() {
                d.rows = state.revision_rows();
            }
        }
    });
    ui.horizontal(|ui| {
        if ui.button(i.tr("Delete latest revision")).clicked() {
            d.confirm_delete = true;
        }
        if d.confirm_delete {
            ui.label(i.tr("Its pages keep their changes and draft marks. Delete?"));
            if ui.button(i.tr("Delete")).clicked() {
                d.error = state.delete_latest_revision().err();
                d.confirm_delete = false;
                d.rows = state.revision_rows();
            }
        }
    });
    crate::backstage::show_error(ui, &d.error);
    match crate::app::ok_cancel(ui, i, "OK") {
        Some(true) => match state.apply_revision_edits(d) {
            Ok(()) => true,
            Err(e) => {
                d.error = Some(e);
                false
            }
        },
        Some(false) => true,
        None => false,
    }
}

/// Delete revision markers and data (PDAT-050); returns true when it closes.
pub fn delete_markers_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut DeleteMarkersDialog,
) -> bool {
    ui.checkbox(&mut d.markers, i.tr("Revision markers"));
    ui.checkbox(&mut d.data, i.tr("Revision data"));
    ui.radio_value(&mut d.project, false, i.tr("Selected pages"));
    ui.radio_value(&mut d.project, true, i.tr("Project"));
    crate::backstage::show_error(ui, &d.error);
    match crate::app::ok_cancel(ui, i, "Delete") {
        Some(true) => match state.delete_revision_markers(d) {
            Ok(()) => true,
            Err(e) => {
                d.error = Some(e);
                false
            }
        },
        Some(false) => true,
        None => false,
    }
}

/// The deleted pages list (PDAT-049); returns true when it closes.
pub fn deleted_pages_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut DeletedPagesDialog,
) -> bool {
    let fmt = state.display_format();
    if d.rows.is_empty() {
        ui.label(i.tr("No pages were deleted in the revision project."));
    }
    egui::ScrollArea::both().max_height(360.0).show(ui, |ui| {
        egui::Grid::new("deleted_pages")
            .striped(true)
            .show(ui, |ui| {
                for h in [
                    "Page",
                    "Revision",
                    "User",
                    "Date",
                    "Revision index",
                    "Description",
                    "Reason for change",
                ] {
                    ui.strong(i.tr(h));
                }
                ui.end_row();
                for r in &mut d.rows {
                    ui.label(&r.page);
                    ui.label(&r.revision);
                    ui.label(&r.user);
                    ui.label(seized_core::value::Value::DateTime(r.date).display(&fmt));
                    ui.text_edit_singleline(&mut r.index);
                    ui.text_edit_singleline(&mut r.description);
                    ui.text_edit_singleline(&mut r.reason);
                    ui.end_row();
                }
            });
    });
    crate::backstage::show_error(ui, &d.error);
    match crate::app::ok_cancel(ui, i, "OK") {
        Some(true) => match state.apply_deleted_pages(d) {
            Ok(()) => true,
            Err(e) => {
                d.error = Some(e);
                false
            }
        },
        Some(false) => true,
        None => false,
    }
}

/// Remove write protection: the confirmation (PDAT-051); returns true when it closes.
pub fn unprotect_ui(state: &mut AppState, ui: &mut egui::Ui, i: &I18n) -> bool {
    ui.label(i.tr("Remove the write protection of the completed project?"));
    match crate::app::ok_cancel(ui, i, "Remove") {
        Some(true) => {
            if let Err(e) = state.remove_write_protection() {
                state.status = e;
            }
            true
        }
        Some(false) => true,
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::build_registry;
    use crate::actions::tests::test_state;
    use seized_core::action::ActionContext;
    use seized_geom::Point;

    #[test]
    fn a_revision_marks_drafts_and_completing_with_a_clears_them() {
        // T6.13 AC: generating "R1" turns a standard project into a revision project;
        // completing a changed page with index A removes the draft mark (PDAT-038 AC).
        // PDAT-036: the draft shows the watermark; PDAT-039/051: a completed project is
        // write-protected until the protection is removed.
        let tmp = tempfile::tempdir().unwrap();
        let reg = build_registry();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let page = s
            .create_page("1", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        s.open_page(page);
        let watermark =
            |s: &AppState| {
                s.page_content(page).unwrap().background.iter().any(|it| {
                    it.id == page && it.text.as_ref().is_some_and(|t| t.lines == ["Draft"])
                })
            };
        let draft = |s: &AppState| rv::drafts(&s.session().unwrap().doc).contains(&page);
        reg.execute(&mut s, "data.revision_generate", &mut ActionContext::new())
            .unwrap();
        let Some(Dialog::GenerateRevision(mut d)) = s.dialog.take() else {
            panic!("the dialog opens")
        };
        assert_eq!(d.name, "P_1", "suggested from the project name");
        d.name = "R1".into();
        d.comment = "Motor changed".into();
        s.generate_revision(&d).unwrap();
        assert_eq!(rv::state(&s.session().unwrap().doc), rv::State::Revision);
        assert!(!draft(&s) && !watermark(&s));
        s.place_symbol(
            page,
            Point::new(60.0, 200.0),
            "IEC_Symbol",
            1,
            seized_core::symbol::VariantName::A,
        )
        .unwrap();
        assert!(draft(&s), "the edited page is a draft");
        assert!(watermark(&s), "and shows the watermark");
        s.selected_page = Some(page);
        s.extra_selection.clear();
        reg.execute(
            &mut s,
            "data.revision_complete_pages",
            &mut ActionContext::new(),
        )
        .unwrap();
        let Some(Dialog::CompleteRevision(c)) = s.dialog.take() else {
            panic!()
        };
        assert_eq!(c.index, "A", "the scheme's first index");
        assert_eq!(s.complete(&c).unwrap(), 1);
        assert!(!draft(&s) && !watermark(&s));
        let doc = &s.session().unwrap().doc;
        assert_eq!(rv::index_of(doc.get(page).unwrap()), "A");
        assert_eq!(s.next_revision_index(), "B");
        // Completing the project protects it, and writes its PDF when the project says so.
        s.set_setting(
            rv::PDF_ON_COMPLETION_SETTING,
            seized_core::value::Value::Bool(true),
        )
        .unwrap();
        s.ask_complete(true).unwrap();
        let Some(Dialog::CompleteRevision(c)) = s.dialog.take() else {
            panic!()
        };
        s.complete(&c).unwrap();
        assert!(!s.can_edit(), "write-protected");
        let docs = seized_store::documents::documents_dir(&s.project.as_ref().unwrap().path);
        let pdfs = std::fs::read_dir(&docs)
            .map(|d| {
                d.filter_map(Result::ok)
                    .filter(|e| e.path().extension().is_some_and(|x| x == "pdf"))
                    .count()
            })
            .unwrap_or(0);
        assert_eq!(pdfs, 1, "the PDF in {}", docs.display());
        let file = |s: &AppState| {
            seized_store::project_file::read_project_file(&s.project.as_ref().unwrap().path)
                .unwrap()
                .state
        };
        assert_eq!(
            file(&s),
            seized_store::project_file::ProjectState::Completed,
            "the project file records it (PRJ-002)"
        );
        assert!(
            s.create_page("2", seized_core::PageType::SchematicMultiLine, "", "", "")
                .is_err()
        );
        reg.execute(
            &mut s,
            "data.revision_remove_protection",
            &mut ActionContext::new(),
        )
        .unwrap();
        assert!(matches!(s.dialog, Some(Dialog::RemoveWriteProtection)));
        s.dialog = None;
        s.remove_write_protection().unwrap();
        assert!(s.can_edit());
        assert_eq!(file(&s), seized_store::project_file::ProjectState::Revision);
    }

    #[test]
    fn revision_data_is_edited_merged_and_deleted() {
        // PDAT-055: two revisions, each with the page completed; the page's description is
        // edited, the two merged into one, which is then deleted as the latest.
        let tmp = tempfile::tempdir().unwrap();
        let reg = build_registry();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let page = s
            .create_page("1", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        s.open_page(page);
        for (k, name) in ["R1", "R2"].into_iter().enumerate() {
            s.generate_revision(&GenerateDialog {
                name: name.into(),
                ..Default::default()
            })
            .unwrap();
            s.place_symbol(
                page,
                Point::new(60.0 + 40.0 * k as f64, 200.0),
                "IEC_Symbol",
                1,
                seized_core::symbol::VariantName::A,
            )
            .unwrap();
            s.selected_page = Some(page);
            s.extra_selection.clear();
            s.ask_complete(false).unwrap();
            let Some(Dialog::CompleteRevision(c)) = s.dialog.take() else {
                panic!()
            };
            s.complete(&c).unwrap();
        }
        reg.execute(&mut s, "data.revision_edit", &mut ActionContext::new())
            .unwrap();
        let Some(Dialog::EditRevisions(mut d)) = s.dialog.take() else {
            panic!("the dialog opens")
        };
        assert_eq!(d.rows.len(), 2);
        assert_eq!(d.rows[0].pages[0].index, "A");
        assert_eq!(d.rows[1].pages[0].index, "B");
        d.rows[0].pages[0].description = "Motor added".into();
        s.apply_revision_edits(&d).unwrap();
        let doc = &s.session().unwrap().doc;
        let first = &rv::pages_of(doc, "R1")[0];
        assert_eq!(
            first.description.get_exact(&s.source_lang()),
            Some("Motor added")
        );
        d.rows = s.revision_rows();
        for r in &mut d.rows {
            r.selected = true;
        }
        d.merge_name = "R1-2".into();
        s.merge_revisions(&d).unwrap();
        let doc = &s.session().unwrap().doc;
        assert_eq!(rv::revisions(doc).len(), 1);
        assert_eq!(rv::pages_of(doc, "R1-2").len(), 2);
        s.delete_latest_revision().unwrap();
        let doc = &s.session().unwrap().doc;
        assert!(rv::revisions(doc).is_empty());
        assert!(rv::completions(doc.get(page).unwrap()).is_empty());
    }

    #[test]
    fn a_changed_page_shows_revision_clouds_and_deletion_markers() {
        // T6.15 AC: a changed page shows a revision cloud; PDAT-049 AC: a deleted function
        // leaves a marker with its tag and user; PDAT-047 AC: with markers off only the
        // deletion markers remain, and only while invisible elements are shown; PDAT-050:
        // deleting the markers clears them.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let page = s
            .create_page("1", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        s.open_page(page);
        let place = |s: &mut AppState, x: f64| {
            s.place_symbol(
                page,
                Point::new(x, 200.0),
                "IEC_Symbol",
                1,
                seized_core::symbol::VariantName::A,
            )
            .unwrap()
        };
        let old = place(&mut s, 60.0);
        s.generate_revision(&GenerateDialog {
            name: "R1".into(),
            ..Default::default()
        })
        .unwrap();
        let new = place(&mut s, 160.0);
        let clouds = |s: &AppState, id: ObjectId| {
            s.page_content(page)
                .unwrap()
                .background
                .iter()
                .filter(|it| it.id == id && matches!(it.shape, seized_geom::Shape::Arc(_)))
                .count()
        };
        assert!(clouds(&s, new) > 4, "the added symbol is clouded");
        assert_eq!(clouds(&s, old), 0, "the older one unchanged");
        let dt = {
            let doc = &s.session().unwrap().doc;
            seized_core::device_tag::shown(doc, doc.get(old).unwrap(), &s.completion())
        };
        s.element_selection.page = Some(page);
        s.element_selection.ids = [old].into_iter().collect();
        s.delete_elements().unwrap();
        let marker = {
            let doc = &s.session().unwrap().doc;
            let m = doc
                .of_class(rv::DELETION_CLASS)
                .next()
                .expect("a deletion marker");
            assert!(
                dt.ends_with(m.text(rv::DELETED_NAME_KEY)),
                "{dt} / {}",
                m.text(rv::DELETED_NAME_KEY)
            );
            assert_eq!(m.text(rv::DELETED_BY_KEY), s.editor());
            m.id
        };
        let drawn = |s: &AppState, id: ObjectId| {
            s.page_content(page)
                .unwrap()
                .items
                .iter()
                .any(|it| it.id == id)
        };
        assert!(drawn(&s, marker));
        s.set_setting(
            rv::SHOW_MARKERS_SETTING,
            seized_core::value::Value::Bool(false),
        )
        .unwrap();
        assert_eq!(clouds(&s, new), 0, "markers off");
        assert!(!drawn(&s, marker));
        s.set_setting(
            "user.graphics.show_invisible",
            seized_core::value::Value::Bool(true),
        )
        .unwrap();
        assert!(drawn(&s, marker), "shown with the invisible elements");
        s.set_setting(
            rv::SHOW_MARKERS_SETTING,
            seized_core::value::Value::Bool(true),
        )
        .unwrap();
        s.delete_revision_markers(&DeleteMarkersDialog {
            markers: true,
            data: false,
            project: true,
            error: None,
        })
        .unwrap();
        assert_eq!(clouds(&s, new), 0);
        assert!(
            s.session()
                .unwrap()
                .doc
                .of_class(rv::DELETION_CLASS)
                .next()
                .is_none()
        );
    }
}
