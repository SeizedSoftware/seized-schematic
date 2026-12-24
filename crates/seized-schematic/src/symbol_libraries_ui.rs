//! The project's symbol libraries (T3.2; spec MD-013): which libraries the project holds
//! copies of, with their preceding sign, default variant and synchronisation flag. Rows
//! are edited here and applied together on OK, as one undo step.

use crate::i18n::I18n;
use crate::state::AppState;
use seized_core::object::ObjectId;
use seized_core::project_symbols::{self, ProjectLibrary};
use seized_core::symbol::VariantName;
use seized_store::symbol_store;

/// One row of the table.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    /// The library object; none for a row added in this dialog.
    pub id: Option<ObjectId>,
    pub name: String,
    /// The name it had when the dialog opened: a different name replaces the library.
    pub loaded: Option<String>,
    pub prefix: String,
    pub default_variant: Option<VariantName>,
    pub synchronize: bool,
}

/// The dialog's state.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct LibrariesDialog {
    pub rows: Vec<Row>,
    pub removed: Vec<ObjectId>,
    pub selected: Option<usize>,
    /// Libraries in the symbol libraries folder.
    pub available: Vec<String>,
    /// Deleting row `.0` waits for confirmation: `.1` components use it (MD-013).
    pub confirm_delete: Option<(usize, usize)>,
    pub error: Option<String>,
}

/// One project library's update from its library file (DEV-021): what it would do.
#[derive(Debug, Clone, PartialEq)]
pub struct Pending {
    pub library: ProjectLibrary,
    /// The update, or why the library file could not be read.
    pub update: Result<project_symbols::Update, String>,
    pub chosen: bool,
}

/// The Update symbol libraries dialog (DEV-021): each library compared with its file.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct UpdateDialog {
    pub rows: Vec<Pending>,
    pub error: Option<String>,
}

impl AppState {
    /// The project's libraries compared with their files in the symbols folder; only
    /// `which` when given (DEV-021).
    pub fn library_updates(&self, which: impl Fn(&ProjectLibrary) -> bool) -> Vec<Pending> {
        let Some(doc) = self.session().map(|s| &s.doc) else {
            return Vec::new();
        };
        let available = symbol_store::available(&self.symbols_dir);
        project_symbols::libraries(doc)
            .into_iter()
            .filter(|l| which(l))
            .map(|l| {
                // The special library comes with the program, not as a file (ADR-0042).
                let update = if l.name == seized_core::connection_symbol::LIBRARY {
                    Ok(project_symbols::update_graphics(
                        doc,
                        l.id,
                        &seized_core::connection_symbol::library(),
                    ))
                } else if available.contains(&l.name) {
                    symbol_store::load_named(&self.symbols_dir, &l.name)
                        .map(|lib| project_symbols::update_graphics(doc, l.id, &lib))
                } else {
                    Err(format!(
                        "{} {}",
                        self.i18n.tr("No library file in"),
                        self.symbols_dir.display()
                    ))
                };
                Pending {
                    chosen: update.as_ref().is_ok_and(|u| !u.changes.is_empty()),
                    library: l,
                    update,
                }
            })
            .collect()
    }

    /// Applies the chosen updates as one step; how many symbols changed or arrived. What
    /// was left alone goes to the system messages.
    pub fn apply_library_updates(
        &mut self,
        rows: &[Pending],
        label: &str,
    ) -> Result<usize, String> {
        let mut changes = Vec::new();
        let mut messages = Vec::new();
        let mut count = 0;
        for r in rows.iter().filter(|r| r.chosen) {
            match &r.update {
                Ok(u) => {
                    changes.extend(u.changes.iter().cloned());
                    count += u.updated + u.added;
                    messages.extend(
                        u.messages
                            .iter()
                            .map(|m| format!("{}: {m}", r.library.name)),
                    );
                }
                Err(e) => messages.push(format!("{}: {e}", r.library.name)),
            }
        }
        let p = self.project.as_mut().ok_or("no project is open")?;
        p.session
            .commit_system(label, changes)
            .map_err(|e| e.to_string())?;
        for m in messages {
            self.report_error(m);
        }
        self.status = format!(
            "{count} {}",
            self.i18n.tr("symbol(s) updated from their libraries")
        );
        Ok(count)
    }

    /// MD-013: on opening, with synchronisation switched on, the libraries marked
    /// Synchronize are updated from their files (called by
    /// [`AppState::synchronize_master_data_on_open`], which checks the switch).
    pub(crate) fn synchronize_symbol_libraries(&mut self) {
        let rows: Vec<Pending> = self
            .library_updates(|l| l.synchronize)
            .into_iter()
            // A library whose file is not in this installation's folder is not an error.
            .filter(|r| r.update.is_ok())
            .collect();
        if rows.iter().any(|r| r.chosen)
            && let Err(e) = self.apply_library_updates(&rows, "Synchronize symbol libraries")
        {
            self.report_error(format!("Synchronizing symbol libraries failed: {e}"));
        }
    }

    /// The dialog for the open project, with the delivered libraries put into the symbol
    /// libraries folder first so they can be chosen.
    pub fn symbol_libraries_dialog(&mut self) -> Result<LibrariesDialog, String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let rows = project_symbols::libraries(doc)
            .into_iter()
            .map(|l| Row {
                id: Some(l.id),
                loaded: Some(l.name.clone()),
                name: l.name,
                prefix: l.prefix,
                default_variant: l.default_variant,
                synchronize: l.synchronize,
            })
            .collect();
        symbol_store::install_delivered(&self.symbols_dir)?;
        Ok(LibrariesDialog {
            rows,
            available: symbol_store::available(&self.symbols_dir),
            ..LibrariesDialog::default()
        })
    }

    /// Apply the dialog's rows to the project.
    pub fn apply_symbol_libraries(&mut self, d: &LibrariesDialog) -> Result<(), String> {
        if !self.can_edit() {
            return Err("the project is open read-only".into());
        }
        for (k, r) in d.rows.iter().enumerate() {
            if d.rows[..k].iter().any(|o| o.name == r.name) {
                return Err(format!("The symbol library {} is listed twice", r.name));
            }
        }
        let dir = self.symbols_dir.clone();
        let p = self.project.as_mut().ok_or("no project is open")?;
        let doc = &p.session.doc;
        let mut changes = Vec::new();
        for id in &d.removed {
            changes.extend(project_symbols::remove(doc, *id));
        }
        for r in &d.rows {
            let load = || symbol_store::load_named(&dir, &r.name);
            let id = match r.id {
                Some(id) => {
                    // DEV-020: only a library with every symbol and variant in use.
                    if r.loaded.as_deref() != Some(r.name.as_str()) {
                        let exchanged = project_symbols::exchange(doc, id, &load()?)
                            .map_err(|gaps| gaps.join("\n"))?;
                        changes.extend(exchanged);
                    }
                    id
                }
                None => {
                    let (id, c) = project_symbols::add(doc, p.root, &load()?)?;
                    changes.extend(c);
                    id
                }
            };
            let row = ProjectLibrary {
                // No option of the row: the library itself holds it.
                description: String::new(),
                id,
                name: r.name.clone(),
                prefix: r.prefix.clone(),
                default_variant: r.default_variant,
                synchronize: r.synchronize,
            };
            changes.extend(row.option_changes());
        }
        p.session
            .commit_system("Symbol libraries", changes)
            .map_err(|e| e.to_string())
    }
}

/// Show the dialog; true when it closes.
pub fn dialog_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut LibrariesDialog,
) -> bool {
    egui::Grid::new("symbol_libraries")
        .num_columns(5)
        .striped(true)
        .show(ui, |ui| {
            ui.label("");
            // The column titles name the cells for assistive technology.
            let heads: Vec<egui::Id> = [
                "Synchronize",
                "Preceding sign",
                "Symbol library",
                "Default variant",
            ]
            .into_iter()
            .map(|t| ui.strong(i.tr(t)).id)
            .collect();
            ui.end_row();
            let available = d.available.clone();
            for (k, r) in d.rows.iter_mut().enumerate() {
                if ui
                    .selectable_label(d.selected == Some(k), format!("{}", k + 1))
                    .clicked()
                {
                    d.selected = Some(k);
                }
                ui.checkbox(&mut r.synchronize, "").labelled_by(heads[0]);
                ui.add(egui::TextEdit::singleline(&mut r.prefix).desired_width(48.0))
                    .labelled_by(heads[1]);
                egui::ComboBox::from_id_salt(("symbol_library", k))
                    .selected_text(r.name.as_str())
                    .show_ui(ui, |ui| {
                        for name in &available {
                            ui.selectable_value(&mut r.name, name.clone(), name);
                        }
                    })
                    .response
                    .labelled_by(heads[2]);
                let shown = r.default_variant.map_or("", VariantName::label);
                egui::ComboBox::from_id_salt(("default_variant", k))
                    .selected_text(shown)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut r.default_variant, None, "");
                        for v in VariantName::LETTERS {
                            ui.selectable_value(&mut r.default_variant, Some(v), v.label());
                        }
                    })
                    .response
                    .labelled_by(heads[3]);
                ui.end_row();
            }
            // The empty row: choosing a library adds it.
            ui.label("");
            ui.label("");
            let add = ui.weak(i.tr("Add symbol library…")).id;
            let mut chosen = None;
            egui::ComboBox::from_id_salt("symbol_library_new")
                .selected_text("")
                .show_ui(ui, |ui| {
                    for name in &available {
                        if d.rows.iter().any(|r| &r.name == name) {
                            continue;
                        }
                        if ui.selectable_label(false, name).clicked() {
                            chosen = Some(name.clone());
                        }
                    }
                })
                .response
                .labelled_by(add);
            ui.end_row();
            if let Some(name) = chosen {
                d.rows.push(Row {
                    id: None,
                    loaded: None,
                    prefix: seized_core::symbol::SymbolLibrary::suggested_prefix(&name),
                    name,
                    default_variant: None,
                    synchronize: true,
                });
            }
        });
    if let Some((k, used)) = d.confirm_delete {
        ui.colored_label(
            ui.visuals().warn_fg_color,
            format!(
                "{used} {} {}. {}",
                i.tr("component(s) and form(s) use"),
                d.rows[k].name,
                i.tr("Delete it all the same?")
            ),
        );
        ui.horizontal(|ui| {
            if ui.button(i.tr("Yes")).clicked() {
                let row = d.rows.remove(k);
                d.removed.extend(row.id);
                d.confirm_delete = None;
                d.selected = None;
            }
            if ui.button(i.tr("No")).clicked() {
                d.confirm_delete = None;
            }
        });
    } else if ui
        .add_enabled(d.selected.is_some(), egui::Button::new(i.tr("Delete")))
        .clicked()
        && let Some(k) = d.selected
        && k < d.rows.len()
    {
        // MD-013: a library whose symbols are in use is deleted only when confirmed.
        let used = d.rows[k]
            .loaded
            .as_deref()
            .zip(state.session())
            .map_or(0, |(name, s)| project_symbols::usage(&s.doc, name).1);
        if used > 0 {
            d.confirm_delete = Some((k, used));
        } else {
            let row = d.rows.remove(k);
            d.removed.extend(row.id);
            d.selected = None;
        }
    }
    if let Some(e) = &d.error {
        ui.colored_label(ui.visuals().error_fg_color, e);
    }
    match crate::app::ok_cancel(ui, i, "OK") {
        Some(true) => match state.apply_symbol_libraries(d) {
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

/// The Update symbol libraries dialog (DEV-021); true when it closes.
pub fn update_ui(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, d: &mut UpdateDialog) -> bool {
    if d.rows.is_empty() {
        ui.weak(i.tr("The project holds no symbol library"));
    }
    egui::Grid::new("update_symbol_libraries")
        .num_columns(3)
        .striped(true)
        .show(ui, |ui| {
            for r in &mut d.rows {
                let enabled = r.update.as_ref().is_ok_and(|u| !u.changes.is_empty());
                ui.add_enabled(enabled, egui::Checkbox::new(&mut r.chosen, &r.library.name));
                match &r.update {
                    Ok(u) if u.changes.is_empty() => {
                        ui.weak(i.tr("Up to date"));
                    }
                    Ok(u) => {
                        ui.label(format!(
                            "{} {}, {} {}",
                            u.updated,
                            i.tr("changed"),
                            u.added,
                            i.tr("new")
                        ));
                    }
                    Err(e) => {
                        ui.colored_label(ui.visuals().error_fg_color, e);
                    }
                }
                let kept = r.update.as_ref().map_or(0, |u| u.messages.len());
                if kept > 0 {
                    ui.label(format!("{kept} {}", i.tr("kept"))).on_hover_text(
                        r.update
                            .as_ref()
                            .map(|u| u.messages.join("\n"))
                            .unwrap_or_default(),
                    );
                } else {
                    ui.label("");
                }
                ui.end_row();
            }
        });
    ui.weak(i.tr("Only graphics change: functions and their logic stay as they are"));
    crate::backstage::show_error(ui, &d.error);
    match crate::app::ok_cancel(ui, i, "Update") {
        Some(true) => {
            let rows = d.rows.clone();
            match state.apply_library_updates(&rows, "Update symbol libraries") {
                Ok(_) => true,
                Err(e) => {
                    d.error = Some(e);
                    false
                }
            }
        }
        Some(false) => true,
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use crate::actions::tests::test_state;
    use seized_core::component::LIBRARY_KEY;
    use seized_core::master_data::SYNC_SETTING;
    use seized_core::project_symbols;
    use seized_core::symbol::VariantName;
    use seized_core::symbol_starter;
    use seized_core::value::Value;
    use seized_geom::{Point, Shape, pt};
    use seized_store::symbol_store;

    /// Circles on variant B of symbol 1 in the library file `name` of `dir`.
    fn circles(dir: &std::path::Path, name: &str, n: usize) {
        let mut lib = symbol_starter::library();
        lib.name = name.into();
        let shapes = &mut lib
            .symbols
            .get_mut(&1)
            .unwrap()
            .variants
            .get_mut(&VariantName::B)
            .unwrap()
            .shapes;
        for k in 0..n {
            shapes.push(Shape::Circle {
                center: Point::new(k as f64, 0.0),
                radius: 1.0,
            });
        }
        let _ = std::fs::remove_dir_all(symbol_store::library_dir(dir, name));
        symbol_store::write(dir, &lib).unwrap();
    }

    #[test]
    fn libraries_are_exchanged_updated_and_synchronized() {
        // DEV-020: an exchange the components cannot follow is refused with a message; a
        // compatible one renames their library. DEV-021: changed graphics are taken over on
        // request, and (MD-013) on opening when synchronisation is switched on.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let symbols = tmp.path().join("symbols");
        s.set_setting(
            "user.symbols_dir",
            Value::Text(symbols.display().to_string()),
        )
        .unwrap();
        s.create_project(tmp.path(), "P").unwrap();
        let page = s
            .create_page("1", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        let coil = s
            .place_symbol(
                page,
                pt(100.0, 200.0),
                symbol_starter::NAME,
                1,
                VariantName::B,
            )
            .unwrap();
        let mut missing = symbol_starter::library();
        missing.name = "Missing".into();
        missing.symbols.remove(&1);
        symbol_store::write(&symbols, &missing).unwrap();
        circles(&symbols, "Other", 0);
        let mut d = s.symbol_libraries_dialog().unwrap();
        d.rows[0].name = "Missing".into();
        let refused = s.apply_symbol_libraries(&d).unwrap_err();
        assert!(
            refused.contains("Symbol 1, variant B, is used"),
            "{refused}"
        );
        d.rows[0].name = "Other".into();
        s.apply_symbol_libraries(&d).unwrap();
        let doc = &s.session().unwrap().doc;
        assert_eq!(doc.get(coil).unwrap().text(LIBRARY_KEY), "Other");
        // The file changes: one circle more.
        circles(&symbols, "Other", 1);
        // The special library is up to date with the program (ADR-0042): never proposed.
        let rows = s.library_updates(|_| true);
        // The single-line starter library (ADR-0107) and the special one, both unchanged.
        assert_eq!(rows.len(), 3);
        for r in &rows {
            assert_eq!(
                r.chosen,
                r.library.name == "Other",
                "{}: changed, so proposed",
                r.library.name
            );
        }
        assert_eq!(s.apply_library_updates(&rows, "Update").unwrap(), 1);
        let shapes = |s: &crate::state::AppState| {
            let doc = &s.session().unwrap().doc;
            project_symbols::find(doc, "Other", 1).unwrap().variants[&VariantName::B]
                .shapes
                .len()
        };
        let base = symbol_starter::library().symbols[&1].variants[&VariantName::B]
            .shapes
            .len();
        assert_eq!(shapes(&s), base + 1);
        assert!(
            s.library_updates(|_| true).iter().all(|r| !r.chosen),
            "up to date"
        );
        // Synchronisation on opening.
        s.set_setting(SYNC_SETTING, Value::Bool(true)).unwrap();
        circles(&symbols, "Other", 2);
        let path = s.project.as_ref().unwrap().path.clone();
        s.close_project();
        s.open_project(&path, seized_store::project_file::OpenMode::Default)
            .unwrap();
        assert_eq!(shapes(&s), base + 2, "synchronized on opening");
        // Switched off, nothing happens.
        s.set_setting(SYNC_SETTING, Value::Bool(false)).unwrap();
        circles(&symbols, "Other", 3);
        s.close_project();
        s.open_project(&path, seized_store::project_file::OpenMode::Default)
            .unwrap();
        assert_eq!(shapes(&s), base + 2);
    }
}
