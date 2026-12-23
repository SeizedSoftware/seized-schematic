//! Table settings of a library part's 2D window (T10.24, T14.25; spec HLIB-062): what a new
//! table holds and looks like, or a drawn one, its cells typed in place or imported from a
//! text, CSV or XML file.

use eframe::egui;
use seized_core::harness_table::{Font, Import, Rule, Table};
use seized_core::object::ObjectId;

use crate::harness_library_ui::Ask;
use crate::harness_window2d_ui::{Command, Pick, Window2d};
use crate::i18n::I18n;
use crate::state::AppState;
use crate::widgets::text_field;

/// The dialog's state.
#[derive(Debug, Clone, PartialEq)]
pub struct TableDialog {
    pub table: Table,
    /// The drawn table edited; none: a new one, placed by two clicks.
    pub group: Option<ObjectId>,
    pub file: String,
    pub separator: String,
    pub ignore: String,
    /// Column and row ranges as typed, e.g. "5-10"; empty takes all.
    pub columns: String,
    pub rows: String,
    pub message: Option<String>,
}

impl Default for TableDialog {
    fn default() -> TableDialog {
        TableDialog {
            table: Table::empty(2, 2),
            group: None,
            file: String::new(),
            separator: ";".into(),
            ignore: String::new(),
            columns: String::new(),
            rows: String::new(),
            message: None,
        }
    }
}

fn range(t: &str) -> Result<Option<(usize, usize)>, String> {
    if t.trim().is_empty() {
        return Ok(None);
    }
    let (a, b) = t.split_once(['-', '–']).unwrap_or((t, t));
    match (a.trim().parse(), b.trim().parse()) {
        (Ok(a), Ok(b)) if a >= 1 && a <= b => Ok(Some((a, b))),
        _ => Err("Type a range such as 5-10".into()),
    }
}

/// The rows of an XML table: the elements under the root, or under the first element that
/// holds several alike; a row's cells are its attributes and the texts of its elements.
fn xml_rows(text: &str) -> Result<Vec<Vec<String>>, String> {
    let doc = roxmltree::Document::parse(text).map_err(|e| e.to_string())?;
    let mut table = doc.root_element();
    loop {
        let mut inner = table.children().filter(roxmltree::Node::is_element);
        match (inner.next(), inner.next()) {
            // A single element around the rows, as in <export><table><row/>…
            (Some(only), None) if only.children().any(|c| c.has_children()) => table = only,
            _ => break,
        }
    }
    let said = |n: roxmltree::Node| -> String {
        let t: String = n
            .descendants()
            .filter(roxmltree::Node::is_text)
            .filter_map(|t| t.text())
            .collect();
        t.trim().to_string()
    };
    Ok(table
        .children()
        .filter(roxmltree::Node::is_element)
        .map(|row| {
            let mut cells: Vec<String> = row.attributes().map(|a| a.value().to_string()).collect();
            let inner = row.children().filter(roxmltree::Node::is_element);
            cells.extend(inner.map(said));
            if cells.is_empty() {
                cells.push(said(row));
            }
            cells
        })
        .collect())
}

impl TableDialog {
    pub fn of(group: ObjectId, table: Table) -> TableDialog {
        TableDialog {
            table,
            group: Some(group),
            ..TableDialog::default()
        }
    }

    /// Reads the dialog's file into its cells.
    pub fn import(&mut self) -> Result<(), String> {
        let file = std::path::Path::new(self.file.trim());
        let text = std::fs::read_to_string(file).map_err(|e| format!("{}: {e}", file.display()))?;
        let how = Import {
            separator: match self.separator.as_str() {
                "" | "tab" | "\\t" => '\t',
                s => s.chars().next().unwrap_or(';'),
            },
            ignore: self.ignore.chars().next(),
            columns: range(&self.columns)?,
            rows: range(&self.rows)?,
        };
        let xml = file
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("xml"));
        let cells = if xml {
            how.take(xml_rows(&text)?.into_iter())
        } else {
            seized_core::harness_table::import(&text, &how)
        };
        if cells.iter().all(Vec::is_empty) {
            return Err("The range holds no cells".into());
        }
        self.table.cells = cells;
        Ok(())
    }

    /// Makes the table `rows` × `columns`: cells are added empty or taken away at the end.
    fn resize(&mut self, rows: usize, columns: usize) {
        self.table.cells.resize(rows, Vec::new());
        for r in &mut self.table.cells {
            r.resize(columns, String::new());
        }
    }
}

/// The fields of a font: its size, face and style.
pub fn font_fields(ui: &mut egui::Ui, i: &I18n, salt: &str, f: &mut Font) {
    ui.add(
        egui::DragValue::new(&mut f.size)
            .range(0.1..=200.0)
            .speed(0.1)
            .suffix(" mm"),
    )
    .accessible_name(i.tr("Font size"));
    egui::ComboBox::from_id_salt(("font", salt))
        .selected_text(format!("{} {}", i.tr("Font"), f.font))
        .width(70.0)
        .show_ui(ui, |ui| {
            for n in 1..=seized_core::text::FONT_SLOTS {
                ui.selectable_value(&mut f.font, n, format!("{} {n}", i.tr("Font")));
            }
        })
        .response
        .accessible_name(i.tr("Font"));
    ui.checkbox(&mut f.bold, i.tr("Bold"));
    ui.checkbox(&mut f.italic, i.tr("Italic"));
}

/// A text above or below the table, drawn while its box is ticked.
fn caption(ui: &mut egui::Ui, i: &I18n, label: &str, text: &mut Option<String>, f: &mut Font) {
    ui.horizontal(|ui| {
        let mut on = text.is_some();
        if ui.checkbox(&mut on, i.tr(label)).changed() {
            *text = on.then(String::new);
        }
        if let Some(t) = text {
            ui.add(text_field(t, 160.0)).accessible_name(i.tr(label));
            font_fields(ui, i, label, f);
        }
    });
}

fn rule(ui: &mut egui::Ui, i: &I18n, label: &str, r: &mut Rule) {
    ui.checkbox(&mut r.shown, i.tr(label));
    ui.add(
        egui::DragValue::new(&mut r.thickness)
            .range(0.0..=5.0)
            .speed(0.01)
            .suffix(" mm"),
    )
    .accessible_name(format!("{}: {}", i.tr(label), i.tr("Line thickness")));
}

/// The dialog, while open.
pub fn window(ctx: &egui::Context, i: &I18n, w: &mut Window2d, asks: &mut Vec<Ask>) {
    let Some(mut d) = w.table.take() else { return };
    let mut open = true;
    let mut answer = None;
    egui::Window::new(i.tr("Table settings"))
        .id(egui::Id::unique("harness_table_settings"))
        .open(&mut open)
        .default_width(560.0)
        .show(ctx, |ui| {
            let t = &mut d.table;
            caption(ui, i, "Use title", &mut t.title, &mut t.title_font);
            caption(ui, i, "Use note", &mut t.note, &mut t.note_font);
            ui.horizontal(|ui| {
                ui.checkbox(&mut t.header, i.tr("Use header"));
                if t.header {
                    font_fields(ui, i, "header", &mut t.header_font);
                }
            });
            ui.horizontal(|ui| {
                ui.label(i.tr("Content"));
                font_fields(ui, i, "content", &mut t.content_font);
            });
            ui.horizontal(|ui| {
                ui.checkbox(&mut t.auto_size, i.tr("Auto size text"))
                    .on_hover_text(i.tr("Texts too large for their cell are made smaller"));
                ui.checkbox(&mut t.sorted, i.tr("Sort"));
                ui.add_enabled(
                    t.sorted,
                    egui::Checkbox::new(&mut t.numeric_sort, i.tr("Numeric sorting")),
                );
            });
            ui.horizontal(|ui| {
                rule(ui, i, "Border", &mut t.border);
                rule(ui, i, "Inner lines", &mut t.inner);
            });
            ui.separator();
            ui.horizontal_wrapped(|ui| {
                let l = ui.label(i.tr("File")).id;
                ui.add(text_field(&mut d.file, 200.0)).labelled_by(l);
                if ui.button("…").on_hover_text(i.tr("Browse…")).clicked() {
                    asks.push(Box::new(|s: &mut AppState| {
                        let kind = crate::picker::FileKind::Document;
                        let f = s.picker.open_file(&s.projects_dir, kind);
                        if let (Some(f), Some(w)) = (f, &mut s.harness_w2d)
                            && let Some(d) = &mut w.table
                        {
                            d.file = f.display().to_string();
                        }
                        Ok(())
                    }));
                }
                let l = ui.label(i.tr("Separator")).id;
                ui.add(text_field(&mut d.separator, 24.0)).labelled_by(l);
                for (sep, name) in [("tab", "Tab"), (";", ";"), (",", ","), (" ", "Space")] {
                    if ui
                        .selectable_label(d.separator == sep, i.tr(name))
                        .clicked()
                    {
                        d.separator = sep.into();
                    }
                }
                for (label, v, wid) in [
                    ("Ignore lines starting with", &mut d.ignore, 24.0),
                    ("Columns", &mut d.columns, 48.0),
                    ("Rows", &mut d.rows, 48.0),
                ] {
                    let l = ui.label(i.tr(label)).id;
                    ui.add(text_field(v, wid)).labelled_by(l);
                }
                if ui.button(i.tr("Import")).clicked() {
                    d.message = d.import().err();
                }
            });
            ui.separator();
            let (mut rows, mut columns) = (d.table.cells.len(), d.table.columns());
            ui.horizontal(|ui| {
                for (label, v) in [
                    ("Number of rows", &mut rows),
                    ("Number of columns", &mut columns),
                ] {
                    let l = ui.label(i.tr(label)).id;
                    ui.add(egui::DragValue::new(v).range(1..=200))
                        .labelled_by(l);
                }
            });
            d.resize(rows.max(1), columns.max(1));
            egui::ScrollArea::both().max_height(240.0).show(ui, |ui| {
                egui::Grid::new("w2d_table_cells").show(ui, |ui| {
                    for (r, row) in d.table.cells.iter_mut().enumerate() {
                        for (c, cell) in row.iter_mut().enumerate() {
                            ui.add(text_field(cell, 90.0)).accessible_name(format!(
                                "{}:{}",
                                r + 1,
                                c + 1
                            ));
                        }
                        ui.end_row();
                    }
                });
            });
            if let Some(m) = &d.message {
                ui.colored_label(ui.visuals().warn_fg_color, i.tr(m));
            }
            answer = crate::app::ok_cancel(ui, i, "OK");
        });
    match answer {
        Some(true) => match d.group {
            Some(g) => asks.push(Box::new(move |s: &mut AppState| {
                let cs = seized_core::harness_table::update(s.library_doc()?, g, &d.table)?;
                s.library_commit("Table", cs)
            })),
            None => w.start(Command::Pick(Pick::Table(Box::new(d.table)), Vec::new())),
        },
        Some(false) => {}
        None if open => w.table = Some(d),
        None => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_xml_file_gives_rows_of_attributes_and_elements() {
        let rows = xml_rows(
            "<export><pins><pin no='1'><name>A</name></pin><pin no='2'><name>B</name></pin></pins></export>",
        )
        .unwrap();
        assert_eq!(rows, [["1", "A"], ["2", "B"]]);
        assert_eq!(range("5-10"), Ok(Some((5, 10))));
        assert_eq!(range("7"), Ok(Some((7, 7))));
        assert!(range("x").is_err() && range("9-2").is_err());
    }
}
