//! Information page of the backstage view: the active project's Properties, Structure,
//! Statistics and Users tabs (T1.10, T1.12; spec PRJ-014, PRJ-022, PRJ-025, PRJ-026, PRJ-038).

use std::collections::BTreeSet;

use eframe::egui::{self, RichText};
use seized_core::PageType;
use seized_core::device_structure::{DeviceCategory, DeviceScheme, DeviceStructures};
use seized_core::identifier::{Block, BlockState};
use seized_core::page::PageRef;
use seized_core::page::PageScheme;
use seized_core::props::{PropertyDef, class};
use seized_core::value::Value;
use seized_store::project_file::{Presence, project_name};

use crate::app::SeizedSchematicApp;
use crate::i18n::I18n;
use crate::property_panel::{GridDoc, Mode, apply_edit, property_grid, rows_for};
use crate::state::AppState;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum InfoTab {
    #[default]
    Properties,
    Structure,
    Statistics,
    Users,
    /// The latest project checks (PRJ-036).
    Status,
}

/// The Structure tab's page scheme while it is edited (PRJ-026, PRJ-029).
#[derive(Debug, Clone, PartialEq)]
pub struct StructureEdit {
    /// Scheme selected in the toolbar.
    pub scheme_name: String,
    /// Blocks and states as edited; Apply gives them to the project.
    pub scheme: PageScheme,
    /// Name for New and Copy, path for Import.
    pub name_buf: String,
    /// The device structures as edited, one scheme per category (PRJ-026, ADR-0023).
    pub devices: DeviceStructures,
    /// Extended reference identification (PRJ-032).
    pub extended: bool,
    /// The device structure dialog, open for a category (PRJ-030).
    pub device_dialog: Option<DeviceDialog>,
}

/// The device structure dialog (PRJ-030): a category's scheme from the scheme set, its
/// blocks' states editable.
#[derive(Debug, Clone, PartialEq)]
pub struct DeviceDialog {
    pub category: DeviceCategory,
    pub scheme_name: String,
    pub scheme: DeviceScheme,
    pub name_buf: String,
}

impl StructureEdit {
    /// The structure `settings` give a project.
    pub fn of(settings: &seized_core::settings::Settings) -> Self {
        StructureEdit {
            scheme_name: settings.text("project.structure.page_scheme").to_string(),
            scheme: PageScheme::parse(&settings.text("project.structure.page_blocks"))
                .unwrap_or_else(|_| PageScheme::all_identifying()),
            name_buf: String::new(),
            devices: DeviceStructures::from_settings(settings),
            extended: settings.bool(seized_core::boxes::EXTENDED_REFERENCE),
            device_dialog: None,
        }
    }

    fn page_differs(&self, other: &Self) -> bool {
        self.scheme != other.scheme || self.scheme_name != other.scheme_name
    }

    pub fn differs(&self, other: &Self) -> bool {
        self.page_differs(other) || self.devices != other.devices || self.extended != other.extended
    }
}

impl AppState {
    /// Gives the current project the structure `new` (PRJ-026) where it differs.
    pub fn apply_structure(&mut self, new: &StructureEdit) -> Result<(), String> {
        let old = StructureEdit::of(&self.settings);
        if new.extended != old.extended {
            self.set_setting(
                seized_core::boxes::EXTENDED_REFERENCE,
                Value::Bool(new.extended),
            )?;
        }
        if new.page_differs(&old) {
            self.set_page_scheme(&new.scheme_name, &new.scheme)?;
        }
        if new.devices != old.devices {
            self.set_device_structures(&new.devices)?;
        }
        Ok(())
    }
}

/// The page structure scheme with the state and order of each block (PRJ-029); new schemes
/// are kept as `origin`'s.
pub fn page_structure_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    edit: &mut StructureEdit,
    origin: seized_core::scheme::SchemeOrigin,
    syntax: &seized_core::identifier::Syntax,
    error: &mut Option<String>,
) {
    use crate::widgets::{SchemeTarget, run_scheme_cmd, scheme_bar};
    let extended = edit.extended;
    ui.label(RichText::new(i.tr("Pages")).strong());
    let cmd = scheme_bar(
        ui,
        i,
        "page_schemes",
        &state.page_schemes,
        &edit.scheme_name,
    );
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Name"));
        ui.text_edit_singleline(&mut edit.name_buf)
            .labelled_by(l.id);
    });
    let values = |scheme: &PageScheme| {
        std::collections::BTreeMap::from([("blocks".to_string(), Value::Text(scheme.to_text()))])
    };
    if let Some(cmd) = cmd {
        let current = values(&edit.scheme);
        let result = run_scheme_cmd(
            cmd,
            SchemeTarget {
                set: &mut state.page_schemes,
                selected: &edit.scheme_name,
                origin,
                config_root: &state.config.root,
            },
            &mut edit.name_buf,
            || current,
            i,
        )
        .and_then(|out| {
            if let Some(n) = out.selected {
                let set = &state.page_schemes;
                edit.scheme = set
                    .get(&n)
                    .ok_or_else(|| format!("no scheme named {n}"))
                    .and_then(crate::state::page_scheme_of)?;
                edit.scheme_name = n;
            }
            if let Some(m) = out.status {
                state.status = m;
            }
            if out.changed {
                let set = state.page_schemes.clone();
                state
                    .save_scheme_set(&set)
                    .map_err(|e| format!("Saving page structure schemes failed: {e}"))?;
            }
            Ok(())
        });
        if let Err(e) = result {
            *error = Some(e);
        }
    }
    // PRJ-029, ADR-0026: the object identifier, with extended reference identification.
    let mut object = edit.scheme.uses_object_identifier();
    if ui
        .add_enabled(
            extended,
            egui::Checkbox::new(&mut object, i.tr("Object identifier: use for structuring")),
        )
        .on_hover_text(i.tr(
            "Pages are named by the object they document and the document type: -K01.Q01&EFS/1",
        ))
        .changed()
    {
        for (b, st) in edit.scheme.blocks.iter_mut() {
            if *b == Block::ObjectIdentifier {
                *st = if object {
                    BlockState::Identifying
                } else {
                    BlockState::NotAvailable
                };
            }
        }
        edit.scheme = edit.scheme.normalized(true);
    }
    let blocks = &mut edit.scheme.blocks;
    let mut swap = None;
    egui::Grid::new("page_scheme")
        .num_columns(3)
        .striped(true)
        .show(ui, |ui| {
            ui.strong(i.tr("Structure"));
            ui.strong(i.tr("Value"));
            ui.end_row();
            // The hidden object identifier row is no place to move a block to.
            let visible: Vec<usize> = blocks
                .iter()
                .enumerate()
                .filter(|(_, (b, _))| *b != Block::ObjectIdentifier)
                .map(|(k, _)| k)
                .collect();
            let (first, last) = (
                visible.first().copied().unwrap_or(0),
                visible.last().copied().unwrap_or(0),
            );
            for (k, (block, state)) in blocks.iter_mut().enumerate() {
                // The object identifier has its checkbox; with it, only the document
                // type is open, in a fixed order.
                if *block == Block::ObjectIdentifier {
                    continue;
                }
                let fixed = object && *block != Block::DocumentType;
                let l = ui.label(format!("{} ({})", i.tr(block.label()), syntax.sign(*block)));
                ui.add_enabled_ui(!fixed, |ui| {
                    egui::ComboBox::from_id_salt(("block_state", block.key()))
                        .selected_text(i.tr(state.label()))
                        .show_ui(ui, |ui| {
                            for st in BlockState::ALL {
                                ui.selectable_value(state, st, i.tr(st.label()));
                            }
                        })
                        .response
                        .labelled_by(l.id);
                });
                ui.horizontal(|ui| {
                    // The order of the rows is the order of the blocks in names and trees.
                    if ui
                        .add_enabled(!object && k > first, egui::Button::new("⏶"))
                        .on_hover_text(i.tr("Move up"))
                        .clicked()
                    {
                        let prev = visible.iter().rev().find(|v| **v < k).copied();
                        swap = prev.map(|p| (p, k));
                    }
                    if ui
                        .add_enabled(!object && k < last, egui::Button::new("⏷"))
                        .on_hover_text(i.tr("Move down"))
                        .clicked()
                    {
                        let next = visible.iter().find(|v| **v > k).copied();
                        swap = next.map(|n| (k, n));
                    }
                });
                ui.end_row();
            }
        });
    if let Some((a, b)) = swap {
        blocks.swap(a, b);
    }
}

/// The Extended reference identification checkbox (PRJ-032); true when it changed.
pub fn extended_reference_ui(ui: &mut egui::Ui, i: &I18n, on: &mut bool, enabled: bool) -> bool {
    ui.add_enabled(
        enabled,
        egui::Checkbox::new(on, i.tr("Extended reference identification")),
    )
    .on_hover_text(i.tr(
        "Devices follow IEC 81346: pages do not structure them and the device sign is always written",
    ))
    .changed()
}

/// One device structure per category; "…" opens the device structure dialog (PRJ-026).
/// `settings` are the project's.
pub fn device_structures_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    edit: &mut StructureEdit,
    settings: &seized_core::settings::Settings,
    syntax: &seized_core::identifier::Syntax,
) {
    let extended = edit.extended;
    let device_schemes = &state.device_schemes;
    // PRJ-026: the deprecated superior option, only where used or allowed; not under
    // extended reference identification.
    let offer_superior =
        settings.bool(seized_core::settings::NON_STANDARD_STRUCTURE) || edit.devices.any_superior();
    egui::Grid::new("device_structures")
        .num_columns(4)
        .striped(true)
        .show(ui, |ui| {
            for cat in DeviceCategory::ALL {
                let l = ui.label(i.tr(cat.label()));
                let scheme = edit.devices.of(cat).clone();
                let name = device_schemes
                    .iter()
                    .find(|s| crate::state::device_scheme_of(s).ok().as_ref() == Some(&scheme))
                    .map_or_else(|| i.tr("(own)").to_string(), |s| s.name.clone());
                egui::ComboBox::from_id_salt(("device_scheme", cat.key()))
                    .selected_text(name)
                    .show_ui(ui, |ui| {
                        for s in device_schemes.iter() {
                            let Ok(sc) = crate::state::device_scheme_of(s) else {
                                continue;
                            };
                            if ui.selectable_label(sc == scheme, &s.name).clicked() {
                                edit.devices.set(cat, sc);
                            }
                        }
                    })
                    .response
                    .labelled_by(l.id);
                if ui
                    .button("…")
                    .labelled_by(l.id)
                    .on_hover_text(i.tr("Device structure"))
                    .clicked()
                {
                    let scheme_name = device_schemes
                        .iter()
                        .find(|s| {
                            crate::state::device_scheme_of(s).ok().as_ref() == Some(&scheme)
                        })
                        .map_or_else(
                            || seized_core::scheme::DEFAULT_SCHEME.to_string(),
                            |s| s.name.clone(),
                        );
                    edit.device_dialog = Some(DeviceDialog {
                        category: cat,
                        scheme_name,
                        scheme,
                        name_buf: String::new(),
                    });
                }
                if offer_superior && cat.superior_setting().is_some() {
                    let has_blocks = seized_core::device_structure::STRUCTURE_BLOCKS
                        .iter()
                        .any(|b| edit.devices.of(cat).uses(*b));
                    let mut on = edit.devices.superior(cat);
                    if ui
                        .add_enabled(
                            has_blocks && !extended,
                            egui::Checkbox::new(&mut on, i.tr("Superior")),
                        )
                        .on_hover_text(i.tr(
                            "Deprecated: devices typed without the device sign have no structure (X3 stays X3)",
                        ))
                        .changed()
                    {
                        edit.devices.set_superior(cat, on);
                    }
                }
                ui.end_row();
            }
        });
    if let Some(mut d) = edit.device_dialog.take() {
        match device_dialog(state, ui.ctx(), i, &mut d, syntax) {
            Some(true) => edit.devices.set(d.category, d.scheme),
            Some(false) => {}
            None => edit.device_dialog = Some(d),
        }
    }
}

/// State of the Information page.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct InfoPage {
    pub tab: InfoTab,
    /// The project-name field while it is edited (`None`: shows the project's name).
    pub name: Option<String>,
    /// A rename waiting for confirmation (PRJ-022).
    pub confirm_rename: Option<String>,
    /// Category filter of the property list (`None`: all).
    pub category: Option<String>,
    /// The New dialog: properties offered, and whether each is ticked.
    pub adding: Option<Vec<(String, bool)>>,
    /// The Users tab's list as last read (`None`: read it on the next frame).
    pub users: Option<Vec<Presence>>,
    /// Selected rows of the Users tab.
    pub selected_users: BTreeSet<usize>,
    /// The Structure tab's editor (`None`: start from the project's structure).
    pub structure: Option<Box<StructureEdit>>,
    pub error: Option<String>,
}

/// Column titles of the Users tab (PRJ-038).
const USER_COLUMNS: [&str; 6] = [
    "Sign-in name",
    "Name",
    "Phone",
    "E-mail",
    "Computer name",
    "Mode",
];

fn user_cells(u: &Presence) -> [&str; 6] {
    [
        &u.sign_in,
        &u.name,
        &u.phone,
        &u.email,
        &u.computer,
        u.mode.label(),
    ]
}

/// Rows as tab-separated text with a header line, which spreadsheets paste as cells.
pub fn users_tsv<'a>(titles: &[String], users: impl IntoIterator<Item = &'a Presence>) -> String {
    let mut out = titles.join("\t");
    for u in users {
        out.push('\n');
        out.push_str(&user_cells(u).join("\t"));
    }
    out
}

/// A `mailto:` link to the users' e-mail addresses; `None` if nobody has one.
pub fn users_mailto<'a>(users: impl IntoIterator<Item = &'a Presence>) -> Option<String> {
    let to: Vec<&str> = users
        .into_iter()
        .map(|u| u.email.trim())
        .filter(|e| !e.is_empty())
        .collect();
    (!to.is_empty()).then(|| format!("mailto:{}", to.join(",")))
}

/// One row of the Statistics tab.
#[derive(Debug, Clone, PartialEq)]
pub struct TypeCount {
    pub page_type: PageType,
    pub quantity: usize,
    /// Newest creation date among the pages of the type.
    pub last_change: Option<i64>,
    /// Frozen report pages of the type (RPT-033).
    pub frozen: usize,
}

/// Page counts per page type and totals (PRJ-025).
#[derive(Debug, Clone, PartialEq)]
pub struct Statistics {
    pub rows: Vec<TypeCount>,
    /// Pages made by the user (all but generated reports).
    pub created: usize,
    /// Report pages (generated by evaluations).
    pub reports: usize,
    pub total: usize,
    /// PRJ-025: the layout spaces (ADR-0119).
    pub layout_spaces: usize,
}

/// Page statistics of `doc` (PRJ-025). "Last change" is the newest creation date of a page of
/// the type: deletions leave no trace in the project yet.
pub fn statistics_of(doc: &seized_core::object::Document) -> Statistics {
    let mut rows: Vec<TypeCount> = PageType::ALL
        .iter()
        .map(|t| TypeCount {
            page_type: *t,
            quantity: 0,
            last_change: None,
            frozen: 0,
        })
        .collect();
    for o in doc.of_class(class::PAGE) {
        let p = PageRef(o);
        let row = rows
            .iter_mut()
            .find(|r| r.page_type == p.page_type())
            .expect("every page type has a row");
        row.quantity += 1;
        if seized_core::report::is_frozen(o) {
            row.frozen += 1;
        }
        if let Some(Value::DateTime(t)) = o.get("creation_date") {
            row.last_change = row.last_change.max(Some(*t));
        }
    }
    let total: usize = rows.iter().map(|r| r.quantity).sum();
    let reports = rows
        .iter()
        .filter(|r| r.page_type == PageType::Report)
        .map(|r| r.quantity)
        .sum();
    Statistics {
        rows,
        created: total - reports,
        reports,
        total,
        layout_spaces: seized_core::layout_space::count(doc),
    }
}

/// The Statistics tab's table and totals (PRJ-025), for the open project or one selected in
/// project management.
pub fn statistics_view(state: &mut AppState, ui: &mut egui::Ui, stats: &Statistics) {
    let i = state.i18n.clone();
    let fmt = state.display_format();
    let titles: Vec<String> = ["Page type", "Quantity", "Last change", "Frozen pages"]
        .iter()
        .map(|t| i.tr(t).to_string())
        .collect();
    let mut memory = state.table_memory("project_statistics");
    ui.allocate_ui(egui::vec2(ui.available_width(), 260.0), |ui| {
        let out = crate::table::show(
            ui,
            &i,
            "project_statistics",
            &titles,
            None,
            &mut memory,
            stats.rows.len(),
            None,
            crate::table::Features::default(),
            |ui, r, k| {
                let row = &stats.rows[r];
                let text = match k {
                    0 => i.tr(row.page_type.label()).to_string(),
                    1 => row.quantity.to_string(),
                    2 => row
                        .last_change
                        .map(|t| fmt.date_time.date_time(t))
                        .unwrap_or_default(),
                    // RPT-033: frozen report pages per page type.
                    _ => row.frozen.to_string(),
                };
                ui.label(text);
            },
        );
        if out.memory_changed {
            state.set_table_memory("project_statistics", memory);
        }
    });
    ui.separator();
    egui::Grid::new("info_totals")
        .num_columns(2)
        .show(ui, |ui| {
            for (label, n) in [
                ("Created pages", stats.created),
                ("Generated report pages", stats.reports),
                ("Total number of pages", stats.total),
                ("Number of layout spaces", stats.layout_spaces),
            ] {
                ui.label(i.tr(label));
                ui.label(n.to_string());
                ui.end_row();
            }
        });
}

/// The users that have project `path` open, as a table (PRJ-038).
pub fn users_view(ui: &mut egui::Ui, i: &I18n, users: &[Presence]) {
    if users.is_empty() {
        ui.weak(i.tr("Nobody has the project open."));
        return;
    }
    egui::Grid::new("project_users")
        .striped(true)
        .show(ui, |ui| {
            for t in USER_COLUMNS {
                ui.strong(i.tr(t));
            }
            ui.end_row();
            for u in users {
                for c in user_cells(u) {
                    ui.label(c);
                }
                ui.end_row();
            }
        });
}

impl AppState {
    /// Page statistics of the open project (PRJ-025).
    pub fn page_statistics(&self) -> Option<Statistics> {
        Some(statistics_of(&self.session()?.doc))
    }

    /// Renames the open project: it is closed, its files renamed, and reopened in the same mode;
    /// its name property follows (PRJ-022). On failure the project is reopened unchanged.
    pub fn rename_project(&mut self, new_name: &str) -> Result<(), String> {
        let (path, mode) = self
            .project
            .as_ref()
            .map(|p| (p.path.clone(), p.mode))
            .ok_or("no project is open")?;
        let new_name = new_name.trim();
        self.close_project();
        let new_path = match seized_store::project_file::rename(&path, new_name) {
            Ok(p) => p,
            Err(e) => {
                let back = self.open_project(&path, mode);
                return Err(match back {
                    Ok(()) => e.to_string(),
                    Err(b) => format!("{e}; reopening failed: {b}"),
                });
            }
        };
        self.recent.prune_missing();
        self.open_project(&new_path, mode)?;
        let p = self
            .project
            .as_mut()
            .ok_or("the renamed project did not open")?;
        let root = p.root;
        p.session
            .commit_system(
                "Rename project",
                vec![seized_core::command::Change::set(
                    root,
                    "project_name",
                    Value::Text(new_name.into()),
                )],
            )
            .map_err(|e| e.to_string())?;
        self.status = format!("Renamed the project to {new_name}");
        Ok(())
    }

    /// Adds properties to the project with an empty value, so they are listed (PRJ-022 New).
    pub fn add_project_properties(&mut self, keys: &[String]) -> Result<(), String> {
        let p = self.project.as_ref().ok_or("no project is open")?;
        let root = p.root;
        let reg = &p.session.registry;
        let values: Vec<(String, Value)> = keys
            .iter()
            .filter_map(|k| reg.get(class::PROJECT, k))
            .map(|d| (d.key.clone(), Value::default_for(d.value_type)))
            .collect();
        for (key, value) in values {
            self.set_property(&[root], &key, 0, Some(value))?;
        }
        Ok(())
    }
}

/// Whether a property belongs to the chosen category (`None`: all).
fn in_category(category: &Option<String>, d: &PropertyDef) -> bool {
    category.as_ref().is_none_or(|c| *c == d.category)
}

/// The device structure dialog (PRJ-030): the scheme toolbar and the state of each structure
/// block; the device identifier always identifies. `Some(true)` on OK.
fn device_dialog(
    state: &mut AppState,
    ctx: &egui::Context,
    i: &I18n,
    d: &mut DeviceDialog,
    syntax: &seized_core::identifier::Syntax,
) -> Option<bool> {
    use crate::widgets::{SchemeTarget, run_scheme_cmd, scheme_bar};
    use seized_core::scheme::SchemeOrigin;
    let mut answer = None;
    egui::Window::new(format!(
        "{}: {}",
        i.tr("Device structure"),
        i.tr(d.category.label())
    ))
    .id(egui::Id::unique("device_structure_dialog"))
    .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
    .collapsible(false)
    .resizable(false)
    .order(egui::Order::Foreground)
    .show(ctx, |ui| {
        let cmd = scheme_bar(
            ui,
            i,
            "device_schemes",
            &state.device_schemes,
            &d.scheme_name,
        );
        ui.horizontal(|ui| {
            let l = ui.label(i.tr("Name"));
            ui.text_edit_singleline(&mut d.name_buf).labelled_by(l.id);
        });
        if let Some(cmd) = cmd {
            let values = std::collections::BTreeMap::from([(
                "blocks".to_string(),
                Value::Text(d.scheme.to_text()),
            )]);
            let origin = if state.can_edit() || state.target_schemes {
                SchemeOrigin::Project
            } else {
                SchemeOrigin::User
            };
            let config_root = state.config.root.clone();
            let result = run_scheme_cmd(
                cmd,
                SchemeTarget {
                    set: &mut state.device_schemes,
                    selected: &d.scheme_name,
                    origin,
                    config_root: &config_root,
                },
                &mut d.name_buf,
                || values,
                i,
            )
            .and_then(|out| {
                if let Some(n) = out.selected {
                    d.scheme = state
                        .device_schemes
                        .get(&n)
                        .ok_or_else(|| format!("no scheme named {n}"))
                        .and_then(crate::state::device_scheme_of)?;
                    d.scheme_name = n;
                }
                if let Some(m) = out.status {
                    state.status = m;
                }
                if out.changed {
                    let set = state.device_schemes.clone();
                    state
                        .save_scheme_set(&set)
                        .map_err(|e| format!("Saving device structure schemes failed: {e}"))?;
                }
                Ok(())
            });
            if let Err(e) = result {
                state.status = e;
            }
        }
        egui::Grid::new("device_scheme")
            .num_columns(2)
            .striped(true)
            .show(ui, |ui| {
                ui.strong(i.tr("Structure"));
                ui.strong(i.tr("Value"));
                ui.end_row();
                for (block, st) in d.scheme.blocks.iter_mut() {
                    let l = ui.label(format!("{} ({})", i.tr(block.label()), syntax.sign(*block)));
                    egui::ComboBox::from_id_salt(("device_block_state", block.key()))
                        .selected_text(i.tr(st.label()))
                        .show_ui(ui, |ui| {
                            for x in BlockState::ALL {
                                ui.selectable_value(st, x, i.tr(x.label()));
                            }
                        })
                        .response
                        .labelled_by(l.id);
                    ui.end_row();
                }
                let b = seized_core::identifier::Block::Device;
                ui.label(format!("{} ({})", i.tr(b.label()), syntax.sign(b)));
                ui.weak(i.tr(BlockState::Identifying.label()));
                ui.end_row();
            });
        answer = crate::app::ok_cancel(ui, i, "OK");
    });
    answer
}

impl SeizedSchematicApp {
    /// The Information page (PRJ-014): Properties and Statistics of the active project.
    pub(crate) fn info_page(&mut self, ui: &mut egui::Ui, page: &mut InfoPage) {
        let i = self.state.i18n.clone();
        if !self.state.has_project() {
            ui.weak(i.tr("No project open."));
            return;
        }
        ui.horizontal(|ui| {
            ui.selectable_value(&mut page.tab, InfoTab::Properties, i.tr("Properties"));
            ui.selectable_value(&mut page.tab, InfoTab::Structure, i.tr("Structure"));
            ui.selectable_value(&mut page.tab, InfoTab::Statistics, i.tr("Statistics"));
            ui.selectable_value(&mut page.tab, InfoTab::Status, i.tr("Status"));
            ui.selectable_value(&mut page.tab, InfoTab::Users, i.tr("Users"));
        });
        ui.separator();
        match page.tab {
            InfoTab::Properties => self.properties_tab(ui, page),
            InfoTab::Structure => self.structure_tab(ui, page),
            InfoTab::Statistics => self.statistics_tab(ui),
            InfoTab::Status => {
                let i = self.state.i18n.clone();
                crate::check_ui::status_tab(&self.state, ui, &i);
            }
            InfoTab::Users => self.users_tab(ui, page),
        }
    }

    /// Properties tab (PRJ-022).
    fn properties_tab(&mut self, ui: &mut egui::Ui, page: &mut InfoPage) {
        let i = self.state.i18n.clone();
        let Some(p) = &self.state.project else {
            return;
        };
        let (current, path, root) = (project_name(p), p.path.clone(), p.root);
        let can_edit = self.state.can_edit();
        egui::Grid::new("info_header")
            .num_columns(3)
            .show(ui, |ui| {
                // Project name: Enter or leaving the field asks to rename the project.
                let l = ui.label(i.tr("Project name"));
                let mut text = page.name.clone().unwrap_or_else(|| current.clone());
                let r = ui
                    .add_enabled(can_edit, egui::TextEdit::singleline(&mut text))
                    .labelled_by(l.id);
                if r.has_focus() || r.changed() {
                    page.name = Some(text.clone());
                }
                if r.lost_focus() {
                    if text.trim() != current && !text.trim().is_empty() {
                        page.confirm_rename = Some(text.trim().to_string());
                    }
                    page.name = None;
                }
                if ui.button(i.tr("Copy")).clicked() {
                    ui.ctx().copy_text(current.clone());
                }
                ui.end_row();
                ui.label(i.tr("Project path"));
                ui.add(egui::Label::new(path.display().to_string()).selectable(true));
                if ui.button(i.tr("Copy")).clicked() {
                    ui.ctx().copy_text(path.display().to_string());
                }
                ui.end_row();
            });
        if let Some(new) = page.confirm_rename.clone() {
            ui.horizontal(|ui| {
                ui.label(format!(
                    "{} \"{current}\" ⏵ \"{new}\"?",
                    i.tr("Rename the project (its files are renamed too)")
                ));
                if ui.button(i.tr("Rename")).clicked() {
                    page.error = self.state.rename_project(&new).err();
                    page.confirm_rename = None;
                }
                if ui.button(i.tr("Cancel")).clicked() {
                    page.confirm_rename = None;
                }
            });
        }
        if let Some(e) = &page.error {
            ui.colored_label(ui.visuals().error_fg_color, e);
        }
        ui.separator();
        // Category filter, New and Delete.
        let defs: Vec<PropertyDef> = self
            .state
            .session()
            .map(|s| s.registry.listed(class::PROJECT).cloned().collect())
            .unwrap_or_default();
        let categories: BTreeSet<String> = defs.iter().map(|d| d.category.clone()).collect();
        ui.horizontal(|ui| {
            let l = ui.label(i.tr("Category"));
            egui::ComboBox::from_id_salt("info_category")
                .selected_text(
                    page.category
                        .clone()
                        .unwrap_or_else(|| i.tr("All").to_string()),
                )
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut page.category, None, i.tr("All"));
                    for c in &categories {
                        ui.selectable_value(&mut page.category, Some(c.clone()), c);
                    }
                })
                .response
                .labelled_by(l.id);
            if ui
                .add_enabled(can_edit, egui::Button::new(i.tr("New…")))
                .clicked()
            {
                let filled = self.filled_project_keys();
                page.adding = Some(
                    defs.iter()
                        .filter(|d| {
                            !d.read_only
                                && in_category(&page.category, d)
                                && !filled.contains(&d.key)
                        })
                        .map(|d| (d.key.clone(), false))
                        .collect(),
                );
            }
            let selected = self
                .state
                .prop_ui
                .info
                .as_ref()
                .filter(|(c, _)| c == class::PROJECT)
                .map(|(_, k)| k.clone());
            let deletable = selected
                .as_ref()
                .and_then(|k| defs.iter().find(|d| d.key == *k))
                .is_some_and(|d| !d.read_only && d.key != "project_name");
            if ui
                .add_enabled(can_edit && deletable, egui::Button::new(i.tr("Delete")))
                .on_disabled_hover_text(
                    i.tr("Select a property that is not maintained by Seized Schematic"),
                )
                .clicked()
                && let Some(k) = selected
            {
                page.error = self.state.set_property(&[root], &k, 0, None).err();
            }
        });
        if page.adding.is_some() {
            self.add_properties_list(ui, page, &defs);
        }
        // The project's properties with a value, in the chosen category.
        let objs = [root];
        let rows: Vec<_> = rows_for(
            &self.state,
            GridDoc::Project,
            class::PROJECT,
            &objs,
            Mode::Filled,
        )
        .into_iter()
        .filter(|(d, _)| in_category(&page.category, d))
        .collect();
        let fmt = self.state.display_format();
        egui::ScrollArea::vertical()
            .id_salt("info_props")
            .max_height(ui.available_height() - 40.0)
            .show(ui, |ui| {
                let edit = property_grid(
                    &mut self.state,
                    GridDoc::Project,
                    ui,
                    "info_props_grid",
                    class::PROJECT,
                    &objs,
                    &rows,
                    "",
                );
                if let Some(e) = edit {
                    apply_edit(&mut self.state, GridDoc::Project, e, &fmt);
                }
            });
        if let Some(m) = &self.state.prop_ui.message {
            ui.colored_label(ui.visuals().error_fg_color, m.as_str());
        }
    }

    fn filled_project_keys(&self) -> BTreeSet<String> {
        self.state
            .project
            .as_ref()
            .and_then(|p| p.session.doc.get(p.root))
            .map(|o| o.props.iter().map(|(k, _, _)| k.to_string()).collect())
            .unwrap_or_default()
    }

    /// The New dialog's list: tick properties, then Add (PRJ-022).
    fn add_properties_list(
        &mut self,
        ui: &mut egui::Ui,
        page: &mut InfoPage,
        defs: &[PropertyDef],
    ) {
        let i = self.state.i18n.clone();
        let mut done = false;
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.label(RichText::new(i.tr("Add properties")).strong());
            if let Some(list) = &mut page.adding {
                egui::ScrollArea::vertical()
                    .id_salt("info_add")
                    .max_height(200.0)
                    .show(ui, |ui| {
                        for (key, on) in list.iter_mut() {
                            let name = defs
                                .iter()
                                .find(|d| d.key == *key)
                                .map_or(key.as_str(), |d| d.name.as_str());
                            ui.checkbox(on, name);
                        }
                    });
            }
            ui.horizontal(|ui| {
                if ui.button(i.tr("Add")).clicked() {
                    let keys: Vec<String> = page
                        .adding
                        .iter()
                        .flatten()
                        .filter(|(_, on)| *on)
                        .map(|(k, _)| k.clone())
                        .collect();
                    page.error = self.state.add_project_properties(&keys).err();
                    done = true;
                }
                if ui.button(i.tr("Cancel")).clicked() {
                    done = true;
                }
            });
        });
        if done {
            page.adding = None;
        }
    }

    /// Statistics tab (PRJ-025).
    fn statistics_tab(&mut self, ui: &mut egui::Ui) {
        if let Some(stats) = self.state.page_statistics() {
            statistics_view(&mut self.state, ui, &stats);
        }
    }

    /// Structure tab (PRJ-026): the page structure scheme with the state and order of each
    /// block (PRJ-029). Apply gives it to the project unless page names would clash
    /// (PRJ-027). Signs and separators are project settings (PRJ-031).
    fn structure_tab(&mut self, ui: &mut egui::Ui, page: &mut InfoPage) {
        use seized_core::scheme::SchemeOrigin;
        let i = self.state.i18n.clone();
        let settings = self.state.settings.clone();
        let current = StructureEdit::of(&settings);
        let edit = page
            .structure
            .get_or_insert_with(|| Box::new(current.clone()));
        // It is applied at once, here or by whoever else changes the setting.
        edit.extended = current.extended;
        let can_edit = self.state.can_edit();
        // New schemes are stored in the project when it can be changed, else for the user.
        let origin = if can_edit {
            SchemeOrigin::Project
        } else {
            SchemeOrigin::User
        };
        let syntax = self.state.page_structure.syntax.clone();
        page_structure_ui(
            &mut self.state,
            ui,
            &i,
            edit,
            origin,
            &syntax,
            &mut page.error,
        );
        ui.add_space(8.0);
        ui.label(RichText::new(i.tr("Devices")).strong());
        // PRJ-032, ADR-0024: applied at once; the DTs follow.
        if extended_reference_ui(ui, &i, &mut edit.extended, can_edit) {
            page.error = self
                .state
                .set_setting(
                    seized_core::boxes::EXTENDED_REFERENCE,
                    Value::Bool(edit.extended),
                )
                .err();
        }
        device_structures_ui(&mut self.state, ui, &i, edit, &settings, &syntax);
        let pending = edit.differs(&current);
        let (mut apply, mut revert) = (false, false);
        ui.horizontal(|ui| {
            apply = ui
                .add_enabled(can_edit && pending, egui::Button::new(i.tr("Apply")))
                .on_hover_text(i.tr("Use this page structure in the project"))
                .clicked();
            revert = ui
                .add_enabled(pending, egui::Button::new(i.tr("Revert")))
                .clicked();
        });
        if apply {
            let edit = edit.clone();
            page.error = self.state.apply_structure(&edit).err();
        }
        if revert {
            page.structure = None;
            page.error = None;
        }
        crate::backstage::show_error(ui, &page.error);
        ui.separator();
        ui.horizontal(|ui| {
            ui.label(i.tr("Preceding signs, separators and automatic separation:"));
            if ui.button(i.tr("Settings…")).clicked() {
                self.state.settings_ui.page = "Project/Structure/Display".into();
                self.state.settings_ui.open = true;
            }
        });
    }

    /// Users tab (PRJ-038): who has the project open, from each user's settings.
    fn users_tab(&mut self, ui: &mut egui::Ui, page: &mut InfoPage) {
        let i = self.state.i18n.clone();
        let titles: Vec<String> = USER_COLUMNS.iter().map(|t| i.tr(t).to_string()).collect();
        let mut update = page.users.is_none();
        ui.horizontal(|ui| {
            update |= ui.button(i.tr("Update")).clicked();
            let users = page.users.as_deref().unwrap_or_default();
            // Without a selection the buttons act on every row.
            let chosen: Vec<&Presence> = if page.selected_users.is_empty() {
                users.iter().collect()
            } else {
                page.selected_users
                    .iter()
                    .filter_map(|r| users.get(*r))
                    .collect()
            };
            if ui
                .add_enabled(!chosen.is_empty(), egui::Button::new(i.tr("Copy rows")))
                .clicked()
            {
                ui.ctx()
                    .copy_text(users_tsv(&titles, chosen.iter().copied()));
            }
            let mail = users_mailto(chosen.iter().copied());
            if ui
                .add_enabled(mail.is_some(), egui::Button::new(i.tr("Send by e-mail")))
                .clicked()
                && let Some(url) = mail
            {
                ui.ctx().open_url(egui::OpenUrl::new_tab(url));
            }
        });
        if update {
            match self.state.project_users() {
                Ok(users) => {
                    page.users = Some(users);
                    page.error = None;
                }
                Err(e) => {
                    page.users = Some(Vec::new());
                    page.error = Some(e);
                }
            }
            page.selected_users.clear();
        }
        crate::backstage::show_error(ui, &page.error);
        let users = page.users.clone().unwrap_or_default();
        let mut memory = self.state.table_memory("project_users");
        let ctrl = ui.input(|inp| inp.modifiers.command);
        let selected = &mut page.selected_users;
        let out = crate::table::show(
            ui,
            &i,
            "project_users",
            &titles,
            None,
            &mut memory,
            users.len(),
            selected.first().copied(),
            crate::table::Features::default(),
            |ui, r, k| {
                let text = if k == 5 {
                    i.tr(users[r].mode.label()).to_string()
                } else {
                    user_cells(&users[r])[k].to_string()
                };
                // Click selects a row, Ctrl+click adds or removes it. An empty cell has
                // nothing to click (and no accessible name).
                if text.is_empty() {
                    return;
                }
                if ui.selectable_label(selected.contains(&r), text).clicked() {
                    if !ctrl {
                        selected.clear();
                        selected.insert(r);
                    } else if !selected.remove(&r) {
                        selected.insert(r);
                    }
                }
            },
        );
        if out.memory_changed {
            self.state.set_table_memory("project_users", memory);
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::actions::tests::test_state;
    use seized_core::PageType;

    #[test]
    fn statistics_count_pages_per_type() {
        // PRJ-025 acceptance: add a page of a type; Quantity and Total update.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let before = s.page_statistics().unwrap();
        assert_eq!(before.total, 0);
        s.create_page("1", PageType::Overview, "", "", "").unwrap();
        s.create_page("2", PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        s.create_page("3", PageType::Overview, "", "", "").unwrap();
        let st = s.page_statistics().unwrap();
        let overview = st
            .rows
            .iter()
            .find(|r| r.page_type == PageType::Overview)
            .unwrap();
        assert_eq!(overview.quantity, 2);
        assert!(overview.last_change.is_some());
        assert_eq!((st.total, st.created, st.reports), (3, 3, 0));
    }

    #[test]
    fn users_list_this_session_with_its_mode_and_contact() {
        // PRJ-038 acceptance, as far as one process can: a project opened exclusively lists
        // its user with mode Exclusive and the contact details from the user settings.
        use seized_core::value::Value;
        use seized_store::project_file::OpenMode;
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.set_setting("user.identity.name", Value::Text("Tess Ter".into()))
            .unwrap();
        s.set_setting(
            "user.identity.email",
            Value::Text("tess@example.com".into()),
        )
        .unwrap();
        s.create_project(tmp.path(), "P").unwrap();
        let path = s.project.as_ref().unwrap().path.clone();
        s.close_project();
        s.open_project(&path, OpenMode::Exclusive).unwrap();
        let users = s.project_users().unwrap();
        assert_eq!(users.len(), 1);
        let u = &users[0];
        assert_eq!(
            (u.sign_in.as_str(), u.name.as_str(), u.computer.as_str()),
            ("tester", "Tess Ter", "box")
        );
        assert_eq!(u.mode, OpenMode::Exclusive);
        s.close_project();
        assert!(
            seized_store::project_file::present_users(&path)
                .unwrap()
                .is_empty(),
            "closing leaves the list"
        );
    }

    #[test]
    fn users_copy_as_tab_separated_rows_and_mail_to_addresses() {
        use super::{users_mailto, users_tsv};
        use seized_store::project_file::{OpenMode, Presence};
        let a = Presence {
            sign_in: "anna".into(),
            name: "Anna".into(),
            email: "anna@example.com".into(),
            computer: "pc1".into(),
            mode: OpenMode::ReadOnly,
            ..Default::default()
        };
        let b = Presence {
            sign_in: "ben".into(),
            computer: "pc2".into(),
            ..Default::default()
        };
        let titles: Vec<String> = ["A", "B", "C", "D", "E", "F"].map(String::from).into();
        assert_eq!(
            users_tsv(&titles, [&a, &b]),
            "A\tB\tC\tD\tE\tF\nanna\tAnna\t\tanna@example.com\tpc1\tRead-only\n\
             ben\t\t\t\tpc2\tDefault"
        );
        assert_eq!(
            users_mailto([&a, &b]).as_deref(),
            Some("mailto:anna@example.com")
        );
        assert_eq!(users_mailto([&b]), None, "nobody to write to");
    }

    #[test]
    fn device_structures_restructure_the_dts_and_are_kept() {
        // PRJ-026 acceptance, ADR-0023: general devices switched to "Device identifier only"
        // lose their structure blocks while showing -K1 as before; switched back, the page
        // completes them again. The scheme is a project setting.
        use seized_core::device_structure::{DeviceCategory, DeviceScheme};
        use seized_core::identifier::Block;
        use seized_core::symbol::VariantName;
        use seized_core::value::Value;
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let structure = vec![
            (Block::FunctionDesignation, "A1".to_string()),
            (Block::LocationDesignation, "L1".to_string()),
            (Block::DocumentType, String::new()),
        ];
        let page = s
            .create_page_in("1", PageType::SchematicMultiLine, "", &structure)
            .unwrap();
        let coil = s
            .place_symbol(
                page,
                seized_geom::pt(100.0, 100.0),
                "IEC_Symbol",
                1,
                VariantName::A,
            )
            .unwrap();
        s.project
            .as_mut()
            .unwrap()
            .session
            .commit(
                "dt",
                vec![seized_core::command::Change::set(
                    coil,
                    "device_identifier",
                    Value::Text("K1".into()),
                )],
            )
            .unwrap();
        let blocks = |s: &crate::state::AppState| {
            let o = s.session().unwrap().doc.get(coil).unwrap();
            [
                Block::FunctionDesignation,
                Block::LocationDesignation,
                Block::Device,
            ]
            .map(|b| o.text(b.key()).to_string())
        };
        assert_eq!(blocks(&s), ["A1", "L1", "K1"]);
        let mut new = s.completion().structures;
        new.set(DeviceCategory::General, DeviceScheme::identifying(&[]));
        s.set_device_structures(&new).unwrap();
        assert_eq!(blocks(&s), ["", "", "K1"], "the structure blocks go");
        assert_eq!(
            s.completion().structures.of(DeviceCategory::General),
            &DeviceScheme::identifying(&[]),
            "kept as a project setting"
        );
        assert!(!s.session().unwrap().history.can_undo(), "permanent");
        let mut back = new.clone();
        back.set(
            DeviceCategory::General,
            DeviceScheme::identifying(&[Block::FunctionDesignation, Block::LocationDesignation]),
        );
        s.set_device_structures(&back).unwrap();
        assert_eq!(blocks(&s), ["A1", "L1", "K1"], "completed from the page");
    }

    #[test]
    fn extended_reference_identification_re_derives_the_dts() {
        // PRJ-032, ADR-0024: switched on, the page no longer structures the coil: =A1+L1-K1
        // becomes -K1, still shown as -K1; switched off, the page completes it again.
        use seized_core::identifier::Block;
        use seized_core::symbol::VariantName;
        use seized_core::value::Value;
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let structure = vec![
            (Block::FunctionDesignation, "A1".to_string()),
            (Block::LocationDesignation, "L1".to_string()),
            (Block::DocumentType, String::new()),
        ];
        let page = s
            .create_page_in("1", PageType::SchematicMultiLine, "", &structure)
            .unwrap();
        let coil = s
            .place_symbol(
                page,
                seized_geom::pt(100.0, 100.0),
                "IEC_Symbol",
                1,
                VariantName::A,
            )
            .unwrap();
        s.project
            .as_mut()
            .unwrap()
            .session
            .commit(
                "dt",
                vec![seized_core::command::Change::set(
                    coil,
                    "device_identifier",
                    Value::Text("K1".into()),
                )],
            )
            .unwrap();
        let full = |s: &crate::state::AppState| {
            let o = s.session().unwrap().doc.get(coil).unwrap();
            seized_core::function::Function(o).device_tag(&s.page_structure.syntax)
        };
        assert_eq!(full(&s), "=A1+L1-K1");
        s.set_setting(seized_core::boxes::EXTENDED_REFERENCE, Value::Bool(true))
            .unwrap();
        assert_eq!(full(&s), "-K1", "the page no longer structures it");
        s.set_setting(seized_core::boxes::EXTENDED_REFERENCE, Value::Bool(false))
            .unwrap();
        assert_eq!(full(&s), "=A1+L1-K1");
    }

    #[test]
    fn components_follow_their_pages_structure_identifiers() {
        // T3.13, ADR-0021: the page =A1+L1 renamed =A2+L1 in its properties: its coil shows
        // -K1 still, now =A2+L1-K1, in the same step.
        use seized_core::identifier::Block;
        use seized_core::symbol::VariantName;
        use seized_core::value::Value;
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let mut structure = vec![
            (Block::FunctionDesignation, "A1".to_string()),
            (Block::LocationDesignation, "L1".to_string()),
            (Block::DocumentType, String::new()),
        ];
        let page = s
            .create_page_in("1", PageType::SchematicMultiLine, "", &structure)
            .unwrap();
        let coil = s
            .place_symbol(
                page,
                seized_geom::pt(100.0, 100.0),
                "IEC_Symbol",
                1,
                VariantName::A,
            )
            .unwrap();
        s.project
            .as_mut()
            .unwrap()
            .session
            .commit(
                "dt",
                vec![seized_core::command::Change::set(
                    coil,
                    "device_identifier",
                    Value::Text("K1".into()),
                )],
            )
            .unwrap();
        structure[0].1 = "A2".into();
        s.apply_page_properties(
            &[page],
            "1",
            PageType::SchematicMultiLine,
            "",
            "",
            "",
            &structure,
        )
        .unwrap();
        let full = |s: &crate::state::AppState| {
            let o = s.session().unwrap().doc.get(coil).unwrap();
            seized_core::function::Function(o).device_tag(&s.page_structure.syntax)
        };
        assert_eq!(full(&s), "=A2+L1-K1");
        s.project.as_mut().unwrap().session.undo().unwrap();
        assert_eq!(full(&s), "=A1+L1-K1", "one step");
    }

    #[test]
    fn pages_named_by_their_object_identifier() {
        // PRJ-029 acceptance, ADR-0026: with extended reference identification and the object
        // identifier structuring, -K01.Q01&EFS/1 and -K01.Q02&EFS/1 are two pages, and the
        // page tree shows the object identifier as its own level.
        use seized_core::identifier::Block;
        use seized_core::page::PageScheme;
        use seized_core::value::Value;
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let scheme = PageScheme::identifying(&[Block::ObjectIdentifier, Block::DocumentType]);
        s.set_page_scheme("OI", &scheme).unwrap();
        assert!(
            !s.page_structure
                .identifying
                .contains(&Block::ObjectIdentifier),
            "not without extended reference identification"
        );
        s.set_setting(seized_core::boxes::EXTENDED_REFERENCE, Value::Bool(true))
            .unwrap();
        assert_eq!(
            s.page_structure.identifying,
            [Block::ObjectIdentifier, Block::DocumentType]
        );
        for oi in ["-K01.Q01", "-K01.Q02"] {
            let structure = vec![
                (Block::ObjectIdentifier, oi.to_string()),
                (Block::DocumentType, "EFS".to_string()),
            ];
            s.create_page_in("1", PageType::SchematicMultiLine, "", &structure)
                .unwrap();
        }
        let doc = &s.session().unwrap().doc;
        let pages = seized_core::page::pages(doc, &s.page_structure);
        let names: Vec<String> = pages
            .iter()
            .map(|p| p.full_name(&s.page_structure))
            .collect();
        assert_eq!(names, ["-K01.Q01&EFS/1", "-K01.Q02&EFS/1"]);
        let tree = crate::navigator::build_tree(&pages, false, false, &s.page_structure);
        let crate::navigator::Entry::Group { label, .. } = &tree[0] else {
            panic!("a structure level first")
        };
        assert_eq!(label, "-K01.Q01");
    }

    #[test]
    fn page_structure_changes_are_checked_and_kept() {
        // PRJ-026/027: a scheme that makes two pages equal is refused and names them; an
        // accepted one changes the full names and is stored with the project.
        use seized_core::identifier::Block;
        use seized_core::page::{PageRef, PageScheme};
        use seized_core::value::Value;
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        assert_eq!(
            s.page_structure.identifying,
            [
                Block::FunctionDesignation,
                Block::LocationDesignation,
                Block::DocumentType
            ],
            "default: IEC 81346 with document type"
        );
        for dt in ["EFS", "MCC"] {
            let structure = vec![
                (Block::FunctionDesignation, "A1".to_string()),
                (Block::LocationDesignation, String::new()),
                (Block::DocumentType, dt.to_string()),
            ];
            s.create_page_in("1", PageType::Overview, "", &structure)
                .unwrap();
        }
        let names = |s: &crate::state::AppState| -> Vec<String> {
            let doc = &s.session().unwrap().doc;
            seized_core::page::pages(doc, &s.page_structure)
                .iter()
                .map(|p| p.full_name(&s.page_structure))
                .collect()
        };
        assert_eq!(names(&s), ["=A1&EFS/1", "=A1&MCC/1"]);
        let fd_only = PageScheme::identifying(&[Block::FunctionDesignation]);
        let err = s.set_page_scheme("Mine", &fd_only).unwrap_err();
        assert!(
            err.contains("=A1&EFS/1") && err.contains("=A1&MCC/1"),
            "{err}"
        );
        assert_eq!(names(&s), ["=A1&EFS/1", "=A1&MCC/1"], "unchanged");
        let reordered = PageScheme::identifying(&[Block::DocumentType, Block::FunctionDesignation]);
        s.set_page_scheme("Mine", &reordered).unwrap();
        assert_eq!(names(&s), ["&EFS=A1/1", "&MCC=A1/1"]);
        // Signs are checked before they are stored (PRJ-030).
        assert!(
            s.set_setting(
                "project.structure.sign_user_defined",
                Value::Text(":".into())
            )
            .is_err()
        );
        s.set_setting("project.structure.auto_split", Value::Bool(true))
            .unwrap();
        let id = s
            .create_page_in(
                "2",
                PageType::Overview,
                "",
                &[
                    (Block::FunctionDesignation, "K1.Q2".into()),
                    (Block::DocumentType, "EFS".into()),
                ],
            )
            .unwrap();
        let page = PageRef(s.session().unwrap().doc.get(id).unwrap());
        assert_eq!(page.full_name(&s.page_structure), "&EFS=K1Q2/2", "PRJ-031");
        let path = s.project.as_ref().unwrap().path.clone();
        s.close_project();
        s.open_project(&path, seized_store::project_file::OpenMode::Default)
            .unwrap();
        assert_eq!(
            s.page_structure.identifying,
            [Block::DocumentType, Block::FunctionDesignation]
        );
        assert_eq!(s.settings.text("project.structure.page_scheme"), "Mine");
    }

    #[test]
    fn new_identifiers_follow_the_user_setting() {
        // PDAT-002 acceptance: with "add to end" a new location is the last row; after
        // switching, new values are inserted alphabetically.
        use seized_core::identifier::Block;
        use seized_core::value::Value;
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        s.set_setting("user.structure.new_identifiers", Value::Text("end".into()))
            .unwrap();
        let page = |s: &mut crate::state::AppState, n: &str, location: &str| {
            let structure = [(Block::LocationDesignation, location.to_string())];
            s.create_page_in(n, PageType::Overview, "", &structure)
                .unwrap();
        };
        page(&mut s, "1", "K2");
        page(&mut s, "2", "K1");
        let table = |s: &crate::state::AppState| {
            seized_core::identifier_db::identifiers(
                &s.session().unwrap().doc,
                Block::LocationDesignation,
            )
            .iter()
            .map(|i| i.identifier().to_string())
            .collect::<Vec<_>>()
        };
        assert_eq!(table(&s), ["K2", "K1"]);
        s.set_setting(
            "user.structure.new_identifiers",
            Value::Text("alphabetical".into()),
        )
        .unwrap();
        page(&mut s, "3", "K0");
        assert_eq!(table(&s), ["K0", "K2", "K1"]);
        s.set_setting("project.devices.uppercase", Value::Bool(true))
            .unwrap();
        page(&mut s, "4", "k5");
        assert_eq!(table(&s), ["K0", "K2", "K1", "K5"]);
    }

    #[test]
    fn new_pages_take_grid_and_plot_frame_defaults() {
        // PAGE-024: the selected page's grid when it has the same type, else the group's
        // default; the default plot frame.
        use seized_core::page::PageRef;
        use seized_core::units::{Quantity, UnitGroup};
        use seized_core::value::Value;
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        s.set_setting("project.page.grid_fluid", Value::Dec(5.0))
            .unwrap();
        s.set_setting("project.page.plot_frame", Value::Text("A3_frame".into()))
            .unwrap();
        let grid = |s: &crate::state::AppState, id| {
            PageRef(s.session().unwrap().doc.get(id).unwrap()).grid_mm()
        };
        let a = s
            .create_page_in("1", PageType::FluidSchematic, "", &[])
            .unwrap();
        assert_eq!(
            grid(&s, a),
            5.0,
            "no page of the type selected: group default"
        );
        let doc = &s.session().unwrap().doc;
        assert_eq!(doc.get(a).unwrap().text("plot_frame_name"), "A3_frame");
        let three = Quantity::in_base(UnitGroup::Length, 3.0);
        s.set_property(&[a], "grid", 0, Some(Value::Quantity(three)))
            .unwrap();
        // The new page is selected: the next one of its type takes its grid.
        assert_eq!(s.selected_page, Some(a));
        let b = s
            .create_page_in("2", PageType::FluidSchematic, "", &[])
            .unwrap();
        assert_eq!(grid(&s, b), 3.0, "same type selected: its grid");
        let c = s
            .create_page_in("3", PageType::ProcessInstrumentation, "", &[])
            .unwrap();
        assert_eq!(grid(&s, c), 2.5, "other type selected: the group default");
    }

    #[test]
    fn rename_project_renames_files_and_name() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "Old").unwrap();
        s.create_page("1", PageType::Overview, "", "", "").unwrap();
        s.rename_project("New").unwrap();
        let p = s.project.as_ref().unwrap();
        assert_eq!(p.path, tmp.path().join("New.ssch"));
        assert_eq!(seized_store::project_file::project_name(p), "New");
        assert_eq!(s.page_statistics().unwrap().total, 1, "same content");
        assert!(s.rename_project("bad/name").is_err());
        assert_eq!(
            s.project.as_ref().unwrap().path,
            tmp.path().join("New.ssch"),
            "a failed rename leaves the project open"
        );
    }

    #[test]
    fn new_adds_properties_and_delete_removes_them() {
        // PRJ-022 acceptance: add a property, change its value; reopen and see it.
        use seized_core::value::Value;
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        s.add_project_properties(&["job_number".into()]).unwrap();
        let root = s.project.as_ref().unwrap().root;
        s.set_property(&[root], "job_number", 0, Some(Value::Text("J-17".into())))
            .unwrap();
        let path = s.project.as_ref().unwrap().path.clone();
        s.close_project();
        s.open_project(&path, seized_store::project_file::OpenMode::Default)
            .unwrap();
        let p = s.project.as_ref().unwrap();
        let root = p.root;
        assert_eq!(p.session.doc.get(root).unwrap().text("job_number"), "J-17");
        s.set_property(&[root], "job_number", 0, None).unwrap();
        let p = s.project.as_ref().unwrap();
        assert!(p.session.doc.get(root).unwrap().get("job_number").is_none());
    }
}
