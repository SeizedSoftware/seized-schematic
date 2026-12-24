//! Choosing single settings for an export and an import, and the page of the open harness
//! document in the settings dialog (spec HDOC-060, HLIB-065).

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use eframe::egui;
use seized_core::harness_category_tree as ct;
use seized_core::harness_project::{self as hpj, Node};
use seized_core::object::ObjectId;
use seized_core::settings::{Layer, SettingDef, Settings};
use seized_core::value::Value;
use seized_store::settings_store;

use crate::i18n::I18n;
use crate::state::AppState;

/// The page of the open document's settings: not one of the registry's.
pub const DOCUMENT_PAGE: &str = "Document";

/// What the dialog's choices are kept in.
#[derive(Debug, Clone, Default)]
pub struct Choice {
    /// Settings are being chosen for an export: these so far.
    pub export: Option<BTreeSet<&'static str>>,
    /// The file an import is chosen from.
    pub import: Option<Import>,
    document: crate::harness_doc_settings_ui::Draft,
    /// The template of this setting being put together.
    template: Option<(&'static str, crate::harness_tags_ui::Draft)>,
}

/// The settings of an import file, each taken or not.
#[derive(Debug, Clone)]
pub struct Import {
    file: PathBuf,
    rows: Vec<(SettingDef, Value, bool)>,
    backup: bool,
}

/// `v` as the dialog shows it.
pub fn shown(i: &I18n, d: &SettingDef, v: &Value) -> String {
    match v {
        Value::Bool(b) => i.tr(if *b { "Yes" } else { "No" }).to_string(),
        Value::Text(t) if matches!(d.kind, seized_core::settings::SettingType::Choice(_)) => {
            i.tr(t).to_string()
        }
        Value::Text(t) => t.clone(),
        Value::Int(n) => n.to_string(),
        Value::Dec(x) => x.to_string(),
        _ => String::new(),
    }
}

/// A template setting (HDOC-070, HDOC-072): what it shows, and its editor below once pressed.
/// The template chosen, when one is.
pub fn template(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &SettingDef,
    paths: bool,
    current: &Value,
) -> (egui::Response, Option<Value>) {
    use crate::harness_tags_ui as tu;
    use seized_core::formula::Opener;
    use seized_core::harness_tags::Template;
    let now = Template::parse(current.as_text().unwrap_or_default());
    let mut chosen = None;
    let r = ui
        .vertical(|ui| {
            let r = ui.button(tu::caption(i, now.as_ref()));
            let open = &mut state.settings_ui.choice.template;
            if r.clicked() {
                *open = match open.take() {
                    Some((p, _)) if p == d.path => None,
                    _ => Some((d.path, tu::Draft::new(now.unwrap_or_default()))),
                };
            }
            if let Some((_, draft)) = open.as_mut().filter(|(p, _)| *p == d.path) {
                let opener = if paths {
                    Opener::WireSymbol
                } else {
                    Opener::Symbol
                };
                let done = ui.group(|ui| tu::editor(ui, i, opener, draft)).inner;
                if done == Some(true) {
                    chosen = Some(draft.template.to_value());
                }
                if done.is_some() {
                    *open = None;
                }
            }
            r
        })
        .inner;
    (r, chosen)
}

/// The warning at a setting that opens this computer or is only right on it (HLIB-065).
pub fn warning(ui: &mut egui::Ui, i: &I18n, d: &SettingDef) {
    if d.is_sensitive() {
        ui.colored_label(ui.visuals().warn_fg_color, "⚠").on_hover_text(
            i.tr("Sensitive: it holds a folder, an address or access to something, which may be wrong or not meant for others on another computer"),
        );
    }
}

/// The tick of setting `d` while an export is chosen.
pub fn tick(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, d: &SettingDef) {
    let Some(chosen) = &mut state.settings_ui.choice.export else {
        return;
    };
    let mut on = chosen.contains(d.path);
    let name = format!("{}: {}", i.tr("Export"), i.tr(d.label));
    ui.checkbox(&mut on, "")
        .accessible_name(&name)
        .on_hover_text(i.tr("Export this setting"));
    if on {
        chosen.insert(d.path);
    } else {
        chosen.remove(d.path);
    }
    warning(ui, i, d);
}

/// The row that starts and ends choosing; what is to be exported.
pub fn export_row(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    page: &str,
) -> Option<Vec<&'static str>> {
    let mut out = None;
    ui.horizontal(|ui| {
        let mut on = state.settings_ui.choice.export.is_some();
        if ui
            .checkbox(&mut on, i.tr("Choose settings to export"))
            .changed()
        {
            state.settings_ui.choice.export = on.then(BTreeSet::new);
        }
        if state.settings_ui.choice.export.is_none() {
            return;
        }
        let here: Vec<&'static str> = state
            .settings
            .registry
            .iter()
            .filter(|d| d.page_path() == page)
            .map(|d| d.path)
            .collect();
        let Some(chosen) = &mut state.settings_ui.choice.export else {
            return;
        };
        if ui.button(i.tr("All on this page")).clicked() {
            chosen.extend(here.iter().copied());
        }
        if ui.button(i.tr("None on this page")).clicked() {
            chosen.retain(|p| !here.contains(p));
        }
        let label = format!("{} ({})", i.tr("Export chosen…"), chosen.len());
        if ui
            .add_enabled(!chosen.is_empty(), egui::Button::new(label))
            .clicked()
        {
            out = Some(chosen.iter().copied().collect());
        }
    });
    out
}

/// Reads `file` for the choice of what to import. Settings this program does not know, and
/// the project's without a project, are not offered.
pub fn read(settings: &Settings, file: &Path, with_project: bool) -> Result<Import, String> {
    let values = settings_store::read_layer_file(file).map_err(|e| e.to_string())?;
    let rows: Vec<_> = values
        .into_iter()
        .filter(|(k, _)| k != settings_store::LANGUAGE)
        .filter_map(|(k, v)| Some((settings.registry.get(&k)?.clone(), v)))
        .filter(|(d, _)| with_project || d.layer != Layer::Project)
        .map(|(d, v)| {
            // What opens or belongs to a computer is taken over only on purpose.
            let on = !d.is_sensitive();
            (d, v, on)
        })
        .collect();
    if rows.is_empty() {
        return Err(format!("{} holds no settings to import", file.display()));
    }
    Ok(Import {
        file: file.to_path_buf(),
        rows,
        backup: true,
    })
}

/// The import window (HLIB-065): the backup first, then what to take over.
pub fn import_window(state: &mut AppState, ctx: &egui::Context, i: &I18n) {
    let Some(mut w) = state.settings_ui.choice.import.take() else {
        return;
    };
    let (mut open, mut import, mut cancel) = (true, false, false);
    egui::Window::new(i.tr("Import settings"))
        .open(&mut open)
        .default_size([560.0, 420.0])
        .show(ctx, |ui| {
            ui.label(w.file.display().to_string());
            ui.checkbox(&mut w.backup, i.tr("Back up the replaced values first"));
            ui.horizontal(|ui| {
                for (label, on) in [("Select all", true), ("Select none", false)] {
                    if ui.button(i.tr(label)).clicked() {
                        for r in &mut w.rows {
                            r.2 = on;
                        }
                    }
                }
            });
            egui::Panel::bottom("settings_import_buttons").show(ui, |ui| {
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    let any = w.rows.iter().any(|r| r.2);
                    import = ui
                        .add_enabled(any, egui::Button::new(i.tr("Import")))
                        .clicked();
                    cancel = ui.button(i.tr("Cancel")).clicked();
                });
            });
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    egui::Grid::new("settings_import")
                        .num_columns(3)
                        .striped(true)
                        .show(ui, |ui| {
                            for (d, v, on) in &mut w.rows {
                                let page = d
                                    .page_path()
                                    .split('/')
                                    .map(|p| i.tr(p))
                                    .collect::<Vec<_>>()
                                    .join(" › ");
                                ui.checkbox(on, i.tr(d.label)).on_hover_text(page);
                                ui.label(shown(i, d, v));
                                warning(ui, i, d);
                                ui.end_row();
                            }
                        });
                });
        });
    if import {
        let only: Vec<&str> = w.rows.iter().filter(|r| r.2).map(|r| r.0.path).collect();
        let backup = w
            .backup
            .then(|| crate::settings_ui::backup_path(&w.file, crate::harness_project_ui::now()));
        state.settings_ui.message = Some(
            match state.import_settings(&w.file, Some(&only), backup.as_deref()) {
                Ok(m) | Err(m) => m,
            },
        );
        state.settings_ui.editing.clear();
    } else if open && !cancel {
        state.settings_ui.choice.import = Some(w);
    }
}

/// The open harness document whose settings the dialog shows (HDOC-060): the drawing in
/// front, the document of the 3D view, or the open report.
pub fn open_document(state: &AppState) -> Option<ObjectId> {
    state
        .harness_nailboard
        .or_else(|| state.open_harness_document_id())
        .or(state.harness_report.as_ref().map(|r| r.report))
}

/// Its node in the tree: its kind and name.
pub fn document_label(state: &AppState, i: &I18n) -> Option<String> {
    let o = state.project_doc().ok()?.get(open_document(state)?)?;
    let kind = hpj::kind(o)?;
    Some(format!(
        "{}: {}",
        i.tr(kind.label().0),
        o.text(hpj::NAME_KEY)
    ))
}

pub fn document_page(state: &mut AppState, ui: &mut egui::Ui, i: &I18n) {
    let Some(id) = open_document(state) else {
        return;
    };
    let mut draft = std::mem::take(&mut state.settings_ui.choice.document);
    let mut asks = Vec::new();
    if let Ok(doc) = state.project_doc() {
        ui.weak(i.tr("These settings are stored in the document and count for it alone."));
        egui::ScrollArea::vertical()
            .id_salt("document_settings")
            .show(ui, |ui| {
                crate::harness_doc_settings_ui::section(
                    ui,
                    i,
                    doc,
                    &Node::Document(id),
                    &mut draft,
                    &mut asks,
                    true,
                );
            });
    }
    state.settings_ui.choice.document = draft;
    for ask in asks {
        if let Err(e) = ask(state) {
            state.settings_ui.message = Some(e);
        }
    }
}

/// The levels of the library's category tree (HDOC-062): the unused ones, and those in use
/// from the top with their order.
pub fn category_tree(state: &mut AppState, ui: &mut egui::Ui, i: &I18n) {
    let mut used = ct::levels(&state.settings);
    let before = used.clone();
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.strong(i.tr("Unused"));
            for l in ct::Level::ALL {
                if !used.contains(&l) && ui.button(format!("{} ▶", i.tr(l.label()))).clicked() {
                    used.push(l);
                }
            }
        });
        ui.separator();
        ui.vertical(|ui| {
            ui.strong(i.tr("In use, from the top"));
            for (k, l) in before.iter().enumerate() {
                let last = before.len() - 1;
                ui.horizontal(|ui| {
                    // To the top, up, down, to the end, out.
                    for (glyph, tip, to, on) in [
                        ("⏫", "Move to the beginning", Some(0), k > 0),
                        ("⏶", "Move up", Some(k.saturating_sub(1)), k > 0),
                        ("⏷", "Move down", Some(k + 1), k < last),
                        ("⏬", "Move to the end", Some(last), k < last),
                        ("×", "Remove", None, *l != ct::Level::Type),
                    ] {
                        let name = format!("{}: {}", i.tr(tip), i.tr(l.label()));
                        let r = ui
                            .add_enabled(on, egui::Button::new(glyph).small())
                            .accessible_name(&name)
                            .on_hover_text(i.tr(tip))
                            .on_disabled_hover_text(i.tr(tip));
                        if r.clicked() {
                            let l = used.remove(k);
                            if let Some(to) = to {
                                used.insert(to, l);
                            }
                        }
                    }
                    ui.label(i.tr(l.label()));
                });
            }
            ui.weak(i.tr("Type is always in use."));
        });
    });
    if used != before
        && let Err(e) = state.set_setting(ct::SETTING, Value::Text(ct::to_text(&used)))
    {
        state.settings_ui.message = Some(e);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::Checked;
    use crate::actions::tests::test_state;
    use egui_kittest::kittest::{NodeT, Queryable};
    use seized_core::harness_prefs as prefs;

    #[test]
    fn chosen_settings_travel_and_a_sensitive_one_only_on_purpose() {
        // HLIB-065 AC: export, change, import with a backup, the value is back.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let text = |t: &str| Value::Text(t.into());
        s.set_setting(prefs::PIN_PREFIX_SETTING, text("P")).unwrap();
        s.set_setting(prefs::LIBRARIES_DIR_SETTING, text("/libs"))
            .unwrap();
        let file = tmp.path().join("chosen.toml");
        let paths = [prefs::PIN_PREFIX_SETTING, prefs::LIBRARIES_DIR_SETTING];
        settings_store::write_export(
            &file,
            &settings_store::export_values(&s.settings, &paths),
            false,
        )
        .unwrap();
        for p in paths {
            s.set_setting(p, text("")).unwrap();
        }
        let mut w = read(&s.settings, &file, false).unwrap();
        let on: Vec<(&str, bool)> = w.rows.iter().map(|r| (r.0.path, r.2)).collect();
        assert_eq!(
            on,
            [
                (prefs::LIBRARIES_DIR_SETTING, false),
                (prefs::PIN_PREFIX_SETTING, true)
            ]
        );
        w.backup = true;
        s.settings_ui.choice.import = Some(w);
        let mut h = egui_kittest::Harness::builder()
            .with_size(egui::vec2(900.0, 700.0))
            .build_ui_state(
                |ui, s: &mut Checked| {
                    let i = s.i18n.clone();
                    import_window(s, ui.ctx(), &i);
                },
                s,
            );
        h.run();
        h.get_by_label("Import").click();
        h.run();
        let s = h.state();
        assert_eq!(s.settings.text(prefs::PIN_PREFIX_SETTING), "P");
        assert_eq!(s.settings.text(prefs::LIBRARIES_DIR_SETTING), "");
        assert!(s.settings_ui.choice.import.is_none());
        let backups = std::fs::read_dir(tmp.path())
            .unwrap()
            .flatten()
            .filter(|f| f.file_name().to_string_lossy().contains("chosen backup"))
            .count();
        assert_eq!(backups, 1);
    }

    #[test]
    fn the_category_tree_is_arranged_and_type_stays() {
        // HDOC-062 AC.
        let tmp = tempfile::tempdir().unwrap();
        let s = test_state(tmp.path());
        let mut h = egui_kittest::Harness::builder()
            .with_size(egui::vec2(900.0, 700.0))
            .build_ui_state(
                |ui, s: &mut Checked| {
                    let i = s.i18n.clone();
                    category_tree(s, ui, &i);
                },
                s,
            );
        h.run();
        assert!(
            h.get_by_label("Remove: Type")
                .accesskit_node()
                .is_disabled()
        );
        h.get_by_label("Move up: Manufacturer").click();
        h.run();
        assert_eq!(h.state().settings.text(ct::SETTING), "manufacturer,type");
        h.get_by_label("Supplier ▶").click();
        h.run();
        h.get_by_label("Remove: Manufacturer").click();
        h.run();
        assert_eq!(h.state().settings.text(ct::SETTING), "type,supplier");
    }
}
