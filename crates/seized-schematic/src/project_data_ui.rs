//! Reorganize projects (PRJ-012) and synchronize project data between projects (PRJ-013)
//! (T1.26).

use std::collections::BTreeSet;
use std::path::PathBuf;

use eframe::egui::{self, RichText};
use seized_store::project_data::{self, Item, Kind, Status};
use seized_store::{ProjectDb, project_file};

use crate::app::ok_cancel;
use crate::i18n::I18n;
use crate::state::{AppState, Dialog, STRUCTURE_SETTINGS};
use crate::table::Sort;

/// Which items the lists show besides the type (PRJ-013 Filter).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum SyncFilter {
    #[default]
    Off,
    /// Items in both projects that are not identical.
    Differences,
    /// Items older in the target than in the source.
    Older,
}

impl SyncFilter {
    const ALL: [SyncFilter; 3] = [SyncFilter::Off, SyncFilter::Differences, SyncFilter::Older];

    fn label(self) -> &'static str {
        match self {
            SyncFilter::Off => "Not activated",
            SyncFilter::Differences => "Show differences",
            SyncFilter::Older => "Display older data",
        }
    }
}

/// The Synchronize project data dialog: the open project is the target.
#[derive(Debug, Clone, PartialEq)]
pub struct SyncDialog {
    pub source: String,
    pub target_items: Vec<Item>,
    pub source_items: Vec<Item>,
    /// Type shown; `None` shows all.
    pub kind: Option<Kind>,
    pub filter: SyncFilter,
    /// Selected source items, by kind and name.
    pub selected: BTreeSet<(Kind, String)>,
    pub sort: [Sort; 2],
    pub message: Option<String>,
}

impl SyncDialog {
    /// Items of `items` the type and filter let through, in display order. `other` holds
    /// the counterparts.
    fn visible<'a>(&self, items: &'a [Item], other: &[Item], target: bool) -> Vec<&'a Item> {
        let mut out: Vec<&Item> = items
            .iter()
            .filter(|i| self.kind.as_ref().is_none_or(|k| &i.kind == k))
            .filter(|i| {
                let status = project_data::compare(i, project_data::find(other, i));
                match self.filter {
                    SyncFilter::Off => true,
                    SyncFilter::Differences => {
                        matches!(status, Status::Newer | Status::Older | Status::Differing)
                    }
                    // Target items older than the source's, and those source items.
                    SyncFilter::Older => {
                        status == if target { Status::Older } else { Status::Newer }
                    }
                }
            })
            .collect();
        let sort = self.sort[usize::from(!target)];
        if let Some((column, descending)) = sort {
            out.sort_by_key(|i| sort_key(i, other, column));
            if descending {
                out.reverse();
            }
        }
        out
    }
}

fn sort_key(item: &Item, other: &[Item], column: usize) -> String {
    match column {
        0 => project_data::compare(item, project_data::find(other, item))
            .label()
            .to_string(),
        1 => item.name.clone(),
        2 => kind_label(&item.kind).to_string(),
        _ => format!("{:020}", item.modified.unwrap_or(0)),
    }
}

/// English name of a kind of project data (translated by the caller).
pub fn kind_label(kind: &Kind) -> &'static str {
    match kind {
        Kind::Setting => "Setting",
        Kind::Layer => "Layer",
        Kind::Scheme(group) => match group.as_str() {
            "structure.pages" => "Page structure scheme",
            "properties" => "Property arrangement",
            "filter.pages" => "Page filter",
            "filter.identifiers" => "Identifier filter",
            _ => "Scheme",
        },
    }
}

/// The Reorganize project dialog.
#[derive(Debug, Clone, PartialEq)]
pub struct ReorganizeDialog {
    pub projects: Vec<PathBuf>,
    pub advanced: bool,
    pub result: Option<String>,
}

impl AppState {
    fn target_db(&self) -> Result<ProjectDb, String> {
        let p = self.project.as_ref().ok_or("no project is open")?;
        if p.is_read_only() {
            return Err("the project is open read-only".into());
        }
        ProjectDb::open(&p.db_path(), false).map_err(|e| e.to_string())
    }

    /// The Synchronize project data dialog for the open project, with the source used last.
    pub fn sync_dialog(&self) -> Result<Dialog, String> {
        let target_items = project_data::read(&self.target_db()?).map_err(|e| e.to_string())?;
        let mut d = SyncDialog {
            source: self.settings.text("user.sync.source"),
            target_items,
            source_items: Vec::new(),
            kind: None,
            filter: SyncFilter::Off,
            selected: BTreeSet::new(),
            sort: [None, None],
            message: None,
        };
        if !d.source.trim().is_empty() {
            d.message = self.load_sync_source(&mut d).err();
        }
        Ok(Dialog::SyncProjectData(d))
    }

    /// Reads the source project's data (read-only: it may be open elsewhere).
    pub fn load_sync_source(&self, d: &mut SyncDialog) -> Result<(), String> {
        let path = PathBuf::from(d.source.trim());
        if self.project.as_ref().is_some_and(|p| p.path == path) {
            return Err("Source and target are the same project.".into());
        }
        let db = project_file::db_path_of(&path)
            .and_then(|db| Ok(ProjectDb::open(&db, true)?))
            .map_err(|e| e.to_string())?;
        d.source_items = project_data::read(&db).map_err(|e| e.to_string())?;
        d.selected.clear();
        Ok(())
    }

    /// Transfers `items` from the dialog's source into the open project (PRJ-013) and
    /// reloads its settings and schemes. Page structure settings are checked first, as when
    /// they are edited. Settings and schemes cannot be undone, as settings are not part of
    /// the undo history; layers are document objects and change as one undoable step.
    pub fn sync_transfer(&mut self, d: &mut SyncDialog, items: &[Item]) -> Result<usize, String> {
        if items.is_empty() {
            return Ok(0);
        }
        let structure: Vec<&Item> = items
            .iter()
            .filter(|i| i.kind == Kind::Setting && i.name.starts_with(STRUCTURE_SETTINGS))
            .collect();
        if !structure.is_empty() {
            let mut candidate = self.settings.clone();
            for i in structure {
                let value = serde_json::from_str(&i.value).map_err(|e| e.to_string())?;
                candidate.set(&i.name, value).map_err(|e| e.to_string())?;
            }
            self.check_structure(&candidate)?;
        }
        // Layers through the session (ADR-0008): one undoable step.
        let layer_contents: Vec<&str> = items
            .iter()
            .filter(|i| i.kind == Kind::Layer)
            .map(|i| i.value.as_str())
            .collect();
        if !layer_contents.is_empty() {
            let layers = self.layers().ok_or("no project is open")?;
            let p = self.project.as_mut().ok_or("no project is open")?;
            let changes = seized_core::layers::take_over(&layers, p.root, &layer_contents)?;
            p.session
                .commit("Synchronize layers", changes)
                .map_err(|e| e.to_string())?;
        }
        let mut db = self.target_db()?;
        project_data::transfer(&mut db, items).map_err(|e| e.to_string())?;
        d.target_items = project_data::read(&db).map_err(|e| e.to_string())?;
        drop(db);
        let path = self.project.as_ref().expect("checked").db_path();
        self.load_project_data(&path);
        self.apply_settings();
        self.set_setting(
            "user.sync.source",
            seized_core::value::Value::Text(d.source.trim().to_string()),
        )?;
        self.status = format!(
            "{} {}",
            items.len(),
            self.i18n.tr("item(s) of project data transferred")
        );
        Ok(items.len())
    }

    /// Reorganizes the projects one after another (PRJ-012); the project open here is
    /// closed for it and reopened. Returns a summary.
    pub fn reorganize_projects(&mut self, d: &ReorganizeDialog) -> Result<String, String> {
        let mut lines = Vec::new();
        for p in &d.projects {
            let r = self.with_closed(p, |_| {
                project_data::reorganize(p, d.advanced).map_err(|e| format!("{}: {e}", p.display()))
            })?;
            let name = p
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default();
            let mut line = format!(
                "{name}: {} KB, {} {} KB",
                r.before.div_ceil(1024),
                self.i18n.tr("now"),
                r.after.div_ceil(1024)
            );
            if d.advanced {
                line.push_str(&format!(
                    ", {} {}",
                    r.orphans,
                    self.i18n.tr("orphaned object(s) removed")
                ));
            }
            lines.push(line);
        }
        self.status = self.i18n.tr("Reorganized").to_string();
        Ok(lines.join("\n"))
    }
}

/// The Synchronize project data dialog. Returns true when it closes.
pub fn sync_ui(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, d: &mut SyncDialog) -> bool {
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Source project"));
        let edit = ui
            .add(egui::TextEdit::singleline(&mut d.source).desired_width(360.0))
            .labelled_by(l.id);
        let mut load = edit.lost_focus() && !d.source.trim().is_empty();
        if ui
            .button("…")
            .on_hover_text(i.tr("Choose the source project"))
            .clicked()
            && let Some(p) = state.picker.pick_project(&state.projects_dir)
        {
            d.source = p.display().to_string();
            load = true;
        }
        if load {
            d.message = state.load_sync_source(d).err();
        }
    });
    ui.horizontal(|ui| {
        ui.label(i.tr("Type"));
        let mut kinds: Vec<Kind> = d
            .target_items
            .iter()
            .chain(&d.source_items)
            .map(|it| it.kind.clone())
            .collect();
        kinds.sort();
        kinds.dedup();
        egui::ComboBox::from_id_salt("sync_kind")
            .selected_text(match &d.kind {
                None => i.tr("All").to_string(),
                Some(k) => i.tr(kind_label(k)).to_string(),
            })
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut d.kind, None, i.tr("All"));
                for k in kinds {
                    let label = i.tr(kind_label(&k)).to_string();
                    ui.selectable_value(&mut d.kind, Some(k), label);
                }
            });
        ui.label(i.tr("Filter"));
        egui::ComboBox::from_id_salt("sync_filter")
            .selected_text(i.tr(d.filter.label()))
            .show_ui(ui, |ui| {
                for f in SyncFilter::ALL {
                    ui.selectable_value(&mut d.filter, f, i.tr(f.label()));
                }
            });
        ui.separator();
        ui.menu_button(i.tr("Update"), |ui| {
            if ui
                .button(i.tr("Update project"))
                .on_hover_text(
                    i.tr("Replace every item that is older or differs with the source's"),
                )
                .clicked()
            {
                let items = project_data::update_selection(&d.target_items, &d.source_items);
                d.message = state.sync_transfer(d, &items).err();
                ui.close();
            }
            if ui
                .button(i.tr("Complete project"))
                .on_hover_text(i.tr("Add the items only the source has"))
                .clicked()
            {
                let items = project_data::complete_selection(&d.target_items, &d.source_items);
                d.message = state.sync_transfer(d, &items).err();
                ui.close();
            }
        });
    });
    let fmt = state.display_format();
    let titles: Vec<String> = ["Status", "Name", "Type", "Modification date"]
        .iter()
        .map(|t| i.tr(t).to_string())
        .collect();
    let registry = state.settings.registry.clone();
    let name_of = |it: &Item| match it.kind {
        Kind::Setting => registry
            .get(&it.name)
            .map(|def| i.tr(def.label).to_string())
            .unwrap_or_else(|| it.name.clone()),
        Kind::Scheme(_) | Kind::Layer => it.name.clone(),
    };
    let mut transfer = false;
    ui.horizontal_top(|ui| {
        for target in [true, false] {
            let (items, other) = if target {
                (&d.target_items, &d.source_items)
            } else {
                (&d.source_items, &d.target_items)
            };
            let rows: Vec<Item> = d
                .visible(items, other, target)
                .into_iter()
                .cloned()
                .collect();
            let other = other.clone();
            ui.vertical(|ui| {
                ui.set_width(330.0);
                ui.label(
                    RichText::new(i.tr(if target {
                        "Target (open project)"
                    } else {
                        "Source"
                    }))
                    .strong(),
                );
                let id = if target { "sync_target" } else { "sync_source" };
                let k = usize::from(!target);
                let mut memory = state.table_memory(id);
                let mut selected = d.selected.clone();
                ui.allocate_ui(egui::vec2(330.0, 280.0), |ui| {
                    let out = crate::table::show(
                        ui,
                        i,
                        id,
                        &titles,
                        d.sort[k],
                        &mut memory,
                        rows.len(),
                        None,
                        crate::table::Features::default(),
                        |ui, r, c| {
                            let it = &rows[r];
                            let text = match c {
                                0 => i
                                    .tr(project_data::compare(it, project_data::find(&other, it))
                                        .label())
                                    .to_string(),
                                1 => name_of(it),
                                2 => i.tr(kind_label(&it.kind)).to_string(),
                                _ => it
                                    .modified
                                    .map(|t| fmt.date_time.date_time(t))
                                    .unwrap_or_default(),
                            };
                            if target {
                                ui.label(text);
                            } else {
                                // Source rows select (Ctrl adds) for the single transfer.
                                let key = (it.kind.clone(), it.name.clone());
                                let on = selected.contains(&key);
                                if ui.selectable_label(on, text).clicked() {
                                    if !ui.input(|inp| inp.modifiers.command) {
                                        selected.clear();
                                    }
                                    if on {
                                        selected.remove(&key);
                                    } else {
                                        selected.insert(key);
                                    }
                                }
                            }
                        },
                    );
                    if let Some(sort) = out.sort_changed {
                        d.sort[k] = sort;
                    }
                    if out.memory_changed {
                        state.set_table_memory(id, memory);
                    }
                });
                if !target {
                    d.selected = selected;
                }
            });
            if target {
                ui.vertical(|ui| {
                    ui.add_space(120.0);
                    if ui
                        .add_enabled(!d.selected.is_empty(), egui::Button::new("⏴"))
                        .on_hover_text(i.tr("Transfer the selected source items"))
                        .clicked()
                    {
                        transfer = true;
                    }
                });
            }
        }
    });
    if transfer {
        let items: Vec<Item> = d
            .source_items
            .iter()
            .filter(|it| d.selected.contains(&(it.kind.clone(), it.name.clone())))
            .cloned()
            .collect();
        d.message = state.sync_transfer(d, &items).err();
    }
    ui.weak(i.tr("Transferred settings and schemes cannot be undone."));
    if let Some(m) = &d.message {
        ui.colored_label(ui.visuals().warn_fg_color, i.tr(m));
    }
    ui.separator();
    ui.button(i.tr("Close")).clicked() || ui.input(|inp| inp.key_pressed(egui::Key::Escape))
}

/// The Reorganize project dialog. Returns true when it closes.
pub fn reorganize_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut ReorganizeDialog,
) -> bool {
    for p in &d.projects {
        ui.label(
            p.file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default(),
        )
        .on_hover_text(p.display().to_string());
    }
    ui.label(i.tr(
        "Reorganizing removes the space deleted data left behind and shrinks the database. Back the project up first.",
    ));
    ui.checkbox(&mut d.advanced, i.tr("Advanced mode"))
        .on_hover_text(
            i.tr("Also remove objects whose parent no longer exists (left behind by damage)"),
        );
    if let Some(r) = &d.result {
        ui.separator();
        ui.label(r);
        ui.separator();
        return ui.button(i.tr("Close")).clicked();
    }
    match ok_cancel(ui, i, "Reorganize") {
        Some(true) => {
            d.result = Some(match state.reorganize_projects(d) {
                Ok(summary) => summary,
                Err(e) => e,
            });
            false
        }
        Some(false) => true,
        None => false,
    }
}

/// A Reorganize dialog for `projects`.
pub fn reorganize_dialog(projects: Vec<PathBuf>) -> Dialog {
    Dialog::Reorganize(ReorganizeDialog {
        projects,
        advanced: false,
        result: None,
    })
}
