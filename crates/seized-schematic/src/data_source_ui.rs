//! The data source of an import (PRE-037, MFG-035): a delimited text, a table of a workbook or
//! a building model, chosen in the dialog and read as rows of cells.

use eframe::egui;
use seized_core::segment_import::read_text;
use seized_io::list_file::TableKind;

use crate::i18n::I18n;
use crate::picker::FileKind;
use crate::state::AppState;

/// The separator of a text source: blank, tab or any other single character.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Separator {
    Blank,
    Tab,
    Character,
}

/// A table of a workbook: what it is and its name.
type TableName = (TableKind, String);

/// What a data source is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Form {
    Workbook,
    /// A delimited text.
    Text,
    /// A building model: a row for each of its objects, a column for each property.
    Ifc,
}

impl Form {
    fn of(file: &str) -> Form {
        let extension = std::path::Path::new(file.trim())
            .extension()
            .map(|e| e.to_string_lossy().to_lowercase());
        match extension.as_deref() {
            Some("xlsx" | "xlsm") => Form::Workbook,
            Some("ifc") => Form::Ifc,
            _ => Form::Text,
        }
    }
}

/// Where the data comes from (PRE-037, MFG-035).
#[derive(Debug, Clone, PartialEq)]
pub struct Source {
    pub form: Form,
    pub file: String,
    /// The workbook's table; none: its first sheet.
    pub table: Option<TableName>,
    pub separator: Separator,
    pub character: String,
    /// The file's tables as last read: of a text, one without a name.
    pub read: Vec<(TableKind, String, Vec<Vec<String>>)>,
}

impl Source {
    pub fn new(file: &str) -> Source {
        Source {
            form: Form::of(file),
            file: file.to_string(),
            table: None,
            separator: Separator::Character,
            character: ";".into(),
            read: Vec::new(),
        }
    }

    pub fn read_file(&mut self) -> Result<(), String> {
        self.read.clear();
        let file = self.file.trim();
        if file.is_empty() {
            return Err("Choose the data source".into());
        }
        let bytes = std::fs::read(file).map_err(|e| format!("{file}: {e}"))?;
        self.read = match self.form {
            Form::Text => {
                let sep = match self.separator {
                    Separator::Blank => ' ',
                    Separator::Tab => '\t',
                    Separator::Character => self.character.chars().next().unwrap_or(';'),
                };
                let rows = read_text(&String::from_utf8_lossy(&bytes), sep);
                vec![(TableKind::Sheet, String::new(), rows)]
            }
            Form::Workbook => seized_io::list_file::read_xlsx_tables(&bytes)?,
            Form::Ifc => {
                let rows = seized_io::ifc_import::table(&String::from_utf8_lossy(&bytes))?;
                vec![(TableKind::Sheet, String::new(), rows)]
            }
        };
        if self.chosen().is_none() {
            self.table = None;
        }
        Ok(())
    }

    fn chosen(&self) -> Option<&(TableKind, String, Vec<Vec<String>>)> {
        match &self.table {
            Some((k, n)) if self.form == Form::Workbook => {
                self.read.iter().find(|t| (&t.0, &t.1) == (k, n))
            }
            _ => self.read.first(),
        }
    }

    pub fn rows(&self) -> &[Vec<String>] {
        self.chosen().map_or(&[], |t| &t.2)
    }

    /// The separator as an action names it: `tab`, `blank` or the character.
    pub fn separate_by(&mut self, delimiter: &str) {
        (self.separator, self.character) = match delimiter {
            "" | "tab" | "\\t" => (Separator::Tab, String::new()),
            "blank" | " " => (Separator::Blank, String::new()),
            d => (Separator::Character, d.to_string()),
        };
    }

    /// Chooses the workbook's table `name`: of a sheet or a named range, or with `filtered`
    /// the rows its filter shows.
    pub fn choose_table(&mut self, name: &str, filtered: bool) -> Result<(), String> {
        let mut named = self.read.iter().filter(|t| t.1 == name);
        let found = named.find(|t| (t.0 == TableKind::Filter) == filtered);
        let (kind, name, _) = found.ok_or_else(|| format!("No table {name}"))?;
        self.table = Some((*kind, name.clone()));
        Ok(())
    }
}

/// A table of a workbook as the dialog lists it.
fn table_title(i: &I18n, kind: TableKind, name: &str) -> String {
    match kind {
        TableKind::Sheet => name.to_string(),
        TableKind::Range => format!("{name} ({})", i.tr("Named range")),
        TableKind::Filter => format!("{name} ({})", i.tr("Filtered rows")),
    }
}

/// The data source's rows of a dialog's grid, for a source of one of `forms`; true when the
/// file must be read again.
pub fn source_rows(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    s: &mut Source,
    forms: &[Form],
) -> bool {
    let before = (s.form, s.file.clone(), s.separator, s.character.clone());
    ui.label(i.tr("Data source type"));
    ui.horizontal(|ui| {
        for form in forms {
            let name = match form {
                Form::Workbook => "Excel",
                Form::Text => "Text file",
                Form::Ifc => "IFC",
            };
            ui.radio_value(&mut s.form, *form, i.tr(name));
        }
    });
    ui.end_row();
    let l = ui.label(i.tr("Data source"));
    ui.horizontal(|ui| {
        ui.add(egui::TextEdit::singleline(&mut s.file).desired_width(300.0))
            .labelled_by(l.id);
        let b = ui.button("…");
        if crate::widgets::name_control(b, i.tr("Choose the data source")).clicked() {
            let kind = match s.form {
                Form::Text => FileKind::TextTable,
                Form::Workbook => FileKind::Workbook,
                Form::Ifc => FileKind::Ifc,
            };
            let old = std::path::Path::new(&s.file).parent();
            let at = old.filter(|p| p.is_dir()).unwrap_or(&state.projects_dir);
            if let Some(p) = state.picker.open_file(at, kind) {
                s.file = p.display().to_string();
            }
        }
    });
    ui.end_row();
    if s.form == Form::Text {
        ui.label(i.tr("Separator"));
        ui.horizontal(|ui| {
            for (v, n) in [
                (Separator::Blank, "Blank"),
                (Separator::Tab, "Tab"),
                (Separator::Character, "Other character"),
            ] {
                ui.radio_value(&mut s.separator, v, i.tr(n));
            }
            let field = egui::TextEdit::singleline(&mut s.character)
                .char_limit(1)
                .desired_width(24.0);
            let on = s.separator == Separator::Character;
            let r = ui.add_enabled(on, field);
            crate::widgets::name_control(r, i.tr("Separator"));
        });
        ui.end_row();
    } else if s.form == Form::Workbook {
        let l = ui.label(i.tr("Table"));
        let shown = s.chosen().map(|t| table_title(i, t.0, &t.1));
        let mut table = s.table.clone();
        egui::ComboBox::from_id_salt("source_table")
            .width(300.0)
            .selected_text(shown.unwrap_or_default())
            .show_ui(ui, |ui| {
                for (k, n, _) in &s.read {
                    let title = table_title(i, *k, n);
                    ui.selectable_value(&mut table, Some((*k, n.clone())), title);
                }
            })
            .response
            .labelled_by(l.id);
        s.table = table;
        ui.end_row();
    }
    before != (s.form, s.file.clone(), s.separator, s.character.clone())
}
