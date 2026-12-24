//! The Settings dialog (T0.6; spec UI-042, UI-043, UI-044, UI-048, UI-050).

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use eframe::egui;
use seized_core::settings::{Layer, SettingDef, SettingType, translations, translations_text};
use seized_core::units::{Quantity, UnitGroup};
use seized_core::value::{Lang, Value};
use seized_store::settings_store;

use crate::settings_choice_ui as choice;
use crate::state::AppState;

/// Transient state of the settings window.
#[derive(Debug, Clone, Default)]
pub struct SettingsUi {
    pub open: bool,
    pub page: String,
    pub search: String,
    /// The text being typed into a field, by setting path, and the pass that showed it last.
    /// A text exists only while its field has focus, so values changed elsewhere (import,
    /// reset) are never overwritten; the pass in which another field takes the focus knows both.
    pub editing: BTreeMap<String, (u64, String)>,
    pub io_path: String,
    pub io_extend: bool,
    /// Import makes a backup of the values it replaces first (HLIB-065).
    pub io_backup: bool,
    /// The chosen areas of [`settings_store::OTHER_AREAS`] (UI-044).
    pub io_other: BTreeSet<&'static str>,
    /// An export would replace this file; the next press of the button does it.
    pub io_replace: Option<PathBuf>,
    /// The page open before the search began: clearing the search returns to it (UI-042).
    pub before_search: Option<String>,
    pub message: Option<String>,
    /// The rows of the settings table shown (PRE-039, PRE-041).
    pub table: crate::setting_tables_ui::TableEdit,
    /// The name of the next MCP client token (MCP-001).
    pub mcp_client_name: String,
    /// Single settings chosen to export or import, and the open document's page.
    pub choice: crate::settings_choice_ui::Choice,
}

/// Texts of the dialogs a settings page opens (UI-042): a search for them finds the page.
const FOLLOW_UP: &[(&str, &[&str])] = &[
    (
        "User/Interfaces",
        &[
            "Labeling schemes…",
            "File type",
            "Character set",
            "Allow umlauts",
            "Decimal places",
        ],
    ),
    ("User/Paths", &["Directories"]),
    ("User/AI agents (MCP)", &["New client", "Create token"]),
    ("Master data", &["Symbol libraries…", "Add symbol library…"]),
];

/// Whether the shown texts of setting `d`, its page or its value contain `q` (UI-042,
/// HDOC-060: in any case, inside words, in the dialog language only).
fn is_hit(state: &AppState, d: &SettingDef, q: &str) -> bool {
    let i = &state.i18n;
    let q = q.trim().to_lowercase();
    let has = |text: &str| i.tr(text).to_lowercase().contains(&q);
    let page = d.page_path();
    q.is_empty()
        || has(d.label)
        || has(d.description)
        || page.split('/').any(has)
        || matches!(
            d.kind,
            SettingType::Text | SettingType::Path | SettingType::Choice(_)
        ) && state.settings.get(d.path).is_ok_and(|v| {
            let shown = crate::settings_choice_ui::shown(i, d, v);
            shown.to_lowercase().contains(&q)
        })
        || FOLLOW_UP
            .iter()
            .any(|(p, texts)| page.ends_with(p) && texts.iter().any(|t| has(t)))
}

/// Pages visible for the current state and search, as sorted page paths.
pub fn visible_pages(state: &AppState) -> Vec<String> {
    let q = &state.settings_ui.search;
    let pages: BTreeSet<String> = state
        .settings
        .registry
        .iter()
        .filter(|d| !d.is_hidden())
        .filter(|d| d.layer != Layer::Project || state.has_project())
        // UI-045: pages the user has no right to are not listed.
        .filter(|d| state.may(&seized_core::rights::settings_page(&d.page_path())))
        .filter(|d| is_hit(state, d, q))
        .map(SettingDef::page_path)
        .collect();
    pages.into_iter().collect()
}

/// The settings tree: every page and every group above one (`Project/Display` above
/// `Project/Display/Units`), parents before children. Layers are not nodes of their own; each
/// entry names its layer.
fn tree_nodes(pages: &[String]) -> Vec<String> {
    let mut nodes = BTreeSet::new();
    for p in pages {
        let mut end = 0;
        for (k, part) in p.split('/').enumerate() {
            end += part.len() + usize::from(k > 0);
            if k > 0 {
                nodes.insert(p[..end].to_string());
            }
        }
    }
    nodes.into_iter().collect()
}

fn defs_on_page<'a>(state: &'a AppState, page: &str) -> Vec<&'a SettingDef> {
    state
        .settings
        .registry
        .iter()
        .filter(|d| d.page_path() == page)
        .collect()
}

pub fn show(state: &mut AppState, ctx: &egui::Context) {
    if !state.settings_ui.open {
        return;
    }
    let i = state.i18n.clone();
    let searching = !state.settings_ui.search.trim().is_empty();
    match (&state.settings_ui.before_search, searching) {
        (None, true) => state.settings_ui.before_search = Some(state.settings_ui.page.clone()),
        (Some(page), false) => {
            state.settings_ui.page = page.clone();
            state.settings_ui.before_search = None;
        }
        _ => {}
    }
    let pages = visible_pages(state);
    // HDOC-060: the open document's own settings, while there is one and its name is found.
    let document = choice::document_label(state, &i).filter(|name| {
        let q = state.settings_ui.search.trim().to_lowercase();
        name.to_lowercase().contains(&q)
    });
    let on_document = document.is_some() && state.settings_ui.page == choice::DOCUMENT_PAGE;
    if !on_document && !pages.contains(&state.settings_ui.page) {
        state.settings_ui.page = pages.first().cloned().unwrap_or_default();
    }
    let mut open = true;
    egui::Window::new(i.tr("Settings"))
        .open(&mut open)
        .default_size([720.0, 440.0])
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                let l = ui.label(i.tr("Find"));
                ui.text_edit_singleline(&mut state.settings_ui.search)
                    .labelled_by(l.id);
                if ui.button(i.tr("Clear")).clicked() {
                    state.settings_ui.search.clear();
                }
            });
            ui.separator();
            ui.horizontal_top(|ui| {
                // Page tree (flat list of page paths, indented by depth).
                ui.vertical(|ui| {
                    ui.set_min_width(220.0);
                    egui::ScrollArea::vertical()
                        .id_salt("settings_tree")
                        .show(ui, |ui| {
                            let mut reset_page = None;
                            let mut exchange = None;
                            if let Some(name) = &document
                                && ui.selectable_label(on_document, name).clicked()
                            {
                                state.settings_ui.page = choice::DOCUMENT_PAGE.into();
                            }
                            for page in tree_nodes(&pages) {
                                let depth = page.matches('/').count();
                                let name = page.rsplit('/').next().unwrap_or(&page);
                                let layer = page.split('/').next().unwrap_or("");
                                let text = format!(
                                    "{}{}  ({})",
                                    "   ".repeat(depth.saturating_sub(1)),
                                    i.tr(name),
                                    i.tr(layer)
                                );
                                let selected = state.settings_ui.page == page;
                                let resp = ui.selectable_label(selected, text);
                                if resp.clicked() {
                                    // A group without settings of its own opens its first page.
                                    let below = format!("{page}/");
                                    state.settings_ui.page = pages
                                        .iter()
                                        .find(|p| **p == page || p.starts_with(&below))
                                        .cloned()
                                        .unwrap_or(page.clone());
                                }
                                // UI-044: a node goes with the pages below it.
                                resp.context_menu(|ui| {
                                    if ui.button(i.tr("Export…")).clicked() {
                                        exchange = Some((page.clone(), true));
                                        ui.close();
                                    }
                                    if ui.button(i.tr("Import…")).clicked() {
                                        exchange = Some((page.clone(), false));
                                        ui.close();
                                    }
                                    if ui.button(i.tr("Go to default")).clicked() {
                                        reset_page = Some(page.clone());
                                        ui.close();
                                    }
                                });
                            }
                            if pages.is_empty() {
                                ui.weak(i.tr("No settings match."));
                            }
                            if let Some(p) = reset_page {
                                reset_page_defaults(state, &p, true);
                            }
                            match exchange {
                                Some((node, true)) => export_node(state, &node),
                                Some((node, false)) => import_node(state, &node),
                                None => {}
                            }
                        });
                });
                ui.separator();
                ui.vertical(|ui| {
                    let page = state.settings_ui.page.clone();
                    let on_document = on_document && page == choice::DOCUMENT_PAGE;
                    // A long page scrolls; what stands below it keeps its place, as high as
                    // it was in the last frame.
                    let foot = egui::Id::unique("settings_foot");
                    let height = ui.data(|d| d.get_temp::<f32>(foot)).unwrap_or(100.0);
                    let room = ui.available_height() - height - ui.spacing().item_spacing.y;
                    egui::ScrollArea::vertical()
                        .id_salt(("settings_page", &page))
                        .auto_shrink([false, true])
                        .max_height(room.max(120.0))
                        .show(ui, |ui| {
                            if on_document {
                                ui.heading(document.as_deref().unwrap_or_default());
                                choice::document_page(state, ui, &i);
                                return;
                            }
                            ui.heading(
                                page.split('/')
                                    .map(|s| i.tr(s))
                                    .collect::<Vec<_>>()
                                    .join(" › "),
                            );
                            page_editor(state, ui, &page);
                            // ECA-019: the displayed page back to its defaults. Values take
                            // effect as they are entered, so there is nothing to apply.
                            if !defs_on_page(state, &page).is_empty()
                                && ui.button(i.tr("Restore defaults")).clicked()
                            {
                                reset_page_defaults(state, &page, false);
                            }
                        });
                    let below = ui.scope(|ui| {
                        if !on_document {
                            ui.separator();
                            io_row(state, ui, &page);
                        }
                        if let Some(m) = &state.settings_ui.message {
                            ui.label(m.as_str());
                        }
                    });
                    let height = below.response.rect.height();
                    ui.data_mut(|d| d.insert_temp(foot, height));
                });
            });
        });
    state.settings_ui.open = open;
    choice::import_window(state, ctx, &i);
}

fn page_editor(state: &mut AppState, ui: &mut egui::Ui, page: &str) {
    let i = state.i18n.clone();
    // MCP-001, UI-052: a token per client, and a warning when other computers could connect.
    let interface = match page {
        "User/AI agents (MCP)" => Some(crate::mcp::INTERFACE_SETTING),
        "Workstation/Remote access" => Some(crate::remote::INTERFACE_SETTING),
        _ => None,
    };
    if let Some(interface) = interface {
        let near = state
            .settings
            .text(interface)
            .trim()
            .parse::<std::net::IpAddr>()
            .is_ok_and(|ip| ip.is_loopback());
        if !near {
            ui.colored_label(
                ui.visuals().warn_fg_color,
                i.tr("The server is reachable from other computers on this interface, and tokens and data cross the network unencrypted"),
            );
        }
        ui.horizontal(|ui| {
            let l = ui.label(i.tr("New client"));
            ui.text_edit_singleline(&mut state.settings_ui.mcp_client_name)
                .labelled_by(l.id);
            if ui.button(i.tr("Create token")).clicked() {
                let name = state.settings_ui.mcp_client_name.clone();
                state.settings_ui.message = Some(match state.new_mcp_token(&name) {
                    Ok(t) => format!("{name}: {t}"),
                    Err(e) => e,
                });
            }
        });
    }
    // PART-040: who is signed in, on every page of the display settings.
    if page.starts_with("User/Display/") {
        let l = ui.label(format!("{}: {}", i.tr("Signed in as"), state.signed_in));
        l.on_hover_text(i.tr("The name rights management knows this user by"));
        ui.separator();
    }
    if page.ends_with("Display/Date, time and numbers") {
        // PRJ-015: the current result of the settings below.
        let f = state.display_format();
        let now = state.env.now();
        ui.label(format!(
            "{}: {}   {}",
            i.tr("Preview"),
            f.date_time.date_time(now),
            f.with_unit("4.25", "kg")
        ));
        ui.separator();
    }
    // RPT-036: the labeling schemes are managed from the interfaces page too, with or
    // without a project.
    if page == "User/Interfaces" {
        if ui.button(i.tr("Labeling schemes…")).clicked() {
            state.dialog = Some(crate::state::Dialog::Labeling(Box::new(
                state.labeling_dialog(),
            )));
        }
        ui.separator();
    }
    // TRN-038: what a change of standard stored for later runs.
    if page == "User/Management" {
        if ui.button(i.tr("Stored assignments…")).clicked() {
            state.open_stored_assignments();
        }
        ui.separator();
    }
    // FLU-048: the configurator's schemes are edited in its own dialog.
    if page
        .strip_prefix("User/")
        .is_some_and(|p| p == crate::hose_settings_ui::SETTINGS_PAGE)
    {
        if ui.button(i.tr("Hose line configurator…")).clicked() {
            state.open_hose_settings();
        }
        ui.separator();
    }
    // RTE-034: the machines' schemes are edited in their own dialog.
    if page == crate::wirefab_machine_ui::SETTINGS_PAGE {
        if ui.button(i.tr("Machine schemes…")).clicked() {
            state.open_machine_dialog(seized_core::wirefab::Machine::Generic, "");
        }
        ui.separator();
    }
    // RTE-005: the categories are chosen from the parts database's.
    if page == crate::wirefab_machine_ui::TERMINATIONS_PAGE {
        if ui
            .button(i.tr("Termination by connection category…"))
            .clicked()
        {
            state.open_category_terminations();
        }
        ui.separator();
    }
    // MD-003: the folders come from the directory scheme chosen here.
    if page == "User/Paths" {
        crate::master_data_ui::directories(state, ui, &i);
        ui.separator();
    }
    // MD-013, MD-002: the project's symbol libraries are set beside the master data
    // synchronisation.
    if page.starts_with("Project/") && page.ends_with("Master data") {
        if ui.button(i.tr("Symbol libraries…")).clicked() {
            match state.symbol_libraries_dialog() {
                Ok(d) => state.dialog = Some(crate::state::Dialog::SymbolLibraries(d)),
                Err(e) => state.report_error(e),
            }
        }
        ui.separator();
    }
    // CON-038: the schemes smart connect's settings choose from.
    if page.starts_with("Project/") && page.contains("Smart connect") {
        if ui
            .button(i.tr("Interruption point symbol schemes…"))
            .clicked()
        {
            state.dialog = Some(crate::state::Dialog::InterruptionSchemes(Box::new(
                state.interruption_schemes_dialog(),
            )));
        }
        ui.separator();
    }
    // UI-046: the project's settings carry the colour of its group.
    if page.starts_with("Project/")
        && let Some(c) = state.project_color()
    {
        let r = ui.max_rect();
        crate::project_groups_ui::paint_edge(ui, r.shrink2(egui::vec2(-6.0, 0.0)), c);
    }
    // HDOC-062: a list in an order, not a text.
    if page.ends_with(seized_core::harness_category_tree::PAGE) {
        choice::category_tree(state, ui, &i);
        return;
    }
    settings_grid(state, ui, page);
    if page == "User/Harness projects/Paths" {
        electrical_paths(state, ui, &i);
    }
    let tables: Vec<(&'static str, seized_core::settings::TableOf)> = defs_on_page(state, page)
        .into_iter()
        .filter_map(|d| match d.kind {
            SettingType::Table(of) => Some((d.path, of)),
            _ => None,
        })
        .collect();
    for (path, of) in tables {
        crate::setting_tables_ui::show(state, ui, &i, path, of);
    }
}

/// The settings of page `page`, each with its editor: for the settings dialog, and for a
/// navigator's own (GED-086).
pub fn settings_grid(state: &mut AppState, ui: &mut egui::Ui, page: &str) {
    let defs: Vec<SettingDef> = defs_on_page(state, page)
        .into_iter()
        .filter(|d| seized_core::harness_project_prefs::applies(&state.settings, d.path))
        .cloned()
        .collect();
    settings_rows(state, ui, page, defs);
}

/// The settings of the program's electrical side harness work uses (HDOC-061).
const ELECTRICAL_PATHS: [&str; 3] = [
    "user.parts.database",
    "user.projects_dir",
    "user.macros_dir",
];

/// Where the electrical side has its data, documents and macros (HDOC-061): the same
/// settings as on its own pages, so that both always mean the same folders.
fn electrical_paths(state: &mut AppState, ui: &mut egui::Ui, i: &crate::i18n::I18n) {
    ui.separator();
    ui.strong(i.tr("Data of the electrical projects"));
    crate::master_data_ui::directories(state, ui, i);
    let defs: Vec<SettingDef> = ELECTRICAL_PATHS
        .iter()
        .filter_map(|p| state.settings.registry.get(p).cloned())
        .collect();
    settings_rows(state, ui, "electrical", defs);
    if ui
        .button(i.tr("Load from installation"))
        .on_hover_text(i.tr("The folders and the parts database as the installation sets them"))
        .clicked()
        && let Err(e) = state.load_installed_paths(&ELECTRICAL_PATHS)
    {
        state.report_error(e);
    }
}

fn settings_rows(state: &mut AppState, ui: &mut egui::Ui, id: &str, defs: Vec<SettingDef>) {
    // What was typed into a field that is no longer shown is given up.
    let pass = ui.ctx().cumulative_pass_nr();
    state
        .settings_ui
        .editing
        .retain(|_, (shown, _)| *shown + 1 >= pass);
    let i = state.i18n.clone();
    let read_only_project = state.project.as_ref().is_some_and(|p| p.is_read_only());
    egui::Grid::new(("settings_page", id))
        .num_columns(2)
        .spacing([16.0, 6.0])
        .show(ui, |ui| {
            for d in defs {
                // Drawn below, over the whole width.
                if matches!(d.kind, SettingType::Table(_)) {
                    continue;
                }
                let label = ui
                    .horizontal(|ui| {
                        choice::tick(state, ui, &i, &d);
                        ui.label(i.tr(d.label)).on_hover_text(i.tr(d.description))
                    })
                    .inner;
                // A setting another one fixes shows its forced value, locked (CON-009).
                let forced = state.settings.forced(d.path);
                let current = forced.clone().unwrap_or_else(|| {
                    state
                        .settings
                        .get(d.path)
                        .cloned()
                        .unwrap_or(d.default.clone())
                });
                // ADR-0182: a value the startup file sets is shown, read-only.
                let from_startup = state.settings.overridden(d.path);
                let enabled = !(d.layer == Layer::Project && read_only_project)
                    && forced.is_none()
                    && !from_startup;
                let mut new_value: Option<Value> = None;
                let resp = ui
                    .add_enabled_ui(enabled, |ui| match &d.kind {
                        SettingType::Bool => {
                            let mut b = current.as_bool().unwrap_or(false);
                            let r = ui.checkbox(&mut b, "");
                            if r.changed() {
                                new_value = Some(Value::Bool(b));
                            }
                            r
                        }
                        SettingType::Int { min, max } => {
                            let mut v = current.as_int().unwrap_or(*min);
                            let r = ui.add(egui::DragValue::new(&mut v).range(*min..=*max));
                            if r.changed() {
                                new_value = Some(Value::Int(v));
                            }
                            r
                        }
                        SettingType::Choice(choices) => {
                            let cur = current.as_text().unwrap_or_default().to_string();
                            let mut sel = cur.clone();
                            let r = egui::ComboBox::from_id_salt(d.path)
                                .selected_text(i.tr(&sel))
                                .show_ui(ui, |ui| {
                                    for c in choices.iter() {
                                        ui.selectable_value(&mut sel, c.to_string(), i.tr(c));
                                    }
                                })
                                .response;
                            if sel != cur {
                                new_value = Some(Value::Text(sel));
                            }
                            r
                        }
                        SettingType::ProjectGroups => {
                            let mut g = seized_core::project_groups::ProjectGroups::parse(
                                current.as_text().unwrap_or_default(),
                            );
                            let bg = seized_core::color::Background::from_key(
                                &state.settings.text("user.graphics.background"),
                            );
                            let r = ui.scope(|ui| {
                                if crate::project_groups_ui::editor(ui, &i, &mut g, bg) {
                                    new_value = Some(Value::Text(g.to_text()));
                                }
                            });
                            r.response
                        }
                        SettingType::ProjectGroup => {
                            let mut n = current.as_int().unwrap_or(0);
                            let g = state.project_groups();
                            let r =
                                crate::project_groups_ui::group_combo(ui, &i, &g, d.path, &mut n);
                            if Some(n) != current.as_int() {
                                new_value = Some(Value::Int(n));
                            }
                            r
                        }
                        SettingType::PlotFrame => {
                            let mut sel = current.as_text().unwrap_or_default().to_string();
                            let frames = state.plot_frame_names();
                            let r = crate::widgets::plot_frame_combo(
                                ui, &i, d.path, &frames, &mut sel, None,
                            );
                            if r.changed() {
                                new_value = Some(Value::Text(sel));
                            }
                            // PRJ-007, PAGE-024: a plot frame file from any folder.
                            if ui.button(i.tr("Browse…")).clicked()
                                && let Some(path) = state.picker.open_file(
                                    &state.plot_frames_dir,
                                    crate::picker::FileKind::PlotFrame,
                                )
                            {
                                match state.adopt_plot_frame_file(&path) {
                                    Ok(name) => new_value = Some(Value::Text(name)),
                                    Err(e) => state.status = e,
                                }
                            }
                            r
                        }
                        SettingType::Font => {
                            let cur = current.as_text().unwrap_or_default().to_string();
                            let mut sel = cur.clone();
                            let builtin = i.tr("Built-in font").to_string();
                            let families = state.fonts.families().to_vec();
                            let r = ui
                                .horizontal(|ui| {
                                    let shown = if sel.is_empty() { &builtin } else { &sel };
                                    let r = egui::ComboBox::from_id_salt(d.path)
                                        .selected_text(shown.as_str())
                                        .height(400.0)
                                        .show_ui(ui, |ui| {
                                            ui.selectable_value(&mut sel, String::new(), &builtin);
                                            for f in &families {
                                                ui.selectable_value(&mut sel, f.clone(), f);
                                            }
                                        })
                                        .response;
                                    // GED-053: a preview in the font, or why there is none.
                                    if !sel.is_empty() {
                                        if !state.fonts.installed(&sel) {
                                            ui.weak(i.tr("Not installed on this computer"));
                                        } else if let Some((family, _)) =
                                            state.fonts.family(ui.ctx(), &sel, false, false)
                                        {
                                            ui.label(
                                                egui::RichText::new("AaBbCc 0123").family(family),
                                            );
                                        }
                                    }
                                    r
                                })
                                .inner;
                            if sel != cur {
                                new_value = Some(Value::Text(sel));
                            }
                            r
                        }
                        SettingType::Color => {
                            let mut rgb = seized_core::config_prefs::parse_colour(
                                current.as_text().unwrap_or_default(),
                            )
                            .unwrap_or_default();
                            let field = ui.color_edit_button_srgb(&mut rgb);
                            if field.changed() {
                                let [r, g, b] = rgb;
                                new_value = Some(Value::Text(format!("#{r:02x}{g:02x}{b:02x}")));
                            }
                            field
                        }
                        SettingType::OptionalColor => {
                            let stored = current.as_text().unwrap_or_default();
                            let own = seized_core::config_prefs::parse_colour(stored);
                            let mut on = own.is_some();
                            ui.horizontal(|ui| {
                                let r = ui
                                    .checkbox(&mut on, "")
                                    .on_hover_text(i.tr("Off, the program's own colour"));
                                if r.changed() {
                                    let start = if on { "#808080" } else { "" };
                                    new_value = Some(Value::Text(start.into()));
                                }
                                if let Some(mut rgb) = own {
                                    let name = i.tr(d.label);
                                    let c = ui.color_edit_button_srgb(&mut rgb);
                                    if c.accessible_name(name).changed() {
                                        let [r, g, b] = rgb;
                                        new_value =
                                            Some(Value::Text(format!("#{r:02x}{g:02x}{b:02x}")));
                                    }
                                }
                                r
                            })
                            .inner
                        }
                        SettingType::Template { paths } => {
                            let (r, chosen) = choice::template(state, ui, &i, &d, *paths, &current);
                            new_value = chosen;
                            r
                        }
                        // EDT-012: a form of the type, or none; the project keeps a copy.
                        SettingType::Form(form_type) => {
                            let cur = current.as_text().unwrap_or_default().to_string();
                            let mut sel = cur.clone();
                            let forms = state.forms_named(form_type);
                            let r = crate::widgets::form_combo(ui, &i, d.path, &forms, &mut sel);
                            if sel != cur {
                                if let Err(e) = state.adopt_form(&sel) {
                                    state.status = e;
                                }
                                new_value = Some(Value::Text(sel));
                            }
                            r
                        }
                        SettingType::InterruptionScheme => {
                            let (r, chosen) = crate::smart_connect_ui::scheme_combo(
                                state,
                                ui,
                                d.path,
                                current.as_text().unwrap_or_default(),
                            );
                            new_value = chosen.map(Value::Text);
                            r
                        }
                        // CAB-019, PRE-042: one of the project's symbols of the kind.
                        SettingType::ConnectionSymbol(kind) => {
                            let cur = current.as_text().unwrap_or_default().to_string();
                            let mut sel = cur.clone();
                            let symbols = state
                                .session()
                                .map(|s| {
                                    seized_core::project_symbols::connection_symbols(&s.doc, *kind)
                                })
                                .unwrap_or_default();
                            let shown = symbols
                                .iter()
                                .find(|(k, _)| *k == sel)
                                .map_or(sel.clone(), |(k, n)| format!("{k} {n}"));
                            let r = egui::ComboBox::from_id_salt(d.path)
                                .selected_text(shown)
                                .show_ui(ui, |ui| {
                                    for (k, n) in &symbols {
                                        ui.selectable_value(
                                            &mut sel,
                                            k.clone(),
                                            format!("{k} {n}"),
                                        );
                                    }
                                })
                                .response;
                            if sel != cur {
                                new_value = Some(Value::Text(sel));
                            }
                            r
                        }
                        SettingType::Translated => {
                            let stored = current.as_text().unwrap_or_default();
                            let (r, texts) = translated_ui(state, ui, d.path, stored);
                            new_value = texts.map(Value::Text);
                            r
                        }
                        SettingType::Secret => {
                            let stored = !current.as_text().unwrap_or_default().is_empty();
                            let typed = state.settings_ui.editing.get(d.path);
                            let is_editing = typed.is_some();
                            let mut text = typed.map(|(_, t)| t.clone()).unwrap_or_default();
                            let r = ui.add(
                                egui::TextEdit::singleline(&mut text)
                                    .password(true)
                                    .hint_text(if stored {
                                        "••••••••"
                                    } else {
                                        ""
                                    })
                                    .desired_width(320.0),
                            );
                            if r.has_focus() {
                                let edit = (pass, text);
                                state.settings_ui.editing.insert(d.path.to_string(), edit);
                            } else if is_editing {
                                state.settings_ui.editing.remove(d.path);
                                // Left empty, the stored one stays; its menu resets it.
                                if !text.is_empty() {
                                    let sealed = state
                                        .config_key()
                                        .and_then(|k| seized_core::config_secret::seal(&k, &text));
                                    match sealed {
                                        Ok(s) => new_value = Some(Value::Text(s)),
                                        Err(e) => state.settings_ui.message = Some(e),
                                    }
                                }
                            }
                            r
                        }
                        SettingType::Dec
                        | SettingType::Length
                        | SettingType::Text
                        | SettingType::Path
                        | SettingType::Table(_) => {
                            let length = matches!(d.kind, SettingType::Length);
                            let model_text = match &current {
                                Value::Dec(x) if length => state.fmt_length(*x),
                                Value::Dec(x) => x.to_string(),
                                other => other.as_text().unwrap_or_default().to_string(),
                            };
                            let typed = state
                                .settings_ui
                                .editing
                                .get(d.path)
                                .map(|(_, t)| t.clone());
                            let is_editing = typed.is_some();
                            let mut text = typed.unwrap_or(model_text);
                            let r =
                                ui.add(egui::TextEdit::singleline(&mut text).desired_width(320.0));
                            if r.has_focus() {
                                state
                                    .settings_ui
                                    .editing
                                    .insert(d.path.to_string(), (pass, text));
                            } else if is_editing {
                                state.settings_ui.editing.remove(d.path);
                                let parsed = if length {
                                    Quantity::parse(
                                        UnitGroup::Length,
                                        &text,
                                        Some(state.length_unit()),
                                    )
                                    .map(|q| Value::Dec(q.base))
                                    .map_err(|e| e.to_string())
                                } else {
                                    d.parse_text(&text).map_err(|e| e.to_string())
                                };
                                match parsed {
                                    Ok(v) if v != current => new_value = Some(v),
                                    Ok(_) => {}
                                    Err(e) => state.settings_ui.message = Some(e),
                                }
                            }
                            r
                        }
                    })
                    .inner
                    .labelled_by(label.id);
                let resp = if from_startup {
                    resp.on_disabled_hover_text(i.tr("Set by the startup file"))
                } else {
                    resp
                };
                let mut reset = false;
                resp.context_menu(|ui| {
                    if ui.button(i.tr("Go to default")).clicked() {
                        reset = true;
                        ui.close();
                    }
                });
                if reset {
                    if let Err(e) = state.reset_settings(d.path) {
                        state.settings_ui.message = Some(e);
                    }
                    state.settings_ui.editing.clear();
                }
                if let Some(v) = new_value {
                    match state.set_setting(d.path, v) {
                        Ok(()) => {
                            state.settings_ui.message = None;
                            if d.path == seized_core::piping::LOGIC_SETTING && state.can_edit() {
                                state.dialog = Some(crate::state::Dialog::RegenerateConnections);
                            }
                        }
                        Err(e) => state.settings_ui.message = Some(e),
                    }
                }
                // ECA-026: a resource folder shows where it resolves to.
                if let Some(p) = state.resolved_resource_setting(d.path) {
                    ui.weak(p.display().to_string());
                }
                ui.end_row();
            }
        });
}

/// The texts of a translated setting, one field for the source language and each translation
/// language of the project. Returns what to store once a changed field is left.
fn translated_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    path: &str,
    stored: &str,
) -> (egui::Response, Option<String>) {
    let source = state.source_lang();
    let mut texts = translations(stored, &source);
    let mut langs = vec![source];
    for l in state.translation_languages() {
        let l = Lang::new(&l);
        if !langs.contains(&l) {
            langs.push(l);
        }
    }
    let mut changed = None;
    let r = ui.vertical(|ui| {
        for l in &langs {
            ui.horizontal(|ui| {
                let label = ui.label(l.to_string());
                let key = format!("{path}#{l}");
                let shown = texts.get_exact(l).unwrap_or_default().to_string();
                let typed = state.settings_ui.editing.get(&key).map(|(_, t)| t.clone());
                let is_editing = typed.is_some();
                let mut text = typed.unwrap_or(shown);
                let r = ui
                    .add(
                        crate::widgets::multiline(&mut text)
                            .desired_rows(2)
                            .desired_width(300.0),
                    )
                    .labelled_by(label.id);
                if r.has_focus() {
                    state
                        .settings_ui
                        .editing
                        .insert(key, (ui.ctx().cumulative_pass_nr(), text));
                } else if is_editing {
                    state.settings_ui.editing.remove(&key);
                    texts.set(l.clone(), text);
                    changed = Some(translations_text(&texts));
                }
            });
        }
    });
    (r.response, changed.filter(|c| c != stored))
}

/// Restores the defaults of page `page` (ECA-019: only the displayed category) or, with
/// `below`, also of the pages under it (a group's context menu).
fn reset_page_defaults(state: &mut AppState, page: &str, below: bool) {
    let paths: Vec<&'static str> = state
        .settings
        .registry
        .iter()
        .filter(|d| d.page_path() == page || (below && settings_store::is_below(d, page)))
        .map(|d| d.path)
        .collect();
    for p in paths {
        if let Err(e) = state.reset_settings(p) {
            state.settings_ui.message = Some(e);
            return;
        }
    }
    state.settings_ui.message = Some(format!("{}: {}", page, state.i18n.tr("defaults restored")));
}

fn io_row(state: &mut AppState, ui: &mut egui::Ui, page: &str) {
    let i = state.i18n.clone();
    ui.horizontal(|ui| {
        if let Some(paths) = choice::export_row(state, ui, &i, page)
            && let Some(file) = state.picker.save_file(
                &state.projects_dir,
                "settings.toml",
                crate::picker::FileKind::SettingsPages,
            )
        {
            export_to(state, &file, &paths, true);
        }
        if ui.button(i.tr("Choose settings to import…")).clicked()
            && let Some(file) = state
                .picker
                .open_file(&state.projects_dir, crate::picker::FileKind::SettingsPages)
        {
            match choice::read(&state.settings, &file, state.has_project()) {
                Ok(w) => state.settings_ui.choice.import = Some(w),
                Err(e) => state.settings_ui.message = Some(e),
            }
        }
    });
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("File"));
        ui.text_edit_singleline(&mut state.settings_ui.io_path)
            .labelled_by(l.id);
        ui.checkbox(&mut state.settings_ui.io_extend, i.tr("Extend target file"));
        ui.checkbox(
            &mut state.settings_ui.io_backup,
            i.tr("Back up before import"),
        );
    });
    ui.horizontal(|ui| {
        ui.menu_button(i.tr("Other settings areas"), |ui| {
            for (area, _) in settings_store::OTHER_AREAS {
                let mut on = state.settings_ui.io_other.contains(area);
                if ui.checkbox(&mut on, i.tr(area)).changed() {
                    if on {
                        state.settings_ui.io_other.insert(area);
                    } else {
                        state.settings_ui.io_other.remove(area);
                    }
                }
            }
        });
        let path = PathBuf::from(&state.settings_ui.io_path);
        let has_path = !state.settings_ui.io_path.trim().is_empty();
        if ui
            .add_enabled(has_path, egui::Button::new(i.tr("Export page")))
            .clicked()
        {
            let paths = node_paths(state, page);
            export_to(state, &path, &paths, false);
        }
        // HLIB-065: every setting at once but the language.
        if ui
            .add_enabled(has_path, egui::Button::new(i.tr("Export all")))
            .clicked()
        {
            let mut paths = settings_store::exportable(&state.settings, state.has_project());
            // No page is below no node: the chosen other areas alone.
            paths.extend(node_paths(state, ""));
            export_to(state, &path, &paths, false);
        }
        if ui
            .add_enabled(has_path, egui::Button::new(i.tr("Import")))
            .clicked()
        {
            import_from(state, &path, None);
        }
    });
}

/// The settings page `node` with those below it and the chosen other areas hold (UI-044).
fn node_paths(state: &AppState, node: &str) -> Vec<&'static str> {
    let other: Vec<&str> = state.settings_ui.io_other.iter().copied().collect();
    settings_store::exportable_below(&state.settings, node, &other)
}

/// Writes settings `paths` to `path`. An existing file that is not extended is replaced
/// only when `replace` is on or the export is asked for again.
fn export_to(state: &mut AppState, path: &std::path::Path, paths: &[&str], replace: bool) {
    let i = state.i18n.clone();
    let extend = state.settings_ui.io_extend;
    let asked = state.settings_ui.io_replace.take().as_deref() == Some(path);
    if path.exists() && !extend && !replace && !asked {
        state.settings_ui.io_replace = Some(path.to_path_buf());
        state.settings_ui.message = Some(format!(
            "{} {}",
            path.display(),
            i.tr("exists already. Export again to replace it, or extend it.")
        ));
        return;
    }
    let values = settings_store::export_values(&state.settings, paths);
    state.settings_ui.message = Some(match settings_store::write_export(path, &values, extend) {
        Ok(()) => format!("{}: {}", i.tr("Exported"), path.display()),
        Err(e) => e.to_string(),
    });
}

/// Imports the settings of `path`, or only those `only` names.
fn import_from(state: &mut AppState, path: &std::path::Path, only: Option<&[&str]>) {
    let backup = state
        .settings_ui
        .io_backup
        .then(|| backup_path(path, crate::harness_project_ui::now()));
    state.settings_ui.message = Some(match state.import_settings(path, only, backup.as_deref()) {
        Ok(msg) => msg,
        Err(e) => e,
    });
    state.settings_ui.editing.clear();
}

/// The file name offered for an export of `node` (UI-044): its categories.
fn export_name(node: &str) -> String {
    let name: String = node
        .chars()
        .map(|c| match c {
            '/' => ' ',
            c if c.is_alphanumeric() || " ,.-()".contains(c) => c,
            _ => '_',
        })
        .collect();
    format!("{name}.toml")
}

/// Export… in the tree (UI-044): `node` with everything below it into a chosen file.
fn export_node(state: &mut AppState, node: &str) {
    let name = export_name(node);
    let Some(path) = state.picker.save_file(
        &state.projects_dir,
        &name,
        crate::picker::FileKind::SettingsPages,
    ) else {
        return;
    };
    let paths = node_paths(state, node);
    // The file dialog has asked whether to replace the file.
    export_to(state, &path, &paths, true);
    state.settings_ui.io_path = path.display().to_string();
}

/// Import… in the tree (UI-044): what a chosen file holds of `node` and below it.
fn import_node(state: &mut AppState, node: &str) {
    let Some(path) = state
        .picker
        .open_file(&state.projects_dir, crate::picker::FileKind::SettingsPages)
    else {
        return;
    };
    let paths = node_paths(state, node);
    import_from(state, &path, Some(&paths));
    state.settings_ui.io_path = path.display().to_string();
}

/// Where an import of `file` backs up the values it replaces (HLIB-065): beside it, stamped
/// with `now` (UTC), an import file of its own.
pub fn backup_path(file: &std::path::Path, now: i64) -> PathBuf {
    let (y, mo, d, h, mi, s) = seized_core::datetime::utc(now);
    let stem = file
        .file_stem()
        .map(|x| x.to_string_lossy().into_owned())
        .unwrap_or_else(|| "settings".into());
    file.with_file_name(format!(
        "{stem} backup {y:04}{mo:02}{d:02}-{h:02}{mi:02}{s:02}.toml"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use seized_store::project_file::FixedEnv;

    fn state(dir: &std::path::Path) -> AppState {
        AppState::with_env(
            Box::new(FixedEnv {
                user: "t".into(),
                host: "h".into(),
            }),
            dir.to_path_buf(),
        )
    }

    #[test]
    fn a_typed_setting_is_kept_when_a_field_above_takes_the_focus() {
        use egui_kittest::kittest::Queryable;
        let tmp = tempfile::tempdir().unwrap();
        let mut h = egui_kittest::Harness::builder()
            .with_size(egui::vec2(900.0, 1600.0))
            .build_ui_state(
                |ui, s: &mut AppState| settings_grid(s, ui, "User/Parts"),
                state(tmp.path()),
            );
        h.run_steps(3);
        let (above, below) = ("SQL Server", "SQL Server user");
        h.get_by_label(below).focus();
        h.run_steps(2);
        h.get_by_label(below).type_text("reader");
        h.run_steps(2);
        h.get_by_label(above).focus();
        h.run_steps(3);
        assert_eq!(h.state().settings.text("user.parts.sql_user"), "reader");
    }

    #[test]
    fn a_translated_setting_has_a_field_for_each_language() {
        // RPT-021: the replacement for variable values, in the project's languages.
        use egui_kittest::kittest::Queryable;
        use seized_core::report::VARIABLE_VALUES_SETTING;
        let tmp = tempfile::tempdir().unwrap();
        let mut s = state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        s.set_setting(
            seized_core::translation::LANGUAGES_SETTING,
            Value::Text("de".into()),
        )
        .unwrap();
        let source = s.source_lang();
        let mut h = egui_kittest::Harness::builder()
            .with_size(egui::vec2(900.0, 900.0))
            .build_ui_state(
                |ui, s: &mut AppState| {
                    settings_grid(s, ui, "Project/Reports/Display and output");
                },
                s,
            );
        h.run_steps(3);
        h.get_by_label("de").focus();
        h.run_steps(2);
        h.get_by_label("de").type_text("Je nach Variante");
        h.run_steps(2);
        h.get_by_label(&source.to_string()).focus();
        h.run_steps(3);
        let stored = h.state().settings.text(VARIABLE_VALUES_SETTING).to_string();
        let texts = translations(&stored, &source);
        assert_eq!(texts.get_exact(&Lang::new("de")), Some("Je nach Variante"));
        assert_eq!(texts.get_exact(&source), Some("Variable"));
    }

    #[test]
    fn the_agents_page_creates_tokens_and_warns_about_other_interfaces() {
        // MCP-001: the settings page "AI agents (MCP)".
        use egui_kittest::kittest::Queryable;
        let tmp = tempfile::tempdir().unwrap();
        let mut s = state(tmp.path());
        s.settings_ui.mcp_client_name = "assistant".into();
        let mut h = egui_kittest::Harness::builder()
            .with_size(egui::vec2(900.0, 700.0))
            .build_ui_state(
                |ui, s: &mut AppState| page_editor(s, ui, "User/AI agents (MCP)"),
                s,
            );
        h.run();
        assert!(
            h.query_by_label_contains("reachable from other computers")
                .is_none()
        );
        h.get_by_label("Create token").click();
        h.run();
        let tokens = h.state().settings.text(crate::mcp::TOKENS_SETTING);
        assert!(tokens.starts_with("assistant "), "{tokens}");
        h.state_mut()
            .settings
            .set(crate::mcp::INTERFACE_SETTING, Value::Text("0.0.0.0".into()))
            .unwrap();
        h.run();
        h.get_by_label_contains("reachable from other computers");
    }

    #[test]
    fn the_remote_access_page_has_tokens_and_the_warning_too() {
        // UI-052: programs with remote access are clients of the same list.
        use egui_kittest::kittest::Queryable;
        let tmp = tempfile::tempdir().unwrap();
        let mut s = state(tmp.path());
        s.settings_ui.search = "remote access".into();
        assert!(visible_pages(&s).contains(&"Workstation/Remote access".to_string()));
        s.settings
            .set(
                crate::remote::INTERFACE_SETTING,
                Value::Text("0.0.0.0".into()),
            )
            .unwrap();
        s.settings_ui.mcp_client_name = "erp".into();
        let mut h = egui_kittest::Harness::builder()
            .with_size(egui::vec2(900.0, 700.0))
            .build_ui_state(
                |ui, s: &mut AppState| page_editor(s, ui, "Workstation/Remote access"),
                s,
            );
        h.run();
        h.get_by_label_contains("reachable from other computers");
        h.get_by_label("Create token").click();
        h.run();
        let tokens = h.state().settings.text(crate::mcp::TOKENS_SETTING);
        assert!(tokens.starts_with("erp "), "{tokens}");
    }

    #[test]
    fn restore_defaults_returns_only_the_displayed_page() {
        // ECA-019 AC: Restore defaults returns the category's values, and only its.
        use seized_core::config_prefs as cp;
        let tmp = tempfile::tempdir().unwrap();
        let mut s = state(tmp.path());
        s.set_setting(cp::PREFERRED_WIDTH_SETTING, Value::Int(100))
            .unwrap();
        s.set_setting(cp::COLUMN_SIZING_SETTING, Value::Text("off".into()))
            .unwrap();
        s.set_setting(cp::EXIT_CONFIRMATION_SETTING, Value::Bool(false))
            .unwrap();
        reset_page_defaults(&mut s, "User/Configurator/Tables", false);
        assert_eq!(s.settings.int(cp::PREFERRED_WIDTH_SETTING), 0);
        assert_eq!(s.settings.text(cp::COLUMN_SIZING_SETTING), "on_open");
        assert!(
            !s.settings.bool(cp::EXIT_CONFIRMATION_SETTING),
            "another page"
        );
        // A group's context menu resets what is below it.
        reset_page_defaults(&mut s, "User/Configurator", true);
        assert!(s.settings.bool(cp::EXIT_CONFIRMATION_SETTING));
    }

    #[test]
    fn search_reads_the_shown_language_and_the_dialogs_a_page_opens() {
        // UI-042: a text of a follow-up dialog lists its parent page.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = state(tmp.path());
        s.settings_ui.search = "symbol libraries…".into();
        assert!(!visible_pages(&s).iter().any(|p| p.starts_with("User/")));
        s.create_project(tmp.path(), "P").unwrap();
        assert!(visible_pages(&s).iter().any(|p| p.ends_with("Master data")));
        s.set_setting("user.gui.language", Value::Text("de".into()))
            .unwrap();
        s.settings_ui.search = "gewicht".into();
        assert!(visible_pages(&s).contains(&"User/Display/Units".to_string()));
    }

    #[test]
    fn a_cleared_search_returns_to_the_page_open_before() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = state(tmp.path());
        s.settings_ui.open = true;
        s.settings_ui.page = "User/Interfaces".into();
        let mut h = egui_kittest::Harness::builder()
            .with_size(egui::vec2(1000.0, 800.0))
            .build_ui_state(|ui, s: &mut AppState| show(s, ui.ctx()), s);
        h.run();
        h.state_mut().settings_ui.search = "weight".into();
        h.run();
        assert_eq!(h.state().settings_ui.page, "User/Display/Units");
        h.state_mut().settings_ui.search.clear();
        h.run();
        assert_eq!(h.state().settings_ui.page, "User/Interfaces");
    }

    #[test]
    fn an_export_asks_before_it_replaces_a_file() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = state(tmp.path());
        let file = tmp.path().join(export_name("User/Display/Date, time"));
        assert!(file.ends_with("User Display Date, time.toml"));
        std::fs::write(&file, "").unwrap();
        let paths = node_paths(&s, "User/Display");
        export_to(&mut s, &file, &paths, false);
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "");
        export_to(&mut s, &file, &paths, false);
        assert!(
            std::fs::read_to_string(&file)
                .unwrap()
                .contains("length_unit")
        );
    }

    #[test]
    fn search_filters_pages_and_project_pages_need_a_project() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = state(tmp.path());
        assert!(!visible_pages(&s).iter().any(|p| p.starts_with("Project/")));
        s.settings_ui.search = "weight".into();
        assert_eq!(visible_pages(&s), ["User/Display/Units"]);
        assert_eq!(
            tree_nodes(&visible_pages(&s)),
            ["User/Display", "User/Display/Units"],
            "the group above a page is a node too"
        );
        s.settings_ui.search = "INTERFACE".into();
        assert_eq!(
            visible_pages(&s),
            [
                "User/AI agents (MCP)",
                "User/Interfaces",
                "User/User interface",
                "Workstation/Remote access"
            ]
        );
        s.create_project(tmp.path(), "P").unwrap();
        s.settings_ui.search.clear();
        assert!(visible_pages(&s).iter().any(|p| p.starts_with("Project/")));
        // MD-013: the page with the symbol libraries button.
        assert!(
            visible_pages(&s)
                .iter()
                .any(|p| p.starts_with("Project/") && p.ends_with("Master data")),
            "{:?}",
            visible_pages(&s)
        );
    }
}
