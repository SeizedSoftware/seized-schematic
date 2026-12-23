//! The referenced file storage dialog (T2.20; spec PAGE-026; ADR-0013): every file the
//! project refers to (external document pages, hyperlinked files, images), when the original
//! and the stored copy changed last, how it is stored, and a box to copy it into the project.

use eframe::egui;
use seized_core::files::{FileRef, Storage};
use seized_core::format::Choice as _;
use seized_store::referenced::{self, Kind, Reference};

use crate::i18n::I18n;
use crate::state::{AppState, Dialog};
use crate::table::Sort;

/// One file: every object referring to it the same way.
#[derive(Debug, Clone, PartialEq)]
pub struct FileRow {
    pub kind: Kind,
    pub file: FileRef,
    pub users: Vec<Reference>,
    /// What the File column shows: the original, else the stored copy.
    pub shown: String,
    pub original_modified: Option<i64>,
    pub stored_modified: Option<i64>,
    /// The original exists, so the file can be copied (again).
    pub can_copy: bool,
    pub copy: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ReferencedFilesDialog {
    pub rows: Vec<FileRow>,
    pub sort: Sort,
    /// Asking before stored copies of manually copied files are overwritten.
    pub confirm: bool,
    pub error: Option<String>,
    /// The dialog it was opened from, shown again when it closes.
    pub back: Option<Box<Dialog>>,
}

const COLUMNS: [&str; 6] = [
    "File",
    "Reference type",
    "Modified (reference)",
    "Modified (stored copy)",
    "Storage",
    "Copy",
];

impl AppState {
    /// The files of the open project, one row per file (PAGE-026).
    pub fn referenced_files(&self) -> Vec<FileRow> {
        let (Some(p), Some(s)) = (self.project.as_ref(), self.session()) else {
            return Vec::new();
        };
        let vars = self.project_path_vars();
        let mut rows: Vec<FileRow> = Vec::new();
        for r in referenced::references(&s.doc) {
            if let Some(row) = rows
                .iter_mut()
                .find(|row| row.kind == r.kind && row.file == r.file)
            {
                row.users.push(r);
                continue;
            }
            let stored = r.is_stored().then(|| r.path(&p.path, &vars));
            let original = r.original(&vars);
            rows.push(FileRow {
                kind: r.kind,
                file: r.file.clone(),
                shown: original
                    .as_ref()
                    .or(stored.as_ref())
                    .map(|f| f.display().to_string())
                    .unwrap_or_default(),
                original_modified: original.as_deref().and_then(referenced::modified),
                stored_modified: stored.as_deref().and_then(referenced::modified),
                can_copy: original.is_some_and(|f| f.is_file()),
                copy: false,
                users: vec![r],
            });
        }
        rows.sort_by(|a, b| a.shown.cmp(&b.shown));
        rows
    }

    /// Opens the dialog; `back` is shown again when it closes.
    pub fn open_referenced_files(&mut self, back: Option<Dialog>) {
        self.dialog = Some(Dialog::ReferencedFiles(ReferencedFilesDialog {
            rows: self.referenced_files(),
            sort: None,
            confirm: false,
            error: None,
            back: back.map(Box::new),
        }));
    }

    /// Copies the ticked files into the project as one undoable step: each becomes manually
    /// copied, a stored copy is updated from its original (PAGE-026).
    pub fn store_referenced_files(&mut self, rows: &[FileRow]) -> Result<usize, String> {
        let vars = self.project_path_vars();
        let p = self.project.as_mut().ok_or("no project is open")?;
        let mut stored_all = Vec::new();
        let mut n = 0;
        for row in rows.iter().filter(|r| r.copy && r.can_copy) {
            let stored =
                referenced::store(&p.path, &row.users[0], &vars).map_err(|e| e.to_string())?;
            for u in &row.users {
                stored_all.push((u.clone(), stored.clone()));
            }
            n += 1;
        }
        let changes = referenced::store_changes(&p.session.doc, &stored_all);
        if n > 0 {
            let label = self.i18n.tr("Store referenced files").to_string();
            // How a file is stored is read-only: a system change (ADR-0013).
            p.session
                .commit_system(&label, changes)
                .map_err(|e| e.to_string())?;
        }
        self.status = format!("Stored {n} file(s)");
        Ok(n)
    }
}

/// The dialog's contents; true when it closes.
pub fn referenced_files_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut ReferencedFilesDialog,
) -> bool {
    let fmt = state.display_format();
    let mut order: Vec<usize> = (0..d.rows.len()).collect();
    if let Some((col, descending)) = d.sort {
        let key = |r: &FileRow| match col {
            0 => r.shown.clone(),
            1 => i.tr(r.kind.name()).to_string(),
            2 => format!("{:020}", r.original_modified.unwrap_or(0)),
            3 => format!("{:020}", r.stored_modified.unwrap_or(0)),
            4 => format!("{}", r.file.storage.code()),
            _ => format!("{}", r.copy),
        };
        order.sort_by_key(|n| key(&d.rows[*n]));
        if descending {
            order.reverse();
        }
    }
    let titles: Vec<String> = COLUMNS.iter().map(|c| i.tr(c).to_string()).collect();
    let mut memory = state.table_memory("referenced_files");
    let mut select: Option<bool> = None;
    let rows = &mut d.rows;
    egui::ScrollArea::vertical()
        .max_height(360.0)
        .show(ui, |ui| {
            let out = crate::table::show(
                ui,
                i,
                "referenced_files",
                &titles,
                d.sort,
                &mut memory,
                order.len(),
                None,
                crate::table::Features::default(),
                |ui, r, c| {
                    let row = &mut rows[order[r]];
                    let date = |t: Option<i64>| t.map(|t| fmt.date_time.date_time(t));
                    let response = match c {
                        0 => ui.label(&row.shown),
                        1 => ui.label(i.tr(row.kind.name())),
                        2 => ui.label(date(row.original_modified).unwrap_or_default()),
                        3 => ui.label(date(row.stored_modified).unwrap_or_default()),
                        4 => ui.label(i.tr(row.file.storage.name())),
                        _ => ui
                            .add_enabled(row.can_copy, egui::Checkbox::without_text(&mut row.copy))
                            .on_disabled_hover_text(i.tr("The original file is not available")),
                    };
                    if c == 5 {
                        response.widget_info(|| {
                            egui::WidgetInfo::selected(
                                egui::Role::CheckBox,
                                row.can_copy,
                                row.copy,
                                format!("{} {}", i.tr("Copy"), row.shown),
                            )
                        });
                    }
                    // PAGE-026: select all, deselect all.
                    response.context_menu(|ui| {
                        if ui.button(i.tr("Select all")).clicked() {
                            select = Some(true);
                            ui.close();
                        }
                        if ui.button(i.tr("Deselect all")).clicked() {
                            select = Some(false);
                            ui.close();
                        }
                    });
                },
            );
            if out.memory_changed {
                state.set_table_memory("referenced_files", memory.clone());
            }
            if let Some(sort) = out.sort_changed {
                d.sort = sort;
            }
        });
    if let Some(all) = select {
        for row in d.rows.iter_mut().filter(|r| r.can_copy) {
            row.copy = all;
        }
    }
    if d.rows.is_empty() {
        ui.weak(i.tr("The project refers to no files"));
    }
    if let Some(e) = &d.error {
        ui.colored_label(ui.visuals().error_fg_color, e);
    }
    let overwrite = d
        .rows
        .iter()
        .filter(|r| r.copy && r.file.storage == Storage::Manual)
        .count();
    let close = |state: &mut AppState, d: &mut ReferencedFilesDialog| {
        if let Some(back) = d.back.take() {
            state.dialog = Some(*back);
        }
        true
    };
    if d.confirm {
        ui.label(format!(
            "{} ({overwrite})",
            i.tr("Overwrite the stored copies of manually copied files?")
        ));
        return match crate::app::ok_cancel(ui, i, "Overwrite") {
            Some(true) => match state.store_referenced_files(&d.rows) {
                Ok(_) => close(state, d),
                Err(e) => {
                    d.error = Some(e);
                    d.confirm = false;
                    false
                }
            },
            Some(false) => {
                d.confirm = false;
                false
            }
            None => false,
        };
    }
    match crate::app::ok_cancel(ui, i, "OK") {
        Some(true) if overwrite > 0 => {
            d.confirm = true;
            false
        }
        Some(true) => match state.store_referenced_files(&d.rows) {
            Ok(_) => close(state, d),
            Err(e) => {
                d.error = Some(e);
                false
            }
        },
        Some(false) => close(state, d),
        None => false,
    }
}
