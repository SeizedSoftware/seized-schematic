//! The wizards exporting model data to a model exchange file and importing it (ECM-030,
//! ECA-069): what goes along, then the file; the file, then what it holds and how it is
//! taken over. The work is `config_exchange_ui`'s.

use std::path::{Path, PathBuf};

use eframe::egui;
use seized_core::config_exchange::{EXTENSION, Mode};
use seized_core::config_model::{self as cm, AssemblyKind};
use seized_core::object::{Document, ObjectId};

use crate::config_workbench_ui::Ask;
use crate::i18n::I18n;
use crate::picker::FileKind;
use crate::state::AppState;

/// Exporting model data: what was entered.
#[derive(Debug, Clone, Default)]
pub struct Export {
    /// Whether the second page, the file, is shown.
    pub second: bool,
    /// The libraries and projects ticked; none: the whole model.
    pub chosen: Vec<String>,
    /// The units left out, by absolute name.
    pub excluded: Vec<String>,
    pub file: String,
}

/// Importing model data: what was entered.
#[derive(Debug, Clone)]
pub struct Import {
    /// The libraries and projects the file holds, once it was read: the second page.
    pub offered: Option<Vec<String>>,
    pub file: String,
    pub chosen: Vec<String>,
    pub mode: Mode,
    pub base: String,
}

impl Default for Import {
    fn default() -> Self {
        Import {
            offered: None,
            file: String::new(),
            chosen: Vec::new(),
            // The one that cannot lose anything and needs nothing more to be said.
            mode: Mode::Add,
            base: String::new(),
        }
    }
}

/// A file's field with its browse button; `ask` is told the file chosen.
fn file_row(
    ui: &mut egui::Ui,
    i: &I18n,
    label: &str,
    file: &mut String,
    save: bool,
    asks: &mut Vec<Ask>,
    set: fn(&mut AppState, String) -> Result<(), String>,
) {
    ui.horizontal(|ui| {
        let l = ui.label(i.tr(label));
        ui.add(egui::TextEdit::singleline(file).desired_width(320.0))
            .labelled_by(l.id);
        if ui.button(i.tr("Browse…")).clicked() {
            let name = match file.trim() {
                "" => format!("model.{EXTENSION}"),
                f => Path::new(f)
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default(),
            };
            asks.push(Box::new(move |s: &mut AppState| {
                let start = s.config_base_dir();
                let kind = FileKind::ModelExchange;
                let p = if save {
                    s.picker.save_file(&start, &name, kind)
                } else {
                    s.picker.open_file(&start, kind)
                };
                match p {
                    Some(p) => set(s, p.display().to_string()),
                    None => Ok(()),
                }
            }));
        }
    });
}

/// The units below `of` with their check boxes; an unticked one is left out with all in it.
fn units(ui: &mut egui::Ui, doc: &Document, of: ObjectId, excluded: &mut Vec<String>) {
    let mut kids: Vec<_> = doc
        .children(of)
        .filter(|o| o.class == cm::UNIT_CLASS)
        .collect();
    kids.sort_by_key(|o| cm::name(o).to_string());
    for u in kids {
        let name = cm::absolute_name(doc, u.id);
        let mut on = !excluded.contains(&name);
        if ui.checkbox(&mut on, cm::name(u)).changed() {
            excluded.retain(|x| *x != name && !x.starts_with(&format!("{name}.")));
            if !on {
                excluded.push(name);
            }
        }
        if on {
            ui.indent(u.id, |ui| units(ui, doc, u.id, excluded));
        }
    }
}

/// What is exported: each library and project with its units. A library another one ticked
/// needs goes along, which its own mark shows.
fn export_contents(ui: &mut egui::Ui, i: &I18n, doc: &Document, e: &mut Export) {
    ui.label(i.tr("Libraries and projects to export; none ticked: the whole model"));
    let needed: Vec<String> = {
        let mut seeds = e.chosen.clone();
        for a in cm::assemblies(doc, AssemblyKind::Project) {
            if e.chosen.iter().any(|c| c == cm::name(a)) {
                seeds.extend(cm::imports(a));
            }
        }
        cm::with_dependencies(doc, &seeds)
    };
    egui::ScrollArea::vertical()
        .id_salt("config_export_contents")
        .max_height(320.0)
        .show(ui, |ui| {
            for a in [AssemblyKind::Library, AssemblyKind::Project]
                .into_iter()
                .flat_map(|k| cm::assemblies(doc, k))
            {
                let name = cm::name(a);
                let mut on = e.chosen.iter().any(|c| c == name);
                let along = !on && needed.iter().any(|n| n == name);
                let r = ui.add(egui::Checkbox::new(&mut on, name).indeterminate(along));
                if along {
                    r.clone()
                        .on_hover_text(i.tr("Goes along: something ticked needs it"));
                }
                if r.changed() {
                    e.chosen.retain(|c| c != name);
                    if on {
                        e.chosen.push(name.to_string());
                    }
                }
                if on || along || e.chosen.is_empty() {
                    ui.indent(a.id, |ui| units(ui, doc, a.id, &mut e.excluded));
                }
            }
        });
}

/// The export wizard; whether it stays open.
fn export(
    ui: &mut egui::Ui,
    i: &I18n,
    doc: &Document,
    e: &mut Export,
    asks: &mut Vec<Ask>,
) -> bool {
    if e.second {
        file_row(ui, i, "File", &mut e.file, true, asks, |s, f| {
            if let Some(e) = s.exchange()?.export.as_mut() {
                e.file = f;
            }
            Ok(())
        });
    } else {
        export_contents(ui, i, doc, e);
    }
    let mut open = true;
    ui.separator();
    ui.horizontal(|ui| {
        if e.second && ui.button(i.tr("Back")).clicked() {
            e.second = false;
        }
        if !e.second && ui.button(i.tr("Next")).clicked() {
            e.second = true;
        } else if e.second
            && ui
                .add_enabled(!e.file.trim().is_empty(), egui::Button::new(i.tr("Finish")))
                .clicked()
        {
            let e = e.clone();
            asks.push(Box::new(move |s: &mut AppState| {
                s.export_config_model(Path::new(e.file.trim()), &e.chosen, &e.excluded)?;
                s.exchange()?.export = None;
                Ok(())
            }));
        }
        open = !ui.button(i.tr("Cancel")).clicked();
    });
    open
}

/// The import wizard; whether it stays open.
fn import(ui: &mut egui::Ui, i: &I18n, m: &mut Import, asks: &mut Vec<Ask>) -> bool {
    let mut open = true;
    match &m.offered {
        None => {
            file_row(ui, i, "File", &mut m.file, false, asks, |s, f| {
                if let Some(m) = s.exchange()?.import.as_mut() {
                    m.file = f;
                }
                Ok(())
            });
        }
        Some(names) => {
            ui.label(i.tr("Libraries and projects"));
            egui::ScrollArea::vertical()
                .id_salt("config_import_contents")
                .max_height(240.0)
                .show(ui, |ui| {
                    for n in names {
                        let mut on = m.chosen.contains(n);
                        if ui.checkbox(&mut on, n).changed() {
                            m.chosen.retain(|c| c != n);
                            if on {
                                m.chosen.push(n.clone());
                            }
                        }
                    }
                });
            ui.separator();
            for (mode, label, what) in [
                (
                    Mode::Add,
                    "Add",
                    "What is new is added; nothing is overwritten or deleted",
                ),
                (
                    Mode::Overwrite,
                    "Overwrite",
                    "The model becomes what the file holds; what the file does not have is deleted",
                ),
                (
                    Mode::Merge,
                    "Add/overwrite (merge)",
                    "The changes of both sides since the common back-end are brought together",
                ),
            ] {
                ui.radio_value(&mut m.mode, mode, i.tr(label))
                    .on_hover_text(i.tr(what));
            }
            if m.mode == Mode::Merge {
                file_row(
                    ui,
                    i,
                    "Common back-end",
                    &mut m.base,
                    false,
                    asks,
                    |s, f| {
                        if let Some(m) = s.exchange()?.import.as_mut() {
                            m.base = f;
                        }
                        Ok(())
                    },
                );
            }
        }
    }
    ui.separator();
    ui.horizontal(|ui| {
        if m.offered.is_some() && ui.button(i.tr("Back")).clicked() {
            m.offered = None;
        } else if m.offered.is_none() {
            let ready = !m.file.trim().is_empty();
            if ui
                .add_enabled(ready, egui::Button::new(i.tr("Next")))
                .clicked()
            {
                asks.push(Box::new(AppState::offer_config_import));
            }
        } else {
            let ready =
                !m.chosen.is_empty() && (m.mode != Mode::Merge || !m.base.trim().is_empty());
            if ui
                .add_enabled(ready, egui::Button::new(i.tr("Finish")))
                .clicked()
            {
                let m = m.clone();
                asks.push(Box::new(move |s: &mut AppState| {
                    let base = (m.mode == Mode::Merge).then(|| PathBuf::from(m.base.trim()));
                    s.import_config_model(
                        Path::new(m.file.trim()),
                        &m.chosen,
                        m.mode,
                        base.as_deref(),
                    )?;
                    s.exchange()?.import = None;
                    Ok(())
                }));
            }
        }
        open = !ui.button(i.tr("Cancel")).clicked();
    });
    open
}

/// The two wizards, while they are open.
pub(crate) fn show(
    ctx: &egui::Context,
    i: &I18n,
    doc: &Document,
    x: &mut crate::config_exchange_ui::ExchangeState,
    message: Option<&str>,
    asks: &mut Vec<Ask>,
) {
    let problem = |ui: &mut egui::Ui| {
        if let Some(m) = message {
            ui.colored_label(ui.visuals().warn_fg_color, m);
        }
    };
    if let Some(e) = x.export.as_mut() {
        let open = egui::Window::new(i.tr("Export model data"))
            .id(egui::Id::unique("config_export_wizard"))
            .default_pos(ctx.content_rect().center() - egui::vec2(230.0, 200.0))
            .collapsible(false)
            .resizable(false)
            .default_width(460.0)
            .show(ctx, |ui| {
                let open = export(ui, i, doc, e, asks);
                problem(ui);
                open
            });
        if open.and_then(|r| r.inner) == Some(false) {
            x.export = None;
        }
    }
    if let Some(m) = x.import.as_mut() {
        let open = egui::Window::new(i.tr("Import model data"))
            .id(egui::Id::unique("config_import_wizard"))
            .default_pos(ctx.content_rect().center() - egui::vec2(230.0, 200.0))
            .collapsible(false)
            .resizable(false)
            .default_width(460.0)
            .show(ctx, |ui| {
                let open = import(ui, i, m, asks);
                problem(ui);
                open
            });
        if open.and_then(|r| r.inner) == Some(false) {
            x.import = None;
        }
    }
}
