//! The administration of the production client (BLD-028 to BLD-032, BLD-049, BLD-050): order
//! management, the monitoring and the settings, behind the access code.

use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use eframe::egui;
use seized_core::cloud::ItemKind;
use seized_core::prod_check::Monitoring;
use seized_core::prod_devices::Device;
use seized_core::prod_notes::INSTRUCTION_HEADER;
use seized_core::prod_order::{
    Bulk, BulkRequest, DeepLink, NewOrder, NewSeries, Order, OrderSettings, OrderSource,
    OrderStatus, OrderSummary, UpdateRequest, UpdateSummary, template,
};

use super::{Done, notes, settings_form, step_label};
use crate::i18n::I18n;
use crate::picker::FileKind;
use crate::state::AppState;

/// The time range the monitoring opens with.
pub const DEFAULT_DAYS: u32 = 7;

/// Order management as shown (BLD-028).
#[derive(Debug, Clone, Default)]
pub struct Manage {
    /// The orders chosen, by id.
    pub chosen: std::collections::BTreeSet<String>,
    pub dialog: Option<Box<Dialog>>,
    /// The orders being created in the background (BLD-029): how many, and how it went.
    pub creating: Option<Creating>,
    /// The wire-fabrication machines of all workplaces (BLD-048).
    pub machines: Vec<Device>,
}

/// Orders on their way to the server.
#[derive(Debug, Clone)]
pub struct Creating {
    count: usize,
    outcome: Arc<OnceLock<Done>>,
}

/// Where an order's data comes from (BLD-029, BLD-030).
#[derive(Debug, Clone, Default, PartialEq)]
pub enum Source {
    /// The project open in the program.
    #[default]
    Open,
    /// A project backup, from this computer's folders.
    Backup(Option<PathBuf>),
    /// A spreadsheet following the template.
    Spreadsheet(Option<PathBuf>),
    /// A project backup in the organization's data management, by id.
    Stored(String),
}

/// A dialog of order management.
#[derive(Debug, Clone)]
pub enum Dialog {
    /// A new order, or a series of them (BLD-029).
    New {
        name: String,
        source: Source,
        series: bool,
        count: usize,
        /// The series' own names, one per line; missing ones are numbered.
        names: String,
        workplaces: Vec<String>,
        /// The project backups in data management: id and name.
        stored: Vec<(String, String)>,
    },
    Rename(Vec<(String, String)>),
    Assign(String),
    Delete,
    /// An update from newer data (BLD-030), with what it would change once read.
    Update {
        id: String,
        source: Source,
        stored: Vec<(String, String)>,
        review: Option<(OrderSource, UpdateSummary)>,
    },
    /// An order's instructions (BLD-032), those marked to delete.
    Instructions {
        order: Box<Order>,
        marked: std::collections::BTreeSet<usize>,
    },
}

/// The monitoring as shown (BLD-049).
#[derive(Debug, Clone)]
pub struct MonitoringView {
    pub days: u32,
    pub data: Monitoring,
    /// Every order listed, not the recent ones only.
    pub all: bool,
    /// The order looked at, and its enclosure.
    pub order: Option<Box<Order>>,
    pub enclosure: Option<String>,
}

/// The rows of the workbook or CSV file `path`.
fn table_rows(path: &Path) -> Result<Vec<Vec<String>>, String> {
    // A spreadsheet writes CSV with semicolons where the comma is the decimal separator.
    let first = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let line = first.split(|b| *b == b'\n').next().unwrap_or_default();
    let sep = if line.contains(&b';') { ';' } else { ',' };
    Ok(seized_io::config_table::read_table(path, sep)?
        .into_iter()
        .next()
        .map(|s| s.rows)
        .unwrap_or_default())
}

pub fn status_label(s: OrderStatus) -> &'static str {
    match s {
        OrderStatus::Created => "Not started",
        OrderStatus::InProgress => "In progress",
        OrderStatus::Idle => "Not edited for two days",
        OrderStatus::MountedUnchecked => "Mounted, not checked",
        OrderStatus::CheckMode => "Being checked",
        OrderStatus::CheckedOk => "Checked, all correct",
        OrderStatus::CheckedWithErrors => "Checked, with errors",
    }
}

/// An order's status with its colour (BLD-028), the green dot of one in use, and the mark of
/// its instructions (BLD-032).
pub(super) fn status(ui: &mut egui::Ui, i: &I18n, o: &OrderSummary) {
    ui.horizontal(|ui| {
        let (rect, r) = ui.allocate_exact_size(egui::Vec2::splat(12.0), egui::Sense::hover());
        if o.in_use_by.is_some() {
            let green = egui::Color32::from_rgb(0x2e, 0xb8, 0x57);
            ui.painter().circle_filled(rect.center(), 5.0, green);
            r.on_hover_text(format!("{} {}", i.tr("In use by"), o.in_use_name));
        }
        let colour = match o.status {
            OrderStatus::Created => ui.visuals().weak_text_color(),
            OrderStatus::InProgress | OrderStatus::CheckMode => ui.visuals().hyperlink_color,
            OrderStatus::Idle | OrderStatus::MountedUnchecked => {
                egui::Color32::from_rgb(0xd0, 0x82, 0x00)
            }
            OrderStatus::CheckedOk => egui::Color32::from_rgb(0x2e, 0x8b, 0x57),
            OrderStatus::CheckedWithErrors => egui::Color32::from_rgb(0xc6, 0x28, 0x28),
        };
        ui.colored_label(colour, i.tr(status_label(o.status)));
        notes::mark(ui, i, o.instructions);
    });
}

impl AppState {
    /// The folder orders' files are picked from: the administrator's working directory
    /// (BLD-050), else the projects'.
    fn production_folder(&self) -> PathBuf {
        self.production_client
            .as_ref()
            .and_then(|p| p.settings.as_ref())
            .map(|s| PathBuf::from(s.working_directory.trim()))
            .filter(|d| d.is_dir())
            .unwrap_or_else(|| self.projects_dir.clone())
    }

    /// The order data `s` names. A backup on this computer is read here: only the order's data
    /// and the 3D models it draws go to the server `client`, whatever the size of the project.
    pub fn production_source(
        &mut self,
        client: &seized_cloud::Client,
        s: &Source,
    ) -> Result<OrderSource, String> {
        Ok(match s {
            Source::Open => self.production_order_source(client)?,
            Source::Backup(path) => {
                let path = path.as_ref().ok_or("Choose the project backup")?;
                let scratch =
                    std::env::temp_dir().join(format!("seized-order-{}", uuid::Uuid::new_v4()));
                std::fs::create_dir_all(&scratch).map_err(|e| e.to_string())?;
                let data =
                    seized_store::orders::of_backup(path, &scratch).and_then(|(data, models)| {
                        crate::prod_scene::send_models(client, &data, &models)?;
                        Ok(data)
                    });
                // A folder left behind harms nothing; the system clears its temporary folder.
                let _ = std::fs::remove_dir_all(&scratch);
                OrderSource::Data { data: data? }
            }
            Source::Spreadsheet(path) => OrderSource::Rows {
                rows: table_rows(path.as_ref().ok_or("Choose the spreadsheet")?)?,
            },
            Source::Stored(id) if id.is_empty() => {
                return Err("Choose the project backup".into());
            }
            Source::Stored(id) => OrderSource::Item { id: id.clone() },
        })
    }

    /// The project backups in the organization's data management.
    fn production_stored(&self) -> Result<Vec<(String, String)>, String> {
        Ok(self
            .production_client_of()?
            .items()?
            .into_iter()
            .filter(|i| i.kind == ItemKind::Project)
            .map(|i| (i.id, i.name))
            .collect())
    }

    /// Does what order dialog `d` was confirmed for; whether it is finished.
    pub fn production_confirm(&mut self, d: &mut Dialog) -> Result<bool, String> {
        self.admin_code()?;
        let client = self.production_client_of()?;
        let ids = || -> Vec<String> {
            self.production_client
                .as_ref()
                .map(|p| p.manage.chosen.iter().cloned().collect())
                .unwrap_or_default()
        };
        match d {
            Dialog::New {
                name,
                source,
                series,
                count,
                names,
                workplaces,
                ..
            } => {
                if name.trim().is_empty() {
                    return Err("Name the order".into());
                }
                let source = self.production_source(&client, source)?;
                if *series {
                    if self
                        .production_client
                        .as_ref()
                        .is_some_and(|p| p.manage.creating.is_some())
                    {
                        return Err("A series is still being created".into());
                    }
                    let series = NewSeries {
                        base: name.trim().to_string(),
                        count: *count,
                        source,
                        names: names.lines().map(|l| l.trim().to_string()).collect(),
                        workplaces: workplaces.clone(),
                    };
                    let creating = Creating {
                        count: *count,
                        outcome: Arc::default(),
                    };
                    let outcome = creating.outcome.clone();
                    std::thread::spawn(move || {
                        let done = client.create_order_series(&series).map(|_| ());
                        // Set once, here alone.
                        let _ = outcome.set(done);
                    });
                    if let Some(p) = self.production_client.as_mut() {
                        p.manage.creating = Some(creating);
                    }
                    return Ok(true);
                } else {
                    client.create_order(&NewOrder {
                        name: name.trim().to_string(),
                        source,
                        workplaces: workplaces.clone(),
                    })?;
                }
            }
            Dialog::Rename(names) => {
                let (ids, names) = names.iter().cloned().unzip();
                client.bulk_orders(&BulkRequest {
                    ids,
                    action: Bulk::Rename { names },
                })?;
            }
            Dialog::Assign(workplace) => client.bulk_orders(&BulkRequest {
                ids: ids(),
                action: Bulk::AssignWorkplace {
                    workplace: workplace.clone(),
                },
            })?,
            Dialog::Delete => {
                client.bulk_orders(&BulkRequest {
                    ids: ids(),
                    action: Bulk::Delete,
                })?;
                if let Some(p) = self.production_client.as_mut() {
                    p.manage.chosen.clear();
                }
            }
            Dialog::Update {
                id, source, review, ..
            } => match review.take() {
                // BLD-030: the changes are reviewed before they are made.
                None => {
                    let source = self.production_source(&client, source)?;
                    let sum = client.update_order(
                        id,
                        &UpdateRequest {
                            source: source.clone(),
                            preview: true,
                        },
                    )?;
                    *review = Some((source, sum));
                    return Ok(false);
                }
                Some((source, _)) => {
                    client.update_order(
                        id,
                        &UpdateRequest {
                            source,
                            preview: false,
                        },
                    )?;
                }
            },
            Dialog::Instructions { order, marked } => {
                let marked: Vec<usize> = std::mem::take(marked).into_iter().collect();
                **order = client.delete_instructions(&order.id, &marked)?;
                self.production_refresh()?;
                return Ok(false);
            }
        }
        self.production_refresh()?;
        Ok(true)
    }

    /// Says how the series created in the background went, once it is done.
    fn production_series_done(&mut self) -> Done {
        let Some(p) = self.production_client.as_mut() else {
            return Ok(());
        };
        let Some(outcome) = p
            .manage
            .creating
            .as_ref()
            .and_then(|c| c.outcome.get().cloned())
        else {
            return Ok(());
        };
        p.manage.creating = None;
        outcome?;
        self.production_refresh()?;
        super::work::say(self, "The series was created");
        Ok(())
    }

    /// Switches the check or the modification mode of order `id` (BLD-030, BLD-041).
    pub fn production_switch_mode(&mut self, id: &str, s: &OrderSettings) -> Done {
        self.admin_code()?;
        self.production_client_of()?.order_settings(id, s)?;
        self.production_refresh()
    }

    /// Removes the orders the settings' clean-up is for (BLD-050); how many.
    pub fn production_clean_up(&mut self) -> Result<usize, String> {
        let code = self.admin_code()?;
        let gone = self.production_client_of()?.production_cleanup(&code)?;
        self.production_refresh()?;
        Ok(gone.len())
    }

    /// Sends the wires of orders `ids` to wire-fabrication machine `d` (BLD-028, BLD-048).
    pub fn production_send_orders(&mut self, d: &Device, ids: &[String]) -> Done {
        let client = self.production_client_of()?;
        for id in ids {
            super::devices::send_wires(d, &client.order(id)?, None)?;
        }
        super::work::say(self, "The wires were sent to the machine");
        Ok(())
    }

    /// The link that opens order `o` (BLD-031).
    fn production_link(&self, o: &OrderSummary) -> Result<String, String> {
        let server = crate::cloud_ui::load_connection(&self.config.root)
            .ok_or("Connect to the server first")?
            .url;
        Ok(DeepLink {
            server,
            workplace: o.workplaces.first().cloned(),
            order: o.name.clone(),
            ..DeepLink::default()
        }
        .to_url())
    }
}

/// Order management (BLD-028).
pub(super) fn orders(state: &mut AppState, ui: &mut egui::Ui, result: &mut Done) {
    let i = state.i18n.clone();
    if let Err(e) = state.production_series_done() {
        *result = Err(e);
    }
    let Some(p) = state.production_client.clone() else {
        return;
    };
    let chosen: Vec<&OrderSummary> = p
        .orders
        .iter()
        .filter(|o| p.manage.chosen.contains(&o.id))
        .collect();
    let any = !chosen.is_empty();
    // BLD-028: an order someone works on stays as it is.
    let free = any && chosen.iter().all(|o| o.in_use_by.is_none());
    let one = (chosen.len() == 1).then(|| chosen[0]);
    if let Some(c) = &p.manage.creating {
        ui.horizontal(|ui| {
            ui.spinner();
            ui.label(format!("{}: {}", i.tr("Orders being created"), c.count));
        });
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(250));
    }
    let mut open = None;
    ui.horizontal_wrapped(|ui| {
        if ui.button(i.tr("New order…")).clicked() {
            open = Some(Dialog::New {
                name: state.project.as_ref().map(|p| p.name()).unwrap_or_default(),
                source: match state.project {
                    Some(_) => Source::Open,
                    None => Source::Backup(None),
                },
                series: false,
                count: 2,
                names: String::new(),
                workplaces: Vec::new(),
                stored: state.production_stored().unwrap_or_default(),
            });
        }
        let button = |ui: &mut egui::Ui, on: bool, label: &str| {
            ui.add_enabled(on, egui::Button::new(i.tr(label)))
                .on_disabled_hover_text(i.tr(if any {
                    "Not while an order is in use, or for one order only"
                } else {
                    "Choose orders in the list"
                }))
                .clicked()
        };
        if button(ui, free, "Rename…") {
            open = Some(Dialog::Rename(
                chosen
                    .iter()
                    .map(|o| (o.id.clone(), o.name.clone()))
                    .collect(),
            ));
        }
        if button(ui, free, "Assign workplace…") {
            open = Some(Dialog::Assign(String::new()));
        }
        if button(ui, free && one.is_some(), "Update…")
            && let Some(o) = one
        {
            open = Some(Dialog::Update {
                id: o.id.clone(),
                source: Source::Backup(None),
                stored: state.production_stored().unwrap_or_default(),
                review: None,
            });
        }
        if button(ui, one.is_some(), "Instructions…")
            && let Some(o) = one
        {
            match state.production_client_of().and_then(|c| c.order(&o.id)) {
                Ok(order) => {
                    open = Some(Dialog::Instructions {
                        order: Box::new(order),
                        marked: Default::default(),
                    });
                }
                Err(e) => *result = Err(e),
            }
        }
        if !p.manage.machines.is_empty() {
            ui.add_enabled_ui(any, |ui| {
                ui.menu_button(i.tr("Send wires to a machine"), |ui| {
                    for d in &p.manage.machines {
                        if ui.button(&d.name).clicked() {
                            *result = state.production_send_orders(
                                d,
                                &chosen.iter().map(|o| o.id.clone()).collect::<Vec<_>>(),
                            );
                        }
                    }
                });
            });
        }
        if button(ui, one.is_some(), "Open in monitoring")
            && let Some(o) = one
        {
            *result = state.monitor_order(&o.id);
        }
        if button(ui, one.is_some(), "Copy link")
            && let Some(o) = one
        {
            match state.production_link(o) {
                Ok(l) => ui.ctx().copy_text(l),
                Err(e) => *result = Err(e),
            }
        }
        if button(ui, free && one.is_some(), "Annotations")
            && let Some(o) = one
        {
            // Comments are written on an open order.
            *result = state.production_open(&o.id);
            if result.is_ok()
                && let Some(p) = state.production_client.as_mut()
            {
                p.annotations = Some(None);
            }
        }
        if let Some(o) = one {
            let checking = matches!(
                o.status,
                OrderStatus::CheckMode | OrderStatus::CheckedOk | OrderStatus::CheckedWithErrors
            );
            let label = if checking {
                "End the check"
            } else {
                "Start the check"
            };
            if button(ui, free, label) {
                *result = state.production_switch_mode(
                    &o.id,
                    &OrderSettings {
                        check_mode: Some(!checking),
                        ..Default::default()
                    },
                );
            }
            ui.menu_button(i.tr("Modification mode"), |ui| {
                for (on, label) in [(true, "On"), (false, "Off")] {
                    if ui.button(i.tr(label)).clicked() {
                        *result = state.production_switch_mode(
                            &o.id,
                            &OrderSettings {
                                modification_mode: Some(on),
                                ..Default::default()
                            },
                        );
                    }
                }
            });
        }
        if button(ui, free, "Delete…") {
            open = Some(Dialog::Delete);
        }
        if ui
            .button(i.tr("Clean up"))
            .on_hover_text(i.tr("Removes old orders as the settings say"))
            .clicked()
        {
            match state.production_clean_up() {
                Ok(n) => {
                    if let Some(p) = state.production_client.as_mut() {
                        p.message = Some(format!("{}: {n}", i.tr("Orders removed")));
                    }
                }
                Err(e) => *result = Err(e),
            }
        }
    });
    if let Some(d) = open
        && let Some(p) = state.production_client.as_mut()
    {
        p.manage.dialog = Some(Box::new(d));
    }
    ui.separator();
    let time = state.display_format().date_time;
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            egui::Grid::new("production_orders")
                .striped(true)
                .show(ui, |ui| {
                    for h in [
                        "",
                        "Name",
                        "Status",
                        "In use by",
                        "Workplaces",
                        "Last changed",
                    ] {
                        ui.strong(i.tr(h));
                    }
                    ui.end_row();
                    for o in &p.orders {
                        let mut on = p.manage.chosen.contains(&o.id);
                        let r = ui.checkbox(&mut on, "");
                        if crate::widgets::name_control(r, &o.name).changed()
                            && let Some(p) = state.production_client.as_mut()
                        {
                            if on {
                                p.manage.chosen.insert(o.id.clone());
                            } else {
                                p.manage.chosen.remove(&o.id);
                            }
                        }
                        if ui.link(&o.name).clicked() {
                            *result = state.production_open(&o.id);
                        }
                        status(ui, &i, o);
                        ui.label(&o.in_use_name);
                        ui.label(o.workplaces.join(", "));
                        ui.label(time.date_time(o.edited));
                        ui.end_row();
                    }
                });
        });
    dialog(state, ui.ctx(), result);
}

/// The choice of an order's source.
fn source_ui(
    state: &AppState,
    ui: &mut egui::Ui,
    source: &mut Source,
    stored: &[(String, String)],
) -> Done {
    let i = state.i18n.clone();
    ui.horizontal_wrapped(|ui| {
        let kinds: [(Source, &str, bool); 4] = [
            (Source::Open, "The open project", state.project.is_some()),
            (Source::Backup(None), "Project backup", true),
            (Source::Spreadsheet(None), "Spreadsheet", true),
            (
                Source::Stored(String::new()),
                "Data management",
                !stored.is_empty(),
            ),
        ];
        for (kind, label, on) in kinds {
            let mine = std::mem::discriminant(&kind) == std::mem::discriminant(source);
            if ui
                .add_enabled(on, egui::Button::selectable(mine, i.tr(label)))
                .clicked()
                && !mine
            {
                *source = kind;
            }
        }
    });
    let folder = state.production_folder();
    let choose = |ui: &mut egui::Ui, path: &mut Option<PathBuf>, kind: FileKind| {
        ui.horizontal(|ui| {
            if ui.button(i.tr("Choose file…")).clicked()
                && let Some(f) = state.picker.open_file(&folder, kind)
            {
                *path = Some(f);
            }
            if let Some(p) = path {
                ui.label(p.file_name().unwrap_or_default().to_string_lossy());
            }
        });
    };
    match source {
        Source::Open => {}
        Source::Backup(path) => choose(ui, path, FileKind::BasicProject),
        Source::Spreadsheet(path) => {
            choose(ui, path, FileKind::Table);
            if ui.button(i.tr("Save the template…")).clicked() {
                return save_template(state, "orders.xlsx", "Order", template());
            }
        }
        Source::Stored(id) => {
            let shown = stored
                .iter()
                .find(|(x, _)| x == id)
                .map(|(_, n)| n.as_str())
                .unwrap_or_default();
            egui::ComboBox::from_id_salt("production_stored")
                .selected_text(shown)
                .show_ui(ui, |ui| {
                    for (x, n) in stored {
                        ui.selectable_value(id, x.clone(), n);
                    }
                });
        }
    }
    Ok(())
}

/// Writes the template `rows` as a workbook where the user says.
fn save_template(state: &AppState, name: &str, sheet: &str, rows: Vec<Vec<String>>) -> Done {
    let folder = state.production_folder();
    let Some(to) = state.picker.save_file(&folder, name, FileKind::Workbook) else {
        return Ok(());
    };
    std::fs::write(&to, seized_io::list_file::write_xlsx(&[(sheet, rows)]))
        .map_err(|e| format!("{}: {e}", to.display()))
}

/// The workplaces of the settings to tick, in `chosen`.
fn workplaces_ui(state: &AppState, ui: &mut egui::Ui, chosen: &mut Vec<String>) {
    let names = state.production_workplaces();
    if names.is_empty() {
        return;
    }
    ui.label(state.i18n.tr("Workplaces"));
    ui.horizontal_wrapped(|ui| {
        for n in names {
            let mut on = chosen.contains(&n);
            if ui.checkbox(&mut on, &n).changed() {
                if on {
                    chosen.push(n);
                } else {
                    chosen.retain(|x| *x != n);
                }
            }
        }
    });
}

impl AppState {
    /// The names of the workplaces the administrator set up.
    fn production_workplaces(&self) -> Vec<String> {
        let read = self.admin_code().ok().and_then(|code| {
            self.production_client
                .as_ref()
                .and_then(|p| p.settings.clone())
                .or_else(|| {
                    self.production_client_of()
                        .ok()?
                        .production_settings(&code)
                        .ok()
                })
        });
        read.map(|s| s.workplaces.list.into_iter().map(|w| w.name).collect())
            .unwrap_or_default()
    }
}

/// The open dialog of order management.
fn dialog(state: &mut AppState, ctx: &egui::Context, result: &mut Done) {
    let i = state.i18n.clone();
    let Some(mut d) = state
        .production_client
        .as_mut()
        .and_then(|p| p.manage.dialog.take())
    else {
        return;
    };
    let (title, ok) = match &*d {
        Dialog::New { .. } => ("New order", "Create"),
        Dialog::Rename(_) => ("Rename orders", "Rename"),
        Dialog::Assign(_) => ("Assign workplace", "Assign"),
        Dialog::Delete => ("Delete orders", "Delete"),
        Dialog::Update { review: None, .. } => ("Update order", "Review"),
        Dialog::Update { .. } => ("Update order", "Update"),
        Dialog::Instructions { .. } => ("Order instructions", "Delete marked"),
    };
    let mut answer = None;
    egui::Window::new(i.tr(title))
        .id(egui::Id::unique("production_order_dialog"))
        .pivot(egui::Align2::CENTER_CENTER)
        .default_pos(ctx.content_rect().center())
        .collapsible(false)
        .default_width(460.0)
        .show(ctx, |ui| {
            match &mut *d {
                Dialog::New {
                    name,
                    source,
                    series,
                    count,
                    names,
                    workplaces,
                    stored,
                } => {
                    ui.horizontal(|ui| {
                        let l = ui.label(i.tr("Name"));
                        ui.text_edit_singleline(name).labelled_by(l.id);
                    });
                    *result = source_ui(state, ui, source, stored);
                    ui.checkbox(series, i.tr("Series"));
                    if *series {
                        ui.horizontal(|ui| {
                            let l = ui.label(i.tr("Orders"));
                            ui.add(
                                egui::DragValue::new(count)
                                    .range(1..=seized_core::prod_order::MAX_SERIES),
                            )
                            .labelled_by(l.id);
                        });
                        let l = ui.label(i.tr("Own names, one per line"));
                        ui.add(crate::widgets::multiline(names)).labelled_by(l.id);
                    }
                    if *series {
                        ui.weak(i.tr("Workplaces go to the orders one after the other."));
                    }
                    workplaces_ui(state, ui, workplaces);
                }
                Dialog::Rename(names) => {
                    for (_, n) in names {
                        let r = ui.text_edit_singleline(n);
                        crate::widgets::name_control(r, i.tr("Name"));
                    }
                }
                Dialog::Assign(w) => {
                    ui.horizontal(|ui| {
                        let l = ui.label(i.tr("Workplace"));
                        ui.text_edit_singleline(w).labelled_by(l.id);
                        for n in state.production_workplaces() {
                            if ui.small_button(&n).clicked() {
                                *w = n;
                            }
                        }
                    });
                }
                Dialog::Delete => {
                    ui.label(i.tr("The orders and the work recorded on them are deleted:"));
                    if let Some(p) = &state.production_client {
                        for o in p.orders.iter().filter(|o| p.manage.chosen.contains(&o.id)) {
                            ui.label(&o.name);
                        }
                    }
                }
                Dialog::Update {
                    source,
                    stored,
                    review,
                    ..
                } => match review {
                    None => *result = source_ui(state, ui, source, stored),
                    Some((_, sum)) => review_ui(ui, &i, sum),
                },
                Dialog::Instructions { order, marked } => {
                    *result = instructions_ui(state, ui, order, marked);
                }
            }
            answer = crate::app::ok_cancel(ui, &i, i.tr(ok));
        });
    let keep = match answer {
        Some(true) => match state.production_confirm(&mut d) {
            Ok(done) => !done,
            Err(e) => {
                *result = Err(e);
                true
            }
        },
        Some(false) => false,
        None => true,
    };
    if keep && let Some(p) = state.production_client.as_mut() {
        p.manage.dialog = Some(d);
    }
}

/// What an update changes (BLD-030).
fn review_ui(ui: &mut egui::Ui, i: &I18n, sum: &UpdateSummary) {
    for (n, label) in [
        (sum.added, "added"),
        (sum.removed, "removed"),
        (sum.moved, "moved"),
        (sum.kept, "unchanged"),
    ] {
        ui.label(format!("{n} {}", i.tr(label)));
    }
    if !sum.modifications.is_empty() {
        ui.separator();
        ui.label(i.tr("Already installed and to be modified:"));
        egui::ScrollArea::vertical()
            .max_height(200.0)
            .show(ui, |ui| {
                for m in &sum.modifications {
                    let what = i.tr(super::work::modification_label(m.kind));
                    ui.label(format!("{}: {what} {}", m.item, m.to));
                }
            });
    }
}

/// An order's instructions: read from a file, listed and marked for deletion.
fn instructions_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    order: &mut Order,
    marked: &mut std::collections::BTreeSet<usize>,
) -> Done {
    let i = state.i18n.clone();
    let mut done = Ok(());
    ui.horizontal(|ui| {
        if ui.button(i.tr("Add from file…")).clicked()
            && let Some(f) = state
                .picker
                .open_file(&state.production_folder(), FileKind::Table)
        {
            done = table_rows(&f)
                .and_then(|rows| {
                    state
                        .production_client_of()?
                        .import_instructions(&order.id, rows)
                })
                .map(|o| *order = o);
        }
        if ui.button(i.tr("Save the template…")).clicked() {
            let rows = vec![
                INSTRUCTION_HEADER.map(String::from).to_vec(),
                ["Order", "", "", "", "Wear gloves", "y"]
                    .map(String::from)
                    .to_vec(),
            ];
            done = save_template(state, "instructions.xlsx", "Instructions", rows);
        }
    });
    if order.instructions.is_empty() {
        ui.label(i.tr("The order has no instructions."));
    }
    egui::ScrollArea::vertical()
        .max_height(300.0)
        .show(ui, |ui| {
            for (k, ins) in order.instructions.iter().enumerate() {
                let place = match ins.level {
                    seized_core::prod_notes::Level::Order => i.tr("Order").to_string(),
                    seized_core::prod_notes::Level::Enclosure => ins.enclosure.clone(),
                    _ => {
                        let step = ins.step.map(step_label).unwrap_or_default();
                        format!("{} {}", i.tr(step), ins.item).trim().to_string()
                    }
                };
                let mut on = marked.contains(&k);
                let label = format!("{place}: {}", ins.text);
                if ui.checkbox(&mut on, label).changed() {
                    if on {
                        marked.insert(k);
                    } else {
                        marked.remove(&k);
                    }
                }
                if ins.confirmation {
                    ui.weak(format!(
                        "{} {}",
                        i.tr("Confirmed by"),
                        ins.confirmed
                            .iter()
                            .map(|a| order.people.get(a).unwrap_or(a).as_str())
                            .collect::<Vec<_>>()
                            .join(", ")
                    ));
                }
            }
        });
    done
}

/// The administrator's settings (BLD-050).
pub(super) fn settings(state: &mut AppState, ui: &mut egui::Ui, result: &mut Done) {
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| settings_form::show(state, ui, result));
}

/// The monitoring (BLD-049).
pub(super) fn monitoring(state: &mut AppState, ui: &mut egui::Ui, result: &mut Done) {
    let i = state.i18n.clone();
    let Some(mut m) = state
        .production_client
        .as_ref()
        .and_then(|p| p.monitoring.clone())
    else {
        return;
    };
    let time = state.display_format().date_time;
    let before = m.days;
    ui.horizontal_wrapped(|ui| {
        ui.strong(i.tr("Time range"));
        for (days, label) in [
            (1, "One day"),
            (7, "One week"),
            (30, "30 days"),
            (365, "One year"),
        ] {
            ui.selectable_value(&mut m.days, days, i.tr(label));
        }
        let l = ui.label(i.tr("Days"));
        ui.add(egui::DragValue::new(&mut m.days).range(1..=3650))
            .labelled_by(l.id);
        ui.separator();
        for (n, label) in [
            (m.data.counts.orders, "orders edited"),
            (m.data.counts.items, "items changed"),
            (m.data.counts.connections, "connections changed"),
        ] {
            ui.strong(n.to_string());
            ui.label(i.tr(label));
        }
    });
    ui.separator();
    let mut look = None;
    egui::Panel::left("production_monitoring_orders")
        .resizable(true)
        .default_size(460.0)
        .show(ui, |ui| {
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.heading(i.tr(if m.all { "Orders" } else { "Recent orders" }));
                        ui.toggle_value(&mut m.all, i.tr("Show all"));
                    });
                    let all = state
                        .production_client
                        .as_ref()
                        .map(|p| p.orders.clone())
                        .unwrap_or_default();
                    let list = if m.all { &all } else { &m.data.recent_orders };
                    egui::Grid::new("production_recent")
                        .striped(true)
                        .show(ui, |ui| {
                            for o in list {
                                if ui.link(&o.name).clicked() {
                                    look = Some(o.id.clone());
                                }
                                status(ui, &i, o);
                                ui.label(time.date_time(o.edited));
                                if ui.small_button(i.tr("Report…")).clicked() {
                                    *result = save_report(state, o);
                                }
                                ui.end_row();
                            }
                        });
                    ui.heading(i.tr("Recent comments"));
                    for c in &m.data.recent_comments {
                        ui.horizontal_wrapped(|ui| {
                            if ui.link(&c.order_name).clicked() {
                                look = Some(c.order.clone());
                            }
                            ui.weak(format!(
                                "{}, {}",
                                c.comment.author,
                                time.date_time(c.comment.at)
                            ));
                        });
                        ui.label(&c.comment.text);
                    }
                });
        });
    egui::CentralPanel::default().show(ui, |ui| {
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| match m.order.clone() {
                Some(o) => order_detail(state, ui, &o, &mut m.enclosure),
                None => {
                    ui.label(i.tr("Choose an order to see its progress."));
                }
            });
    });
    let days = m.days;
    if let Some(p) = state.production_client.as_mut() {
        p.monitoring = Some(m);
    }
    if days != before {
        *result = state.open_monitoring(days);
    }
    if let Some(id) = look {
        match state.production_client_of().and_then(|c| c.order(&id)) {
            Ok(o) => {
                if let Some(m) = state
                    .production_client
                    .as_mut()
                    .and_then(|p| p.monitoring.as_mut())
                {
                    m.order = Some(Box::new(o));
                    m.enclosure = None;
                }
            }
            Err(e) => *result = Err(e),
        }
    }
}

/// Saves an order's status report (BLD-049) where the user says.
fn save_report(state: &AppState, o: &OrderSummary) -> Done {
    let csv = state.production_client_of()?.order_report(&o.id)?;
    let Some(to) = state.picker.save_file(
        &state.projects_dir,
        &format!("{}.csv", o.name),
        FileKind::Csv,
    ) else {
        return Ok(());
    };
    std::fs::write(&to, csv).map_err(|e| format!("{}: {e}", to.display()))
}

/// An order in the monitoring (BLD-049): its workplaces, an enclosure to look at, a bar per
/// step with its numbers, and its comments.
fn order_detail(state: &AppState, ui: &mut egui::Ui, o: &Order, enclosure: &mut Option<String>) {
    let i = state.i18n.clone();
    ui.heading(&o.name);
    if !o.workplaces.is_empty() {
        ui.label(format!(
            "{}: {}",
            i.tr("Workplaces"),
            o.workplaces.join(", ")
        ));
    }
    let places: std::collections::BTreeSet<&String> = o
        .data
        .rails
        .iter()
        .map(|r| &r.enclosure)
        .chain(o.data.components.iter().map(|c| &c.enclosure))
        .chain(o.data.connections.iter().map(|w| &w.from_enclosure))
        .filter(|e| !e.is_empty())
        .collect();
    let checked = seized_core::prod_check::checked_enclosures(o);
    ui.horizontal_wrapped(|ui| {
        ui.selectable_value(enclosure, None, i.tr("All enclosures"));
        for e in places {
            let label = if checked.contains(e) {
                format!("{e} ({})", i.tr("Checked"))
            } else {
                e.clone()
            };
            ui.selectable_value(enclosure, Some(e.clone()), label);
        }
    });
    let p = seized_core::prod_check::progress(o, enclosure.as_deref());
    egui::Grid::new("production_progress")
        .num_columns(4)
        .show(ui, |ui| {
            for h in ["", "Progress", "Completed", "Not installed"] {
                ui.weak(i.tr(h));
            }
            ui.end_row();
            let mut rows = vec![
                ("Rails and ducts", p.rails),
                ("Components", p.components),
                ("Connections", p.connections),
            ];
            if o.check_mode {
                rows.push(("Check", p.checked));
            }
            for (label, (done, all)) in rows {
                let share = done as f32 / all.max(1) as f32;
                let of = |n: usize| {
                    let share = 100.0 * n as f32 / all.max(1) as f32;
                    format!("{n} ({share:.0} %)")
                };
                ui.label(i.tr(label));
                ui.add(
                    egui::ProgressBar::new(share)
                        .corner_radius(2)
                        .desired_width(160.0),
                );
                ui.label(of(done));
                ui.label(of(all - done));
                ui.end_row();
            }
            ui.strong(i.tr("Overall"));
            let share = p.overall() as f32;
            ui.add(
                egui::ProgressBar::new(share)
                    .corner_radius(2)
                    .desired_width(160.0),
            );
            ui.label(format!("{:.0} %", share * 100.0));
            ui.end_row();
        });
    let minutes = p.processing / 60;
    ui.label(format!(
        "{}: {}:{:02}",
        i.tr("Processing time"),
        minutes / 60,
        minutes % 60
    ));
    if !o.comments.is_empty() {
        ui.separator();
        ui.strong(i.tr("Comments"));
        let time = state.display_format().date_time;
        for c in &o.comments {
            let on = c
                .target
                .map(|r| seized_core::prod_notes::item_label(o, r))
                .unwrap_or_else(|| i.tr("Order").to_string());
            ui.weak(format!("{on}: {}, {}", c.author, time.date_time(c.at)));
            ui.label(&c.text);
        }
    }
}
