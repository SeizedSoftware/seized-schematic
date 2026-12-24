//! The external data import wizard (spec HLIB-013 to HLIB-021): files, the type and property
//! table, the separators and ranges, the preview and the handling of existing parts.

use eframe::egui;
use seized_core::harness_library::ItemType;

use crate::picker::FileKind;
use crate::state::AppState;
use crate::widgets::text_field;

/// The import wizard's state (HLIB-013).
#[derive(Debug)]
pub struct ImportWizard {
    pub step: usize,
    pub data: String,
    pub header: String,
    pub template: String,
    pub item_type: ItemType,
    pub columns: Vec<seized_core::harness_import::Column>,
    /// The keyword and unit of the column being added.
    pub add: (String, String),
    /// The name and type of the free property being added.
    pub free: (String, String),
    pub settings: seized_core::harness_import::Settings,
    /// Typed: other separator, column range, row range.
    pub other: String,
    pub column_range: String,
    pub row_range: String,
    pub preview: Option<seized_core::harness_import::Read>,
    pub file: Option<seized_core::harness_import::File>,
    pub message: Option<String>,
}

impl Default for ImportWizard {
    fn default() -> Self {
        ImportWizard {
            step: 1,
            data: String::new(),
            header: String::new(),
            template: String::new(),
            item_type: ItemType::Connector,
            columns: Vec::new(),
            add: ("PartNumber".into(), String::new()),
            free: (String::new(), "text".into()),
            settings: Default::default(),
            other: String::new(),
            column_range: String::new(),
            row_range: String::new(),
            preview: None,
            file: None,
            message: None,
        }
    }
}

/// Where a file dialog starts: beside the file typed, else in the projects folder.
fn start_folder(state: &AppState, file: &str) -> std::path::PathBuf {
    std::path::Path::new(file.trim())
        .parent()
        .filter(|p| p.is_dir())
        .map_or_else(|| state.projects_dir.clone(), Into::into)
}

/// Asks for a file and writes `text` to it.
fn save(state: &AppState, i: &crate::i18n::I18n, wz: &mut ImportWizard, name: &str, text: &str) {
    let Some(path) =
        state
            .picker
            .save_file(&start_folder(state, &wz.data), name, FileKind::PartsText)
    else {
        return;
    };
    wz.message = Some(match std::fs::write(&path, text) {
        Ok(()) => format!("{} {}", i.tr("Saved"), path.display()),
        Err(e) => format!("{}: {e}", path.display()),
    });
}

/// Writes the delivered samples and the list of units to `folder` (HLIB-013).
fn write_samples(folder: &std::path::Path) -> Result<(), String> {
    use seized_core::harness_import as hi;
    let units = hi::units_text();
    for (name, text) in hi::SAMPLES
        .into_iter()
        .chain([("units.txt", units.as_str())])
    {
        let p = folder.join(name);
        std::fs::write(&p, text).map_err(|e| format!("{}: {e}", p.display()))?;
    }
    Ok(())
}

/// A 1-based inclusive range typed `a-b`, none when empty.
fn range(text: &str) -> Result<Option<(usize, usize)>, String> {
    let t = text.trim();
    if t.is_empty() {
        return Ok(None);
    }
    let (a, b) = t.split_once('-').unwrap_or((t, t));
    let n = |x: &str| {
        x.trim()
            .parse::<usize>()
            .map_err(|_| format!("'{t}' is not a range like 2-10"))
    };
    let (a, b) = (n(a)?, n(b)?);
    if a == 0 || b < a {
        return Err(format!("'{t}' is not a range like 2-10"));
    }
    Ok(Some((a, b)))
}

/// One frame of the import wizard (HLIB-013); true when the import ran.
pub fn wizard(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    wz: &mut ImportWizard,
) -> bool {
    use seized_core::harness_import as hi;
    let read_file = |p: &str| -> Result<hi::File, String> {
        let text = std::fs::read_to_string(p.trim()).map_err(|e| format!("{p}: {e}"))?;
        hi::parse(&text)
    };
    ui.label(format!("{} {} / 4", i.tr("Step"), wz.step));
    let mut finished = false;
    match wz.step {
        1 => {
            egui::Grid::new("import_files").show(ui, |ui| {
                for (label, file) in [
                    ("Data file", &mut wz.data),
                    ("Header file (optional)", &mut wz.header),
                    ("Template file (optional)", &mut wz.template),
                ] {
                    let l = ui.label(i.tr(label));
                    ui.add(text_field(file, 360.0)).labelled_by(l.id);
                    if ui.button(i.tr("Browse…")).clicked()
                        && let Some(p) = state
                            .picker
                            .open_file(&start_folder(state, file), FileKind::PartsText)
                    {
                        *file = p.display().to_string();
                    }
                    ui.end_row();
                }
            });
            if ui
                .button(i.tr("Save sample files…"))
                .on_hover_text(
                    i.tr("Writes example files and the list of units to a folder of your choice"),
                )
                .clicked()
                && let Some(folder) = state.picker.pick_folder(&state.projects_dir)
            {
                wz.message = Some(match write_samples(&folder) {
                    Ok(()) => format!("{} {}", i.tr("Saved"), folder.display()),
                    Err(e) => e,
                });
            }
            if ui.button(i.tr("Next")).clicked() {
                let r = (|| -> Result<(), String> {
                    let file = read_file(&wz.data)?;
                    let header = if wz.header.trim().is_empty() {
                        None
                    } else {
                        Some(read_file(&wz.header)?)
                    };
                    if !wz.template.trim().is_empty() {
                        let text = std::fs::read_to_string(wz.template.trim())
                            .map_err(|e| format!("{}: {e}", wz.template))?;
                        wz.settings = hi::apply_template(&wz.settings, &text)?;
                    }
                    // The type defaults to the head section; the columns to the file's.
                    let head = file
                        .head
                        .clone()
                        .or(header.as_ref().and_then(|h| h.head.clone()));
                    if let Some(t) = head.as_deref().and_then(hi::item_type_keyword) {
                        wz.item_type = t;
                    }
                    wz.columns = if file.columns.is_empty() {
                        header.map(|h| h.columns).unwrap_or_default()
                    } else {
                        file.columns.clone()
                    };
                    wz.file = Some(file);
                    Ok(())
                })();
                match r {
                    Ok(()) => {
                        wz.step = 2;
                        wz.message = None;
                    }
                    Err(e) => wz.message = Some(e),
                }
            }
        }
        2 => {
            ui.horizontal(|ui| {
                ui.label(i.tr("Part type"));
                egui::ComboBox::from_id_salt("import_type")
                    .selected_text(i.tr(wz.item_type.label()))
                    .show_ui(ui, |ui| {
                        for t in ItemType::ALL {
                            ui.selectable_value(&mut wz.item_type, *t, i.tr(t.label()));
                        }
                    })
                    .response
                    .accessible_name(i.tr("Part type"));
            });
            let mut remove = None;
            egui::Grid::new("import_columns")
                .striped(true)
                .show(ui, |ui| {
                    ui.strong(i.tr("Name"));
                    ui.strong(i.tr("Unit"));
                    ui.strong(i.tr("Property"));
                    ui.end_row();
                    for (k, c) in wz.columns.iter_mut().enumerate() {
                        ui.add(text_field(&mut c.name, 180.0))
                            .accessible_name(i.tr("Name"));
                        ui.add(text_field(&mut c.unit, 180.0))
                            .accessible_name(i.tr("Unit"));
                        ui.label(&c.keyword);
                        if ui.small_button(i.tr("Delete")).clicked() {
                            remove = Some(k);
                        }
                        ui.end_row();
                    }
                });
            if let Some(k) = remove {
                wz.columns.remove(k);
            }
            ui.horizontal(|ui| {
                egui::ComboBox::from_id_salt("import_add")
                    .selected_text(wz.add.0.as_str())
                    .show_ui(ui, |ui| {
                        for k in hi::keywords() {
                            ui.selectable_value(&mut wz.add.0, k.to_string(), k);
                        }
                    })
                    .response
                    .accessible_name(i.tr("Property"));
                ui.label(i.tr("Unit"));
                ui.add(text_field(&mut wz.add.1, 60.0))
                    .accessible_name(i.tr("Unit"));
                if crate::widgets::add_button(ui, i.tr("Add"), true) {
                    match hi::column_for(&wz.add.0, &wz.add.1) {
                        Ok(c) => wz.columns.push(c),
                        Err(e) => wz.message = Some(e),
                    }
                }
                if ui
                    .button(i.tr("Mandatory"))
                    .on_hover_text(i.tr("Adds every property the part type needs"))
                    .clicked()
                {
                    for c in hi::mandatory(wz.item_type) {
                        if !wz.columns.iter().any(|x| x.target == c.target) {
                            wz.columns.push(c);
                        }
                    }
                }
                if ui.button(i.tr("Save header file…")).clicked() {
                    let text = hi::header_text(wz.item_type, &wz.columns);
                    save(state, i, wz, "header.txt", &text);
                }
            });
            // HLIB-016: a column of a free property, with its type.
            ui.horizontal(|ui| {
                let l = ui.label(i.tr("Free property"));
                ui.add(text_field(&mut wz.free.0, 120.0)).labelled_by(l.id);
                egui::ComboBox::from_id_salt("import_free_type")
                    .selected_text(wz.free.1.as_str())
                    .show_ui(ui, |ui| {
                        for k in hi::custom_types() {
                            ui.selectable_value(&mut wz.free.1, k.to_string(), k);
                        }
                    })
                    .response
                    .accessible_name(i.tr("Type"));
                if crate::widgets::add_button(ui, i.tr("Add free property"), true) {
                    match hi::free_column(&wz.free.0, &wz.free.1, &wz.add.1) {
                        Ok(c) => {
                            wz.columns.push(c);
                            wz.free.0.clear();
                            wz.message = None;
                        }
                        Err(e) => wz.message = Some(e),
                    }
                }
            });
            ui.horizontal(|ui| {
                if ui.button(i.tr("Back")).clicked() {
                    wz.step = 1;
                }
                if ui.button(i.tr("Next")).clicked() {
                    wz.step = 3;
                }
            });
        }
        3 => {
            ui.horizontal(|ui| {
                ui.label(i.tr("Separator"));
                for (c, label) in [
                    (';', "Semicolon"),
                    (',', "Comma"),
                    ('\t', "Tab"),
                    ('|', "Bar"),
                ] {
                    ui.radio_value(&mut wz.settings.separator, c, i.tr(label));
                }
                ui.label(i.tr("other"));
                if ui
                    .add(text_field(&mut wz.other, 24.0))
                    .accessible_name(i.tr("Separator"))
                    .changed()
                    && let Some(c) = wz.other.chars().next()
                {
                    wz.settings.separator = c;
                }
            });
            egui::Grid::new("import_ranges").show(ui, |ui| {
                ui.label(i.tr("Ignore rows starting with"));
                let mut ig = wz.settings.ignore.map(String::from).unwrap_or_default();
                if ui
                    .add(text_field(&mut ig, 24.0))
                    .accessible_name(i.tr("Ignore rows starting with"))
                    .changed()
                {
                    wz.settings.ignore = ig.chars().next();
                }
                ui.end_row();
                ui.label(i.tr("Columns (e.g. 1-5)"));
                ui.add(text_field(&mut wz.column_range, 180.0))
                    .accessible_name(i.tr("Columns"));
                ui.end_row();
                ui.label(i.tr("Rows (e.g. 2-100)"));
                ui.add(text_field(&mut wz.row_range, 180.0))
                    .accessible_name(i.tr("Rows"));
                ui.end_row();
            });
            ui.horizontal(|ui| {
                if ui.button(i.tr("Back")).clicked() {
                    wz.step = 2;
                }
                if ui.button(i.tr("Next")).clicked() {
                    let r = (|| -> Result<hi::Read, String> {
                        wz.settings.columns = range(&wz.column_range)?;
                        wz.settings.rows = range(&wz.row_range)?;
                        wz.settings.item_type = Some(wz.item_type);
                        let file = wz.file.as_ref().ok_or("No data file")?;
                        let columns = state.harness_import_columns(&wz.columns);
                        hi::read_with(file, &columns, &wz.settings)
                    })();
                    match r {
                        Ok(p) => {
                            wz.preview = Some(p);
                            wz.step = 4;
                            wz.message = None;
                        }
                        Err(e) => wz.message = Some(e),
                    }
                }
            });
        }
        _ => {
            if let Some(p) = &wz.preview {
                egui::ScrollArea::vertical()
                    .id_salt("import_preview")
                    .max_height(240.0)
                    .show(ui, |ui| {
                        egui::Grid::new("import_preview_rows")
                            .striped(true)
                            .show(ui, |ui| {
                                ui.strong(i.tr("Row"));
                                ui.strong(i.tr("Part number"));
                                ui.strong(i.tr("Variant"));
                                ui.strong(i.tr("Category"));
                                ui.end_row();
                                for r in &p.rows {
                                    ui.label(r.line.to_string());
                                    ui.label(&r.number);
                                    ui.label(&r.variant);
                                    ui.label(&r.category);
                                    ui.end_row();
                                }
                            });
                        for (line, why) in &p.rejected {
                            ui.colored_label(
                                ui.visuals().warn_fg_color,
                                format!("{} {line}: {why}", i.tr("Rejected row")),
                            );
                        }
                    });
            }
            ui.horizontal(|ui| {
                ui.label(i.tr("Existing parts"));
                use hi::Existing::*;
                for (e, label) in [
                    (Overwrite, "Overwrite existing"),
                    (DoNotChange, "Do not change"),
                    (DeleteExisting, "Delete existing"),
                ] {
                    ui.radio_value(&mut wz.settings.existing, e, i.tr(label));
                }
            });
            ui.horizontal(|ui| {
                if ui.button(i.tr("Save settings…")).clicked() {
                    let text = hi::template_text(&wz.settings);
                    save(state, i, wz, "template.txt", &text);
                }
                if ui.button(i.tr("Back")).clicked() {
                    wz.step = 3;
                }
                if ui.button(i.tr("Import")).clicked() {
                    let file = wz.file.clone().unwrap_or_default();
                    match state.import_harness_data(&file, &wz.columns, &wz.settings) {
                        Ok(r) => {
                            let c = r.counts;
                            state.status = format!(
                                "{} {}, {} {}, {} {}, {} {}",
                                i.tr("Created"),
                                c.created,
                                i.tr("changed"),
                                c.changed,
                                i.tr("kept"),
                                c.unchanged,
                                i.tr("deleted"),
                                c.deleted
                            );
                            finished = true;
                        }
                        Err(e) => wz.message = Some(e),
                    }
                }
            });
        }
    }
    if let Some(m) = &wz.message {
        ui.label(m.as_str());
    }
    finished
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::harness_pins as pn;

    #[test]
    fn the_import_wizard_reads_with_its_own_columns() {
        use seized_core::harness_import as hi;
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_harness_library(tmp.path(), "Lib", "").unwrap();
        let file = hi::parse("W-1;Wires;AWG 20;1.6;4\n").unwrap();
        let mut columns = hi::mandatory(ItemType::Wire);
        columns[3].unit = "mm".into();
        let settings = hi::Settings {
            item_type: Some(ItemType::Wire),
            ..hi::Settings::default()
        };
        // HLIB-016: a free length without a unit gets the unit settings'.
        s.settings
            .set(
                "user.display.length_unit",
                seized_core::value::Value::Text("cm".into()),
            )
            .unwrap();
        columns.push(hi::free_column("Strip", "length", "").unwrap());
        let r = s.import_harness_data(&file, &columns, &settings).unwrap();
        assert_eq!(r.counts.created, 1);
        let doc = &s.harness_library.as_ref().unwrap().db.session.doc;
        let w = seized_core::parts::find(doc, "W-1", "").unwrap();
        assert_eq!(w.text(pn::AWG_KEY), "20");
        let free = seized_core::harness_part_extras::free_properties(w);
        assert_eq!(free[0].value, "4 cm");
        assert_eq!(range("2-10").unwrap(), Some((2, 10)));
        assert!(range("5-2").is_err());
    }

    #[test]
    fn the_samples_and_the_units_are_written() {
        let tmp = tempfile::tempdir().unwrap();
        write_samples(tmp.path()).unwrap();
        let units = std::fs::read_to_string(tmp.path().join("units.txt")).unwrap();
        assert!(
            units.lines().any(|l| l.starts_with("Length: mm")),
            "{units}"
        );
        assert!(tmp.path().join("wires-header.txt").is_file());
    }
}
