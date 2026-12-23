//! The pages of the change-of-standard wizard (TRN-032…034, TRN-036…038).

use super::*;
use crate::picker::FileKind;

pub(super) fn show(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, w: &mut Wizard) {
    // The master data and symbol tables scroll themselves.
    match w.step {
        Step::MasterData => return master_data(state, ui, i, w),
        Step::Symbols => return symbols(state, ui, i, w),
        _ => {}
    }
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| match w.step {
            Step::Project => project(state, ui, i, w),
            Step::Rotation => rotation(state, ui, i, w),
            Step::Structure => structure(state, ui, i, w),
            Step::Numbering => numbering(state, ui, i, w),
            Step::MasterData | Step::Symbols => {}
        });
}

fn project(state: &AppState, ui: &mut egui::Ui, i: &I18n, w: &mut Wizard) {
    egui::Grid::new("std_project")
        .num_columns(2)
        .show(ui, |ui| {
            ui.label(i.tr("Source project"));
            let name = w
                .source
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default();
            ui.label(name).on_hover_text(w.source.display().to_string());
            ui.end_row();
            let l = ui.label(i.tr("Target project"));
            ui.text_edit_singleline(&mut w.target_name)
                .labelled_by(l.id);
            ui.end_row();
            let l = ui.label(i.tr("Storage location"));
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut w.target_dir).desired_width(420.0))
                    .labelled_by(l.id);
                crate::widgets::path_variable_menu(
                    ui,
                    i,
                    &state.project_path_vars(),
                    &mut w.target_dir,
                );
                if ui
                    .button("…")
                    .on_hover_text(i.tr("Choose a folder"))
                    .clicked()
                    && let Some(dir) = state.picker.pick_folder(&state.projects_dir)
                {
                    w.target_dir = dir.display().to_string();
                }
            });
            ui.end_row();
        });
    ui.add_space(8.0);
    ui.checkbox(
        &mut w.source_properties,
        i.tr("Apply project properties from the source project"),
    )
    .on_hover_text(i.tr(
        "Off: from the basic project. User-defined properties always come from the source project",
    ));
    ui.checkbox(
        &mut w.hide_point_designations,
        i.tr("Hide the connection point designations"),
    );
}

fn rotation(state: &AppState, ui: &mut egui::Ui, i: &I18n, w: &mut Wizard) {
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Basic project"));
        ui.add(egui::TextEdit::singleline(&mut w.basic_project).desired_width(420.0))
            .labelled_by(l.id);
        ui.menu_button("⏷", |ui| {
            for p in state.offered_basic_projects() {
                let name = p
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                if ui
                    .button(name)
                    .on_hover_text(p.display().to_string())
                    .clicked()
                {
                    w.basic_project = p.display().to_string();
                    ui.close();
                }
            }
        })
        .response
        .on_hover_text(i.tr("Basic projects used last and delivered ones"));
        crate::widgets::path_variable_menu(ui, i, &state.project_path_vars(), &mut w.basic_project);
        if ui
            .button("…")
            .on_hover_text(i.tr("Choose a basic project"))
            .clicked()
            && let Some(f) = state
                .picker
                .open_file(&state.templates_dir, FileKind::BasicProject)
        {
            w.basic_project = f.display().to_string();
        }
    });
    ui.label(i.tr("Offers its structure schemes and numbering formats in the later steps"));
    ui.add_space(8.0);
    for r in Rotation::ALL {
        if ui.radio(w.rotation == r, i.tr(r.label())).clicked() {
            w.set_rotation(r);
        }
    }
    ui.label(i.tr(
        "Graphics, panel layout, fluid power, P&I diagram, model view and report pages are never rotated",
    ));
}

/// Names a field of a table for screen readers: its column and its row.
pub(super) fn named(r: &egui::Response, role: egui::Role, column: &str, row: &str) {
    let label = format!("{column} {row}");
    r.widget_info(|| egui::WidgetInfo::labeled(role, true, &label));
}

fn master_data(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, w: &mut Wizard) {
    ui.label(i.tr("Without a new name, an item is copied unchanged"));
    let frames = state.plot_frame_names();
    let libraries = state.available_symbol_libraries();
    let chosen = |c: Category| -> Vec<String> {
        w.files
            .iter()
            .filter(|f| f.data.category() == c)
            .map(|f| f.data.name().to_string())
            .collect()
    };
    let files = [
        chosen(Category::PlotFrame),
        chosen(Category::Form),
        chosen(Category::SymbolLibrary),
    ];
    let fmt = state.display_format();
    let date = |t: Option<i64>| t.map(|t| fmt.date_time.date_time(t)).unwrap_or_default();
    let text = |k: usize, c: usize| {
        let r = &w.master[k];
        match c {
            0 => r.name.clone(),
            1 => i.tr(r.kind.label()).to_string(),
            // ISO text sorts by time.
            2 => format!("{:020}", r.modified.unwrap_or(0)),
            3 => r.new_name.clone(),
            _ => r.individual.to_string(),
        }
    };
    let order = sorted(ui, "std_master", w.master.len(), text);
    let types = &w.form_types;
    let master = &mut w.master;
    let mut file = None;
    table(
        state,
        ui,
        i,
        "std_master",
        &["Name", "Type", "Modified", "New name", "Individual"],
        &order,
        None,
        |ui, k, c| {
            let r = &mut master[k];
            match c {
                0 => {
                    ui.label(r.name.as_str());
                }
                1 => {
                    ui.label(i.tr(r.kind.label()));
                }
                2 => {
                    ui.label(date(r.modified));
                }
                3 => {
                    let names: Vec<&String> = match r.kind {
                        MasterKind::PlotFrame => frames.iter().chain(&files[0]).collect(),
                        MasterKind::Form => types
                            .iter()
                            .filter(|(_, t)| types.get(&r.name).is_none_or(|own| own == *t))
                            .map(|(n, _)| n)
                            .collect(),
                        MasterKind::SymbolLibrary => libraries.iter().chain(&files[2]).collect(),
                        MasterKind::FunctionLibrary => {
                            ui.weak(i.tr("the same in every standard"));
                            return;
                        }
                    };
                    let shown = if r.new_name.is_empty() {
                        "—".to_string()
                    } else {
                        r.new_name.clone()
                    };
                    let combo = egui::ComboBox::from_id_salt(("std_new", k))
                        .selected_text(shown)
                        .width(230.0)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut r.new_name, String::new(), "—");
                            let mut seen = std::collections::BTreeSet::new();
                            for n in names {
                                if *n != r.name && seen.insert(n) {
                                    ui.selectable_value(&mut r.new_name, n.clone(), n);
                                }
                            }
                        });
                    named(
                        &combo.response,
                        egui::Role::ComboBox,
                        i.tr("New name"),
                        &r.name,
                    );
                    if ui
                        .button("…")
                        .on_hover_text(i.tr("Choose a file"))
                        .clicked()
                    {
                        file = Some(k);
                    }
                }
                _ => {
                    if r.kind != MasterKind::SymbolLibrary {
                        return;
                    }
                    let response = ui.add_enabled(
                        r.replacement().is_some(),
                        egui::Checkbox::without_text(&mut r.individual),
                    );
                    let label = format!("{} {}", i.tr("Individual assignment"), r.name);
                    response
                        .on_hover_text(i.tr(
                            "On: symbols are assigned one by one in the step Symbols. Off: the whole library is substituted",
                        ))
                        .widget_info(|| {
                            egui::WidgetInfo::selected(
                                egui::Role::CheckBox,
                                true,
                                r.individual,
                                &label,
                            )
                        });
                }
            }
        },
    );
    if let Some(k) = file {
        w.error = choose_file(state, w, k).err();
    }
}

/// Replaces row `k` by the item of a file the user chooses (TRN-034).
fn choose_file(state: &AppState, w: &mut Wizard, k: usize) -> Result<(), String> {
    let Some(kind) = w.master.get(k).map(|r| r.kind) else {
        return Ok(());
    };
    let file = match kind {
        MasterKind::PlotFrame => state
            .picker
            .open_file(&state.plot_frames_dir, FileKind::PlotFrame),
        MasterKind::Form => state.picker.open_file_masks(
            &state.forms_dir,
            &[format!("*.{}", seized_core::form::EXTENSION)],
        ),
        MasterKind::SymbolLibrary => state
            .picker
            .open_file(&state.symbols_dir, FileKind::SymbolLibrary),
        MasterKind::FunctionLibrary => None,
    };
    let Some(file) = file else { return Ok(()) };
    let item = if kind == MasterKind::SymbolLibrary {
        let text =
            std::fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?;
        Some(Item {
            data: Data::Library(
                SymbolLibrary::from_exchange(&text)
                    .map_err(|e| format!("{}: {e}", file.display()))?,
            ),
            modified: None,
        })
    } else {
        seized_store::master_data_store::read_file(&file)?
    };
    match item {
        Some(item) if Some(item.data.category()) == kind.category() => {
            w.take_file(k, item);
            Ok(())
        }
        _ => Err(format!(
            "{}: not a {}",
            file.display(),
            kind.label().to_lowercase()
        )),
    }
}

fn symbols(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, w: &mut Wizard) {
    let text = |k: usize, c: usize| {
        let r = &w.libraries[k];
        match c {
            0 => r.source.clone(),
            1 => r.target.clone(),
            2 => r.scheme().map(|s| s.name.clone()).unwrap_or_default(),
            _ => i.tr(r.status.label()).to_string(),
        }
    };
    let order = sorted(ui, "std_symbols", w.libraries.len(), text);
    let rows = &mut w.libraries;
    let (mut edit, mut changed) = (None, false);
    table(
        state,
        ui,
        i,
        "std_symbols",
        &["Source library", "Target library", "Scheme", "Status"],
        &order,
        None,
        |ui, k, c| {
            let r = &mut rows[k];
            match c {
                0 => {
                    ui.label(r.source.as_str());
                }
                1 => {
                    ui.label(r.target.as_str());
                }
                2 => {
                    let shown = r
                        .scheme()
                        .map_or_else(|| i.tr("(none)").to_string(), |s| s.name.clone());
                    let combo = egui::ComboBox::from_id_salt(("std_scheme", k))
                        .selected_text(shown)
                        .show_ui(ui, |ui| {
                            for (n, s) in r.offered.iter().enumerate() {
                                changed |= ui
                                    .selectable_value(&mut r.chosen, Some(n), &s.name)
                                    .changed();
                            }
                        });
                    named(
                        &combo.response,
                        egui::Role::ComboBox,
                        i.tr("Scheme"),
                        &r.source,
                    );
                    if ui.button(i.tr("Scheme…")).clicked() {
                        edit = Some(k);
                    }
                }
                _ => status(ui, i, r.status),
            }
        },
    );
    if changed {
        state.check_libraries(w);
    }
    if let Some(k) = edit {
        w.editor = Some(state.open_scheme_editor(w, k));
    }
}

/// An assignment's status, its faults standing out.
pub(super) fn status(ui: &mut egui::Ui, i: &I18n, s: Status) {
    if s == Status::Ok {
        ui.label(i.tr(s.label()));
    } else {
        ui.colored_label(ui.visuals().warn_fg_color, i.tr(s.label()));
    }
}

/// The two buttons taking everything a step offers from one project, and the button of the
/// step's dialog, whether that was clicked.
fn taken_from(ui: &mut egui::Ui, i: &I18n, w: &Wizard, dialog: &str) -> (Option<From>, bool) {
    let mut from = None;
    let mut open = false;
    ui.horizontal(|ui| {
        if ui.button(i.tr("As in the source project")).clicked() {
            from = Some(From::Source);
        }
        if ui
            .add_enabled(
                w.basic.is_some(),
                egui::Button::new(i.tr("As in the basic project")),
            )
            .on_disabled_hover_text(i.tr("Choose a basic project in the step Rotation/flipping"))
            .clicked()
        {
            from = Some(From::Basic);
        }
        ui.separator();
        open = ui.button(i.tr(dialog)).clicked();
    });
    (from, open)
}

fn structure(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, w: &mut Wizard) {
    let (from, other) = taken_from(ui, i, w, "Other…");
    if let Some(from) = from {
        w.error = state.take_structure(w, from).err();
    }
    if other {
        w.signs_dialog = Some(w.signs.clone());
    }
    ui.add_space(8.0);
    // The settings the target would have: its signs, and the categories it offers.
    let mut settings = state.settings.clone();
    for (k, v) in &w.signs {
        // A refused sign is reported by Finish, which sets the same values.
        let _ = settings.set(k, v.clone());
    }
    let syntax = seized_core::page::PageStructure::from_settings(&settings)
        .map_or_else(|_| state.page_structure.syntax.clone(), |s| s.syntax);
    let swap = |state: &mut AppState, w: &mut Wizard| {
        std::mem::swap(&mut state.page_schemes, &mut w.page_schemes);
        std::mem::swap(&mut state.device_schemes, &mut w.device_schemes);
        state.target_schemes = !state.target_schemes;
    };
    swap(state, w);
    crate::info_page::page_structure_ui(
        state,
        ui,
        i,
        &mut w.structure,
        SchemeOrigin::Project,
        &syntax,
        &mut w.error,
    );
    ui.add_space(8.0);
    ui.label(egui::RichText::new(i.tr("Devices")).strong());
    crate::info_page::extended_reference_ui(ui, i, &mut w.structure.extended, true);
    crate::info_page::device_structures_ui(state, ui, i, &mut w.structure, &settings, &syntax);
    swap(state, w);
    // The user's own schemes are the user's, wherever they are edited.
    for (own, edited) in [
        (&mut state.page_schemes, &w.page_schemes),
        (&mut state.device_schemes, &w.device_schemes),
    ] {
        if own.of_origin(SchemeOrigin::User) != edited.of_origin(SchemeOrigin::User) {
            take_origin(own, edited, SchemeOrigin::User);
        }
    }
    signs_window(state, ui.ctx(), i, w);
}

/// The extended structure dialog (TRN-037): preceding signs and classification points.
fn signs_window(state: &AppState, ctx: &egui::Context, i: &I18n, w: &mut Wizard) {
    let Some(mut values) = w.signs_dialog.take() else {
        return;
    };
    let mut answer = None;
    egui::Window::new(i.tr("Extended project structure"))
        .collapsible(false)
        .resizable(false)
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            egui::Grid::new("std_signs").num_columns(2).show(ui, |ui| {
                for key in SIGN_SETTINGS {
                    let (Some(d), Some(v)) =
                        (state.settings.registry.get(key), values.get_mut(key))
                    else {
                        continue;
                    };
                    let l = ui.label(i.tr(d.label)).on_hover_text(i.tr(d.description));
                    match (v, &d.kind) {
                        (Value::Bool(b), _) => {
                            ui.checkbox(b, "").labelled_by(l.id);
                        }
                        (Value::Text(t), seized_core::settings::SettingType::Choice(all)) => {
                            egui::ComboBox::from_id_salt(key)
                                .selected_text(t.as_str())
                                .show_ui(ui, |ui| {
                                    for c in *all {
                                        ui.selectable_value(t, (*c).to_string(), *c);
                                    }
                                })
                                .response
                                .labelled_by(l.id);
                        }
                        (Value::Text(t), _) => {
                            ui.add(egui::TextEdit::singleline(t).desired_width(60.0))
                                .labelled_by(l.id);
                        }
                        _ => {}
                    }
                    ui.end_row();
                }
            });
            answer = crate::app::ok_cancel(ui, i, "OK");
        });
    match answer {
        Some(true) => w.signs = values,
        Some(false) => {}
        None => w.signs_dialog = Some(values),
    }
}

fn numbering(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, w: &mut Wizard) {
    ui.checkbox(&mut w.renumber, i.tr("Renumber devices"));
    ui.label(i.tr("The target's devices are numbered with these online numbering formats"));
    ui.add_space(8.0);
    let (from, formats) = taken_from(ui, i, w, "Numbering formats…");
    if let Some(from) = from {
        w.error = state.take_numbering(w, from).err();
    }
    if formats {
        w.formats_dialog = Some(Box::new(w.formats.clone()));
    }
    ui.add_space(8.0);
    egui::Grid::new("std_numbering")
        .num_columns(2)
        .show(ui, |ui| {
            let l = ui.label(i.tr("Device numbering"));
            let mut choose = None;
            egui::ComboBox::from_id_salt("std_formats")
                .selected_text(w.formats.scheme.as_deref().unwrap_or(i.tr("(own)")))
                .show_ui(ui, |ui| {
                    for name in w.formats.schemes.keys() {
                        if ui
                            .selectable_label(w.formats.scheme.as_ref() == Some(name), name)
                            .clicked()
                        {
                            choose = Some(name.clone());
                        }
                    }
                })
                .response
                .labelled_by(l.id);
            if let Some(name) = choose
                && let Some(s) = w.formats.schemes.get(&name).cloned()
            {
                w.formats.take_groups(&s.value);
                w.formats.scheme = Some(name);
            }
            ui.end_row();
            let l = ui.label(i.tr("Identifier set"));
            egui::ComboBox::from_id_salt("std_identifier_set")
                .selected_text(i.tr(&w.identifier_set))
                .show_ui(ui, |ui| {
                    for name in w.identifier_sets.keys() {
                        ui.selectable_value(&mut w.identifier_set, name.clone(), i.tr(name));
                    }
                })
                .response
                .on_hover_text(i.tr("The letters new devices of the target get"))
                .labelled_by(l.id);
            ui.end_row();
        });
    let Some(mut d) = w.formats_dialog.take() else {
        return;
    };
    let mut answer = None;
    egui::Window::new(i.tr("Numbering formats of the target project"))
        .collapsible(false)
        .resizable(false)
        .order(egui::Order::Foreground)
        .show(ui.ctx(), |ui| {
            answer = crate::numbering_ui::formats_editor(state, ui, i, &mut d);
        });
    match answer {
        Some(true) => match d.values() {
            Ok(_) => w.formats = *d,
            Err(e) => {
                d.error = Some(i.tr(&e).to_string());
                w.formats_dialog = Some(d);
            }
        },
        Some(false) => {}
        None => w.formats_dialog = Some(d),
    }
}
